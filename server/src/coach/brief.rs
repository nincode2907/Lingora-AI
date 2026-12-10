//! Thẻ «Hôm nay» của Coach (`GET /api/coach/brief`): chữ AI đã lưu nếu còn mới, không thì thẻ do code
//! viết từ bằng chứng (`source: "rule"`). Không bao giờ gọi AI.
//!
//! Trạng thái:
//! - `analyzing`: ai đó đang chạy hoặc chờ chạy lần đầu một việc Coach (và codex-server đã nối).
//! - `ready`: có thẻ (AI còn mới, hoặc thẻ do code viết).
//! - `needs_data`: chưa đủ dữ liệu để nhận định và không có gì khác đáng nói.
//! - `offline`: codex-server chưa nối hoặc việc Coach gần đây không chạy được, và không có thẻ AI còn mới;
//!   thẻ do code viết (nếu có) vẫn hiện kèm.
//! - `idle`: không có việc nào cần nhắc.

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::Connection;
use serde_json::{json, Value};

use super::evidence::{self, Gathered};
use super::{store, EvidenceItem, BRIEF_FRESH_HOURS, MIN_TOTAL_ANSWERS};

/// Việc Coach lỗi trong chừng này giờ gần nhất thì coi codex-server đang không dùng được.
const FAILURE_LOOKBACK_HOURS: i64 = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RuleKind {
    /// Có việc nên làm (thẻ đến hạn, quay lại sau quãng nghỉ).
    Content,
    /// Không có gì cần nhắc.
    Idle,
    /// Chưa đủ dữ liệu.
    NeedsData,
}

struct Rule {
    kind: RuleKind,
    title: String,
    message: Option<String>,
    evidence: Vec<EvidenceItem>,
    action: Option<Value>,
}

fn quick_action(label: &str) -> Value {
    json!({ "label": label, "href": "#/quick", "minutes": 5 })
}

fn item(label: &str, value: String) -> EvidenceItem {
    EvidenceItem {
        label: label.into(),
        value,
    }
}

/// Câu nói còn thiếu dữ liệu gì (`None` khi đã đủ).
pub fn needs_text(g: &Gathered) -> Option<String> {
    (!g.snap.enough_overall()).then(|| {
        format!(
            "Cần thêm khoảng {} lượt trả lời để em nhận định (em chỉ nói khi có đủ số liệu, tối thiểu {} lượt trong 14 ngày).",
            g.snap.answers_missing(),
            MIN_TOTAL_ANSWERS
        )
    })
}

fn rule(g: &Gathered) -> Rule {
    let due = g.extras.due_now.unwrap_or(0);
    let due_item = item("Thẻ đến hạn", due.to_string());
    if let Some(d) = g.snap.on_break() {
        return Rule {
            kind: RuleKind::Content,
            title: "Chào mừng sếp quay lại".into(),
            message: Some(format!(
                "Sếp nghỉ {d} ngày rồi. Không cần học bù hết hôm nay: 5 phút ôn những thẻ quan trọng nhất là đủ."
            )),
            evidence: vec![item("Đã nghỉ", format!("{d} ngày")), due_item],
            action: Some(quick_action("Ôn 5 phút")),
        };
    }
    if due > 0 {
        return Rule {
            kind: RuleKind::Content,
            title: "Kế hoạch hôm nay đã sẵn sàng".into(),
            message: Some(format!(
                "Sếp có {due} thẻ đến hạn; em đề xuất ôn trước rồi học mới."
            )),
            evidence: vec![due_item],
            action: Some(quick_action("Bắt đầu cùng Coach")),
        };
    }
    if !g.snap.enough_overall() {
        return Rule {
            kind: RuleKind::NeedsData,
            title: "Em đang làm quen với cách học của sếp".into(),
            message: None,
            evidence: vec![],
            action: None,
        };
    }
    let studied_today = g.snap.days_since_last == Some(0);
    Rule {
        kind: RuleKind::Idle,
        title: if studied_today {
            "Hôm nay sếp đã xong phần ôn".into()
        } else {
            "Hôm nay chưa có thẻ nào đến hạn".into()
        },
        message: Some(if studied_today {
            "Không còn thẻ nào đến hạn. Sếp có thể nghỉ, hoặc học thêm bài mới nếu còn sức.".into()
        } else {
            "Chưa có thẻ nào đến hạn. Sếp học bài mới theo lộ trình khi sếp sẵn sàng.".into()
        }),
        evidence: vec![due_item],
        action: None,
    }
}

#[allow(clippy::too_many_arguments)]
fn card(
    state: &str,
    title: &str,
    message: Option<&str>,
    source: &str,
    evidence: Value,
    action: Option<Value>,
    needs: Option<String>,
    generated_at: Option<String>,
) -> Value {
    json!({
        "state": state,
        "title": title,
        "message": message,
        "source": source,
        "evidence": evidence,
        "action": action,
        "needs": needs,
        "generated_at": generated_at,
    })
}

/// Thẻ «Hôm nay». `ai_enabled`: đã nối codex-server. Chỉ đọc.
pub fn brief(
    conn: &Connection,
    now: DateTime<Utc>,
    today: NaiveDate,
    ai_enabled: bool,
) -> Result<Value> {
    let g = evidence::gather(conn, now, today, false)?;
    let needs = needs_text(&g);
    let stored = store::latest_brief(conn)?
        .filter(|b| now - b.generated_at <= Duration::hours(BRIEF_FRESH_HOURS));
    let analyzing = ai_enabled && store::analyzing(conn)?;
    let ai_down =
        !ai_enabled || store::recent_failures(conn, now - Duration::hours(FAILURE_LOOKBACK_HOURS))?;
    let r = rule(&g);
    let rule_evidence = serde_json::to_value(&r.evidence)?;

    // Chữ hiện ra: thẻ AI còn mới thì dùng, không thì thẻ do code viết.
    let ai_card = |state: &str| {
        stored.as_ref().map(|b| {
            card(
                state,
                &b.title,
                Some(&b.message),
                "ai",
                b.evidence.clone(),
                b.action.clone(),
                needs.clone(),
                Some(db_ts(b.generated_at)),
            )
        })
    };
    if analyzing {
        let (message, source, evidence, action, generated_at) = match &stored {
            Some(b) => (
                Some(b.message.clone()),
                "ai",
                b.evidence.clone(),
                b.action.clone(),
                Some(db_ts(b.generated_at)),
            ),
            None => (
                r.message.clone(),
                "rule",
                rule_evidence,
                r.action.clone(),
                None,
            ),
        };
        return Ok(card(
            "analyzing",
            "Em đang xem lại buổi học của sếp",
            message.as_deref(),
            source,
            evidence,
            action,
            needs,
            generated_at,
        ));
    }
    if let Some(c) = ai_card("ready") {
        return Ok(c);
    }
    let state = match r.kind {
        RuleKind::NeedsData => "needs_data",
        _ if ai_down => "offline",
        RuleKind::Content => "ready",
        RuleKind::Idle => "idle",
    };
    Ok(card(
        state,
        &r.title,
        r.message.as_deref(),
        "rule",
        rule_evidence,
        r.action,
        needs,
        None,
    ))
}

fn db_ts(t: DateTime<Utc>) -> String {
    crate::db::ts(t)
}
