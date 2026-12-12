//! Bài giảng có cấu trúc cho một mẫu ngữ pháp (`grammar_lesson` v1, Grammar Studio).
//!
//! AI chọn MỘT cách dạy (Pedagogy Skill trong `science/methods.json`) theo bản chất của mẫu, rồi
//! chọn 3–6 khối trong bộ 9 khối cố định ([`BLOCK_TYPES`]) và điền dữ liệu theo khuôn. Giao diện tự
//! dựng từng khối; AI không viết đoạn văn dài: mỗi trường có giới hạn ký tự riêng.
//!
//! Phần kiểm ở đây không cần CSDL: khối lạ, khối lặp, thiếu khối chính của cách dạy, câu ví dụ không
//! chứa mẫu, mẫu so sánh không có trong kho (ngoài danh sách gửi đi), sơ đồ hướng trỏ tới nút không
//! có… đều bị từ chối và cả bài bị bỏ. Phương pháp khoa học hiện bên bài giảng do code suy từ khối
//! ([`crate::coach::methods::lesson_methods`]), không theo lời AI khai.

use super::knowledge_check;
use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::prompt::{candidate_lines, level_text, RULES};
use crate::coach::methods;
use crate::content::grammar::{core_of, Candidate, GROUPS};

/// Bộ khối cố định. Thêm khối mới phải thêm khuôn, phần kiểm ở đây và phần dựng ở giao diện.
pub const BLOCK_TYPES: [&str; 9] = [
    "core",
    "formula",
    "examples",
    "comparison",
    "pitfall",
    "direction",
    "timeline",
    "logic",
    "conjugation",
];
pub const MIN_BLOCKS: usize = 3;
pub const MAX_BLOCKS: usize = 6;
pub const MAX_GROUPS: usize = 3;
pub const MAX_RELATED_IDS: usize = 5;
pub const MAX_EXTENSION_IDS: usize = 3;
/// Số mẫu gần nghĩa hoặc cùng cấp gửi kèm để AI chọn so sánh, liên quan, mở rộng.
pub const LESSON_CANDIDATES: usize = 24;
/// Vai trong khối «logic».
pub const LOGIC_ROLES: [&str; 4] = ["condition", "cause", "result", "contrast"];

const MAX_OBJECTIVE: usize = 80;
const MAX_CORE: usize = 120;
const MAX_PART: usize = 32;
/// Số phần tối đa của một dòng công thức (mẫu gồm nhiều động từ như あげる・くれる・もらう cần nhiều phần).
const MAX_FORMULA_PARTS: usize = 8;
const MAX_FORMULA_MEANING: usize = 60;
const MAX_JA: usize = 60;
const MAX_VI: usize = 100;
const MAX_USE: usize = 60;
const MAX_ROLE: usize = 30;
const MAX_NOTE: usize = 140;
const MAX_SHORT: usize = 40;

/// Đầu vào soạn bài giảng cho một mẫu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LessonInput {
    pub item_id: i64,
    pub pattern: String,
    pub level: Option<i64>,
    pub meaning_en: String,
    #[serde(default)]
    pub meaning_vi: String,
    #[serde(default)]
    pub formation: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub example_ja: String,
    #[serde(default)]
    pub example_en: String,
    /// Giải thích tiếng Việt đã có (bản dự phòng; sếp có thể đã sửa tay): giữ đúng ý.
    #[serde(default)]
    pub explanation_vi: String,
    /// Mẫu trong kho được chọn để so sánh, liên quan, mở rộng (chỉ id trong danh sách này).
    pub candidates: Vec<Candidate>,
    /// Cách giảng khác: cách dạy trước đó (không được dùng lại) và lý do đổi.
    #[serde(default)]
    pub avoid_skill: Option<String>,
    #[serde(default)]
    pub avoid_reason_vi: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormulaRow {
    pub parts: Vec<String>,
    #[serde(default)]
    pub meaning_vi: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub text: String,
    pub role_vi: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Example {
    pub ja: String,
    pub vi: String,
    #[serde(default)]
    pub use_vi: Option<String>,
    #[serde(default)]
    pub parts: Option<Vec<Part>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompareItem {
    pub pattern_id: i64,
    /// Chữ của mẫu: code điền từ kho sau khi kiểm (AI không cần gửi).
    #[serde(default)]
    pub pattern: Option<String>,
    pub use_vi: String,
    #[serde(default)]
    pub example_ja: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: String,
    pub label_vi: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Arrow {
    pub from: String,
    pub to: String,
    pub label_ja: String,
    #[serde(default)]
    pub note_vi: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub label_vi: String,
    #[serde(default)]
    pub ja: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub role: String,
    pub text_vi: String,
    #[serde(default)]
    pub ja: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConjRow {
    pub group_vi: String,
    pub base: String,
    pub form: String,
    pub rule_vi: String,
}

/// Một khối bài giảng, theo loại.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Block {
    /// Ý cốt lõi, một câu.
    Core { text_vi: String },
    /// Công thức ghép, 1–3 dòng.
    Formula { rows: Vec<FormulaRow> },
    /// 2–4 ví dụ, mỗi ví dụ một trường hợp dùng; có thể tách thành phần câu.
    Examples { items: Vec<Example> },
    /// So sánh với mẫu gần nghĩa trong kho (có cả mẫu này).
    Comparison {
        items: Vec<CompareItem>,
        point_vi: String,
    },
    /// Một lỗi dễ mắc.
    Pitfall {
        wrong_ja: String,
        right_ja: String,
        why_vi: String,
    },
    /// Sơ đồ hướng: ai trao cho ai, theo góc nhìn của ai.
    Direction {
        nodes: Vec<Node>,
        arrows: Vec<Arrow>,
        viewpoint_vi: String,
    },
    /// Dòng thời gian.
    Timeline {
        events: Vec<Event>,
        #[serde(default)]
        now_index: Option<usize>,
        note_vi: String,
    },
    /// Sơ đồ logic: điều kiện/nguyên nhân → kết quả.
    Logic {
        steps: Vec<Step>,
        #[serde(default)]
        note_vi: Option<String>,
    },
    /// Bảng chia thể theo nhóm động từ.
    Conjugation { form_vi: String, rows: Vec<ConjRow> },
}

impl Block {
    pub fn type_name(&self) -> &'static str {
        match self {
            Block::Core { .. } => "core",
            Block::Formula { .. } => "formula",
            Block::Examples { .. } => "examples",
            Block::Comparison { .. } => "comparison",
            Block::Pitfall { .. } => "pitfall",
            Block::Direction { .. } => "direction",
            Block::Timeline { .. } => "timeline",
            Block::Logic { .. } => "logic",
            Block::Conjugation { .. } => "conjugation",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLesson {
    skill: String,
    objective_vi: String,
    groups: Vec<String>,
    blocks: Vec<Block>,
    #[serde(default)]
    related_ids: Vec<i64>,
    #[serde(default)]
    extension_ids: Vec<i64>,
}

/// Bài giảng đã kiểm (cũng là JSON lưu ở trường `lesson`/`lesson_alt`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lesson {
    pub skill: String,
    pub objective_vi: String,
    pub groups: Vec<String>,
    pub blocks: Vec<Block>,
    #[serde(default)]
    pub related_ids: Vec<i64>,
    #[serde(default)]
    pub extension_ids: Vec<i64>,
}

impl Lesson {
    pub fn block_types(&self) -> Vec<&'static str> {
        self.blocks.iter().map(Block::type_name).collect()
    }
}

fn chars(s: &str) -> usize {
    s.chars().count()
}

/// Cắt khoảng trắng; rỗng hoặc dài quá `max` ký tự là lỗi.
fn text(s: &mut String, what: &str, max: usize) -> Result<(), String> {
    let t = s.trim();
    if t.is_empty() {
        return Err(format!("{what} rỗng"));
    }
    if chars(t) > max {
        return Err(format!("{what} dài quá {max} ký tự"));
    }
    *s = t.to_string();
    Ok(())
}

/// Như [`text`] cho trường không bắt buộc: chuỗi rỗng thành `None`.
fn opt_text(s: &mut Option<String>, what: &str, max: usize) -> Result<(), String> {
    if let Some(v) = s {
        if v.trim().is_empty() {
            *s = None;
        } else {
            text(v, what, max)?;
        }
    }
    Ok(())
}

fn count(n: usize, lo: usize, hi: usize, what: &str) -> Result<(), String> {
    if n < lo || n > hi {
        return Err(format!("{what} cần {lo}–{hi} mục, có {n}"));
    }
    Ok(())
}

/// Các dạng chấp nhận của mẫu trong câu ví dụ: phần lõi (bỏ «〜», ghi chú trong ngoặc), tách theo
/// «/», «・», «、» nếu mẫu ghi nhiều dạng. Đuôi mẫu hay bị chia trong câu nên lõi từ 3 ký tự chấp
/// nhận cả khi bỏ ký tự cuối (てあげる → てあげた), lõi từ 6 ký tự chấp nhận khi bỏ ba ký tự cuối
/// (わけにはいかない → わけにはいきません). Mẫu mở đầu bằng て/た nhận cả で/だ do biến âm
/// (読んであげる, 飲んだら). Mẫu là tên một thể («て形», «ない形») thì tìm phần kana trước «形»;
/// tên thể không có kana («辞書形») thì không kiểm được bằng chuỗi, coi như có.
pub fn pattern_needles(pattern: &str) -> Vec<String> {
    let core = core_of(pattern);
    let mut out = Vec::new();
    for alt in core.split(['/', '・', '、', '／']) {
        let alt = alt.trim().trim_start_matches(['〜', '～', '~']).trim();
        let mut alt = core_of(alt);
        if let Some(form) = alt.strip_suffix('形') {
            if form.is_empty() || !form.chars().all(is_hiragana) {
                continue;
            }
            alt = form.to_string();
        }
        if alt.is_empty() {
            continue;
        }
        let cs: Vec<char> = alt.chars().collect();
        let mut forms = vec![alt.clone()];
        if cs.len() >= 3 {
            forms.push(cs[..cs.len() - 1].iter().collect());
        }
        if cs.len() >= 6 {
            forms.push(cs[..cs.len() - 3].iter().collect());
        }
        forms.extend(inflected(&cs));
        for f in forms {
            if let Some(voiced) = voiced_start(&f) {
                out.push(voiced);
            }
            out.push(f);
        }
    }
    out
}

/// Dạng chia của đuôi mẫu: thân + kana của hàng biến đổi (たい → たく, たか; ている → ていま;
/// そうだ → そうな, そうで). Cần cho mẫu ngắn, nơi bỏ ký tự cuối sẽ còn quá ít để kiểm.
fn inflected(cs: &[char]) -> Vec<String> {
    let Some((last, stem)) = cs.split_last() else {
        return Vec::new();
    };
    if stem.is_empty() {
        return Vec::new();
    }
    let row: &[char] = match last {
        'い' => &['く', 'か', 'け', 'さ', 'そ'],
        'る' => &['ら', 'り', 'れ', 'ろ', 'っ', 'て', 'た', 'ま', 'な', 'よ'],
        'だ' => &['な', 'で', 'じ', 'っ'],
        'く' => &['き', 'か', 'け', 'こ', 'い'],
        'ぐ' => &['ぎ', 'が', 'げ', 'ご', 'い'],
        'す' => &['し', 'さ', 'せ', 'そ'],
        'つ' => &['ち', 'た', 'て', 'と', 'っ'],
        'ぬ' => &['に', 'な', 'ね', 'の', 'ん'],
        'ぶ' => &['び', 'ば', 'べ', 'ぼ', 'ん'],
        'む' => &['み', 'ま', 'め', 'も', 'ん'],
        'う' => &['い', 'わ', 'え', 'お', 'っ'],
        _ => &[],
    };
    let stem: String = stem.iter().collect();
    row.iter().map(|k| format!("{stem}{k}")).collect()
}

fn is_hiragana(c: char) -> bool {
    ('\u{3041}'..='\u{309F}').contains(&c)
}

/// て… → で…, た… → だ… (biến âm sau ん, ぐ, ぶ, む); khác thì `None`.
fn voiced_start(s: &str) -> Option<String> {
    let mut cs = s.chars();
    let v = match cs.next()? {
        'て' => 'で',
        'た' => 'だ',
        _ => return None,
    };
    Some(std::iter::once(v).chain(cs).collect())
}

/// Câu `ja` có chứa mẫu (một trong các dạng chấp nhận) không. Mẫu không có phần lõi thì coi như có.
pub fn contains_pattern(ja: &str, pattern: &str) -> bool {
    let needles = pattern_needles(pattern);
    needles.is_empty() || needles.iter().any(|n| ja.contains(n.as_str()))
}

/// Bỏ dấu câu và khoảng trắng để so câu ghép từ các thành phần với câu gốc: model hay bỏ «、», «。».
fn without_punct(s: &str) -> String {
    s.chars()
        .filter(|c| {
            !c.is_whitespace()
                && !matches!(
                    c,
                    '。' | '、'
                        | '，'
                        | ','
                        | '．'
                        | '.'
                        | '！'
                        | '？'
                        | '!'
                        | '?'
                        | '「'
                        | '」'
                        | '…'
                )
        })
        .collect()
}

fn check_block(
    b: &mut Block,
    input: &LessonInput,
    allowed: &HashSet<i64>,
    pattern_of: &dyn Fn(i64) -> Option<String>,
) -> Result<(), String> {
    match b {
        Block::Core { text_vi } => text(text_vi, "core.text_vi", MAX_CORE),
        Block::Formula { rows } => {
            count(rows.len(), 1, 3, "formula.rows")?;
            for r in rows {
                count(r.parts.len(), 1, MAX_FORMULA_PARTS, "formula.parts")?;
                for p in &mut r.parts {
                    text(p, "formula.parts", MAX_PART)?;
                }
                opt_text(&mut r.meaning_vi, "formula.meaning_vi", MAX_FORMULA_MEANING)?;
            }
            Ok(())
        }
        Block::Examples { items } => {
            count(items.len(), 2, 4, "examples.items")?;
            let mut seen = HashSet::new();
            for (i, e) in items.iter_mut().enumerate() {
                let n = i + 1;
                text(&mut e.ja, &format!("ví dụ {n} (ja)"), MAX_JA)?;
                text(&mut e.vi, &format!("ví dụ {n} (vi)"), MAX_VI)?;
                opt_text(&mut e.use_vi, &format!("ví dụ {n} (use_vi)"), MAX_USE)?;
                if !seen.insert(e.ja.clone()) {
                    return Err(format!("ví dụ {n} trùng câu trước"));
                }
                if !contains_pattern(&e.ja, &input.pattern) {
                    return Err(format!(
                        "ví dụ {n} không có mẫu “{}”",
                        core_of(&input.pattern)
                    ));
                }
                if let Some(parts) = &mut e.parts {
                    count(parts.len(), 2, 8, &format!("ví dụ {n} (parts)"))?;
                    for p in parts.iter_mut() {
                        let t = p.text.trim().to_string();
                        if t.is_empty() {
                            return Err(format!("ví dụ {n}: thành phần rỗng"));
                        }
                        p.text = t;
                        text(&mut p.role_vi, &format!("ví dụ {n} (role_vi)"), MAX_ROLE)?;
                    }
                    let joined: String = parts.iter().map(|p| p.text.as_str()).collect();
                    if without_punct(&joined) != without_punct(&e.ja) {
                        return Err(format!("ví dụ {n}: các thành phần ghép lại không đúng câu"));
                    }
                }
            }
            Ok(())
        }
        Block::Comparison { items, point_vi } => {
            count(items.len(), 2, 4, "comparison.items")?;
            text(point_vi, "comparison.point_vi", MAX_NOTE)?;
            let mut seen = HashSet::new();
            for c in items.iter_mut() {
                if c.pattern_id != input.item_id && !allowed.contains(&c.pattern_id) {
                    return Err(format!(
                        "mẫu so sánh {} không nằm trong danh sách mẫu đã có trong kho",
                        c.pattern_id
                    ));
                }
                if !seen.insert(c.pattern_id) {
                    return Err(format!("mẫu so sánh {} bị lặp", c.pattern_id));
                }
                text(&mut c.use_vi, "comparison.use_vi", MAX_FORMULA_MEANING)?;
                opt_text(&mut c.example_ja, "comparison.example_ja", MAX_JA)?;
                c.pattern = pattern_of(c.pattern_id);
            }
            if !seen.contains(&input.item_id) {
                return Err("bảng so sánh phải có chính mẫu đang học".to_string());
            }
            Ok(())
        }
        Block::Pitfall {
            wrong_ja,
            right_ja,
            why_vi,
        } => {
            text(wrong_ja, "pitfall.wrong_ja", MAX_JA)?;
            text(right_ja, "pitfall.right_ja", MAX_JA)?;
            text(why_vi, "pitfall.why_vi", MAX_NOTE)?;
            if wrong_ja == right_ja {
                return Err("pitfall: câu sai và câu đúng giống nhau".to_string());
            }
            Ok(())
        }
        Block::Direction {
            nodes,
            arrows,
            viewpoint_vi,
        } => {
            count(nodes.len(), 2, 3, "direction.nodes")?;
            count(arrows.len(), 1, 3, "direction.arrows")?;
            text(viewpoint_vi, "direction.viewpoint_vi", MAX_NOTE)?;
            let mut ids = HashSet::new();
            for n in nodes.iter_mut() {
                text(&mut n.id, "direction.nodes.id", 12)?;
                text(&mut n.label_vi, "direction.nodes.label_vi", MAX_ROLE)?;
                if !ids.insert(n.id.clone()) {
                    return Err(format!("direction: nút {} bị lặp", n.id));
                }
            }
            for a in arrows.iter_mut() {
                a.from = a.from.trim().to_string();
                a.to = a.to.trim().to_string();
                if !ids.contains(&a.from) || !ids.contains(&a.to) {
                    return Err("direction: mũi tên trỏ tới nút không có".to_string());
                }
                if a.from == a.to {
                    return Err("direction: mũi tên trỏ về chính nút đó".to_string());
                }
                text(&mut a.label_ja, "direction.arrows.label_ja", MAX_SHORT)?;
                opt_text(&mut a.note_vi, "direction.arrows.note_vi", MAX_USE)?;
            }
            Ok(())
        }
        Block::Timeline {
            events,
            now_index,
            note_vi,
        } => {
            count(events.len(), 2, 4, "timeline.events")?;
            text(note_vi, "timeline.note_vi", MAX_NOTE)?;
            for e in events.iter_mut() {
                text(&mut e.label_vi, "timeline.label_vi", MAX_SHORT)?;
                opt_text(&mut e.ja, "timeline.ja", MAX_SHORT)?;
            }
            if let Some(i) = now_index {
                if *i >= events.len() {
                    return Err("timeline.now_index ngoài dòng thời gian".to_string());
                }
            }
            Ok(())
        }
        Block::Logic { steps, note_vi } => {
            count(steps.len(), 2, 4, "logic.steps")?;
            opt_text(note_vi, "logic.note_vi", MAX_NOTE)?;
            let mut roles = HashSet::new();
            for s in steps.iter_mut() {
                s.role = s.role.trim().to_string();
                if !LOGIC_ROLES.contains(&s.role.as_str()) {
                    return Err(format!("logic: vai lạ “{}”", s.role));
                }
                roles.insert(s.role.clone());
                text(&mut s.text_vi, "logic.text_vi", MAX_FORMULA_MEANING)?;
                opt_text(&mut s.ja, "logic.ja", MAX_JA)?;
            }
            if roles.len() < 2 {
                return Err("logic cần ít nhất hai vai khác nhau".to_string());
            }
            Ok(())
        }
        Block::Conjugation { form_vi, rows } => {
            text(form_vi, "conjugation.form_vi", MAX_SHORT)?;
            count(rows.len(), 2, MAX_CONJ_ROWS, "conjugation.rows")?;
            for r in rows.iter_mut() {
                text(&mut r.group_vi, "conjugation.group_vi", MAX_ROLE)?;
                text(&mut r.base, "conjugation.base", 12)?;
                text(&mut r.form, "conjugation.form", 16)?;
                text(&mut r.rule_vi, "conjugation.rule_vi", MAX_SHORT)?;
                if r.base == r.form {
                    return Err(format!("conjugation: {} chưa được chia", r.base));
                }
            }
            Ok(())
        }
    }
}

fn check_ids(
    ids: &[i64],
    input: &LessonInput,
    allowed: &HashSet<i64>,
    max: usize,
    what: &str,
) -> Result<(), String> {
    if ids.len() > max {
        return Err(format!("{what} tối đa {max} mẫu"));
    }
    let mut seen = HashSet::new();
    for id in ids {
        if *id == input.item_id {
            return Err(format!("{what} không được có chính mẫu này"));
        }
        if !allowed.contains(id) {
            return Err(format!(
                "{what}: mẫu {id} không nằm trong danh sách mẫu đã có trong kho"
            ));
        }
        if !seen.insert(*id) {
            return Err(format!("{what}: mẫu {id} bị lặp"));
        }
    }
    Ok(())
}

/// Kiểm kết quả `grammar_lesson` v1 (xem đầu tệp). Sai một khối thì bỏ cả bài.
/// Số dòng tối đa của một bảng chia (thể chia nền tảng cần khoảng chín nhóm).
pub const MAX_CONJ_ROWS: usize = 12;

/// Mọi dòng (động từ, dạng đã chia) trong các khối bảng chia của bài.
pub fn conjugation_rows(blocks: &[Block]) -> Vec<(&str, &str)> {
    blocks
        .iter()
        .filter_map(|b| match b {
            Block::Conjugation { rows, .. } => Some(rows),
            _ => None,
        })
        .flatten()
        .map(|r| (r.base.as_str(), r.form.as_str()))
        .collect()
}

/// Bài giảng đã lưu còn thiếu kiến thức bắt buộc (bảng chia của thể nền tảng): lý do, hoặc `None`.
pub fn knowledge_gap(pattern: &str, lesson: &Lesson) -> Option<String> {
    let form = knowledge_check::fundamental_form(pattern)?;
    knowledge_check::check_table(form, &conjugation_rows(&lesson.blocks)).err()
}

pub fn validate(input: &LessonInput, value: Value) -> Result<Lesson, String> {
    let mut raw: RawLesson =
        serde_json::from_value(value).map_err(|e| format!("sai khuôn grammar_lesson v1: {e}"))?;
    let skill = methods::skill_by_id(raw.skill.trim())
        .ok_or_else(|| format!("cách dạy lạ “{}”", raw.skill))?;
    if input.avoid_skill.as_deref() == Some(skill.id.as_str()) {
        return Err(format!(
            "cách giảng khác không được dùng lại cách dạy “{}”",
            skill.id
        ));
    }
    let mut objective_vi = raw.objective_vi;
    text(&mut objective_vi, "objective_vi", MAX_OBJECTIVE)?;

    let mut groups = Vec::new();
    for g in raw.groups {
        let g = g.trim().to_string();
        if !GROUPS.iter().any(|(id, _)| *id == g) {
            return Err(format!("nhóm lạ “{g}”"));
        }
        if !groups.contains(&g) {
            groups.push(g);
        }
    }
    count(groups.len(), 1, MAX_GROUPS, "groups")?;

    let mut blocks = raw.blocks;
    count(blocks.len(), MIN_BLOCKS, MAX_BLOCKS, "blocks")?;
    let mut types = HashSet::new();
    for b in &blocks {
        if !types.insert(b.type_name()) {
            return Err(format!("khối {} bị lặp", b.type_name()));
        }
    }
    if blocks[0].type_name() != "core" {
        return Err("khối đầu tiên phải là core (ý cốt lõi)".to_string());
    }
    if !skill.key_blocks.iter().any(|k| types.contains(k.as_str())) {
        return Err(format!(
            "cách dạy “{}” cần khối {}",
            skill.id,
            skill.key_blocks.join(" hoặc ")
        ));
    }
    if !types.contains("examples") {
        return Err("bài giảng phải có khối ví dụ".to_string());
    }
    let allowed: HashSet<i64> = input.candidates.iter().map(|c| c.id).collect();
    let pattern_of = |id: i64| -> Option<String> {
        if id == input.item_id {
            return Some(input.pattern.clone());
        }
        input
            .candidates
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.pattern.clone())
    };
    for (i, b) in blocks.iter_mut().enumerate() {
        check_block(b, input, &allowed, &pattern_of)
            .map_err(|e| format!("khối {} ({}): {e}", i + 1, b.type_name()))?;
    }
    check_ids(
        &raw.related_ids,
        input,
        &allowed,
        MAX_RELATED_IDS,
        "related_ids",
    )?;
    check_ids(
        &raw.extension_ids,
        input,
        &allowed,
        MAX_EXTENSION_IDS,
        "extension_ids",
    )?;
    // Tầng kiểm kiến thức: thể chia nền tảng cần bảng chia đủ nhóm, chia đúng quy tắc.
    if let Some(form) = knowledge_check::fundamental_form(&input.pattern) {
        knowledge_check::check_table(form, &conjugation_rows(&blocks))?;
    }
    // Mẫu nằm ở cả hai danh sách thì giữ ở «mở rộng» (cụ thể hơn), không bỏ cả bài vì lỗi nhỏ này.
    let extension = raw.extension_ids.clone();
    raw.related_ids.retain(|i| !extension.contains(i));
    Ok(Lesson {
        skill: skill.id.clone(),
        objective_vi,
        groups,
        blocks,
        related_ids: raw.related_ids,
        extension_ids: raw.extension_ids,
    })
}

// ---------------------------------------------------------------------------------------------
// Lời nhắc

fn or_none(s: &str) -> &str {
    if s.trim().is_empty() {
        "(không có)"
    } else {
        s
    }
}

pub fn prompt(input: &LessonInput) -> String {
    let skills: Vec<String> = methods::teaching_skills()
        .iter()
        .map(|s| {
            format!(
                "- {}: dùng cho {}. Khối chính (bắt buộc có ít nhất một): {}. Khối nên dùng: {}. Cách dạy: {}",
                s.id,
                s.for_vi,
                s.key_blocks.join(", "),
                s.blocks.join(", "),
                s.guide
            )
        })
        .collect();
    let groups: Vec<String> = GROUPS
        .iter()
        .map(|(id, label)| format!("{id} ({label})"))
        .collect();
    let mut out = String::new();
    out.push_str("Bạn là Lingora Coach, trợ lý soạn bài tiếng Nhật cho người Việt.\n");
    out.push_str(RULES);
    out.push_str(&format!(
        "\n\nSoạn bài giảng có cấu trúc cho mẫu ngữ pháp {} (cấp JLPT {}).\n\
         Nghĩa tiếng Anh: {}. Nghĩa tiếng Việt đã có: {}.\n\
         Cách ghép (dữ liệu gốc): {}\nGhi chú (dữ liệu gốc): {}\n\
         Ví dụ (dữ liệu gốc): {} — {}\n\
         Giải thích tiếng Việt đã có (giữ đúng ý, không mâu thuẫn): {}\n\n",
        input.pattern,
        level_text(input.level),
        or_none(&input.meaning_en),
        or_none(&input.meaning_vi),
        or_none(&input.formation),
        or_none(&input.notes),
        or_none(&input.example_ja),
        or_none(&input.example_en),
        or_none(&input.explanation_vi),
    ));
    out.push_str(
        "Bước 1: chọn một cách dạy chính theo bản chất của mẫu (không dùng một khuôn cho mọi mẫu). \
         Cách dạy chính không loại trừ cách khác: mẫu có nhiều cách dùng (như 〜たら vừa là thời điểm vừa là \
         điều kiện) thì thêm khối chính của cách dạy thứ hai khi cần.\n",
    );
    out.push_str(&skills.join("\n"));
    if let Some(avoid) = &input.avoid_skill {
        out.push_str(&format!(
            "\n\nNgười học đã học bằng cách dạy “{avoid}” mà vẫn sai lặp lại{}. KHÔNG dùng lại “{avoid}”: chọn cách dạy khác hợp với lỗi này.",
            input
                .avoid_reason_vi
                .as_deref()
                .map(|r| format!(" ({r})"))
                .unwrap_or_default()
        ));
    }
    out.push_str(
        "\n\nBước 2: chọn 3–6 khối khác nhau trong bộ khối cố định, đủ cho mục tiêu bài, không thừa. \
         Khối đầu tiên luôn là core; luôn có examples. Mỗi khối một việc, câu ngắn, không viết đoạn văn.\n\n",
    );
    out.push_str(
        "Mẫu trong kho được dùng cho comparison, related_ids, extension_ids (chỉ chọn id trong danh sách này):\n",
    );
    out.push_str(&candidate_lines(&input.candidates));
    out.push_str(&format!(
        "\n\nNhóm chức năng (chọn 1–{MAX_GROUPS} mã, mẫu có thể thuộc nhiều nhóm): {}\n\n",
        groups.join(", ")
    ));
    out.push_str(&format!(
        "Khuôn JSON:\n\
         {{\n\
           \"skill\": \"mã cách dạy đã chọn\",\n\
           \"objective_vi\": \"học xong bài này người học làm được gì; tối đa {MAX_OBJECTIVE} ký tự\",\n\
           \"groups\": [\"mã nhóm\"],\n\
           \"blocks\": [ các khối, mỗi khối là một trong các dạng sau ],\n\
           \"related_ids\": [tối đa {MAX_RELATED_IDS} id mẫu liên quan nên xem cùng],\n\
           \"extension_ids\": [tối đa {MAX_EXTENSION_IDS} id mẫu nâng cao xây trên mẫu này]\n\
         }}\n\
         Các dạng khối (mọi chữ là nhãn hoặc câu ngắn: formula.parts tối đa {MAX_PART} ký tự và là ký hiệu như \"N\", \"Vる\", không phải câu mô tả; role_vi, label_vi, group_vi tối đa {MAX_ROLE}; use_vi và note_vi của mũi tên tối đa {MAX_USE}; label_ja, form_vi, rule_vi, timeline.ja tối đa {MAX_SHORT}; point_vi, why_vi, viewpoint_vi, note_vi của khối tối đa {MAX_NOTE}):\n\
         {{\"type\": \"core\", \"text_vi\": \"ý cốt lõi một câu, tối đa {MAX_CORE} ký tự\"}}\n\
         {{\"type\": \"formula\", \"rows\": [{{\"parts\": [\"Vる\", \"わけにはいかない\"], \"meaning_vi\": \"không thể làm\"}}]}} — 1–3 dòng, mỗi dòng 1–{MAX_FORMULA_PARTS} phần\n\
         {{\"type\": \"examples\", \"items\": [{{\"ja\": \"câu tiếng Nhật\", \"vi\": \"nghĩa\", \"use_vi\": \"trường hợp dùng (không bắt buộc)\", \"parts\": [{{\"text\": \"電車\", \"role_vi\": \"phương tiện\"}}, {{\"text\": \"で\", \"role_vi\": \"trợ từ\"}}]}}]}} — 2–4 câu; parts không bắt buộc, nếu có thì ghép lại phải đúng nguyên câu ja\n\
         {{\"type\": \"comparison\", \"items\": [{{\"pattern_id\": id, \"use_vi\": \"sắc thái chính\", \"example_ja\": \"câu ngắn (không bắt buộc)\"}}], \"point_vi\": \"tiêu chí phân biệt\"}} — 2–4 mẫu, phải có chính mẫu này (id {id})\n\
         {{\"type\": \"pitfall\", \"wrong_ja\": \"câu sai hay gặp\", \"right_ja\": \"câu đúng\", \"why_vi\": \"vì sao\"}}\n\
         {{\"type\": \"direction\", \"nodes\": [{{\"id\": \"a\", \"label_vi\": \"tôi\"}}, {{\"id\": \"b\", \"label_vi\": \"bạn\"}}], \"arrows\": [{{\"from\": \"a\", \"to\": \"b\", \"label_ja\": \"あげる\", \"note_vi\": \"không bắt buộc\"}}], \"viewpoint_vi\": \"góc nhìn của ai\"}} — 2–3 nút, 1–3 mũi tên\n\
         {{\"type\": \"timeline\", \"events\": [{{\"label_vi\": \"ăn cơm\", \"ja\": \"食べる\"}}], \"now_index\": số thứ tự sự kiện là lúc nói (không bắt buộc, đếm từ 0), \"note_vi\": \"điều cần thấy\"}} — 2–4 sự kiện theo thứ tự thời gian\n\
         {{\"type\": \"logic\", \"steps\": [{{\"role\": \"condition|cause|result|contrast\", \"text_vi\": \"vế\", \"ja\": \"không bắt buộc\"}}], \"note_vi\": \"không bắt buộc\"}} — 2–4 bước, ít nhất hai vai khác nhau\n\
         {{\"type\": \"conjugation\", \"form_vi\": \"thể đang dạy\", \"rows\": [{{\"group_vi\": \"nhóm 1\", \"base\": \"書く\", \"form\": \"書いて\", \"rule_vi\": \"く → いて\"}}]}} — 2–6 dòng (thể chia nền tảng: đủ nhóm, tối đa {MAX_CONJ_ROWS} dòng)\n\n\
         Yêu cầu:\n\
         - {example_rule}\n\
         - Câu tiếng Nhật tối đa {MAX_JA} ký tự, nghĩa tiếng Việt tối đa {MAX_VI} ký tự; chú thích ngắn.\n\
         - Mỗi ví dụ một trường hợp dùng khác nhau; trợ từ và khung câu thì tách thành phần (parts).\n\
         - Chỉ đưa thông tin đủ cho mục tiêu bài; người mới thì chưa đi vào sắc thái nâng cao.\n\
         - Không bịa mẫu ngoài danh sách; không có mẫu gần nghĩa phù hợp thì bỏ khối comparison.\n",
        id = input.item_id,
        example_rule = example_rule(&input.pattern),
    ));
    if let Some(form) = knowledge_check::fundamental_form(&input.pattern) {
        out.push_str(&format!("- {}\n", knowledge_check::table_instruction(form)));
    }
    out
}

/// Câu yêu cầu về mẫu trong ví dụ, khớp với phần kiểm [`contains_pattern`].
fn example_rule(pattern: &str) -> String {
    let core = core_of(pattern);
    if core.ends_with('形') {
        format!("Mỗi câu ví dụ phải dùng đúng thể đang dạy (“{core}”).")
    } else {
        format!(
            "Mỗi câu ví dụ phải chứa nguyên văn phần lõi của mẫu “{core}” (được chia đuôi; て/た thành で/だ khi biến âm)."
        )
    }
}

/// Tên phương pháp khoa học bài giảng này thật sự áp dụng (code suy từ khối).
pub fn applied_method_ids(lesson: &Lesson) -> Vec<String> {
    methods::lesson_methods(&lesson.block_types())
        .into_iter()
        .map(|m| m.id.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn input(pattern: &str) -> LessonInput {
        LessonInput {
            item_id: 10,
            pattern: pattern.to_string(),
            level: Some(3),
            meaning_en: String::new(),
            meaning_vi: String::new(),
            formation: String::new(),
            notes: String::new(),
            example_ja: String::new(),
            example_en: String::new(),
            explanation_vi: String::new(),
            candidates: vec![
                Candidate {
                    id: 11,
                    pattern: "〜てはいけない".into(),
                    level: Some(4),
                    meaning_en: String::new(),
                },
                Candidate {
                    id: 12,
                    pattern: "〜ざるを得ない".into(),
                    level: Some(2),
                    meaning_en: String::new(),
                },
            ],
            avoid_skill: None,
            avoid_reason_vi: None,
        }
    }

    fn lesson() -> Value {
        json!({
            "skill": "nuance-contrast",
            "objective_vi": "Biết khi nào nói không thể làm vì trách nhiệm",
            "groups": ["obligation_permission"],
            "blocks": [
                {"type": "core", "text_vi": "Không thể làm vì trách nhiệm, hoàn cảnh hoặc lẽ thường."},
                {"type": "formula", "rows": [{"parts": ["Vる", "わけにはいかない"], "meaning_vi": "không thể làm"}]},
                {"type": "examples", "items": [
                    {"ja": "明日は会議があるので、休むわけにはいかない。", "vi": "Mai có họp nên không thể nghỉ."},
                    {"ja": "約束したから、行かないわけにはいきません。", "vi": "Đã hứa nên không thể không đi.",
                     "parts": [{"text": "約束したから、", "role_vi": "lý do"}, {"text": "行かないわけにはいきません", "role_vi": "kết luận"}]}
                ]},
                {"type": "comparison", "items": [
                    {"pattern_id": 10, "use_vi": "Hoàn cảnh khiến mình không thể làm"},
                    {"pattern_id": 11, "use_vi": "Không được phép làm"}
                ], "point_vi": "Lý do đến từ hoàn cảnh hay từ quy định"}
            ],
            "related_ids": [12]
        })
    }

    #[test]
    fn a_lesson_may_mix_blocks_of_two_skills() {
        // nhanxet 3.1: 〜たら dạy chính bằng logic, thêm dòng thời gian cho cách dùng «khi đã xảy ra».
        let v = json!({
            "skill": "logic",
            "objective_vi": "Dùng 〜たら cho điều kiện và cho việc xảy ra sau",
            "groups": ["condition", "time_order"],
            "blocks": [
                {"type": "core", "text_vi": "〜たら nối điều kiện hoặc mốc đã xảy ra với vế sau."},
                {"type": "logic", "steps": [
                    {"role": "condition", "text_vi": "nếu trời mưa", "ja": "雨が降ったら"},
                    {"role": "result", "text_vi": "thì không đi", "ja": "行きません"}
                ]},
                {"type": "timeline", "events": [
                    {"label_vi": "về đến nhà", "ja": "家に帰ったら"},
                    {"label_vi": "gọi điện", "ja": "電話します"}
                ], "note_vi": "Việc trước xong rồi mới đến việc sau."},
                {"type": "examples", "items": [
                    {"ja": "雨が降ったら、行きません。", "vi": "Nếu mưa thì tôi không đi."},
                    {"ja": "家に帰ったら、電話します。", "vi": "Về đến nhà tôi sẽ gọi điện."}
                ]}
            ]
        });
        let l = validate(&input("〜たら"), v).unwrap();
        assert_eq!(l.skill, "logic");
        assert_eq!(
            l.block_types(),
            vec!["core", "logic", "timeline", "examples"]
        );
    }

    #[test]
    fn a_contrast_lesson_passes_and_fills_pattern_text_and_methods() {
        let l = validate(&input("〜わけにはいかない"), lesson()).unwrap();
        assert_eq!(l.skill, "nuance-contrast");
        let Block::Comparison { items, .. } = &l.blocks[3] else {
            panic!()
        };
        assert_eq!(items[1].pattern.as_deref(), Some("〜てはいけない"));
        let ms = applied_method_ids(&l);
        assert!(ms.contains(&"worked-examples".to_string()));
        assert!(ms.contains(&"case-comparison".to_string()));
        assert!(!ms.contains(&"multimedia-learning".to_string()));
    }

    #[test]
    fn rejects_unknown_blocks_missing_key_block_and_foreign_patterns() {
        let i = input("〜わけにはいかない");
        let mut v = lesson();
        v["blocks"][1] = json!({"type": "chart", "data": []});
        assert!(validate(&i, v).is_err(), "khối lạ");

        let mut v = lesson();
        v["blocks"].as_array_mut().unwrap().remove(3);
        let e = validate(&i, v).unwrap_err();
        assert!(e.contains("comparison"), "{e}");

        let mut v = lesson();
        v["blocks"][3]["items"][1]["pattern_id"] = json!(99);
        assert!(validate(&i, v).unwrap_err().contains("trong kho"));

        let mut v = lesson();
        v["blocks"][3]["items"][0]["pattern_id"] = json!(12);
        assert!(validate(&i, v).unwrap_err().contains("chính mẫu"));

        let mut v = lesson();
        v["related_ids"] = json!([10]);
        assert!(validate(&i, v).is_err());

        // Một mẫu ở cả hai danh sách: giữ ở «mở rộng», bỏ khỏi «liên quan», bài vẫn qua.
        let mut v = lesson();
        v["related_ids"] = json!([12]);
        v["extension_ids"] = json!([12]);
        let l = validate(&i, v).unwrap();
        assert!(l.related_ids.is_empty());
        assert_eq!(l.extension_ids, vec![12]);
    }

    #[test]
    fn examples_must_contain_the_pattern_and_parts_must_rebuild_the_sentence() {
        let i = input("〜わけにはいかない");
        let mut v = lesson();
        v["blocks"][2]["items"][0]["ja"] = json!("明日は休めない。");
        assert!(validate(&i, v).unwrap_err().contains("không có mẫu"));

        let mut v = lesson();
        v["blocks"][2]["items"][1]["parts"][0]["text"] = json!("約束した");
        assert!(validate(&i, v).unwrap_err().contains("ghép lại"));

        assert!(contains_pattern(
            "行かないわけにはいきません",
            "〜わけにはいかない"
        ));
        assert!(contains_pattern("電車で行きます", "〜で（means）"));
        assert!(contains_pattern(
            "十分ぐらいかかる",
            "〜くらい / 〜ぐらい（approximately）"
        ));
        // Biến âm て/た → で/だ, tên thể tìm phần kana, tên thể không có kana thì không kiểm.
        assert!(contains_pattern("弟に絵本を読んであげます。", "〜てあげる"));
        assert!(contains_pattern("お酒を飲んだら、運転しない。", "〜たら"));
        assert!(contains_pattern("音楽を聞いています。", "〜て形"));
        assert!(contains_pattern("本を読んでください。", "〜て形"));
        assert!(!contains_pattern("本を読みます。", "〜て形"));
        assert!(contains_pattern("毎日本を読む。", "辞書形"));
        assert!(!contains_pattern("友達に会いました。", "〜てあげる"));
        // Đuôi mẫu được chia (nhanxet 3.5).
        assert!(contains_pattern("今日は何も食べたくない。", "〜たい"));
        assert!(contains_pattern("食べたかったです。", "〜たい"));
        assert!(contains_pattern(
            "このケーキはおいしそうです。",
            "〜そうだ（có vẻ）"
        ));
        assert!(contains_pattern("おいしそうなケーキ", "〜そうだ（có vẻ）"));
        assert!(contains_pattern(
            "昨日は休むわけにはいかなかった。",
            "〜わけにはいかない"
        ));
        assert!(contains_pattern("日本語を勉強しています。", "〜ている"));
        assert!(contains_pattern("雨が降っていた。", "〜ている"));
        assert!(!contains_pattern("ご飯を食べます。", "〜たい"));

        // Thành phần thiếu dấu câu vẫn ghép đúng câu; sai chữ thì vẫn trượt.
        assert_eq!(
            without_punct("今、家に着いた。"),
            without_punct("今家に着いた")
        );
        assert_ne!(
            without_punct("今、家に着いた。"),
            without_punct("今家に着く")
        );
    }

    #[test]
    fn length_limits_block_paragraphs_and_order_rules_hold() {
        let i = input("〜わけにはいかない");
        let mut v = lesson();
        v["blocks"][0]["text_vi"] = json!("dài ".repeat(60));
        assert!(validate(&i, v).unwrap_err().contains("dài quá"));

        let mut v = lesson();
        v["blocks"].as_array_mut().unwrap().swap(0, 1);
        assert!(validate(&i, v).unwrap_err().contains("core"));

        let mut v = lesson();
        let dup = v["blocks"][1].clone();
        v["blocks"].as_array_mut().unwrap().push(dup);
        assert!(validate(&i, v).unwrap_err().contains("lặp"));

        let mut v = lesson();
        v["groups"] = json!(["magic"]);
        assert!(validate(&i, v).unwrap_err().contains("nhóm lạ"));
    }

    #[test]
    fn direction_timeline_logic_and_conjugation_blocks_check_their_shape() {
        let mut i = input("〜てあげる");
        i.candidates.clear();
        let base = |extra: Value| {
            json!({
                "skill": "direction",
                "objective_vi": "Biết ai làm cho ai",
                "groups": ["giving_receiving"],
                "blocks": [
                    {"type": "core", "text_vi": "Mình làm việc gì đó cho người khác."},
                    {"type": "examples", "items": [
                        {"ja": "友達に本を貸してあげた。", "vi": "Tôi cho bạn mượn sách."},
                        {"ja": "妹に料理を作ってあげる。", "vi": "Tôi nấu ăn cho em gái."}
                    ]},
                    extra
                ]
            })
        };
        let dir = json!({"type": "direction",
            "nodes": [{"id": "me", "label_vi": "tôi"}, {"id": "you", "label_vi": "bạn"}],
            "arrows": [{"from": "me", "to": "you", "label_ja": "てあげる"}],
            "viewpoint_vi": "Người nói là người làm"});
        let l = validate(&i, base(dir.clone())).unwrap();
        assert!(applied_method_ids(&l).contains(&"multimedia-learning".to_string()));

        let mut bad = dir.clone();
        bad["arrows"][0]["to"] = json!("them");
        assert!(validate(&i, base(bad))
            .unwrap_err()
            .contains("nút không có"));

        // Cách dạy «direction» mà thiếu sơ đồ hướng thì bỏ.
        let tl = json!({"type": "timeline", "events": [{"label_vi": "a"}, {"label_vi": "b"}],
            "now_index": 5, "note_vi": "x"});
        let mut v = base(tl);
        v["skill"] = json!("timeline");
        assert!(validate(&i, v).unwrap_err().contains("now_index"));

        let lg = json!({"type": "logic", "steps": [{"role": "cause", "text_vi": "a"}, {"role": "cause", "text_vi": "b"}]});
        let mut v = base(lg);
        v["skill"] = json!("logic");
        assert!(validate(&i, v).unwrap_err().contains("hai vai"));

        let cj = json!({"type": "conjugation", "form_vi": "thể て", "rows": [
            {"group_vi": "nhóm 1", "base": "書く", "form": "書いて", "rule_vi": "く → いて"},
            {"group_vi": "nhóm 2", "base": "食べる", "form": "食べる", "rule_vi": "る → て"}]});
        let mut v = base(cj);
        v["skill"] = json!("conjugation-rule");
        assert!(validate(&i, v).unwrap_err().contains("chưa được chia"));

        // Cách giảng khác không được lặp cách dạy cũ.
        i.avoid_skill = Some("direction".into());
        assert!(validate(&i, base(dir))
            .unwrap_err()
            .contains("không được dùng lại"));
    }

    #[test]
    fn prompt_lists_every_skill_block_and_group() {
        let p = prompt(&input("〜わけにはいかない"));
        for s in methods::teaching_skills() {
            assert!(p.contains(&s.id), "{}", s.id);
        }
        for b in BLOCK_TYPES {
            assert!(p.contains(&format!("\"type\": \"{b}\"")), "{b}");
        }
        for (g, _) in GROUPS {
            assert!(p.contains(g), "{g}");
        }
        assert!(p.contains("わけにはいかない"));
    }
}
