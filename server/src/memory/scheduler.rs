//! Lớp nối với thư viện `rs-fsrs`. Mọi chỗ dùng kiểu của `rs-fsrs` nằm trong tệp này,
//! để khi thư viện đổi API thì chỉ phải sửa một nơi.

use anyhow::{anyhow, Result};
use chrono::{DateTime, Utc};
use rs_fsrs::{Card, Parameters, Rating, State, FSRS};

use super::{CardRow, Grade};

/// Lịch mới của một thẻ sau một lượt trả lời.
#[derive(Debug, Clone)]
pub struct Scheduled {
    pub due: DateTime<Utc>,
    pub stability: f64,
    pub difficulty: f64,
    pub elapsed_days: i64,
    pub scheduled_days: i64,
    pub reps: i64,
    pub lapses: i64,
    pub state: &'static str,
    pub last_review: DateTime<Utc>,
}

pub fn schedule(stored: &CardRow, grade: Grade, now: DateTime<Utc>) -> Result<Scheduled> {
    let fsrs = FSRS::new(Parameters::default());
    let rating = to_rating(grade);
    let mut card = to_fsrs(stored, now);
    // `rs-fsrs` đếm ngày đã qua bằng số lần đủ 24 giờ: thẻ hẹn 1 ngày ôn sau 23 giờ thành «0 ngày»,
    // độ ổn định không tăng và thẻ bị hỏi lại mỗi ngày. Thẻ gom lên đầu ngày được tính như ôn đúng hạn.
    if stored.gathered(now) {
        card.last_review -= stored.due - now;
    }
    let record_log = fsrs.repeat(card, now);
    let next: Card = record_log
        .get(&rating)
        .map(|info| info.card.clone())
        .ok_or_else(|| anyhow!("rs-fsrs không trả lịch cho mức {}", grade.value()))?;
    Ok(Scheduled {
        due: next.due,
        stability: next.stability,
        difficulty: next.difficulty,
        elapsed_days: to_i64(next.elapsed_days),
        scheduled_days: to_i64(next.scheduled_days),
        reps: to_i64(next.reps),
        lapses: to_i64(next.lapses),
        state: state_str(&next.state),
        last_review: now,
    })
}

/// Hằng số đường cong quên của FSRS (bản 4.5 trở đi, cũng là bản `rs-fsrs` 1.x dùng):
/// R(t) = (1 + FACTOR · t / S) ^ DECAY, với t là số ngày từ lần ôn gần nhất, S là độ ổn định.
const DECAY: f64 = -0.5;
const FACTOR: f64 = 19.0 / 81.0;

/// Xác suất còn nhớ lúc `now`; thẻ mới (chưa ôn lần nào) trả `None`.
pub fn retrievability(c: &CardRow, now: DateTime<Utc>) -> Option<f64> {
    if c.state == "new" || c.stability <= 0.0 {
        return None;
    }
    let last = c.last_review?;
    let days = ((now - last).num_milliseconds().max(0) as f64) / 86_400_000.0;
    Some(
        (1.0 + FACTOR * days / c.stability)
            .powf(DECAY)
            .clamp(0.0, 1.0),
    )
}

fn to_rating(grade: Grade) -> Rating {
    match grade {
        Grade::Again => Rating::Again,
        Grade::Hard => Rating::Hard,
        Grade::Good => Rating::Good,
        Grade::Easy => Rating::Easy,
    }
}

fn parse_state(s: &str) -> State {
    match s {
        "learning" => State::Learning,
        "review" => State::Review,
        "relearning" => State::Relearning,
        _ => State::New,
    }
}

fn state_str(s: &State) -> &'static str {
    match s {
        State::New => "new",
        State::Learning => "learning",
        State::Review => "review",
        State::Relearning => "relearning",
    }
}

/// Dựng lại thẻ `rs-fsrs` từ các cột đã lưu. Thẻ mới dùng thẻ trắng của thư viện.
fn to_fsrs(c: &CardRow, now: DateTime<Utc>) -> Card {
    let mut card = Card::new();
    card.due = c.due;
    if c.state == "new" {
        return card;
    }
    card.stability = c.stability;
    card.difficulty = c.difficulty;
    card.elapsed_days = from_i64(c.elapsed_days);
    card.scheduled_days = from_i64(c.scheduled_days);
    card.reps = from_i64(c.reps);
    card.lapses = from_i64(c.lapses);
    card.state = parse_state(&c.state);
    card.last_review = c.last_review.unwrap_or(now);
    card
}

// Kiểu số nguyên của các trường trong `rs-fsrs` có thể khác nhau giữa các bản (i32, i64, u32...);
// hai hàm dưới đổi qua lại với i64 mà không phụ thuộc kiểu cụ thể.

fn to_i64<T: TryInto<i64>>(v: T) -> i64 {
    v.try_into().unwrap_or(i64::MAX)
}

fn from_i64<T: TryFrom<i64> + Default>(v: i64) -> T {
    T::try_from(v).unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------
// Thẻ mô phỏng (dự báo lịch ôn): cùng bộ lịch FSRS với thẻ thật, chỉ chạy trong bộ nhớ.

/// Một thẻ trong phép mô phỏng lịch ôn. Giữ kiểu của `rs-fsrs` bên trong tệp này.
#[derive(Debug, Clone)]
pub struct SimCard(Card, u64);

impl SimCard {
    /// Thẻ mới (chưa ôn lần nào).
    pub fn fresh(now: DateTime<Utc>) -> Self {
        let mut c = Card::new();
        c.due = now;
        SimCard(c, 0)
    }

    /// Thẻ thật đang có lịch.
    pub fn from_row(row: &CardRow, now: DateTime<Utc>) -> Self {
        SimCard(to_fsrs(row, now), row.id as u64)
    }

    /// Hạt giống số ngẫu nhiên của thẻ thật (id thẻ), để kết quả mô phỏng không phụ thuộc thứ tự thẻ.
    pub fn seed(&self) -> u64 {
        self.1
    }

    pub fn due(&self) -> DateTime<Utc> {
        self.0.due
    }

    /// Hệ số nhớ khi ôn trễ: xác suất còn nhớ lúc `now` chia cho lúc đến hạn (1 khi ôn đúng hạn hoặc
    /// thẻ chưa có độ ổn định). Thẻ tồn càng lâu càng dễ quên.
    pub fn overdue_factor(&self, now: DateTime<Utc>) -> f64 {
        let c = &self.0;
        if c.stability <= 0.0 || now <= c.due {
            return 1.0;
        }
        let r = |t: DateTime<Utc>| {
            let days = ((t - c.last_review).num_milliseconds().max(0) as f64) / 86_400_000.0;
            (1.0 + FACTOR * days / c.stability).powf(DECAY)
        };
        let at_due = r(c.due);
        if at_due <= 0.0 {
            return 1.0;
        }
        (r(now) / at_due).clamp(0.0, 1.0)
    }

    /// Ôn một lượt lúc `now`: nhớ được thì «Được», không thì «Quên». Trả hạn mới.
    pub fn review(&mut self, recalled: bool, now: DateTime<Utc>) -> DateTime<Utc> {
        let fsrs = FSRS::new(Parameters::default());
        let rating = if recalled {
            Rating::Good
        } else {
            Rating::Again
        };
        // `next` chỉ tính đúng mức cần (cùng kết quả với `repeat(..).get(rating)`, vì `repeat` gọi
        // `review` cho từng mức): mô phỏng nhiều năm của Lộ trình gọi hàm này hàng trăm nghìn lần.
        self.0 = fsrs.next(self.0.clone(), now, rating).card;
        self.0.due
    }
}
