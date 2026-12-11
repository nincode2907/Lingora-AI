//! Tổng kết tuần: số liệu «trước/sau» và kết luận đánh giá đề xuất cũ đều do code tính; AI chỉ viết
//! lời giải thích quanh các con số đó.
//!
//! Tuần được tổng kết là tuần Thứ Hai–Chủ nhật vừa kết thúc (như lần rà lộ trình hằng tuần); so với
//! tuần liền trước nó.

use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::evidence::{Answer, Kind, Snapshot, Stat};
use super::{VERDICT_DELTA_POINTS, WEEKLY_MIN_ANSWERS, WEEKLY_MIN_STUDY_DAYS};
use crate::planner::strategy::Mix;

/// Thứ Hai của tuần chứa `day`.
pub fn monday(day: NaiveDate) -> NaiveDate {
    day - Duration::days(i64::from(day.weekday().num_days_from_monday()))
}

/// Thứ Hai của tuần cần tổng kết khi hôm nay là `today`: tuần vừa kết thúc.
pub fn target_week(today: NaiveDate) -> NaiveDate {
    monday(today) - Duration::days(7)
}

/// Chủ nhật của tuần bắt đầu ở thứ Hai `week`.
pub fn week_end(week: NaiveDate) -> NaiveDate {
    week + Duration::days(6)
}

/// Tuần đủ dữ liệu để tổng kết: ít nhất [`WEEKLY_MIN_STUDY_DAYS`] ngày học hoặc
/// [`WEEKLY_MIN_ANSWERS`] lượt trả lời.
pub fn gate_passes(snap: &Snapshot) -> bool {
    snap.study_days_cur >= WEEKLY_MIN_STUDY_DAYS || snap.answers_cur >= WEEKLY_MIN_ANSWERS
}

/// Câu nói còn thiếu gì để tổng kết (cho API `needs`).
pub fn needs_text(snap: &Snapshot) -> String {
    // Tuần được tổng kết là tuần trọn vẹn vừa qua. Tuần đó chưa có buổi nào (sếp mới bắt đầu trong tuần
    // này, hoặc đã nghỉ cả tuần) thì không nêu “0 ngày, 0 lượt” cạnh số liệu của tuần này.
    if snap.study_days_cur == 0 && snap.answers_cur == 0 {
        return format!(
            "Tuần trước chưa có buổi học nào nên em chưa có gì để tổng kết. \
             Số liệu sếp thấy ở các phần khác là của tuần này; \
             sau Chủ nhật, khi tuần có ít nhất {WEEKLY_MIN_STUDY_DAYS} ngày học \
             (hoặc {WEEKLY_MIN_ANSWERS} lượt trả lời), em sẽ tổng kết."
        );
    }
    format!(
        "Cần ít nhất {WEEKLY_MIN_STUDY_DAYS} ngày học (hoặc {WEEKLY_MIN_ANSWERS} lượt trả lời) trong \
         một tuần để em tổng kết; tuần vừa rồi sếp học {} ngày, {} lượt.",
        snap.study_days_cur, snap.answers_cur
    )
}

// ---------------------------------------------------------------------------------------------
// Số liệu tuần

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Metric {
    pub key: String,
    pub label: String,
    pub prev: f64,
    pub cur: f64,
    /// `percent` (0–1), `seconds`, `days` hoặc `count`.
    pub unit: String,
    /// `up`: tăng là tốt; `down`: giảm là tốt.
    pub better: String,
}

fn metric(key: &str, label: &str, prev: f64, cur: f64, unit: &str, better: &str) -> Metric {
    Metric {
        key: key.into(),
        label: label.into(),
        prev,
        cur,
        unit: unit.into(),
        better: better.into(),
    }
}

/// Số liệu tuần này (`cur`) so với tuần trước (`prev`) của `snap`. Số liệu tỷ lệ chỉ có khi **cả hai**
/// tuần đủ lượt ([`super::MIN_CATEGORY_ANSWERS`]); số ngày học và số lượt luôn có.
pub fn metrics(snap: &Snapshot) -> Vec<Metric> {
    let mut out = Vec::new();
    if let (Some(c), Some(p)) = (snap.recall_cur.rate(), snap.recall_prev.rate()) {
        if snap.recall_cur.enough() && snap.recall_prev.enough() {
            out.push(metric("recall", "Tỷ lệ nhớ", p, c, "percent", "up"));
        }
    }
    for k in &snap.kinds {
        if let (Some(c), Some(p)) = (k.cur.rate(), k.prev.rate()) {
            if k.cur.enough() && k.prev.enough() {
                out.push(metric(
                    &format!("acc_{}", k.kind.topic()),
                    &format!("{}: tỷ lệ đúng", k.kind.label()),
                    p,
                    c,
                    "percent",
                    "up",
                ));
            }
        }
    }
    if let (Some(c), Some(p)) = (snap.median_ms_cur, snap.median_ms_prev) {
        out.push(metric(
            "median_time",
            "Thời gian trả lời (trung vị)",
            p as f64 / 1000.0,
            c as f64 / 1000.0,
            "seconds",
            "down",
        ));
    }
    out.push(metric(
        "study_days",
        "Số ngày học",
        snap.study_days_prev as f64,
        snap.study_days_cur as f64,
        "days",
        "up",
    ));
    out.push(metric(
        "answers",
        "Số lượt trả lời",
        snap.answers_prev as f64,
        snap.answers_cur as f64,
        "count",
        "up",
    ));
    out
}

pub fn metrics_json(m: &[Metric]) -> Value {
    serde_json::to_value(m).unwrap_or(Value::Null)
}

// ---------------------------------------------------------------------------------------------
// Đánh giá đề xuất cũ

pub const WORKED: &str = "worked";
pub const MIXED: &str = "mixed";
pub const NO_EFFECT: &str = "no_effect";
pub const TOO_EARLY: &str = "too_early";

/// Kết quả so «trước» và «sau» khi áp dụng một đề xuất. Mọi con số do code tính.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Evaluation {
    pub verdict: String,
    /// Các loại mục mà đề xuất nhắm tới (đề xuất tỉ lệ: loại được tăng phần; phương pháp: mọi loại).
    pub focus: Vec<String>,
    pub target_before: Option<i64>,
    pub target_after: Option<i64>,
    pub target_before_n: i64,
    pub target_after_n: i64,
    pub overall_before: Option<i64>,
    pub overall_after: Option<i64>,
    pub study_days_after: i64,
}

impl Evaluation {
    /// Câu mô tả con số cho AI và cho căn cứ hiển thị.
    pub fn numbers_text(&self) -> String {
        let pct = |v: Option<i64>| v.map_or("chưa có".to_string(), |v| format!("{v}%"));
        format!(
            "Nhóm nhắm tới: trước {} ({} lượt), sau {} ({} lượt); toàn bộ: trước {}, sau {}; \
             {} ngày học trong thời gian áp dụng",
            pct(self.target_before),
            self.target_before_n,
            pct(self.target_after),
            self.target_after_n,
            pct(self.overall_before),
            pct(self.overall_after),
            self.study_days_after
        )
    }
}

fn stat_of(answers: &[Answer], kinds: &[Kind]) -> Stat {
    let mut s = Stat::default();
    for a in answers.iter().filter(|a| kinds.contains(&a.kind)) {
        s.n += 1;
        s.correct += i64::from(a.correct());
    }
    s
}

/// Các loại mục mà một đề xuất tỉ lệ nhắm tới: loại được tăng phần. Phương pháp (hoặc tỉ lệ không
/// tăng loại nào): mọi loại.
pub fn focus_kinds(current: Option<Mix>, proposed: Option<Mix>) -> Vec<Kind> {
    let mut out = Vec::new();
    if let (Some(c), Some(p)) = (current, proposed) {
        if p.words > c.words {
            out.push(Kind::Word);
        }
        if p.kanji > c.kanji {
            out.push(Kind::Kanji);
        }
        if p.grammar > c.grammar {
            out.push(Kind::Grammar);
        }
    }
    if out.is_empty() {
        out = Kind::ALL.to_vec();
    }
    out
}

/// Kết luận đánh giá, tính từ lượt trả lời **trước** và **sau** khi áp dụng.
///
/// - `too_early`: nhóm nhắm tới chưa đủ [`super::MIN_CATEGORY_ANSWERS`] lượt ở một bên, hoặc thời gian áp
///   dụng chỉ có dưới [`WEEKLY_MIN_STUDY_DAYS`] ngày học.
/// - `worked`: nhóm nhắm tới tăng từ [`VERDICT_DELTA_POINTS`] điểm và toàn bộ không giảm quá mức đó.
/// - `mixed`: nhóm nhắm tới tăng nhưng toàn bộ giảm, hoặc nhóm nhắm tới không tăng nhưng toàn bộ tăng.
/// - `no_effect`: còn lại.
pub fn evaluate(before: &[Answer], after: &[Answer], focus: &[Kind]) -> Evaluation {
    let all = Kind::ALL;
    let (tb, ta) = (stat_of(before, focus), stat_of(after, focus));
    let (ob, oa) = (stat_of(before, &all), stat_of(after, &all));
    let days: std::collections::BTreeSet<NaiveDate> = after.iter().map(|a| a.day).collect();
    let study_days_after = days.len() as i64;
    let verdict = if !tb.enough() || !ta.enough() || study_days_after < WEEKLY_MIN_STUDY_DAYS {
        TOO_EARLY
    } else {
        let d_target = ta.percent().unwrap_or(0) - tb.percent().unwrap_or(0);
        let d_all = oa.percent().unwrap_or(0) - ob.percent().unwrap_or(0);
        if d_target >= VERDICT_DELTA_POINTS {
            if d_all >= -VERDICT_DELTA_POINTS {
                WORKED
            } else {
                MIXED
            }
        } else if d_all >= VERDICT_DELTA_POINTS {
            MIXED
        } else {
            NO_EFFECT
        }
    };
    Evaluation {
        verdict: verdict.to_string(),
        focus: focus.iter().map(|k| k.topic().to_string()).collect(),
        target_before: tb.percent(),
        target_after: ta.percent(),
        target_before_n: tb.n,
        target_after_n: ta.n,
        overall_before: ob.percent(),
        overall_after: oa.percent(),
        study_days_after,
    }
}

/// Phần «đánh giá đề xuất trước» của báo cáo (dạng API), chữ giải thích do AI viết.
pub fn review_json(title: &str, verdict: &str, text: &str) -> Value {
    json!({ "proposal_title": title, "verdict": verdict, "text": text })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coach::evidence::Snapshot;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn a(kind: Kind, day: &str, ok: bool) -> Answer {
        Answer {
            item_id: 1,
            kind,
            skill: "usage".into(),
            day: d(day),
            rating: if ok { 3 } else { 1 },
            response_ms: 4000,
            is_review: true,
            lapse: !ok,
        }
    }

    /// `n` lượt rải đều qua `days` ngày bắt đầu từ `start`, `right` lượt đúng.
    fn spread(kind: Kind, start: &str, days: i64, n: i64, right: i64) -> Vec<Answer> {
        (0..n)
            .map(|i| {
                let day = d(start) + Duration::days(i % days);
                a(kind, &day.format("%Y-%m-%d").to_string(), i < right)
            })
            .collect()
    }

    #[test]
    fn week_helpers() {
        // 10/12/2026 là thứ Năm.
        assert_eq!(monday(d("2026-12-10")), d("2026-12-07"));
        assert_eq!(target_week(d("2026-12-10")), d("2026-11-30"));
        assert_eq!(target_week(d("2026-12-07")), d("2026-11-30"));
        assert_eq!(week_end(d("2026-11-30")), d("2026-12-06"));
    }

    #[test]
    fn weekly_gate_needs_three_days_or_sixty_answers() {
        let end = d("2026-12-06");
        let snap = |answers: Vec<Answer>| Snapshot::compute(&answers, end, end, None);
        // 2 ngày, 30 lượt: chưa đủ.
        let s = snap(spread(Kind::Word, "2026-11-30", 2, 30, 20));
        assert!(!gate_passes(&s));
        assert!(needs_text(&s).contains("3 ngày học"), "{}", needs_text(&s));
        assert!(needs_text(&s).contains("2 ngày, 30 lượt"));
        // Tuần được tổng kết chưa có buổi nào (mới bắt đầu tuần này): không nêu “0 ngày, 0 lượt”.
        let empty = needs_text(&snap(Vec::new()));
        assert!(empty.contains("Tuần trước chưa có buổi học nào"), "{empty}");
        assert!(!empty.contains("0 ngày"));
        // 3 ngày: đủ.
        assert!(gate_passes(&snap(spread(
            Kind::Word,
            "2026-11-30",
            3,
            6,
            3
        ))));
        // 2 ngày nhưng 60 lượt: đủ.
        assert!(gate_passes(&snap(spread(
            Kind::Word,
            "2026-11-30",
            2,
            60,
            30
        ))));
        assert!(!gate_passes(&snap(spread(
            Kind::Word,
            "2026-11-30",
            2,
            59,
            30
        ))));
    }

    #[test]
    fn metrics_compare_weeks_and_skip_thin_data() {
        let end = d("2026-12-06");
        let mut ans = spread(Kind::Grammar, "2026-11-23", 5, 30, 15); // tuần trước 50%
        ans.extend(spread(Kind::Grammar, "2026-11-30", 5, 30, 24)); // tuần này 80%
        ans.extend(spread(Kind::Word, "2026-11-30", 3, 10, 9)); // từ vựng chỉ 10 lượt
        let s = Snapshot::compute(&ans, end, end, Some(end));
        let m = metrics(&s);
        let by = |k: &str| m.iter().find(|x| x.key == k);
        let g = by("acc_grammar").unwrap();
        assert_eq!((g.prev, g.cur), (0.5, 0.8));
        assert_eq!(g.unit, "percent");
        assert_eq!(g.better, "up");
        assert!(by("acc_word").is_none(), "từ vựng chưa đủ lượt hai tuần");
        let days = by("study_days").unwrap();
        assert_eq!((days.prev, days.cur), (5.0, 5.0));
        assert_eq!(by("answers").unwrap().cur, 40.0);
        let r = by("recall").unwrap();
        assert!(r.cur > r.prev);
    }

    #[test]
    fn verdict_is_worked_when_target_improves_and_overall_holds() {
        // Trước: ngữ pháp 40%, từ vựng 80%. Sau: ngữ pháp 60%, từ vựng 80%.
        let mut before = spread(Kind::Grammar, "2026-11-23", 7, 25, 10);
        before.extend(spread(Kind::Word, "2026-11-23", 7, 25, 20));
        let mut after = spread(Kind::Grammar, "2026-12-01", 7, 25, 15);
        after.extend(spread(Kind::Word, "2026-12-01", 7, 25, 20));
        let e = evaluate(&before, &after, &[Kind::Grammar]);
        assert_eq!(e.verdict, WORKED);
        assert_eq!((e.target_before, e.target_after), (Some(40), Some(60)));
        assert_eq!((e.overall_before, e.overall_after), (Some(60), Some(70)));
        assert!(e.numbers_text().contains("trước 40%"));
    }

    #[test]
    fn verdict_mixed_no_effect_and_too_early() {
        let spreadn = |k, s: &str, n, r| spread(k, s, 7, n, r);
        // Mục tiêu tăng (40 → 60) nhưng từ vựng tụt làm toàn bộ giảm (60% → 50%): mixed.
        let mut before = spreadn(Kind::Grammar, "2026-11-23", 25, 10);
        before.extend(spreadn(Kind::Word, "2026-11-23", 25, 20));
        let mut after = spreadn(Kind::Grammar, "2026-12-01", 25, 15);
        after.extend(spreadn(Kind::Word, "2026-12-01", 25, 10));
        assert_eq!(evaluate(&before, &after, &[Kind::Grammar]).verdict, MIXED);
        // Không đổi: no_effect.
        let same_b = spreadn(Kind::Grammar, "2026-11-23", 25, 15);
        let same_a = spreadn(Kind::Grammar, "2026-12-01", 25, 15);
        assert_eq!(
            evaluate(&same_b, &same_a, &[Kind::Grammar]).verdict,
            NO_EFFECT
        );
        // Tệ đi: no_effect (không làm tốt hơn).
        let worse_a = spreadn(Kind::Grammar, "2026-12-01", 25, 8);
        assert_eq!(
            evaluate(&same_b, &worse_a, &[Kind::Grammar]).verdict,
            NO_EFFECT
        );
        // Quá ít lượt sau khi áp dụng: too_early.
        let few_a = spreadn(Kind::Grammar, "2026-12-01", 10, 9);
        assert_eq!(
            evaluate(&same_b, &few_a, &[Kind::Grammar]).verdict,
            TOO_EARLY
        );
        // Đủ lượt nhưng chỉ 2 ngày học: too_early.
        let two_days = spread(Kind::Grammar, "2026-12-01", 2, 25, 20);
        assert_eq!(
            evaluate(&same_b, &two_days, &[Kind::Grammar]).verdict,
            TOO_EARLY
        );
        // Chênh nhỏ hơn 3 điểm không tính là tốt lên.
        let tiny_b = spreadn(Kind::Grammar, "2026-11-23", 100, 50);
        let tiny_a = spreadn(Kind::Grammar, "2026-12-01", 100, 52);
        assert_eq!(
            evaluate(&tiny_b, &tiny_a, &[Kind::Grammar]).verdict,
            NO_EFFECT
        );
    }

    #[test]
    fn focus_is_the_kinds_whose_share_grows() {
        let cur = Mix {
            words: 60,
            kanji: 20,
            grammar: 20,
        };
        let up = Mix {
            words: 40,
            kanji: 20,
            grammar: 40,
        };
        assert_eq!(focus_kinds(Some(cur), Some(up)), vec![Kind::Grammar]);
        assert_eq!(focus_kinds(None, None).len(), 3);
        assert_eq!(focus_kinds(Some(cur), Some(cur)).len(), 3);
    }
}
