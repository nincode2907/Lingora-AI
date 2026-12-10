//! Bài đọc hiểu: một đoạn văn ngắn kèm 2–3 câu chọn đáp án, soạn sẵn ở nền rồi lưu để dùng lại.
//!
//! Hai nguồn: `learned` (AI viết đoạn từ mục đã học) và `document` (app trích nguyên văn một đoạn
//! của tài liệu, AI chỉ soạn câu hỏi). Đoạn văn không phải đơn vị kiến thức và không bao giờ thành
//! thẻ ôn; lượt làm bài ghi ở `assessment::reading`.
//!
//! Bảng: `reading_passage`, `reading_question`.

use std::collections::HashSet;

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use super::document::sentence_spans;
use super::exercise::{shuffled, ChoicePayload, Payload};
use super::LANG_JA;

pub const SOURCE_LEARNED: &str = "learned";
pub const SOURCE_DOCUMENT: &str = "document";
/// Phiên bản khuôn bài đọc lưu kèm từng bài.
pub const SCHEMA_VERSION: i64 = 1;
/// Độ dài đoạn văn (ký tự).
pub const MIN_PASSAGE_CHARS: usize = 150;
pub const MAX_PASSAGE_CHARS: usize = 400;
/// Đoạn trích từ tài liệu ngắn quá mức này thì không dùng (tài liệu quá ngắn).
pub const MIN_EXCERPT_CHARS: usize = 40;
pub const MIN_QUESTIONS: usize = 2;
pub const MAX_QUESTIONS: usize = 3;

pub struct NewPassage<'a> {
    pub source: &'a str,
    pub document_id: Option<i64>,
    pub title: &'a str,
    pub body: &'a str,
    pub translation_vi: Option<&'a str>,
    pub item_ids: &'a [i64],
    /// Khoá của việc AI đã soạn bài (mỗi khoá một bài).
    pub input_key: &'a str,
    pub questions: &'a [ChoicePayload],
}

/// Lưu một bài và các câu hỏi. Đã có bài cùng khoá thì trả id bài cũ, không ghi thêm.
pub fn insert_passage(conn: &Connection, p: &NewPassage<'_>, now: &str) -> Result<i64> {
    if let Some(id) = conn
        .query_row(
            "SELECT id FROM reading_passage WHERE input_key = ?1",
            [p.input_key],
            |r| r.get::<_, i64>(0),
        )
        .optional()?
    {
        return Ok(id);
    }
    conn.execute(
        "INSERT INTO reading_passage
             (lang, source, document_id, title, body, translation_vi, item_ids, input_key,
              schema_version, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            LANG_JA,
            p.source,
            p.document_id,
            p.title,
            p.body,
            p.translation_vi,
            serde_json::to_string(p.item_ids)?,
            p.input_key,
            SCHEMA_VERSION,
            now
        ],
    )?;
    let id = conn.last_insert_rowid();
    for (i, q) in p.questions.iter().enumerate() {
        conn.execute(
            "INSERT INTO reading_question (passage_id, position, payload) VALUES (?1, ?2, ?3)",
            params![
                id,
                i as i64,
                serde_json::to_string(&Payload::Choice(q.clone()))?
            ],
        )?;
    }
    Ok(id)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PassageRow {
    pub id: i64,
    pub source: String,
    pub document_id: Option<i64>,
    pub title: String,
    pub body: String,
    pub translation_vi: Option<String>,
    pub item_ids: Vec<i64>,
    pub created_at: String,
}

const PASSAGE_COLUMNS: &str =
    "id, source, document_id, title, body, translation_vi, item_ids, created_at";

fn read_passage(r: &rusqlite::Row<'_>) -> rusqlite::Result<PassageRow> {
    let ids: String = r.get(6)?;
    Ok(PassageRow {
        id: r.get(0)?,
        source: r.get(1)?,
        document_id: r.get(2)?,
        title: r.get(3)?,
        body: r.get(4)?,
        translation_vi: r.get(5)?,
        item_ids: serde_json::from_str(&ids).unwrap_or_default(),
        created_at: r.get(7)?,
    })
}

pub fn passage(conn: &Connection, id: i64) -> Result<Option<PassageRow>> {
    Ok(conn
        .query_row(
            &format!("SELECT {PASSAGE_COLUMNS} FROM reading_passage WHERE id = ?1"),
            [id],
            read_passage,
        )
        .optional()?)
}

/// Bài soạn từ việc AI có khoá `input_key`.
pub fn passage_by_key(conn: &Connection, input_key: &str) -> Result<Option<PassageRow>> {
    Ok(conn
        .query_row(
            &format!("SELECT {PASSAGE_COLUMNS} FROM reading_passage WHERE input_key = ?1"),
            [input_key],
            read_passage,
        )
        .optional()?)
}

/// Id mọi bài, cũ trước.
pub fn passage_ids(conn: &Connection) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare("SELECT id FROM reading_passage ORDER BY id")?;
    let rows = stmt.query_map([], |r| r.get::<_, i64>(0))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Nguồn của bài mới nhất.
pub fn last_source(conn: &Connection) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT source FROM reading_passage ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()?)
}

/// Một câu hỏi đã lưu (có đáp án; chỉ dùng ở máy chủ).
#[derive(Debug, Clone, PartialEq)]
pub struct QuestionRow {
    pub id: i64,
    pub passage_id: i64,
    pub position: i64,
    pub choice: ChoicePayload,
}

pub fn questions(conn: &Connection, passage_id: i64) -> Result<Vec<QuestionRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, passage_id, position, payload FROM reading_question
         WHERE passage_id = ?1 ORDER BY position",
    )?;
    let rows = stmt.query_map([passage_id], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, String>(3)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, passage_id, position, payload) = row?;
        let Ok(Payload::Choice(choice)) = serde_json::from_str::<Payload>(&payload) else {
            anyhow::bail!("câu hỏi {id} của bài đọc {passage_id} hỏng khuôn");
        };
        out.push(QuestionRow {
            id,
            passage_id,
            position,
            choice,
        });
    }
    Ok(out)
}

/// Câu hỏi như giao diện cần: không có đáp án, phương án đã xáo theo hạt giống cố định.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PublicQuestion {
    pub id: i64,
    pub position: i64,
    pub stem: String,
    pub hint_vi: String,
    pub options: Vec<String>,
}

pub fn public_questions(rows: &[QuestionRow]) -> Vec<PublicQuestion> {
    rows.iter()
        .map(|q| {
            let mut all = vec![q.choice.correct.clone()];
            all.extend(q.choice.distractors.iter().cloned());
            PublicQuestion {
                id: q.id,
                position: q.position,
                stem: q.choice.stem.clone(),
                hint_vi: q.choice.hint_vi.clone(),
                options: shuffled(&all, (q.id as u64).wrapping_mul(2_654_435_761)),
            }
        })
        .collect()
}

/// Chia một đoạn tài liệu thành các đoạn trích nguyên văn, mỗi đoạn gồm các câu liền nhau, dài từ
/// [`MIN_PASSAGE_CHARS`] tới [`MAX_PASSAGE_CHARS`] ký tự (đoạn cuối ngắn hơn được giữ nếu từ
/// [`MIN_EXCERPT_CHARS`] ký tự; câu dài quá giới hạn bị bỏ qua). Thứ tự giữ như trong tài liệu.
pub fn document_excerpts(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur: Option<(usize, usize)> = None;
    let len = |a: usize, b: usize| text[a..b].chars().count();
    for (a, b) in sentence_spans(text) {
        if len(a, b) > MAX_PASSAGE_CHARS {
            if let Some((s, e)) = cur.take() {
                if len(s, e) >= MIN_EXCERPT_CHARS {
                    out.push(text[s..e].to_string());
                }
            }
            continue;
        }
        cur = match cur {
            None => Some((a, b)),
            Some((s, _)) if len(s, b) <= MAX_PASSAGE_CHARS => Some((s, b)),
            Some((s, e)) => {
                out.push(text[s..e].to_string());
                Some((a, b))
            }
        };
        if let Some((s, e)) = cur {
            if len(s, e) >= MIN_PASSAGE_CHARS {
                out.push(text[s..e].to_string());
                cur = None;
            }
        }
    }
    if let Some((s, e)) = cur {
        if len(s, e) >= MIN_EXCERPT_CHARS {
            out.push(text[s..e].to_string());
        }
    }
    out
}

/// Id mục đã dùng trong các bài «từ mục đã học».
pub fn items_used(conn: &Connection) -> Result<HashSet<i64>> {
    let mut stmt = conn.prepare("SELECT item_ids FROM reading_passage WHERE source = 'learned'")?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    let mut out = HashSet::new();
    for row in rows {
        let ids: Vec<i64> = serde_json::from_str(&row?).unwrap_or_default();
        out.extend(ids);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excerpts_are_verbatim_runs_of_whole_sentences_within_limits() {
        let s = "今日は天気がいいです。".repeat(30); // 11 ký tự mỗi câu
        let out = document_excerpts(&s);
        assert!(!out.is_empty());
        for e in &out {
            let n = e.chars().count();
            assert!((MIN_EXCERPT_CHARS..=MAX_PASSAGE_CHARS).contains(&n), "{n}");
            assert!(e.ends_with('。'));
            assert!(s.contains(e.as_str()));
        }
        // Tài liệu ngắn: một đoạn trích ngắn vẫn dùng được nếu đủ MIN_EXCERPT_CHARS.
        assert!(document_excerpts("短い。").is_empty());
        let short = "これはテストの文章です。".repeat(4);
        assert_eq!(document_excerpts(&short), std::slice::from_ref(&short));
    }
}
