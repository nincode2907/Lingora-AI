//! Ghi kết quả việc AI của Coach đã qua kiểm khuôn (`ai::coach_schema`) vào các bảng `coach_*`.
//!
//! Chạy trong giao dịch của việc AI: lỗi ở đây thì không ghi gì (việc thử lại sau). Căn cứ của mọi
//! thứ được lưu lấy từ sự kiện trong đầu vào của việc (số liệu code đã tính), không phải chữ của AI.
//! Coach không sửa dữ liệu học ở đây.

use anyhow::Result;
use rusqlite::Connection;
use serde_json::json;

use super::{proposal, remember, store, weekly, EvidenceItem};
use crate::ai::coach_schema::{
    Basis, GoalInput, GoalResult, InsightOut, MemoryOut, SessionInput, SessionResult, WeeklyInput,
    WeeklyResult,
};
use crate::planner::strategy::Mix;
use crate::profile;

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
    list: &[InsightOut],
    event: &str,
    job_id: i64,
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
            &i.kind,
            &i.text,
            &evidence_of(basis, &i.evidence_keys),
            event,
            Some(job_id),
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

/// `coach_session`: thẻ «Hôm nay», 0–3 nhận định, trí nhớ.
pub fn session(
    conn: &Connection,
    job_id: i64,
    input: &SessionInput,
    result: &SessionResult,
    now: &str,
) -> Result<()> {
    let action = json!({ "label": "Bắt đầu cùng Coach", "href": "#/quick", "minutes": 5 });
    store::save_brief(
        conn,
        &result.brief.title,
        &result.brief.message,
        &evidence_of(&input.basis, &result.brief.evidence_keys),
        Some(&action),
        Some(job_id),
        now,
    )?;
    store_insights(conn, &input.basis, &result.insights, "session", job_id, now)?;
    store_memory(conn, &input.candidates, &result.memory, job_id, now)?;
    Ok(())
}

/// `coach_goal`: nhận định về mục tiêu mới, trí nhớ và chiến lược.
pub fn goal(
    conn: &Connection,
    job_id: i64,
    input: &GoalInput,
    result: &GoalResult,
    now: &str,
) -> Result<()> {
    store_insights(conn, &input.basis, &result.insights, "goal", job_id, now)?;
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
