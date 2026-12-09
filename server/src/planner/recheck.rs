//! Câu kiểm tra lại: khi sếp nhầm giữa hai mẫu ngữ pháp, một câu kiểm tra được hẹn sang ngày sau
//! (theo giờ địa phương) và chèn vào hàng ôn của ngày đó. Hàng ôn trong ngày sai không có câu này.
//!
//! Bảng: `recheck`. Mỗi cặp (mẫu, mẫu bị nhầm) chỉ có một lần hẹn chưa làm.

use anyhow::Result;
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension};

use super::day_key;
use crate::content::exercise::{self, ExerciseRow};
use crate::db;

/// Lần hẹn mới.
pub struct NewRecheck {
    pub item_id: i64,
    pub pair_item_id: i64,
    pub mistake_id: i64,
    /// Câu gốc bị sai (dùng khi chưa có bài đối chiếu).
    pub exercise_id: Option<i64>,
    pub due_day: NaiveDate,
}

/// Hẹn một câu kiểm tra lại. Đã có lần hẹn chưa làm cho cặp này thì giữ lần cũ. Trả `true` khi vừa
/// thêm.
pub fn schedule(conn: &Connection, r: &NewRecheck, now: DateTime<Utc>) -> Result<bool> {
    let n = conn.execute(
        "INSERT INTO recheck (item_id, pair_item_id, mistake_id, exercise_id, due_day, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT DO NOTHING",
        params![
            r.item_id,
            r.pair_item_id,
            r.mistake_id,
            r.exercise_id,
            day_key(r.due_day),
            db::ts(now)
        ],
    )?;
    Ok(n > 0)
}

#[derive(Debug, Clone, PartialEq)]
pub struct DueRecheck {
    pub id: i64,
    pub item_id: i64,
    pub pair_item_id: i64,
    pub exercise_id: Option<i64>,
    pub due_day: String,
}

fn read_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<DueRecheck> {
    Ok(DueRecheck {
        id: r.get(0)?,
        item_id: r.get(1)?,
        pair_item_id: r.get(2)?,
        exercise_id: r.get(3)?,
        due_day: r.get(4)?,
    })
}

/// Các lần hẹn chưa làm đã tới ngày `today`, ngày hẹn sớm trước.
pub fn due(conn: &Connection, today: NaiveDate) -> Result<Vec<DueRecheck>> {
    let mut stmt = conn.prepare(
        "SELECT id, item_id, pair_item_id, exercise_id, due_day FROM recheck
         WHERE done_at IS NULL AND due_day <= ?1 ORDER BY due_day, id",
    )?;
    let rows = stmt.query_map([day_key(today)], read_row)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Lần hẹn đã tới ngày `today` của một mục (nếu có).
pub fn due_for_item(
    conn: &Connection,
    item_id: i64,
    today: NaiveDate,
) -> Result<Option<DueRecheck>> {
    Ok(conn
        .query_row(
            "SELECT id, item_id, pair_item_id, exercise_id, due_day FROM recheck
             WHERE item_id = ?1 AND done_at IS NULL AND due_day <= ?2 ORDER BY due_day, id LIMIT 1",
            params![item_id, day_key(today)],
            read_row,
        )
        .optional()?)
}

/// Số lần hẹn chưa làm (kể cả chưa tới ngày).
pub fn open_count(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM recheck WHERE done_at IS NULL",
        [],
        |r| r.get(0),
    )?)
}

/// Đánh dấu đã hỏi (đúng hay sai đều tính là đã kiểm tra lại). Chỉ nhận lần hẹn của đúng mục đó.
pub fn mark_done(
    conn: &Connection,
    recheck_id: i64,
    item_id: i64,
    now: DateTime<Utc>,
) -> Result<bool> {
    let n = conn.execute(
        "UPDATE recheck SET done_at = ?3 WHERE id = ?1 AND item_id = ?2 AND done_at IS NULL",
        params![recheck_id, item_id, db::ts(now)],
    )?;
    Ok(n > 0)
}

/// Huỷ lần hẹn chưa làm sinh ra từ một câu sai (câu đó được sếp sửa bằng «tính là đúng»).
pub fn cancel_for_mistake(conn: &Connection, mistake_id: i64) -> Result<()> {
    conn.execute(
        "DELETE FROM recheck WHERE mistake_id = ?1 AND done_at IS NULL",
        [mistake_id],
    )?;
    Ok(())
}

/// Câu để hỏi cho một lần hẹn: ưu tiên bài đối chiếu của hai mẫu; chưa có (AI chưa soạn xong) thì
/// hỏi lại câu gốc đã sai.
pub fn question_for(conn: &Connection, r: &DueRecheck) -> Result<Option<ExerciseRow>> {
    let contrast = exercise::contrast_exercises(conn, r.item_id, r.pair_item_id)?;
    if let Some(first) = contrast.into_iter().next() {
        return Ok(Some(first));
    }
    match r.exercise_id {
        Some(id) => exercise::exercise(conn, id),
        None => Ok(None),
    }
}
