//! Lịch ô màu, độ đều đặn và chuỗi ngày học (Mốc 5).
//!
//! Mỗi lượt học ghi mức cao nhất của ngày vào `day_status` (chỉ nâng lên, không hạ): «giữ nhịp» (xong
//! một buổi 5 phút), «có học» (luật chuỗi: ôn xong thẻ đến hạn), «đạt mục tiêu», «học thêm» (đã đạt mục
//! tiêu rồi làm thêm từ [`EXTRA_ANSWERS`] câu).
//!
//! Chuỗi ngày: một ngày được tính khi «có học» (luật cũ, sếp chưa đổi). Mỗi tuần (thứ Hai – Chủ nhật)
//! có một ngày nghỉ không làm đứt chuỗi; ngày nghỉ không cộng dồn sang tuần sau. Hôm nay chưa học
//! không làm đứt chuỗi. Ngày chỉ «giữ nhịp» vẫn tô màu riêng trên lịch.

use std::collections::{BTreeMap, HashSet};

use anyhow::Result;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use super::time;
use crate::db;
use crate::memory;
use crate::planner::{self, today as planner_today};

/// Ngày chỉ «giữ nhịp» (xong buổi 5 phút mà chưa ôn xong thẻ đến hạn) có giữ chuỗi không. Sếp chưa
/// quyết nên giữ luật cũ: không.
pub const RHYTHM_KEEPS_STREAK: bool = false;
/// Số câu làm thêm sau khi đạt mục tiêu để tính «học thêm».
pub const EXTRA_ANSWERS: i64 = 5;
/// Cửa sổ của độ đều đặn.
pub const REGULARITY_DAYS: i64 = 28;

pub const LEVEL_NONE: &str = "none";
pub const LEVEL_RHYTHM: &str = "rhythm";
pub const LEVEL_STUDIED: &str = "studied";
pub const LEVEL_GOAL: &str = "goal";
pub const LEVEL_EXTRA: &str = "extra";

/// Mức đã ghi của một ngày.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct DayMark {
    pub studied: bool,
    pub rhythm: bool,
    pub goal: bool,
    pub extra: bool,
}

impl DayMark {
    /// Mức cao nhất để tô màu.
    pub fn level(&self) -> &'static str {
        if self.extra {
            LEVEL_EXTRA
        } else if self.goal {
            LEVEL_GOAL
        } else if self.studied {
            LEVEL_STUDIED
        } else if self.rhythm {
            LEVEL_RHYTHM
        } else {
            LEVEL_NONE
        }
    }

    /// Ngày được tính vào chuỗi.
    pub fn counts(&self) -> bool {
        self.studied || self.goal || (RHYTHM_KEEPS_STREAK && self.rhythm)
    }

    pub fn any(&self) -> bool {
        self.studied || self.rhythm || self.goal || self.extra
    }
}

fn day_key(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

/// Ghi mức của ngày `today` lúc `now` (gọi sau mỗi lượt học). Trả mức sau khi ghi.
pub fn record_day(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<DayMark> {
    let quick_done = super::quick_finished_on(conn, today)?;
    let levels = planner_today::day_levels(conn, now, today, quick_done)?;
    let before = mark_of(conn, today)?;
    let goal_at: Option<String> = conn
        .query_row(
            "SELECT goal_at FROM day_status WHERE local_day = ?1",
            [day_key(today)],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    let goal = before.goal || levels.goal;
    let goal_at = match goal_at {
        Some(s) => Some(db::parse_ts(&s)?),
        None if goal => Some(now),
        None => None,
    };
    let extra = before.extra
        || match goal_at {
            Some(at) if before.goal => extra_answers_after(conn, at, now)? >= EXTRA_ANSWERS,
            _ => false,
        };
    conn.execute(
        "INSERT INTO day_status (local_day, studied, rhythm, goal, extra, goal_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (local_day) DO UPDATE SET
             studied = MAX(studied, excluded.studied),
             rhythm = MAX(rhythm, excluded.rhythm),
             goal = MAX(goal, excluded.goal),
             extra = MAX(extra, excluded.extra),
             goal_at = COALESCE(goal_at, excluded.goal_at),
             updated_at = excluded.updated_at",
        params![
            day_key(today),
            levels.studied || before.studied,
            levels.rhythm || before.rhythm,
            goal,
            extra,
            goal_at.map(db::ts),
            db::ts(now)
        ],
    )?;
    mark_of(conn, today)
}

/// Ghi mức «giữ nhịp» cho ngày `day` (ngày bắt đầu một buổi 5 phút vừa kết thúc), kể cả khi buổi
/// kết thúc sang ngày sau. Chỉ nâng lên, không đụng các mức khác.
pub fn mark_rhythm(conn: &Connection, day: NaiveDate, now: DateTime<Utc>) -> Result<()> {
    conn.execute(
        "INSERT INTO day_status (local_day, rhythm, updated_at) VALUES (?1, 1, ?2)
         ON CONFLICT (local_day) DO UPDATE SET rhythm = 1, updated_at = excluded.updated_at",
        params![day_key(day), db::ts(now)],
    )?;
    Ok(())
}

/// Số câu trả lời (thẻ, câu dò, câu bài đọc) trong khoảng (after, now].
fn extra_answers_after(conn: &Connection, after: DateTime<Utc>, now: DateTime<Utc>) -> Result<i64> {
    let from = after + Duration::milliseconds(1);
    let to = now + Duration::milliseconds(1);
    let cards = memory::answers_between(conn, from, to)?.len() as i64;
    let probes = planner::probe::answer_times(conn, from)?
        .iter()
        .filter(|(at, _, _)| *at < to)
        .count() as i64;
    let reading = crate::assessment::reading::answer_times(conn, from, to)?.len() as i64;
    Ok(cards + probes + reading)
}

/// Mức đã ghi của một ngày (chưa ghi thì mọi mức là `false`).
pub fn mark_of(conn: &Connection, day: NaiveDate) -> Result<DayMark> {
    Ok(conn
        .query_row(
            "SELECT studied, rhythm, goal, extra FROM day_status WHERE local_day = ?1",
            [day_key(day)],
            |r| {
                Ok(DayMark {
                    studied: r.get(0)?,
                    rhythm: r.get(1)?,
                    goal: r.get(2)?,
                    extra: r.get(3)?,
                })
            },
        )
        .optional()?
        .unwrap_or_default())
}

/// Mức đã ghi của mọi ngày.
pub fn marks(conn: &Connection) -> Result<BTreeMap<NaiveDate, DayMark>> {
    let mut stmt = conn.prepare(
        "SELECT local_day, studied, rhythm, goal, extra FROM day_status ORDER BY local_day",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            DayMark {
                studied: r.get(1)?,
                rhythm: r.get(2)?,
                goal: r.get(3)?,
                extra: r.get(4)?,
            },
        ))
    })?;
    let mut out = BTreeMap::new();
    for row in rows {
        let (d, m) = row?;
        if let Ok(day) = NaiveDate::parse_from_str(&d, "%Y-%m-%d") {
            out.insert(day, m);
        }
    }
    Ok(out)
}

/// Thứ Hai của tuần chứa `day`.
fn monday(day: NaiveDate) -> NaiveDate {
    day - Duration::days(i64::from(day.weekday().num_days_from_monday()))
}

/// Chuỗi ngày học.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
pub struct Streak {
    /// Số ngày được tính của chuỗi hiện tại (ngày nghỉ được tha không cộng).
    pub current: i64,
    pub best: i64,
    /// Tuần này đã dùng ngày nghỉ.
    pub rest_used_this_week: bool,
    /// Hôm nay đã được tính.
    pub today_counted: bool,
}

/// Vai trò của một ngày với chuỗi (để lịch phân biệt ngày nghỉ được tha với ngày làm đứt chuỗi).
/// Ngày được tính vào chuỗi.
pub const STREAK_COUNTED: &str = "counted";
/// Ngày nghỉ của tuần: không học (hoặc chỉ giữ nhịp) mà chuỗi vẫn giữ.
pub const STREAK_REST: &str = "rest";
/// Ngày không được tính và không được tha (làm đứt chuỗi, hoặc lúc chưa có chuỗi nào đang chạy).
pub const STREAK_MISSED: &str = "missed";
/// Trước ngày đầu tiên được tính (chưa bắt đầu dùng app hoặc chưa có ngày nào được tính).
pub const STREAK_BEFORE: &str = "before_start";
/// Hôm nay chưa được tính: chưa đứt, cũng chưa tính.
pub const STREAK_PENDING: &str = "pending";

/// Tính chuỗi từ tập ngày được tính (hàm thuần, để kiểm riêng). Đi từ ngày đầu tiên được tính tới
/// `today`: ngày không được tính đầu tiên của một tuần (khi chuỗi đang chạy) là ngày nghỉ; ngày thứ hai
/// trong cùng tuần làm đứt chuỗi. Hôm nay chưa được tính thì không đứt.
pub fn streak_of(counted: &HashSet<NaiveDate>, today: NaiveDate) -> Streak {
    streak_days(counted, today).0
}

/// Như [`streak_of`], kèm vai trò của từng ngày từ ngày đầu tiên được tính tới `today` (các mã
/// `STREAK_*`; ngày trước đó không có trong bảng, coi là [`STREAK_BEFORE`]). Cùng một vòng lặp nên
/// lịch và con số chuỗi không lệch nhau.
pub fn streak_days(
    counted: &HashSet<NaiveDate>,
    today: NaiveDate,
) -> (Streak, BTreeMap<NaiveDate, &'static str>) {
    let mut roles = BTreeMap::new();
    let Some(first) = counted.iter().min().copied() else {
        return (Streak::default(), roles);
    };
    let mut rest_weeks: HashSet<NaiveDate> = HashSet::new();
    let mut run = 0;
    let mut best = 0;
    let mut d = first;
    while d <= today {
        let role = if counted.contains(&d) {
            run += 1;
            best = best.max(run);
            STREAK_COUNTED
        } else if d == today {
            // Hôm nay chưa xong: chưa tính, cũng chưa đứt.
            STREAK_PENDING
        } else if run > 0 && rest_weeks.insert(monday(d)) {
            // Ngày nghỉ của tuần.
            STREAK_REST
        } else {
            run = 0;
            STREAK_MISSED
        };
        roles.insert(d, role);
        d += Duration::days(1);
    }
    let streak = Streak {
        current: run,
        best,
        rest_used_this_week: run > 0 && rest_weeks.contains(&monday(today)),
        today_counted: counted.contains(&today),
    };
    (streak, roles)
}

/// Một ô của lịch.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CalendarDay {
    pub day: NaiveDate,
    pub level: String,
    pub minutes: i64,
    /// Ngày được tính vào chuỗi.
    pub counted: bool,
    /// Vai trò với chuỗi (`STREAK_*`): được tính, ngày nghỉ được tha, không học (không được tha),
    /// trước ngày bắt đầu, hôm nay chưa xong. Để lịch không gọi mọi ngày không học là «nghỉ».
    pub streak: String,
}

/// Các ngày được tính vào chuỗi tới hết `to`.
fn counted_days(marks: &BTreeMap<NaiveDate, DayMark>, to: NaiveDate) -> HashSet<NaiveDate> {
    marks
        .iter()
        .filter(|(d, m)| m.counts() && **d <= to)
        .map(|(d, _)| *d)
        .collect()
}

/// Lịch từ `from` tới `to` (`to` là hôm nay: ngày `to` chưa được tính thì «chưa xong», không đứt).
pub fn calendar(conn: &Connection, from: NaiveDate, to: NaiveDate) -> Result<Vec<CalendarDay>> {
    let marks = marks(conn)?;
    let (_, roles) = streak_days(&counted_days(&marks, to), to);
    let secs = time::seconds_by_day(conn, from, to)?;
    Ok(secs
        .into_iter()
        .map(|(day, s)| {
            let m = marks.get(&day).copied().unwrap_or_default();
            CalendarDay {
                day,
                level: m.level().to_string(),
                minutes: time::minutes_of(s),
                counted: m.counts(),
                streak: roles
                    .get(&day)
                    .copied()
                    .unwrap_or(STREAK_BEFORE)
                    .to_string(),
            }
        })
        .collect())
}

/// Chuỗi, độ đều đặn, lịch [`REGULARITY_DAYS`] ngày gần nhất.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Rhythm {
    pub streak: Streak,
    /// Số ngày có học (bất kỳ mức nào) trong [`REGULARITY_DAYS`] ngày gần nhất.
    pub regular_days: i64,
    pub window_days: i64,
    pub rule: String,
    pub calendar: Vec<CalendarDay>,
}

pub fn rhythm(conn: &Connection, today: NaiveDate) -> Result<Rhythm> {
    let marks = marks(conn)?;
    let counted = counted_days(&marks, today);
    let from = today - Duration::days(REGULARITY_DAYS - 1);
    let calendar = calendar(conn, from, today)?;
    let regular_days = calendar
        .iter()
        .filter(|c| c.level != LEVEL_NONE || c.minutes > 0)
        .count() as i64;
    let rule = if RHYTHM_KEEPS_STREAK {
        "Ngày được tính: ôn xong thẻ đến hạn, hoặc xong một buổi 5 phút."
    } else {
        "Ngày được tính: ôn xong mọi thẻ đến hạn (ngày không có thẻ đến hạn thì xong một khối việc). Ngày chỉ xong buổi 5 phút được tô màu «giữ nhịp» nhưng chưa tính vào chuỗi."
    };
    Ok(Rhythm {
        streak: streak_of(&counted, today),
        regular_days,
        window_days: REGULARITY_DAYS,
        rule: format!(
            "{rule} Mỗi tuần được nghỉ một ngày mà chuỗi không đứt; ngày nghỉ không cộng dồn."
        ),
        calendar,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn set(days: &[&str]) -> HashSet<NaiveDate> {
        days.iter().map(|s| d(s)).collect()
    }

    // 2026-12-07 là thứ Hai.

    #[test]
    fn one_rest_day_per_week_keeps_the_streak() {
        // Thứ Hai, (nghỉ thứ Ba), thứ Tư, thứ Năm.
        let s = streak_of(
            &set(&["2026-12-07", "2026-12-09", "2026-12-10"]),
            d("2026-12-10"),
        );
        assert_eq!(s.current, 3);
        assert!(s.rest_used_this_week);
    }

    #[test]
    fn second_rest_day_in_same_week_breaks_it() {
        let s = streak_of(
            &set(&["2026-12-07", "2026-12-09", "2026-12-11"]),
            d("2026-12-11"),
        );
        assert_eq!(s.current, 1);
        assert_eq!(s.best, 2);
    }

    #[test]
    fn rest_days_do_not_accumulate_across_weeks() {
        // Tuần 30/11 không nghỉ; tuần 07/12 nghỉ thứ Ba và thứ Tư: đứt dù tuần trước chưa dùng.
        let mut days: Vec<String> = (0..7)
            .map(|i| (d("2026-11-30") + Duration::days(i)).to_string())
            .collect();
        days.push("2026-12-07".into());
        days.push("2026-12-10".into());
        let refs: Vec<&str> = days.iter().map(String::as_str).collect();
        let s = streak_of(&set(&refs), d("2026-12-10"));
        assert_eq!(s.current, 1);
        assert_eq!(s.best, 8);
    }

    #[test]
    fn rest_day_on_sunday_and_monday_are_different_weeks() {
        // Nghỉ Chủ nhật 06/12 (tuần trước) và thứ Hai 07/12 (tuần này): không đứt.
        let s = streak_of(
            &set(&["2026-12-04", "2026-12-05", "2026-12-08"]),
            d("2026-12-08"),
        );
        assert_eq!(s.current, 3);
    }

    #[test]
    fn today_not_done_does_not_break() {
        let s = streak_of(&set(&["2026-12-07", "2026-12-08"]), d("2026-12-09"));
        assert_eq!(s.current, 2);
        assert!(!s.today_counted);
        assert!(!s.rest_used_this_week);
    }

    #[test]
    fn calendar_roles_tell_rest_days_from_missed_days_and_days_before_start() {
        // Tuần 07/12: học thứ Hai, nghỉ thứ Ba (được tha), học thứ Tư, bỏ thứ Năm và thứ Sáu (đứt),
        // học thứ Bảy; hôm nay Chủ nhật chưa xong.
        let (s, roles) = streak_days(
            &set(&["2026-12-07", "2026-12-09", "2026-12-12"]),
            d("2026-12-13"),
        );
        assert_eq!(s.current, 1);
        let role = |x: &str| roles.get(&d(x)).copied().unwrap_or(STREAK_BEFORE);
        assert_eq!(role("2026-12-06"), STREAK_BEFORE);
        assert_eq!(role("2026-12-07"), STREAK_COUNTED);
        assert_eq!(role("2026-12-08"), STREAK_REST);
        assert_eq!(role("2026-12-10"), STREAK_MISSED);
        assert_eq!(role("2026-12-11"), STREAK_MISSED);
        assert_eq!(role("2026-12-12"), STREAK_COUNTED);
        assert_eq!(role("2026-12-13"), STREAK_PENDING);
        // Cùng vòng lặp với con số chuỗi.
        assert_eq!(
            streak_of(
                &set(&["2026-12-07", "2026-12-09", "2026-12-12"]),
                d("2026-12-13")
            ),
            s
        );
    }

    #[test]
    fn empty_history_has_no_streak() {
        assert_eq!(
            streak_of(&HashSet::new(), d("2026-12-09")),
            Streak::default()
        );
    }
}
