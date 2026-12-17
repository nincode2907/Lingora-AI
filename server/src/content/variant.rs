//! Cách đọc khác của cùng một từ: 行く đọc là いく, cũng đọc là ゆく. Dữ liệu gốc (JMdict) ghi chung một mục
//! từ, cùng nghĩa, nhưng danh sách JLPT tách thành hai dòng nên kho có hai mục. Dạy cả hai như hai từ mới
//! là dạy một từ hai lần, và câu hỏi cách đọc không biết đang hỏi từ nào.
//!
//! App chỉ dạy cách đọc chính; cách kia hiện kèm («cũng đọc là …») và gõ vào vẫn được tính đúng. Từ cùng
//! chữ viết mà khác mục từ hoặc khác nghĩa (方: かた «vị, cách», ほう «phía») vẫn là hai từ.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};

use super::split_word_key;

/// Số đếm: cả hai cách đọc đều phải thuộc (四 し, よん), không gộp.
const BOTH_NEEDED: [&str; 3] = ["四", "七", "九"];

/// Cách đọc chính soát tay, khi thứ tự của danh sách JLPT đặt cách đọc ít dùng lên trước.
const MAIN: [(&str, &str); 4] = [
    ("毎月", "まいつき"),
    ("毎年", "まいとし"),
    ("側", "がわ"),
    ("頬", "ほお"),
];

struct Row {
    id: i64,
    written: String,
    reading: String,
    source: String,
    level: i64,
    common: bool,
    rank: i64,
}

impl Row {
    /// Nhỏ hơn là chính hơn: cấp dễ trước, rồi bảng soát tay, từ thông dụng, thứ tự học.
    fn order(&self) -> (i64, bool, bool, i64, i64) {
        let named = MAIN.contains(&(self.written.as_str(), self.reading.as_str()));
        (-self.level, !named, !self.common, self.rank, self.id)
    }
}

fn meanings(conn: &Connection, id: i64) -> Result<Option<String>> {
    Ok(conn
        .prepare_cached(
            "SELECT value FROM item_field WHERE item_id = ?1 AND field = 'meanings_en'",
        )?
        .query_row([id], |r| r.get(0))
        .optional()?)
}

/// Các cách đọc phụ: id mục phụ → id mục chính. Chỉ gộp khi cùng chữ viết, cùng mục từ của JMdict và
/// cùng nghĩa gốc.
pub fn secondary_readings(conn: &Connection, lang: &str) -> Result<HashMap<i64, i64>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, key, source_ref, jlpt_level, is_common, sort_rank FROM knowledge_item
         WHERE lang = ?1 AND kind = 'word' AND source_ref IS NOT NULL AND retired_at IS NULL",
    )?;
    let rows = stmt.query_map(params![lang], |r| {
        let (written, reading) = split_word_key(&r.get::<_, String>(1)?);
        Ok(Row {
            id: r.get(0)?,
            written,
            reading,
            source: r.get(2)?,
            level: r.get::<_, Option<i64>>(3)?.unwrap_or(0),
            common: r.get(4)?,
            rank: r.get::<_, Option<i64>>(5)?.unwrap_or(i64::MAX),
        })
    })?;
    let mut groups: HashMap<(String, String), Vec<Row>> = HashMap::new();
    for row in rows {
        let row = row?;
        if !BOTH_NEEDED.contains(&row.written.as_str()) {
            groups
                .entry((row.written.clone(), row.source.clone()))
                .or_default()
                .push(row);
        }
    }
    let mut out = HashMap::new();
    for mut g in groups.into_values().filter(|g| g.len() > 1) {
        g.sort_by_key(Row::order);
        let Some(main) = meanings(conn, g[0].id)? else {
            continue;
        };
        for other in &g[1..] {
            if meanings(conn, other.id)?.as_ref() == Some(&main) {
                out.insert(other.id, g[0].id);
            }
        }
    }
    Ok(out)
}

/// Cách đọc khác của đúng một từ (cùng luật với [`secondary_readings`], cả hai chiều).
pub fn also_read(conn: &Connection, lang: &str, id: i64, written: &str) -> Result<Vec<String>> {
    if BOTH_NEEDED.contains(&written) {
        return Ok(Vec::new());
    }
    let others = super::words_by_written(conn, lang, written)?;
    if others.len() < 2 {
        return Ok(Vec::new());
    }
    let source = |id: i64| -> Result<Option<String>> {
        Ok(conn
            .prepare_cached("SELECT source_ref FROM knowledge_item WHERE id = ?1")?
            .query_row([id], |r| r.get::<_, Option<String>>(0))
            .optional()?
            .flatten())
    };
    let (Some(src), Some(mine)) = (source(id)?, meanings(conn, id)?) else {
        return Ok(Vec::new());
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (other, reading) in others {
        if other != id
            && source(other)?.as_ref() == Some(&src)
            && meanings(conn, other)?.as_ref() == Some(&mine)
            && seen.insert(reading.clone())
        {
            out.push(reading);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{self, ItemSpec, KIND_WORD, LANG_JA};
    use crate::db;

    const NOW: &str = "2026-12-17T00:00:00Z";

    fn word(conn: &Connection, key: &str, level: i64, rank: i64, src: &str, en: &str) -> i64 {
        let spec = ItemSpec {
            lang: LANG_JA,
            kind: KIND_WORD,
            key,
            jlpt_level: Some(level),
            is_common: true,
            sort_rank: Some(rank),
            source_ref: Some(src),
        };
        let id = content::upsert_item(conn, &spec, NOW).unwrap();
        let (w, r) = split_word_key(key);
        content::set_source_field(conn, id, "written", &w, "test", NOW).unwrap();
        content::set_source_field(conn, id, "reading", &r, "test", NOW).unwrap();
        let en = serde_json::to_string(&[en]).unwrap();
        content::set_source_field(conn, id, "meanings_en", &en, "test", NOW).unwrap();
        id
    }

    #[test]
    fn same_entry_and_meaning_is_one_word_taught_once() {
        let conn = db::open_in_memory().unwrap();
        let iku = word(&conn, "行く|いく", 5, 40, "jmdict:1", "to go");
        let yuku = word(&conn, "行く|ゆく", 5, 41, "jmdict:1", "to go");
        // Thứ tự danh sách đặt まいげつ trước; cách đọc chính là まいつき.
        let getsu = word(&conn, "毎月|まいげつ", 5, 1, "jmdict:2", "every month");
        let tsuki = word(&conn, "毎月|まいつき", 5, 2, "jmdict:2", "every month");
        // Khác mục từ, khác nghĩa, và số đếm: vẫn là hai từ.
        word(&conn, "方|かた", 5, 3, "jmdict:3", "person");
        word(&conn, "方|ほう", 5, 4, "jmdict:4", "direction");
        word(&conn, "今日|きょう", 5, 5, "jmdict:5", "today");
        word(&conn, "今日|こんにち", 3, 6, "jmdict:5", "these days");
        word(&conn, "四|し", 5, 7, "jmdict:6", "four");
        word(&conn, "四|よん", 5, 8, "jmdict:6", "four");

        let got = secondary_readings(&conn, LANG_JA).unwrap();
        assert_eq!(got, HashMap::from([(yuku, iku), (getsu, tsuki)]));
        assert_eq!(also_read(&conn, LANG_JA, iku, "行く").unwrap(), ["ゆく"]);
        assert_eq!(also_read(&conn, LANG_JA, yuku, "行く").unwrap(), ["いく"]);

        // Kho từ mới và phạm vi mục tiêu chỉ còn cách đọc chính.
        let ids: Vec<i64> = content::word_candidates(&conn, LANG_JA, 5, true)
            .unwrap()
            .iter()
            .map(|w| w.item_id)
            .collect();
        assert!(ids.contains(&iku) && ids.contains(&tsuki));
        assert!(!ids.contains(&yuku) && !ids.contains(&getsu));
        let leveled = content::leveled_items(&conn, LANG_JA).unwrap();
        assert!(leveled.iter().all(|i| i.id != yuku && i.id != getsu));
        assert_eq!(leveled.len(), 8);
    }
}
