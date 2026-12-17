//! Bộ công cụ cố định của Chat với Coach. Mỗi công cụ là một lớp mỏng trên hàm công khai sẵn có của
//! các module, trả ba thứ:
//! - `facts`: con số đã định dạng, mỗi số một mã; AI chỉ nhắc số bằng mã `{key}`;
//! - `notes`: chữ (tên mục, nghĩa, công thức, lời “chưa đủ dữ liệu”) AI được trích;
//! - `blocks`: khối hiển thị code dựng sẵn (thẻ số liệu, bảng so sánh, biểu đồ lịch ôn, thẻ kiến thức,
//!   bộ mô phỏng); AI chỉ chọn khối theo mã, giao diện tự dựng.
//!
//! Công cụ chỉ đọc: [`run`] chạy trong một SAVEPOINT rồi huỷ, nên kể cả hàm có ghi đệm (hạn mức ngày,
//! phiên bản lộ trình) cũng không để lại gì trong CSDL.

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::ai::chat_schema::{MethodIn, Offer, ToolArgs, ToolCall};
use crate::ai::coach_schema::PaceFact;
use crate::assessment::{self, mistake, weak};
use crate::coach::{self, evidence, methods, pace};
use crate::content::{self, grammar, LANG_JA};
use crate::memory;
use crate::motivation::progress;
use crate::planner::roadmap::forecast::{self, SimParams};
use crate::planner::{self, roadmap, strategy, units};
use crate::profile::{self, goal};

/// Một khối hiển thị do code dựng.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Block {
    pub id: String,
    /// `metrics`, `table`, `chart`, `items`, `simulator`.
    pub kind: String,
    pub title: String,
    pub data: Value,
}

/// Kết quả một lần chạy công cụ.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ToolOut {
    pub name: String,
    #[serde(default)]
    pub args: ToolArgs,
    #[serde(default)]
    pub round: i64,
    #[serde(default)]
    pub facts: Vec<PaceFact>,
    #[serde(default)]
    pub notes: Vec<String>,
    #[serde(default)]
    pub blocks: Vec<Block>,
    #[serde(default)]
    pub offers: Vec<Offer>,
    #[serde(default)]
    pub methods: Vec<MethodIn>,
    #[serde(default)]
    pub signal: Option<String>,
    #[serde(default)]
    pub current_minutes: Option<i64>,
}

impl ToolOut {
    fn fact(&mut self, key: impl Into<String>, label: impl Into<String>, value: impl Into<String>) {
        self.facts.push(PaceFact {
            key: key.into(),
            label: label.into(),
            value: value.into(),
        });
    }

    fn note(&mut self, text: impl Into<String>) {
        self.notes.push(text.into());
    }

    fn block(&mut self, kind: &str, title: impl Into<String>, data: Value) {
        self.blocks.push(Block {
            id: String::new(),
            kind: kind.to_string(),
            title: title.into(),
            data,
        });
    }

    pub fn value(&self, key: &str) -> Option<&str> {
        self.facts
            .iter()
            .find(|f| f.key == key)
            .map(|f| f.value.as_str())
    }

    /// Thẻ số liệu từ các mã đã có (mã thiếu thì bỏ qua).
    fn metrics(&mut self, title: &str, keys: &[&str]) {
        let items: Vec<Value> = keys
            .iter()
            .filter_map(|k| self.facts.iter().find(|f| f.key == *k))
            .map(|f| json!({ "label": f.label, "value": f.value }))
            .collect();
        if !items.is_empty() {
            self.block("metrics", title, json!({ "items": items }));
        }
    }
}

/// Thời điểm chạy công cụ và mục sếp đang xem.
#[derive(Debug, Clone, Copy)]
pub struct Ctx {
    pub now: DateTime<Utc>,
    pub today: NaiveDate,
}

fn date(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

fn mins(x: f64) -> String {
    format!("{} phút", x.round() as i64)
}

/// Số lẻ một chữ số theo cách viết tiếng Việt (dấu phẩy).
fn decimal(x: f64) -> String {
    format!("{x:.1}").replace('.', ",")
}

fn kind_name(kind: &str) -> &'static str {
    match kind {
        content::KIND_WORD => "từ",
        content::KIND_KANJI => "chữ Hán",
        content::KIND_GRAMMAR => "mẫu ngữ pháp",
        _ => "mục",
    }
}

fn item_href(kind: &str, id: i64, text: &str) -> Option<String> {
    match kind {
        content::KIND_GRAMMAR => Some(format!("#/grammar/{id}")),
        content::KIND_KANJI => Some(format!("#/kanji/{text}")),
        _ => None,
    }
}

fn item_card(conn: &Connection, id: i64, note: Option<String>) -> Result<Option<Value>> {
    let Some(l) = content::item_label(conn, id)? else {
        return Ok(None);
    };
    let level = content::jlpt_level_of(conn, id)?;
    Ok(Some(json!({
        "id": l.item_id,
        "kind": l.kind,
        "text": l.text,
        "reading": l.reading,
        "meaning": l.meaning,
        "level": level,
        "note": note,
        "href": item_href(&l.kind, l.item_id, &l.text),
    })))
}

fn item_line(conn: &Connection, id: i64) -> Result<Option<String>> {
    Ok(content::item_label(conn, id)?.map(|l| {
        let mut s = format!("[{}] {} {}", l.item_id, kind_name(&l.kind), l.text);
        if let Some(r) = l.reading {
            s.push_str(&format!(" ({r})"));
        }
        if let Some(m) = l.meaning {
            s.push_str(&format!(": {m}"));
        }
        s
    }))
}

/// Chạy các công cụ, không để lại thay đổi nào trong CSDL. Công cụ lỗi thì ghi chú lỗi vào `notes`
/// (lời đáp vẫn viết được bằng phần còn lại).
pub fn run(conn: &Connection, calls: &[ToolCall], round: i64, ctx: Ctx) -> Result<Vec<ToolOut>> {
    conn.execute_batch("SAVEPOINT coach_chat_tools")?;
    let mut outs = Vec::new();
    for call in calls {
        let mut out = ToolOut {
            name: call.name.clone(),
            args: call.args.clone(),
            round,
            ..ToolOut::default()
        };
        if let Err(e) = run_one(conn, call, ctx, &mut out) {
            tracing::warn!("công cụ chat {} lỗi: {e:#}", call.name);
            out.facts.clear();
            out.blocks.clear();
            out.offers.clear();
            out.notes = vec![format!(
                "Công cụ {} chưa lấy được dữ liệu lúc này.",
                call.name
            )];
        }
        outs.push(out);
    }
    conn.execute_batch("ROLLBACK TO coach_chat_tools; RELEASE coach_chat_tools")?;
    Ok(outs)
}

fn run_one(conn: &Connection, call: &ToolCall, ctx: Ctx, out: &mut ToolOut) -> Result<()> {
    let a = &call.args;
    match call.name.as_str() {
        "get_learner_profile" => learner_profile(conn, ctx, out),
        "get_knowledge_gaps" => knowledge_gaps(conn, ctx, out),
        "get_goal_requirements" => goal_requirements(conn, ctx, out),
        "get_review_forecast" => review_forecast(conn, ctx, out),
        "simulate_learning_pace" => simulate_pace(conn, ctx, a, out),
        "estimate_goal_completion" => goal_completion(conn, ctx, out),
        "get_error_patterns" => error_patterns(conn, out),
        "get_learning_methods" => learning_methods(conn, ctx, out),
        "get_progress_evidence" => progress_evidence(conn, ctx, out),
        "get_next_milestone" => next_milestone(conn, ctx, out),
        "get_today_plan" => today_plan(conn, ctx, out),
        "get_today_log" => today_log(conn, ctx, out),
        "search_knowledge" => search_knowledge(conn, a.query.as_deref().unwrap_or(""), out),
        "get_item_details" => item_details(conn, a.item_id.unwrap_or(0), out),
        "get_related_items" => related_items(conn, a.item_id.unwrap_or(0), out),
        "get_current_unit" => current_unit(conn, ctx, out),
        "get_knowledge_radar" => knowledge_radar(conn, ctx, out),
        "get_forecast_history" => forecast_history(conn, ctx, out),
        other => {
            out.note(format!("Không có công cụ {other}."));
            Ok(())
        }
    }
}

const NO_GOAL: &str = "Sếp chưa đặt mục tiêu học nên app chưa tính được phần này.";

fn learner_profile(conn: &Connection, ctx: Ctx, out: &mut ToolOut) -> Result<()> {
    match forecast::Basis::load(conn, ctx.now)? {
        Some(b) => {
            out.current_minutes = Some(b.goal.minutes_per_day);
            out.fact("profile_goal", "Mục tiêu", b.goal.label());
            out.fact(
                "profile_minutes",
                "Thời gian học mỗi ngày đã đặt",
                format!("{} phút", b.goal.minutes_per_day),
            );
            out.fact(
                "profile_days_week",
                "Số ngày học mỗi tuần (theo thực tế gần đây)",
                format!("{} ngày", forecast::days_text(b.days_per_week)),
            );
            if let Some(d) = b.goal.exam_date {
                out.fact("profile_exam", "Ngày thi", date(d));
            }
            if b.recall.observed {
                out.fact(
                    "profile_recall",
                    "Tỉ lệ nhớ khi ôn lại (30 ngày)",
                    format!("{}%", (b.recall.rate * 100.0).round() as i64),
                );
            } else {
                out.note(format!(
                    "Tỉ lệ nhớ chưa đủ dữ liệu: mới có {} lượt ôn lại trong 30 ngày, cần 50 lượt.",
                    b.recall.answers
                ));
            }
            out.note(format!(
                "Độ tin cậy của dự báo: {}. {}",
                b.confidence.label, b.confidence.detail
            ));
        }
        None => out.note(NO_GOAL),
    }
    let g = evidence::gather(conn, ctx.now, ctx.today, false)?;
    if let Some(n) = g.snap.day_number {
        out.fact(
            "profile_day_number",
            "Số ngày kể từ lần học đầu",
            format!("ngày thứ {n}"),
        );
    }
    out.fact(
        "profile_study_days",
        "Số ngày có học trong 7 ngày gần đây",
        format!("{} ngày", g.snap.study_days_cur),
    );
    for f in &g.facts {
        if f.enough {
            out.fact(format!("p_{}", f.key), f.label.clone(), f.value.clone());
        } else {
            out.note(format!(
                "Chưa đủ dữ liệu để nhận định về “{}” (mới có {} lượt).",
                f.label, f.n
            ));
        }
    }
    out.metrics(
        "Hồ sơ học",
        &[
            "profile_goal",
            "profile_minutes",
            "profile_recall",
            "profile_study_days",
        ],
    );
    Ok(())
}

fn knowledge_gaps(conn: &Connection, ctx: Ctx, out: &mut ToolOut) -> Result<()> {
    let from = ctx.now - Duration::days(coach::GAP_LOOKBACK_DAYS);
    let rows = memory::answers_between(conn, from, ctx.now + Duration::seconds(1))?;
    let troubles =
        weak::repeat_troubles(&rows, planner::local_day, coach::REPEAT_WRONG_DAYS as usize);
    let weak_list = weak::weak_items(conn, &rows, 8)?;
    let ids: Vec<i64> = weak_list.iter().map(|w| w.item_id).collect();
    let statuses = weak::gap_statuses(conn, &ids, ctx.now, coach::GAP_LOOKBACK_DAYS)?;
    out.fact(
        "gaps_repeat",
        format!(
            "Mục gặp khó từ {} ngày học trở lên trong {} ngày gần đây",
            coach::REPEAT_WRONG_DAYS,
            coach::GAP_LOOKBACK_DAYS
        ),
        format!("{} mục", troubles.len()),
    );
    out.fact(
        "gaps_weak",
        format!("Mục yếu trong {} ngày gần đây", coach::GAP_LOOKBACK_DAYS),
        format!("{} mục", weak_list.len()),
    );
    let placement = goal::gaps(conn)?;
    out.fact(
        "gaps_placement",
        "Lỗ hổng từ bài dò đầu vào còn phải lấp",
        format!("{} mục", placement.len()),
    );
    let mut cards = Vec::new();
    for w in &weak_list {
        let status = statuses.get(&w.item_id).map(|s| s.label());
        let days = troubles.get(&w.item_id).map(|t| t.days);
        let mut note = w.note.clone();
        if let Some(d) = days {
            note = format!("{note} · gặp khó {d} ngày");
        }
        if let Some(s) = status {
            note = format!("{note} · {s}");
        }
        out.note(format!(
            "Mục yếu [{}] {} {}: {}",
            w.item_id,
            kind_name(&w.kind),
            w.text,
            note
        ));
        if let Some(c) = item_card(conn, w.item_id, Some(note))? {
            cards.push(c);
        }
    }
    if weak_list.is_empty() {
        out.note(format!(
            "Chưa ghi nhận mục yếu nào trong {} ngày gần đây.",
            coach::GAP_LOOKBACK_DAYS
        ));
    } else {
        out.block("items", "Mục cần củng cố", json!({ "items": cards }));
    }
    Ok(())
}

fn goal_requirements(conn: &Connection, ctx: Ctx, out: &mut ToolOut) -> Result<()> {
    let Some(b) = forecast::Basis::load(conn, ctx.now)? else {
        out.note(NO_GOAL);
        return Ok(());
    };
    out.current_minutes = Some(b.goal.minutes_per_day);
    out.fact("goal_label", "Mục tiêu", b.goal.label());
    let names = [
        ("goal_left_words", "Từ chưa học trong phạm vi", "từ"),
        (
            "goal_left_grammar",
            "Mẫu ngữ pháp chưa học trong phạm vi",
            "mẫu",
        ),
        ("goal_left_kanji", "Chữ Hán chưa học trong phạm vi", "chữ"),
    ];
    for (i, (key, label, unit)) in names.iter().enumerate() {
        if b.on[i] {
            out.fact(*key, *label, format!("{} {unit}", b.remaining[i]));
        } else {
            out.note(format!("{label}: sếp đã chọn bỏ qua loại này."));
        }
    }
    out.fact(
        "goal_left_total",
        "Tổng số mục chưa học trong phạm vi",
        format!("{} mục", b.remaining.iter().sum::<i64>()),
    );
    if let Some(d) = b.goal.exam_date {
        out.fact("goal_exam", "Ngày thi", date(d));
        out.fact(
            "goal_exam_days",
            "Số ngày còn lại tới ngày thi",
            format!("{} ngày", (d - ctx.today).num_days().max(0)),
        );
    }
    out.note(
        "Học hết phạm vi kiến thức không đồng nghĩa với đỗ kỳ thi: app chưa có nghe hiểu và đề thi thử.",
    );
    out.metrics(
        "Còn lại trong phạm vi mục tiêu",
        &["goal_left_words", "goal_left_grammar", "goal_left_kanji"],
    );
    Ok(())
}

fn review_forecast(conn: &Connection, ctx: Ctx, out: &mut ToolOut) -> Result<()> {
    out.fact(
        "fc_due_now",
        "Thẻ ôn đang đến hạn",
        format!("{} thẻ", evidence::due_now(conn, ctx.now)?),
    );
    let Some(b) = forecast::Basis::load(conn, ctx.now)? else {
        out.note(NO_GOAL);
        return Ok(());
    };
    out.current_minutes = Some(b.goal.minutes_per_day);
    let fc = forecast::forecast(&b);
    let week: i64 = fc.known.iter().take(7).sum();
    out.fact(
        "fc_due_week",
        "Thẻ đã có lịch đến hạn trong 7 ngày tới",
        format!("{week} thẻ"),
    );
    out.fact(
        "fc_budget",
        "Ngân sách thời gian mỗi ngày",
        format!("{} phút", fc.minutes_per_day),
    );
    if let Some(s) = fc
        .scenarios
        .iter()
        .find(|s| s.scenario.key == "normal")
        .or(fc.scenarios.first())
    {
        out.fact(
            "fc_avg",
            "Thời gian cần mỗi ngày học, trung bình 30 ngày tới",
            mins(s.avg_minutes),
        );
        out.fact(
            "fc_peak",
            "Ngày nặng nhất trong 30 ngày tới",
            mins(s.peak_minutes),
        );
        out.fact(
            "fc_over_days",
            "Số ngày cần nhiều hơn ngân sách trong 30 ngày tới",
            format!("{} ngày", s.over_budget_days),
        );
        out.fact(
            "fc_backlog_end",
            "Thẻ tồn cuối 30 ngày nếu giữ nhịp này",
            format!("{} thẻ", s.end_backlog),
        );
    }
    let signal = pace::signal(&fc);
    out.signal = Some(signal.key.to_string());
    out.note(format!("Tín hiệu nhịp học của app: {}", signal.reason));
    out.note(format!("Độ tin cậy của dự báo: {}.", fc.confidence.label));
    out.metrics(
        "Lịch ôn 30 ngày tới",
        &["fc_due_now", "fc_avg", "fc_peak", "fc_over_days"],
    );
    out.block(
        "chart",
        "Thời gian cần mỗi ngày trong 30 ngày tới",
        json!({ "forecast": fc }),
    );
    Ok(())
}

fn done_text(done_day: Option<i64>, today: NaiveDate) -> String {
    match done_day {
        Some(d) => format!("khoảng {}", date(today + Duration::days(d))),
        None => "chưa xong trong thời gian mô phỏng".to_string(),
    }
}

/// Số mục thêm (hoặc bớt) kèm dấu.
fn signed_items(n: i64) -> String {
    if n < 0 {
        format!("ít đi {} mục", -n)
    } else {
        format!("{n} mục")
    }
}

/// Tính ngược từ ngày thi: số phút cần, và tới hôm thi học được tới đâu.
fn exam_facts(e: &forecast::ExamPlan, tag: &str, out: &mut ToolOut) {
    out.fact(
        format!("{tag}_exam_days"),
        "Số ngày còn lại tới ngày thi",
        format!("{} ngày", e.days_left),
    );
    for k in &e.kinds {
        out.fact(
            format!("{tag}_exam_{}", k.key),
            format!(
                "{}: học thêm được tới ngày thi với {} phút mỗi ngày, trên số còn phải học",
                k.label, e.minutes
            ),
            format!(
                "{}/{} {}",
                k.learned,
                k.remaining,
                match k.key {
                    "words" => "từ",
                    "grammar" => "mẫu",
                    _ => "chữ",
                }
            ),
        );
    }
    if let Some(m) = e.minutes_needed {
        out.fact(
            "exam_minutes_needed",
            "Số phút mỗi ngày cần để học hết phạm vi trước ngày thi 2 tuần",
            format!("{m} phút"),
        );
    }
    if let Some(m) = e.minutes_without_kanji {
        out.fact(
            "exam_minutes_without_kanji",
            "Số phút mỗi ngày để từ vựng và ngữ pháp kịp trước ngày thi (chữ Hán chưa kịp)",
            format!("{m} phút"),
        );
    }
    if let Some(n) = e.kanji_left {
        out.fact(
            "exam_kanji_left",
            "Chữ Hán còn lại tới hạn đó",
            format!("{n} chữ"),
        );
    }
    out.note(format!("Tính ngược từ ngày thi: {}", e.line));
}

fn simulate_pace(conn: &Connection, ctx: Ctx, a: &ToolArgs, out: &mut ToolOut) -> Result<()> {
    let Some(b) = forecast::Basis::load(conn, ctx.now)? else {
        out.note(NO_GOAL);
        return Ok(());
    };
    let current = b.goal.minutes_per_day;
    out.current_minutes = Some(current);
    let fc = forecast::forecast(&b);
    let signal = pace::signal(&fc);
    out.signal = Some(signal.key.to_string());
    out.note(format!("Tín hiệu nhịp học của app: {}", signal.reason));

    let sim = forecast::simulation(
        &b,
        SimParams {
            minutes: a.minutes,
            words: a.words,
            days_per_week: a.days_per_week,
        },
    );
    let tag = match (a.minutes, a.words) {
        (Some(m), Some(w)) => format!("sim{m}w{w}"),
        (Some(m), None) => format!("sim{m}"),
        (None, Some(w)) => format!("simw{w}"),
        (None, None) => "sim".to_string(),
    };
    let input = &sim.base.input;
    let what = if a.minutes.is_some() || a.words.is_some() || a.days_per_week.is_some() {
        format!(
            "nhịp {} phút mỗi ngày, {} từ mới mỗi ngày",
            input.minutes,
            roadmap::rate_text(input.new_per_day[0])
        )
    } else {
        "nhịp hiện tại".to_string()
    };
    out.fact(
        format!("{tag}_minutes"),
        format!("Số phút mỗi ngày của {what}"),
        format!("{} phút", input.minutes),
    );
    out.fact(
        format!("{tag}_new"),
        format!("Mục mới mỗi ngày học của {what} (từ, mẫu, chữ Hán)"),
        roadmap::rates_text(input.new_per_day),
    );
    for c in &sim.base.checkpoints {
        out.fact(
            format!("{tag}_d{}_items", c.days),
            format!("Mục đã tiếp cận sau {} ngày với {what}", c.days),
            format!("{} mục", c.words + c.grammar + c.kanji),
        );
        out.fact(
            format!("{tag}_d{}_avg", c.days),
            format!(
                "Thời gian cần mỗi ngày quanh ngày thứ {} với {what}",
                c.days
            ),
            mins(c.avg_minutes),
        );
    }
    out.fact(
        format!("{tag}_over_days"),
        format!("Số ngày vượt ngân sách trong mô phỏng với {what}"),
        format!("{} ngày", sim.base.over_budget_days),
    );
    out.fact(
        format!("{tag}_backlog"),
        format!("Thẻ tồn nhiều nhất trong mô phỏng với {what}"),
        format!("{} thẻ", sim.base.max_backlog),
    );
    out.fact(
        format!("{tag}_done"),
        format!("Học xong phạm vi với {what}"),
        done_text(sim.base.done_day, ctx.today),
    );
    let mut rows = Vec::new();
    for m in &sim.more_minutes {
        let k = format!("{tag}_more{}", m.extra);
        let gain = signed_items(m.total);
        out.fact(
            format!("{k}_minutes"),
            format!("Số phút mỗi ngày nếu thêm {} phút so với {what}", m.extra),
            format!("{} phút", m.minutes),
        );
        out.fact(
            format!("{k}_items"),
            format!(
                "Mục tiếp cận thêm sau một năm nếu thêm {} phút mỗi ngày",
                m.extra
            ),
            gain.clone(),
        );
        out.fact(
            format!("{k}_hours"),
            format!(
                "Giờ học thêm trong năm đó nếu thêm {} phút mỗi ngày",
                m.extra
            ),
            format!("{} giờ", m.hours),
        );
        let earlier = match m.days_earlier {
            Some(d) if d > 0 => {
                out.fact(
                    format!("{k}_earlier"),
                    format!(
                        "Học hết phạm vi sớm hơn bao lâu nếu thêm {} phút mỗi ngày",
                        m.extra
                    ),
                    format!("{d} ngày"),
                );
                format!("{d} ngày")
            }
            Some(_) => "không sớm hơn".to_string(),
            None => "chưa tính được".to_string(),
        };
        rows.push(json!([
            format!("+{} phút ({} phút)", m.extra, m.minutes),
            gain,
            format!("{} từ, {} mẫu, {} chữ", m.gain[0], m.gain[1], m.gain[2]),
            format!("{} giờ", m.hours),
            earlier,
        ]));
    }
    if rows.is_empty() {
        out.note("Sếp tự đặt số từ mới nên mô phỏng không còn theo số phút; app không so các mức thêm phút.");
    }
    if let Some(e) = &sim.exam {
        exam_facts(e, &tag, out);
    }
    for line in &sim.assumptions {
        out.note(format!("Giả định mô phỏng: {line}"));
    }
    if !rows.is_empty() {
        out.block(
            "table",
            format!("Thêm phút mỗi ngày so với {what}"),
            json!({
                "columns": ["Học thêm", "Tiếp cận thêm sau một năm", "Gồm", "Giờ học thêm trong năm", "Học hết phạm vi sớm hơn"],
                "rows": rows,
                "note": "Số mục là lượng đã tiếp cận, chưa phải lượng đã thuộc.",
            }),
        );
    }

    // Bảng phương án số phút (cùng bảng ở màn Lộ trình).
    let options = forecast::pace_options(&b);
    let mut opt_rows = Vec::new();
    let mut highlight = None;
    for (i, o) in options.iter().enumerate() {
        let feasible = o.over_budget_days <= 7;
        out.fact(
            format!("{}_minutes", o.key),
            format!("Số phút mỗi ngày của phương án {}", o.label),
            format!("{} phút", o.minutes),
        );
        out.fact(
            format!("{}_year", o.key),
            format!("Mục tiếp cận trong một năm với {}", o.label),
            format!("{} mục", o.words_year + o.grammar_year + o.kanji_year),
        );
        out.fact(
            format!("{}_load12", o.key),
            format!("Thời gian cần mỗi ngày ở tháng thứ 12 với {}", o.label),
            mins(o.minutes_month12),
        );
        out.fact(
            format!("{}_done", o.key),
            format!("Học xong phạm vi với {}", o.label),
            done_text(o.done_day, ctx.today),
        );
        if o.current {
            highlight = Some(i);
        } else {
            out.offers.push(Offer {
                id: format!("pace_{}", o.minutes),
                kind: "pace".to_string(),
                label: format!("{} phút mỗi ngày", o.minutes),
                minutes: Some(o.minutes),
                feasible,
            });
        }
        opt_rows.push(json!([
            format!(
                "{} phút{}",
                o.minutes,
                if o.current { " (hiện tại)" } else { "" }
            ),
            roadmap::rates_text([o.words_per_day, o.grammar_per_day, o.kanji_per_day]),
            format!("{} mục", o.words_year + o.grammar_year + o.kanji_year),
            mins(o.minutes_month12),
            if feasible {
                done_text(o.done_day, ctx.today)
            } else {
                "vượt ngân sách nhiều ngày".to_string()
            },
        ]));
    }
    out.block(
        "table",
        "Các phương án số phút mỗi ngày",
        json!({
            "columns": ["Phương án", "Mục mới mỗi ngày", "Tiếp cận trong một năm", "Phút/ngày ở tháng 12", "Học xong phạm vi"],
            "rows": opt_rows,
            "highlight": highlight,
        }),
    );
    // Số phút sếp hỏi mà không nằm trong bảng: vẫn thành một phương án nhắc lại được.
    if let Some(m) = a.minutes {
        if m != current && !out.offers.iter().any(|o| o.minutes == Some(m)) {
            out.offers.push(Offer {
                id: format!("pace_{m}"),
                kind: "pace".to_string(),
                label: format!("{m} phút mỗi ngày"),
                minutes: Some(m),
                feasible: sim.base.over_budget_days <= 7,
            });
        }
    }
    out.block(
        "simulator",
        "Thử con số khác",
        json!({ "minutes": input.minutes, "words": input.new_per_day[0].round() as i64, "href": "#/roadmap" }),
    );
    Ok(())
}

fn goal_completion(conn: &Connection, ctx: Ctx, out: &mut ToolOut) -> Result<()> {
    let Some(r) = roadmap::roadmap(conn, ctx.now, ctx.today)? else {
        // Chưa chốt lộ trình: dùng bộ mô phỏng với nhịp hiện tại.
        let Some(b) = forecast::Basis::load(conn, ctx.now)? else {
            out.note(NO_GOAL);
            return Ok(());
        };
        out.current_minutes = Some(b.goal.minutes_per_day);
        if let Some(o) = forecast::pace_options(&b).iter().find(|o| o.current) {
            out.fact(
                "eta_done",
                "Dự kiến học xong phạm vi với nhịp hiện tại (theo mô phỏng)",
                done_text(o.done_day, ctx.today),
            );
        }
        return Ok(());
    };
    out.current_minutes = Some(r.goal.minutes_per_day);
    out.fact("eta_goal", "Mục tiêu", r.goal_label.clone());
    // Cùng nhịp với bộ dự báo ra ngày bên dưới, không phải số mục đếm được mấy ngày qua.
    let basis = forecast::Basis::load(conn, ctx.now)?;
    let rate = basis.as_ref().map_or_else(
        || format!("{} mục", decimal(r.pace.per_day)),
        |b| roadmap::rates_text(b.plan_for(b.goal.minutes_per_day)),
    );
    out.fact(
        "eta_pace",
        "Nhịp học mục mới mỗi ngày đang dùng để ước tính",
        rate,
    );
    out.fact(
        "eta_left",
        "Mục chưa học trong phạm vi",
        format!(
            "{} từ, {} mẫu, {} chữ Hán",
            r.eta.remaining_words, r.eta.remaining_grammar, r.eta.remaining_kanji
        ),
    );
    match r.eta.intro_done {
        Some(d) => out.fact("eta_intro", "Dự kiến học xong lượt đầu mọi mục", date(d)),
        None => out.note("Chưa ước tính được ngày học xong lượt đầu (chưa có nhịp học)."),
    }
    match r.eta.date {
        Some(d) => out.fact(
            "eta_date",
            "Dự kiến hoàn thành phạm vi học và củng cố",
            date(d),
        ),
        None => out.note("Chưa ước tính được ngày hoàn thành phạm vi."),
    }
    if let Some(d) = r.goal.exam_date {
        out.fact("eta_exam", "Ngày thi", date(d));
    }
    out.note("“Học xong lượt đầu” là ngày gặp hết mục mới; “hoàn thành phạm vi học và củng cố” cộng thêm 2 tuần để các mục cuối vững. Nhắc một ngày thì nói rõ là ngày nào trong hai ngày này.");
    match r.eta.fits_exam {
        Some(true) => out.note("So với ngày thi: kịp học hết phạm vi trước ngày thi."),
        Some(false) => {
            out.note("So với ngày thi: với nhịp này chưa kịp học hết phạm vi trước ngày thi.")
        }
        None => {}
    }
    if !r.eta.note.trim().is_empty() {
        out.note(format!("Ghi chú của bộ ước tính: {}", r.eta.note));
    }
    out.note("Ngày dự kiến là ngày học hết phạm vi kiến thức, không phải lời hứa về kết quả thi.");
    out.metrics(
        "Dự kiến hoàn thành",
        &["eta_left", "eta_pace", "eta_intro", "eta_date", "eta_exam"],
    );
    Ok(())
}

fn error_patterns(conn: &Connection, out: &mut ToolOut) -> Result<()> {
    let totals = profile::error_totals(conn)?;
    let sum: i64 = totals.iter().map(|t| t.1).sum();
    out.fact(
        "err_total",
        "Lỗi đã được phân tích nguyên nhân",
        format!("{sum} lỗi"),
    );
    let mut rows = Vec::new();
    for (cat, n) in &totals {
        let label = assessment::category_label(cat).unwrap_or("khác");
        out.fact(
            format!("err_{cat}"),
            format!("Lỗi thuộc nhóm “{label}”"),
            format!("{n} lỗi"),
        );
        rows.push(json!([label, format!("{n} lỗi")]));
    }
    if sum < 5 {
        out.note(format!(
            "Mới có {sum} lỗi được phân tích: chưa đủ để kết luận nhóm lỗi nào là điểm yếu."
        ));
    }
    let pending = mistake::count_by_status(conn, "pending")?;
    if pending > 0 {
        out.note(format!("Còn {pending} lỗi đang chờ phân tích."));
    }
    for m in mistake::recent(conn, 12)?
        .into_iter()
        .filter(|m| m.cause.is_some())
        .take(5)
    {
        let name = content::item_label(conn, m.item_id)?
            .map(|l| l.text)
            .unwrap_or_default();
        out.note(format!(
            "Lỗi gần đây ở “{name}” ({}): {}",
            m.category_label.unwrap_or_default(),
            m.cause.unwrap_or_default()
        ));
    }
    if !rows.is_empty() {
        out.block(
            "table",
            "Lỗi theo nhóm",
            json!({ "columns": ["Nhóm lỗi", "Số lỗi"], "rows": rows }),
        );
    }
    Ok(())
}

fn learning_methods(conn: &Connection, ctx: Ctx, out: &mut ToolOut) -> Result<()> {
    // Chỉ phương pháp có dấu vết áp dụng với sếp mới được gắn vào lời đáp (chỉ báo khoa học).
    let applied = methods::applied(conn)?;
    for a in &applied {
        let m = a.method;
        let label = methods::evidence_label(m);
        out.note(format!(
            "Đã áp dụng với sếp ({}): phương pháp {} · {} ({label}): {} Giới hạn: {}",
            a.trace, m.id, m.name, m.rules, m.caveat
        ));
        out.methods.push(MethodIn {
            id: m.id.clone(),
            name: m.name.clone(),
            evidence: label.to_string(),
            rule: m.rules.clone(),
        });
    }
    let unused: Vec<&str> = methods::all()
        .iter()
        .filter(|m| !applied.iter().any(|a| a.method.id == m.id))
        .map(|m| m.name.as_str())
        .collect();
    if !unused.is_empty() {
        out.note(format!(
            "Có trong app nhưng chưa áp dụng với sếp (không gắn vào lời đáp như đang dùng): {}.",
            unused.join(", ")
        ));
    }
    out.note(
        "Các nghiên cứu nói về nguyên tắc học nói chung; chưa có nghiên cứu nào kiểm chứng riêng Lingora.",
    );
    if let Some(mix) = strategy::active_mix(conn, ctx.today)? {
        out.fact(
            "mix_now",
            "Tỉ lệ bài mới đang thử (từ / chữ Hán / ngữ pháp)",
            format!("{}% / {}% / {}%", mix.words, mix.kanji, mix.grammar),
        );
    } else {
        out.note("Tỉ lệ loại bài mới đang theo mặc định của lộ trình (không có chiến lược thử nào đang chạy).");
    }
    if let Some(p) = coach::proposal::active(conn, ctx.today)? {
        out.note(format!(
            "Chiến lược đang áp dụng: {}. {}",
            p.title, p.rationale
        ));
    }
    Ok(())
}

fn progress_evidence(conn: &Connection, ctx: Ctx, out: &mut ToolOut) -> Result<()> {
    let p = progress::progress(conn, ctx.now, ctx.today)?;
    out.fact(
        "prog_solid_now",
        "Mục đang ở mức ghi nhớ ổn định",
        format!("{} mục", p.solid_now),
    );
    out.fact(
        "prog_total_minutes",
        "Tổng thời gian đã học",
        format!("{} phút", p.total_minutes),
    );
    let mut rows = Vec::new();
    for t in p.tabs.iter().take(3) {
        let k = &t.key;
        out.fact(
            format!("prog_{k}_minutes"),
            format!("Thời gian học, {}", t.label),
            format!("{} phút", t.minutes),
        );
        out.fact(
            format!("prog_{k}_days"),
            format!("Số ngày có học, {}", t.label),
            format!("{} ngày", t.days_studied),
        );
        out.fact(
            format!("prog_{k}_new"),
            format!("Mục học lần đầu, {}", t.label),
            format!("{} mục", t.new_items),
        );
        out.fact(
            format!("prog_{k}_solid"),
            format!("Mục thành ghi nhớ ổn định, {}", t.label),
            format!("{} mục", t.solid_gained),
        );
        match t.recall_percent {
            Some(r) if t.reviews >= 20 => out.fact(
                format!("prog_{k}_recall"),
                format!("Tỉ lệ nhớ khi ôn lại, {}", t.label),
                format!("{r}%"),
            ),
            _ => out.note(format!(
                "Tỉ lệ nhớ {} chưa đủ dữ liệu ({} lượt ôn lại).",
                t.label, t.reviews
            )),
        }
        rows.push(json!([
            t.label,
            format!("{} phút", t.minutes),
            format!("{} ngày", t.days_studied),
            format!("{} mục", t.new_items),
            format!("{} mục", t.solid_gained),
        ]));
    }
    if !rows.is_empty() {
        out.block(
            "table",
            "Tiến bộ theo giai đoạn",
            json!({ "columns": ["Giai đoạn", "Thời gian", "Ngày học", "Mục mới", "Thành ổn định"], "rows": rows }),
        );
    }
    Ok(())
}

fn next_milestone(conn: &Connection, ctx: Ctx, out: &mut ToolOut) -> Result<()> {
    let Some(r) = roadmap::roadmap(conn, ctx.now, ctx.today)? else {
        out.note("Lộ trình chưa được chốt nên chưa có cột mốc.");
        return Ok(());
    };
    let Some(m) = r.milestone else {
        out.note("Lộ trình hiện không còn cột mốc nào phía trước.");
        return Ok(());
    };
    out.fact("ms_title", "Cột mốc kế tiếp", m.title.clone());
    out.fact("ms_days", "Số ngày tới cột mốc", format!("{} ngày", m.days));
    out.fact("ms_due", "Ngày dự kiến tới cột mốc", date(m.due));
    out.fact(
        "ms_left",
        "Còn phải học để tới cột mốc",
        format!("{} từ, {} mẫu, {} chữ Hán", m.words, m.grammar, m.kanji),
    );
    out.note(format!("Cột mốc thuộc chặng: {}.", m.stage));
    out.metrics("Cột mốc kế tiếp", &["ms_title", "ms_due", "ms_left"]);
    Ok(())
}

/// Nhật ký hôm nay: phần đã làm (khác `get_today_plan`, phần còn lại). Đếm từ nhật ký trả lời, cùng
/// nguồn phút với màn Hôm nay (`motivation::time`).
fn today_log(conn: &Connection, ctx: Ctx, out: &mut ToolOut) -> Result<()> {
    let start = planner::day_start_utc(ctx.today);
    let end = planner::day_start_utc(ctx.today + Duration::days(1));
    let answers = memory::answers_between(conn, start, end)?;
    let minutes =
        crate::motivation::time::minutes_of(crate::motivation::time::seconds_on(conn, ctx.today)?);
    out.fact(
        "log_minutes",
        "Thời gian đã học hôm nay",
        format!("{minutes} phút"),
    );
    let readings = assessment::reading::attempts_between(conn, start, end)?;
    if answers.is_empty() && readings == 0 {
        out.note("Hôm nay sếp chưa học lượt nào.");
        return Ok(());
    }
    let gaps = goal::gap_ids(conn)?;
    let mut new_items: Vec<i64> = Vec::new();
    // Mục mới là mục trả lời lần đầu trong đời hôm nay. Thẻ mới của một mục đã học từ trước (mở thêm kỹ
    // năng «nhớ ra từ») không phải mục mới.
    let first = memory::first_answer_by_item(conn)?;
    let is_new = |id: i64| first.get(&id).is_some_and(|t| *t >= start);
    let mut new_skills = std::collections::HashSet::new();
    let mut reviewed = std::collections::HashSet::new();
    let mut gap_cards = std::collections::HashSet::new();
    for a in &answers {
        if gaps.contains(&a.item_id) {
            gap_cards.insert(a.card_id);
        } else if is_new(a.item_id) {
            if !new_items.contains(&a.item_id) {
                new_items.push(a.item_id);
            }
        } else {
            if a.state_before == "new" {
                new_skills.insert(a.card_id);
            }
            reviewed.insert(a.card_id);
        }
    }
    let (mut w, mut k, mut g) = (0, 0, 0);
    for id in &new_items {
        match content::item_kind(conn, *id)?.as_deref() {
            Some(content::KIND_WORD) => w += 1,
            Some(content::KIND_KANJI) => k += 1,
            Some(content::KIND_GRAMMAR) => g += 1,
            _ => {}
        }
    }
    out.fact(
        "log_new",
        "Mục mới đã học hôm nay",
        format!("{} mục ({w} từ, {k} chữ Hán, {g} mẫu)", new_items.len()),
    );
    out.fact(
        "log_reviewed",
        "Thẻ đã ôn hôm nay",
        format!("{} thẻ", reviewed.len()),
    );
    if !new_skills.is_empty() {
        out.fact(
            "log_new_skills",
            "Trong số thẻ đã ôn: kỹ năng mở thêm của từ đã học (nhìn nghĩa nhớ ra từ), không phải từ mới",
            format!("{} thẻ", new_skills.len()),
        );
    }
    if !gap_cards.is_empty() {
        out.fact(
            "log_gaps",
            "Thẻ lấp lỗ hổng đã luyện hôm nay",
            format!("{} thẻ", gap_cards.len()),
        );
    }
    let graded: Vec<_> = answers
        .iter()
        .filter(|a| a.exercise_type != "flip")
        .collect();
    if !graded.is_empty() {
        let right = graded.iter().filter(|a| a.rating >= 3).count();
        out.fact(
            "log_correct",
            "Câu có chấm trả lời đúng hôm nay",
            format!("{right}/{} câu", graded.len()),
        );
    }
    if readings > 0 {
        out.fact(
            "log_reading",
            "Bài đọc đã làm hôm nay",
            format!("{readings} bài"),
        );
    }
    let mut cards = Vec::new();
    for id in new_items.iter().take(8) {
        if let Some(line) = item_line(conn, *id)? {
            out.note(format!("Mới học hôm nay: {line}"));
        }
        if let Some(c) = item_card(conn, *id, Some("Mới học hôm nay".to_string()))? {
            cards.push(c);
        }
    }
    if !cards.is_empty() {
        out.block("items", "Mục mới hôm nay", json!({ "items": cards }));
    }
    Ok(())
}

fn today_plan(conn: &Connection, ctx: Ctx, out: &mut ToolOut) -> Result<()> {
    let plan = planner::today::plan_counts(conn, ctx.now, ctx.today)?;
    out.fact(
        "plan_due",
        "Thẻ ôn còn đến hạn hôm nay",
        format!("{} thẻ", plan.review_left),
    );
    out.fact(
        "plan_gaps",
        "Lỗ hổng còn phải lấp hôm nay",
        format!("{} mục", plan.gap_left),
    );
    let n = &plan.new_items;
    out.fact(
        "plan_new",
        "Mục mới còn lại hôm nay",
        format!(
            "{} mục ({} từ, {} chữ Hán, {} mẫu)",
            n.words + n.kanji + n.grammar,
            n.words,
            n.kanji,
            n.grammar
        ),
    );
    out.note(if plan.studied_today {
        "Hôm nay sếp đã có lượt học."
    } else {
        "Hôm nay sếp chưa học lượt nào."
    });
    if plan.quick_done {
        out.note("Buổi học ngắn (Lingora Quick) hôm nay đã xong.");
    }
    let q = roadmap::daily_quota(conn, ctx.now, ctx.today)?;
    if q.has_goal {
        if let Some(m) = q.minutes {
            out.current_minutes = Some(m);
            out.fact(
                "plan_minutes",
                "Thời gian học đã đặt cho hôm nay",
                format!("{m} phút"),
            );
        }
        out.fact(
            "plan_review_minutes",
            "Phần thời gian dành cho thẻ ôn hôm nay",
            format!("{} phút", q.review_minutes),
        );
        out.fact(
            "plan_due_start",
            "Thẻ ôn đến hạn lúc lập kế hoạch hôm nay",
            format!("{} thẻ", q.due_reviews),
        );
        out.fact(
            "plan_new_quota",
            "Mục mới app xếp cho hôm nay",
            format!(
                "{} mục ({} từ, {} mẫu, {} chữ Hán)",
                q.words + q.grammar + q.kanji,
                q.words,
                q.grammar,
                q.kanji
            ),
        );
        if let Some(note) = &q.note {
            out.note(format!("Ghi chú của bộ xếp hạn mức: {note}"));
        }
        out.note(
            "Cách chia: thẻ ôn đến hạn và lỗ hổng đi trước; thời gian còn lại mới dành cho mục mới, nên ngày nhiều thẻ ôn thì mục mới ít đi.",
        );
        out.note(
            "Thứ tự trong buổi: cặp dễ nhầm và câu kiểm tra lại trước, rồi thẻ nào hẹn sớm hơn thì hỏi trước. Mục mở hôm nay có giờ hẹn muộn nhất nên đứng sau thẻ ôn: từ, rồi mẫu ngữ pháp, cuối cùng là chữ Hán (app chỉ mở chữ nằm trong từ đang học).",
        );
    } else {
        out.note(NO_GOAL);
    }
    out.metrics(
        "Kế hoạch hôm nay",
        &["plan_due", "plan_gaps", "plan_new", "plan_minutes"],
    );
    Ok(())
}

fn search_knowledge(conn: &Connection, query: &str, out: &mut ToolOut) -> Result<()> {
    let found = content::search(conn, LANG_JA, query, 8)?;
    if found.is_empty() {
        out.note(format!("Không tìm thấy mục nào khớp “{query}” trong kho."));
        return Ok(());
    }
    let mut cards = Vec::new();
    for l in &found {
        if let Some(line) = item_line(conn, l.item_id)? {
            let state = if memory::item_reviewed(conn, l.item_id)? {
                "đã học"
            } else {
                "chưa học trong app"
            };
            out.note(format!("Kết quả tìm “{query}”: {line} — {state}"));
        }
        if let Some(c) = item_card(conn, l.item_id, None)? {
            cards.push(c);
        }
    }
    out.block(
        "items",
        format!("Kết quả tìm “{query}”"),
        json!({ "items": cards }),
    );
    Ok(())
}

fn first_of(v: &Option<content::Sourced<Vec<String>>>) -> Option<String> {
    v.as_ref()
        .map(|s| s.value.join("; "))
        .filter(|s| !s.is_empty())
}

fn item_details(conn: &Connection, id: i64, out: &mut ToolOut) -> Result<()> {
    let Some(label) = content::item_label(conn, id)? else {
        out.note(format!("Không có mục {id} trong kho."));
        return Ok(());
    };
    let level = content::jlpt_level_of(conn, id)?;
    let head = format!("[{id}] {} {}", kind_name(&label.kind), label.text);
    out.note(format!(
        "{head}{}{}",
        label
            .reading
            .as_ref()
            .map(|r| format!(", đọc là {r}"))
            .unwrap_or_default(),
        level.map(|l| format!(", cấp N{l}")).unwrap_or_default()
    ));
    match label.kind.as_str() {
        content::KIND_WORD => {
            if let Some(w) = content::word_view(conn, id)? {
                match first_of(&w.meanings_vi) {
                    Some(vi) => out.note(format!("{head}: nghĩa tiếng Việt: {vi}")),
                    None => out.note(format!(
                        "{head}: chưa có nghĩa tiếng Việt; nghĩa tiếng Anh từ dữ liệu gốc: {}",
                        w.meanings.join("; ")
                    )),
                }
                if let Some(hv) = &w.han_viet {
                    out.note(format!("{head}: âm Hán Việt: {}", hv.value));
                }
                if !w.kanji.is_empty() {
                    out.note(format!("{head}: gồm các chữ Hán {}", w.kanji.join(", ")));
                }
                for s in w.examples.iter().take(2) {
                    out.note(format!(
                        "{head}: câu ví dụ: {}{}",
                        s.text,
                        s.translation_vi
                            .as_ref()
                            .map(|t| format!(" ({})", t.value))
                            .unwrap_or_default()
                    ));
                }
            }
        }
        content::KIND_KANJI => {
            if let Some(k) = content::kanji_brief(conn, id)? {
                if !k.han_viet.is_empty() {
                    out.note(format!("{head}: âm Hán Việt: {}", k.han_viet.join(", ")));
                }
                match first_of(&k.meanings_vi) {
                    Some(vi) => out.note(format!("{head}: nghĩa: {vi}")),
                    None => out.note(format!(
                        "{head}: nghĩa tiếng Anh từ dữ liệu gốc: {}",
                        k.meanings.join("; ")
                    )),
                }
                if !k.on.is_empty() || !k.kun.is_empty() {
                    out.note(format!(
                        "{head}: âm on: {}; âm kun: {}",
                        k.on.join(", "),
                        k.kun.join(", ")
                    ));
                }
                if let Some(m) = &k.mnemonic {
                    out.note(format!("{head}: mẹo nhớ đã lưu: {}", m.value));
                }
            }
        }
        content::KIND_GRAMMAR => {
            if let Some(g) = grammar::brief(conn, id)? {
                let meaning = first_of(&g.meanings_vi)
                    .or(g.gloss_vi.as_ref().map(|s| s.value.clone()))
                    .or(g.meaning_en.clone());
                if let Some(m) = meaning {
                    out.note(format!("{head}: nghĩa: {m}"));
                }
                if let Some(e) = &g.explanation_vi {
                    let short: String = e.value.chars().take(600).collect();
                    out.note(format!("{head}: giải thích đã lưu: {short}"));
                }
            }
            let f = content::fields(conn, id)?;
            if let Some(v) = f.get(content::FIELD_FORMATION) {
                out.note(format!("{head}: công thức: {v}"));
            }
            if let Some(v) = f.get(content::FIELD_EXAMPLE_JA) {
                out.note(format!("{head}: ví dụ từ dữ liệu gốc: {v}"));
            }
            for c in grammar::contrasts_of(conn, id)?.into_iter().take(3) {
                let short: String = c.explanation_vi.chars().take(400).collect();
                out.note(format!("{head} so với {}: {short}", c.other_pattern));
            }
        }
        _ => {}
    }
    learning_state(conn, id, &label, out)?;
    let errors = profile::errors_of(conn, id)?;
    let total: i64 = errors.iter().map(|e| e.1).sum();
    if total > 0 {
        out.fact(
            format!("item{id}_errors"),
            format!("Số lỗi sếp đã mắc với {}", label.text),
            format!("{total} lỗi"),
        );
        let list = errors
            .iter()
            .map(|(c, _)| assessment::category_label(c).unwrap_or("khác"))
            .collect::<Vec<_>>()
            .join(", ");
        out.note(format!("{head}: nhóm lỗi sếp từng mắc: {list}."));
    } else {
        out.note(format!(
            "{head}: chưa ghi nhận lỗi nào của sếp với mục này."
        ));
    }
    if let Some(c) = item_card(conn, id, None)? {
        out.block("items", label.text.clone(), json!({ "items": [c] }));
    }
    Ok(())
}

fn skill_text(code: &str) -> &'static str {
    match memory::Skill::parse(code) {
        Some(memory::Skill::Meaning) => "hiểu nghĩa",
        Some(memory::Skill::Reading) => "đọc được",
        Some(memory::Skill::Recall) => "nhìn nghĩa nhớ ra từ",
        Some(memory::Skill::Kanji) => "nhận mặt chữ Hán",
        Some(memory::Skill::Usage) => "dùng trong câu",
        None => "kỹ năng khác",
    }
}

/// Mục này sếp học tới đâu: ngày gặp lần đầu và trạng thái từng kỹ năng. Từ và chữ Hán cùng mặt chữ
/// (東) là hai mục có lịch riêng, nên nói rõ đang nói về mục nào.
fn learning_state(
    conn: &Connection,
    id: i64,
    label: &content::ItemLabel,
    out: &mut ToolOut,
) -> Result<()> {
    let what = format!("{} {}", kind_name(&label.kind), label.text);
    if label.kind == content::KIND_WORD && label.text.chars().count() == 1
        || label.kind == content::KIND_KANJI
    {
        out.note(format!(
            "“{}” có thể vừa là từ vừa là chữ Hán; đó là hai mục học riêng, số liệu dưới đây là của {what}.",
            label.text
        ));
    }
    let answers = memory::answers_of_items(conn, &[id])?;
    let Some(first) = answers.iter().map(|a| a.answered_at).min() else {
        out.note(format!("{what}: sếp chưa học mục này trong app."));
        return Ok(());
    };
    out.fact(
        format!("item{id}_first"),
        format!("Ngày đầu tiên học {what} trong app"),
        date(planner::local_day(first)),
    );
    for c in memory::cards_of_item(conn, id)? {
        let skill = skill_text(&c.skill);
        if c.state == "new" {
            out.note(format!("{what}, kỹ năng {skill}: đã mở, chưa hỏi lần nào."));
            continue;
        }
        let state = if c.is_solid() {
            "đã vững"
        } else {
            "đang củng cố"
        };
        out.note(format!("{what}, kỹ năng {skill}: {state}."));
        out.fact(
            format!("item{id}_{}_due", c.skill),
            format!("Lần ôn kế tiếp của {what}, kỹ năng {skill}"),
            date(planner::local_day(c.due)),
        );
    }
    Ok(())
}

/// Số ảnh chụp dự báo hiện trong bảng.
const HISTORY_ROWS: usize = 10;

/// Ngày dự kiến những ngày gần đây và những gì đổi cùng lúc. Chỉ nêu số liệu trước, sau: app không tách
/// được từng nguyên nhân góp bao nhiêu ngày.
fn forecast_history(conn: &Connection, ctx: Ctx, out: &mut ToolOut) -> Result<()> {
    use roadmap::living;
    living::refresh(conn, ctx.now, ctx.today)?;
    let from = ctx.today - Duration::days(living::HISTORY_DAYS - 1);
    let snaps: Vec<_> = living::daily_since(conn, from)?
        .into_iter()
        .filter(|s| s.snapshot_date <= ctx.today && s.estimated_completion.is_some())
        .collect();
    let Some(cur) = snaps.last() else {
        out.note("Chưa có lịch sử ngày dự kiến: sếp chưa chốt lộ trình hoặc app chưa chụp dự báo ngày nào.");
        return Ok(());
    };
    let eta = |s: &living::ForecastSnapshot| s.estimated_completion.map(date).unwrap_or_default();
    out.fact(
        "hist_now",
        "Ngày dự kiến hoàn thành cả củng cố, bản mới nhất",
        eta(cur),
    );
    if let Some(prev) = snaps.iter().rev().nth(1) {
        out.fact(
            "hist_prev_day",
            "Ngày của ảnh chụp liền trước",
            date(prev.snapshot_date),
        );
        out.fact("hist_prev", "Ngày dự kiến ở ảnh chụp liền trước", eta(prev));
        for (key, label, a, b, unit) in [
            (
                "hist_left",
                "Mục còn phải học",
                prev.remaining_items,
                cur.remaining_items,
                " mục",
            ),
            (
                "hist_due",
                "Thẻ ôn đang tồn",
                prev.review_backlog,
                cur.review_backlog,
                " thẻ",
            ),
            (
                "hist_recall",
                "Tỉ lệ nhớ dùng để dự báo",
                prev.recall_percent,
                cur.recall_percent,
                "%",
            ),
            (
                "hist_minutes",
                "Số phút mỗi ngày của mục tiêu",
                prev.daily_minutes,
                cur.daily_minutes,
                " phút",
            ),
        ] {
            out.fact(
                format!("{key}_before"),
                format!("{label}, ảnh chụp liền trước"),
                format!("{a}{unit}"),
            );
            out.fact(
                format!("{key}_after"),
                format!("{label}, bản mới nhất"),
                format!("{b}{unit}"),
            );
        }
        if prev.forecast_version != cur.forecast_version {
            out.note("Giữa hai ảnh chụp này app đã cập nhật cách tính dự báo, nên chênh lệch không nói lên việc sếp học nhanh hay chậm đi.");
        }
        if prev.goal_id != cur.goal_id || prev.daily_minutes != cur.daily_minutes {
            out.note("Giữa hai ảnh chụp này sếp đã đổi mục tiêu hoặc số phút, nên hai ngày dự kiến không so trực tiếp được.");
        }
    }
    match living::change(conn, ctx.today)? {
        Some(c) => {
            out.fact("hist_shift", "Ngày dự kiến đổi bao nhiêu so với lần so được gần nhất", format!("{} {} ngày", if c.direction == "earlier" { "sớm hơn" } else { "muộn hơn" }, c.days));
            out.note(format!("Thay đổi dự báo: {}", c.message));
        }
        None => out.note("So với lần so được gần nhất, ngày dự kiến không đổi đáng kể (đổi một ngày là dao động thường) hoặc chưa có lần nào so được."),
    }
    let confirms = planner::radar::confirms_since(conn, planner::day_start_utc(from))?;
    if !confirms.is_empty() {
        out.fact(
            "hist_radar",
            "Mục Knowledge Radar xác nhận sếp biết từ trước trong 30 ngày qua (bỏ khỏi phần phải học)",
            format!("{} mục", confirms.len()),
        );
        for (item, at) in confirms.iter().take(6) {
            if let Some(line) = item_line(conn, *item)? {
                out.note(format!(
                    "Radar xác nhận ngày {}: {line}",
                    date(planner::local_day(*at))
                ));
            }
        }
    }
    out.note("App không tách được mỗi nguyên nhân góp bao nhiêu ngày; chỉ nêu các số cùng thay đổi, không khẳng định nguyên nhân.");
    let skip = snaps.len().saturating_sub(HISTORY_ROWS);
    let rows: Vec<Value> = snaps[skip..]
        .iter()
        .map(|s| {
            let radar = confirms
                .iter()
                .filter(|c| planner::local_day(c.1) == s.snapshot_date)
                .count();
            json!([
                s.snapshot_date.format("%d/%m").to_string(),
                eta(s),
                format!("{} mục", s.remaining_items),
                format!("{}%", s.recall_percent),
                if radar > 0 {
                    format!("{radar} mục")
                } else {
                    "không có".to_string()
                },
            ])
        })
        .collect();
    out.block(
        "table",
        "Ngày dự kiến những ngày gần đây",
        json!({
            "columns": ["Ngày", "Dự kiến hoàn thành", "Còn phải học", "Tỉ lệ nhớ", "Radar xác nhận"],
            "rows": rows,
            "note": "Ngày dự kiến là dự báo, gồm cả 2 tuần củng cố; không phải cam kết.",
        }),
    );
    Ok(())
}

fn related_items(conn: &Connection, id: i64, out: &mut ToolOut) -> Result<()> {
    let Some(label) = content::item_label(conn, id)? else {
        out.note(format!("Không có mục {id} trong kho."));
        return Ok(());
    };
    let groups: [(&str, &str, bool); 10] = [
        (content::LINK_PERSONAL_CONFUSION, "sếp từng nhầm với", true),
        (content::LINK_CONFUSABLE, "dễ nhầm với", true),
        (content::LINK_CONFUSABLE, "dễ nhầm với", false),
        (content::LINK_PREREQUISITE, "cần học trước", true),
        (content::LINK_PREREQUISITE, "là nền cho", false),
        (content::LINK_RECOMMENDED_BEFORE, "nên học trước", true),
        (content::LINK_RELATED, "cùng nhóm kiến thức với", true),
        (content::LINK_EXTENSION, "mở rộng thành", true),
        (content::LINK_KANJI_IN_WORD, "liên quan qua chữ Hán", true),
        (content::LINK_KANJI_IN_WORD, "liên quan qua chữ Hán", false),
    ];
    let mut seen = std::collections::HashSet::new();
    let mut cards = Vec::new();
    for (kind, what, from) in groups {
        let ids = if from {
            content::links_from(conn, id, kind)?
        } else {
            content::links_to(conn, id, kind)?
        };
        for other in ids.into_iter().take(6) {
            if other == id || !seen.insert(other) || cards.len() >= 8 {
                continue;
            }
            if let Some(line) = item_line(conn, other)? {
                out.note(format!("{} {what} {line}", label.text));
            }
            if let Some(c) = item_card(conn, other, Some(what.to_string()))? {
                cards.push(c);
            }
        }
    }
    if label.kind == content::KIND_GRAMMAR {
        for c in grammar::contrasts_of(conn, id)?.into_iter().take(3) {
            let short: String = c.explanation_vi.chars().take(400).collect();
            out.note(format!(
                "So sánh đã lưu giữa {} và {}: {short}",
                label.text, c.other_pattern
            ));
        }
    }
    if cards.is_empty() {
        out.note(format!(
            "Kho chưa có liên kết nào (dễ nhầm, điều kiện tiên quyết, chữ Hán chung) cho {}.",
            label.text
        ));
    } else {
        out.block(
            "items",
            format!("Liên quan tới {}", label.text),
            json!({ "items": cards }),
        );
    }
    Ok(())
}

fn current_unit(conn: &Connection, ctx: Ctx, out: &mut ToolOut) -> Result<()> {
    let Some(g) = goal::current_goal(conn)? else {
        out.note(NO_GOAL);
        return Ok(());
    };
    let list = units::stored(conn, g.id)?;
    if list.is_empty() {
        out.note(
            "Coach chưa nhóm Unit nào cho lộ trình hiện tại; các bài đang đi theo thứ tự của app.",
        );
        return Ok(());
    }
    let states = units::states(conn, &list, ctx.now, coach::GAP_LOOKBACK_DAYS)?;
    // Unit đang học: Unit đầu tiên chưa học hết; học hết cả rồi thì Unit đầu tiên chưa vững.
    let idx = states
        .iter()
        .position(|s| s.learned < s.total)
        .or_else(|| states.iter().position(|s| s.phase() != "solid"))
        .unwrap_or(list.len() - 1);
    let (u, s) = (&list[idx], &states[idx]);
    out.fact("unit_title", "Unit đang học", u.title.clone());
    out.fact(
        "unit_total",
        "Số mục trong Unit",
        format!("{} mục", s.total),
    );
    out.fact(
        "unit_learned",
        "Đã học trong Unit",
        format!("{} mục", s.learned),
    );
    out.fact(
        "unit_consolidating",
        "Đang củng cố trong Unit",
        format!("{} mục", s.consolidating),
    );
    out.fact(
        "unit_solid",
        "Đã vững trong Unit",
        format!("{} mục", s.solid),
    );
    out.fact(
        "unit_applied",
        "Đã vận dụng được trong câu",
        format!("{} mục", s.applied),
    );
    out.note(format!("Unit đang học “{}”: {}", u.title, u.can_do));
    out.note(format!("Lý do Coach nhóm Unit này: {}", u.why));
    let mut cards = Vec::new();
    for id in u.item_ids.iter().take(8) {
        if let Some(line) = item_line(conn, *id)? {
            out.note(format!("Mục trong Unit: {line}"));
        }
        if let Some(c) = item_card(conn, *id, None)? {
            cards.push(c);
        }
    }
    out.metrics(
        &format!("Unit “{}”", u.title),
        &[
            "unit_total",
            "unit_learned",
            "unit_consolidating",
            "unit_solid",
            "unit_applied",
        ],
    );
    if !cards.is_empty() {
        out.block("items", "Một số mục trong Unit", json!({ "items": cards }));
    }
    Ok(())
}

fn knowledge_radar(conn: &Connection, ctx: Ctx, out: &mut ToolOut) -> Result<()> {
    let r = planner::radar::summary(conn, ctx.now)?;
    let st = &r.stats;
    out.fact(
        "radar_explored",
        format!("Câu thăm dò phần chưa học, {} ngày qua", st.window_days),
        format!("{} câu", st.answered),
    );
    out.fact(
        "radar_explored_correct",
        format!("Câu thăm dò trả lời đúng, {} ngày qua", st.window_days),
        format!("{} câu", st.correct),
    );
    out.fact(
        "radar_confirmed",
        "Mục Radar đã xác nhận biết từ trước",
        format!("{} mục", r.confirmed_total),
    );
    out.fact(
        "radar_claims",
        "Mục sếp kể đã học ngoài app, chưa kiểm chứng",
        format!("{} mục", r.claims.len()),
    );
    out.fact(
        "radar_pending",
        "Mục đã đúng nhưng chưa đủ bằng chứng",
        format!("{} mục", r.pending.len()),
    );
    if st.signal {
        out.note(
            "Tín hiệu: tỉ lệ đúng của câu thăm dò cao hơn hẳn mức đoán, có thể sếp đã học thêm ở đâu đó (app không biết là ở đâu).",
        );
    } else if st.answered < planner::radar::SIGNAL_MIN_PROBES {
        out.note(format!(
            "Chưa đủ câu thăm dò để nói về tiến bộ ngoài lộ trình (cần ít nhất {}).",
            planner::radar::SIGNAL_MIN_PROBES
        ));
    }
    if !r.reopened.is_empty() {
        out.fact(
            "radar_reopened",
            "Mục Radar đã xác nhận nhưng sai mới nên về lịch học",
            format!("{} mục", r.reopened.len()),
        );
    }
    // Chỉ nói lộ trình ngắn lại khi simulator tính ra chênh lệch ngay lúc xác nhận.
    if let Some(n) = &r.notice {
        if let (Some(d), Some(a)) = (n.days_saved, n.eta_after) {
            out.fact(
                "radar_days_saved",
                "Số ngày ngày dự kiến sớm lên nhờ các mục Radar mới xác nhận (simulator tính)",
                format!("{d} ngày"),
            );
            out.fact(
                "radar_eta_after",
                "Ngày dự kiến hiện nay, gồm cả củng cố",
                date(a),
            );
        }
    }
    let mut cards = Vec::new();
    for (label, list) in [
        ("Radar đã xác nhận", &r.confirmed),
        ("Chờ thêm bằng chứng", &r.pending),
        ("Sếp kể đã học", &r.claims),
        ("Sai mới, đã về lịch học", &r.reopened),
    ] {
        for it in list.iter().take(6) {
            if let Some(line) = item_line(conn, it.item_id)? {
                out.note(format!("{label}: {line} — {}", it.note));
            }
            if let Some(c) = item_card(conn, it.item_id, Some(format!("{label}: {}", it.note)))? {
                cards.push(c);
            }
        }
    }
    if !cards.is_empty() {
        out.block("items", "Knowledge Radar", json!({ "items": cards }));
    }
    Ok(())
}
