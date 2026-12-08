//! `assessment`: đánh giá câu trả lời.
//!
//! Mốc 1 chỉ có thẻ lật: người học tự chấm bằng 4 nút, module này đổi nút bấm thành mức đánh giá
//! FSRS. Chấm theo danh sách đáp án, bài dò và phân tích lỗi để các mốc sau.

use crate::memory::Grade;

/// Dạng bài thẻ lật.
pub const EXERCISE_FLIP: &str = "flip";

/// Các dạng bài máy chủ nhận ở mốc này.
pub const EXERCISE_TYPES: &[&str] = &[EXERCISE_FLIP];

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
    fn only_flip_is_accepted_for_now() {
        assert!(is_known_exercise("flip"));
        assert!(!is_known_exercise("choice"));
    }
}
