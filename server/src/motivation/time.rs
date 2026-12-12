//! Thời gian học theo ngày (Mốc 5): cộng `response_ms` của mọi lượt trả lời (thẻ ôn, câu dò, câu bài
//! dò đầu vào, câu bài đọc), mỗi câu tính tối đa 60 giây như tổng kết buổi 5 phút; câu bài đọc tính
//! thời gian riêng của câu ([`reading::question_times`]). Ngày theo giờ địa phương. Thời gian từng
//! ngày và tổng tích luỹ dùng chung một nguồn ([`ms_by_day`]). Thời gian xem trang “Kiến thức mới”
//! (giới thiệu mục trước khi hỏi) và luyện có hướng dẫn (C4) cũng là thời gian học, nhưng không phải
//! lượt trả lời.

use std::collections::BTreeMap;

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::Connection;

use crate::assessment::{placement, reading};
use crate::memory::{self, MAX_COUNTED_MS};
use crate::planner::{self, probe};

/// Thời gian và số câu của một ngày.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DayActivity {
    /// Mili giây học (đã giới hạn mỗi câu).
    pub ms: i64,
    /// Số lượt trả lời (thẻ ôn, câu dò, bài dò, câu bài đọc).
    pub answers: i64,
}

impl DayActivity {
    pub fn seconds(&self) -> i64 {
        seconds_of_ms(self.ms)
    }

    /// Ngày có học: bất kỳ lượt trả lời hay thời gian nào, dù chỉ một lượt.
    pub fn studied(&self) -> bool {
        self.answers > 0 || self.ms > 0
    }
}

/// Mili giây học (đã giới hạn mỗi câu) và số lượt theo ngày địa phương, của mọi lượt trả lời có
/// `start <= lúc trả lời < end`. Ngày không học thì không có trong bảng.
fn activity_map(
    conn: &Connection,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<BTreeMap<NaiveDate, DayActivity>> {
    let mut out: BTreeMap<NaiveDate, DayActivity> = BTreeMap::new();
    let mut add = |at: DateTime<Utc>, v: i64| {
        if at >= start && at < end {
            let e = out.entry(planner::local_day(at)).or_default();
            e.ms += v.clamp(0, MAX_COUNTED_MS);
            e.answers += 1;
        }
    };
    for a in memory::answers_between(conn, start, end)? {
        add(a.answered_at, a.response_ms);
    }
    for (at, v) in reading::question_times(conn, start, end)? {
        add(at, v);
    }
    for (at, v, _) in probe::answer_times(conn, start)? {
        add(at, v);
    }
    for (at, v) in placement::answer_times(conn, start)? {
        add(at, v);
    }
    // C4: luyện có hướng dẫn là thời gian học, không phải lượt trả lời của thẻ.
    for (at, v) in planner::guided::times_between(conn, start, end)? {
        out.entry(planner::local_day(at)).or_default().ms += v.clamp(0, MAX_COUNTED_MS);
    }
    for (at, v) in memory::intros_between(conn, start, end)? {
        if at >= start && at < end {
            out.entry(planner::local_day(at)).or_default().ms += v.clamp(0, memory::MAX_INTRO_MS);
        }
    }
    Ok(out)
}

fn ms_by_day(
    conn: &Connection,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<BTreeMap<NaiveDate, i64>> {
    Ok(activity_map(conn, start, end)?
        .into_iter()
        .map(|(d, a)| (d, a.ms))
        .collect())
}

fn seconds_of_ms(ms: i64) -> i64 {
    (ms + 999) / 1000
}

/// Thời gian và số lượt của từng ngày trong khoảng [from, to] (ngày không học thì mặc định 0).
pub fn activity_by_day(
    conn: &Connection,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<BTreeMap<NaiveDate, DayActivity>> {
    let mut out: BTreeMap<NaiveDate, DayActivity> = BTreeMap::new();
    let mut d = from;
    while d <= to {
        out.insert(d, DayActivity::default());
        d += Duration::days(1);
    }
    if from > to {
        return Ok(out);
    }
    let start = planner::day_start_utc(from);
    let end = planner::day_start_utc(to + Duration::days(1));
    for (day, a) in activity_map(conn, start, end)? {
        if let Some(slot) = out.get_mut(&day) {
            *slot = a;
        }
    }
    Ok(out)
}

/// Các ngày có học (bất kỳ lượt nào) từ đầu tới hết `today`, theo thứ tự.
pub fn studied_days(conn: &Connection, today: NaiveDate) -> Result<Vec<NaiveDate>> {
    let end = planner::day_start_utc(today + Duration::days(1));
    Ok(activity_map(conn, DateTime::<Utc>::default(), end)?
        .into_iter()
        .filter(|(_, a)| a.studied())
        .map(|(d, _)| d)
        .collect())
}

/// Số giây học của từng ngày trong khoảng [from, to] (ngày không học thì 0).
pub fn seconds_by_day(
    conn: &Connection,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<BTreeMap<NaiveDate, i64>> {
    Ok(activity_by_day(conn, from, to)?
        .into_iter()
        .map(|(d, a)| (d, a.seconds()))
        .collect())
}

/// Tổng số giây học tích luỹ tới hết ngày `today`: tổng số giây của từng ngày (cùng cách tính với
/// [`seconds_by_day`], gồm cả bài đọc, câu dò và bài dò).
pub fn total_seconds(conn: &Connection, today: NaiveDate) -> Result<i64> {
    let end = planner::day_start_utc(today + Duration::days(1));
    // `DateTime::<Utc>::default()` là 01/01/1970: lấy mọi lượt.
    Ok(ms_by_day(conn, DateTime::<Utc>::default(), end)?
        .values()
        .map(|ms| seconds_of_ms(*ms))
        .sum())
}

/// Số giây học trong một ngày.
pub fn seconds_on(conn: &Connection, day: NaiveDate) -> Result<i64> {
    Ok(seconds_by_day(conn, day, day)?
        .get(&day)
        .copied()
        .unwrap_or(0))
}

/// Số phút, làm tròn lên (có học thì ít nhất 1 phút).
pub fn minutes_of(seconds: i64) -> i64 {
    (seconds.max(0) + 59) / 60
}
