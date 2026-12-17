//! `ai`: nói chuyện với codex-server (Lingora Coach). Chỉ module này gửi lời gọi AI.
//!
//! - `client`: phần gọi codex-server (trait [`client::AiClient`], bản HTTP thật, bản giả cho test).
//! - `schema`: khuôn dữ liệu có phiên bản và phần kiểm; sai khuôn thì bỏ và ghi lỗi.
//! - `prompt`: lời nhắc gửi AI.
//! - `settings`: model và mức effort gửi codex-server (chọn trong app).
//! - Tệp này: hàng đợi việc nền (bảng `ai_job`) và tác vụ nền chạy việc.
//!
//! Luật: AI chỉ chạy ở nền, giao diện không chờ AI; mỗi (loại việc, phiên bản khuôn, đầu vào) chỉ
//! có một kết quả, đã có thì không gọi lại (trừ khi sếp bấm «Soạn lại»); kết quả chỉ ghi vào trường
//! do AI soạn, không ghi đè bản sếp sửa tay hay dữ liệu học. Ngắt codex-server thì việc ôn và học
//! nội dung đã lưu vẫn chạy: không đường nào khác trong app gọi tới đây.

pub mod chat_prompt;
pub mod chat_schema;
pub mod client;
pub mod coach_schema;
pub mod exercise_gate;
pub mod gloss;
pub mod group_tag;
pub mod knowledge_check;
pub mod lesson_schema;
pub mod prompt;
pub mod schema;
pub mod settings;
pub mod stats;
pub mod unit_plan_schema;
pub mod word_gloss;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;
use tokio::sync::Notify;

use crate::assessment::{self, mistake};
use crate::content::exercise::{self, PURPOSE_CONTRAST, PURPOSE_PRACTICE};
use crate::content::grammar as grammar_content;
use crate::content::{self, sentence, topic};
use crate::content::{dictionary, document, reading as reading_content};
use crate::db;
use crate::memory;
use client::{AiClient, AiRequest};
use schema::{
    ContrastInput, ContrastSide, DocExtractInput, DocItemInput, DocItemResult,
    GrammarExercisesInput, GrammarInput, KanjiInput, MistakeInput, ReadingInput, ReexplainInput,
    TopicInput, TopicWord, WordInput, KIND_COACH_CHAT_ANSWER, KIND_COACH_CHAT_PLAN,
    KIND_COACH_DAILY, KIND_COACH_GOAL, KIND_COACH_PACE, KIND_COACH_SESSION, KIND_COACH_WEEKLY,
    KIND_DOC_EXTRACT, KIND_DOC_ITEM_ENRICH, KIND_GRAMMAR_CONTRAST, KIND_GRAMMAR_ENRICH,
    KIND_GRAMMAR_EXERCISES, KIND_GRAMMAR_GLOSS, KIND_GRAMMAR_GROUP, KIND_GRAMMAR_LESSON,
    KIND_GRAMMAR_REEXPLAIN, KIND_KANJI_ENRICH, KIND_MISTAKE_ANALYSIS, KIND_PATH_UNITS,
    KIND_PLAN_REVIEW, KIND_PROGRESS_EVIDENCE, KIND_READING_PASSAGE, KIND_TOPIC_TAG, KIND_UNIT_PLAN,
    KIND_WORD_ENRICH, KIND_WORD_GLOSS,
};

/// Số lần thử tối đa cho một việc khi codex-server không trả lời được (tắt, quá giờ, 502) trước khi
/// dừng hẳn ở «lỗi» chờ sếp kiểm (sếp bấm «Thử lại» được). Khoảng chờ tăng dần (`retry_delay`), nên
/// codex-server tắt cả nửa ngày thì việc vẫn tự chạy lại khi cổng ổn.
pub const MAX_ATTEMPTS: i64 = 20;
/// Lần thử lại đầu tiên luôn đến hạn trong khoảng này (dù lỗi loại nào).
pub const RETRY_DELAY_SECS: i64 = 15 * 60;
/// Lỗi kết nối: chờ 2 phút, gấp đôi mỗi lần, tối đa 1 giờ.
const RETRY_BASE_SECS: i64 = 2 * 60;
const RETRY_MAX_SECS: i64 = 60 * 60;
/// Kết quả sai khuôn: cho AI sửa đúng chỗ sai sau chừng này.
const SHAPE_RETRY_SECS: i64 = 60;

/// Khoảng chờ trước lần thử kế tiếp khi codex-server không trả lời được (`attempts` là số lần đã chạy).
pub fn retry_delay(attempts: i64) -> chrono::Duration {
    let exp = (attempts - 1).clamp(0, 10) as u32;
    chrono::Duration::seconds((RETRY_BASE_SECS * 2_i64.pow(exp)).min(RETRY_MAX_SECS))
}

/// Loại việc mà code có lời thay khi AI không soạn được (lời Coach, Unit lộ trình): dừng ở «lỗi» là
/// chuyện kỹ thuật, không báo cho sếp; màn Quản trị AI vẫn thấy.
pub fn has_code_fallback(kind: &str) -> bool {
    kind.starts_with("coach_") || kind == KIND_PATH_UNITS || kind == KIND_UNIT_PLAN
}
/// Số từ mỗi lần nhờ gắn chủ đề.
pub const TOPIC_BATCH: usize = 40;
/// Tác vụ nền tự thức dậy sau khoảng này dù không có việc mới (để chạy việc đến lượt thử lại).
pub const IDLE_POLL: Duration = Duration::from_secs(30);

/// Tay cầm để module khác báo «có việc mới» cho tác vụ nền.
#[derive(Clone)]
pub struct AiHandle {
    notify: Arc<Notify>,
    enabled: bool,
    /// Client của tác vụ nền, để màn Lingora Coach hỏi `/health` (không phải lời gọi AI).
    client: Option<Arc<dyn AiClient>>,
}

impl AiHandle {
    /// Chưa nối codex-server: việc vẫn xếp hàng, chạy khi nối.
    pub fn disabled() -> Self {
        Self {
            notify: Arc::new(Notify::new()),
            enabled: false,
            client: None,
        }
    }

    pub fn enabled() -> Self {
        Self {
            notify: Arc::new(Notify::new()),
            enabled: true,
            client: None,
        }
    }

    /// Đã nối codex-server qua `client` (cùng client với tác vụ nền).
    pub fn with_client(client: Arc<dyn AiClient>) -> Self {
        Self {
            notify: Arc::new(Notify::new()),
            enabled: true,
            client: Some(client),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Hỏi codex-server còn sống không. `None` khi chưa nối codex-server.
    pub async fn health(&self) -> Option<Result<String>> {
        match &self.client {
            Some(c) => Some(c.health().await),
            None => None,
        }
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
    /// Model, effort của lần chạy gần nhất (NULL với việc chạy trước migration 0010 hay chưa chạy).
    pub model: Option<String>,
    pub reasoning: Option<String>,
    /// Thời gian chờ codex-server của lần chạy gần nhất (ms).
    pub duration_ms: Option<i64>,
    /// Câu tóm tắt tiếng Việt cho việc của Lingora Coach (`coach_*`); các loại việc khác là `None`.
    pub summary: Option<String>,
    /// Tên mục của việc soạn theo từng mục (“～に”, “本”), để thông báo nói rõ cái gì vừa sẵn sàng.
    /// Chỉ điền ở `/ai/jobs` (`with_subjects`).
    pub subject: Option<String>,
}

/// Điền `subject` cho việc có khoá `item:{id}` (kể cả `item:{id}:alt`). Chỉ đọc nhãn đã lưu.
pub fn with_subjects(conn: &Connection, jobs: &mut [JobBrief]) -> Result<()> {
    for j in jobs.iter_mut() {
        let Some(id) = j
            .input_key
            .strip_prefix("item:")
            .and_then(|r| r.split(':').next())
            .and_then(|n| n.parse::<i64>().ok())
        else {
            continue;
        };
        let Some(label) = content::item_label(conn, id)? else {
            continue;
        };
        j.subject = Some(if label.kind == content::KIND_GRAMMAR {
            content::grammar::display_pattern_of(conn, id, &label.text)?
        } else {
            label.text
        });
    }
    Ok(())
}

const JOB_COLUMNS: &str = "id, kind, input_key, status, attempts, error, updated_at, finished_at, \
                           model, reasoning, duration_ms";

fn read_job(r: &rusqlite::Row<'_>) -> rusqlite::Result<JobBrief> {
    let kind: String = r.get(1)?;
    let input_key: String = r.get(2)?;
    Ok(JobBrief {
        summary: crate::coach::job_summary(&kind, &input_key),
        id: r.get(0)?,
        kind,
        input_key,
        status: r.get(3)?,
        attempts: r.get(4)?,
        error: r.get(5)?,
        updated_at: r.get(6)?,
        finished_at: r.get(7)?,
        model: r.get(8)?,
        reasoning: r.get(9)?,
        duration_ms: r.get(10)?,
        subject: None,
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
             model = NULL,
             reasoning = NULL,
             duration_ms = NULL,
             regenerations = ai_job.regenerations + (ai_job.status = 'done'),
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

// ---------------------------------------------------------------------------------------------
// Mốc 3: ngữ pháp và học từ lỗi sai

/// Số mẫu cùng cấp đưa cho AI làm gợi ý phương án nhiễu.
const SIMILAR_PATTERNS: usize = 8;
/// Số nguyên nhân của các lần sai gần nhất đưa cho AI khi giảng lại.
const REEXPLAIN_CAUSES: usize = 3;

/// Đầu vào soạn giải thích và mẫu cần biết trước, dựng từ dữ liệu đã lưu. Danh sách ứng viên là
/// các mẫu đã có trong kho (cấp dễ hơn hoặc cùng cấp đứng trước); AI chỉ được chọn trong đó.
pub fn grammar_input(conn: &Connection, id: i64) -> Result<Option<GrammarInput>> {
    let Some(g) = grammar_content::brief(conn, id)? else {
        return Ok(None);
    };
    let candidates = grammar_content::prerequisite_candidates(
        conn,
        id,
        grammar_content::PREREQUISITE_CANDIDATES,
    )?;
    let mut raw = content::fields(conn, id)?;
    let mut field = |name: &str| raw.remove(name).unwrap_or_default();
    Ok(Some(GrammarInput {
        item_id: id,
        pattern: g.pattern,
        level: g.level,
        meaning_en: g.meaning_en.unwrap_or_default(),
        formation: field(content::FIELD_FORMATION),
        notes: field(content::FIELD_NOTES),
        example_ja: field(content::FIELD_EXAMPLE_JA),
        example_en: field(content::FIELD_EXAMPLE_EN),
        candidates,
    }))
}

pub fn grammar_exercises_input(
    conn: &Connection,
    id: i64,
) -> Result<Option<GrammarExercisesInput>> {
    let Some(g) = grammar_content::brief(conn, id)? else {
        return Ok(None);
    };
    let similar: Vec<String> = grammar_content::list(conn, g.level)?
        .into_iter()
        .filter(|r| r.id != id)
        // Chỉ phần tiếng Nhật của tên mẫu (bỏ ghi chú phân biệt nghĩa như `（destination）`): danh sách
        // này để AI lấy phương án nhiễu, và AI từng chép nguyên cả ghi chú vào phương án.
        .map(|r| grammar_content::display_pattern(&r.pattern, None))
        .fold(Vec::new(), |mut acc: Vec<String>, p| {
            if !acc.contains(&p) {
                acc.push(p);
            }
            acc
        })
        .into_iter()
        .take(SIMILAR_PATTERNS)
        .collect();
    let avoid = exercise::confirmed_issues(conn, id, MAX_AVOID)?
        .into_iter()
        .map(|(row, reason)| format!("{} — {reason}", exercise::question_text(&row)))
        .collect();
    Ok(Some(GrammarExercisesInput {
        item_id: id,
        pattern: g.pattern,
        level: g.level,
        meaning_en: g.meaning_en.unwrap_or_default(),
        similar,
        avoid,
        keep: Vec::new(),
    }))
}

/// Như [`grammar_exercises_input`] để soạn thêm: kèm đề các bài đang dùng của mẫu.
fn more_exercises_input(conn: &Connection, id: i64) -> Result<Option<GrammarExercisesInput>> {
    let Some(mut input) = grammar_exercises_input(conn, id)? else {
        return Ok(None);
    };
    input.keep = exercise::practice_exercises(conn, id)?
        .iter()
        .map(|r| format!("{} — {}", r.payload.kind(), exercise::question_text(r)))
        .collect();
    Ok(Some(input))
}

/// Số bài sai đề tối đa đưa vào lời nhắc soạn lại.
const MAX_AVOID: usize = 5;

/// Bài luyện của một mẫu vừa bị gỡ vì sai đề: còn ít hơn [`MIN_ACTIVE_PRACTICE`] bài thì xếp việc soạn
/// lại bài luyện (một việc AI cho một sự kiện; đầu vào kèm các bài đã gỡ để AI không soạn lại kiểu đó).
/// Trả `true` khi đã xếp việc.
pub fn refill_grammar_exercises(conn: &Connection, id: i64, now: DateTime<Utc>) -> Result<bool> {
    if content::item_kind(conn, id)?.as_deref() != Some(content::KIND_GRAMMAR) {
        return Ok(false);
    }
    if exercise::count_practice(conn, id)? >= MIN_ACTIVE_PRACTICE {
        return Ok(false);
    }
    let Some(input) = more_exercises_input(conn, id)? else {
        return Ok(false);
    };
    let value = serde_json::to_value(&input)?;
    enqueue(
        conn,
        KIND_GRAMMAR_EXERCISES,
        &item_key(id),
        &value,
        now,
        true,
    )?;
    Ok(true)
}

/// Mẫu đang học cần ít nhất chừng này bài có phản hồi: một thẻ được ôn chừng chín lần mỗi năm
/// ([`crate::planner::roadmap::STEADY_ANSWERS_PER_CARD`]), ít bài hơn thì sếp thuộc đáp án chứ không
/// thuộc mẫu.
pub const TARGET_PRACTICE: usize = 8;
/// Số lần app tự soạn thêm cho một mẫu (đếm cả lần hỏng): cổng kiểm có loại bớt bài thì vẫn dừng.
const MAX_TOP_UPS: usize = 3;

/// Số bài đang dùng của mẫu có phản hồi giải thích.
fn explained_practice(conn: &Connection, id: i64) -> Result<usize> {
    Ok(exercise::practice_exercises(conn, id)?
        .iter()
        .filter(|r| !r.payload.feedback_vi().trim().is_empty())
        .count())
}

/// Mẫu đang học (đã có thẻ ôn) mà còn ít bài: xếp một việc soạn thêm, giữ nguyên các bài đang dùng. Mỗi
/// mẫu mỗi lúc một việc, tối đa [`MAX_TOP_UPS`] lần. Trả `true` khi vừa xếp.
pub fn top_up_practice(conn: &Connection, id: i64, now: DateTime<Utc>) -> Result<bool> {
    let studied = memory::items_with_skill(conn, memory::Skill::Usage)?.contains(&id);
    if !studied || explained_practice(conn, id)? >= TARGET_PRACTICE {
        return Ok(false);
    }
    let prefix = format!("{}:more:", item_key(id));
    let (open, used): (bool, usize) = conn.query_row(
        "SELECT COALESCE(SUM(status IN ('pending', 'running')), 0) > 0,
                COALESCE(SUM(input_key LIKE ?3 || '%'), 0)
         FROM ai_job WHERE kind = ?1 AND (input_key = ?2 OR input_key LIKE ?3 || '%')",
        params![KIND_GRAMMAR_EXERCISES, item_key(id), prefix],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if open || used >= MAX_TOP_UPS {
        return Ok(false);
    }
    let Some(input) = more_exercises_input(conn, id)? else {
        return Ok(false);
    };
    let value = serde_json::to_value(&input)?;
    let key = format!("{prefix}{}", used + 1);
    enqueue(conn, KIND_GRAMMAR_EXERCISES, &key, &value, now, false)?;
    Ok(true)
}

/// [`top_up_practice`] cho mọi mẫu đang học. Trả số việc vừa xếp.
pub fn top_up_all_practice(conn: &Connection, now: DateTime<Utc>) -> Result<usize> {
    let mut ids: Vec<i64> = memory::items_with_skill(conn, memory::Skill::Usage)?
        .into_iter()
        .collect();
    ids.sort_unstable();
    let mut n = 0;
    for id in ids {
        n += usize::from(top_up_practice(conn, id, now)?);
    }
    Ok(n)
}

/// Rà lại bài đã lưu bằng cổng kiểm chất lượng ([`knowledge_check::sweep_stored`]) rồi xếp việc soạn
/// lại cho mẫu còn quá ít bài; lượt sai ở bài đã gỡ thì loại ([`mistake::void_flawed`]). Một giao dịch.
/// Trả (số bài đã gỡ, số việc soạn lại đã xếp, số lượt sai đã loại).
pub fn sweep_exercises(conn: &Connection, now: DateTime<Utc>) -> Result<(usize, usize, usize)> {
    let tx = conn.unchecked_transaction()?;
    let sweep = knowledge_check::sweep_stored(&tx, now)?;
    let mut items: Vec<i64> = sweep.retired.iter().map(|(_, item)| *item).collect();
    items.sort_unstable();
    items.dedup();
    let mut refills = 0;
    for id in items {
        if refill_grammar_exercises(&tx, id, now)? {
            refills += 1;
        }
    }
    let voided = mistake::void_flawed(&tx, now)?;
    tx.commit()?;
    Ok((sweep.retired.len(), refills, voided))
}

/// Lời phân tích lỗi viết theo khuôn cũ (gọi sai xưng hô, chỉ nhắc lại đáp án): xếp việc viết lại theo
/// khuôn hiện hành, mỗi lỗi một lần. Trả số việc vừa xếp.
pub fn refresh_mistake_causes(conn: &Connection, now: DateTime<Utc>) -> Result<usize> {
    let have = job_keys(conn, KIND_MISTAKE_ANALYSIS)?;
    let mut n = 0;
    for id in mistake::analyzed_ids(conn)? {
        if !have.contains(&mistake_key(id)) && enqueue_mistake(conn, id, now)?.is_some() {
            n += 1;
        }
    }
    Ok(n)
}

/// Việc Coach đã lỗi mà kết quả không còn dùng được nữa: lời của ngày đã qua, so sánh nhịp học của mục
/// tiêu cũ hay tuần cũ; và việc soạn thêm bài luyện đã có lần soạn sau cho cùng mẫu chạy xong. Đóng lại (ghi `skipped`) thay vì để «cần thử lại» mãi. Trả số việc đã đóng.
pub fn close_obsolete(
    conn: &Connection,
    now: DateTime<Utc>,
    today: chrono::NaiveDate,
) -> Result<usize> {
    let goal = crate::profile::goal::current_goal(conn)?.map(|g| g.id);
    let mut stmt = conn.prepare(
        "SELECT id, kind, input_key, input, created_at FROM ai_job WHERE status = 'failed'
         AND kind IN (?1, ?2, ?3, ?4, ?5)",
    )?;
    let rows: Vec<(i64, String, String, String, String)> = stmt
        .query_map(
            [
                KIND_COACH_DAILY,
                KIND_COACH_SESSION,
                KIND_COACH_PACE,
                KIND_COACH_GOAL,
                KIND_GRAMMAR_EXERCISES,
            ],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )?
        .collect::<rusqlite::Result<_>>()?;
    let mut n = 0;
    for (id, kind, key, input, created_at) in rows {
        let by_goal = || {
            let g = serde_json::from_str::<Value>(&input)
                .ok()
                .and_then(|v| v["goal_id"].as_i64());
            g != goal
        };
        let why = match kind.as_str() {
            KIND_GRAMMAR_EXERCISES => {
                let Some((item, _)) = key.split_once(":more:") else {
                    continue;
                };
                let replaced: bool = conn.query_row(
                    "SELECT EXISTS (SELECT 1 FROM ai_job WHERE kind = ?1 AND status = 'done'
                         AND id > ?2 AND input_key LIKE ?3)",
                    params![KIND_GRAMMAR_EXERCISES, id, format!("{item}:more:%")],
                    |r| r.get(0),
                )?;
                replaced.then_some("đã có lần soạn sau")
            }
            KIND_COACH_DAILY | KIND_COACH_SESSION => {
                let day = crate::planner::local_day(db::parse_ts(&created_at)?);
                (day < today).then_some("lời của ngày đã qua")
            }
            _ if by_goal() => Some("mục tiêu đã đổi"),
            KIND_COACH_PACE => (key < crate::coach::pace::job_key(goal.unwrap_or(0), today))
                .then_some("đã sang tuần khác"),
            _ => None,
        };
        if let Some(why) = why {
            n += conn.execute(
                "UPDATE ai_job SET status = 'done', result = ?2, error = NULL, updated_at = ?3,
                     finished_at = ?3 WHERE id = ?1",
                params![
                    id,
                    serde_json::json!({ "skipped": why }).to_string(),
                    db::ts(now)
                ],
            )?;
        }
    }
    Ok(n)
}

fn mistake_key(id: i64) -> String {
    format!("mistake:{id}")
}

/// Mẫu còn ít hơn số bài này thì soạn lại bài luyện sau khi gỡ bài sai đề.
pub const MIN_ACTIVE_PRACTICE: i64 = 4;

/// Chỉ xếp việc soạn nghĩa tiếng Việt và giải thích (`grammar_enrich`) cho một mẫu, không xếp việc
/// soạn bài tập (việc đó xếp khi mẫu được chọn học). Dùng cho soạn trước.
pub fn enqueue_grammar_enrich(
    conn: &Connection,
    id: i64,
    now: DateTime<Utc>,
) -> Result<Option<i64>> {
    let Some(input) = grammar_input(conn, id)? else {
        return Ok(None);
    };
    let value = serde_json::to_value(&input)?;
    enqueue(conn, KIND_GRAMMAR_ENRICH, &item_key(id), &value, now, false).map(Some)
}

/// «Bắt đầu học» ở trang mẫu (đợt 5): xếp việc soạn giải thích, bài tập và bài giảng có cấu trúc nếu
/// chưa có. Không tạo thẻ. Đã có kết quả cho cùng đầu vào thì không gọi lại. Trả `true` khi có việc
/// đang chờ chạy.
pub fn enqueue_grammar_learning(conn: &Connection, id: i64, now: DateTime<Utc>) -> Result<bool> {
    enqueue_grammar(conn, id, now, false)?;
    enqueue_grammar_lesson(conn, id, now, false)?;
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM ai_job WHERE input_key = ?1 AND status = 'pending'
                        AND kind IN (?2, ?3, ?4))",
        params![
            item_key(id),
            KIND_GRAMMAR_ENRICH,
            KIND_GRAMMAR_EXERCISES,
            KIND_GRAMMAR_LESSON
        ],
        |r| r.get(0),
    )?)
}

/// Mở trang một mẫu ngữ pháp: nội dung dùng chung cho mọi lần học, nên chỉ soạn một lần. Mẫu đã có
/// bài giảng (trừ bài AI cũ thiếu kiến thức bắt buộc, xem dưới), hoặc đã có việc soạn bài giảng (đang
/// chờ, đang chạy, đã xong hay đã hỏng: hỏng thì sếp bấm «Thử lại»), thì không làm gì. Chưa có thì xếp việc như «Bắt đầu học» (giải thích, bài tập, bài
/// giảng) nhưng không ghi là sếp đã mở bài. Trả `true` khi có việc đang chờ chạy.
pub fn ensure_grammar_content(conn: &Connection, id: i64, now: DateTime<Utc>) -> Result<bool> {
    let job = job_by_key(conn, KIND_GRAMMAR_LESSON, &item_key(id))?;
    if let Some((lesson, origin)) = stored_lesson(conn, id, content::FIELD_LESSON)? {
        // Bài AI soạn trước khi có tầng kiểm kiến thức mà còn thiếu (bảng chia thể nền tảng chưa đủ
        // nhóm): soạn lại một lần. Bài sếp sửa tay không đụng; việc soạn lại hỏng thì dừng ở đó.
        // Mỗi việc chỉ được tự soạn lại một lần (`regenerations`): luật kiểm sau này chặt hơn cũng
        // không làm một bài bị soạn đi soạn lại.
        let stale = origin == "ai"
            && job.as_ref().is_some_and(|j| j.status == "done")
            && match &job {
                Some(j) => regenerations(conn, j.id)? == 0,
                None => false,
            }
            && lesson_input(conn, id, None)?
                .is_some_and(|i| lesson_schema::knowledge_gap(&i.pattern, &lesson).is_some());
        if stale {
            enqueue_grammar_lesson(conn, id, now, true)?;
            return Ok(true);
        }
        return Ok(false);
    }
    if job.is_some() {
        return Ok(false);
    }
    enqueue_grammar_learning(conn, id, now)
}

/// Số lần một việc đã xong được xếp chạy lại (sếp bấm «Soạn lại» hoặc app tự soạn lại).
fn regenerations(conn: &Connection, job_id: i64) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT regenerations FROM ai_job WHERE id = ?1",
        [job_id],
        |r| r.get(0),
    )?)
}

/// Đầu vào soạn bài giảng có cấu trúc cho một mẫu. `avoid` là cách dạy cũ và lý do đổi (cách giảng
/// khác khi cách trước không hiệu quả).
pub fn lesson_input(
    conn: &Connection,
    id: i64,
    avoid: Option<(String, String)>,
) -> Result<Option<lesson_schema::LessonInput>> {
    let Some(g) = grammar_content::brief(conn, id)? else {
        return Ok(None);
    };
    let candidates =
        grammar_content::confusion_candidates(conn, id, "", lesson_schema::LESSON_CANDIDATES)?;
    let mut raw = content::fields(conn, id)?;
    let mut field = |name: &str| raw.remove(name).unwrap_or_default();
    let meaning_vi = g
        .meanings_vi
        .map(|m| m.value.join("; "))
        .or(g.gloss_vi.map(|m| m.value))
        .unwrap_or_default();
    let (avoid_skill, avoid_reason_vi) = match avoid {
        Some((skill, reason)) => (Some(skill), Some(reason)),
        None => (None, None),
    };
    Ok(Some(lesson_schema::LessonInput {
        item_id: id,
        pattern: g.pattern,
        level: g.level,
        meaning_en: g.meaning_en.unwrap_or_default(),
        meaning_vi,
        formation: field(content::FIELD_FORMATION),
        notes: field(content::FIELD_NOTES),
        example_ja: field(content::FIELD_EXAMPLE_JA),
        example_en: field(content::FIELD_EXAMPLE_EN),
        explanation_vi: g.explanation_vi.map(|e| e.value).unwrap_or_default(),
        candidates,
        avoid_skill,
        avoid_reason_vi,
    }))
}

/// Khoá việc cách giảng khác của một mẫu.
pub fn lesson_alt_key(item_id: i64) -> String {
    format!("item:{item_id}:alt")
}

/// Xếp việc soạn bài giảng có cấu trúc cho một mẫu (lười: khi sếp mở học mẫu đó). Đã có kết quả cho
/// cùng đầu vào thì không gọi lại (trừ khi `force`).
pub fn enqueue_grammar_lesson(
    conn: &Connection,
    id: i64,
    now: DateTime<Utc>,
    force: bool,
) -> Result<Option<i64>> {
    let Some(input) = lesson_input(conn, id, None)? else {
        return Ok(None);
    };
    let value = serde_json::to_value(&input)?;
    enqueue(conn, KIND_GRAMMAR_LESSON, &item_key(id), &value, now, force).map(Some)
}

/// Bài giảng đã lưu ở trường `field` (`lesson` hoặc `lesson_alt`) kèm nguồn (`ai`/`manual`). Bản
/// lưu không đọc được theo khuôn hiện tại thì coi như chưa có (giao diện dùng giải thích cũ).
pub fn stored_lesson(
    conn: &Connection,
    id: i64,
    field: &str,
) -> Result<Option<(lesson_schema::Lesson, String)>> {
    let fo = content::fields_with_origin(conn, id)?;
    Ok(fo
        .get(field)
        .and_then(|(v, origin)| Some((serde_json::from_str(v).ok()?, origin.clone()))))
}

/// Phương pháp khoa học của bài giảng mà sếp đã thật sự học qua (mẫu có bài giảng, sếp đã bấm «Bắt đầu
/// học» hoặc đã làm thử; có thẻ ôn thôi thì không tính, nhanxet 3.4), kèm số mẫu. Dùng cho «phương pháp đã áp dụng với sếp» của Coach.
pub fn studied_lesson_methods(conn: &Connection) -> Result<Vec<(String, usize)>> {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for id in content::items_with_field(conn, content::FIELD_LESSON)? {
        if !assessment::practice::lesson_studied(conn, id)? {
            continue;
        }
        let Some((lesson, _)) = stored_lesson(conn, id, content::FIELD_LESSON)? else {
            continue;
        };
        for m in lesson_schema::applied_method_ids(&lesson) {
            match counts.iter_mut().find(|(k, _)| *k == m) {
                Some((_, n)) => *n += 1,
                None => counts.push((m, 1)),
            }
        }
    }
    Ok(counts)
}

/// Coach đổi cách dạy: sếp vẫn sai lặp lại sau khi học bằng bài giảng có cấu trúc thì xếp việc soạn
/// cách giảng khác, cấm dùng lại cách dạy cũ. Mỗi mẫu một việc (không sinh lại khi đã có). Trả
/// `None` khi mẫu chưa có bài giảng (khi đó dùng cách giảng lại bằng chữ cũ).
pub fn enqueue_lesson_alt(
    conn: &Connection,
    id: i64,
    category: &str,
    now: DateTime<Utc>,
) -> Result<Option<i64>> {
    let Some((lesson, _)) = stored_lesson(conn, id, content::FIELD_LESSON)? else {
        return Ok(None);
    };
    let label = assessment::category_label(category)
        .map(str::to_string)
        .unwrap_or_else(|| category.to_string());
    let causes: Vec<String> = mistake::of_item(conn, id, 50)?
        .into_iter()
        .filter(|m| m.status == "analyzed" && m.category.as_deref() == Some(category))
        .filter_map(|m| m.cause)
        .take(REEXPLAIN_CAUSES)
        .collect();
    let reason = if causes.is_empty() {
        format!("sai lặp ở nhóm lỗi “{label}”")
    } else {
        format!("sai lặp ở nhóm lỗi “{label}”: {}", causes.join("; "))
    };
    let Some(input) = lesson_input(conn, id, Some((lesson.skill, reason)))? else {
        return Ok(None);
    };
    let value = serde_json::to_value(&input)?;
    enqueue(
        conn,
        KIND_GRAMMAR_LESSON,
        &lesson_alt_key(id),
        &value,
        now,
        false,
    )
    .map(Some)
}

/// Lưu bài giảng: bài chính vào `lesson`, cách giảng khác vào `lesson_alt` (chỉ khi trường chưa có
/// hoặc đang là bản AI: không ghi đè bản sếp sửa tay; giải thích chữ `explanation_vi` giữ nguyên làm
/// bản dự phòng). Bài chính còn gắn nhóm chức năng và liên kết «liên quan», «mở rộng» (chỉ thay liên
/// kết AI, bỏ qua cặp sếp đã gỡ).
fn apply_lesson(
    conn: &Connection,
    input: &lesson_schema::LessonInput,
    lesson: &lesson_schema::Lesson,
    now: &str,
) -> Result<()> {
    let id = input.item_id;
    let json = serde_json::to_string(lesson)?;
    if input.avoid_skill.is_some() {
        content::set_ai_field(conn, id, content::FIELD_LESSON_ALT, &json, now)?;
        return Ok(());
    }
    content::set_ai_field(conn, id, content::FIELD_LESSON, &json, now)?;
    content::set_ai_field(
        conn,
        id,
        content::FIELD_GROUPS,
        &serde_json::to_string(&lesson.groups)?,
        now,
    )?;
    let existing = |ids: &[i64]| -> Result<Vec<i64>> {
        let mut out = Vec::new();
        for &i in ids {
            if content::item_kind(conn, i)?.as_deref() == Some(content::KIND_GRAMMAR) {
                out.push(i);
            }
        }
        Ok(out)
    };
    grammar_content::set_ai_links(
        conn,
        id,
        content::LINK_RELATED,
        &existing(&lesson.related_ids)?,
        lesson_schema::MAX_RELATED_IDS,
        now,
    )?;
    grammar_content::set_ai_links(
        conn,
        id,
        content::LINK_EXTENSION,
        &existing(&lesson.extension_ids)?,
        lesson_schema::MAX_EXTENSION_IDS,
        now,
    )?;
    Ok(())
}

/// Xếp việc soạn giải thích (kèm mẫu cần biết trước) và việc soạn bài tập cho một mẫu ngữ pháp.
/// Trả số việc đã xếp. Đã có kết quả cho cùng đầu vào thì không gọi lại (trừ khi `force`).
pub fn enqueue_grammar(
    conn: &Connection,
    id: i64,
    now: DateTime<Utc>,
    force: bool,
) -> Result<usize> {
    let mut n = 0;
    if let Some(input) = grammar_input(conn, id)? {
        let value = serde_json::to_value(&input)?;
        enqueue(conn, KIND_GRAMMAR_ENRICH, &item_key(id), &value, now, force)?;
        n += 1;
    }
    if let Some(input) = grammar_exercises_input(conn, id)? {
        let value = serde_json::to_value(&input)?;
        enqueue(
            conn,
            KIND_GRAMMAR_EXERCISES,
            &item_key(id),
            &value,
            now,
            force,
        )?;
        n += 1;
    }
    Ok(n)
}

/// Đầu vào phân tích một câu sai (chữ của mục, câu hỏi, đáp án, mẫu có thể bị nhầm).
pub fn mistake_input(conn: &Connection, mistake_id: i64) -> Result<Option<MistakeInput>> {
    let Some(m) = mistake::get(conn, mistake_id)? else {
        return Ok(None);
    };
    let Some(kind) = content::item_kind(conn, m.item_id)? else {
        return Ok(None);
    };
    let exercise_row = match m.exercise_id {
        Some(id) => exercise::exercise(conn, id)?,
        None => None,
    };
    let (subject, level, meaning, mut question, candidates) = if kind == content::KIND_GRAMMAR {
        let Some(g) = grammar_content::brief(conn, m.item_id)? else {
            return Ok(None);
        };
        let candidates = grammar_content::confusion_candidates(
            conn,
            m.item_id,
            &m.given,
            grammar_content::CONFUSION_CANDIDATES,
        )?;
        (
            g.pattern,
            g.level,
            g.meaning_en.unwrap_or_default(),
            String::new(),
            candidates,
        )
    } else if let Some(w) = content::word_view(conn, m.item_id)? {
        let subject = if w.written == w.reading {
            w.written.clone()
        } else {
            format!("{}【{}】", w.written, w.reading)
        };
        let meaning = w.display_meanings().join("; ");
        let q = if m.exercise_type == assessment::EXERCISE_KANA_INPUT {
            format!("Gõ cách đọc bằng kana của {}", w.written)
        } else if m.exercise_type == assessment::EXERCISE_CLOZE {
            format!("Nhìn nghĩa “{meaning}”, điền từ vào câu ví dụ")
        } else {
            format!("Chọn nghĩa của {}", w.written)
        };
        (subject, w.jlpt_level, meaning, q, Vec::new())
    } else {
        return Ok(None);
    };
    if let Some(row) = &exercise_row {
        question = exercise::question_text(row);
    }
    Ok(Some(MistakeInput {
        mistake_id,
        item_id: m.item_id,
        item_kind: kind,
        subject,
        level,
        meaning,
        exercise_type: m.exercise_type,
        question,
        expected: m.expected,
        given: m.given,
        candidates,
    }))
}

/// Xếp việc AI phân tích nhóm lỗi và nguyên nhân của một câu sai (chạy ở nền).
pub fn enqueue_mistake(
    conn: &Connection,
    mistake_id: i64,
    now: DateTime<Utc>,
) -> Result<Option<i64>> {
    let Some(input) = mistake_input(conn, mistake_id)? else {
        return Ok(None);
    };
    let value = serde_json::to_value(&input)?;
    enqueue(
        conn,
        KIND_MISTAKE_ANALYSIS,
        &mistake_key(mistake_id),
        &value,
        now,
        false,
    )
    .map(Some)
}

fn contrast_side(conn: &Connection, id: i64) -> Result<Option<ContrastSide>> {
    Ok(grammar_content::brief(conn, id)?.map(|g| ContrastSide {
        id,
        pattern: g.pattern,
        meaning_en: g.meaning_en.unwrap_or_default(),
        explanation_vi: g.explanation_vi.map(|e| e.value),
    }))
}

/// Xếp việc soạn bài đối chiếu cho hai mẫu dễ nhầm (một việc cho mỗi cặp, không phân biệt thứ tự).
pub fn enqueue_contrast(
    conn: &Connection,
    a: i64,
    b: i64,
    now: DateTime<Utc>,
) -> Result<Option<i64>> {
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    let (Some(side_a), Some(side_b)) = (contrast_side(conn, lo)?, contrast_side(conn, hi)?) else {
        return Ok(None);
    };
    let value = serde_json::to_value(ContrastInput {
        a: side_a,
        b: side_b,
    })?;
    let key = format!("pair:{lo}:{hi}");
    // Lần trước kết thúc mà bỏ qua (liên kết bị thu hồi lúc đó, chưa lưu bài) thì cho chạy lại.
    let skipped_before: bool = conn
        .query_row(
            "SELECT json_extract(result, '$.skipped') IS NOT NULL FROM ai_job
             WHERE kind = ?1 AND schema_version = ?2 AND input_key = ?3 AND status = 'done'",
            params![
                KIND_GRAMMAR_CONTRAST,
                schema::version_of(KIND_GRAMMAR_CONTRAST),
                key
            ],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(false);
    enqueue(
        conn,
        KIND_GRAMMAR_CONTRAST,
        &key,
        &value,
        now,
        skipped_before,
    )
    .map(Some)
}

/// Xếp việc giảng lại một mẫu theo cách khác sau khi sai cùng một nhóm lỗi nhiều lần. Mỗi
/// (mẫu, nhóm lỗi) chỉ có một việc.
pub fn enqueue_reexplain(
    conn: &Connection,
    item_id: i64,
    category: &str,
    now: DateTime<Utc>,
) -> Result<Option<i64>> {
    let Some(g) = grammar_content::brief(conn, item_id)? else {
        return Ok(None);
    };
    let causes: Vec<String> = mistake::of_item(conn, item_id, 50)?
        .into_iter()
        .filter(|m| m.status == "analyzed" && m.category.as_deref() == Some(category))
        .filter_map(|m| m.cause)
        .take(REEXPLAIN_CAUSES)
        .collect();
    let input = ReexplainInput {
        item_id,
        pattern: g.pattern,
        level: g.level,
        meaning_en: g.meaning_en.unwrap_or_default(),
        explanation_vi: g.explanation_vi.map(|e| e.value).unwrap_or_default(),
        category: category.to_string(),
        category_label: assessment::category_label(category)
            .map(str::to_string)
            .unwrap_or_else(|| category.to_string()),
        causes,
    };
    let value = serde_json::to_value(&input)?;
    enqueue(
        conn,
        KIND_GRAMMAR_REEXPLAIN,
        &format!("item:{item_id}:{category}"),
        &value,
        now,
        false,
    )
    .map(Some)
}

// ---------------------------------------------------------------------------------------------
// Mốc 4: tài liệu và đọc hiểu

/// Số mẫu tối đa gửi kèm khi rút từ một đoạn.
pub const DOC_GRAMMAR_CANDIDATES: usize = 40;

/// Khoá việc rút từ một đoạn tài liệu.
pub fn doc_chunk_key(document_id: i64, chunk_id: i64) -> String {
    format!("doc:{document_id}:chunk:{chunk_id}")
}

/// Khoá việc soạn nội dung cho một mục theo một tài liệu.
pub fn doc_item_key(item_id: i64, document_id: i64) -> String {
    format!("item:{item_id}:doc:{document_id}")
}

/// Xếp việc rút từ và mẫu cho mọi đoạn của một tài liệu (mỗi đoạn một việc). Trả số việc.
pub fn enqueue_document(conn: &Connection, document_id: i64, now: DateTime<Utc>) -> Result<usize> {
    let mut n = 0;
    for c in document::chunks(conn, document_id)? {
        let grammar = grammar_content::candidates_in_text(conn, &c.text, DOC_GRAMMAR_CANDIDATES)?;
        let input = DocExtractInput {
            document_id,
            chunk_id: c.id,
            text: c.text,
            grammar,
        };
        enqueue(
            conn,
            KIND_DOC_EXTRACT,
            &doc_chunk_key(document_id, c.id),
            &serde_json::to_value(&input)?,
            now,
            false,
        )?;
        n += 1;
    }
    Ok(n)
}

/// Đầu vào soạn nội dung cho mục `item_id` theo tài liệu: chữ của mục và tối đa vài câu nguyên văn
/// của tài liệu có chứa mục (theo chữ viết, cách đọc, chữ AI chép từ tài liệu, lõi của mẫu).
/// `None` khi mục không phải từ hay mẫu, hoặc tài liệu không có câu nào chứa mục.
pub fn doc_item_input(
    conn: &Connection,
    item_id: i64,
    document_id: i64,
) -> Result<Option<DocItemInput>> {
    let mut needles: Vec<String> = document::candidates(conn, document_id)?
        .into_iter()
        .filter(|c| c.accepted_item_id == Some(item_id))
        .map(|c| c.surface)
        .collect();
    let (kind, written, reading, level, meanings_en, kanji) =
        match content::item_kind(conn, item_id)?.as_deref() {
            Some(content::KIND_WORD) => {
                let Some(w) = content::word_view(conn, item_id)? else {
                    return Ok(None);
                };
                needles.push(w.written.clone());
                let kanji = sentence::han_viet_hints(conn, &w.written)?
                    .into_iter()
                    .map(|(ch, han_viet)| schema::KanjiHint { ch, han_viet })
                    .collect();
                (
                    content::KIND_WORD,
                    w.written,
                    w.reading,
                    w.jlpt_level,
                    w.meanings,
                    kanji,
                )
            }
            Some(content::KIND_GRAMMAR) => {
                let Some(g) = grammar_content::brief(conn, item_id)? else {
                    return Ok(None);
                };
                let core = grammar_content::core_of(&g.pattern);
                if !core.is_empty() {
                    needles.push(core);
                }
                let meanings = g.meaning_en.into_iter().collect();
                (
                    content::KIND_GRAMMAR,
                    g.pattern,
                    String::new(),
                    g.level,
                    meanings,
                    Vec::new(),
                )
            }
            _ => return Ok(None),
        };
    let sentences: Vec<String> = document::sentences_with(conn, document_id, &needles, 50)?
        .into_iter()
        .filter(|s| s.chars().count() <= schema::MAX_DOC_SENTENCE_CHARS)
        .take(schema::DOC_CONTEXT_SENTENCES)
        .collect();
    if sentences.is_empty() {
        return Ok(None);
    }
    Ok(Some(DocItemInput {
        item_id,
        document_id,
        kind: kind.to_string(),
        written,
        reading,
        level,
        meanings_en,
        kanji,
        sentences,
    }))
}

/// Xếp việc soạn nghĩa, ví dụ (và bài tập với mẫu) cho mục lấy từ tài liệu. Không có câu tài liệu
/// nào chứa mục thì không xếp.
pub fn enqueue_doc_item(
    conn: &Connection,
    item_id: i64,
    document_id: i64,
    now: DateTime<Utc>,
) -> Result<Option<i64>> {
    let Some(input) = doc_item_input(conn, item_id, document_id)? else {
        return Ok(None);
    };
    enqueue(
        conn,
        KIND_DOC_ITEM_ENRICH,
        &doc_item_key(item_id, document_id),
        &serde_json::to_value(&input)?,
        now,
        false,
    )
    .map(Some)
}

/// Xếp việc soạn một bài đọc với khoá `key` (mỗi khoá một bài).
pub fn enqueue_reading(
    conn: &Connection,
    key: &str,
    input: &ReadingInput,
    now: DateTime<Utc>,
) -> Result<i64> {
    enqueue(
        conn,
        KIND_READING_PASSAGE,
        key,
        &serde_json::to_value(input)?,
        now,
        false,
    )
}

/// Xếp việc rà lộ trình hằng tuần (khoá `week:{thứ Hai}`). Đã có thì không xếp lại.
pub fn enqueue_plan_review(
    conn: &Connection,
    input: &schema::PlanReviewInput,
    now: DateTime<Utc>,
) -> Result<i64> {
    enqueue(
        conn,
        KIND_PLAN_REVIEW,
        &format!("week:{}", input.week_start),
        &serde_json::to_value(input)?,
        now,
        false,
    )
}

/// Xếp việc soạn đoạn bằng chứng tiến bộ với khoá `key` (`evidence:{thứ Hai}`).
pub fn enqueue_evidence(
    conn: &Connection,
    key: &str,
    input: &ReadingInput,
    now: DateTime<Utc>,
) -> Result<i64> {
    enqueue(
        conn,
        KIND_PROGRESS_EVIDENCE,
        key,
        &serde_json::to_value(input)?,
        now,
        false,
    )
}

/// Khoá đầu vào của mọi việc thuộc một loại (phiên bản khuôn hiện hành).
/// Việc đã xong gần nhất của `kind` (phiên bản hiện hành) có mã đầu vào bắt đầu bằng `key_prefix`:
/// (đầu vào, kết quả đã kiểm, lúc xong).
pub fn latest_done(
    conn: &Connection,
    kind: &str,
    key_prefix: &str,
) -> Result<Option<(String, String, String)>> {
    let version = schema::version_of(kind).unwrap_or(0);
    Ok(conn
        .query_row(
            "SELECT input, result, COALESCE(finished_at, updated_at) FROM ai_job
             WHERE kind = ?1 AND schema_version = ?2 AND status = 'done' AND result IS NOT NULL
               AND json_extract(result, '$.skipped') IS NULL
               AND substr(input_key, 1, length(?3)) = ?3
             ORDER BY COALESCE(finished_at, updated_at) DESC, id DESC LIMIT 1",
            params![kind, version, key_prefix],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?)
}

/// Mọi kết quả đã xong (khuôn hiện hành) có mã bắt đầu bằng `key_prefix`, cũ trước: (đầu vào, kết quả).
pub fn done_results(
    conn: &Connection,
    kind: &str,
    key_prefix: &str,
) -> Result<Vec<(String, String)>> {
    let version = schema::version_of(kind).unwrap_or(0);
    let mut stmt = conn.prepare_cached(
        "SELECT input, result FROM ai_job
         WHERE kind = ?1 AND schema_version = ?2 AND status = 'done' AND result IS NOT NULL
           AND substr(input_key, 1, length(?3)) = ?3
         ORDER BY COALESCE(finished_at, updated_at), id",
    )?;
    let rows = stmt.query_map(params![kind, version, key_prefix], |r| {
        Ok((r.get(0)?, r.get(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Đầu vào của việc đã hỏng hẳn (`failed`) có đúng mã này, ở khuôn hiện hành.
pub fn failed_input(conn: &Connection, kind: &str, input_key: &str) -> Result<Option<String>> {
    let version = schema::version_of(kind).unwrap_or(0);
    Ok(conn
        .query_row(
            "SELECT input FROM ai_job WHERE kind = ?1 AND schema_version = ?2 AND input_key = ?3
             AND status = 'failed'",
            params![kind, version, input_key],
            |r| r.get(0),
        )
        .optional()?)
}

pub fn job_keys(conn: &Connection, kind: &str) -> Result<std::collections::HashSet<String>> {
    let version = schema::version_of(kind).unwrap_or(0);
    let mut stmt =
        conn.prepare("SELECT input_key FROM ai_job WHERE kind = ?1 AND schema_version = ?2")?;
    let rows = stmt.query_map(params![kind, version], |r| r.get::<_, String>(0))?;
    let mut out = std::collections::HashSet::new();
    for row in rows {
        out.insert(row?);
    }
    Ok(out)
}

/// Trạng thái của việc mới nhất (khuôn hiện hành) thuộc `kind` có mã bắt đầu bằng `key_prefix`:
/// (`pending`, `running`, `done` hoặc `failed`; lần chạy trước có lỗi không). Việc lỗi còn chờ thử lại
/// thì vẫn là `pending` nhưng có lỗi. `None` khi chưa có việc nào.
pub fn latest_status(
    conn: &Connection,
    kind: &str,
    key_prefix: &str,
) -> Result<Option<(String, bool)>> {
    let version = schema::version_of(kind).unwrap_or(0);
    Ok(conn
        .query_row(
            "SELECT status, error IS NOT NULL FROM ai_job
             WHERE kind = ?1 AND schema_version = ?2 AND substr(input_key, 1, length(?3)) = ?3
             ORDER BY id DESC LIMIT 1",
            params![kind, version, key_prefix],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?)
}

/// Số việc thuộc một loại còn đang chờ hoặc đang chạy.
pub fn open_jobs(conn: &Connection, kind: &str) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM ai_job WHERE kind = ?1 AND status IN ('pending', 'running')",
        [kind],
        |r| r.get(0),
    )?)
}

/// Số việc soạn nội dung tiếng Việt cho từ, chữ Hán, mẫu (`word_enrich`, `kanji_enrich`,
/// `grammar_enrich`) còn đang chờ hoặc đang chạy: các mục «đang chuẩn bị trước».
pub fn open_enrich_jobs(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM ai_job
         WHERE kind IN ('word_enrich', 'kanji_enrich', 'grammar_enrich')
           AND status IN ('pending', 'running')",
        [],
        |r| r.get(0),
    )?)
}

/// Một việc theo (loại, khoá) với phiên bản khuôn hiện hành.
pub fn job_by_key(conn: &Connection, kind: &str, key: &str) -> Result<Option<JobBrief>> {
    let Some(version) = schema::version_of(kind) else {
        return Ok(None);
    };
    Ok(conn
        .query_row(
            &format!(
                "SELECT {JOB_COLUMNS} FROM ai_job
                 WHERE kind = ?1 AND schema_version = ?2 AND input_key = ?3"
            ),
            params![kind, version, key],
            read_job,
        )
        .optional()?)
}

/// Đầu vào đã lưu (JSON) của một việc theo (loại, khoá) với phiên bản khuôn hiện hành.
pub fn job_input(conn: &Connection, kind: &str, key: &str) -> Result<Option<String>> {
    let Some(version) = schema::version_of(kind) else {
        return Ok(None);
    };
    Ok(conn
        .query_row(
            "SELECT input FROM ai_job WHERE kind = ?1 AND schema_version = ?2 AND input_key = ?3",
            params![kind, version, key],
            |r| r.get(0),
        )
        .optional()?)
}

/// Việc rút từ của các đoạn một tài liệu, theo thứ tự đoạn.
pub fn document_jobs(conn: &Connection, document_id: i64) -> Result<Vec<JobBrief>> {
    let mut out = Vec::new();
    for c in document::chunks(conn, document_id)? {
        if let Some(j) = job_by_key(conn, KIND_DOC_EXTRACT, &doc_chunk_key(document_id, c.id))? {
            out.push(j);
        }
    }
    Ok(out)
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
            Some(content::KIND_GRAMMAR) => KIND_GRAMMAR_ENRICH,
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
    /// Việc lỗi cần sếp để ý: không tính loại việc có lời thay của code (`has_code_fallback`).
    pub attention: i64,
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
    out.attention = conn.query_row(
        "SELECT COUNT(*) FROM ai_job WHERE status = 'failed'
             AND kind NOT LIKE 'coach\\_%' ESCAPE '\\' AND kind NOT IN (?1, ?2)",
        [KIND_PATH_UNITS, KIND_UNIT_PLAN],
        |r| r.get(0),
    )?;
    Ok(out)
}

/// Trạng thái của việc AI.
pub const JOB_STATUSES: [&str; 4] = ["pending", "running", "done", "failed"];

/// Các việc gần nhất (mới cập nhật trước).
pub fn recent_jobs(conn: &Connection, limit: i64) -> Result<Vec<JobBrief>> {
    recent_jobs_with(conn, None, limit)
}

/// Các việc gần nhất, chỉ lấy việc có trạng thái `status` nếu có.
pub fn recent_jobs_with(
    conn: &Connection,
    status: Option<&str>,
    limit: i64,
) -> Result<Vec<JobBrief>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {JOB_COLUMNS} FROM ai_job WHERE ?1 IS NULL OR status = ?1
         ORDER BY updated_at DESC, id DESC LIMIT ?2"
    ))?;
    let rows = stmt.query_map(params![status, limit], read_job)?;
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
    input_key: String,
    input: String,
    attempts: i64,
    /// Lỗi lần chạy trước (đọc trước khi xoá lúc nhận việc): lần thử lại nói cho AI biết vì sao
    /// kết quả trước bị bỏ.
    prev_error: Option<String>,
    /// Model, effort đọc từ cài đặt lúc nhận việc.
    choice: settings::ModelChoice,
}

/// Nhận việc chờ tới lượt: chat với Coach trước, rồi nội dung của mục sắp học và lời Coach, rồi các
/// việc khác theo thứ tự xếp; đánh dấu đang chạy, xoá lỗi của lần gọi trước (để không hiện
/// lỗi cũ cạnh model, effort mới), tăng số lần thử và ghi model, effort
/// sẽ dùng (đọc cài đặt lúc này, nên đổi cài đặt có hiệu lực ngay với việc kế tiếp).
fn claim_next(conn: &Connection, now: DateTime<Utc>) -> Result<Option<Claimed>> {
    let now = db::ts(now);
    let soon = serde_json::to_string(&crate::memory::items_with_new_cards(conn)?)?;
    let job = conn
        .query_row(
            "SELECT id, kind, schema_version, input_key, input, attempts, error FROM ai_job
             WHERE status = 'pending' AND next_try_at <= ?1
             ORDER BY (kind LIKE 'coach_chat_%') DESC,
                      (kind LIKE 'coach_%' OR (input_key LIKE 'item:%'
                         AND CAST(substr(input_key, 6) AS INTEGER) IN
                             (SELECT value FROM json_each(?2)))) DESC,
                      next_try_at, id LIMIT 1",
            params![&now, &soon],
            |r| {
                Ok(Claimed {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    version: r.get(2)?,
                    input_key: r.get(3)?,
                    input: r.get(4)?,
                    attempts: r.get(5)?,
                    prev_error: r.get(6)?,
                    choice: settings::ModelChoice::default(),
                })
            },
        )
        .optional()?;
    let Some(mut job) = job else {
        return Ok(None);
    };
    job.attempts += 1;
    job.choice = settings::choice_for(conn, &job.kind)?;
    conn.execute(
        "UPDATE ai_job SET status = 'running', attempts = ?2, updated_at = ?3, model = ?4,
             reasoning = ?5, duration_ms = NULL, error = NULL,
             total_attempts = total_attempts + 1
         WHERE id = ?1",
        params![
            job.id,
            job.attempts,
            now,
            job.choice.model,
            job.choice.reasoning
        ],
    )?;
    Ok(Some(job))
}

/// Lời nhắc cho một việc loại `kind` với đầu vào JSON đã lưu. Dùng chung cho hàng đợi và cho
/// `ai_probe` (gọi thử model thật với bộ mẫu).
pub fn prompt_for(kind: &str, input: &str) -> Result<String, String> {
    Ok(match kind {
        KIND_WORD_ENRICH => prompt::word_enrich(&parse_input::<WordInput>(input)?),
        KIND_KANJI_ENRICH => prompt::kanji_enrich(&parse_input::<KanjiInput>(input)?),
        KIND_TOPIC_TAG => prompt::topic_tag(&parse_input::<TopicInput>(input)?),
        KIND_GRAMMAR_ENRICH => prompt::grammar_enrich(&parse_input::<GrammarInput>(input)?),
        KIND_GRAMMAR_EXERCISES => {
            prompt::grammar_exercises(&parse_input::<GrammarExercisesInput>(input)?)
        }
        KIND_MISTAKE_ANALYSIS => prompt::mistake_analysis(&parse_input::<MistakeInput>(input)?),
        KIND_GRAMMAR_CONTRAST => prompt::grammar_contrast(&parse_input::<ContrastInput>(input)?),
        KIND_GRAMMAR_REEXPLAIN => prompt::grammar_reexplain(&parse_input::<ReexplainInput>(input)?),
        KIND_GRAMMAR_GLOSS => gloss::prompt(&parse_input::<gloss::GlossInput>(input)?),
        KIND_WORD_GLOSS => word_gloss::prompt(&parse_input::<word_gloss::WordGlossInput>(input)?),
        KIND_GRAMMAR_LESSON => lesson_schema::prompt(&parse_input(input)?),
        KIND_GRAMMAR_GROUP => group_tag::prompt(&parse_input(input)?),
        KIND_DOC_EXTRACT => prompt::doc_extract(&parse_input::<DocExtractInput>(input)?),
        KIND_DOC_ITEM_ENRICH => prompt::doc_item_enrich(&parse_input::<DocItemInput>(input)?),
        KIND_READING_PASSAGE => prompt::reading_passage(&parse_input::<ReadingInput>(input)?),
        KIND_PLAN_REVIEW => prompt::plan_review(&parse_input::<schema::PlanReviewInput>(input)?),
        KIND_PROGRESS_EVIDENCE => prompt::progress_evidence(&parse_input::<ReadingInput>(input)?),
        KIND_COACH_SESSION => prompt::coach_session(&parse_input(input)?),
        KIND_COACH_WEEKLY => prompt::coach_weekly(&parse_input(input)?),
        KIND_COACH_GOAL => prompt::coach_goal(&parse_input(input)?),
        KIND_COACH_DAILY => prompt::coach_daily(&parse_input(input)?),
        KIND_COACH_PACE => prompt::coach_pace(&parse_input(input)?),
        KIND_PATH_UNITS => prompt::path_units(&parse_input(input)?),
        KIND_UNIT_PLAN => unit_plan_schema::prompt(&parse_input(input)?),
        KIND_COACH_CHAT_PLAN => chat_prompt::chat_plan(&parse_input(input)?),
        KIND_COACH_CHAT_ANSWER => chat_prompt::chat_answer(&parse_input(input)?),
        other => return Err(format!("loại việc AI lạ: {other}")),
    })
}

/// Chỉ kiểm khuôn một câu trả lời (không cần CSDL, không ghi gì): cùng phần kiểm của `schema` mà
/// hàng đợi dùng trước khi lưu. Phần kiểm cần CSDL (câu ví dụ chứa đúng từ, liên kết «dễ nhầm» còn
/// không, mục còn trong kho không) không chạy ở đây. Dùng cho `ai_probe`.
pub fn check_shape(kind: &str, input: &str, text: &str) -> Result<Value, String> {
    let value = schema::parse_json_object(text)?;
    fn out<T: Serialize>(v: T) -> Result<Value, String> {
        serde_json::to_value(v).map_err(|e| e.to_string())
    }
    match kind {
        KIND_WORD_ENRICH => out(schema::validate_word(&parse_input(input)?, value)?),
        KIND_KANJI_ENRICH => out(schema::validate_kanji(&parse_input(input)?, value)?),
        KIND_TOPIC_TAG => out(schema::validate_topics(&parse_input(input)?, value)?),
        KIND_GRAMMAR_ENRICH => out(schema::validate_grammar_enrich(
            &parse_input(input)?,
            value,
        )?),
        KIND_GRAMMAR_EXERCISES => {
            let i: GrammarExercisesInput = parse_input(input)?;
            out(schema::validate_grammar_exercises(&i.pattern, value)?)
        }
        KIND_MISTAKE_ANALYSIS => out(schema::validate_mistake(&parse_input(input)?, value)?),
        KIND_GRAMMAR_CONTRAST => out(schema::validate_contrast(&parse_input(input)?, value)?),
        KIND_GRAMMAR_REEXPLAIN => out(schema::validate_reexplain(&parse_input(input)?, value)?),
        KIND_GRAMMAR_GLOSS => out(gloss::validate(&parse_input(input)?, value)?),
        KIND_WORD_GLOSS => out(word_gloss::validate(&parse_input(input)?, value)?),
        KIND_GRAMMAR_LESSON => out(lesson_schema::validate(&parse_input(input)?, value)?),
        KIND_GRAMMAR_GROUP => out(group_tag::validate(&parse_input(input)?, value)?),
        KIND_DOC_EXTRACT => out(schema::validate_doc_extract(&parse_input(input)?, value)?),
        KIND_DOC_ITEM_ENRICH => out(schema::validate_doc_item(&parse_input(input)?, value)?),
        KIND_READING_PASSAGE => out(schema::validate_reading(&parse_input(input)?, value)?),
        KIND_PLAN_REVIEW => out(schema::validate_plan_review(&parse_input(input)?, value)?),
        KIND_PROGRESS_EVIDENCE => out(schema::validate_reading(&parse_input(input)?, value)?),
        KIND_COACH_SESSION => out(coach_schema::validate_session(&parse_input(input)?, value)?),
        KIND_COACH_WEEKLY => out(coach_schema::validate_weekly(&parse_input(input)?, value)?),
        KIND_COACH_GOAL => out(coach_schema::validate_goal(&parse_input(input)?, value)?),
        KIND_COACH_DAILY => out(coach_schema::validate_daily(&parse_input(input)?, value)?),
        KIND_COACH_PACE => out(coach_schema::validate_pace(&parse_input(input)?, value)?),
        KIND_PATH_UNITS => out(coach_schema::validate_units(&parse_input(input)?, value)?),
        KIND_UNIT_PLAN => out(unit_plan_schema::validate(&parse_input(input)?, value)?),
        KIND_COACH_CHAT_PLAN => out(chat_schema::validate_plan(&parse_input(input)?, value)?),
        KIND_COACH_CHAT_ANSWER => out(chat_schema::validate_answer(&parse_input(input)?, value)?),
        other => Err(format!("loại việc AI lạ: {other}")),
    }
}

fn build_request(job: &Claimed) -> Result<AiRequest, String> {
    if schema::version_of(&job.kind) != Some(job.version) {
        return Err(format!(
            "việc {} khuôn v{} không còn được hỗ trợ",
            job.kind, job.version
        ));
    }
    Ok(AiRequest {
        kind: job.kind.clone(),
        schema_version: job.version,
        prompt: with_retry_note(
            prompt_for(&job.kind, &job.input)?,
            job.prev_error.as_deref(),
        ),
        model: job.choice.model.clone(),
        reasoning: job.choice.reasoning.clone(),
    })
}

/// Số lần chạy tối đa của một việc chat (lần hai chỉ khi lần đầu sai khuôn).
const CHAT_MAX_ATTEMPTS: i64 = 2;

fn is_chat_kind(kind: &str) -> bool {
    kind == KIND_COACH_CHAT_PLAN || kind == KIND_COACH_CHAT_ANSWER
}

/// Tiền tố lỗi khi kết quả AI bị bỏ vì sai khuôn hay không qua phần kiểm.
const SHAPE_ERROR_PREFIX: &str = "kết quả sai khuôn, đã bỏ: ";

/// Lần thử lại sau khi kết quả trước bị bỏ vì sai khuôn: đính lý do vào lời nhắc để AI sửa đúng
/// chỗ đó, thay vì lặp lại y nguyên yêu cầu. Lỗi khác (codex-server tắt, quá giờ) thì giữ nguyên.
fn with_retry_note(prompt: String, prev_error: Option<&str>) -> String {
    match prev_error.and_then(|e| e.strip_prefix(SHAPE_ERROR_PREFIX)) {
        Some(reason) => prompt::with_retry_note(prompt, reason),
        None => prompt,
    }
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
            if let Err(e) = sentence::check_example_targets(conn, input.item_id, &checked.examples)?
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
        KIND_GRAMMAR_ENRICH => {
            let input: GrammarInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            if content::item_kind(conn, input.item_id)?.as_deref() != Some(content::KIND_GRAMMAR) {
                return Ok(Err(format!("không còn mẫu ngữ pháp {}", input.item_id)));
            }
            let checked = match schema::validate_grammar_enrich(&input, value) {
                Ok(c) => c,
                Err(e) => return Ok(Err(e)),
            };
            if let Err(e) = grammar_content::set_ai_recommended(
                conn,
                input.item_id,
                &checked.prerequisite_ids,
                now,
            )? {
                return Ok(Err(e));
            }
            // Nghĩa soạn theo ngữ cảnh tài liệu của sếp thắng nghĩa soạn chung.
            if !sentence::is_document_field(conn, input.item_id, content::FIELD_MEANINGS_VI)? {
                content::set_ai_field(
                    conn,
                    input.item_id,
                    content::FIELD_MEANINGS_VI,
                    &serde_json::to_string(&checked.meanings_vi)?,
                    now,
                )?;
            }
            content::set_ai_field(
                conn,
                input.item_id,
                content::FIELD_EXPLANATION_VI,
                &checked.explanation_vi,
                now,
            )?;
            Ok(Ok(serde_json::to_value(&checked)?))
        }
        KIND_GRAMMAR_EXERCISES => {
            let input: GrammarExercisesInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            if content::item_kind(conn, input.item_id)?.as_deref() != Some(content::KIND_GRAMMAR) {
                return Ok(Err(format!("không còn mẫu ngữ pháp {}", input.item_id)));
            }
            let payloads = match schema::validate_grammar_exercises(&input.pattern, value) {
                Ok(p) => p,
                Err(e) => return Ok(Err(e)),
            };
            // Soạn thêm (`keep`) thì giữ các bài đang dùng; soạn lại cả bộ thì bài cũ được thay.
            if input.keep.is_empty() {
                exercise::retire_ai_exercises(conn, input.item_id, PURPOSE_PRACTICE, None, now)?;
            }
            // Câu còn lại là câu sếp đã lưu đáp án: câu mới trùng đề thì bỏ, để một đề chỉ có một
            // bản chấm.
            let mut kept: Vec<String> = exercise::practice_exercises(conn, input.item_id)?
                .iter()
                .map(|r| r.payload.prompt_key())
                .collect();
            // Đề trùng bài đã bị gỡ vì sai đề cũng bỏ (Repair & Regression).
            kept.extend(exercise::issue_keys(conn, input.item_id)?);
            for p in payloads.iter().filter(|p| !kept.contains(&p.prompt_key())) {
                exercise::insert_exercise(
                    conn,
                    input.item_id,
                    PURPOSE_PRACTICE,
                    None,
                    p,
                    content::ORIGIN_AI,
                    now,
                )?;
            }
            // Bài cũ không có phản hồi (soạn trước khi khuôn đòi) nhường chỗ khi đã đủ bài có phản hồi.
            if explained_practice(conn, input.item_id)? >= MIN_ACTIVE_PRACTICE as usize {
                exercise::retire_unexplained(conn, input.item_id, now)?;
            }
            Ok(Ok(serde_json::to_value(&payloads)?))
        }
        KIND_MISTAKE_ANALYSIS => {
            let input: MistakeInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            let checked = match schema::validate_mistake(&input, value) {
                Ok(c) => c,
                Err(e) => return Ok(Err(e)),
            };
            // Lỗi đã phân tích rồi (viết lại theo khuôn mới): chỉ thay lời, không đếm thêm một lần sai.
            if mistake::rewrite_cause(conn, input.mistake_id, &checked.cause_vi)? {
                return Ok(Ok(serde_json::to_value(&checked)?));
            }
            let analysis = mistake::Analysis {
                category: checked.category.clone(),
                cause_vi: checked.cause_vi.clone(),
                confused_pattern_id: checked.confused_pattern_id,
            };
            mistake::apply_analysis(conn, input.mistake_id, &analysis, db::parse_ts(now)?)?;
            Ok(Ok(serde_json::to_value(&checked)?))
        }
        KIND_GRAMMAR_CONTRAST => {
            let input: ContrastInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            for id in [input.a.id, input.b.id] {
                if content::item_kind(conn, id)?.as_deref() != Some(content::KIND_GRAMMAR) {
                    return Ok(Err(format!("không còn mẫu ngữ pháp {id}")));
                }
            }
            let checked = match schema::validate_contrast(&input, value) {
                Ok(c) => c,
                Err(e) => return Ok(Err(e)),
            };
            // Căn cứ của việc này là liên kết «dễ nhầm»; đã bị thu hồi (lỗi gốc được tính là đúng,
            // hoặc sếp gỡ) thì không lưu bài đối chiếu.
            if !crate::content::has_link(conn, input.a.id, input.b.id, content::LINK_CONFUSABLE)? {
                let skipped = "hai mẫu không còn được nối “dễ nhầm”";
                return Ok(Ok(serde_json::json!({ "skipped": skipped })));
            }
            grammar_content::set_contrast_note(
                conn,
                input.a.id,
                input.b.id,
                &checked.explanation_vi,
                now,
            )?;
            exercise::retire_ai_exercises(
                conn,
                input.a.id,
                PURPOSE_CONTRAST,
                Some(input.b.id),
                now,
            )?;
            exercise::retire_ai_exercises(
                conn,
                input.b.id,
                PURPOSE_CONTRAST,
                Some(input.a.id),
                now,
            )?;
            for e in &checked.exercises {
                let other = if e.about_id == input.a.id {
                    input.b.id
                } else {
                    input.a.id
                };
                exercise::insert_exercise(
                    conn,
                    e.about_id,
                    PURPOSE_CONTRAST,
                    Some(other),
                    &e.exercise,
                    content::ORIGIN_AI,
                    now,
                )?;
            }
            Ok(Ok(serde_json::to_value(&checked)?))
        }
        KIND_GRAMMAR_REEXPLAIN => {
            let input: ReexplainInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            if content::item_kind(conn, input.item_id)?.as_deref() != Some(content::KIND_GRAMMAR) {
                return Ok(Err(format!("không còn mẫu ngữ pháp {}", input.item_id)));
            }
            let checked = match schema::validate_reexplain(&input, value) {
                Ok(c) => c,
                Err(e) => return Ok(Err(e)),
            };
            // Chỉ ghi vào trường riêng `explanation_alt`: không đụng giải thích gốc hay bản sếp sửa.
            content::set_ai_field(
                conn,
                input.item_id,
                content::FIELD_EXPLANATION_ALT,
                &checked.explanation_alt_vi,
                now,
            )?;
            Ok(Ok(serde_json::to_value(&checked)?))
        }
        KIND_GRAMMAR_LESSON => {
            let input: lesson_schema::LessonInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            if content::item_kind(conn, input.item_id)?.as_deref() != Some(content::KIND_GRAMMAR) {
                return Ok(Err(format!("không còn mẫu ngữ pháp {}", input.item_id)));
            }
            let checked = match lesson_schema::validate(&input, value) {
                Ok(c) => c,
                Err(e) => return Ok(Err(e)),
            };
            apply_lesson(conn, &input, &checked, now)?;
            // Nhật ký vòng đời bài giảng (bước 2: máy chủ ghi bài; phiên bản là `updated_at` của trường).
            tracing::info!(
                target: "lesson_trace",
                job_id = job.id,
                item_id = input.item_id,
                field = if input.avoid_skill.is_some() { "lesson_alt" } else { "lesson" },
                revision = now,
                "đã ghi bài giảng (chưa commit)"
            );
            Ok(Ok(serde_json::to_value(&checked)?))
        }
        KIND_GRAMMAR_GROUP => {
            let input: group_tag::GroupInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            let checked = match group_tag::validate(&input, value) {
                Ok(c) => c,
                Err(e) => return Ok(Err(e)),
            };
            group_tag::apply(conn, &checked, now)?;
            Ok(Ok(serde_json::to_value(&checked)?))
        }
        KIND_WORD_GLOSS => {
            let input: word_gloss::WordGlossInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            let checked = match word_gloss::validate(&input, value) {
                Ok(c) => c,
                Err(e) => return Ok(Err(e)),
            };
            word_gloss::apply(conn, &checked, now)?;
            Ok(Ok(serde_json::to_value(&checked)?))
        }
        KIND_GRAMMAR_GLOSS => {
            let input: gloss::GlossInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            let checked = match gloss::validate(&input, value) {
                Ok(c) => c,
                Err(e) => return Ok(Err(e)),
            };
            gloss::apply(conn, &checked, now)?;
            Ok(Ok(serde_json::to_value(&checked)?))
        }
        KIND_DOC_EXTRACT => {
            let input: DocExtractInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            if document::chunk_row(conn, input.chunk_id)?.is_none() {
                return Ok(Err(format!("không còn đoạn tài liệu {}", input.chunk_id)));
            }
            let checked = match schema::validate_doc_extract(&input, value) {
                Ok(c) => c,
                Err(e) => return Ok(Err(e)),
            };
            apply_doc_extract(conn, &input, &checked, now)?;
            Ok(Ok(serde_json::to_value(&checked)?))
        }
        KIND_DOC_ITEM_ENRICH => {
            let input: DocItemInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            if content::item_kind(conn, input.item_id)?.as_deref() != Some(input.kind.as_str()) {
                return Ok(Err(format!("không còn mục {}", input.item_id)));
            }
            let checked = match schema::validate_doc_item(&input, value) {
                Ok(c) => c,
                Err(e) => return Ok(Err(e)),
            };
            if let DocItemResult::Word { examples, .. } = &checked {
                if let Err(e) = sentence::check_example_targets(conn, input.item_id, examples)? {
                    return Ok(Err(e));
                }
            }
            apply_doc_item(conn, &input, &checked, now)?;
            Ok(Ok(serde_json::to_value(&checked)?))
        }
        KIND_READING_PASSAGE => {
            let input: ReadingInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            let checked = match schema::validate_reading(&input, value) {
                Ok(c) => c,
                Err(e) => return Ok(Err(e)),
            };
            let id = reading_content::insert_passage(
                conn,
                &reading_content::NewPassage {
                    source: &input.mode,
                    document_id: input.document_id,
                    title: &checked.title,
                    body: &checked.passage,
                    translation_vi: Some(&checked.translation_vi),
                    item_ids: &checked.item_ids,
                    input_key: &job.input_key,
                    questions: &checked.questions,
                },
                now,
            )?;
            reading_content::store_structure(conn, id, &checked.sentences, &checked.evidence)?;
            let mut out = serde_json::to_value(&checked)?;
            out["passage_id"] = Value::from(id);
            Ok(Ok(out))
        }
        KIND_PLAN_REVIEW => {
            let input: schema::PlanReviewInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            let checked = match schema::validate_plan_review(&input, value) {
                Ok(c) => c,
                Err(e) => return Ok(Err(e)),
            };
            // Chỉ lưu đề xuất (chờ sếp duyệt); không đổi mục tiêu hay lộ trình.
            crate::planner::review::record_proposal(conn, &input, &checked, now)?;
            Ok(Ok(serde_json::to_value(&checked)?))
        }
        KIND_PROGRESS_EVIDENCE => {
            let input: ReadingInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            if input.mode != reading_content::SOURCE_LEARNED {
                return Ok(Err("bằng chứng tiến bộ chỉ dùng bài “từ mục đã học”".into()));
            }
            // Cùng phần kiểm với bài đọc: đủ mọi mục đã gửi, đúng nguyên dạng, 2–3 câu hỏi.
            let checked = match schema::validate_reading(&input, value) {
                Ok(c) => c,
                Err(e) => return Ok(Err(e)),
            };
            let id = reading_content::insert_passage(
                conn,
                &reading_content::NewPassage {
                    source: reading_content::SOURCE_LEARNED,
                    document_id: None,
                    title: &checked.title,
                    body: &checked.passage,
                    translation_vi: Some(&checked.translation_vi),
                    item_ids: &checked.item_ids,
                    input_key: &job.input_key,
                    questions: &checked.questions,
                },
                now,
            )?;
            reading_content::store_structure(conn, id, &checked.sentences, &checked.evidence)?;
            let mut out = serde_json::to_value(&checked)?;
            out["passage_id"] = Value::from(id);
            Ok(Ok(out))
        }
        KIND_COACH_SESSION => {
            let input: coach_schema::SessionInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            let checked = match coach_schema::validate_session(&input, value) {
                Ok(c) => c,
                Err(e) => return Ok(Err(e)),
            };
            // Chỉ ghi các bảng `coach_*`; không đụng dữ liệu học.
            crate::coach::apply::session(conn, job.id, &input, &checked, now)?;
            Ok(Ok(serde_json::to_value(&checked)?))
        }
        KIND_COACH_WEEKLY => {
            let input: coach_schema::WeeklyInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            let checked = match coach_schema::validate_weekly(&input, value) {
                Ok(c) => c,
                Err(e) => return Ok(Err(e)),
            };
            crate::coach::apply::weekly(conn, job.id, &input, &checked, now)?;
            Ok(Ok(serde_json::to_value(&checked)?))
        }
        KIND_COACH_GOAL => {
            let input: coach_schema::GoalInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            let checked = match coach_schema::validate_goal(&input, value) {
                Ok(c) => c,
                Err(e) => return Ok(Err(e)),
            };
            crate::coach::apply::goal(conn, job.id, &input, &checked, now)?;
            Ok(Ok(serde_json::to_value(&checked)?))
        }
        KIND_COACH_DAILY => {
            let input: coach_schema::DailyInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            let checked = match coach_schema::validate_daily(&input, value) {
                Ok(c) => c,
                Err(e) => return Ok(Err(e)),
            };
            crate::coach::apply::daily(conn, job.id, &input, &checked, now)?;
            Ok(Ok(serde_json::to_value(&checked)?))
        }
        // Lời so sánh phương án: chỉ lưu kết quả đã kiểm vào chính việc này (đọc lại ở màn Lộ trình).
        KIND_COACH_PACE => {
            let input: coach_schema::PaceInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            match coach_schema::validate_pace(&input, value) {
                Ok(c) => Ok(Ok(serde_json::to_value(&c)?)),
                Err(e) => Ok(Err(e)),
            }
        }
        // Unit: chỉ lưu kết quả đã kiểm vào chính việc này; bộ xếp đọc lại (`planner::units`).
        KIND_PATH_UNITS => {
            let input: coach_schema::UnitsInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            match coach_schema::validate_units(&input, value) {
                Ok(c) => Ok(Ok(serde_json::to_value(&c)?)),
                Err(e) => Ok(Err(e)),
            }
        }
        // Kế hoạch dạy của Unit: lưu phiên bản mới ở bảng `unit_plan` (giữ phần sếp sửa tay).
        KIND_UNIT_PLAN => {
            let input: unit_plan_schema::UnitPlanInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            let plan = match unit_plan_schema::validate(&input, value) {
                Ok(p) => p,
                Err(e) => return Ok(Err(e)),
            };
            let stored = crate::planner::unit_plan::on_job_done(
                conn,
                job.id,
                &input,
                &plan,
                Some(&job.choice.model),
                db::parse_ts(now)?,
            )?;
            Ok(Ok(serde_json::to_value(&stored.plan)?))
        }
        // Chat với Coach, bước một: công cụ AI chọn đã kiểm; code chạy công cụ (chỉ đọc) rồi xếp việc
        // viết lời đáp.
        KIND_COACH_CHAT_PLAN => {
            let input: chat_schema::PlanInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            let plan = match chat_schema::validate_plan(&input, value) {
                Ok(p) => p,
                Err(e) => return Ok(Err(e)),
            };
            let at = db::parse_ts(now)?;
            crate::coach::chat::on_plan(conn, &input, &plan, at, crate::planner::local_day(at))?;
            Ok(Ok(serde_json::to_value(&plan)?))
        }
        // Chat với Coach, bước hai: lời đáp đã kiểm (hoặc xin thêm công cụ một lần).
        KIND_COACH_CHAT_ANSWER => {
            let input: chat_schema::AnswerInput = match parse_input(&job.input) {
                Ok(i) => i,
                Err(e) => return Ok(Err(e)),
            };
            let res = match chat_schema::validate_answer(&input, value) {
                Ok(r) => r,
                Err(e) => return Ok(Err(e)),
            };
            let stored = serde_json::to_value(&res)?;
            let at = db::parse_ts(now)?;
            crate::coach::chat::on_answer(
                conn,
                &input,
                res,
                job.id,
                at,
                crate::planner::local_day(at),
            )?;
            Ok(Ok(stored))
        }
        other => Ok(Err(format!("loại việc AI lạ: {other}"))),
    }
}

/// Ghi ứng viên của một đoạn: app tự đối chiếu từng từ với bảng tra JMdict (AI không quyết «có
/// trong từ điển»), mẫu thì theo danh sách đã gửi.
fn apply_doc_extract(
    conn: &Connection,
    input: &DocExtractInput,
    result: &schema::DocExtractResult,
    now: &str,
) -> Result<()> {
    for w in &result.words {
        let (status, dict) = match dictionary::lookup(conn, &w.written, &w.reading)? {
            dictionary::Lookup::Match(f) => (document::STATUS_MATCH, Some(f)),
            dictionary::Lookup::ReadingMismatch(f) => (document::STATUS_READING_MISMATCH, Some(f)),
            dictionary::Lookup::NotFound => (document::STATUS_NOT_FOUND, None),
        };
        document::insert_candidate(
            conn,
            &document::NewCandidate {
                document_id: input.document_id,
                chunk_id: input.chunk_id,
                kind: document::CANDIDATE_WORD,
                ai_key: format!("{}|{}", w.written, w.reading),
                surface: w.surface.clone(),
                ai_written: Some(w.written.clone()),
                ai_reading: Some(w.reading.clone()),
                dict_status: status,
                dict,
                grammar_id: None,
            },
            now,
        )?;
    }
    for id in &result.grammar_ids {
        let Some(c) = input.grammar.iter().find(|c| c.id == *id) else {
            continue;
        };
        document::insert_candidate(
            conn,
            &document::NewCandidate {
                document_id: input.document_id,
                chunk_id: input.chunk_id,
                kind: document::CANDIDATE_GRAMMAR,
                ai_key: c.pattern.clone(),
                surface: grammar_content::core_of(&c.pattern),
                ai_written: None,
                ai_reading: None,
                dict_status: document::STATUS_LISTED,
                dict: None,
                grammar_id: Some(c.id),
            },
            now,
        )?;
    }
    for p in &result.grammar_unlisted {
        document::insert_candidate(
            conn,
            &document::NewCandidate {
                document_id: input.document_id,
                chunk_id: input.chunk_id,
                kind: document::CANDIDATE_GRAMMAR,
                ai_key: p.clone(),
                surface: p.clone(),
                ai_written: None,
                ai_reading: None,
                dict_status: document::STATUS_UNLISTED,
                dict: None,
                grammar_id: None,
            },
            now,
        )?;
    }
    Ok(())
}

/// Ghi nội dung soạn theo tài liệu: nghĩa (nguồn `document`, không đè bản sửa tay hay dữ liệu gốc),
/// câu ví dụ (đánh dấu nguồn `document` để việc soạn chung của mục không gỡ), bài tập của mẫu.
fn apply_doc_item(
    conn: &Connection,
    input: &DocItemInput,
    result: &DocItemResult,
    now: &str,
) -> Result<()> {
    match result {
        DocItemResult::Word {
            meanings_vi,
            examples,
        } => {
            content::set_ai_field_from(
                conn,
                input.item_id,
                content::FIELD_MEANINGS_VI,
                &serde_json::to_string(meanings_vi)?,
                sentence::SOURCE_DOCUMENT,
                now,
            )?;
            for (i, ex) in examples.iter().enumerate() {
                let (sid, _) = sentence::save_example(conn, input.item_id, i as i64 - 10, ex, now)?;
                sentence::mark_document_sentence(conn, sid, now)?;
            }
        }
        DocItemResult::Grammar {
            meanings_vi,
            examples,
            exercises,
        } => {
            content::set_ai_field_from(
                conn,
                input.item_id,
                content::FIELD_MEANINGS_VI,
                &serde_json::to_string(meanings_vi)?,
                sentence::SOURCE_DOCUMENT,
                now,
            )?;
            for (i, ex) in examples.iter().enumerate() {
                sentence::save_plain_example(
                    conn,
                    input.item_id,
                    i as i64,
                    &ex.ja,
                    ex.reading.as_deref(),
                    &ex.vi,
                    now,
                )?;
            }
            for p in exercises {
                exercise::insert_document_exercise(conn, input.item_id, input.document_id, p, now)?;
            }
        }
    }
    Ok(())
}

fn record_failure(
    conn: &Connection,
    job: &Claimed,
    error: &str,
    duration_ms: Option<i64>,
    now: DateTime<Utc>,
) -> Result<RunOutcome> {
    // Chat: sếp đang chờ, nên chỉ thử lại ngay một lần khi kết quả sai khuôn; lỗi khác hoặc sai lần
    // nữa thì dừng và để code trả lời thay.
    // Việc khác: kết quả sai khuôn thì cho AI sửa một lần (lời nhắc kèm đúng chỗ sai); sai tiếp thì
    // dừng, code dùng lời thay. Lỗi kết nối thì thử lại thưa dần tới `MAX_ATTEMPTS`.
    let chat = is_chat_kind(&job.kind);
    let shape = error.starts_with(SHAPE_ERROR_PREFIX);
    let shape_again = shape
        && job.attempts >= 2
        && job
            .prev_error
            .as_deref()
            .is_some_and(|e| e.starts_with(SHAPE_ERROR_PREFIX));
    let will_retry = if chat {
        shape && job.attempts < CHAT_MAX_ATTEMPTS
    } else {
        !shape_again && job.attempts < MAX_ATTEMPTS
    };
    let status = if will_retry { "pending" } else { "failed" };
    let next = if chat {
        now
    } else if shape {
        now + chrono::Duration::seconds(SHAPE_RETRY_SECS)
    } else {
        now + retry_delay(job.attempts)
    };
    let error: String = error.chars().take(2000).collect();
    conn.execute(
        "UPDATE ai_job SET status = ?2, error = ?3, next_try_at = ?4, updated_at = ?5,
             duration_ms = ?6
         WHERE id = ?1",
        params![
            job.id,
            status,
            error,
            db::ts(next),
            db::ts(now),
            duration_ms
        ],
    )?;
    tracing::warn!(
        "việc AI {} ({}) lỗi lần {}: {error}",
        job.id,
        job.kind,
        job.attempts
    );
    if chat && !will_retry {
        crate::coach::chat::on_failure(
            conn,
            &job.input_key,
            &error,
            now,
            crate::planner::local_day(now),
        )?;
    }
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
    duration_ms: Option<i64>,
    now: DateTime<Utc>,
) -> Result<RunOutcome> {
    let text = match reply {
        Ok(t) => t,
        Err(e) => return record_failure(conn, job, &format!("{e:#}"), duration_ms, now),
    };
    let tx = conn.transaction()?;
    let now_s = db::ts(now);
    let applied = match apply_result(&tx, job, &text, &now_s) {
        Ok(a) => a,
        Err(e) => {
            drop(tx);
            return record_failure(
                conn,
                job,
                &format!("ghi kết quả lỗi: {e:#}"),
                duration_ms,
                now,
            );
        }
    };
    match applied {
        Ok(result) => {
            tx.execute(
                "UPDATE ai_job SET status = 'done', result = ?2, error = NULL, updated_at = ?3,
                     finished_at = ?3, duration_ms = ?4
                 WHERE id = ?1",
                params![job.id, result.to_string(), now_s, duration_ms],
            )?;
            tx.commit()?;
            if job.kind.starts_with("grammar_") {
                // Nhật ký vòng đời bài giảng (bước 1: việc xong và đã commit; sau dòng này GET mới thấy).
                tracing::info!(
                    target: "lesson_trace",
                    job_id = job.id,
                    kind = %job.kind,
                    key = %job.input_key,
                    completed_at = %now_s,
                    "việc AI xong, đã commit"
                );
            }
            // Unit vừa được nhóm, hoặc kế hoạch của một Unit vừa xong: chuẩn bị kế hoạch dạy cho Unit
            // đang học rồi Unit kế tiếp (mỗi lần một việc).
            if job.kind == KIND_PATH_UNITS || job.kind == KIND_UNIT_PLAN {
                if let Err(e) = crate::planner::unit_plan::maybe_enqueue(conn, now) {
                    tracing::warn!("không xếp được việc soạn kế hoạch dạy Unit: {e:#}");
                }
            }
            Ok(RunOutcome::Done { job_id: job.id })
        }
        Err(e) => {
            drop(tx); // huỷ mọi thứ đã ghi dở
            record_failure(
                conn,
                job,
                &format!("{SHAPE_ERROR_PREFIX}{e}"),
                duration_ms,
                now,
            )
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
    let (reply, duration_ms) = match build_request(&job) {
        Ok(req) => {
            let started = Instant::now();
            let reply = client.complete(&req).await;
            let ms = i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX);
            (reply, Some(ms))
        }
        Err(e) => (Err(anyhow!(e)), None),
    };
    let db = db.clone();
    let out = tokio::task::spawn_blocking(move || {
        let mut guard = lock(&db)?;
        finish(&mut guard, &job, reply, duration_ms, now)
    })
    .await??;
    Ok(Some(out))
}

/// Xếp một lô dịch soạn sẵn ([`word_gloss::enqueue_basics`]). `true` khi vừa xếp được.
async fn pretranslate(db: &Arc<Mutex<Connection>>) -> Result<bool> {
    let db = db.clone();
    tokio::task::spawn_blocking(move || {
        let guard = lock(&db)?;
        Ok(word_gloss::enqueue_basics(&guard, Utc::now())? > 0)
    })
    .await?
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
                // Hết việc: tranh thủ dịch nhanh nghĩa từ của cấp cơ bản, mỗi lần một lô.
                Ok(None) => match pretranslate(&db).await {
                    Ok(true) => continue,
                    Ok(false) => {}
                    Err(e) => tracing::warn!("không xếp được lô dịch nghĩa soạn sẵn: {e:#}"),
                },
                Err(e) => tracing::error!("tác vụ AI nền lỗi: {e:#}"),
            }
            tokio::select! {
                _ = handle.notify.notified() => {}
                _ = tokio::time::sleep(IDLE_POLL) => {}
            }
        }
    })
}
