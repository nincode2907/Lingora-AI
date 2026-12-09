//! Bài học: một nhóm từ lấy từ dữ liệu JLPT (theo cấp hoặc theo chủ đề), hoặc một nhóm mẫu ngữ pháp
//! (`item_kind = 'grammar'`, theo cấp), lưu lại để xem, sửa và đưa vào lịch ôn. Chọn từ nào là việc của `planner`; module này chỉ lưu và dựng nội dung bài.
//!
//! Bảng: `lesson`, `lesson_item`.

use std::collections::HashSet;

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use super::grammar::{self, GrammarBrief};
use super::{kanji_brief, kanji_of_words, word_view, KanjiBrief, WordView, LANG_JA};
use crate::db;

pub const BASIS_LEVEL: &str = "level";
pub const BASIS_TOPIC: &str = "topic";
/// Loại mục của bài (cột `lesson.item_kind`).
pub const ITEMS_WORD: &str = "word";
pub const ITEMS_GRAMMAR: &str = "grammar";

/// Bài mới cần lưu.
pub struct NewLesson<'a> {
    pub title: &'a str,
    pub basis: &'a str,
    pub jlpt_level: Option<i64>,
    pub topic_id: Option<i64>,
    /// [`ITEMS_WORD`] hoặc [`ITEMS_GRAMMAR`].
    pub item_kind: &'a str,
    pub items: &'a [i64],
}

pub fn insert_lesson(conn: &Connection, lesson: &NewLesson<'_>, now: &str) -> Result<i64> {
    conn.execute(
        "INSERT INTO lesson (lang, title, basis, jlpt_level, topic_id, created_at, item_kind)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            LANG_JA,
            lesson.title,
            lesson.basis,
            lesson.jlpt_level,
            lesson.topic_id,
            now,
            lesson.item_kind
        ],
    )?;
    let id = conn.last_insert_rowid();
    for (i, item) in lesson.items.iter().enumerate() {
        conn.execute(
            "INSERT INTO lesson_item (lesson_id, item_id, position) VALUES (?1, ?2, ?3)",
            params![id, item, i as i64],
        )?;
    }
    Ok(id)
}

/// Số bài đã tạo theo cùng cách chọn (để đánh số tên bài).
pub fn count_like(
    conn: &Connection,
    basis: &str,
    level: Option<i64>,
    topic_id: Option<i64>,
    item_kind: &str,
) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM lesson
         WHERE basis = ?1 AND jlpt_level IS ?2 AND topic_id IS ?3 AND item_kind = ?4",
        params![basis, level, topic_id, item_kind],
        |r| r.get(0),
    )?)
}

/// Mục của một bài, theo thứ tự.
pub fn lesson_items(conn: &Connection, lesson_id: i64) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare(
        "SELECT item_id FROM lesson_item WHERE lesson_id = ?1 ORDER BY position, item_id",
    )?;
    let rows = stmt.query_map([lesson_id], |r| r.get::<_, i64>(0))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Mục đã nằm trong một bài nào đó (để bài mới không lấy trùng).
pub fn items_in_lessons(conn: &Connection) -> Result<HashSet<i64>> {
    let mut stmt = conn.prepare("SELECT DISTINCT item_id FROM lesson_item")?;
    let rows = stmt.query_map([], |r| r.get::<_, i64>(0))?;
    let mut out = HashSet::new();
    for row in rows {
        out.insert(row?);
    }
    Ok(out)
}

/// Từ của các bài từ vựng chưa đưa vào lịch ôn: bài cũ trước, theo thứ tự trong bài.
pub fn unscheduled_lesson_items(conn: &Connection) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare(
        "SELECT li.item_id FROM lesson_item li JOIN lesson l ON l.id = li.lesson_id
         WHERE l.scheduled_at IS NULL AND l.item_kind = 'word'
         ORDER BY l.id, li.position",
    )?;
    let rows = stmt.query_map([], |r| r.get::<_, i64>(0))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn mark_scheduled(conn: &Connection, lesson_id: i64, now: &str) -> Result<()> {
    conn.execute(
        "UPDATE lesson SET scheduled_at = COALESCE(scheduled_at, ?2) WHERE id = ?1",
        params![lesson_id, now],
    )?;
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
pub struct LessonRow {
    pub id: i64,
    pub title: String,
    pub basis: String,
    pub jlpt_level: Option<i64>,
    /// Mã chủ đề (bài theo chủ đề).
    pub topic: Option<String>,
    pub created_at: String,
    pub scheduled_at: Option<String>,
    /// Số mục của bài (từ hoặc mẫu ngữ pháp, theo `item_kind`).
    pub word_count: i64,
    /// `word` hoặc `grammar`.
    pub item_kind: String,
}

const LESSON_COLUMNS: &str = "l.id, l.title, l.basis, l.jlpt_level,
     (SELECT key FROM knowledge_item WHERE id = l.topic_id), l.created_at, l.scheduled_at,
     (SELECT COUNT(*) FROM lesson_item WHERE lesson_id = l.id), l.item_kind";

fn read_lesson(r: &rusqlite::Row<'_>) -> rusqlite::Result<LessonRow> {
    Ok(LessonRow {
        id: r.get(0)?,
        title: r.get(1)?,
        basis: r.get(2)?,
        jlpt_level: r.get(3)?,
        topic: r.get(4)?,
        created_at: r.get(5)?,
        scheduled_at: r.get(6)?,
        word_count: r.get(7)?,
        item_kind: r.get(8)?,
    })
}

pub fn lesson_row(conn: &Connection, id: i64) -> Result<Option<LessonRow>> {
    Ok(conn
        .query_row(
            &format!("SELECT {LESSON_COLUMNS} FROM lesson l WHERE l.id = ?1"),
            [id],
            read_lesson,
        )
        .optional()?)
}

/// Mọi bài, mới trước.
pub fn list_lessons(conn: &Connection) -> Result<Vec<LessonRow>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {LESSON_COLUMNS} FROM lesson l ORDER BY l.id DESC"
    ))?;
    let rows = stmt.query_map([], read_lesson)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Nội dung một bài: từ (kèm nghĩa tiếng Việt, ví dụ) và kanji của các từ.
#[derive(Debug, Clone, Serialize)]
pub struct LessonView {
    #[serde(flatten)]
    pub lesson: LessonRow,
    pub words: Vec<WordView>,
    pub kanji: Vec<KanjiBrief>,
    /// Bài ngữ pháp: các mẫu của bài.
    pub grammar: Vec<GrammarBrief>,
}

pub fn lesson_view(conn: &Connection, id: i64) -> Result<Option<LessonView>> {
    let Some(lesson) = lesson_row(conn, id)? else {
        return Ok(None);
    };
    let items = lesson_items(conn, id)?;
    let mut words = Vec::new();
    let mut kanji = Vec::new();
    let mut patterns = Vec::new();
    if lesson.item_kind == ITEMS_GRAMMAR {
        for item in &items {
            if let Some(g) = grammar::brief(conn, *item)? {
                patterns.push(g);
            }
        }
    } else {
        for item in &items {
            if let Some(w) = word_view(conn, *item)? {
                words.push(w);
            }
        }
        for k in kanji_of_words(conn, &items)? {
            if let Some(b) = kanji_brief(conn, k)? {
                kanji.push(b);
            }
        }
    }
    Ok(Some(LessonView {
        lesson,
        words,
        kanji,
        grammar: patterns,
    }))
}

/// Thời điểm bài được thêm vào lịch (đọc lại cho test).
pub fn scheduled_at(conn: &Connection, id: i64) -> Result<Option<chrono::DateTime<chrono::Utc>>> {
    let s: Option<String> = conn
        .query_row("SELECT scheduled_at FROM lesson WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .optional()?
        .flatten();
    s.map(|v| db::parse_ts(&v)).transpose()
}
