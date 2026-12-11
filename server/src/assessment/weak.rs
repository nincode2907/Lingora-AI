//! «Mục cần củng cố» của một loạt lượt trả lời (một buổi học, một ngày): mục trả lời sai, phải xem đáp
//! án, hoặc chỉ đúng khi có gợi ý. App tự tính từ nhật ký trả lời, không gọi AI. Dùng cho màn tổng kết
//! buổi học, thẻ «Tiếp nối từ lần học trước» ở Hôm nay và số liệu gửi Lingora Coach.

use std::collections::HashMap;

use anyhow::Result;
use rusqlite::Connection;
use serde::Serialize;

use crate::content;
use crate::memory::AnswerRow;

/// Vì sao mục cần củng cố, theo mức nặng giảm dần.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WeakReason {
    /// Trả lời sai (mức «Quên», không tính lượt xem đáp án).
    Wrong,
    /// Bấm «Xem đáp án».
    GaveUp,
    /// Trả lời đúng nhưng đã dùng gợi ý.
    Hinted,
}

/// Một mục cần củng cố kèm nhãn hiển thị.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WeakItem {
    pub item_id: i64,
    pub kind: String,
    pub text: String,
    pub reading: Option<String>,
    pub meaning: Option<String>,
    pub reason: WeakReason,
    /// Kỹ năng của thẻ gặp khó (`meaning`, `reading`, `recall`, `kanji`, `usage`).
    pub skill: String,
    /// Câu ngắn tiếng Việt: «Chưa nhớ nghĩa», «Đúng khi có gợi ý (cách đọc)»…
    pub note: String,
}

fn skill_phrase(skill: &str) -> &'static str {
    match skill {
        "meaning" => "nghĩa",
        "reading" => "cách đọc",
        "recall" => "nhìn nghĩa nhớ từ",
        "kanji" => "chữ Hán",
        "usage" => "cách dùng trong câu",
        _ => "mục này",
    }
}

/// Câu ghi chú của một lý do và kỹ năng.
pub fn note_of(reason: WeakReason, skill: &str) -> String {
    let s = skill_phrase(skill);
    match reason {
        WeakReason::Wrong => format!("Chưa nhớ {s}"),
        WeakReason::GaveUp => format!("Đã xem đáp án ({s})"),
        WeakReason::Hinted => format!("Đúng khi có gợi ý ({s})"),
    }
}

/// Lý do của một lượt, `None` khi lượt đó tự trả lời đúng. Thẻ lật tự chấm «Khó» không tính: đó là
/// đánh giá của sếp, không phải dấu hiệu sai.
pub fn reason_of(a: &AnswerRow) -> Option<WeakReason> {
    if a.gave_up {
        Some(WeakReason::GaveUp)
    } else if a.rating <= 1 {
        Some(WeakReason::Wrong)
    } else if a.hints_used > 0 {
        Some(WeakReason::Hinted)
    } else {
        None
    }
}

/// (mục, kỹ năng, lý do nặng nhất) của các lượt, mục nặng trước, cùng mức thì theo thứ tự gặp.
/// Mỗi mục chỉ giữ kỹ năng có lý do nặng nhất.
pub fn tally(rows: &[AnswerRow]) -> Vec<(i64, String, WeakReason)> {
    let mut best: HashMap<i64, (usize, String, WeakReason)> = HashMap::new();
    for (i, a) in rows.iter().enumerate() {
        let Some(reason) = reason_of(a) else { continue };
        match best.get_mut(&a.item_id) {
            Some(cur) if reason < cur.2 => *cur = (cur.0, a.skill.clone(), reason),
            Some(_) => {}
            None => {
                best.insert(a.item_id, (i, a.skill.clone(), reason));
            }
        }
    }
    let mut out: Vec<(usize, i64, String, WeakReason)> = best
        .into_iter()
        .map(|(id, (i, skill, reason))| (i, id, skill, reason))
        .collect();
    out.sort_by(|a, b| a.3.cmp(&b.3).then(a.0.cmp(&b.0)));
    out.into_iter().map(|(_, id, s, r)| (id, s, r)).collect()
}

/// Tối đa `limit` mục cần củng cố của các lượt `rows`, kèm nhãn. Mục đã ẩn khỏi kho thì bỏ.
pub fn weak_items(conn: &Connection, rows: &[AnswerRow], limit: usize) -> Result<Vec<WeakItem>> {
    let mut out = Vec::new();
    for (id, skill, reason) in tally(rows) {
        if out.len() >= limit {
            break;
        }
        let Some(label) = content::item_label(conn, id)? else {
            continue;
        };
        out.push(WeakItem {
            item_id: id,
            kind: label.kind,
            text: label.text,
            reading: label.reading,
            meaning: label.meaning,
            reason,
            note: note_of(reason, &skill),
            skill,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, Utc};

    fn row(item: i64, skill: &str, rating: i64, hints: i64, gave_up: bool) -> AnswerRow {
        AnswerRow {
            log_id: 1,
            card_id: item,
            item_id: item,
            skill: skill.into(),
            state_before: "review".into(),
            rating,
            exercise_type: "choice".into(),
            response_ms: 3000,
            answered_at: DateTime::<Utc>::default(),
            session_id: None,
            hints_used: hints,
            gave_up,
        }
    }

    #[test]
    fn correct_unaided_answers_are_not_weak() {
        assert_eq!(reason_of(&row(1, "meaning", 3, 0, false)), None);
        // «Khó» tự chấm ở thẻ lật không phải câu sai.
        assert_eq!(reason_of(&row(1, "meaning", 2, 0, false)), None);
        assert!(tally(&[row(1, "meaning", 4, 0, false)]).is_empty());
    }

    #[test]
    fn wrong_outranks_reveal_and_hint_and_keeps_that_skill() {
        let rows = [
            row(1, "reading", 2, 1, false),
            row(2, "meaning", 1, 0, true),
            row(1, "meaning", 1, 0, false),
            row(3, "reading", 2, 2, false),
            row(1, "meaning", 3, 0, false),
        ];
        let t = tally(&rows);
        assert_eq!(
            t,
            vec![
                (1, "meaning".to_string(), WeakReason::Wrong),
                (2, "meaning".to_string(), WeakReason::GaveUp),
                (3, "reading".to_string(), WeakReason::Hinted),
            ]
        );
    }

    #[test]
    fn notes_name_the_skill() {
        assert_eq!(note_of(WeakReason::Wrong, "meaning"), "Chưa nhớ nghĩa");
        assert_eq!(
            note_of(WeakReason::Hinted, "reading"),
            "Đúng khi có gợi ý (cách đọc)"
        );
        assert_eq!(
            note_of(WeakReason::GaveUp, "usage"),
            "Đã xem đáp án (cách dùng trong câu)"
        );
    }
}
