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
//! - `coach_daily`: lần mở «Hôm nay» đầu tiên trong ngày, khi sếp đã học ít nhất một ngày trước hôm
//!   nay; khoá `day:{ngày}`, mỗi ngày một việc.
//!
//! Các việc trừ `coach_daily` cần 14 ngày gần nhất có ít nhất [`MIN_TOTAL_ANSWERS`] lượt trả lời.
//! Lời chào đầu ngày chỉ nói về kế hoạch và buổi gần nhất (sự kiện cụ thể), không nhận định chung, nên
//! không cần ngưỡng đó; nhận định chung vẫn bị chặn bằng danh sách chủ đề chưa đủ dữ liệu.

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;

use super::eligibility::{self, Eligibility};
use super::evidence::{self, Gathered, Kind};
use super::state;
use super::{
    proposal, store, weekly, GOAL_EVENT_DAYS, QUICK_MIN_NEW_ANSWERS, REVIEW_MIN_NEW_ANSWERS,
    SESSION_MIN_GAP_HOURS,
};
use crate::ai;
use crate::ai::coach_schema::{
    Basis, DailyInput, FactIn, GoalInput, ReviewIn, SessionInput, WeeklyInput,
};
use crate::ai::schema::{
    COACH_SESSION_VERSION, KIND_COACH_DAILY, KIND_COACH_GOAL, KIND_COACH_SESSION, KIND_COACH_WEEKLY,
};
use crate::content::{self, KIND_GRAMMAR, KIND_KANJI};
use crate::planner::strategy::Mix;
use crate::planner::today::PlanCounts;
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

/// Căn cứ của lời chào đầu ngày: như [`basis_of`], cộng thêm chủ đề mà sự kiện cụ thể của hôm nay
/// cho phép nhắc tới. Kế hoạch có từ, chữ, mẫu mới thì được gọi tên loại đó; buổi trước có mục sai
/// hoặc phải dùng gợi ý ở kỹ năng nào thì được nhắc kỹ năng đó (về đúng mục đó). Nhận định chung về
/// một loại hay kỹ năng vẫn bị cấm trong lời nhắc; độ đều đặn vẫn chỉ được nói từ ngày thứ 7.
pub fn daily_basis(g: &Gathered, plan: &PlanCounts) -> Basis {
    let mut b = basis_of(g);
    let mut extra: Vec<(&str, &str)> = Vec::new();
    let by_kind = [
        (plan.new_items.words, Kind::Word),
        (plan.new_items.kanji, Kind::Kanji),
        (plan.new_items.grammar, Kind::Grammar),
    ];
    for (n, k) in by_kind {
        if n > 0 {
            extra.push((k.topic(), k.label()));
        }
    }
    if let Some(l) = &g.extras.last_day {
        for w in &l.weak {
            if let Some((_, topic, label)) = evidence::WORD_SKILLS
                .iter()
                .find(|(skill, _, _)| *skill == w.skill)
            {
                extra.push((topic, label));
            }
        }
    }
    for (topic, label) in extra {
        if !b.allowed_topics.iter().any(|t| t == topic) {
            b.allowed_topics.push(topic.to_string());
        }
        b.missing_topics.retain(|m| m != label);
    }
    b
}

/// Cổng dữ liệu theo loại nhận định cho số liệu `g` và kế hoạch `plan`.
pub fn eligibility_of(g: &Gathered, plan: &PlanCounts) -> Eligibility {
    eligibility::eligibility(g, plan, state::learner_state(g, plan))
}

/// Sếp mở «Hôm nay» (sau khi app đã chọn bài mới của ngày). Lần đầu trong ngày, khi đã học ít nhất
/// một ngày trước hôm nay, thì xếp việc `coach_daily`. Trả `true` khi vừa xếp việc.
pub fn on_new_day(
    conn: &Connection,
    now: DateTime<Utc>,
    today: NaiveDate,
    plan: PlanCounts,
) -> Result<bool> {
    ai::close_obsolete(conn, now, today)?;
    ai::top_up_all_practice(conn, now)?;
    let key = super::daily_key(&today.to_string());
    if ai::job_keys(conn, KIND_COACH_DAILY)?.contains(&key) {
        return Ok(false);
    }
    let Some(first) = memory::first_answer_at(conn)? else {
        return Ok(false);
    };
    if crate::planner::local_day(first) >= today {
        return Ok(false);
    }
    let mut g = evidence::gather(conn, now, today, false)?;
    evidence::add_plan(&mut g, plan);
    let current = goal::current_goal(conn)?;
    let strategy = store::latest_memory(conn)?.and_then(|(profile, _)| {
        profile
            .get("current_strategy")
            .and_then(Value::as_str)
            .map(str::to_string)
    });
    let input = DailyInput {
        day: today.to_string(),
        day_number: g.snap.day_number,
        goal: current.as_ref().map(|g| g.label()),
        minutes_per_day: current.as_ref().map(|g| g.minutes_per_day),
        plan,
        break_days: g.snap.on_break(),
        last_day_ago: g.last_day_ago(today),
        basis: daily_basis(&g, &plan),
        recent_insights: store::recent_insight_texts(conn, 5)?,
        strategy,
        context: super::current_context(conn, today)?,
        eligibility: eligibility_of(&g, &plan),
    };
    ai::enqueue(
        conn,
        KIND_COACH_DAILY,
        &key,
        &serde_json::to_value(&input)?,
        now,
        false,
    )?;
    Ok(true)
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
    let plan = crate::planner::today::plan_counts(conn, now, today)?;
    evidence::add_plan(&mut g, plan);
    let current = goal::current_goal(conn)?;
    let input = SessionInput {
        trigger: trigger.to_string(),
        total_logs: g.total_logs,
        goal: current.as_ref().map(|g| g.label()),
        minutes_per_day: current.as_ref().map(|g| g.minutes_per_day),
        due_now: g.extras.due_now.unwrap_or(0),
        break_days: g.snap.on_break(),
        last_day_ago: g.last_day_ago(today),
        basis: basis_of(&g),
        candidates: super::remember::candidates(&g.snap, &g.extras),
        recent_insights: store::recent_insight_texts(conn, 5)?,
        context: super::current_context(conn, today)?,
        eligibility: eligibility_of(&g, &plan),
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
    Ok(Some(proposal::current_mix(conn, today, quota.rates())?))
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
