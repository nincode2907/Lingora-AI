//! Màn hình hôm nay (Mốc 5): các khối việc kèm số phút ước tính, mục «vì sao hôm nay học những bài
//! này» ghép từ lý do đã lưu ở `plan_pick`, và trạng thái mục tiêu ngày (giữ nhịp, đạt mục tiêu, học
//! thêm). App tự tính, không gọi AI.
//!
//! Khối việc: «Ôn thẻ đến hạn», «Lấp lỗ hổng» (thẻ của mục sai ở bài dò hoặc câu dò), «Học mới»
//! (thẻ mới của hôm nay), «Đọc hiểu» (không bắt buộc). Thanh mục tiêu ngày đầy theo số khối bắt buộc
//! đã xong.
//!
//! Luật «có học» (giữ chuỗi): ôn xong mọi thẻ đến hạn (bài mới bỏ qua được); ngày không có thẻ đến
//! hạn thì xong ít nhất một khối việc có làm bài. «Đạt mục tiêu»: thêm khối «Học mới» xong (đã học
//! hết thẻ mới của số thẻ mới hôm nay).

use std::collections::{BTreeMap, HashSet};

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::Connection;
use serde::Serialize;

use super::{day_start_utc, excluded_items, picks_on, quick, roadmap, PICK_DAILY, PICK_DAILY_GRAMMAR};
use crate::assessment::reading as reading_assessment;
use crate::content;
use crate::memory;
use crate::profile::goal;

/// Mỗi thẻ mới ngày đầu tốn khoảng chừng này lượt (lật, rồi một hai lượt nhắc lại).
pub const ANSWERS_PER_NEW_CARD_TODAY: i64 = 3;
/// Bài đọc chưa có lượt làm nào để đo thì ước chừng này.
pub const DEFAULT_READING_MS: i64 = 180_000;

pub const BLOCK_REVIEW: &str = "review";
pub const BLOCK_GAPS: &str = "gaps";
pub const BLOCK_NEW: &str = "new";
pub const BLOCK_READING: &str = "reading";

/// Một khối việc.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Block {
    pub key: String,
    pub title: String,
    /// Phần đã làm hôm nay / tổng (thẻ, hoặc bài với đọc hiểu).
    pub done_count: i64,
    pub total: i64,
    /// Số phút ước tính cho phần còn lại.
    pub minutes: i64,
    pub done: bool,
    /// Bắt buộc cho «đạt mục tiêu».
    pub required: bool,
    pub link: String,
}

/// Mức mục tiêu ngày đã đạt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
pub struct DayLevels {
    /// «Có học» theo luật chuỗi.
    pub studied: bool,
    /// «Giữ nhịp»: xong một buổi 5 phút.
    pub rhythm: bool,
    /// «Đạt mục tiêu».
    pub goal: bool,
}

/// Một bài được chọn hôm nay kèm lý do.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TodayPick {
    pub item_id: i64,
    pub kind: String,
    pub text: String,
    pub pick_kind: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Today {
    pub day: NaiveDate,
    pub has_goal: bool,
    pub goal_label: Option<String>,
    pub blocks: Vec<Block>,
    /// Phần thanh mục tiêu ngày đã đầy (0–100), theo khối bắt buộc đã xong.
    pub fill_percent: i64,
    pub levels: DayLevels,
    /// Tổng số phút ước tính cho phần còn lại.
    pub minutes_left: i64,
    /// Câu «vì sao hôm nay học những bài này».
    pub why: Vec<String>,
    pub picks: Vec<TodayPick>,
    pub quota: roadmap::DailyQuota,
    pub warnings: Vec<String>,
}

fn minutes(ms: i64) -> i64 {
    (ms + 59_999) / 60_000
}

/// Số liệu thô của ngày (dùng chung cho màn hình và cho việc ghi mức của ngày).
struct Work {
    review_left: i64,
    review_done: i64,
    gap_left: i64,
    gap_done: i64,
    new_left: i64,
    new_done: i64,
    answers_today: i64,
    reading_done: bool,
    reading_ready: bool,
    quota_filled: bool,
}

fn work(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<Work> {
    let start = day_start_utc(today);
    let end = day_start_utc(today + Duration::days(1));
    let hidden = excluded_items(conn)?;
    let gaps = goal::gap_ids(conn)?;
    let mut review_left = 0;
    let mut gap_left = 0;
    let mut new_left = 0;
    for c in memory::due_cards(conn, now)? {
        if hidden.contains(&c.item_id) {
            continue;
        }
        if gaps.contains(&c.item_id) {
            gap_left += 1;
        } else if c.state == "new" {
            new_left += 1;
        } else {
            review_left += 1;
        }
    }
    let answers = memory::answers_between(conn, start, end)?;
    let mut review_cards = HashSet::new();
    let mut gap_cards = HashSet::new();
    let mut new_cards = HashSet::new();
    for a in &answers {
        if gaps.contains(&a.item_id) {
            gap_cards.insert(a.card_id);
        } else if a.state_before == "new" {
            new_cards.insert(a.card_id);
        } else {
            review_cards.insert(a.card_id);
        }
    }
    let attempts = reading_assessment::attempts_between(conn, start, end)?;
    let reading_ready = !super::document::unattempted_passages(conn)?.is_empty();
    let quota = roadmap::daily_quota(conn, now, today)?;
    let picks = picks_on(conn, today)?;
    let picked_w = picks.iter().filter(|p| p.kind == PICK_DAILY).count() as i64;
    let picked_g = picks.iter().filter(|p| p.kind == PICK_DAILY_GRAMMAR).count() as i64;
    // Đủ số mục mới của ngày, hoặc không còn ứng viên (đã chọn ít hơn mà không chọn thêm được).
    let quota_filled = picked_w >= quota.words && picked_g >= quota.grammar
        || (picked_w + picked_g > 0 && new_left == 0);
    Ok(Work {
        review_left,
        review_done: review_cards.len() as i64,
        gap_left,
        gap_done: gap_cards.len() as i64,
        new_left,
        new_done: new_cards.len() as i64,
        answers_today: answers.len() as i64 + attempts,
        reading_done: attempts > 0,
        reading_ready,
        quota_filled,
    })
}

fn levels_of(w: &Work, quick_done: bool) -> DayLevels {
    let due_work = w.review_left + w.review_done + w.gap_left + w.gap_done > 0;
    let cleared = w.review_left == 0 && w.gap_left == 0;
    let new_block_done = w.new_left == 0 && w.quota_filled && w.new_done > 0;
    let studied = if due_work {
        cleared && (w.review_done + w.gap_done) > 0
    } else {
        new_block_done || w.reading_done
    };
    let new_ok = w.new_left == 0 && (w.quota_filled || w.new_done > 0 || !due_work);
    let goal = studied && new_ok && w.answers_today > 0;
    DayLevels {
        studied,
        rhythm: quick_done,
        goal,
    }
}

/// Mức mục tiêu của ngày `today` lúc `now` (để `motivation` ghi lại).
pub fn day_levels(
    conn: &Connection,
    now: DateTime<Utc>,
    today: NaiveDate,
    quick_done: bool,
) -> Result<DayLevels> {
    Ok(levels_of(&work(conn, now, today)?, quick_done))
}

fn item_text(conn: &Connection, id: i64) -> Result<(String, String)> {
    let kind = content::item_kind(conn, id)?.unwrap_or_default();
    let key = content::item_key(conn, id)?.unwrap_or_default();
    let text = if kind == content::KIND_WORD {
        content::split_word_key(&key).0
    } else {
        key
    };
    Ok((kind, text))
}

/// Ghép mục «vì sao»: đếm thành phần điểm của các lần chọn hôm nay (và các loại chọn khác), kèm lý
/// do của khối ôn.
fn why(conn: &Connection, picks: &[TodayPick], scored: &[super::PickRow], w: &Work) -> Result<Vec<String>> {
    let _ = conn;
    let mut out = Vec::new();
    if w.review_left + w.review_done > 0 {
        out.push(format!(
            "{} thẻ ôn: lịch FSRS hẹn hôm nay, ôn đúng hạn để nhớ lâu.",
            w.review_left + w.review_done
        ));
    }
    if w.gap_left + w.gap_done > 0 {
        out.push(format!(
            "{} thẻ lấp lỗ hổng: mục sai ở bài dò hoặc câu dò, ưu tiên trước bài mới.",
            w.gap_left + w.gap_done
        ));
    }
    let mut parts: BTreeMap<String, (String, usize)> = BTreeMap::new();
    for p in scored {
        if let Some(d) = &p.score {
            for part in &d.parts {
                let label = match part.code.as_str() {
                    "scope" => "thuộc phạm vi mục tiêu".to_string(),
                    "unlocks" => "mở đường cho mẫu khác".to_string(),
                    _ => part.label.clone(),
                };
                parts.entry(part.code.clone()).or_insert((label, 0)).1 += 1;
            }
        }
    }
    let n_scored = scored.iter().filter(|p| p.score.is_some()).count();
    if n_scored > 0 {
        let order = ["gap", "document", "scope", "unlocks", "common", "easier_level"];
        let mut bits = Vec::new();
        for code in order {
            if let Some((label, n)) = parts.get(code) {
                bits.push(format!("{n} mục {label}"));
            }
        }
        out.push(format!(
            "{n_scored} bài mới chọn theo điểm của lộ trình: {}.",
            bits.join(", ")
        ));
    }
    let manual = picks
        .iter()
        .filter(|p| p.pick_kind == super::PICK_LESSON || p.pick_kind == super::PICK_DOCUMENT)
        .count();
    if manual > 0 {
        out.push(format!(
            "{manual} mục sếp tự thêm hôm nay (bài học, tài liệu), không tính vào số bài mới của lộ trình."
        ));
    }
    let probes = picks.iter().filter(|p| p.pick_kind == super::probe::PICK_PROBE).count();
    if probes > 0 {
        out.push(format!(
            "{probes} mục «đã biết» trả lời sai câu dò nên quay lại lịch học."
        ));
    }
    if !w.reading_done && w.reading_ready {
        out.push("Một bài đọc hiểu soạn sẵn từ mục đang học hoặc tài liệu của sếp.".to_string());
    }
    Ok(out)
}

/// Màn hình hôm nay. Chọn bài mới của ngày nếu còn chỗ (như khi mở lượt ôn).
pub fn today(conn: &mut Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<Today> {
    super::top_up_new_words(conn, now, today)?;
    super::top_up_kanji(conn, now, today)?;
    let conn: &Connection = conn;
    let g = goal::current_goal(conn)?;
    let w = work(conn, now, today)?;
    let quick_done = crate::motivation::quick_finished_on(conn, today)?;
    let levels = levels_of(&w, quick_done);
    let spc = quick::seconds_per_card_ms(&memory::recent_response_ms(conn, quick::RESPONSE_SAMPLE)?);
    let mut blocks = Vec::new();
    if w.review_left + w.review_done > 0 {
        blocks.push(Block {
            key: BLOCK_REVIEW.into(),
            title: "Ôn thẻ đến hạn".into(),
            done_count: w.review_done,
            total: w.review_done + w.review_left,
            minutes: minutes(w.review_left * spc),
            done: w.review_left == 0,
            required: true,
            link: "#/review".into(),
        });
    }
    if w.gap_left + w.gap_done > 0 {
        blocks.push(Block {
            key: BLOCK_GAPS.into(),
            title: "Lấp lỗ hổng".into(),
            done_count: w.gap_done,
            total: w.gap_done + w.gap_left,
            minutes: minutes(w.gap_left * spc * 2),
            done: w.gap_left == 0,
            required: true,
            link: "#/review".into(),
        });
    }
    if w.new_left + w.new_done > 0 {
        blocks.push(Block {
            key: BLOCK_NEW.into(),
            title: "Học mới".into(),
            done_count: w.new_done,
            total: w.new_done + w.new_left,
            minutes: minutes(w.new_left * spc * ANSWERS_PER_NEW_CARD_TODAY),
            done: w.new_left == 0,
            required: true,
            link: "#/review".into(),
        });
    }
    let reading_on = !g.as_ref().is_some_and(|g| g.skips(goal::SKILL_READING));
    if reading_on && (w.reading_ready || w.reading_done) {
        let ms = reading_assessment::median_attempt_ms(conn)?.unwrap_or(DEFAULT_READING_MS);
        blocks.push(Block {
            key: BLOCK_READING.into(),
            title: "Đọc hiểu".into(),
            done_count: i64::from(w.reading_done),
            total: 1,
            minutes: if w.reading_done { 0 } else { minutes(ms.min(10 * 60_000)) },
            done: w.reading_done,
            required: false,
            link: "#/reading".into(),
        });
    }
    let required: Vec<&Block> = blocks.iter().filter(|b| b.required).collect();
    let fill_percent = if required.is_empty() {
        if levels.studied || levels.goal {
            100
        } else {
            0
        }
    } else {
        let done = required.iter().filter(|b| b.done).count();
        (done * 100 / required.len()) as i64
    };
    let minutes_left = blocks.iter().filter(|b| !b.done).map(|b| b.minutes).sum();
    let scored = picks_on(conn, today)?;
    let mut picks = Vec::new();
    for p in &scored {
        let (kind, text) = item_text(conn, p.item_id)?;
        picks.push(TodayPick {
            item_id: p.item_id,
            kind,
            text,
            pick_kind: p.kind.clone(),
            reason: p.reason.clone(),
        });
    }
    let why = why(conn, &picks, &scored, &w)?;
    let quota = roadmap::daily_quota(conn, now, today)?;
    Ok(Today {
        day: today,
        has_goal: g.is_some(),
        goal_label: g.as_ref().map(|g| g.label()),
        warnings: g.as_ref().map(roadmap::exam_warnings).unwrap_or_default(),
        blocks,
        fill_percent,
        levels,
        minutes_left,
        why,
        picks,
        quota,
    })
}
