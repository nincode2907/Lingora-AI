//! `ai`: nói chuyện với codex-server (Lingora Coach). Chỉ module này gửi lời gọi AI.
//!
//! - `client`: phần gọi codex-server (trait [`client::AiClient`], bản HTTP thật, bản giả cho test).
//! - `schema`: khuôn dữ liệu có phiên bản và phần kiểm; sai khuôn thì bỏ và ghi lỗi.
//! - `prompt`: lời nhắc gửi AI.
//! - Tệp này: hàng đợi việc nền (bảng `ai_job`) và tác vụ nền chạy việc.
//!
//! Luật: AI chỉ chạy ở nền, giao diện không chờ AI; mỗi (loại việc, phiên bản khuôn, đầu vào) chỉ
//! có một kết quả, đã có thì không gọi lại (trừ khi sếp bấm «Soạn lại»); kết quả chỉ ghi vào trường
//! do AI soạn, không ghi đè bản sếp sửa tay hay dữ liệu học. Ngắt codex-server thì việc ôn và học
//! nội dung đã lưu vẫn chạy: không đường nào khác trong app gọi tới đây.

pub mod client;
pub mod prompt;
pub mod schema;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{anyhow, Result};
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;
use tokio::sync::Notify;

use crate::content::{self, sentence, topic};
use crate::db;
use client::{AiClient, AiRequest};
use schema::{
    KanjiInput, TopicInput, TopicWord, WordInput, KIND_KANJI_ENRICH, KIND_TOPIC_TAG,
    KIND_WORD_ENRICH,
};

/// Số lần thử tối đa cho một việc trước khi dừng hẳn ở «lỗi» chờ sếp kiểm (giao diện hiện toast,
/// sếp bấm «Thử lại» được). Codex-server tắt cả vài giờ thì việc vẫn tự chạy lại khi cổng ổn.
pub const MAX_ATTEMPTS: i64 = 20;
/// Lỗi thì 15 phút sau thử lại (khoảng cách cố định).
pub const RETRY_DELAY_SECS: i64 = 15 * 60;
/// Số từ mỗi lần nhờ gắn chủ đề.
pub const TOPIC_BATCH: usize = 40;
/// Tác vụ nền tự thức dậy sau khoảng này dù không có việc mới (để chạy việc đến lượt thử lại).
pub const IDLE_POLL: Duration = Duration::from_secs(30);

/// Tay cầm để module khác báo «có việc mới» cho tác vụ nền.
#[derive(Clone)]
pub struct AiHandle {
    notify: Arc<Notify>,
    enabled: bool,
}

impl AiHandle {
    /// Chưa nối codex-server: việc vẫn xếp hàng, chạy khi nối.
    pub fn disabled() -> Self {
        Self {
            notify: Arc::new(Notify::new()),
            enabled: false,
        }
    }

    pub fn enabled() -> Self {
        Self {
            notify: Arc::new(Notify::new()),
            enabled: true,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Đánh thức tác vụ nền.
    pub fn wake(&self) {
        self.notify.notify_one();
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct JobBrief {
    pub id: i64,
    pub kind: String,
    pub input_key: String,
    pub status: String,
    pub attempts: i64,
    pub error: Option<String>,
    pub updated_at: String,
    pub finished_at: Option<String>,
}

const JOB_COLUMNS: &str = "id, kind, input_key, status, attempts, error, updated_at, finished_at";

fn read_job(r: &rusqlite::Row<'_>) -> rusqlite::Result<JobBrief> {
    Ok(JobBrief {
        id: r.get(0)?,
        kind: r.get(1)?,
        input_key: r.get(2)?,
        status: r.get(3)?,
        attempts: r.get(4)?,
        error: r.get(5)?,
        updated_at: r.get(6)?,
        finished_at: r.get(7)?,
    })
}

pub fn item_key(item_id: i64) -> String {
    format!("item:{item_id}")
}

/// Xếp một việc. Đã có việc cùng (loại, phiên bản, đầu vào) thì không tạo thêm; `force` (sếp bấm
/// «Soạn lại») đặt việc đó về chờ chạy lại, trừ khi đang chạy. Trả về id việc.
pub fn enqueue(
    conn: &Connection,
    kind: &str,
    input_key: &str,
    input: &Value,
    now: DateTime<Utc>,
    force: bool,
) -> Result<i64> {
    let version = schema::version_of(kind).ok_or_else(|| anyhow!("loại việc AI lạ: {kind}"))?;
    let now = db::ts(now);
    conn.execute(
        "INSERT INTO ai_job (kind, schema_version, input_key, input, status, attempts,
                             next_try_at, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 'pending', 0, ?5, ?5, ?5)
         ON CONFLICT (kind, schema_version, input_key) DO UPDATE SET
             input = excluded.input,
             status = 'pending',
             attempts = 0,
             error = NULL,
             next_try_at = excluded.next_try_at,
             updated_at = excluded.updated_at
         WHERE ?6 = 1 AND ai_job.status != 'running'",
        params![kind, version, input_key, input.to_string(), now, force],
    )?;
    Ok(conn.query_row(
        "SELECT id FROM ai_job WHERE kind = ?1 AND schema_version = ?2 AND input_key = ?3",
        params![kind, version, input_key],
        |r| r.get(0),
    )?)
}

/// Đầu vào cho việc soạn một từ, dựng từ dữ liệu đã lưu.
pub fn word_input(conn: &Connection, word_id: i64) -> Result<Option<WordInput>> {
    let Some(w) = content::word_view(conn, word_id)? else {
        return Ok(None);
    };
    let kanji = sentence::han_viet_hints(conn, &w.written)?
        .into_iter()
        .map(|(ch, han_viet)| schema::KanjiHint { ch, han_viet })
        .collect();
    Ok(Some(WordInput {
        item_id: w.id,
        written: w.written,
        reading: w.reading,
        meanings_en: w.meanings,
        jlpt_level: w.jlpt_level,
        kanji,
    }))
}

/// Xếp việc soạn nghĩa tiếng Việt, âm Hán Việt, cảnh báo và câu ví dụ cho một từ.
pub fn enqueue_word(
    conn: &Connection,
    word_id: i64,
    now: DateTime<Utc>,
    force: bool,
) -> Result<Option<i64>> {
    let Some(input) = word_input(conn, word_id)? else {
        return Ok(None);
    };
    let value = serde_json::to_value(&input)?;
    enqueue(
        conn,
        KIND_WORD_ENRICH,
        &item_key(word_id),
        &value,
        now,
        force,
    )
    .map(Some)
}

/// Đầu vào cho việc soạn một kanji.
pub fn kanji_input(conn: &Connection, kanji_id: i64) -> Result<Option<KanjiInput>> {
    if content::item_kind(conn, kanji_id)?.as_deref() != Some(content::KIND_KANJI) {
        return Ok(None);
    }
    let Some(ch) = content::item_key(conn, kanji_id)? else {
        return Ok(None);
    };
    let Some(view) = content::kanji_view(conn, &ch)? else {
        return Ok(None);
    };
    Ok(Some(KanjiInput {
        item_id: kanji_id,
        literal: view.literal,
        on: view.on,
        kun: view.kun,
        meanings_en: view.meanings,
        han_viet: content::kanji_han_viet_trusted(conn, kanji_id)?,
        components: view.components.into_iter().map(|c| c.ch).collect(),
        sample_words: view
            .words
            .iter()
            .take(5)
            .map(|w| {
                if w.written == w.reading {
                    w.written.clone()
                } else {
                    format!("{}（{}）", w.written, w.reading)
                }
            })
            .collect(),
    }))
}

/// Xếp việc soạn nghĩa tiếng Việt, mẹo nhớ (và âm Hán Việt còn thiếu) cho một kanji.
pub fn enqueue_kanji(
    conn: &Connection,
    kanji_id: i64,
    now: DateTime<Utc>,
    force: bool,
) -> Result<Option<i64>> {
    let Some(input) = kanji_input(conn, kanji_id)? else {
        return Ok(None);
    };
    let value = serde_json::to_value(&input)?;
    enqueue(
        conn,
        KIND_KANJI_ENRICH,
        &item_key(kanji_id),
        &value,
        now,
        force,
    )
    .map(Some)
}

/// Xếp việc gắn chủ đề cho các từ chưa có chủ đề ở một cấp JLPT, mỗi việc [`TOPIC_BATCH`] từ.
/// Trả về số việc đã xếp.
pub fn enqueue_topic_tags(conn: &Connection, level: i64, now: DateTime<Utc>) -> Result<usize> {
    let ids = topic::untagged_words(conn, level)?;
    let mut n = 0;
    for batch in ids.chunks(TOPIC_BATCH) {
        let mut words = Vec::with_capacity(batch.len());
        for id in batch {
            if let Some(w) = content::word_view(conn, *id)? {
                words.push(TopicWord {
                    id: w.id,
                    written: w.written,
                    reading: w.reading,
                    meanings_en: w.meanings,
                });
            }
        }
        if words.is_empty() {
            continue;
        }
        let key = format!(
            "words:{}",
            words
                .iter()
                .map(|w| w.id.to_string())
                .collect::<Vec<_>>()
                .join(",")
        );
        let value = serde_json::to_value(TopicInput { words })?;
        enqueue(conn, KIND_TOPIC_TAG, &key, &value, now, false)?;
        n += 1;
    }
    Ok(n)
}

/// Việc AI mới nhất (phiên bản khuôn hiện hành) của một mục theo loại việc.
pub fn job_for_item(conn: &Connection, kind: &str, item_id: i64) -> Result<Option<JobBrief>> {
    let Some(version) = schema::version_of(kind) else {
        return Ok(None);
    };
    Ok(conn
        .query_row(
            &format!(
                "SELECT {JOB_COLUMNS} FROM ai_job
                 WHERE kind = ?1 AND schema_version = ?2 AND input_key = ?3"
            ),
            params![kind, version, item_key(item_id)],
            read_job,
        )
        .optional()?)
}

/// Việc AI của nhiều mục: `item_id → việc` (soạn từ hoặc soạn kanji, tuỳ loại mục).
pub fn jobs_for_items(conn: &Connection, ids: &[i64]) -> Result<HashMap<i64, JobBrief>> {
    let mut out = HashMap::new();
    for &id in ids {
        let kind = match content::item_kind(conn, id)?.as_deref() {
            Some(content::KIND_WORD) => KIND_WORD_ENRICH,
            Some(content::KIND_KANJI) => KIND_KANJI_ENRICH,
            _ => continue,
        };
        if let Some(job) = job_for_item(conn, kind, id)? {
            out.insert(id, job);
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct StatusCounts {
    pub pending: i64,
    pub running: i64,
    pub done: i64,
    pub failed: i64,
}

pub fn status_counts(conn: &Connection) -> Result<StatusCounts> {
    let mut stmt = conn.prepare("SELECT status, COUNT(*) FROM ai_job GROUP BY status")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    let mut out = StatusCounts::default();
    for row in rows {
        let (status, n) = row?;
        match status.as_str() {
            "pending" => out.pending = n,
            "running" => out.running = n,
            "done" => out.done = n,
            "failed" => out.failed = n,
            _ => {}
        }
    }
    Ok(out)
}

/// Các việc gần nhất (mới cập nhật trước).
pub fn recent_jobs(conn: &Connection, limit: i64) -> Result<Vec<JobBrief>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {JOB_COLUMNS} FROM ai_job ORDER BY updated_at DESC, id DESC LIMIT ?1"
    ))?;
    let rows = stmt.query_map([limit], read_job)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// «Thử lại» một việc lỗi (hoặc đang chờ lùi): chạy lại ngay. Trả `false` nếu không có việc đó hoặc
/// việc đã xong, đang chạy.
pub fn retry(conn: &Connection, job_id: i64, now: DateTime<Utc>) -> Result<bool> {
    let n = conn.execute(
        "UPDATE ai_job SET status = 'pending', attempts = 0, next_try_at = ?2, updated_at = ?2
         WHERE id = ?1 AND status IN ('failed', 'pending')",
        params![job_id, db::ts(now)],
    )?;
    Ok(n > 0)
}

/// Khởi động: việc còn «đang chạy» (máy chủ dừng giữa chừng) được đặt lại về chờ.
pub fn reset_running(conn: &Connection, now: DateTime<Utc>) -> Result<usize> {
    Ok(conn.execute(
        "UPDATE ai_job SET status = 'pending', next_try_at = ?1, updated_at = ?1
         WHERE status = 'running'",
        [db::ts(now)],
    )?)
}

// ---------------------------------------------------------------------------------------------
// Chạy việc

#[derive(Debug, Clone)]
struct Claimed {
    id: i64,
    kind: String,
    version: i64,
    input: String,
    attempts: i64,
}

/// Nhận việc chờ sớm nhất đã tới lượt; đánh dấu đang chạy và tăng số lần thử.
fn claim_next(conn: &Connection, now: DateTime<Utc>) -> Result<Option<Claimed>> {
    let now = db::ts(now);
    let job = conn
        .query_row(
            "SELECT id, kind, schema_version, input, attempts FROM ai_job
             WHERE status = 'pending' AND next_try_at <= ?1
             ORDER BY next_try_at, id LIMIT 1",
            [&now],
            |r| {
                Ok(Claimed {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    version: r.get(2)?,
                    input: r.get(3)?,
                    attempts: r.get(4)?,
                })
            },
        )
        .optional()?;
    let Some(mut job) = job else {
        return Ok(None);
    };
    job.attempts += 1;
    conn.execute(
        "UPDATE ai_job SET status = 'running', attempts = ?2, updated_at = ?3 WHERE id = ?1",
        params![job.id, job.attempts, now],
    )?;
    Ok(Some(job))
}

fn build_request(job: &Claimed) -> Result<AiRequest, String> {
    if schema::version_of(&job.kind) != Some(job.version) {
        return Err(format!(
            "việc {} khuôn v{} không còn được hỗ trợ",
            job.kind, job.version
        ));
    }
    let prompt = match job.kind.as_str() {
        KIND_WORD_ENRICH => prompt::word_enrich(&parse_input::<WordInput>(&job.input)?),
        KIND_KANJI_ENRICH => prompt::kanji_enrich(&parse_input::<KanjiInput>(&job.input)?),
        KIND_TOPIC_TAG => prompt::topic_tag(&parse_input::<TopicInput>(&job.input)?),
        other => return Err(format!("loại việc AI lạ: {other}")),
    };
    Ok(AiRequest {
        kind: job.kind.clone(),
        schema_version: job.version,
        prompt,
    })
}

fn parse_input<T: serde::de::DeserializeOwned>(input: &str) -> Result<T, String> {
    serde_json::from_str(input).map_err(|e| format!("đầu vào đã lưu hỏng: {e}"))
}

/// Kết quả chạy một việc.
#[derive(Debug, Clone, PartialEq)]
pub enum RunOutcome {
    Done {
        job_id: i64,
    },
    Failed {
        job_id: i64,
        error: String,
        will_retry: bool,
    },
}

/// Kiểm khuôn rồi ghi kết quả, trong một giao dịch. Lỗi khuôn trả `Err(String)` (không ghi gì).
fn apply_result(
    conn: &Connection,
    job: &Claimed,
    text: &str,
    now: &str,
) -> Result<Result<Value, String>> {
    let value = match schema::parse_json_object(text) {
        Ok(v) => v,
        Err(e) => return Ok(Err(e)),
    };
    match job.kind.as_str() {
        KIND_WORD_ENRICH => {
            let input: WordInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            if content::item_kind(conn, input.item_id)?.as_deref() != Some(content::KIND_WORD) {
                return Ok(Err(format!("không còn từ {}", input.item_id)));
            }
            let checked = match schema::validate_word(&input, value) {
                Ok(c) => c,
                Err(e) => return Ok(Err(e)),
            };
            if let Err(e) =
                sentence::check_example_targets(conn, input.item_id, &checked.examples)?
            {
                return Ok(Err(e));
            }
            sentence::apply_word_content(conn, input.item_id, &checked, now)?;
            Ok(Ok(serde_json::to_value(&checked)?))
        }
        KIND_KANJI_ENRICH => {
            let input: KanjiInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            if content::item_kind(conn, input.item_id)?.as_deref() != Some(content::KIND_KANJI) {
                return Ok(Err(format!("không còn kanji {}", input.item_id)));
            }
            let checked = match schema::validate_kanji(&input, value) {
                Ok(c) => c,
                Err(e) => return Ok(Err(e)),
            };
            content::apply_kanji_content(conn, input.item_id, &checked, now)?;
            Ok(Ok(serde_json::to_value(&checked)?))
        }
        KIND_TOPIC_TAG => {
            let input: TopicInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            let tags = match schema::validate_topics(&input, value) {
                Ok(t) => t,
                Err(e) => return Ok(Err(e)),
            };
            for t in &tags {
                if content::item_kind(conn, t.id)?.as_deref() == Some(content::KIND_WORD) {
                    topic::tag_word(conn, t.id, &t.topic, now)?;
                }
            }
            Ok(Ok(serde_json::to_value(&tags)?))
        }
        other => Ok(Err(format!("loại việc AI lạ: {other}"))),
    }
}

fn record_failure(
    conn: &Connection,
    job: &Claimed,
    error: &str,
    now: DateTime<Utc>,
) -> Result<RunOutcome> {
    let will_retry = job.attempts < MAX_ATTEMPTS;
    let status = if will_retry { "pending" } else { "failed" };
    let next = now + chrono::Duration::seconds(RETRY_DELAY_SECS);
    let error: String = error.chars().take(2000).collect();
    conn.execute(
        "UPDATE ai_job SET status = ?2, error = ?3, next_try_at = ?4, updated_at = ?5
         WHERE id = ?1",
        params![job.id, status, error, db::ts(next), db::ts(now)],
    )?;
    tracing::warn!(
        "việc AI {} ({}) lỗi lần {}: {error}",
        job.id,
        job.kind,
        job.attempts
    );
    Ok(RunOutcome::Failed {
        job_id: job.id,
        error,
        will_retry,
    })
}

fn finish(
    conn: &mut Connection,
    job: &Claimed,
    reply: Result<String>,
    now: DateTime<Utc>,
) -> Result<RunOutcome> {
    let text = match reply {
        Ok(t) => t,
        Err(e) => return record_failure(conn, job, &format!("{e:#}"), now),
    };
    let tx = conn.transaction()?;
    let now_s = db::ts(now);
    let applied = match apply_result(&tx, job, &text, &now_s) {
        Ok(a) => a,
        Err(e) => {
            drop(tx);
            return record_failure(conn, job, &format!("ghi kết quả lỗi: {e:#}"), now);
        }
    };
    match applied {
        Ok(result) => {
            tx.execute(
                "UPDATE ai_job SET status = 'done', result = ?2, error = NULL, updated_at = ?3,
                     finished_at = ?3
                 WHERE id = ?1",
                params![job.id, result.to_string(), now_s],
            )?;
            tx.commit()?;
            Ok(RunOutcome::Done { job_id: job.id })
        }
        Err(e) => {
            drop(tx); // huỷ mọi thứ đã ghi dở
            record_failure(conn, job, &format!("kết quả sai khuôn, đã bỏ: {e}"), now)
        }
    }
}

fn lock(db: &Arc<Mutex<Connection>>) -> Result<std::sync::MutexGuard<'_, Connection>> {
    db.lock().map_err(|_| anyhow!("khoá CSDL bị hỏng"))
}

/// Chạy một việc đã tới lượt (nếu có). Khoá CSDL chỉ giữ lúc nhận việc và lúc ghi kết quả, không
/// giữ trong lúc chờ AI.
pub async fn run_once(
    db: &Arc<Mutex<Connection>>,
    client: &dyn AiClient,
    now: DateTime<Utc>,
) -> Result<Option<RunOutcome>> {
    let claimed = {
        let db = db.clone();
        tokio::task::spawn_blocking(move || {
            let guard = lock(&db)?;
            claim_next(&guard, now)
        })
        .await??
    };
    let Some(job) = claimed else {
        return Ok(None);
    };
    let reply = match build_request(&job) {
        Ok(req) => client.complete(&req).await,
        Err(e) => Err(anyhow!(e)),
    };
    let db = db.clone();
    let out = tokio::task::spawn_blocking(move || {
        let mut guard = lock(&db)?;
        finish(&mut guard, &job, reply, now)
    })
    .await??;
    Ok(Some(out))
}

/// Tác vụ nền: chạy lần lượt các việc tới lượt; hết việc thì ngủ tới khi có việc mới hoặc sau
/// [`IDLE_POLL`].
pub fn spawn_worker(
    db: Arc<Mutex<Connection>>,
    client: Arc<dyn AiClient>,
    handle: AiHandle,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            match run_once(&db, client.as_ref(), Utc::now()).await {
                Ok(Some(_)) => continue,
                Ok(None) => {}
                Err(e) => tracing::error!("tác vụ AI nền lỗi: {e:#}"),
            }
            tokio::select! {
                _ = handle.notify.notified() => {}
                _ = tokio::time::sleep(IDLE_POLL) => {}
            }
        }
    })
}
