//! Bằng chứng tiến bộ hằng tuần (Mốc 5): một đoạn văn ngắn chỉ dùng các mục mới học trong tuần vừa qua
//! mà sếp vẫn nhớ, để sếp tự thấy «tuần trước chưa đọc được, giờ đọc được». App chọn mục; AI soạn ở nền
//! (việc `progress_evidence`, cùng phần kiểm như bài đọc: đoạn văn phải chứa đúng nguyên dạng mọi mục).
//! AI tắt thì phần số liệu vẫn hiện, đoạn văn chờ tới khi AI chạy lại.
//!
//! Danh sách mục là danh sách đã gắn với đoạn văn (lưu cùng đoạn, hoặc trong đầu vào việc AI khi đoạn
//! còn chờ), không tính lại lúc mở màn hình. Mỗi mục kèm số liệu trước–sau lấy từ nhật ký: đầu tuần
//! chưa học; nay bao nhiêu lượt, đúng bao nhiêu, lịch giãn bao nhiêu ngày. Chỉ gọi là «ghi nhớ ổn định» khi đúng
//! tiêu chí vững của app (mọi thẻ kỹ năng chính có lịch giãn từ [`memory::SOLID_DAYS`] ngày); mục mới
//! nhớ được thì ghi «đang nhớ».

use std::collections::HashSet;

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::Connection;
use serde::Serialize;

use super::progress::{self, WeekStats};
use crate::ai::{self, schema};
use crate::content::{self, reading as reading_content};
use crate::memory;
use crate::planner;
use crate::profile::goal;

pub const EVIDENCE_MIN_ITEMS: usize = schema::READING_MIN_ITEMS;
pub const EVIDENCE_MAX_ITEMS: usize = 5;
/// Nhãn của mục đúng tiêu chí «ghi nhớ ổn định» trong bằng chứng.
pub const STATUS_STABLE: &str = "ghi nhớ ổn định";

pub fn evidence_key(week: NaiveDate) -> String {
    format!("evidence:{}", week.format("%Y-%m-%d"))
}

/// Mục lần đầu học trong tuần `week` mà lượt gần nhất vẫn nhớ được: mục đã vững trước, rồi theo thứ
/// tự học.
fn week_items(conn: &Connection, week: NaiveDate) -> Result<Vec<schema::ReadingItem>> {
    let start = planner::day_start_utc(week);
    let end = planner::day_start_utc(week + Duration::days(7));
    let hidden = planner::excluded_items(conn)?;
    let solid = goal::solid_items(conn)?;
    let mut first: Vec<(bool, DateTime<Utc>, i64)> = memory::first_answer_by_item(conn)?
        .into_iter()
        .filter(|(id, t)| *t >= start && *t < end && !hidden.contains(id))
        .map(|(id, t)| (!solid.contains(&id), t, id))
        .collect();
    first.sort();
    let mut out = Vec::new();
    for (_, _, id) in first {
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

/// Danh sách mục đã gắn với bằng chứng của tuần (khoá `key`): của đoạn văn đã lưu, hoặc của việc AI
/// còn chờ. `None` khi tuần đó chưa xếp việc.
fn stored_items(conn: &Connection, key: &str) -> Result<Option<Vec<i64>>> {
    if let Some(p) = reading_content::passage_by_key(conn, key)? {
        return Ok(Some(p.item_ids));
    }
    let Some(input) = ai::job_input(conn, schema::KIND_PROGRESS_EVIDENCE, key)? else {
        return Ok(None);
    };
    Ok(serde_json::from_str::<schema::ReadingInput>(&input)
        .ok()
        .map(|i| i.items.into_iter().map(|it| it.id).collect()))
}

/// Số liệu trước–sau của một mục trong bằng chứng, lấy từ nhật ký.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ItemEvidence {
    pub item_id: i64,
    pub text: String,
    /// Ngày học lần đầu (lượt trả lời đầu tiên): trước ngày này sếp chưa học mục.
    pub first_day: Option<NaiveDate>,
    /// Đầu tuần được xét: số lượt đã trả lời trước đó (mục mới của tuần thì 0).
    pub answers_before: i64,
    /// Tới nay: số lượt, số lượt nhớ được («Được»/«Dễ»).
    pub answers_now: i64,
    pub correct_now: i64,
    /// Lịch giãn hiện tại (ngày): nhỏ nhất trong các thẻ kỹ năng chính.
    pub interval_days: i64,
    /// Đúng tiêu chí «vững» của app.
    pub solid: bool,
    /// «ghi nhớ ổn định» hoặc «đang nhớ».
    pub status: String,
}

fn item_evidence(conn: &Connection, id: i64, week_start: DateTime<Utc>) -> Result<ItemEvidence> {
    let kind = content::item_kind(conn, id)?.unwrap_or_default();
    let key = content::item_key(conn, id)?.unwrap_or_default();
    let text = if kind == content::KIND_WORD {
        content::split_word_key(&key).0
    } else {
        key
    };
    let ratings = memory::last_ratings(conn, id, i64::MAX)?;
    let first = memory::first_answer_by_item(conn)?.get(&id).copied();
    let answers_before = memory::answers_before_count(conn, id, week_start)?;
    let mut interval: Option<i64> = None;
    for skill in goal::main_skills(&kind) {
        let days = memory::card_of(conn, id, *skill)?
            .map(|c| c.scheduled_days)
            .unwrap_or(0);
        interval = Some(interval.map_or(days, |m: i64| m.min(days)));
    }
    let solid = goal::solid_items(conn)?.contains(&id);
    Ok(ItemEvidence {
        item_id: id,
        text,
        first_day: first.map(planner::local_day),
        answers_before,
        answers_now: ratings.len() as i64,
        correct_now: ratings.iter().filter(|r| **r >= 3).count() as i64,
        interval_days: interval.unwrap_or(0),
        solid,
        status: if solid { STATUS_STABLE } else { "đang nhớ" }.to_string(),
    })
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
    /// Số liệu trước–sau từng mục (cùng thứ tự với `items`).
    pub item_evidence: Vec<ItemEvidence>,
    /// Số mục đã ghi nhớ ổn định theo tiêu chí của app.
    pub solid_count: usize,
    pub passage: Option<reading_content::PassageRow>,
    pub stats: WeekStats,
    pub note: String,
}

pub fn latest(conn: &Connection, today: NaiveDate) -> Result<Evidence> {
    let week = progress::monday(today) - Duration::days(7);
    let key = evidence_key(week);
    let passage = reading_content::passage_by_key(conn, &key)?;
    let queued = ai::job_keys(conn, schema::KIND_PROGRESS_EVIDENCE)?.contains(&key);
    // Danh sách gắn với đoạn văn (đã lưu hoặc đang chờ AI); chưa xếp việc thì xem trước danh sách
    // sẽ dùng.
    let ids: Vec<i64> = match stored_items(conn, &key)? {
        Some(ids) => ids,
        None => week_items(conn, week)?.into_iter().map(|i| i.id).collect(),
    };
    let mut seen = HashSet::new();
    let week_start = planner::day_start_utc(week);
    let mut item_evidence = Vec::new();
    for id in ids.into_iter().filter(|id| seen.insert(*id)) {
        item_evidence.push(self::item_evidence(conn, id, week_start)?);
    }
    let solid_count = item_evidence.iter().filter(|e| e.solid).count();
    let (status, note) = if passage.is_some() {
        (
            "ready",
            format!(
                "Đoạn văn chỉ dùng mục sếp mới học tuần trước mà vẫn nhớ: {solid_count}/{} mục đã ghi nhớ ổn định (lịch ôn giãn từ {} ngày), các mục còn lại đang nhớ nhưng chưa ổn định.",
                item_evidence.len(),
                memory::SOLID_DAYS
            ),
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
        items: item_evidence.iter().map(|e| e.text.clone()).collect(),
        item_evidence,
        solid_count,
        passage,
        stats: progress::week_stats(conn, week)?,
        note,
    })
}
