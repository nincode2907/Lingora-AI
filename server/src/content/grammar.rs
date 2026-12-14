//! Mẫu ngữ pháp: danh sách theo cấp, nội dung bài (giải thích tiếng Việt sửa tay được), liên kết
//! «cần biết trước» và «dễ nhầm», bài đối chiếu giữa hai mẫu.
//!
//! Mẫu là `knowledge_item` loại `grammar` (khoá là chính mẫu). Danh sách mẫu và cấp lấy từ dữ liệu
//! gốc (`import_grammar`); AI không tự soạn danh sách hay gán cấp, chỉ đề xuất liên kết trong số các
//! mẫu đã có trong kho. Liên kết do sếp thêm hoặc gỡ thắng liên kết của AI.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use super::{
    fields_with_origin, item_by_id, sourced_list, sourced_text, Sourced, FIELD_EXPLANATION_ALT,
    FIELD_EXPLANATION_VI, FIELD_GLOSS_VI, FIELD_LABEL_VI, FIELD_MEANINGS_VI, FIELD_MEANING_EN,
    KIND_GRAMMAR, LANG_JA, LINK_CONFUSABLE, LINK_EXTENSION, LINK_PERSONAL_CONFUSION,
    LINK_PREREQUISITE, LINK_RECOMMENDED_BEFORE, LINK_RELATED, ORIGIN_AI, ORIGIN_MANUAL,
};

/// Số mẫu tối đa đưa cho AI chọn làm «cần biết trước».
pub const PREREQUISITE_CANDIDATES: usize = 60;
/// Nhóm chức năng cố định của mẫu ngữ pháp (Grammar Studio, chế độ xem theo nhóm). Một mẫu có thể
/// thuộc nhiều nhóm; AI gắn nhóm khi soạn bài giảng, chỉ chọn trong danh sách này. Thêm nhóm mới thì
/// thêm ở đây (mã giữ nguyên tiếng Anh, nhãn tiếng Việt cho giao diện).
pub const GROUPS: [(&str, &str); 20] = [
    ("particle", "Trợ từ"),
    ("topic_viewpoint", "Chủ đề, góc nhìn"),
    ("giving_receiving", "Trao nhận"),
    ("time_order", "Thời gian, thứ tự"),
    ("aspect_state", "Tiến hành, trạng thái"),
    ("condition", "Điều kiện, giả định"),
    ("cause_reason", "Nguyên nhân, lý do"),
    ("contrast_concession", "Đối lập, nhượng bộ"),
    ("purpose", "Mục đích"),
    ("conjecture_hearsay", "Phỏng đoán, truyền đạt"),
    ("obligation_permission", "Bắt buộc, cho phép, cấm"),
    ("ability", "Khả năng"),
    ("intention_desire", "Ý định, mong muốn"),
    ("request_advice", "Nhờ vả, rủ, khuyên"),
    ("comparison_degree", "So sánh, mức độ"),
    ("listing_example", "Liệt kê, nêu ví dụ"),
    ("emphasis_limit", "Nhấn mạnh, giới hạn"),
    ("conjugation_form", "Chia thể"),
    ("passive_causative", "Bị động, sai khiến"),
    ("honorific", "Kính ngữ, khiêm nhường"),
];

pub fn group_label(id: &str) -> Option<&'static str> {
    GROUPS.iter().find(|(g, _)| *g == id).map(|(_, l)| *l)
}

/// Số mẫu tối đa đưa cho AI chọn làm mẫu bị nhầm.
pub const CONFUSION_CANDIDATES: usize = 20;
/// Số mẫu «cần biết trước» tối đa của một mẫu.
pub const MAX_PREREQUISITES: usize = 5;
/// Số mẫu «liên quan» hoặc «mở rộng» tối đa mỗi loại cho một mẫu.
pub const MAX_RELATED: usize = 8;
/// Các loại liên kết sếp thêm tay được ở trang mẫu.
pub const MANUAL_LINK_KINDS: [&str; 5] = [
    LINK_PREREQUISITE,
    LINK_RECOMMENDED_BEFORE,
    LINK_RELATED,
    LINK_EXTENSION,
    LINK_CONFUSABLE,
];
/// Loại liên kết luôn có cả hai chiều.
fn symmetric(kind: &str) -> bool {
    kind == LINK_CONFUSABLE || kind == LINK_PERSONAL_CONFUSION
}

/// Phần dùng để so khớp với văn bản: bỏ dấu «〜» đầu mẫu và mọi đoạn trong ngoặc `（…）` hay `(…)`.
/// Trong dữ liệu OpenJLPT đoạn trong ngoặc là ghi chú phân biệt mẫu trùng chữ (`〜が（subject）` →
/// `が`) hoặc phần có thể bỏ (`〜場合（は）` → `場合`, `〜(よ)うと思う` → `うと思う`, vẫn nằm trong
/// `ようと思う`). Ngoặc mở mà không đóng thì không bỏ gì; ngoặc lồng nhau tính theo cặp ngoài.
pub fn core_of(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut depth = 0usize;
    for ch in pattern.chars() {
        match ch {
            '（' | '(' => depth += 1,
            '）' | ')' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    // Ngoặc mở mà không đóng thì không phải ghi chú: không bỏ gì ngoài «〜» đầu mẫu.
    if depth > 0 {
        out = pattern.to_string();
    }
    out.trim()
        .trim_start_matches(['〜', '～', '~'])
        .trim()
        .to_string()
}

/// Tên mẫu để hiện cho sếp: khoá có ghi chú tiếng Anh (`〜に（indirect object）`) thì thay ghi chú bằng
/// bản tiếng Việt (`label_vi`), chưa dịch thì bỏ ghi chú; khoá không có ghi chú giữ nguyên.
pub fn display_pattern(pattern: &str, label_vi: Option<&str>) -> String {
    if label_of(pattern).is_none() {
        return pattern.to_string();
    }
    let body = pattern.trim_end();
    let main = body[..body.rfind(['（', '(']).unwrap_or(body.len())].trim();
    match label_vi.map(str::trim).filter(|l| !l.is_empty()) {
        Some(vi) => format!("{main}（{vi}）"),
        None => main.to_string(),
    }
}

/// Thay khoá gốc của các mẫu `ids` có ghi chú tiếng Anh (`〜に（frequency）`) trong một đoạn chữ AI đã
/// viết bằng tên Việt hoá (`〜に（tần suất）`). Dùng khi hiện lời đã lưu (điểm giảng của kế hoạch dạy
/// soạn trước khi có luật cấm chép ghi chú tiếng Anh). Mục không phải mẫu ngữ pháp thì bỏ qua.
pub fn localize_keys(conn: &Connection, text: &str, ids: &[i64]) -> Result<String> {
    let mut out = text.to_string();
    for id in ids {
        let Some(item) = item_by_id(conn, *id)? else {
            continue;
        };
        if item.kind != KIND_GRAMMAR || label_of(&item.key).is_none() || !out.contains(&item.key) {
            continue;
        }
        let shown = display_pattern_of(conn, *id, &item.key)?;
        out = out.replace(&item.key, &shown);
    }
    Ok(out)
}

/// Các khoá mẫu có ghi chú tiếng Anh cùng tên Việt hoá, khoá dài trước (để `〜に（frequency）` không
/// bị thay dở bởi một khoá ngắn hơn).
pub fn english_noted_keys(conn: &Connection) -> Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, key FROM knowledge_item
         WHERE kind = ?1 AND (key LIKE '%）' OR key LIKE '%)')",
    )?;
    let rows = stmt.query_map([KIND_GRAMMAR], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, key) = row?;
        if label_of(&key).is_some() {
            let shown = display_pattern_of(conn, id, &key)?;
            out.push((key, shown));
        }
    }
    out.sort_by_key(|k| std::cmp::Reverse(k.0.chars().count()));
    Ok(out)
}

/// Thay mọi khoá mẫu có ghi chú tiếng Anh trong `text` bằng tên Việt hoá (`keys` từ
/// [`english_noted_keys`]). Dùng cho lời AI đã lưu từ trước khi tên mẫu gửi AI được Việt hoá.
pub fn localize_with(keys: &[(String, String)], text: &str) -> String {
    let mut out = text.to_string();
    for (key, shown) in keys {
        if out.contains(key.as_str()) {
            out = out.replace(key.as_str(), shown);
        }
    }
    out
}

/// `display_pattern` của một mẫu đã lưu (đọc `label_vi` của mục).
pub fn display_pattern_of(conn: &Connection, id: i64, pattern: &str) -> Result<String> {
    let vi: Option<String> = conn
        .query_row(
            "SELECT value FROM item_field WHERE item_id = ?1 AND field = ?2",
            params![id, FIELD_LABEL_VI],
            |r| r.get(0),
        )
        .optional()?;
    Ok(display_pattern(pattern, vi.as_deref()))
}

/// Ghi chú tiếng Anh trong ngoặc ở cuối khoá mẫu, ví dụ `〜が（subject）` → `subject`. Ngoặc chỉ có
/// chữ Nhật (`〜場合（は）`: phần có thể bỏ) hay nằm giữa mẫu (`〜(よ)うと思う`) không phải ghi chú.
pub fn label_of(pattern: &str) -> Option<String> {
    let t = pattern.trim_end();
    let body = t.strip_suffix('）').or_else(|| t.strip_suffix(')'))?;
    let open = body.rfind(['（', '('])?;
    let inner = body[open..].chars().skip(1).collect::<String>();
    let inner = inner.trim();
    let main = body[..open].trim();
    if main.is_empty() || inner.is_empty() || inner.contains(['（', '(', '）', ')']) {
        return None;
    }
    inner
        .chars()
        .any(|c| c.is_ascii_alphabetic())
        .then(|| inner.to_string())
}

/// Nghĩa ngắn tiếng Việt để hiện trong danh sách: `meanings_vi` (soạn kỹ hoặc sếp sửa; tối đa hai
/// nghĩa đầu) trước, rồi `gloss_vi` (việc dịch nhanh `grammar_gloss`).
fn short_meaning_vi(meanings_vi: Option<&str>, gloss_vi: Option<String>) -> Option<String> {
    let from_list = meanings_vi
        .and_then(|v| serde_json::from_str::<Vec<String>>(v).ok())
        .map(|list| {
            list.into_iter()
                .map(|m| m.trim().to_string())
                .filter(|m| !m.is_empty())
                .take(2)
                .collect::<Vec<_>>()
                .join("; ")
        })
        .filter(|m| !m.is_empty());
    from_list.or_else(|| gloss_vi.filter(|g| !g.trim().is_empty()))
}

/// Một dòng trong danh sách mẫu.
#[derive(Debug, Clone, Serialize)]
pub struct GrammarRow {
    pub id: i64,
    pub pattern: String,
    pub level: Option<i64>,
    pub meaning_en: Option<String>,
    /// Ghi chú tiếng Anh trong ngoặc ở khoá mẫu (nếu có).
    pub label_en: Option<String>,
    /// Nghĩa ngắn tiếng Việt (`meanings_vi` hoặc `gloss_vi`); `None` khi chưa dịch.
    pub meaning_vi: Option<String>,
    /// Tiếng Việt của ghi chú trong ngoặc (`label_vi`, AI dịch); `None` khi chưa dịch.
    pub label_vi: Option<String>,
    /// Đã có giải thích tiếng Việt (AI soạn hoặc sếp sửa).
    pub has_explanation: bool,
    /// Đã có bài giảng có cấu trúc.
    pub has_lesson: bool,
    /// Nhóm chức năng (mã trong [`GROUPS`]); rỗng khi chưa gắn.
    pub groups: Vec<String>,
    /// Phần lõi của mẫu ([`core_of`]): giao diện gom các cách dùng của cùng một trợ từ (に có nhiều
    /// thẻ) thành một cụm.
    pub core: String,
}

/// Mẫu của một cấp (hoặc mọi cấp), N5 trước, theo thứ tự học.
pub fn list(conn: &Connection, level: Option<i64>) -> Result<Vec<GrammarRow>> {
    let mut stmt = conn.prepare(
        "SELECT k.id, k.key, k.jlpt_level,
                (SELECT value FROM item_field WHERE item_id = k.id AND field = 'meaning_en'),
                EXISTS (SELECT 1 FROM item_field WHERE item_id = k.id AND field = 'explanation_vi'),
                (SELECT value FROM item_field WHERE item_id = k.id AND field = 'meanings_vi'),
                (SELECT value FROM item_field WHERE item_id = k.id AND field = 'gloss_vi'),
                (SELECT value FROM item_field WHERE item_id = k.id AND field = 'label_vi'),
                EXISTS (SELECT 1 FROM item_field WHERE item_id = k.id AND field = 'lesson'),
                (SELECT value FROM item_field WHERE item_id = k.id AND field = 'groups')
         FROM knowledge_item k
         WHERE k.lang = ?1 AND k.kind = 'grammar' AND k.retired_at IS NULL
           AND (?2 IS NULL OR k.jlpt_level = ?2)
         ORDER BY k.jlpt_level IS NULL, k.jlpt_level DESC, k.sort_rank IS NULL, k.sort_rank, k.id",
    )?;
    let rows = stmt.query_map(params![LANG_JA, level], |r| {
        let pattern: String = r.get(1)?;
        let meanings_vi: Option<String> = r.get(5)?;
        let label_en = label_of(&pattern);
        let label_vi: Option<String> = r.get(7)?;
        let groups: Option<String> = r.get(9)?;
        let groups: Vec<String> = groups
            .and_then(|g| serde_json::from_str::<Vec<String>>(&g).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|g| group_label(g).is_some())
            .collect();
        Ok(GrammarRow {
            id: r.get(0)?,
            core: core_of(&pattern),
            has_lesson: r.get(8)?,
            groups,
            label_en: label_en.clone(),
            pattern,
            level: r.get(2)?,
            meaning_en: r.get(3)?,
            has_explanation: r.get(4)?,
            meaning_vi: short_meaning_vi(meanings_vi.as_deref(), r.get(6)?),
            label_vi: label_en.and(label_vi).filter(|l| !l.trim().is_empty()),
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Trạng thái dịch tiếng Việt của một mẫu, để biết còn gì cần việc `grammar_gloss`.
#[derive(Debug, Clone, PartialEq)]
pub struct GlossRow {
    pub id: i64,
    pub pattern: String,
    pub level: Option<i64>,
    /// Nghĩa tiếng Anh gốc (rỗng khi nguồn không có: không có gì để dịch).
    pub meaning_en: String,
    pub label_en: Option<String>,
    /// Đã có `meanings_vi` (soạn kỹ, dữ liệu gốc hay sếp sửa) khác rỗng.
    pub has_meaning_vi: bool,
    pub has_gloss: bool,
    pub has_label_vi: bool,
}

impl GlossRow {
    /// Còn thiếu nghĩa ngắn tiếng Việt (và có nghĩa tiếng Anh để dịch).
    pub fn needs_meaning(&self) -> bool {
        !self.meaning_en.trim().is_empty() && !self.has_meaning_vi && !self.has_gloss
    }

    /// Khoá mẫu có ghi chú tiếng Anh mà chưa có bản tiếng Việt.
    pub fn needs_label(&self) -> bool {
        self.label_en.is_some() && !self.has_label_vi
    }

    /// Còn gì cần dịch.
    pub fn pending(&self) -> bool {
        self.needs_meaning() || self.needs_label()
    }
}

/// Trạng thái dịch của mẫu một cấp (hoặc mọi cấp), cùng thứ tự với [`list`].
pub fn gloss_rows(conn: &Connection, level: Option<i64>) -> Result<Vec<GlossRow>> {
    gloss_rows_where(conn, level, None)
}

/// Trạng thái dịch của đúng các mẫu `ids` (mẫu không còn trong kho thì bỏ), cùng thứ tự với [`list`].
pub fn gloss_rows_of(conn: &Connection, ids: &[i64]) -> Result<Vec<GlossRow>> {
    let json = serde_json::to_string(ids)?;
    gloss_rows_where(conn, None, Some(&json))
}

fn gloss_rows_where(
    conn: &Connection,
    level: Option<i64>,
    ids_json: Option<&str>,
) -> Result<Vec<GlossRow>> {
    let mut stmt = conn.prepare(
        "SELECT k.id, k.key, k.jlpt_level,
                COALESCE((SELECT value FROM item_field WHERE item_id = k.id AND field = 'meaning_en'), ''),
                EXISTS (SELECT 1 FROM item_field WHERE item_id = k.id AND field = 'meanings_vi'
                          AND TRIM(value) NOT IN ('', '[]')),
                EXISTS (SELECT 1 FROM item_field WHERE item_id = k.id AND field = 'gloss_vi'
                          AND TRIM(value) != ''),
                EXISTS (SELECT 1 FROM item_field WHERE item_id = k.id AND field = 'label_vi'
                          AND TRIM(value) != '')
         FROM knowledge_item k
         WHERE k.lang = ?1 AND k.kind = 'grammar' AND k.retired_at IS NULL
           AND (?2 IS NULL OR k.jlpt_level = ?2)
           AND (?3 IS NULL OR k.id IN (SELECT value FROM json_each(?3)))
         ORDER BY k.jlpt_level IS NULL, k.jlpt_level DESC, k.sort_rank IS NULL, k.sort_rank, k.id",
    )?;
    let rows = stmt.query_map(params![LANG_JA, level, ids_json], |r| {
        let pattern: String = r.get(1)?;
        Ok(GlossRow {
            id: r.get(0)?,
            label_en: label_of(&pattern),
            pattern,
            level: r.get(2)?,
            meaning_en: r.get(3)?,
            has_meaning_vi: r.get(4)?,
            has_gloss: r.get(5)?,
            has_label_vi: r.get(6)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Số mẫu của từng cấp (cấp 5 → 1).
pub fn count_by_level(conn: &Connection) -> Result<Vec<(i64, i64)>> {
    let mut stmt = conn.prepare(
        "SELECT jlpt_level, COUNT(*) FROM knowledge_item
         WHERE lang = ?1 AND kind = 'grammar' AND retired_at IS NULL AND jlpt_level IS NOT NULL
         GROUP BY jlpt_level ORDER BY jlpt_level DESC",
    )?;
    let rows = stmt.query_map([LANG_JA], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Một mẫu như giao diện cần để dựng thẻ và đầu bài.
#[derive(Debug, Clone, Serialize)]
pub struct GrammarBrief {
    pub id: i64,
    pub pattern: String,
    pub level: Option<i64>,
    /// Nghĩa tiếng Anh tạm (dữ liệu gốc).
    pub meaning_en: Option<String>,
    pub meanings_vi: Option<Sourced<Vec<String>>>,
    /// Nghĩa ngắn tiếng Việt do việc dịch nhanh `grammar_gloss` (AI), dùng khi chưa có `meanings_vi`.
    pub gloss_vi: Option<Sourced<String>>,
    /// Tiếng Việt của ghi chú trong ngoặc ở khoá mẫu (AI dịch).
    pub label_vi: Option<Sourced<String>>,
    /// Giải thích tiếng Việt (AI soạn, sếp sửa tay được; bản sửa tay luôn thắng).
    pub explanation_vi: Option<Sourced<String>>,
    /// Cách giảng khác, AI soạn khi sếp sai cùng một nhóm lỗi nhiều lần (không ghi đè giải thích gốc).
    pub explanation_alt: Option<Sourced<String>>,
}

pub fn brief(conn: &Connection, id: i64) -> Result<Option<GrammarBrief>> {
    let Some(item) = item_by_id(conn, id)? else {
        return Ok(None);
    };
    if item.kind != KIND_GRAMMAR {
        return Ok(None);
    }
    let fo = fields_with_origin(conn, id)?;
    Ok(Some(GrammarBrief {
        id,
        pattern: item.key,
        level: item.jlpt_level,
        meaning_en: fo.get(FIELD_MEANING_EN).map(|(v, _)| v.clone()),
        meanings_vi: sourced_list(&fo, FIELD_MEANINGS_VI),
        gloss_vi: sourced_text(&fo, FIELD_GLOSS_VI),
        label_vi: sourced_text(&fo, FIELD_LABEL_VI),
        explanation_vi: sourced_text(&fo, FIELD_EXPLANATION_VI),
        explanation_alt: sourced_text(&fo, FIELD_EXPLANATION_ALT),
    }))
}

// ---------------------------------------------------------------------------------------------
// Liên kết «cần biết trước» và «dễ nhầm»

/// Một mẫu ở đầu kia của liên kết.
#[derive(Debug, Clone, Serialize)]
pub struct LinkedPattern {
    pub id: i64,
    pub pattern: String,
    pub level: Option<i64>,
    /// `ai` (AI đề xuất) hoặc `manual` (sếp thêm).
    pub origin: String,
}

/// Mẫu mà `from_id` có liên kết loại `kind` tới, còn trong dữ liệu gốc.
pub fn linked(conn: &Connection, from_id: i64, kind: &str) -> Result<Vec<LinkedPattern>> {
    let mut stmt = conn.prepare(
        "SELECT k.id, k.key, k.jlpt_level, l.origin
         FROM link l JOIN knowledge_item k ON k.id = l.to_id
         WHERE l.from_id = ?1 AND l.kind = ?2 AND k.kind = 'grammar' AND k.retired_at IS NULL
         ORDER BY k.jlpt_level DESC, k.sort_rank, k.id",
    )?;
    let rows = stmt.query_map(params![from_id, kind], |r| {
        Ok(LinkedPattern {
            id: r.get(0)?,
            pattern: r.get(1)?,
            level: r.get(2)?,
            origin: r.get(3)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Mẫu cần biết trước của mọi mẫu: mẫu → các mẫu nó cần (chỉ mẫu còn trong dữ liệu gốc).
pub fn prerequisite_map(conn: &Connection) -> Result<HashMap<i64, Vec<i64>>> {
    let mut stmt = conn.prepare(
        "SELECT l.from_id, l.to_id FROM link l JOIN knowledge_item k ON k.id = l.to_id
         WHERE l.kind = 'prerequisite' AND k.kind = 'grammar' AND k.retired_at IS NULL
         ORDER BY l.from_id, l.to_id",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
    let mut out: HashMap<i64, Vec<i64>> = HashMap::new();
    for row in rows {
        let (from, to) = row?;
        out.entry(from).or_default().push(to);
    }
    Ok(out)
}

/// Có đường từ `start` tới `target` đi theo các liên kết thuộc `kinds`.
fn reaches(conn: &Connection, start: i64, target: i64, kinds: &[&str]) -> Result<bool> {
    let mut stack = vec![start];
    let mut seen: HashSet<i64> = HashSet::new();
    while let Some(cur) = stack.pop() {
        if cur == target {
            return Ok(true);
        }
        if !seen.insert(cur) {
            continue;
        }
        for kind in kinds {
            for next in super::links_from(conn, cur, kind)? {
                stack.push(next);
            }
        }
    }
    Ok(false)
}

/// Có đường «cần biết trước» (loại chặn) từ `start` tới `target`.
pub fn prerequisite_reaches(conn: &Connection, start: i64, target: i64) -> Result<bool> {
    reaches(conn, start, target, &[LINK_PREREQUISITE])
}

/// Có đường thứ tự học (cần biết trước hoặc nên học trước) từ `start` tới `target`: dùng để không
/// tạo vòng «nên học trước», dù loại này không chặn.
pub fn order_reaches(conn: &Connection, start: i64, target: i64) -> Result<bool> {
    reaches(
        conn,
        start,
        target,
        &[LINK_PREREQUISITE, LINK_RECOMMENDED_BEFORE],
    )
}

/// Lỗi khi thêm liên kết.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkError {
    /// Mục không có hoặc không phải mẫu ngữ pháp.
    NotGrammar,
    /// Mẫu tự nối với chính nó.
    SelfLink,
    /// Thêm liên kết này tạo vòng «cần biết trước».
    Cycle,
    /// Loại liên kết lạ.
    BadKind,
    /// Mẫu đã có đủ [`MAX_PREREQUISITES`] mẫu cần biết trước.
    TooMany,
}

fn is_grammar(conn: &Connection, id: i64) -> Result<bool> {
    Ok(super::item_kind(conn, id)?.as_deref() == Some(KIND_GRAMMAR))
}

fn clear_dismissed(conn: &Connection, from_id: i64, to_id: i64, kind: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM link_dismissed WHERE from_id = ?1 AND to_id = ?2 AND kind = ?3",
        params![from_id, to_id, kind],
    )?;
    Ok(())
}

fn is_dismissed(conn: &Connection, from_id: i64, to_id: i64, kind: &str) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM link_dismissed WHERE from_id = ?1 AND to_id = ?2 AND kind = ?3)",
        params![from_id, to_id, kind],
        |r| r.get(0),
    )?)
}

fn put_link(
    conn: &Connection,
    from_id: i64,
    to_id: i64,
    kind: &str,
    origin: &str,
    now: &str,
) -> Result<()> {
    // Liên kết đã có thì chỉ nâng lên `manual` khi sếp thêm; không hạ bản của sếp xuống `ai`.
    conn.execute(
        "INSERT INTO link (from_id, to_id, kind, position, origin, created_at)
         VALUES (?1, ?2, ?3, NULL, ?4, ?5)
         ON CONFLICT (from_id, to_id, kind) DO UPDATE SET origin = 'manual'
         WHERE excluded.origin = 'manual'",
        params![from_id, to_id, kind, origin, now],
    )?;
    Ok(())
}

/// Sếp thêm liên kết `kind` (một trong [`MANUAL_LINK_KINDS`]) từ `from_id` tới `to_id`. Liên kết
/// «dễ nhầm» luôn thêm cả hai chiều. Thêm lại liên kết đã gỡ thì bỏ dấu «đã gỡ». Thêm `prerequisite`
/// cho cặp đang là «nên học trước» là sếp xác nhận: liên kết chuyển sang loại chặn.
pub fn add_manual_link(
    conn: &Connection,
    from_id: i64,
    to_id: i64,
    kind: &str,
    now: &str,
) -> Result<std::result::Result<(), LinkError>> {
    if !MANUAL_LINK_KINDS.contains(&kind) {
        return Ok(Err(LinkError::BadKind));
    }
    if !is_grammar(conn, from_id)? || !is_grammar(conn, to_id)? {
        return Ok(Err(LinkError::NotGrammar));
    }
    if from_id == to_id {
        return Ok(Err(LinkError::SelfLink));
    }
    if symmetric(kind) {
        for (a, b) in [(from_id, to_id), (to_id, from_id)] {
            put_link(conn, a, b, kind, ORIGIN_MANUAL, now)?;
            clear_dismissed(conn, a, b, kind)?;
        }
        return Ok(Ok(()));
    }
    let (cycle, cap) = match kind {
        k if k == LINK_PREREQUISITE => (
            prerequisite_reaches(conn, to_id, from_id)?,
            MAX_PREREQUISITES,
        ),
        k if k == LINK_RECOMMENDED_BEFORE => {
            (order_reaches(conn, to_id, from_id)?, MAX_PREREQUISITES)
        }
        _ => (false, MAX_RELATED),
    };
    if cycle {
        return Ok(Err(LinkError::Cycle));
    }
    let have = super::links_from(conn, from_id, kind)?;
    if !have.contains(&to_id) && have.len() >= cap {
        return Ok(Err(LinkError::TooMany));
    }
    put_link(conn, from_id, to_id, kind, ORIGIN_MANUAL, now)?;
    clear_dismissed(conn, from_id, to_id, kind)?;
    if kind == LINK_PREREQUISITE {
        // Xác nhận: bỏ bản «nên học trước» cùng cặp để không hiện hai lần.
        conn.execute(
            "DELETE FROM link WHERE from_id = ?1 AND to_id = ?2 AND kind = ?3",
            params![from_id, to_id, LINK_RECOMMENDED_BEFORE],
        )?;
    }
    Ok(Ok(()))
}

/// Sếp gỡ một liên kết (liên kết «dễ nhầm» gỡ cả hai chiều). Thao tác gỡ được ghi nhận «đã gỡ»
/// (cả liên kết AI đề xuất lẫn liên kết sếp tự thêm) để AI soạn lại không thêm lại. Trả `true` nếu có liên kết bị gỡ.
pub fn remove_link(
    conn: &Connection,
    from_id: i64,
    to_id: i64,
    kind: &str,
    now: &str,
) -> Result<bool> {
    let pairs: Vec<(i64, i64)> = if symmetric(kind) {
        vec![(from_id, to_id), (to_id, from_id)]
    } else {
        vec![(from_id, to_id)]
    };
    let mut removed = false;
    for (a, b) in pairs {
        let n = conn.execute(
            "DELETE FROM link WHERE from_id = ?1 AND to_id = ?2 AND kind = ?3",
            params![a, b, kind],
        )?;
        if n == 0 {
            continue;
        }
        // Gỡ liên kết nào (AI đề xuất hay sếp tự thêm) cũng được nhớ để AI không thêm lại.
        conn.execute(
            "INSERT INTO link_dismissed (from_id, to_id, kind, created_at)
             VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO NOTHING",
            params![a, b, kind, now],
        )?;
        removed = true;
    }
    Ok(removed)
}

/// Ghi các mẫu «nên học trước» do AI đề xuất (`recommended_before`, không chặn lộ trình): thay các
/// liên kết `ai` cũ của mẫu (liên kết sếp thêm giữ nguyên, liên kết sếp đã gỡ không thêm lại, cặp sếp
/// đã xác nhận là «cần biết trước» bỏ qua). `Err(chữ)` khi một đề xuất tạo vòng thứ tự học; khi đó
/// chưa ghi gì (kiểm hết rồi mới ghi).
pub fn set_ai_recommended(
    conn: &Connection,
    item_id: i64,
    ids: &[i64],
    now: &str,
) -> Result<std::result::Result<(), String>> {
    for &to in ids {
        if to == item_id {
            return Ok(Err("mẫu không thể tự là điều kiện của chính nó".to_string()));
        }
        if !is_grammar(conn, to)? {
            return Ok(Err(format!("mục {to} không phải mẫu ngữ pháp trong kho")));
        }
        if order_reaches(conn, to, item_id)? {
            return Ok(Err(format!(
                "mẫu nên học trước {to} tạo vòng với mẫu {item_id}"
            )));
        }
    }
    set_ai_links(
        conn,
        item_id,
        LINK_RECOMMENDED_BEFORE,
        ids,
        MAX_PREREQUISITES,
        now,
    )
    .map(|()| Ok(()))
}

/// Ghi liên kết một chiều loại `kind` do AI đề xuất (thay bản `ai` cũ, giữ bản sếp thêm, bỏ cặp sếp
/// đã gỡ hoặc đã có ở loại chặn), tối đa `cap` liên kết của loại đó.
pub fn set_ai_links(
    conn: &Connection,
    item_id: i64,
    kind: &str,
    ids: &[i64],
    cap: usize,
    now: &str,
) -> Result<()> {
    conn.execute(
        "DELETE FROM link WHERE from_id = ?1 AND kind = ?2 AND origin = 'ai'",
        params![item_id, kind],
    )?;
    let have = super::links_from(conn, item_id, kind)?.len();
    let mut room = cap.saturating_sub(have);
    for &to in ids {
        if room == 0 {
            break;
        }
        if to == item_id
            || !is_grammar(conn, to)?
            || is_dismissed(conn, item_id, to, kind)?
            // Sếp đã gỡ cặp này ở loại «cần biết trước»: AI cũng không đề xuất lại là «nên học trước».
            || (kind == LINK_RECOMMENDED_BEFORE
                && is_dismissed(conn, item_id, to, LINK_PREREQUISITE)?)
            || super::has_link(conn, item_id, to, kind)?
            || super::has_link(conn, item_id, to, LINK_PREREQUISITE)?
        {
            continue;
        }
        put_link(conn, item_id, to, kind, ORIGIN_AI, now)?;
        room -= 1;
    }
    Ok(())
}

/// Ghi «sếp từng nhầm» giữa hai mẫu (cả hai chiều): suy từ một lỗi sai đã phân tích, không do AI tự
/// đoán. Không ghi khi sếp đã gỡ cặp này.
pub fn add_personal_confusion(conn: &Connection, a: i64, b: i64, now: &str) -> Result<bool> {
    if a == b || !is_grammar(conn, a)? || !is_grammar(conn, b)? {
        return Ok(false);
    }
    if is_dismissed(conn, a, b, LINK_PERSONAL_CONFUSION)? {
        return Ok(false);
    }
    put_link(conn, a, b, LINK_PERSONAL_CONFUSION, ORIGIN_AI, now)?;
    put_link(conn, b, a, LINK_PERSONAL_CONFUSION, ORIGIN_AI, now)?;
    Ok(true)
}

/// Nối hai mẫu «dễ nhầm» (cả hai chiều, origin `ai`) trừ khi sếp đã gỡ cặp này. Trả `true` khi hai
/// mẫu đang được nối sau lời gọi.
pub fn add_ai_confusable(conn: &Connection, a: i64, b: i64, now: &str) -> Result<bool> {
    if a == b || !is_grammar(conn, a)? || !is_grammar(conn, b)? {
        return Ok(false);
    }
    if is_dismissed(conn, a, b, LINK_CONFUSABLE)? || is_dismissed(conn, b, a, LINK_CONFUSABLE)? {
        return Ok(false);
    }
    put_link(conn, a, b, LINK_CONFUSABLE, ORIGIN_AI, now)?;
    put_link(conn, b, a, LINK_CONFUSABLE, ORIGIN_AI, now)?;
    Ok(true)
}

// ---------------------------------------------------------------------------------------------
// Danh sách ứng viên đưa cho AI

/// Một mẫu để AI chọn.
#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize)]
pub struct Candidate {
    pub id: i64,
    pub pattern: String,
    pub level: Option<i64>,
    pub meaning_en: String,
}

struct Raw {
    cand: Candidate,
    rank: Option<i64>,
}

fn all_grammar(conn: &Connection) -> Result<Vec<Raw>> {
    let mut stmt = conn.prepare(
        "SELECT k.id, k.key, k.jlpt_level, k.sort_rank,
                COALESCE((SELECT value FROM item_field WHERE item_id = k.id AND field = 'meaning_en'), '')
         FROM knowledge_item k
         WHERE k.lang = ?1 AND k.kind = 'grammar' AND k.retired_at IS NULL
         ORDER BY k.id",
    )?;
    let rows = stmt.query_map([LANG_JA], |r| {
        Ok(Raw {
            cand: Candidate {
                id: r.get(0)?,
                pattern: r.get(1)?,
                level: r.get(2)?,
                meaning_en: r.get(4)?,
            },
            rank: r.get(3)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Mẫu trong kho có lõi (mẫu bỏ «〜») xuất hiện nguyên văn trong `text`, lõi dài trước (lõi ngắn
/// như «に» khớp gần như mọi câu nên xếp sau), tối đa `cap`. Dùng làm danh sách cho AI chọn khi rút
/// mẫu từ tài liệu: AI chỉ được chọn trong danh sách này.
pub fn candidates_in_text(conn: &Connection, text: &str, cap: usize) -> Result<Vec<Candidate>> {
    let mut found: Vec<(usize, Option<i64>, Raw)> = all_grammar(conn)?
        .into_iter()
        .filter_map(|r| {
            let core = core_of(&r.cand.pattern);
            if core.is_empty() || !text.contains(core.as_str()) {
                return None;
            }
            Some((core.chars().count(), r.cand.level, r))
        })
        .collect();
    found.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then(b.1.unwrap_or(0).cmp(&a.1.unwrap_or(0)))
            .then(a.2.cand.id.cmp(&b.2.cand.id))
    });
    Ok(found
        .into_iter()
        .take(cap)
        .map(|(_, _, r)| r.cand)
        .collect())
}

/// Mẫu có thể là «cần biết trước» của `item_id`: cấp dễ hơn, hoặc cùng cấp nhưng đứng trước trong
/// thứ tự học; gần mẫu này nhất trước, tối đa `cap`.
pub fn prerequisite_candidates(
    conn: &Connection,
    item_id: i64,
    cap: usize,
) -> Result<Vec<Candidate>> {
    let all = all_grammar(conn)?;
    let Some(me) = all.iter().find(|r| r.cand.id == item_id) else {
        return Ok(Vec::new());
    };
    let (my_level, my_rank) = (me.cand.level, me.rank);
    let mut found: Vec<&Raw> = all
        .iter()
        .filter(|r| {
            if r.cand.id == item_id {
                return false;
            }
            match (r.cand.level, my_level) {
                (Some(l), Some(m)) if l > m => true,
                (Some(l), Some(m)) if l == m => match (r.rank, my_rank) {
                    (Some(a), Some(b)) => a < b,
                    _ => false,
                },
                _ => false,
            }
        })
        .collect();
    // Cấp gần nhất trước (cấp số nhỏ hơn = khó hơn, gần mẫu này hơn); cùng cấp thì mẫu đứng sát trước.
    found.sort_by_key(|r| {
        (
            r.cand.level.unwrap_or(0),
            std::cmp::Reverse(r.rank.unwrap_or(0)),
        )
    });
    Ok(found
        .into_iter()
        .take(cap)
        .map(|r| r.cand.clone())
        .collect())
}

/// Mẫu có thể bị nhầm với `item_id`: ưu tiên mẫu hiện trong câu sếp trả lời (`given`), rồi mẫu đã
/// nối «dễ nhầm», rồi mẫu cùng cấp gần nhau theo thứ tự học, cuối cùng mẫu cấp kề. Tối đa `cap`.
pub fn confusion_candidates(
    conn: &Connection,
    item_id: i64,
    given: &str,
    cap: usize,
) -> Result<Vec<Candidate>> {
    let all = all_grammar(conn)?;
    let Some(me) = all.iter().find(|r| r.cand.id == item_id) else {
        return Ok(Vec::new());
    };
    let (my_level, my_rank) = (me.cand.level, me.rank);
    let linked_ids: HashSet<i64> = super::links_from(conn, item_id, LINK_CONFUSABLE)?
        .into_iter()
        .collect();
    let given = given.trim();
    let mut found: Vec<(u8, u8, i64, i64, &Raw)> = Vec::new();
    for r in &all {
        if r.cand.id == item_id {
            continue;
        }
        let level_gap = match (r.cand.level, my_level) {
            (Some(a), Some(b)) => (a - b).abs(),
            _ => 2,
        };
        let core = core_of(&r.cand.pattern);
        let mentioned = !core.is_empty()
            && !given.is_empty()
            && (given == core || (core.chars().count() >= 2 && given.contains(&core)));
        if level_gap > 1 && !mentioned && !linked_ids.contains(&r.cand.id) {
            continue;
        }
        let rank_gap = match (r.rank, my_rank) {
            (Some(a), Some(b)) => (a - b).abs(),
            _ => i64::MAX / 2,
        };
        found.push((
            u8::from(!mentioned),
            u8::from(!linked_ids.contains(&r.cand.id)),
            level_gap,
            rank_gap,
            r,
        ));
    }
    found.sort_by_key(|f| (f.0, f.1, f.2, f.3, f.4.cand.id));
    Ok(found
        .into_iter()
        .take(cap)
        .map(|f| f.4.cand.clone())
        .collect())
}

// ---------------------------------------------------------------------------------------------
// Bài đối chiếu

/// Giải thích so sánh hai mẫu (AI soạn).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ContrastNote {
    pub other_id: i64,
    pub other_pattern: String,
    pub explanation_vi: String,
}

fn ordered(a: i64, b: i64) -> (i64, i64) {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

pub fn set_contrast_note(
    conn: &Connection,
    a: i64,
    b: i64,
    explanation_vi: &str,
    now: &str,
) -> Result<()> {
    let (lo, hi) = ordered(a, b);
    conn.execute(
        "INSERT INTO contrast_note (item_a, item_b, explanation_vi, created_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (item_a, item_b) DO UPDATE SET explanation_vi = excluded.explanation_vi",
        params![lo, hi, explanation_vi, now],
    )?;
    Ok(())
}

pub fn contrast_note(conn: &Connection, a: i64, b: i64) -> Result<Option<String>> {
    let (lo, hi) = ordered(a, b);
    Ok(conn
        .query_row(
            "SELECT explanation_vi FROM contrast_note WHERE item_a = ?1 AND item_b = ?2",
            params![lo, hi],
            |r| r.get(0),
        )
        .ok())
}

/// Các cặp dễ nhầm của một mẫu kèm giải thích đối chiếu (nếu đã có).
pub fn contrasts_of(conn: &Connection, item_id: i64) -> Result<Vec<ContrastNote>> {
    let mut out = Vec::new();
    for other in linked(conn, item_id, LINK_CONFUSABLE)? {
        if let Some(text) = contrast_note(conn, item_id, other.id)? {
            out.push(ContrastNote {
                other_id: other.id,
                other_pattern: other.pattern,
                explanation_vi: text,
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{upsert_item, ItemSpec};
    use crate::db;

    const NOW: &str = "2026-12-01T02:00:00.000Z";

    #[test]
    fn display_pattern_drops_the_english_note() {
        assert_eq!(
            display_pattern("〜に（indirect object）", Some("đối tượng gián tiếp")),
            "〜に（đối tượng gián tiếp）"
        );
        assert_eq!(display_pattern("〜に（indirect object）", None), "〜に");
        assert_eq!(display_pattern("〜に（time）", Some("  ")), "〜に");
        // Ngoặc chỉ có chữ Nhật không phải ghi chú: giữ nguyên.
        assert_eq!(display_pattern("〜場合（は）", Some("x")), "〜場合（は）");
        assert_eq!(display_pattern("〜は", None), "〜は");
    }

    fn g(conn: &Connection, key: &str, level: i64, rank: i64) -> i64 {
        upsert_item(
            conn,
            &ItemSpec {
                lang: LANG_JA,
                kind: KIND_GRAMMAR,
                key,
                jlpt_level: Some(level),
                is_common: false,
                sort_rank: Some(rank),
                source_ref: None,
            },
            NOW,
        )
        .unwrap()
    }

    #[test]
    fn saved_text_with_english_noted_keys_is_shown_localized() {
        let conn = db::open_in_memory().unwrap();
        let freq = g(&conn, "〜に（frequency）", 5, 1);
        g(&conn, "〜に（time）", 5, 2);
        g(&conn, "〜ので", 5, 3);
        conn.execute(
            "INSERT INTO item_field (item_id, field, value, origin, updated_at)
             VALUES (?1, ?2, 'tần suất', 'manual', ?3)",
            params![freq, FIELD_LABEL_VI, NOW],
        )
        .unwrap();
        let keys = english_noted_keys(&conn).unwrap();
        assert_eq!(keys.len(), 2, "{keys:?}");
        assert_eq!(
            localize_with(
                &keys,
                "chỉ dùng được 〜に（frequency） khi có gợi ý; 〜に（time） vững; 〜ので"
            ),
            "chỉ dùng được 〜に（tần suất） khi có gợi ý; 〜に vững; 〜ので"
        );
    }

    #[test]
    fn core_drops_the_leading_tilde() {
        assert_eq!(core_of("〜ので"), "ので");
        assert_eq!(core_of("～ために"), "ために");
        assert_eq!(core_of("ので"), "ので");
    }

    #[test]
    fn core_drops_bracketed_notes_and_optional_parts() {
        // Ghi chú phân biệt của OpenJLPT.
        assert_eq!(core_of("〜が（subject）"), "が");
        assert_eq!(
            core_of("〜くらい / 〜ぐらい（approximately）"),
            "くらい / 〜ぐらい"
        );
        // Phần có thể bỏ ở cuối, ở giữa, ở đầu; cả ngoặc nửa độ rộng.
        assert_eq!(core_of("〜場合（は）"), "場合");
        assert_eq!(core_of("〜なくして(は)"), "なくして");
        assert_eq!(core_of("〜（よ）うではないか"), "うではないか");
        assert_eq!(core_of("〜(よ)うと思う"), "うと思う");
        // Lõi vẫn là chuỗi con của câu có dạng đầy đủ.
        assert!("行こうと思う".contains(&core_of("〜(よ)うと思う")));
        assert!("あまりに忙しい".contains(&core_of("〜あまり（に）")));
    }

    #[test]
    fn core_keeps_everything_after_an_unclosed_bracket_and_ignores_stray_closers() {
        assert_eq!(core_of("〜ので（note"), "ので（note");
        assert_eq!(core_of("〜ので）"), "ので）");
        assert_eq!(core_of("〜a（b（c）d）e"), "ae");
    }

    #[test]
    fn prerequisite_cycles_are_refused() {
        let conn = db::open_in_memory().unwrap();
        let a = g(&conn, "〜a", 5, 1);
        let b = g(&conn, "〜b", 5, 2);
        let c = g(&conn, "〜c", 4, 1);
        assert_eq!(
            add_manual_link(&conn, b, a, LINK_PREREQUISITE, NOW).unwrap(),
            Ok(())
        );
        assert_eq!(
            add_manual_link(&conn, c, b, LINK_PREREQUISITE, NOW).unwrap(),
            Ok(())
        );
        assert_eq!(
            add_manual_link(&conn, a, c, LINK_PREREQUISITE, NOW).unwrap(),
            Err(LinkError::Cycle)
        );
        assert_eq!(
            add_manual_link(&conn, a, a, LINK_PREREQUISITE, NOW).unwrap(),
            Err(LinkError::SelfLink)
        );
    }

    #[test]
    fn ai_links_are_only_recommended_and_keep_manual_and_dismissed() {
        let conn = db::open_in_memory().unwrap();
        let a = g(&conn, "〜a", 5, 1);
        let b = g(&conn, "〜b", 5, 2);
        let c = g(&conn, "〜c", 5, 3);
        let target = g(&conn, "〜t", 4, 1);
        add_manual_link(&conn, target, a, LINK_PREREQUISITE, NOW)
            .unwrap()
            .unwrap();
        set_ai_recommended(&conn, target, &[b], NOW)
            .unwrap()
            .unwrap();
        let ids = |kind: &str| -> Vec<i64> {
            linked(&conn, target, kind)
                .unwrap()
                .iter()
                .map(|l| l.id)
                .collect()
        };
        // AI đề xuất không thành điều kiện chặn.
        assert_eq!(ids(LINK_PREREQUISITE), [a]);
        assert_eq!(ids(LINK_RECOMMENDED_BEFORE), [b]);
        // Sếp gỡ liên kết AI: soạn lại với [b, c] chỉ thêm c.
        assert!(remove_link(&conn, target, b, LINK_RECOMMENDED_BEFORE, NOW).unwrap());
        set_ai_recommended(&conn, target, &[b, c], NOW)
            .unwrap()
            .unwrap();
        assert_eq!(ids(LINK_RECOMMENDED_BEFORE), [c]);
        assert_eq!(ids(LINK_PREREQUISITE), [a], "liên kết sếp thêm phải còn");
        // Sếp xác nhận c là «cần biết trước»: chuyển sang loại chặn, bỏ bản «nên học trước».
        add_manual_link(&conn, target, c, LINK_PREREQUISITE, NOW)
            .unwrap()
            .unwrap();
        assert!(ids(LINK_RECOMMENDED_BEFORE).is_empty());
        assert!(ids(LINK_PREREQUISITE).contains(&c));
        // AI soạn lại không kéo c về «nên học trước».
        set_ai_recommended(&conn, target, &[c], NOW)
            .unwrap()
            .unwrap();
        assert!(ids(LINK_RECOMMENDED_BEFORE).is_empty());
    }

    #[test]
    fn related_extension_and_personal_confusion_links() {
        let conn = db::open_in_memory().unwrap();
        let a = g(&conn, "〜a", 5, 1);
        let b = g(&conn, "〜b", 5, 2);
        let c = g(&conn, "〜c", 4, 1);
        set_ai_links(&conn, a, LINK_RELATED, &[b, a, c], MAX_RELATED, NOW).unwrap();
        assert_eq!(
            linked(&conn, a, LINK_RELATED).unwrap().len(),
            2,
            "không tự nối chính nó"
        );
        add_manual_link(&conn, a, c, LINK_EXTENSION, NOW)
            .unwrap()
            .unwrap();
        assert_eq!(
            linked(&conn, a, LINK_EXTENSION).unwrap()[0].origin,
            "manual"
        );
        assert!(add_personal_confusion(&conn, a, b, NOW).unwrap());
        assert!(super::super::has_link(&conn, b, a, LINK_PERSONAL_CONFUSION).unwrap());
        // Gỡ cả hai chiều và nhớ đã gỡ.
        assert!(remove_link(&conn, a, b, LINK_PERSONAL_CONFUSION, NOW).unwrap());
        assert!(!super::super::has_link(&conn, b, a, LINK_PERSONAL_CONFUSION).unwrap());
        assert!(!add_personal_confusion(&conn, a, b, NOW).unwrap());
        assert_eq!(
            add_manual_link(&conn, a, b, "personal_confusion", NOW).unwrap(),
            Err(LinkError::BadKind),
            "“sếp từng nhầm” chỉ suy từ lỗi thật"
        );
    }

    #[test]
    fn ai_prerequisite_that_loops_or_points_at_self_is_rejected_without_writing() {
        let conn = db::open_in_memory().unwrap();
        let a = g(&conn, "〜a", 5, 1);
        let b = g(&conn, "〜b", 4, 1);
        add_manual_link(&conn, a, b, LINK_PREREQUISITE, NOW)
            .unwrap()
            .unwrap();
        assert!(set_ai_recommended(&conn, b, &[a], NOW).unwrap().is_err());
        assert!(set_ai_recommended(&conn, b, &[b], NOW).unwrap().is_err());
        assert!(linked(&conn, b, LINK_PREREQUISITE).unwrap().is_empty());
    }

    #[test]
    fn confusable_is_symmetric_and_respects_dismissal() {
        let conn = db::open_in_memory().unwrap();
        let a = g(&conn, "〜から", 5, 1);
        let b = g(&conn, "〜ので", 4, 1);
        assert!(add_ai_confusable(&conn, a, b, NOW).unwrap());
        assert_eq!(linked(&conn, a, LINK_CONFUSABLE).unwrap().len(), 1);
        assert_eq!(linked(&conn, b, LINK_CONFUSABLE).unwrap().len(), 1);
        assert!(remove_link(&conn, a, b, LINK_CONFUSABLE, NOW).unwrap());
        assert!(linked(&conn, b, LINK_CONFUSABLE).unwrap().is_empty());
        assert!(
            !add_ai_confusable(&conn, a, b, NOW).unwrap(),
            "đã gỡ thì AI không nối lại"
        );
        add_manual_link(&conn, a, b, LINK_CONFUSABLE, NOW)
            .unwrap()
            .unwrap();
        assert_eq!(linked(&conn, b, LINK_CONFUSABLE).unwrap().len(), 1);
    }

    #[test]
    fn candidates_prefer_mentioned_then_linked_then_near() {
        let conn = db::open_in_memory().unwrap();
        let me = g(&conn, "〜ので", 4, 3);
        let kara = g(&conn, "〜から", 5, 4);
        let tame = g(&conn, "〜ために", 4, 4);
        let far = g(&conn, "〜ば", 2, 1);
        let c = confusion_candidates(&conn, me, "から", 10).unwrap();
        let ids: Vec<i64> = c.iter().map(|x| x.id).collect();
        assert_eq!(ids[0], kara, "mẫu hiện trong câu trả lời đứng đầu");
        assert!(ids.contains(&tame));
        assert!(!ids.contains(&far), "cấp xa không là ứng viên");
        assert!(!ids.contains(&me));
    }

    #[test]
    fn prerequisite_candidates_only_easier_or_earlier() {
        let conn = db::open_in_memory().unwrap();
        let n5a = g(&conn, "〜a", 5, 1);
        let n4a = g(&conn, "〜b", 4, 1);
        let n4b = g(&conn, "〜c", 4, 2);
        let n3 = g(&conn, "〜d", 3, 1);
        let ids: Vec<i64> = prerequisite_candidates(&conn, n4b, 10)
            .unwrap()
            .iter()
            .map(|c| c.id)
            .collect();
        assert!(ids.contains(&n5a) && ids.contains(&n4a));
        assert!(!ids.contains(&n3) && !ids.contains(&n4b));
    }
}
