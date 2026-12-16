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
use serde::{Deserialize, Serialize};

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
    /// Cách đọc (từ): để phân biệt hai từ cùng chữ viết, ví dụ 一日 いちにち và 一日 ついたち. Với chữ
    /// Hán là âm Hán Việt (nguồn gốc hoặc sếp sửa).
    pub reading: Option<String>,
    /// Nghĩa ngắn: nghĩa tiếng Việt đầu tiên nếu có, không thì nghĩa tiếng Anh đầu tiên.
    pub meaning: Option<String>,
    /// Chi tiết điểm của lộ trình (tầng lý do thứ ba); `None` với lần chọn không theo điểm.
    pub score: Option<super::score::ScoreDetail>,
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
        .or_else(|| first(content::FIELD_GLOSS_VI))
        .or_else(|| first("meanings_en"))
        .or_else(|| first("meaning_en"));
    let reading = if kind == content::KIND_WORD {
        let (text, reading) = content::split_word_key(key);
        f.get("reading")
            .cloned()
            .or(Some(reading))
            .filter(|r| *r != text)
    } else if kind == content::KIND_KANJI {
        // Âm Hán Việt từ dữ liệu gốc hoặc bản sếp sửa; bản AI điền chưa có nhãn ở chỗ này nên không hiện.
        content::kanji_brief(conn, id)?
            .filter(|k| k.han_viet_verified)
            .and_then(|k| k.han_viet.into_iter().next())
    } else {
        None
    };
    Ok((reading, meaning))
}

/// Số mục (không phải số thẻ) theo loại: một từ có hai thẻ (nghĩa, cách đọc), chữ Hán và mẫu một thẻ.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemsByKind {
    pub words: i64,
    pub kanji: i64,
    pub grammar: i64,
}

impl ItemsByKind {
    fn add(&mut self, kind: &str) {
        match kind {
            content::KIND_WORD => self.words += 1,
            content::KIND_KANJI => self.kanji += 1,
            content::KIND_GRAMMAR => self.grammar += 1,
            _ => {}
        }
    }

    pub fn total(&self) -> i64 {
        self.words + self.kanji + self.grammar
    }
}

/// Thời gian giới thiệu còn lại của bài mới hôm nay: mục chưa có lượt trả lời nào (sẽ có trang “Kiến
/// thức mới” trước khi hỏi), mỗi mục tính theo loại và cấp của chính mục đó (mẫu N2 lâu hơn mẫu N5).
fn intro_left_ms(conn: &Connection, ids: &HashSet<i64>, cost: &memory::IntroCost) -> Result<i64> {
    let answered = memory::first_answer_by_item(conn)?;
    let mut ms = 0;
    for id in ids.iter().filter(|id| !answered.contains_key(id)) {
        let Some(k) = content::item_kind(conn, *id)?
            .as_deref()
            .and_then(memory::intro_kind_index)
        else {
            continue;
        };
        ms += cost.item_ms(k, content::jlpt_level_of(conn, *id)?);
    }
    Ok(ms)
}

fn items_by_kind(conn: &Connection, ids: &HashSet<i64>) -> Result<ItemsByKind> {
    let mut out = ItemsByKind::default();
    for id in ids {
        if let Some(k) = content::item_kind(conn, *id)? {
            out.add(&k);
        }
    }
    Ok(out)
}

/// Thẻ «mới» nào thật sự là kiến thức mới của hôm nay. Thẻ kỹ năng mở thêm của mục đã học từ hôm trước
/// (thẻ nhớ lại) tuy chưa trả lời lần nào nhưng là ôn, không phải từ mới; mục sếp bấm học trước hôm
/// nay là bài mới dù trước đó bài dò ghi là lỗ hổng.
struct DayKinds {
    gaps: HashSet<i64>,
    known: HashSet<i64>,
}

impl DayKinds {
    fn load(conn: &Connection, today: NaiveDate) -> Result<DayKinds> {
        let extra = roadmap::extra_item_ids(conn, today)?;
        let start = day_start_utc(today);
        Ok(DayKinds {
            gaps: goal::gap_ids(conn)?
                .into_iter()
                .filter(|id| !extra.contains(id))
                .collect(),
            known: memory::first_answer_by_item(conn)?
                .into_iter()
                .filter(|(_, at)| *at < start)
                .map(|(id, _)| id)
                .collect(),
        })
    }

    fn of(&self, item: i64, state: &str) -> CardKind {
        if self.gaps.contains(&item) {
            CardKind::Gap
        } else if state != "new" {
            CardKind::Review
        } else if self.known.contains(&item) {
            CardKind::Skill
        } else {
            CardKind::New
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CardKind {
    Review,
    Gap,
    /// Kỹ năng mở thêm của mục đã học: hiện cùng khối ôn.
    Skill,
    New,
}

/// Phần còn lại của kế hoạch hôm nay, chỉ đọc (cho Lingora Coach): thẻ ôn đến hạn, thẻ lấp lỗ hổng,
/// thẻ mới còn lại và số mục mới còn lại theo loại.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanCounts {
    pub review_left: i64,
    pub gap_left: i64,
    pub new_cards_left: i64,
    pub new_items: ItemsByKind,
    /// Đã xong buổi 5 phút hôm nay.
    pub quick_done: bool,
    /// Đã có lượt trả lời hôm nay.
    pub studied_today: bool,
    /// Số thẻ mới đã học hôm nay (lượt đầu của thẻ ở trạng thái «mới»). Chiến lược viết đầu ngày kiểu
    /// «chưa vội mở bài mới» hết hợp khi sếp đã học bài mới (`coach::eligibility::strategy_holds`).
    #[serde(default)]
    pub new_cards_done: i64,
}

/// Kế hoạch còn lại lúc `now`. Chỉ đọc: không chọn thêm bài mới (việc đó của `GET /today`).
pub fn plan_counts(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<PlanCounts> {
    let hidden = super::undeliverable_items(conn)?;
    let kinds = DayKinds::load(conn, today)?;
    let mut out = PlanCounts::default();
    let mut new_items = HashSet::new();
    for c in memory::due_today(conn, now)? {
        if hidden.contains(&c.item_id) {
            continue;
        }
        match kinds.of(c.item_id, &c.state) {
            CardKind::Gap => out.gap_left += 1,
            CardKind::New => {
                out.new_cards_left += 1;
                new_items.insert(c.item_id);
            }
            CardKind::Review | CardKind::Skill => out.review_left += 1,
        }
    }
    out.new_items = items_by_kind(conn, &new_items)?;
    out.quick_done = crate::motivation::quick_finished_on(conn, today)?;
    let answers = memory::answers_between(
        conn,
        day_start_utc(today),
        day_start_utc(today + Duration::days(1)),
    )?;
    out.studied_today = !answers.is_empty();
    out.new_cards_done = answers
        .iter()
        .filter(|a| kinds.of(a.item_id, &a.state_before) == CardKind::New)
        .map(|a| a.card_id)
        .collect::<HashSet<_>>()
        .len() as i64;
    Ok(out)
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
    /// Số khối bắt buộc đang có và đã xong lúc đọc (không tính bài đọc). Khác `levels.goal` (mức đã ghi
    /// vào lịch, giữ cả ngày): thẻ đến hạn phát sinh sau khi đạt mục tiêu làm `plan_done` thành sai,
    /// nên màn Hôm nay không báo «đã xong» khi còn việc bắt buộc.
    pub required_done: i64,
    pub required_total: i64,
    /// Phần bắt buộc đã xong hết lúc đọc (và đã có lượt trả lời hôm nay).
    pub plan_done: bool,
    /// Số phút ước tính để xong phần bắt buộc còn lại (không tính bài đọc không bắt buộc). Khác với
    /// `goal_minutes_left`: số phút còn thiếu để đạt mục tiêu thời gian.
    pub minutes_left: i64,
    /// Số mục mới của hôm nay theo loại (đã học và còn lại), để nói «12 thẻ = 4 từ, 2 chữ, 2 mẫu».
    pub new_items: ItemsByKind,
    /// Số phút đã học hôm nay (mỗi câu tối đa 60 giây) và số phút mục tiêu mỗi ngày (nếu có mục tiêu).
    pub studied_minutes: i64,
    pub goal_minutes: Option<i64>,
    /// Số phút còn thiếu để đạt mục tiêu thời gian (0 khi đã đủ); `None` khi chưa có mục tiêu.
    pub goal_minutes_left: Option<i64>,
    /// Tầng lý do thứ nhất: một câu tóm tắt vì sao kế hoạch hôm nay như vậy.
    pub why_summary: Option<String>,
    /// Tầng thứ hai: các dòng «vì sao hôm nay học những bài này» (lý do từng bài nằm ở `picks`).
    pub why: Vec<String>,
    pub picks: Vec<TodayPick>,
    /// Mục tiêu hôm nay (C3): điểm giảng của kế hoạch dạy có các mục mới hôm nay, không phải mục tiêu
    /// của cả Unit. Rỗng khi Unit chưa có kế hoạch.
    pub focus: Vec<super::classroom::TodayFocus>,
    pub quota: roadmap::DailyQuota,
    pub warnings: Vec<String>,
    /// Living Roadmap: một câu khi ngày dự kiến đạt mục tiêu đổi đáng kể so với ảnh chụp trước (code
    /// tính, không quy nguyên nhân). `None` khi không đổi đáng kể.
    pub forecast_change: Option<roadmap::living::ForecastChange>,
}

fn minutes(ms: i64) -> i64 {
    (ms + 59_999) / 60_000
}

/// Số liệu thô của ngày (dùng chung cho màn hình và cho việc ghi mức của ngày).
struct Work {
    review_left: i64,
    review_done: i64,
    /// Thẻ kỹ năng mở thêm của mục đã học từ hôm trước: hiện trong khối ôn, bắt buộc để đạt mục tiêu,
    /// nhưng không phải thẻ đến hạn nên không đổi luật giữ chuỗi.
    skill_left: i64,
    skill_done: i64,
    gap_left: i64,
    gap_done: i64,
    new_left: i64,
    new_done: i64,
    /// Mục có thẻ mới hôm nay (đã học hoặc còn lại).
    new_item_ids: HashSet<i64>,
    answers_today: i64,
    reading_done: bool,
    reading_ready: bool,
    /// Đã chọn đủ số mục mới (từ, mẫu) của ngày, hoặc không còn ứng viên để chọn thêm.
    quota_filled: bool,
}

impl Work {
    /// Mọi thẻ của khối ôn hôm nay (đã làm và còn lại).
    fn review_total(&self) -> i64 {
        self.review_left + self.review_done + self.skill_left + self.skill_done
    }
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
    let kinds = DayKinds::load(conn, today)?;
    let mut review_left = 0;
    let mut skill_left = 0;
    let mut gap_left = 0;
    let mut new_left = 0;
    let mut new_item_ids = HashSet::new();
    for c in memory::due_today(conn, now)? {
        if hidden.contains(&c.item_id) {
            continue;
        }
        match kinds.of(c.item_id, &c.state) {
            CardKind::Gap => gap_left += 1,
            CardKind::New => {
                new_left += 1;
                new_item_ids.insert(c.item_id);
            }
            CardKind::Skill => skill_left += 1,
            CardKind::Review => review_left += 1,
        }
    }
    let answers = memory::answers_between(conn, start, end)?;
    let mut review_cards = HashSet::new();
    let mut skill_cards = HashSet::new();
    let mut gap_cards = HashSet::new();
    let mut new_cards = HashSet::new();
    for a in &answers {
        match kinds.of(a.item_id, &a.state_before) {
            CardKind::Gap => {
                gap_cards.insert(a.card_id);
            }
            CardKind::New => {
                new_cards.insert(a.card_id);
                new_item_ids.insert(a.item_id);
            }
            CardKind::Skill => {
                skill_cards.insert(a.card_id);
            }
            CardKind::Review => {
                review_cards.insert(a.card_id);
            }
        }
    }
    // Thẻ kỹ năng vừa học hôm nay rồi lặp lại trong ngày: đếm một lần.
    review_cards.retain(|c| !skill_cards.contains(c));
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
        skill_left,
        skill_done: skill_cards.len() as i64,
        gap_left,
        gap_done: gap_cards.len() as i64,
        new_left,
        new_done: new_cards.len() as i64,
        new_item_ids,
        answers_today: answers.len() as i64 + attempts,
        reading_done: attempts > 0,
        reading_ready,
        quota_filled,
    })
}

/// Khối bắt buộc của ngày (mã khối, đã xong). Dùng chung cho thanh mục tiêu ngày và mức «đạt mục tiêu».
fn required_blocks(w: &Work) -> Vec<(&'static str, bool)> {
    let mut out = Vec::new();
    if w.review_total() > 0 {
        out.push((BLOCK_REVIEW, w.review_left + w.skill_left == 0));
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
    let new_block_done =
        w.new_left + w.skill_left == 0 && w.quota_filled && w.new_done + w.skill_done > 0;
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
    if w.skill_left + w.skill_done > 0 {
        out.push(format!(
            "{} thẻ hỏi thêm một kỹ năng của mục sếp đã học, không phải từ mới.",
            w.skill_left + w.skill_done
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
            "{probes} mục “đã biết” trả lời sai câu dò nên quay lại lịch học."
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
    let intro_left = intro_left_ms(conn, &w.new_item_ids, &memory::intro_cost(conn)?)?;
    let new_ids: Vec<i64> = w.new_item_ids.iter().copied().collect();
    let day_plans = super::classroom::DayPlans::load(conn, &new_ids, today, now)?;
    // C4: bài luyện có hướng dẫn còn lại của kế hoạch dạy, cùng ngân sách với bài mới.
    let guided_left = super::guided::left_for(&day_plans, conn, &w.new_item_ids)? as i64
        * super::guided::cost_ms(conn)?;
    let mut blocks = Vec::new();
    for (key, done) in required_blocks(&w) {
        let (title, done_count, left, mins) = match key {
            BLOCK_REVIEW => (
                "Ôn thẻ đến hạn",
                w.review_done + w.skill_done,
                w.review_left + w.skill_left,
                minutes((w.review_left + w.skill_left) * spc),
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
                minutes(w.new_left * spc * ANSWERS_PER_NEW_CARD_TODAY + intro_left + guided_left),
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
    let minutes_left = required_minutes_left(&blocks);
    let (required_done, required_total) = required_progress(&blocks);
    let plan_done = if required_total > 0 {
        required_done == required_total && w.answers_today > 0
    } else {
        levels.goal
    };
    let new_items = items_by_kind(conn, &w.new_item_ids)?;
    let focus = day_plans.focus(conn, &w.new_item_ids)?;
    let studied_minutes =
        crate::motivation::time::minutes_of(crate::motivation::time::seconds_on(conn, today)?);
    let scored = picks_on(conn, today)?;
    // Mục đang hiện hôm nay mà chưa có nghĩa tiếng Việt: xếp việc soạn ở nền (rẻ, không trùng).
    let shown: Vec<i64> = scored.iter().map(|p| p.item_id).collect();
    prefetch::best_effort(prefetch::enqueue_shown(conn, &shown, now));
    // Mẫu ngữ pháp của bài hôm nay: soạn trước bài giảng khi đã có giải thích (C2).
    prefetch::best_effort(prefetch::enqueue_lessons(conn, &shown, now));
    let mut picks = Vec::new();
    for p in &scored {
        let (kind, text) = item_text(conn, p.item_id)?;
        let text = if kind == content::KIND_GRAMMAR {
            content::grammar::display_pattern_of(conn, p.item_id, &text)?
        } else {
            text
        };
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
            score: p.score.clone(),
        });
    }
    let why = why(conn, &picks, &scored, &w)?;
    let n_scored = scored.iter().filter(|p| p.score.is_some()).count() as i64;
    let goal_minutes = g.as_ref().map(|g| g.minutes_per_day);
    // Ảnh chụp dự báo của ngày: chỉ tính lại khi có lượt trả lời mới kể từ lần chụp trước.
    if let Err(e) = roadmap::living::refresh(conn, now, today) {
        tracing::warn!("không chụp được dự báo của ngày: {e:#}");
    }
    let forecast_change = roadmap::living::change(conn, today)?;
    Ok(Today {
        forecast_change,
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
        required_done,
        required_total,
        plan_done,
        new_items,
        studied_minutes,
        goal_minutes,
        goal_minutes_left: goal_minutes.map(|m| goal_minutes_left(m, studied_minutes)),
        why_summary: why_summary(w.review_total(), w.gap_left + w.gap_done, n_scored),
        why,
        picks,
        focus,
        quota,
    })
}

/// Số phút còn thiếu để đạt mục tiêu thời gian của ngày (không âm).
pub fn goal_minutes_left(goal_minutes: i64, studied_minutes: i64) -> i64 {
    (goal_minutes - studied_minutes).max(0)
}

/// Tầng lý do thứ nhất: «Hôm nay ôn 12 thẻ đến hạn để nhớ lâu, lấp 3 lỗ hổng rồi học 6 bài mới theo
/// lộ trình.» `None` khi không có gì trong kế hoạch.
pub fn why_summary(reviews: i64, gaps: i64, new_scored: i64) -> Option<String> {
    let mut bits = Vec::new();
    if reviews > 0 {
        bits.push(format!("ôn {reviews} thẻ đến hạn để nhớ lâu"));
    }
    if gaps > 0 {
        bits.push(format!("lấp {gaps} lỗ hổng trước bài mới"));
    }
    if new_scored > 0 {
        bits.push(format!(
            "học {new_scored} bài mới theo lộ trình của mục tiêu"
        ));
    }
    let list = match bits.len() {
        0 => return None,
        1 => bits.remove(0),
        _ => {
            let last = bits.pop().unwrap_or_default();
            format!("{} rồi {last}", bits.join(", "))
        }
    };
    Some(format!("Hôm nay {list}."))
}

/// Khối bắt buộc đã xong và tổng số khối bắt buộc lúc đọc (bài đọc và thẻ mới của lô «Học thêm»
/// không tính).
pub fn required_progress(blocks: &[Block]) -> (i64, i64) {
    let req = blocks.iter().filter(|b| b.required);
    let total = req.clone().count() as i64;
    let done = req.filter(|b| b.done).count() as i64;
    (done, total)
}

/// Số phút còn lại của phần bắt buộc: khối không bắt buộc (bài đọc, thẻ mới sau khi đã đạt mục
/// tiêu) không tính.
pub fn required_minutes_left(blocks: &[Block]) -> i64 {
    blocks
        .iter()
        .filter(|b| !b.done && b.required)
        .map(|b| b.minutes)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(key: &str, minutes: i64, done: bool, required: bool) -> Block {
        Block {
            key: key.into(),
            title: key.into(),
            done_count: 0,
            total: 1,
            minutes,
            done,
            required,
            link: String::new(),
        }
    }

    #[test]
    fn time_goal_and_required_plan_are_counted_apart() {
        // 5/20 phút: còn 15 phút để đạt mục tiêu thời gian, dù phần bắt buộc chỉ còn khoảng 6 phút.
        assert_eq!(goal_minutes_left(20, 5), 15);
        assert_eq!(goal_minutes_left(20, 25), 0);
    }

    #[test]
    fn why_summary_names_each_part_of_the_plan_once() {
        assert_eq!(
            why_summary(12, 3, 6).as_deref(),
            Some(
                "Hôm nay ôn 12 thẻ đến hạn để nhớ lâu, lấp 3 lỗ hổng trước bài mới rồi học 6 bài mới \
                 theo lộ trình của mục tiêu."
            )
        );
        assert_eq!(
            why_summary(4, 0, 0).as_deref(),
            Some("Hôm nay ôn 4 thẻ đến hạn để nhớ lâu.")
        );
        assert_eq!(
            why_summary(0, 0, 2).as_deref(),
            Some("Hôm nay học 2 bài mới theo lộ trình của mục tiêu.")
        );
        assert_eq!(why_summary(0, 0, 0), None);
    }

    #[test]
    fn minutes_left_counts_only_unfinished_required_blocks() {
        let blocks = vec![
            block(BLOCK_REVIEW, 1, false, true),
            block(BLOCK_NEW, 3, false, true),
            block(BLOCK_READING, 4, false, false),
        ];
        assert_eq!(required_minutes_left(&blocks), 4, "bài đọc không bắt buộc");
        let blocks = vec![
            block(BLOCK_REVIEW, 0, true, true),
            block(BLOCK_NEW, 3, false, false),
            block(BLOCK_READING, 4, false, false),
        ];
        assert_eq!(required_minutes_left(&blocks), 0);
        assert_eq!(required_minutes_left(&[]), 0);
    }

    #[test]
    fn required_progress_ignores_reading_and_extra_new_cards() {
        let blocks = vec![
            block(BLOCK_REVIEW, 1, false, true),
            block(BLOCK_GAPS, 0, true, true),
            block(BLOCK_NEW, 0, true, true),
            block(BLOCK_READING, 4, false, false),
        ];
        assert_eq!(required_progress(&blocks), (2, 3));
        let blocks = vec![
            block(BLOCK_REVIEW, 0, true, true),
            block(BLOCK_NEW, 3, false, false),
        ];
        assert_eq!(required_progress(&blocks), (1, 1));
        assert_eq!(required_progress(&[]), (0, 0));
    }
}
