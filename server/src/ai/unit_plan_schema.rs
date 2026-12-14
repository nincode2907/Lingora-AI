//! Kế hoạch dạy của một Unit (`unit_plan` v1, Unit Teaching Plan; sếp chốt ngày 12/12/2026).
//!
//! `path_units` quyết định Unit gồm mục nào. Kế hoạch dạy chỉ tổ chức việc dạy trong phạm vi đó:
//! mục tiêu đầu ra, điểm cần giảng, quan hệ dùng để giảng, câu ví dụ xuyên suốt (anchor), thứ tự giới
//! thiệu trong Unit và các bước luyện. AI không thêm hay bớt mục, không đổi lịch ôn.
//!
//! Phần kiểm chia theo trường, và lỗi của một trường kéo theo các phần phụ thuộc vào nó:
//!
//! - Sai khuôn JSON (thiếu trường, trường lạ, sai kiểu): trả lỗi để AI sửa một lần như mọi việc khác.
//! - Một trường sai nội dung: bỏ riêng trường đó và ghi vào `dropped`. Thiếu mục tiêu thì nơi dùng lấy
//!   `can_do` của Unit; thiếu thứ tự giới thiệu thì theo thứ tự của lộ trình.
//! - Bỏ một anchor thì bỏ luôn điểm giảng và bước luyện trỏ tới anchor đó. Quan hệ không được dùng trong
//!   điểm giảng hay anchor nào còn lại cũng bị bỏ: quan hệ chỉ có giá trị khi được dùng để giảng.
//! - Không còn điểm giảng nào thì cả bản không dùng được: trả lỗi.
//!
//! Kiểm anchor có ba mức, và code chỉ bảo đảm mức đầu: (1) chữ của mục có xuất hiện trong câu (so theo
//! chữ, cách đọc, gốc động từ); (2) dùng đúng chức năng: chỉ kiểm được bằng luật cho vài trợ từ dễ nhầm
//! (に chỉ đích đến cần động từ di chuyển, に chỉ người nhận thì không dùng câu di chuyển); (3) câu có
//! thật sự kiểm tra mục đó không: chưa kiểm bằng code, để bước xem bằng mắt.
//!
//! Quan hệ AI đề xuất là quan hệ phục vụ Unit: chỉ nằm trong kế hoạch, không ghi vào bảng `link` dùng
//! chung. Quan hệ sếp đã gạt (`link_dismissed`) không được dùng lại.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::coach_schema::{chars, check_unit_text, parse};
use super::knowledge_check;
use crate::content::grammar::{core_of, label_of};

pub const UNIT_PLAN_VERSION: i64 = 1;

/// Loại quan hệ AI được đề xuất trong phạm vi Unit. `grammatical_usage` (từ đi với mẫu ngữ pháp, ví dụ
/// 見せる đi với に chỉ người nhận) và `contrastive_usage` (見る và 見せる) là hai loại mới sếp chọn.
pub const AI_RELATION_KINDS: [&str; 6] = [
    "grammatical_usage",
    "contrastive_usage",
    "similar_meaning",
    "opposite_meaning",
    "same_context",
    "confusable",
];

/// Dạng bước luyện: đúng bộ dạng bài cố định của app. `kana_input` (tự gõ cách đọc, chỉ cho từ) và
/// `conjugation` (chia thể) dành cho bước chữa điểm yếu cách đọc và chia thể.
pub const PRACTICE_FORMS: [&str; 6] = [
    "choice",
    "cloze",
    "matching",
    "ordering",
    "kana_input",
    "conjugation",
];

/// Bảng điểm yếu → hoạt động (nhanxet 12/12/2026 vòng sau, mục 6): code tính điểm yếu, AI chọn cách
/// dạy theo đúng hoạt động tương ứng. (mã, điểm yếu, hoạt động).
pub const WEAKNESS_KINDS: [(&str, &str, &str); 6] = [
    (
        "meaning",
        "Quên nghĩa",
        "đặt mục vào một câu ví dụ có ngữ cảnh rõ",
    ),
    (
        "reading",
        "Quên cách đọc",
        "cho xem cách đọc trong câu, rồi một bước kana_input tự gõ kana",
    ),
    (
        "confusion",
        "Nhầm hai mục",
        "điểm giảng đối chiếu nêu cả hai mục, hoặc bước choice hay matching có cả hai",
    ),
    (
        "particle",
        "Nhầm trợ từ",
        "so sánh cấu trúc câu: điểm giảng có câu ví dụ, hoặc bước ordering hay choice",
    ),
    (
        "conjugation",
        "Sai quy tắc chia thể",
        "luyện đúng nhóm động từ: bước conjugation hoặc cloze",
    ),
    (
        "usage",
        "Biết nghĩa nhưng chưa dùng được",
        "bước kiểm độc lập (guided=false) trong tình huống mới",
    ),
];

pub const MAX_WEAKNESSES: usize = 8;

/// Trạng thái kiến thức nền theo kỹ năng, do code tính (AI không tự đoán).
pub const PRIOR_STATES: [&str; 5] = ["accessed", "recognised", "recalled", "consolidated", "weak"];

pub const MAX_POINTS: usize = 4;
pub const MAX_ANCHORS: usize = 3;
pub const MAX_RELATIONS: usize = 8;
pub const MAX_PRACTICE: usize = 8;
/// Một anchor dùng tối đa chừng này mục: không ép mọi mục vào cùng một câu.
pub const MAX_ANCHOR_USES: usize = 5;

// ---------------------------------------------------------------------------------------------
// Đầu vào

/// Một mục của Unit (theo thứ tự lộ trình).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanItemIn {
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

/// Một mục sếp đã gặp, có liên quan tới Unit, kèm trạng thái theo kỹ năng.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PriorItemIn {
    pub id: i64,
    pub kind: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reading: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meaning: Option<String>,
    /// Kỹ năng → một trong [`PRIOR_STATES`].
    #[serde(default)]
    pub skills: BTreeMap<String, String>,
    /// Sếp đánh dấu đã biết, bài dò đầu vào hoặc Radar xác nhận.
    #[serde(default)]
    pub known_before: bool,
}

/// Quan hệ đã có trong kho dùng chung (dữ liệu gốc, sếp thêm, hoặc AI đã được duyệt).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KnownRelation {
    pub from: i64,
    pub to: i64,
    pub kind: String,
}

/// Một điểm yếu do code tính trên mục của Unit hay kiến thức nền (không phải AI đoán).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeaknessIn {
    /// Khoá để kế hoạch trỏ tới (`w1`, `w2`…).
    pub key: String,
    pub item_id: i64,
    /// Mã trong [`WEAKNESS_KINDS`].
    pub kind: String,
    /// Mục bị nhầm cùng (với `confusion`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_id: Option<i64>,
    /// Căn cứ, để lời nhắc nói rõ (ví dụ “sai cách đọc ở 2 ngày học”).
    pub basis: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnitPlanInput {
    pub goal_id: i64,
    pub goal: String,
    pub unit_key: String,
    pub title: String,
    pub can_do: String,
    pub why: String,
    pub items: Vec<PlanItemIn>,
    #[serde(default)]
    pub prior: Vec<PriorItemIn>,
    #[serde(default)]
    pub known_relations: Vec<KnownRelation>,
    /// Cặp (mục cần biết trước, mục sau) trong Unit.
    #[serde(default)]
    pub prereqs: Vec<(i64, i64)>,
    /// Cặp sếp đã gạt (từ, tới, loại).
    #[serde(default)]
    pub dismissed: Vec<KnownRelation>,
    /// Điểm yếu đang có (code tính), để kế hoạch đổi cách dạy theo bảng [`WEAKNESS_KINDS`].
    #[serde(default)]
    pub weaknesses: Vec<WeaknessIn>,
}

// ---------------------------------------------------------------------------------------------
// Khuôn AI trả về

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPoint {
    #[serde(default)]
    title: Option<String>,
    text: String,
    item_ids: Vec<i64>,
    #[serde(default)]
    anchor: Option<String>,
    #[serde(default)]
    addresses: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRelation {
    from: i64,
    to: i64,
    kind: String,
    note: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawAnchor {
    pub key: String,
    pub ja: String,
    pub kana: String,
    pub vi: String,
    pub uses: Vec<i64>,
    #[serde(default)]
    pub focus: Vec<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawStep {
    item_ids: Vec<i64>,
    form: String,
    guided: bool,
    #[serde(default)]
    anchor: Option<String>,
    #[serde(default)]
    addresses: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPlan {
    objective: String,
    teaching_points: Vec<RawPoint>,
    #[serde(default)]
    relations: Vec<RawRelation>,
    #[serde(default)]
    anchors: Vec<RawAnchor>,
    intro_order: Vec<i64>,
    #[serde(default)]
    practice: Vec<RawStep>,
}

// ---------------------------------------------------------------------------------------------
// Kế hoạch đã kiểm (dạng lưu ở bảng `unit_plan`)

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Point {
    /// Tên ngắn của điểm giảng, hiện làm đầu đề thẻ kết nối (“Từ xem đến cho xem”). Bản cũ không có.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub text: String,
    pub item_ids: Vec<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
    /// Khoá điểm yếu mà điểm giảng này chữa (xem [`WEAKNESS_KINDS`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub addresses: Option<String>,
}

/// Quan hệ phục vụ Unit (không vào kho dùng chung).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Relation {
    pub from: i64,
    pub to: i64,
    pub kind: String,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Anchor {
    pub key: String,
    pub ja: String,
    pub kana: String,
    pub vi: String,
    /// Mục có mặt trong câu.
    pub uses: Vec<i64>,
    /// Mục mà câu dạy đúng chức năng (tập con của `uses`).
    #[serde(default)]
    pub focus: Vec<i64>,
    /// Câu do AI viết (sếp sửa tay thì `false`).
    pub ai_filled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub item_ids: Vec<i64>,
    pub form: String,
    pub guided: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
    /// `guided` (có gợi ý: tính thời gian học, không tính là bằng chứng tự nhớ, không cập nhật FSRS
    /// như lượt ôn) hoặc `independent` (không gợi ý, ngữ cảnh mới).
    pub evidence: String,
    /// Khoá điểm yếu mà bước này chữa.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub addresses: Option<String>,
}

/// Phần bị bỏ khi kiểm, kèm lý do (để xem bằng mắt và để biết nơi dùng phải lấy phần dự phòng).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dropped {
    pub field: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnitPlan {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objective: Option<String>,
    pub teaching_points: Vec<Point>,
    #[serde(default)]
    pub relations: Vec<Relation>,
    #[serde(default)]
    pub anchors: Vec<Anchor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intro_order: Option<Vec<i64>>,
    #[serde(default)]
    pub practice: Vec<Step>,
    #[serde(default)]
    pub dropped: Vec<Dropped>,
}

// ---------------------------------------------------------------------------------------------
// Kiểm từng phần

fn is_kana(c: char) -> bool {
    ('\u{3040}'..='\u{30ff}').contains(&c)
}

fn is_japanese(c: char) -> bool {
    is_kana(c) || crate::content::is_kanji(c)
}

/// Các dạng có thể gặp của một từ trong câu: chữ, cách đọc, và gốc khi từ chia được (見せる → 見せ,
/// 書く → 書, 勉強する → 勉強, 来る → 来).
fn word_forms(text: &str) -> Vec<String> {
    let mut out = vec![text.to_string()];
    let chars: Vec<char> = text.chars().collect();
    if let Some(stem) = text.strip_suffix("する").filter(|s| !s.is_empty()) {
        out.push(stem.to_string());
    } else if text == "来る" {
        out.push("来".into());
    } else if text == "くる" {
        // Kana của 来る đổi cả gốc khi chia (きます, こない): không có gốc chung đủ dài để tìm.
    } else if chars.len() >= 2 && is_kana(chars[chars.len() - 1]) {
        let stem: String = chars[..chars.len() - 1].iter().collect();
        // Gốc chỉ một chữ kana thì quá ngắn để coi là “có mặt”.
        let lone_kana = stem.chars().count() == 1 && stem.chars().all(is_kana);
        if !lone_kana {
            out.push(stem);
        }
    }
    out
}

/// Chữ của mẫu ngữ pháp để tìm trong câu: phần chính bỏ ghi chú và `〜`, tách các biến thể (`/`, `・`).
fn grammar_forms(text: &str) -> Vec<String> {
    core_of(text)
        .split(['/', '／', '・'])
        .map(|s| {
            s.trim()
                .trim_start_matches(['〜', '～', '~'])
                .trim()
                .to_string()
        })
        .filter(|s| !s.is_empty())
        .collect()
}

/// Mức 1: chữ của mục có xuất hiện trong câu không.
pub fn appears(kind: &str, text: &str, reading: Option<&str>, ja: &str) -> bool {
    let mut forms = match kind {
        "grammar" => grammar_forms(text),
        "kanji" => vec![text.to_string()],
        _ => word_forms(text),
    };
    if kind == "word" {
        if let Some(r) = reading {
            forms.extend(word_forms(r));
        }
    }
    forms
        .iter()
        .any(|f| !f.is_empty() && ja.contains(f.as_str()))
}

/// Dạng của mục thật sự có trong câu (dạng dài nhất khớp): để code dựng câu điền chỗ trống từ câu ví
/// dụ (luyện có hướng dẫn, C4). `None` khi câu không có mục.
pub fn matched_form(kind: &str, text: &str, reading: Option<&str>, ja: &str) -> Option<String> {
    let mut forms = match kind {
        "grammar" => grammar_forms(text),
        "kanji" => vec![text.to_string()],
        _ => word_forms(text),
    };
    if kind == "word" {
        if let Some(r) = reading {
            forms.extend(word_forms(r));
        }
    }
    forms
        .into_iter()
        .filter(|f| !f.is_empty() && ja.contains(f.as_str()))
        .max_by_key(|f| f.chars().count())
}

/// Dạng gốc để làm phương án nhiễu cùng kiểu với dạng đã khớp: mục khác cũng bỏ đuôi khi dạng khớp
/// là gốc động từ (見せ ↔ 見), giữ nguyên khi dạng khớp là cả chữ.
pub fn parallel_form(kind: &str, text: &str, stem_like: bool) -> Option<String> {
    let forms = match kind {
        "grammar" => grammar_forms(text),
        "kanji" => vec![text.to_string()],
        _ => word_forms(text),
    };
    if stem_like && forms.len() > 1 {
        forms.last().cloned()
    } else {
        forms.first().cloned()
    }
}

/// Mức 2, chỉ cho trợ từ に / へ: chức năng ghi trong mẫu có khớp câu không. `None` khi khớp hoặc khi
/// không có luật cho mẫu này.
pub fn function_mismatch(pattern: &str, ja: &str) -> Option<String> {
    let core = core_of(pattern);
    if core != "に" && core != "へ" {
        return None;
    }
    let note = label_of(pattern).unwrap_or_default().to_lowercase();
    let motion = knowledge_check::has_motion_verb(ja);
    let destination = ["destination", "direction", "goal of movement"]
        .iter()
        .any(|w| note.contains(w));
    let recipient = ["indirect object", "recipient", "target of action"]
        .iter()
        .any(|w| note.contains(w));
    if destination && !motion {
        return Some(format!(
            "câu “{ja}” không có động từ di chuyển, nên {core} ở đây không chỉ đích đến"
        ));
    }
    if recipient && motion {
        return Some(format!(
            "câu “{ja}” có động từ di chuyển, nên {core} dễ bị hiểu là đích đến chứ không phải người nhận"
        ));
    }
    None
}

struct Universe<'a> {
    unit: HashSet<i64>,
    all: HashMap<i64, (&'a str, &'a str, Option<&'a str>)>,
}

impl<'a> Universe<'a> {
    fn new(input: &'a UnitPlanInput) -> Self {
        let mut all = HashMap::new();
        for it in &input.items {
            all.insert(
                it.id,
                (it.kind.as_str(), it.text.as_str(), it.reading.as_deref()),
            );
        }
        for p in &input.prior {
            all.entry(p.id)
                .or_insert((p.kind.as_str(), p.text.as_str(), p.reading.as_deref()));
        }
        Self {
            unit: input.items.iter().map(|i| i.id).collect(),
            all,
        }
    }

    /// Mọi mã thuộc Unit hoặc kiến thức nền, có ít nhất một mã của Unit, không lặp.
    fn check_ids(&self, ids: &[i64], (lo, hi): (usize, usize), what: &str) -> Result<(), String> {
        if !(lo..=hi).contains(&ids.len()) {
            return Err(format!("{what} cần {lo}–{hi} mục, có {}", ids.len()));
        }
        if let Some(id) = ids.iter().find(|id| !self.all.contains_key(id)) {
            return Err(format!(
                "{what} trỏ tới mục {id} không thuộc Unit hay kiến thức nền"
            ));
        }
        if !ids.iter().any(|id| self.unit.contains(id)) {
            return Err(format!("{what} không có mục nào của Unit"));
        }
        let set: HashSet<&i64> = ids.iter().collect();
        if set.len() != ids.len() {
            return Err(format!("{what} có mục bị lặp"));
        }
        Ok(())
    }
}

/// Kiểm một anchor (dùng cho cả bản AI và bản sếp sửa). `ai_filled` ghi nguồn của câu.
pub fn check_anchor(
    input: &UnitPlanInput,
    raw: &RawAnchor,
    ai_filled: bool,
) -> Result<Anchor, String> {
    let u = Universe::new(input);
    let key = raw.key.trim().to_string();
    let what = format!("anchor “{key}”");
    if key.is_empty()
        || chars(&key) > 12
        || !key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        return Err("khoá anchor chỉ gồm a–z, 0–9, _ và tối đa 12 ký tự".into());
    }
    let ja = raw.ja.trim().to_string();
    if !(4..=40).contains(&chars(&ja)) {
        return Err(format!("{what}: câu cần 4–40 ký tự, có {}", chars(&ja)));
    }
    if !ja.ends_with(['。', '？', '！']) {
        return Err(format!("{what}: câu phải kết thúc bằng 。, ？ hoặc ！"));
    }
    if ja.chars().any(|c| c.is_ascii_alphabetic()) || !ja.chars().any(is_japanese) {
        return Err(format!("{what}: câu phải viết bằng tiếng Nhật"));
    }
    let kana = raw.kana.trim().to_string();
    if !(2..=80).contains(&chars(&kana))
        || kana
            .chars()
            .any(|c| crate::content::is_kanji(c) || c.is_ascii_alphabetic())
    {
        return Err(format!("{what}: cách đọc phải viết toàn bằng kana"));
    }
    let vi = raw.vi.trim().to_string();
    if !(2..=120).contains(&chars(&vi)) {
        return Err(format!("{what}: nghĩa tiếng Việt cần 2–120 ký tự"));
    }
    u.check_ids(&raw.uses, (1, MAX_ANCHOR_USES), &what)?;
    for id in &raw.uses {
        let (kind, text, reading) = u.all[id];
        if !appears(kind, text, reading, &ja) {
            return Err(format!(
                "{what}: khai dùng {text} nhưng câu không có {text}"
            ));
        }
    }
    if raw.focus.len() > 2 || raw.focus.iter().any(|f| !raw.uses.contains(f)) {
        return Err(format!("{what}: focus tối đa 2 mục và phải nằm trong uses"));
    }
    for id in &raw.focus {
        let (kind, text, _) = u.all[id];
        if kind == "grammar" {
            if let Some(why) = function_mismatch(text, &ja) {
                return Err(format!("{what}: {why}"));
            }
        }
    }
    Ok(Anchor {
        key,
        ja,
        kana,
        vi,
        uses: raw.uses.clone(),
        focus: raw.focus.clone(),
        ai_filled,
    })
}

/// Kiểm mục tiêu đầu ra (cùng luật với `can_do` của Unit).
pub fn check_objective(text: &str) -> Result<String, String> {
    let t = check_unit_text(text, "objective", (20, 160), 1)?;
    if !t.starts_with("Sếp có thể ") {
        return Err("objective phải bắt đầu bằng “Sếp có thể”".into());
    }
    Ok(t)
}

/// Thứ tự giới thiệu: một hoán vị của mục trong Unit, giữ mục cần biết trước đứng trước.
pub fn check_intro_order(input: &UnitPlanInput, order: &[i64]) -> Result<Vec<i64>, String> {
    let want: HashSet<i64> = input.items.iter().map(|i| i.id).collect();
    let got: HashSet<i64> = order.iter().copied().collect();
    if got != want || order.len() != want.len() {
        return Err("intro_order phải có đúng mọi mục của Unit, mỗi mục một lần".into());
    }
    let pos: HashMap<i64, usize> = order.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    for (a, b) in &input.prereqs {
        if let (Some(pa), Some(pb)) = (pos.get(a), pos.get(b)) {
            if pa > pb {
                return Err(format!(
                    "intro_order đưa {b} lên trước mục cần biết trước {a}"
                ));
            }
        }
    }
    Ok(order.to_vec())
}

/// Cùng một cặp (không kể chiều) và cùng loại.
fn same_pair(a: (i64, i64, &str), b: (i64, i64, &str)) -> bool {
    a.2 == b.2 && ((a.0 == b.0 && a.1 == b.1) || (a.0 == b.1 && a.1 == b.0))
}

/// Bỏ các phần phụ thuộc vào anchor không còn, và quan hệ không còn được dùng để giảng.
pub fn drop_dependents(plan: &mut UnitPlan) {
    let keys: HashSet<String> = plan.anchors.iter().map(|a| a.key.clone()).collect();
    let mut dropped = Vec::new();
    plan.teaching_points.retain(|p| match &p.anchor {
        Some(k) if !keys.contains(k) => {
            dropped.push(Dropped {
                field: "teaching_points".into(),
                reason: format!("điểm giảng dựa trên anchor “{k}” đã bị bỏ"),
            });
            false
        }
        _ => true,
    });
    plan.practice.retain(|s| match &s.anchor {
        Some(k) if !keys.contains(k) => {
            dropped.push(Dropped {
                field: "practice".into(),
                reason: format!("bước luyện dùng anchor “{k}” đã bị bỏ"),
            });
            false
        }
        _ => true,
    });
    let groups: Vec<Vec<i64>> = plan
        .anchors
        .iter()
        .map(|a| a.uses.clone())
        .chain(plan.teaching_points.iter().map(|p| p.item_ids.clone()))
        .collect();
    plan.relations.retain(|r| {
        let used = groups
            .iter()
            .any(|g| g.contains(&r.from) && g.contains(&r.to));
        if !used {
            dropped.push(Dropped {
                field: "relations".into(),
                reason: format!(
                    "quan hệ {} giữa {} và {} không được dùng trong điểm giảng hay anchor nào",
                    r.kind, r.from, r.to
                ),
            });
        }
        used
    });
    plan.dropped.extend(dropped);
}

/// Bỏ ghi chú tiếng Anh trong ngoặc của khoá mẫu (`〜に（frequency）` → `〜に`) khi AI chép nguyên khoá
/// vào lời tiếng Việt: lời hiện cho sếp không có chữ tiếng Anh.
fn strip_english_notes(text: &str, u: &Universe) -> String {
    let mut out = text.to_string();
    for (kind, key, _) in u.all.values() {
        if *kind != "grammar" {
            continue;
        }
        if let Some(note) = label_of(key) {
            for (open, close) in [('（', '）'), ('(', ')')] {
                out = out.replace(&format!("{open}{note}{close}"), "");
            }
        }
    }
    out
}

/// Tên ngắn của điểm giảng: 4–40 ký tự, một dòng. Sai thì bỏ tên (điểm giảng vẫn dùng được).
fn check_title(raw: Option<&str>) -> Option<String> {
    let t = raw?.trim();
    ((4..=40).contains(&chars(t)) && !t.contains('\n')).then(|| t.to_string())
}

fn weakness_of<'a>(input: &'a UnitPlanInput, key: &str) -> Option<&'a WeaknessIn> {
    input.weaknesses.iter().find(|w| w.key == key.trim())
}

fn weakness_label(kind: &str) -> &'static str {
    WEAKNESS_KINDS
        .iter()
        .find(|(k, _, _)| *k == kind)
        .map(|(_, l, _)| *l)
        .unwrap_or("điểm yếu")
}

/// Điểm giảng có chữa đúng điểm yếu `w` theo hoạt động tương ứng không. Chỉ nghĩa, trợ từ (cần câu ví
/// dụ chứa mục) và nhầm hai mục (nêu cả hai) chữa được bằng điểm giảng; còn lại cần bước luyện.
fn point_fits(w: &WeaknessIn, item_ids: &[i64], anchor: Option<&Anchor>) -> Result<(), String> {
    if !item_ids.contains(&w.item_id) {
        return Err(format!("chữa “{}” mà không nêu mục yếu", w.key));
    }
    let in_anchor = anchor.is_some_and(|a| a.uses.contains(&w.item_id));
    let ok = match w.kind.as_str() {
        "meaning" | "particle" => in_anchor,
        "confusion" => w.other_id.is_some_and(|o| item_ids.contains(&o)),
        _ => false,
    };
    if ok {
        Ok(())
    } else {
        Err(format!(
            "“{}” ({}) cần: {}",
            w.key,
            weakness_label(&w.kind),
            activity_of(&w.kind)
        ))
    }
}

fn activity_of(kind: &str) -> &'static str {
    WEAKNESS_KINDS
        .iter()
        .find(|(k, _, _)| *k == kind)
        .map(|(_, _, a)| *a)
        .unwrap_or("")
}

/// Bước luyện có chữa đúng điểm yếu `w` theo hoạt động tương ứng không.
fn step_fits(
    w: &WeaknessIn,
    item_ids: &[i64],
    form: &str,
    guided: bool,
    anchor: Option<&Anchor>,
) -> Result<(), String> {
    if !item_ids.contains(&w.item_id) {
        return Err(format!("chữa “{}” mà không luyện mục yếu", w.key));
    }
    let ok = match w.kind.as_str() {
        "meaning" => anchor.is_some_and(|a| a.uses.contains(&w.item_id)),
        "reading" => form == "kana_input",
        "confusion" => {
            matches!(form, "choice" | "matching")
                && w.other_id.is_some_and(|o| item_ids.contains(&o))
        }
        "particle" => matches!(form, "ordering" | "choice"),
        "conjugation" => matches!(form, "conjugation" | "cloze"),
        "usage" => !guided,
        _ => false,
    };
    if ok {
        Ok(())
    } else {
        Err(format!(
            "“{}” ({}) cần: {}",
            w.key,
            weakness_label(&w.kind),
            activity_of(&w.kind)
        ))
    }
}

/// Kiểm kết quả `unit_plan` v1 (xem đầu tệp).
pub fn validate(input: &UnitPlanInput, value: Value) -> Result<UnitPlan, String> {
    let raw: RawPlan = parse(value, "unit_plan v1")?;
    let u = Universe::new(input);
    let mut dropped = Vec::new();
    let mut drop = |field: &str, reason: String| {
        dropped.push(Dropped {
            field: field.into(),
            reason,
        })
    };

    let objective = match check_objective(&raw.objective) {
        Ok(t) => Some(t),
        Err(e) => {
            drop("objective", e);
            None
        }
    };

    let mut anchors: Vec<Anchor> = Vec::new();
    for a in raw.anchors.iter() {
        if anchors.len() >= MAX_ANCHORS {
            drop(
                "anchors",
                format!("quá {MAX_ANCHORS} anchor, bỏ “{}”", a.key),
            );
            continue;
        }
        if anchors.iter().any(|x| x.key == a.key.trim()) {
            drop("anchors", format!("khoá anchor “{}” bị lặp", a.key));
            continue;
        }
        match check_anchor(input, a, true) {
            Ok(x) => anchors.push(x),
            Err(e) => drop("anchors", e),
        }
    }
    let anchor_keys: HashSet<&str> = anchors.iter().map(|a| a.key.as_str()).collect();

    let mut points = Vec::new();
    for (i, p) in raw.teaching_points.iter().enumerate() {
        let what = format!("teaching_points[{}]", i + 1);
        if points.len() >= MAX_POINTS {
            drop("teaching_points", format!("quá {MAX_POINTS} điểm giảng"));
            break;
        }
        let checked = (|| {
            let text = check_unit_text(&strip_english_notes(&p.text, &u), &what, (20, 220), 2)?;
            u.check_ids(&p.item_ids, (1, 6), &what)?;
            let mut anchor = p.anchor.as_deref().map(str::trim).filter(|k| !k.is_empty());
            if let Some(k) = anchor {
                if !anchor_keys.contains(k) {
                    return Err(format!("{what} dựa trên anchor “{k}” không còn"));
                }
            }
            // Câu ví dụ của điểm giảng phải có mọi mục của Unit mà điểm đó dạy (nhanxet 14/12/2026, mục
            // 3.2–3.3: điểm あまり dùng câu không có あまり, điểm 出かける dùng câu うちを出る). Không có thì
            // bỏ câu khỏi điểm giảng (điểm vẫn dùng); câu vẫn dùng ở chỗ khác của kế hoạch.
            if let Some(a) = anchor.and_then(|k| anchors.iter().find(|a| a.key == k)) {
                let missing: Vec<&str> = p
                    .item_ids
                    .iter()
                    .filter(|id| u.unit.contains(id) && !a.uses.contains(id))
                    .filter_map(|id| u.all.get(id).map(|x| x.1))
                    .collect();
                if !missing.is_empty() {
                    drop(
                        "teaching_points",
                        format!(
                            "{what}: câu “{}” không có mục mới {}, bỏ câu khỏi điểm giảng",
                            a.key,
                            missing.join(", ")
                        ),
                    );
                    anchor = None;
                }
            }
            // Chữa điểm yếu sai cách thì bỏ riêng phần “chữa”, điểm giảng vẫn dùng.
            let (addresses, address_err) = match p.addresses.as_deref().map(str::trim) {
                None | Some("") => (None, None),
                Some(k) => {
                    let a = anchor.and_then(|k| anchors.iter().find(|a| a.key == k));
                    match weakness_of(input, k)
                        .ok_or_else(|| format!("không có điểm yếu “{k}”"))
                        .and_then(|w| point_fits(w, &p.item_ids, a))
                    {
                        Ok(()) => (Some(k.to_string()), None),
                        Err(e) => (None, Some(format!("{what}: {e}"))),
                    }
                }
            };
            Ok::<_, String>((
                Point {
                    title: check_title(
                        p.title
                            .as_deref()
                            .map(|t| strip_english_notes(t, &u))
                            .as_deref(),
                    ),
                    text,
                    item_ids: p.item_ids.clone(),
                    anchor: anchor.map(str::to_string),
                    addresses,
                },
                address_err,
            ))
        })();
        match checked {
            Ok((x, address_err)) => {
                points.push(x);
                if let Some(e) = address_err {
                    drop("addresses", e);
                }
            }
            Err(e) => drop("teaching_points", e),
        }
    }

    let mut relations: Vec<Relation> = Vec::new();
    for r in &raw.relations {
        let what = format!("quan hệ {} {}→{}", r.kind, r.from, r.to);
        let checked = (|| {
            if relations.len() >= MAX_RELATIONS {
                return Err(format!("quá {MAX_RELATIONS} quan hệ"));
            }
            if !AI_RELATION_KINDS.contains(&r.kind.as_str()) {
                return Err(format!("{what}: loại quan hệ lạ"));
            }
            if r.from == r.to {
                return Err(format!("{what}: hai đầu trùng nhau"));
            }
            u.check_ids(&[r.from, r.to], (2, 2), &what)?;
            if r.kind == "grammatical_usage" {
                let grammar_ends = [r.from, r.to]
                    .iter()
                    .filter(|id| u.all[id].0 == "grammar")
                    .count();
                if grammar_ends != 1 {
                    return Err(format!(
                        "{what}: grammatical_usage nối một từ (hay chữ Hán) với đúng một mẫu ngữ pháp"
                    ));
                }
            }
            let dismissed = |kind: &str| {
                input
                    .dismissed
                    .iter()
                    .any(|d| same_pair((d.from, d.to, &d.kind), (r.from, r.to, kind)))
            };
            if dismissed(&r.kind) || dismissed("confusable") {
                return Err(format!("{what}: sếp đã gạt quan hệ này"));
            }
            if relations
                .iter()
                .any(|x| same_pair((x.from, x.to, &x.kind), (r.from, r.to, &r.kind)))
            {
                return Err(format!("{what}: bị lặp"));
            }
            if input
                .known_relations
                .iter()
                .any(|k| same_pair((k.from, k.to, &k.kind), (r.from, r.to, &r.kind)))
            {
                return Err(format!("{what}: đã có trong kho dùng chung"));
            }
            let note = r.note.trim().to_string();
            if !(8..=140).contains(&chars(&note)) {
                return Err(format!("{what}: ghi chú cần 8–140 ký tự"));
            }
            Ok(Relation {
                from: r.from,
                to: r.to,
                kind: r.kind.clone(),
                note,
            })
        })();
        match checked {
            Ok(x) => relations.push(x),
            Err(e) => drop("relations", e),
        }
    }

    let intro_order = match check_intro_order(input, &raw.intro_order) {
        Ok(o) => Some(o),
        Err(e) => {
            drop("intro_order", e);
            None
        }
    };

    let mut practice = Vec::new();
    for (i, s) in raw.practice.iter().enumerate() {
        let what = format!("practice[{}]", i + 1);
        let checked = (|| {
            if practice.len() >= MAX_PRACTICE {
                return Err(format!("quá {MAX_PRACTICE} bước luyện"));
            }
            if !PRACTICE_FORMS.contains(&s.form.as_str()) {
                return Err(format!(
                    "{what}: dạng bài “{}” không thuộc bộ dạng cố định",
                    s.form
                ));
            }
            let anchor = s.anchor.as_deref().map(str::trim).filter(|k| !k.is_empty());
            if let Some(k) = anchor {
                if !s.guided {
                    return Err(format!(
                        "{what}: bước kiểm độc lập không dùng lại câu anchor đã học (cần ngữ cảnh mới)"
                    ));
                }
                if !anchor_keys.contains(k) {
                    return Err(format!("{what}: dùng anchor “{k}” không còn"));
                }
            }
            let (addresses, address_err) = match s.addresses.as_deref().map(str::trim) {
                None | Some("") => (None, None),
                Some(k) => {
                    let a = anchor.and_then(|k| anchors.iter().find(|a| a.key == k));
                    match weakness_of(input, k)
                        .ok_or_else(|| format!("không có điểm yếu “{k}”"))
                        .and_then(|w| step_fits(w, &s.item_ids, &s.form, s.guided, a))
                    {
                        Ok(()) => (Some(k.to_string()), None),
                        Err(e) => (None, Some(format!("{what}: {e}"))),
                    }
                }
            };
            // Mục nền chỉ được luyện khi bước này chữa đúng điểm yếu của chính mục đó.
            let weak_item = addresses
                .as_deref()
                .and_then(|k| weakness_of(input, k))
                .map(|w| w.item_id);
            if s.item_ids
                .iter()
                .any(|id| !u.unit.contains(id) && Some(*id) != weak_item)
            {
                return Err(format!(
                    "{what}: chỉ luyện mục của Unit (mục nền chỉ khi chữa điểm yếu của nó)"
                ));
            }
            if s.item_ids.iter().any(|id| !u.all.contains_key(id)) {
                return Err(format!(
                    "{what}: trỏ tới mục không thuộc Unit hay kiến thức nền"
                ));
            }
            let n = s.item_ids.len();
            if !(1..=6).contains(&n) || s.item_ids.iter().collect::<HashSet<_>>().len() != n {
                return Err(format!("{what} cần 1–6 mục, không lặp"));
            }
            if s.form == "matching" && n < 2 {
                return Err(format!("{what}: ghép cặp cần ít nhất 2 mục"));
            }
            if s.form == "kana_input" && s.item_ids.iter().any(|id| u.all[id].0 != "word") {
                return Err(format!("{what}: kana_input chỉ dành cho từ"));
            }
            if s.form == "conjugation" && s.item_ids.iter().any(|id| u.all[id].0 == "kanji") {
                return Err(format!("{what}: conjugation không dành cho chữ Hán"));
            }
            Ok((
                Step {
                    item_ids: s.item_ids.clone(),
                    form: s.form.clone(),
                    guided: s.guided,
                    anchor: anchor.map(str::to_string),
                    evidence: if s.guided { "guided" } else { "independent" }.into(),
                    addresses,
                },
                address_err,
            ))
        })();
        match checked {
            Ok((x, address_err)) => {
                practice.push(x);
                if let Some(e) = address_err {
                    drop("addresses", e);
                }
            }
            Err(e) => drop("practice", e),
        }
    }

    let mut plan = UnitPlan {
        objective,
        teaching_points: points,
        relations,
        anchors,
        intro_order,
        practice,
        dropped,
    };
    drop_dependents(&mut plan);
    if plan.teaching_points.is_empty() {
        let why: Vec<String> = plan
            .dropped
            .iter()
            .filter(|d| d.field == "teaching_points")
            .map(|d| d.reason.clone())
            .collect();
        return Err(format!(
            "không còn điểm giảng nào dùng được{}",
            if why.is_empty() {
                String::new()
            } else {
                format!(": {}", why.join("; "))
            }
        ));
    }
    Ok(plan)
}

// ---------------------------------------------------------------------------------------------
// Lời nhắc

fn kind_vi(kind: &str) -> &str {
    match kind {
        "word" => "từ",
        "grammar" => "mẫu ngữ pháp",
        "kanji" => "chữ Hán",
        other => other,
    }
}

fn state_vi(state: &str) -> &str {
    match state {
        "accessed" => "đã tiếp cận",
        "recognised" => "nhận diện được",
        "recalled" => "tự nhớ được",
        "consolidated" => "đã củng cố",
        "weak" => "đang yếu",
        other => other,
    }
}

fn skill_vi(skill: &str) -> &str {
    match skill {
        "meaning" => "nghĩa",
        "reading" => "cách đọc",
        "recall" => "nhớ từ",
        "kanji" => "chữ Hán",
        "usage" => "dùng trong câu",
        other => other,
    }
}

fn item_line(
    id: i64,
    kind: &str,
    text: &str,
    reading: Option<&str>,
    meaning: Option<&str>,
) -> String {
    format!(
        "- {id} · {} · {text}{}{}",
        kind_vi(kind),
        reading.map(|r| format!(" · {r}")).unwrap_or_default(),
        meaning.map(|m| format!(" · {m}")).unwrap_or_default(),
    )
}

pub fn prompt(input: &UnitPlanInput) -> String {
    let mut out = String::new();
    out.push_str(
        "Bạn là Lingora Coach, người soạn kế hoạch dạy cho một người Việt đang học tiếng Nhật (gọi là “sếp”).\n\
Việc: soạn KẾ HOẠCH DẠY cho một Unit đã có sẵn. App đã chọn mục của Unit; bạn không thêm hay bớt mục, \
không đổi lịch ôn. Kế hoạch dùng chung cho bài giảng, luyện có hướng dẫn và bài đọc của Unit.\n\
Giá trị của kế hoạch nằm ở chỗ DÙNG mối liên hệ giữa các mục để dạy, không phải liệt kê “liên quan đến…”. \
Ví dụ tốt: dạy 見せる qua cặp 本を見る。(xem sách) → 友達に本を見せる。(cho bạn xem sách), nối với に chỉ người nhận.\n\
LUẬT BẮT BUỘC:\n\
- objective: một câu bắt đầu bằng “Sếp có thể”, 20–160 ký tự, năng lực kiểm được sau Unit; không chữ số, không hứa đỗ thi.\n\
- teaching_points: 1–4 điểm sếp cần hiểu nhờ nối các mục (20–220 ký tự, tối đa 2 câu, không chữ số). \
item_ids là các mục điểm đó nối với nhau (1–6 mã, có ít nhất một mục của Unit; được dùng mục kiến thức nền). \
anchor (tuỳ chọn) là khoá câu ví dụ minh hoạ điểm đó. title là tên ngắn 4–40 ký tự nói điều sếp \
học được, hiện làm đầu đề thẻ kết nối khi giới thiệu mục mới (ví dụ “Từ xem đến cho xem”).\n\
- anchors: 0–3 câu ví dụ xuyên suốt. ja 4–40 ký tự, kết thúc bằng 。; kana là cả câu viết bằng kana; vi là nghĩa \
tiếng Việt. uses là MỌI mục có mặt trong câu (chữ của mục phải xuất hiện, động từ chia được); focus (tối đa 2) là \
mục mà câu dạy đúng chức năng. Không ép mọi mục vào một câu: tối đa 5 mục mỗi câu, mục không hợp ngữ cảnh thì \
để ngoài anchor. Mẫu cùng chữ nhưng khác chức năng (に chỉ đích đến và に chỉ người nhận) là hai mục khác \
nhau: chỉ ghi đúng mã của chức năng mà câu dùng.\n\
- Câu ví dụ phục vụ KIẾN THỨC MỚI: anchor của một điểm giảng phải chứa mọi mục của Unit mà điểm đó dạy \
(dạy あまり thì câu phải có あまり, ở đúng cách dùng đang học: あまり + phủ định). Câu chỉ có mục nền không \
minh hoạ được mục mới; muốn đối chiếu thì viết câu có cả hai (時々映画を見ます。 ↔ あまり映画を見ません。 là \
hai anchor). Code bỏ câu khỏi điểm giảng nếu thiếu mục của Unit.\n\
- Chữ Hán: nối chữ với TỪ CHỨA CHÍNH CHỮ ĐÓ mà sếp đã học hoặc có trong Unit (以 qua 以上, 以下), nhất là từ \
sếp đang yếu cách đọc. Không nối chữ Hán theo chuỗi nghĩa (長 → 長い → 以). Không có từ như vậy thì để chữ \
Hán ngoài điểm giảng.\n\
- Không phải càng nhiều mối liên hệ càng tốt: chỉ giữ quan hệ thật sự giúp hiểu hay nhớ mục mới.\n\
- Trong mọi chữ tiếng Việt (objective, title, text, note), gọi mẫu bằng phần tiếng Nhật (〜に, 〜と), KHÔNG chép \
ghi chú tiếng Anh trong ngoặc của mã mẫu (frequency, with, destination…).\n\
- Chỉ dùng chữ Hán sếp đã biết hoặc có trong Unit; mục nền “đang yếu cách đọc” thì đừng mặc định sếp đọc được.\n\
- Từ hỗ trợ: ngoài mục của Unit và kiến thức nền, câu ngắn (tới 20 ký tự) dùng tối đa 1 từ sếp chưa học, câu \
dài hơn tối đa 2; chọn từ thông dụng, dễ đoán nghĩa. App tự chú thích cách đọc và nghĩa của từ hỗ trợ; câu \
vượt giới hạn bị bỏ khỏi điểm giảng. Không dùng mẫu ngữ pháp sếp chưa học nếu không cần.\n\
- relations: 0–8 quan hệ phục vụ Unit, kind thuộc: grammatical_usage (một từ đi với một MẪU NGỮ PHÁP trong danh sách; \
hai từ thường thì không phải loại này), \
contrastive_usage (hai mục dùng đối lập, như 見る và 見せる), similar_meaning, opposite_meaning, same_context, \
confusable. Mỗi quan hệ phải được dùng: hai đầu cùng nằm trong một anchor hoặc một điểm giảng. note 8–140 ký tự \
nói quan hệ được dùng để dạy thế nào. Không lặp lại quan hệ đã có trong kho.\n\
- intro_order: mọi mã của Unit, mỗi mã một lần, theo thứ tự trình bày dễ hiểu nhất; mục cần biết trước phải đứng trước.\n\
- practice: 0–8 bước. form thuộc choice, cloze, matching, ordering, kana_input (tự gõ cách đọc, chỉ cho từ), \
conjugation (chia thể). item_ids chỉ gồm mục của Unit, trừ bước chữa điểm yếu của một mục nền (khi đó \
được luyện chính mục nền đó). guided=true là luyện có gợi ý (được dùng anchor); guided=false là kiểm độc \
lập: KHÔNG dùng lại câu anchor, cần ngữ cảnh mới. Nên có cả hai loại.\n\
- Điểm yếu (nếu có danh sách bên dưới): đừng chỉ nhắc “ôn lại”, mà đổi HOẠT ĐỘNG theo bảng điểm yếu → hoạt \
động. Điểm giảng hay bước luyện chữa một điểm yếu thì ghi addresses là khoá của nó (w1…) và phải đúng \
hoạt động tương ứng; điểm yếu không liên quan tới Unit thì bỏ qua, đừng ép.\n\
- Mọi chữ tiếng Việt viết có dấu, giọng ngắn gọn, không biểu tượng cảm xúc. Trong objective và \
teaching_points, nói về bạn bè (友達) thì viết “bạn bè”: chữ “bạn” đứng riêng bị coi là gọi người học.\n",
    );
    out.push_str(&format!(
        "\nMục tiêu học: {}.\nUnit: {}\nNăng lực đầu ra đã định: {}\nVì sao học cùng nhau: {}\n",
        input.goal, input.title, input.can_do, input.why
    ));
    out.push_str("\nMục của Unit (mã · loại · chữ · cách đọc · nghĩa), theo thứ tự lộ trình:\n");
    for it in &input.items {
        out.push_str(&item_line(
            it.id,
            &it.kind,
            &it.text,
            it.reading.as_deref(),
            it.meaning.as_deref(),
        ));
        out.push('\n');
    }
    if input.prior.is_empty() {
        out.push_str("\nKiến thức nền liên quan: chưa có (sếp chưa học mục nào liên quan).\n");
    } else {
        out.push_str(
            "\nKiến thức nền liên quan (sếp đã gặp; trạng thái theo kỹ năng do app tính, không phải đoán):\n",
        );
        for p in &input.prior {
            let mut line = item_line(
                p.id,
                &p.kind,
                &p.text,
                p.reading.as_deref(),
                p.meaning.as_deref(),
            );
            let states: Vec<String> = p
                .skills
                .iter()
                .map(|(k, v)| format!("{} {}", skill_vi(k), state_vi(v)))
                .collect();
            if p.known_before {
                line.push_str(" · đã biết từ trước");
            }
            if !states.is_empty() {
                line.push_str(&format!(" · {}", states.join(", ")));
            }
            out.push_str(&line);
            out.push('\n');
        }
    }
    if !input.known_relations.is_empty() {
        out.push_str("\nQuan hệ đã có trong kho (dùng được, không cần khai lại):\n");
        for r in &input.known_relations {
            out.push_str(&format!("- {} → {} · {}\n", r.from, r.to, r.kind));
        }
    }
    if !input.prereqs.is_empty() {
        out.push_str("\nCần biết trước (mục trước → mục sau):\n");
        for (a, b) in &input.prereqs {
            out.push_str(&format!("- {a} → {b}\n"));
        }
    }
    if !input.weaknesses.is_empty() {
        out.push_str("\nBảng điểm yếu → hoạt động:\n");
        for (_, label, activity) in WEAKNESS_KINDS {
            out.push_str(&format!("- {label} → {activity}\n"));
        }
        out.push_str("\nĐiểm yếu đang có (app đo, không phải đoán):\n");
        for w in &input.weaknesses {
            let other = w
                .other_id
                .map(|o| format!(" với mục {o}"))
                .unwrap_or_default();
            out.push_str(&format!(
                "- {} · mục {} · {}{other} · {}\n",
                w.key,
                w.item_id,
                weakness_label(&w.kind),
                w.basis
            ));
        }
    }
    if !input.dismissed.is_empty() {
        out.push_str("\nQuan hệ sếp đã gạt (không dùng):\n");
        for r in &input.dismissed {
            out.push_str(&format!("- {} ↔ {} · {}\n", r.from, r.to, r.kind));
        }
    }
    out.push_str(
        "\nKhuôn JSON (đúng các trường này, không thêm):\n\
{\n\
  \"objective\": \"Sếp có thể …\",\n\
  \"teaching_points\": [{\"title\": \"…\", \"text\": \"…\", \"item_ids\": [mã, …], \"anchor\": \"a1\", \"addresses\": \"w1\"}],\n\
  \"relations\": [{\"from\": mã, \"to\": mã, \"kind\": \"grammatical_usage\", \"note\": \"…\"}],\n\
  \"anchors\": [{\"key\": \"a1\", \"ja\": \"…。\", \"kana\": \"…。\", \"vi\": \"…\", \"uses\": [mã, …], \"focus\": [mã]}],\n\
  \"intro_order\": [mã, …],\n\
  \"practice\": [{\"item_ids\": [mã, …], \"form\": \"cloze\", \"guided\": true, \"anchor\": \"a1\", \"addresses\": \"w2\"}]\n\
}\n\
title, anchor và addresses là tuỳ chọn. Chỉ trả JSON.\n",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(id: i64, kind: &str, text: &str, reading: Option<&str>) -> PlanItemIn {
        PlanItemIn {
            id,
            kind: kind.into(),
            text: text.into(),
            reading: reading.map(str::to_string),
            meaning: None,
            level: Some(5),
        }
    }

    /// Unit “Đồ vật và hành động”: 本, 見せる, に chỉ người nhận, に chỉ đích đến, 出す; nền: 見る, 友達.
    fn input() -> UnitPlanInput {
        UnitPlanInput {
            goal_id: 1,
            goal: "JLPT N5".into(),
            unit_key: "1:abc".into(),
            title: "Đồ vật và hành động".into(),
            can_do: "Sếp có thể nói mình cho ai xem hay đưa ai đồ vật gì.".into(),
            why: "Các từ chỉ đồ vật đi cùng động từ trao nhận và trợ từ に.".into(),
            items: vec![
                item(10, "word", "本", Some("ほん")),
                item(11, "word", "見せる", Some("みせる")),
                item(12, "grammar", "〜に（indirect object）", None),
                item(13, "grammar", "〜に（destination）", None),
                item(14, "word", "出す", Some("だす")),
            ],
            prior: vec![
                PriorItemIn {
                    id: 20,
                    kind: "word".into(),
                    text: "見る".into(),
                    reading: Some("みる".into()),
                    meaning: Some("xem".into()),
                    skills: BTreeMap::from([("meaning".into(), "consolidated".into())]),
                    known_before: false,
                },
                PriorItemIn {
                    id: 21,
                    kind: "word".into(),
                    text: "友達".into(),
                    reading: Some("ともだち".into()),
                    meaning: Some("bạn".into()),
                    skills: BTreeMap::from([("reading".into(), "weak".into())]),
                    known_before: false,
                },
            ],
            known_relations: vec![],
            prereqs: vec![(12, 11)],
            dismissed: vec![KnownRelation {
                from: 10,
                to: 14,
                kind: "same_context".into(),
            }],
            weaknesses: vec![
                WeaknessIn {
                    key: "w1".into(),
                    item_id: 21,
                    kind: "reading".into(),
                    other_id: None,
                    basis: "đang có lỗ hổng chưa khắc phục".into(),
                },
                WeaknessIn {
                    key: "w2".into(),
                    item_id: 12,
                    kind: "confusion".into(),
                    other_id: Some(13),
                    basis: "sếp từng nhầm hai mục này".into(),
                },
            ],
        }
    }

    fn good() -> Value {
        json!({
            "objective": "Sếp có thể nói mình cho bạn bè xem đồ vật gì bằng một câu ngắn.",
            "teaching_points": [
                {"text": "見る là tự mình xem; 見せる là cho người khác xem, người nhận đứng trước に.",
                 "item_ids": [20, 11, 12], "anchor": "a1"},
                {"text": "に sau tên nơi chốn với động từ di chuyển chỉ nơi mình đến.",
                 "item_ids": [13]}
            ],
            "relations": [
                {"from": 11, "to": 12, "kind": "grammatical_usage", "note": "見せる cần に đánh dấu người được xem."},
                {"from": 20, "to": 11, "kind": "contrastive_usage", "note": "Đặt 見る cạnh 見せる để thấy hướng hành động."}
            ],
            "anchors": [
                {"key": "a1", "ja": "友達に本を見せます。", "kana": "ともだちにほんをみせます。",
                 "vi": "Tôi cho bạn xem sách.", "uses": [21, 12, 10, 11], "focus": [12]}
            ],
            "intro_order": [10, 12, 11, 13, 14],
            "practice": [
                {"item_ids": [11, 12], "form": "cloze", "guided": true, "anchor": "a1"},
                {"item_ids": [11, 12], "form": "ordering", "guided": false}
            ]
        })
    }

    #[test]
    fn weaknesses_must_be_addressed_with_the_matching_activity() {
        let mut v = good();
        v["teaching_points"][0]["title"] = json!("Từ xem đến cho xem");
        // Nhầm に người nhận với に đích đến: điểm giảng đối chiếu nêu cả hai thì đúng hoạt động.
        v["teaching_points"].as_array_mut().unwrap().push(json!({
            "text": "に sau người là người nhận; に sau nơi chốn với động từ di chuyển là nơi đến.",
            "item_ids": [12, 13], "addresses": "w2"
        }));
        // Quên cách đọc 友達 (mục nền): bước tự gõ kana luyện chính mục đó.
        v["practice"].as_array_mut().unwrap().push(json!(
            {"item_ids": [21], "form": "kana_input", "guided": true, "addresses": "w1"}
        ));
        let p = validate(&input(), v.clone()).unwrap();
        assert!(p.dropped.is_empty(), "{:#?}", p.dropped);
        assert_eq!(
            p.teaching_points[0].title.as_deref(),
            Some("Từ xem đến cho xem")
        );
        assert_eq!(p.teaching_points[2].addresses.as_deref(), Some("w2"));
        assert_eq!(p.practice[2].addresses.as_deref(), Some("w1"));

        // Chữa quên cách đọc bằng bước chọn đáp án là sai hoạt động: bước bị bỏ (mục nền không còn
        // được luyện vì phần “chữa” không hợp lệ).
        let mut wrong = v.clone();
        wrong["practice"][2]["form"] = json!("choice");
        let p = validate(&input(), wrong).unwrap();
        assert_eq!(p.practice.len(), 2);
        assert!(
            p.dropped.iter().any(|d| d.field == "practice"),
            "{:#?}",
            p.dropped
        );
        // Điểm giảng chữa nhầm hai mục mà chỉ nêu một mục: giữ điểm giảng, bỏ phần “chữa”.
        let mut half = v.clone();
        half["teaching_points"][2]["item_ids"] = json!([12]);
        let p = validate(&input(), half).unwrap();
        assert_eq!(p.teaching_points.len(), 3);
        assert!(p.teaching_points[2].addresses.is_none());
        assert!(
            p.dropped
                .iter()
                .any(|d| d.field == "addresses" && d.reason.contains("Nhầm hai mục")),
            "{:#?}",
            p.dropped
        );
        // Khoá không có thì bỏ phần “chữa”; tên quá dài thì bỏ tên.
        let mut bad = v;
        bad["teaching_points"][1]["addresses"] = json!("w9");
        bad["teaching_points"][0]["title"] = json!("x".repeat(60));
        let p = validate(&input(), bad).unwrap();
        assert!(p.teaching_points[0].title.is_none());
        assert!(p.teaching_points[1].addresses.is_none());
        // kana_input chỉ dành cho từ.
        let mut g = good();
        g["practice"].as_array_mut().unwrap().push(json!(
            {"item_ids": [12], "form": "kana_input", "guided": true}
        ));
        let p = validate(&input(), g).unwrap();
        assert!(p.dropped.iter().any(|d| d.reason.contains("kana_input")));
    }

    #[test]
    fn the_prompt_maps_weaknesses_to_activities() {
        let text = prompt(&input());
        assert!(
            text.contains("Quên cách đọc → cho xem cách đọc trong câu"),
            "{text}"
        );
        assert!(
            text.contains("w2 · mục 12 · Nhầm hai mục với mục 13"),
            "{text}"
        );
        let mut none = input();
        none.weaknesses.clear();
        assert!(!prompt(&none).contains("Bảng điểm yếu"));
    }

    #[test]
    fn a_good_plan_passes_whole() {
        let p = validate(&input(), good()).unwrap();
        assert!(p.dropped.is_empty(), "{:#?}", p.dropped);
        assert_eq!(p.anchors.len(), 1);
        assert!(p.anchors[0].ai_filled);
        assert_eq!(p.relations.len(), 2);
        assert_eq!(p.practice[0].evidence, "guided");
        assert_eq!(p.practice[1].evidence, "independent");
        assert_eq!(p.intro_order.as_deref(), Some(&[10, 12, 11, 13, 14][..]));
    }

    /// Nhanxet 14/12/2026, mục 3.2: câu ví dụ của điểm giảng phải có mục mới mà điểm đó dạy. Thiếu thì
    /// bỏ câu khỏi điểm giảng (điểm vẫn dùng); câu vẫn ở lại kế hoạch cho chỗ khác.
    #[test]
    fn a_point_sentence_without_its_new_item_is_detached() {
        let mut v = good();
        // Điểm giảng nối thêm 出す (mục của Unit) nhưng câu a1 không có 出す.
        v["teaching_points"][0]["item_ids"] = json!([20, 11, 12, 14]);
        let p = validate(&input(), v).unwrap();
        assert_eq!(p.teaching_points[0].anchor, None);
        assert_eq!(p.anchors.len(), 1, "câu vẫn ở lại kế hoạch");
        assert!(
            p.dropped
                .iter()
                .any(|d| d.reason.contains("không có mục mới 出す")),
            "{:#?}",
            p.dropped
        );
    }

    /// Lời tiếng Việt không chép ghi chú tiếng Anh của mã mẫu (〜に（indirect object）→ 〜に).
    #[test]
    fn english_notes_of_pattern_keys_are_stripped_from_vietnamese_text() {
        let mut v = good();
        v["teaching_points"][0]["text"] =
            json!("見る là tự mình xem; 見せる cần 〜に（indirect object） trước người được xem.");
        v["teaching_points"][0]["title"] = json!("Cho xem với 〜に（indirect object）");
        let p = validate(&input(), v).unwrap();
        assert_eq!(
            p.teaching_points[0].text,
            "見る là tự mình xem; 見せる cần 〜に trước người được xem."
        );
        assert_eq!(
            p.teaching_points[0].title.as_deref(),
            Some("Cho xem với 〜に")
        );
    }

    #[test]
    fn shape_errors_are_rejected_for_a_retry() {
        let mut v = good();
        v["extra"] = json!(1);
        assert!(validate(&input(), v).is_err());
        let mut v = good();
        v.as_object_mut().unwrap().remove("teaching_points");
        assert!(validate(&input(), v).is_err());
    }

    #[test]
    fn a_bad_anchor_takes_its_dependents_with_it() {
        let mut v = good();
        // Câu khai dùng 見せる nhưng không có 見せる.
        v["anchors"][0]["ja"] = json!("友達に本をあげます。");
        let p = validate(&input(), v).unwrap();
        assert!(p.anchors.is_empty());
        // Điểm giảng và bước luyện dựa trên a1 bị bỏ; quan hệ chỉ còn được dùng nếu điểm giảng khác
        // chứa đủ hai đầu.
        assert_eq!(p.teaching_points.len(), 1);
        assert!(p.practice.iter().all(|s| s.anchor.is_none()));
        assert!(p.relations.is_empty());
        assert!(p.dropped.iter().any(|d| d.field == "anchors"));
        assert!(p.dropped.iter().any(|d| d.field == "practice"));
        assert!(p.dropped.iter().any(|d| d.field == "relations"));
    }

    #[test]
    fn function_is_checked_for_ni_and_he() {
        // に chỉ người nhận trong câu đi lại: sai chức năng.
        assert!(function_mismatch("〜に（indirect object）", "学校に行きます。").is_some());
        // に chỉ đích đến mà câu không có động từ di chuyển.
        assert!(function_mismatch("〜に（destination）", "友達に本を見せます。").is_some());
        assert!(function_mismatch("〜に（destination）", "学校に行きます。").is_none());
        assert!(function_mismatch("〜に（indirect object）", "友達に本を見せます。").is_none());
        // Mẫu khác: chưa có luật.
        assert!(function_mismatch("〜を", "本を見ます。").is_none());

        let mut v = good();
        v["anchors"][0]["focus"] = json!([13]);
        v["anchors"][0]["uses"] = json!([21, 13, 10, 11]);
        let p = validate(&input(), v).unwrap();
        assert!(
            p.anchors.is_empty(),
            "に chỉ đích đến không hợp câu trao đồ"
        );
    }

    #[test]
    fn appearance_follows_conjugation_and_reading() {
        assert!(appears(
            "word",
            "見せる",
            Some("みせる"),
            "友達に本を見せます。"
        ));
        assert!(appears(
            "word",
            "見せる",
            Some("みせる"),
            "ともだちにほんをみせます。"
        ));
        assert!(appears("word", "勉強する", None, "毎日勉強します。"));
        assert!(appears("word", "来る", None, "友達が来ました。"));
        assert!(appears(
            "grammar",
            "〜てください（request）",
            None,
            "見せてください。"
        ));
        assert!(!appears("word", "出す", Some("だす"), "本を見せます。"));
        // Gốc chỉ một chữ kana (ある → あ) không đủ để coi là có mặt.
        assert!(!appears("word", "ある", None, "あそこです。"));
    }

    #[test]
    fn relations_must_be_allowed_used_and_not_dismissed() {
        let mut v = good();
        v["relations"] = json!([
            {"from": 10, "to": 14, "kind": "same_context", "note": "Cả hai là việc với đồ vật."},
            {"from": 10, "to": 11, "kind": "is_a", "note": "Loại quan hệ không có."},
            {"from": 11, "to": 12, "kind": "grammatical_usage", "note": "見せる cần に chỉ người nhận."},
            {"from": 11, "to": 99, "kind": "same_context", "note": "Trỏ tới mục ngoài Unit."},
            {"from": 10, "to": 11, "kind": "grammatical_usage", "note": "Hai từ thường, không có mẫu ngữ pháp."}
        ]);
        let p = validate(&input(), v).unwrap();
        assert_eq!(p.relations.len(), 1);
        assert_eq!(p.relations[0].kind, "grammatical_usage");
        assert_eq!(
            p.dropped.iter().filter(|d| d.field == "relations").count(),
            4
        );
    }

    #[test]
    fn intro_order_keeps_prerequisites_and_scope() {
        let mut v = good();
        v["intro_order"] = json!([11, 12, 10, 13, 14]);
        let p = validate(&input(), v).unwrap();
        assert!(p.intro_order.is_none());
        let mut v = good();
        v["intro_order"] = json!([10, 12, 11, 13]);
        assert!(validate(&input(), v).unwrap().intro_order.is_none());
    }

    #[test]
    fn independent_checks_do_not_reuse_the_anchor() {
        let mut v = good();
        v["practice"][1]["anchor"] = json!("a1");
        let p = validate(&input(), v).unwrap();
        assert_eq!(p.practice.len(), 1);
        assert!(p.practice[0].guided);
        let mut v = good();
        v["practice"][0]["item_ids"] = json!([20]);
        let p = validate(&input(), v).unwrap();
        assert!(p.practice.iter().all(|s| !s.item_ids.contains(&20)));
    }

    #[test]
    fn without_teaching_points_the_plan_is_rejected() {
        let mut v = good();
        v["teaching_points"] = json!([{"text": "Ngắn.", "item_ids": [10]}]);
        assert!(validate(&input(), v).is_err());
    }

    #[test]
    fn objective_falls_back_when_it_breaks_the_rules() {
        let mut v = good();
        v["objective"] = json!("Sếp sẽ đỗ N5 chắc chắn sau 3 ngày học Unit này.");
        let p = validate(&input(), v).unwrap();
        assert!(p.objective.is_none());
        assert!(p.dropped.iter().any(|d| d.field == "objective"));
    }

    #[test]
    fn prompt_carries_prior_states_and_rules() {
        let p = prompt(&input());
        assert!(p.contains("友達"));
        assert!(p.contains("cách đọc đang yếu"));
        assert!(p.contains("nghĩa đã củng cố"));
        assert!(p.contains("grammatical_usage"));
        assert!(p.contains("10 ↔ 14 · same_context"));
    }
}
