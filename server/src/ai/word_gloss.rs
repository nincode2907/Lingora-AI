//! `word_gloss`: dịch nhanh theo lô nghĩa ngắn tiếng Việt của từ đang hiện mà chỉ có nghĩa tiếng Anh
//! của JMdict (danh sách «Học một chữ, hiểu nhiều từ» ở trang chữ Hán, từ hỗ trợ trong câu). Rẻ hơn
//! `word_enrich` nhiều: mỗi việc [`BATCH`] từ, chỉ một nghĩa ngắn, không Hán Việt, không câu ví dụ
//! (hai thứ đó vẫn do `word_enrich` soạn khi từ tới lượt học).
//!
//! Cả đường dọc của loại việc nằm ở đây (đầu vào, lời nhắc, khuôn, phần kiểm, ghi kết quả, xếp việc);
//! `ai/mod.rs` chỉ nối vào các điểm chung.
//!
//! - Trường ghi: `gloss_vi`, luôn origin `ai`, qua [`content::set_ai_field`]: không ghi đè dữ liệu
//!   gốc hay bản sếp sửa. Từ đã có `meanings_vi` thì bỏ qua. Không ghi `meanings_vi`, để
//!   `planner::prefetch` vẫn xếp `word_enrich` khi từ tới lượt học.
//! - Khoá chống trùng: `ids:{id,id,…}` (id tăng dần). Từ đang nằm trong việc chờ hoặc chạy, hay trong
//!   việc đã dừng ở «lỗi», thì không tự xếp lại (tránh xếp mãi một từ AI không dịch được).
//! - Xếp lúc GET (như `prefetch::enqueue_shown`): chỉ xếp việc nền, không gọi AI trực tiếp.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::schema::{version_of, KIND_WORD_GLOSS};
use super::{enqueue, job_by_key};
use crate::content::{self, WordGlossRow, FIELD_GLOSS_VI, FIELD_MEANINGS_VI, KIND_WORD};

/// Số từ mỗi việc.
pub const BATCH: usize = 25;
/// Tổng việc `word_gloss` đang chờ hoặc chạy không vượt quá chừng này (codex-server tắt thì không chất
/// thêm).
pub const MAX_OPEN_JOBS: i64 = 20;
/// Một lần gọi xét tối đa chừng này từ.
const MAX_IDS: usize = 200;
/// Nghĩa ngắn tối đa (ký tự).
pub const MAX_MEANING_CHARS: usize = 60;
/// Số nghĩa tiếng Anh gửi đi mỗi từ.
const SENSES_SENT: usize = 3;

// ---------------------------------------------------------------------------------------------
// Đầu vào, kết quả, phần kiểm

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GlossWord {
    pub id: i64,
    pub written: String,
    pub reading: String,
    pub level: Option<i64>,
    pub meanings_en: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WordGlossInput {
    pub words: Vec<GlossWord>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGloss {
    id: i64,
    meaning_vi: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGlosses {
    glosses: Vec<RawGloss>,
}

/// Kết quả đã kiểm cho một từ.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WordGlossItem {
    pub id: i64,
    pub meaning_vi: String,
}

fn chars(s: &str) -> usize {
    s.chars().count()
}

fn is_japanese(c: char) -> bool {
    content::kanji_reading::is_kana(c) || content::is_kanji(c)
}

/// Kiểm kết quả `word_gloss` v1: mỗi id trong đầu vào được trả lời đúng một lần, không id lạ;
/// `meaning_vi` không rỗng, không dài quá giới hạn, không chép lại nghĩa tiếng Anh, không có chữ
/// Nhật. Sai một từ thì bỏ cả lô.
pub fn validate(input: &WordGlossInput, value: Value) -> Result<Vec<WordGlossItem>, String> {
    let raw: RawGlosses =
        serde_json::from_value(value).map_err(|e| format!("sai khuôn word_gloss v1: {e}"))?;
    let by_id: HashMap<i64, &GlossWord> = input.words.iter().map(|w| (w.id, w)).collect();
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(raw.glosses.len());
    for g in raw.glosses {
        let Some(w) = by_id.get(&g.id) else {
            return Err(format!("id {} không có trong danh sách gửi đi", g.id));
        };
        if !seen.insert(g.id) {
            return Err(format!("id {} được trả lời hai lần", g.id));
        }
        let m = g.meaning_vi.trim().to_string();
        if m.is_empty() {
            return Err(format!("id {}: meaning_vi rỗng", g.id));
        }
        if chars(&m) > MAX_MEANING_CHARS {
            return Err(format!(
                "id {}: meaning_vi dài quá {MAX_MEANING_CHARS} ký tự",
                g.id
            ));
        }
        if m.chars().any(is_japanese) {
            return Err(format!("id {}: meaning_vi có chữ Nhật", g.id));
        }
        let english = w.meanings_en.iter().any(|en| {
            let en = en.trim();
            en.len() >= 3 && en.eq_ignore_ascii_case(&m)
                || en
                    .split([';', ','])
                    .any(|s| s.trim().len() >= 3 && s.trim().eq_ignore_ascii_case(&m))
        });
        if english {
            return Err(format!("id {}: meaning_vi vẫn là tiếng Anh", g.id));
        }
        out.push(WordGlossItem {
            id: g.id,
            meaning_vi: m,
        });
    }
    let missing: Vec<String> = input
        .words
        .iter()
        .filter(|w| !seen.contains(&w.id))
        .map(|w| w.id.to_string())
        .collect();
    if !missing.is_empty() {
        return Err(format!("thiếu câu trả lời cho id {}", missing.join(", ")));
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Lời nhắc

pub fn prompt(input: &WordGlossInput) -> String {
    let lines: Vec<String> = input
        .words
        .iter()
        .map(|w| {
            let level = w
                .level
                .map(|l| format!("N{l}"))
                .unwrap_or_else(|| "?".to_string());
            let head = if w.written == w.reading {
                w.written.clone()
            } else {
                format!("{}（{}）", w.written, w.reading)
            };
            format!(
                "- id {}: {head} ({level}) | nghĩa tiếng Anh: {}",
                w.id,
                w.meanings_en.join(" / ")
            )
        })
        .collect();
    let lines = lines.join("\n");
    format!(
        "Bạn là Lingora Coach, trợ lý soạn bài tiếng Nhật cho người Việt.\n\
         Chỉ trả về đúng MỘT đối tượng JSON theo khuôn dưới đây, không thêm chữ nào khác, không thêm \
         trường nào khác. Viết tiếng Việt có dấu, tự nhiên, ngắn gọn.\n\n\
         Dịch nghĩa thông dụng nhất của các từ tiếng Nhật dưới đây sang tiếng Việt để hiện trong danh sách \
         từ. Đây chỉ là nghĩa ngắn, KHÔNG phải bài giải thích.\n\n\
         Từ:\n{lines}\n\n\
         Khuôn JSON:\n\
         {{\"glosses\": [{{\"id\": <id>, \"meaning_vi\": \"...\"}}]}}\n\n\
         Yêu cầu:\n\
         - Trả lời đúng một lần cho MỖI id ở trên, không bỏ id nào, không thêm id nào.\n\
         - meaning_vi: tối đa {MAX_MEANING_CHARS} ký tự, 1–2 nghĩa chính cách nhau bằng dấu chấm phẩy, theo \
         nghĩa tiếng Anh đã cho (nghĩa đầu là nghĩa chính), ví dụ 大切 → “quan trọng; quý giá”.\n\
         - Không chép lại tiếng Anh, không thêm romaji, không viết chữ Nhật, không thêm ví dụ.\n",
    )
}

// ---------------------------------------------------------------------------------------------
// Ghi kết quả

/// Ghi kết quả đã kiểm. Từ không còn trong kho hay đã có `meanings_vi` thì bỏ qua; ghi qua
/// `set_ai_field` (không ghi đè dữ liệu gốc hay bản sửa tay).
pub fn apply(conn: &Connection, items: &[WordGlossItem], now: &str) -> Result<()> {
    for g in items {
        if content::item_kind(conn, g.id)?.as_deref() != Some(KIND_WORD) {
            continue;
        }
        let has_meanings: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM item_field WHERE item_id = ?1 AND field = ?2
                              AND TRIM(value) NOT IN ('', '[]'))",
            params![g.id, FIELD_MEANINGS_VI],
            |r| r.get(0),
        )?;
        if !has_meanings {
            content::set_ai_field(conn, g.id, FIELD_GLOSS_VI, &g.meaning_vi, now)?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Xếp việc

pub fn input_key(ids: &[i64]) -> String {
    let mut sorted = ids.to_vec();
    sorted.sort_unstable();
    format!(
        "ids:{}",
        sorted
            .iter()
            .map(i64::to_string)
            .collect::<Vec<_>>()
            .join(",")
    )
}

fn ids_of_key(key: &str) -> Vec<i64> {
    key.strip_prefix("ids:")
        .unwrap_or("")
        .split(',')
        .filter_map(|n| n.parse().ok())
        .collect()
}

/// Từ nằm trong việc đang chờ, đang chạy hay đã dừng ở «lỗi», và số việc đang mở.
fn covered(conn: &Connection) -> Result<(HashSet<i64>, i64)> {
    let mut ids = HashSet::new();
    let mut open = 0;
    let Some(version) = version_of(KIND_WORD_GLOSS) else {
        return Ok((ids, open));
    };
    let mut stmt = conn.prepare_cached(
        "SELECT input_key, status FROM ai_job
         WHERE kind = ?1 AND schema_version = ?2 AND status IN ('pending', 'running', 'failed')",
    )?;
    let rows = stmt.query_map(params![KIND_WORD_GLOSS, version], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (key, status) = row?;
        if status != "failed" {
            open += 1;
        }
        ids.extend(ids_of_key(&key));
    }
    Ok((ids, open))
}

fn to_word(r: &WordGlossRow) -> GlossWord {
    GlossWord {
        id: r.id,
        written: r.written.clone(),
        reading: r.reading.clone(),
        level: r.jlpt_level,
        meanings_en: r.meanings_en.iter().take(SENSES_SENT).cloned().collect(),
    }
}

/// Xếp việc dịch nhanh cho các từ `ids` (theo thứ tự) còn chỉ có nghĩa tiếng Anh và chưa nằm trong
/// việc nào đang mở hay đã lỗi; không vượt [`MAX_OPEN_JOBS`]. Mục không phải từ thì bỏ qua. Trả số từ
/// đã xếp.
pub fn enqueue_ids(conn: &Connection, ids: &[i64], now: DateTime<Utc>) -> Result<usize> {
    if ids.is_empty() {
        return Ok(0);
    }
    let ids: Vec<i64> = ids.iter().copied().take(MAX_IDS).collect();
    let (cov, open) = covered(conn)?;
    let rows: Vec<WordGlossRow> = content::word_gloss_rows_of(conn, &ids)?
        .into_iter()
        .filter(|r| !cov.contains(&r.id))
        .collect();
    let room = usize::try_from(MAX_OPEN_JOBS - open).unwrap_or(0);
    let mut queued = 0;
    for chunk in rows.chunks(BATCH).take(room) {
        let ids: Vec<i64> = chunk.iter().map(|r| r.id).collect();
        let key = input_key(&ids);
        if job_by_key(conn, KIND_WORD_GLOSS, &key)?.is_some() {
            continue;
        }
        let input = WordGlossInput {
            words: chunk.iter().map(to_word).collect(),
        };
        enqueue(
            conn,
            KIND_WORD_GLOSS,
            &key,
            &serde_json::to_value(&input)?,
            now,
            false,
        )?;
        queued += chunk.len();
    }
    Ok(queued)
}

/// Cấp dịch sẵn nghĩa ngắn cho cả cấp: bài dò và bài đầu của người mới lấy từ ở đây, không để hiện
/// tiếng Anh trong lúc chờ AI soạn từng từ.
const BASIC_LEVELS: [i64; 2] = [5, 4];

/// Xếp một lô từ N5 rồi N4 chưa có nghĩa tiếng Việt. Chỉ gọi khi hàng đợi AI đã rảnh, và chỉ khi
/// không còn việc dịch nhanh nào đang mở, nên luôn đứng sau mọi việc khác. Từ nằm trong lô đã lỗi thì
/// không xếp lại. Trả số từ đã xếp.
pub fn enqueue_basics(conn: &Connection, now: DateTime<Utc>) -> Result<usize> {
    let (cov, open) = covered(conn)?;
    if open > 0 {
        return Ok(0);
    }
    for level in BASIC_LEVELS {
        let ids: Vec<i64> = content::words_without_vi(conn, content::LANG_JA, level)?
            .into_iter()
            .filter(|id| !cov.contains(id))
            .take(BATCH)
            .collect();
        let queued = enqueue_ids(conn, &ids, now)?;
        if queued > 0 {
            return Ok(queued);
        }
    }
    Ok(0)
}

/// Như [`enqueue_ids`] nhưng chỉ ghi log khi lỗi (phần thêm của một GET, không làm hỏng trang).
pub fn enqueue_best_effort(conn: &Connection, ids: &[i64], now: DateTime<Utc>) -> usize {
    enqueue_ids(conn, ids, now).unwrap_or_else(|e| {
        tracing::warn!("xếp việc dịch nhanh nghĩa từ lỗi: {e:#}");
        0
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn input() -> WordGlossInput {
        WordGlossInput {
            words: vec![
                GlossWord {
                    id: 1,
                    written: "大切".into(),
                    reading: "たいせつ".into(),
                    level: Some(5),
                    meanings_en: vec!["important; significant".into()],
                },
                GlossWord {
                    id: 2,
                    written: "大学".into(),
                    reading: "だいがく".into(),
                    level: Some(5),
                    meanings_en: vec!["university; college".into()],
                },
            ],
        }
    }

    fn good() -> Value {
        json!({"glosses": [
            {"id": 1, "meaning_vi": "quan trọng; quý giá"},
            {"id": 2, "meaning_vi": "đại học"}
        ]})
    }

    #[test]
    fn accepts_a_complete_answer() {
        let out = validate(&input(), good()).unwrap();
        assert_eq!(out.len(), 2);
        assert_eq!(out[1].meaning_vi, "đại học");
    }

    #[test]
    fn rejects_missing_extra_duplicate_and_unknown_fields() {
        let mut v = good();
        v["glosses"].as_array_mut().unwrap().pop();
        assert!(validate(&input(), v).unwrap_err().contains("thiếu"));
        let mut v = good();
        v["glosses"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": 9, "meaning_vi": "x"}));
        assert!(validate(&input(), v).unwrap_err().contains('9'));
        let mut v = good();
        v["glosses"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": 2, "meaning_vi": "trường"}));
        assert!(validate(&input(), v).unwrap_err().contains("hai lần"));
        let mut v = good();
        v["glosses"][0]["extra"] = json!(1);
        assert!(validate(&input(), v).is_err());
        assert!(validate(&input(), json!({"glosses": "x"})).is_err());
    }

    #[test]
    fn rejects_empty_long_english_and_japanese_text() {
        let mut v = good();
        v["glosses"][0]["meaning_vi"] = json!("  ");
        assert!(validate(&input(), v).is_err());
        let mut v = good();
        v["glosses"][0]["meaning_vi"] = json!("a".repeat(MAX_MEANING_CHARS + 1));
        assert!(validate(&input(), v).is_err());
        let mut v = good();
        v["glosses"][1]["meaning_vi"] = json!("University");
        assert!(validate(&input(), v).unwrap_err().contains("tiếng Anh"));
        let mut v = good();
        v["glosses"][1]["meaning_vi"] = json!("đại học (だいがく)");
        assert!(validate(&input(), v).unwrap_err().contains("chữ Nhật"));
    }

    #[test]
    fn key_is_sorted_and_prompt_lists_every_id() {
        assert_eq!(input_key(&[5, 2, 9]), "ids:2,5,9");
        assert_eq!(ids_of_key("ids:2,5,9"), vec![2, 5, 9]);
        let p = prompt(&input());
        assert!(
            p.contains("id 1: 大切（たいせつ）") && p.contains("id 2:"),
            "{p}"
        );
        assert!(p.contains("glosses"));
    }
}
