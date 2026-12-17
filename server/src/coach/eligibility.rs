//! Cổng dữ liệu theo loại nhận định (Evidence Eligibility): code tính loại nhận định nào đủ dữ liệu
//! và mỗi loại được dựa vào sự kiện nào; AI chỉ được chọn loại đủ điều kiện và chỉ trỏ tới các sự kiện
//! của loại đó. Phần kiểm AI xét loại và căn cứ, không đoán ý từ câu chữ (danh sách từ khoá chỉ còn
//! làm lớp chặn phụ).
//!
//! Chiến lược («hôm nay làm gì trước») cũng thuộc một bộ loại cố định; mỗi loại có điều kiện còn hiệu
//! lực ([`strategy_holds`]) để lời đã lưu tự hết hiệu lực khi kế hoạch thay đổi, thay vì bỏ cả lời AI
//! mỗi khi sếp trả lời thêm một câu.

use serde::{Deserialize, Serialize};

use super::evidence::Gathered;
use super::state::{LearnerState, Lifecycle};
use super::{STRONG_PERCENT, WEAK_PERCENT};
use crate::planner::today::PlanCounts;

/// Từ ngày thứ này mới nói về xu hướng giữa các tuần.
pub const TREND_MIN_DAYS: i64 = 14;
/// Từ ngày thứ này mới nói về năng lực dài hạn.
pub const LONG_TERM_MIN_DAYS: i64 = 30;

/// Loại nhận định (lớp «AI Insights» của thẻ Hôm nay).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InsightType {
    /// Giai đoạn đầu: hôm qua sếp đã bắt đầu, em đang làm quen với cách học.
    EarlyLearning,
    /// Mục sai, xem đáp án hay phải dùng gợi ý gần đây.
    RecentMistakes,
    /// Về kế hoạch hôm nay (đã có lớp số liệu trực tiếp nói con số).
    TodayPlan,
    /// Quay lại sau quãng nghỉ.
    BreakReturn,
    /// Một nhóm hay kỹ năng còn yếu (đủ mẫu).
    SkillWeakness,
    /// Một nhóm hay kỹ năng vững (đủ mẫu).
    SkillStrength,
    /// Độ đều đặn của thói quen học.
    HabitConsistency,
    /// Xu hướng giữa hai tuần.
    WeeklyTrend,
    /// Năng lực dài hạn.
    LongTermAbility,
}

pub const ALL_INSIGHTS: [InsightType; 9] = [
    InsightType::EarlyLearning,
    InsightType::RecentMistakes,
    InsightType::TodayPlan,
    InsightType::BreakReturn,
    InsightType::SkillWeakness,
    InsightType::SkillStrength,
    InsightType::HabitConsistency,
    InsightType::WeeklyTrend,
    InsightType::LongTermAbility,
];

impl InsightType {
    pub fn code(self) -> &'static str {
        match self {
            InsightType::EarlyLearning => "early_learning",
            InsightType::RecentMistakes => "recent_mistakes",
            InsightType::TodayPlan => "today_plan",
            InsightType::BreakReturn => "break_return",
            InsightType::SkillWeakness => "skill_weakness",
            InsightType::SkillStrength => "skill_strength",
            InsightType::HabitConsistency => "habit_consistency",
            InsightType::WeeklyTrend => "weekly_trend",
            InsightType::LongTermAbility => "long_term_ability",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            InsightType::EarlyLearning => "giai đoạn mới bắt đầu",
            InsightType::RecentMistakes => "mục sai hoặc phải dùng gợi ý gần đây",
            InsightType::TodayPlan => "kế hoạch hôm nay",
            InsightType::BreakReturn => "quay lại sau quãng nghỉ",
            InsightType::SkillWeakness => "nhóm hay kỹ năng còn yếu",
            InsightType::SkillStrength => "nhóm hay kỹ năng đã vững",
            InsightType::HabitConsistency => "độ đều đặn của thói quen học",
            InsightType::WeeklyTrend => "xu hướng giữa các tuần",
            InsightType::LongTermAbility => "năng lực dài hạn",
        }
    }
}

/// Loại chiến lược (lớp «AI Strategy»): hôm nay làm gì trước và vì sao.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrategyType {
    /// Lấp lỗ hổng và mục cần củng cố trước bài mới.
    ConsolidateFirst,
    /// Ôn trước (lịch ôn nặng, hoặc không có bài mới), bài mới để sau.
    ReviewFirst,
    /// Ôn đúng hạn rồi học mới.
    ReviewThenNew,
    /// Lịch ôn nhẹ: dành phần lớn thời gian cho bài mới.
    LearnNew,
    /// Vừa quay lại: không học bù, ôn phần quan trọng nhất.
    LightReturn,
    /// Mấy ngày đầu: em quan sát cách sếp trả lời.
    Observe,
    /// Không còn việc bắt buộc: nghỉ hoặc học thêm.
    Rest,
}

pub const ALL_STRATEGIES: [StrategyType; 7] = [
    StrategyType::ConsolidateFirst,
    StrategyType::ReviewFirst,
    StrategyType::ReviewThenNew,
    StrategyType::LearnNew,
    StrategyType::LightReturn,
    StrategyType::Observe,
    StrategyType::Rest,
];

impl StrategyType {
    pub fn code(self) -> &'static str {
        match self {
            StrategyType::ConsolidateFirst => "consolidate_first",
            StrategyType::ReviewFirst => "review_first",
            StrategyType::ReviewThenNew => "review_then_new",
            StrategyType::LearnNew => "learn_new",
            StrategyType::LightReturn => "light_return",
            StrategyType::Observe => "observe",
            StrategyType::Rest => "rest",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            StrategyType::ConsolidateFirst => "củng cố và lấp lỗ hổng trước bài mới",
            StrategyType::ReviewFirst => "ôn trước, bài mới để sau",
            StrategyType::ReviewThenNew => "ôn đúng hạn rồi học mới",
            StrategyType::LearnNew => "dành phần lớn thời gian cho bài mới",
            StrategyType::LightReturn => "quay lại nhẹ nhàng, không học bù",
            StrategyType::Observe => "quan sát cách sếp trả lời trong mấy ngày đầu",
            StrategyType::Rest => "nghỉ hoặc học thêm vì đã xong phần chính",
        }
    }
}

/// Một loại nhận định đủ điều kiện và các sự kiện được dùng làm căn cứ cho nó.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EligibleInsight {
    #[serde(rename = "type")]
    pub kind: InsightType,
    pub keys: Vec<String>,
}

/// Cổng dữ liệu gửi kèm việc AI và dùng để kiểm kết quả.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Eligibility {
    pub learner: LearnerState,
    pub insights: Vec<EligibleInsight>,
    /// Loại nhận định chưa đủ dữ liệu: AI không được đưa ra kết luận thuộc các loại này.
    pub ineligible: Vec<InsightType>,
    pub strategies: Vec<StrategyType>,
    /// Mục cần củng cố mà nhận định `recent_mistakes` nói tới (để biết khi nào nó hết đúng).
    pub weak_item_ids: Vec<i64>,
}

impl Eligibility {
    pub fn insight(&self, kind: InsightType) -> Option<&EligibleInsight> {
        self.insights.iter().find(|i| i.kind == kind)
    }

    pub fn allows_strategy(&self, s: StrategyType) -> bool {
        self.strategies.contains(&s)
    }
}

/// Phần trăm đúng 7 ngày của một sự kiện `acc_*` đủ dữ liệu.
fn acc_facts(g: &Gathered) -> Vec<(String, i64, bool)> {
    let mut out = Vec::new();
    for k in &g.snap.kinds {
        if let (true, Some(p)) = (k.cur.enough(), k.cur.percent()) {
            out.push((format!("acc_{}", k.kind.topic()), p, k.prev.enough()));
        }
    }
    for s in &g.snap.skills {
        if let (true, Some(p)) = (s.cur.enough(), s.cur.percent()) {
            out.push((format!("acc_{}", s.topic), p, s.prev.enough()));
        }
    }
    out
}

fn enough_keys(g: &Gathered, keys: &[&str]) -> Vec<String> {
    keys.iter()
        .filter(|k| g.facts.iter().any(|f| f.key == **k && f.enough))
        .map(|k| k.to_string())
        .collect()
}

/// Các sự kiện về mục sai gần đây (hôm qua, hôm nay, sai lặp lại, cặp dễ nhầm) đang đủ dữ liệu.
const MISTAKE_KEYS: [&str; 6] = [
    "last_day",
    "today_wrong",
    "today_hinted",
    "repeat_wrong",
    "recovered_today",
    "confusable",
];

/// Tính cổng dữ liệu tại lúc này từ số liệu đã nạp, kế hoạch hôm nay và trạng thái người học.
pub fn eligibility(g: &Gathered, plan: &PlanCounts, learner: LearnerState) -> Eligibility {
    let mut insights: Vec<EligibleInsight> = Vec::new();
    let mut push = |kind: InsightType, keys: Vec<String>| {
        if !keys.is_empty() {
            insights.push(EligibleInsight { kind, keys });
        }
    };
    let age = learner.age_days.unwrap_or(0);
    if learner.lifecycle == Lifecycle::Starting && learner.age_days.is_some() {
        push(
            InsightType::EarlyLearning,
            enough_keys(g, &["day_number", "last_day"]),
        );
    }
    // Mục cần củng cố: sai hay phải dùng gợi ý ở buổi gần nhất, hôm nay, hoặc sai lặp lại.
    let mut weak_item_ids: Vec<i64> = g
        .extras
        .last_day
        .iter()
        .chain(g.extras.today.iter())
        .flat_map(|d| d.weak.iter().map(|w| w.item_id))
        .chain(g.snap.repeat_wrong.iter().map(|(id, _)| *id))
        .collect();
    weak_item_ids.sort_unstable();
    weak_item_ids.dedup();
    let has_weak = !weak_item_ids.is_empty();
    if has_weak {
        push(InsightType::RecentMistakes, enough_keys(g, &MISTAKE_KEYS));
    }
    push(
        InsightType::TodayPlan,
        enough_keys(g, &["plan_today", "due_now", "day_number"]),
    );
    if learner.lifecycle == Lifecycle::Returning {
        push(
            InsightType::BreakReturn,
            enough_keys(g, &["break", "day_number"]),
        );
    }
    let acc = acc_facts(g);
    let mut weak_keys: Vec<String> = acc
        .iter()
        .filter(|(_, p, _)| *p <= WEAK_PERCENT)
        .map(|(k, _, _)| k.clone())
        .collect();
    if !weak_keys.is_empty() {
        weak_keys.extend(enough_keys(g, &["repeat_wrong", "confusable", "lapses"]));
    }
    push(InsightType::SkillWeakness, weak_keys);
    push(
        InsightType::SkillStrength,
        acc.iter()
            .filter(|(_, p, _)| *p >= STRONG_PERCENT)
            .map(|(k, _, _)| k.clone())
            .collect(),
    );
    if g.snap.regularity_known() {
        push(
            InsightType::HabitConsistency,
            enough_keys(g, &["study_days", "median_time"]),
        );
    }
    if age >= TREND_MIN_DAYS {
        push(
            InsightType::WeeklyTrend,
            acc.iter()
                .filter(|(_, _, prev)| *prev)
                .map(|(k, _, _)| k.clone())
                .collect(),
        );
    }
    if age >= LONG_TERM_MIN_DAYS {
        let mut keys: Vec<String> = acc.iter().map(|(k, _, _)| k.clone()).collect();
        keys.extend(enough_keys(g, &["milestone"]));
        push(InsightType::LongTermAbility, keys);
    }
    let ineligible = ALL_INSIGHTS
        .iter()
        .copied()
        .filter(|t| !insights.iter().any(|i| i.kind == *t))
        .collect();
    let mut strategies: Vec<StrategyType> = ALL_STRATEGIES
        .iter()
        .copied()
        .filter(|s| strategy_holds(*s, plan, has_weak, &learner))
        .collect();
    // Đã học bài mới, hết thẻ mới mà còn thẻ ôn: không chiến lược nào ở trên hợp. Danh sách rỗng thì AI
    // không có gì hợp lệ để chọn và việc chắc chắn hỏng, nên luôn để lại phần việc còn làm được.
    if strategies.is_empty() {
        strategies.push(if plan.gap_left > 0 {
            StrategyType::ConsolidateFirst
        } else {
            StrategyType::ReviewFirst
        });
    }
    Eligibility {
        learner,
        insights,
        ineligible,
        strategies,
        weak_item_ids,
    }
}

fn work_left(p: &PlanCounts) -> bool {
    p.review_left + p.gap_left + p.new_cards_left > 0
}

/// Chiến lược còn đúng với kế hoạch lúc này không. Dùng cả khi chọn (loại nào được phép) lẫn khi đọc
/// lại lời đã lưu (còn dùng được không). `unresolved_weak`: còn mục cần củng cố chưa trả lời đúng lại.
pub fn strategy_holds(
    s: StrategyType,
    p: &PlanCounts,
    unresolved_weak: bool,
    learner: &LearnerState,
) -> bool {
    // Chiến lược «làm việc khác trước, bài mới để sau» viết lúc đầu ngày hết hợp khi sếp đã học bài
    // mới trong ngày: lời khuyên đó đã bị trạng thái trong ngày vượt qua.
    let new_started = p.new_cards_done > 0;
    match s {
        StrategyType::ConsolidateFirst => {
            !new_started
                && (p.gap_left > 0 || (unresolved_weak && p.review_left + p.new_cards_left > 0))
        }
        StrategyType::ReviewFirst => !new_started && p.review_left > 0,
        StrategyType::ReviewThenNew => p.review_left > 0 && p.new_cards_left > 0,
        StrategyType::LearnNew => p.new_cards_left > 0,
        StrategyType::LightReturn => learner.lifecycle == Lifecycle::Returning && work_left(p),
        StrategyType::Observe => {
            !new_started && learner.lifecycle == Lifecycle::Starting && work_left(p)
        }
        StrategyType::Rest => !work_left(p),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coach::evidence::{facts, Answer, Extras, Kind, Snapshot};
    use crate::coach::state::learner_state;
    use chrono::NaiveDate;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn world(first: &str, today: &str, n: usize, correct: usize) -> Gathered {
        let today = d(today);
        let answers: Vec<Answer> = (0..n)
            .map(|i| Answer {
                item_id: i as i64 + 1,
                kind: [Kind::Word, Kind::Kanji, Kind::Grammar][i % 3],
                skill: "meaning".into(),
                day: today - chrono::Duration::days(1),
                rating: if i < correct { 3 } else { 1 },
                response_ms: 3000,
                is_review: true,
                lapse: false,
            })
            .collect();
        let snap = Snapshot::compute(
            &answers,
            today,
            today,
            Some(today - chrono::Duration::days(1)),
        )
        .with_start(Some(d(first)), today);
        let extras = Extras {
            plan: Some(PlanCounts {
                new_cards_left: 4,
                ..PlanCounts::default()
            }),
            ..Extras::default()
        };
        Gathered {
            facts: facts(&snap, &extras),
            snap,
            extras,
            total_logs: n as i64,
        }
    }

    fn el(g: &Gathered, plan: &PlanCounts) -> Eligibility {
        eligibility(g, plan, learner_state(g, plan))
    }

    #[test]
    fn day_two_allows_early_learning_and_plan_but_not_habit_or_trend() {
        let g = world("2026-12-10", "2026-12-11", 12, 11);
        let plan = g.extras.plan.unwrap();
        let e = el(&g, &plan);
        assert!(e.insight(InsightType::EarlyLearning).is_some());
        assert!(e.insight(InsightType::TodayPlan).is_some());
        for t in [
            InsightType::HabitConsistency,
            InsightType::WeeklyTrend,
            InsightType::LongTermAbility,
            InsightType::SkillWeakness,
        ] {
            assert!(e.ineligible.contains(&t), "{t:?}");
        }
        assert!(e.allows_strategy(StrategyType::Observe));
        assert!(e.allows_strategy(StrategyType::LearnNew));
        assert!(!e.allows_strategy(StrategyType::ReviewFirst));
        assert!(!e.allows_strategy(StrategyType::Rest));
    }

    #[test]
    fn weakness_needs_a_low_accuracy_fact_and_strength_a_high_one() {
        let g = world("2026-11-01", "2026-12-11", 90, 50);
        let e = el(&g, &PlanCounts::default());
        let weak = e.insight(InsightType::SkillWeakness).unwrap();
        assert!(weak.keys.iter().all(|k| k.starts_with("acc_")
            || k == "repeat_wrong"
            || k == "confusable"
            || k == "lapses"));
        assert!(e.insight(InsightType::SkillStrength).is_none());
        assert!(e.insight(InsightType::HabitConsistency).is_some());
        assert!(e.allows_strategy(StrategyType::Rest));

        let g = world("2026-11-01", "2026-12-11", 90, 88);
        let e = el(&g, &PlanCounts::default());
        assert!(e.insight(InsightType::SkillStrength).is_some());
        assert!(e.insight(InsightType::SkillWeakness).is_none());
    }

    #[test]
    fn strategies_follow_the_live_plan() {
        let g = world("2026-11-01", "2026-12-11", 90, 80);
        let plan = PlanCounts {
            review_left: 3,
            gap_left: 1,
            new_cards_left: 4,
            ..PlanCounts::default()
        };
        let s = learner_state(&g, &plan);
        assert!(strategy_holds(
            StrategyType::ConsolidateFirst,
            &plan,
            false,
            &s
        ));
        let done_gaps = PlanCounts {
            gap_left: 0,
            ..plan
        };
        assert!(!strategy_holds(
            StrategyType::ConsolidateFirst,
            &done_gaps,
            false,
            &s
        ));
        // Mục cần củng cố chưa trả lời đúng lại vẫn giữ chiến lược củng cố.
        assert!(strategy_holds(
            StrategyType::ConsolidateFirst,
            &done_gaps,
            true,
            &s
        ));
        assert!(strategy_holds(
            StrategyType::ReviewThenNew,
            &done_gaps,
            false,
            &s
        ));
        let nothing = PlanCounts::default();
        assert!(!strategy_holds(StrategyType::LearnNew, &nothing, false, &s));
        assert!(strategy_holds(StrategyType::Rest, &nothing, false, &s));
        // Đã học bài mới trong ngày: «ôn trước, bài mới để sau» viết đầu ngày hết hợp.
        let after_new = PlanCounts {
            new_cards_done: 12,
            ..plan
        };
        assert!(!strategy_holds(
            StrategyType::ReviewFirst,
            &after_new,
            false,
            &s
        ));
        assert!(!strategy_holds(
            StrategyType::ConsolidateFirst,
            &after_new,
            true,
            &s
        ));
        assert!(strategy_holds(
            StrategyType::ReviewThenNew,
            &after_new,
            false,
            &s
        ));
    }

    /// Mọi tình trạng trong ngày đều còn ít nhất một chiến lược cho AI chọn: danh sách rỗng làm việc
    /// `coach_session` ngày 14/12 hỏng (đã học hết bài mới, còn 2 thẻ ôn).
    #[test]
    fn there_is_always_a_strategy_to_choose() {
        for bits in 0..16 {
            let on = |b: i32| i64::from(bits & b != 0) * 2;
            let plan = PlanCounts {
                review_left: on(1),
                gap_left: on(2),
                new_cards_left: on(4),
                new_cards_done: on(8),
                ..PlanCounts::default()
            };
            let g = world("2026-12-10", "2026-12-14", 12, 12);
            let e = el(&g, &plan);
            assert!(!e.strategies.is_empty(), "{plan:?}");
        }
    }
}
