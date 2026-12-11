//! Khuôn dữ liệu của ba việc Lingora Coach: `coach_session`, `coach_weekly`, `coach_goal`.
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

use crate::coach::evidence::TOPIC_TERMS;
use crate::coach::weekly::Metric;
use crate::coach::MAX_INSIGHTS_PER_JOB;
use crate::planner::strategy::{self, Mix};

pub const SESSION_VERSION: i64 = 1;
pub const WEEKLY_VERSION: i64 = 1;
pub const GOAL_VERSION: i64 = 1;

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
    pub basis: Basis,
    pub candidates: Vec<Candidate>,
    /// Nhận định gần đây, để không lặp lại.
    pub recent_insights: Vec<String>,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BriefOut {
    pub title: String,
    pub message: String,
    pub evidence_keys: Vec<String>,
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

fn chars(s: &str) -> usize {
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
const MESSAGE: (usize, usize) = (20, 400);
const INSIGHT: (usize, usize) = (15, 240);
const ENTRY: (usize, usize) = (10, 200);
const STRATEGY: (usize, usize) = (10, 300);
const HEADLINE: (usize, usize) = (10, 120);
const WIN: (usize, usize) = (10, 200);
const METHOD: (usize, usize) = (10, 300);
const RATIONALE: (usize, usize) = (20, 400);
const REVIEW: (usize, usize) = (10, 300);
const MAX_LIST: usize = 3;

fn parse<T: serde::de::DeserializeOwned>(value: Value, what: &str) -> Result<T, String> {
    serde_json::from_value(value).map_err(|e| format!("sai khuôn {what}: {e}"))
}

fn check_insights(
    list: Vec<InsightOut>,
    max: usize,
    basis: &Basis,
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
        let text = check_text(&i.text, "nhận định", INSIGHT, basis)?;
        let keys = check_keys(i.evidence_keys, "nhận định", basis)?;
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

/// Kiểm kết quả `coach_session` v1.
pub fn validate_session(input: &SessionInput, value: Value) -> Result<SessionResult, String> {
    let raw: SessionResult = parse(value, "coach_session v1")?;
    let basis = &input.basis;
    let brief = BriefOut {
        title: check_text(&raw.brief.title, "brief.title", TITLE, basis)?,
        message: check_text(&raw.brief.message, "brief.message", MESSAGE, basis)?,
        evidence_keys: check_keys(raw.brief.evidence_keys, "brief", basis)?,
    };
    Ok(SessionResult {
        brief,
        insights: check_insights(raw.insights, MAX_INSIGHTS_PER_JOB, basis)?,
        memory: check_memory(raw.memory, &input.candidates, basis)?,
    })
}

/// Kiểm kết quả `coach_goal` v1 (tối đa một nhận định).
pub fn validate_goal(input: &GoalInput, value: Value) -> Result<GoalResult, String> {
    let raw: GoalResult = parse(value, "coach_goal v1")?;
    Ok(GoalResult {
        insights: check_insights(raw.insights, 1, &input.basis)?,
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
            basis: basis(),
            candidates: vec![Candidate {
                id: "weakness:acc_grammar".into(),
                kind: "weakness".into(),
                text: "Ngữ pháp còn yếu".into(),
                evidence: "52% đúng (25 lượt)".into(),
            }],
            recent_insights: vec![],
        }
    }

    fn good() -> Value {
        json!({
            "brief": {
                "title": "Hôm nay ôn ngữ pháp trước",
                "message": "Sếp ơi, ngữ pháp 7 ngày qua đúng 52%, em đề xuất ôn mẫu sai trước.",
                "evidence_keys": ["acc_grammar"]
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
        assert_eq!(r.brief.evidence_keys, ["acc_grammar"]);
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
        v["brief"]["evidence_keys"] = json!(["acc_kanji"]);
        assert!(validate_session(&session(), v)
            .unwrap_err()
            .contains("acc_kanji"));
        let mut v = good();
        v["brief"]["evidence_keys"] = json!([]);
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
        v["brief"]["message"] = json!("Sếp gõ kana chưa tốt, em đề xuất tập thêm cho chắc.");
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
        v["brief"]["message"] = json!("Bạn nên ôn ngữ pháp trước, vì ngữ pháp đang đúng 52%.");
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
