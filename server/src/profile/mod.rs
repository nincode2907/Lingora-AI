//! `profile`: hồ sơ người học. Mốc 1 chỉ có trạng thái từng mục; Mốc 5 thêm mục tiêu (`goal`), độ phủ
//! từng cấp và lỗ hổng.
//!
//! Bảng của module này: `item_state` và `item_error`. Mục chưa có dòng nào là «chưa học». `item_error`
//! đếm số lỗi theo (mục, nhóm lỗi); nhóm lỗi do `assessment` định nghĩa, AI chỉ xếp lỗi vào nhóm.

pub mod goal;

use std::collections::HashSet;

use anyhow::Result;
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};

use crate::db;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemState {
    /// Đang học: đã vào lịch ôn.
    Learning,
    /// Đã thuộc (dùng từ mốc sau).
    Mastered,
    /// Sếp bấm «đã biết»: không hiện thành bài mới, không vào hàng đợi ôn.
    KnownBefore,
    /// Sếp bấm «bỏ từ này»: không hiện lại.
    Dropped,
}

impl ItemState {
    pub fn as_str(self) -> &'static str {
        match self {
            ItemState::Learning => "learning",
            ItemState::Mastered => "mastered",
            ItemState::KnownBefore => "known_before",
            ItemState::Dropped => "dropped",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "learning" => Some(ItemState::Learning),
            "mastered" => Some(ItemState::Mastered),
            "known_before" => Some(ItemState::KnownBefore),
            "dropped" => Some(ItemState::Dropped),
            _ => None,
        }
    }

    /// Trạng thái làm mục biến khỏi hàng đợi ôn.
    pub fn hides_from_review(self) -> bool {
        matches!(self, ItemState::KnownBefore | ItemState::Dropped)
    }
}

pub fn state_of(conn: &Connection, item_id: i64) -> Result<Option<ItemState>> {
    let s: Option<String> = conn
        .query_row(
            "SELECT state FROM item_state WHERE item_id = ?1",
            [item_id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(s.as_deref().and_then(ItemState::parse))
}

/// Đặt trạng thái của mục (ghi đè trạng thái cũ).
pub fn set_state(
    conn: &Connection,
    item_id: i64,
    state: ItemState,
    now: DateTime<Utc>,
) -> Result<()> {
    conn.execute(
        "INSERT INTO item_state (item_id, state, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT (item_id) DO UPDATE SET state = excluded.state, updated_at = excluded.updated_at",
        params![item_id, state.as_str(), db::ts(now)],
    )?;
    Ok(())
}

/// Đánh dấu mục bắt đầu học; mục đã có trạng thái thì giữ nguyên.
pub fn start_learning(conn: &Connection, item_id: i64, now: DateTime<Utc>) -> Result<()> {
    conn.execute(
        "INSERT INTO item_state (item_id, state, updated_at) VALUES (?1, 'learning', ?2)
         ON CONFLICT (item_id) DO NOTHING",
        params![item_id, db::ts(now)],
    )?;
    Ok(())
}

/// «Đã biết».
pub fn mark_known(conn: &Connection, item_id: i64, now: DateTime<Utc>) -> Result<()> {
    set_state(conn, item_id, ItemState::KnownBefore, now)
}

/// «Bỏ từ này».
pub fn mark_dropped(conn: &Connection, item_id: i64, now: DateTime<Utc>) -> Result<()> {
    set_state(conn, item_id, ItemState::Dropped, now)
}

/// Mục không được hiện trong hàng đợi ôn («đã biết» hoặc «bỏ»).
pub fn hidden_items(conn: &Connection) -> Result<HashSet<i64>> {
    collect_ids(
        conn,
        "SELECT item_id FROM item_state WHERE state IN ('known_before', 'dropped')",
    )
}

/// Mục đang học.
pub fn learning_items(conn: &Connection) -> Result<HashSet<i64>> {
    collect_ids(
        conn,
        "SELECT item_id FROM item_state WHERE state = 'learning'",
    )
}

/// Mục sếp đang học, đã thuộc hoặc đã biết từ trước (không tính mục đã bỏ).
pub fn known_or_learning_items(conn: &Connection) -> Result<HashSet<i64>> {
    collect_ids(
        conn,
        "SELECT item_id FROM item_state WHERE state != 'dropped'",
    )
}

/// Mục sếp đã bỏ.
pub fn dropped_items(conn: &Connection) -> Result<HashSet<i64>> {
    collect_ids(
        conn,
        "SELECT item_id FROM item_state WHERE state = 'dropped'",
    )
}

/// Mục đã có trạng thái (không còn là «chưa học»).
pub fn touched_items(conn: &Connection) -> Result<HashSet<i64>> {
    collect_ids(conn, "SELECT item_id FROM item_state")
}

/// Sai cùng một nhóm lỗi từng này lần thì AI giảng lại theo cách khác.
pub const REEXPLAIN_AFTER: i64 = 3;

/// Ghi thêm một lỗi của mục thuộc nhóm `category`. Trả số lỗi của (mục, nhóm) sau khi ghi.
pub fn record_error(
    conn: &Connection,
    item_id: i64,
    category: &str,
    now: DateTime<Utc>,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO item_error (item_id, category, count, last_at) VALUES (?1, ?2, 1, ?3)
         ON CONFLICT (item_id, category) DO UPDATE SET count = count + 1, last_at = excluded.last_at",
        params![item_id, category, db::ts(now)],
    )?;
    error_count(conn, item_id, category)
}

/// Rút một lỗi (lượt sai được sếp bấm «tính là đúng»); không xuống dưới 0.
pub fn retract_error(conn: &Connection, item_id: i64, category: &str) -> Result<()> {
    conn.execute(
        "UPDATE item_error SET count = MAX(count - 1, 0) WHERE item_id = ?1 AND category = ?2",
        params![item_id, category],
    )?;
    Ok(())
}

pub fn error_count(conn: &Connection, item_id: i64, category: &str) -> Result<i64> {
    Ok(conn
        .query_row(
            "SELECT count FROM item_error WHERE item_id = ?1 AND category = ?2",
            params![item_id, category],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(0))
}

/// Số lỗi của một mục theo nhóm (nhóm có số lỗi > 0), nhiều lỗi trước.
pub fn errors_of(conn: &Connection, item_id: i64) -> Result<Vec<(String, i64)>> {
    let mut stmt = conn.prepare(
        "SELECT category, count FROM item_error WHERE item_id = ?1 AND count > 0
         ORDER BY count DESC, category",
    )?;
    let rows = stmt.query_map([item_id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Tổng số lỗi theo nhóm trên mọi mục (nhóm có số lỗi > 0), nhiều lỗi trước.
pub fn error_totals(conn: &Connection) -> Result<Vec<(String, i64)>> {
    let mut stmt = conn.prepare(
        "SELECT category, SUM(count) FROM item_error WHERE count > 0
         GROUP BY category ORDER BY SUM(count) DESC, category",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

fn collect_ids(conn: &Connection, sql: &str) -> Result<HashSet<i64>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([], |r| r.get::<_, i64>(0))?;
    let mut out = HashSet::new();
    for row in rows {
        out.insert(row?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{self, ItemSpec};
    use chrono::TimeZone;

    fn t0() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 1, 2, 0, 0).unwrap()
    }

    fn item(conn: &Connection, key: &str) -> i64 {
        content::upsert_item(
            conn,
            &ItemSpec {
                lang: content::LANG_JA,
                kind: content::KIND_WORD,
                key,
                jlpt_level: Some(5),
                is_common: true,
                sort_rank: None,
                source_ref: None,
            },
            &db::ts(t0()),
        )
        .unwrap()
    }

    #[test]
    fn known_and_dropped_are_hidden_learning_is_not() {
        let conn = db::open_in_memory().unwrap();
        let a = item(&conn, "a|a");
        let b = item(&conn, "b|b");
        let c = item(&conn, "c|c");
        start_learning(&conn, a, t0()).unwrap();
        start_learning(&conn, b, t0()).unwrap();
        mark_known(&conn, b, t0()).unwrap();
        mark_dropped(&conn, c, t0()).unwrap();

        let hidden = hidden_items(&conn).unwrap();
        assert!(!hidden.contains(&a));
        assert!(hidden.contains(&b));
        assert!(hidden.contains(&c));
        assert_eq!(touched_items(&conn).unwrap().len(), 3);
        assert_eq!(state_of(&conn, b).unwrap(), Some(ItemState::KnownBefore));
    }

    #[test]
    fn start_learning_does_not_undo_drop() {
        let conn = db::open_in_memory().unwrap();
        let a = item(&conn, "a|a");
        mark_dropped(&conn, a, t0()).unwrap();
        start_learning(&conn, a, t0()).unwrap();
        assert_eq!(state_of(&conn, a).unwrap(), Some(ItemState::Dropped));
    }
}

// ---------------------------------------------------------------------------------------------
// Kỹ năng (Mốc 4: «Đọc hiểu»)

/// Tỉ lệ đúng trong một khoảng ngày.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct Rate {
    pub days: i64,
    pub attempts: i64,
    pub correct: i64,
    pub total: i64,
    /// Phần trăm câu đúng (làm tròn); `None` khi chưa có câu nào.
    pub percent: Option<i64>,
}

/// Kỹ năng «Đọc hiểu» trong hồ sơ: số lượt đã làm, tỉ lệ đúng 7 và 30 ngày, lần làm gần nhất.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ReadingSkill {
    pub attempts: i64,
    pub last_at: Option<String>,
    pub recent: Vec<Rate>,
}

/// Các kỹ năng hiện có trong hồ sơ.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Skills {
    pub reading: ReadingSkill,
}

/// Khoảng ngày tính tỉ lệ đúng của kỹ năng.
pub const SKILL_WINDOWS: [i64; 2] = [7, 30];

fn percent(correct: i64, total: i64) -> Option<i64> {
    (total > 0).then(|| (correct * 100 + total / 2) / total)
}

/// Tóm tắt kỹ năng của người học, lấy từ kết quả chấm của `assessment`.
pub fn skills(conn: &Connection, now: DateTime<Utc>) -> Result<Skills> {
    use crate::assessment::reading as r;
    let all = r::tally_since(conn, None)?;
    let mut recent = Vec::new();
    for days in SKILL_WINDOWS {
        let t = r::tally_since(conn, Some(now - chrono::Duration::days(days)))?;
        recent.push(Rate {
            days,
            attempts: t.attempts,
            correct: t.correct,
            total: t.total,
            percent: percent(t.correct, t.total),
        });
    }
    Ok(Skills {
        reading: ReadingSkill {
            attempts: all.attempts,
            last_at: r::last_attempt_at(conn)?.map(db::ts),
            recent,
        },
    })
}
