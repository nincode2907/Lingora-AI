//! `content`: dữ liệu gốc, đơn vị kiến thức, trường kèm nguồn và bảng liên kết chung.
//!
//! Bảng của module này: `knowledge_item`, `item_field`, `link`, `content_meta`, `lesson`,
//! `lesson_item`, `exercise`, tài liệu (`document`, `document_chunk`, `document_candidate`), bảng tra
//! JMdict `dict_form`, bài đọc (`reading_passage`, `reading_question`).
//! Module khác chỉ đọc nội dung qua các hàm công khai ở đây.

pub mod coverage;
pub mod dictionary;
pub mod document;
pub mod exercise;
pub mod grammar;
pub mod han_viet;
pub mod import;
mod import_grammar;
mod import_jlpt;
mod import_jmdict;
mod import_kanjidic;
mod import_kradfile;
mod import_unihan;
mod json_stream;
pub mod kanji_reading;
pub mod lesson;
pub mod pdf;
pub mod reading;
pub mod sentence;
pub mod topic;
pub mod variant;

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};

pub use import_jlpt::has_kanji;
use serde::Serialize;

pub use import_jlpt::is_kanji;
pub use import_kradfile::display_component;

pub const LANG_JA: &str = "ja";

pub const KIND_WORD: &str = "word";
pub const KIND_KANJI: &str = "kanji";
pub const KIND_COMPONENT: &str = "component";
pub const KIND_SENTENCE: &str = "sentence";
pub const KIND_TOPIC: &str = "topic";
pub const KIND_GRAMMAR: &str = "grammar";
/// Tài liệu sếp nhập (Mốc 4); nội dung ở bảng `document`.
pub const KIND_DOCUMENT: &str = "document";

/// Liên kết từ → kanji có trong từ.
pub const LINK_KANJI_IN_WORD: &str = "kanji_in_word";
/// Liên kết kanji → thành phần cấu tạo.
pub const LINK_COMPONENT: &str = "component";
/// Liên kết câu ví dụ → từ được minh hoạ.
pub const LINK_EXAMPLE_OF: &str = "example_of";
/// Liên kết câu → từng từ trong kho xuất hiện trong câu (`position` là thứ tự thành phần).
pub const LINK_WORD_IN_SENTENCE: &str = "word_in_sentence";
/// Liên kết từ → chủ đề.
pub const LINK_TOPIC: &str = "topic";
/// Mẫu ngữ pháp → mẫu thật sự cần biết trước. Chỉ sếp thêm hoặc xác nhận; chặn bộ xếp lộ trình.
pub const LINK_PREREQUISITE: &str = "prerequisite";
/// Mẫu ngữ pháp → mẫu nên học trước (AI đề xuất hoặc sếp thêm). Chỉ cảnh báo, không chặn.
pub const LINK_RECOMMENDED_BEFORE: &str = "recommended_before";
/// Hai mẫu cùng nhóm kiến thức (một chiều, từ mẫu đang xem).
pub const LINK_RELATED: &str = "related";
/// Mẫu → kiến thức mở rộng nên học sau khi đã nắm mẫu này.
pub const LINK_EXTENSION: &str = "extension";
/// Hai mẫu dễ nhầm; luôn có cả hai chiều.
pub const LINK_CONFUSABLE: &str = "confusable";
/// Hai mẫu sếp thật sự từng nhầm (suy từ lỗi sai đã phân tích); luôn có cả hai chiều.
pub const LINK_PERSONAL_CONFUSION: &str = "personal_confusion";
/// Mục (từ, mẫu ngữ pháp) → tài liệu nguồn mà sếp đã chọn mục đó từ.
pub const LINK_SOURCE_DOCUMENT: &str = "source_document";

pub const ORIGIN_SOURCE: &str = "source";
pub const ORIGIN_AI: &str = "ai";
pub const ORIGIN_MANUAL: &str = "manual";

/// Trường do AI soạn hoặc sếp sửa (từ): nghĩa tiếng Việt (mảng JSON).
pub const FIELD_MEANINGS_VI: &str = "meanings_vi";
/// Âm Hán Việt: của từ là chữ thường («học sinh»); của kanji là mảng JSON (Unihan hoặc sếp sửa).
pub const FIELD_HAN_VIET: &str = "han_viet";
/// Từ: cảnh báo âm Hán Việt dễ hiểu sai nghĩa (chữ rỗng là sếp ghi «không cần cảnh báo»).
pub const FIELD_HAN_VIET_WARNING: &str = "han_viet_warning";
/// Kanji: âm Hán Việt do AI điền cho chữ Unihan không có (mảng JSON). Giữ ở trường riêng để không
/// lẫn với dữ liệu gốc; màn hình ưu tiên `han_viet` và gắn nhãn «AI điền» cho trường này.
pub const FIELD_HAN_VIET_AI: &str = "han_viet_ai";
/// Kanji: mẹo nhớ do Lingora Coach nghĩ ra (không phải nguồn gốc thật của chữ).
pub const FIELD_MNEMONIC: &str = "mnemonic";
/// Câu: bản dịch tiếng Việt.
pub const FIELD_TRANSLATION_VI: &str = "translation_vi";
/// Mẫu ngữ pháp: chính mẫu (ví dụ `〜ので`) và nghĩa tiếng Anh từ dữ liệu gốc.
pub const FIELD_PATTERN: &str = "pattern";
pub const FIELD_MEANING_EN: &str = "meaning_en";
/// Mẫu ngữ pháp: cách ghép, ghi chú và câu ví dụ (nhật, anh) của dữ liệu gốc (OpenJLPT). Bằng tiếng
/// Anh, chỉ để AI dựa vào khi soạn giải thích tiếng Việt; không hiện như nội dung của app.
pub const FIELD_FORMATION: &str = "formation";
pub const FIELD_NOTES: &str = "notes";
pub const FIELD_EXAMPLE_JA: &str = "example_ja";
pub const FIELD_EXAMPLE_EN: &str = "example_en";
/// Mẫu ngữ pháp: giải thích tiếng Việt (AI soạn, sếp sửa tay được) và cách giảng khác khi sai lặp.
pub const FIELD_EXPLANATION_VI: &str = "explanation_vi";
pub const FIELD_EXPLANATION_ALT: &str = "explanation_alt";
/// Mẫu ngữ pháp: bài giảng có cấu trúc (JSON theo khuôn `grammar_lesson`, AI soạn; giải thích
/// `explanation_vi` vẫn giữ làm bản dự phòng), cách giảng khác khi cách trước không hiệu quả, và nhóm
/// chức năng (JSON mảng mã trong [`grammar::GROUPS`]; sếp sửa tay được, AI không ghi đè).
pub const FIELD_LESSON: &str = "lesson";
pub const FIELD_LESSON_ALT: &str = "lesson_alt";
pub const FIELD_GROUPS: &str = "groups";
/// Mẫu ngữ pháp: nghĩa ngắn tiếng Việt cho danh sách (`grammar_gloss`, AI soạn, chỉ origin `ai`) và
/// tiếng Việt của ghi chú trong ngoặc ở khoá mẫu (`〜が（subject）` → «chủ ngữ»). Tách khỏi
/// `meanings_vi` để việc dịch nhanh không làm soạn trước bỏ qua `grammar_enrich`; danh sách ưu tiên
/// `meanings_vi` (soạn kỹ hoặc sếp sửa) rồi mới tới `gloss_vi`.
pub const FIELD_GLOSS_VI: &str = "gloss_vi";
pub const FIELD_LABEL_VI: &str = "label_vi";

/// Hạng gán cho chữ Hán không có hạng tần suất (KANJIDIC2 chỉ xếp hạng khoảng 2.500 chữ).
pub const NO_FREQ_RANK: i64 = 3000;

/// Trường của từ: hạng tần suất KANJIDIC2 của chữ Hán ít gặp nhất trong từ (từ chỉ có kana thì
/// không có trường này). Dùng để xếp thứ tự học và ghi lý do.
pub const FIELD_KANJI_RANK: &str = "kanji_rank";

/// Số chữ chung thành phần hiện trên màn hình kanji cho mỗi thành phần.
pub const SHARED_PER_COMPONENT: usize = 8;
/// Số từ ví dụ hiện trên màn hình kanji.
pub const WORDS_PER_KANJI: i64 = 12;

/// Thông tin để tạo hoặc cập nhật một đơn vị kiến thức.
pub struct ItemSpec<'a> {
    pub lang: &'a str,
    pub kind: &'a str,
    pub key: &'a str,
    pub jlpt_level: Option<i64>,
    pub is_common: bool,
    pub sort_rank: Option<i64>,
    pub source_ref: Option<&'a str>,
}

/// Tạo mục mới hoặc cập nhật các cột lấy từ dữ liệu gốc; trả về id. Mục có mặt trong lần nạp này
/// thì bỏ dấu «không còn trong dữ liệu gốc» (`retired_at`).
pub fn upsert_item(conn: &Connection, spec: &ItemSpec<'_>, now: &str) -> Result<i64> {
    let mut stmt = conn.prepare_cached(
        "INSERT INTO knowledge_item
             (lang, kind, key, jlpt_level, is_common, sort_rank, source_ref, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)
         ON CONFLICT (lang, kind, key) DO UPDATE SET
             jlpt_level = excluded.jlpt_level,
             is_common  = excluded.is_common,
             sort_rank  = excluded.sort_rank,
             source_ref = excluded.source_ref,
             retired_at = NULL,
             updated_at = excluded.updated_at
         RETURNING id",
    )?;
    let id = stmt.query_row(
        params![
            spec.lang,
            spec.kind,
            spec.key,
            spec.jlpt_level,
            spec.is_common,
            spec.sort_rank,
            spec.source_ref,
            now
        ],
        |r| r.get(0),
    )?;
    Ok(id)
}

/// Ghi trường lấy từ dữ liệu gốc. Không ghi đè trường do AI soạn hay sếp sửa tay.
pub fn set_source_field(
    conn: &Connection,
    item_id: i64,
    field: &str,
    value: &str,
    source: &str,
    now: &str,
) -> Result<()> {
    let mut stmt = conn.prepare_cached(
        "INSERT INTO item_field (item_id, field, value, origin, source, updated_at)
         VALUES (?1, ?2, ?3, 'source', ?4, ?5)
         ON CONFLICT (item_id, field) DO UPDATE SET
             value = excluded.value,
             source = excluded.source,
             updated_at = excluded.updated_at
         WHERE item_field.origin = 'source'",
    )?;
    stmt.execute(params![item_id, field, value, source, now])?;
    Ok(())
}

/// Ghi trường do sếp sửa tay. Bản sửa tay luôn thắng khi nạp lại hay khi AI soạn lại.
pub fn set_manual_field(
    conn: &Connection,
    item_id: i64,
    field: &str,
    value: &str,
    now: &str,
) -> Result<()> {
    conn.execute(
        "INSERT INTO item_field (item_id, field, value, origin, source, updated_at)
         VALUES (?1, ?2, ?3, 'manual', NULL, ?4)
         ON CONFLICT (item_id, field) DO UPDATE SET
             value = excluded.value,
             origin = 'manual',
             source = NULL,
             updated_at = excluded.updated_at",
        params![item_id, field, value, now],
    )?;
    Ok(())
}

/// Ghi trường do AI soạn. Chỉ ghi khi trường chưa có hoặc đang là bản AI: không bao giờ ghi đè
/// bản sếp sửa tay hay dữ liệu gốc. Trả `true` khi đã ghi.
pub fn set_ai_field(
    conn: &Connection,
    item_id: i64,
    field: &str,
    value: &str,
    now: &str,
) -> Result<bool> {
    let n = conn.execute(
        "INSERT INTO item_field (item_id, field, value, origin, source, updated_at)
         VALUES (?1, ?2, ?3, 'ai', 'codex', ?4)
         ON CONFLICT (item_id, field) DO UPDATE SET
             value = excluded.value,
             updated_at = excluded.updated_at
         WHERE item_field.origin = 'ai'",
        params![item_id, field, value, now],
    )?;
    Ok(n > 0)
}

/// Ghi trường do AI soạn kèm tên nguồn riêng (ví dụ `document` cho nghĩa soạn theo ngữ cảnh tài
/// liệu). Cùng luật với [`set_ai_field`]: không ghi đè bản sửa tay hay dữ liệu gốc.
pub fn set_ai_field_from(
    conn: &Connection,
    item_id: i64,
    field: &str,
    value: &str,
    source: &str,
    now: &str,
) -> Result<bool> {
    let n = conn.execute(
        "INSERT INTO item_field (item_id, field, value, origin, source, updated_at)
         VALUES (?1, ?2, ?3, 'ai', ?4, ?5)
         ON CONFLICT (item_id, field) DO UPDATE SET
             value = excluded.value,
             source = excluded.source,
             updated_at = excluded.updated_at
         WHERE item_field.origin = 'ai'",
        params![item_id, field, value, source, now],
    )?;
    Ok(n > 0)
}

/// Nguồn chi tiết (cột `source`) của một trường, ví dụ `codex`, `document`, `jmdict`.
pub fn field_source(conn: &Connection, item_id: i64, field: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT source FROM item_field WHERE item_id = ?1 AND field = ?2",
            params![item_id, field],
            |r| r.get::<_, Option<String>>(0),
        )
        .optional()?
        .flatten())
}

/// Kiểu giá trị của một trường sửa tay được.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldFormat {
    /// Mảng JSON các chuỗi (mỗi phần tử một nghĩa hoặc một âm).
    List,
    /// Một chuỗi.
    Text,
    /// Mảng mã nhóm chức năng, chỉ trong [`grammar::GROUPS`] (có thể rỗng).
    Groups,
}

/// Trường sếp được sửa tay, theo loại mục.
pub const EDITABLE_FIELDS: &[(&str, &str, FieldFormat)] = &[
    (KIND_WORD, FIELD_MEANINGS_VI, FieldFormat::List),
    (KIND_WORD, FIELD_HAN_VIET, FieldFormat::Text),
    (KIND_WORD, FIELD_HAN_VIET_WARNING, FieldFormat::Text),
    (KIND_KANJI, FIELD_MEANINGS_VI, FieldFormat::List),
    (KIND_KANJI, FIELD_HAN_VIET, FieldFormat::List),
    (KIND_KANJI, FIELD_MNEMONIC, FieldFormat::Text),
    (KIND_SENTENCE, FIELD_TRANSLATION_VI, FieldFormat::Text),
    (KIND_GRAMMAR, FIELD_MEANINGS_VI, FieldFormat::List),
    (KIND_GRAMMAR, FIELD_EXPLANATION_VI, FieldFormat::Text),
    (KIND_GRAMMAR, FIELD_GROUPS, FieldFormat::Groups),
];

pub fn editable_format(kind: &str, field: &str) -> Option<FieldFormat> {
    EDITABLE_FIELDS
        .iter()
        .find(|(k, f, _)| *k == kind && *f == field)
        .map(|(_, _, fmt)| *fmt)
}

/// Lỗi khi sếp sửa tay một trường.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError {
    NoItem,
    NotEditable,
    BadValue(String),
}

/// Độ dài tối đa (số ký tự) của một giá trị sửa tay.
pub const MAX_MANUAL_CHARS: usize = 1000;

/// Sếp sửa tay một trường. `value` là chuỗi (trường chữ) hoặc mảng chuỗi (trường danh sách; nhận
/// cả một chuỗi, tách theo dấu `;` hoặc xuống dòng). Trả giá trị đã lưu.
pub fn edit_field(
    conn: &Connection,
    item_id: i64,
    field: &str,
    value: &serde_json::Value,
    now: &str,
) -> Result<std::result::Result<String, EditError>> {
    let Some(item) = item_by_id(conn, item_id)? else {
        return Ok(Err(EditError::NoItem));
    };
    let Some(format) = editable_format(&item.kind, field) else {
        return Ok(Err(EditError::NotEditable));
    };
    let stored = match normalize_manual(format, value) {
        Ok(v) => v,
        Err(e) => return Ok(Err(EditError::BadValue(e))),
    };
    set_manual_field(conn, item_id, field, &stored, now)?;
    Ok(Ok(stored))
}

fn normalize_manual(
    format: FieldFormat,
    value: &serde_json::Value,
) -> std::result::Result<String, String> {
    use serde_json::Value;
    match format {
        FieldFormat::Text => match value {
            Value::String(s) => {
                let t = s.trim();
                if t.chars().count() > MAX_MANUAL_CHARS {
                    return Err(format!("tối đa {MAX_MANUAL_CHARS} ký tự"));
                }
                Ok(t.to_string())
            }
            _ => Err("giá trị phải là chuỗi".to_string()),
        },
        FieldFormat::Groups => {
            let Value::Array(items) = value else {
                return Err("giá trị phải là mảng mã nhóm".to_string());
            };
            let mut out: Vec<String> = Vec::new();
            for v in items {
                let Some(g) = v.as_str().map(str::trim) else {
                    return Err("mỗi phần tử phải là chuỗi".to_string());
                };
                if grammar::group_label(g).is_none() {
                    return Err(format!("nhóm “{g}” không có trong danh sách nhóm cố định"));
                }
                if !out.iter().any(|x| x == g) {
                    out.push(g.to_string());
                }
            }
            Ok(serde_json::to_string(&out).map_err(|e| e.to_string())?)
        }
        FieldFormat::List => {
            let parts: Vec<String> = match value {
                Value::String(s) => s.split([';', '\n']).map(|p| p.trim().to_string()).collect(),
                Value::Array(items) => {
                    let mut out = Vec::new();
                    for v in items {
                        match v {
                            Value::String(s) => out.push(s.trim().to_string()),
                            _ => return Err("mỗi phần tử phải là chuỗi".to_string()),
                        }
                    }
                    out
                }
                _ => return Err("giá trị phải là chuỗi hoặc mảng chuỗi".to_string()),
            };
            let mut seen = HashSet::new();
            let parts: Vec<String> = parts
                .into_iter()
                .filter(|p| !p.is_empty() && seen.insert(p.clone()))
                .collect();
            if parts.iter().map(|p| p.chars().count()).sum::<usize>() > MAX_MANUAL_CHARS {
                return Err(format!("tối đa {MAX_MANUAL_CHARS} ký tự"));
            }
            Ok(serde_json::to_string(&parts).map_err(|e| e.to_string())?)
        }
    }
}

/// Id các mục đã có trường `field` (ví dụ mẫu đã có bài giảng).
pub fn items_with_field(conn: &Connection, field: &str) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare_cached("SELECT item_id FROM item_field WHERE field = ?1")?;
    let rows = stmt.query_map([field], |r| r.get(0))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Giá trị và nguồn (`source`, `ai`, `manual`) của một trường.
pub fn field_with_origin(
    conn: &Connection,
    item_id: i64,
    field: &str,
) -> Result<Option<(String, String)>> {
    Ok(conn
        .query_row(
            "SELECT value, origin FROM item_field WHERE item_id = ?1 AND field = ?2",
            params![item_id, field],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()?)
}

/// Thêm liên kết (nếu đã có thì chỉ cập nhật thứ tự của liên kết lấy từ dữ liệu gốc).
pub fn add_link(
    conn: &Connection,
    from_id: i64,
    to_id: i64,
    kind: &str,
    position: Option<i64>,
    now: &str,
) -> Result<()> {
    let mut stmt = conn.prepare_cached(
        "INSERT INTO link (from_id, to_id, kind, position, origin, created_at)
         VALUES (?1, ?2, ?3, ?4, 'source', ?5)
         ON CONFLICT (from_id, to_id, kind) DO UPDATE SET position = excluded.position
         WHERE link.origin = 'source'",
    )?;
    stmt.execute(params![from_id, to_id, kind, position, now])?;
    Ok(())
}

/// Thêm liên kết kèm nguồn (`ai` cho liên kết do app dựng từ kết quả AI). Liên kết đã có thì
/// giữ nguyên.
pub fn add_link_with_origin(
    conn: &Connection,
    from_id: i64,
    to_id: i64,
    kind: &str,
    position: Option<i64>,
    origin: &str,
    now: &str,
) -> Result<()> {
    conn.execute(
        "INSERT INTO link (from_id, to_id, kind, position, origin, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (from_id, to_id, kind) DO NOTHING",
        params![from_id, to_id, kind, position, origin, now],
    )?;
    Ok(())
}

/// Đích của các liên kết đi ra từ một mục, theo thứ tự `position`.
pub fn links_from(conn: &Connection, from_id: i64, kind: &str) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare_cached(
        "SELECT to_id FROM link WHERE from_id = ?1 AND kind = ?2 ORDER BY position, to_id",
    )?;
    let rows = stmt.query_map(params![from_id, kind], |r| r.get::<_, i64>(0))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Nguồn của các liên kết đi tới một mục, theo thứ tự `position`.
pub fn links_to(conn: &Connection, to_id: i64, kind: &str) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare_cached(
        "SELECT from_id FROM link WHERE to_id = ?1 AND kind = ?2 ORDER BY position, from_id",
    )?;
    let rows = stmt.query_map(params![to_id, kind], |r| r.get::<_, i64>(0))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Liên kết thuộc các loại `kinds` có ít nhất một đầu trong `ids`: (từ, tới, loại), theo thứ tự.
pub fn links_touching(
    conn: &Connection,
    ids: &[i64],
    kinds: &[&str],
) -> Result<Vec<(i64, i64, String)>> {
    links_touching_in(conn, "link", ids, kinds)
}

/// Cặp sếp đã gạt (`link_dismissed`) có ít nhất một đầu trong `ids`.
pub fn dismissed_touching(conn: &Connection, ids: &[i64]) -> Result<Vec<(i64, i64, String)>> {
    links_touching_in(conn, "link_dismissed", ids, &[])
}

fn links_touching_in(
    conn: &Connection,
    table: &str,
    ids: &[i64],
    kinds: &[&str],
) -> Result<Vec<(i64, i64, String)>> {
    let mut out = Vec::new();
    if ids.is_empty() {
        return Ok(out);
    }
    let marks = vec!["?"; ids.len()].join(",");
    let kind_filter = if kinds.is_empty() {
        String::new()
    } else {
        format!(" AND kind IN ({})", vec!["?"; kinds.len()].join(","))
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT from_id, to_id, kind FROM {table}
         WHERE (from_id IN ({marks}) OR to_id IN ({marks})){kind_filter}
         ORDER BY from_id, to_id, kind"
    ))?;
    let mut args: Vec<rusqlite::types::Value> = Vec::new();
    for _ in 0..2 {
        args.extend(ids.iter().map(|i| rusqlite::types::Value::Integer(*i)));
    }
    args.extend(
        kinds
            .iter()
            .map(|k| rusqlite::types::Value::Text(k.to_string())),
    );
    let rows = stmt.query_map(rusqlite::params_from_iter(args), |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
    })?;
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn has_link(conn: &Connection, from_id: i64, to_id: i64, kind: &str) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM link WHERE from_id = ?1 AND to_id = ?2 AND kind = ?3)",
        params![from_id, to_id, kind],
        |r| r.get(0),
    )?)
}

pub fn item_id(conn: &Connection, lang: &str, kind: &str, key: &str) -> Result<Option<i64>> {
    Ok(conn
        .query_row(
            "SELECT id FROM knowledge_item WHERE lang = ?1 AND kind = ?2 AND key = ?3",
            params![lang, kind, key],
            |r| r.get(0),
        )
        .optional()?)
}

/// Đánh dấu «không còn trong dữ liệu gốc» mọi mục cùng ngôn ngữ và loại không nằm trong `keep`
/// (mục đã đánh dấu thì giữ mốc cũ). Không xoá mục: thẻ ôn, nhật ký và trạng thái vẫn giữ.
/// Trả về số mục vừa bị đánh dấu.
pub fn retire_missing(
    conn: &Connection,
    lang: &str,
    kind: &str,
    keep: &HashSet<i64>,
    now: &str,
) -> Result<usize> {
    let mut active = Vec::new();
    {
        let mut stmt = conn.prepare(
            "SELECT id FROM knowledge_item WHERE lang = ?1 AND kind = ?2 AND retired_at IS NULL",
        )?;
        let rows = stmt.query_map(params![lang, kind], |r| r.get::<_, i64>(0))?;
        for row in rows {
            active.push(row?);
        }
    }
    let mut update = conn.prepare_cached(
        "UPDATE knowledge_item SET retired_at = ?2, updated_at = ?2 WHERE id = ?1",
    )?;
    let mut retired = 0;
    for id in active.into_iter().filter(|id| !keep.contains(id)) {
        update.execute(params![id, now])?;
        retired += 1;
    }
    Ok(retired)
}

/// Mục đã bị đánh dấu «không còn trong dữ liệu gốc»: không là ứng viên bài mới, không vào hàng
/// đợi ôn, không nhận lượt trả lời mới.
pub fn retired_items(conn: &Connection) -> Result<HashSet<i64>> {
    let mut stmt = conn.prepare("SELECT id FROM knowledge_item WHERE retired_at IS NOT NULL")?;
    let rows = stmt.query_map([], |r| r.get::<_, i64>(0))?;
    let mut out = HashSet::new();
    for row in rows {
        out.insert(row?);
    }
    Ok(out)
}

pub fn is_retired(conn: &Connection, id: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM knowledge_item WHERE id = ?1 AND retired_at IS NOT NULL)",
        [id],
        |r| r.get(0),
    )?)
}

/// Loại (`word`, `kanji`...) của một mục.
pub fn item_kind(conn: &Connection, id: i64) -> Result<Option<String>> {
    Ok(conn
        .query_row("SELECT kind FROM knowledge_item WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .optional()?)
}

/// Khoá (`key`) của một mục: chữ của kanji, `chữ viết|cách đọc` của từ.
pub fn item_key(conn: &Connection, id: i64) -> Result<Option<String>> {
    Ok(conn
        .query_row("SELECT key FROM knowledge_item WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .optional()?)
}

/// Cấp JLPT của một mục (`None` khi không có mục hoặc mục ngoài danh sách JLPT).
pub fn jlpt_level_of(conn: &Connection, id: i64) -> Result<Option<i64>> {
    Ok(item_by_id(conn, id)?.and_then(|i| i.jlpt_level))
}

pub fn item_exists(conn: &Connection, id: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM knowledge_item WHERE id = ?1)",
        [id],
        |r| r.get(0),
    )?)
}

/// Bảng tra `key → id` của mọi mục cùng ngôn ngữ và loại.
pub fn ids_by_key(conn: &Connection, lang: &str, kind: &str) -> Result<HashMap<String, i64>> {
    let mut stmt =
        conn.prepare("SELECT key, id FROM knowledge_item WHERE lang = ?1 AND kind = ?2")?;
    let rows = stmt.query_map(params![lang, kind], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
    })?;
    let mut out = HashMap::new();
    for row in rows {
        let (k, v): (String, i64) = row?;
        out.insert(k, v);
    }
    Ok(out)
}

pub fn count_items(conn: &Connection, kind: &str) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM knowledge_item WHERE kind = ?1",
        [kind],
        |r| r.get(0),
    )?)
}

/// Số từ còn trong dữ liệu gốc ở một cấp JLPT (chỉ tính từ thông dụng nếu `common_only`).
pub fn count_words(conn: &Connection, level: i64, common_only: bool) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM knowledge_item
         WHERE kind = 'word' AND jlpt_level = ?1 AND (?2 = 0 OR is_common = 1)
           AND retired_at IS NULL",
        params![level, common_only],
        |r| r.get(0),
    )?)
}

pub fn get_meta(conn: &Connection, key: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT value FROM content_meta WHERE key = ?1",
            [key],
            |r| r.get(0),
        )
        .optional()?)
}

pub fn set_meta(conn: &Connection, key: &str, value: &str, now: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO content_meta (key, value, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        params![key, value, now],
    )?;
    Ok(())
}

pub fn delete_meta(conn: &Connection, key: &str) -> Result<()> {
    conn.execute("DELETE FROM content_meta WHERE key = ?1", [key])?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Đọc trường

/// Mọi trường của một mục: `field → value`.
pub fn fields(conn: &Connection, item_id: i64) -> Result<HashMap<String, String>> {
    let mut stmt = conn.prepare_cached("SELECT field, value FROM item_field WHERE item_id = ?1")?;
    let rows = stmt.query_map([item_id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    let mut out = HashMap::new();
    for row in rows {
        let (k, v): (String, String) = row?;
        out.insert(k, v);
    }
    Ok(out)
}

/// Lần ghi gần nhất của một trường (`updated_at`), dùng làm “phiên bản” của nội dung trường đó.
pub fn field_updated_at(conn: &Connection, item_id: i64, field: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT updated_at FROM item_field WHERE item_id = ?1 AND field = ?2",
            params![item_id, field],
            |r| r.get(0),
        )
        .optional()?)
}

/// Mọi trường của một mục kèm nguồn: `field → (value, origin)`.
pub fn fields_with_origin(
    conn: &Connection,
    item_id: i64,
) -> Result<HashMap<String, (String, String)>> {
    let mut stmt =
        conn.prepare_cached("SELECT field, value, origin FROM item_field WHERE item_id = ?1")?;
    let rows = stmt.query_map([item_id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
        ))
    })?;
    let mut out = HashMap::new();
    for row in rows {
        let (k, v, o) = row?;
        out.insert(k, (v, o));
    }
    Ok(out)
}

/// Một giá trị hiển thị kèm nguồn: `source` (dữ liệu gốc), `ai` (Lingora Coach soạn), `manual`
/// (sếp sửa tay).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Sourced<T> {
    pub value: T,
    pub origin: String,
}

fn sourced_list(
    map: &HashMap<String, (String, String)>,
    key: &str,
) -> Option<Sourced<Vec<String>>> {
    let (v, o) = map.get(key)?;
    let value = serde_json::from_str::<Vec<String>>(v).ok()?;
    Some(Sourced {
        value,
        origin: o.clone(),
    })
}

fn sourced_text(map: &HashMap<String, (String, String)>, key: &str) -> Option<Sourced<String>> {
    let (v, o) = map.get(key)?;
    Some(Sourced {
        value: v.clone(),
        origin: o.clone(),
    })
}

/// Trường của nhiều mục một lần.
fn fields_many(conn: &Connection, ids: &[i64]) -> Result<HashMap<i64, HashMap<String, String>>> {
    let ids_json = serde_json::to_string(ids)?;
    let mut stmt = conn.prepare_cached(
        "SELECT item_id, field, value FROM item_field
         WHERE item_id IN (SELECT value FROM json_each(?1))",
    )?;
    let rows = stmt.query_map([ids_json], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
        ))
    })?;
    let mut out: HashMap<i64, HashMap<String, String>> = HashMap::new();
    for row in rows {
        let (id, k, v): (i64, String, String) = row?;
        out.entry(id).or_default().insert(k, v);
    }
    Ok(out)
}

fn list_field(map: &HashMap<String, String>, key: &str) -> Vec<String> {
    map.get(key)
        .and_then(|v| serde_json::from_str::<Vec<String>>(v).ok())
        .unwrap_or_default()
}

fn int_field(map: &HashMap<String, String>, key: &str) -> Option<i64> {
    map.get(key).and_then(|v| v.trim().parse().ok())
}

fn text_field(map: &HashMap<String, String>, key: &str) -> Option<String> {
    map.get(key).cloned()
}

struct ItemRow {
    id: i64,
    kind: String,
    key: String,
    jlpt_level: Option<i64>,
    is_common: bool,
}

/// Nhãn ngắn để hiện một mục trong danh sách: chữ, cách đọc (từ), nghĩa ngắn.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ItemLabel {
    pub item_id: i64,
    pub kind: String,
    pub text: String,
    /// Cách đọc của từ (bỏ khi trùng chữ viết).
    pub reading: Option<String>,
    /// Nghĩa tiếng Việt đầu tiên nếu có, không thì nghĩa tiếng Anh đầu tiên của dữ liệu gốc.
    pub meaning: Option<String>,
}

/// Nghĩa tiếng Việt của một chữ Hán (đã lưu, AI soạn hoặc sếp sửa) để làm câu «chọn nghĩa» cho thẻ
/// kanji; `None` khi chưa có nghĩa tiếng Việt (không dùng nghĩa tiếng Anh làm đáp án).
pub fn kanji_meanings_vi(conn: &Connection, id: i64) -> Result<Option<Vec<String>>> {
    if item_kind(conn, id)?.as_deref() != Some(KIND_KANJI) {
        return Ok(None);
    }
    let f = fields(conn, id)?;
    let list: Vec<String> = list_field(&f, FIELD_MEANINGS_VI)
        .into_iter()
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty())
        .collect();
    Ok((!list.is_empty()).then_some(list))
}

/// Từ là động từ: một nghĩa tiếng Anh của JMdict bắt đầu bằng “to ” (cách JMdict ghi động từ). Dùng để
/// chọn phương án nhiễu cùng loại; không phải phân tích từ loại đầy đủ.
pub fn is_verb(conn: &Connection, id: i64) -> Result<bool> {
    let f = fields(conn, id)?;
    Ok(list_field(&f, "meanings_en")
        .iter()
        .any(|m| m.trim_start().starts_with("to ")))
}

/// Nhãn ngắn của một mục để hiện cho sếp hay gửi AI soạn lời: như [`item_label_raw`], nhưng mẫu ngữ
/// pháp dùng tên đã Việt hoá (`〜に（frequency）` → `〜に（tần suất）`, chưa dịch thì bỏ ghi chú tiếng
/// Anh). Mục không tồn tại thì `None`.
pub fn item_label(conn: &Connection, id: i64) -> Result<Option<ItemLabel>> {
    let Some(mut l) = item_label_raw(conn, id)? else {
        return Ok(None);
    };
    if l.kind == KIND_GRAMMAR {
        l.text = grammar::display_pattern_of(conn, id, &l.text)?;
    }
    Ok(Some(l))
}

/// Nhãn ngắn của một mục, đọc từ trường đã lưu (không gọi AI); mẫu ngữ pháp giữ nguyên khoá gốc, kể
/// cả ghi chú tiếng Anh (luật kiểm chức năng に/へ của kế hoạch dạy đọc ghi chú đó). Mục không tồn
/// tại thì `None`.
pub fn item_label_raw(conn: &Connection, id: i64) -> Result<Option<ItemLabel>> {
    let (Some(kind), Some(key)) = (item_kind(conn, id)?, item_key(conn, id)?) else {
        return Ok(None);
    };
    let f = fields(conn, id)?;
    let first = |name: &str| -> Option<String> {
        let v = f.get(name)?;
        match serde_json::from_str::<Vec<String>>(v) {
            Ok(list) => list.into_iter().find(|m| !m.trim().is_empty()),
            Err(_) => (!v.trim().is_empty()).then(|| v.clone()),
        }
    };
    let meaning = [
        "meanings_vi",
        "gloss_vi",
        "meanings_en",
        "meaning_en",
        "meanings",
    ]
    .iter()
    .find_map(|n| first(n));
    let (text, reading) = if kind == KIND_WORD {
        let (text, reading) = split_word_key(&key);
        let reading = f.get("reading").cloned().unwrap_or(reading);
        let reading = (reading != text && !reading.is_empty()).then_some(reading);
        (text, reading)
    } else {
        (key, None)
    };
    Ok(Some(ItemLabel {
        item_id: id,
        kind,
        text,
        reading,
        meaning,
    }))
}

/// Tìm từ, chữ Hán, mẫu ngữ pháp theo chữ viết, cách đọc hoặc nghĩa tiếng Việt (so khớp chuỗi con,
/// không gọi AI). Khớp đúng cả chữ xếp trước, rồi khớp đầu chữ, rồi mục thông dụng và cấp dễ hơn.
pub fn search(conn: &Connection, lang: &str, query: &str, limit: usize) -> Result<Vec<ItemLabel>> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let esc = q
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    let any = format!("%{esc}%");
    let word = format!("{esc}|%");
    let prefix = format!("{esc}%");
    let mut stmt = conn.prepare(
        "SELECT id FROM knowledge_item
         WHERE lang = ?1 AND retired_at IS NULL AND kind IN ('word', 'kanji', 'grammar')
           AND (key LIKE ?2 ESCAPE '\\'
                OR id IN (SELECT item_id FROM item_field
                          WHERE field IN ('reading', 'pattern', 'meanings_vi', 'gloss_vi', 'label_vi')
                            AND value LIKE ?2 ESCAPE '\\'))
         ORDER BY (key = ?3 OR key LIKE ?4 ESCAPE '\\') DESC, (key LIKE ?5 ESCAPE '\\') DESC,
                  COALESCE(is_common, 0) DESC, COALESCE(jlpt_level, 0) DESC, sort_rank, id
         LIMIT ?6",
    )?;
    let ids = stmt
        .query_map(params![lang, any, q, word, prefix, limit as i64], |r| {
            r.get::<_, i64>(0)
        })?
        .collect::<rusqlite::Result<Vec<i64>>>()?;
    let mut out = Vec::new();
    for id in ids {
        if let Some(l) = item_label(conn, id)? {
            out.push(l);
        }
    }
    Ok(out)
}

/// Tách khoá của từ `chữ viết|cách đọc`.
pub fn split_word_key(key: &str) -> (String, String) {
    key.split_once('|')
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .unwrap_or_else(|| (key.to_string(), key.to_string()))
}

fn item_by_id(conn: &Connection, id: i64) -> Result<Option<ItemRow>> {
    Ok(conn
        .query_row(
            "SELECT id, kind, key, jlpt_level, is_common FROM knowledge_item WHERE id = ?1",
            [id],
            |r| {
                Ok(ItemRow {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    key: r.get(2)?,
                    jlpt_level: r.get(3)?,
                    is_common: r.get(4)?,
                })
            },
        )
        .optional()?)
}

// ---------------------------------------------------------------------------------------------
// Từ vựng

/// Một từ như giao diện cần để dựng thẻ.
#[derive(Debug, Clone, Default, Serialize)]
pub struct WordView {
    pub id: i64,
    pub written: String,
    pub reading: String,
    /// Cách đọc khác của cùng một từ (行く: いく, cũng đọc là ゆく), xem [`variant`]. Gõ cách nào
    /// cũng đúng; app chỉ dạy cách đọc chính.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub also_read: Vec<String>,
    /// Nghĩa tạm bằng tiếng Anh (mỗi phần tử là một nghĩa của JMdict).
    pub meanings: Vec<String>,
    pub jlpt_level: Option<i64>,
    pub is_common: bool,
    /// Kanji có trong từ, theo thứ tự xuất hiện, chỉ gồm chữ có trong kho.
    pub kanji: Vec<String>,
    /// Nghĩa tiếng Việt (AI soạn hoặc sếp sửa).
    pub meanings_vi: Option<Sourced<Vec<String>>>,
    /// Nghĩa ngắn tiếng Việt của việc dịch nhanh `word_gloss` (AI), dùng khi chưa có `meanings_vi`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gloss_vi: Option<Sourced<String>>,
    /// Âm Hán Việt của cả từ, ví dụ «học sinh».
    pub han_viet: Option<Sourced<String>>,
    /// Cảnh báo âm Hán Việt dễ hiểu sai nghĩa; chữ rỗng là «không cần cảnh báo».
    pub han_viet_warning: Option<Sourced<String>>,
    /// Câu ví dụ đã lưu.
    pub examples: Vec<sentence::SentenceView>,
    /// Tài liệu nguồn mà sếp chọn từ này từ đó (rỗng nếu không có).
    pub documents: Vec<document::DocumentRef>,
}

impl WordView {
    /// Nghĩa tiếng Việt của từ: bản soạn đủ, không thì nghĩa dịch nhanh (`gloss_vi`).
    pub fn vi_meanings(&self) -> Option<Vec<String>> {
        match (&self.meanings_vi, &self.gloss_vi) {
            (Some(m), _) if !m.value.is_empty() => Some(m.value.clone()),
            (_, Some(g)) => Some(meaning_values(&g.value)).filter(|l| !l.is_empty()),
            _ => None,
        }
    }

    /// Nghĩa để hỏi và chấm: tiếng Việt nếu có, không thì nghĩa tiếng Anh tạm.
    pub fn display_meanings(&self) -> Vec<String> {
        self.vi_meanings().unwrap_or_else(|| self.meanings.clone())
    }

    pub fn has_kanji(&self) -> bool {
        self.written.chars().any(is_kanji)
    }
}

pub fn word_view(conn: &Connection, item_id: i64) -> Result<Option<WordView>> {
    let Some(item) = item_by_id(conn, item_id)? else {
        return Ok(None);
    };
    if item.kind != KIND_WORD {
        return Ok(None);
    }
    let fo = fields_with_origin(conn, item.id)?;
    let f: HashMap<String, String> = fo
        .iter()
        .map(|(k, (v, _))| (k.clone(), v.clone()))
        .collect();
    let (key_written, key_reading) = split_word_key(&item.key);
    let mut stmt = conn.prepare_cached(
        "SELECT k.key FROM link l JOIN knowledge_item k ON k.id = l.to_id
         WHERE l.from_id = ?1 AND l.kind = 'kanji_in_word'
         ORDER BY l.position, k.key",
    )?;
    let rows = stmt.query_map([item.id], |r| r.get::<_, String>(0))?;
    let mut kanji = Vec::new();
    for row in rows {
        kanji.push(row?);
    }
    let written = text_field(&f, "written").unwrap_or(key_written);
    let (han_viet, han_viet_warning) = word_han_viet(conn, &written, &fo)?;
    let also_read = variant::also_read(conn, LANG_JA, item.id, &written)?;
    Ok(Some(WordView {
        id: item.id,
        also_read,
        written,
        reading: text_field(&f, "reading").unwrap_or(key_reading),
        meanings: list_field(&f, "meanings_en"),
        jlpt_level: item.jlpt_level,
        is_common: item.is_common,
        kanji,
        meanings_vi: sourced_list(&fo, FIELD_MEANINGS_VI),
        gloss_vi: sourced_text(&fo, FIELD_GLOSS_VI),
        han_viet,
        han_viet_warning,
        examples: sentence::examples_of(conn, item.id)?,
        documents: document::documents_of_item(conn, item.id)?,
    }))
}

/// Từ có chữ viết `written` (mọi cách đọc), còn trong dữ liệu gốc, cấp dễ trước.
pub fn words_by_written(
    conn: &Connection,
    lang: &str,
    written: &str,
) -> Result<Vec<(i64, String)>> {
    let lo = format!("{written}|");
    let hi = format!("{written}}}");
    let mut stmt = conn.prepare_cached(
        "SELECT id, key FROM knowledge_item
         WHERE lang = ?1 AND kind = 'word' AND key >= ?2 AND key < ?3 AND retired_at IS NULL
         ORDER BY jlpt_level IS NULL, jlpt_level DESC, is_common DESC, id",
    )?;
    let rows = stmt.query_map(params![lang, lo, hi], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, key) = row?;
        out.push((id, split_word_key(&key).1));
    }
    Ok(out)
}

/// Một từ trong kho xuất hiện trong một đoạn chữ (xem [`words_in_text`]).
#[derive(Debug, Clone, PartialEq)]
pub struct WordInText {
    pub id: i64,
    pub written: String,
    pub reading: String,
    /// Phần chữ khớp trong đoạn: chữ viết, hoặc chữ viết bỏ chữ kana cuối (động từ, tính từ đã chia).
    pub matched: String,
    pub jlpt_level: Option<i64>,
}

/// Một từ còn chỉ có nghĩa tiếng Anh (chưa có `meanings_vi` lẫn `gloss_vi`), cho việc dịch nhanh
/// `word_gloss`.
#[derive(Debug, Clone, PartialEq)]
pub struct WordGlossRow {
    pub id: i64,
    pub written: String,
    pub reading: String,
    pub jlpt_level: Option<i64>,
    pub meanings_en: Vec<String>,
}

/// Các từ trong `ids` (theo thứ tự, bỏ trùng) còn dùng, có nghĩa tiếng Anh mà chưa có nghĩa tiếng Việt
/// nào (`meanings_vi`, `gloss_vi`). Mục không phải từ thì bỏ qua.
pub fn word_gloss_rows_of(conn: &Connection, ids: &[i64]) -> Result<Vec<WordGlossRow>> {
    let mut stmt = conn.prepare_cached(
        "SELECT k.key, k.jlpt_level,
                (SELECT value FROM item_field f WHERE f.item_id = k.id AND f.field = 'meanings_en')
         FROM knowledge_item k
         WHERE k.id = ?1 AND k.kind = 'word' AND k.retired_at IS NULL
           AND NOT EXISTS (SELECT 1 FROM item_field f WHERE f.item_id = k.id
                             AND f.field IN ('meanings_vi', 'gloss_vi')
                             AND TRIM(f.value) NOT IN ('', '[]'))",
    )?;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for id in ids {
        if !seen.insert(*id) {
            continue;
        }
        let row = stmt
            .query_row([id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<i64>>(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            })
            .optional()?;
        let Some((key, jlpt_level, en)) = row else {
            continue;
        };
        let meanings_en: Vec<String> = en
            .and_then(|v| serde_json::from_str::<Vec<String>>(&v).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|m| !m.trim().is_empty())
            .collect();
        if meanings_en.is_empty() {
            continue;
        }
        let (written, reading) = split_word_key(&key);
        out.push(WordGlossRow {
            id: *id,
            written,
            reading,
            jlpt_level,
            meanings_en,
        });
    }
    Ok(out)
}

/// Từ trong kho (còn dùng) mà cách đọc (≥ 2 kana) nằm trong `text`: để bắt từ viết bằng kana trong
/// câu chưa tách thành phần (あした của 明日, スーパー). `matched` là cách đọc như trong câu (katakana giữ
/// nguyên khi chữ viết là katakana). Người gọi tự kiểm ranh giới từ và từ đồng âm.
pub fn kana_words_in_text(conn: &Connection, lang: &str, text: &str) -> Result<Vec<WordInText>> {
    if !text.chars().any(kanji_reading::is_kana) {
        return Ok(Vec::new());
    }
    let mut stmt = conn.prepare_cached(
        "SELECT id, key, jlpt_level FROM knowledge_item
         WHERE lang = ?1 AND kind = 'word' AND retired_at IS NULL
           AND instr(key, '|') > 1
           AND length(substr(key, instr(key, '|') + 1)) >= 2
           AND (instr(?2, substr(key, instr(key, '|') + 1)) > 0
                OR instr(?2, substr(key, 1, instr(key, '|') - 1)) > 0)",
    )?;
    let rows = stmt.query_map(params![lang, text], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, Option<i64>>(2)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, key, jlpt_level) = row?;
        let (written, reading) = split_word_key(&key);
        let kana_written = written.chars().all(kanji_reading::is_kana);
        let matched = if kana_written && text.contains(written.as_str()) {
            written.clone()
        } else if text.contains(reading.as_str()) {
            reading.clone()
        } else {
            continue;
        };
        if matched.chars().count() < 2 {
            continue;
        }
        out.push(WordInText {
            id,
            written,
            reading,
            matched,
            jlpt_level,
        });
    }
    Ok(out)
}

/// Từ có chữ Hán trong kho (còn dùng) mà chữ viết, hay chữ viết bỏ một chữ kana cuối (thân của dạng
/// đã chia: 出かけ của 出かけます, 行 của 行きます), nằm trong `text`. Không tách từ: chỉ đối chiếu
/// chuỗi, nên người gọi tự chọn đoạn khớp dài nhất. Từ chỉ có kana không trả về (không đối chiếu được
/// an toàn bằng chuỗi).
pub fn words_in_text(conn: &Connection, lang: &str, text: &str) -> Result<Vec<WordInText>> {
    if !text.chars().any(import_jlpt::is_kanji) {
        return Ok(Vec::new());
    }
    let mut stmt = conn.prepare_cached(
        "SELECT id, key, jlpt_level FROM knowledge_item
         WHERE lang = ?1 AND kind = 'word' AND retired_at IS NULL
           AND instr(key, '|') > 1
           AND instr(?2, substr(key, 1, 1)) > 0",
    )?;
    let rows = stmt.query_map(params![lang, text], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, Option<i64>>(2)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, key, jlpt_level) = row?;
        let (written, reading) = split_word_key(&key);
        if !written.chars().any(import_jlpt::is_kanji) {
            continue;
        }
        let matched = if text.contains(written.as_str()) {
            written.clone()
        } else {
            let mut chars: Vec<char> = written.chars().collect();
            let last_is_kana = chars.last().is_some_and(|c| !import_jlpt::is_kanji(*c));
            if !last_is_kana || chars.len() < 2 {
                continue;
            }
            chars.pop();
            let stem: String = chars.into_iter().collect();
            if !text.contains(stem.as_str()) {
                continue;
            }
            stem
        };
        out.push(WordInText {
            id,
            written,
            reading,
            matched,
            jlpt_level,
        });
    }
    Ok(out)
}

/// Nghĩa ngắn của một từ để chú thích: nghĩa tiếng Việt đầu tiên đã lưu, kèm nguồn (`ai`, `manual`…);
/// không có thì nghĩa tiếng Anh đầu tiên của JMdict, nguồn ghi `en`. `None` khi không có nghĩa nào.
pub fn word_gloss(conn: &Connection, id: i64) -> Result<Option<Sourced<String>>> {
    let fo = fields_with_origin(conn, id)?;
    if let Some(vi) = sourced_list(&fo, FIELD_MEANINGS_VI) {
        if let Some(first) = vi
            .value
            .iter()
            .map(|m| first_sense(m))
            .find(|m| !m.is_empty())
        {
            return Ok(Some(Sourced {
                value: first,
                origin: vi.origin,
            }));
        }
    }
    if let Some(g) = sourced_text(&fo, FIELD_GLOSS_VI) {
        let first = first_sense(&g.value);
        if !first.is_empty() {
            return Ok(Some(Sourced {
                value: first,
                origin: g.origin,
            }));
        }
    }
    let en: Vec<String> = fo
        .get("meanings_en")
        .and_then(|(v, _)| serde_json::from_str(v).ok())
        .unwrap_or_default();
    Ok(en
        .iter()
        .map(|m| first_sense(m))
        .find(|m| !m.is_empty())
        .map(|m| Sourced {
            value: m,
            origin: "en".to_string(),
        }))
}

/// Đoạn nghĩa đầu của một nghĩa gộp nhiều cách nói ("road; path; street" → "road"): chú thích từ
/// hỗ trợ cần ngắn.
fn first_sense(m: &str) -> String {
    m.split([';', '；']).next().unwrap_or("").trim().to_string()
}

/// Nghĩa tiếng Việt (nghĩa đầu) của các từ khác để làm phương án nhiễu cho câu «chọn nghĩa»:
/// ưu tiên từ cùng cấp JLPT, thứ tự giả ngẫu nhiên theo `seed` (cùng seed cho cùng kết quả),
/// bỏ nghĩa trùng với `exclude`. Không gọi AI: chỉ dùng nghĩa đã lưu.
pub fn meaning_distractors(
    conn: &Connection,
    word_id: i64,
    level: Option<i64>,
    exclude: &[String],
    count: usize,
    seed: i64,
) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(
        "SELECT f.value FROM item_field f JOIN knowledge_item k ON k.id = f.item_id
         WHERE f.field = 'meanings_vi' AND k.kind = 'word' AND k.id != ?1 AND k.retired_at IS NULL
         ORDER BY (k.jlpt_level IS ?2) DESC, ((k.id * 2654435761 + ?3) % 1000003), k.id
         LIMIT 60",
    )?;
    let rows = stmt.query_map(params![word_id, level, seed.rem_euclid(1_000_003)], |r| {
        r.get::<_, String>(0)
    })?;
    let excluded: HashSet<String> = exclude.iter().map(|e| e.trim().to_lowercase()).collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for row in rows {
        let list: Vec<String> = serde_json::from_str(&row?).unwrap_or_default();
        let Some(first) = list
            .into_iter()
            .map(|m| m.trim().to_string())
            .find(|m| !m.is_empty())
        else {
            continue;
        };
        let norm = first.to_lowercase();
        if excluded.contains(&norm) || !seen.insert(norm) {
            continue;
        }
        out.push(first);
        if out.len() == count {
            break;
        }
    }
    Ok(out)
}

/// Từ ứng viên cho bài mới, đã xếp theo `sort_rank` (nhỏ trước).
#[derive(Debug, Clone)]
pub struct WordCandidate {
    pub item_id: i64,
    pub written: String,
    pub reading: String,
    /// Vị trí trong thứ tự học của cấp JLPT (từ 1), do bộ nạp xếp.
    pub sort_rank: Option<i64>,
    /// Hạng tần suất của chữ Hán ít gặp nhất trong từ; `None` là từ chỉ có kana.
    pub kanji_rank: Option<i64>,
}

/// Mọi từ còn trong dữ liệu gốc ở một cấp JLPT (tuỳ chọn chỉ từ thông dụng), đã xếp thứ tự.
/// Từ bị đánh dấu «không còn trong dữ liệu gốc» (ví dụ do bộ nạp cũ nạp sai) và cách đọc phụ của một từ
/// ([`variant`]) không có ở đây.
pub fn word_candidates(
    conn: &Connection,
    lang: &str,
    level: i64,
    common_only: bool,
) -> Result<Vec<WordCandidate>> {
    let mut stmt = conn.prepare_cached(
        "SELECT k.id, k.key, k.sort_rank,
                (SELECT value FROM item_field WHERE item_id = k.id AND field = 'written'),
                (SELECT value FROM item_field WHERE item_id = k.id AND field = 'reading'),
                (SELECT value FROM item_field WHERE item_id = k.id AND field = 'kanji_rank')
         FROM knowledge_item k
         WHERE k.lang = ?1 AND k.kind = 'word' AND k.jlpt_level = ?2
           AND (?3 = 0 OR k.is_common = 1) AND k.retired_at IS NULL
         ORDER BY k.sort_rank IS NULL, k.sort_rank, k.id",
    )?;
    let rows = stmt.query_map(params![lang, level, common_only], |r| {
        let key: String = r.get(1)?;
        let written: Option<String> = r.get(3)?;
        let reading: Option<String> = r.get(4)?;
        let kanji_rank: Option<String> = r.get(5)?;
        let (kw, kr) = key
            .split_once('|')
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .unwrap_or_else(|| (key.clone(), key.clone()));
        Ok(WordCandidate {
            item_id: r.get(0)?,
            written: written.unwrap_or(kw),
            reading: reading.unwrap_or(kr),
            sort_rank: r.get(2)?,
            kanji_rank: kanji_rank.and_then(|v| v.trim().parse().ok()),
        })
    })?;
    let secondary = variant::secondary_readings(conn, lang)?;
    let mut out = Vec::new();
    for row in rows {
        let row = row?;
        if !secondary.contains_key(&row.item_id) {
            out.push(row);
        }
    }
    Ok(out)
}

/// Một từ hoặc mẫu ngữ pháp có cấp JLPT, còn trong dữ liệu gốc (Mốc 5: độ phủ, chấm điểm lộ trình).
#[derive(Debug, Clone, PartialEq)]
pub struct LeveledItem {
    pub id: i64,
    pub kind: String,
    pub key: String,
    pub level: Option<i64>,
    pub is_common: bool,
    pub sort_rank: Option<i64>,
}

/// Mọi từ và mẫu ngữ pháp có cấp JLPT, còn trong dữ liệu gốc; theo loại, cấp dễ trước, thứ tự học. Cách
/// đọc phụ của một từ ([`variant`]) không tính thành từ riêng.
pub fn leveled_items(conn: &Connection, lang: &str) -> Result<Vec<LeveledItem>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, kind, key, jlpt_level, is_common, sort_rank FROM knowledge_item
         WHERE lang = ?1 AND kind IN ('word', 'grammar') AND jlpt_level IS NOT NULL
           AND retired_at IS NULL
         ORDER BY kind, jlpt_level DESC, sort_rank IS NULL, sort_rank, id",
    )?;
    let rows = stmt.query_map([lang], |r| {
        Ok(LeveledItem {
            id: r.get(0)?,
            kind: r.get(1)?,
            key: r.get(2)?,
            level: r.get(3)?,
            is_common: r.get(4)?,
            sort_rank: r.get(5)?,
        })
    })?;
    let secondary = variant::secondary_readings(conn, lang)?;
    let mut out = Vec::new();
    for row in rows {
        let row = row?;
        if !secondary.contains_key(&row.id) {
            out.push(row);
        }
    }
    Ok(out)
}

/// Chữ Hán có trong từ có cấp JLPT (từ và chữ còn trong dữ liệu gốc), dạng [`LeveledItem`] để bộ xếp
/// lộ trình chấm chung với từ và mẫu. Dữ liệu gốc không có cấp JLPT cho chữ Hán nên `level` là cấp dễ
/// nhất của các từ chứa chữ (N5 là 5); `sort_rank` là hạng tần suất KANJIDIC2; `is_common` là chữ có
/// hạng tần suất (2.500 chữ hay gặp nhất trên báo). Theo cấp dễ trước, chữ hay gặp trước.
pub fn kanji_scope(conn: &Connection, lang: &str) -> Result<Vec<LeveledItem>> {
    let mut stmt = conn.prepare_cached(
        "SELECT k.id, k.key, MAX(w.jlpt_level),
                (SELECT f.value FROM item_field f WHERE f.item_id = k.id AND f.field = 'freq')
         FROM link l
         JOIN knowledge_item w ON w.id = l.from_id
         JOIN knowledge_item k ON k.id = l.to_id
         WHERE l.kind = 'kanji_in_word' AND w.lang = ?1 AND w.kind = 'word'
           AND w.jlpt_level IS NOT NULL AND w.retired_at IS NULL
           AND k.kind = 'kanji' AND k.retired_at IS NULL
         GROUP BY k.id, k.key",
    )?;
    let rows = stmt.query_map([lang], |r| {
        let freq: Option<i64> = r
            .get::<_, Option<String>>(3)?
            .and_then(|v| v.trim().parse().ok());
        Ok(LeveledItem {
            id: r.get(0)?,
            kind: KIND_KANJI.to_string(),
            key: r.get(1)?,
            level: r.get(2)?,
            is_common: freq.is_some(),
            sort_rank: freq,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    out.sort_by(|a, b| {
        b.level
            .cmp(&a.level)
            .then(a.sort_rank.is_none().cmp(&b.sort_rank.is_none()))
            .then(a.sort_rank.cmp(&b.sort_rank))
            .then(a.id.cmp(&b.id))
    });
    Ok(out)
}

/// Mục (từ hoặc mẫu) nối với một tài liệu của sếp, còn trong kho; kèm cấp JLPT và thứ tự.
pub fn document_items(conn: &Connection) -> Result<Vec<LeveledItem>> {
    let mut stmt = conn.prepare_cached(
        "SELECT DISTINCT k.id, k.kind, k.key, k.jlpt_level, k.is_common, k.sort_rank
         FROM link l JOIN knowledge_item k ON k.id = l.from_id
         WHERE l.kind = 'source_document' AND k.kind IN ('word', 'grammar')
           AND k.retired_at IS NULL
         ORDER BY k.id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(LeveledItem {
            id: r.get(0)?,
            kind: r.get(1)?,
            key: r.get(2)?,
            level: r.get(3)?,
            is_common: r.get(4)?,
            sort_rank: r.get(5)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Nghĩa đầu (trường `field`: `meanings_vi` hoặc `meanings_en`) của các mục cùng loại khác, làm
/// phương án nhiễu cho câu chọn nghĩa (bài dò, câu dò). Như [`meaning_distractors`] nhưng chọn được
/// loại mục và trường nghĩa, để phương án cùng ngôn ngữ với đáp án.
#[allow(clippy::too_many_arguments)]
pub fn meaning_distractors_in(
    conn: &Connection,
    kind: &str,
    field: &str,
    item_id: i64,
    level: Option<i64>,
    exclude: &[String],
    count: usize,
    seed: i64,
) -> Result<Vec<String>> {
    meaning_distractors_avoiding(
        conn,
        kind,
        field,
        item_id,
        level,
        exclude,
        &HashSet::new(),
        false,
        count,
        seed,
    )
}

/// Các nghĩa trong giá trị đã lưu của một trường nghĩa: danh sách JSON (`meanings_vi`, `meanings_en`)
/// hoặc chữ thường ngăn bằng dấu chấm phẩy (`gloss_vi`).
fn meaning_values(raw: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(raw)
        .unwrap_or_else(|_| raw.split(';').map(str::to_string).collect())
        .into_iter()
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty())
        .collect()
}

/// Điều kiện SQL chọn trường nghĩa `?n` của `item_field f`. Hỏi bằng tiếng Việt thì từ chưa có
/// `meanings_vi` góp bằng nghĩa dịch nhanh `gloss_vi`.
fn meaning_field_sql(n: usize) -> String {
    format!(
        "(f.field = ?{n} OR (?{n} = 'meanings_vi' AND f.field = 'gloss_vi' AND k.kind = 'word'
            AND NOT EXISTS (SELECT 1 FROM item_field m WHERE m.item_id = f.item_id
                              AND m.field = 'meanings_vi' AND TRIM(m.value) NOT IN ('', '[]'))))"
    )
}

/// Từ cấp `level` chưa có nghĩa tiếng Việt nào (kể cả nghĩa dịch nhanh), theo thứ tự học.
pub fn words_without_vi(conn: &Connection, lang: &str, level: i64) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare_cached(
        "SELECT k.id FROM knowledge_item k
         WHERE k.lang = ?1 AND k.kind = 'word' AND k.jlpt_level = ?2 AND k.retired_at IS NULL
           AND NOT EXISTS (SELECT 1 FROM item_field f WHERE f.item_id = k.id
                             AND f.field IN ('meanings_vi', 'gloss_vi')
                             AND TRIM(f.value) NOT IN ('', '[]'))
         ORDER BY k.sort_rank IS NULL, k.sort_rank, k.id",
    )?;
    let rows = stmt.query_map(params![lang, level], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Chuẩn hoá một nghĩa để so trùng (bỏ khoảng trắng hai đầu, chữ thường).
pub fn norm_meaning(m: &str) -> String {
    m.trim().to_lowercase()
}

/// Như [`meaning_distractors_in`], thêm tập `avoid` (nghĩa đã chuẩn hoá bằng [`norm_meaning`] đã
/// hiện ở câu khác của cùng một bài): nghĩa chưa hiện được lấy trước. `reuse = false` thì chỉ lấy
/// nghĩa chưa hiện (có thể trả ít hơn `count`); `reuse = true` thì thiếu mới lấp bằng nghĩa đã hiện.
#[allow(clippy::too_many_arguments)]
pub fn meaning_distractors_avoiding(
    conn: &Connection,
    kind: &str,
    field: &str,
    item_id: i64,
    level: Option<i64>,
    exclude: &[String],
    avoid: &HashSet<String>,
    reuse: bool,
    count: usize,
    seed: i64,
) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT f.value FROM item_field f JOIN knowledge_item k ON k.id = f.item_id
         WHERE {} AND k.kind = ?5 AND k.id != ?1 AND k.retired_at IS NULL
         ORDER BY (k.jlpt_level IS ?2) DESC, ((k.id * 2654435761 + ?3) % 1000003), k.id
         LIMIT 120",
        meaning_field_sql(4)
    ))?;
    let rows = stmt.query_map(
        params![item_id, level, seed.rem_euclid(1_000_003), field, kind],
        |r| r.get::<_, String>(0),
    )?;
    let excluded: HashSet<String> = exclude.iter().map(|e| norm_meaning(e)).collect();
    let mut seen = HashSet::new();
    let mut fresh = Vec::new();
    let mut reused = Vec::new();
    for row in rows {
        let Some(first) = meaning_values(&row?).into_iter().next() else {
            continue;
        };
        let norm = norm_meaning(&first);
        if excluded.contains(&norm) || !seen.insert(norm.clone()) {
            continue;
        }
        if avoid.contains(&norm) {
            reused.push(first);
        } else {
            fresh.push(first);
            if fresh.len() == count {
                break;
            }
        }
    }
    if reuse {
        fresh.extend(reused);
    }
    fresh.truncate(count);
    Ok(fresh)
}

/// Có ít nhất `need` nghĩa đầu khác nhau (trường `field`) ở các mục cùng loại khác để làm phương án
/// nhiễu không? Có `level` thì chỉ đếm mục cùng cấp. Dừng đếm khi đủ, nên rẻ kể cả với kho lớn.
pub fn meaning_pool_has(
    conn: &Connection,
    kind: &str,
    field: &str,
    item_id: i64,
    level: Option<i64>,
    exclude: &[String],
    need: usize,
) -> Result<bool> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT f.value FROM item_field f JOIN knowledge_item k ON k.id = f.item_id
         WHERE {} AND k.kind = ?2 AND k.id != ?3 AND k.retired_at IS NULL
           AND (?4 IS NULL OR k.jlpt_level IS ?4)",
        meaning_field_sql(1)
    ))?;
    let rows = stmt.query_map(params![field, kind, item_id, level], |r| {
        r.get::<_, String>(0)
    })?;
    let excluded: HashSet<String> = exclude.iter().map(|e| norm_meaning(e)).collect();
    let mut seen = HashSet::new();
    for row in rows {
        let list: Vec<String> = serde_json::from_str(&row?).unwrap_or_default();
        let Some(first) = list.iter().map(|m| m.trim()).find(|m| !m.is_empty()) else {
            continue;
        };
        let norm = norm_meaning(first);
        if !excluded.contains(&norm) {
            seen.insert(norm);
            if seen.len() >= need {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Loại của nhiều mục một lần.
pub fn item_kinds(conn: &Connection) -> Result<HashMap<i64, String>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, kind FROM knowledge_item WHERE kind IN ('word', 'kanji', 'grammar')",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    let mut out = HashMap::new();
    for row in rows {
        let (id, k) = row?;
        out.insert(id, k);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Kanji và thành phần

/// Một ô chữ Hán trên bản đồ thành phần hoặc trong danh sách chữ chung thành phần.
#[derive(Debug, Clone, Serialize)]
pub struct KanjiCell {
    pub ch: String,
    pub han_viet: Vec<String>,
    pub meaning: Option<String>,
    pub strokes: Option<i64>,
    pub freq: Option<i64>,
    pub joyo: bool,
    pub in_jlpt_word: bool,
    /// Chữ jōyō hoặc có trong từ JLPT: xếp lên trước.
    pub priority: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ComponentRef {
    pub ch: String,
    pub kanji_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct SharedGroup {
    pub component: String,
    /// Số chữ khác (không tính chữ đang xem) có thành phần này.
    pub total_others: usize,
    pub kanji: Vec<KanjiCell>,
}

#[derive(Debug, Clone, Serialize)]
pub struct KanjiView {
    pub id: i64,
    pub literal: String,
    pub on: Vec<String>,
    pub kun: Vec<String>,
    /// Nghĩa tạm bằng tiếng Anh (KANJIDIC2).
    pub meanings: Vec<String>,
    pub strokes: Option<i64>,
    pub grade: Option<i64>,
    pub joyo: bool,
    pub freq: Option<i64>,
    /// Âm Hán Việt để hiển thị: Unihan (hoặc bản sếp sửa), không có thì bản AI điền. Rỗng kèm nguồn
    /// `ai`: chữ không có âm Hán Việt; rỗng và không có nguồn: chưa có, cần bổ sung.
    pub han_viet: Vec<String>,
    /// Nguồn của `han_viet`: `source` (Unihan), `manual`, `ai` (AI điền); `None` khi chưa có.
    pub han_viet_origin: Option<String>,
    /// Nghĩa tiếng Việt (AI soạn hoặc sếp sửa).
    pub meanings_vi: Option<Sourced<Vec<String>>>,
    /// Mẹo nhớ do Lingora Coach nghĩ ra (hoặc sếp sửa).
    pub mnemonic: Option<Sourced<String>>,
    pub components: Vec<ComponentRef>,
    pub shared: Vec<SharedGroup>,
    /// Số chữ có chính chữ này làm thành phần (0 nếu không phải thành phần).
    pub as_component_count: usize,
    pub words: Vec<WordView>,
}

pub fn kanji_view(conn: &Connection, ch: &str) -> Result<Option<KanjiView>> {
    let Some(id) = item_id(conn, LANG_JA, KIND_KANJI, ch)? else {
        return Ok(None);
    };
    let fo = fields_with_origin(conn, id)?;
    let f: HashMap<String, String> = fo
        .iter()
        .map(|(k, (v, _))| (k.clone(), v.clone()))
        .collect();
    let (han_viet, han_viet_origin) = resolve_han_viet(ch, &fo);

    let mut components = Vec::new();
    let mut shared = Vec::new();
    for (comp_id, comp_ch) in components_of(conn, id)? {
        let cells = kanji_cells_for_component(conn, comp_id)?;
        components.push(ComponentRef {
            ch: comp_ch.clone(),
            kanji_count: cells.len(),
        });
        let others: Vec<KanjiCell> = cells.into_iter().filter(|c| c.ch != ch).collect();
        let total_others = others.len();
        shared.push(SharedGroup {
            component: comp_ch,
            total_others,
            kanji: others.into_iter().take(SHARED_PER_COMPONENT).collect(),
        });
    }

    let as_component_count = match item_id(conn, LANG_JA, KIND_COMPONENT, ch)? {
        Some(comp_id) => count_links_to(conn, comp_id, LINK_COMPONENT)?,
        None => 0,
    };

    let mut words = Vec::new();
    for word_id in words_with_kanji(conn, id, WORDS_PER_KANJI)? {
        if let Some(w) = word_view(conn, word_id)? {
            words.push(w);
        }
    }

    let grade = int_field(&f, "grade");
    Ok(Some(KanjiView {
        id,
        literal: ch.to_string(),
        on: list_field(&f, "on"),
        kun: list_field(&f, "kun"),
        meanings: list_field(&f, "meanings_en"),
        strokes: int_field(&f, "strokes"),
        grade,
        joyo: grade.is_some_and(is_joyo_grade),
        freq: int_field(&f, "freq"),
        han_viet,
        han_viet_origin,
        meanings_vi: sourced_list(&fo, FIELD_MEANINGS_VI),
        mnemonic: sourced_text(&fo, FIELD_MNEMONIC),
        components,
        shared,
        as_component_count,
        words,
    }))
}

/// Âm Hán Việt để hiển thị: bản sếp sửa, không thì hai nguồn gốc ([`han_viet::resolve`]), không nữa mới
/// tới trường AI điền. Trường AI điền là danh sách rỗng nghĩa là chữ không có âm Hán Việt: trả danh sách
/// rỗng kèm nguồn `ai`. Rỗng và không có nguồn là «chưa có, cần bổ sung». Sếp sửa tay thành rỗng thì giữ
/// rỗng («không có âm Hán Việt»), không lấy lại âm khác.
fn resolve_han_viet(
    literal: &str,
    fo: &HashMap<String, (String, String)>,
) -> (Vec<String>, Option<String>) {
    let unihan = sourced_list(fo, FIELD_HAN_VIET);
    if let Some(s) = unihan.as_ref().filter(|s| s.origin == ORIGIN_MANUAL) {
        return (s.value.clone(), Some(s.origin.clone()));
    }
    let list = |s: Option<Sourced<Vec<String>>>| s.map(|s| s.value).unwrap_or_default();
    let source = han_viet::resolve(
        literal,
        &list(unihan),
        &list(sourced_list(fo, coverage::FIELD_KANJIDIC2)),
    );
    if !source.is_empty() {
        return (source, Some(ORIGIN_SOURCE.to_string()));
    }
    match sourced_list(fo, FIELD_HAN_VIET_AI) {
        Some(s) => (s.value, Some(s.origin)),
        None => (Vec::new(), None),
    }
}

/// Âm Hán Việt của từ và cảnh báo đi kèm.
type HanVietWithWarning = (Option<Sourced<String>>, Option<Sourced<String>>);

/// Âm Hán Việt của từ: bản sếp sửa, không thì code ghép từ âm chính của từng chữ, không nữa mới lấy âm AI
/// đã lưu. Trả kèm cảnh báo đã lưu; cảnh báo viết cho âm khác (âm Nôm của dữ liệu cũ) thì bỏ.
fn word_han_viet(
    conn: &Connection,
    written: &str,
    fo: &HashMap<String, (String, String)>,
) -> Result<HanVietWithWarning> {
    let stored = sourced_text(fo, FIELD_HAN_VIET);
    let warning = sourced_text(fo, FIELD_HAN_VIET_WARNING);
    if stored.as_ref().is_some_and(|s| s.origin == ORIGIN_MANUAL) {
        return Ok((stored, warning));
    }
    let mut main: HashMap<String, String> = HashMap::new();
    for c in written.chars().filter(|c| is_kanji(*c)) {
        let ch = c.to_string();
        if let Some(id) = item_id(conn, LANG_JA, KIND_KANJI, &ch)? {
            if let Some(r) = kanji_han_viet_trusted(conn, id)?.into_iter().next() {
                main.insert(ch, r);
            }
        }
    }
    let Some(value) = han_viet::of_word(written, |c| main.get(c).cloned()) else {
        return Ok((stored, warning));
    };
    let same = stored
        .as_ref()
        .is_some_and(|s| han_viet::same(&s.value, &value));
    if same {
        return Ok((stored, warning));
    }
    let warning = warning.filter(|w| w.origin == ORIGIN_MANUAL);
    Ok((
        Some(Sourced {
            value,
            origin: ORIGIN_SOURCE.to_string(),
        }),
        warning,
    ))
}

/// Kanji gọn (cho thẻ ôn, bài học, gợi ý).
#[derive(Debug, Clone, Serialize)]
pub struct KanjiBrief {
    pub id: i64,
    pub literal: String,
    pub han_viet: Vec<String>,
    pub han_viet_origin: Option<String>,
    pub meanings_vi: Option<Sourced<Vec<String>>>,
    /// Nghĩa tiếng Anh tạm (KANJIDIC2).
    pub meanings: Vec<String>,
    pub on: Vec<String>,
    pub kun: Vec<String>,
    pub mnemonic: Option<Sourced<String>>,
    pub freq: Option<i64>,
    pub strokes: Option<i64>,
    /// Âm Hán Việt lấy từ dữ liệu gốc (Unihan) hoặc sếp sửa; `false` khi chỉ có âm AI điền (ví dụ chữ
    /// Nhật tạo như 働 không có trong Unihan): giao diện ghi rõ là AI đoán, chưa xác thực.
    pub han_viet_verified: bool,
    /// Mặt sau thẻ ôn: 2–4 từ chứa chữ này (từ sếp đang học trước), kèm cách đọc của chữ trong từng
    /// từ khi xác định được. Rỗng ở chỗ khác (bài học, gợi ý).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<KanjiWordView>,
}

/// Một từ chứa chữ Hán, cho mặt sau thẻ kanji.
#[derive(Debug, Clone, Serialize)]
pub struct KanjiWordView {
    pub id: i64,
    pub written: String,
    pub reading: Option<String>,
    pub meaning: Option<String>,
    /// Cách đọc của chữ trong từ này (学 trong 学校: がっ), khi ghép được chắc chắn với âm On/Kun.
    /// Từ đọc đặc biệt (今日, 大人) thì không có: chỉ hiện cách đọc của cả từ.
    pub kanji_reading: Option<String>,
    /// Âm gốc trong dữ liệu (ガク) khi khác phần đọc trong từ vì biến âm: giao diện ghi «ガク → がっ»,
    /// không coi がっ là một âm mới của chữ.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kanji_reading_base: Option<String>,
    /// Từ sếp đang học.
    pub learning: bool,
}

/// Số từ chứa chữ hiện ở mặt sau thẻ kanji.
pub const CARD_WORDS_PER_KANJI: usize = 4;

/// Âm On/Kun (dạng KANJIDIC2) của một chữ Hán trong kho.
fn kanji_readings(conn: &Connection, ch: char) -> Result<Vec<String>> {
    let Some(id) = item_id(conn, LANG_JA, KIND_KANJI, &ch.to_string())? else {
        return Ok(Vec::new());
    };
    let f = fields(conn, id)?;
    let mut out = list_field(&f, "on");
    out.extend(list_field(&f, "kun"));
    Ok(out)
}

/// Tối đa `limit` từ chứa chữ `literal` (từ trong `prefer` trước, rồi theo cấp và độ thông dụng), kèm
/// cách đọc của chữ trong từng từ khi xác định được.
pub fn kanji_card_words(
    conn: &Connection,
    kanji_id: i64,
    literal: &str,
    prefer: &HashSet<i64>,
    limit: usize,
) -> Result<Vec<KanjiWordView>> {
    let Some(target) = literal.chars().next() else {
        return Ok(Vec::new());
    };
    let ids = words_with_kanji(conn, kanji_id, WORDS_PER_KANJI * 4)?;
    let (mut ordered, rest): (Vec<i64>, Vec<i64>) =
        ids.into_iter().partition(|id| prefer.contains(id));
    ordered.extend(rest);
    let mut cache: HashMap<char, Vec<String>> = HashMap::new();
    let mut out = Vec::new();
    for id in ordered.into_iter().take(limit) {
        let Some(label) = item_label(conn, id)? else {
            continue;
        };
        let kanji_reading = match &label.reading {
            Some(r) => {
                for c in label.text.chars().filter(|c| !kanji_reading::is_kana(*c)) {
                    if let std::collections::hash_map::Entry::Vacant(e) = cache.entry(c) {
                        e.insert(kanji_readings(conn, c)?);
                    }
                }
                let lookup = |c: char| cache.get(&c).cloned().unwrap_or_default();
                kanji_reading::kanji_reading_in_word(&label.text, r, target, &lookup)
            }
            None => None,
        };
        let kanji_reading_base = kanji_reading
            .as_ref()
            .filter(|k| k.sound_change)
            .and_then(|k| k.base.clone());
        let kanji_reading = kanji_reading.map(|k| k.surface);
        out.push(KanjiWordView {
            id,
            written: label.text,
            reading: label.reading,
            meaning: label.meaning,
            kanji_reading,
            kanji_reading_base,
            learning: prefer.contains(&id),
        });
    }
    Ok(out)
}

pub fn kanji_brief(conn: &Connection, id: i64) -> Result<Option<KanjiBrief>> {
    let Some(item) = item_by_id(conn, id)? else {
        return Ok(None);
    };
    if item.kind != KIND_KANJI {
        return Ok(None);
    }
    let fo = fields_with_origin(conn, id)?;
    let f: HashMap<String, String> = fo
        .iter()
        .map(|(k, (v, _))| (k.clone(), v.clone()))
        .collect();
    let (han_viet, han_viet_origin) = resolve_han_viet(&item.key, &fo);
    let han_viet_verified = matches!(
        han_viet_origin.as_deref(),
        Some(ORIGIN_SOURCE | ORIGIN_MANUAL)
    );
    Ok(Some(KanjiBrief {
        id,
        literal: item.key,
        han_viet,
        han_viet_origin,
        meanings_vi: sourced_list(&fo, FIELD_MEANINGS_VI),
        meanings: list_field(&f, "meanings_en"),
        on: list_field(&f, "on"),
        kun: list_field(&f, "kun"),
        mnemonic: sourced_text(&fo, FIELD_MNEMONIC),
        freq: int_field(&f, "freq"),
        strokes: int_field(&f, "strokes"),
        han_viet_verified,
        words: Vec::new(),
    }))
}

/// Nội dung AI soạn cho một kanji, đã qua kiểm khuôn.
#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize)]
pub struct KanjiAiContent {
    pub meanings_vi: Vec<String>,
    /// Âm Hán Việt AI điền; chỉ dùng khi chữ chưa có âm từ Unihan (hoặc sếp sửa). `None`: AI chưa
    /// điền được; `Some([])`: chữ không có âm Hán Việt.
    pub han_viet: Option<Vec<String>>,
    pub mnemonic: String,
}

/// Ghi nội dung AI soạn cho một kanji. Không ghi đè trường sếp đã sửa tay; âm Hán Việt AI điền
/// chỉ ghi vào trường riêng `han_viet_ai` và chỉ khi chữ chưa có âm đáng tin.
pub fn apply_kanji_content(
    conn: &Connection,
    kanji_id: i64,
    content: &KanjiAiContent,
    now: &str,
) -> Result<sentence::ApplyReport> {
    let mut fields = vec![
        (
            FIELD_MEANINGS_VI,
            serde_json::to_string(&content.meanings_vi)?,
        ),
        (FIELD_MNEMONIC, content.mnemonic.clone()),
    ];
    let mut report = sentence::ApplyReport::default();
    if let Some(hv) = &content.han_viet {
        if kanji_han_viet_trusted(conn, kanji_id)?.is_empty() {
            fields.push((FIELD_HAN_VIET_AI, serde_json::to_string(hv)?));
        } else {
            report.kept.push(FIELD_HAN_VIET_AI.to_string());
        }
    }
    for (field, value) in fields {
        if set_ai_field(conn, kanji_id, field, &value, now)? {
            report.written.push(field.to_string());
        } else {
            report.kept.push(field.to_string());
        }
    }
    Ok(report)
}

/// Âm Hán Việt không do AI điền (hai nguồn gốc hoặc sếp sửa) của một chữ, âm chính đầu tiên; rỗng nếu
/// chưa có.
pub fn kanji_han_viet_trusted(conn: &Connection, kanji_id: i64) -> Result<Vec<String>> {
    let literal = item_key(conn, kanji_id)?.unwrap_or_default();
    let fo = fields_with_origin(conn, kanji_id)?;
    let (list, origin) = resolve_han_viet(&literal, &fo);
    Ok(if origin.as_deref() == Some(ORIGIN_AI) {
        Vec::new()
    } else {
        list
    })
}

/// Id các kanji (trong kho) có trong các từ, theo thứ tự từ rồi vị trí, không trùng.
pub fn kanji_of_words(conn: &Connection, word_ids: &[i64]) -> Result<Vec<i64>> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for &w in word_ids {
        for k in links_from(conn, w, LINK_KANJI_IN_WORD)? {
            if seen.insert(k) {
                out.push(k);
            }
        }
    }
    Ok(out)
}

/// Id các kanji có trong từ còn trong dữ liệu gốc ở một cấp JLPT.
pub fn kanji_in_level(conn: &Connection, lang: &str, level: i64) -> Result<HashSet<i64>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT l.to_id FROM link l JOIN knowledge_item w ON w.id = l.from_id
         WHERE l.kind = 'kanji_in_word' AND w.lang = ?1 AND w.jlpt_level = ?2
           AND w.retired_at IS NULL",
    )?;
    let rows = stmt.query_map(params![lang, level], |r| r.get::<_, i64>(0))?;
    let mut out = HashSet::new();
    for row in rows {
        out.insert(row?);
    }
    Ok(out)
}

/// Thành phần (dạng hiển thị) của một kanji.
pub fn component_keys(conn: &Connection, kanji_id: i64) -> Result<Vec<String>> {
    Ok(components_of(conn, kanji_id)?
        .into_iter()
        .map(|(_, k)| k)
        .collect())
}

/// Hạng tần suất KANJIDIC2 của một kanji.
pub fn kanji_freq(conn: &Connection, kanji_id: i64) -> Result<Option<i64>> {
    Ok(field_with_origin(conn, kanji_id, "freq")?.and_then(|(v, _)| v.trim().parse().ok()))
}

/// Bản đồ các chữ chứa một thành phần.
#[derive(Debug, Clone, Serialize)]
pub struct ComponentMap {
    pub component: String,
    /// Có màn hình kanji cho chính thành phần này không (ví dụ 木 có, 亻 không).
    pub has_kanji_page: bool,
    pub total: usize,
    pub priority_total: usize,
    pub showing_all: bool,
    pub cells: Vec<KanjiCell>,
}

/// Mặc định chỉ trả chữ jōyō và chữ có trong từ JLPT; `all = true` trả mọi chữ.
pub fn component_map(conn: &Connection, ch: &str, all: bool) -> Result<Option<ComponentMap>> {
    let Some(comp_id) = item_id(conn, LANG_JA, KIND_COMPONENT, ch)? else {
        return Ok(None);
    };
    let cells = kanji_cells_for_component(conn, comp_id)?;
    let total = cells.len();
    let priority_total = cells.iter().filter(|c| c.priority).count();
    let showing_all = all || priority_total == 0 || priority_total == total;
    let cells = if showing_all {
        cells
    } else {
        cells.into_iter().filter(|c| c.priority).collect()
    };
    Ok(Some(ComponentMap {
        component: ch.to_string(),
        has_kanji_page: item_id(conn, LANG_JA, KIND_KANJI, ch)?.is_some(),
        total,
        priority_total,
        showing_all,
        cells,
    }))
}

/// KANJIDIC2: lớp 1–6 là chữ jōyō dạy ở tiểu học, 8 là jōyō còn lại.
pub fn is_joyo_grade(grade: i64) -> bool {
    (1..=6).contains(&grade) || grade == 8
}

fn components_of(conn: &Connection, kanji_id: i64) -> Result<Vec<(i64, String)>> {
    let mut stmt = conn.prepare_cached(
        "SELECT c.id, c.key FROM link l JOIN knowledge_item c ON c.id = l.to_id
         WHERE l.from_id = ?1 AND l.kind = 'component'
         ORDER BY l.position, c.key",
    )?;
    let rows = stmt.query_map([kanji_id], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

fn count_links_to(conn: &Connection, to_id: i64, kind: &str) -> Result<usize> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM link WHERE to_id = ?1 AND kind = ?2",
        params![to_id, kind],
        |r| r.get(0),
    )?;
    Ok(usize::try_from(n).unwrap_or(0))
}

fn words_with_kanji(conn: &Connection, kanji_id: i64, limit: i64) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare_cached(
        "SELECT w.id FROM link l JOIN knowledge_item w ON w.id = l.from_id
         WHERE l.to_id = ?1 AND l.kind = 'kanji_in_word' AND w.retired_at IS NULL
         ORDER BY w.jlpt_level IS NULL, w.jlpt_level DESC, w.is_common DESC,
                  w.sort_rank IS NULL, w.sort_rank, w.id
         LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![kanji_id, limit], |r| r.get::<_, i64>(0))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Mọi chữ Hán chứa một thành phần, đã xếp: ưu tiên trước, rồi theo tần suất, số nét.
fn kanji_cells_for_component(conn: &Connection, comp_id: i64) -> Result<Vec<KanjiCell>> {
    let mut stmt = conn.prepare_cached(
        "SELECT k.id, k.key, k.is_common,
                EXISTS (SELECT 1 FROM link w JOIN knowledge_item wi ON wi.id = w.from_id
                        WHERE w.to_id = k.id AND w.kind = 'kanji_in_word'
                          AND wi.retired_at IS NULL)
         FROM link l JOIN knowledge_item k ON k.id = l.from_id
         WHERE l.to_id = ?1 AND l.kind = 'component' AND k.kind = 'kanji'",
    )?;
    let rows = stmt.query_map([comp_id], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, bool>(2)?,
            r.get::<_, bool>(3)?,
        ))
    })?;
    let mut base = Vec::new();
    for row in rows {
        base.push(row?);
    }
    let ids: Vec<i64> = base.iter().map(|b| b.0).collect();
    let all_fields = fields_many(conn, &ids)?;
    let empty = HashMap::new();
    let mut cells: Vec<KanjiCell> = base
        .into_iter()
        .map(|(id, ch, joyo, in_word)| {
            let f = all_fields.get(&id).unwrap_or(&empty);
            KanjiCell {
                han_viet: han_viet::resolve(
                    &ch,
                    &list_field(f, FIELD_HAN_VIET),
                    &list_field(f, coverage::FIELD_KANJIDIC2),
                ),
                ch,
                meaning: list_field(f, "meanings_en").into_iter().next(),
                strokes: int_field(f, "strokes"),
                freq: int_field(f, "freq"),
                joyo,
                in_jlpt_word: in_word,
                priority: joyo || in_word,
            }
        })
        .collect();
    sort_cells(&mut cells);
    Ok(cells)
}

fn sort_cells(cells: &mut [KanjiCell]) {
    cells.sort_by(|a, b| {
        b.priority
            .cmp(&a.priority)
            .then(a.freq.unwrap_or(i64::MAX).cmp(&b.freq.unwrap_or(i64::MAX)))
            .then(
                a.strokes
                    .unwrap_or(i64::MAX)
                    .cmp(&b.strokes.unwrap_or(i64::MAX)),
            )
            .then_with(|| a.ch.cmp(&b.ch))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    const NOW: &str = "2026-12-01T02:00:00.000Z";

    fn kanji(conn: &Connection, ch: &str, joyo: bool) -> i64 {
        upsert_item(
            conn,
            &ItemSpec {
                lang: LANG_JA,
                kind: KIND_KANJI,
                key: ch,
                jlpt_level: None,
                is_common: joyo,
                sort_rank: None,
                source_ref: None,
            },
            NOW,
        )
        .unwrap()
    }

    #[test]
    fn upsert_returns_same_id_on_conflict() {
        let conn = db::open_in_memory().unwrap();
        let a = kanji(&conn, "木", true);
        let b = kanji(&conn, "木", true);
        assert_eq!(a, b);
        assert_eq!(count_items(&conn, KIND_KANJI).unwrap(), 1);
    }

    #[test]
    fn source_update_never_overwrites_manual_field() {
        let conn = db::open_in_memory().unwrap();
        let id = kanji(&conn, "学", true);
        set_source_field(&conn, id, "meanings_en", r#"["study"]"#, "kanjidic2", NOW).unwrap();
        set_manual_field(&conn, id, "meanings_en", r#"["học"]"#, NOW).unwrap();
        set_source_field(
            &conn,
            id,
            "meanings_en",
            r#"["learning"]"#,
            "kanjidic2",
            NOW,
        )
        .unwrap();
        let (value, origin) = field_with_origin(&conn, id, "meanings_en")
            .unwrap()
            .unwrap();
        assert_eq!(value, r#"["học"]"#);
        assert_eq!(origin, "manual");
    }

    #[test]
    fn component_map_puts_priority_kanji_first_and_hides_rest_by_default() {
        let conn = db::open_in_memory().unwrap();
        let comp = upsert_item(
            &conn,
            &ItemSpec {
                lang: LANG_JA,
                kind: KIND_COMPONENT,
                key: "木",
                jlpt_level: None,
                is_common: false,
                sort_rank: None,
                source_ref: None,
            },
            NOW,
        )
        .unwrap();
        let rare = kanji(&conn, "鬱", false);
        let common = kanji(&conn, "林", true);
        add_link(&conn, rare, comp, LINK_COMPONENT, Some(0), NOW).unwrap();
        add_link(&conn, common, comp, LINK_COMPONENT, Some(0), NOW).unwrap();

        let map = component_map(&conn, "木", false).unwrap().unwrap();
        assert_eq!(map.total, 2);
        assert_eq!(map.priority_total, 1);
        assert!(!map.showing_all);
        assert_eq!(map.cells.len(), 1);
        assert_eq!(map.cells[0].ch, "林");

        let all = component_map(&conn, "木", true).unwrap().unwrap();
        let chars: Vec<&str> = all.cells.iter().map(|c| c.ch.as_str()).collect();
        assert_eq!(chars, ["林", "鬱"]);
    }

    #[test]
    fn joyo_grades() {
        assert!(is_joyo_grade(1));
        assert!(is_joyo_grade(6));
        assert!(is_joyo_grade(8));
        assert!(!is_joyo_grade(9));
        assert!(!is_joyo_grade(10));
    }
}
