//! Lượt làm thử ở trang mẫu («Học ngay», Coach đợt 5): chấm bằng đáp án đã lưu như lượt ôn, nhưng
//! không có thẻ, không ghi `review_log`, không đổi lịch FSRS, không xếp việc phân tích lỗi. Sếp học
//! một mẫu vì tò mò mà chưa muốn đưa vào lịch ôn vẫn làm bài được.
//!
//! Bảng: `practice_attempt` (migration 0015).

use anyhow::Result;
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection};
use serde::Serialize;

use crate::db;

/// Tóm tắt lượt làm thử của một mẫu.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Summary {
    pub attempts: i64,
    pub correct: i64,
    /// Số bài khác nhau đã làm đúng ít nhất một lần.
    pub exercises_correct: i64,
    pub last_at: Option<String>,
}

pub fn record(
    conn: &Connection,
    item_id: i64,
    exercise_id: i64,
    correct: bool,
    given: &str,
    response_ms: i64,
    now: DateTime<Utc>,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO practice_attempt (item_id, exercise_id, correct, given, response_ms, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            item_id,
            exercise_id,
            i64::from(correct),
            given,
            response_ms.max(0),
            db::ts(now)
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn summary(conn: &Connection, item_id: i64) -> Result<Summary> {
    Ok(conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(correct), 0),
                COUNT(DISTINCT CASE WHEN correct = 1 THEN exercise_id END), MAX(created_at)
         FROM practice_attempt WHERE item_id = ?1",
        [item_id],
        |r| {
            Ok(Summary {
                attempts: r.get(0)?,
                correct: r.get(1)?,
                exercises_correct: r.get(2)?,
                last_at: r.get(3)?,
            })
        },
    )?)
}

/// Tổng số lượt làm thử (mọi mẫu).
pub fn attempt_count(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row("SELECT COUNT(*) FROM practice_attempt", [], |r| r.get(0))?)
}
