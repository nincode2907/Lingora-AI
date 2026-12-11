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

/// `off_target`: câu đúng nhưng không dùng mẫu đang luyện (`assessment::Verdict::on_target`).
#[allow(clippy::too_many_arguments)]
pub fn record(
    conn: &Connection,
    item_id: i64,
    exercise_id: i64,
    correct: bool,
    off_target: bool,
    given: &str,
    response_ms: i64,
    now: DateTime<Utc>,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO practice_attempt
             (item_id, exercise_id, correct, off_target, given, response_ms, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            item_id,
            exercise_id,
            i64::from(correct),
            i64::from(off_target && correct),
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

/// Một lượt làm thử: (bài, dạng bài, đúng, lúc làm).
pub type Attempt = (i64, String, bool, DateTime<Utc>);

/// Mọi lượt làm thử của một mẫu, theo thời gian. Knowledge Radar dùng làm bằng chứng năng lực
/// (nhanxet 3.2): làm thử không đổi lịch ôn nhưng vẫn cho Coach biết sếp làm được gì. Lượt đúng mà
/// không dùng mẫu đang luyện (`off_target`) bỏ ra: không đúng cũng không sai.
pub fn attempts(conn: &Connection, item_id: i64) -> Result<Vec<Attempt>> {
    let mut stmt = conn.prepare(
        "SELECT a.exercise_id, e.kind, a.correct, a.created_at
         FROM practice_attempt a JOIN exercise e ON e.id = a.exercise_id
         WHERE a.item_id = ?1 AND a.off_target = 0 ORDER BY a.created_at, a.id",
    )?;
    let rows = stmt.query_map([item_id], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, bool>(2)?,
            db::ts_col(r, 3)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Lần đầu sếp mở học bài giảng của mẫu.
pub fn first_lesson_open(conn: &Connection, item_id: i64) -> Result<Option<DateTime<Utc>>> {
    let mut stmt = conn.prepare(
        "SELECT opened_at FROM lesson_open WHERE item_id = ?1 ORDER BY opened_at LIMIT 1",
    )?;
    let mut rows = stmt.query_map([item_id], |r| db::ts_col(r, 0))?;
    Ok(rows.next().transpose()?)
}

/// Sếp bấm «Bắt đầu học» ở trang mẫu (bảng `lesson_open`, migration 0018).
pub fn record_lesson_open(conn: &Connection, item_id: i64, now: DateTime<Utc>) -> Result<()> {
    conn.execute(
        "INSERT INTO lesson_open (item_id, opened_at) VALUES (?1, ?2)",
        params![item_id, db::ts(now)],
    )?;
    Ok(())
}

/// Sếp đã mở học bài giảng của mẫu hoặc đã làm thử: phương pháp của bài giảng tính là đã áp dụng theo
/// hoạt động thật (nhanxet 3.4), không theo việc có thẻ ôn.
pub fn lesson_studied(conn: &Connection, item_id: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM lesson_open WHERE item_id = ?1)
             OR EXISTS (SELECT 1 FROM practice_attempt WHERE item_id = ?1)",
        [item_id],
        |r| r.get(0),
    )?)
}

/// Mẫu đã làm thử, kèm lần làm gần nhất.
pub fn practiced_items(conn: &Connection) -> Result<Vec<(i64, DateTime<Utc>)>> {
    let mut stmt = conn.prepare(
        "SELECT item_id, MAX(created_at) FROM practice_attempt GROUP BY item_id ORDER BY 2",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, db::ts_col(r, 1)?)))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}
