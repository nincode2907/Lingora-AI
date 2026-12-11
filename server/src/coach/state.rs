//! Trạng thái người học theo hai chiều độc lập, do code tính (không AI):
//!
//! - Vòng đời ([`Lifecycle`]): sếp đang ở giai đoạn nào kể từ khi bắt đầu dùng app: mới bắt đầu, đang
//!   hình thành thói quen, đang duy trì, quay lại sau nghỉ. Chỉ phụ thuộc ngày bắt đầu và quãng nghỉ.
//! - Tình trạng học tập ([`Condition`]): hôm nay việc học đang thế nào: đúng nhịp, có thể tăng tốc,
//!   đang quá tải, gặp lỗ hổng kiến thức, chưa đủ dữ liệu. Phụ thuộc kế hoạch hôm nay và số liệu 7 ngày.
//!
//! Hai chiều tách nhau để không phải dựng hàng chục trạng thái ghép: người dùng lâu vẫn có thể quá tải,
//! người mới vẫn có thể có lỗ hổng, người vừa quay lại có thể không có thẻ nào đến hạn.

use serde::{Deserialize, Serialize};

use super::brief::{HEAVY_REVIEW, LIGHT_REVIEW};
use super::evidence::{Gathered, Stat};
use super::{MIN_CATEGORY_ANSWERS, REGULARITY_MIN_DAYS, STRONG_PERCENT};
use crate::planner::today::PlanCounts;

/// Từ ngày thứ này (ngày bắt đầu là ngày 1) là «đang duy trì».
pub const MAINTAINING_MIN_DAYS: i64 = 28;
/// «Có thể tăng tốc» cần ít nhất chừng này lượt trong 7 ngày (ba nhóm đủ dữ liệu).
pub const SPEED_UP_MIN_ANSWERS: i64 = 3 * MIN_CATEGORY_ANSWERS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lifecycle {
    /// Dưới [`REGULARITY_MIN_DAYS`] ngày từ khi bắt đầu (hoặc chưa học lần nào).
    Starting,
    /// Từ ngày thứ 7 tới trước ngày thứ [`MAINTAINING_MIN_DAYS`].
    Forming,
    /// Từ ngày thứ [`MAINTAINING_MIN_DAYS`].
    Maintaining,
    /// Đang nghỉ từ `BREAK_DAYS` ngày liền trở lên (đã từng học).
    Returning,
}

impl Lifecycle {
    pub fn label(self) -> &'static str {
        match self {
            Lifecycle::Starting => "Mới bắt đầu",
            Lifecycle::Forming => "Đang hình thành thói quen",
            Lifecycle::Maintaining => "Đang duy trì",
            Lifecycle::Returning => "Quay lại sau nghỉ",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    /// Thẻ ôn đến hạn từ `HEAVY_REVIEW` trở lên.
    Overloaded,
    /// Còn thẻ lấp lỗ hổng (mục sai ở bài dò hoặc câu dò).
    Gaps,
    /// 14 ngày gần nhất chưa đủ lượt để nói về nhịp học.
    InsufficientData,
    /// Lịch ôn nhẹ, không lỗ hổng, đúng nhiều trên mẫu đủ lớn, đã qua giai đoạn mới bắt đầu.
    CanSpeedUp,
    OnTrack,
}

impl Condition {
    pub fn label(self) -> &'static str {
        match self {
            Condition::Overloaded => "Đang quá tải",
            Condition::Gaps => "Gặp lỗ hổng kiến thức",
            Condition::InsufficientData => "Chưa đủ dữ liệu",
            Condition::CanSpeedUp => "Có thể tăng tốc",
            Condition::OnTrack => "Đúng nhịp",
        }
    }
}

/// Trạng thái người học tại một lúc (gửi AI, trả về giao diện).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnerState {
    pub lifecycle: Lifecycle,
    pub condition: Condition,
    /// Số ngày từ khi bắt đầu dùng app (ngày bắt đầu là ngày 1); `None` khi chưa học lần nào.
    pub age_days: Option<i64>,
    /// Số ngày có học trong cửa sổ «số ngày học» (tối đa 7 ngày, không tính trước ngày bắt đầu).
    pub observed_study_days: i64,
    /// Độ dài cửa sổ đó.
    pub study_window: i64,
}

impl LearnerState {
    /// Dạng cho giao diện: mã và nhãn tiếng Việt của hai chiều.
    pub fn view(&self) -> serde_json::Value {
        serde_json::json!({
            "lifecycle": self.lifecycle,
            "lifecycle_label": self.lifecycle.label(),
            "condition": self.condition,
            "condition_label": self.condition.label(),
            "age_days": self.age_days,
            "observed_study_days": self.observed_study_days,
            "study_window": self.study_window,
        })
    }
}

/// Vòng đời theo số ngày từ khi bắt đầu và quãng nghỉ.
pub fn lifecycle(age_days: Option<i64>, break_days: Option<i64>) -> Lifecycle {
    if break_days.is_some() {
        return Lifecycle::Returning;
    }
    match age_days {
        Some(n) if n >= MAINTAINING_MIN_DAYS => Lifecycle::Maintaining,
        Some(n) if n >= REGULARITY_MIN_DAYS => Lifecycle::Forming,
        _ => Lifecycle::Starting,
    }
}

/// Tỉ lệ đúng chung của 7 ngày gần nhất (cộng ba loại mục).
fn overall_week(g: &Gathered) -> Stat {
    g.snap.kinds.iter().fold(Stat::default(), |acc, k| Stat {
        n: acc.n + k.cur.n,
        correct: acc.correct + k.cur.correct,
    })
}

/// Tình trạng học tập hôm nay. Thứ tự ưu tiên: quá tải, lỗ hổng (đều là số đếm chắc chắn), rồi mới
/// tới «chưa đủ dữ liệu» và các nhận định cần mẫu lớn.
pub fn condition(g: &Gathered, plan: &PlanCounts, life: Lifecycle) -> Condition {
    if plan.review_left >= HEAVY_REVIEW {
        return Condition::Overloaded;
    }
    if plan.gap_left > 0 {
        return Condition::Gaps;
    }
    if !g.snap.enough_overall() {
        return Condition::InsufficientData;
    }
    let week = overall_week(g);
    let accurate =
        week.n >= SPEED_UP_MIN_ANSWERS && week.percent().is_some_and(|p| p >= STRONG_PERCENT);
    let settled = matches!(life, Lifecycle::Forming | Lifecycle::Maintaining);
    if accurate && settled && plan.review_left <= LIGHT_REVIEW {
        return Condition::CanSpeedUp;
    }
    Condition::OnTrack
}

/// Trạng thái người học từ số liệu đã nạp và kế hoạch hôm nay.
pub fn learner_state(g: &Gathered, plan: &PlanCounts) -> LearnerState {
    let life = lifecycle(g.snap.day_number, g.snap.on_break());
    LearnerState {
        lifecycle: life,
        condition: condition(g, plan, life),
        age_days: g.snap.day_number,
        observed_study_days: g.snap.study_days_cur,
        study_window: g.snap.study_window(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coach::evidence::{facts, Answer, Extras, Kind, Snapshot};
    use chrono::NaiveDate;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn gathered(answers: &[Answer], today: NaiveDate, first: &str) -> Gathered {
        let last = answers.iter().map(|a| a.day).max();
        let snap = Snapshot::compute(answers, today, today, last).with_start(Some(d(first)), today);
        let extras = Extras::default();
        Gathered {
            facts: facts(&snap, &extras),
            snap,
            extras,
            total_logs: answers.len() as i64,
        }
    }

    fn answers(day: &str, n: usize, correct: usize) -> Vec<Answer> {
        (0..n)
            .map(|i| Answer {
                item_id: i as i64 + 1,
                kind: [Kind::Word, Kind::Kanji, Kind::Grammar][i % 3],
                skill: "meaning".into(),
                day: d(day),
                rating: if i < correct { 3 } else { 1 },
                response_ms: 3000,
                is_review: true,
                lapse: false,
            })
            .collect()
    }

    #[test]
    fn lifecycle_follows_age_and_break_independently_of_condition() {
        assert_eq!(lifecycle(None, None), Lifecycle::Starting);
        assert_eq!(lifecycle(Some(2), None), Lifecycle::Starting);
        assert_eq!(lifecycle(Some(7), None), Lifecycle::Forming);
        assert_eq!(lifecycle(Some(28), None), Lifecycle::Maintaining);
        // Quãng nghỉ thắng tuổi: người dùng lâu vừa quay lại.
        assert_eq!(lifecycle(Some(90), Some(4)), Lifecycle::Returning);
    }

    #[test]
    fn condition_is_a_separate_axis() {
        let today = d("2026-12-11");
        let a = answers("2026-12-10", 90, 85);
        // Người dùng lâu vẫn có thể quá tải.
        let old = gathered(&a, today, "2026-10-01");
        let heavy = PlanCounts {
            review_left: HEAVY_REVIEW,
            ..PlanCounts::default()
        };
        let s = learner_state(&old, &heavy);
        assert_eq!(
            (s.lifecycle, s.condition),
            (Lifecycle::Maintaining, Condition::Overloaded)
        );
        // Người mới có lỗ hổng từ bài dò: lỗ hổng là số đếm chắc chắn, không cần đủ dữ liệu.
        let few = answers("2026-12-10", 5, 5);
        let new = gathered(&few, today, "2026-12-10");
        let gaps = PlanCounts {
            gap_left: 3,
            ..PlanCounts::default()
        };
        let s = learner_state(&new, &gaps);
        assert_eq!(
            (s.lifecycle, s.condition),
            (Lifecycle::Starting, Condition::Gaps)
        );
        assert_eq!(
            learner_state(&new, &PlanCounts::default()).condition,
            Condition::InsufficientData
        );
        // Đúng nhiều, lịch nhẹ, đã qua tuần đầu: có thể tăng tốc; cùng số liệu ở ngày thứ hai thì chưa.
        let s = learner_state(&old, &PlanCounts::default());
        assert_eq!(s.condition, Condition::CanSpeedUp);
        let young = gathered(&a, today, "2026-12-10");
        assert_eq!(
            learner_state(&young, &PlanCounts::default()).condition,
            Condition::OnTrack
        );
        // Sai nhiều: đúng nhịp, không «tăng tốc».
        let shaky = gathered(&answers("2026-12-10", 90, 60), today, "2026-10-01");
        assert_eq!(
            learner_state(&shaky, &PlanCounts::default()).condition,
            Condition::OnTrack
        );
    }
}
