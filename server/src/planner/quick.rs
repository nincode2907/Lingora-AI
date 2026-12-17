//! Gói câu cho buổi 5 phút (Lingora Quick). Chỉ dùng nội dung đã lưu, không gọi AI: ngắt
//! codex-server vẫn học được.
//!
//! - Cỡ gói: 300 giây chia cho trung vị thời gian trả lời thật (mỗi câu tính tối đa 60 giây;
//!   chưa có dữ liệu thì 12 giây một câu), giới hạn [`MIN_CARDS`]–[`MAX_CARDS`] câu.
//! - Gói phải đủ dài đúng 5 phút (ticket #54), lấp theo thứ tự:
//!   1. câu kiểm tra lại đã tới ngày (như ở Ôn tập), rồi thẻ đến hạn gấp nhất (hạn sớm nhất);
//!   2. còn chỗ thì xếp thêm mục mới chưa có trong lịch, nhiều mục miễn còn trong suất từ mới của
//!      ngày ([`roadmap::daily_quota`] trừ số từ đã xếp hôm nay, kể cả từ Quick tự xếp; hết suất thì
//!      chỉ còn 1 mục khi gói chưa có mục mới và hôm nay chưa xếp mục mới nào). Thẻ mới đã đến hạn
//!      sẵn (mục Hôm nay đã xếp, bài vừa thêm vào lịch) đã tính suất lúc xếp nên vào ở bước 1;
//!   3. vẫn còn chỗ thì lấp bằng thẻ đã học nhưng chưa đến hạn, theo mục đích (nhanxet 14/12/2026:
//!      Quick để giữ thói quen, không lấp cho đủ 5 phút bằng mọi giá), mỗi thẻ gắn nhãn theo [`Fill`]:
//!      a. «Củng cố»: kỹ năng còn lỗ hổng chưa khắc phục ([`weak::open_gaps`]), giai đoạn thấp trước;
//!      b. «Phân biệt»: một cặp mẫu dễ nhầm đã học, chưa ôn trong ngày ([`contrast::filler_steps`]);
//!      c. «Vận dụng»: thẻ «dùng trong câu» của mẫu mới học trong [`APPLY_DAYS`] ngày (câu khác lần trước);
//!      d. «Ôn sớm»: còn lại, độ nhớ FSRS thấp nhất trước ([`Pack::early`]).
//!      Đây là ôn sớm để củng cố, không phải kiểm chứng trí nhớ dài hạn: lượt đúng ngay sau buổi học
//!      không làm lỗ hổng thành «đã nhớ» (xem [`weak::GapStage`], cần khoảng nghỉ).
//! - Hết cả ba nguồn thì gói ngắn hơn cỡ ước, kèm lý do ([`Pack::short_reason`]).
//! - Thứ tự «buổi học có đà» theo độ nhớ FSRS: dễ trước, khó giữa, nhẹ cuối.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use anyhow::Result;
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::Connection;
use serde::Serialize;

use super::{
    contrast, contrast_front, picked_kind_on, picked_on, probe, recheck_cards, record_pick,
    record_pick_scored, roadmap, score, spread_by, undeliverable_items, unlock_recall_cards,
    PICK_DAILY, PICK_QUICK, START_LEVEL, WORD_SKILLS,
};
use crate::assessment::weak;
use crate::content::{self, lesson, LANG_JA};
use crate::memory::{self, CardRow, MAX_COUNTED_MS};
use crate::profile;

pub const QUICK_SECONDS: i64 = 300;
pub const DEFAULT_SECONDS_PER_CARD: i64 = 12;
pub const MIN_CARDS: usize = 8;
pub const MAX_CARDS: usize = 30;
/// Số lượt trả lời gần nhất dùng để đo thời gian mỗi câu.
pub const RESPONSE_SAMPLE: i64 = 200;
/// Mẫu «mới học» cho câu vận dụng: lượt đầu trong chừng này ngày.
pub const APPLY_DAYS: i64 = 3;
/// Số cặp đối chiếu chủ động tối đa khi lấp chỗ trống.
pub const FILL_CONTRAST_PAIRS: usize = 1;

/// Câu khi cả buổi chỉ là củng cố và ôn sớm.
pub const FILL_NOTE: &str =
    "Đã xong thẻ đến hạn và suất mục mới hôm nay: buổi này là củng cố và ôn sớm, \
                             giúp nhớ chắc hơn, không làm lộ trình ngắn lại.";

/// Buổi 5 phút kế tiếp sẽ gồm gì, để nút «Học thêm 5 phút» nói rõ trước khi bấm. Chỉ đọc, không xếp
/// mục nào.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NextPreview {
    /// Thẻ ôn đến hạn (không tính thẻ mới).
    pub due: usize,
    /// Mục mới còn trong suất hôm nay (đã xếp chưa học, cộng phần suất từ mới còn lại).
    pub new_items: usize,
    /// `review` (còn thẻ đến hạn), `new` (còn mục mới trong suất) hoặc `fill` (chỉ củng cố, ôn sớm).
    pub kind: &'static str,
    pub line: String,
    /// Đã xong phần hôm nay và có lộ trình đã chốt: mời học trước bài ngày mai.
    pub can_learn_ahead: bool,
}

/// Buổi kế tiếp sẽ gồm gì (xem [`NextPreview`]).
pub fn preview(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<NextPreview> {
    let hidden = undeliverable_items(conn)?;
    let due_cards: Vec<CardRow> = memory::due_today(conn, now)?
        .into_iter()
        .filter(|c| !hidden.contains(&c.item_id))
        .collect();
    let mut due = 0;
    let mut scheduled: HashSet<i64> = HashSet::new();
    for c in &due_cards {
        if c.state == "new" && !memory::item_reviewed(conn, c.item_id)? {
            scheduled.insert(c.item_id);
        } else {
            due += 1;
        }
    }
    let budget = new_budget(conn, now, today, scheduled.is_empty())?;
    let new_items = scheduled.len()
        + if budget > 0 {
            budget.min(new_available(conn)?)
        } else {
            0
        };
    let (kind, line) = match (due, new_items) {
        (0, 0) => ("fill", FILL_NOTE.replace("buổi này", "buổi tiếp theo")),
        (d, 0) => ("review", format!("Buổi tiếp theo: ôn {d} thẻ đến hạn.")),
        (0, n) => (
            "new",
            format!("Buổi tiếp theo: học tới {n} mục mới còn trong suất hôm nay."),
        ),
        (d, n) => (
            "review",
            format!("Buổi tiếp theo: ôn {d} thẻ đến hạn, rồi học tới {n} mục mới còn trong suất hôm nay."),
        ),
    };
    let can_learn_ahead =
        kind == "fill" && profile::goal::current_goal(conn)?.is_some() && roadmap::finalized(conn)?;
    Ok(NextPreview {
        due,
        new_items,
        kind,
        line,
        can_learn_ahead,
    })
}

/// Mục đích của một câu lấp chỗ trống (thẻ chưa đến hạn thêm vào khi đã hết thẻ đến hạn và hết suất
/// mục mới), theo thứ tự ưu tiên.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fill {
    /// Củng cố kỹ năng còn lỗ hổng.
    Weak,
    /// Luyện phân biệt hai mẫu dễ nhầm.
    Contrast,
    /// Vận dụng mẫu vừa học trong một câu khác.
    Apply,
    /// Ôn sớm khi không có hoạt động nào phù hợp hơn.
    Early,
}

/// Thẻ vừa trả lời trong chừng này phút không dùng để lấp chỗ: hỏi lại ngay chỉ là nhớ đáp án vừa thấy.
const FILL_REST_MINUTES: i64 = 60;

/// Số buổi Lingora Quick sếp đã mở.
pub fn session_count(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM study_session WHERE kind = 'quick'",
        [],
        |r| r.get(0),
    )?)
}

/// Thời gian mỗi câu (mili giây): trung bình của các lượt gần nhất, mỗi lượt tính tối đa 60 giây, cùng
/// cách đếm với «phút đã học». Không dùng trung vị: câu ngữ pháp và câu khó kéo dài làm trung vị chỉ
/// bằng nửa thời gian thật, nên số phút, suất học mới và ngày dự kiến đều lạc quan quá.
pub fn seconds_per_card_ms(recent_ms: &[i64]) -> i64 {
    if recent_ms.is_empty() {
        return DEFAULT_SECONDS_PER_CARD * 1000;
    }
    let total: i64 = recent_ms
        .iter()
        .map(|ms| (*ms).clamp(0, MAX_COUNTED_MS))
        .sum();
    (total / recent_ms.len() as i64).max(1000)
}

/// Cỡ gói cho 5 phút.
pub fn target_size(recent_ms: &[i64]) -> usize {
    let per = seconds_per_card_ms(recent_ms);
    let n = ((QUICK_SECONDS * 1000) as f64 / per as f64).round() as usize;
    n.clamp(MIN_CARDS, MAX_CARDS)
}

#[derive(Debug, Clone)]
pub struct Pack {
    pub cards: Vec<CardRow>,
    /// Cỡ gói ước cho 5 phút.
    pub target: usize,
    /// Mục mới đầu tiên của gói (nếu có); đủ danh sách ở `new_items`.
    pub new_item: Option<i64>,
    /// Mọi mục mới của gói (mục chưa có thẻ nào từng được ôn), theo thứ tự thêm.
    pub new_items: Vec<i64>,
    /// Id các thẻ «ôn sớm» (chưa đến hạn, thêm vào khi hết thẻ đến hạn và hết suất mục mới, không có
    /// mục đích nào khác phù hợp hơn).
    pub early: Vec<i64>,
    /// Mục đích của mọi thẻ lấp chỗ trống theo id thẻ (kể cả thẻ «ôn sớm»).
    pub fill: HashMap<i64, Fill>,
    /// Cả gói chỉ là củng cố và ôn sớm: câu nói rõ buổi này không làm lộ trình ngắn lại.
    pub fill_note: Option<String>,
    /// Gói ngắn hơn cỡ ước: lý do (hết nội dung thật để học lúc này). Gói rỗng thì không có.
    pub short_reason: Option<String>,
    /// Thời gian mỗi câu dùng để ước cỡ gói (mili giây).
    pub ms_per_card: i64,
    /// Một câu dò cho mục «đã biết» (nếu còn mục để dò), xen vào giữa gói.
    pub probe: Option<probe::ProbeCard>,
    /// Bước đối chiếu cặp dễ nhầm theo id thẻ (xem [`contrast`]); các thẻ này đứng đầu gói, mỗi cặp
    /// hai thẻ liền nhau.
    pub contrast: HashMap<i64, contrast::Step>,
}

/// Dựng gói câu cho một buổi 5 phút.
pub fn build_pack(conn: &mut Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<Pack> {
    unlock_recall_cards(conn, now, today)?;
    let recent = memory::recent_response_ms(conn, RESPONSE_SAMPLE)?;
    let ms_per_card = seconds_per_card_ms(&recent);
    let target = target_size(&recent);
    let hidden = undeliverable_items(conn)?;
    let mut new_items: Vec<i64> = Vec::new();
    // Câu kiểm tra lại đã tới ngày vào gói trước (kể cả thẻ chưa đến hạn FSRS), cùng quy tắc với Ôn tập.
    let mut cards: Vec<CardRow> = recheck_cards(conn, today, &hidden)?;
    // Bước đối chiếu cặp dễ nhầm đứng đầu gói (tối đa 2 cặp, ngoài cỡ gói); hai thẻ của một cặp luôn
    // liền nhau, không qua xếp theo độ dễ.
    let (steps, contrast_cards) = contrast_front(conn, today, &hidden)?;
    cards.retain(|c| !steps.contains_key(&c.id));
    cards.truncate(target);
    for c in memory::due_today(conn, now)? {
        if cards.len() >= target {
            break;
        }
        if hidden.contains(&c.item_id)
            || cards.iter().any(|x| x.id == c.id)
            || steps.contains_key(&c.id)
        {
            continue;
        }
        // Thẻ mới của mục đã xếp vào lịch (Hôm nay, bài học) đã tính vào suất lúc xếp nên vào gói như
        // thẻ đến hạn khác. «Mới» tính theo cả mục: thẻ vừa mở của từ đã học không phải mục mới.
        if c.state == "new"
            && !memory::item_reviewed(conn, c.item_id)?
            && !new_items.contains(&c.item_id)
        {
            new_items.push(c.item_id);
        }
        cards.push(c);
    }
    // Còn chỗ: xếp thêm mục chưa có trong lịch (từ bài đã soạn, rồi theo lộ trình) cho tới khi đủ gói
    // hoặc hết suất còn lại của ngày. Suất tính cả từ Quick đã tự xếp hôm nay (kể cả từ bài soạn sẵn).
    let budget = new_budget(conn, now, today, new_items.is_empty())?;
    let mut added = 0;
    while cards.len() < target && added < budget {
        let Some(item) = pick_new_item(conn, now, today)? else {
            break;
        };
        added += 1;
        new_items.push(item);
        for c in memory::cards_of_item(conn, item)? {
            let is_word_skill = WORD_SKILLS.iter().any(|s| s.as_str() == c.skill);
            if is_word_skill && cards.len() < target && !cards.iter().any(|x| x.id == c.id) {
                cards.push(c);
            }
        }
    }
    // Vẫn còn chỗ: lấp bằng thẻ đã học chưa đến hạn, theo mục đích (xem [`Fill`]).
    let mut contrast_cards = contrast_cards;
    let mut steps = steps;
    let mut fill: HashMap<i64, Fill> = HashMap::new();
    let mut early = Vec::new();
    let mut rested = false;
    let due_front = contrast_cards.len();
    if cards.len() < target {
        rested = fill_pack(
            conn,
            now,
            today,
            target,
            &hidden,
            &mut cards,
            &mut steps,
            &mut contrast_cards,
            &mut fill,
        )?;
        early = cards
            .iter()
            .filter(|c| fill.get(&c.id) == Some(&Fill::Early))
            .map(|c| c.id)
            .collect();
    }
    let front_fill = fill.values().filter(|k| **k == Fill::Contrast).count();
    let has_due = cards.iter().any(|c| !fill.contains_key(&c.id));
    let short_reason = short_reason(
        cards.len() + front_fill,
        target,
        !new_items.is_empty(),
        rested,
    );
    let probe = if cards.is_empty() {
        None
    } else {
        probe::todays(conn, now, today, 1)?.into_iter().next()
    };
    // Việc của hôm nay (đến hạn, mục mới) đứng trước, câu lấp chỗ đứng sau: buổi dừng giữa chừng thì
    // phần cần học vẫn xong.
    let filler_front = contrast_cards.split_off(due_front);
    let (filler, main): (Vec<CardRow>, Vec<CardRow>) =
        cards.into_iter().partition(|c| fill.contains_key(&c.id));
    let mut ordered = contrast_cards;
    ordered.extend(arrange_by_ease(main, now));
    ordered.extend(filler_front);
    ordered.extend(arrange_by_ease(filler, now));
    let fill_note =
        (!ordered.is_empty() && !has_due && due_front == 0).then(|| FILL_NOTE.to_string());
    Ok(Pack {
        cards: ordered,
        target,
        new_item: new_items.first().copied(),
        new_items,
        early,
        fill,
        fill_note,
        short_reason,
        ms_per_card,
        probe,
        contrast: steps,
    })
}

/// Lấp phần còn trống của gói bằng thẻ đã học chưa đến hạn, theo thứ tự [`Fill`]. Cặp đối chiếu đứng
/// đầu phần lấp chỗ (thêm vào `steps`, `front`) và tính vào cỡ gói. Thẻ vừa trả lời trong
/// [`FILL_REST_MINUTES`] phút để dành cho lúc khác, trừ khi không còn thẻ nào khác để học. Trả `true`
/// khi có thẻ bị để dành như vậy.
#[allow(clippy::too_many_arguments)]
fn fill_pack(
    conn: &Connection,
    now: DateTime<Utc>,
    today: NaiveDate,
    target: usize,
    hidden: &HashSet<i64>,
    cards: &mut Vec<CardRow>,
    steps: &mut HashMap<i64, contrast::Step>,
    front: &mut Vec<CardRow>,
    fill: &mut HashMap<i64, Fill>,
) -> Result<bool> {
    let mut pool: Vec<(f64, CardRow)> = memory::learned_not_due(conn, now)?
        .into_iter()
        .filter(|c| {
            !hidden.contains(&c.item_id)
                && !steps.contains_key(&c.id)
                && !cards.iter().any(|x| x.id == c.id)
        })
        .map(|c| (c.retrievability(now).unwrap_or(1.0), c))
        .collect();
    let rest_from = now - chrono::Duration::minutes(FILL_REST_MINUTES);
    let just_seen = |c: &CardRow| c.last_review.is_some_and(|t| t > rest_from);
    let total = pool.len();
    if !cards.is_empty() || !front.is_empty() || pool.iter().any(|(_, c)| !just_seen(c)) {
        pool.retain(|(_, c)| !just_seen(c));
    }
    let rested = pool.len() < total;
    pool.sort_by(|a, b| {
        a.0.partial_cmp(&b.0)
            .unwrap_or(Ordering::Equal)
            .then(a.1.due.cmp(&b.1.due))
            .then(a.1.id.cmp(&b.1.id))
    });
    let mut filled = 0usize;
    let room = |filled: usize, cards: &Vec<CardRow>| target.saturating_sub(cards.len() + filled);
    let take =
        |c: &CardRow, kind: Fill, cards: &mut Vec<CardRow>, fill: &mut HashMap<i64, Fill>| {
            fill.insert(c.id, kind);
            cards.push(c.clone());
        };
    // a. Củng cố: kỹ năng còn lỗ hổng, giai đoạn thấp trước, rồi độ nhớ thấp trước.
    let mut ids: Vec<i64> = pool.iter().map(|(_, c)| c.item_id).collect();
    ids.sort_unstable();
    ids.dedup();
    let gaps = weak::open_gaps(conn, &ids, now)?;
    let mut weak_cards: Vec<(weak::GapStage, usize)> = pool
        .iter()
        .enumerate()
        .filter_map(|(i, (_, c))| gaps.get(&(c.item_id, c.skill.clone())).map(|s| (*s, i)))
        .collect();
    weak_cards.sort();
    for (_, i) in weak_cards {
        if room(filled, cards) == 0 {
            break;
        }
        take(&pool[i].1, Fill::Weak, cards, fill);
    }
    // b. Phân biệt: một cặp mẫu dễ nhầm, cần đủ chỗ cho cả hai câu.
    if room(filled, cards) >= 2 {
        let taken: HashSet<i64> = cards
            .iter()
            .chain(front.iter())
            .map(|c| c.item_id)
            .collect();
        let candidates: Vec<CardRow> = pool
            .iter()
            .map(|(_, c)| c.clone())
            .filter(|c| !fill.contains_key(&c.id))
            .collect();
        for step in contrast::filler_steps(
            conn,
            &candidates,
            today,
            hidden,
            &taken,
            FILL_CONTRAST_PAIRS,
        )? {
            if cards.iter().any(|x| x.id == step.card.id) {
                continue;
            }
            fill.insert(step.card.id, Fill::Contrast);
            front.push(step.card.clone());
            steps.insert(step.card.id, step);
            filled += 1;
        }
    }
    let used = |c: &CardRow, fill: &HashMap<i64, Fill>| fill.contains_key(&c.id);
    // c. Vận dụng: thẻ «dùng trong câu» của mẫu mới học.
    let first = memory::first_answer_by_item(conn)?;
    let recent = now - chrono::Duration::days(APPLY_DAYS);
    for (_, c) in &pool {
        if room(filled, cards) == 0 {
            break;
        }
        let fresh = first.get(&c.item_id).is_some_and(|t| *t >= recent);
        if c.skill == memory::Skill::Usage.as_str() && fresh && !used(c, fill) {
            take(c, Fill::Apply, cards, fill);
        }
    }
    // d. Ôn sớm: còn lại, độ nhớ thấp nhất trước.
    for (_, c) in &pool {
        if room(filled, cards) == 0 {
            break;
        }
        if !used(c, fill) {
            take(c, Fill::Early, cards, fill);
        }
    }
    Ok(rested)
}

/// Số mục mới Quick còn được tự xếp: suất từ mới của ngày trừ số từ đã xếp hôm nay (lượt chọn hằng
/// ngày và lượt Quick tự xếp). Hết suất thì chỉ còn tối thiểu 1 mục như luật cũ, khi gói chưa có mục
/// mới nào và hôm nay chưa xếp mục mới nào.
fn new_budget(
    conn: &Connection,
    now: DateTime<Utc>,
    today: NaiveDate,
    pack_has_no_new: bool,
) -> Result<usize> {
    let quota = roadmap::daily_quota(conn, now, today)?;
    let picked = picked_on(conn, today)? + picked_kind_on(conn, today, PICK_QUICK)?;
    let left = usize::try_from(quota.words - picked).unwrap_or(0);
    Ok(if left == 0 && pack_has_no_new && picked == 0 {
        1
    } else {
        left
    })
}

/// Lý do gói ngắn hơn cỡ ước. `has_new`: gói có mục mới (nên không nói «hết suất mục mới»); `rested`:
/// còn thẻ đã học nhưng vừa trả lời xong nên để dành. Gói đủ cỡ hoặc rỗng (giao diện đã có màn «chưa
/// có gì để học») thì không có.
pub fn short_reason(len: usize, target: usize, has_new: bool, rested: bool) -> Option<String> {
    (len > 0 && len < target).then(|| {
        let new = if has_new {
            "đây là mọi thẻ đến hạn và mục mới còn lại của hôm nay"
        } else {
            "đã hết thẻ đến hạn, hết suất mục mới của hôm nay"
        };
        let old = if rested {
            "các thẻ khác sếp vừa trả lời xong, để dành cho lúc khác"
        } else {
            "không còn thẻ đã học để ôn sớm"
        };
        format!("Lúc này chỉ có {len} câu: {new}; {old}.")
    })
}

/// Số mục mới Quick còn lấy được (cùng nguồn với [`pick_new_item`], chỉ đọc): từ chưa học của bài đã
/// soạn, rồi từ theo lộ trình (lộ trình chưa chốt thì không có), không có mục tiêu thì từ N5 kế tiếp.
fn new_available(conn: &Connection) -> Result<usize> {
    let touched = profile::touched_items(conn)?;
    let retired = content::retired_items(conn)?;
    let fresh = |id: &i64| !touched.contains(id) && !retired.contains(id);
    let from_lessons = lesson::unscheduled_lesson_items(conn)?
        .into_iter()
        .filter(|id| fresh(id))
        .count();
    let from_order = match profile::goal::current_goal(conn)? {
        Some(_) if !roadmap::finalized(conn)? => 0,
        Some(g) => score::Context::load(conn, &g)?
            .candidates(content::KIND_WORD)
            .0
            .len(),
        None => content::word_candidates(conn, LANG_JA, START_LEVEL, true)?
            .iter()
            .filter(|w| fresh(&w.item_id))
            .count(),
    };
    Ok(from_lessons + from_order)
}

/// Một mục mới cho buổi 5 phút: từ chưa học đầu tiên của bài đã soạn (chưa thêm vào lịch), không
/// có thì từ N5 kế tiếp theo thứ tự học nếu ngày còn chỗ cho từ mới.
fn pick_new_item(
    conn: &mut Connection,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Option<i64>> {
    let tx = conn.transaction()?;
    let touched = profile::touched_items(&tx)?;
    let retired = content::retired_items(&tx)?;
    let fresh = |id: &i64| !touched.contains(id) && !retired.contains(id);
    let from_lesson = lesson::unscheduled_lesson_items(&tx)?
        .into_iter()
        .find(|id| fresh(id));
    let (item, kind, reason) = match from_lesson {
        Some(id) => (
            id,
            PICK_QUICK,
            "Mục mới của buổi 5 phút: từ chưa học đầu tiên trong bài đã soạn sẵn.".to_string(),
        ),
        None => {
            let quota = roadmap::daily_quota(&tx, now, today)?;
            if picked_on(&tx, today)? >= quota.words {
                return Ok(None);
            }
            match profile::goal::current_goal(&tx)? {
                // Lộ trình chưa chốt (khảo sát còn dở): chưa tự xếp mục mới.
                Some(_) if !roadmap::finalized(&tx)? => return Ok(None),
                Some(g) => {
                    let ctx = score::Context::load(&tx, &g)?;
                    let Some(s) = ctx.candidates(content::KIND_WORD).0.into_iter().next() else {
                        return Ok(None);
                    };
                    profile::start_learning(&tx, s.item.id, now)?;
                    for skill in WORD_SKILLS {
                        memory::ensure_card(&tx, s.item.id, skill, now)?;
                    }
                    let reason = format!(
                        "Mục mới của buổi 5 phút theo lộ trình: {} Tính vào {} từ mới của ngày.",
                        s.detail.reason(),
                        quota.words
                    );
                    record_pick_scored(
                        &tx,
                        s.item.id,
                        &reason,
                        PICK_DAILY,
                        Some(&s.detail),
                        now,
                        today,
                    )?;
                    tx.commit()?;
                    return Ok(Some(s.item.id));
                }
                None => {}
            }
            let next = content::word_candidates(&tx, LANG_JA, START_LEVEL, true)?
                .into_iter()
                .find(|w| fresh(&w.item_id));
            let Some(w) = next else {
                return Ok(None);
            };
            (
                w.item_id,
                PICK_DAILY,
                format!(
                    "Mục mới của buổi 5 phút: từ N{START_LEVEL} thông dụng kế tiếp theo thứ tự học; tính vào giới hạn {} từ mới mỗi ngày.",
                    quota.words
                ),
            )
        }
    };
    profile::start_learning(&tx, item, now)?;
    for skill in WORD_SKILLS {
        memory::ensure_card(&tx, item, skill, now)?;
    }
    record_pick(&tx, item, &reason, kind, now, today)?;
    tx.commit()?;
    Ok(Some(item))
}

/// Xếp gói theo độ nhớ FSRS lúc `now` (thẻ mới tính là khó nhất): phần đầu là các thẻ dễ nhất,
/// phần giữa là thẻ khó (tránh hai thẻ cùng mục liền nhau), phần cuối là nhóm dễ kế tiếp với thẻ
/// dễ hơn ở cuối cùng. Phần đầu và phần cuối cộng lại không quá nửa gói, nên câu đầu và câu cuối
/// không khó hơn trung vị của gói.
pub fn arrange_by_ease(cards: Vec<CardRow>, now: DateTime<Utc>) -> Vec<CardRow> {
    let mut scored: Vec<(f64, CardRow)> = cards
        .into_iter()
        .map(|c| (c.retrievability(now).unwrap_or(0.0), c))
        .collect();
    scored.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(Ordering::Equal)
            .then(a.1.due.cmp(&b.1.due))
            .then(a.1.id.cmp(&b.1.id))
    });
    let n = scored.len();
    if n <= 2 {
        return scored.into_iter().map(|(_, c)| c).collect();
    }
    let head_n = n.div_ceil(4);
    let tail_n = (n / 4).max(1);
    let mut it = scored.into_iter().map(|(_, c)| c);
    let head: Vec<CardRow> = it.by_ref().take(head_n).collect();
    let mut tail: Vec<CardRow> = it.by_ref().take(tail_n).collect();
    let middle: Vec<CardRow> = it.collect();
    tail.reverse();
    let mut out = head;
    out.extend(spread_by(middle, |c| c.item_id));
    out.extend(tail);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_follows_real_response_time() {
        assert_eq!(target_size(&[]), 25, "chưa có dữ liệu: 12 giây một câu");
        assert_eq!(target_size(&[10_000; 9]), 30);
        assert_eq!(target_size(&[20_000; 9]), 15);
        assert_eq!(target_size(&[60_000; 9]), 8);
        // Một câu bỏ quên 10 phút chỉ tính 60 giây.
        assert_eq!(target_size(&[15_000, 15_000, 600_000]), 10);
        // Phần lớn câu nhanh, vài câu ngữ pháp chậm: thời gian thật là trung bình, không phải trung vị.
        assert_eq!(seconds_per_card_ms(&[5_000, 5_000, 5_000, 25_000]), 10_000);
    }

    #[test]
    fn short_reason_only_when_pack_is_short_but_not_empty() {
        assert_eq!(short_reason(0, 25, false, false), None);
        assert_eq!(short_reason(25, 25, false, false), None);
        let r = short_reason(3, 25, false, false).unwrap();
        assert!(r.contains("3 câu") && r.contains("hết suất mục mới"), "{r}");
        let r = short_reason(3, 25, true, true).unwrap();
        assert!(!r.contains("hết suất") && r.contains("vừa trả lời"), "{r}");
    }
}
