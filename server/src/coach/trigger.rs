//! Khi nào Coach xếp việc AI. Chỉ xếp việc vào hàng đợi nền (không gọi AI ở đây), sau một sự kiện có
//! nghĩa và khi cổng dữ liệu cho phép:
//!
//! - `coach_session`: xong một buổi 5 phút, hoặc đủ [`REVIEW_MIN_NEW_ANSWERS`] lượt trả lời mới kể từ
//!   lần Coach xem trước; hai việc cách nhau ít nhất [`SESSION_MIN_GAP_HOURS`] giờ; khoá
//!   `session:{tổng số lượt}` nên cùng một lượng dữ liệu không xếp hai lần.
//! - `coach_weekly`: lần đầu có người gọi trong một tuần mới (Hôm nay, Ôn tập, 5 phút, màn Coach),
//!   khi tuần vừa qua đủ [`WEEKLY_MIN_STUDY_DAYS`] ngày học hoặc [`WEEKLY_MIN_ANSWERS`] lượt; khoá
//!   `week:{thứ Hai}`.
//! - `coach_goal`: sếp đổi mục tiêu (không phải lần đặt đầu tiên); khoá `goal:{id}`.
//!
//! Mọi việc cần 14 ngày gần nhất có ít nhất [`MIN_TOTAL_ANSWERS`] lượt trả lời.

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;

use super::evidence::{self, Gathered, Kind};
use super::{
    proposal, store, weekly, GOAL_EVENT_DAYS, QUICK_MIN_NEW_ANSWERS, REVIEW_MIN_NEW_ANSWERS,
    SESSION_MIN_GAP_HOURS,
};
use crate::ai;
use crate::ai::coach_schema::{Basis, FactIn, GoalInput, ReviewIn, SessionInput, WeeklyInput};
use crate::ai::schema::{
    COACH_SESSION_VERSION, KIND_COACH_GOAL, KIND_COACH_SESSION, KIND_COACH_WEEKLY,
};
use crate::content::{self, KIND_GRAMMAR, KIND_KANJI};
use crate::planner::strategy::Mix;
use crate::planner::{day_key, roadmap};
use crate::profile::goal;
use crate::{db, memory};

/// Căn cứ gửi AI: chỉ sự kiện đủ dữ liệu, kèm chủ đề được phép và chủ đề thiếu dữ liệu.
pub fn basis_of(g: &Gathered) -> Basis {
    Basis {
        facts: g
            .facts
            .iter()
            .filter(|f| f.enough)
            .map(|f| FactIn {
                key: f.key.clone(),
                label: f.label.clone(),
                value: f.value.clone(),
                n: f.n,
            })
            .collect(),
        allowed_topics: g
            .snap
            .allowed_topics()
            .iter()
            .map(|t| t.to_string())
            .collect(),
        missing_topics: g.snap.missing_topic_labels(),
    }
}

/// Việc `coach_session` gần nhất: lúc xếp và tổng số lượt trả lời lúc đó.
fn last_session(conn: &Connection) -> Result<Option<(DateTime<Utc>, i64)>> {
    let row: Option<(String, String)> = conn
        .query_row(
            "SELECT created_at, input FROM ai_job WHERE kind = ?1 AND schema_version = ?2
             ORDER BY created_at DESC, id DESC LIMIT 1",
            rusqlite::params![KIND_COACH_SESSION, COACH_SESSION_VERSION],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    Ok(row.and_then(|(at, input)| {
        let at = db::parse_ts(&at).ok()?;
        let total = serde_json::from_str::<Value>(&input)
            .ok()?
            .get("total_logs")?
            .as_i64()?;
        Some((at, total))
    }))
}

fn enqueue_session(
    conn: &Connection,
    now: DateTime<Utc>,
    today: NaiveDate,
    trigger: &str,
    min_new: i64,
) -> Result<bool> {
    if ai::open_jobs(conn, KIND_COACH_SESSION)? > 0 {
        return Ok(false);
    }
    let total = memory::log_count(conn)?;
    let (last_at, prev_total) = match last_session(conn)? {
        Some((at, t)) => (Some(at), t),
        None => (None, 0),
    };
    if last_at.is_some_and(|at| now - at < Duration::hours(SESSION_MIN_GAP_HOURS)) {
        return Ok(false);
    }
    if total - prev_total < min_new {
        return Ok(false);
    }
    let mut g = evidence::gather(conn, now, today, false)?;
    if !g.snap.enough_overall() {
        return Ok(false);
    }
    evidence::add_milestone(conn, now, today, &mut g)?;
    let current = goal::current_goal(conn)?;
    let input = SessionInput {
        trigger: trigger.to_string(),
        total_logs: g.total_logs,
        goal: current.as_ref().map(|g| g.label()),
        minutes_per_day: current.as_ref().map(|g| g.minutes_per_day),
        due_now: g.extras.due_now.unwrap_or(0),
        break_days: g.snap.on_break(),
        basis: basis_of(&g),
        candidates: super::remember::candidates(&g.snap, &g.extras),
        recent_insights: store::recent_insight_texts(conn, 5)?,
    };
    ai::enqueue(
        conn,
        KIND_COACH_SESSION,
        &super::session_key(g.total_logs),
        &serde_json::to_value(&input)?,
        now,
        false,
    )?;
    Ok(true)
}

/// Xong một buổi 5 phút. Trả `true` khi vừa xếp việc (người gọi đánh thức hàng đợi AI).
pub fn on_quick_finished(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<bool> {
    enqueue_session(conn, now, today, "quick", QUICK_MIN_NEW_ANSWERS)
}

/// Sau khi ghi một lượt trả lời: đủ lượt mới thì xếp việc. Rẻ (một phép đếm) khi chưa đủ.
pub fn on_answers(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<bool> {
    enqueue_session(conn, now, today, "answers", REVIEW_MIN_NEW_ANSWERS)
}

// ---------------------------------------------------------------------------------------------
// Đổi mục tiêu

/// Sếp vừa đổi mục tiêu (phiên bản thứ hai trở đi, trong [`GOAL_EVENT_DAYS`] ngày): xếp việc cập nhật
/// trí nhớ và chiến lược.
pub fn on_goal_changed(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<bool> {
    let history = goal::goal_history(conn)?;
    let (Some(cur), Some(prev)) = (history.first(), history.get(1)) else {
        return Ok(false);
    };
    let recent = db::parse_ts(&cur.created_at)
        .map(|t| now - t <= Duration::days(GOAL_EVENT_DAYS))
        .unwrap_or(false);
    if !recent || ai::job_keys(conn, KIND_COACH_GOAL)?.contains(&super::goal_key(cur.id)) {
        return Ok(false);
    }
    let mut g = evidence::gather(conn, now, today, false)?;
    if !g.snap.enough_overall() {
        return Ok(false);
    }
    evidence::add_milestone(conn, now, today, &mut g)?;
    let input = GoalInput {
        goal_id: cur.id,
        goal: cur.label(),
        previous_goal: Some(prev.label()),
        minutes_per_day: cur.minutes_per_day,
        basis: basis_of(&g),
        candidates: super::remember::candidates(&g.snap, &g.extras),
        recent_insights: store::recent_insight_texts(conn, 5)?,
        active_strategy: proposal::active(conn, today)?.map(|p| p.title),
    };
    ai::enqueue(
        conn,
        KIND_COACH_GOAL,
        &super::goal_key(cur.id),
        &serde_json::to_value(&input)?,
        now,
        false,
    )?;
    Ok(true)
}

// ---------------------------------------------------------------------------------------------
// Tổng kết tuần

/// Đánh giá đề xuất đã áp dụng xong (nếu có): kết luận và con số do code tính.
fn review_input(conn: &Connection) -> Result<Option<ReviewIn>> {
    let Some(p) = proposal::awaiting_evaluation(conn)? else {
        return Ok(None);
    };
    let (Some(starts), Some(ends)) = (
        p.starts_on.as_deref().and_then(parse_day),
        p.ends_on.as_deref().and_then(parse_day),
    ) else {
        return Ok(None);
    };
    let length = (ends - starts).num_days().max(1);
    let before = evidence::load_range(
        conn,
        starts - Duration::days(length),
        starts - Duration::days(1),
    )?;
    let after = evidence::load_range(conn, starts, ends - Duration::days(1))?;
    let mix_of = |k: &str| -> Option<Mix> { serde_json::from_value(p.change.get(k)?.clone()).ok() };
    let focus: Vec<Kind> = weekly::focus_kinds(mix_of("current"), mix_of("proposed"));
    let e = weekly::evaluate(&before, &after, &focus);
    Ok(Some(ReviewIn {
        proposal_id: p.id,
        title: p.title,
        verdict: e.verdict.clone(),
        numbers: e.numbers_text(),
        evaluation: serde_json::to_value(&e)?,
    }))
}

fn parse_day(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

/// Tỉ lệ hiện tại nếu được phép đề xuất đổi tỉ lệ: có mục tiêu, không tạm bỏ từ vựng, chữ Hán, ngữ
/// pháp, và kho có mẫu ngữ pháp và chữ Hán.
fn mix_for_proposal(
    conn: &Connection,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Option<Mix>> {
    let Some(g) = goal::current_goal(conn)? else {
        return Ok(None);
    };
    let skipped = [
        goal::SKILL_VOCABULARY,
        goal::SKILL_KANJI,
        goal::SKILL_GRAMMAR,
    ]
    .iter()
    .any(|s| g.skips(s));
    if skipped
        || content::count_items(conn, KIND_GRAMMAR)? == 0
        || content::count_items(conn, KIND_KANJI)? == 0
    {
        return Ok(None);
    }
    let quota = roadmap::daily_quota(conn, now, today)?;
    Ok(Some(proposal::current_mix(
        conn,
        today,
        quota.planned_by_kind(),
    )?))
}

/// Dựng đầu vào tổng kết tuần bắt đầu ở thứ Hai `week`; `None` khi tuần đó chưa đủ dữ liệu.
pub fn weekly_input(
    conn: &Connection,
    now: DateTime<Utc>,
    today: NaiveDate,
    week: NaiveDate,
) -> Result<Option<WeeklyInput>> {
    let mut g = evidence::gather_for(conn, now, today, weekly::week_end(week), false)?;
    if !weekly::gate_passes(&g.snap) {
        return Ok(None);
    }
    evidence::add_milestone(conn, now, today, &mut g)?;
    let can_propose = !proposal::has_pending(conn)? && proposal::active(conn, today)?.is_none();
    let mix = if can_propose {
        mix_for_proposal(conn, now, today)?
    } else {
        None
    };
    Ok(Some(WeeklyInput {
        week_start: day_key(week),
        goal: goal::current_goal(conn)?.map(|g| g.label()),
        basis: basis_of(&g),
        metrics: weekly::metrics(&g.snap),
        review: review_input(conn)?,
        can_propose,
        mix,
    }))
}

/// Xếp việc tổng kết cho tuần vừa qua nếu chưa có và tuần đó đủ dữ liệu.
pub fn maybe_enqueue_weekly(
    conn: &Connection,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<bool> {
    let week = weekly::target_week(today);
    let key = super::weekly_key(&day_key(week));
    if ai::job_keys(conn, KIND_COACH_WEEKLY)?.contains(&key)
        || store::report_exists(conn, &day_key(week))?
    {
        return Ok(false);
    }
    let Some(input) = weekly_input(conn, now, today, week)? else {
        return Ok(false);
    };
    ai::enqueue(
        conn,
        KIND_COACH_WEEKLY,
        &key,
        &serde_json::to_value(&input)?,
        now,
        false,
    )?;
    Ok(true)
}

/// Việc «lười» chạy khi có người gọi: dọn đề xuất hết hạn, xếp tổng kết tuần mới và việc đổi mục
/// tiêu. Lỗi chỉ ghi log (không chặn việc học). Trả `true` khi vừa xếp việc.
pub fn lazy(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> bool {
    let mut queued = false;
    if let Err(e) = proposal::expire(conn, now, today) {
        tracing::warn!("không dọn được đề xuất hết hạn: {e:#}");
    }
    match maybe_enqueue_weekly(conn, now, today) {
        Ok(q) => queued |= q,
        Err(e) => tracing::warn!("không xếp được việc tổng kết tuần của Coach: {e:#}"),
    }
    match on_goal_changed(conn, now, today) {
        Ok(q) => queued |= q,
        Err(e) => tracing::warn!("không xếp được việc đổi mục tiêu của Coach: {e:#}"),
    }
    queued
}
