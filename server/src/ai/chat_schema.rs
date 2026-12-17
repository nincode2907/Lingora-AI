//! Khuôn dữ liệu của Chat với Coach: `coach_chat_plan` (AI chọn công cụ) và `coach_chat_answer` (AI
//! viết lời đáp từ kết quả công cụ).
//!
//! AI không tự tính, không tự tra: bước một nó chỉ chọn công cụ trong bộ cố định [`READ_TOOLS`] và nói
//! lại điều nó hiểu về câu hỏi (kể cả câu hỏi nối tiếp như “phương án đó”); code chạy công cụ; bước hai
//! nó viết lời đáp chỉ bằng mã số liệu `{key}` (code điền số), chọn khối hiển thị trong các khối code
//! đã dựng (`blocks`) và có thể kèm một đề xuất chờ sếp duyệt hoặc một nhận định. Kết quả sai khuôn bị
//! bỏ, không lưu gì.
//!
//! Độ dài lời đáp theo loại việc ([`ANSWER_KINDS`]), không có giới hạn chung.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::coach_schema::{
    chars, check_quality, end_sentence, exam_promise, fill_facts, parse, PaceFact,
};
use crate::coach::quality;
use crate::coach::store::INSIGHT_KINDS;

pub const CHAT_PLAN_VERSION: i64 = 1;
pub const CHAT_ANSWER_VERSION: i64 = 1;

/// Công cụ chỉ đọc mà AI được chọn. Hai việc có ghi (“ghi nhận định”, “tạo đề xuất chờ duyệt”) không
/// nằm ở đây: chúng là trường `insight` và `proposal` của lời đáp, qua phần kiểm rồi code mới ghi.
/// Lời sếp kể đã học ngoài app (trường `external`) là một dạng ghi nhận định: chỉ ghi lời kể kèm mã mục
/// đã thấy trong kết quả công cụ, không đổi dữ liệu học.
pub const READ_TOOLS: [(&str, &str); 18] = [
    (
        "get_learner_profile",
        "hồ sơ người học: mục tiêu, số phút mỗi ngày, số ngày đã học, tỉ lệ nhớ, các số liệu đã đủ dữ liệu theo loại mục và kỹ năng",
    ),
    (
        "get_knowledge_gaps",
        "lỗ hổng: mục sai lặp lại nhiều ngày, mục yếu gần đây, lỗ hổng từ bài xếp lớp",
    ),
    (
        "get_goal_requirements",
        "phạm vi mục tiêu: còn bao nhiêu từ, mẫu ngữ pháp, chữ Hán chưa học",
    ),
    (
        "get_review_forecast",
        "dự báo lịch ôn 30 ngày: thẻ đến hạn, số phút ôn mỗi ngày, ngày quá tải, tín hiệu nhịp học",
    ),
    (
        "simulate_learning_pace",
        "mô phỏng nhịp học khác (args: minutes = số phút mỗi ngày, words = số từ mới mỗi ngày, days_per_week); luôn kèm: thêm 5, 10, 15 phút mỗi ngày được gì, tính ngược từ ngày thi cần bao nhiêu phút, và các phương án số phút",
    ),
    (
        "estimate_goal_completion",
        "ngày dự kiến học xong phạm vi mục tiêu với nhịp thật, có kịp ngày thi không",
    ),
    (
        "get_forecast_history",
        "lịch sử ngày dự kiến 30 ngày qua: đổi bao nhiêu ngày, số mục còn lại, tỉ lệ nhớ, thẻ tồn và mục Radar xác nhận thay đổi cùng lúc (dùng cho câu hỏi vì sao ngày dự kiến đổi, trước đây là ngày nào)",
    ),
    (
        "get_error_patterns",
        "nhóm lỗi đã phân tích (nghĩa, cách đọc, trợ từ, chia động từ, dễ nhầm, trật tự từ) và các lỗi gần đây",
    ),
    (
        "get_learning_methods",
        "các phương pháp học app đang áp dụng (kho phương pháp có mức bằng chứng) và tỉ lệ loại bài đang dùng",
    ),
    (
        "get_progress_evidence",
        "bằng chứng tiến bộ: phút học, ngày học, mục mới, mục đã vững trong tuần và tháng",
    ),
    (
        "get_next_milestone",
        "cột mốc kế tiếp của lộ trình và số ngày còn lại",
    ),
    (
        "get_today_plan",
        "kế hoạch hôm nay, phần CÒN LẠI: thẻ ôn còn đến hạn, lỗ hổng còn phải lấp, mục mới còn lại, số phút đã chia (dùng cho câu hỏi còn gì phải học, nên học gì tiếp)",
    ),
    (
        "get_today_log",
        "nhật ký hôm nay, phần ĐÃ LÀM: số phút đã học, mục mới đã học (theo loại, kèm tên), thẻ đã ôn, lỗ hổng đã luyện, tỉ lệ đúng, bài đọc (dùng cho câu hỏi hôm nay đã học gì, học thế nào)",
    ),
    (
        "search_knowledge",
        "tìm từ, chữ Hán, mẫu ngữ pháp trong kho theo chữ, cách đọc hoặc nghĩa (args: query)",
    ),
    (
        "get_item_details",
        "chi tiết một mục: nghĩa, cách đọc, cấp độ, công thức, ví dụ, ngày học lần đầu, trạng thái từng kỹ năng, lỗi sếp từng mắc với mục đó (args: item_id)",
    ),
    (
        "get_related_items",
        "các mục liên quan của một mục: dễ nhầm, điều kiện tiên quyết, chữ Hán trong từ, bộ phận (args: item_id)",
    ),
    (
        "get_knowledge_radar",
        "Knowledge Radar: câu thăm dò phần chưa học (đúng bao nhiêu), mục sếp kể đã học ngoài app, mục đang chờ đủ bằng chứng, mục đã xác nhận biết từ trước và ngày dự kiến trước, sau khi xác nhận",
    ),
    (
        "get_current_unit",
        "Unit sếp đang học trên lộ trình: tên, năng lực đầu ra, lý do nhóm, trạng thái các mục",
    ),
];

pub const MAX_TOOLS_PER_ROUND: usize = 4;
pub const MAX_BLOCKS: usize = 3;
pub const MAX_EVIDENCE: usize = 6;
pub const MAX_METHODS: usize = 2;

/// Loại lời đáp: mã, tên, số từ tối thiểu, số từ tối đa, số câu tối đa.
/// - `quick`: câu hỏi nhanh.
/// - `advice`: tư vấn cho hôm nay.
/// - `strategy`: phân tích chiến lược (dài theo độ phức tạp).
/// - `teach`: giảng một điểm kiến thức (dài theo nội dung).
/// - `compare`: so sánh nhiều phương án; số nằm trong bảng, lời chỉ nêu sự đánh đổi.
pub const ANSWER_KINDS: [(&str, &str, usize, usize, usize); 5] = [
    ("quick", "trả lời nhanh", 8, 80, 5),
    ("advice", "tư vấn cho hôm nay", 20, 120, 7),
    ("strategy", "phân tích chiến lược", 30, 220, 12),
    ("teach", "giảng kiến thức", 30, 260, 14),
    ("compare", "so sánh phương án", 15, 120, 7),
];

pub fn kind_limits(kind: &str) -> Option<(usize, usize, usize)> {
    ANSWER_KINDS
        .iter()
        .find(|k| k.0 == kind)
        .map(|k| (k.2, k.3, k.4))
}

// ---------------------------------------------------------------------------------------------
// Đầu vào chung

/// Mục sếp đang xem lúc hỏi.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemCtx {
    pub id: i64,
    pub kind: String,
    pub text: String,
    #[serde(default)]
    pub meaning: Option<String>,
}

/// Ngữ cảnh màn lúc hỏi.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScreenCtx {
    pub screen: String,
    pub label: String,
    #[serde(default)]
    pub item: Option<ItemCtx>,
}

/// Một phương án code đã tính mà lời đáp (và lượt hỏi sau) có thể nhắc lại, ví dụ một nhịp học đã mô
/// phỏng. `id` là mã AI dùng; số phút do code giữ.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    pub id: String,
    /// `pace`.
    pub kind: String,
    pub label: String,
    #[serde(default)]
    pub minutes: Option<i64>,
    /// Phương án vượt ngân sách thời gian trong mô phỏng: không được đưa thành đề xuất.
    #[serde(default = "yes")]
    pub feasible: bool,
}

fn yes() -> bool {
    true
}

/// Một lượt trước trong cùng cuộc trò chuyện.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PastTurn {
    pub question: String,
    #[serde(default)]
    pub intent: Option<String>,
    /// Lời đáp đã điền số (rút gọn).
    #[serde(default)]
    pub answer: Option<String>,
    #[serde(default)]
    pub offers: Vec<Offer>,
}

// ---------------------------------------------------------------------------------------------
// Bước một: chọn công cụ

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanInput {
    pub turn_id: i64,
    pub question: String,
    /// Mục đích cuộc trò chuyện tới lúc này (lượt trước ghi lại).
    #[serde(default)]
    pub topic: Option<String>,
    #[serde(default)]
    pub history: Vec<PastTurn>,
    #[serde(default)]
    pub screen: Option<ScreenCtx>,
    pub has_goal: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolArgs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minutes: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub days_per_week: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolCall {
    pub name: String,
    #[serde(default)]
    pub args: ToolArgs,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanResult {
    /// Mục đích cuộc trò chuyện (giữ qua các lượt).
    pub topic: String,
    /// Điều Coach hiểu sếp đang hỏi, đã giải các từ chỉ lượt trước.
    pub intent: String,
    /// Một mã trong [`ANSWER_KINDS`].
    pub kind: String,
    pub tools: Vec<ToolCall>,
}

fn check_tools(tools: Vec<ToolCall>, what: &str) -> Result<Vec<ToolCall>, String> {
    if tools.is_empty() || tools.len() > MAX_TOOLS_PER_ROUND {
        return Err(format!(
            "{what} cần 1–{MAX_TOOLS_PER_ROUND} công cụ, có {}",
            tools.len()
        ));
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for mut t in tools {
        t.name = t.name.trim().to_string();
        if !READ_TOOLS.iter().any(|(n, _)| *n == t.name) {
            return Err(format!("công cụ “{}” không có trong bộ công cụ", t.name));
        }
        let a = &mut t.args;
        match t.name.as_str() {
            "get_item_details" | "get_related_items" => {
                if !a.item_id.is_some_and(|id| id > 0) {
                    return Err(format!("{} cần args.item_id", t.name));
                }
                *a = ToolArgs {
                    item_id: a.item_id,
                    ..ToolArgs::default()
                };
            }
            "search_knowledge" => {
                let q = a.query.as_deref().unwrap_or("").trim().to_string();
                if q.is_empty() || chars(&q) > 40 {
                    return Err("search_knowledge cần args.query dài 1–40 ký tự".to_string());
                }
                *a = ToolArgs {
                    query: Some(q),
                    ..ToolArgs::default()
                };
            }
            "simulate_learning_pace" => {
                if a.minutes.is_some_and(|m| !(5..=240).contains(&m)) {
                    return Err("args.minutes phải trong 5–240".to_string());
                }
                if a.words.is_some_and(|w| !(0..=60).contains(&w)) {
                    return Err("args.words phải trong 0–60".to_string());
                }
                if a.days_per_week.is_some_and(|d| !(1..=7).contains(&d)) {
                    return Err("args.days_per_week phải trong 1–7".to_string());
                }
                *a = ToolArgs {
                    minutes: a.minutes,
                    words: a.words,
                    days_per_week: a.days_per_week,
                    ..ToolArgs::default()
                };
            }
            _ => *a = ToolArgs::default(),
        }
        let sig = serde_json::to_string(&t).map_err(|e| e.to_string())?;
        if !seen.insert(sig) {
            return Err(format!("công cụ “{}” lặp lại với cùng tham số", t.name));
        }
        out.push(t);
    }
    Ok(out)
}

fn check_plain(text: &str, what: &str, (lo, hi): (usize, usize)) -> Result<String, String> {
    let t = text.trim().to_string();
    if !(lo..=hi).contains(&chars(&t)) {
        return Err(format!("{what} cần {lo}–{hi} ký tự, có {}", chars(&t)));
    }
    Ok(t)
}

/// Kiểm kết quả `coach_chat_plan` v1.
pub fn validate_plan(_input: &PlanInput, value: Value) -> Result<PlanResult, String> {
    let raw: PlanResult = parse(value, "coach_chat_plan v1")?;
    let kind = raw.kind.trim().to_string();
    if kind_limits(&kind).is_none() {
        return Err(format!("kind “{kind}” không thuộc bộ loại lời đáp"));
    }
    Ok(PlanResult {
        topic: check_plain(&raw.topic, "topic", (3, 80))?,
        intent: check_plain(&raw.intent, "intent", (10, 240))?,
        kind,
        tools: check_tools(raw.tools, "tools")?,
    })
}

// ---------------------------------------------------------------------------------------------
// Bước hai: viết lời đáp

/// Một khối hiển thị code đã dựng từ kết quả công cụ. AI chỉ chọn theo `id`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlockRef {
    pub id: String,
    /// `metrics`, `table`, `chart`, `items`, `simulator`.
    pub kind: String,
    pub title: String,
}

/// Một phương pháp học trong kho mà lời đáp được nhắc tới.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MethodIn {
    pub id: String,
    pub name: String,
    pub evidence: String,
    pub rule: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnswerInput {
    pub turn_id: i64,
    pub question: String,
    pub intent: String,
    pub kind: String,
    /// Vòng công cụ đã chạy (1 hoặc 2). Vòng 1 còn được xin thêm công cụ một lần.
    pub round: i64,
    #[serde(default)]
    pub screen: Option<ScreenCtx>,
    #[serde(default)]
    pub history: Vec<PastTurn>,
    pub facts: Vec<PaceFact>,
    /// Chữ do công cụ trả về (tên mục, nghĩa, công thức, ghi chú “chưa đủ dữ liệu”…): AI được trích.
    #[serde(default)]
    pub notes: Vec<String>,
    #[serde(default)]
    pub blocks: Vec<BlockRef>,
    #[serde(default)]
    pub offers: Vec<Offer>,
    #[serde(default)]
    pub methods: Vec<MethodIn>,
    /// Còn chỗ cho một đề xuất đổi cách học chờ duyệt (không có đề xuất nào đang chờ).
    #[serde(default)]
    pub can_propose_method: bool,
    /// Tín hiệu nhịp của app (`increase`, `keep`, `ease_backlog`, `ease_recall`) nếu đã tính.
    #[serde(default)]
    pub signal: Option<String>,
    /// Số phút mỗi ngày hiện tại.
    #[serde(default)]
    pub current_minutes: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProposalOut {
    /// `pace` (áp dụng một nhịp học đã mô phỏng) hoặc `method` (thử một cách học trong vài ngày).
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub offer: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InsightOut {
    pub kind: String,
    pub text: String,
    pub evidence_keys: Vec<String>,
}

/// Sếp kể đã học một số mục ở ngoài app: mã mục (phải có trong kết quả công cụ của lượt này) và lời
/// kể tóm tắt. Code ghi thành lời kể chưa kiểm chứng (`planner::radar`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExternalOut {
    pub item_ids: Vec<i64>,
    pub note: String,
}

/// Số mục tối đa của một lời kể.
pub const MAX_EXTERNAL_ITEMS: usize = 8;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnswerResult {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub blocks: Vec<String>,
    #[serde(default)]
    pub evidence_keys: Vec<String>,
    #[serde(default)]
    pub methods: Vec<String>,
    #[serde(default)]
    pub next: Option<String>,
    #[serde(default)]
    pub proposal: Option<ProposalOut>,
    #[serde(default)]
    pub insight: Option<InsightOut>,
    #[serde(default)]
    pub external: Option<ExternalOut>,
    /// Chỉ ở vòng 1: xin chạy thêm công cụ (khi đó các trường khác bị bỏ qua).
    #[serde(default)]
    pub more_tools: Vec<ToolCall>,
}

/// Các mã `{key}` xuất hiện trong lời, theo thứ tự gặp, không lặp.
pub fn keys_in(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else { break };
        let key = after[..close].trim().to_string();
        if !out.contains(&key) {
            out.push(key);
        }
        rest = &after[close + 1..];
    }
    out
}

fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

/// Kiểm một đoạn lời: mã số liệu hợp lệ, không chữ số ngoài mã, không hứa đỗ, câu chữ đạt.
fn check_text(
    text: &str,
    what: &str,
    max_sentences: usize,
    facts: &[PaceFact],
) -> Result<String, String> {
    let t = text.trim().to_string();
    let neutral = facts
        .iter()
        .map(|f| PaceFact {
            value: "X".to_string(),
            ..f.clone()
        })
        .collect::<Vec<_>>();
    let bare = fill_facts(&t, &neutral).map_err(|e| format!("{what}: {e}"))?;
    let low = bare.to_lowercase();
    if let Some(p) = exam_promise(&low) {
        return Err(format!(
            "{what} hứa “{p}”: học hết phạm vi không đồng nghĩa với đỗ kỳ thi"
        ));
    }
    // Từng đoạn kiểm riêng để xuống dòng không bị coi là câu hỏng.
    let flat = bare.split_whitespace().collect::<Vec<_>>().join(" ");
    check_quality(&flat, what, max_sentences, true)?;
    Ok(end_sentence(t))
}

fn check_keys(keys: Vec<String>, facts: &[PaceFact], what: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for k in keys {
        let k = k.trim().to_string();
        if !facts.iter().any(|f| f.key == k) {
            return Err(format!("{what}: mã số liệu “{k}” không có trong đầu vào"));
        }
        if !out.contains(&k) {
            out.push(k);
        }
    }
    Ok(out)
}

/// Kiểm kết quả `coach_chat_answer` v1.
pub fn validate_answer(input: &AnswerInput, value: Value) -> Result<AnswerResult, String> {
    let raw: AnswerResult = parse(value, "coach_chat_answer v1")?;
    if !raw.more_tools.is_empty() {
        if input.round >= 2 {
            return Err("đã hết lượt xin thêm công cụ: phải viết lời đáp".to_string());
        }
        return Ok(AnswerResult {
            more_tools: check_tools(raw.more_tools, "more_tools")?,
            ..AnswerResult::default()
        });
    }
    let Some((lo, hi, max_sentences)) = kind_limits(&input.kind) else {
        return Err(format!("loại lời đáp “{}” lạ", input.kind));
    };
    let facts = &input.facts;
    let text = check_text(&raw.text, "text", max_sentences, facts)?;
    let n = word_count(&text);
    if !(lo..=hi).contains(&n) {
        return Err(format!(
            "text của loại “{}” cần {lo}–{hi} từ, có {n}",
            input.kind
        ));
    }

    // Khối hiển thị: chỉ chọn trong các khối code đã dựng.
    let mut blocks: Vec<String> = Vec::new();
    for b in raw.blocks {
        let b = b.trim().to_string();
        if !input.blocks.iter().any(|x| x.id == b) {
            return Err(format!("khối “{b}” không có trong đầu vào"));
        }
        if !blocks.contains(&b) {
            blocks.push(b);
        }
    }
    if blocks.len() > MAX_BLOCKS {
        return Err(format!(
            "tối đa {MAX_BLOCKS} khối hiển thị, có {}",
            blocks.len()
        ));
    }
    let has_table = |ids: &[String]| {
        ids.iter().any(|id| {
            input
                .blocks
                .iter()
                .any(|x| &x.id == id && x.kind == "table")
        })
    };
    if input.kind == "compare"
        && input.blocks.iter().any(|x| x.kind == "table")
        && !has_table(&blocks)
    {
        return Err(
            "lời so sánh phương án phải kèm một khối bảng (table) thay vì kể số trong lời"
                .to_string(),
        );
    }

    // Căn cứ: mã AI nêu cộng với mọi mã đã dùng trong lời.
    let mut evidence_keys = check_keys(raw.evidence_keys, facts, "evidence_keys")?;
    for k in keys_in(&text) {
        if !evidence_keys.contains(&k) {
            evidence_keys.push(k);
        }
    }
    evidence_keys.truncate(MAX_EVIDENCE);
    if evidence_keys.is_empty() && !facts.is_empty() && input.kind != "teach" {
        return Err(
            "lời đáp cần căn cứ: dùng ít nhất một mã số liệu trong lời hoặc trong evidence_keys"
                .to_string(),
        );
    }

    let mut methods: Vec<String> = Vec::new();
    for m in raw.methods {
        let m = m.trim().to_string();
        if !input.methods.iter().any(|x| x.id == m) {
            return Err(format!(
                "phương pháp “{m}” không có trong kho phương pháp ở đầu vào"
            ));
        }
        if !methods.contains(&m) {
            methods.push(m);
        }
    }
    if methods.len() > MAX_METHODS {
        return Err(format!("tối đa {MAX_METHODS} phương pháp"));
    }

    let next = match raw.next.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(n) => {
            if !(10..=160).contains(&chars(n)) {
                return Err(format!("next cần 10–160 ký tự, có {}", chars(n)));
            }
            Some(check_text(n, "next", 2, facts)?)
        }
        None => None,
    };

    let proposal = match raw.proposal {
        Some(p) => Some(check_proposal(input, p)?),
        None => None,
    };

    let insight = match raw.insight {
        Some(i) => {
            if !INSIGHT_KINDS.contains(&i.kind.as_str()) {
                return Err(format!("insight.kind “{}” lạ", i.kind));
            }
            let t = i.text.trim().to_string();
            if !(20..=220).contains(&chars(&t)) {
                return Err(format!("insight.text cần 20–220 ký tự, có {}", chars(&t)));
            }
            if quality::has_live_number(&t) || t.contains('{') {
                return Err(
                    "insight.text không được có chữ số hay mã số liệu (số nằm ở căn cứ)"
                        .to_string(),
                );
            }
            check_quality(&t, "insight.text", 2, true)?;
            let keys = check_keys(i.evidence_keys, facts, "insight.evidence_keys")?;
            if keys.is_empty() || keys.len() > 3 {
                return Err("insight cần 1–3 mã căn cứ".to_string());
            }
            Some(InsightOut {
                kind: i.kind,
                text: end_sentence(t),
                evidence_keys: keys,
            })
        }
        None => None,
    };

    let external = match raw.external {
        Some(e) => Some(check_external(input, e)?),
        None => None,
    };

    Ok(AnswerResult {
        text,
        blocks,
        evidence_keys,
        methods,
        next,
        proposal,
        insight,
        external,
        more_tools: Vec::new(),
    })
}

/// Lời kể học ngoài app: 1–[`MAX_EXTERNAL_ITEMS`] mã mục khác nhau, mỗi mã phải hiện dạng `[mã]` trong
/// ghi chú công cụ của lượt này (AI không tự bịa mã); lời kể 5–120 ký tự, không mã số liệu.
fn check_external(input: &AnswerInput, e: ExternalOut) -> Result<ExternalOut, String> {
    let mut ids: Vec<i64> = Vec::new();
    for id in e.item_ids {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    if ids.is_empty() || ids.len() > MAX_EXTERNAL_ITEMS {
        return Err(format!(
            "external cần 1–{MAX_EXTERNAL_ITEMS} mã mục, có {}",
            ids.len()
        ));
    }
    for id in &ids {
        let tag = format!("[{id}]");
        if !input.notes.iter().any(|n| n.contains(&tag)) {
            return Err(format!(
                "external: mục {id} không có trong kết quả công cụ của lượt này"
            ));
        }
    }
    let note = e.note.trim().to_string();
    if !(5..=120).contains(&chars(&note)) || note.contains('{') {
        return Err("external.note cần 5–120 ký tự, không có mã số liệu".to_string());
    }
    Ok(ExternalOut {
        item_ids: ids,
        note,
    })
}

fn check_proposal(input: &AnswerInput, p: ProposalOut) -> Result<ProposalOut, String> {
    match p.kind.as_str() {
        "pace" => {
            let id = p.offer.as_deref().unwrap_or("").trim().to_string();
            let Some(offer) = input.offers.iter().find(|o| o.id == id && o.kind == "pace") else {
                return Err(format!(
                    "proposal.offer “{id}” không phải phương án nhịp học đã mô phỏng ở đầu vào"
                ));
            };
            if !offer.feasible {
                return Err(format!(
                    "không được đề xuất “{id}”: phương án vượt ngân sách thời gian trong mô phỏng"
                ));
            }
            if offer.minutes == input.current_minutes {
                return Err("phương án này đang là nhịp hiện tại, không cần đề xuất".to_string());
            }
            Ok(ProposalOut {
                kind: "pace".to_string(),
                offer: Some(id),
                text: None,
            })
        }
        "method" => {
            if !input.can_propose_method {
                return Err("đang có một đề xuất chờ sếp duyệt, chưa được tạo thêm".to_string());
            }
            let t = p.text.as_deref().unwrap_or("").trim().to_string();
            if !(20..=200).contains(&chars(&t)) {
                return Err(format!("proposal.text cần 20–200 ký tự, có {}", chars(&t)));
            }
            if quality::has_live_number(&t) || t.contains('{') {
                return Err("proposal.text không được có chữ số hay mã số liệu".to_string());
            }
            check_quality(&t, "proposal.text", 2, true)?;
            Ok(ProposalOut {
                kind: "method".to_string(),
                offer: None,
                text: Some(end_sentence(t)),
            })
        }
        other => Err(format!("proposal.type “{other}” lạ (chỉ pace hoặc method)")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fact(key: &str, value: &str) -> PaceFact {
        PaceFact {
            key: key.into(),
            label: format!("nhãn {key}"),
            value: value.into(),
        }
    }

    fn input(kind: &str) -> AnswerInput {
        AnswerInput {
            turn_id: 1,
            question: "Tại sao hôm nay học ít từ mới?".into(),
            intent: "Sếp hỏi vì sao hôm nay ít mục mới.".into(),
            kind: kind.into(),
            round: 1,
            screen: None,
            history: vec![],
            facts: vec![fact("plan_due", "42 thẻ"), fact("plan_new", "3 mục")],
            notes: vec![],
            blocks: vec![
                BlockRef {
                    id: "b1".into(),
                    kind: "metrics".into(),
                    title: "Hôm nay".into(),
                },
                BlockRef {
                    id: "b2".into(),
                    kind: "table".into(),
                    title: "So sánh".into(),
                },
            ],
            offers: vec![
                Offer {
                    id: "pace_25".into(),
                    kind: "pace".into(),
                    label: "25 phút mỗi ngày".into(),
                    minutes: Some(25),
                    feasible: true,
                },
                Offer {
                    id: "pace_60".into(),
                    kind: "pace".into(),
                    label: "60 phút mỗi ngày".into(),
                    minutes: Some(60),
                    feasible: false,
                },
            ],
            methods: vec![MethodIn {
                id: "spaced-repetition".into(),
                name: "Lặp lại ngắt quãng".into(),
                evidence: "Bằng chứng nghiên cứu mạnh".into(),
                rule: "Mỗi thẻ có lịch ôn riêng.".into(),
            }],
            can_propose_method: true,
            signal: Some("keep".into()),
            current_minutes: Some(20),
        }
    }

    const GOOD: &str = "Hôm nay sếp có {plan_due} đến hạn nên em để thẻ ôn đi trước, còn lại {plan_new} cho bài mới. Khi lượng ôn giảm, phần bài mới sẽ tăng lại.";

    #[test]
    fn plan_accepts_known_tools_and_cleans_args() {
        let p = PlanInput {
            turn_id: 1,
            question: "q".into(),
            topic: None,
            history: vec![],
            screen: None,
            has_goal: true,
        };
        let ok = validate_plan(
            &p,
            json!({"topic": "Nhịp học", "intent": "Sếp muốn biết nếu học 25 phút thì sao.",
                   "kind": "compare",
                   "tools": [{"name": "simulate_learning_pace", "args": {"minutes": 25, "query": "x"}},
                             {"name": "get_today_plan"}]}),
        )
        .unwrap();
        assert_eq!(ok.tools[0].args.minutes, Some(25));
        assert_eq!(ok.tools[0].args.query, None);
        for bad in [
            json!({"topic": "Nhịp học", "intent": "Sếp muốn biết nhịp học.", "kind": "essay", "tools": [{"name": "get_today_plan"}]}),
            json!({"topic": "Nhịp học", "intent": "Sếp muốn biết nhịp học.", "kind": "quick", "tools": []}),
            json!({"topic": "Nhịp học", "intent": "Sếp muốn biết nhịp học.", "kind": "quick", "tools": [{"name": "delete_everything"}]}),
            json!({"topic": "Nhịp học", "intent": "Sếp muốn biết nhịp học.", "kind": "quick", "tools": [{"name": "get_item_details"}]}),
            json!({"topic": "Nhịp học", "intent": "Sếp muốn biết nhịp học.", "kind": "quick", "tools": [{"name": "simulate_learning_pace", "args": {"minutes": 900}}]}),
            json!({"topic": "Nhịp học", "intent": "Sếp muốn biết nhịp học.", "kind": "quick",
                   "tools": [{"name": "get_today_plan"}, {"name": "get_today_plan"}]}),
        ] {
            assert!(validate_plan(&p, bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn answer_fills_evidence_from_used_keys() {
        let a = validate_answer(&input("quick"), json!({"text": GOOD, "blocks": ["b1"]})).unwrap();
        assert_eq!(a.evidence_keys, vec!["plan_due", "plan_new"]);
        assert_eq!(a.blocks, vec!["b1"]);
    }

    #[test]
    fn answer_rejects_raw_numbers_unknown_keys_and_promises() {
        let i = input("quick");
        for (text, why) in [
            ("Hôm nay sếp có 42 thẻ đến hạn nên em để thẻ ôn đi trước rồi mới tới bài mới.", "chữ số"),
            ("Hôm nay sếp có {plan_xyz} đến hạn nên em để thẻ ôn đi trước rồi mới tới bài mới.", "mã lạ"),
            ("Với {plan_due} mỗi ngày thì sếp chắc chắn đỗ kỳ thi sắp tới, em tin là vậy đó sếp.", "hứa đỗ"),
            ("Hôm nay bạn có {plan_due} đến hạn nên em để thẻ ôn đi trước rồi mới tới bài mới.", "xưng hô"),
            ("Em để thẻ ôn đi trước rồi mới tới bài mới, vì thế hôm nay bài mới ít hơn mọi ngày.", "thiếu căn cứ"),
        ] {
            assert!(
                validate_answer(&i, json!({"text": text})).is_err(),
                "phải từ chối: {why}"
            );
        }
    }

    #[test]
    fn length_follows_the_answer_kind() {
        let extra = ["nhất", "hai", "ba", "tư", "năm", "sáu", "bảy", "tám"]
            .map(|n| {
                format!("Em giải thích thêm ý thứ {n} về cách app chia thời gian cho sếp nhé.")
            })
            .join(" ");
        let long = format!("{GOOD} {extra}");
        assert!(validate_answer(&input("quick"), json!({"text": long})).is_err());
        assert!(validate_answer(&input("strategy"), json!({"text": long})).is_ok());
    }

    #[test]
    fn compare_needs_a_table_block() {
        let i = input("compare");
        assert!(validate_answer(&i, json!({"text": GOOD, "blocks": ["b1"]})).is_err());
        assert!(validate_answer(&i, json!({"text": GOOD, "blocks": ["b2"]})).is_ok());
        assert!(validate_answer(&i, json!({"text": GOOD, "blocks": ["b9"]})).is_err());
    }

    #[test]
    fn proposals_only_from_simulated_feasible_offers() {
        let i = input("strategy");
        let with = |p: Value| json!({"text": GOOD, "proposal": p});
        assert!(validate_answer(&i, with(json!({"type": "pace", "offer": "pace_25"}))).is_ok());
        assert!(validate_answer(&i, with(json!({"type": "pace", "offer": "pace_60"}))).is_err());
        assert!(validate_answer(&i, with(json!({"type": "pace", "offer": "pace_90"}))).is_err());
        assert!(validate_answer(&i, with(json!({"type": "mix"}))).is_err());
        let m = json!({"type": "method", "text": "Thử nói to câu ví dụ trước khi lật thẻ trong một tuần."});
        assert!(validate_answer(&i, with(m.clone())).is_ok());
        let mut busy = input("strategy");
        busy.can_propose_method = false;
        assert!(validate_answer(&busy, with(m)).is_err());
    }

    #[test]
    fn more_tools_only_in_the_first_round() {
        let more = json!({"more_tools": [{"name": "get_review_forecast"}]});
        let a = validate_answer(&input("quick"), more.clone()).unwrap();
        assert_eq!(a.more_tools.len(), 1);
        assert!(a.text.is_empty());
        let mut second = input("quick");
        second.round = 2;
        assert!(validate_answer(&second, more).is_err());
    }

    #[test]
    fn external_learning_only_names_items_seen_in_tool_notes() {
        let mut i = input("advice");
        i.notes = vec!["Kết quả tìm “て形”: [77] mẫu ngữ pháp 〜て形: thể て".to_string()];
        let with = |e: Value| json!({"text": GOOD, "external": e});
        let ok = validate_answer(
            &i,
            with(json!({"item_ids": [77, 77], "note": "học cùng bạn"})),
        )
        .unwrap();
        assert_eq!(ok.external.unwrap().item_ids, vec![77]);
        // Mã không có trong kết quả công cụ: AI không được bịa.
        assert!(
            validate_answer(&i, with(json!({"item_ids": [78], "note": "học cùng bạn"}))).is_err()
        );
        assert!(
            validate_answer(&i, with(json!({"item_ids": [], "note": "học cùng bạn"}))).is_err()
        );
        assert!(validate_answer(&i, with(json!({"item_ids": [77], "note": "ok"}))).is_err());
    }

    #[test]
    fn insight_needs_evidence_and_no_numbers() {
        let i = input("advice");
        let with = |ins: Value| json!({"text": GOOD, "insight": ins});
        assert!(validate_answer(
            &i,
            with(json!({"kind": "habit", "text": "Sếp thường để thẻ ôn dồn lại rồi mới học bài mới.", "evidence_keys": ["plan_due"]}))
        )
        .is_ok());
        assert!(validate_answer(
            &i,
            with(json!({"kind": "habit", "text": "Sếp thường để 42 thẻ ôn dồn lại rồi mới học bài mới.", "evidence_keys": ["plan_due"]}))
        )
        .is_err());
        assert!(validate_answer(
            &i,
            with(json!({"kind": "habit", "text": "Sếp thường để thẻ ôn dồn lại rồi mới học bài mới.", "evidence_keys": []}))
        )
        .is_err());
    }
}
