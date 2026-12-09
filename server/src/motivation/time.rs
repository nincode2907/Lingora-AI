//! Thời gian học theo ngày (Mốc 5): cộng `response_ms` của mọi lượt trả lời (thẻ ôn, câu dò, câu bài
//! đọc, câu bài dò đầu vào), mỗi câu tính tối đa 60 giây như tổng kết buổi 5 phút. Ngày theo giờ địa
//! phương.

use std::collections::BTreeMap;

use anyhow::Result;
use chrono::{Duration, NaiveDate};
use rusqlite::Connection;

use crate::assessment::{placement, reading};
use crate::memory::{self, MAX_COUNTED_MS};
use crate::planner::{self, probe};

fn counted(ms: i64) -> i64 {
    ms.clamp(0, MAX_COUNTED_MS)
}

/// Số giây học của từng ngày trong khoảng [from, to] (ngày không học thì 0).
pub fn seconds_by_day(
    conn: &Connection,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<BTreeMap<NaiveDate, i64>> {
    let mut ms: BTreeMap<NaiveDate, i64> = BTreeMap::new();
    let mut d = from;
    while d <= to {
        ms.insert(d, 0);
        d += Duration::days(1);
    }
    if from > to {
        return Ok(ms);
    }
    let start = planner::day_start_utc(from);
    let end = planner::day_start_utc(to + Duration::days(1));
    let mut add = |at, v: i64| {
        let day = planner::local_day(at);
        if let Some(slot) = ms.get_mut(&day) {
            *slot += counted(v);
        }
    };
    for a in memory::answers_between(conn, start, end)? {
        add(a.answered_at, a.response_ms);
    }
    for (at, v) in reading::answer_times(conn, start, end)? {
        add(at, v);
    }
    for (at, v, _) in probe::answer_times(conn, start)? {
        if at < end {
            add(at, v);
        }
    }
    for (at, v) in placement::answer_times(conn, start)? {
        if at < end {
            add(at, v);
        }
    }
    Ok(ms.into_iter().map(|(d, v)| (d, (v + 999) / 1000)).collect())
}

/// Số giây học trong một ngày.
pub fn seconds_on(conn: &Connection, day: NaiveDate) -> Result<i64> {
    Ok(seconds_by_day(conn, day, day)?.get(&day).copied().unwrap_or(0))
}

/// Số phút, làm tròn lên (có học thì ít nhất 1 phút).
pub fn minutes_of(seconds: i64) -> i64 {
    (seconds.max(0) + 59) / 60
}
