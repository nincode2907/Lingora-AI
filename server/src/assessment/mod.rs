//! `assessment`: đánh giá câu trả lời. Chấm ở máy chủ, theo luật, không gọi AI.
//!
//! - Thẻ lật (`flip`): người học tự chấm bằng 4 nút; module này đổi nút thành mức đánh giá FSRS.
//! - «Chọn nghĩa» (`choice`): đúng khi phương án chọn là một nghĩa tiếng Việt đã lưu của từ.
//! - «Gõ cách đọc bằng kana» (`kana_input`): đổi katakana sang hiragana, bỏ khoảng trắng rồi so
//!   với cách đọc của từ.
//!
//! - Bài ngữ pháp (Mốc 3): «chọn đáp án» (`choice`), «điền chỗ trống» (`cloze`), «ghép cặp»
//!   (`matching`), «sắp xếp câu» (`ordering`). Chấm theo dữ liệu bài đã lưu, không gọi AI; câu điền
//!   nhận mọi đáp án hợp lệ (kể cả đáp án sếp thêm bằng «tính là đúng») và cách đọc kana.
//! - Mỗi câu sai tự chấm ghi một dòng «lỗi» (`mistake`); AI phân tích nhóm lỗi ở nền.
//!
//! Câu chấm tự động: đúng → «Được», sai → «Quên». Đã dùng gợi ý thì đúng chỉ được «Khó», xem đáp án
//! là «Quên» (`grade_with_hints`). Bài dò để các mốc sau.

pub mod mistake;
pub mod placement;
pub mod practice;
pub mod reading;
pub mod weak;

use crate::content::exercise::{self, ExerciseRow, Payload};
use crate::memory::{self, Grade};

/// Dạng bài thẻ lật.
pub const EXERCISE_FLIP: &str = "flip";
/// Dạng bài chọn nghĩa.
pub const EXERCISE_CHOICE: &str = "choice";
/// Dạng bài gõ cách đọc bằng kana.
pub const EXERCISE_KANA_INPUT: &str = "kana_input";

/// Dạng bài điền chỗ trống, ghép cặp, sắp xếp câu (bài ngữ pháp). Bài chọn đáp án của mẫu ngữ pháp
/// dùng chung tên `choice` với «chọn nghĩa» của từ; máy chủ phân biệt theo kỹ năng của thẻ.
pub const EXERCISE_CLOZE: &str = exercise::KIND_CLOZE;
pub const EXERCISE_MATCHING: &str = exercise::KIND_MATCHING;
pub const EXERCISE_ORDERING: &str = exercise::KIND_ORDERING;
pub const EXERCISE_CORRECTION: &str = exercise::KIND_CORRECTION;
pub const EXERCISE_CONJUGATION: &str = exercise::KIND_CONJUGATION;
pub const EXERCISE_SITUATION: &str = exercise::KIND_SITUATION;

/// Các dạng bài máy chủ nhận.
pub const EXERCISE_TYPES: &[&str] = &[
    EXERCISE_FLIP,
    EXERCISE_CHOICE,
    EXERCISE_KANA_INPUT,
    EXERCISE_CLOZE,
    EXERCISE_MATCHING,
    EXERCISE_ORDERING,
    EXERCISE_CORRECTION,
    EXERCISE_CONJUGATION,
    EXERCISE_SITUATION,
];

/// Nhóm lỗi (danh sách cố định): mã và nhãn tiếng Việt. AI chỉ được xếp lỗi vào một trong các nhóm này.
pub const CATEGORIES: &[(&str, &str)] = &[
    ("meaning", "Nhầm nghĩa"),
    ("reading", "Sai cách đọc"),
    ("particle", "Nhầm trợ từ"),
    ("conjugation", "Chia sai"),
    ("confusable", "Nhầm hai mẫu"),
    ("word_order", "Sai trật tự"),
    ("other", "Khác"),
];
/// Nhóm «nhầm hai mẫu»: chỉ nhóm này mới có mẫu bị nhầm đi kèm.
pub const CATEGORY_CONFUSABLE: &str = "confusable";

pub fn is_category(code: &str) -> bool {
    CATEGORIES.iter().any(|(c, _)| *c == code)
}

pub fn category_label(code: &str) -> Option<&'static str> {
    CATEGORIES.iter().find(|(c, _)| *c == code).map(|(_, l)| *l)
}

/// Nút của thẻ lật → mức đánh giá FSRS: `again` (Quên), `hard` (Khó), `good` (Được), `easy` (Dễ).
pub fn grade_flip(button: &str) -> Option<Grade> {
    match button {
        "again" => Some(Grade::Again),
        "hard" => Some(Grade::Hard),
        "good" => Some(Grade::Good),
        "easy" => Some(Grade::Easy),
        _ => None,
    }
}

pub fn is_known_exercise(kind: &str) -> bool {
    EXERCISE_TYPES.contains(&kind)
}

/// Mức đánh giá của câu chấm tự động.
pub fn grade_for(correct: bool) -> Grade {
    if correct {
        Grade::Good
    } else {
        Grade::Again
    }
}

/// Mức FSRS của một câu tự chấm khi có thể đã dùng gợi ý:
/// - xem đáp án: «Quên», dù có gõ gì;
/// - sai: «Quên»;
/// - đúng nhưng đã mở gợi ý lộ một phần đáp án (âm đầu, chữ đầu, mảnh đầu câu, cặp ghép sẵn):
///   «Quên», vì FSRS coi «Khó» là một lần nhớ thành công, mà đáp án cần nhớ đã bị lộ (nhanxet
///   14/12/2026, FSRS Rating Policy);
/// - đúng sau gợi ý không lộ đáp án (âm Hán Việt, gợi ý nghĩa, loại một phương án): «Khó» (không
///   bao giờ «Được» hay «Dễ», vì chưa nhớ được một mình);
/// - đúng, không gợi ý: «Được».
pub fn grade_with_hints(correct: bool, hints: &memory::HintUse) -> Grade {
    if hints.gave_up || !correct || hints.revealed {
        Grade::Again
    } else if hints.steps > 0 {
        Grade::Hard
    } else {
        Grade::Good
    }
}

/// «Chọn nghĩa»: đúng khi phương án chọn trùng một nghĩa đã lưu (bỏ khoảng trắng hai đầu, không
/// phân biệt hoa thường).
pub fn check_choice(chosen: &str, meanings: &[String]) -> bool {
    let c = chosen.trim().to_lowercase();
    !c.is_empty() && meanings.iter().any(|m| m.trim().to_lowercase() == c)
}

/// Chuẩn hoá chữ kana để so: katakana → hiragana, bỏ mọi khoảng trắng (kể cả khoảng trắng toàn
/// khổ) và dấu chấm giữa `・`.
pub fn normalize_kana(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && *c != '・')
        .map(|c| match c {
            '\u{30A1}'..='\u{30F6}' => char::from_u32(c as u32 - 0x60).unwrap_or(c),
            _ => c,
        })
        .collect()
}

/// «Gõ cách đọc bằng kana»: đúng khi chữ gõ (đã chuẩn hoá) trùng cách đọc.
pub fn check_kana(typed: &str, reading: &str) -> bool {
    let t = normalize_kana(typed);
    !t.is_empty() && t == normalize_kana(reading)
}

/// Chuẩn hoá một câu trả lời điền chỗ trống để so: katakana → hiragana, bỏ khoảng trắng, dấu câu
/// (。、．，.,!?！？) và không phân biệt hoa thường.
pub fn normalize_answer(s: &str) -> String {
    normalize_kana(s)
        .chars()
        .filter(|c| {
            !matches!(
                c,
                '。' | '、' | '．' | '，' | '.' | ',' | '!' | '！' | '?' | '？'
            )
        })
        .collect::<String>()
        .to_lowercase()
}

/// Câu trả lời của sếp cho một bài ngữ pháp.
#[derive(Debug, Clone, PartialEq)]
pub enum Response {
    /// Chọn đáp án: phương án đã chọn.
    Choice(String),
    /// Điền chỗ trống: chữ đã gõ.
    Typed(String),
    /// Sắp xếp câu: chỉ số các mảnh theo thứ tự sếp xếp.
    Order(Vec<usize>),
    /// Ghép cặp: các cặp (vế trái, vế phải) sếp ghép.
    Pairs(Vec<(String, String)>),
    /// Sửa câu sai: mảnh sếp chọn là sai và chữ sếp gõ để thay.
    Correction { index: usize, typed: String },
}

/// Kết quả chấm một bài ngữ pháp.
#[derive(Debug, Clone, PartialEq)]
pub struct Verdict {
    pub correct: bool,
    /// Câu đúng có dùng đúng mẫu đang luyện. Sai khi câu đúng nhờ một đáp án thay thế không chứa đáp
    /// án mẫu (へ khi bài luyện に): câu hợp lệ nhưng chưa phải bằng chứng về mẫu (nhanxet mục 3).
    /// Câu sai thì luôn `true` (không có gì để phân biệt).
    pub on_target: bool,
    /// Đáp án để hiện lại.
    pub expected: String,
    /// Câu trả lời để lưu kèm dòng lỗi: chữ, hoặc JSON (mảng chỉ số, mảng cặp).
    pub given: String,
}

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// «Chọn đáp án»: đúng khi phương án chọn trùng đáp án đúng.
pub fn check_exercise_choice(chosen: &str, correct: &str) -> bool {
    !chosen.trim().is_empty() && same(chosen, correct)
}

/// «Điền chỗ trống»: đúng khi chữ gõ (đã chuẩn hoá) trùng một đáp án, một cách đọc kana, hoặc một đáp
/// án sếp đã thêm bằng «tính là đúng».
pub fn check_cloze(typed: &str, row: &ExerciseRow) -> bool {
    let Payload::Cloze(c) = &row.payload else {
        return false;
    };
    let t = normalize_answer(typed);
    if t.is_empty() {
        return false;
    }
    c.answers
        .iter()
        .chain(c.readings.iter())
        .chain(row.extra_answers.iter())
        .any(|a| normalize_answer(a) == t)
}

/// Chữ gõ trùng một đáp án, một cách đọc hoặc một đáp án sếp đã thêm (đã chuẩn hoá).
fn typed_matches<'a>(typed: &str, answers: impl Iterator<Item = &'a String>) -> bool {
    let t = normalize_answer(typed);
    !t.is_empty() && answers.into_iter().any(|a| normalize_answer(a) == t)
}

/// «Chia thể»: như điền chỗ trống, so với đáp án, cách viết kana và đáp án sếp đã thêm.
pub fn check_conjugation(typed: &str, row: &ExerciseRow) -> bool {
    let Payload::Conjugation(c) = &row.payload else {
        return false;
    };
    typed_matches(
        typed,
        c.answers
            .iter()
            .chain(c.readings.iter())
            .chain(row.extra_answers.iter()),
    )
}

/// «Sửa câu sai»: đúng khi chọn đúng mảnh sai và gõ một cách sửa đúng.
pub fn check_correction(index: usize, typed: &str, row: &ExerciseRow) -> bool {
    let Payload::Correction(c) = &row.payload else {
        return false;
    };
    index == c.wrong_index && typed_matches(typed, c.answers.iter().chain(row.extra_answers.iter()))
}

/// «Sắp xếp câu»: đúng khi thứ tự là một trong các thứ tự hợp lệ của bài (thứ tự mẫu, thứ tự AI kèm,
/// thứ tự sếp thêm); thứ tự không phải hoán vị của các mảnh thì sai.
pub fn check_ordering(order: &[usize], row: &ExerciseRow) -> bool {
    exercise::valid_orders(row)
        .iter()
        .any(|o| o.as_slice() == order)
}

/// «Ghép cặp»: đúng khi ghép đủ mọi vế trái và mỗi cặp là một cặp của bài.
pub fn check_matching(pairs: &[(String, String)], row: &ExerciseRow) -> bool {
    let Payload::Matching(m) = &row.payload else {
        return false;
    };
    if pairs.len() != m.pairs.len() {
        return false;
    }
    let mut used = vec![false; m.pairs.len()];
    for (left, right) in pairs {
        let hit = m
            .pairs
            .iter()
            .position(|p| same(&p.left, left) && same(&p.right, right));
        match hit {
            Some(i) if !used[i] => used[i] = true,
            _ => return false,
        }
    }
    true
}

/// Chấm một bài ngữ pháp. `Err` khi kiểu câu trả lời không hợp với dạng bài (lỗi của giao diện).
pub fn grade_exercise(row: &ExerciseRow, response: &Response) -> Result<Verdict, String> {
    let expected = exercise::expected_text(row);
    let (correct, given) = match (&row.payload, response) {
        (Payload::Choice(c), Response::Choice(chosen)) => {
            (check_exercise_choice(chosen, &c.correct), chosen.clone())
        }
        (Payload::Cloze(_), Response::Typed(typed)) => {
            (check_cloze(typed, row), typed.trim().to_string())
        }
        (Payload::Ordering(_), Response::Order(order)) => (
            check_ordering(order, row),
            serde_json::to_string(order).map_err(|e| e.to_string())?,
        ),
        (Payload::Matching(_), Response::Pairs(pairs)) => (
            check_matching(pairs, row),
            serde_json::to_string(pairs).map_err(|e| e.to_string())?,
        ),
        (Payload::Conjugation(_), Response::Typed(typed)) => {
            (check_conjugation(typed, row), typed.trim().to_string())
        }
        (Payload::Situation(c), Response::Choice(chosen)) => {
            (check_exercise_choice(chosen, &c.correct), chosen.clone())
        }
        (Payload::Correction(c), Response::Correction { index, typed }) => (
            check_correction(*index, typed, row),
            format!(
                "{} → {}",
                c.pieces.get(*index).cloned().unwrap_or_default(),
                typed.trim()
            ),
        ),
        _ => {
            return Err(format!(
                "câu trả lời không hợp với dạng bài “{}”",
                row.payload.kind()
            ))
        }
    };
    let on_target = !correct || answer_on_target(row, &given);
    Ok(Verdict {
        correct,
        on_target,
        expected,
        given,
    })
}

/// Câu điền đúng có chứa đáp án mẫu (đáp án đầu, hoặc cách đọc kana của nó), hay là đáp án sếp đã
/// tự thêm. Đáp án thay thế khác (AI ghi thêm vì câu vẫn tự nhiên) chỉ chứng minh câu hợp lệ. Dạng
/// bài khác chỉ có một đáp án nên luôn đúng mẫu.
pub fn answer_on_target(row: &ExerciseRow, given: &str) -> bool {
    let (answers, readings) = match &row.payload {
        Payload::Cloze(c) => (&c.answers, &c.readings),
        Payload::Conjugation(c) => (&c.answers, &c.readings),
        _ => return true,
    };
    let g = normalize_answer(given);
    let model = answers
        .first()
        .into_iter()
        .chain(readings.first())
        .map(|a| normalize_answer(a))
        .filter(|a| !a.is_empty());
    let manual = row.extra_answers.iter().map(|a| normalize_answer(a));
    let mut model = model;
    model.any(|m| g.contains(&m)) || manual.into_iter().any(|m| m == g)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::exercise::{
        ChoicePayload, ClozePayload, MatchPair, MatchingPayload, OrderingPayload,
    };

    fn row(payload: Payload) -> ExerciseRow {
        ExerciseRow {
            id: 1,
            item_id: 1,
            purpose: exercise::PURPOSE_PRACTICE.to_string(),
            contrast_with: None,
            origin: "ai".to_string(),
            payload,
            retired: false,
            extra_answers: Vec::new(),
        }
    }

    fn cloze_row() -> ExerciseRow {
        row(Payload::Cloze(ClozePayload {
            assessment_intent: None,
            stem: "雨＿＿行きません。".to_string(),
            hint_vi: "Vì mưa nên không đi.".to_string(),
            feedback_vi: String::new(),
            answers: vec!["なので".to_string(), "だから".to_string()],
            readings: vec!["なので".to_string()],
        }))
    }

    #[test]
    fn cloze_accepts_the_sample_a_second_answer_katakana_and_trailing_punctuation() {
        let r = cloze_row();
        assert!(check_cloze("なので", &r));
        assert!(check_cloze("だから", &r), "đáp án hợp lệ thứ hai");
        assert!(check_cloze("ナノデ", &r), "katakana");
        assert!(check_cloze(" だから。", &r), "khoảng trắng và dấu câu");
        assert!(!check_cloze("ために", &r));
        assert!(!check_cloze("", &r));
    }

    #[test]
    fn cloze_accepts_kana_reading_of_a_kanji_answer() {
        let r = row(Payload::Cloze(ClozePayload {
            assessment_intent: None,
            stem: "＿＿へ行きます。".to_string(),
            hint_vi: "Đi tới trường.".to_string(),
            feedback_vi: String::new(),
            answers: vec!["学校".to_string()],
            readings: vec!["がっこう".to_string()],
        }));
        assert!(check_cloze("学校", &r));
        assert!(check_cloze("がっこう", &r));
        assert!(check_cloze("ガッコウ", &r));
        assert!(!check_cloze("がくせい", &r));
    }

    #[test]
    fn cloze_accepts_answers_added_by_count_as_correct() {
        let mut r = cloze_row();
        assert!(!check_cloze("ですから", &r));
        r.extra_answers.push("ですから".to_string());
        assert!(check_cloze("ですから", &r));
    }

    #[test]
    fn choice_ignores_case_and_edges() {
        assert!(check_exercise_choice(" ので ", "ので"));
        assert!(!check_exercise_choice("から", "ので"));
        assert!(!check_exercise_choice("", ""));
    }

    #[test]
    fn ordering_accepts_canonical_alt_and_added_orders() {
        let mut r = row(Payload::Ordering(OrderingPayload {
            hint_vi: "Tôi ăn cơm.".to_string(),
            feedback_vi: String::new(),
            sentence: "私はご飯を食べます。".to_string(),
            pieces: vec![
                "私は".to_string(),
                "ご飯を".to_string(),
                "食べます。".to_string(),
            ],
            alt_orders: vec![vec![1, 0, 2]],
        }));
        assert!(check_ordering(&[0, 1, 2], &r));
        assert!(check_ordering(&[1, 0, 2], &r));
        assert!(!check_ordering(&[2, 1, 0], &r));
        assert!(!check_ordering(&[0, 1], &r));
        r.extra_answers.push("[2,0,1]".to_string());
        assert!(check_ordering(&[2, 0, 1], &r));
        r.extra_answers.push("[9,9,9]".to_string());
        assert!(!check_ordering(&[9, 9, 9], &r), "chỉ nhận hoán vị");
    }

    #[test]
    fn matching_needs_every_pair_exactly_once() {
        let pair = |l: &str, r: &str| MatchPair {
            left: l.to_string(),
            right: r.to_string(),
        };
        let r = row(Payload::Matching(MatchingPayload {
            hint_vi: "Ghép".to_string(),
            feedback_vi: String::new(),
            pairs: vec![
                pair("から", "vì (chủ quan)"),
                pair("ので", "vì (khách quan)"),
                pair("ために", "để"),
            ],
        }));
        let ok = vec![
            ("ので".to_string(), "vì (khách quan)".to_string()),
            ("から".to_string(), "vì (chủ quan)".to_string()),
            ("ために".to_string(), "để".to_string()),
        ];
        assert!(check_matching(&ok, &r));
        let mut swapped = ok.clone();
        swapped[0].1 = "để".to_string();
        swapped[2].1 = "vì (khách quan)".to_string();
        assert!(!check_matching(&swapped, &r));
        assert!(!check_matching(&ok[..2], &r));
        let twice = vec![ok[0].clone(), ok[0].clone(), ok[2].clone()];
        assert!(!check_matching(&twice, &r));
    }

    #[test]
    fn grade_exercise_returns_expected_and_given_and_rejects_wrong_response_kind() {
        let r = row(Payload::Choice(ChoicePayload {
            assessment_intent: None,
            stem: "雨＿＿、行きません。".to_string(),
            hint_vi: "Vì mưa.".to_string(),
            feedback_vi: String::new(),
            correct: "ので".to_string(),
            distractors: vec![
                "ように".to_string(),
                "ために".to_string(),
                "のに".to_string(),
            ],
        }));
        let v = grade_exercise(&r, &Response::Choice("ように".to_string())).unwrap();
        assert!(!v.correct);
        assert_eq!((v.expected.as_str(), v.given.as_str()), ("ので", "ように"));
        assert!(grade_exercise(&r, &Response::Typed("ので".to_string())).is_err());
        assert_eq!(grade_for(v.correct), Grade::Again);
    }

    #[test]
    fn categories_are_a_fixed_list() {
        assert!(is_category("confusable"));
        assert!(!is_category("tiếng lóng"));
        assert_eq!(category_label("word_order"), Some("Sai trật tự"));
        assert_eq!(CATEGORIES.len(), 7);
    }

    #[test]
    fn flip_buttons_map_to_fsrs_grades() {
        assert_eq!(grade_flip("again"), Some(Grade::Again));
        assert_eq!(grade_flip("hard"), Some(Grade::Hard));
        assert_eq!(grade_flip("good"), Some(Grade::Good));
        assert_eq!(grade_flip("easy"), Some(Grade::Easy));
        assert_eq!(grade_flip("Good"), None);
        assert_eq!(grade_flip(""), None);
    }

    #[test]
    fn known_exercise_types() {
        assert!(is_known_exercise("flip"));
        assert!(is_known_exercise("choice"));
        assert!(is_known_exercise("kana_input"));
        assert!(is_known_exercise("cloze"));
        assert!(is_known_exercise("matching"));
        assert!(is_known_exercise("ordering"));
        assert!(!is_known_exercise("drag_and_drop"));
    }

    #[test]
    fn kana_input_ignores_katakana_and_spaces() {
        assert!(check_kana("がくせい", "がくせい"));
        assert!(check_kana("ガクセイ", "がくせい"));
        assert!(check_kana(" がく　せい ", "がくせい"));
        assert!(!check_kana("がくせ", "がくせい"));
        assert!(!check_kana("gakusei", "がくせい"));
        assert!(!check_kana("", "がくせい"));
        // Trường âm của katakana giữ nguyên «ー».
        assert!(check_kana("コーヒー", "こーひー"));
    }

    #[test]
    fn choice_matches_any_saved_meaning() {
        let m = vec!["học sinh".to_string(), "sinh viên".to_string()];
        assert!(check_choice("Sinh viên", &m));
        assert!(check_choice(" học sinh ", &m));
        assert!(!check_choice("giáo viên", &m));
        assert!(!check_choice("", &m));
        assert_eq!(grade_for(true), Grade::Good);
        assert_eq!(grade_for(false), Grade::Again);
    }

    #[test]
    fn hints_cap_the_grade() {
        use crate::memory::HintUse;
        let none = HintUse::default();
        let one = HintUse {
            steps: 1,
            ..HintUse::default()
        };
        let two = HintUse {
            steps: 2,
            ..HintUse::default()
        };
        let gave_up = HintUse {
            steps: 2,
            gave_up: true,
            revealed: false,
        };
        let revealed = HintUse {
            steps: 2,
            gave_up: false,
            revealed: true,
        };
        assert_eq!(grade_with_hints(true, &none), Grade::Good);
        assert_eq!(grade_with_hints(true, &one), Grade::Hard);
        assert_eq!(grade_with_hints(true, &two), Grade::Hard);
        assert_eq!(grade_with_hints(false, &none), Grade::Again);
        assert_eq!(grade_with_hints(false, &two), Grade::Again);
        // Xem đáp án luôn là «Quên», kể cả khi (sai quy ước) câu được báo đúng.
        assert_eq!(grade_with_hints(true, &gave_up), Grade::Again);
        // Gợi ý đã lộ một phần đáp án: đúng cũng chưa phải tự nhớ.
        assert_eq!(grade_with_hints(true, &revealed), Grade::Again);
    }

    #[test]
    fn an_alternative_answer_is_correct_but_not_evidence_for_the_pattern() {
        let mut r = row(Payload::Cloze(ClozePayload {
            assessment_intent: None,
            stem: "あした、ともだちの家＿行きます。".into(),
            hint_vi: "Mai tôi đến nhà bạn.".into(),
            feedback_vi: String::new(),
            answers: vec!["に".into(), "へ".into()],
            readings: vec![],
        }));
        let v = grade_exercise(&r, &Response::Typed("に".into())).unwrap();
        assert!(v.correct && v.on_target);
        // へ: câu đúng, nhưng chưa chứng minh sếp nhớ に.
        let v = grade_exercise(&r, &Response::Typed("へ".into())).unwrap();
        assert!(v.correct && !v.on_target);
        // Sai thì không có gì để phân biệt.
        let v = grade_exercise(&r, &Response::Typed("で".into())).unwrap();
        assert!(!v.correct && v.on_target);
        // Đáp án sếp tự thêm là sếp đã duyệt: tính đúng mẫu.
        r.extra_answers = vec!["へ".into()];
        assert!(answer_on_target(&r, "へ"));
    }
}
