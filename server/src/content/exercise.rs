//! Bài tập động: bộ dạng bài cố định (chọn đáp án, điền chỗ trống, ghép cặp, sắp xếp câu, sửa câu
//! sai, chia thể, chọn tình huống), do AI
//! sinh theo khuôn rồi lưu để dùng lại. AI chỉ trả dữ liệu; giao diện tự dựng theo dạng, máy chủ
//! chấm (module `assessment`), không gọi AI.
//!
//! Bảng: `exercise`, `exercise_answer` (đáp án hợp lệ thêm bằng nút «tính là đúng»).

use anyhow::Result;
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

/// Dạng bài (cột `exercise.kind`, cũng là `review_log.exercise_type` của lượt trả lời).
pub const KIND_CHOICE: &str = "choice";
pub const KIND_CLOZE: &str = "cloze";
pub const KIND_MATCHING: &str = "matching";
pub const KIND_ORDERING: &str = "ordering";
/// Sửa câu sai: chọn mảnh sai rồi gõ lại cho đúng (đo vận dụng và nhận ra lỗi).
pub const KIND_CORRECTION: &str = "correction";
/// Chia thể: gõ dạng đã chia của một từ (đo quy tắc biến đổi).
pub const KIND_CONJUGATION: &str = "conjugation";
/// Chọn tình huống: chọn tình huống hợp với sắc thái của mẫu (đo hiểu ngữ cảnh dùng).
pub const KIND_SITUATION: &str = "situation";
/// Thứ tự dạng bài khi xoay vòng.
pub const KINDS: [&str; 7] = [
    KIND_CHOICE,
    KIND_CLOZE,
    KIND_ORDERING,
    KIND_CORRECTION,
    KIND_MATCHING,
    KIND_SITUATION,
    KIND_CONJUGATION,
];

/// Mục đích của bài: luyện một mẫu, hoặc đối chiếu hai mẫu dễ nhầm.
pub const PURPOSE_PRACTICE: &str = "practice";
pub const PURPOSE_CONTRAST: &str = "contrast";

/// Phiên bản khuôn của bài tập (lưu kèm từng bài).
pub const SCHEMA_VERSION: i64 = 1;

/// Chỗ trống của câu điền.
pub const BLANK: &str = "＿＿";

pub const MAX_HINT_CHARS: usize = 200;
pub const MAX_FEEDBACK_CHARS: usize = 220;
pub const MAX_STEM_CHARS: usize = 120;
pub const MAX_OPTION_CHARS: usize = 60;
pub const CHOICE_DISTRACTORS: usize = 3;
pub const MAX_CLOZE_ANSWERS: usize = 5;
pub const MIN_PAIRS: usize = 3;
pub const MAX_PAIRS: usize = 5;
pub const MAX_PAIR_CHARS: usize = 40;
pub const MIN_PIECES: usize = 3;
pub const MAX_PIECES: usize = 8;
pub const MAX_ALT_ORDERS: usize = 4;
pub const MAX_SITUATION_CHARS: usize = 90;
pub const MIN_SITUATION_DISTRACTORS: usize = 1;
pub const MAX_SITUATION_DISTRACTORS: usize = 3;
pub const MAX_FORM_CHARS: usize = 40;

/// Mục đích kiểm tra của một câu (nhanxet 14/12/2026 mục 4): mỗi loại có yêu cầu chấm riêng. AI ghi
/// kèm khi soạn; lý do AI ghi không tự chứng minh là đúng nhưng giúp kiểm và tìm lỗi. Bài cũ không có.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Intent {
    /// Sửa lỗi ngữ pháp: câu gốc phải thật sự sai (chỉ dùng cho bài sửa câu sai).
    GrammarError,
    /// Luyện mẫu mục tiêu: có thể có cách nói khác cũng đúng, nhưng đề yêu cầu dùng mẫu này.
    TargetPattern,
    /// Chọn cách diễn đạt phù hợp: đề phải đủ ngữ cảnh để chỉ một đáp án hợp lệ.
    ExpressionChoice,
}

impl Intent {
    pub fn as_str(self) -> &'static str {
        match self {
            Intent::GrammarError => "grammar_error",
            Intent::TargetPattern => "target_pattern",
            Intent::ExpressionChoice => "expression_choice",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChoicePayload {
    /// Câu hỏi (thường là câu tiếng Nhật có chỗ trống hoặc một tình huống).
    pub stem: String,
    pub hint_vi: String,
    /// Phản hồi ngắn hiện sau khi trả lời: vì sao đáp án đúng, nói theo đúng câu này (soạn cùng lúc với
    /// bài; bài soạn trước khuôn v2 không có).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub feedback_vi: String,
    pub correct: String,
    pub distractors: Vec<String>,
    /// Mục đích kiểm tra ([`Intent`]); bài cũ không có.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assessment_intent: Option<Intent>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClozePayload {
    /// Câu có đúng một chỗ trống [`BLANK`].
    pub stem: String,
    pub hint_vi: String,
    /// Phản hồi ngắn hiện sau khi trả lời: vì sao đáp án đúng, nói theo đúng câu này (soạn cùng lúc với
    /// bài; bài soạn trước khuôn v2 không có).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub feedback_vi: String,
    /// Các đáp án đúng (đáp án đầu là đáp án mẫu).
    pub answers: Vec<String>,
    /// Cách đọc bằng kana của các đáp án (nhận cả cách viết kana).
    #[serde(default)]
    pub readings: Vec<String>,
    /// Mục đích kiểm tra ([`Intent`]); bài cũ không có.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assessment_intent: Option<Intent>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MatchPair {
    pub left: String,
    pub right: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MatchingPayload {
    pub hint_vi: String,
    /// Phản hồi ngắn hiện sau khi trả lời: vì sao đáp án đúng, nói theo đúng câu này (soạn cùng lúc với
    /// bài; bài soạn trước khuôn v2 không có).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub feedback_vi: String,
    pub pairs: Vec<MatchPair>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrderingPayload {
    pub hint_vi: String,
    /// Phản hồi ngắn hiện sau khi trả lời: vì sao đáp án đúng, nói theo đúng câu này (soạn cùng lúc với
    /// bài; bài soạn trước khuôn v2 không có).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub feedback_vi: String,
    /// Câu đầy đủ.
    pub sentence: String,
    /// Các mảnh theo thứ tự đúng mẫu; ghép lại ra đúng `sentence`.
    pub pieces: Vec<String>,
    /// Các thứ tự đúng khác (mỗi thứ tự là một hoán vị của chỉ số mảnh).
    #[serde(default)]
    pub alt_orders: Vec<Vec<usize>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorrectionPayload {
    pub hint_vi: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub feedback_vi: String,
    /// Câu SAI chia thành mảnh theo thứ tự; đúng một mảnh sai.
    pub pieces: Vec<String>,
    /// Chỉ số mảnh sai.
    pub wrong_index: usize,
    /// Các cách sửa đúng cho mảnh sai (cách đầu là cách mẫu).
    pub answers: Vec<String>,
    /// Mục đích kiểm tra: chỉ được là [`Intent::GrammarError`]; bài cũ không có.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assessment_intent: Option<Intent>,
    /// Vì sao câu gốc sai (lỗi ngữ pháp nào), tiếng Việt; hiện sau khi trả lời. Bài cũ không có.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub error_reason_vi: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConjugationPayload {
    pub hint_vi: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub feedback_vi: String,
    /// Từ ở dạng gốc (ví dụ 食べる).
    pub base: String,
    /// Dạng cần chia, bằng tiếng Việt kèm tên thể (ví dụ “thể て”).
    pub form_vi: String,
    /// Các đáp án đúng (đáp án đầu là đáp án mẫu).
    pub answers: Vec<String>,
    /// Cách viết kana của đáp án.
    #[serde(default)]
    pub readings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SituationPayload {
    pub hint_vi: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub feedback_vi: String,
    /// Câu hỏi tiếng Việt, ví dụ “Tình huống nào hợp với に際して?”.
    pub question_vi: String,
    /// Tình huống đúng (tiếng Việt).
    pub correct: String,
    /// 1–3 tình huống không hợp.
    pub distractors: Vec<String>,
}

/// Dữ liệu một bài, theo dạng.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Payload {
    Choice(ChoicePayload),
    Cloze(ClozePayload),
    Matching(MatchingPayload),
    Ordering(OrderingPayload),
    Correction(CorrectionPayload),
    Conjugation(ConjugationPayload),
    Situation(SituationPayload),
}

impl Payload {
    pub fn kind(&self) -> &'static str {
        match self {
            Payload::Choice(_) => KIND_CHOICE,
            Payload::Cloze(_) => KIND_CLOZE,
            Payload::Matching(_) => KIND_MATCHING,
            Payload::Ordering(_) => KIND_ORDERING,
            Payload::Correction(_) => KIND_CORRECTION,
            Payload::Conjugation(_) => KIND_CONJUGATION,
            Payload::Situation(_) => KIND_SITUATION,
        }
    }

    /// Khoá nhận ra «cùng một đề» (dạng + phần người học thấy), để không lưu hai bản giống nhau.
    /// Câu điền tính cả gợi ý; câu sắp xếp tính gợi ý và tập các mảnh, không tính thứ tự.
    pub fn prompt_key(&self) -> String {
        let text = match self {
            Payload::Choice(p) => p.stem.clone(),
            Payload::Cloze(p) => format!("{}|{}", p.stem, p.hint_vi),
            Payload::Ordering(p) => {
                let mut pieces: Vec<String> = p.pieces.iter().map(|x| norm_key(x)).collect();
                pieces.sort();
                format!("{}|{}", p.hint_vi, pieces.join("|"))
            }
            Payload::Matching(p) => p
                .pairs
                .iter()
                .map(|x| x.left.as_str())
                .collect::<Vec<_>>()
                .join("|"),
            Payload::Correction(p) => p.pieces.concat(),
            Payload::Conjugation(p) => format!("{}|{}", p.base, p.form_vi),
            Payload::Situation(p) => p.question_vi.clone(),
        };
        format!("{}:{}", self.kind(), norm_key(&text))
    }

    /// Mục đích kiểm tra của câu (chỉ chọn đáp án, điền chỗ trống, sửa câu sai có trường này).
    pub fn assessment_intent(&self) -> Option<Intent> {
        match self {
            Payload::Choice(p) => p.assessment_intent,
            Payload::Cloze(p) => p.assessment_intent,
            Payload::Correction(p) => p.assessment_intent,
            _ => None,
        }
    }

    /// Vì sao câu gốc sai (bài sửa câu sai), rỗng nếu không có.
    pub fn error_reason_vi(&self) -> &str {
        match self {
            Payload::Correction(p) => &p.error_reason_vi,
            _ => "",
        }
    }

    pub fn feedback_vi(&self) -> &str {
        match self {
            Payload::Choice(p) => &p.feedback_vi,
            Payload::Cloze(p) => &p.feedback_vi,
            Payload::Matching(p) => &p.feedback_vi,
            Payload::Ordering(p) => &p.feedback_vi,
            Payload::Correction(p) => &p.feedback_vi,
            Payload::Conjugation(p) => &p.feedback_vi,
            Payload::Situation(p) => &p.feedback_vi,
        }
    }

    pub fn hint_vi(&self) -> &str {
        match self {
            Payload::Choice(p) => &p.hint_vi,
            Payload::Cloze(p) => &p.hint_vi,
            Payload::Matching(p) => &p.hint_vi,
            Payload::Ordering(p) => &p.hint_vi,
            Payload::Correction(p) => &p.hint_vi,
            Payload::Conjugation(p) => &p.hint_vi,
            Payload::Situation(p) => &p.hint_vi,
        }
    }
}

fn chars(s: &str) -> usize {
    s.chars().count()
}

fn norm_key(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase()
}

/// Chữ chỉ gồm kana (hiragana, katakana, trường âm), không rỗng.
pub fn is_kana_text(s: &str) -> bool {
    let t = s.trim();
    !t.is_empty()
        && t.chars().all(|c| {
            matches!(c, '\u{3041}'..='\u{3096}' | '\u{30A1}'..='\u{30FA}' | 'ー' | '・' | ' ' | '　')
        })
}

fn check_text(what: &str, s: &str, max: usize) -> std::result::Result<(), String> {
    if s.trim().is_empty() {
        return Err(format!("{what} rỗng"));
    }
    if chars(s) > max {
        return Err(format!("{what} dài quá {max} ký tự"));
    }
    Ok(())
}

fn check_distinct(what: &str, items: &[String]) -> std::result::Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    for i in items {
        if !seen.insert(norm_key(i)) {
            return Err(format!("{what} có phần tử trùng: “{i}”"));
        }
    }
    Ok(())
}

/// Kiểm khuôn một bài. Sai khuôn thì không lưu; không nới điều kiện.
pub fn validate_payload(p: &Payload) -> std::result::Result<(), String> {
    check_text("gợi ý tiếng Việt", p.hint_vi(), MAX_HINT_CHARS)?;
    let feedback = p.feedback_vi();
    if !feedback.is_empty() {
        check_text("phản hồi sau khi trả lời", feedback, MAX_FEEDBACK_CHARS)?;
        if norm_key(feedback) == norm_key(p.hint_vi()) {
            return Err("phản hồi sau khi trả lời chỉ lặp lại gợi ý".into());
        }
    }
    match p.assessment_intent() {
        Some(Intent::GrammarError) if p.kind() != "correction" => {
            return Err("mục đích grammar_error chỉ dùng cho bài sửa câu sai".into());
        }
        Some(i) if i != Intent::GrammarError && p.kind() == "correction" => {
            return Err(format!(
                "bài sửa câu sai phải có mục đích grammar_error, không phải {}",
                i.as_str()
            ));
        }
        _ => {}
    }
    match p {
        Payload::Choice(c) => {
            check_text("câu hỏi", &c.stem, MAX_STEM_CHARS)?;
            check_text("đáp án đúng", &c.correct, MAX_OPTION_CHARS)?;
            if c.distractors.len() != CHOICE_DISTRACTORS {
                return Err(format!(
                    "câu chọn đáp án cần đúng {CHOICE_DISTRACTORS} phương án nhiễu, có {}",
                    c.distractors.len()
                ));
            }
            for d in &c.distractors {
                check_text("phương án nhiễu", d, MAX_OPTION_CHARS)?;
            }
            let mut all = vec![c.correct.clone()];
            all.extend(c.distractors.iter().cloned());
            check_distinct("các phương án", &all)?;
        }
        Payload::Cloze(c) => {
            check_text("câu điền", &c.stem, MAX_STEM_CHARS)?;
            let blanks = c.stem.matches(BLANK).count();
            if blanks != 1 {
                return Err(format!(
                    "câu điền chỗ trống phải có đúng một chỗ trống “{BLANK}”, có {blanks}"
                ));
            }
            if c.answers.is_empty() || c.answers.len() > MAX_CLOZE_ANSWERS {
                return Err(format!("câu điền cần 1–{MAX_CLOZE_ANSWERS} đáp án"));
            }
            for a in &c.answers {
                check_text("đáp án", a, MAX_OPTION_CHARS)?;
            }
            check_distinct("các đáp án", &c.answers)?;
            if c.readings.len() > MAX_CLOZE_ANSWERS {
                return Err(format!("quá {MAX_CLOZE_ANSWERS} cách đọc"));
            }
            for r in &c.readings {
                if !is_kana_text(r) {
                    return Err(format!("cách đọc “{r}” phải chỉ gồm kana"));
                }
                check_text("cách đọc", r, MAX_OPTION_CHARS)?;
            }
        }
        Payload::Matching(m) => {
            if m.pairs.len() < MIN_PAIRS || m.pairs.len() > MAX_PAIRS {
                return Err(format!(
                    "ghép cặp cần {MIN_PAIRS}–{MAX_PAIRS} cặp, có {}",
                    m.pairs.len()
                ));
            }
            let mut lefts = Vec::new();
            let mut rights = Vec::new();
            for pair in &m.pairs {
                check_text("vế trái", &pair.left, MAX_PAIR_CHARS)?;
                check_text("vế phải", &pair.right, MAX_PAIR_CHARS)?;
                lefts.push(pair.left.clone());
                rights.push(pair.right.clone());
            }
            check_distinct("các vế trái", &lefts)?;
            check_distinct("các vế phải", &rights)?;
        }
        Payload::Ordering(o) => {
            check_text("câu", &o.sentence, MAX_STEM_CHARS)?;
            let n = o.pieces.len();
            if !(MIN_PIECES..=MAX_PIECES).contains(&n) {
                return Err(format!(
                    "sắp xếp câu cần {MIN_PIECES}–{MAX_PIECES} mảnh, có {n}"
                ));
            }
            for piece in &o.pieces {
                check_text("mảnh câu", piece, MAX_OPTION_CHARS)?;
            }
            check_distinct("các mảnh câu", &o.pieces)?;
            let joined: String = o.pieces.concat();
            if norm_key(&joined) != norm_key(&o.sentence) {
                return Err("ghép các mảnh lại không ra đúng câu".to_string());
            }
            if o.alt_orders.len() > MAX_ALT_ORDERS {
                return Err(format!("quá {MAX_ALT_ORDERS} thứ tự đúng khác"));
            }
            let identity: Vec<usize> = (0..n).collect();
            let mut seen: Vec<&Vec<usize>> = Vec::new();
            for order in &o.alt_orders {
                if !is_permutation(order, n) {
                    return Err("thứ tự đúng khác không phải hoán vị của các mảnh".to_string());
                }
                if *order == identity || seen.contains(&order) {
                    return Err("thứ tự đúng khác bị trùng".to_string());
                }
                seen.push(order);
            }
        }
        Payload::Correction(c) => {
            if !c.error_reason_vi.is_empty() {
                check_text("lý do câu gốc sai", &c.error_reason_vi, MAX_FEEDBACK_CHARS)?;
            }
            let n = c.pieces.len();
            if !(MIN_PIECES..=MAX_PIECES).contains(&n) {
                return Err(format!(
                    "sửa câu sai cần {MIN_PIECES}–{MAX_PIECES} mảnh, có {n}"
                ));
            }
            for piece in &c.pieces {
                check_text("mảnh câu", piece, MAX_OPTION_CHARS)?;
            }
            if chars(&c.pieces.concat()) > MAX_STEM_CHARS {
                return Err(format!("câu sai dài quá {MAX_STEM_CHARS} ký tự"));
            }
            if c.wrong_index >= n {
                return Err("chỉ số mảnh sai nằm ngoài câu".to_string());
            }
            check_answers(&c.answers)?;
            let wrong = norm_key(&c.pieces[c.wrong_index]);
            if c.answers.iter().any(|a| norm_key(a) == wrong) {
                return Err("cách sửa trùng với chính mảnh sai".to_string());
            }
        }
        Payload::Conjugation(c) => {
            check_text("từ gốc", &c.base, MAX_FORM_CHARS)?;
            check_text("dạng cần chia", &c.form_vi, MAX_FORM_CHARS)?;
            check_answers(&c.answers)?;
            if c.answers.iter().any(|a| norm_key(a) == norm_key(&c.base)) {
                return Err("đáp án chia thể trùng với từ gốc".to_string());
            }
            check_readings(&c.readings)?;
        }
        Payload::Situation(c) => {
            check_text("câu hỏi tình huống", &c.question_vi, MAX_STEM_CHARS)?;
            check_text("tình huống đúng", &c.correct, MAX_SITUATION_CHARS)?;
            let n = c.distractors.len();
            if !(MIN_SITUATION_DISTRACTORS..=MAX_SITUATION_DISTRACTORS).contains(&n) {
                return Err(format!(
                    "chọn tình huống cần {MIN_SITUATION_DISTRACTORS}–{MAX_SITUATION_DISTRACTORS} tình huống nhiễu, có {n}"
                ));
            }
            for d in &c.distractors {
                check_text("tình huống nhiễu", d, MAX_SITUATION_CHARS)?;
            }
            let mut all = vec![c.correct.clone()];
            all.extend(c.distractors.iter().cloned());
            check_distinct("các tình huống", &all)?;
        }
    }
    Ok(())
}

fn check_answers(answers: &[String]) -> std::result::Result<(), String> {
    if answers.is_empty() || answers.len() > MAX_CLOZE_ANSWERS {
        return Err(format!("cần 1–{MAX_CLOZE_ANSWERS} đáp án"));
    }
    for a in answers {
        check_text("đáp án", a, MAX_OPTION_CHARS)?;
    }
    check_distinct("các đáp án", answers)
}

fn check_readings(readings: &[String]) -> std::result::Result<(), String> {
    if readings.len() > MAX_CLOZE_ANSWERS {
        return Err(format!("quá {MAX_CLOZE_ANSWERS} cách đọc"));
    }
    for r in readings {
        if !is_kana_text(r) {
            return Err(format!("cách đọc “{r}” phải chỉ gồm kana"));
        }
        check_text("cách đọc", r, MAX_OPTION_CHARS)?;
    }
    Ok(())
}

/// `order` là hoán vị của `0..n`.
pub fn is_permutation(order: &[usize], n: usize) -> bool {
    if order.len() != n {
        return false;
    }
    let mut seen = vec![false; n];
    for &i in order {
        if i >= n || seen[i] {
            return false;
        }
        seen[i] = true;
    }
    true
}

// ---------------------------------------------------------------------------------------------
// Lưu và đọc

/// Một bài đã lưu.
#[derive(Debug, Clone, PartialEq)]
pub struct ExerciseRow {
    pub id: i64,
    pub item_id: i64,
    pub purpose: String,
    pub contrast_with: Option<i64>,
    pub origin: String,
    pub payload: Payload,
    pub retired: bool,
    /// Đáp án hợp lệ thêm bằng «tính là đúng» (cloze: chữ gõ; ordering: mảng JSON thứ tự).
    pub extra_answers: Vec<String>,
}

const COLUMNS: &str =
    "id, item_id, purpose, contrast_with, origin, payload, retired_at IS NOT NULL";

fn read_row(conn: &Connection, r: &rusqlite::Row<'_>) -> rusqlite::Result<ExerciseRow> {
    let id: i64 = r.get(0)?;
    let text: String = r.get(5)?;
    let payload: Payload = serde_json::from_str(&text).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(5, rusqlite::types::Type::Text, Box::new(e))
    })?;
    let extra_answers =
        extra_answers(conn, id).map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
    Ok(ExerciseRow {
        id,
        item_id: r.get(1)?,
        purpose: r.get(2)?,
        contrast_with: r.get(3)?,
        origin: r.get(4)?,
        payload,
        retired: r.get(6)?,
        extra_answers,
    })
}

/// Lưu một bài (đã qua [`validate_payload`]). Trả id.
pub fn insert_exercise(
    conn: &Connection,
    item_id: i64,
    purpose: &str,
    contrast_with: Option<i64>,
    payload: &Payload,
    origin: &str,
    now: &str,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO exercise (item_id, kind, purpose, payload, origin, schema_version,
                               contrast_with, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            item_id,
            payload.kind(),
            purpose,
            serde_json::to_string(payload)?,
            origin,
            SCHEMA_VERSION,
            contrast_with,
            now
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Lưu một bài AI soạn dựa vào một tài liệu (bài luyện của mục lấy từ tài liệu). Bài này không bị
/// gỡ khi AI soạn lại bài luyện chung của mục; đề trùng một bài đang dùng thì bỏ qua. Trả id bài mới,
/// `None` khi trùng.
pub fn insert_document_exercise(
    conn: &Connection,
    item_id: i64,
    document_id: i64,
    payload: &Payload,
    now: &str,
) -> Result<Option<i64>> {
    let key = payload.prompt_key();
    if practice_exercises(conn, item_id)?
        .iter()
        .any(|r| r.payload.prompt_key() == key)
    {
        return Ok(None);
    }
    let id = insert_exercise(conn, item_id, PURPOSE_PRACTICE, None, payload, "ai", now)?;
    conn.execute(
        "UPDATE exercise SET document_id = ?2 WHERE id = ?1",
        params![id, document_id],
    )?;
    Ok(Some(id))
}

/// Đặt `retired_at` cho bài do AI soạn trước đó của cùng (mục, mục đích, mục đối chiếu) để bài mới
/// thay vào. Bài do sếp tạo, bài sếp đã lưu thêm đáp án («tính là đúng và nhớ câu này»), bài soạn
/// từ tài liệu (`document_id`) và lượt sai cũ trỏ tới bài cũ vẫn giữ nguyên.
pub fn retire_ai_exercises(
    conn: &Connection,
    item_id: i64,
    purpose: &str,
    contrast_with: Option<i64>,
    now: &str,
) -> Result<usize> {
    Ok(conn.execute(
        "UPDATE exercise SET retired_at = ?4
         WHERE item_id = ?1 AND purpose = ?2 AND contrast_with IS ?3
           AND origin = 'ai' AND retired_at IS NULL AND document_id IS NULL
           AND NOT EXISTS (SELECT 1 FROM exercise_answer a WHERE a.exercise_id = exercise.id)",
        params![item_id, purpose, contrast_with, now],
    )?)
}

/// Gỡ các bài luyện AI soạn mà không có phản hồi giải thích (không phải bài sai đề nên không ghi vấn đề;
/// lượt cũ vẫn giữ nguyên). Bài sếp đã lưu thêm đáp án thì không đụng. Trả số bài đã gỡ.
pub fn retire_unexplained(conn: &Connection, item_id: i64, now: &str) -> Result<usize> {
    let mut n = 0;
    for r in practice_exercises(conn, item_id)? {
        if r.origin == "ai"
            && r.extra_answers.is_empty()
            && r.payload.feedback_vi().trim().is_empty()
        {
            n += conn.execute(
                "UPDATE exercise SET retired_at = ?2 WHERE id = ?1 AND document_id IS NULL",
                params![r.id, now],
            )?;
        }
    }
    Ok(n)
}

/// Nguồn của một vấn đề bài tập (`exercise_issue.source`): sếp báo, hoặc cổng kiểm chất lượng rà lại.
pub const ISSUE_LEARNER: &str = "learner";
pub const ISSUE_GATE: &str = "gate";

/// Gỡ một bài có vấn đề (đặt `retired_at`; lượt cũ vẫn trỏ tới) và ghi một dòng `exercise_issue`
/// (trạng thái `confirmed`). Bài đã gỡ rồi vẫn ghi thêm dòng vấn đề (báo lần hai không lỗi). Trả id
/// dòng vấn đề.
pub fn retire_with_issue(
    conn: &Connection,
    exercise_id: i64,
    log_id: Option<i64>,
    source: &str,
    reason: &str,
    now: DateTime<Utc>,
) -> Result<i64> {
    let at = crate::db::ts(now);
    conn.execute(
        "UPDATE exercise SET retired_at = ?2 WHERE id = ?1 AND retired_at IS NULL",
        params![exercise_id, at],
    )?;
    conn.execute(
        "INSERT INTO exercise_issue (exercise_id, log_id, source, reason, status, created_at)
         VALUES (?1, ?2, ?3, ?4, 'confirmed', ?5)",
        params![exercise_id, log_id, source, reason, at],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Bài AI soạn còn dùng (mọi mục, mọi mục đích), theo id. Dùng để rà lại bằng cổng kiểm chất lượng.
pub fn active_ai_exercises(conn: &Connection) -> Result<Vec<ExerciseRow>> {
    collect(
        conn,
        &format!(
            "SELECT {COLUMNS} FROM exercise WHERE origin = 'ai' AND retired_at IS NULL ORDER BY id"
        ),
        &[],
    )
}

/// Bài của mục `item_id` đã bị gỡ vì vấn đề đã xác nhận: (đề như người học thấy, lý do), mới trước,
/// tối đa `limit` bài. Đưa vào lời nhắc soạn lại để AI không soạn lại kiểu bài đó.
pub fn confirmed_issues(
    conn: &Connection,
    item_id: i64,
    limit: usize,
) -> Result<Vec<(ExerciseRow, String)>> {
    let mut stmt = conn.prepare(
        "SELECT i.exercise_id, i.reason FROM exercise_issue i JOIN exercise e ON e.id = i.exercise_id
         WHERE e.item_id = ?1 AND i.status = 'confirmed' ORDER BY i.id DESC",
    )?;
    let rows: Vec<(i64, String)> = stmt
        .query_map([item_id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut out: Vec<(ExerciseRow, String)> = Vec::new();
    for (id, reason) in rows {
        if out.iter().any(|(r, _)| r.id == id) {
            continue;
        }
        if let Some(row) = exercise(conn, id)? {
            out.push((row, reason));
        }
        if out.len() >= limit {
            break;
        }
    }
    Ok(out)
}

/// Khoá đề (`prompt_key`) của các bài mục `item_id` đã bị gỡ vì vấn đề đã xác nhận: bài soạn lại trùng
/// đề thì không lưu.
pub fn issue_keys(conn: &Connection, item_id: i64) -> Result<Vec<String>> {
    Ok(confirmed_issues(conn, item_id, usize::MAX)?
        .into_iter()
        .map(|(r, _)| r.payload.prompt_key())
        .collect())
}

pub fn exercise(conn: &Connection, id: i64) -> Result<Option<ExerciseRow>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM exercise WHERE id = ?1"),
            [id],
            |r| read_row(conn, r),
        )
        .optional()?)
}

fn collect(
    conn: &Connection,
    sql: &str,
    args: &[&dyn rusqlite::ToSql],
) -> Result<Vec<ExerciseRow>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(args, |r| read_row(conn, r))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Bài đang dùng để luyện một mẫu, theo id.
pub fn practice_exercises(conn: &Connection, item_id: i64) -> Result<Vec<ExerciseRow>> {
    collect(
        conn,
        &format!(
            "SELECT {COLUMNS} FROM exercise
             WHERE item_id = ?1 AND purpose = 'practice' AND retired_at IS NULL ORDER BY id"
        ),
        params![item_id],
    )
}

/// Bài đối chiếu đang dùng của mẫu `item_id` với mẫu `other`.
pub fn contrast_exercises(conn: &Connection, item_id: i64, other: i64) -> Result<Vec<ExerciseRow>> {
    collect(
        conn,
        &format!(
            "SELECT {COLUMNS} FROM exercise
             WHERE item_id = ?1 AND contrast_with = ?2 AND purpose = 'contrast'
               AND retired_at IS NULL ORDER BY id"
        ),
        params![item_id, other],
    )
}

/// Số bài đang dùng để luyện một mẫu.
pub fn count_practice(conn: &Connection, item_id: i64) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM exercise
         WHERE item_id = ?1 AND purpose = 'practice' AND retired_at IS NULL",
        [item_id],
        |r| r.get(0),
    )?)
}

pub fn extra_answers(conn: &Connection, exercise_id: i64) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(
        "SELECT answer FROM exercise_answer WHERE exercise_id = ?1 ORDER BY rowid",
    )?;
    let rows = stmt.query_map([exercise_id], |r| r.get::<_, String>(0))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Thêm một đáp án hợp lệ (đánh dấu `manual`). Đã có thì không làm gì. Trả `true` khi vừa thêm.
pub fn add_extra_answer(
    conn: &Connection,
    exercise_id: i64,
    answer: &str,
    now: &str,
) -> Result<bool> {
    let n = conn.execute(
        "INSERT INTO exercise_answer (exercise_id, answer, origin, created_at)
         VALUES (?1, ?2, 'manual', ?3) ON CONFLICT (exercise_id, answer) DO NOTHING",
        params![exercise_id, answer, now],
    )?;
    Ok(n > 0)
}

/// Mọi thứ tự đúng của một bài sắp xếp câu: thứ tự mẫu, các thứ tự AI kèm, các thứ tự sếp thêm.
pub fn valid_orders(row: &ExerciseRow) -> Vec<Vec<usize>> {
    let Payload::Ordering(o) = &row.payload else {
        return Vec::new();
    };
    let mut out: Vec<Vec<usize>> = vec![(0..o.pieces.len()).collect()];
    out.extend(o.alt_orders.iter().cloned());
    for extra in &row.extra_answers {
        if let Ok(order) = serde_json::from_str::<Vec<usize>>(extra) {
            if is_permutation(&order, o.pieces.len()) && !out.contains(&order) {
                out.push(order);
            }
        }
    }
    out
}

/// Câu hỏi của bài dưới dạng chữ (để AI hiểu người học đã sai câu nào).
pub fn question_text(row: &ExerciseRow) -> String {
    let hint = row.payload.hint_vi();
    match &row.payload {
        Payload::Choice(c) => format!("{} (gợi ý: {hint}; phương án: {})", c.stem, {
            let mut all = vec![c.correct.clone()];
            all.extend(c.distractors.iter().cloned());
            all.join(" / ")
        }),
        Payload::Cloze(c) => format!("{} (gợi ý: {hint})", c.stem),
        Payload::Matching(m) => format!(
            "Ghép cặp: {} (gợi ý: {hint})",
            m.pairs
                .iter()
                .map(|p| p.left.as_str())
                .collect::<Vec<_>>()
                .join(" / ")
        ),
        Payload::Ordering(o) => format!(
            "Sắp xếp các mảnh thành câu: {} (gợi ý: {hint})",
            o.pieces.join(" / ")
        ),
        Payload::Correction(c) => format!(
            "Tìm và sửa mảnh sai trong câu: {} (gợi ý: {hint})",
            c.pieces.join(" / ")
        ),
        Payload::Conjugation(c) => format!("Chia {} sang {} (gợi ý: {hint})", c.base, c.form_vi),
        Payload::Situation(c) => {
            format!("{} (gợi ý: {hint}; phương án: {})", c.question_vi, {
                let mut all = vec![c.correct.clone()];
                all.extend(c.distractors.iter().cloned());
                all.join(" / ")
            })
        }
    }
}

/// Câu đã sửa đúng của bài sửa câu sai (cách sửa mẫu).
pub fn corrected_sentence(c: &CorrectionPayload) -> String {
    c.pieces
        .iter()
        .enumerate()
        .map(|(i, p)| {
            if i == c.wrong_index {
                c.answers.first().cloned().unwrap_or_default()
            } else {
                p.clone()
            }
        })
        .collect()
}

/// Đáp án để hiện lại sau khi trả lời.
pub fn expected_text(row: &ExerciseRow) -> String {
    match &row.payload {
        Payload::Choice(c) => c.correct.clone(),
        Payload::Cloze(c) => {
            let mut all = c.answers.clone();
            all.extend(row.extra_answers.iter().cloned());
            all.join(" / ")
        }
        Payload::Matching(m) => m
            .pairs
            .iter()
            .map(|p| format!("{} → {}", p.left, p.right))
            .collect::<Vec<_>>()
            .join("; "),
        Payload::Ordering(o) => o.sentence.clone(),
        Payload::Correction(c) => corrected_sentence(c),
        Payload::Conjugation(c) => {
            let mut all = c.answers.clone();
            all.extend(row.extra_answers.iter().cloned());
            all.join(" / ")
        }
        Payload::Situation(c) => c.correct.clone(),
    }
}

// ---------------------------------------------------------------------------------------------
// Bản gửi giao diện (không chứa đáp án; máy chủ chấm)

/// Một mảnh câu trong bài sắp xếp; `index` là vị trí đúng mẫu, giao diện gửi lại các `index` theo
/// thứ tự sếp xếp.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PublicPiece {
    pub index: usize,
    pub text: String,
}

/// Bài như giao diện cần để dựng. Chỉ trường của dạng đó có giá trị.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PublicExercise {
    pub id: i64,
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub purpose: String,
    pub hint_vi: String,
    /// Chọn đáp án, điền chỗ trống: câu hỏi.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stem: Option<String>,
    /// Chọn đáp án: các phương án đã xáo.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// Sắp xếp câu: các mảnh đã xáo.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pieces: Vec<PublicPiece>,
    /// Ghép cặp: vế trái (giữ thứ tự) và vế phải (đã xáo).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lefts: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rights: Vec<String>,
    /// Chia thể: dạng cần chia (từ gốc nằm ở `stem`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form_vi: Option<String>,
}

/// Xáo trộn có hạt giống: cùng `seed` cho cùng thứ tự (thẻ không đổi chỗ giữa hai lần tải).
pub fn shuffled<T: Clone>(items: &[T], seed: u64) -> Vec<T> {
    let mut v: Vec<T> = items.to_vec();
    let mut state = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    let n = v.len();
    for i in (1..n).rev() {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let j = ((state >> 33) % (i as u64 + 1)) as usize;
        v.swap(i, j);
    }
    v
}

/// Xáo mà bảo đảm khác thứ tự gốc khi có từ 2 phần tử khác nhau (xoay một bước nếu trùng).
fn shuffled_not_same<T: Clone + PartialEq>(items: &[T], seed: u64) -> Vec<T> {
    let v = shuffled(items, seed);
    if v == items && v.len() > 1 {
        let mut r = v.clone();
        r.rotate_left(1);
        if r != items {
            return r;
        }
    }
    v
}

pub fn public_view(row: &ExerciseRow, seed: u64) -> PublicExercise {
    let seed = seed.wrapping_add(row.id as u64);
    let mut out = PublicExercise {
        id: row.id,
        kind: row.payload.kind(),
        purpose: row.purpose.clone(),
        hint_vi: row.payload.hint_vi().to_string(),
        stem: None,
        options: Vec::new(),
        pieces: Vec::new(),
        lefts: Vec::new(),
        rights: Vec::new(),
        form_vi: None,
    };
    match &row.payload {
        Payload::Choice(c) => {
            let mut all = vec![c.correct.clone()];
            all.extend(c.distractors.iter().cloned());
            out.stem = Some(c.stem.clone());
            out.options = shuffled(&all, seed);
        }
        Payload::Cloze(c) => {
            out.stem = Some(c.stem.clone());
        }
        Payload::Matching(m) => {
            let rights: Vec<String> = m.pairs.iter().map(|p| p.right.clone()).collect();
            out.lefts = m.pairs.iter().map(|p| p.left.clone()).collect();
            out.rights = shuffled_not_same(&rights, seed);
        }
        Payload::Ordering(o) => {
            let pieces: Vec<PublicPiece> = o
                .pieces
                .iter()
                .enumerate()
                .map(|(index, text)| PublicPiece {
                    index,
                    text: text.clone(),
                })
                .collect();
            out.pieces = shuffled_not_same(&pieces, seed);
        }
        Payload::Correction(c) => {
            // Giữ đúng thứ tự câu: sếp tìm mảnh sai, không xếp lại.
            out.pieces = c
                .pieces
                .iter()
                .enumerate()
                .map(|(index, text)| PublicPiece {
                    index,
                    text: text.clone(),
                })
                .collect();
        }
        Payload::Conjugation(c) => {
            out.stem = Some(c.base.clone());
            out.form_vi = Some(c.form_vi.clone());
        }
        Payload::Situation(c) => {
            let mut all = vec![c.correct.clone()];
            all.extend(c.distractors.iter().cloned());
            out.stem = Some(c.question_vi.clone());
            out.options = shuffled(&all, seed);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cloze(stem: &str) -> Payload {
        Payload::Cloze(ClozePayload {
            assessment_intent: None,
            stem: stem.to_string(),
            hint_vi: "Tôi đi học.".to_string(),
            feedback_vi: String::new(),
            answers: vec!["に".to_string()],
            readings: vec![],
        })
    }

    #[test]
    fn cloze_needs_exactly_one_blank() {
        assert!(validate_payload(&cloze("学校＿＿行きます。")).is_ok());
        assert!(validate_payload(&cloze("学校行きます。")).is_err());
        assert!(validate_payload(&cloze("＿＿学校＿＿行きます。")).is_err());
    }

    #[test]
    fn cloze_readings_must_be_kana() {
        let mut p = ClozePayload {
            assessment_intent: None,
            stem: "＿＿行く".to_string(),
            hint_vi: "đi".to_string(),
            feedback_vi: String::new(),
            answers: vec!["学校へ".to_string()],
            readings: vec!["がっこうへ".to_string()],
        };
        assert!(validate_payload(&Payload::Cloze(p.clone())).is_ok());
        p.readings = vec!["gakkou".to_string()];
        assert!(validate_payload(&Payload::Cloze(p.clone())).is_err());
        p.readings = vec!["学校".to_string()];
        assert!(validate_payload(&Payload::Cloze(p)).is_err());
    }

    #[test]
    fn choice_needs_three_distinct_distractors() {
        let ok = ChoicePayload {
            assessment_intent: None,
            stem: "雨＿＿、行きません。".to_string(),
            hint_vi: "Vì mưa nên không đi.".to_string(),
            feedback_vi: String::new(),
            correct: "ので".to_string(),
            distractors: vec![
                "ように".to_string(),
                "ために".to_string(),
                "のに".to_string(),
            ],
        };
        assert!(validate_payload(&Payload::Choice(ok.clone())).is_ok());
        let mut dup = ok.clone();
        dup.distractors[1] = "ように".to_string();
        assert!(validate_payload(&Payload::Choice(dup)).is_err());
        let mut same = ok.clone();
        same.distractors[0] = "ので".to_string();
        assert!(validate_payload(&Payload::Choice(same)).is_err());
        let mut two = ok;
        two.distractors.pop();
        assert!(validate_payload(&Payload::Choice(two)).is_err());
    }

    #[test]
    fn matching_needs_three_to_five_unique_pairs() {
        let pair = |l: &str, r: &str| MatchPair {
            left: l.to_string(),
            right: r.to_string(),
        };
        let ok = MatchingPayload {
            hint_vi: "Ghép".to_string(),
            feedback_vi: String::new(),
            pairs: vec![pair("a", "1"), pair("b", "2"), pair("c", "3")],
        };
        assert!(validate_payload(&Payload::Matching(ok.clone())).is_ok());
        let mut two = ok.clone();
        two.pairs.pop();
        assert!(validate_payload(&Payload::Matching(two)).is_err());
        let mut dup = ok;
        dup.pairs[2] = pair("c", "1");
        assert!(validate_payload(&Payload::Matching(dup)).is_err());
    }

    #[test]
    fn ordering_pieces_must_rebuild_the_sentence_and_orders_must_be_permutations() {
        let mut o = OrderingPayload {
            hint_vi: "Tôi ăn cơm.".to_string(),
            feedback_vi: String::new(),
            sentence: "私はご飯を食べます。".to_string(),
            pieces: vec![
                "私は".to_string(),
                "ご飯を".to_string(),
                "食べます。".to_string(),
            ],
            alt_orders: vec![vec![1, 0, 2]],
        };
        assert!(validate_payload(&Payload::Ordering(o.clone())).is_ok());
        o.alt_orders = vec![vec![1, 1, 2]];
        assert!(validate_payload(&Payload::Ordering(o.clone())).is_err());
        o.alt_orders = vec![vec![0, 1, 2]];
        assert!(validate_payload(&Payload::Ordering(o.clone())).is_err());
        o.alt_orders = vec![];
        o.sentence = "私はパンを食べます。".to_string();
        assert!(validate_payload(&Payload::Ordering(o)).is_err());
    }

    #[test]
    fn public_view_hides_answers_and_keeps_piece_indexes() {
        let row = ExerciseRow {
            id: 1,
            item_id: 1,
            purpose: PURPOSE_PRACTICE.to_string(),
            contrast_with: None,
            origin: "ai".to_string(),
            payload: Payload::Ordering(OrderingPayload {
                hint_vi: "h".to_string(),
                feedback_vi: String::new(),
                sentence: "ABC".to_string(),
                pieces: vec!["A".to_string(), "B".to_string(), "C".to_string()],
                alt_orders: vec![],
            }),
            retired: false,
            extra_answers: vec![],
        };
        let v = public_view(&row, 7);
        assert_eq!(v.pieces.len(), 3);
        let order: Vec<usize> = v.pieces.iter().map(|p| p.index).collect();
        assert_ne!(order, vec![0, 1, 2], "mảnh phải được xáo");
        assert!(is_permutation(&order, 3));
        assert_eq!(public_view(&row, 7), v, "cùng hạt giống cho cùng thứ tự");
    }

    #[test]
    fn permutation_check() {
        assert!(is_permutation(&[2, 0, 1], 3));
        assert!(!is_permutation(&[0, 0, 1], 3));
        assert!(!is_permutation(&[0, 1], 3));
        assert!(!is_permutation(&[0, 1, 3], 3));
    }

    #[test]
    fn payload_round_trips_through_json_with_type_tag() {
        let p = cloze("学校＿＿行きます。");
        let text = serde_json::to_string(&p).unwrap();
        assert!(text.contains("\"type\":\"cloze\""), "{text}");
        assert_eq!(serde_json::from_str::<Payload>(&text).unwrap(), p);
    }
}
