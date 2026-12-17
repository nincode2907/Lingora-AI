//! Đọc và ghi các bảng `coach_insight`, `coach_brief`, `coach_report`, `coach_memory`.
//!
//! Chữ (nhận định, thẻ, báo cáo) do AI soạn và đã qua kiểm khuôn; căn cứ (`evidence`) luôn do code
//! lấy từ số liệu đã tính, lưu cùng dòng.

use anyhow::Result;
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;

use super::{quality, Context, EvidenceItem};
use crate::content::grammar;
use crate::db;

/// Nguồn gốc của một lời Coach: việc AI nào, trên ngữ cảnh nào, lời nhắc phiên bản nào, model và mức
/// effort nào. Lời do code soạn không được lưu (soạn lại mỗi lần đọc), nên chỉ lời AI có nguồn gốc.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Provenance {
    pub job_id: Option<i64>,
    pub context: Option<String>,
    pub prompt_version: Option<i64>,
    pub model: Option<String>,
    pub reasoning: Option<String>,
}

/// Nguồn gốc của kết quả việc `job_id` (model và effort đọc từ dòng `ai_job`).
pub fn provenance(
    conn: &Connection,
    job_id: i64,
    context: &Context,
    prompt_version: i64,
) -> Result<Provenance> {
    let (model, reasoning): (Option<String>, Option<String>) = conn
        .query_row(
            "SELECT model, reasoning FROM ai_job WHERE id = ?1",
            [job_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .unwrap_or((None, None));
    Ok(Provenance {
        job_id: Some(job_id),
        context: Some(context.version()),
        prompt_version: Some(prompt_version),
        model,
        reasoning,
    })
}

fn evidence_json(items: &[EvidenceItem]) -> String {
    serde_json::to_string(items).unwrap_or_else(|_| "[]".to_string())
}

fn parse_json(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or(Value::Null)
}

/// Lời đã lưu viết trước khi tên mẫu gửi AI được Việt hoá còn khoá gốc có ghi chú tiếng Anh
/// (`〜に（frequency）`): thay bằng tên Việt hoá lúc hiện, không sửa bản đã lưu.
fn localize_value(keys: &[(String, String)], v: &mut Value) {
    match v {
        Value::String(s) => *s = grammar::localize_with(keys, s),
        Value::Array(a) => a.iter_mut().for_each(|x| localize_value(keys, x)),
        Value::Object(o) => o.values_mut().for_each(|x| localize_value(keys, x)),
        _ => {}
    }
}

fn localize_brief(conn: &Connection, b: Option<StoredBrief>) -> Result<Option<StoredBrief>> {
    let Some(mut b) = b else { return Ok(None) };
    let keys = grammar::english_noted_keys(conn)?;
    b.title = grammar::localize_with(&keys, &b.title);
    b.message = grammar::localize_with(&keys, &b.message);
    localize_value(&keys, &mut b.evidence);
    if let Some(l) = b.layers.as_mut() {
        localize_value(&keys, l);
    }
    Ok(Some(b))
}

// ---------------------------------------------------------------------------------------------
// Nhận định

pub const INSIGHT_KINDS: [&str; 5] = ["strength", "weakness", "habit", "method", "progress"];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InsightView {
    pub id: i64,
    pub kind: String,
    pub text: String,
    pub evidence: Value,
    pub event: String,
    pub created_at: String,
    pub unseen: bool,
}

/// Một nhận định mới: loại, chữ (AI), căn cứ (code) và mã sự kiện, mục học liên quan.
pub struct NewInsight<'a> {
    pub kind: &'a str,
    pub text: &'a str,
    pub evidence: &'a [EvidenceItem],
    pub evidence_keys: &'a [String],
    pub evidence_ids: &'a [i64],
    pub event: &'a str,
}

pub fn insert_insight(
    conn: &Connection,
    i: &NewInsight<'_>,
    prov: &Provenance,
    now: &str,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO coach_insight (kind, text, evidence, event, job_id, created_at, evidence_keys,
                                    evidence_ids, context, prompt_version, model, reasoning)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            i.kind,
            i.text,
            evidence_json(i.evidence),
            i.event,
            prov.job_id,
            now,
            serde_json::to_string(i.evidence_keys)?,
            serde_json::to_string(i.evidence_ids)?,
            prov.context,
            prov.prompt_version,
            prov.model,
            prov.reasoning
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Ngày mà một nhận định nói tới: ngày của buổi học (ngữ cảnh lúc xếp việc), vì việc AI có thể chạy xong
/// ở hôm sau; nhận định cũ không có ngữ cảnh thì lấy ngày viết.
fn insight_day(context: Option<String>, created_at: &str) -> Option<NaiveDate> {
    context
        .as_deref()
        .and_then(|c| c.split('|').next())
        .and_then(|d| d.parse().ok())
        .or_else(|| db::parse_ts(created_at).ok().map(crate::planner::local_day))
}

/// Như [`quality::dated`] cho mọi chữ trong JSON căn cứ.
fn date_value(v: &mut Value, day: Option<NaiveDate>) {
    let Some(day) = day else { return };
    match v {
        Value::String(s) => *s = quality::dated(s, day),
        Value::Array(a) => a.iter_mut().for_each(|x| date_value(x, Some(day))),
        Value::Object(o) => o.values_mut().for_each(|x| date_value(x, Some(day))),
        _ => {}
    }
}

pub fn list_insights(conn: &Connection, limit: i64) -> Result<Vec<InsightView>> {
    let mut stmt = conn.prepare(
        "SELECT id, kind, text, evidence, event, created_at, seen_at IS NULL, context
         FROM coach_insight WHERE invalidated_at IS NULL
         ORDER BY created_at DESC, id DESC LIMIT ?1",
    )?;
    let keys = grammar::english_noted_keys(conn)?;
    let rows = stmt.query_map([limit], |r| {
        let evidence: String = r.get(3)?;
        let mut evidence = parse_json(&evidence);
        localize_value(&keys, &mut evidence);
        let day = insight_day(r.get::<_, Option<String>>(7)?, &r.get::<_, String>(5)?);
        date_value(&mut evidence, day);
        let text = grammar::localize_with(&keys, &r.get::<_, String>(2)?);
        Ok(InsightView {
            id: r.get(0)?,
            kind: r.get(1)?,
            text: day.map_or(text.clone(), |d| quality::dated(&text, d)),
            evidence,
            event: r.get(4)?,
            created_at: r.get(5)?,
            unseen: r.get(6)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Đánh dấu mọi nhận định là đã xem. Trả số dòng vừa đổi.
pub fn mark_all_seen(conn: &Connection, now: DateTime<Utc>) -> Result<usize> {
    Ok(conn.execute(
        "UPDATE coach_insight SET seen_at = ?1 WHERE seen_at IS NULL",
        [db::ts(now)],
    )?)
}

pub fn unseen_count(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM coach_insight WHERE seen_at IS NULL AND invalidated_at IS NULL",
        [],
        |r| r.get(0),
    )?)
}

/// Chữ của các nhận định gần đây (để lời nhắc không bắt AI lặp lại và để bỏ nhận định trùng).
pub fn recent_insight_texts(conn: &Connection, limit: i64) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT text, context, created_at FROM coach_insight WHERE invalidated_at IS NULL
             ORDER BY created_at DESC, id DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map([limit], |r| {
        let text: String = r.get(0)?;
        let day = insight_day(r.get(1)?, &r.get::<_, String>(2)?);
        Ok(day.map_or(text.clone(), |d| quality::dated(&text, d)))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Cho hết hiệu lực các nhận định viết từ lúc `answered_at` trở đi có căn cứ là mục `item_id`: lượt trả
/// lời lúc đó vừa bị vô hiệu (bài sai đề), nên con số làm căn cứ không còn đúng. Dòng gốc giữ nguyên, ghi
/// thời điểm và lý do. Nhận định chỉ dựa trên số tổng (không gắn mục) giữ nguyên: đó là số liệu lúc viết.
/// Trả số nhận định vừa hết hiệu lực.
pub fn invalidate_insights_about(
    conn: &Connection,
    item_id: i64,
    answered_at: DateTime<Utc>,
    reason: &str,
    now: DateTime<Utc>,
) -> Result<usize> {
    Ok(conn.execute(
        "UPDATE coach_insight SET invalidated_at = ?3, invalidated_reason = ?4
         WHERE invalidated_at IS NULL AND created_at >= ?2
           AND evidence_ids IS NOT NULL
           AND EXISTS (SELECT 1 FROM json_each(evidence_ids) WHERE value = ?1)",
        params![item_id, db::ts(answered_at), db::ts(now), reason],
    )?)
}

// ---------------------------------------------------------------------------------------------
// Thẻ «Hôm nay»

#[derive(Debug, Clone, PartialEq)]
pub struct StoredBrief {
    pub title: String,
    /// Chữ ghép của các lớp (thẻ cũ: cả lời).
    pub message: String,
    pub evidence: Value,
    pub generated_at: DateTime<Utc>,
    /// Ngày mà thẻ dành cho; thẻ cũ (trước khi tách lớp) không có.
    pub day: Option<NaiveDate>,
    /// `{"insight": …, "strategy": …}`; thẻ cũ không có.
    pub layers: Option<Value>,
    /// Phiên bản ngữ cảnh lúc xếp việc.
    pub context: Option<String>,
    pub model: Option<String>,
    pub reasoning: Option<String>,
    pub prompt_version: Option<i64>,
}

/// Một thẻ «Hôm nay» do AI viết.
pub struct NewBrief<'a> {
    pub title: &'a str,
    pub message: &'a str,
    pub evidence: &'a [EvidenceItem],
    pub day: NaiveDate,
    pub layers: &'a Value,
}

pub fn save_brief(
    conn: &Connection,
    b: &NewBrief<'_>,
    prov: &Provenance,
    now: &str,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO coach_brief (title, message, evidence, action, job_id, generated_at, day, layers,
                                  context, prompt_version, model, reasoning)
         VALUES (?1, ?2, ?3, NULL, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            b.title,
            b.message,
            evidence_json(b.evidence),
            prov.job_id,
            now,
            b.day.to_string(),
            b.layers.to_string(),
            prov.context,
            prov.prompt_version,
            prov.model,
            prov.reasoning
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

const BRIEF_COLS: &str = "title, message, evidence, generated_at, day, layers, context, model,
                          reasoning, prompt_version";

fn brief_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<StoredBrief> {
    let evidence: String = r.get(2)?;
    let day: Option<String> = r.get(4)?;
    let layers: Option<String> = r.get(5)?;
    Ok(StoredBrief {
        title: r.get(0)?,
        message: r.get(1)?,
        evidence: parse_json(&evidence),
        generated_at: db::ts_col(r, 3)?,
        day: day.and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok()),
        layers: layers.map(|l| parse_json(&l)),
        context: r.get(6)?,
        model: r.get(7)?,
        reasoning: r.get(8)?,
        prompt_version: r.get(9)?,
    })
}

pub fn latest_brief(conn: &Connection) -> Result<Option<StoredBrief>> {
    let b = conn
        .query_row(
            &format!("SELECT {BRIEF_COLS} FROM coach_brief ORDER BY id DESC LIMIT 1"),
            [],
            brief_row,
        )
        .optional()?;
    localize_brief(conn, b)
}

/// Thẻ AI mới nhất viết trước `before` (để hiện «nhận xét sau buổi gần nhất» của ngày trước).
pub fn latest_brief_before(
    conn: &Connection,
    before: DateTime<Utc>,
) -> Result<Option<StoredBrief>> {
    let b = conn
        .query_row(
            &format!(
                "SELECT {BRIEF_COLS} FROM coach_brief WHERE generated_at < ?1
                 ORDER BY generated_at DESC, id DESC LIMIT 1"
            ),
            [db::ts(before)],
            brief_row,
        )
        .optional()?;
    localize_brief(conn, b)
}

// ---------------------------------------------------------------------------------------------
// Tổng kết tuần

pub struct NewReport<'a> {
    pub week_start: &'a str,
    pub headline: &'a str,
    pub metrics: &'a Value,
    pub wins: &'a [String],
    pub focus: &'a [String],
    pub strategy: &'a str,
    pub review_of_previous: Option<&'a Value>,
    pub evidence: &'a [EvidenceItem],
    pub job_id: Option<i64>,
}

/// Lưu báo cáo của một tuần; tuần đã có báo cáo thì giữ bản cũ (trả `false`).
pub fn save_report(conn: &Connection, r: &NewReport<'_>, now: &str) -> Result<bool> {
    let n = conn.execute(
        "INSERT INTO coach_report (week_start, headline, metrics, wins, focus, strategy,
                                   review_of_previous, evidence, job_id, generated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT (week_start) DO NOTHING",
        params![
            r.week_start,
            r.headline,
            r.metrics.to_string(),
            serde_json::to_string(r.wins)?,
            serde_json::to_string(r.focus)?,
            r.strategy,
            r.review_of_previous.map(Value::to_string),
            evidence_json(r.evidence),
            r.job_id,
            now
        ],
    )?;
    Ok(n > 0)
}

/// Báo cáo mới nhất (tuần gần nhất) theo dạng API.
pub fn latest_report(conn: &Connection) -> Result<Option<Value>> {
    Ok(conn
        .query_row(
            "SELECT week_start, headline, metrics, wins, focus, strategy, review_of_previous,
                    evidence, generated_at
             FROM coach_report ORDER BY week_start DESC LIMIT 1",
            [],
            |r| {
                let metrics: String = r.get(2)?;
                let wins: String = r.get(3)?;
                let focus: String = r.get(4)?;
                let review: Option<String> = r.get(6)?;
                let evidence: String = r.get(7)?;
                Ok(serde_json::json!({
                    "week_start": r.get::<_, String>(0)?,
                    "headline": r.get::<_, String>(1)?,
                    "metrics": parse_json(&metrics),
                    "wins": parse_json(&wins),
                    "focus": parse_json(&focus),
                    "strategy": r.get::<_, String>(5)?,
                    "review_of_previous": review.map(|v| parse_json(&v)).unwrap_or(Value::Null),
                    "evidence": parse_json(&evidence),
                    "generated_at": r.get::<_, String>(8)?,
                }))
            },
        )
        .optional()?)
}

pub fn report_exists(conn: &Connection, week_start: &str) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM coach_report WHERE week_start = ?1)",
        [week_start],
        |r| r.get(0),
    )?)
}

// ---------------------------------------------------------------------------------------------
// Trí nhớ về người học

pub fn save_memory(
    conn: &Connection,
    goal_id: Option<i64>,
    profile: &Value,
    job_id: Option<i64>,
    now: &str,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO coach_memory (goal_id, profile, job_id, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![goal_id, profile.to_string(), job_id, now],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Hồ sơ đã lưu mới nhất và lúc lưu.
pub fn latest_memory(conn: &Connection) -> Result<Option<(Value, String)>> {
    Ok(conn
        .query_row(
            "SELECT profile, created_at FROM coach_memory ORDER BY id DESC LIMIT 1",
            [],
            |r| {
                let p: String = r.get(0)?;
                Ok((parse_json(&p), r.get::<_, String>(1)?))
            },
        )
        .optional()?)
}

// ---------------------------------------------------------------------------------------------
// Việc AI của Coach

/// Có việc Coach đang chạy, hoặc đang chờ tới lượt chạy lần đầu (chưa lỗi lần nào) — «đang phân tích».
pub fn analyzing(conn: &Connection) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM ai_job WHERE kind LIKE 'coach\\_%' ESCAPE '\\'
                          AND (status = 'running' OR (status = 'pending' AND error IS NULL)))",
        [],
        |r| r.get(0),
    )?)
}

/// Việc Coach gần đây không chạy được: đã dừng ở «lỗi», hoặc đã thử lại từ 2 lần trở lên trong
/// `since` (codex-server tắt hay trả sai khuôn nhiều lần).
pub fn recent_failures(conn: &Connection, since: DateTime<Utc>) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM ai_job WHERE kind LIKE 'coach\\_%' ESCAPE '\\'
                          AND updated_at >= ?1
                          AND (status = 'failed' OR (status = 'pending' AND error IS NOT NULL
                                                     AND attempts >= 2)))",
        [db::ts(since)],
        |r| r.get(0),
    )?)
}
