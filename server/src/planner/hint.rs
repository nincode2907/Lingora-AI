//! Thang gợi ý: thay vì lộ đáp án ngay, sếp xin từng bước trước khi trả lời. Gợi ý chỉ lấy từ dữ
//! liệu đã lưu hoặc do code tính, không gọi AI.
//!
//! - Bước 1 (nếu có): gợi ý tiếng Việt đã lưu của bài ngữ pháp (`hint_vi`), hoặc âm Hán Việt đã lưu
//!   của từ.
//! - Bước 2: gợi ý cấu trúc do code tính: gõ kana (số âm và âm đầu), điền chỗ trống (chữ đầu và số
//!   chữ của đáp án mẫu), chọn đáp án hoặc chọn nghĩa (loại một phương án sai), sắp xếp câu (đặt sẵn
//!   mảnh đầu), ghép cặp (cho sẵn một cặp), câu đối chiếu (loại một phương án sai).
//! - Bước cuối, «Xem đáp án», không nằm ở đây: giao diện gửi `gave_up` khi trả lời, máy chủ chấm
//!   «Quên» (`assessment::grade_with_hints`).
//!
//! Thẻ lật không có thang gợi ý (sếp tự chấm bằng 4 nút).

use anyhow::Result;
use rusqlite::Connection;
use serde::Serialize;

use super::contrast;
use crate::content::exercise::{self, Payload};
use crate::content::{self};
use crate::memory::{CardRow, Skill};
use crate::{assessment, planner};

/// Một gợi ý (chưa gắn số bước).
#[derive(Debug, Clone, PartialEq)]
pub struct Cue {
    /// `stored` (dữ liệu đã lưu) hoặc `structure` (code tính).
    pub kind: &'static str,
    pub text: String,
    /// Chọn đáp án: phương án đã loại.
    pub eliminate: Option<String>,
    /// Sắp xếp câu: chỉ số mảnh được đặt sẵn vào đầu câu.
    pub place: Option<usize>,
    /// Ghép cặp: cặp cho sẵn (vế trái, vế phải).
    pub pair: Option<(String, String)>,
    /// Gợi ý lộ một phần đáp án cần nhớ (âm đầu, chữ đầu, mảnh đầu câu, cặp ghép sẵn). Câu đúng sau
    /// gợi ý này chấm «Quên» (`assessment::grade_with_hints`).
    pub reveals: bool,
}

impl Cue {
    fn stored(text: String) -> Self {
        Self {
            kind: "stored",
            text,
            eliminate: None,
            place: None,
            pair: None,
            reveals: false,
        }
    }

    fn structure(text: String) -> Self {
        Self {
            kind: "structure",
            ..Self::stored(text)
        }
    }

    /// Gợi ý cấu trúc lộ một phần đáp án.
    fn revealing(text: String) -> Self {
        Self {
            reveals: true,
            ..Self::structure(text)
        }
    }
}

/// Trong `steps` gợi ý đầu có gợi ý nào lộ một phần đáp án không.
pub fn revealed(cues: &[Cue], steps: usize) -> bool {
    cues.iter().take(steps).any(|c| c.reveals)
}

/// Gợi ý ở một bước, như giao diện nhận.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Hint {
    pub step: usize,
    pub kind: &'static str,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eliminate: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pair: Option<(String, String)>,
    /// Gợi ý này lộ một phần đáp án: câu đúng sau đó chấm «Quên» (giao diện báo trước).
    pub reveals: bool,
    /// Còn gợi ý ở bước sau không.
    pub has_more: bool,
}

/// Chọn một phần tử cố định theo hạt giống (câu không đổi giữa hai lần tải).
fn pick<T: Clone>(items: &[T], seed: u64) -> Option<T> {
    if items.is_empty() {
        None
    } else {
        Some(items[(seed % items.len() as u64) as usize].clone())
    }
}

fn eliminate_cue(wrong: &[String], seed: u64) -> Option<Cue> {
    let opt = pick(wrong, seed)?;
    let mut cue = Cue::structure(format!(
        "Loại bớt một phương án: “{opt}” không phải đáp án."
    ));
    cue.eliminate = Some(opt);
    Some(cue)
}

/// Các gợi ý của một bài ngữ pháp đã lưu.
fn grammar_cues(row: &exercise::ExerciseRow, seed: u64) -> Vec<Cue> {
    let mut out = Vec::new();
    let hint = row.payload.hint_vi().trim();
    if !hint.is_empty() {
        out.push(Cue::stored(hint.to_string()));
    }
    match &row.payload {
        Payload::Choice(c) => out.extend(eliminate_cue(&c.distractors, seed)),
        Payload::Cloze(c) => {
            if let Some(first) = c.answers.first() {
                let n = first.chars().count();
                let head: String = first.chars().take(1).collect();
                out.push(Cue::revealing(format!(
                    "Đáp án mẫu có {n} chữ, bắt đầu bằng 「{head}」."
                )));
            }
        }
        Payload::Ordering(o) => {
            if let Some(first) = o.pieces.first() {
                let mut cue = Cue::revealing(format!("Mảnh đầu câu đã đặt sẵn: 「{first}」."));
                cue.place = Some(0);
                out.push(cue);
            }
        }
        Payload::Matching(m) => {
            if let Some(p) = pick(&m.pairs, seed) {
                let mut cue = Cue::revealing(format!(
                    "Một cặp đã ghép sẵn: 「{}」 đi với 「{}」.",
                    p.left, p.right
                ));
                cue.pair = Some((p.left, p.right));
                out.push(cue);
            }
        }
        Payload::Correction(c) => {
            let n = c.pieces.len();
            let half = if c.wrong_index < n.div_ceil(2) {
                "nửa đầu"
            } else {
                "nửa sau"
            };
            out.push(Cue::structure(format!("Mảnh sai nằm ở {half} câu.")));
        }
        Payload::Conjugation(c) => {
            if let Some(first) = c.answers.first() {
                let n = first.chars().count();
                let head: String = first.chars().take(1).collect();
                out.push(Cue::revealing(format!(
                    "Dạng đã chia có {n} chữ, bắt đầu bằng 「{head}」."
                )));
            }
        }
        Payload::Situation(c) => out.extend(eliminate_cue(&c.distractors, seed)),
    }
    out
}

/// Các gợi ý của thẻ: bài ngữ pháp (`exercise_id`), câu đối chiếu (`contrast_with`, mẫu kia) hoặc
/// bài của thẻ từ (chọn nghĩa, gõ cách đọc, do máy chủ chọn như lúc lấy hàng đợi). Rỗng khi thẻ
/// không có thang gợi ý (thẻ lật) hoặc tham số không khớp thẻ.
pub fn cues(
    conn: &Connection,
    card: &CardRow,
    exercise_id: Option<i64>,
    contrast_with: Option<i64>,
) -> Result<Vec<Cue>> {
    if Skill::parse(&card.skill) == Some(Skill::Usage) {
        if let Some(partner) = contrast_with {
            let Some(q) = contrast::question(conn, card.item_id, partner)? else {
                return Ok(Vec::new());
            };
            let wrong: Vec<String> = q
                .options
                .iter()
                .filter(|o| **o != q.correct)
                .cloned()
                .collect();
            let seed = (card.item_id as u64)
                .wrapping_mul(31)
                .wrapping_add(partner as u64);
            return Ok(eliminate_cue(&wrong, seed).into_iter().collect());
        }
        let Some(id) = exercise_id else {
            return Ok(Vec::new());
        };
        let Some(row) = exercise::exercise(conn, id)? else {
            return Ok(Vec::new());
        };
        if row.item_id != card.item_id {
            return Ok(Vec::new());
        }
        let seed = (card.id as u64).wrapping_add(row.id as u64);
        return Ok(grammar_cues(&row, seed));
    }
    let Some(word) = content::word_view(conn, card.item_id)? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    if let Some(hv) = word
        .han_viet
        .as_ref()
        .map(|h| h.value.trim())
        .filter(|h| !h.is_empty())
    {
        out.push(Cue::stored(format!("Âm Hán Việt: “{hv}”.")));
    }
    let ex = planner::exercise_for_on(conn, card, planner::local_day(chrono::Utc::now()))?;
    match ex.kind {
        assessment::EXERCISE_CHOICE => {
            let meanings = word.display_meanings();
            let wrong: Vec<String> = ex
                .options
                .iter()
                .filter(|o| !assessment::check_choice(o, &meanings))
                .cloned()
                .collect();
            let seed = (card.id as u64)
                .wrapping_mul(31)
                .wrapping_add(card.reps as u64);
            out.extend(eliminate_cue(&wrong, seed));
        }
        assessment::EXERCISE_KANA_INPUT | assessment::EXERCISE_CLOZE => {
            // Câu điền từ hỏi dạng nằm trong câu (会い), không phải dạng từ điển (会う).
            let reading = match ex.kind {
                assessment::EXERCISE_CLOZE => planner::word_cloze::for_card(conn, card)?
                    .map_or(word.reading.clone(), |c| c.surface_reading),
                _ => word.reading.clone(),
            };
            let n = reading.chars().count();
            if let Some(first) = reading.chars().next() {
                out.push(Cue::revealing(format!(
                    "Cách đọc có {n} âm kana, bắt đầu bằng 「{first}」."
                )));
            }
        }
        _ => return Ok(Vec::new()),
    }
    Ok(out)
}

/// Gợi ý ở bước `step` (từ 1). `None` khi không có bước đó.
pub fn hint(
    conn: &Connection,
    card: &CardRow,
    exercise_id: Option<i64>,
    contrast_with: Option<i64>,
    step: usize,
) -> Result<Option<Hint>> {
    let all = cues(conn, card, exercise_id, contrast_with)?;
    if step == 0 || step > all.len() {
        return Ok(None);
    }
    let cue = all[step - 1].clone();
    Ok(Some(Hint {
        step,
        kind: cue.kind,
        text: cue.text,
        eliminate: cue.eliminate,
        place: cue.place,
        pair: cue.pair,
        reveals: cue.reveals,
        has_more: step < all.len(),
    }))
}
