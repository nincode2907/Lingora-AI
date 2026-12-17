//! Thẻ «Hôm nay» của Coach (`GET /api/coach/brief`). Không bao giờ gọi AI.
//!
//! Thẻ có ba lớp, mỗi lớp một nguồn và một luật hết hiệu lực riêng:
//! - Số liệu trực tiếp (`live`): code soạn lại mỗi lần đọc (thẻ đến hạn, lỗ hổng, bài mới, đã xong
//!   buổi học ngắn chưa). AI không viết con số nào.
//! - Nhận định (`insight`): AI viết (việc `coach_daily`, `coach_session`) hoặc code soạn. Lời AI còn
//!   dùng khi bằng chứng còn đúng: nhận định về mục sai hết hiệu lực khi các mục đó đã được trả lời đúng
//!   lại; các loại khác dùng trong đúng ngày được viết.
//! - Chiến lược (`strategy`): AI viết hoặc code soạn. Lời AI còn dùng khi chiến lược còn hợp với kế
//!   hoạch lúc đọc (`eligibility::strategy_holds`) và mục tiêu chưa đổi.
//!
//! Lớp AI hết hiệu lực thì lớp đó dùng lời do code soạn; sếp trả lời thêm một câu không làm mất cả lời
//! AI. Nút hành động luôn do code chọn lúc đọc.
//!
//! Lời do code soạn đi theo cách lập luận của văn mẫu (`docs/coach-mau.md`): nối buổi trước với hôm
//! nay, quyết định của hôm nay và lý do, rồi số liệu và một việc làm được ngay. Không nhận xét độ đều
//! đặn khi sếp mới dùng app.
//!
//! Trạng thái:
//! - `analyzing`: một việc Coach đang chờ hoặc đang chạy (và codex-server đã nối).
//! - `ready`: có lời (lớp AI còn hiệu lực, hoặc lời do code soạn có việc để nói).
//! - `needs_data`: chưa đủ dữ liệu để nhận định và không có gì khác đáng nói.
//! - `offline`: codex-server chưa nối hoặc việc Coach gần đây không chạy được, và không có lớp AI nào
//!   còn hiệu lực; lời do code soạn vẫn hiện.
//! - `idle`: không có việc nào cần nhắc.

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Value};

use super::eligibility::{strategy_holds, InsightType, StrategyType};
use super::evidence::{self, new_items_text, short_day, Gathered, LastDay};
use super::quality;
use super::state::{self, LearnerState};
use super::store::{self, StoredBrief};
use super::{EvidenceItem, BRIEF_FRESH_HOURS, MIN_TOTAL_ANSWERS};
use crate::planner::{self, today::PlanCounts};

/// Việc Coach lỗi trong chừng này giờ gần nhất thì coi codex-server đang không dùng được.
const FAILURE_LOOKBACK_HOURS: i64 = 24;
/// Từ chừng này thẻ ôn đến hạn trở xuống là «lịch ôn nhẹ»: dành thời gian cho bài mới.
pub const LIGHT_REVIEW: i64 = 5;
/// Từ chừng này thẻ ôn đến hạn trở lên là «lịch ôn nặng»: ôn trước, bài mới để sau.
pub const HEAVY_REVIEW: i64 = 40;
/// Số mục cần củng cố được nêu tên trong lời chào.
const NAMED_WEAK: usize = 2;
/// «Nhận xét sau buổi gần nhất» chỉ hiện cho thẻ AI viết trong chừng này ngày trước.
const PREVIOUS_MAX_DAYS: i64 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleKind {
    /// Có việc nên làm.
    Content,
    /// Không có gì cần nhắc.
    Idle,
    /// Chưa đủ dữ liệu.
    NeedsData,
}

/// Một lớp lời do code soạn: loại (cùng bộ loại với lời AI) và chữ.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer<T> {
    pub kind: T,
    pub text: String,
}

fn layer<T>(kind: T, text: impl Into<String>) -> Option<Layer<T>> {
    Some(Layer {
        kind,
        text: text.into(),
    })
}

/// Lời do code soạn, theo ba lớp.
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub kind: RuleKind,
    pub title: String,
    pub insight: Option<Layer<InsightType>>,
    pub strategy: Option<Layer<StrategyType>>,
    /// Số liệu trực tiếp và một việc làm được ngay.
    pub live: Option<String>,
    pub evidence: Vec<EvidenceItem>,
}

impl Rule {
    /// Ba lớp ghép thành một lời (`None` khi không có lớp nào).
    pub fn message(&self) -> Option<String> {
        join(&[
            self.insight.as_ref().map(|l| l.text.as_str()),
            self.strategy.as_ref().map(|l| l.text.as_str()),
            self.live.as_deref(),
        ])
    }
}

fn join(parts: &[Option<&str>]) -> Option<String> {
    let v: Vec<&str> = parts
        .iter()
        .flatten()
        .copied()
        .filter(|s| !s.trim().is_empty())
        .collect();
    (!v.is_empty()).then(|| v.join(" "))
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

/// «hôm qua» hoặc «ngày 08/12».
fn when(day: NaiveDate, today: NaiveDate) -> String {
    if day + Duration::days(1) == today {
        "hôm qua".to_string()
    } else {
        format!("ngày {}", short_day(day))
    }
}

/// Nhận định nối buổi trước với hôm nay (`None` khi không có buổi trước).
fn continuity(
    last: Option<&LastDay>,
    today: NaiveDate,
    day_number: Option<i64>,
) -> Option<Layer<InsightType>> {
    let l = last.filter(|l| l.day < today)?;
    let w = when(l.day, today);
    if !l.weak.is_empty() {
        let names: Vec<&str> = l
            .weak
            .iter()
            .take(NAMED_WEAK)
            .map(|i| i.text.as_str())
            .collect();
        let more = if l.weak.len() > NAMED_WEAK { "…" } else { "" };
        return layer(
            InsightType::RecentMistakes,
            format!(
                "Buổi {w} còn {} mục cần củng cố ({}{more}); chúng sẽ quay lại sớm trong lượt ôn.",
                l.weak.len(),
                names.join(", ")
            ),
        );
    }
    if day_number == Some(2) {
        return layer(
            InsightType::EarlyLearning,
            "Hôm qua sếp đã bắt đầu hành trình.",
        );
    }
    layer(
        InsightType::RecentMistakes,
        format!(
            "Buổi {w} sếp trả lời đúng {}/{} lượt, không có mục nào phải dùng gợi ý.",
            l.correct, l.answers
        ),
    )
}

/// Lớp số liệu trực tiếp: phần còn lại của kế hoạch hôm nay và một việc làm được ngay. `None` khi
/// không còn việc bắt buộc nào.
pub fn live_line(p: &PlanCounts) -> Option<String> {
    let mut bits = Vec::new();
    if p.review_left > 0 {
        bits.push(format!("{} thẻ đến hạn", p.review_left));
    }
    if p.gap_left > 0 {
        bits.push(format!("{} thẻ lấp lỗ hổng", p.gap_left));
    }
    if p.new_cards_left > 0 {
        let new = new_items_text(p);
        bits.push(if new.is_empty() {
            format!("{} thẻ mới", p.new_cards_left)
        } else {
            format!("{} thẻ mới ({new})", p.new_cards_left)
        });
    }
    let list = match bits.len() {
        0 => return None,
        1 => bits.remove(0),
        _ => {
            let last = bits.pop().unwrap_or_default();
            format!("{} và {last}", bits.join(", "))
        }
    };
    let next = if p.quick_done {
        "Sếp đã xong buổi học ngắn hôm nay; phần còn lại không cần vội."
    } else if p.new_cards_left > 0 {
        // Daily Classroom: có kiến thức mới thì vào bài học hôm nay (giới thiệu trước khi hỏi).
        "Mình vào bài học hôm nay nhé, em giới thiệu từng mục trước khi hỏi."
    } else {
        "Mình bắt đầu bằng 5 phút nhé."
    };
    Some(format!("Còn {list}. {next}"))
}

/// Lời do code soạn: nhận định nối buổi trước, chiến lược của hôm nay kèm lý do, số liệu trực tiếp.
pub fn compose(g: &Gathered, plan: &PlanCounts, today: NaiveDate) -> Rule {
    let p = plan;
    let new_txt = new_items_text(p);
    let work_left = p.review_left + p.gap_left + p.new_cards_left > 0;
    let mut evidence = Vec::new();
    if let Some(n) = g.snap.day_number {
        evidence.push(item("Ngày dùng Lingora", format!("ngày {n}")));
    }
    evidence.push(item("Thẻ đến hạn", p.review_left.to_string()));
    if p.gap_left > 0 {
        evidence.push(item("Thẻ lấp lỗ hổng", p.gap_left.to_string()));
    }
    if p.new_cards_left > 0 {
        let v = if new_txt.is_empty() {
            format!("{} thẻ", p.new_cards_left)
        } else {
            format!("{} thẻ · {new_txt}", p.new_cards_left)
        };
        evidence.push(item("Bài mới", v));
    }
    let live = live_line(p);

    // Chưa học lần nào mà đã có bài để học.
    if g.snap.day_number.is_none() && work_left {
        return Rule {
            kind: RuleKind::Content,
            title: "Bắt đầu hành trình".into(),
            insight: layer(InsightType::EarlyLearning, "Hôm nay là buổi đầu tiên."),
            strategy: layer(
                StrategyType::Observe,
                "Em sẽ quan sát cách sếp trả lời để chuẩn bị bài cho những ngày sau.",
            ),
            live,
            evidence,
        };
    }
    // Quay lại sau quãng nghỉ.
    if let Some(d) = g.snap.on_break() {
        let mut ev = vec![item("Đã nghỉ", format!("{d} ngày"))];
        ev.extend(evidence.into_iter().filter(|e| e.label == "Thẻ đến hạn"));
        return Rule {
            kind: RuleKind::Content,
            title: "Chào mừng sếp quay lại".into(),
            insight: layer(
                InsightType::BreakReturn,
                format!("Sếp nghỉ {d} ngày rồi. Những gì sếp đã học vẫn còn giá trị."),
            ),
            strategy: layer(
                StrategyType::LightReturn,
                "Không cần học bù hết hôm nay; ôn những thẻ quan trọng nhất trước là đủ.",
            ),
            live,
            evidence: ev,
        };
    }

    let insight = if p.studied_today {
        None
    } else {
        continuity(g.extras.last_day.as_ref(), today, g.snap.day_number)
    };
    let r = p.review_left;
    let (kind, title, strategy) = if !work_left {
        if p.studied_today {
            (
                RuleKind::Idle,
                "Hôm nay sếp đã xong phần chính",
                layer(
                    StrategyType::Rest,
                    "Không còn việc bắt buộc nào. Sếp có thể nghỉ, hoặc học thêm 5 phút nếu còn sức.",
                ),
            )
        } else if !g.snap.enough_overall() {
            (
                RuleKind::NeedsData,
                "Em đang làm quen với cách học của sếp",
                None,
            )
        } else {
            (
                RuleKind::Idle,
                "Hôm nay chưa có thẻ nào đến hạn",
                layer(
                    StrategyType::Rest,
                    "Chưa có thẻ nào đến hạn. Sếp học bài mới theo lộ trình khi sẵn sàng.",
                ),
            )
        }
    } else if p.gap_left > 0 {
        (
            RuleKind::Content,
            "Hôm nay tập trung củng cố",
            layer(
                StrategyType::ConsolidateFirst,
                "Em muốn xử lý phần lấp lỗ hổng trước khi mở rộng kiến thức mới.",
            ),
        )
    } else if r <= LIGHT_REVIEW && p.new_cards_left > 0 {
        let lead = if r == 0 {
            "Hôm nay chưa có thẻ nào đến hạn"
        } else {
            "Lịch ôn hôm nay nhẹ"
        };
        (
            RuleKind::Content,
            "Lịch ôn nhẹ, mình học thêm cái mới",
            layer(
                StrategyType::LearnNew,
                format!("{lead}, nên mình dành phần lớn thời gian cho kiến thức mới."),
            ),
        )
    } else if r >= HEAVY_REVIEW {
        (
            RuleKind::Content,
            "Hôm nay ưu tiên ôn",
            layer(
                StrategyType::ReviewFirst,
                if p.new_cards_left > 0 {
                    "Ôn đúng hạn giữ được những gì sếp đã học, nên em xếp phần ôn trước; bài mới để sau khi ôn xong."
                } else {
                    "Ôn đúng hạn giữ được những gì sếp đã học, nên hôm nay mình tập trung ôn."
                },
            ),
        )
    } else if p.new_cards_left > 0 {
        (
            RuleKind::Content,
            "Ôn trước, rồi học mới",
            layer(
                StrategyType::ReviewThenNew,
                "Ôn đúng hạn giúp nhớ lâu hơn, nên em xếp phần ôn trước rồi tới bài mới.",
            ),
        )
    } else {
        (
            RuleKind::Content,
            "Hôm nay tập trung ôn",
            layer(
                StrategyType::ReviewFirst,
                "Ôn đúng hạn giúp nhớ lâu hơn, nên hôm nay mình tập trung ôn.",
            ),
        )
    };
    if let Some(l) = g.extras.last_day.as_ref().filter(|l| l.day < today) {
        evidence.push(item(
            "Buổi gần nhất",
            format!("{}: đúng {}/{}", short_day(l.day), l.correct, l.answers),
        ));
    }
    Rule {
        kind,
        title: title.into(),
        insight,
        strategy,
        live,
        evidence,
    }
}

/// Nút chính theo trạng thái lúc đọc.
pub fn action_for(plan: &PlanCounts) -> Value {
    let work_left = plan.review_left + plan.gap_left + plan.new_cards_left > 0;
    if work_left && plan.quick_done {
        json!({ "label": "Tiếp tục học", "href": "#/review" })
    } else if plan.new_cards_left > 0 {
        // Có kiến thức mới: bài học hôm nay (Ôn tập giới thiệu từng mục trước khi hỏi), không phải 5 phút.
        json!({ "label": "Bắt đầu bài học hôm nay", "href": "#/review" })
    } else if work_left {
        // Chỉ còn thẻ đến hạn: nói đúng số thẻ, không mở gói 5 phút khi chỉ còn một thẻ.
        let n = plan.review_left + plan.gap_left;
        json!({ "label": format!("Ôn {n} thẻ đến hạn"), "href": "#/review" })
    } else if plan.studied_today {
        json!({ "label": "Học thêm", "href": "#/quick", "minutes": 5 })
    } else {
        // Chưa học hôm nay mà không có thẻ nào: 5 phút Quick.
        json!({ "label": "Bắt đầu học", "href": "#/quick", "minutes": 5 })
    }
}

/// Thẻ «Tiếp nối từ buổi trước»: mục cần củng cố của ngày học gần nhất trước hôm nay.
fn followup(last: Option<&LastDay>, today: NaiveDate) -> Value {
    match last.filter(|l| l.day < today && !l.weak.is_empty()) {
        Some(l) => json!({
            "day": l.day.to_string(),
            "when": when(l.day, today),
            "items": l.weak,
        }),
        None => Value::Null,
    }
}

// ---------------------------------------------------------------------------------------------
// Lớp AI đã lưu

/// Một lớp lời theo dạng API: loại, chữ, nguồn (`ai`, `rule`), căn cứ, lúc viết (lời AI).
fn layer_view<T: Serialize>(l: &Layer<T>) -> Value {
    json!({
        "type": l.kind,
        "text": l.text,
        "source": "rule",
        "evidence": [],
        "generated_at": null,
    })
}

fn stored_layer_view(v: &Value, generated_at: &str) -> Value {
    json!({
        "type": v["type"],
        "text": v["text"],
        "source": "ai",
        "evidence": v.get("evidence").cloned().unwrap_or_else(|| json!([])),
        "generated_at": generated_at,
    })
}

/// Các lớp AI còn hiệu lực của một thẻ đã lưu (cùng ngày, trong hạn giờ).
struct AiLayers {
    title: Option<String>,
    insight: Option<Value>,
    strategy: Option<Value>,
}

fn ai_layers(
    conn: &Connection,
    b: &StoredBrief,
    plan: &PlanCounts,
    learner: &LearnerState,
    goal_id: Option<i64>,
    last_day_ago: Option<i64>,
    now: DateTime<Utc>,
) -> Result<AiLayers> {
    let empty = Value::Null;
    let view = |v: &Value, at: &str| {
        let mut out = stored_layer_view(v, at);
        // Thẻ soạn trước khi có luật «hôm qua» cũng phải nói đúng ngày.
        if let Some(t) = v["text"].as_str() {
            out["text"] = json!(quality::fix_yesterday(t, last_day_ago));
        }
        out
    };
    let layers = b.layers.as_ref().unwrap_or(&empty);
    let generated_at = db_ts(b.generated_at);
    let ids_of = |v: &Value| -> Vec<i64> {
        serde_json::from_value(v["evidence_ids"].clone()).unwrap_or_default()
    };
    // Mục cần củng cố mà lời AI nói tới: còn lỗ hổng nào chưa khắc phục không. Trả lời đúng ngay sau
    // khi xem đáp án chưa tính; phải tự nhớ đúng sau khoảng nghỉ. Lâu không học thì lỗ hổng là “chưa
    // kiểm chứng”, vẫn chưa xong (`assessment::weak::GapStatus`), không mất đi như đã khắc phục.
    let mut ids = ids_of(&layers["insight"]);
    ids.extend(ids_of(&layers["strategy"]));
    ids.sort_unstable();
    ids.dedup();
    let unresolved = if ids.is_empty() {
        false
    } else {
        let statuses =
            crate::assessment::weak::gap_statuses(conn, &ids, now, super::GAP_LOOKBACK_DAYS)?;
        ids.iter()
            .any(|id| statuses.get(id).is_some_and(|s| !s.resolved()))
    };
    // Lượt trả lời làm căn cứ bị vô hiệu sau lúc viết (bài sai đề): lời nói về mục đó hết hiệu lực.
    let voided = crate::memory::voided_after(conn, b.generated_at)?;
    let tainted = |v: &Value| ids_of(v).iter().any(|i| voided.contains(i));
    let insight = layers
        .get("insight")
        .filter(|v| !v.is_null() && !tainted(v))
        .and_then(|i| {
            let kind: InsightType = serde_json::from_value(i["type"].clone()).ok()?;
            // Nhận định về mục sai hết đúng khi mọi lỗ hổng nó nói tới đã được củng cố.
            let valid = kind != InsightType::RecentMistakes || ids_of(i).is_empty() || unresolved;
            valid.then(|| view(i, &generated_at))
        });
    // Mục tiêu đã đổi sau lúc xếp việc: chiến lược dựa trên mục tiêu cũ.
    let goal_same = b
        .context
        .as_deref()
        .and_then(super::goal_of_context)
        .is_none_or(|g| g == goal_id);
    let strategy = layers
        .get("strategy")
        .filter(|v| !v.is_null() && !tainted(v))
        .and_then(|s| {
            let kind: StrategyType = serde_json::from_value(s["type"].clone()).ok()?;
            (goal_same && strategy_holds(kind, plan, unresolved, learner))
                .then(|| view(s, &generated_at))
        });
    Ok(AiLayers {
        title: strategy
            .is_some()
            .then(|| quality::fix_yesterday(&b.title, last_day_ago)),
        insight,
        strategy,
    })
}

/// «Nhận xét sau buổi gần nhất»: thẻ AI của một ngày trước (tối đa [`PREVIOUS_MAX_DAYS`] ngày), chỉ
/// phần nhận định (chiến lược của ngày đó đã cũ). Thẻ cũ (trước khi tách lớp) hiện cả lời.
fn previous(conn: &Connection, today: NaiveDate) -> Result<Value> {
    let Some(b) = store::latest_brief_before(conn, planner::day_start_utc(today))? else {
        return Ok(Value::Null);
    };
    let day = b.day.unwrap_or_else(|| planner::local_day(b.generated_at));
    if day >= today || (today - day).num_days() > PREVIOUS_MAX_DAYS {
        return Ok(Value::Null);
    }
    let text = match &b.layers {
        Some(l) => match l["insight"]["text"].as_str() {
            Some(t) => t.to_string(),
            None => return Ok(Value::Null),
        },
        None => b.message.clone(),
    };
    Ok(json!({
        "day": day.to_string(),
        "when": when(day, today),
        "title": b.title,
        "text": text,
        "source": "ai",
        "generated_at": db_ts(b.generated_at),
    }))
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
    let plan = planner::today::plan_counts(conn, now, today)?;
    let mut g = evidence::gather(conn, now, today, false)?;
    evidence::add_plan(&mut g, plan);
    let learner = state::learner_state(&g, &plan);
    let needs = needs_text(&g);
    let r = compose(&g, &plan, today);
    let goal_id = crate::profile::goal::current_goal(conn)?.map(|g| g.id);
    // Thẻ AI dùng được: có lớp (thẻ cũ thì không), dành cho hôm nay, còn trong hạn giờ.
    let stored = store::latest_brief(conn)?.filter(|b| {
        b.layers.is_some()
            && b.day == Some(today)
            && now - b.generated_at <= Duration::hours(BRIEF_FRESH_HOURS)
    });
    let ai = match &stored {
        Some(b) => Some(ai_layers(
            conn,
            b,
            &plan,
            &learner,
            goal_id,
            g.last_day_ago(today),
            now,
        )?),
        None => None,
    };
    let ai_used = ai
        .as_ref()
        .is_some_and(|a| a.insight.is_some() || a.strategy.is_some());
    let insight = ai
        .as_ref()
        .and_then(|a| a.insight.clone())
        .or_else(|| r.insight.as_ref().map(layer_view));
    let strategy = ai
        .as_ref()
        .and_then(|a| a.strategy.clone())
        .or_else(|| r.strategy.as_ref().map(layer_view));
    let live = r
        .live
        .as_ref()
        .map(|t| json!({ "text": t, "source": "code" }));
    let message = join(&[
        insight.as_ref().and_then(|l| l["text"].as_str()),
        strategy.as_ref().and_then(|l| l["text"].as_str()),
        r.live.as_deref(),
    ]);

    let analyzing = ai_enabled && store::analyzing(conn)?;
    let ai_down =
        !ai_enabled || store::recent_failures(conn, now - Duration::hours(FAILURE_LOOKBACK_HOURS))?;
    let state = if analyzing {
        "analyzing"
    } else if ai_used {
        "ready"
    } else {
        match r.kind {
            RuleKind::NeedsData => "needs_data",
            _ if ai_down => "offline",
            RuleKind::Content => "ready",
            RuleKind::Idle => "idle",
        }
    };
    let title = if analyzing {
        if crate::ai::open_jobs(conn, crate::ai::schema::KIND_COACH_DAILY)? > 0 {
            "Em đang chuẩn bị cho hôm nay".to_string()
        } else {
            "Em đang xem lại buổi học của sếp".to_string()
        }
    } else {
        ai.as_ref()
            .and_then(|a| a.title.clone())
            .unwrap_or_else(|| r.title.clone())
    };
    let message = if state == "needs_data" { None } else { message };
    let used = stored.as_ref().filter(|_| ai_used);
    let mut out = card(
        state,
        &title,
        message.as_deref(),
        if ai_used { "ai" } else { "rule" },
        serde_json::to_value(&r.evidence)?,
        Some(action_for(&plan)),
        needs,
        used.map(|b| db_ts(b.generated_at)),
    );
    out["layers"] = json!({
        "insight": insight,
        "strategy": strategy,
        "live": live,
    });
    out["learner"] = learner.view();
    out["provenance"] = match used {
        Some(b) => json!({
            "model": b.model,
            "reasoning": b.reasoning,
            "prompt_version": b.prompt_version,
            "context": b.context,
        }),
        None => Value::Null,
    };
    out["previous"] = if ai_used {
        Value::Null
    } else {
        previous(conn, today)?
    };
    out["day_number"] = json!(g.snap.day_number);
    out["followup"] = followup(g.extras.last_day.as_ref(), today);
    out["plan"] = serde_json::to_value(plan)?;
    Ok(out)
}

fn db_ts(t: DateTime<Utc>) -> String {
    crate::db::ts(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assessment::weak::{WeakItem, WeakReason};
    use crate::coach::evidence::{Extras, Snapshot};
    use crate::planner::today::ItemsByKind;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn gathered(first: Option<&str>, today: NaiveDate, last: Option<LastDay>) -> Gathered {
        let last_answer = first.map(|_| today - Duration::days(1));
        let snap =
            Snapshot::compute(&[], today, today, last_answer).with_start(first.map(d), today);
        let extras = Extras {
            last_day: last,
            ..Extras::default()
        };
        Gathered {
            facts: evidence::facts(&snap, &extras),
            snap,
            extras,
            total_logs: 0,
        }
    }

    fn weak(text: &str, reading: &str, reason: WeakReason, skill: &str) -> WeakItem {
        WeakItem {
            item_id: 1,
            kind: "word".into(),
            text: text.into(),
            reading: Some(reading.into()),
            meaning: None,
            reason,
            skill: skill.into(),
            note: crate::assessment::weak::note_of(reason, skill),
            cause: None,
        }
    }

    fn plan(review: i64, gaps: i64, new_cards: i64, w: i64, k: i64, gr: i64) -> PlanCounts {
        PlanCounts {
            review_left: review,
            gap_left: gaps,
            new_cards_left: new_cards,
            new_items: ItemsByKind {
                words: w,
                kanji: k,
                grammar: gr,
            },
            quick_done: false,
            studied_today: false,
            new_cards_done: 0,
        }
    }

    #[test]
    fn day_two_links_yesterday_and_uses_a_light_review_day_for_new_items() {
        let today = d("2026-12-11");
        let last = LastDay {
            day: d("2026-12-10"),
            answers: 15,
            correct: 12,
            weak: vec![
                weak("以上", "いじょう", WeakReason::Wrong, "meaning"),
                weak("変わる", "かわる", WeakReason::Hinted, "reading"),
            ],
        };
        let g = gathered(Some("2026-12-10"), today, Some(last));
        let r = compose(&g, &plan(1, 0, 12, 4, 2, 2), today);
        assert_eq!(r.kind, RuleKind::Content);
        assert_eq!(r.title, "Lịch ôn nhẹ, mình học thêm cái mới");
        let i = r.insight.as_ref().unwrap();
        assert_eq!(i.kind, InsightType::RecentMistakes);
        assert!(
            i.text
                .starts_with("Buổi hôm qua còn 2 mục cần củng cố (以上, 変わる)"),
            "{}",
            i.text
        );
        let s = r.strategy.as_ref().unwrap();
        assert_eq!(s.kind, StrategyType::LearnNew);
        assert_eq!(
            s.text,
            "Lịch ôn hôm nay nhẹ, nên mình dành phần lớn thời gian cho kiến thức mới."
        );
        // Con số nằm ở lớp số liệu trực tiếp.
        assert_eq!(
            r.live.as_deref(),
            Some("Còn 1 thẻ đến hạn và 12 thẻ mới (4 từ, 2 chữ Hán và 2 mẫu). Mình vào bài học hôm nay nhé, em giới thiệu từng mục trước khi hỏi.")
        );
        let m = r.message().unwrap();
        for bad in ["thưa", "đều đặn"] {
            assert!(!m.contains(bad), "{m}");
        }
        assert_eq!(r.evidence[0].value, "ngày 2");
    }

    #[test]
    fn gaps_come_before_new_and_heavy_reviews_come_first() {
        let today = d("2026-12-20");
        let g = gathered(Some("2026-12-01"), today, None);
        let r = compose(&g, &plan(3, 5, 6, 3, 0, 0), today);
        assert_eq!(r.title, "Hôm nay tập trung củng cố");
        assert_eq!(r.strategy.unwrap().kind, StrategyType::ConsolidateFirst);
        assert!(r.live.unwrap().contains("5 thẻ lấp lỗ hổng"));
        let r = compose(&g, &plan(60, 0, 6, 3, 0, 0), today);
        assert_eq!(r.title, "Hôm nay ưu tiên ôn");
        assert!(r.strategy.unwrap().text.contains("bài mới để sau"));
        assert!(r.live.unwrap().starts_with("Còn 60 thẻ đến hạn"));
        let r = compose(&g, &plan(12, 0, 2, 1, 0, 0), today);
        assert_eq!(r.title, "Ôn trước, rồi học mới");
        assert_eq!(r.strategy.unwrap().kind, StrategyType::ReviewThenNew);
        let r = compose(&g, &plan(12, 0, 0, 0, 0, 0), today);
        assert_eq!(r.title, "Hôm nay tập trung ôn");
    }

    /// Mọi lời do code soạn qua được bộ kiểm chất lượng, ở mọi tổ hợp vòng đời × kế hoạch: không khen
    /// chung chung, không câu lặp, không ngoặc rỗng, có chiến lược kèm lý do («nên»/«trước»), không nói
    /// về độ đều đặn trước ngày thứ 7.
    #[test]
    fn every_composed_line_passes_the_quality_lint() {
        use crate::coach::quality::{lint, sentences};
        let today = d("2026-12-20");
        let last_weak = LastDay {
            day: d("2026-12-19"),
            answers: 20,
            correct: 15,
            weak: vec![
                weak("以上", "いじょう", WeakReason::Wrong, "meaning"),
                weak("変わる", "かわる", WeakReason::Hinted, "reading"),
                weak("一日", "ついたち", WeakReason::GaveUp, "meaning"),
            ],
        };
        let last_clean = LastDay {
            weak: vec![],
            ..last_weak.clone()
        };
        let starts = [
            None,
            Some("2026-12-19"),
            Some("2026-12-15"),
            Some("2026-10-01"),
        ];
        let lasts = [None, Some(last_weak), Some(last_clean)];
        let plans = [
            plan(0, 0, 0, 0, 0, 0),
            plan(0, 0, 8, 4, 0, 0),
            plan(3, 0, 12, 4, 2, 2),
            plan(3, 4, 12, 4, 2, 2),
            plan(20, 0, 6, 3, 0, 0),
            plan(20, 0, 0, 0, 0, 0),
            plan(55, 0, 6, 3, 0, 0),
        ];
        let mut checked = 0;
        for start in starts {
            for last in &lasts {
                for p in &plans {
                    for (quick, studied, brk) in [
                        (false, false, None),
                        (true, true, None),
                        (false, false, Some(5)),
                    ] {
                        let mut g = gathered(start, today, last.clone());
                        if start.is_some() {
                            g.snap.days_since_last = brk;
                        }
                        let p = PlanCounts {
                            quick_done: quick,
                            studied_today: studied,
                            ..*p
                        };
                        let r = compose(&g, &p, today);
                        let Some(m) = r.message() else {
                            assert_eq!(r.kind, RuleKind::NeedsData);
                            continue;
                        };
                        let issues = lint(&m);
                        assert!(issues.is_empty(), "{issues:?}: {m}");
                        assert!(sentences(&m).len() <= 5, "{m}");
                        if r.kind == RuleKind::Content {
                            let s = r.strategy.as_ref().expect("có việc thì có chiến lược");
                            assert!(
                                s.text.contains("nên")
                                    || s.text.contains("trước")
                                    || s.text.contains("quan sát"),
                                "chiến lược phải có lý do: {}",
                                s.text
                            );
                        }
                        if g.snap.day_number.is_none_or(|n| n < 7) {
                            for bad in ["thưa", "đều đặn", "không đều"] {
                                assert!(!m.contains(bad), "{m}");
                            }
                        }
                        checked += 1;
                    }
                }
            }
        }
        assert!(checked > 100, "{checked}");
    }

    #[test]
    fn after_quick_the_action_continues_instead_of_restarting() {
        let mut p = plan(4, 0, 2, 1, 0, 0);
        // Có kiến thức mới: vào bài học hôm nay.
        assert_eq!(action_for(&p)["label"], "Bắt đầu bài học hôm nay");
        assert_eq!(action_for(&p)["href"], "#/review");
        let review_only = PlanCounts {
            review_left: 4,
            ..PlanCounts::default()
        };
        assert_eq!(action_for(&review_only)["href"], "#/review");
        assert_eq!(action_for(&review_only)["label"], "Ôn 4 thẻ đến hạn");
        p.quick_done = true;
        let a = action_for(&p);
        assert_eq!(a["href"], "#/review");
        assert_eq!(a["label"], "Tiếp tục học");
        let done = PlanCounts {
            studied_today: true,
            ..PlanCounts::default()
        };
        assert_eq!(action_for(&done)["label"], "Học thêm");
        // Chưa học hôm nay mà không còn thẻ nào: vẫn mời 5 phút Quick.
        assert_eq!(action_for(&PlanCounts::default())["href"], "#/quick");
    }

    #[test]
    fn first_day_and_break_have_their_own_words() {
        let today = d("2026-12-11");
        let r = compose(&gathered(None, today, None), &plan(0, 0, 6, 3, 0, 0), today);
        assert_eq!(r.title, "Bắt đầu hành trình");
        assert_eq!(r.strategy.as_ref().unwrap().kind, StrategyType::Observe);
        assert!(r.live.unwrap().contains("6 thẻ mới (3 từ)"));
        let last = LastDay {
            day: d("2026-12-05"),
            answers: 10,
            correct: 10,
            weak: vec![],
        };
        let mut g = gathered(Some("2026-11-20"), today, Some(last));
        g.snap.days_since_last = Some(6);
        let r = compose(&g, &plan(30, 0, 0, 0, 0, 0), today);
        assert_eq!(r.title, "Chào mừng sếp quay lại");
        assert!(r.insight.unwrap().text.contains("vẫn còn giá trị"));
        assert_eq!(r.strategy.unwrap().kind, StrategyType::LightReturn);
    }
}
