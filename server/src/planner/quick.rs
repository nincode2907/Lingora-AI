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
//!   3. vẫn còn chỗ thì «ôn sớm»: thẻ đã học nhưng chưa đến hạn, độ nhớ FSRS thấp nhất trước, mỗi thẻ
//!      gắn nhãn «Ôn sớm» trên giao diện ([`Pack::early`]).
//! - Hết cả ba nguồn thì gói ngắn hơn cỡ ước, kèm lý do ([`Pack::short_reason`]).
//! - Thứ tự «buổi học có đà» theo độ nhớ FSRS: dễ trước, khó giữa, nhẹ cuối.

use std::cmp::Ordering;
use std::collections::HashMap;

use anyhow::Result;
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::Connection;

use super::{
    contrast, contrast_front, picked_kind_on, picked_on, probe, recheck_cards, record_pick,
    record_pick_scored, roadmap, score, spread_by, undeliverable_items, unlock_recall_cards,
    PICK_DAILY, PICK_QUICK, START_LEVEL, WORD_SKILLS,
};
use crate::content::{self, lesson, LANG_JA};
use crate::memory::{self, CardRow, MAX_COUNTED_MS};
use crate::profile;

pub const QUICK_SECONDS: i64 = 300;
pub const DEFAULT_SECONDS_PER_CARD: i64 = 12;
pub const MIN_CARDS: usize = 8;
pub const MAX_CARDS: usize = 30;
/// Số lượt trả lời gần nhất dùng để đo thời gian mỗi câu.
pub const RESPONSE_SAMPLE: i64 = 200;

/// Thời gian mỗi câu (mili giây): trung vị của các lượt gần nhất, mỗi lượt tính tối đa 60 giây.
/// Số buổi Lingora Quick sếp đã mở.
pub fn session_count(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM study_session WHERE kind = 'quick'",
        [],
        |r| r.get(0),
    )?)
}

pub fn seconds_per_card_ms(recent_ms: &[i64]) -> i64 {
    if recent_ms.is_empty() {
        return DEFAULT_SECONDS_PER_CARD * 1000;
    }
    let mut v: Vec<i64> = recent_ms
        .iter()
        .map(|ms| (*ms).clamp(0, MAX_COUNTED_MS))
        .collect();
    v.sort_unstable();
    let n = v.len();
    let median = if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2
    };
    median.max(1000)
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
    /// Id các thẻ «ôn sớm» (chưa đến hạn, thêm vào khi hết thẻ đến hạn và hết suất mục mới).
    pub early: Vec<i64>,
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
    for c in memory::due_cards(conn, now)? {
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
    // Vẫn còn chỗ: ôn sớm thẻ đã học, độ nhớ thấp nhất trước.
    let mut early = Vec::new();
    if cards.len() < target {
        let mut pool: Vec<(f64, CardRow)> = memory::learned_not_due(conn, now)?
            .into_iter()
            .filter(|c| {
                !hidden.contains(&c.item_id)
                    && !steps.contains_key(&c.id)
                    && !cards.iter().any(|x| x.id == c.id)
            })
            .map(|c| (c.retrievability(now).unwrap_or(1.0), c))
            .collect();
        pool.sort_by(|a, b| {
            a.0.partial_cmp(&b.0)
                .unwrap_or(Ordering::Equal)
                .then(a.1.due.cmp(&b.1.due))
                .then(a.1.id.cmp(&b.1.id))
        });
        for (_, c) in pool.into_iter().take(target - cards.len()) {
            early.push(c.id);
            cards.push(c);
        }
    }
    let short_reason = short_reason(cards.len(), target);
    let probe = if cards.is_empty() {
        None
    } else {
        probe::todays(conn, now, today, 1)?.into_iter().next()
    };
    let mut ordered = contrast_cards;
    ordered.extend(arrange_by_ease(cards, now));
    Ok(Pack {
        cards: ordered,
        target,
        new_item: new_items.first().copied(),
        new_items,
        early,
        short_reason,
        ms_per_card,
        probe,
        contrast: steps,
    })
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

/// Lý do gói ngắn hơn cỡ ước (đã lấy hết thẻ đến hạn, hết suất mục mới và hết thẻ để ôn sớm).
/// Gói đủ cỡ hoặc rỗng (giao diện đã có màn «chưa có gì để học») thì không có.
pub fn short_reason(len: usize, target: usize) -> Option<String> {
    (len > 0 && len < target).then(|| {
        format!(
            "Lúc này chỉ còn {len} câu: đã hết thẻ đến hạn, hết suất mục mới của hôm nay và không còn thẻ đã học để ôn sớm."
        )
    })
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
        // Một câu bỏ quên 10 phút chỉ tính 60 giây; trung vị không bị kéo.
        assert_eq!(target_size(&[15_000, 15_000, 600_000]), 20);
    }

    #[test]
    fn short_reason_only_when_pack_is_short_but_not_empty() {
        assert_eq!(short_reason(0, 25), None);
        assert_eq!(short_reason(25, 25), None);
        let r = short_reason(3, 25).unwrap();
        assert!(r.contains("3 câu"), "{r}");
    }
}
