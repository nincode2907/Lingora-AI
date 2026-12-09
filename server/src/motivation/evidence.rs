//! Bằng chứng tiến bộ hằng tuần (Mốc 5): một đoạn văn ngắn chỉ dùng các mục mới học trong tuần vừa qua
//! mà sếp vẫn nhớ, để sếp tự thấy «tuần trước chưa đọc được, giờ đọc được». App chọn mục; AI soạn ở nền
//! (việc `progress_evidence`, cùng phần kiểm như bài đọc: đoạn văn phải chứa đúng nguyên dạng mọi mục).
//! AI tắt thì phần số liệu vẫn hiện, đoạn văn chờ tới khi AI chạy lại.

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::Connection;
use serde::Serialize;

use super::progress::{self, WeekStats};
use crate::ai::{self, schema};
use crate::content::{self, reading as reading_content};
use crate::memory;
use crate::planner;

pub const EVIDENCE_MIN_ITEMS: usize = schema::READING_MIN_ITEMS;
pub const EVIDENCE_MAX_ITEMS: usize = 5;

pub fn evidence_key(week: NaiveDate) -> String {
    format!("evidence:{}", week.format("%Y-%m-%d"))
}

/// Mục lần đầu học trong tuần `week` mà lượt gần nhất vẫn nhớ được, theo thứ tự học.
fn week_items(conn: &Connection, week: NaiveDate) -> Result<Vec<schema::ReadingItem>> {
    let start = planner::day_start_utc(week);
    let end = planner::day_start_utc(week + Duration::days(7));
    let hidden = planner::excluded_items(conn)?;
    let mut first: Vec<(DateTime<Utc>, i64)> = memory::first_answer_by_item(conn)?
        .into_iter()
        .filter(|(id, t)| *t >= start && *t < end && !hidden.contains(id))
        .map(|(id, t)| (t, id))
        .collect();
    first.sort();
    let mut out = Vec::new();
    for (_, id) in first {
        if out.len() >= EVIDENCE_MAX_ITEMS {
            break;
        }
        let last = memory::last_ratings(conn, id, 1)?;
        if last.first().is_none_or(|r| *r < 3) {
            continue;
        }
        if let Some(it) = planner::document::reading_item(conn, id)? {
            out.push(it);
        }
    }
    Ok(out)
}

/// Xếp việc soạn bằng chứng cho tuần vừa xong (nếu chưa xếp và đủ mục). Gọi từ luồng học (Hôm nay,
/// Ôn tập, 5 phút) và màn Tiến bộ, nên tuần nào sếp có học ở tuần kế tiếp đều được xếp. Trả `true`
/// khi vừa xếp.
pub fn maybe_enqueue(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<bool> {
    let week = progress::monday(today) - Duration::days(7);
    let key = evidence_key(week);
    if ai::job_keys(conn, schema::KIND_PROGRESS_EVIDENCE)?.contains(&key) {
        return Ok(false);
    }
    let items = week_items(conn, week)?;
    if items.len() < EVIDENCE_MIN_ITEMS {
        return Ok(false);
    }
    let mut level = None;
    for it in &items {
        if let Some(l) = content::jlpt_level_of(conn, it.id)? {
            level = Some(level.map_or(l, |m: i64| m.min(l)));
        }
    }
    let input = schema::ReadingInput {
        mode: reading_content::SOURCE_LEARNED.into(),
        level,
        items,
        document_id: None,
        excerpt: None,
    };
    ai::enqueue_evidence(conn, &key, &input, now)?;
    Ok(true)
}

/// Bằng chứng của tuần vừa xong.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Evidence {
    pub week_start: NaiveDate,
    /// `ready` (đã có đoạn văn), `pending` (đang chờ AI), `not_enough` (tuần đó chưa đủ mục).
    pub status: String,
    pub items: Vec<String>,
    pub passage: Option<reading_content::PassageRow>,
    pub stats: WeekStats,
    pub note: String,
}

pub fn latest(conn: &Connection, today: NaiveDate) -> Result<Evidence> {
    let week = progress::monday(today) - Duration::days(7);
    let key = evidence_key(week);
    let items = week_items(conn, week)?;
    let passage = reading_content::passage_by_key(conn, &key)?;
    let queued = ai::job_keys(conn, schema::KIND_PROGRESS_EVIDENCE)?.contains(&key);
    let (status, note) = if passage.is_some() {
        (
            "ready",
            "Đoạn văn chỉ dùng mục sếp mới học tuần trước mà vẫn nhớ.".to_string(),
        )
    } else if queued {
        (
            "pending",
            "Đoạn văn đang chờ AI soạn ở nền (AI tắt thì soạn khi chạy lại).".to_string(),
        )
    } else {
        (
            "not_enough",
            format!(
                "Tuần trước chưa đủ {EVIDENCE_MIN_ITEMS} mục mới học mà vẫn nhớ để soạn đoạn văn."
            ),
        )
    };
    Ok(Evidence {
        week_start: week,
        status: status.into(),
        items: items.iter().map(|i| i.text.clone()).collect(),
        passage,
        stats: progress::week_stats(conn, week)?,
        note,
    })
}
