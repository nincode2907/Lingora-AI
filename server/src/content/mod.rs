//! `content`: dữ liệu gốc, đơn vị kiến thức, trường kèm nguồn và bảng liên kết chung.
//!
//! Bảng của module này: `knowledge_item`, `item_field`, `link`, `content_meta`.
//! Module khác chỉ đọc nội dung qua các hàm công khai ở đây.

pub mod coverage;
pub mod fingerprint;
pub mod import;
mod import_jlpt;
mod import_jmdict;
mod import_kanjidic;
mod import_kradfile;
mod import_unihan;
mod json_stream;

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

pub use import_jlpt::is_kanji;
pub use import_kradfile::display_component;

pub const LANG_JA: &str = "ja";

pub const KIND_WORD: &str = "word";
pub const KIND_KANJI: &str = "kanji";
pub const KIND_COMPONENT: &str = "component";

/// Liên kết từ → kanji có trong từ.
pub const LINK_KANJI_IN_WORD: &str = "kanji_in_word";
/// Liên kết kanji → thành phần cấu tạo.
pub const LINK_COMPONENT: &str = "component";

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

/// Loại của mục (`word`, `kanji`, `component`), `None` nếu không có mục.
pub fn kind_of(conn: &Connection, id: i64) -> Result<Option<String>> {
    Ok(conn
        .query_row("SELECT kind FROM knowledge_item WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .optional()?)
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
#[derive(Debug, Clone, Serialize)]
pub struct WordView {
    pub id: i64,
    pub written: String,
    pub reading: String,
    /// Nghĩa tạm bằng tiếng Anh (mỗi phần tử là một nghĩa của JMdict).
    pub meanings: Vec<String>,
    pub jlpt_level: Option<i64>,
    pub is_common: bool,
    /// Kanji có trong từ, theo thứ tự xuất hiện, chỉ gồm chữ có trong kho.
    pub kanji: Vec<String>,
}

pub fn word_view(conn: &Connection, item_id: i64) -> Result<Option<WordView>> {
    let Some(item) = item_by_id(conn, item_id)? else {
        return Ok(None);
    };
    if item.kind != KIND_WORD {
        return Ok(None);
    }
    let f = fields(conn, item.id)?;
    let (key_written, key_reading) = item
        .key
        .split_once('|')
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .unwrap_or_else(|| (item.key.clone(), item.key.clone()));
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
    Ok(Some(WordView {
        id: item.id,
        written: text_field(&f, "written").unwrap_or(key_written),
        reading: text_field(&f, "reading").unwrap_or(key_reading),
        meanings: list_field(&f, "meanings_en"),
        jlpt_level: item.jlpt_level,
        is_common: item.is_common,
        kanji,
    }))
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
/// Từ bị đánh dấu «không còn trong dữ liệu gốc» (ví dụ do bộ nạp cũ nạp sai) không có ở đây.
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
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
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
    /// Âm Hán Việt từ Unihan; rỗng nghĩa là dữ liệu chưa có.
    pub han_viet: Vec<String>,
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
    let f = fields(conn, id)?;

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
        han_viet: list_field(&f, "han_viet"),
        components,
        shared,
        as_component_count,
        words,
    }))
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
                ch,
                han_viet: list_field(f, "han_viet"),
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
