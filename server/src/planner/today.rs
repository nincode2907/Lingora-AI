//! Màn hình hôm nay (Mốc 5): các khối việc kèm số phút ước tính, mục «vì sao hôm nay học những bài
//! này» ghép từ lý do đã lưu ở `plan_pick`, và trạng thái mục tiêu ngày (giữ nhịp, đạt mục tiêu, học
//! thêm). App tự tính, không gọi AI.
//!
//! Khối việc: «Ôn thẻ đến hạn», «Lấp lỗ hổng» (thẻ của mục sai ở bài dò hoặc câu dò), «Học mới»
//! (thẻ mới của hôm nay), «Đọc hiểu» (không bắt buộc). Thanh mục tiêu ngày đầy theo số khối bắt buộc
//! đã xong; «đạt mục tiêu» (ghi vào lịch) dùng đúng các khối đó ([`required_blocks`]), nên thanh đầy
//! 100% khi và chỉ khi đạt mục tiêu (đã có lượt trả lời trong ngày). Đạt rồi thì giữ mức đó cả ngày
//! (như lịch): việc thêm sau đó không kéo thanh tụt xuống. Thẻ đến hạn phát sinh sau đó vẫn là việc
//! bắt buộc; chỉ thẻ mới của lô «Học thêm» là không bắt buộc. Nhãn «Học thêm» chỉ hiện khi lịch đã
//! ghi mức đó (đã trả lời đủ lượt sau khi đạt mục tiêu), không phải ngay khi bấm nút.
//!
//! Luật «có học» (giữ chuỗi): ôn xong mọi thẻ đến hạn (bài mới bỏ qua được); ngày không có thẻ đến
//! hạn thì xong ít nhất một khối việc có làm bài. «Đạt mục tiêu»: «có học» và mọi khối bắt buộc xong.
//! Khối «Học mới» có khi hôm nay còn thẻ mới, hoặc chưa chọn đủ số mục mới của ngày mà vẫn còn ứng
//! viên; xong khi đã chọn đủ (hoặc hết ứng viên) và học hết thẻ mới. Ngày thẻ ôn dồn nên số mục mới là
//! 0 thì không có khối này.

use std::collections::{BTreeMap, HashSet};

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::Connection;
use serde::Serialize;

use super::prefetch;
use super::{
    day_start_utc, picks_on, quick, roadmap, score, PICK_DAILY, PICK_DAILY_GRAMMAR, START_LEVEL,
};
use crate::assessment::reading as reading_assessment;
use crate::content::{self, LANG_JA};
use crate::memory;
use crate::profile::{self, goal};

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
    /// Cách đọc (từ): để phân biệt hai từ cùng chữ viết, ví dụ 一日 いちにち và 一日 ついたち.
    pub reading: Option<String>,
    /// Nghĩa ngắn: nghĩa tiếng Việt đầu tiên nếu có, không thì nghĩa tiếng Anh đầu tiên.
    pub meaning: Option<String>,
}

/// Lý do hiển thị: lần chọn có điểm thì dựng lại từ điểm (lời mới); lần chọn cũ chưa có điểm mà còn
/// lời kỹ thuật cũ (hạng KANJIDIC2, «Điểm …») thì thay bằng câu chung.
fn display_reason(p: &super::PickRow) -> String {
    if let Some(d) = &p.score {
        return d.reason();
    }
    if p.reason.contains("KANJIDIC2") || p.reason.starts_with("Điểm ") {
        return "Từ thông dụng N5, học theo thứ tự chữ Hán từ hay gặp đến ít gặp.".to_string();
    }
    p.reason.clone()
}

/// Nghĩa ngắn và cách đọc của một mục, đọc từ trường đã lưu.
fn gloss(
    conn: &Connection,
    id: i64,
    key: &str,
    kind: &str,
) -> Result<(Option<String>, Option<String>)> {
    let f = content::fields(conn, id)?;
    let first = |name: &str| -> Option<String> {
        let v = f.get(name)?;
        match serde_json::from_str::<Vec<String>>(v) {
            Ok(list) => list.into_iter().find(|m| !m.trim().is_empty()),
            Err(_) => (!v.trim().is_empty()).then(|| v.clone()),
        }
    };
    let meaning = first("meanings_vi")
        .or_else(|| first("meaning_vi"))
        .or_else(|| first("meanings_en"))
        .or_else(|| first("meaning_en"));
    let reading = if kind == content::KIND_WORD {
        let (text, reading) = content::split_word_key(key);
        f.get("reading")
            .cloned()
            .or(Some(reading))
            .filter(|r| *r != text)
    } else {
        None
    };
    Ok((reading, meaning))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Today {
    pub day: NaiveDate,
    pub has_goal: bool,
    /// Có mục tiêu mà lộ trình chưa chốt (khảo sát và bài dò còn dở).
    pub survey_pending: bool,
    pub goal_label: Option<String>,
    pub blocks: Vec<Block>,
    /// Phần thanh mục tiêu ngày đã đầy (0–100), theo khối bắt buộc đã xong.
    pub fill_percent: i64,
    pub levels: DayLevels,
    /// Mức «Học thêm» đã ghi vào lịch hôm nay (đã trả lời đủ lượt sau khi đạt mục tiêu), không phải
    /// chỉ đã bấm nút.
    pub extra: bool,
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
    /// Đã chọn đủ số mục mới (từ, mẫu) của ngày, hoặc không còn ứng viên để chọn thêm.
    quota_filled: bool,
}

/// Còn ứng viên cho từ (`words`) hoặc mẫu (`grammar`) mới không: theo lộ trình khi có mục tiêu, theo
/// luật cũ (từ N5 thông dụng chưa học) khi chưa có.
fn has_candidates(conn: &Connection, words: bool, grammar: bool) -> Result<bool> {
    match goal::current_goal(conn)? {
        Some(g) => {
            let ctx = score::Context::load(conn, &g)?;
            Ok((words && !ctx.candidates(content::KIND_WORD).0.is_empty())
                || (grammar && !ctx.candidates(content::KIND_GRAMMAR).0.is_empty()))
        }
        None => {
            let touched = profile::touched_items(conn)?;
            Ok(words
                && content::word_candidates(conn, LANG_JA, START_LEVEL, true)?
                    .iter()
                    .any(|w| !touched.contains(&w.item_id)))
        }
    }
}

fn work(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<Work> {
    let start = day_start_utc(today);
    let end = day_start_utc(today + Duration::days(1));
    let hidden = super::undeliverable_items(conn)?;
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
    let picked_g = picks
        .iter()
        .filter(|p| p.kind == PICK_DAILY_GRAMMAR)
        .count() as i64;
    // Đủ số mục mới của ngày, hoặc không còn ứng viên để chọn thêm. Lộ trình chưa chốt (khảo sát còn
    // dở) thì chưa có bài mới nào phải học.
    let (short_w, short_g) = (picked_w < quota.words, picked_g < quota.grammar);
    let quota_filled = (!short_w && !short_g)
        || (quota.has_goal && !roadmap::finalized(conn)?)
        || !has_candidates(conn, short_w, short_g)?;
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

/// Khối bắt buộc của ngày (mã khối, đã xong). Dùng chung cho thanh mục tiêu ngày và mức «đạt mục tiêu».
fn required_blocks(w: &Work) -> Vec<(&'static str, bool)> {
    let mut out = Vec::new();
    if w.review_left + w.review_done > 0 {
        out.push((BLOCK_REVIEW, w.review_left == 0));
    }
    if w.gap_left + w.gap_done > 0 {
        out.push((BLOCK_GAPS, w.gap_left == 0));
    }
    if w.new_left + w.new_done > 0 || !w.quota_filled {
        out.push((BLOCK_NEW, w.new_left == 0 && w.quota_filled));
    }
    out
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
    let all_done = required_blocks(w).iter().all(|(_, done)| *done);
    let goal = studied && all_done && w.answers_today > 0;
    DayLevels {
        studied,
        rhythm: quick_done,
        goal,
    }
}

/// Phần thanh mục tiêu ngày đã đầy (0–100): số khối bắt buộc đã xong. Đầy 100% đúng khi ngày «đạt
/// mục tiêu» (cùng [`levels_of`] mà lịch ô màu ghi), chưa đạt thì tối đa 99%.
fn fill_percent(w: &Work, levels: &DayLevels) -> i64 {
    if levels.goal {
        return 100;
    }
    let req = required_blocks(w);
    if req.is_empty() {
        return 0;
    }
    let done = req.iter().filter(|(_, d)| *d).count();
    ((done * 100 / req.len()) as i64).min(99)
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
fn why(
    conn: &Connection,
    picks: &[TodayPick],
    scored: &[super::PickRow],
    w: &Work,
) -> Result<Vec<String>> {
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
        let order = [
            "gap",
            "document",
            "scope",
            "unlocks",
            "common",
            "easier_level",
        ];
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
    let probes = picks
        .iter()
        .filter(|p| p.pick_kind == super::probe::PICK_PROBE)
        .count();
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

/// Màn hình hôm nay. Có mục tiêu: chọn bài mới của ngày nếu còn chỗ (như khi mở lượt ôn). Chưa có
/// mục tiêu: không chọn gì (màn hình mời làm khảo sát); luật cũ chỉ xếp bài khi sếp bắt đầu ôn, để
/// mở Hôm nay rồi làm khảo sát không biến từ thành «đang học» trước bài dò và đánh dấu «đã biết».
pub fn today(conn: &mut Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<Today> {
    if goal::current_goal(conn)?.is_some() {
        super::top_up_new_words(conn, now, today)?;
        super::top_up_kanji(conn, now, today)?;
    }
    let conn: &Connection = conn;
    let g = goal::current_goal(conn)?;
    let w = work(conn, now, today)?;
    let quick_done = crate::motivation::quick_finished_on(conn, today)?;
    let mut levels = levels_of(&w, quick_done);
    // Mức đã ghi vào lịch trong ngày không tụt (như lịch ô màu): đã đạt mục tiêu rồi mới bấm «Học
    // thêm» hay có thêm thẻ đến hạn thì thanh vẫn đầy. Thẻ đến hạn vẫn bắt buộc; chỉ phần thẻ mới cấp
    // thêm bằng «Học thêm» là không bắt buộc.
    let mark = crate::motivation::rhythm::mark_of(conn, today)?;
    levels.studied |= mark.studied;
    levels.rhythm |= mark.rhythm;
    levels.goal |= mark.goal;
    let quota = roadmap::daily_quota(conn, now, today)?;
    let spc =
        quick::seconds_per_card_ms(&memory::recent_response_ms(conn, quick::RESPONSE_SAMPLE)?);
    let mut blocks = Vec::new();
    for (key, done) in required_blocks(&w) {
        let (title, done_count, left, mins) = match key {
            BLOCK_REVIEW => (
                "Ôn thẻ đến hạn",
                w.review_done,
                w.review_left,
                minutes(w.review_left * spc),
            ),
            BLOCK_GAPS => (
                "Lấp lỗ hổng",
                w.gap_done,
                w.gap_left,
                minutes(w.gap_left * spc * 2),
            ),
            _ => (
                "Học mới",
                w.new_done,
                w.new_left,
                minutes(w.new_left * spc * ANSWERS_PER_NEW_CARD_TODAY),
            ),
        };
        blocks.push(Block {
            key: key.into(),
            title: title.into(),
            done_count,
            total: done_count + left,
            minutes: mins,
            done,
            // Ôn đến hạn và lấp lỗ hổng luôn bắt buộc. Thẻ mới còn lại sau khi đã đạt mục tiêu chỉ
            // là không bắt buộc khi có lô «Học thêm» hôm nay.
            required: done || key != BLOCK_NEW || !(levels.goal && quota.extra > 0),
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
            minutes: if w.reading_done {
                0
            } else {
                minutes(ms.min(10 * 60_000))
            },
            done: w.reading_done,
            required: false,
            link: "#/reading".into(),
        });
    }
    let fill_percent = fill_percent(&w, &levels);
    let minutes_left = blocks.iter().filter(|b| !b.done).map(|b| b.minutes).sum();
    let scored = picks_on(conn, today)?;
    // Mục đang hiện hôm nay mà chưa có nghĩa tiếng Việt: xếp việc soạn ở nền (rẻ, không trùng).
    let shown: Vec<i64> = scored.iter().map(|p| p.item_id).collect();
    prefetch::best_effort(prefetch::enqueue_shown(conn, &shown, now));
    let mut picks = Vec::new();
    for p in &scored {
        let (kind, text) = item_text(conn, p.item_id)?;
        let key = content::item_key(conn, p.item_id)?.unwrap_or_default();
        let (reading, meaning) = gloss(conn, p.item_id, &key, &kind)?;
        picks.push(TodayPick {
            item_id: p.item_id,
            kind,
            text,
            pick_kind: p.kind.clone(),
            reason: display_reason(p),
            reading,
            meaning,
        });
    }
    let why = why(conn, &picks, &scored, &w)?;
    Ok(Today {
        day: today,
        has_goal: g.is_some(),
        survey_pending: g.is_some() && !roadmap::finalized(conn)?,
        goal_label: g.as_ref().map(|g| g.label()),
        warnings: g.as_ref().map(roadmap::exam_warnings).unwrap_or_default(),
        blocks,
        fill_percent,
        levels,
        extra: mark.extra,
        minutes_left,
        why,
        picks,
        quota,
    })
}
