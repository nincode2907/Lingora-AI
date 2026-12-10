//! Đọc và ghi các bảng `coach_insight`, `coach_brief`, `coach_report`, `coach_memory`.
//!
//! Chữ (nhận định, thẻ, báo cáo) do AI soạn và đã qua kiểm khuôn; căn cứ (`evidence`) luôn do code
//! lấy từ số liệu đã tính, lưu cùng dòng.

use anyhow::Result;
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;

use super::EvidenceItem;
use crate::db;

fn evidence_json(items: &[EvidenceItem]) -> String {
    serde_json::to_string(items).unwrap_or_else(|_| "[]".to_string())
}

fn parse_json(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or(Value::Null)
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

pub fn insert_insight(
    conn: &Connection,
    kind: &str,
    text: &str,
    evidence: &[EvidenceItem],
    event: &str,
    job_id: Option<i64>,
    now: &str,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO coach_insight (kind, text, evidence, event, job_id, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![kind, text, evidence_json(evidence), event, job_id, now],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn list_insights(conn: &Connection, limit: i64) -> Result<Vec<InsightView>> {
    let mut stmt = conn.prepare(
        "SELECT id, kind, text, evidence, event, created_at, seen_at IS NULL
         FROM coach_insight ORDER BY created_at DESC, id DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map([limit], |r| {
        let evidence: String = r.get(3)?;
        Ok(InsightView {
            id: r.get(0)?,
            kind: r.get(1)?,
            text: r.get(2)?,
            evidence: parse_json(&evidence),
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
        "SELECT COUNT(*) FROM coach_insight WHERE seen_at IS NULL",
        [],
        |r| r.get(0),
    )?)
}

/// Chữ của các nhận định gần đây (để lời nhắc không bắt AI lặp lại và để bỏ nhận định trùng).
pub fn recent_insight_texts(conn: &Connection, limit: i64) -> Result<Vec<String>> {
    let mut stmt =
        conn.prepare("SELECT text FROM coach_insight ORDER BY created_at DESC, id DESC LIMIT ?1")?;
    let rows = stmt.query_map([limit], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

// ---------------------------------------------------------------------------------------------
// Thẻ «Hôm nay»

#[derive(Debug, Clone, PartialEq)]
pub struct StoredBrief {
    pub title: String,
    pub message: String,
    pub evidence: Value,
    pub action: Option<Value>,
    pub generated_at: DateTime<Utc>,
}

pub fn save_brief(
    conn: &Connection,
    title: &str,
    message: &str,
    evidence: &[EvidenceItem],
    action: Option<&Value>,
    job_id: Option<i64>,
    now: &str,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO coach_brief (title, message, evidence, action, job_id, generated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            title,
            message,
            evidence_json(evidence),
            action.map(Value::to_string),
            job_id,
            now
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn latest_brief(conn: &Connection) -> Result<Option<StoredBrief>> {
    Ok(conn
        .query_row(
            "SELECT title, message, evidence, action, generated_at
             FROM coach_brief ORDER BY id DESC LIMIT 1",
            [],
            |r| {
                let evidence: String = r.get(2)?;
                let action: Option<String> = r.get(3)?;
                Ok(StoredBrief {
                    title: r.get(0)?,
                    message: r.get(1)?,
                    evidence: parse_json(&evidence),
                    action: action.map(|a| parse_json(&a)),
                    generated_at: db::ts_col(r, 4)?,
                })
            },
        )
        .optional()?)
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
