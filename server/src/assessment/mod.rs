//! `assessment`: đánh giá câu trả lời. Chấm ở máy chủ, theo luật, không gọi AI.
//!
//! - Thẻ lật (`flip`): người học tự chấm bằng 4 nút; module này đổi nút thành mức đánh giá FSRS.
//! - «Chọn nghĩa» (`choice`): đúng khi phương án chọn là một nghĩa tiếng Việt đã lưu của từ.
//! - «Gõ cách đọc bằng kana» (`kana_input`): đổi katakana sang hiragana, bỏ khoảng trắng rồi so
//!   với cách đọc của từ.
//!
//! Câu chấm tự động: đúng → «Được», sai → «Quên». Bài dò và phân tích lỗi để các mốc sau.

use crate::memory::Grade;

/// Dạng bài thẻ lật.
pub const EXERCISE_FLIP: &str = "flip";
/// Dạng bài chọn nghĩa.
pub const EXERCISE_CHOICE: &str = "choice";
/// Dạng bài gõ cách đọc bằng kana.
pub const EXERCISE_KANA_INPUT: &str = "kana_input";

/// Các dạng bài máy chủ nhận ở mốc này.
pub const EXERCISE_TYPES: &[&str] = &[EXERCISE_FLIP, EXERCISE_CHOICE, EXERCISE_KANA_INPUT];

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

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(!is_known_exercise("matching"));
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
}
