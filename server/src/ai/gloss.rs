//! `grammar_gloss`: dịch nhanh theo lô phần hiện ở danh sách «Ngữ pháp» (nghĩa ngắn và ghi chú trong
//! ngoặc của khoá mẫu như `〜が（subject）`) sang tiếng Việt. Rẻ hơn `grammar_enrich` rất nhiều: mỗi
//! việc [`BATCH`] mẫu, không giải thích, không bài tập (hai thứ đó vẫn soạn lười khi mẫu được đề
//! xuất hoặc mở ra).
//!
//! Cả đường dọc của loại việc này nằm ở đây (đầu vào, lời nhắc, khuôn, phần kiểm, ghi kết quả, xếp
//! việc, đếm tiến độ); `ai/mod.rs` chỉ nối vào các điểm chung (`prompt_for`, `check_shape`,
//! `apply_result`).
//!
//! - Trường ghi: `gloss_vi` (nghĩa ngắn) và `label_vi` (ghi chú trong ngoặc), luôn origin `ai`, qua
//!   [`content::set_ai_field`]: không ghi đè dữ liệu gốc hay bản sếp sửa. Mẫu đã có `meanings_vi`
//!   (soạn kỹ hoặc sếp sửa) thì bỏ qua phần nghĩa.
//! - Khoá chống trùng: `ids:{id,id,…}` (id tăng dần). Mẫu đang nằm trong một việc chờ hoặc chạy thì
//!   không xếp lại; việc đã xong thì mẫu đã có trường nên không còn «cần dịch».

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::schema::{version_of, KIND_GRAMMAR_GLOSS};
use super::{enqueue, job_by_key};
use crate::content::grammar::{self, GlossRow};
use crate::content::{self, FIELD_GLOSS_VI, FIELD_LABEL_VI, FIELD_MEANINGS_VI, KIND_GRAMMAR};

/// Số mẫu mỗi việc.
pub const BATCH: usize = 25;
/// Một lần bấm «Dịch» xếp tối đa chừng này việc (đủ cho cả 526 mẫu: 22 việc).
pub const MAX_JOBS_PER_REQUEST: usize = 24;
/// Tổng việc dịch đang chờ hoặc chạy không vượt quá chừng này (codex-server tắt thì không chất thêm).
pub const MAX_OPEN_JOBS: i64 = 60;
/// Nghĩa ngắn tối đa (ký tự).
pub const MAX_MEANING_CHARS: usize = 80;
/// Ghi chú trong ngoặc tối đa (ký tự).
pub const MAX_LABEL_CHARS: usize = 40;

// ---------------------------------------------------------------------------------------------
// Đầu vào, kết quả, phần kiểm

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GlossPattern {
    pub id: i64,
    pub pattern: String,
    pub level: Option<i64>,
    pub meaning_en: String,
    /// Cần nghĩa ngắn tiếng Việt cho mẫu này (mẫu đã có nghĩa chỉ thiếu ghi chú thì `false`).
    pub need_meaning: bool,
    /// Ghi chú tiếng Anh trong ngoặc của khoá mẫu; chưa có bản tiếng Việt thì cần dịch.
    pub label_en: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GlossInput {
    pub patterns: Vec<GlossPattern>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGloss {
    id: i64,
    #[serde(default)]
    meaning_vi: Option<String>,
    #[serde(default)]
    label_vi: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGlosses {
    glosses: Vec<RawGloss>,
}

/// Kết quả đã kiểm cho một mẫu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GlossItem {
    pub id: i64,
    pub meaning_vi: Option<String>,
    pub label_vi: Option<String>,
}

fn chars(s: &str) -> usize {
    s.chars().count()
}

/// Kiểm kết quả `grammar_gloss` v1: mỗi id trong đầu vào được trả lời đúng một lần, không id lạ;
/// `meaning_vi` (khi mẫu cần) và `label_vi` (khi khoá có ghi chú chưa dịch) không rỗng, không dài quá
/// giới hạn; `label_vi` của mẫu không có ghi chú thì phải là `null`. Sai một mẫu thì bỏ cả lô.
pub fn validate(input: &GlossInput, value: Value) -> Result<Vec<GlossItem>, String> {
    let raw: RawGlosses =
        serde_json::from_value(value).map_err(|e| format!("sai khuôn grammar_gloss v1: {e}"))?;
    let by_id: HashMap<i64, &GlossPattern> = input.patterns.iter().map(|p| (p.id, p)).collect();
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(raw.glosses.len());
    for g in raw.glosses {
        let Some(p) = by_id.get(&g.id) else {
            return Err(format!("id {} không có trong danh sách gửi đi", g.id));
        };
        if !seen.insert(g.id) {
            return Err(format!("id {} được trả lời hai lần", g.id));
        }
        let meaning_vi = g.meaning_vi.map(|m| m.trim().to_string());
        if p.need_meaning {
            let m = meaning_vi.as_deref().unwrap_or("");
            if m.is_empty() {
                return Err(format!("id {}: meaning_vi rỗng", g.id));
            }
            if chars(m) > MAX_MEANING_CHARS {
                return Err(format!(
                    "id {}: meaning_vi dài quá {MAX_MEANING_CHARS} ký tự",
                    g.id
                ));
            }
            let en = p.meaning_en.trim();
            if en.len() >= 4 && en.is_ascii() && en.eq_ignore_ascii_case(m) {
                return Err(format!("id {}: meaning_vi vẫn là tiếng Anh", g.id));
            }
        }
        let label_vi = g.label_vi.map(|l| l.trim().to_string());
        match (&p.label_en, label_vi.as_deref()) {
            (Some(_), None | Some("")) => {
                return Err(format!(
                    "id {}: thiếu label_vi cho ghi chú trong ngoặc",
                    g.id
                ));
            }
            (Some(_), Some(l)) if chars(l) > MAX_LABEL_CHARS => {
                return Err(format!(
                    "id {}: label_vi dài quá {MAX_LABEL_CHARS} ký tự",
                    g.id
                ));
            }
            (None, Some(l)) if !l.is_empty() => {
                return Err(format!(
                    "id {}: khoá mẫu không có ghi chú trong ngoặc nên label_vi phải là null",
                    g.id
                ));
            }
            _ => {}
        }
        out.push(GlossItem {
            id: g.id,
            meaning_vi: meaning_vi.filter(|m| !m.is_empty()),
            label_vi: label_vi.filter(|l| !l.is_empty()),
        });
    }
    let missing: Vec<String> = input
        .patterns
        .iter()
        .filter(|p| !seen.contains(&p.id))
        .map(|p| p.id.to_string())
        .collect();
    if !missing.is_empty() {
        return Err(format!("thiếu câu trả lời cho id {}", missing.join(", ")));
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Lời nhắc

pub fn prompt(input: &GlossInput) -> String {
    let lines: Vec<String> = input
        .patterns
        .iter()
        .map(|p| {
            let level = p.level.map(|l| format!("N{l}")).unwrap_or_else(|| "?".to_string());
            format!(
                "- id {}: {} ({level}) | nghĩa tiếng Anh: {} | cần meaning_vi: {} | ghi chú trong ngoặc cần dịch: {}",
                p.id,
                p.pattern,
                if p.meaning_en.trim().is_empty() {
                    "(không có)"
                } else {
                    p.meaning_en.trim()
                },
                if p.need_meaning { "có" } else { "không" },
                p.label_en.as_deref().unwrap_or("(không có)"),
            )
        })
        .collect();
    let lines = lines.join("\n");
    format!(
        "Bạn là Lingora Coach, trợ lý soạn bài tiếng Nhật cho người Việt.\n\
         Chỉ trả về đúng MỘT đối tượng JSON theo khuôn dưới đây, không thêm chữ nào khác, không thêm \
         trường nào khác. Viết tiếng Việt có dấu, tự nhiên, ngắn gọn.\n\n\
         Dịch tên gọi ngắn của các mẫu ngữ pháp tiếng Nhật dưới đây sang tiếng Việt để hiện trong danh sách. \
         Đây chỉ là nhãn ngắn, KHÔNG phải bài giải thích.\n\n\
         Mẫu:\n{lines}\n\n\
         Khuôn JSON:\n\
         {{\"glosses\": [{{\"id\": <id>, \"meaning_vi\": \"...\" hoặc null, \"label_vi\": \"...\" hoặc null}}]}}\n\n\
         Yêu cầu:\n\
         - Trả lời đúng một lần cho MỖI id ở trên, không bỏ id nào, không thêm id nào.\n\
         - meaning_vi: nghĩa ngắn (tối đa {MAX_MEANING_CHARS} ký tự), cùng nghĩa với nghĩa tiếng Anh, không giải thích dài, \
         không thêm ví dụ. Mẫu ghi “cần meaning_vi: không” thì để null.\n\
         - label_vi: tiếng Việt của ghi chú trong ngoặc (tối đa {MAX_LABEL_CHARS} ký tự, thường 1–4 từ, ví dụ subject → \
         “chủ ngữ”, destination → “nơi đến”, place of existence → “nơi tồn tại”). Mẫu không có ghi chú cần dịch thì \
         label_vi PHẢI là null.\n\
         - Giữ nguyên chữ Nhật và ký hiệu như 〜, không thêm romaji, không chép lại tiếng Anh.\n",
    )
}

// ---------------------------------------------------------------------------------------------
// Ghi kết quả

/// Ghi kết quả đã kiểm. Mẫu không còn trong kho thì bỏ qua; nghĩa chỉ ghi khi mẫu chưa có
/// `meanings_vi`; mọi trường qua `set_ai_field` (không ghi đè dữ liệu gốc hay bản sửa tay).
pub fn apply(conn: &Connection, items: &[GlossItem], now: &str) -> Result<()> {
    for g in items {
        if content::item_kind(conn, g.id)?.as_deref() != Some(KIND_GRAMMAR) {
            continue;
        }
        let has_meanings: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM item_field WHERE item_id = ?1 AND field = ?2
                              AND TRIM(value) NOT IN ('', '[]'))",
            params![g.id, FIELD_MEANINGS_VI],
            |r| r.get(0),
        )?;
        if let (false, Some(m)) = (has_meanings, &g.meaning_vi) {
            content::set_ai_field(conn, g.id, FIELD_GLOSS_VI, m, now)?;
        }
        let has_label = content::item_key(conn, g.id)?
            .and_then(|k| grammar::label_of(&k))
            .is_some();
        if let (true, Some(l)) = (has_label, &g.label_vi) {
            content::set_ai_field(conn, g.id, FIELD_LABEL_VI, l, now)?;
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

/// Mẫu nằm trong việc dịch đang chờ hoặc chạy (`open`) và trong việc đã dừng ở «lỗi» (`failed`).
#[derive(Debug, Default)]
struct Cover {
    open: HashSet<i64>,
    failed: HashSet<i64>,
    open_jobs: i64,
}

fn cover(conn: &Connection) -> Result<Cover> {
    let mut c = Cover::default();
    let Some(version) = version_of(KIND_GRAMMAR_GLOSS) else {
        return Ok(c);
    };
    let mut stmt = conn.prepare(
        "SELECT input_key, status FROM ai_job
         WHERE kind = ?1 AND schema_version = ?2 AND status IN ('pending', 'running', 'failed')",
    )?;
    let rows = stmt.query_map(params![KIND_GRAMMAR_GLOSS, version], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (key, status) = row?;
        if status == "failed" {
            c.failed.extend(ids_of_key(&key));
        } else {
            c.open_jobs += 1;
            c.open.extend(ids_of_key(&key));
        }
    }
    Ok(c)
}

fn to_pattern(r: &GlossRow) -> GlossPattern {
    GlossPattern {
        id: r.id,
        pattern: r.pattern.clone(),
        level: r.level,
        meaning_en: r.meaning_en.clone(),
        need_meaning: r.needs_meaning(),
        label_en: r.label_en.clone().filter(|_| r.needs_label()),
    }
}

/// Xếp các lô cho `rows` (đã lọc: còn cần dịch, chưa nằm trong việc đang mở), tối đa `max_jobs` việc.
/// Trả số mẫu đã xếp (việc `failed` cùng lô được đặt về chờ; việc đã xong hay đang mở thì giữ).
fn enqueue_rows(
    conn: &Connection,
    rows: &[&GlossRow],
    max_jobs: usize,
    now: DateTime<Utc>,
) -> Result<usize> {
    let mut queued = 0;
    for chunk in rows.chunks(BATCH).take(max_jobs) {
        let ids: Vec<i64> = chunk.iter().map(|r| r.id).collect();
        let key = input_key(&ids);
        let force = match job_by_key(conn, KIND_GRAMMAR_GLOSS, &key)? {
            Some(j) if j.status == "failed" => true,
            Some(_) => continue,
            None => false,
        };
        let input = GlossInput {
            patterns: chunk.iter().map(|r| to_pattern(r)).collect(),
        };
        enqueue(
            conn,
            KIND_GRAMMAR_GLOSS,
            &key,
            &serde_json::to_value(&input)?,
            now,
            force,
        )?;
        queued += chunk.len();
    }
    Ok(queued)
}

/// Kết quả một lần bấm «Dịch».
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EnqueueReport {
    /// Mẫu vừa được xếp vào việc mới.
    pub queued: usize,
    /// Mẫu còn cần dịch nhưng đã nằm trong việc đang chờ hoặc chạy.
    pub already: usize,
    /// Tổng số mẫu của bộ lọc.
    pub total: usize,
    /// Mẫu còn cần dịch mà lần này chưa xếp được (chạm giới hạn việc đang mở): bấm lại sau.
    pub remaining: usize,
}

/// Xếp việc dịch cho các mẫu còn thiếu tiếng Việt của một cấp (hoặc mọi cấp khi `level` là `None`).
/// Không gọi AI; mỗi lần xếp tối đa [`MAX_JOBS_PER_REQUEST`] việc và không để việc đang mở vượt
/// [`MAX_OPEN_JOBS`].
pub fn enqueue_level(
    conn: &Connection,
    level: Option<i64>,
    now: DateTime<Utc>,
) -> Result<EnqueueReport> {
    let rows = grammar::gloss_rows(conn, level)?;
    let cov = cover(conn)?;
    let pending: Vec<&GlossRow> = rows.iter().filter(|r| r.pending()).collect();
    let already = pending.iter().filter(|r| cov.open.contains(&r.id)).count();
    let todo: Vec<&GlossRow> = pending
        .iter()
        .copied()
        .filter(|r| !cov.open.contains(&r.id))
        .collect();
    let room = usize::try_from(MAX_OPEN_JOBS - cov.open_jobs).unwrap_or(0);
    let queued = enqueue_rows(conn, &todo, MAX_JOBS_PER_REQUEST.min(room), now)?;
    Ok(EnqueueReport {
        queued,
        already,
        total: rows.len(),
        remaining: todo.len().saturating_sub(queued),
    })
}

/// Soạn trước cho các mẫu sắp đề xuất: chỉ mẫu còn cần dịch và chưa nằm trong việc đang mở; không
/// vượt [`MAX_OPEN_JOBS`]. Trả số mẫu đã xếp.
pub fn enqueue_ids(conn: &Connection, ids: &[i64], now: DateTime<Utc>) -> Result<usize> {
    if ids.is_empty() {
        return Ok(0);
    }
    let rows = grammar::gloss_rows_of(conn, ids)?;
    let cov = cover(conn)?;
    let todo: Vec<&GlossRow> = rows
        .iter()
        .filter(|r| r.pending() && !cov.open.contains(&r.id))
        .collect();
    let room = usize::try_from(MAX_OPEN_JOBS - cov.open_jobs).unwrap_or(0);
    enqueue_rows(conn, &todo, room, now)
}

// ---------------------------------------------------------------------------------------------
// Tiến độ

/// Số mẫu của một cấp (hoặc tất cả).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Counts {
    pub total: usize,
    /// Đã có đủ tiếng Việt (nghĩa ngắn và, nếu khoá có ghi chú, cả ghi chú).
    pub translated: usize,
    pub pending: usize,
    /// Trong `pending`: đang nằm trong việc chờ hoặc chạy.
    pub in_flight: usize,
    /// Trong `pending`: nằm trong việc đã dừng ở «lỗi» (bấm «Dịch» để thử lại).
    pub failed: usize,
}

impl Counts {
    fn add(&mut self, r: &GlossRow, cov: &Cover) {
        self.total += 1;
        if !r.pending() {
            self.translated += 1;
            return;
        }
        self.pending += 1;
        if cov.open.contains(&r.id) {
            self.in_flight += 1;
        } else if cov.failed.contains(&r.id) {
            self.failed += 1;
        }
    }
}

/// Tiến độ dịch theo cấp (N5 trước) và tổng.
pub fn progress(conn: &Connection) -> Result<Value> {
    let rows = grammar::gloss_rows(conn, None)?;
    let cov = cover(conn)?;
    let mut all = Counts::default();
    let mut levels: Vec<(Option<i64>, Counts)> = Vec::new();
    for r in &rows {
        all.add(r, &cov);
        match levels.iter_mut().find(|(l, _)| *l == r.level) {
            Some((_, c)) => c.add(r, &cov),
            None => {
                let mut c = Counts::default();
                c.add(r, &cov);
                levels.push((r.level, c));
            }
        }
    }
    let levels: Vec<Value> = levels
        .into_iter()
        .map(|(level, c)| {
            let mut v = serde_json::to_value(c).unwrap_or(Value::Null);
            v["level"] = json!(level);
            v
        })
        .collect();
    Ok(json!({ "all": all, "levels": levels, "open_jobs": cov.open_jobs }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> GlossInput {
        GlossInput {
            patterns: vec![
                GlossPattern {
                    id: 1,
                    pattern: "〜が（subject）".into(),
                    level: Some(5),
                    meaning_en: "subject marker".into(),
                    need_meaning: true,
                    label_en: Some("subject".into()),
                },
                GlossPattern {
                    id: 2,
                    pattern: "〜から".into(),
                    level: Some(5),
                    meaning_en: "because".into(),
                    need_meaning: true,
                    label_en: None,
                },
                GlossPattern {
                    id: 3,
                    pattern: "〜に（destination）".into(),
                    level: Some(5),
                    meaning_en: "to".into(),
                    need_meaning: false,
                    label_en: Some("destination".into()),
                },
            ],
        }
    }

    fn good() -> Value {
        json!({"glosses": [
            {"id": 1, "meaning_vi": "trợ từ chỉ chủ ngữ", "label_vi": "chủ ngữ"},
            {"id": 2, "meaning_vi": "vì, bởi vì", "label_vi": null},
            {"id": 3, "meaning_vi": null, "label_vi": "nơi đến"}
        ]})
    }

    #[test]
    fn accepts_a_complete_answer() {
        let out = validate(&input(), good()).unwrap();
        assert_eq!(out.len(), 3);
        assert_eq!(out[2].meaning_vi, None);
        assert_eq!(out[2].label_vi.as_deref(), Some("nơi đến"));
    }

    #[test]
    fn rejects_missing_extra_and_duplicate_ids() {
        let mut v = good();
        v["glosses"].as_array_mut().unwrap().pop();
        assert!(validate(&input(), v).unwrap_err().contains("thiếu"));
        let mut v = good();
        v["glosses"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": 99, "meaning_vi": "x", "label_vi": null}));
        assert!(validate(&input(), v).unwrap_err().contains("99"));
        let mut v = good();
        v["glosses"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": 2, "meaning_vi": "x", "label_vi": null}));
        assert!(validate(&input(), v).unwrap_err().contains("hai lần"));
    }

    #[test]
    fn rejects_empty_long_and_misplaced_text() {
        let mut v = good();
        v["glosses"][0]["meaning_vi"] = json!("  ");
        assert!(validate(&input(), v).is_err());
        let mut v = good();
        v["glosses"][1]["meaning_vi"] = json!("a".repeat(MAX_MEANING_CHARS + 1));
        assert!(validate(&input(), v).is_err());
        // Khoá có ghi chú mà thiếu label_vi.
        let mut v = good();
        v["glosses"][0]["label_vi"] = Value::Null;
        assert!(validate(&input(), v).is_err());
        // Khoá không có ghi chú mà có label_vi.
        let mut v = good();
        v["glosses"][1]["label_vi"] = json!("không có");
        assert!(validate(&input(), v).is_err());
        let mut v = good();
        v["glosses"][0]["label_vi"] = json!("a".repeat(MAX_LABEL_CHARS + 1));
        assert!(validate(&input(), v).is_err());
        // Vẫn là tiếng Anh.
        let mut v = good();
        v["glosses"][1]["meaning_vi"] = json!("Because");
        assert!(validate(&input(), v).unwrap_err().contains("tiếng Anh"));
    }

    #[test]
    fn rejects_unknown_fields_and_non_object_shape() {
        let mut v = good();
        v["glosses"][0]["extra"] = json!(1);
        assert!(validate(&input(), v).is_err());
        assert!(validate(&input(), json!({"glosses": "x"})).is_err());
        assert!(validate(&input(), json!({"glosses": [], "more": 1})).is_err());
    }

    #[test]
    fn key_is_sorted_and_parses_back() {
        assert_eq!(input_key(&[5, 2, 9]), "ids:2,5,9");
        assert_eq!(ids_of_key("ids:2,5,9"), vec![2, 5, 9]);
    }

    #[test]
    fn prompt_lists_every_id() {
        let p = prompt(&input());
        for id in ["id 1:", "id 2:", "id 3:"] {
            assert!(p.contains(id), "{p}");
        }
        assert!(p.contains("subject") && p.contains("glosses"));
    }
}
