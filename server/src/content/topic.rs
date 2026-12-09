//! Chủ đề: danh sách cố định (sếp duyệt), mỗi chủ đề là một mục `kind = 'topic'` (khoá là mã chủ
//! đề). Từ nối với chủ đề bằng liên kết `topic` (từ → chủ đề). JLPT và JMdict không có nhãn chủ đề
//! đời thường, nên Lingora Coach gắn mỗi từ vào đúng một chủ đề trong danh sách (liên kết
//! `origin = 'ai'`); chưa nối codex-server thì chỉ chọn bài theo cấp.

use anyhow::Result;
use rusqlite::{params, Connection};
use serde::Serialize;

use super::{
    add_link_with_origin, item_id, set_source_field, upsert_item, ItemSpec, KIND_TOPIC, LANG_JA,
    LINK_TOPIC, ORIGIN_AI,
};

/// Mã chủ đề cho từ không hợp chủ đề nào (từ chức năng, từ trừu tượng...).
pub const TOPIC_OTHER: &str = "other";

/// Danh sách chủ đề cố định: (mã, tên hiển thị). Đổi danh sách thì tăng phiên bản khuôn
/// `topic_tag` trong module `ai`.
pub const TOPICS: &[(&str, &str)] = &[
    ("people", "Con người và gia đình"),
    ("food", "Ăn uống"),
    ("home", "Nhà cửa và đồ dùng"),
    ("school_work", "Trường lớp và công việc"),
    ("time_numbers", "Thời gian và số đếm"),
    ("travel_places", "Đi lại và địa điểm"),
    ("shopping", "Mua sắm và tiền bạc"),
    ("nature_weather", "Thiên nhiên và thời tiết"),
    ("body_health", "Cơ thể và sức khoẻ"),
    ("hobbies", "Sở thích và giải trí"),
    ("daily_actions", "Hoạt động hằng ngày"),
    ("qualities_feelings", "Tính chất và cảm xúc"),
    (TOPIC_OTHER, "Khác"),
];

pub fn topic_name(slug: &str) -> Option<&'static str> {
    TOPICS.iter().find(|(s, _)| *s == slug).map(|(_, n)| *n)
}

pub fn is_topic(slug: &str) -> bool {
    topic_name(slug).is_some()
}

/// Tạo mục chủ đề nếu chưa có; trả về id.
pub fn ensure_topic(conn: &Connection, slug: &str, now: &str) -> Result<i64> {
    if let Some(id) = item_id(conn, LANG_JA, KIND_TOPIC, slug)? {
        return Ok(id);
    }
    let id = upsert_item(
        conn,
        &ItemSpec {
            lang: LANG_JA,
            kind: KIND_TOPIC,
            key: slug,
            jlpt_level: None,
            is_common: false,
            sort_rank: None,
            source_ref: None,
        },
        now,
    )?;
    if let Some(name) = topic_name(slug) {
        set_source_field(conn, id, "name_vi", name, "lingora", now)?;
    }
    Ok(id)
}

/// Gắn từ vào một chủ đề (bỏ chủ đề cũ do AI gắn).
pub fn tag_word(conn: &Connection, word_id: i64, slug: &str, now: &str) -> Result<()> {
    let topic_id = ensure_topic(conn, slug, now)?;
    conn.execute(
        "DELETE FROM link WHERE from_id = ?1 AND kind = ?2 AND origin = 'ai' AND to_id != ?3",
        params![word_id, LINK_TOPIC, topic_id],
    )?;
    add_link_with_origin(conn, word_id, topic_id, LINK_TOPIC, None, ORIGIN_AI, now)
}

/// Từ đã được gắn chủ đề.
pub fn has_topic(conn: &Connection, word_id: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM link WHERE from_id = ?1 AND kind = ?2)",
        params![word_id, LINK_TOPIC],
        |r| r.get(0),
    )?)
}

#[derive(Debug, Clone, Serialize)]
pub struct TopicView {
    pub slug: String,
    pub name: String,
    /// Số từ (còn trong dữ liệu gốc) đã gắn chủ đề này.
    pub words: i64,
}

/// Mọi chủ đề trong danh sách kèm số từ đã gắn.
pub fn topics(conn: &Connection) -> Result<Vec<TopicView>> {
    let mut out = Vec::new();
    for (slug, name) in TOPICS {
        let words: i64 = conn.query_row(
            "SELECT COUNT(*) FROM link l
             JOIN knowledge_item t ON t.id = l.to_id
             JOIN knowledge_item w ON w.id = l.from_id
             WHERE l.kind = 'topic' AND t.kind = 'topic' AND t.key = ?1 AND w.retired_at IS NULL",
            [slug],
            |r| r.get(0),
        )?;
        out.push(TopicView {
            slug: slug.to_string(),
            name: name.to_string(),
            words,
        });
    }
    Ok(out)
}

/// Từ của một chủ đề (còn trong dữ liệu gốc), cấp dễ trước rồi theo thứ tự học.
pub fn words_in_topic(conn: &Connection, slug: &str) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare(
        "SELECT w.id FROM link l
         JOIN knowledge_item t ON t.id = l.to_id
         JOIN knowledge_item w ON w.id = l.from_id
         WHERE l.kind = 'topic' AND t.kind = 'topic' AND t.key = ?1
           AND w.kind = 'word' AND w.retired_at IS NULL
         ORDER BY w.jlpt_level IS NULL, w.jlpt_level DESC, w.is_common DESC,
                  w.sort_rank IS NULL, w.sort_rank, w.id",
    )?;
    let rows = stmt.query_map([slug], |r| r.get::<_, i64>(0))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Từ ở một cấp JLPT chưa được gắn chủ đề, theo thứ tự học.
pub fn untagged_words(conn: &Connection, level: i64) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare(
        "SELECT w.id FROM knowledge_item w
         WHERE w.kind = 'word' AND w.lang = ?1 AND w.jlpt_level = ?2 AND w.retired_at IS NULL
           AND NOT EXISTS (SELECT 1 FROM link l WHERE l.from_id = w.id AND l.kind = 'topic')
         ORDER BY w.is_common DESC, w.sort_rank IS NULL, w.sort_rank, w.id",
    )?;
    let rows = stmt.query_map(params![LANG_JA, level], |r| r.get::<_, i64>(0))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}
