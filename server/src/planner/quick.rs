//! Gói câu cho buổi 5 phút (Lingora Quick). Chỉ dùng nội dung đã lưu, không gọi AI: ngắt
//! codex-server vẫn học được.
//!
//! - Cỡ gói: 300 giây chia cho trung vị thời gian trả lời thật (mỗi câu tính tối đa 60 giây;
//!   chưa có dữ liệu thì 12 giây một câu), giới hạn [`MIN_CARDS`]–[`MAX_CARDS`] câu.
//! - Thẻ đến hạn gấp nhất (hạn sớm nhất) vào trước; cả gói có tối đa 1 mục mới (thẻ mới đã đến hạn
//!   tính vào đó; chưa có thì còn chỗ mới thêm). Không lấy thẻ chưa đến hạn để lấp chỗ (không làm
//!   tỉ lệ đúng đẹp giả tạo); ngoại lệ duy nhất là câu kiểm tra lại đã tới ngày (vào gói trước, như ở Ôn tập).
//! - Thứ tự «buổi học có đà» theo độ nhớ FSRS: dễ trước, khó giữa, nhẹ cuối.

use std::cmp::Ordering;
use std::collections::HashMap;

use anyhow::Result;
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::Connection;

use super::{
    contrast, contrast_front, picked_on, probe, recheck_cards, record_pick, record_pick_scored,
    roadmap, score, spread_by, undeliverable_items, unlock_recall_cards, PICK_DAILY, PICK_QUICK,
    START_LEVEL, WORD_SKILLS,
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
    /// Mục mới thêm vào gói (nếu còn chỗ).
    pub new_item: Option<i64>,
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
    // Cả gói có tối đa một mục mới (mục chưa có thẻ nào từng được ôn), kể cả khi thẻ mới đã đến hạn sẵn
    // (ví dụ vừa thêm bài vào lịch). Thẻ mới của mục khác để dành cho lượt ôn thường.
    let mut new_item = None;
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
        // «Mới» tính theo cả mục: thẻ vừa mở của từ đã học (nhìn nghĩa nhớ từ) không chiếm suất.
        if c.state == "new" && !memory::item_reviewed(conn, c.item_id)? {
            match new_item {
                None => new_item = Some(c.item_id),
                Some(id) if id != c.item_id => continue,
                Some(_) => {}
            }
        }
        cards.push(c);
    }
    if new_item.is_none() && cards.len() < target {
        if let Some(item) = pick_new_item(conn, now, today)? {
            new_item = Some(item);
            for c in memory::cards_of_item(conn, item)? {
                let is_word_skill = WORD_SKILLS.iter().any(|s| s.as_str() == c.skill);
                if is_word_skill && cards.len() < target && !cards.iter().any(|x| x.id == c.id) {
                    cards.push(c);
                }
            }
        }
    }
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
        new_item,
        ms_per_card,
        probe,
        contrast: steps,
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
}
