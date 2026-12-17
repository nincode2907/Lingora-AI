//! Lời Coach so ba phương án nhịp học ở màn Lộ trình (đợt 3).
//!
//! Code tính hết: ba phương án (`planner::roadmap::forecast::pace_options`), tải ôn 30 ngày, tín hiệu
//! theo ngưỡng ở một chỗ ([`signal`]): có thể tăng, giữ, hoặc giảm tải theo đúng nguyên nhân (thẻ tồn
//! thì giữ phút và để thẻ ôn đi trước; tỉ lệ nhớ giảm thì bớt mục mới và xem lại cách học). Giảm tải
//! không có nghĩa là giảm số phút. AI (`coach_pace`) chỉ phân tích và so sánh;
//! mọi con số trong lời AI là mã `{key}` do code điền (Grounded Numbers), nên số luôn khớp bộ mô
//! phỏng. Mỗi mục tiêu tối đa một việc mỗi tuần; chưa đủ dữ liệu hoặc ngắt codex-server thì dùng lời
//! do code soạn từ cùng số liệu.

use anyhow::Result;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use rusqlite::Connection;
use serde::Serialize;
use serde_json::json;

use crate::ai;
use crate::ai::coach_schema::{
    fill_facts, PaceFact, PaceInput, PaceOptionIn, PaceResult, PaceTradeoff,
};
use crate::ai::schema::KIND_COACH_PACE;
use crate::planner::roadmap;
use crate::planner::roadmap::forecast::{self, Basis, Forecast, PaceOption};

/// Ngưỡng tín hiệu nhịp học.
/// Tăng: tỉ lệ nhớ từ mức này…
pub const RAISE_MIN_RECALL: f64 = 0.90;
/// …và phút ôn trung bình (kịch bản thông thường) không quá phần này của ngân sách…
pub const RAISE_MAX_LOAD: f64 = 0.70;
/// …và học ít nhất chừng này ngày mỗi tuần.
pub const RAISE_MIN_DAYS_PER_WEEK: f64 = 5.0;
/// Giảm tải vì tỉ lệ nhớ: dưới mức này.
pub const LOWER_BELOW_RECALL: f64 = 0.80;
/// Giảm tải vì thẻ tồn: kịch bản thông thường cần quá ngân sách từ chừng này ngày trong 30 ngày tới…
pub const LOWER_OVER_DAYS: i64 = 5;
/// …hoặc còn thẻ tồn cuối 30 ngày từ chừng này thẻ.
pub const LOWER_END_BACKLOG: i64 = 20;

pub const SIGNAL_INCREASE: &str = "increase";
pub const SIGNAL_KEEP: &str = "keep";
/// Quá tải vì thẻ tồn: giữ số phút, thẻ ôn đi trước, mục mới tự giảm.
pub const SIGNAL_EASE_BACKLOG: &str = "ease_backlog";
/// Tỉ lệ nhớ giảm: giữ số phút, bớt mục mới, xem lại cách học.
pub const SIGNAL_EASE_RECALL: &str = "ease_recall";

/// Tín hiệu do code tính.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Signal {
    /// [`SIGNAL_INCREASE`], [`SIGNAL_KEEP`], [`SIGNAL_EASE_BACKLOG`] hoặc [`SIGNAL_EASE_RECALL`].
    pub key: &'static str,
    pub reason: String,
}

fn pct(x: f64) -> i64 {
    (x * 100.0).round() as i64
}

/// Tăng khi nhớ tốt, ôn còn dư thời gian và học đều; giảm khi nhớ kém hoặc lịch ôn sẽ vượt ngân sách;
/// còn lại giữ. Chưa đủ lượt ôn để tính tỉ lệ nhớ thật thì chỉ xét tải ôn.
pub fn signal(fc: &Forecast) -> Signal {
    let normal = fc.scenarios.iter().find(|s| s.scenario.key == "normal");
    let over = normal.map_or(0, |s| s.over_budget_days);
    let backlog = normal.map_or(0, |s| s.end_backlog);
    let avg = normal.map_or(0.0, |s| s.avg_minutes);
    let budget = fc.minutes_per_day as f64;
    let r = &fc.recall;
    if r.observed && r.rate < LOWER_BELOW_RECALL {
        return Signal {
            key: SIGNAL_EASE_RECALL,
            reason: format!(
                "tỉ lệ nhớ 30 ngày là {}%, dưới {}%",
                pct(r.rate),
                pct(LOWER_BELOW_RECALL)
            ),
        };
    }
    if over >= LOWER_OVER_DAYS || backlog >= LOWER_END_BACKLOG {
        return Signal {
            key: SIGNAL_EASE_BACKLOG,
            reason: if backlog > 0 {
                format!(
                    "lịch ôn mô phỏng cần quá ngân sách {over} ngày trong 30 ngày tới, cuối kỳ còn khoảng {backlog} thẻ tồn"
                )
            } else {
                format!("lịch ôn mô phỏng cần quá ngân sách {over} ngày trong 30 ngày tới")
            },
        };
    }
    if r.observed
        && r.rate >= RAISE_MIN_RECALL
        && avg <= budget * RAISE_MAX_LOAD
        && fc.days_per_week >= RAISE_MIN_DAYS_PER_WEEK
    {
        return Signal {
            key: SIGNAL_INCREASE,
            reason: format!(
                "tỉ lệ nhớ {}%, phút ôn trung bình khoảng {} trên {} phút, học {} ngày mỗi tuần",
                pct(r.rate),
                avg.round() as i64,
                fc.minutes_per_day,
                forecast::days_text(fc.days_per_week)
            ),
        };
    }
    Signal {
        key: SIGNAL_KEEP,
        reason: if r.observed {
            format!(
                "tỉ lệ nhớ {}%, phút ôn trung bình khoảng {} trên {} phút",
                pct(r.rate),
                avg.round() as i64,
                fc.minutes_per_day
            )
        } else {
            "chưa đủ lượt ôn để biết tỉ lệ nhớ của sếp".to_string()
        },
    }
}

/// Số có dấu chấm ngăn nghìn kiểu Việt (1.223).
pub fn thousands(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    if n < 0 {
        format!("-{out}")
    } else {
        out
    }
}

fn kinds(w: i64, g: i64, k: i64) -> String {
    format!(
        "{} từ, {} mẫu ngữ pháp, {} chữ Hán",
        thousands(w),
        thousands(g),
        thousands(k)
    )
}

fn minutes(m: f64) -> String {
    format!("{} phút", m.round() as i64)
}

/// Các con số (có mã) của lời so sánh: lấy từ dự báo và ba phương án.
pub fn facts(b: &Basis, fc: &Forecast, opts: &[PaceOption]) -> Vec<PaceFact> {
    let f = |key: String, label: &str, value: String| PaceFact {
        key,
        label: label.to_string(),
        value,
    };
    let mut out = vec![
        f(
            "recall".into(),
            "Tỉ lệ nhớ 30 ngày gần nhất",
            if b.recall.observed {
                format!("{}%", pct(b.recall.rate))
            } else {
                "chưa đủ dữ liệu".into()
            },
        ),
        f(
            "days_per_week".into(),
            "Số ngày học mỗi tuần (thật)",
            format!("{} ngày", forecast::days_text(fc.days_per_week)),
        ),
        f(
            "remaining".into(),
            "Mục còn chưa học trong phạm vi",
            kinds(b.remaining[0], b.remaining[1], b.remaining[2]),
        ),
    ];
    if let Some(n) = fc.scenarios.iter().find(|s| s.scenario.key == "normal") {
        out.push(f(
            "load_avg".into(),
            "Phút cần trung bình mỗi ngày học, 30 ngày tới (thông thường)",
            minutes(n.avg_minutes),
        ));
        out.push(f(
            "load_peak".into(),
            "Phút cần ngày nhiều nhất, 30 ngày tới (thông thường)",
            minutes(n.peak_minutes),
        ));
    }
    if let Some(n) = fc.scenarios.iter().find(|s| s.scenario.key == "normal") {
        out.push(f(
            "backlog_end".into(),
            "Thẻ tồn cuối 30 ngày tới (thông thường)",
            format!("{} thẻ", thousands(n.end_backlog)),
        ));
    }
    if let Some(h) = fc.scenarios.iter().find(|s| s.scenario.key == "hard") {
        out.push(f(
            "load_hard_avg".into(),
            "Phút cần trung bình mỗi ngày học, 30 ngày tới (nhiều lỗi)",
            minutes(h.avg_minutes),
        ));
    }
    for o in opts {
        let k = &o.key;
        out.push(f(
            format!("{k}_minutes"),
            "Phút mỗi ngày",
            format!("{} phút", o.minutes),
        ));
        out.push(f(
            format!("{k}_per_day"),
            "Mục mới mỗi ngày học",
            roadmap::rates_text([o.words_per_day, o.grammar_per_day, o.kanji_per_day]),
        ));
        out.push(f(
            format!("{k}_year"),
            "Tiếp cận sau một năm",
            kinds(o.words_year, o.grammar_year, o.kanji_year),
        ));
        out.push(f(
            format!("{k}_words_year"),
            "Từ tiếp cận sau một năm",
            format!("{} từ", thousands(o.words_year)),
        ));
        out.push(f(
            format!("{k}_grammar_year"),
            "Mẫu ngữ pháp tiếp cận sau một năm",
            format!("{} mẫu ngữ pháp", thousands(o.grammar_year)),
        ));
        out.push(f(
            format!("{k}_kanji_year"),
            "Chữ Hán tiếp cận sau một năm",
            format!("{} chữ Hán", thousands(o.kanji_year)),
        ));
        out.push(f(
            format!("{k}_month3"),
            "Phút cần trung bình mỗi ngày học ở tháng thứ ba",
            minutes(o.minutes_month3),
        ));
        out.push(f(
            format!("{k}_month12"),
            "Phút cần trung bình mỗi ngày học ở tháng thứ mười hai",
            minutes(o.minutes_month12),
        ));
        out.push(f(
            format!("{k}_split"),
            "Cơ cấu thời gian tháng đầu mỗi ngày học",
            format!(
                "{} ôn thẻ, {} học mới, {} đọc",
                minutes(o.review_minutes_month1),
                minutes(o.new_minutes_month1),
                minutes(o.reading_minutes)
            ),
        ));
        out.push(f(
            format!("{k}_backlog"),
            "Thẻ tồn nhiều nhất trong một năm",
            format!("{} thẻ", thousands(o.max_backlog)),
        ));
        out.push(f(
            format!("{k}_over"),
            "Số ngày vượt ngân sách trong một năm",
            format!("{} ngày", o.over_budget_days),
        ));
        out.push(f(
            format!("{k}_done"),
            "Học hết phạm vi",
            match o.done_day {
                Some(d) => format!("sau khoảng {} ngày", thousands(d + 1)),
                None => "chưa hết trong một năm".into(),
            },
        ));
    }
    out
}

/// Đầu vào của việc `coach_pace`.
pub fn input(b: &Basis, fc: &Forecast, opts: &[PaceOption], today: NaiveDate) -> PaceInput {
    let sig = signal(fc);
    PaceInput {
        goal_id: b.goal.id,
        goal: b.goal.label(),
        signal: sig.key.to_string(),
        signal_reason: sig.reason,
        facts: facts(b, fc, opts),
        options: opts
            .iter()
            .map(|o| PaceOptionIn {
                key: o.key.clone(),
                label: o.label.clone(),
                minutes: o.minutes,
                current: o.current,
                feasible: o.over_budget_days <= 7,
            })
            .collect(),
        as_of: today.to_string(),
        exam_fit: exam_fit(b.goal.exam_date, opts, today),
    }
}

/// Nhịp hiện tại dự kiến học xong trước ngày thi không (`None` khi không có ngày thi hoặc không có
/// phương án hiện tại). Chưa xong trong một năm là không kịp.
pub fn exam_fit(exam: Option<NaiveDate>, opts: &[PaceOption], today: NaiveDate) -> Option<bool> {
    let exam = exam?;
    let cur = opts.iter().find(|o| o.current)?;
    Some(
        cur.done_day
            .is_some_and(|d| today + Duration::days(d) <= exam),
    )
}

/// Mã việc: một việc mỗi mục tiêu mỗi tuần (tuần bắt đầu Thứ Hai).
pub fn job_key(goal_id: i64, today: NaiveDate) -> String {
    let monday = today - Duration::days(today.weekday().num_days_from_monday() as i64);
    format!("pace:{goal_id}:{monday}")
}

/// Xếp việc so phương án khi đủ dữ liệu (tỉ lệ nhớ tính được từ lượt ôn thật) và tuần này chưa có
/// việc cho mục tiêu hiện hành. Trả `true` khi vừa xếp.
pub fn maybe_enqueue(
    conn: &Connection,
    b: &Basis,
    input: &PaceInput,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<bool> {
    if !b.recall.observed {
        return Ok(false);
    }
    let key = job_key(b.goal.id, today);
    if ai::job_keys(conn, KIND_COACH_PACE)?.contains(&key) {
        return requeue_failed(conn, &key, input, now);
    }
    ai::enqueue(conn, KIND_COACH_PACE, &key, &json!(input), now, false)?;
    Ok(true)
}

/// Việc của tuần này đã hỏng hẳn mà số liệu nay đã khác nhiều: xếp lại với số liệu mới. Không chạy lại
/// trên số liệu cũ (lời ra sẽ lệch hôm nay nên cũng không được hiện), và số liệu chưa đổi thì để yên.
fn requeue_failed(
    conn: &Connection,
    key: &str,
    input: &PaceInput,
    now: DateTime<Utc>,
) -> Result<bool> {
    let Some(old) = ai::failed_input(conn, KIND_COACH_PACE, key)? else {
        return Ok(false);
    };
    if serde_json::from_str::<PaceInput>(&old).is_ok_and(|o| still_fits(&o, input)) {
        return Ok(false);
    }
    ai::enqueue(conn, KIND_COACH_PACE, key, &json!(input), now, true)?;
    Ok(true)
}

/// Lời so sánh hiển thị (đã điền số).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Advice {
    /// `ai` (Lingora Coach soạn) hoặc `rule` (app soạn từ cùng số liệu).
    pub source: &'static str,
    pub summary: String,
    pub options: Vec<PaceTradeoff>,
    pub recommend: String,
    pub reason: String,
    /// Ngày tính số liệu của lời này. Con số trong lời luôn là số của đúng lần tính đó (bản mô phỏng
    /// lời đang dùng), không điền số mới vào lời cũ.
    pub as_of: String,
    pub signal: String,
    /// Lời AI của lần so sánh trước khi số liệu hôm nay đã khác nhiều (`still_fits`): không hiện như
    /// lời hiện hành, chỉ để xem lại trong lịch sử chiến lược (số là số của ngày `as_of` của nó).
    pub previous: Option<Box<Advice>>,
}

/// Sai lệch tương đối tối đa của mỗi con số để lời AI cũ vẫn coi là hợp với số liệu hôm nay.
pub const FIT_TOLERANCE: f64 = 0.10;

/// Các số trong một giá trị đã định dạng (“1.084 từ, 158 mẫu” → [1084, 158]; “86%” → [86];
/// “6,8 ngày” → [6.8]).
fn numbers_in(v: &str) -> Vec<f64> {
    v.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
        .map(|t| t.trim_matches(['.', ',']))
        .filter_map(|t| t.replace('.', "").replace(',', ".").parse::<f64>().ok())
        .collect()
}

/// Lời AI cũ còn hợp với số liệu hôm nay. Điều kiện chính (nhanxet 12/12/2026 mục 6): cùng mục tiêu,
/// cùng tín hiệu tăng / giữ / giảm tải, cùng kết luận kịp hay không kịp ngày thi. Điều kiện phụ: cùng
/// mã số liệu và mỗi con số lệch không quá `FIT_TOLERANCE` (tối thiểu lệch 1 vẫn được, cho các số nhỏ
/// như số ngày); chữ không có số phải giống hệt.
pub fn still_fits(old: &PaceInput, now: &PaceInput) -> bool {
    if old.goal_id != now.goal_id
        || old.goal != now.goal
        || old.signal != now.signal
        || old.exam_fit != now.exam_fit
        || old.facts.len() != now.facts.len()
    {
        return false;
    }
    now.facts.iter().all(|f| {
        let Some(o) = old.facts.iter().find(|o| o.key == f.key) else {
            return false;
        };
        let (a, b) = (numbers_in(&o.value), numbers_in(&f.value));
        if a.is_empty() || b.is_empty() {
            return o.value == f.value;
        }
        a.len() == b.len()
            && a.iter()
                .zip(&b)
                .all(|(x, y)| (x - y).abs() <= (y.abs() * FIT_TOLERANCE).max(1.0))
    })
}

fn render(input: &PaceInput, r: &PaceResult, source: &'static str) -> Option<Advice> {
    let fill = |t: &str| fill_facts(t, &input.facts).ok();
    Some(Advice {
        source,
        summary: fill(&r.summary)?,
        options: r
            .options
            .iter()
            .map(|o| {
                Some(PaceTradeoff {
                    key: o.key.clone(),
                    tradeoff: fill(&o.tradeoff)?,
                })
            })
            .collect::<Option<Vec<_>>>()?,
        recommend: r.recommend.clone(),
        reason: fill(&r.reason)?,
        as_of: input.as_of.clone(),
        signal: input.signal.clone(),
        previous: None,
    })
}

/// Lời do code soạn từ cùng số liệu (chưa có lời AI, chưa đủ dữ liệu hoặc ngắt codex-server).
pub fn rule_advice(input: &PaceInput) -> Advice {
    let options = input
        .options
        .iter()
        .map(|o| PaceTradeoff {
            key: o.key.clone(),
            tradeoff: format!(
                "{{{k}_minutes}} mỗi ngày: sau một năm tiếp cận {{{k}_year}}; tháng thứ mười hai cần khoảng {{{k}_month12}} mỗi ngày học.",
                k = o.key
            ),
        })
        .collect();
    let (recommend, reason) = match input.signal.as_str() {
        SIGNAL_EASE_BACKLOG => (
            "opt0".to_string(),
            format!(
                "Nên giữ số phút và để thẻ ôn đi trước, app sẽ tự bớt mục mới cho tới khi hết thẻ tồn: {}. Giảm phút lúc này làm thẻ tồn nhiều thêm.",
                input.signal_reason
            ),
        ),
        SIGNAL_EASE_RECALL => (
            "opt0".to_string(),
            format!(
                "Nên giữ số phút, bớt mục mới và xem lại cách học những mục hay quên: {}.",
                input.signal_reason
            ),
        ),
        SIGNAL_INCREASE => (
            "none".to_string(),
            format!("Có thể thử tăng: {}.", input.signal_reason),
        ),
        _ => (
            "none".to_string(),
            format!("Giữ nhịp: {}.", input.signal_reason),
        ),
    };
    let r = PaceResult {
        summary: "Ba phương án dưới đây tính bằng lịch ôn mô phỏng theo tỉ lệ nhớ của sếp. Tăng thời gian giúp tiếp cận nhiều mục hơn, đổi lại lượt ôn những tháng sau cũng tăng.".to_string(),
        options,
        recommend,
        reason,
    };
    render(input, &r, "rule").unwrap_or(Advice {
        source: "rule",
        summary: r.summary,
        options: Vec::new(),
        recommend: "none".into(),
        reason: String::new(),
        as_of: input.as_of.clone(),
        signal: input.signal.clone(),
        previous: None,
    })
}

/// Cùng bộ phương án (mã và số phút): lời so sánh cũ mới khớp với các thẻ phương án đang hiện.
fn same_options(a: &PaceInput, b: &PaceInput) -> bool {
    a.options.len() == b.options.len()
        && a.options
            .iter()
            .zip(&b.options)
            .all(|(x, y)| x.key == y.key && x.minutes == y.minutes)
}

/// Lời AI mới nhất của mục tiêu hiện hành (số liệu điền từ đúng lần tính của nó) khi bộ phương án
/// vẫn như lúc AI so sánh, hoặc lời do code soạn từ số liệu hôm nay.
pub fn advice(conn: &Connection, current: &PaceInput) -> Result<Advice> {
    let prefix = format!("pace:{}:", current.goal_id);
    if let Some((input, result, _)) = ai::latest_done(conn, KIND_COACH_PACE, &prefix)? {
        if let (Ok(i), Ok(r)) = (
            serde_json::from_str::<PaceInput>(&input),
            serde_json::from_str::<PaceResult>(&result),
        ) {
            if !same_options(&i, current) {
                return Ok(rule_advice(current));
            }
            if let Some(a) = render(&i, &r, "ai") {
                if still_fits(&i, current) {
                    return Ok(a);
                }
                // Số liệu đã khác nhiều: lời hiện hành do code soạn từ số hôm nay, lời AI cũ vào lịch sử.
                let mut now = rule_advice(current);
                now.previous = Some(Box::new(a));
                return Ok(now);
            }
        }
    }
    Ok(rule_advice(current))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planner::roadmap::forecast::{confidence, RecallRate, Scenario, ScenarioLoad};

    fn fc(rate: Option<f64>, avg: f64, over: i64, dpw: i64) -> Forecast {
        let load = |key: &'static str, avg: f64, over: i64| ScenarioLoad {
            scenario: Scenario {
                key,
                label: key,
                recall: 0.9,
            },
            reviews: vec![],
            required_minutes: vec![],
            completed_minutes: vec![],
            backlog: vec![],
            avg_minutes: avg,
            peak_minutes: avg * 1.5,
            over_budget_days: over,
            max_backlog: 0,
            end_backlog: 0,
        };
        let recall = RecallRate {
            rate: rate.unwrap_or(0.9),
            answers: if rate.is_some() { 200 } else { 10 },
            observed: rate.is_some(),
        };
        Forecast {
            confidence: confidence(&recall, 20, 40),
            recall,
            ms_per_card: 8000,
            minutes_per_day: 20,
            days_per_week: dpw as f64,
            new_per_day: [4.0, 1.0, 1.0],
            start: NaiveDate::from_ymd_opt(2026, 12, 11).unwrap(),
            known: vec![],
            scenarios: vec![
                load("good", avg * 0.8, 0),
                load("normal", avg, over),
                load("hard", avg * 1.3, over),
            ],
        }
    }

    #[test]
    fn signal_thresholds() {
        assert_eq!(signal(&fc(Some(0.93), 10.0, 0, 6)).key, "increase");
        // Nhớ tốt nhưng ôn đã chiếm gần hết thời gian: giữ.
        assert_eq!(signal(&fc(Some(0.93), 17.0, 0, 6)).key, "keep");
        // Học thưa: giữ.
        assert_eq!(signal(&fc(Some(0.93), 10.0, 0, 3)).key, "keep");
        assert_eq!(signal(&fc(Some(0.75), 10.0, 0, 6)).key, SIGNAL_EASE_RECALL);
        assert_eq!(signal(&fc(Some(0.93), 10.0, 6, 6)).key, SIGNAL_EASE_BACKLOG);
        // Nhớ kém xét trước: quá tải vì nhớ kém thì sửa cách học, không chỉ dời thẻ.
        assert_eq!(signal(&fc(Some(0.75), 10.0, 6, 6)).key, SIGNAL_EASE_RECALL);
        // Chưa đủ lượt ôn: không tăng.
        assert_eq!(signal(&fc(None, 5.0, 0, 7)).key, "keep");
    }

    #[test]
    fn old_ai_advice_fits_only_while_numbers_stay_close() {
        let input = |signal: &str, year: &str, recall: &str| PaceInput {
            goal_id: 1,
            goal: "Thi JLPT N2".into(),
            signal: signal.into(),
            signal_reason: String::new(),
            facts: vec![
                PaceFact {
                    key: "opt0_year".into(),
                    label: String::new(),
                    value: year.into(),
                },
                PaceFact {
                    key: "recall".into(),
                    label: String::new(),
                    value: recall.into(),
                },
            ],
            options: Vec::new(),
            as_of: "2026-12-11".into(),
            exam_fit: Some(true),
        };
        let old = input("keep", "1.532 từ, 120 mẫu", "86%");
        // Số chỉ lệch ít nhưng kết luận đổi từ kịp sang không kịp ngày thi: hết hiệu lực.
        let mut late = input("keep", "1.532 từ, 120 mẫu", "86%");
        late.exam_fit = Some(false);
        assert!(!still_fits(&old, &late));
        let mut other_goal = input("keep", "1.532 từ, 120 mẫu", "86%");
        other_goal.goal_id = 2;
        assert!(!still_fits(&old, &other_goal));
        assert!(still_fits(&old, &input("keep", "1.500 từ, 118 mẫu", "88%")));
        // Số liệu ở ảnh của sếp: 1.532 → 1.084 từ là khác hẳn.
        assert!(!still_fits(
            &old,
            &input("keep", "1.084 từ, 120 mẫu", "86%")
        ));
        assert!(!still_fits(
            &old,
            &input("increase", "1.532 từ, 120 mẫu", "86%")
        ));
        assert!(!still_fits(
            &old,
            &input("keep", "1.532 từ, 120 mẫu", "chưa đủ dữ liệu")
        ));
        assert_eq!(numbers_in("1.084 từ, 158 mẫu"), vec![1084.0, 158.0]);
        assert_eq!(numbers_in("6,8 ngày"), vec![6.8]);
        // 7 ngày mỗi tuần thành 6,8 không phải số liệu khác hẳn.
        assert!(still_fits(
            &input("keep", "7 ngày", "86%"),
            &input("keep", "6,8 ngày", "86%")
        ));
        // Việc hỏng hẳn chỉ xếp lại khi số liệu đã khác nhiều, và xếp với số liệu mới.
        let conn = crate::db::open_in_memory().unwrap();
        let now = Utc::now();
        let key = "pace:1:2026-12-14";
        let id = ai::enqueue(&conn, KIND_COACH_PACE, key, &json!(old), now, false).unwrap();
        let fresh = input("keep", "944 từ, 120 mẫu", "86%");
        assert!(!requeue_failed(&conn, key, &fresh, now).unwrap());
        conn.execute("UPDATE ai_job SET status = 'failed' WHERE id = ?1", [id])
            .unwrap();
        assert!(!requeue_failed(&conn, key, &old, now).unwrap());
        assert!(requeue_failed(&conn, key, &fresh, now).unwrap());
        let (status, saved): (String, String) = conn
            .query_row("SELECT status, input FROM ai_job", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(status, "pending");
        assert!(saved.contains("944 từ"));
    }

    #[test]
    fn thousands_separator() {
        assert_eq!(thousands(1223), "1.223");
        assert_eq!(thousands(42), "42");
        assert_eq!(thousands(1_000_000), "1.000.000");
    }

    #[test]
    fn week_key_is_stable_within_a_week() {
        let d = |m, day| NaiveDate::from_ymd_opt(2026, m, day).unwrap();
        // 07/12/2026 là Thứ Hai.
        assert_eq!(job_key(3, d(12, 11)), "pace:3:2026-12-07");
        assert_eq!(job_key(3, d(12, 7)), "pace:3:2026-12-07");
        assert_eq!(job_key(3, d(12, 14)), "pace:3:2026-12-14");
    }
}
