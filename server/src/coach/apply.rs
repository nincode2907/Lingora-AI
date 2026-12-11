//! Ghi kết quả việc AI của Coach đã qua kiểm khuôn (`ai::coach_schema`) vào các bảng `coach_*`.
//!
//! Chạy trong giao dịch của việc AI: lỗi ở đây thì không ghi gì (việc thử lại sau). Căn cứ của mọi
//! thứ được lưu lấy từ sự kiện trong đầu vào của việc (số liệu code đã tính), không phải chữ của AI.
//! Coach không sửa dữ liệu học ở đây.

use anyhow::Result;
use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::{json, Value};

use super::eligibility::{Eligibility, StrategyType};
use super::store::{NewBrief, NewInsight, Provenance};
use super::{proposal, remember, store, weekly, Context, EvidenceItem};
use crate::ai::coach_schema::{
    Basis, BriefOut, DailyInput, DailyResult, GoalInput, GoalResult, InsightOut, LayerOut,
    MemoryOut, SessionInput, SessionResult, WeeklyInput, WeeklyResult,
};
use crate::ai::prompt::{
    COACH_DAILY_PROMPT_VERSION, COACH_GOAL_PROMPT_VERSION, COACH_SESSION_PROMPT_VERSION,
};
use crate::planner::strategy::Mix;
use crate::profile;

/// Sự kiện về mục sai: nhận định dựa vào chúng thì lưu kèm id các mục cần củng cố.
const MISTAKE_KEYS: [&str; 4] = ["last_day", "today_wrong", "today_hinted", "repeat_wrong"];

/// Id mục học mà một nhận định nói tới (khi căn cứ là mục sai gần đây).
fn evidence_ids(keys: &[String], el: Option<&Eligibility>) -> Vec<i64> {
    match el {
        Some(e) if keys.iter().any(|k| MISTAKE_KEYS.contains(&k.as_str())) => {
            e.weak_item_ids.clone()
        }
        _ => Vec::new(),
    }
}

/// Ngày địa phương của `now` (chuỗi thời gian của việc AI).
fn local_day_of(now: &str) -> Option<NaiveDate> {
    crate::db::parse_ts(now).ok().map(crate::planner::local_day)
}

/// Kết quả còn hợp với ngữ cảnh lúc ghi không: cùng ngày (kết quả không đến muộn sang hôm sau) và
/// mục tiêu chưa đổi trong lúc AI chạy. Trả lý do khi không hợp.
fn stale_reason(conn: &Connection, ctx: &Context, now: &str) -> Result<Option<String>> {
    let today = local_day_of(now).map(|d| d.to_string()).unwrap_or_default();
    if ctx.day != today {
        return Ok(Some(format!("viết cho ngày {} (hôm nay {today})", ctx.day)));
    }
    let goal = profile::goal::current_goal(conn)?.map(|g| g.id);
    if goal != ctx.goal_id {
        return Ok(Some("mục tiêu đã đổi trong lúc em đang soạn".into()));
    }
    Ok(None)
}

fn layer_json(l: &LayerOut, basis: &Basis, ids: &[i64]) -> Value {
    json!({
        "type": l.kind,
        "text": l.text,
        "evidence_keys": l.evidence_keys,
        "evidence_ids": ids,
        "evidence": evidence_of(basis, &l.evidence_keys),
    })
}

/// Lưu thẻ «Hôm nay» ba lớp cho ngày `day`.
fn save_brief(
    conn: &Connection,
    brief: &BriefOut,
    basis: &Basis,
    el: &Eligibility,
    day: NaiveDate,
    prov: &Provenance,
    now: &str,
) -> Result<()> {
    let insight = brief.insight.as_ref().map(|i| {
        let ids = evidence_ids(&i.evidence_keys, Some(el));
        layer_json(i, basis, &ids)
    });
    // «Củng cố trước» dựa vào các mục cần củng cố: lưu id để biết khi nào chiến lược hết đúng.
    let strategy_ids = if brief.strategy.kind == StrategyType::ConsolidateFirst.code() {
        el.weak_item_ids.clone()
    } else {
        Vec::new()
    };
    let layers = json!({
        "insight": insight,
        "strategy": layer_json(&brief.strategy, basis, &strategy_ids),
    });
    let mut keys: Vec<String> = brief
        .insight
        .iter()
        .flat_map(|i| i.evidence_keys.iter().cloned())
        .collect();
    for k in &brief.strategy.evidence_keys {
        if !keys.contains(k) {
            keys.push(k.clone());
        }
    }
    let message = [
        brief.insight.as_ref().map(|i| i.text.as_str()),
        Some(brief.strategy.text.as_str()),
    ]
    .iter()
    .flatten()
    .copied()
    .collect::<Vec<_>>()
    .join(" ");
    store::save_brief(
        conn,
        &NewBrief {
            title: &brief.title,
            message: &message,
            evidence: &evidence_of(basis, &keys),
            day,
            layers: &layers,
        },
        prov,
        now,
    )?;
    Ok(())
}

/// Căn cứ hiển thị của các mã sự kiện: nhãn và chữ do code viết.
pub fn evidence_of(basis: &Basis, keys: &[String]) -> Vec<EvidenceItem> {
    keys.iter()
        .filter_map(|k| basis.facts.iter().find(|f| &f.key == k))
        .map(|f| EvidenceItem {
            label: f.label.clone(),
            value: f.value.clone(),
        })
        .collect()
}

fn store_insights(
    conn: &Connection,
    basis: &Basis,
    el: Option<&Eligibility>,
    list: &[InsightOut],
    event: &str,
    prov: &Provenance,
    now: &str,
) -> Result<usize> {
    let recent = store::recent_insight_texts(conn, 20)?;
    let mut n = 0;
    for i in list {
        // Cùng một câu đã có gần đây thì không thêm lần nữa.
        if recent.iter().any(|t| t.eq_ignore_ascii_case(&i.text)) {
            continue;
        }
        store::insert_insight(
            conn,
            &NewInsight {
                kind: &i.kind,
                text: &i.text,
                evidence: &evidence_of(basis, &i.evidence_keys),
                evidence_keys: &i.evidence_keys,
                evidence_ids: &evidence_ids(&i.evidence_keys, el),
                event,
            },
            prov,
            now,
        )?;
        n += 1;
    }
    Ok(n)
}

fn store_memory(
    conn: &Connection,
    candidates: &[crate::ai::coach_schema::Candidate],
    memory: &MemoryOut,
    job_id: i64,
    now: &str,
) -> Result<()> {
    if candidates.is_empty() && memory.current_strategy.is_none() {
        return Ok(());
    }
    let mut profile_json = remember::build_sections(candidates, &memory.entries);
    profile_json["current_strategy"] = json!(memory.current_strategy);
    let goal_id = profile::goal::current_goal(conn)?.map(|g| g.id);
    store::save_memory(conn, goal_id, &profile_json, Some(job_id), now)?;
    Ok(())
}

/// `coach_session`: thẻ «Hôm nay» ba lớp, 0–3 nhận định, trí nhớ.
///
/// Kết quả đến muộn (sang ngày khác) thì bỏ thẻ «Hôm nay» nhưng giữ nhận định và trí nhớ (chúng nói về
/// buổi học đã qua, vẫn đúng). Mục tiêu đã đổi trong lúc AI chạy thì bỏ cả thẻ lẫn trí nhớ (chiến
/// lược dựa trên mục tiêu cũ); việc `coach_goal` sẽ cập nhật lại.
pub fn session(
    conn: &Connection,
    job_id: i64,
    input: &SessionInput,
    result: &SessionResult,
    now: &str,
) -> Result<()> {
    let prov = store::provenance(conn, job_id, &input.context, COACH_SESSION_PROMPT_VERSION)?;
    let stale = stale_reason(conn, &input.context, now)?;
    let goal_changed = profile::goal::current_goal(conn)?.map(|g| g.id) != input.context.goal_id;
    match (&stale, local_day_of(now)) {
        (None, Some(day)) => save_brief(
            conn,
            &result.brief,
            &input.basis,
            &input.eligibility,
            day,
            &prov,
            now,
        )?,
        (reason, _) => tracing::info!(
            "bỏ thẻ “Hôm nay” của việc {job_id}: {}",
            reason.as_deref().unwrap_or("không đọc được ngày")
        ),
    }
    store_insights(
        conn,
        &input.basis,
        Some(&input.eligibility),
        &result.insights,
        "session",
        &prov,
        now,
    )?;
    if !goal_changed {
        store_memory(conn, &input.candidates, &result.memory, job_id, now)?;
    }
    Ok(())
}

/// `coach_daily`: lời chào của một ngày. Việc của ngày đã qua (ví dụ codex-server tắt cả ngày rồi chạy
/// lại sáng hôm sau) hoặc dựng trước khi đổi mục tiêu thì bỏ, không ghi: lời đó nói về kế hoạch không
/// còn đúng.
pub fn daily(
    conn: &Connection,
    job_id: i64,
    input: &DailyInput,
    result: &DailyResult,
    now: &str,
) -> Result<()> {
    if let Some(reason) = stale_reason(conn, &input.context, now)? {
        tracing::info!("bỏ lời chào của ngày {}: {reason}", input.day);
        return Ok(());
    }
    let Some(day) = local_day_of(now) else {
        return Ok(());
    };
    let prov = store::provenance(conn, job_id, &input.context, COACH_DAILY_PROMPT_VERSION)?;
    save_brief(
        conn,
        &result.brief,
        &input.basis,
        &input.eligibility,
        day,
        &prov,
        now,
    )
}

/// `coach_goal`: nhận định về mục tiêu mới, trí nhớ và chiến lược.
pub fn goal(
    conn: &Connection,
    job_id: i64,
    input: &GoalInput,
    result: &GoalResult,
    now: &str,
) -> Result<()> {
    let ctx = Context {
        day: local_day_of(now).map(|d| d.to_string()).unwrap_or_default(),
        goal_id: Some(input.goal_id),
        total_logs: 0,
    };
    let prov = store::provenance(conn, job_id, &ctx, COACH_GOAL_PROMPT_VERSION)?;
    store_insights(
        conn,
        &input.basis,
        None,
        &result.insights,
        "goal",
        &prov,
        now,
    )?;
    store_memory(conn, &input.candidates, &result.memory, job_id, now)?;
    Ok(())
}

/// `coach_weekly`: báo cáo tuần (số liệu do code tính), đánh giá đề xuất trước (kết luận do code
/// tính, chữ giải thích của AI), và tối đa một đề xuất mới chờ sếp duyệt.
pub fn weekly(
    conn: &Connection,
    job_id: i64,
    input: &WeeklyInput,
    result: &WeeklyResult,
    now: &str,
) -> Result<()> {
    let review = match (&input.review, &result.review_text) {
        (Some(r), Some(text)) => {
            // Chữ của AI đi kèm kết luận và con số do code tính.
            let mut evaluation = r.evaluation.clone();
            evaluation["verdict"] = json!(r.verdict);
            evaluation["text"] = json!(text);
            evaluation["numbers"] = json!(r.numbers);
            proposal::set_evaluation(conn, r.proposal_id, &evaluation)?;
            Some(weekly::review_json(&r.title, &r.verdict, text))
        }
        _ => None,
    };
    store::save_report(
        conn,
        &store::NewReport {
            week_start: &input.week_start,
            headline: &result.headline,
            metrics: &weekly::metrics_json(&input.metrics),
            wins: &result.wins,
            focus: &result.focus,
            strategy: &result.strategy,
            review_of_previous: review.as_ref(),
            evidence: &evidence_of(&input.basis, &result.evidence_keys),
            job_id: Some(job_id),
        },
        now,
    )?;
    if let Some(p) = &result.proposal {
        // Trong lúc việc chờ có thể đã có đề xuất khác: tối đa một đề xuất chờ duyệt.
        if !proposal::has_pending(conn)? {
            let (kind, change) = match (&p.mix, input.mix) {
                (Some(m), Some(current)) => (
                    proposal::KIND_MIX,
                    proposal::mix_change(
                        current,
                        Mix {
                            words: m.words,
                            kanji: m.kanji,
                            grammar: m.grammar,
                        },
                    ),
                ),
                _ => (
                    proposal::KIND_METHOD,
                    proposal::method_change(p.method_text.as_deref().unwrap_or_default()),
                ),
            };
            proposal::insert(
                conn,
                &proposal::NewProposal {
                    kind,
                    title: &p.title,
                    rationale: &p.rationale,
                    evidence: &evidence_of(&input.basis, &p.evidence_keys),
                    change: &change,
                    duration_days: p.duration_days,
                    week_start: Some(&input.week_start),
                    job_id: Some(job_id),
                },
                now,
            )?;
        }
    }
    Ok(())
}
