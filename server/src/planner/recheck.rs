//! Câu kiểm tra lại: khi sếp nhầm giữa hai mẫu ngữ pháp, một câu kiểm tra được hẹn sang ngày sau
//! (theo giờ địa phương) và chèn vào hàng ôn của ngày đó. Hàng ôn trong ngày sai không có câu này.
//!
//! Bảng: `recheck`. Mỗi cặp (mẫu, mẫu bị nhầm) chỉ có một lần hẹn chưa làm.
//!
//! Cột `source` phân hai loại hẹn: `analysis` (AI phân tích lỗi nhầm hai mẫu, hẹn ngày kế tiếp) và
//! `drill` (bước đối chiếu do code xếp ngay khi sai một mẫu có mẫu dễ nhầm đã học, xem
//! `planner::contrast`). Hai loại dùng chung bảng, chỉ mục «một lần hẹn mỗi cặp» và `mark_done`; các
//! hàm `due`, `due_for_item`, `open_count` chỉ nói về loại `analysis`.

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
///
/// Câu sai này đã có bước đối chiếu `drill` (xếp lúc sai, trước khi AI phân tích xong) thì bước đó
/// được đổi thành lần hẹn `analysis` của ngày kế tiếp (mở lại nếu đã làm), để câu kiểm tra lại hôm
/// sau vẫn có như trước.
pub fn schedule(conn: &Connection, r: &NewRecheck, now: DateTime<Utc>) -> Result<bool> {
    let upgraded = conn.execute(
        "UPDATE OR IGNORE recheck SET source = 'analysis', due_day = ?2, done_at = NULL,
             exercise_id = ?3, pair_item_id = ?4
         WHERE mistake_id = ?1 AND source = 'drill'",
        params![
            r.mistake_id,
            day_key(r.due_day),
            r.exercise_id,
            r.pair_item_id
        ],
    )?;
    if upgraded > 0 {
        return Ok(true);
    }
    insert(conn, r, SOURCE_ANALYSIS, now)
}

/// Nguồn của lần hẹn: AI phân tích lỗi nhầm hai mẫu.
pub const SOURCE_ANALYSIS: &str = "analysis";
/// Nguồn của lần hẹn: bước đối chiếu do code xếp.
pub const SOURCE_DRILL: &str = "drill";

/// Hẹn một bước đối chiếu (`drill`), xem [`schedule`] về quy tắc «một lần hẹn mỗi cặp».
pub fn schedule_drill(conn: &Connection, r: &NewRecheck, now: DateTime<Utc>) -> Result<bool> {
    insert(conn, r, SOURCE_DRILL, now)
}

fn insert(conn: &Connection, r: &NewRecheck, source: &str, now: DateTime<Utc>) -> Result<bool> {
    let n = conn.execute(
        "INSERT INTO recheck (item_id, pair_item_id, mistake_id, exercise_id, due_day, created_at,
                              source)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) ON CONFLICT DO NOTHING",
        params![
            r.item_id,
            r.pair_item_id,
            r.mistake_id,
            r.exercise_id,
            day_key(r.due_day),
            db::ts(now),
            source
        ],
    )?;
    Ok(n > 0)
}

/// Cặp (`a`, `b`) đã có lần hẹn `drill` chưa làm, hoặc đã có từ ngày `since` trở đi (đã làm hôm nay
/// thì hôm nay không xếp lại), theo cả hai chiều.
/// Số bước đối chiếu cặp dễ nhầm code đã xếp (luyện đan xen đã thật sự diễn ra với sếp).
pub fn drill_count(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM recheck WHERE source = 'drill'",
        [],
        |r| r.get(0),
    )?)
}

pub fn drill_pending_or_recent(
    conn: &Connection,
    a: i64,
    b: i64,
    since: NaiveDate,
) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (
             SELECT 1 FROM recheck
             WHERE ((item_id = ?1 AND pair_item_id = ?2) OR (item_id = ?2 AND pair_item_id = ?1))
               AND (done_at IS NULL OR due_day >= ?3))",
        params![a, b, day_key(since)],
        |r| r.get(0),
    )?)
}

/// Các bước đối chiếu (`drill`) chưa làm, đã tới ngày `today` và chưa quá `max_age_days` ngày, hẹn
/// sớm trước (cùng ngày thì theo id).
pub fn due_drills(
    conn: &Connection,
    today: NaiveDate,
    max_age_days: i64,
) -> Result<Vec<DueRecheck>> {
    let oldest = today - chrono::Duration::days(max_age_days);
    let mut stmt = conn.prepare(
        "SELECT id, item_id, pair_item_id, exercise_id, due_day FROM recheck
         WHERE done_at IS NULL AND source = 'drill' AND due_day <= ?1 AND due_day >= ?2
         ORDER BY due_day, id",
    )?;
    let rows = stmt.query_map(params![day_key(today), day_key(oldest)], read_row)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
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
         WHERE done_at IS NULL AND source = 'analysis' AND due_day <= ?1 ORDER BY due_day, id",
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
             WHERE item_id = ?1 AND done_at IS NULL AND source = 'analysis' AND due_day <= ?2
             ORDER BY due_day, id LIMIT 1",
            params![item_id, day_key(today)],
            read_row,
        )
        .optional()?)
}

/// Số lần hẹn chưa làm (kể cả chưa tới ngày).
pub fn open_count(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM recheck WHERE done_at IS NULL AND source = 'analysis'",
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
