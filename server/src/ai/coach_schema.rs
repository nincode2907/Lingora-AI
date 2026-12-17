//! Khuôn dữ liệu của các việc Lingora Coach: `coach_session`, `coach_daily`, `coach_weekly`,
//! `coach_goal`.
//!
//! Thẻ «Hôm nay» (v2, `coach_session` và `coach_daily`) có ba lớp: số liệu trực tiếp do code hiển thị
//! lúc đọc (AI không viết chữ số nào), nhận định (`insight`) và chiến lược (`strategy`). Nhận định và
//! chiến lược thuộc bộ loại cố định (`coach::eligibility`): AI chỉ được chọn loại đủ điều kiện và chỉ
//! trỏ tới sự kiện của loại đó. Danh sách từ khoá chủ đề chỉ còn là lớp chặn phụ.
//!
//! Đầu vào chỉ gồm số liệu code đã tính ([`Basis`]): mỗi sự kiện có mã (`key`), chữ căn cứ và cỡ mẫu.
//! AI không viết con số nào: nhận định chỉ trỏ tới sự kiện bằng `evidence_keys`, code tự lấy chữ căn
//! cứ khi lưu. Kết quả bị bỏ (không lưu gì) nếu:
//! - thừa/thiếu trường, quá dài/quá ngắn, trỏ tới sự kiện không có trong đầu vào;
//! - nhắc tới loại mục hoặc kỹ năng chưa đủ dữ liệu (cổng dữ liệu);
//! - xưng hô sai (Coach xưng «em», gọi người học «sếp», không dùng «bạn»);
//! - đề xuất vượt giới hạn (xem `planner::strategy`), hoặc đề xuất khi không được phép.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::coach::eligibility::{Eligibility, InsightType, StrategyType};
use crate::coach::evidence::TOPIC_TERMS;
use crate::coach::quality::{self, Issue};
use crate::coach::weekly::Metric;
use crate::coach::{Context, MAX_INSIGHTS_PER_JOB};
use crate::planner::strategy::{self, Mix};

pub const SESSION_VERSION: i64 = 2;
pub const WEEKLY_VERSION: i64 = 1;
pub const GOAL_VERSION: i64 = 1;
pub const DAILY_VERSION: i64 = 2;

// ---------------------------------------------------------------------------------------------
// Đầu vào

/// Một sự kiện đủ dữ liệu gửi AI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FactIn {
    pub key: String,
    pub label: String,
    pub value: String,
    pub n: i64,
}

/// Căn cứ gửi AI: chỉ sự kiện đủ dữ liệu, kèm chủ đề được phép nhắc và chủ đề còn thiếu dữ liệu.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Basis {
    pub facts: Vec<FactIn>,
    /// Mã chủ đề (`word`, `kanji`, `grammar`, `skill_meaning`, ...) đủ dữ liệu.
    pub allowed_topics: Vec<String>,
    /// Tên các chủ đề chưa đủ dữ liệu: AI không được nhận định về chúng.
    pub missing_topics: Vec<String>,
}

/// Một mục trí nhớ do code dựng (điểm mạnh, điểm yếu, thói quen) để AI diễn đạt lại.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    pub id: String,
    /// `strength`, `weakness` hay `habit`.
    pub kind: String,
    pub text: String,
    pub evidence: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionInput {
    /// `quick` (xong buổi 5 phút) hoặc `answers` (đủ lượt mới).
    pub trigger: String,
    /// Tổng số lượt trả lời lúc xếp việc (để lần sau biết «lượt mới»).
    pub total_logs: i64,
    pub goal: Option<String>,
    pub minutes_per_day: Option<i64>,
    pub due_now: i64,
    pub break_days: Option<i64>,
    /// Ngày học gần nhất trước hôm nay cách hôm nay mấy ngày (1 là hôm qua).
    #[serde(default)]
    pub last_day_ago: Option<i64>,
    pub basis: Basis,
    pub candidates: Vec<Candidate>,
    /// Nhận định gần đây, để không lặp lại.
    pub recent_insights: Vec<String>,
    pub context: Context,
    pub eligibility: Eligibility,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GoalInput {
    pub goal_id: i64,
    pub goal: String,
    pub previous_goal: Option<String>,
    pub minutes_per_day: i64,
    pub basis: Basis,
    pub candidates: Vec<Candidate>,
    pub recent_insights: Vec<String>,
    /// Chiến lược đang áp dụng (đã duyệt), nếu có.
    pub active_strategy: Option<String>,
}

/// Lời chào đầu ngày (`coach_daily`): sếp mở app lần đầu trong ngày. Code đã tính kế hoạch hôm nay
/// và kết quả buổi gần nhất; AI chỉ viết lời.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DailyInput {
    /// Ngày địa phương `YYYY-MM-DD` mà lời chào dành cho.
    pub day: String,
    pub day_number: Option<i64>,
    pub goal: Option<String>,
    pub minutes_per_day: Option<i64>,
    pub plan: crate::planner::today::PlanCounts,
    pub break_days: Option<i64>,
    /// Ngày học gần nhất trước hôm nay cách hôm nay mấy ngày (1 là hôm qua).
    #[serde(default)]
    pub last_day_ago: Option<i64>,
    pub basis: Basis,
    pub recent_insights: Vec<String>,
    /// Chiến lược hiện tại trong trí nhớ của Coach, nếu có.
    pub strategy: Option<String>,
    pub context: Context,
    pub eligibility: Eligibility,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DailyResult {
    pub brief: BriefOut,
}

/// Kết quả đánh giá đề xuất trước (con số và kết luận do code tính).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReviewIn {
    pub proposal_id: i64,
    pub title: String,
    pub verdict: String,
    pub numbers: String,
    /// Đầy đủ kết quả đánh giá (JSON) để lưu cùng đề xuất.
    pub evaluation: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeeklyInput {
    pub week_start: String,
    pub goal: Option<String>,
    pub basis: Basis,
    pub metrics: Vec<Metric>,
    pub review: Option<ReviewIn>,
    /// Được đề xuất không (không có đề xuất đang chờ hay đang áp dụng).
    pub can_propose: bool,
    /// Tỉ lệ hiện tại; có thì được đề xuất đổi tỉ lệ (không có kỹ năng nào bị tạm bỏ).
    pub mix: Option<Mix>,
}

// ---------------------------------------------------------------------------------------------
// Kết quả

/// Một lớp lời của thẻ «Hôm nay»: loại (thuộc bộ cố định), chữ và căn cứ.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayerOut {
    #[serde(rename = "type")]
    pub kind: String,
    pub text: String,
    pub evidence_keys: Vec<String>,
}

/// Thẻ «Hôm nay» v2: tiêu đề, nhận định (có thể không có) và chiến lược. Con số sống do code hiển thị.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BriefOut {
    pub title: String,
    pub insight: Option<LayerOut>,
    pub strategy: LayerOut,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InsightOut {
    pub kind: String,
    pub text: String,
    pub evidence_keys: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EntryOut {
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryOut {
    pub entries: Vec<EntryOut>,
    pub current_strategy: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionResult {
    pub brief: BriefOut,
    pub insights: Vec<InsightOut>,
    pub memory: MemoryOut,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoalResult {
    pub insights: Vec<InsightOut>,
    pub memory: MemoryOut,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MixOut {
    pub words: i64,
    pub kanji: i64,
    pub grammar: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProposalOut {
    /// `mix` hoặc `method`.
    pub kind: String,
    pub title: String,
    pub rationale: String,
    pub evidence_keys: Vec<String>,
    pub mix: Option<MixOut>,
    pub method_text: Option<String>,
    pub duration_days: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeeklyResult {
    pub headline: String,
    pub wins: Vec<String>,
    pub focus: Vec<String>,
    pub strategy: String,
    pub review_text: Option<String>,
    pub evidence_keys: Vec<String>,
    pub proposal: Option<ProposalOut>,
}

// ---------------------------------------------------------------------------------------------
// Phần kiểm chung

pub(crate) fn chars(s: &str) -> usize {
    s.chars().count()
}

/// Chủ đề bị nhắc tới trong `text` mà chưa đủ dữ liệu: trả từ khoá đã gặp.
pub fn mentions_missing_topic(text: &str, allowed: &[String]) -> Option<&'static str> {
    let low = text.to_lowercase();
    for (topic, terms) in TOPIC_TERMS {
        if allowed.iter().any(|a| a == topic) {
            continue;
        }
        if let Some(t) = terms.iter().find(|t| low.contains(**t)) {
            return Some(t);
        }
    }
    None
}

/// Có gọi người học là «bạn» không («bạn bè» là từ khác, được phép).
pub fn uses_wrong_address(text: &str) -> bool {
    let low = text.to_lowercase();
    let mut rest = low.as_str();
    while let Some(pos) = rest.find("bạn") {
        let before_ok = rest[..pos]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        let after = &rest[pos + "bạn".len()..];
        let after_ok = after.chars().next().is_none_or(|c| !c.is_alphanumeric());
        if before_ok && after_ok && !after.trim_start().starts_with("bè") {
            return true;
        }
        rest = after;
    }
    false
}

fn check_text(
    text: &str,
    what: &str,
    (lo, hi): (usize, usize),
    basis: &Basis,
) -> Result<String, String> {
    let t = text.trim().to_string();
    if !(lo..=hi).contains(&chars(&t)) {
        return Err(format!("{what} cần {lo}–{hi} ký tự, có {}", chars(&t)));
    }
    if uses_wrong_address(&t) {
        return Err(format!(
            "{what} gọi người học là “bạn”: Coach xưng “em” và gọi người học là “sếp”"
        ));
    }
    if let Some(term) = mentions_missing_topic(&t, &basis.allowed_topics) {
        return Err(format!(
            "{what} nhắc “{term}” nhưng chưa đủ dữ liệu về chủ đề đó"
        ));
    }
    Ok(t)
}

/// Thêm dấu chấm khi câu thiếu dấu kết thúc (lỗi nhỏ, không đáng bỏ cả kết quả).
pub(crate) fn end_sentence(t: String) -> String {
    if t.trim_end().ends_with(['.', '!', '?', '…', '”', ')', '」']) {
        t
    } else {
        format!("{}.", t.trim_end())
    }
}

/// Kiểm chất lượng (xem `coach::quality`); `title` thì không xét dấu kết câu.
pub(crate) fn check_quality(
    text: &str,
    what: &str,
    max_sentences: usize,
    ai_layer: bool,
) -> Result<(), String> {
    let issues: Vec<Issue> = if ai_layer {
        quality::lint_ai(text, max_sentences)
    } else {
        quality::lint(text)
    }
    .into_iter()
    .filter(|i| *i != Issue::NoEndPunctuation)
    .collect();
    match issues.first() {
        Some(i) => Err(format!("{what}: {}", quality::describe(i))),
        None => Ok(()),
    }
}

fn check_keys(keys: Vec<String>, what: &str, basis: &Basis) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for k in keys {
        if !basis.facts.iter().any(|f| f.key == k) {
            return Err(format!(
                "{what} trỏ tới sự kiện “{k}” không có trong số liệu đã gửi"
            ));
        }
        if !out.contains(&k) {
            out.push(k);
        }
    }
    if out.is_empty() {
        return Err(format!(
            "{what} phải trỏ tới ít nhất một sự kiện làm căn cứ"
        ));
    }
    if out.len() > 5 {
        return Err(format!("{what} trỏ tới quá 5 sự kiện"));
    }
    Ok(out)
}

const TITLE: (usize, usize) = (5, 80);
const INSIGHT: (usize, usize) = (15, 240);
const ENTRY: (usize, usize) = (10, 200);
const STRATEGY: (usize, usize) = (10, 300);
const HEADLINE: (usize, usize) = (10, 120);
const WIN: (usize, usize) = (10, 200);
const METHOD: (usize, usize) = (10, 300);
const RATIONALE: (usize, usize) = (20, 400);
const REVIEW: (usize, usize) = (10, 300);
const MAX_LIST: usize = 3;

pub(crate) fn parse<T: serde::de::DeserializeOwned>(value: Value, what: &str) -> Result<T, String> {
    serde_json::from_value(value).map_err(|e| format!("sai khuôn {what}: {e}"))
}

/// Sự kiện được làm căn cứ cho một loại nhận định trong danh sách (`strength`, `weakness`…), theo
/// cổng dữ liệu; `None` khi loại đó không bị giới hạn (`method`).
fn kind_keys(kind: &str, el: &Eligibility) -> Option<Vec<String>> {
    let types: &[InsightType] = match kind {
        "strength" => &[InsightType::SkillStrength],
        "weakness" => &[InsightType::SkillWeakness, InsightType::RecentMistakes],
        "habit" => &[InsightType::HabitConsistency],
        "progress" => &[InsightType::WeeklyTrend, InsightType::LongTermAbility],
        _ => return None,
    };
    Some(
        types
            .iter()
            .filter_map(|t| el.insight(*t))
            .flat_map(|i| i.keys.iter().cloned())
            .collect(),
    )
}

fn check_insights(
    list: Vec<InsightOut>,
    max: usize,
    basis: &Basis,
    el: Option<&Eligibility>,
) -> Result<Vec<InsightOut>, String> {
    if list.len() > max {
        return Err(format!("nhiều nhất {max} nhận định, có {}", list.len()));
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for i in list {
        if !crate::coach::store::INSIGHT_KINDS.contains(&i.kind.as_str()) {
            return Err(format!("loại nhận định lạ: {}", i.kind));
        }
        let text = end_sentence(check_text(&i.text, "nhận định", INSIGHT, basis)?);
        check_quality(&text, "nhận định", 3, false)?;
        let keys = check_keys(i.evidence_keys, "nhận định", basis)?;
        if let Some(allowed) = el.and_then(|e| kind_keys(&i.kind, e)) {
            if allowed.is_empty() {
                return Err(format!(
                    "nhận định loại “{}” chưa đủ dữ liệu (cổng dữ liệu không cho phép)",
                    i.kind
                ));
            }
            if let Some(k) = keys.iter().find(|k| !allowed.contains(k)) {
                return Err(format!(
                    "nhận định loại “{}” không được dựa vào sự kiện “{k}”",
                    i.kind
                ));
            }
        }
        if seen.insert(text.to_lowercase()) {
            out.push(InsightOut {
                kind: i.kind,
                text,
                evidence_keys: keys,
            });
        }
    }
    Ok(out)
}

fn check_memory(
    m: MemoryOut,
    candidates: &[Candidate],
    basis: &Basis,
) -> Result<MemoryOut, String> {
    let mut seen = HashSet::new();
    let mut entries = Vec::new();
    for e in m.entries {
        if !candidates.iter().any(|c| c.id == e.id) {
            return Err(format!(
                "mục trí nhớ “{}” không nằm trong danh sách ứng viên",
                e.id
            ));
        }
        if !seen.insert(e.id.clone()) {
            return Err(format!("mục trí nhớ “{}” bị lặp", e.id));
        }
        entries.push(EntryOut {
            text: check_text(&e.text, "mục trí nhớ", ENTRY, basis)?,
            id: e.id,
        });
    }
    let current_strategy = match m.current_strategy {
        Some(s) => Some(check_text(&s, "current_strategy", STRATEGY, basis)?),
        None => None,
    };
    Ok(MemoryOut {
        entries,
        current_strategy,
    })
}

/// Mã loại (chuỗi) thành loại nhận định hay chiến lược.
fn parse_type<T: serde::de::DeserializeOwned>(code: &str) -> Option<T> {
    serde_json::from_value(Value::String(code.to_string())).ok()
}

/// Kiểm thẻ «Hôm nay» v2 theo cổng dữ liệu `el`.
fn check_brief(
    raw: BriefOut,
    basis: &Basis,
    el: &Eligibility,
    last_day_ago: Option<i64>,
) -> Result<BriefOut, String> {
    // «Hôm qua» chỉ đúng khi ngày học gần nhất là hôm qua; sai thì code sửa, không tốn lượt AI.
    let raw = BriefOut {
        title: quality::fix_yesterday(&raw.title, last_day_ago),
        insight: raw.insight.map(|i| LayerOut {
            text: quality::fix_yesterday(&i.text, last_day_ago),
            ..i
        }),
        strategy: LayerOut {
            text: quality::fix_yesterday(&raw.strategy.text, last_day_ago),
            ..raw.strategy
        },
    };
    let title = check_text(&raw.title, "brief.title", TITLE, basis)?;
    check_quality(&title, "brief.title", 1, true)?;
    let insight = match raw.insight {
        None => None,
        Some(i) => {
            let kind: InsightType =
                parse_type(&i.kind).ok_or_else(|| format!("loại nhận định lạ: {}", i.kind))?;
            let Some(allowed) = el.insight(kind) else {
                return Err(format!(
                    "nhận định loại “{}” ({}) chưa đủ dữ liệu, không được đưa ra",
                    i.kind,
                    kind.label()
                ));
            };
            let text = end_sentence(check_text(&i.text, "brief.insight", INSIGHT, basis)?);
            check_quality(&text, "brief.insight", 2, true)?;
            let keys = check_keys(i.evidence_keys, "brief.insight", basis)?;
            if let Some(k) = keys.iter().find(|k| !allowed.keys.contains(k)) {
                return Err(format!(
                    "nhận định loại “{}” không được dựa vào sự kiện “{k}”",
                    i.kind
                ));
            }
            let forgot = |t: &str| t.to_lowercase().contains("chưa nhớ");
            let known = keys.iter().any(|k| {
                k == "repeat_wrong" || basis.facts.iter().any(|f| f.key == *k && forgot(&f.value))
            });
            if kind == InsightType::RecentMistakes && forgot(&text) && !known {
                return Err(
                    "nói “chưa nhớ” trong khi số liệu chỉ ghi sai một lần: nói đúng là sai một lần"
                        .into(),
                );
            }
            Some(LayerOut {
                kind: i.kind,
                text,
                evidence_keys: keys,
            })
        }
    };
    let s = raw.strategy;
    let kind: StrategyType = parse_type(&s.kind).ok_or_else(|| {
        let allowed: Vec<&str> = el.strategies.iter().map(|s| s.code()).collect();
        format!(
            "loại chiến lược lạ: {} (chỉ chọn một trong: {})",
            s.kind,
            allowed.join(", ")
        )
    })?;
    if !el.allows_strategy(kind) {
        return Err(format!(
            "chiến lược “{}” ({}) không hợp với kế hoạch hôm nay",
            s.kind,
            kind.label()
        ));
    }
    let text = end_sentence(check_text(&s.text, "brief.strategy", STRATEGY, basis)?);
    check_quality(&text, "brief.strategy", 2, true)?;
    if let Some(i) = &insight {
        if i.text.eq_ignore_ascii_case(&text) {
            return Err("nhận định và chiến lược trùng nhau".into());
        }
    }
    Ok(BriefOut {
        title,
        insight,
        strategy: LayerOut {
            kind: s.kind,
            text,
            evidence_keys: check_keys(s.evidence_keys, "brief.strategy", basis)?,
        },
    })
}

/// Kiểm kết quả `coach_session` v2.
pub fn validate_session(input: &SessionInput, value: Value) -> Result<SessionResult, String> {
    let raw: SessionResult = parse(value, "coach_session v2")?;
    let basis = &input.basis;
    Ok(SessionResult {
        brief: check_brief(raw.brief, basis, &input.eligibility, input.last_day_ago)?,
        insights: check_insights(
            raw.insights,
            MAX_INSIGHTS_PER_JOB,
            basis,
            Some(&input.eligibility),
        )?,
        memory: check_memory(raw.memory, &input.candidates, basis)?,
    })
}

/// Kiểm kết quả `coach_daily` v2: một thẻ «Hôm nay».
pub fn validate_daily(input: &DailyInput, value: Value) -> Result<DailyResult, String> {
    let raw: DailyResult = parse(value, "coach_daily v2")?;
    Ok(DailyResult {
        brief: check_brief(
            raw.brief,
            &input.basis,
            &input.eligibility,
            input.last_day_ago,
        )?,
    })
}

/// Kiểm kết quả `coach_goal` v1 (tối đa một nhận định).
pub fn validate_goal(input: &GoalInput, value: Value) -> Result<GoalResult, String> {
    let raw: GoalResult = parse(value, "coach_goal v1")?;
    Ok(GoalResult {
        insights: check_insights(raw.insights, 1, &input.basis, None)?,
        memory: check_memory(raw.memory, &input.candidates, &input.basis)?,
    })
}

fn check_list(list: Vec<String>, what: &str, basis: &Basis) -> Result<Vec<String>, String> {
    if list.len() > MAX_LIST {
        return Err(format!("{what} có quá {MAX_LIST} ý"));
    }
    list.iter()
        .map(|t| check_text(t, what, WIN, basis))
        .collect()
}

fn check_proposal(p: ProposalOut, input: &WeeklyInput) -> Result<ProposalOut, String> {
    let basis = &input.basis;
    if !input.can_propose {
        return Err(
            "không được đề xuất lúc này (đang có đề xuất chờ duyệt hoặc đang áp dụng)".into(),
        );
    }
    strategy::check_duration(p.duration_days)?;
    let title = check_text(&p.title, "đề xuất: title", TITLE, basis)?;
    let rationale = check_text(&p.rationale, "đề xuất: rationale", RATIONALE, basis)?;
    let evidence_keys = check_keys(p.evidence_keys, "đề xuất", basis)?;
    match p.kind.as_str() {
        "mix" => {
            let Some(current) = input.mix else {
                return Err(
                    "không được đề xuất đổi tỉ lệ (có kỹ năng đang tạm bỏ hoặc thiếu số liệu)"
                        .into(),
                );
            };
            let Some(m) = &p.mix else {
                return Err("đề xuất tỉ lệ thiếu trường mix".into());
            };
            if p.method_text.is_some() {
                return Err("đề xuất tỉ lệ không có method_text".into());
            }
            let proposed = Mix {
                words: m.words,
                kanji: m.kanji,
                grammar: m.grammar,
            };
            proposed.check_proposed(current)?;
            // Loại đổi phần phải đủ dữ liệu.
            for (topic, now, was) in [
                ("word", proposed.words, current.words),
                ("kanji", proposed.kanji, current.kanji),
                ("grammar", proposed.grammar, current.grammar),
            ] {
                if now != was && !basis.allowed_topics.iter().any(|t| t == topic) {
                    return Err(format!(
                        "đề xuất đổi phần “{topic}” nhưng chưa đủ dữ liệu về loại đó"
                    ));
                }
            }
        }
        "method" => {
            if p.mix.is_some() {
                return Err("đề xuất phương pháp không có mix".into());
            }
            let Some(text) = &p.method_text else {
                return Err("đề xuất phương pháp thiếu method_text".into());
            };
            check_text(text, "đề xuất: method_text", METHOD, basis)?;
        }
        other => return Err(format!("loại đề xuất lạ: {other}")),
    }
    Ok(ProposalOut {
        title,
        rationale,
        evidence_keys,
        method_text: p.method_text.map(|t| t.trim().to_string()),
        ..p
    })
}

/// Kiểm kết quả `coach_weekly` v1.
pub fn validate_weekly(input: &WeeklyInput, value: Value) -> Result<WeeklyResult, String> {
    let raw: WeeklyResult = parse(value, "coach_weekly v1")?;
    let basis = &input.basis;
    let review_text = match (&input.review, raw.review_text) {
        (Some(_), Some(t)) => Some(check_text(&t, "review_text", REVIEW, basis)?),
        (Some(_), None) => {
            return Err("thiếu review_text: có đề xuất trước cần giải thích kết quả".into())
        }
        (None, Some(_)) => return Err("review_text phải là null khi không có đề xuất trước".into()),
        (None, None) => None,
    };
    let proposal = match raw.proposal {
        Some(p) => Some(check_proposal(p, input)?),
        None => None,
    };
    Ok(WeeklyResult {
        headline: check_text(&raw.headline, "headline", HEADLINE, basis)?,
        wins: check_list(raw.wins, "wins", basis)?,
        focus: check_list(raw.focus, "focus", basis)?,
        strategy: check_text(&raw.strategy, "strategy", STRATEGY, basis)?,
        review_text,
        evidence_keys: check_keys(raw.evidence_keys, "tổng kết", basis)?,
        proposal,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn denying_a_promise_is_not_promising() {
        for ok in [
            "học hết phạm vi không có nghĩa là sẽ đỗ kỳ thi.",
            "em không chắc chắn đỗ được với nhịp này.",
            "kịp phạm vi, nhưng chưa thể nói là sẽ đỗ.",
        ] {
            assert_eq!(exam_promise(ok), None, "{ok}");
        }
        for bad in [
            "giữ nhịp này thì sếp sẽ đỗ.",
            "không cần lo, sếp sẽ đỗ.",
            "học không thể hết phạm vi. sếp vẫn chắc chắn đỗ.",
        ] {
            assert!(exam_promise(bad).is_some(), "{bad}");
        }
    }

    #[test]
    fn regularity_gate_blocks_judgements_not_advice() {
        let none: Vec<String> = Vec::new();
        for bad in [
            "Nhịp học trong tuần còn thưa.",
            "Sếp học chưa đều, nên giữ nhịp hơn.",
            "Lịch học thưa thớt quá.",
        ] {
            assert!(mentions_missing_topic(bad, &none).is_some(), "{bad}");
        }
        for ok in [
            "Thưa sếp, hôm nay mình ôn 5 phút nhé.",
            "Mẫu này cần ôn lại đều đặn để nhớ lâu.",
        ] {
            assert_eq!(mentions_missing_topic(ok, &none), None, "{ok}");
        }
        let known = vec![crate::coach::evidence::TOPIC_REGULARITY.to_string()];
        assert_eq!(
            mentions_missing_topic("Nhịp học trong tuần còn thưa.", &known),
            None
        );
    }

    fn basis() -> Basis {
        Basis {
            facts: vec![
                FactIn {
                    key: "acc_grammar".into(),
                    label: "Ngữ pháp 7 ngày".into(),
                    value: "52% đúng (25 lượt)".into(),
                    n: 25,
                },
                FactIn {
                    key: "study_days".into(),
                    label: "Số ngày học".into(),
                    value: "5/7 ngày".into(),
                    n: 40,
                },
            ],
            allowed_topics: vec!["grammar".into()],
            missing_topics: vec!["Từ vựng".into(), "Chữ Hán".into()],
        }
    }

    fn session() -> SessionInput {
        SessionInput {
            trigger: "quick".into(),
            total_logs: 40,
            goal: Some("Thi JLPT N5".into()),
            minutes_per_day: Some(20),
            due_now: 12,
            break_days: None,
            last_day_ago: Some(1),
            basis: basis(),
            candidates: vec![Candidate {
                id: "weakness:acc_grammar".into(),
                kind: "weakness".into(),
                text: "Ngữ pháp còn yếu".into(),
                evidence: "52% đúng (25 lượt)".into(),
            }],
            recent_insights: vec![],
            context: Context::default(),
            eligibility: el(),
        }
    }

    fn el() -> Eligibility {
        use crate::coach::eligibility::EligibleInsight;
        use crate::coach::state::{Condition, LearnerState, Lifecycle};
        Eligibility {
            learner: LearnerState {
                lifecycle: Lifecycle::Forming,
                condition: Condition::OnTrack,
                age_days: Some(10),
                observed_study_days: 5,
                study_window: 7,
            },
            insights: vec![
                EligibleInsight {
                    kind: InsightType::SkillWeakness,
                    keys: vec!["acc_grammar".into()],
                },
                EligibleInsight {
                    kind: InsightType::HabitConsistency,
                    keys: vec!["study_days".into()],
                },
            ],
            ineligible: vec![InsightType::WeeklyTrend, InsightType::SkillStrength],
            strategies: vec![StrategyType::ConsolidateFirst, StrategyType::ReviewThenNew],
            weak_item_ids: vec![],
        }
    }

    fn good() -> Value {
        json!({
            "brief": {
                "title": "Hôm nay ôn ngữ pháp trước",
                "insight": {
                    "type": "skill_weakness",
                    "text": "Ngữ pháp đang là phần sếp hay sai nhất tuần này.",
                    "evidence_keys": ["acc_grammar"]
                },
                "strategy": {
                    "type": "consolidate_first",
                    "text": "Em muốn ôn lại các mẫu ngữ pháp sai trước khi học mẫu mới",
                    "evidence_keys": ["acc_grammar"]
                }
            },
            "insights": [{
                "kind": "weakness",
                "text": "Ngữ pháp đang là chỗ sếp hay sai nhất tuần này.",
                "evidence_keys": ["acc_grammar"]
            }],
            "memory": {
                "entries": [{"id": "weakness:acc_grammar", "text": "Ngữ pháp còn sai nhiều (52%)."}],
                "current_strategy": null
            }
        })
    }

    #[test]
    fn accepts_a_well_formed_session() {
        let r = validate_session(&session(), good()).unwrap();
        assert_eq!(r.insights.len(), 1);
        assert_eq!(r.brief.strategy.evidence_keys, ["acc_grammar"]);
        // Thiếu dấu kết câu thì app tự thêm.
        assert!(r.brief.strategy.text.ends_with('.'));
        assert_eq!(r.memory.entries[0].id, "weakness:acc_grammar");
    }

    #[test]
    fn rejects_extra_missing_or_unknown_fields_and_keys() {
        let mut v = good();
        v["extra"] = json!(1);
        assert!(validate_session(&session(), v).is_err());
        let mut v = good();
        v.as_object_mut().unwrap().remove("memory");
        assert!(validate_session(&session(), v).is_err());
        let mut v = good();
        v["brief"]["strategy"]["evidence_keys"] = json!(["acc_kanji"]);
        assert!(validate_session(&session(), v)
            .unwrap_err()
            .contains("acc_kanji"));
        let mut v = good();
        v["brief"]["strategy"]["evidence_keys"] = json!([]);
        assert!(validate_session(&session(), v)
            .unwrap_err()
            .contains("ít nhất một"));
        let mut v = good();
        v["memory"]["entries"][0]["id"] = json!("weakness:acc_word");
        assert!(validate_session(&session(), v).is_err());
        let mut v = good();
        v["insights"][0]["kind"] = json!("praise");
        assert!(validate_session(&session(), v).unwrap_err().contains("lạ"));
    }

    #[test]
    fn rejects_topics_without_enough_data() {
        let mut v = good();
        v["insights"][0]["text"] = json!("Từ vựng sếp nhớ rất chắc, tiếp tục phát huy nhé.");
        let e = validate_session(&session(), v).unwrap_err();
        assert!(
            e.contains("từ vựng") && e.contains("chưa đủ dữ liệu"),
            "{e}"
        );
        let mut v = good();
        v["brief"]["strategy"]["text"] =
            json!("Sếp gõ kana chưa tốt, em đề xuất tập thêm cho chắc.");
        assert!(validate_session(&session(), v).is_err());
        // Chủ đề đủ dữ liệu thì được nhắc.
        let mut s = session();
        s.basis.allowed_topics.push("word".into());
        let mut v = good();
        v["insights"][0]["text"] = json!("Từ vựng sếp nhớ chắc, ngữ pháp thì cần ôn thêm.");
        assert!(validate_session(&s, v).is_ok());
    }

    #[test]
    fn enforces_em_and_sep_address_and_length() {
        assert!(uses_wrong_address("Bạn học tốt lắm"));
        assert!(uses_wrong_address("em thấy bạn đã cố gắng"));
        assert!(!uses_wrong_address("Sếp có thể rủ bạn bè cùng học"));
        assert!(!uses_wrong_address("Sếp học rất đều"));
        let mut v = good();
        v["brief"]["strategy"]["text"] = json!("Bạn nên ôn ngữ pháp trước, vì ngữ pháp còn yếu.");
        assert!(validate_session(&session(), v).unwrap_err().contains("bạn"));
        let mut v = good();
        v["brief"]["title"] = json!("Ôi");
        assert!(validate_session(&session(), v).is_err());
        let mut v = good();
        v["insights"] = json!([
            {"kind": "habit", "text": "Sếp học đều đặn mỗi ngày trong tuần.", "evidence_keys": ["study_days"]},
            {"kind": "habit", "text": "Sếp thường học vào buổi tối khá đều.", "evidence_keys": ["study_days"]},
            {"kind": "habit", "text": "Sếp giữ nhịp học rất ổn định tuần này.", "evidence_keys": ["study_days"]},
            {"kind": "habit", "text": "Sếp ít bỏ buổi học trong tuần vừa qua.", "evidence_keys": ["study_days"]}
        ]);
        assert!(validate_session(&session(), v)
            .unwrap_err()
            .contains("nhiều nhất 3"));
    }

    #[test]
    fn brief_layers_follow_the_eligibility_gate() {
        let bad = |edit: &dyn Fn(&mut Value)| {
            let mut v = good();
            edit(&mut v);
            validate_session(&session(), v)
        };
        // Loại nhận định chưa đủ dữ liệu: bị loại dù câu chữ không có từ khoá nào.
        let e = bad(&|v| {
            v["brief"]["insight"]["type"] = json!("weekly_trend");
            v["brief"]["insight"]["text"] =
                json!("Tần suất học của sếp chưa ổn định qua các tuần.");
        })
        .unwrap_err();
        assert!(e.contains("chưa đủ dữ liệu"), "{e}");
        // Đúng loại nhưng dựa vào sự kiện không thuộc loại đó.
        let e =
            bad(&|v| v["brief"]["insight"]["evidence_keys"] = json!(["study_days"])).unwrap_err();
        assert!(e.contains("không được dựa vào"), "{e}");
        // Chiến lược không hợp kế hoạch.
        let e = bad(&|v| v["brief"]["strategy"]["type"] = json!("learn_new")).unwrap_err();
        assert!(e.contains("không hợp"), "{e}");
        assert!(bad(&|v| v["brief"]["strategy"]["type"] = json!("tang_toc")).is_err());
        // Con số sống thuộc về code.
        let e = bad(&|v| {
            v["brief"]["strategy"]["text"] = json!("Còn 14 thẻ đến hạn nên em xếp phần ôn trước.")
        })
        .unwrap_err();
        assert!(e.contains("chữ số"), "{e}");
        // Khen chung chung, câu lặp.
        assert!(bad(&|v| {
            v["brief"]["insight"]["text"] = json!("Ngữ pháp tuần này sếp làm tuyệt vời.")
        })
        .is_err());
        // Không có nhận định cũng được.
        assert!(bad(&|v| v["brief"]["insight"] = Value::Null).is_ok());
        // Nhận định trong danh sách: loại «habit» cần cổng «độ đều đặn».
        let mut s = session();
        s.eligibility
            .insights
            .retain(|i| i.kind != InsightType::HabitConsistency);
        let mut v = good();
        v["insights"] = json!([{"kind": "habit", "text": "Sếp giữ thói quen học buổi tối khá ổn.", "evidence_keys": ["study_days"]}]);
        let e = validate_session(&s, v).unwrap_err();
        assert!(e.contains("habit") && e.contains("chưa đủ dữ liệu"), "{e}");
    }

    fn weekly_input() -> WeeklyInput {
        WeeklyInput {
            week_start: "2026-11-30".into(),
            goal: None,
            basis: Basis {
                allowed_topics: vec!["grammar".into(), "word".into(), "kanji".into()],
                ..basis()
            },
            metrics: vec![],
            review: None,
            can_propose: true,
            mix: Some(Mix::DEFAULT),
        }
    }

    fn weekly_good() -> Value {
        json!({
            "headline": "Tuần này sếp học đều hơn",
            "wins": ["Sếp học 5 trên 7 ngày."],
            "focus": ["Ngữ pháp cần thêm thời gian."],
            "strategy": "Tuần tới em đề xuất tăng ngữ pháp.",
            "review_text": null,
            "evidence_keys": ["acc_grammar", "study_days"],
            "proposal": {
                "kind": "mix",
                "title": "Tăng ngữ pháp trong 7 ngày tới",
                "rationale": "Ngữ pháp đúng 52%, thấp hơn các phần khác nên em đề xuất tăng phần ngữ pháp.",
                "evidence_keys": ["acc_grammar"],
                "mix": {"words": 40, "kanji": 20, "grammar": 40},
                "method_text": null,
                "duration_days": 7
            }
        })
    }

    #[test]
    fn weekly_proposal_bounds_are_enforced() {
        let input = weekly_input();
        assert!(validate_weekly(&input, weekly_good()).is_ok());
        let bad = |edit: &dyn Fn(&mut Value)| {
            let mut v = weekly_good();
            edit(&mut v);
            validate_weekly(&input, v)
        };
        assert!(
            bad(&|v| v["proposal"]["mix"] = json!({"words": 40, "kanji": 20, "grammar": 30}))
                .unwrap_err()
                .contains("tổng 100")
        );
        assert!(
            bad(&|v| v["proposal"]["mix"] = json!({"words": 25, "kanji": 5, "grammar": 70}))
                .is_err()
        );
        assert!(
            bad(&|v| v["proposal"]["mix"] = json!({"words": 30, "kanji": 20, "grammar": 50}))
                .unwrap_err()
                .contains("quá 20")
        );
        assert!(bad(
            &|v| v["proposal"]["mix"] = json!({"words": 40.5, "kanji": 19.5, "grammar": 40})
        )
        .is_err());
        assert!(bad(&|v| v["proposal"]["duration_days"] = json!(5)).is_err());
        assert!(bad(&|v| v["proposal"]["duration_days"] = json!(15)).is_err());
        assert!(bad(&|v| v["proposal"]["duration_days"] = json!(14)).is_ok());
        assert!(bad(&|v| v["proposal"]["method_text"] = json!("Tăng bài gõ kana")).is_err());
        assert!(bad(&|v| v["proposal"]["evidence_keys"] = json!(["lạ"])).is_err());
        // Không có đề xuất cũng hợp lệ.
        assert!(bad(&|v| v["proposal"] = Value::Null)
            .unwrap()
            .proposal
            .is_none());
    }

    #[test]
    fn weekly_proposal_rules_depend_on_input() {
        let mut input = weekly_input();
        input.can_propose = false;
        assert!(validate_weekly(&input, weekly_good())
            .unwrap_err()
            .contains("không được đề xuất"));
        let mut input = weekly_input();
        input.mix = None;
        assert!(validate_weekly(&input, weekly_good())
            .unwrap_err()
            .contains("tỉ lệ"));
        // Đổi phần của loại chưa đủ dữ liệu.
        let mut input = weekly_input();
        input.basis.allowed_topics = vec!["grammar".into()];
        assert!(validate_weekly(&input, weekly_good()).is_err());
        // Phương pháp: chỉ chữ.
        let input = weekly_input();
        let mut v = weekly_good();
        v["proposal"] = json!({
            "kind": "method",
            "title": "Tăng bài gõ kana, giảm chọn nghĩa",
            "rationale": "Cách đọc đang đúng ít hơn nghĩa nên em đề xuất đổi cách luyện.",
            "evidence_keys": ["acc_grammar"],
            "mix": null,
            "method_text": "Mỗi buổi gõ kana thêm 5 câu ngữ pháp trước khi chọn nghĩa.",
            "duration_days": 7
        });
        let err = validate_weekly(&input, v).unwrap_err();
        assert!(err.contains("chưa đủ dữ liệu"), "{err}");
    }

    #[test]
    fn weekly_review_text_follows_the_input() {
        let mut input = weekly_input();
        input.review = Some(ReviewIn {
            proposal_id: 1,
            title: "Tăng ngữ pháp".into(),
            verdict: "worked".into(),
            numbers: "40% → 60%".into(),
            evaluation: Value::Null,
        });
        // Thiếu giải thích.
        assert!(validate_weekly(&input, weekly_good())
            .unwrap_err()
            .contains("review_text"));
        let mut v = weekly_good();
        v["review_text"] = json!("Ngữ pháp tăng từ 40% lên 60%, cách này có hiệu quả.");
        assert!(validate_weekly(&input, v).unwrap().review_text.is_some());
        // Không có đề xuất cũ mà AI vẫn viết.
        let input = weekly_input();
        let mut v = weekly_good();
        v["review_text"] = json!("Ngữ pháp tăng từ 40% lên 60%, cách này có hiệu quả.");
        assert!(validate_weekly(&input, v).is_err());
    }

    #[test]
    fn goal_result_allows_one_insight() {
        let input = GoalInput {
            goal_id: 2,
            goal: "Thi JLPT N4".into(),
            previous_goal: Some("Thi JLPT N5".into()),
            minutes_per_day: 30,
            basis: basis(),
            candidates: session().candidates,
            recent_insights: vec![],
            active_strategy: None,
        };
        let v = json!({
            "insights": [],
            "memory": {"entries": [], "current_strategy": "Giữ nhịp ngắn mỗi ngày, ưu tiên ngữ pháp."}
        });
        assert!(validate_goal(&input, v).is_ok());
        let two = json!({
            "insights": [
                {"kind": "progress", "text": "Mục tiêu mới cao hơn nên em sẽ theo dõi ngữ pháp.", "evidence_keys": ["acc_grammar"]},
                {"kind": "method", "text": "Em đề xuất giữ nhịp ngắn mỗi ngày cho ngữ pháp.", "evidence_keys": ["acc_grammar"]}
            ],
            "memory": {"entries": [], "current_strategy": null}
        });
        assert!(validate_goal(&input, two).is_err());
    }
}

// ---------------------------------------------------------------------------------------------
// `coach_pace` v1: so sánh ba phương án nhịp học bằng con số có nguồn (Grounded Numbers)

pub const PACE_VERSION: i64 = 2;

/// Một con số do bộ mô phỏng tính. AI chỉ được nhắc tới nó bằng mã `{key}` trong câu chữ; code điền
/// `value` lúc hiển thị.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaceFact {
    pub key: String,
    pub label: String,
    pub value: String,
}

/// Một phương án do code tính.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaceOptionIn {
    pub key: String,
    pub label: String,
    pub minutes: i64,
    pub current: bool,
    /// Vượt ngân sách thời gian nhiều ngày trong mô phỏng: không được khuyên chọn.
    pub feasible: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaceInput {
    pub goal_id: i64,
    pub goal: String,
    /// Tín hiệu do code tính: `increase`, `keep`, `ease_backlog` (thẻ tồn), `ease_recall` (nhớ kém).
    pub signal: String,
    pub signal_reason: String,
    pub facts: Vec<PaceFact>,
    pub options: Vec<PaceOptionIn>,
    /// Ngày tính số liệu (YYYY-MM-DD).
    pub as_of: String,
    /// Nhịp hiện tại dự kiến học xong phạm vi trước ngày thi (`None`: mục tiêu không có ngày thi). Kết
    /// luận này đổi thì lời khuyên cũ hết hiệu lực dù các số chỉ lệch ít.
    #[serde(default)]
    pub exam_fit: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaceTradeoff {
    pub key: String,
    pub tradeoff: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaceResult {
    pub summary: String,
    pub options: Vec<PaceTradeoff>,
    /// Mã phương án khuyên chọn, hoặc `none`.
    pub recommend: String,
    pub reason: String,
}

/// Lời hứa về kỳ thi mà số mục đã học không chứng minh được.
const EXAM_PROMISES: &[&str] = &[
    "chắc chắn đỗ",
    "chắc chắn đạt",
    "đảm bảo đỗ",
    "đảm bảo đạt",
    "sẽ đỗ",
    "đỗ chắc",
];

/// Cách nói phủ định lời hứa: “học hết phạm vi không có nghĩa là sẽ đỗ” là lời nhắc đúng, không phải hứa.
const PROMISE_DENIALS: &[&str] = &[
    "không có nghĩa",
    "không đồng nghĩa",
    "không phải",
    "không thể",
    "không hứa",
    "không dám",
    "không khẳng định",
    "không đảm bảo",
    "chưa thể",
    "chưa chắc",
    "chưa dám",
    "chưa khẳng định",
];

/// Lời hứa về kỳ thi trong `low` (chữ thường), bỏ qua lời phủ định trong cùng vế câu.
pub(crate) fn exam_promise(low: &str) -> Option<&'static str> {
    EXAM_PROMISES.iter().copied().find(|p| {
        low.match_indices(p).any(|(i, _)| {
            let before = &low[..i];
            let start = before
                .rfind(['.', ',', ';', ':', '!', '?', '\n'])
                .map_or(0, |k| k + 1);
            let clause = before[start..].trim();
            let denied = clause.ends_with("không")
                || clause.ends_with("chưa")
                || PROMISE_DENIALS.iter().any(|d| clause.contains(d));
            !denied
        })
    })
}

/// Thay mỗi `{key}` bằng `value` của sự kiện; mã lạ thì báo lỗi. Ngoặc nhọn lẻ cũng là lỗi.
pub fn fill_facts(text: &str, facts: &[PaceFact]) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            return Err("ngoặc nhọn “{” không đóng".to_string());
        };
        let key = after[..close].trim();
        let Some(f) = facts.iter().find(|f| f.key == key) else {
            return Err(format!("mã số liệu “{key}” không có trong đầu vào"));
        };
        out.push_str(&f.value);
        rest = &after[close + 1..];
    }
    if rest.contains('}') {
        return Err("ngoặc nhọn “}” lẻ".to_string());
    }
    out.push_str(rest);
    Ok(out)
}

/// Số AI viết thẳng mà trùng đúng giá trị của một số liệu (“20 phút”, “1.084 từ”) được đổi về mã
/// `{key}` của số liệu đó: con số vẫn là số của app, không phải số AI tự nghĩ ra. Chỉ đổi khi chắc
/// chắn đúng dữ kiện và đơn vị (nhanxet 12/12/2026 mục 6): giá trị có cả chữ số lẫn đơn vị (“20” trơn có
/// thể là phút, thẻ hay ngày nên không bao giờ tự đổi), câu AI viết khớp nguyên cả số và đơn vị, giá trị
/// chỉ thuộc một mã (hai mã cùng giá trị thì không biết AI muốn nói mã nào), và đứng tách riêng (không đổi
/// “20 phút” nằm trong “120 phút”). Số không đổi được thì phần kiểm báo đích danh để AI tự sửa.
///
/// `option`: phương án mà lời đang nói tới (“opt0”): chính phương án ở lời đánh đổi, nhịp hiện tại ở lời
/// chung. Khi đó hai mã cùng giá trị không còn mơ hồ: lấy mã của phương án đó (“20 phút” trong lời chung
/// là nhịp của sếp, không phải tải tháng thứ mười hai của phương án khác tình cờ cũng 20 phút).
pub fn ground_numbers(text: &str, facts: &[PaceFact], option: Option<&str>) -> String {
    let own = |f: &PaceFact| option.is_some_and(|o| f.key.starts_with(&format!("{o}_")));
    let mut list: Vec<&PaceFact> = facts
        .iter()
        .filter(|f| has_digit(&f.value) && has_unit(&f.value))
        .filter(|f| {
            let same = || facts.iter().filter(|g| g.value == f.value);
            same().count() == 1
                || (own(f) && same().find(|g| own(g)).is_some_and(|g| g.key == f.key))
        })
        .collect();
    list.sort_by_key(|f| std::cmp::Reverse(f.value.chars().count()));
    let mut out = text.to_string();
    for f in list {
        let mut next = String::new();
        let mut rest = out.as_str();
        while let Some(at) = rest.find(&f.value) {
            let before = rest[..at].chars().next_back();
            let after = rest[at + f.value.len()..].chars().next();
            let inside_code = rest[..at].rfind('{') > rest[..at].rfind('}');
            let glued = before.is_some_and(|c| c.is_alphanumeric() || c == '.' || c == ',')
                || after.is_some_and(|c| c.is_alphanumeric());
            next.push_str(&rest[..at]);
            if glued || inside_code {
                next.push_str(&f.value);
            } else {
                next.push_str(&format!("{{{}}}", f.key));
            }
            rest = &rest[at + f.value.len()..];
        }
        next.push_str(rest);
        out = next;
    }
    // “{key} phút” khi giá trị đã có đơn vị (“15 phút”) thành “15 phút phút”: bỏ chữ đơn vị lặp.
    for f in facts {
        let Some(unit) = f.value.rsplit(' ').next().filter(|u| !has_digit(u)) else {
            continue;
        };
        let code = format!("{{{}}}", f.key);
        let doubled = format!("{code} {unit}");
        let mut next = String::new();
        let mut rest = out.as_str();
        while let Some(at) = rest.find(&doubled) {
            let end = at + doubled.len();
            let glued = rest[end..]
                .chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric());
            next.push_str(&rest[..at]);
            next.push_str(if glued { &doubled } else { &code });
            rest = &rest[end..];
        }
        next.push_str(rest);
        out = next;
    }
    out
}

/// Mã phương án viết trần trong lời (“opt1 nặng hơn”) thành số phút của phương án đó (“{opt1_minutes}”):
/// sếp không biết “opt1” là gì, và chữ số trong mã từng bị đếm là số lạ. Mã nằm trong ngoặc nhọn giữ nguyên.
pub fn name_options(text: &str, facts: &[PaceFact]) -> String {
    let mut out = text.to_string();
    for f in facts {
        let Some(code) = f.key.strip_suffix("_minutes") else {
            continue;
        };
        let mut next = String::new();
        let mut rest = out.as_str();
        while let Some(at) = rest.find(code) {
            let end = at + code.len();
            let glued = rest[end..]
                .chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric() || c == '_');
            let inside = rest[..at].rfind('{') > rest[..at].rfind('}');
            next.push_str(&rest[..at]);
            if glued || inside {
                next.push_str(code);
            } else {
                next.push_str(&format!("{{{}}}", f.key));
            }
            rest = &rest[end..];
        }
        next.push_str(rest);
        out = next;
    }
    out
}

/// Giá trị có đơn vị đi kèm (chữ cái hay dấu %), không chỉ là số trơn.
fn has_unit(v: &str) -> bool {
    v.chars().any(|c| c.is_alphabetic() || c == '%')
}

/// Các cụm chữ số còn lại sau khi đã thay mã (bỏ qua cấp JLPT “N2”).
fn bare_numbers(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut prev: Option<char> = None;
    for c in text.chars() {
        let digit = c.is_ascii_digit() || ('０'..='９').contains(&c);
        let starts = digit && !matches!(prev, Some('N' | 'n'));
        let goes_on = !cur.is_empty() && (digit || matches!(c, '.' | ','));
        if starts || goes_on {
            cur.push(c);
        } else if !cur.is_empty() {
            out.push(cur.trim_end_matches(['.', ',']).to_string());
            cur.clear();
        }
        prev = Some(c);
    }
    if !cur.is_empty() {
        out.push(cur.trim_end_matches(['.', ',']).to_string());
    }
    out.dedup();
    out
}

/// Lời ghép mã sai chỗ, điền số vào thì thành câu vô nghĩa: mã đã mang sẵn đơn vị mà còn viết thêm đơn
/// vị (“{opt1_year} từ” → “1.655 từ, 285 mẫu ngữ pháp, 971 chữ Hán từ”), hoặc một mã gộp nhiều số dùng
/// hai lần trong cùng một đoạn.
fn check_codes_read_well(text: &str, facts: &[PaceFact]) -> Result<(), String> {
    const UNITS: &[&str] = &["từ", "mẫu", "chữ", "kanji", "mục", "phút", "ngày", "thẻ"];
    for f in facts {
        let code = format!("{{{}}}", f.key);
        let many = bare_numbers(&f.value).len() > 1;
        if many && text.matches(&code).count() > 1 {
            return Err(format!(
                "mã {code} là cả cụm “{}”, chỉ dùng một lần mỗi đoạn; muốn nói riêng một loại thì dùng \
                 mã riêng của loại đó",
                f.value
            ));
        }
        for (at, _) in text.match_indices(&code) {
            let after = text[at + code.len()..].strip_prefix(' ').unwrap_or("");
            let word: String = after
                .chars()
                .take_while(|c| c.is_alphanumeric())
                .collect::<String>()
                .to_lowercase();
            let carried = f.value.split(' ').any(|w| w.trim_matches(',') == word);
            if UNITS.contains(&word.as_str()) && (many || carried) {
                return Err(format!(
                    "{code} đã là “{}” (có sẵn đơn vị), không viết thêm “{word}” ngay sau mã",
                    f.value
                ));
            }
        }
    }
    Ok(())
}

/// Kiểm một đoạn lời của `coach_pace`: độ dài, mã số liệu hợp lệ, không có chữ số ngoài mã, câu chữ.
fn check_pace_text(
    text: &str,
    what: &str,
    (lo, hi): (usize, usize),
    max_sentences: usize,
    facts: &[PaceFact],
    option: Option<&str>,
) -> Result<String, String> {
    let t = ground_numbers(&name_options(text.trim(), facts), facts, option);
    if !(lo..=hi).contains(&chars(&t)) {
        return Err(format!("{what} cần {lo}–{hi} ký tự, có {}", chars(&t)));
    }
    check_codes_read_well(&t, facts).map_err(|e| format!("{what}: {e}"))?;
    if t.contains('?') {
        return Err(format!("{what}: là lời nhận định, không đặt câu hỏi"));
    }
    // Lời không kèm số: thay mã bằng một chữ trung tính rồi mới kiểm chữ số và câu chữ.
    let neutral = facts
        .iter()
        .map(|f| PaceFact {
            value: "X".to_string(),
            ..f.clone()
        })
        .collect::<Vec<_>>();
    let bare = fill_facts(&t, &neutral).map_err(|e| format!("{what}: {e}"))?;
    let loose = bare_numbers(&bare);
    if !loose.is_empty() {
        let example = facts.first().map_or("recall", |f| f.key.as_str());
        // Số có thật trong số liệu: nêu luôn mã để AI thay đúng chỗ.
        let known: Vec<String> = loose
            .iter()
            .filter_map(|n| {
                let keys: Vec<String> = facts
                    .iter()
                    .filter(|f| bare_numbers(&f.value).contains(n))
                    .take(4)
                    .map(|f| format!("{{{}}}", f.key))
                    .collect();
                (!keys.is_empty()).then(|| format!("“{n}” có ở {}", keys.join(", ")))
            })
            .collect();
        let hint = if known.is_empty() {
            String::new()
        } else {
            format!(" ({})", known.join("; "))
        };
        return Err(format!(
            "{what}: có số {} không phải số liệu của app; viết mã trong ngoặc nhọn (ví dụ {{{example}}}) \
             thay cho số, hoặc bỏ số khỏi câu{hint}",
            loose
                .iter()
                .map(|n| format!("“{n}”"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let low = bare.to_lowercase();
    if let Some(p) = exam_promise(&low) {
        return Err(format!(
            "{what} hứa “{p}”: học hết phạm vi không đồng nghĩa với đỗ kỳ thi"
        ));
    }
    check_quality(&bare, what, max_sentences, true)?;
    Ok(end_sentence(t))
}

/// Kiểm kết quả `coach_pace` v2.
pub fn validate_pace(input: &PaceInput, value: Value) -> Result<PaceResult, String> {
    let raw: PaceResult = parse(value, "coach_pace v2")?;
    let facts = &input.facts;
    let now = input
        .options
        .iter()
        .find(|o| o.current)
        .map(|o| o.key.as_str());
    let summary = check_pace_text(&raw.summary, "summary", (40, 420), 3, facts, now)?;
    let mut seen = HashSet::new();
    let mut options = Vec::new();
    for o in raw.options {
        if !input.options.iter().any(|x| x.key == o.key) {
            return Err(format!("phương án “{}” không có trong đầu vào", o.key));
        }
        if !seen.insert(o.key.clone()) {
            return Err(format!("phương án “{}” lặp lại", o.key));
        }
        let tradeoff = check_pace_text(
            &o.tradeoff,
            &format!("tradeoff của {}", o.key),
            (20, 280),
            2,
            facts,
            Some(&o.key),
        )?;
        options.push(PaceTradeoff {
            key: o.key,
            tradeoff,
        });
    }
    if options.len() != input.options.len() {
        return Err(format!(
            "cần lời đánh đổi cho đủ {} phương án, có {}",
            input.options.len(),
            options.len()
        ));
    }
    let rec = raw.recommend.trim().to_string();
    if rec != "none" {
        let Some(opt) = input.options.iter().find(|o| o.key == rec) else {
            return Err(format!(
                "recommend “{rec}” không phải mã phương án hay none"
            ));
        };
        if !opt.feasible {
            return Err(format!(
                "không được khuyên “{rec}”: phương án vượt ngân sách thời gian trong mô phỏng"
            ));
        }
        let current = input
            .options
            .iter()
            .find(|o| o.current)
            .map_or(0, |o| o.minutes);
        // Kiểm lời khuyên theo điều kiện học: chỉ chặn khuyên TĂNG thời gian khi app chưa thấy đủ bằng
        // chứng và ngân sách. Giữ nhịp, bớt mục mới hay đổi cách học thì Coach được tự do phân tích
        // và khuyên trong lời; việc thực thi vẫn do code và sếp duyệt.
        if input.signal != "increase" && opt.minutes > current {
            return Err(format!(
                "tín hiệu của app là “{}” nên không được khuyên tăng thời gian",
                input.signal
            ));
        }
    }
    let reason = check_pace_text(&raw.reason, "reason", (20, 320), 2, facts, now)?;
    Ok(PaceResult {
        summary,
        options,
        recommend: rec,
        reason,
    })
}

// ---------------------------------------------------------------------------------------------
// `path_units` v1: Lingora Coach nhóm các mục code đã chọn thành Unit (đợt 3b)

pub const UNITS_VERSION: i64 = 1;
/// Cỡ một Unit (số mục).
pub const UNIT_MIN_ITEMS: usize = 6;
pub const UNIT_MAX_ITEMS: usize = 30;

/// Một mục code đã chọn cho cửa sổ nhóm Unit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnitItemIn {
    pub id: i64,
    /// `word`, `grammar`, `kanji`.
    pub kind: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reading: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meaning: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnitsInput {
    pub goal_id: i64,
    pub goal: String,
    /// Mục theo thứ tự học của code (cửa sổ vài ngày tới).
    pub items: Vec<UnitItemIn>,
    /// Cặp (mục cần biết trước, mục sau) trong cửa sổ.
    #[serde(default)]
    pub prereqs: Vec<(i64, i64)>,
    pub max_units: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitOut {
    pub title: String,
    /// Năng lực đạt được sau Unit, bắt đầu bằng “Sếp có thể”.
    pub can_do: String,
    /// Vì sao các mục này học cùng nhau.
    pub why: String,
    /// Mục của Unit theo thứ tự học đề xuất.
    pub item_ids: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitsResult {
    pub units: Vec<UnitOut>,
}

fn has_digit(t: &str) -> bool {
    t.chars()
        .any(|c| c.is_ascii_digit() || ('０'..='９').contains(&c))
}

pub(crate) fn check_unit_text(
    text: &str,
    what: &str,
    (lo, hi): (usize, usize),
    max_sentences: usize,
) -> Result<String, String> {
    let t = text.trim().to_string();
    if !(lo..=hi).contains(&chars(&t)) {
        return Err(format!("{what} cần {lo}–{hi} ký tự, có {}", chars(&t)));
    }
    if has_digit(&t) {
        return Err(format!("{what} không được có chữ số (số do app tính)"));
    }
    let low = t.to_lowercase();
    if let Some(p) = exam_promise(&low) {
        return Err(format!("{what} hứa “{p}”"));
    }
    check_quality(&t, what, max_sentences, true)?;
    Ok(end_sentence(t))
}

/// Kiểm kết quả `path_units` v1: mọi mục của cửa sổ có mặt đúng một lần (không sót, không trùng, không
/// mã lạ, không mục ngoài phạm vi code đã chọn), cỡ Unit trong giới hạn, mục cần biết trước đứng trước,
/// tên, năng lực đầu ra và lý do đúng khuôn.
pub fn validate_units(input: &UnitsInput, value: Value) -> Result<UnitsResult, String> {
    let raw: UnitsResult = parse(value, "path_units v1")?;
    let n = input.items.len();
    if raw.units.is_empty() || raw.units.len() > input.max_units.max(1) {
        return Err(format!(
            "cần 1–{} Unit, có {}",
            input.max_units.max(1),
            raw.units.len()
        ));
    }
    let known: HashSet<i64> = input.items.iter().map(|i| i.id).collect();
    let mut pos: std::collections::HashMap<i64, (usize, usize)> = std::collections::HashMap::new();
    let mut unknown = Vec::new();
    let mut dup = Vec::new();
    for (u, unit) in raw.units.iter().enumerate() {
        for (j, id) in unit.item_ids.iter().enumerate() {
            if !known.contains(id) {
                unknown.push(*id);
            } else if pos.insert(*id, (u, j)).is_some() {
                dup.push(*id);
            }
        }
    }
    if !unknown.is_empty() {
        return Err(format!("mã mục không có trong cửa sổ: {unknown:?}"));
    }
    if !dup.is_empty() {
        return Err(format!("mục bị xếp hai lần: {dup:?}"));
    }
    let missing: Vec<i64> = input
        .items
        .iter()
        .map(|i| i.id)
        .filter(|id| !pos.contains_key(id))
        .collect();
    if !missing.is_empty() {
        return Err(format!("thiếu mục: {missing:?}"));
    }
    for (u, unit) in raw.units.iter().enumerate() {
        let len = unit.item_ids.len();
        let lo = if n < UNIT_MIN_ITEMS {
            1
        } else {
            UNIT_MIN_ITEMS
        };
        if !(lo..=UNIT_MAX_ITEMS).contains(&len) {
            return Err(format!(
                "Unit {} có {len} mục, cần {lo}–{UNIT_MAX_ITEMS}",
                u + 1
            ));
        }
    }
    for (a, b) in &input.prereqs {
        if let (Some(pa), Some(pb)) = (pos.get(a), pos.get(b)) {
            if pa >= pb {
                return Err(format!(
                    "mục {b} cần biết mục {a} trước, nhưng {a} không đứng trước {b}"
                ));
            }
        }
    }
    let mut units = Vec::new();
    let mut titles = HashSet::new();
    for (u, unit) in raw.units.into_iter().enumerate() {
        let what = |f: &str| format!("Unit {} {f}", u + 1);
        let title = unit.title.trim().trim_end_matches('.').to_string();
        if !(3..=40).contains(&chars(&title)) {
            return Err(format!("{} cần 3–40 ký tự", what("title")));
        }
        if has_digit(&title) {
            return Err(format!("{} không được có chữ số", what("title")));
        }
        if !titles.insert(title.to_lowercase()) {
            return Err(format!("{} trùng tên Unit khác", what("title")));
        }
        let can_do = check_unit_text(&unit.can_do, &what("can_do"), (20, 160), 1)?;
        if !can_do.starts_with("Sếp có thể ") {
            return Err(format!("{} phải bắt đầu bằng “Sếp có thể”", what("can_do")));
        }
        let why = check_unit_text(&unit.why, &what("why"), (30, 260), 2)?;
        units.push(UnitOut {
            title,
            can_do,
            why,
            item_ids: unit.item_ids,
        });
    }
    Ok(UnitsResult { units })
}

#[cfg(test)]
mod pace_tests {
    use super::*;
    use serde_json::json;

    fn input(signal: &str) -> PaceInput {
        let fact = |k: &str, v: &str| PaceFact {
            key: k.into(),
            label: k.into(),
            value: v.into(),
        };
        let opt = |k: &str, m: i64, cur: bool, ok: bool| PaceOptionIn {
            key: k.into(),
            label: k.into(),
            minutes: m,
            current: cur,
            feasible: ok,
        };
        PaceInput {
            goal_id: 1,
            goal: "Thi JLPT N2".into(),
            signal: signal.into(),
            signal_reason: "".into(),
            facts: vec![
                fact("opt0_year", "1.223 từ"),
                fact("opt1_year", "1.835 từ"),
                fact("opt1_month12", "18 phút"),
            ],
            options: vec![
                opt("opt0", 20, true, true),
                opt("opt1", 30, false, true),
                opt("opt2", 45, false, false),
            ],
            as_of: "2026-12-11".into(),
            exam_fit: None,
        }
    }

    fn good(recommend: &str) -> Value {
        json!({
            "summary": "Em đã so ba phương án bằng lịch ôn mô phỏng. Tăng thời gian giúp sếp tiếp cận nhiều mục hơn nhưng lượt ôn những tháng sau cũng tăng.",
            "options": [
                {"key": "opt0", "tradeoff": "Giữ nhịp này thì sau một năm sếp tiếp cận {opt0_year}, tải ôn nhẹ."},
                {"key": "opt1", "tradeoff": "Lên {opt1_year} nhưng tháng cuối cần khoảng {opt1_month12} mỗi ngày học."},
                {"key": "opt2", "tradeoff": "Nhanh nhất nhưng vượt ngân sách thời gian nhiều ngày, dễ dồn thẻ."}
            ],
            "recommend": recommend,
            "reason": "Tỉ lệ nhớ đang tốt và thời gian ôn còn dư nên có thể thử tăng nhẹ."
        })
    }

    #[test]
    fn numbers_come_from_facts_only() {
        let r = validate_pace(&input("increase"), good("opt1")).unwrap();
        assert_eq!(r.recommend, "opt1");
        let shown = fill_facts(&r.options[1].tradeoff, &input("increase").facts).unwrap();
        assert!(
            shown.contains("1.835 từ") && shown.contains("18 phút"),
            "{shown}"
        );
        // Tự viết số: bị bỏ.
        let mut v = good("opt1");
        v["options"][0]["tradeoff"] = json!("Giữ nhịp này thì sau một năm được 1200 từ.");
        assert!(validate_pace(&input("increase"), v).is_err());
        // Mã lạ: bị bỏ.
        let mut v = good("opt1");
        v["reason"] = json!("Theo {khong_co} thì nên tăng nhẹ thời gian học mỗi ngày.");
        assert!(validate_pace(&input("increase"), v)
            .unwrap_err()
            .contains("khong_co"));
    }

    #[test]
    fn numbers_matching_a_fact_are_grounded_and_others_are_named() {
        // Số trùng đúng giá trị một số liệu: đổi về mã, lời vẫn hợp lệ và hiện đúng số của app.
        let mut v = good("opt1");
        v["options"][1]["tradeoff"] =
            json!("Lên 1.835 từ nhưng tháng cuối cần khoảng 18 phút mỗi ngày học.");
        let r = validate_pace(&input("increase"), v).unwrap();
        assert_eq!(
            r.options[1].tradeoff,
            "Lên {opt1_year} nhưng tháng cuối cần khoảng {opt1_month12} mỗi ngày học."
        );
        // Nằm trong số lớn hơn thì không đổi (“118 phút” không phải “18 phút”), và lỗi nêu đúng số.
        let mut v = good("opt1");
        v["reason"] = json!("Tháng cuối cần 118 phút nên em chưa khuyên tăng thời gian học.");
        let err = validate_pace(&input("increase"), v).unwrap_err();
        assert!(err.contains("reason") && err.contains("“118”"), "{err}");
        // Đơn vị đã nằm trong giá trị: không lặp “phút phút”.
        assert_eq!(
            ground_numbers(
                "cần {opt1_month12} phút mỗi ngày",
                &input("keep").facts,
                None
            ),
            "cần {opt1_month12} mỗi ngày"
        );
        // Số trơn không đơn vị không bao giờ tự đổi (20 có thể là phút, thẻ hay ngày); thiếu đơn vị
        // trong câu cũng không đổi.
        let bare = vec![PaceFact {
            key: "n".into(),
            label: String::new(),
            value: "20".into(),
        }];
        assert_eq!(ground_numbers("còn 20 thẻ", &bare, None), "còn 20 thẻ");
        assert_eq!(
            ground_numbers("tháng cuối cần 18 mỗi ngày", &input("keep").facts, None),
            "tháng cuối cần 18 mỗi ngày"
        );
        // Hai mã cùng giá trị: mơ hồ trong lời chung, rõ ràng trong lời của chính phương án.
        let f = |k: &str, v: &str| PaceFact {
            key: k.into(),
            label: String::new(),
            value: v.into(),
        };
        let twins = vec![f("load_avg", "20 phút"), f("opt0_minutes", "20 phút")];
        assert_eq!(ground_numbers("giữ 20 phút", &twins, None), "giữ 20 phút");
        assert_eq!(
            ground_numbers("giữ 20 phút", &twins, Some("opt0")),
            "giữ {opt0_minutes}"
        );
        // Lời chung (summary, reason) hiểu theo nhịp hiện tại: “20 phút” là nhịp của sếp dù phương án
        // khác cũng có số 20 phút. Số trơn thì báo lỗi kèm mã để AI thay đúng chỗ.
        let mut inp = input("increase");
        inp.facts.push(f("opt0_minutes", "20 phút"));
        inp.facts.push(f("opt2_month12", "20 phút"));
        let mut v = good("opt1");
        v["reason"] = json!("Sếp nhớ tốt mà 20 phút mỗi ngày vẫn còn dư, nên có thể thử tăng.");
        assert_eq!(
            validate_pace(&inp, v.clone()).unwrap().reason,
            "Sếp nhớ tốt mà {opt0_minutes} mỗi ngày vẫn còn dư, nên có thể thử tăng."
        );
        v["reason"] = json!("Sếp mới dùng một phần trong 20 của ngân sách nên có thể thử tăng.");
        let err = validate_pace(&inp, v).unwrap_err();
        assert!(
            err.contains("“20” có ở {opt0_minutes}, {opt2_month12}"),
            "{err}"
        );
        // Lời thật ngày 16/12/2026: mã cả cụm bị dùng như một con số.
        let mut inp = input("increase");
        inp.facts[1].value = "1.655 từ, 285 mẫu ngữ pháp, 971 chữ Hán".into();
        for (bad, want) in [
            (
                "Sau một năm sếp tiếp cận {opt1_year} từ và nhiều mục kiến thức khác.",
                "không viết thêm “từ”",
            ),
            (
                "Sau một năm sếp tiếp cận {opt1_year}, tức là gần bằng {opt1_year}.",
                "chỉ dùng một lần",
            ),
            (
                "Sau một năm sếp tiếp cận {opt1_year}, sếp có muốn thử không?",
                "không đặt câu hỏi",
            ),
        ] {
            let mut v = good("opt1");
            v["reason"] = json!(bad);
            let err = validate_pace(&inp, v).unwrap_err();
            assert!(err.contains(want), "{err}");
        }
        assert!(validate_pace(&inp, good("opt1")).is_ok());
        // Mã phương án viết trần thành số phút; mã trong ngoặc nhọn và mã khác giữ nguyên.
        assert_eq!(
            name_options("opt0 nhẹ, {opt0_minutes}, opt0_year, opt9", &twins),
            "{opt0_minutes} nhẹ, {opt0_minutes}, opt0_year, opt9"
        );
        // Cấp JLPT không phải con số.
        assert_eq!(bare_numbers("Mục tiêu N2 và {x}."), Vec::<String>::new());
        assert_eq!(bare_numbers("được 1.200 từ."), vec!["1.200".to_string()]);
    }

    #[test]
    fn advice_follows_the_code_signal_and_budget() {
        assert!(validate_pace(&input("keep"), good("opt1")).is_err());
        assert!(validate_pace(&input("ease_backlog"), good("opt1")).is_err());
        assert!(validate_pace(&input("ease_backlog"), good("opt0")).is_ok());
        assert!(validate_pace(&input("ease_recall"), good("opt0")).is_ok());
        assert!(validate_pace(&input("keep"), good("none")).is_ok());
        let err = validate_pace(&input("increase"), good("opt2")).unwrap_err();
        assert!(err.contains("ngân sách"), "{err}");
    }

    #[test]
    fn no_exam_promises_and_every_option_covered() {
        let mut v = good("opt0");
        v["reason"] = json!("Giữ nhịp này thì sếp chắc chắn đỗ N2 vào cuối năm.");
        assert!(validate_pace(&input("keep"), v).unwrap_err().contains("đỗ"));
        let mut v = good("opt0");
        v["options"].as_array_mut().unwrap().pop();
        assert!(validate_pace(&input("keep"), v).is_err());
    }
}

#[cfg(test)]
mod units_tests {
    use super::*;
    use serde_json::json;

    fn input(n: i64) -> UnitsInput {
        UnitsInput {
            goal_id: 1,
            goal: "JLPT N5".into(),
            items: (1..=n)
                .map(|id| UnitItemIn {
                    id,
                    kind: if id % 5 == 0 { "grammar" } else { "word" }.into(),
                    text: format!("語{id}"),
                    reading: None,
                    meaning: None,
                    level: Some(5),
                })
                .collect(),
            prereqs: vec![(5, 10)],
            max_units: 4,
        }
    }

    fn unit(title: &str, ids: Vec<i64>) -> serde_json::Value {
        json!({
            "title": title,
            "can_do": "Sếp có thể đọc và hiểu những câu đơn giản về sinh hoạt hằng ngày",
            "why": "Các từ và mẫu câu này dùng cùng nhau trong một bài đọc về sinh hoạt hằng ngày.",
            "item_ids": ids,
        })
    }

    #[test]
    fn every_item_exactly_once() {
        let ok = json!({"units": [unit("Một ngày của sếp", (1..=6).collect()), unit("Đi học và đi làm", (7..=12).collect())]});
        let r = validate_units(&input(12), ok).unwrap();
        assert_eq!(r.units.len(), 2);
        assert!(r.units[0].can_do.ends_with('.'));
        let tiny = json!({"units": [unit("Một ngày của sếp", (1..=6).collect()), unit("Đi học", (7..=12).collect()), unit("Đi chợ", vec![13])]});
        assert!(validate_units(&input(13), tiny)
            .unwrap_err()
            .contains("Unit 3 có 1 mục"));
        let missing = json!({"units": [unit("Một ngày của sếp", (1..=6).collect()), unit("Đi học", vec![7,8,9,10,11,6])]});
        assert!(validate_units(&input(12), missing)
            .unwrap_err()
            .contains("hai lần"));
        let unknown = json!({"units": [unit("Một ngày của sếp", (1..=6).collect()), unit("Đi học", vec![7,8,9,10,11,99])]});
        assert!(validate_units(&input(12), unknown)
            .unwrap_err()
            .contains("99"));
        let short =
            json!({"units": [unit("Một ngày của sếp", (1..=12).filter(|i| *i != 4).collect())]});
        assert!(validate_units(&input(12), short)
            .unwrap_err()
            .contains("thiếu"));
    }

    #[test]
    fn prerequisite_goes_first_and_text_is_checked() {
        let wrong = json!({"units": [unit("Một ngày của sếp", vec![1,2,3,4,10,6]), unit("Đi học", vec![7,8,9,5,11,12])]});
        assert!(validate_units(&input(12), wrong)
            .unwrap_err()
            .contains("trước"));
        let mut u = unit("Một ngày của sếp", (1..=12).collect());
        u["can_do"] = json!("Học xong là chắc chắn đỗ kỳ thi tháng tới rồi đó sếp");
        assert!(validate_units(&input(12), json!({"units": [u]})).is_err());
        let digits = json!({"units": [unit("Unit 3 sinh hoạt", (1..=12).collect())]});
        assert!(validate_units(&input(12), digits)
            .unwrap_err()
            .contains("chữ số"));
        let extra = json!({"units": [{"title": "Một ngày", "can_do": "x", "why": "y", "item_ids": [1], "order": 1}]});
        assert!(validate_units(&input(12), extra).is_err());
    }
}
