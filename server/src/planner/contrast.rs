//! Luyện đan xen cặp dễ nhầm: sếp vừa sai một mẫu ngữ pháp có mẫu «dễ nhầm» (liên kết `confusable`,
//! hai chiều) mà sếp cũng đã bắt đầu học thì lượt ôn kế (Ôn tập, Lingora Quick) có một bước đối
//! chiếu ngắn: hai mẫu liền nhau, mỗi mẫu một câu «chọn đáp án» mà phương án có cả mẫu kia
//! («phân biệt 〜に và 〜で»). Câu hỏi do code dựng từ nghĩa tiếng Việt đã lưu, không gọi AI.
//!
//! Dùng lại bảng `recheck` (cột `source = 'drill'`, xem `recheck`): có «đã làm», «mỗi cặp một lần
//! hẹn chưa làm» và việc tính lại khi sếp bấm «tính là đúng». Bước đối chiếu là của mẫu vừa sai
//! (`item_id`, kèm `recheck_id`) và của mẫu kia (không có lần hẹn riêng). Ghi chú đối chiếu đã lưu
//! (`contrast_note`) hiện sau khi trả lời.
//!
//! Giới hạn: tối đa [`MAX_PAIRS_PER_SESSION`] cặp mỗi lần lấy hàng đợi; cả hai mẫu phải đã được ôn ít
//! nhất một lần (không bao giờ hỏi mục chưa giới thiệu) và không bị ẩn; lần hẹn quá
//! [`MAX_AGE_DAYS`] ngày bỏ qua; thứ tự theo ngày hẹn rồi id (cố định). Một cặp đã hẹn hoặc đã làm
//! trong ngày thì không xếp lại trong ngày, và câu sai trong chính bước đối chiếu không xếp thêm.

use std::collections::HashSet;

use anyhow::Result;
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::Connection;

use super::recheck::{self, NewRecheck};
use crate::content::exercise;
use crate::content::grammar;
use crate::content::{self, LINK_CONFUSABLE};
use crate::memory::{self, CardRow, Skill};
use crate::profile;

/// Số cặp tối đa mỗi lần lấy hàng đợi.
pub const MAX_PAIRS_PER_SESSION: usize = 2;
/// Lần hẹn đối chiếu quá chừng này ngày thì bỏ.
pub const MAX_AGE_DAYS: i64 = 7;
/// Số phương án tối đa (hai mẫu và tối đa hai mẫu nhiễu).
pub const MAX_OPTIONS: usize = 4;

/// Câu «chọn đáp án» dựng bằng code.
#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    pub stem: String,
    /// Phương án đã xáo (cố định theo cặp, nên hai câu của một cặp cùng thứ tự).
    pub options: Vec<String>,
    pub correct: String,
}

fn first_meaning(b: &grammar::GrammarBrief) -> Option<String> {
    b.meanings_vi
        .as_ref()
        .and_then(|m| m.value.iter().map(|v| v.trim()).find(|v| !v.is_empty()))
        .map(str::to_string)
}

fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase()
}

/// Câu «Mẫu nào có nghĩa …?» của `item_id`, phương án gồm mẫu kia (`partner_id`) và tối đa hai mẫu
/// nhiễu lấy từ các mẫu dễ nhầm khác của hai mẫu. `None` khi thiếu nghĩa tiếng Việt đã lưu của một
/// trong hai mẫu, hoặc hai nghĩa trùng nhau (không phân biệt được bằng câu hỏi này).
pub fn question(conn: &Connection, item_id: i64, partner_id: i64) -> Result<Option<Question>> {
    if item_id == partner_id {
        return Ok(None);
    }
    let (Some(a), Some(b)) = (
        grammar::brief(conn, item_id)?,
        grammar::brief(conn, partner_id)?,
    ) else {
        return Ok(None);
    };
    let (Some(meaning), Some(other)) = (first_meaning(&a), first_meaning(&b)) else {
        return Ok(None);
    };
    if norm(&meaning) == norm(&other) || norm(&a.pattern) == norm(&b.pattern) {
        return Ok(None);
    }
    // Hai mẫu theo thứ tự id (không theo mẫu đang hỏi), để hai câu của một cặp cùng thứ tự phương án.
    let mut options = if item_id < partner_id {
        vec![a.pattern.clone(), b.pattern.clone()]
    } else {
        vec![b.pattern.clone(), a.pattern.clone()]
    };
    let mut extra: Vec<i64> = Vec::new();
    for id in [item_id, partner_id] {
        for linked in content::links_from(conn, id, LINK_CONFUSABLE)? {
            if linked != item_id && linked != partner_id && !extra.contains(&linked) {
                extra.push(linked);
            }
        }
    }
    extra.sort_unstable();
    for id in extra {
        if options.len() >= MAX_OPTIONS {
            break;
        }
        if let Some(c) = grammar::brief(conn, id)? {
            if !options.iter().any(|o| norm(o) == norm(&c.pattern)) {
                options.push(c.pattern);
            }
        }
    }
    let (lo, hi) = (
        item_id.min(partner_id) as u64,
        item_id.max(partner_id) as u64,
    );
    let options = exercise::shuffled(&options, lo.wrapping_mul(1_000_003).wrapping_add(hi));
    Ok(Some(Question {
        stem: format!("Mẫu nào có nghĩa “{meaning}”?"),
        options,
        correct: a.pattern,
    }))
}

/// Chấm câu đối chiếu: `Some((đúng hay sai, đáp án))`; `None` khi không dựng được câu.
pub fn check(
    conn: &Connection,
    item_id: i64,
    partner_id: i64,
    chosen: &str,
) -> Result<Option<(bool, String)>> {
    Ok(question(conn, item_id, partner_id)?.map(|q| {
        let ok = !chosen.trim().is_empty() && norm(chosen) == norm(&q.correct);
        (ok, q.correct)
    }))
}

/// Ghi chú đối chiếu đã lưu của hai mẫu (nếu có).
pub fn note(conn: &Connection, a: i64, b: i64) -> Result<Option<String>> {
    Ok(grammar::contrast_note(conn, a, b)?.filter(|n| !n.trim().is_empty()))
}

/// Một câu của bước đối chiếu, đi kèm thẻ để hỏi.
#[derive(Debug, Clone)]
pub struct Step {
    pub card: CardRow,
    pub partner_id: i64,
    /// Mẫu kia, để hiện «Phân biệt với …».
    pub partner_text: String,
    pub question: Question,
    /// Lần hẹn cần đóng khi trả lời (chỉ câu đầu của cặp).
    pub recheck_id: Option<i64>,
}

fn started_card(conn: &Connection, item_id: i64) -> Result<Option<CardRow>> {
    Ok(memory::card_of(conn, item_id, Skill::Usage)?.filter(|c| c.reps > 0))
}

/// Các câu đối chiếu cho lần lấy hàng đợi này: tối đa `max_pairs` cặp, mỗi cặp hai câu liền nhau
/// (mẫu vừa sai trước). `hidden` là các mục không được giao.
pub fn steps(
    conn: &Connection,
    today: NaiveDate,
    hidden: &HashSet<i64>,
    max_pairs: usize,
) -> Result<Vec<Step>> {
    let mut out: Vec<Step> = Vec::new();
    let mut used: HashSet<i64> = HashSet::new();
    let mut pairs = 0;
    for r in recheck::due_drills(conn, today, MAX_AGE_DAYS)? {
        if pairs >= max_pairs {
            break;
        }
        let (a, b) = (r.item_id, r.pair_item_id);
        if hidden.contains(&a) || hidden.contains(&b) || used.contains(&a) || used.contains(&b) {
            continue;
        }
        let (Some(card_a), Some(card_b)) = (started_card(conn, a)?, started_card(conn, b)?) else {
            continue;
        };
        let (Some(qa), Some(qb)) = (question(conn, a, b)?, question(conn, b, a)?) else {
            continue;
        };
        let (Some(ba), Some(bb)) = (grammar::brief(conn, a)?, grammar::brief(conn, b)?) else {
            continue;
        };
        used.insert(a);
        used.insert(b);
        pairs += 1;
        out.push(Step {
            card: card_a,
            partner_id: b,
            partner_text: bb.pattern,
            question: qa,
            recheck_id: Some(r.id),
        });
        out.push(Step {
            card: card_b,
            partner_id: a,
            partner_text: ba.pattern,
            question: qb,
            recheck_id: None,
        });
    }
    Ok(out)
}

/// Bước đối chiếu chủ động cho phần lấp chỗ trống của Lingora Quick (đã hết thẻ đến hạn và hết suất
/// mục mới): không cần lần sai trước. `candidates` là thẻ «dùng trong câu» đã học, xếp theo thứ tự ưu
/// tiên (yếu trước); mỗi thẻ ghép với mẫu dễ nhầm đầu tiên (id nhỏ nhất) đã học. Cả hai thẻ chưa được
/// ôn trong ngày `today` (nên một cặp không lặp lại trong ngày, không cần ghi lần hẹn), không bị ẩn,
/// không thuộc `taken` (mục đã có trong gói) và dựng được câu hỏi cho cả hai mẫu. Không có lần hẹn để
/// đóng (`recheck_id` rỗng).
pub fn filler_steps(
    conn: &Connection,
    candidates: &[CardRow],
    today: NaiveDate,
    hidden: &HashSet<i64>,
    taken: &HashSet<i64>,
    max_pairs: usize,
) -> Result<Vec<Step>> {
    let fresh = |c: &CardRow| c.last_review.is_none_or(|t| super::local_day(t) < today);
    let mut out: Vec<Step> = Vec::new();
    let mut used: HashSet<i64> = taken.clone();
    for card_a in candidates {
        if out.len() / 2 >= max_pairs {
            break;
        }
        let a = card_a.item_id;
        if card_a.skill != Skill::Usage.as_str()
            || card_a.reps == 0
            || !fresh(card_a)
            || hidden.contains(&a)
            || used.contains(&a)
        {
            continue;
        }
        let mut partners = content::links_from(conn, a, LINK_CONFUSABLE)?;
        partners.sort_unstable();
        for b in partners {
            if hidden.contains(&b)
                || used.contains(&b)
                || content::is_retired(conn, b)?
                || profile::state_of(conn, b)?.is_some_and(|s| s.hides_from_review())
            {
                continue;
            }
            let Some(card_b) = started_card(conn, b)?.filter(|c| fresh(c)) else {
                continue;
            };
            let (Some(qa), Some(qb)) = (question(conn, a, b)?, question(conn, b, a)?) else {
                continue;
            };
            let (Some(ba), Some(bb)) = (grammar::brief(conn, a)?, grammar::brief(conn, b)?) else {
                continue;
            };
            used.insert(a);
            used.insert(b);
            out.push(Step {
                card: card_a.clone(),
                partner_id: b,
                partner_text: bb.pattern,
                question: qa,
                recheck_id: None,
            });
            out.push(Step {
                card: card_b,
                partner_id: a,
                partner_text: ba.pattern,
                question: qb,
                recheck_id: None,
            });
            break;
        }
    }
    Ok(out)
}

/// Sau một câu sai trên thẻ «dùng trong câu» của `item_id`: xếp bước đối chiếu với mẫu dễ nhầm đầu
/// tiên (id nhỏ nhất) đã được ôn, không bị ẩn và dựng được câu hỏi cho cả hai mẫu. Trả `true` khi
/// vừa xếp. Không làm gì khi cặp đã hẹn hoặc đã làm trong ngày.
pub fn schedule_after_wrong(
    conn: &Connection,
    item_id: i64,
    mistake_id: i64,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<bool> {
    if started_card(conn, item_id)?.is_none() {
        return Ok(false);
    }
    let mut partners = content::links_from(conn, item_id, LINK_CONFUSABLE)?;
    partners.sort_unstable();
    for p in partners {
        if profile::state_of(conn, p)?.is_some_and(|s| s.hides_from_review())
            || content::is_retired(conn, p)?
            || started_card(conn, p)?.is_none()
            || recheck::drill_pending_or_recent(conn, item_id, p, today)?
            || question(conn, item_id, p)?.is_none()
            || question(conn, p, item_id)?.is_none()
        {
            continue;
        }
        return recheck::schedule_drill(
            conn,
            &NewRecheck {
                item_id,
                pair_item_id: p,
                mistake_id,
                exercise_id: None,
                due_day: today,
            },
            now,
        );
    }
    Ok(false)
}
