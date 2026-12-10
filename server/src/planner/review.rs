//! Lần AI rà lộ trình hằng tuần (Mốc 5): app tự tính số liệu tuần, xếp một việc `plan_review` chạy ở
//! nền; kết quả chỉ là đề xuất (số phút mỗi ngày kèm lý do) chờ sếp duyệt. Duyệt thì thêm phiên bản
//! mục tiêu mới và lưu bản lộ trình mới kèm lý do; từ chối thì giữ nguyên. AI không bao giờ tự áp dụng.
//!
//! Bảng: `plan_review`.

use anyhow::Result;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use super::{day_key, roadmap};
use crate::ai::{self, schema};
use crate::profile::goal;
use crate::{assessment, db, memory, motivation, profile};

/// Mục tiêu đặt được chừng này ngày thì mới rà (tuần đầu chưa đủ số liệu).
pub const REVIEW_AFTER_DAYS: i64 = 7;

/// Thứ Hai của tuần chứa `day`.
pub fn week_start(day: NaiveDate) -> NaiveDate {
    day - Duration::days(i64::from(day.weekday().num_days_from_monday()))
}

/// Xếp việc rà cho tuần vừa qua (tuần trước của tuần chứa `today`) nếu: đã có mục tiêu từ ít nhất
/// [`REVIEW_AFTER_DAYS`] ngày, lộ trình đã chốt, và tuần đó chưa có việc rà. Chỉ xếp việc, không gọi
/// AI. Gọi từ luồng học (Hôm nay, Ôn tập, 5 phút) và màn Lộ trình, nên tuần nào sếp có học ở tuần kế
/// tiếp đều được rà. Trả `true` khi vừa xếp.
pub fn maybe_enqueue(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<bool> {
    let Some(g) = goal::current_goal(conn)? else {
        return Ok(false);
    };
    let first = goal::first_goal_at(conn)?
        .map(super::local_day)
        .unwrap_or(today);
    if (today - first).num_days() < REVIEW_AFTER_DAYS || !roadmap::finalized(conn)? {
        return Ok(false);
    }
    let week = week_start(today) - Duration::days(7);
    let key = format!("week:{}", day_key(week));
    if ai::job_keys(conn, schema::KIND_PLAN_REVIEW)?.contains(&key) {
        return Ok(false);
    }
    let input = build_input(conn, &g, week, now, today)?;
    ai::enqueue_plan_review(conn, &input, now)?;
    Ok(true)
}

fn build_input(
    conn: &Connection,
    g: &goal::Goal,
    week: NaiveDate,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<schema::PlanReviewInput> {
    let stats = motivation::progress::week_stats(conn, week)?;
    let quota = roadmap::daily_quota(conn, now, today)?;
    let (more, done) = motivation::quick_outcomes_between(conn, week, week + Duration::days(6))?;
    let hidden = super::undeliverable_items(conn)?;
    let backlog = memory::due_cards(conn, now)?
        .iter()
        .filter(|c| !hidden.contains(&c.item_id))
        .count() as i64;
    let top_errors = profile::error_totals(conn)?
        .into_iter()
        .take(3)
        .map(|(c, n)| {
            (
                assessment::category_label(&c)
                    .unwrap_or(c.as_str())
                    .to_string(),
                n,
            )
        })
        .collect();
    let eta = roadmap::roadmap_eta(conn, now, today)?;
    Ok(schema::PlanReviewInput {
        week_start: day_key(week),
        goal_id: Some(g.id),
        goal: g.label(),
        minutes_per_day: g.minutes_per_day,
        skipped_skills: g
            .skipped_skills
            .iter()
            .filter_map(|s| goal::skill_label(s).map(str::to_string))
            .collect(),
        planned_new_per_day: quota.planned_items(),
        avg_minutes: (stats.seconds as f64 / 60.0 / 7.0 * 10.0).round() / 10.0,
        days_studied: stats.days_studied,
        quick_more: more,
        quick_done: done,
        new_items: stats.new_items,
        recall_percent: stats.recall_percent,
        due_backlog: backlog,
        top_errors,
        eta: eta.map(|d| d.format("%d/%m/%Y").to_string()),
    })
}

/// Ghi đề xuất đã kiểm (gọi từ `ai` khi việc xong). Tuần đã có đề xuất thì giữ bản cũ.
///
/// Đề xuất gắn với mục tiêu và số phút lúc xếp việc (số liệu AI đã đọc), không phải mục tiêu lúc AI
/// trả lời: sếp đổi mục tiêu trong lúc việc chờ thì đề xuất đã cũ ngay từ đầu. Việc xếp từ bản cũ
/// (chưa ghi `goal_id`) thì lấy mục tiêu hiện hành.
pub fn record_proposal(
    conn: &Connection,
    input: &schema::PlanReviewInput,
    p: &schema::PlanReviewProposal,
    now: &str,
) -> Result<()> {
    let goal_id = match input.goal_id {
        Some(id) if goal::goal(conn, id)?.is_some() => id,
        _ => match goal::current_goal(conn)? {
            Some(g) => g.id,
            None => return Ok(()),
        },
    };
    conn.execute(
        "INSERT INTO plan_review (week_start, goal_id, base_minutes, proposal, status, created_at)
         VALUES (?1, ?2, ?3, ?4, 'pending', ?5)
         ON CONFLICT (week_start) DO NOTHING",
        params![
            input.week_start,
            goal_id,
            input.minutes_per_day,
            serde_json::to_string(p)?,
            now
        ],
    )?;
    Ok(())
}

/// Một đề xuất như màn hình cần.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReviewView {
    pub id: i64,
    pub week_start: String,
    pub status: String,
    pub summary_vi: String,
    pub minutes_per_day: i64,
    pub current_minutes: Option<i64>,
    pub reason_vi: String,
    pub created_at: String,
    pub decided_at: Option<String>,
}

/// Các đề xuất, mới trước.
pub fn list(conn: &Connection) -> Result<Vec<ReviewView>> {
    let current = goal::current_goal(conn)?.map(|g| g.minutes_per_day);
    let mut stmt = conn.prepare(
        "SELECT id, week_start, status, proposal, created_at, decided_at FROM plan_review
         ORDER BY week_start DESC, id DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, Option<String>>(5)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, week_start, status, p, created_at, decided_at) = row?;
        let Ok(p) = serde_json::from_str::<schema::PlanReviewProposal>(&p) else {
            continue;
        };
        out.push(ReviewView {
            id,
            week_start,
            status,
            summary_vi: p.summary_vi,
            minutes_per_day: p.minutes_per_day,
            current_minutes: current,
            reason_vi: p.reason_vi,
            created_at,
            decided_at,
        });
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecideError {
    NotFound,
    AlreadyDecided,
    NoGoal,
    /// Mục tiêu (hoặc số phút) đã đổi sau khi xếp việc rà: đề xuất đã được đánh dấu «cũ», không áp
    /// dụng. Người gọi vẫn commit để giữ trạng thái đó.
    Outdated,
}

/// Trạng thái đề xuất đã cũ vì mục tiêu đổi sau lúc rà.
pub const STATUS_OUTDATED: &str = "outdated";

/// Sếp duyệt (`approve`) hoặc từ chối một đề xuất. Duyệt mà số phút khác hiện tại thì thêm phiên bản
/// mục tiêu và lưu bản lộ trình mới kèm lý do. Mục tiêu hiện hành không còn là mục tiêu lúc rà (khác
/// phiên bản, hoặc số phút khác số phút AI đã đọc) thì không áp dụng: đánh dấu đề xuất «cũ» và trả
/// [`DecideError::Outdated`], để thay đổi sếp tự làm sau đó không bị ghi đè. Chạy trong giao dịch
/// của người gọi.
pub fn decide(
    conn: &Connection,
    id: i64,
    approve: bool,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<std::result::Result<Option<i64>, DecideError>> {
    let row: Option<(String, String, String, i64, i64)> = conn
        .query_row(
            "SELECT status, proposal, week_start, goal_id, base_minutes FROM plan_review
             WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()?;
    let Some((status, p, week, goal_id, base_minutes)) = row else {
        return Ok(Err(DecideError::NotFound));
    };
    if status != "pending" {
        return Ok(Err(DecideError::AlreadyDecided));
    }
    let current = goal::current_goal(conn)?;
    if approve {
        let stale = current
            .as_ref()
            .is_some_and(|g| g.id != goal_id || g.minutes_per_day != base_minutes);
        if stale {
            conn.execute(
                "UPDATE plan_review SET status = ?2, decided_at = ?3 WHERE id = ?1",
                params![id, STATUS_OUTDATED, db::ts(now)],
            )?;
            return Ok(Err(DecideError::Outdated));
        }
    }
    conn.execute(
        "UPDATE plan_review SET status = ?2, decided_at = ?3 WHERE id = ?1",
        params![
            id,
            if approve { "approved" } else { "rejected" },
            db::ts(now)
        ],
    )?;
    if !approve {
        return Ok(Ok(None));
    }
    let p: schema::PlanReviewProposal = serde_json::from_str(&p)?;
    let Some(g) = current else {
        return Ok(Err(DecideError::NoGoal));
    };
    if g.minutes_per_day == p.minutes_per_day {
        return Ok(Ok(None));
    }
    let mut next = goal::NewGoal::from_goal(&g);
    next.minutes_per_day = p.minutes_per_day;
    let reason = format!(
        "Duyệt đề xuất rà lộ trình hằng tuần (tuần {week}): {} → {} phút mỗi ngày. {}",
        g.minutes_per_day, p.minutes_per_day, p.reason_vi
    );
    let reason: String = reason.chars().take(goal::MAX_REASON_CHARS).collect();
    match roadmap::change_goal(conn, &next, &reason, now, today)? {
        Ok(v) => Ok(Ok(v)),
        Err(_) => Ok(Err(DecideError::NoGoal)),
    }
}
