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

use super::{
    budget_cards, intro_per_card, quota_params, split_rates, Context, Pool, ANSWERS_PER_NEW_CARD,
    CARDS_PER_ITEM,
};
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
pub fn is_study_day(d: i64, per_week: f64) -> bool {
    // Tính theo phần tư ngày: cửa sổ đo 28 ngày cho nhịp lẻ tới 0,25 ngày mỗi tuần.
    let k = (per_week.clamp(1.0, 7.0) * 4.0).round() as i64;
    (d * k).rem_euclid(28) < k
}

/// Số ngày mỗi tuần viết kiểu Việt: «7», «6,75».
pub fn days_text(days: f64) -> String {
    days.to_string().replace('.', ",")
}

/// Câu giả định về thời gian giới thiệu mục mới: giả định ban đầu hay đã trộn bao nhiêu phần số đo
/// của sếp, theo từng loại.
pub fn intro_assumption(c: &memory::IntroCost) -> String {
    let names = ["một từ", "một mẫu ngữ pháp", "một chữ Hán"];
    let parts: Vec<String> = (0..3)
        .map(|k| {
            let sec = (c.ms[k] as f64 / 1000.0).round() as i64;
            let src = if c.measured(k) {
                format!(
                    "trộn {}% thời gian sếp xem thật qua {} lần",
                    (c.weight[k] * 100.0).round() as i64,
                    c.samples[k]
                )
            } else {
                "giả định ban đầu".to_string()
            };
            format!("{} khoảng {sec} giây ({src})", names[k])
        })
        .collect();
    format!(
        "Mỗi mục mới có thêm phần giới thiệu trước khi hỏi: {}. Mẫu ngữ pháp N3 trở lên tính dài hơn; \
         lần đọc lướt, bỏ qua hay để trang mở quá lâu không dùng để hiệu chỉnh.",
        parts.join(", ")
    )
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
    /// Mục mới mỗi ngày học [từ, mẫu, chữ Hán], có thể lẻ (0,5: hai ngày một mục).
    pub new_per_day: [f64; 3],
    /// Phần lẻ để lại từ suất hôm nay, giao tiếp từ ngày học sau.
    #[serde(skip)]
    pub carry: [f64; 3],
    /// Loại học hết phạm vi thì thẻ của nó chia lại cho loại còn mục, như bộ xếp làm mỗi ngày. Tắt khi sếp
    /// tự đặt số từ mỗi ngày.
    #[serde(skip)]
    pub reshare: bool,
    /// Mục còn chưa học trong phạm vi [từ, mẫu, chữ Hán]: học hết thì thôi.
    pub remaining: [i64; 3],
    /// Thời gian giới thiệu một mục mới theo loại (mili giây), trước các lượt trả lời của nó.
    pub intro_ms: [i64; 3],
    pub days_per_week: f64,
    pub recall: f64,
    /// Mục mới của hôm nay (ngày 0): phần suất hôm nay còn trống, vì bộ xếp đã giao một phần trong
    /// ngày. `None`: như mọi ngày học khác.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_day_new: Option<[i64; 3]>,
}

/// Tầm xa nhất của mô phỏng tới lúc học hết phạm vi (ngày hoàn thành của Lộ trình).
pub const MAX_PLAN_DAYS: i64 = 3650;

/// Kết quả một lần mô phỏng. Tách nhu cầu (phút cần) khỏi khả năng xử lý (phút đã làm, không quá
/// ngân sách): thẻ đến hạn không kịp ôn trong ngân sách là tồn đọng, chuyển sang ngày học sau.
#[derive(Debug, Clone, PartialEq)]
pub struct SimRun {
    /// Lượt đã làm mỗi ngày (kể cả lượt lặp trong ngày của thẻ mới).
    pub reviews: Vec<i64>,
    /// Phút đã làm mỗi ngày (ôn + mục mới + bài đọc), trong ngân sách; ngày nghỉ là 0.
    pub minutes: Vec<f64>,
    /// Phần phút đã làm dành cho mục mới.
    pub new_minutes: Vec<f64>,
    /// Phút cần mỗi ngày: phút đã làm cộng phần thẻ tồn (ít nhất một lượt mỗi thẻ).
    pub required: Vec<f64>,
    /// Thẻ đến hạn chưa kịp ôn cuối mỗi ngày, chuyển sang ngày học sau.
    pub backlog: Vec<i64>,
    /// Mục mới đã học tích lũy tới hết ngày `d` [từ, mẫu, chữ Hán].
    pub introduced: Vec<[i64; 3]>,
    /// Số ngày học phút cần vượt ngân sách quá [`OVER_BUDGET_SLACK`].
    pub over_budget_days: i64,
    /// Số ngày học phải giảm mục mới vì thẻ ôn chiếm chỗ.
    pub squeezed_days: i64,
    /// Ngày (từ 0) học xong mục mới cuối cùng trong phạm vi, nếu trong tầm.
    pub done_day: Option<i64>,
}

/// Chạy tiếp lịch của `existing` (thẻ đang có, kèm hạn) và các thẻ mới theo `input`, từ đầu ngày
/// `start` (giờ UTC của 0:00 hôm nay theo giờ địa phương).
///
/// Mỗi ngày học: thẻ đến hạn ôn trước, thẻ hạn sớm nhất trước, tới khi hết ngân sách; thẻ còn lại
/// là tồn đọng, dồn sang ngày học sau (ôn trễ thì xác suất nhớ giảm theo đường cong quên). Mục mới
/// chỉ lấy phần ngân sách còn lại sau thẻ ôn và bài đọc.
pub fn simulate(existing: &[SimCard], input: &SimInput, start: DateTime<Utc>) -> SimRun {
    run_sim(existing, input, start, false)
}

/// Như [`simulate`] nhưng dừng ngay sau ngày học xong mục mới cuối cùng trong phạm vi (các dãy chỉ
/// dài tới ngày đó). Dùng cho ngày hoàn thành và lịch từng mục của Lộ trình: cùng lõi, cùng giả định
/// với dự báo tích lũy, chỉ khác tầm.
pub fn simulate_until_done(existing: &[SimCard], input: &SimInput, start: DateTime<Utc>) -> SimRun {
    run_sim(existing, input, start, true)
}

/// Nhịp mỗi loại sau khi đã học `total` mục: thẻ của loại đã hết trong phạm vi chia cho các loại còn
/// mục theo tỉ lệ của chúng (xem [`SimInput::reshare`]).
fn rates_now(input: &SimInput, total: [i64; 3]) -> [f64; 3] {
    let rate = input.new_per_day;
    let open: [bool; 3] = std::array::from_fn(|k| total[k] < input.remaining[k]);
    if !input.reshare || open.iter().all(|o| *o) {
        return rate;
    }
    let cards = |k: usize| rate[k] * CARDS_PER_ITEM[k] as f64;
    let all: f64 = (0..3).map(cards).sum();
    let left: f64 = (0..3).filter(|k| open[*k]).map(cards).sum();
    if left <= 0.0 {
        return rate;
    }
    let mut out = rate.map(|r| r * all / left);
    out[2] = out[2].min((super::NEW_KANJI_PER_DAY as f64).max(rate[2]));
    out
}

fn run_sim(
    existing: &[SimCard],
    input: &SimInput,
    start: DateTime<Utc>,
    stop_when_done: bool,
) -> SimRun {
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
        new_minutes: vec![0.0; h],
        required: vec![0.0; h],
        backlog: vec![0; h],
        introduced: Vec::with_capacity(h),
        over_budget_days: 0,
        squeezed_days: 0,
        done_day: None,
    };
    let mut total = [0i64; 3];
    // Phần lẻ của mục mới ở những ngày thiếu giờ, để dành sang ngày thiếu giờ sau (xem chỗ dùng).
    let mut carry = [0.0f64; 3];
    let all_left: i64 = input.remaining.iter().sum();
    let mut phase = input.carry;
    for d in 0..h {
        let day_start = start + Duration::days(d as i64);
        let day_end = day_start + Duration::days(1);
        let t = day_start + Duration::hours(STUDY_HOUR);
        let mut due = std::mem::take(&mut buckets[d]);
        if !is_study_day(d as i64, input.days_per_week) {
            // Ngày nghỉ: thẻ đến hạn dồn sang ngày sau.
            out.backlog[d] = due.len() as i64;
            buckets[d + 1].extend(due);
            out.introduced.push(total);
            continue;
        }
        let mut reviews = 0i64;
        let mut run = |i: usize, cards: &mut Vec<SimCard>, rng: &mut Rng, reviews: &mut i64| {
            let mut now = t.max(cards[i].due());
            for _ in 0..MAX_SAME_DAY {
                let p = input.recall * cards[i].overdue_factor(now);
                let recalled = rng.next_f64() < p;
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
        // Thẻ đến hạn sớm nhất trước; hết ngân sách thì phần còn lại thành tồn đọng.
        due.sort_by_key(|i| (cards[*i].due(), *i));
        let mut left = Vec::new();
        for i in due {
            let used = reviews as f64 * spc + input.reading_ms as f64;
            if used >= budget_ms {
                left.push(i);
            } else {
                run(i, &mut cards, &mut rng, &mut reviews);
            }
        }
        // Mục mới: thời gian còn sau thẻ ôn và bài đọc; mỗi mục tốn phần giới thiệu cộng chừng
        // ANSWERS_PER_NEW_CARD lượt cho mỗi thẻ của nó.
        let used = reviews as f64 * spc + input.reading_ms as f64;
        let room_ms = (budget_ms - used).max(0.0);
        let cost = |k: usize| {
            (CARDS_PER_ITEM[k] * ANSWERS_PER_NEW_CARD) as f64 * spc + input.intro_ms[k] as f64
        };
        let per_day = match (d, input.first_day_new) {
            (0, Some(first)) => first,
            _ => {
                let (n, rest) = super::deal(rates_now(input, total), phase);
                phase = rest;
                n
            }
        };
        let want: [i64; 3] =
            std::array::from_fn(|k| per_day[k].min(input.remaining[k] - total[k]).max(0));
        let want_ms: f64 = (0..3).map(|k| want[k] as f64 * cost(k)).sum();
        let take: [i64; 3] = if want_ms <= room_ms || want_ms == 0.0 {
            want
        } else {
            out.squeezed_days += 1;
            // Thiếu giờ thì bớt đều các loại. Phần lẻ cộng dồn chứ không bỏ: bỏ đi thì loại chỉ có một
            // mục mỗi ngày (ngữ pháp) mất trắng cả ngày dù chỉ thiếu vài giây. Loại chờ lâu nhất (so
            // với suất của nó) được trước, và chỉ học khi còn đủ giờ cho trọn mục.
            let scale = room_ms / want_ms;
            for k in 0..3 {
                carry[k] += want[k] as f64 * scale;
            }
            let mut left_ms = room_ms;
            let mut got = [0i64; 3];
            loop {
                let waiting = |k: usize| carry[k] / want[k].max(1) as f64;
                let next = (0..3)
                    .filter(|&k| got[k] < want[k] && carry[k] >= 1.0 && cost(k) <= left_ms)
                    .max_by(|&a, &b| waiting(a).total_cmp(&waiting(b)));
                let Some(k) = next else { break };
                got[k] += 1;
                carry[k] -= 1.0;
                left_ms -= cost(k);
            }
            got
        };
        let intro_ms: f64 = (0..3).map(|k| (take[k] * input.intro_ms[k]) as f64).sum();
        let before_new = reviews;
        for k in 0..3 {
            for _ in 0..take[k] * CARDS_PER_ITEM[k] {
                cards.push(SimCard::fresh(t));
                let i = cards.len() - 1;
                run(i, &mut cards, &mut rng, &mut reviews);
            }
            total[k] += take[k];
        }
        let done_ms = reviews as f64 * spc + input.reading_ms as f64 + intro_ms;
        let need_ms = done_ms + left.len() as f64 * spc;
        out.reviews[d] = reviews;
        out.minutes[d] = done_ms / 60_000.0;
        out.new_minutes[d] = ((reviews - before_new) as f64 * spc + intro_ms) / 60_000.0;
        out.required[d] = need_ms / 60_000.0;
        out.backlog[d] = left.len() as i64;
        if need_ms > budget_ms * (1.0 + OVER_BUDGET_SLACK) {
            out.over_budget_days += 1;
        }
        buckets[d + 1].extend(left);
        out.introduced.push(total);
        if out.done_day.is_none() && all_left > 0 && total.iter().sum::<i64>() >= all_left {
            out.done_day = Some(d as i64);
            if stop_when_done {
                for v in [&mut out.minutes, &mut out.new_minutes, &mut out.required] {
                    v.truncate(d + 1);
                }
                out.reviews.truncate(d + 1);
                out.backlog.truncate(d + 1);
                break;
            }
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

/// Cửa sổ đo nhịp học thật (ngày).
const PACE_WINDOW_DAYS: i64 = 28;

/// Số ngày học mỗi tuần thật, đo trên đúng [`PACE_WINDOW_DAYS`] ngày: ngày trước lần học đầu tiên
/// tính theo kế hoạch (học mỗi ngày), nên mới dùng app vài ngày mà nghỉ một hôm không kéo ngày dự
/// kiến lùi cả năm. Hôm nay chưa học thì chưa tính là nghỉ: cửa sổ dừng ở hôm qua.
pub fn observed_days_per_week(conn: &Connection, now: DateTime<Utc>) -> Result<f64> {
    let today = local_day(now);
    let Some(first) = memory::first_answer_at(conn)? else {
        return Ok(7.0);
    };
    let days: HashSet<NaiveDate> =
        memory::answers_between(conn, now - Duration::days(PACE_WINDOW_DAYS + 2), now)?
            .iter()
            .map(|a| local_day(a.answered_at))
            .collect();
    Ok(days_per_week(&days, local_day(first), today))
}

/// Phần tính của [`observed_days_per_week`]. Giữ phần lẻ (bước 0,25 ngày): làm tròn thành ngày chẵn thì
/// nghỉ thêm đúng một hôm có thể đẩy ngày dự kiến đi nhiều tháng một lúc.
fn days_per_week(studied: &HashSet<NaiveDate>, first: NaiveDate, today: NaiveDate) -> f64 {
    let last = if studied.contains(&today) {
        today
    } else {
        today - Duration::days(1)
    };
    let on = (0..PACE_WINDOW_DAYS)
        .map(|i| last - Duration::days(i))
        .filter(|d| *d < first || studied.contains(d))
        .count();
    (on as f64 * 7.0 / PACE_WINDOW_DAYS as f64).clamp(1.0, 7.0)
}

/// Độ tin cậy của dự báo: phân loại theo lượng dữ liệu, không phải thang thống kê.
/// Cá nhân hoá: tỉ lệ nhớ đo được, đủ ngày học…
pub const CONFIDENCE_MIN_STUDY_DAYS: usize = 14;
/// …và đủ lượt ôn sau khoảng nghỉ dài (lịch ôn đã chạy qua những khoảng thật).
pub const CONFIDENCE_SPACED_GAP_DAYS: i64 = 7;
pub const CONFIDENCE_MIN_SPACED: i64 = 30;

/// Mức dữ liệu của dự báo. `calibrated` (đã đối chiếu dự báo cũ với kết quả thật) chưa có: cần lưu dự
/// báo để so về sau.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Confidence {
    /// `initial` (dữ liệu ban đầu) hoặc `personal` (cá nhân hoá).
    pub level: &'static str,
    pub label: &'static str,
    pub study_days: usize,
    pub spaced_reviews: i64,
    pub detail: String,
}

/// Phân loại độ tin cậy từ số ngày học, lượt ôn sau khoảng nghỉ và việc tỉ lệ nhớ đã đo được chưa.
pub fn confidence(recall: &RecallRate, study_days: usize, spaced_reviews: i64) -> Confidence {
    let personal = recall.observed
        && study_days >= CONFIDENCE_MIN_STUDY_DAYS
        && spaced_reviews >= CONFIDENCE_MIN_SPACED;
    let basis = format!(
        "{study_days} ngày học, {spaced_reviews} lượt ôn sau khoảng nghỉ từ {CONFIDENCE_SPACED_GAP_DAYS} ngày"
    );
    if personal {
        Confidence {
            level: "personal",
            label: "Dự báo cá nhân hoá",
            study_days,
            spaced_reviews,
            detail: format!("Theo {basis} và tỉ lệ nhớ đo được của sếp."),
        }
    } else {
        Confidence {
            level: "initial",
            label: "Dữ liệu ban đầu",
            study_days,
            spaced_reviews,
            detail: format!(
                "Mới có {basis}; dự báo dùng giả định và kết quả những buổi đầu. Cần từ {CONFIDENCE_MIN_STUDY_DAYS} ngày học, {CONFIDENCE_MIN_SPACED} lượt ôn sau khoảng nghỉ{} để cá nhân hoá.",
                if recall.observed { "" } else { " và đủ lượt ôn để đo tỉ lệ nhớ" }
            ),
        }
    }
}

/// Độ tin cậy của dự báo theo dữ liệu hiện có, không chạy mô phỏng (cho thẻ chiến lược ở màn Lộ trình).
pub fn current_confidence(conn: &Connection, now: DateTime<Utc>) -> Result<Confidence> {
    Ok(confidence(
        &recall_rate(conn, now)?,
        study_day_count(conn, now)?,
        memory::spaced_review_count(conn, CONFIDENCE_SPACED_GAP_DAYS)?,
    ))
}

fn study_day_count(conn: &Connection, now: DateTime<Utc>) -> Result<usize> {
    let Some(first) = memory::first_answer_at(conn)? else {
        return Ok(0);
    };
    let days: HashSet<NaiveDate> =
        memory::answers_between(conn, first, now + Duration::seconds(1))?
            .iter()
            .map(|a| local_day(a.answered_at))
            .collect();
    Ok(days.len())
}

/// Tham số chung lấy từ dữ liệu thật cho mọi phép mô phỏng của một lần tải màn hình.
pub struct Basis {
    pub goal: Goal,
    pub recall: RecallRate,
    pub confidence: Confidence,
    pub ms_per_card: i64,
    pub reading_on: bool,
    pub on: [bool; 3],
    pub mix: Option<[i64; 3]>,
    pub remaining: [i64; 3],
    pub days_per_week: f64,
    pub start: DateTime<Utc>,
    /// Thời gian giới thiệu một mục mới theo loại (đo thật hoặc giả định ban đầu).
    pub intro: memory::IntroCost,
    /// Mục mới còn chỗ hôm nay theo suất của ngày (bộ xếp đã giao phần còn lại).
    pub first_day: [i64; 3],
    /// Phần lẻ của suất hôm nay để lại cho ngày học sau.
    pub carry: [f64; 3],
    existing: Vec<SimCard>,
    dues: Vec<DateTime<Utc>>,
}

impl Basis {
    pub fn load(conn: &Connection, now: DateTime<Utc>) -> Result<Option<Basis>> {
        let Some(g) = goal::current_goal(conn)? else {
            return Ok(None);
        };
        let ctx = Context::load(conn, &g)?;
        Ok(Some(Self::from_ctx(conn, g, &ctx, now)?))
    }

    /// Như [`Basis::load`] với bộ xếp đã dựng (Lộ trình dựng sẵn, khỏi dựng lại).
    pub(crate) fn from_ctx(
        conn: &Connection,
        g: Goal,
        ctx: &Context,
        now: DateTime<Utc>,
    ) -> Result<Basis> {
        let params = quota_params(conn, &g)?;
        let counts = Pool::load(ctx).counts();
        let today = local_day(now);
        let quota = super::daily_quota(conn, now, today)?;
        let first_day = super::today_rooms(conn, &quota, today)?;
        let cards = live_cards(conn, now)?;
        let recall = recall_rate(conn, now)?;
        Ok(Basis {
            confidence: confidence(
                &recall,
                study_day_count(conn, now)?,
                memory::spaced_review_count(conn, CONFIDENCE_SPACED_GAP_DAYS)?,
            ),
            recall,
            ms_per_card: params.spc,
            reading_on: params.reading_on,
            on: params.on,
            mix: params.mix,
            remaining: counts.map(|n| n as i64),
            days_per_week: observed_days_per_week(conn, now)?,
            start: day_start_utc(local_day(now)),
            intro: memory::intro_cost(conn)?,
            first_day,
            carry: quota.carry,
            existing: cards.iter().map(|c| SimCard::from_row(c, now)).collect(),
            dues: cards.iter().map(|c| c.due).collect(),
            goal: g,
        })
    }

    /// Mục mới mỗi ngày theo cách tính suất của lộ trình cho `minutes` phút (ngân sách bền vững,
    /// không tính thẻ ôn hôm nay).
    pub fn plan_for(&self, minutes: i64) -> [f64; 3] {
        let b = budget_cards(
            minutes,
            self.reading_on,
            self.ms_per_card,
            0,
            intro_per_card(self.intro.ms, self.on, self.mix),
        );
        split_rates(b.cards, self.on, self.mix)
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
        new_per_day: [f64; 3],
        days_per_week: f64,
        recall: f64,
        horizon: i64,
    ) -> SimInput {
        SimInput {
            horizon_days: horizon,
            minutes,
            ms_per_card: self.ms_per_card,
            reading_ms: self.reading_ms(minutes),
            new_per_day,
            carry: self.carry,
            reshare: true,
            remaining: self.remaining,
            intro_ms: self.intro.ms,
            days_per_week,
            recall,
            first_day_new: Some(self.first_day),
        }
    }

    pub fn run(&self, input: &SimInput) -> SimRun {
        simulate(&self.existing, input, self.start)
    }

    /// Lịch tới lúc học hết phạm vi với `minutes` phút mỗi ngày học (suất bền vững, nhịp ngày học
    /// thật, tỉ lệ nhớ của sếp): cùng đầu vào với dự báo tích lũy, chỉ khác tầm. Đây là bộ tính duy
    /// nhất của ngày hoàn thành, chặng và chương trên Lộ trình (nhanxet 14/12/2026, Forecast Engine).
    pub fn plan_run(&self, minutes: i64) -> (SimInput, SimRun) {
        let input = self.input(
            minutes,
            self.plan_for(minutes),
            self.days_per_week,
            self.recall.rate,
            MAX_PLAN_DAYS,
        );
        let run = simulate_until_done(&self.existing, &input, self.start);
        (input, run)
    }
}

// ---------------------------------------------------------------------------------------------
// Dự báo lịch ôn 30 ngày

/// Tải ôn 30 ngày của một kịch bản.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ScenarioLoad {
    #[serde(flatten)]
    pub scenario: Scenario,
    /// Lượt đã làm mỗi ngày.
    pub reviews: Vec<i64>,
    /// Phút cần mỗi ngày (nhu cầu), phút làm được trong ngân sách, thẻ tồn cuối ngày.
    pub required_minutes: Vec<f64>,
    pub completed_minutes: Vec<f64>,
    pub backlog: Vec<i64>,
    /// Phút cần trung bình và cao nhất mỗi ngày học.
    pub avg_minutes: f64,
    pub peak_minutes: f64,
    pub over_budget_days: i64,
    /// Thẻ tồn nhiều nhất và cuối 30 ngày.
    pub max_backlog: i64,
    pub end_backlog: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Forecast {
    pub recall: RecallRate,
    pub confidence: Confidence,
    pub ms_per_card: i64,
    pub minutes_per_day: i64,
    pub days_per_week: f64,
    pub new_per_day: [f64; 3],
    /// Ngày đầu của dãy (hôm nay).
    pub start: NaiveDate,
    /// Lịch đã biết: thẻ đang có ngày hẹn.
    pub known: Vec<i64>,
    pub scenarios: Vec<ScenarioLoad>,
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// Phút cần (nhu cầu) trung bình và cao nhất của các ngày học trong `[from, to)`.
fn study_stats(run: &SimRun, from: usize, to: usize) -> (f64, f64) {
    let days: Vec<f64> = run.required[from.min(run.required.len())..to.min(run.required.len())]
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
                required_minutes: run.required.iter().map(|m| round1(*m)).collect(),
                completed_minutes: run.minutes.iter().map(|m| round1(*m)).collect(),
                max_backlog: run.backlog.iter().copied().max().unwrap_or(0),
                end_backlog: run.backlog.last().copied().unwrap_or(0),
                backlog: run.backlog,
                reviews: run.reviews,
                avg_minutes: avg,
                peak_minutes: peak,
                over_budget_days: run.over_budget_days,
            }
        })
        .collect();
    Forecast {
        recall: b.recall.clone(),
        confidence: b.confidence.clone(),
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
    /// Thẻ tồn (đến hạn mà chưa kịp ôn) ở cuối mốc.
    pub backlog: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Accumulation {
    pub input: SimInput,
    pub checkpoints: Vec<Checkpoint>,
    pub over_budget_days: i64,
    /// Thẻ tồn nhiều nhất trong cả tầm mô phỏng.
    pub max_backlog: i64,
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
                backlog: run.backlog.get(d as usize - 1).copied().unwrap_or(0),
            }
        })
        .collect();
    let last = run.introduced.last().copied().unwrap_or([0; 3]);
    Accumulation {
        max_backlog: run.backlog.iter().copied().max().unwrap_or(0),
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
        plan[0] = w.clamp(0, MAX_SIM_WORDS) as f64;
    }
    let dpw = p
        .days_per_week
        .map_or(b.days_per_week, |d| d as f64)
        .clamp(1.0, 7.0);
    let horizon = *CHECKPOINTS.last().unwrap_or(&365);
    let mut input = b.input(minutes, plan, dpw, b.recall.rate, horizon);
    input.reshare = p.words.is_none();
    let run = b.run(&input);
    let mut input1 = input.clone();
    input1.new_per_day[0] += 1.0;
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
        intro_assumption(&b.intro),
        "Mỗi ngày chỉ làm trong ngân sách phút: thẻ đến hạn ôn trước (hạn sớm nhất trước), phần không kịp thành thẻ tồn, dồn sang ngày học sau và dễ quên hơn vì ôn trễ; mục mới chỉ học trong thời gian còn lại.".to_string(),
        "“Phút cần” là thời gian để làm hết việc đến hạn, có thể cao hơn ngân sách; “thẻ tồn” là phần chưa kịp làm.".to_string(),
        "Con số là lượng tiếp cận, không phải lượng đã thuộc.".to_string(),
    ];
    if dpw < 7.0 {
        assumptions.push(format!(
            "Học {} ngày mỗi tuần; thẻ đến hạn vào ngày nghỉ dồn sang ngày học kế tiếp.",
            days_text(dpw)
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
    /// Nhịp mỗi ngày học, có thể lẻ (0,5: hai ngày một mục).
    pub words_per_day: f64,
    pub grammar_per_day: f64,
    pub kanji_per_day: f64,
    /// Tích lũy sau một năm (đã chặn ở phần còn thiếu).
    pub words_year: i64,
    pub grammar_year: i64,
    pub kanji_year: i64,
    /// Phút cần trung bình mỗi ngày học ở tháng thứ ba và tháng thứ mười hai.
    pub minutes_month3: f64,
    pub minutes_month12: f64,
    pub peak_minutes: f64,
    pub over_budget_days: i64,
    /// Số ngày trong năm phải học ít mục mới hơn suất vì thẻ ôn chiếm giờ.
    pub squeezed_days: i64,
    /// Cơ cấu thời gian tháng đầu (phút làm được trung bình mỗi ngày học): ôn thẻ, học mới và bài đọc.
    pub review_minutes_month1: f64,
    pub reading_minutes: f64,
    pub new_minutes_month1: f64,
    /// Thẻ tồn nhiều nhất trong năm.
    pub max_backlog: i64,
    pub done_day: Option<i64>,
    pub current: bool,
    /// Nhãn do code đặt theo kết quả (giữ thói quen, mở rộng, cần theo dõi tải ôn…).
    pub label: String,
}

/// Mốc phút cho phương án khác nhịp hiện tại.
const OPTION_MINUTES: [i64; 8] = [10, 15, 20, 30, 45, 60, 90, 120];

/// Ba mức phút: nhịp hiện tại và hai mức kế tiếp lớn hơn. Không có phương án giảm phút: quá tải vì
/// thẻ tồn thì giữ phút và để thẻ ôn đi trước (bộ xếp đã tự bớt mục mới), giảm phút lúc đó còn làm thẻ
/// tồn nhiều hơn; thiếu thời gian thật thì sếp đổi số phút ở mục tiêu.
pub fn option_minutes(current: i64) -> [i64; 3] {
    let mut up = OPTION_MINUTES.iter().copied().filter(|m| *m > current);
    let a = up.next().unwrap_or(current + 30);
    [current, a, up.next().unwrap_or(a + 30)]
}

/// Cơ cấu thời gian (phút ôn thẻ, phút học mới) trung bình mỗi ngày học trong `days` ngày đầu, không tính
/// `reading` phút để dành cho bài đọc.
fn time_split(run: &SimRun, days: usize, reading: f64) -> (f64, f64) {
    let n = days.min(run.minutes.len());
    let study: Vec<usize> = (0..n).filter(|d| run.minutes[*d] > 0.0).collect();
    if study.is_empty() {
        return (0.0, 0.0);
    }
    let k = study.len() as f64;
    let new = study.iter().map(|d| run.new_minutes[*d]).sum::<f64>() / k;
    let all = study.iter().map(|d| run.minutes[*d]).sum::<f64>() / k;
    (round1((all - new - reading).max(0.0)), round1(new))
}

pub fn pace_options(b: &Basis) -> Vec<PaceOption> {
    let horizon = *CHECKPOINTS.last().unwrap_or(&365);
    option_minutes(b.goal.minutes_per_day)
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
            let reading = b.reading_ms(m) as f64 / 60_000.0;
            let (rev1, new1) = time_split(&run, FORECAST_DAYS as usize, reading);
            let label = if over > 7 {
                "Vượt ngân sách thời gian, cần theo dõi tải ôn".to_string()
            } else if i == 0 {
                "Giữ nhịp hiện tại, ưu tiên duy trì thói quen".to_string()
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
                squeezed_days: run.squeezed_days,
                review_minutes_month1: rev1,
                reading_minutes: round1(reading),
                new_minutes_month1: new1,
                max_backlog: run.backlog.iter().copied().max().unwrap_or(0),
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
    /// Con số hiển thị: phần trăm khi mẫu đủ lớn, tỉ số («2/2 mẫu») khi mẫu còn nhỏ (tỉ số nói thật
    /// hơn: 100% của hai mẫu dễ đọc thành «vận dụng tốt mọi thứ»), «Chưa đánh giá» khi chưa đo.
    pub value: String,
    /// Mẫu đo còn nhỏ: một dòng nói rõ là dữ liệu ban đầu (`None` khi đủ).
    pub early: Option<String>,
    /// Một dòng con số làm căn cứ.
    pub detail: String,
    /// Nó đo gì và không đo gì.
    pub scope: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Metrics {
    pub items: Vec<Measure>,
}

/// Dưới chừng này thẻ đã học, «Ghi nhớ» ghi là dữ liệu ban đầu.
pub const EARLY_CARDS: usize = 50;
/// Dưới chừng này mẫu ngữ pháp đang học, «Vận dụng» hiện tỉ số thay cho phần trăm.
pub const EARLY_PATTERNS: usize = 10;

fn percent_text(p: Option<i64>) -> String {
    p.map(|p| format!("{p}%"))
        .unwrap_or_else(|| "Chưa đánh giá".to_string())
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
    let cov_pct = pct(reached, total);
    let coverage = Measure {
        key: "coverage",
        label: "Độ phủ",
        percent: cov_pct,
        value: percent_text(cov_pct),
        early: None,
        detail: format!("{reached}/{total} từ và mẫu ngữ pháp trong phạm vi đã tiếp cận"),
        scope: "Đã gặp và bắt đầu học, chưa nói là đã nhớ.".to_string(),
    };
    // Ghi nhớ: xác suất còn nhớ (FSRS) trung bình của các thẻ đã học lúc này.
    let cards = live_cards(conn, now)?;
    let rs: Vec<f64> = cards.iter().filter_map(|c| c.retrievability(now)).collect();
    let ret_pct =
        (!rs.is_empty()).then(|| (rs.iter().sum::<f64>() * 100.0 / rs.len() as f64).round() as i64);
    let retention = Measure {
        key: "retention",
        label: "Ghi nhớ · phần đã đo",
        percent: ret_pct,
        value: percent_text(ret_pct),
        early: (!rs.is_empty() && rs.len() < EARLY_CARDS).then(|| {
            format!(
                "Dữ liệu ban đầu: mới ước trên {} thẻ, chưa nói về cả phạm vi học.",
                rs.len()
            )
        }),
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
    let app_pct = pct(applied.len(), grammar_ids.len());
    let few = grammar_ids.len() < EARLY_PATTERNS;
    let application = Measure {
        key: "application",
        label: "Vận dụng",
        percent: app_pct,
        value: if few && !grammar_ids.is_empty() {
            format!("{}/{} mẫu", applied.len(), grammar_ids.len())
        } else {
            percent_text(app_pct)
        },
        early: (few && !grammar_ids.is_empty()).then(|| {
            format!(
                "Chưa đủ dữ liệu đánh giá rộng: mới có {} mẫu ngữ pháp đang học.",
                grammar_ids.len()
            )
        }),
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
        value: percent_text(None),
        early: None,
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
            new_per_day: new.map(|n| n as f64),
            carry: [0.0; 3],
            reshare: false,
            remaining: [4000, 300, 800],
            intro_ms: [0; 3],
            days_per_week: 7.0,
            recall,
            first_day_new: None,
        }
    }

    /// Nhịp học thật: mới dùng app vài ngày mà nghỉ một hôm thì chỉ giảm 0,25 ngày mỗi tuần; hôm nay chưa
    /// học thì chưa tính là nghỉ; nghỉ đều thì nhịp giảm theo.
    #[test]
    fn one_missed_day_does_not_drop_the_pace_of_a_new_learner() {
        let d = |n: i64| NaiveDate::from_ymd_opt(2026, 12, 10).unwrap() + Duration::days(n);
        let studied: HashSet<NaiveDate> = (0..5).map(d).collect();
        // Học 10–14/12, nghỉ 15/12, sáng 16/12 chưa học.
        assert_eq!(days_per_week(&studied, d(0), d(6)), 6.75);
        // Nghỉ thêm cả tuần thì nhịp phải giảm.
        assert!(days_per_week(&studied, d(0), d(13)) < 6.0);
        // Đủ bốn tuần, học cách ngày.
        let half: HashSet<NaiveDate> = (0..40).filter(|n| n % 2 == 0).map(d).collect();
        assert_eq!(days_per_week(&half, d(0), d(40)), 3.5);
        assert_eq!(days_per_week(&HashSet::new(), d(0), d(60)), 1.0);
        assert_eq!(
            (days_text(7.0), days_text(6.75)),
            ("7".into(), "6,75".into())
        );
    }

    /// Forecast Engine: ngày học hết phạm vi lấy từ cùng mô phỏng với dự báo tích lũy, nên tải ôn đang
    /// có làm ngày hoàn thành lùi lại (bộ tính theo suất cũ không thấy tải ôn).
    #[test]
    fn the_completion_day_comes_from_the_same_simulation_and_sees_review_load() {
        let s = start();
        let mut inp = input([10, 0, 0], 20, 0.9, MAX_PLAN_DAYS);
        inp.remaining = [200, 0, 0];
        let light = simulate_until_done(&[], &inp, s);
        let done = light.done_day.expect("học hết trong tầm");
        assert_eq!(
            light.introduced.len() as i64,
            done + 1,
            "dừng ngay sau ngày học xong"
        );
        assert_eq!(light.reviews.len(), light.introduced.len());
        // Cùng đầu vào, tầm một năm: cùng ngày học xong (một bộ tính cho cả hai con số).
        let mut year = inp.clone();
        year.horizon_days = 365;
        assert_eq!(simulate(&[], &year, s).done_day, Some(done));
        // 400 thẻ cũ đến hạn chiếm thời gian: học xong muộn hơn.
        let cards: Vec<SimCard> = (0..400)
            .map(|_| {
                let mut c = SimCard::fresh(s - Duration::days(3));
                c.review(true, s - Duration::days(3));
                c
            })
            .collect();
        let heavy = simulate_until_done(&cards, &inp, s);
        assert!(heavy.done_day.expect("vẫn học hết") > done);
        // Suất của hôm nay chỉ là phần còn trống.
        inp.first_day_new = Some([3, 0, 0]);
        let today = simulate_until_done(&[], &inp, s);
        assert_eq!(today.introduced[0], [3, 0, 0]);
        assert_eq!(today.introduced[1], [13, 0, 0]);
    }

    #[test]
    fn work_over_the_budget_becomes_backlog_not_lost() {
        // 300 thẻ đến hạn cùng lúc, 10 phút một ngày (75 lượt, 8 giây mỗi lượt): không làm hết trong
        // một ngày, phần còn lại thành thẻ tồn và được làm ở những ngày sau.
        let s = start();
        let cards: Vec<SimCard> = (0..300)
            .map(|_| {
                let mut c = SimCard::fresh(s - Duration::days(30));
                c.review(true, s - Duration::days(30));
                c.review(true, s - Duration::days(29));
                c
            })
            .collect();
        let inp = input([0, 0, 0], 10, 0.9, 10);
        let run = simulate(&cards, &inp, s);
        assert!(
            run.minutes[0] <= 10.0 + 0.2,
            "phút làm được không quá ngân sách"
        );
        assert!(
            run.required[0] > 10.0,
            "phút cần vẫn tính cả phần không kịp"
        );
        assert!(run.backlog[0] > 0);
        assert!(
            run.backlog[1] < run.backlog[0],
            "thẻ tồn giảm dần khi được làm tiếp"
        );
        let done: i64 = run.reviews.iter().sum();
        assert!(
            done >= 300,
            "mọi thẻ tồn đều được làm trong tầm mô phỏng, có {done}"
        );
        assert!(run.over_budget_days >= 1);
        // Không có mục mới ngày còn thẻ tồn.
        assert_eq!(run.new_minutes[0], 0.0);
    }

    #[test]
    fn confidence_needs_days_spaced_reviews_and_measured_recall() {
        let r = |observed| RecallRate {
            rate: 0.9,
            answers: 100,
            observed,
        };
        assert_eq!(confidence(&r(true), 20, 40).level, "personal");
        assert_eq!(confidence(&r(false), 20, 40).level, "initial");
        assert_eq!(confidence(&r(true), 10, 40).level, "initial");
        assert_eq!(confidence(&r(true), 20, 5).level, "initial");
    }

    #[test]
    fn study_days_spread_over_the_week() {
        let count = |k| (0..7).filter(|d| is_study_day(*d, k)).count();
        assert_eq!(count(7.0), 7);
        assert_eq!(count(6.0), 6);
        assert_eq!(count(3.0), 3);
        assert_eq!(count(1.0), 1);
        assert_eq!((0..28).filter(|d| is_study_day(*d, 5.0)).count(), 20);
        // Nhịp lẻ: 6,75 ngày mỗi tuần là 27 ngày trong bốn tuần.
        assert_eq!((0..28).filter(|d| is_study_day(*d, 6.75)).count(), 27);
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
    fn intro_time_counts_in_the_day_and_squeezes_new_items() {
        // 10 phút, 10 từ mỗi ngày: không có phần giới thiệu thì vừa (10 × 2 thẻ × 4 lượt × 8 giây = 640 giây);
        // mỗi từ thêm 30 giây giới thiệu thì quá ngân sách, số từ phải bớt và phút làm có cả phần giảng.
        let plain = simulate(&[], &input([10, 0, 0], 11, 0.9, 1), start());
        assert_eq!(plain.introduced[0], [10, 0, 0]);
        let mut with = input([10, 0, 0], 11, 0.9, 1);
        with.intro_ms = [30_000, 0, 0];
        let run = simulate(&[], &with, start());
        assert!(run.introduced[0][0] < 10, "{:?}", run.introduced[0]);
        assert_eq!(run.squeezed_days, 1);
        let intro_min = run.introduced[0][0] as f64 * 0.5;
        assert!(
            run.new_minutes[0] >= intro_min,
            "{} ≥ {intro_min}",
            run.new_minutes[0]
        );
    }

    #[test]
    fn intro_assumption_says_where_the_numbers_come_from() {
        let text = intro_assumption(&memory::IntroCost::DEFAULT);
        assert!(text.contains("một mẫu ngữ pháp khoảng 60 giây"), "{text}");
        assert!(text.contains("giả định ban đầu"), "{text}");
        let measured = memory::IntroCost {
            ms: [12_000, 80_000, 20_000],
            factor: [0.8, 1.33, 0.8],
            samples: [9, 9, 9],
            weight: [0.31, 0.31, 0.31],
        };
        let text = intro_assumption(&measured);
        assert!(
            text.contains("trộn 31% thời gian sếp xem thật qua 9 lần"),
            "{text}"
        );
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
    fn a_short_day_carries_the_fraction_instead_of_dropping_the_item() {
        // Suất [3, 1, 2] mỗi ngày mà giờ chỉ đủ một phần: ngữ pháp (một mục mỗi ngày) từng mất trắng mọi
        // ngày thiếu giờ. Nay ba loại giảm cùng tỉ lệ.
        let run = simulate(&[], &input([3, 1, 2], 8, 0.92, 365), start());
        assert!(run.squeezed_days > 100, "{}", run.squeezed_days);
        let [w, g, k] = run.introduced[364].map(|n| n as f64);
        let share = |n: f64, per_day: f64| n / (per_day * 365.0);
        let (w, g, k) = (share(w, 3.0), share(g, 1.0), share(k, 2.0));
        assert!((w - g).abs() < 0.05 && (k - g).abs() < 0.05, "{w} {g} {k}");
        // Vẫn giữ trong ngân sách và không ngày nào vượt suất.
        for d in 1..365 {
            for (i, cap) in [3, 1, 2].into_iter().enumerate() {
                assert!(run.introduced[d][i] - run.introduced[d - 1][i] <= cap);
            }
        }
        assert!(run.over_budget_days < 20, "{}", run.over_budget_days);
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
        i.days_per_week = 3.0;
        let run = simulate(&[], &i, start());
        for d in 0..28 {
            if !is_study_day(d, 3.0) {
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
        assert_eq!(option_minutes(20), [20, 30, 45]);
        assert_eq!(option_minutes(25), [25, 30, 45]);
        assert_eq!(option_minutes(120), [120, 150, 180]);
        assert_eq!(option_minutes(90), [90, 120, 150]);
    }
}
