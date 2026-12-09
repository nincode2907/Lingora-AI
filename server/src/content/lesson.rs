//! Bài học: một nhóm từ lấy từ dữ liệu JLPT (theo cấp hoặc theo chủ đề), lưu lại để xem, sửa và
//! đưa vào lịch ôn. Chọn từ nào là việc của `planner`; module này chỉ lưu và dựng nội dung bài.
//!
//! Bảng: `lesson`, `lesson_item`.

use std::collections::HashSet;

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use super::{kanji_brief, kanji_of_words, word_view, KanjiBrief, WordView, LANG_JA};
use crate::db;

pub const BASIS_LEVEL: &str = "level";
pub const BASIS_TOPIC: &str = "topic";

/// Bài mới cần lưu.
pub struct NewLesson<'a> {
    pub title: &'a str,
    pub basis: &'a str,
    pub jlpt_level: Option<i64>,
    pub topic_id: Option<i64>,
    pub items: &'a [i64],
}

pub fn insert_lesson(conn: &Connection, lesson: &NewLesson<'_>, now: &str) -> Result<i64> {
    conn.execute(
        "INSERT INTO lesson (lang, title, basis, jlpt_level, topic_id, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            LANG_JA,
            lesson.title,
            lesson.basis,
            lesson.jlpt_level,
            lesson.topic_id,
            now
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
) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM lesson WHERE basis = ?1 AND jlpt_level IS ?2 AND topic_id IS ?3",
        params![basis, level, topic_id],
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

/// Từ của các bài chưa đưa vào lịch ôn: bài cũ trước, theo thứ tự trong bài.
pub fn unscheduled_lesson_items(conn: &Connection) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare(
        "SELECT li.item_id FROM lesson_item li JOIN lesson l ON l.id = li.lesson_id
         WHERE l.scheduled_at IS NULL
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
    pub word_count: i64,
}

const LESSON_COLUMNS: &str = "l.id, l.title, l.basis, l.jlpt_level,
     (SELECT key FROM knowledge_item WHERE id = l.topic_id), l.created_at, l.scheduled_at,
     (SELECT COUNT(*) FROM lesson_item WHERE lesson_id = l.id)";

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
}

pub fn lesson_view(conn: &Connection, id: i64) -> Result<Option<LessonView>> {
    let Some(lesson) = lesson_row(conn, id)? else {
        return Ok(None);
    };
    let items = lesson_items(conn, id)?;
    let mut words = Vec::with_capacity(items.len());
    for item in &items {
        if let Some(w) = word_view(conn, *item)? {
            words.push(w);
        }
    }
    let mut kanji = Vec::new();
    for k in kanji_of_words(conn, &items)? {
        if let Some(b) = kanji_brief(conn, k)? {
            kanji.push(b);
        }
    }
    Ok(Some(LessonView {
        lesson,
        words,
        kanji,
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
