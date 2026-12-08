//! `profile`: hồ sơ người học. Mốc 1 chỉ có trạng thái từng mục.
//!
//! Bảng của module này: `item_state`. Mục chưa có dòng nào là «chưa học».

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

/// Mục đang trong lịch ôn («đang học» hoặc «đã thuộc»), không gồm mục «đã biết» hay «bỏ».
pub fn studying_items(conn: &Connection) -> Result<HashSet<i64>> {
    collect_ids(
        conn,
        "SELECT item_id FROM item_state WHERE state IN ('learning', 'mastered')",
    )
}

/// Mục đã có trạng thái (không còn là «chưa học»).
pub fn touched_items(conn: &Connection) -> Result<HashSet<i64>> {
    collect_ids(conn, "SELECT item_id FROM item_state")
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
