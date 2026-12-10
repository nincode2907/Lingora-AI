//! Tiến bộ (Mốc 5): ba thẻ Hôm nay / 7 ngày / 30 ngày, đường «kiến thức ghi nhớ ổn định» theo ngày, tiến bộ từng tuần
//! và so với hôm qua. Toàn bộ do app tính từ nhật ký trả lời; không có điểm hay cấp.
//!
//! «Ghi nhớ ổn định» (mã `solid`): mọi thẻ kỹ năng chính của mục có lịch ôn giãn từ 7 ngày (dựng lại từ nhật ký nên tính được
//! cho bất kỳ ngày nào trong quá khứ).

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use rusqlite::Connection;
use serde::Serialize;

use super::time;
use crate::assessment::reading;
use crate::content;
use crate::db;
use crate::memory::{self, CardHistory};
use crate::planner;
use crate::profile::goal;

/// Số tuần hiện trong danh sách tiến bộ tuần.
pub const WEEKS_SHOWN: i64 = 8;
/// Số ngày của đường «mục vững».
pub const TIMELINE_DAYS: i64 = 30;

/// Thứ Hai của tuần chứa `day`.
pub fn monday(day: NaiveDate) -> NaiveDate {
    day - Duration::days(i64::from(day.weekday().num_days_from_monday()))
}

/// Lịch sử thẻ kỹ năng chính, gom theo mục.
pub struct SolidIndex {
    by_item: HashMap<i64, Vec<CardHistory>>,
    need: HashMap<i64, usize>,
}

impl SolidIndex {
    pub fn load(conn: &Connection) -> Result<Self> {
        let kinds = content::item_kinds(conn)?;
        let mut by_item: HashMap<i64, Vec<CardHistory>> = HashMap::new();
        let mut need = HashMap::new();
        // Câu dò sai đưa các thẻ đã học của mục về đến hạn ngay (`memory::lapse_card`) mà không ghi
        // nhật ký ôn: thêm mốc đó (khoảng 0 ngày) vào lịch sử thẻ để số «vững» khớp thẻ hiện tại; lịch
        // sử trước mốc giữ nguyên.
        let mut lapses: HashMap<i64, Vec<DateTime<Utc>>> = HashMap::new();
        for (item, correct, at) in planner::probe::results(conn)? {
            if !correct {
                lapses.entry(item).or_default().push(db::parse_ts(&at)?);
            }
        }
        for mut h in memory::card_histories(conn)? {
            let Some(kind) = kinds.get(&h.item_id) else {
                continue;
            };
            if let Some(times) = lapses.get(&h.item_id) {
                for t in times {
                    if h.points.first().is_some_and(|(at, _)| at <= t) {
                        h.points.push((*t, 0));
                    }
                }
                h.points.sort_by_key(|(at, _)| *at);
            }
            let main = goal::main_skills(kind);
            if !main.iter().any(|s| s.as_str() == h.skill) {
                continue;
            }
            need.insert(h.item_id, main.len());
            by_item.entry(h.item_id).or_default().push(h);
        }
        Ok(SolidIndex { by_item, need })
    }

    /// Mục ghi nhớ ổn định vào lúc `t`.
    pub fn solid_at(&self, t: DateTime<Utc>) -> HashSet<i64> {
        self.by_item
            .iter()
            .filter(|(id, cards)| {
                cards.len() >= self.need.get(id).copied().unwrap_or(usize::MAX)
                    && cards.iter().all(|c| c.solid_at(t))
            })
            .map(|(id, _)| *id)
            .collect()
    }

    /// Số mục thành ghi nhớ ổn định trong khoảng (start, end].
    pub fn gained(&self, start: DateTime<Utc>, end: DateTime<Utc>) -> i64 {
        let before = self.solid_at(start);
        self.solid_at(end).difference(&before).count() as i64
    }
}

/// Số liệu của một khoảng ngày.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Period {
    pub key: String,
    pub label: String,
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub seconds: i64,
    pub minutes: i64,
    /// Số ngày có học.
    pub days_studied: i64,
    pub answers: i64,
    /// Mục lần đầu được học trong khoảng.
    pub new_items: i64,
    /// Mục thành ghi nhớ ổn định trong khoảng.
    pub solid_gained: i64,
    /// Tỷ lệ nhớ được ở các lượt ôn lại (không tính lượt đầu của thẻ mới); `None` khi chưa có lượt.
    pub recall_percent: Option<i64>,
    pub reviews: i64,
    pub reading_attempts: i64,
    pub reading_percent: Option<i64>,
}

fn period(
    conn: &Connection,
    idx: &SolidIndex,
    first: &HashMap<i64, DateTime<Utc>>,
    key: &str,
    label: &str,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Period> {
    let start = planner::day_start_utc(from);
    let end = planner::day_start_utc(to + Duration::days(1));
    let secs = time::seconds_by_day(conn, from, to)?;
    let seconds: i64 = secs.values().sum();
    let days_studied = secs.values().filter(|s| **s > 0).count() as i64;
    let answers = memory::answers_between(conn, start, end)?;
    let reviews: Vec<_> = answers.iter().filter(|a| a.state_before != "new").collect();
    let recalled = reviews.iter().filter(|a| a.rating >= 3).count() as i64;
    let recall_percent = (!reviews.is_empty()).then(|| recalled * 100 / reviews.len() as i64);
    let new_items = first.values().filter(|t| **t >= start && **t < end).count() as i64;
    let r = reading::tally_between_days(conn, from, to)?;
    Ok(Period {
        key: key.into(),
        label: label.into(),
        from,
        to,
        seconds,
        minutes: time::minutes_of(seconds),
        days_studied,
        answers: answers.len() as i64,
        new_items,
        solid_gained: idx.gained(start, end),
        recall_percent,
        reviews: reviews.len() as i64,
        reading_attempts: r.attempts,
        reading_percent: (r.total > 0).then(|| r.correct * 100 / r.total),
    })
}

/// Số liệu một tuần (thứ Hai `week` tới Chủ nhật), dùng cho lần rà lộ trình.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WeekStats {
    pub week_start: NaiveDate,
    pub seconds: i64,
    pub minutes: i64,
    pub days_studied: i64,
    pub new_items: i64,
    pub solid_gained: i64,
    pub recall_percent: Option<i64>,
    pub answers: i64,
}

impl From<Period> for WeekStats {
    fn from(p: Period) -> Self {
        WeekStats {
            week_start: p.from,
            seconds: p.seconds,
            minutes: p.minutes,
            days_studied: p.days_studied,
            new_items: p.new_items,
            solid_gained: p.solid_gained,
            recall_percent: p.recall_percent,
            answers: p.answers,
        }
    }
}

pub fn week_stats(conn: &Connection, week: NaiveDate) -> Result<WeekStats> {
    let idx = SolidIndex::load(conn)?;
    let first = memory::first_answer_by_item(conn)?;
    let p = period(
        conn,
        &idx,
        &first,
        "week",
        "Tuần",
        week,
        week + Duration::days(6),
    )?;
    Ok(p.into())
}

/// Một điểm của đường «ghi nhớ ổn định».
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SolidPoint {
    pub day: NaiveDate,
    pub solid: i64,
}

/// So với hôm qua: chỉ nêu số liệu, không khen chê.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VsYesterday {
    pub today_minutes: i64,
    pub yesterday_minutes: i64,
    pub today_answers: i64,
    pub yesterday_answers: i64,
    pub today_new: i64,
    pub yesterday_new: i64,
    pub text: String,
}

pub fn vs_yesterday(conn: &Connection, today: NaiveDate) -> Result<VsYesterday> {
    let yesterday = today - Duration::days(1);
    let secs = time::seconds_by_day(conn, yesterday, today)?;
    let first = memory::first_answer_by_item(conn)?;
    let count = |d: NaiveDate| -> Result<(i64, i64)> {
        let s = planner::day_start_utc(d);
        let e = planner::day_start_utc(d + Duration::days(1));
        let n = memory::answers_between(conn, s, e)?.len() as i64;
        let new = first.values().filter(|t| **t >= s && **t < e).count() as i64;
        Ok((n, new))
    };
    let (ta, tn) = count(today)?;
    let (ya, yn) = count(yesterday)?;
    let tm = time::minutes_of(secs.get(&today).copied().unwrap_or(0));
    let ym = time::minutes_of(secs.get(&yesterday).copied().unwrap_or(0));
    let text = if ym == 0 && ya == 0 {
        format!("Hôm nay {tm} phút, {ta} câu. Hôm qua chưa học.")
    } else {
        format!("Hôm nay {tm} phút, {ta} câu, {tn} mục mới · hôm qua {ym} phút, {ya} câu, {yn} mục mới.")
    };
    Ok(VsYesterday {
        today_minutes: tm,
        yesterday_minutes: ym,
        today_answers: ta,
        yesterday_answers: ya,
        today_new: tn,
        yesterday_new: yn,
        text,
    })
}

/// Màn hình tiến bộ (phần số liệu; lịch, thành tựu và bằng chứng ghép ở HTTP).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Progress {
    /// Ba thẻ: Hôm nay, 7 ngày, 30 ngày.
    pub tabs: Vec<Period>,
    /// Các tuần gần nhất, mới trước.
    pub weeks: Vec<Period>,
    pub timeline: Vec<SolidPoint>,
    pub solid_now: i64,
    pub total_minutes: i64,
    /// Số buổi học đã hoàn thành (có kết thúc và có ít nhất một câu trả lời).
    pub sessions: i64,
    /// Số buổi đã mở, kể cả buổi bỏ dở.
    pub sessions_started: i64,
    pub vs_yesterday: VsYesterday,
}

pub fn progress(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<Progress> {
    let idx = SolidIndex::load(conn)?;
    let first = memory::first_answer_by_item(conn)?;
    let tabs = vec![
        period(conn, &idx, &first, "today", "Hôm nay", today, today)?,
        period(
            conn,
            &idx,
            &first,
            "7d",
            "7 ngày",
            today - Duration::days(6),
            today,
        )?,
        period(
            conn,
            &idx,
            &first,
            "30d",
            "30 ngày",
            today - Duration::days(29),
            today,
        )?,
    ];
    let this_week = monday(today);
    let mut weeks = Vec::new();
    for i in 0..WEEKS_SHOWN {
        let w = this_week - Duration::days(7 * i);
        let label = if i == 0 {
            "Tuần này".to_string()
        } else {
            format!("Tuần {}", w.format("%d/%m"))
        };
        let p = period(
            conn,
            &idx,
            &first,
            "week",
            &label,
            w,
            (w + Duration::days(6)).min(today),
        )?;
        weeks.push(p);
    }
    // Bỏ các tuần cũ chưa có gì ở cuối danh sách.
    while weeks.len() > 1
        && weeks
            .last()
            .is_some_and(|p| p.answers == 0 && p.seconds == 0)
    {
        weeks.pop();
    }
    let mut timeline = Vec::new();
    for i in (0..TIMELINE_DAYS).rev() {
        let d = today - Duration::days(i);
        let end = planner::day_start_utc(d + Duration::days(1)).min(now);
        timeline.push(SolidPoint {
            day: d,
            solid: idx.solid_at(end).len() as i64,
        });
    }
    let solid_now = idx.solid_at(now).len() as i64;
    // Cùng nguồn với thời gian từng ngày (gồm bài đọc, câu dò, bài dò).
    let total_seconds = time::total_seconds(conn, today)?;
    Ok(Progress {
        tabs,
        weeks,
        timeline,
        solid_now,
        total_minutes: time::minutes_of(total_seconds),
        sessions: super::sessions_completed(conn)?,
        sessions_started: super::sessions_started(conn)?,
        vs_yesterday: vs_yesterday(conn, today)?,
    })
}
