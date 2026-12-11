//! Dự báo lịch ôn và mô phỏng tích lũy (đợt 3 của `docs/coach-plan.md`).
//!
//! Hai loại dự báo tách nhau:
//! - «lịch đã biết»: số thẻ đang có ngày hẹn trong CSDL, đếm theo ngày (không đoán gì thêm);
//! - «lịch mô phỏng»: chạy tiếp lịch FSRS của từng thẻ (cùng bộ lịch với thẻ thật) cộng các thẻ mới
//!   sẽ học, với tỉ lệ nhớ của chính sếp. Mỗi lượt ôn phát sinh thêm lượt ôn sau, nên con số này lớn hơn
//!   lịch đã biết và mới là tải ôn thật.
//!
//! Mô phỏng có ngân sách thời gian: mỗi ngày học, thẻ đến hạn được ôn trước; thời gian còn lại mới cho
//! mục mới. Ba kịch bản tỉ lệ nhớ (thuận lợi, thông thường, nhiều lỗi). Số ngẫu nhiên có hạt giống cố
//! định nên cùng dữ liệu cho cùng kết quả (con số không nhảy giữa hai lần mở màn hình).
//!
//! Mọi con số ở đây là lượng tiếp cận và tải ôn ước tính, không phải lượng đã thuộc hay khả năng đỗ kỳ
//! thi (xem [`Metrics`]).

use std::collections::HashSet;

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::Connection;
use serde::Serialize;

use super::{budget_cards, quota_params, split_cards, Context, Pool, ANSWERS_PER_NEW_CARD};
use crate::memory::{self, SimCard};
use crate::planner::{day_start_utc, excluded_items, local_day};
use crate::profile::goal::{self, Goal};

/// Số ngày của dự báo lịch ôn.
pub const FORECAST_DAYS: i64 = 30;
/// Mốc tích lũy (ngày).
pub const CHECKPOINTS: [i64; 4] = [30, 90, 180, 365];
/// Tính tỉ lệ nhớ trên các lượt ôn của chừng này ngày gần nhất…
pub const RECALL_WINDOW_DAYS: i64 = 30;
/// …khi có ít nhất chừng này lượt; ít hơn thì dùng [`DEFAULT_RECALL`] (mức nhớ đích của FSRS).
pub const MIN_RECALL_ANSWERS: i64 = 50;
pub const DEFAULT_RECALL: f64 = 0.9;
/// Kịch bản «thuận lợi» cao hơn, «nhiều lỗi» thấp hơn tỉ lệ thật chừng này.
pub const SCENARIO_UP: f64 = 0.05;
pub const SCENARIO_DOWN: f64 = 0.10;
/// Một ngày vượt ngân sách khi thời gian cần quá ngân sách chừng này phần (10%).
pub const OVER_BUDGET_SLACK: f64 = 0.10;
/// Mô phỏng giả định sếp học lúc 9 giờ sáng mỗi ngày học.
const STUDY_HOUR: i64 = 9;
/// Một thẻ ôn tối đa chừng này lượt trong một ngày (bước học ngắn của FSRS).
const MAX_SAME_DAY: usize = 8;
/// Hạt giống số ngẫu nhiên của mô phỏng.
const SEED: u64 = 0x5EED_1A60_0A11;

// ---------------------------------------------------------------------------------------------
// Tỉ lệ nhớ và kịch bản

/// Tỉ lệ nhớ dùng cho mô phỏng.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RecallRate {
    /// Phần nhớ được (0–1) của các lượt ôn (không tính lượt đầu của thẻ mới).
    pub rate: f64,
    pub answers: i64,
    /// `false`: chưa đủ [`MIN_RECALL_ANSWERS`] lượt, dùng [`DEFAULT_RECALL`].
    pub observed: bool,
}

/// Tỉ lệ nhớ của [`RECALL_WINDOW_DAYS`] ngày gần nhất: lượt ôn chấm từ «Khó» trở lên là nhớ được.
pub fn recall_rate(conn: &Connection, now: DateTime<Utc>) -> Result<RecallRate> {
    let rows = memory::answers_between(conn, now - Duration::days(RECALL_WINDOW_DAYS), now)?;
    let reviews: Vec<_> = rows.iter().filter(|a| a.state_before != "new").collect();
    let answers = reviews.len() as i64;
    if answers < MIN_RECALL_ANSWERS {
        return Ok(RecallRate {
            rate: DEFAULT_RECALL,
            answers,
            observed: false,
        });
    }
    let ok = reviews.iter().filter(|a| a.rating >= 2).count() as f64;
    Ok(RecallRate {
        rate: ok / answers as f64,
        answers,
        observed: true,
    })
}

/// Một kịch bản tỉ lệ nhớ.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Scenario {
    pub key: &'static str,
    pub label: &'static str,
    pub recall: f64,
}

/// Ba kịch bản quanh tỉ lệ nhớ thật: thuận lợi, thông thường, nhiều lỗi.
pub fn scenarios(base: f64) -> [Scenario; 3] {
    let base = base.clamp(0.5, 0.99);
    [
        Scenario {
            key: "good",
            label: "Thuận lợi",
            recall: (base + SCENARIO_UP).min(0.98),
        },
        Scenario {
            key: "normal",
            label: "Thông thường",
            recall: base,
        },
        Scenario {
            key: "hard",
            label: "Nhiều lỗi, ôn nhiều",
            recall: (base - SCENARIO_DOWN).max(0.5),
        },
    ]
}

// ---------------------------------------------------------------------------------------------
// Lõi mô phỏng (hàm thuần)

/// Bộ sinh số ngẫu nhiên nhỏ (xorshift64), đủ cho mô phỏng và không cần thư viện.
struct Rng(u64);

impl Rng {
    fn next_f64(&mut self) -> f64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        (x >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Ngày `d` (từ 0) có phải ngày học khi học `per_week` ngày mỗi tuần (rải đều trong tuần).
/// Hôm nay (ngày 0) luôn là ngày học.
pub fn is_study_day(d: i64, per_week: i64) -> bool {
    let k = per_week.clamp(1, 7);
    (d * k).rem_euclid(7) < k
}

/// Đầu vào của một lần mô phỏng.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SimInput {
    pub horizon_days: i64,
    /// Ngân sách mỗi ngày học (phút).
    pub minutes: i64,
    /// Thời gian một lượt trả lời (mili giây), theo thời gian trả lời thật.
    pub ms_per_card: i64,
    /// Thời gian để dành cho bài đọc mỗi ngày học (mili giây).
    pub reading_ms: i64,
    /// Mục mới mỗi ngày học [từ, mẫu, chữ Hán].
    pub new_per_day: [i64; 3],
    /// Mục còn chưa học trong phạm vi [từ, mẫu, chữ Hán]: học hết thì thôi.
    pub remaining: [i64; 3],
    pub days_per_week: i64,
    pub recall: f64,
}

/// Số thẻ của một mục mới: từ hai thẻ (nghĩa, cách đọc), mẫu và chữ Hán một thẻ.
const CARDS_PER_ITEM: [i64; 3] = [2, 1, 1];

/// Kết quả một lần mô phỏng.
#[derive(Debug, Clone, PartialEq)]
pub struct SimRun {
    /// Lượt ôn mỗi ngày (kể cả lượt lặp trong ngày của thẻ mới).
    pub reviews: Vec<i64>,
    /// Phút cần mỗi ngày (ôn + mục mới + bài đọc); ngày nghỉ là 0.
    pub minutes: Vec<f64>,
    /// Mục mới đã học tích lũy tới hết ngày `d` [từ, mẫu, chữ Hán].
    pub introduced: Vec<[i64; 3]>,
    /// Số ngày học thời gian cần vượt ngân sách quá [`OVER_BUDGET_SLACK`].
    pub over_budget_days: i64,
    /// Số ngày học phải giảm mục mới vì thẻ ôn chiếm chỗ.
    pub squeezed_days: i64,
    /// Ngày (từ 0) học xong mục mới cuối cùng trong phạm vi, nếu trong tầm.
    pub done_day: Option<i64>,
}

/// Chạy tiếp lịch của `existing` (thẻ đang có, kèm hạn) và các thẻ mới theo `input`, từ đầu ngày
/// `start` (giờ UTC của 0:00 hôm nay theo giờ địa phương).
pub fn simulate(existing: &[SimCard], input: &SimInput, start: DateTime<Utc>) -> SimRun {
    let h = input.horizon_days.max(1) as usize;
    let day_of = |t: DateTime<Utc>| -> i64 { (t - start).num_seconds().div_euclid(86_400) };
    let mut rng = Rng(SEED);
    let mut cards: Vec<SimCard> = existing.to_vec();
    let mut buckets: Vec<Vec<usize>> = vec![Vec::new(); h + 1];
    for (i, c) in cards.iter().enumerate() {
        let d = day_of(c.due()).clamp(0, h as i64) as usize;
        buckets[d].push(i);
    }
    let spc = input.ms_per_card.max(1) as f64;
    let budget_ms = (input.minutes.max(0) * 60_000) as f64;
    let mut out = SimRun {
        reviews: vec![0; h],
        minutes: vec![0.0; h],
        introduced: Vec::with_capacity(h),
        over_budget_days: 0,
        squeezed_days: 0,
        done_day: None,
    };
    let mut total = [0i64; 3];
    let all_left: i64 = input.remaining.iter().sum();
    for d in 0..h {
        let day_start = start + Duration::days(d as i64);
        let day_end = day_start + Duration::days(1);
        let t = day_start + Duration::hours(STUDY_HOUR);
        let due = std::mem::take(&mut buckets[d]);
        if !is_study_day(d as i64, input.days_per_week) {
            // Ngày nghỉ: thẻ đến hạn dồn sang ngày sau.
            buckets[d + 1].extend(due);
            out.introduced.push(total);
            continue;
        }
        let mut reviews = 0i64;
        let mut run = |i: usize, cards: &mut Vec<SimCard>, rng: &mut Rng, reviews: &mut i64| {
            let mut now = t.max(cards[i].due());
            for _ in 0..MAX_SAME_DAY {
                let recalled = rng.next_f64() < input.recall;
                let next = cards[i].review(recalled, now);
                *reviews += 1;
                if next >= day_end {
                    let nd = day_of(next).clamp(d as i64 + 1, h as i64) as usize;
                    buckets[nd].push(i);
                    return;
                }
                now = next.max(now + Duration::minutes(1));
            }
            buckets[(d + 1).min(h)].push(i);
        };
        for i in due {
            run(i, &mut cards, &mut rng, &mut reviews);
        }
        // Mục mới: thời gian còn sau thẻ ôn và bài đọc, mỗi thẻ mới chừng ANSWERS_PER_NEW_CARD lượt.
        let used = reviews as f64 * spc + input.reading_ms as f64;
        let room_cards = ((budget_ms - used).max(0.0) / (spc * ANSWERS_PER_NEW_CARD as f64)) as i64;
        let want: [i64; 3] = std::array::from_fn(|k| {
            input.new_per_day[k]
                .min(input.remaining[k] - total[k])
                .max(0)
        });
        let want_cards: i64 = (0..3).map(|k| want[k] * CARDS_PER_ITEM[k]).sum();
        let take: [i64; 3] = if want_cards <= room_cards || want_cards == 0 {
            want
        } else {
            out.squeezed_days += 1;
            let scale = room_cards as f64 / want_cards as f64;
            std::array::from_fn(|k| (want[k] as f64 * scale).floor() as i64)
        };
        for k in 0..3 {
            for _ in 0..take[k] * CARDS_PER_ITEM[k] {
                cards.push(SimCard::fresh(t));
                let i = cards.len() - 1;
                run(i, &mut cards, &mut rng, &mut reviews);
            }
            total[k] += take[k];
        }
        let need = reviews as f64 * spc + input.reading_ms as f64;
        out.reviews[d] = reviews;
        out.minutes[d] = need / 60_000.0;
        if need > budget_ms * (1.0 + OVER_BUDGET_SLACK) {
            out.over_budget_days += 1;
        }
        out.introduced.push(total);
        if out.done_day.is_none() && all_left > 0 && total.iter().sum::<i64>() >= all_left {
            out.done_day = Some(d as i64);
        }
    }
    out
}

/// Lịch đã biết: số thẻ hẹn ôn mỗi ngày trong `days` ngày tới (thẻ quá hạn tính vào hôm nay).
pub fn known_load(dues: &[DateTime<Utc>], start: DateTime<Utc>, days: i64) -> Vec<i64> {
    let mut out = vec![0i64; days.max(0) as usize];
    for due in dues {
        let d = (*due - start).num_seconds().div_euclid(86_400).max(0);
        if d < days {
            out[d as usize] += 1;
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Dữ liệu thật

/// Thẻ đang có lịch của các mục còn học (bỏ mục đã bỏ / đã biết).
fn live_cards(conn: &Connection, now: DateTime<Utc>) -> Result<Vec<memory::CardRow>> {
    let hidden: HashSet<i64> = excluded_items(conn)?;
    Ok(memory::scheduled_cards(conn)?
        .into_iter()
        .filter(|c| !hidden.contains(&c.item_id))
        .map(|mut c| {
            // Thẻ quá hạn: coi như đến hạn lúc này.
            if c.due < now {
                c.due = now;
            }
            c
        })
        .collect())
}

/// Số ngày học mỗi tuần thật: ngày có trả lời trong 28 ngày gần nhất chia 4 (ít nhất 1). Chưa đủ 28
/// ngày dùng app thì tính trên số ngày đã dùng; chưa học ngày nào thì 7 (kế hoạch học mỗi ngày).
pub fn observed_days_per_week(conn: &Connection, now: DateTime<Utc>) -> Result<i64> {
    let today = local_day(now);
    let Some(first) = memory::first_answer_at(conn)? else {
        return Ok(7);
    };
    let span = ((today - local_day(first)).num_days() + 1).clamp(1, 28);
    let from = now - Duration::days(span);
    let days: HashSet<NaiveDate> = memory::answers_between(conn, from, now)?
        .iter()
        .map(|a| local_day(a.answered_at))
        .collect();
    Ok(((days.len() as f64 * 7.0 / span as f64).round() as i64).clamp(1, 7))
}

/// Tham số chung lấy từ dữ liệu thật cho mọi phép mô phỏng của một lần tải màn hình.
pub struct Basis {
    pub goal: Goal,
    pub recall: RecallRate,
    pub ms_per_card: i64,
    pub reading_on: bool,
    pub on: [bool; 3],
    pub mix: Option<[i64; 3]>,
    pub remaining: [i64; 3],
    pub days_per_week: i64,
    pub start: DateTime<Utc>,
    existing: Vec<SimCard>,
    dues: Vec<DateTime<Utc>>,
}

impl Basis {
    pub fn load(conn: &Connection, now: DateTime<Utc>) -> Result<Option<Basis>> {
        let Some(g) = goal::current_goal(conn)? else {
            return Ok(None);
        };
        let params = quota_params(conn, &g)?;
        let ctx = Context::load(conn, &g)?;
        let counts = Pool::load(&ctx).counts();
        let cards = live_cards(conn, now)?;
        Ok(Some(Basis {
            recall: recall_rate(conn, now)?,
            ms_per_card: params.spc,
            reading_on: params.reading_on,
            on: params.on,
            mix: params.mix,
            remaining: counts.map(|n| n as i64),
            days_per_week: observed_days_per_week(conn, now)?,
            start: day_start_utc(local_day(now)),
            existing: cards.iter().map(|c| SimCard::from_row(c, now)).collect(),
            dues: cards.iter().map(|c| c.due).collect(),
            goal: g,
        }))
    }

    /// Mục mới mỗi ngày theo cách tính suất của lộ trình cho `minutes` phút (ngân sách bền vững,
    /// không tính thẻ ôn hôm nay).
    pub fn plan_for(&self, minutes: i64) -> [i64; 3] {
        let b = budget_cards(minutes, self.reading_on, self.ms_per_card, 0);
        split_cards(b.cards, self.on, self.mix)
    }

    fn reading_ms(&self, minutes: i64) -> i64 {
        if self.reading_on && minutes >= super::READING_MIN_MINUTES {
            super::READING_RESERVE_MS
        } else {
            0
        }
    }

    pub fn input(
        &self,
        minutes: i64,
        new_per_day: [i64; 3],
        days_per_week: i64,
        recall: f64,
        horizon: i64,
    ) -> SimInput {
        SimInput {
            horizon_days: horizon,
            minutes,
            ms_per_card: self.ms_per_card,
            reading_ms: self.reading_ms(minutes),
            new_per_day,
            remaining: self.remaining,
            days_per_week,
            recall,
        }
    }

    pub fn run(&self, input: &SimInput) -> SimRun {
        simulate(&self.existing, input, self.start)
    }
}

// ---------------------------------------------------------------------------------------------
// Dự báo lịch ôn 30 ngày

/// Tải ôn 30 ngày của một kịch bản.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ScenarioLoad {
    #[serde(flatten)]
    pub scenario: Scenario,
    pub reviews: Vec<i64>,
    pub avg_minutes: f64,
    pub peak_minutes: f64,
    pub over_budget_days: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Forecast {
    pub recall: RecallRate,
    pub ms_per_card: i64,
    pub minutes_per_day: i64,
    pub days_per_week: i64,
    pub new_per_day: [i64; 3],
    /// Ngày đầu của dãy (hôm nay).
    pub start: NaiveDate,
    /// Lịch đã biết: thẻ đang có ngày hẹn.
    pub known: Vec<i64>,
    pub scenarios: Vec<ScenarioLoad>,
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

fn study_stats(run: &SimRun, from: usize, to: usize) -> (f64, f64) {
    let days: Vec<f64> = run.minutes[from.min(run.minutes.len())..to.min(run.minutes.len())]
        .iter()
        .copied()
        .filter(|m| *m > 0.0)
        .collect();
    if days.is_empty() {
        return (0.0, 0.0);
    }
    let avg = days.iter().sum::<f64>() / days.len() as f64;
    let peak = days.iter().copied().fold(0.0, f64::max);
    (round1(avg), round1(peak))
}

pub fn forecast(b: &Basis) -> Forecast {
    let minutes = b.goal.minutes_per_day;
    let plan = b.plan_for(minutes);
    let scenarios = scenarios(b.recall.rate)
        .into_iter()
        .map(|s| {
            let run = b.run(&b.input(minutes, plan, b.days_per_week, s.recall, FORECAST_DAYS));
            let (avg, peak) = study_stats(&run, 0, FORECAST_DAYS as usize);
            ScenarioLoad {
                scenario: s,
                reviews: run.reviews,
                avg_minutes: avg,
                peak_minutes: peak,
                over_budget_days: run.over_budget_days,
            }
        })
        .collect();
    Forecast {
        recall: b.recall.clone(),
        ms_per_card: b.ms_per_card,
        minutes_per_day: minutes,
        days_per_week: b.days_per_week,
        new_per_day: plan,
        start: local_day(b.start + Duration::hours(12)),
        known: known_load(&b.dues, b.start, FORECAST_DAYS),
        scenarios,
    }
}

// ---------------------------------------------------------------------------------------------
// Mô phỏng tích lũy

/// Một mốc tích lũy.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Checkpoint {
    pub days: i64,
    /// Mục mới đã tiếp cận (đã học lần đầu), chặn ở lượng còn thiếu trong phạm vi.
    pub words: i64,
    pub grammar: i64,
    pub kanji: i64,
    /// Phút cần trung bình và cao nhất mỗi ngày học trong 30 ngày trước mốc.
    pub avg_minutes: f64,
    pub peak_minutes: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Accumulation {
    pub input: SimInput,
    pub checkpoints: Vec<Checkpoint>,
    pub over_budget_days: i64,
    pub squeezed_days: i64,
    /// Ngày (từ hôm nay) học xong phạm vi, nếu trong một năm.
    pub done_day: Option<i64>,
    /// Đã chạm trần (học hết phần còn thiếu của ít nhất một loại).
    pub capped: bool,
}

fn accumulation_of(input: &SimInput, run: &SimRun) -> Accumulation {
    let checkpoints = CHECKPOINTS
        .iter()
        .filter(|&&d| d <= input.horizon_days)
        .map(|&d| {
            let t = run
                .introduced
                .get(d as usize - 1)
                .copied()
                .unwrap_or([0; 3]);
            let (avg, peak) = study_stats(run, (d - 30).max(0) as usize, d as usize);
            Checkpoint {
                days: d,
                words: t[0],
                grammar: t[1],
                kanji: t[2],
                avg_minutes: avg,
                peak_minutes: peak,
            }
        })
        .collect();
    let last = run.introduced.last().copied().unwrap_or([0; 3]);
    Accumulation {
        capped: (0..3).any(|k| input.remaining[k] > 0 && last[k] >= input.remaining[k]),
        input: input.clone(),
        checkpoints,
        over_budget_days: run.over_budget_days,
        squeezed_days: run.squeezed_days,
        done_day: run.done_day,
    }
}

/// Kết quả «nếu học như vầy» kèm phương án thêm một từ mỗi ngày học.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Simulation {
    pub recall: RecallRate,
    pub base: Accumulation,
    pub plus_one: Accumulation,
    /// Chênh lệch sau một năm: mục tiếp cận thêm và lượt ôn thêm trung bình mỗi ngày học.
    pub plus_one_items: i64,
    pub plus_one_reviews_per_day: f64,
    /// Giả định của phép tính, ghi rõ cho sếp.
    pub assumptions: Vec<String>,
}

/// Tham số sếp chỉnh: số phút, số từ mới mỗi ngày học (không đặt: theo suất của lộ trình), số ngày
/// học mỗi tuần (không đặt: nhịp thật).
#[derive(Debug, Clone, Copy, Default)]
pub struct SimParams {
    pub minutes: Option<i64>,
    pub words: Option<i64>,
    pub days_per_week: Option<i64>,
}

pub const MAX_SIM_MINUTES: i64 = 240;
pub const MAX_SIM_WORDS: i64 = 60;

pub fn simulation(b: &Basis, p: SimParams) -> Simulation {
    let minutes = p
        .minutes
        .unwrap_or(b.goal.minutes_per_day)
        .clamp(5, MAX_SIM_MINUTES);
    let mut plan = b.plan_for(minutes);
    if let Some(w) = p.words {
        plan[0] = w.clamp(0, MAX_SIM_WORDS);
    }
    let dpw = p.days_per_week.unwrap_or(b.days_per_week).clamp(1, 7);
    let horizon = *CHECKPOINTS.last().unwrap_or(&365);
    let input = b.input(minutes, plan, dpw, b.recall.rate, horizon);
    let run = b.run(&input);
    let mut more = plan;
    more[0] += 1;
    let input1 = b.input(minutes, more, dpw, b.recall.rate, horizon);
    let run1 = b.run(&input1);
    let base = accumulation_of(&input, &run);
    let plus_one = accumulation_of(&input1, &run1);
    let total = |a: &Accumulation| {
        a.checkpoints
            .last()
            .map(|c| c.words + c.grammar + c.kanji)
            .unwrap_or(0)
    };
    let study_days = (0..horizon)
        .filter(|d| is_study_day(*d, dpw))
        .count()
        .max(1) as f64;
    let extra_reviews =
        (run1.reviews.iter().sum::<i64>() - run.reviews.iter().sum::<i64>()) as f64 / study_days;
    let mut assumptions = vec![
        format!(
            "Tỉ lệ nhớ {}% {}.",
            (b.recall.rate * 100.0).round() as i64,
            if b.recall.observed {
                format!("theo {} lượt ôn của 30 ngày gần nhất", b.recall.answers)
            } else {
                "(mức đích của FSRS; chưa đủ lượt ôn để tính theo sếp)".to_string()
            }
        ),
        format!(
            "Mỗi lượt trả lời khoảng {} giây, theo thời gian trả lời thật.",
            (b.ms_per_card as f64 / 1000.0).round() as i64
        ),
        "Thẻ đến hạn được ôn trước; mục mới chỉ học trong thời gian còn lại của ngày.".to_string(),
        "Con số là lượng tiếp cận, không phải lượng đã thuộc.".to_string(),
    ];
    if dpw < 7 {
        assumptions.push(format!(
            "Học {dpw} ngày mỗi tuần; thẻ đến hạn vào ngày nghỉ dồn sang ngày học kế tiếp."
        ));
    }
    Simulation {
        recall: b.recall.clone(),
        plus_one_items: total(&plus_one) - total(&base),
        plus_one_reviews_per_day: round1(extra_reviews),
        base,
        plus_one,
        assumptions,
    }
}

// ---------------------------------------------------------------------------------------------
// Ba phương án nhịp học

/// Một phương án nhịp học do code tính.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PaceOption {
    /// `opt0` (nhịp hiện tại), `opt1`, `opt2`.
    pub key: String,
    pub minutes: i64,
    pub words_per_day: i64,
    pub grammar_per_day: i64,
    pub kanji_per_day: i64,
    /// Tích lũy sau một năm (đã chặn ở phần còn thiếu).
    pub words_year: i64,
    pub grammar_year: i64,
    pub kanji_year: i64,
    /// Phút cần trung bình mỗi ngày học ở tháng thứ ba và tháng thứ mười hai.
    pub minutes_month3: f64,
    pub minutes_month12: f64,
    pub peak_minutes: f64,
    pub over_budget_days: i64,
    pub done_day: Option<i64>,
    pub current: bool,
    /// Nhãn do code đặt theo kết quả (giữ thói quen, mở rộng, cần theo dõi tải ôn…).
    pub label: String,
}

/// Mốc phút cho phương án khác nhịp hiện tại.
const OPTION_MINUTES: [i64; 8] = [10, 15, 20, 30, 45, 60, 90, 120];

/// Ba mức phút, nhịp hiện tại đứng đầu. Thường là hai mức kế tiếp lớn hơn; khi `lower` (tín hiệu nên
/// giảm tải) là một mức nhỏ hơn và một mức lớn hơn, để sếp có lựa chọn giảm tải.
pub fn option_minutes(current: i64, lower: bool) -> [i64; 3] {
    let mut up = OPTION_MINUTES.iter().copied().filter(|m| *m > current);
    let a = up.next().unwrap_or(current + 30);
    let down = OPTION_MINUTES.iter().copied().rfind(|m| *m < current);
    match down {
        Some(d) if lower => [current, d, a],
        _ => [current, a, up.next().unwrap_or(a + 30)],
    }
}

pub fn pace_options(b: &Basis, lower: bool) -> Vec<PaceOption> {
    let horizon = *CHECKPOINTS.last().unwrap_or(&365);
    let current = b.goal.minutes_per_day;
    option_minutes(current, lower)
        .into_iter()
        .enumerate()
        .map(|(i, m)| {
            let plan = b.plan_for(m);
            let input = b.input(m, plan, b.days_per_week, b.recall.rate, horizon);
            let run = b.run(&input);
            let acc = accumulation_of(&input, &run);
            let last = acc.checkpoints.last().cloned();
            let (m3, _) = study_stats(&run, 60, 90);
            let (m12, peak) = study_stats(&run, (horizon - 30) as usize, horizon as usize);
            let over = run.over_budget_days;
            let label = if over > 7 {
                "Vượt ngân sách thời gian, cần theo dõi tải ôn".to_string()
            } else if i == 0 {
                "Giữ nhịp hiện tại, ưu tiên duy trì thói quen".to_string()
            } else if m < current {
                "Giảm tải ôn, giữ thói quen học đều".to_string()
            } else if run.done_day.is_some() {
                "Học hết phạm vi trong một năm".to_string()
            } else {
                "Mở rộng kiến thức nhanh hơn".to_string()
            };
            PaceOption {
                key: format!("opt{i}"),
                minutes: m,
                words_per_day: plan[0],
                grammar_per_day: plan[1],
                kanji_per_day: plan[2],
                words_year: last.as_ref().map_or(0, |c| c.words),
                grammar_year: last.as_ref().map_or(0, |c| c.grammar),
                kanji_year: last.as_ref().map_or(0, |c| c.kanji),
                minutes_month3: m3,
                minutes_month12: m12,
                peak_minutes: peak,
                over_budget_days: over,
                done_day: run.done_day,
                current: i == 0,
                label,
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Bốn chỉ số tách nhau

/// Một chỉ số có số đo (hoặc chưa đo được) kèm lời giải thích nó đo gì.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Measure {
    pub key: &'static str,
    pub label: &'static str,
    /// Phần trăm, hoặc `None` khi chưa đo được.
    pub percent: Option<i64>,
    /// Một dòng con số làm căn cứ.
    pub detail: String,
    /// Nó đo gì và không đo gì.
    pub scope: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Metrics {
    pub items: Vec<Measure>,
}

/// Độ phủ, ghi nhớ, vận dụng và năng lực thi là bốn chỉ số khác nhau: học hết phạm vi không có nghĩa
/// là nhớ hết, dùng được hay đỗ kỳ thi.
pub fn metrics(conn: &Connection, b: &Basis, now: DateTime<Utc>) -> Result<Metrics> {
    let g = &b.goal;
    // Độ phủ: mục trong phạm vi đã tiếp cận (đang học, vững, biết từ trước).
    let mut total = 0usize;
    let mut reached = 0usize;
    for lv in goal::coverage(conn)? {
        if !g.in_scope(Some(lv.level)) {
            continue;
        }
        for k in [&lv.words, &lv.grammar] {
            total += k.total;
            reached += k.known + k.solid + k.learning;
        }
    }
    let pct = |a: usize, t: usize| (t > 0).then(|| (a as f64 * 100.0 / t as f64).round() as i64);
    let coverage = Measure {
        key: "coverage",
        label: "Độ phủ",
        percent: pct(reached, total),
        detail: format!("{reached}/{total} từ và mẫu ngữ pháp trong phạm vi đã tiếp cận"),
        scope: "Đã gặp và bắt đầu học, chưa nói là đã nhớ.".to_string(),
    };
    // Ghi nhớ: xác suất còn nhớ (FSRS) trung bình của các thẻ đã học lúc này.
    let cards = live_cards(conn, now)?;
    let rs: Vec<f64> = cards.iter().filter_map(|c| c.retrievability(now)).collect();
    let retention = Measure {
        key: "retention",
        label: "Ghi nhớ",
        percent: (!rs.is_empty())
            .then(|| (rs.iter().sum::<f64>() * 100.0 / rs.len() as f64).round() as i64),
        detail: format!(
            "Ước theo lịch FSRS của {} thẻ đã học; tỉ lệ nhớ 30 ngày gần nhất {}",
            rs.len(),
            if b.recall.observed {
                format!("{}%", (b.recall.rate * 100.0).round() as i64)
            } else {
                "chưa đủ dữ liệu".to_string()
            }
        ),
        scope: "Phần thẻ đã học ước còn nhớ lúc này.".to_string(),
    };
    // Vận dụng: mẫu ngữ pháp đã dùng đúng trong câu (điền chỗ trống, sắp xếp) không nhờ gợi ý.
    let rows = memory::answers_between(conn, DateTime::<Utc>::MIN_UTC, now)?;
    let grammar_ids: HashSet<i64> = memory::items_with_skill(conn, memory::Skill::Usage)?;
    let applied: HashSet<i64> = rows
        .iter()
        .filter(|a| {
            grammar_ids.contains(&a.item_id)
                && matches!(a.exercise_type.as_str(), "cloze" | "ordering")
                && a.rating >= 3
                && a.hints_used == 0
                && !a.gave_up
        })
        .map(|a| a.item_id)
        .collect();
    let application = Measure {
        key: "application",
        label: "Vận dụng",
        percent: pct(applied.len(), grammar_ids.len()),
        detail: format!(
            "{}/{} mẫu ngữ pháp đang học đã dùng đúng trong câu, không nhờ gợi ý",
            applied.len(),
            grammar_ids.len()
        ),
        scope: "Chỉ đo ngữ pháp qua bài điền chỗ trống và sắp xếp câu; từ vựng chưa có bài vận dụng riêng."
            .to_string(),
    };
    let level = g.floor_level();
    let exam = Measure {
        key: "exam",
        label: "Năng lực thi",
        percent: None,
        detail: "Chưa đánh giá".to_string(),
        scope: format!(
            "App chưa có bài theo định dạng đề JLPT và chưa có nghe hiểu, trong khi đề N{level} có phần nghe. Học hết phạm vi kiến thức không đồng nghĩa với đỗ N{level}."
        ),
    };
    Ok(Metrics {
        items: vec![coverage, retention, application, exam],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn start() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).unwrap()
    }

    fn input(new: [i64; 3], minutes: i64, recall: f64, horizon: i64) -> SimInput {
        SimInput {
            horizon_days: horizon,
            minutes,
            ms_per_card: 8_000,
            reading_ms: 0,
            new_per_day: new,
            remaining: [4000, 300, 800],
            days_per_week: 7,
            recall,
        }
    }

    #[test]
    fn study_days_spread_over_the_week() {
        let count = |k| (0..7).filter(|d| is_study_day(*d, k)).count();
        assert_eq!(count(7), 7);
        assert_eq!(count(6), 6);
        assert_eq!(count(3), 3);
        assert_eq!(count(1), 1);
        assert_eq!((0..28).filter(|d| is_study_day(*d, 5)).count(), 20);
    }

    #[test]
    fn known_load_counts_due_cards_and_puts_overdue_today() {
        let s = start();
        let dues = [
            s - Duration::days(3),
            s + Duration::hours(10),
            s + Duration::days(2) + Duration::hours(1),
            s + Duration::days(40),
        ];
        assert_eq!(known_load(&dues, s, 5), vec![2, 0, 1, 0, 0]);
    }

    #[test]
    fn simulated_load_includes_reviews_the_known_schedule_cannot_see() {
        // Không có thẻ nào: lịch đã biết rỗng, nhưng học 4 từ mỗi ngày sinh lượt ôn ngày càng nhiều.
        let run = simulate(&[], &input([4, 0, 0], 60, 0.9, 60), start());
        assert!(run.reviews[0] > 0, "thẻ mới cũng tốn lượt trong ngày đầu");
        let first_week: i64 = run.reviews[..7].iter().sum();
        let last_week: i64 = run.reviews[53..60].iter().sum();
        assert!(last_week > first_week, "{first_week} → {last_week}");
        assert_eq!(run.introduced[59], [240, 0, 0]);
    }

    #[test]
    fn forgetting_more_costs_more_reviews() {
        let good = simulate(&[], &input([4, 1, 1], 60, 0.95, 90), start());
        let hard = simulate(&[], &input([4, 1, 1], 60, 0.75, 90), start());
        let sum = |r: &SimRun| r.reviews.iter().sum::<i64>();
        assert!(sum(&hard) > sum(&good), "{} vs {}", sum(&hard), sum(&good));
    }

    #[test]
    fn reviews_come_first_and_squeeze_new_items_when_time_is_short() {
        // 5 phút, 8 giây một lượt: không đủ cho 10 từ mỗi ngày lâu dài.
        let run = simulate(&[], &input([10, 0, 0], 5, 0.85, 120), start());
        assert!(run.squeezed_days > 0);
        assert!(run.introduced[119][0] < 1200);
        // Thời gian dư: học đủ suất.
        let roomy = simulate(&[], &input([2, 0, 0], 60, 0.9, 30), start());
        assert_eq!(roomy.squeezed_days, 0);
        assert_eq!(roomy.introduced[29][0], 60);
    }

    #[test]
    fn accumulation_stops_at_what_is_left_in_scope() {
        let mut i = input([10, 2, 2], 120, 0.9, 365);
        i.remaining = [100, 5, 0];
        let run = simulate(&[], &i, start());
        assert_eq!(run.introduced[364], [100, 5, 0]);
        assert_eq!(run.done_day, Some(9));
        let acc = accumulation_of(&i, &run);
        assert!(acc.capped);
        assert_eq!(acc.checkpoints.len(), 4);
        assert_eq!(acc.checkpoints[3].words, 100);
    }

    #[test]
    fn same_input_gives_same_numbers() {
        let a = simulate(&[], &input([4, 1, 1], 30, 0.88, 90), start());
        let b = simulate(&[], &input([4, 1, 1], 30, 0.88, 90), start());
        assert_eq!(a, b);
    }

    #[test]
    fn rest_days_push_reviews_to_the_next_study_day() {
        let mut i = input([4, 0, 0], 60, 0.9, 28);
        i.days_per_week = 3;
        let run = simulate(&[], &i, start());
        for d in 0..28 {
            if !is_study_day(d, 3) {
                assert_eq!(run.reviews[d as usize], 0);
            }
        }
        assert_eq!(run.introduced[27][0], 4 * 12);
    }

    #[test]
    fn scenarios_bracket_the_real_rate() {
        let s = scenarios(0.86);
        assert!(s[0].recall > s[1].recall && s[1].recall > s[2].recall);
        assert_eq!(s[1].recall, 0.86);
        assert_eq!(scenarios(0.99)[0].recall, 0.98);
        assert_eq!(scenarios(0.55)[2].recall, 0.5);
    }

    #[test]
    fn option_minutes_go_up_from_the_current_pace() {
        assert_eq!(option_minutes(20, false), [20, 30, 45]);
        assert_eq!(option_minutes(25, false), [25, 30, 45]);
        assert_eq!(option_minutes(120, false), [120, 150, 180]);
        assert_eq!(option_minutes(90, false), [90, 120, 150]);
        // Nên giảm tải: một mức nhỏ hơn và một mức lớn hơn; không có mức nhỏ hơn thì như thường.
        assert_eq!(option_minutes(20, true), [20, 15, 30]);
        assert_eq!(option_minutes(25, true), [25, 20, 30]);
        assert_eq!(option_minutes(10, true), [10, 15, 20]);
    }
}
