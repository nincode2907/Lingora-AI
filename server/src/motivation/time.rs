//! Thời gian học theo ngày (Mốc 5): cộng `response_ms` của mọi lượt trả lời (thẻ ôn, câu dò, câu bài
//! dò đầu vào, câu bài đọc), mỗi câu tính tối đa 60 giây như tổng kết buổi 5 phút; câu bài đọc tính
//! thời gian riêng của câu ([`reading::question_times`]). Ngày theo giờ địa phương. Thời gian từng
//! ngày và tổng tích luỹ dùng chung một nguồn ([`ms_by_day`]).

use std::collections::BTreeMap;

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::Connection;

use crate::assessment::{placement, reading};
use crate::memory::{self, MAX_COUNTED_MS};
use crate::planner::{self, probe};

/// Mili giây học (đã giới hạn mỗi câu) theo ngày địa phương, của mọi lượt trả lời có
/// `start <= lúc trả lời < end`. Ngày không học thì không có trong bảng.
fn ms_by_day(
    conn: &Connection,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<BTreeMap<NaiveDate, i64>> {
    let mut ms: BTreeMap<NaiveDate, i64> = BTreeMap::new();
    let mut add = |at: DateTime<Utc>, v: i64| {
        if at >= start && at < end {
            *ms.entry(planner::local_day(at)).or_default() += v.clamp(0, MAX_COUNTED_MS);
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
    Ok(ms)
}

fn seconds_of_ms(ms: i64) -> i64 {
    (ms + 999) / 1000
}

/// Số giây học của từng ngày trong khoảng [from, to] (ngày không học thì 0).
pub fn seconds_by_day(
    conn: &Connection,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<BTreeMap<NaiveDate, i64>> {
    let mut out: BTreeMap<NaiveDate, i64> = BTreeMap::new();
    let mut d = from;
    while d <= to {
        out.insert(d, 0);
        d += Duration::days(1);
    }
    if from > to {
        return Ok(out);
    }
    let start = planner::day_start_utc(from);
    let end = planner::day_start_utc(to + Duration::days(1));
    for (day, ms) in ms_by_day(conn, start, end)? {
        if let Some(slot) = out.get_mut(&day) {
            *slot = seconds_of_ms(ms);
        }
    }
    Ok(out)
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
