//! `motivation`: động lực học.
//!
//! Mốc 2: buổi học 5 phút (Lingora Quick) và tổng kết buổi (số thẻ đã ôn, mục mới, số phút). Thời
//! gian học tính từ `response_ms` của nhật ký trả lời, mỗi câu tối đa 60 giây.
//!
//! Bảng của module này: `study_session`. Lượt trả lời trong buổi ghi `review_log.session_id`
//! (module `memory`); tổng kết đọc qua [`memory::logs_of_session`].
//!
//! Các mốc sau: tiến bộ (Hôm nay, 7 ngày, 30 ngày), thành tựu theo năng lực, lịch ô màu, chuỗi ngày.
//! Không làm: điểm kinh nghiệm, lên cấp, linh vật, bảng xếp hạng, phần thưởng ảo, thông báo dồn dập.

use std::collections::HashSet;

use anyhow::Result;
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::db;
use crate::memory::{self, MAX_COUNTED_MS};

pub const SESSION_QUICK: &str = "quick";

/// Lựa chọn khi hết gói: cả hai đều tính là thành công.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// «Học thêm 5 phút».
    More,
    /// «Xong hôm nay».
    Done,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::More => "more",
            Outcome::Done => "done",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "more" => Some(Outcome::More),
            "done" => Some(Outcome::Done),
            _ => None,
        }
    }
}

/// Mở một buổi 5 phút với gói thẻ đã xếp.
pub fn start_session(
    conn: &Connection,
    target: usize,
    plan: &[i64],
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO study_session (kind, started_at, local_day, target_cards, plan)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            SESSION_QUICK,
            db::ts(now),
            today.format("%Y-%m-%d").to_string(),
            target as i64,
            serde_json::to_string(plan)?
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn session_exists(conn: &Connection, id: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM study_session WHERE id = ?1)",
        [id],
        |r| r.get(0),
    )?)
}

/// Tổng kết một buổi.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionSummary {
    pub session_id: i64,
    /// Số câu trong gói lúc mở buổi.
    pub planned: usize,
    /// Số thẻ khác nhau đã ôn trong buổi.
    pub cards_reviewed: usize,
    /// Số lượt trả lời.
    pub answers: usize,
    /// Số lượt «Được» hoặc «Dễ» (câu chấm tự động: trả lời đúng).
    pub good_answers: usize,
    /// Số mục lần đầu được ôn trong buổi (chưa thẻ nào của mục từng được ôn trước lượt đó).
    pub new_items: usize,
    /// Thời gian học, mỗi câu tính tối đa 60 giây.
    pub seconds: i64,
    /// Số phút, làm tròn lên (buổi có học thì ít nhất 1 phút).
    pub minutes: i64,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub outcome: Option<String>,
}

pub fn summary(conn: &Connection, id: i64) -> Result<Option<SessionSummary>> {
    let row = conn
        .query_row(
            "SELECT plan, started_at, finished_at, outcome FROM study_session WHERE id = ?1",
            [id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, Option<String>>(3)?,
                ))
            },
        )
        .optional()?;
    let Some((plan, started_at, finished_at, outcome)) = row else {
        return Ok(None);
    };
    let planned = serde_json::from_str::<Vec<i64>>(&plan)
        .map(|p| p.len())
        .unwrap_or(0);
    let logs = memory::logs_of_session(conn, id)?;
    let cards: HashSet<i64> = logs.iter().map(|l| l.card_id).collect();
    let new_items: HashSet<i64> = logs
        .iter()
        .filter(|l| l.first_of_item)
        .map(|l| l.item_id)
        .collect();
    let ms: i64 = logs
        .iter()
        .map(|l| l.response_ms.clamp(0, MAX_COUNTED_MS))
        .sum();
    let seconds = (ms + 999) / 1000;
    let minutes = (seconds + 59) / 60;
    Ok(Some(SessionSummary {
        session_id: id,
        planned,
        cards_reviewed: cards.len(),
        answers: logs.len(),
        good_answers: logs.iter().filter(|l| l.rating >= 3).count(),
        new_items: new_items.len(),
        seconds,
        minutes,
        started_at,
        finished_at,
        outcome,
    }))
}

/// Kết thúc buổi với lựa chọn của sếp (gọi lại thì giữ lần kết thúc đầu). Trả tổng kết.
pub fn finish_session(
    conn: &Connection,
    id: i64,
    outcome: Outcome,
    now: DateTime<Utc>,
) -> Result<Option<SessionSummary>> {
    conn.execute(
        "UPDATE study_session SET finished_at = ?2, outcome = ?3
         WHERE id = ?1 AND finished_at IS NULL",
        params![id, db::ts(now), outcome.as_str()],
    )?;
    summary(conn, id)
}
