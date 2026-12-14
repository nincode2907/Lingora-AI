//! Bảng tra JMdict (`dict_form`): mọi cặp chữ viết – cách đọc của JMdict, không chỉ từ có trong danh
//! sách JLPT. Ghi lại mỗi lần nạp (trong cùng vòng đọc JMdict của bộ nạp); dùng để đối chiếu từ AI
//! rút từ tài liệu và để tạo mục cho từ ngoài JLPT mà sếp chọn.
//!
//! AI không bao giờ ghi vào bảng này.

use anyhow::Result;
use rusqlite::{params, Connection};
use serde::Serialize;

use super::import_jmdict::{JmWord, MAX_SENSES};
use super::sentence::to_hiragana;

/// Một dạng (chữ viết, cách đọc) của một mục JMdict.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DictForm {
    pub written: String,
    pub reading: String,
    /// Số mục JMdict.
    pub seq: String,
    pub common: bool,
    pub meanings_en: Vec<String>,
}

/// Xoá bảng tra (trước khi nạp lại trong cùng giao dịch nạp).
pub(crate) fn clear(conn: &Connection) -> Result<()> {
    conn.execute("DELETE FROM dict_form", [])?;
    Ok(())
}

/// Ghi mọi dạng của một mục JMdict: mỗi cặp (chữ Hán, kana) hợp lệ, và mỗi kana như một dạng viết
/// bằng kana (nhiều từ thường viết bằng kana: ある, する...). Trả số dòng đã ghi.
pub(crate) fn store_entry(conn: &Connection, w: &JmWord) -> Result<usize> {
    let mut stmt = conn.prepare_cached(
        "INSERT OR IGNORE INTO dict_form (written, reading, seq, common, meanings_en)
         VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    let mut n = 0;
    for k in &w.kanji {
        for r in w.kana.iter().filter(|r| r.applies_to(&k.text)) {
            let meanings = w.meanings_for(Some(&k.text), &r.text, MAX_SENSES);
            n += stmt.execute(params![
                k.text,
                r.text,
                w.id,
                k.common,
                serde_json::to_string(&meanings)?
            ])?;
        }
    }
    for r in &w.kana {
        let meanings = w.meanings_for(None, &r.text, MAX_SENSES);
        n += stmt.execute(params![
            r.text,
            r.text,
            w.id,
            r.common,
            serde_json::to_string(&meanings)?
        ])?;
    }
    Ok(n)
}

pub fn count(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row("SELECT COUNT(*) FROM dict_form", [], |r| r.get(0))?)
}

fn read(r: &rusqlite::Row<'_>) -> rusqlite::Result<DictForm> {
    let meanings: String = r.get(4)?;
    Ok(DictForm {
        written: r.get(0)?,
        reading: r.get(1)?,
        seq: r.get(2)?,
        common: r.get(3)?,
        meanings_en: serde_json::from_str(&meanings).unwrap_or_default(),
    })
}

/// Mọi dạng có chữ viết `written`, dạng thông dụng trước.
pub fn forms_by_written(conn: &Connection, written: &str) -> Result<Vec<DictForm>> {
    let mut stmt = conn.prepare_cached(
        "SELECT written, reading, seq, common, meanings_en FROM dict_form
         WHERE written = ?1 ORDER BY common DESC, CAST(seq AS INTEGER), reading",
    )?;
    let rows = stmt.query_map([written], read)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Dạng thông dụng nhất của `written` trong JMdict kèm đoạn nghĩa tiếng Anh đầu ("mother"), để chú
/// thích từ ngoài danh sách học (母, スーパー). `None` khi JMdict không có.
pub fn gloss_by_written(conn: &Connection, written: &str) -> Result<Option<(DictForm, String)>> {
    let Some(form) = forms_by_written(conn, written)?.into_iter().next() else {
        return Ok(None);
    };
    let gloss = form
        .meanings_en
        .iter()
        .map(|m| m.split([';', '；']).next().unwrap_or("").trim().to_string())
        .find(|m| !m.is_empty())
        .unwrap_or_default();
    Ok(Some((form, gloss)))
}

/// Kết quả đối chiếu một cặp chữ viết – cách đọc với từ điển.
#[derive(Debug, Clone, PartialEq)]
pub enum Lookup {
    /// Cặp có trong JMdict (cách đọc so sau khi đổi katakana sang hiragana).
    Match(DictForm),
    /// Chữ viết có trong JMdict nhưng cách đọc lệch; kèm dạng đúng (thông dụng trước).
    ReadingMismatch(DictForm),
    NotFound,
}

/// Đối chiếu một cặp với từ điển. Không đoán dạng thay thế ngoài việc coi katakana như hiragana.
pub fn lookup(conn: &Connection, written: &str, reading: &str) -> Result<Lookup> {
    let written = written.trim();
    let reading = to_hiragana(reading.trim());
    if written.is_empty() {
        return Ok(Lookup::NotFound);
    }
    let forms = forms_by_written(conn, written)?;
    if let Some(f) = forms
        .iter()
        .find(|f| !reading.is_empty() && to_hiragana(&f.reading) == reading)
    {
        return Ok(Lookup::Match(f.clone()));
    }
    match forms.into_iter().next() {
        Some(f) => Ok(Lookup::ReadingMismatch(f)),
        None => Ok(Lookup::NotFound),
    }
}

/// Đúng một dạng (chữ viết, cách đọc, số mục) nếu có.
pub fn form(
    conn: &Connection,
    written: &str,
    reading: &str,
    seq: &str,
) -> Result<Option<DictForm>> {
    Ok(forms_by_written(conn, written)?
        .into_iter()
        .find(|f| f.reading == reading && f.seq == seq))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn entry(json: &str) -> JmWord {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn stores_kanji_pairs_and_kana_forms_and_looks_them_up() {
        let conn = db::open_in_memory().unwrap();
        let w = entry(
            r#"{"id":"1","kanji":[{"common":true,"text":"今日"}],
                "kana":[{"common":true,"text":"きょう","appliesToKanji":["*"]},
                        {"common":false,"text":"こんにち","appliesToKanji":["*"]}],
                "sense":[{"appliesToKanji":["*"],"appliesToKana":["きょう"],"gloss":[{"lang":"eng","text":"today"}]},
                         {"appliesToKanji":["*"],"appliesToKana":["こんにち"],"gloss":[{"lang":"eng","text":"these days"}]}]}"#,
        );
        assert_eq!(store_entry(&conn, &w).unwrap(), 4);
        // Ghi lại lần nữa không thêm dòng.
        assert_eq!(store_entry(&conn, &w).unwrap(), 0);

        match lookup(&conn, "今日", "きょう").unwrap() {
            Lookup::Match(f) => {
                assert_eq!(f.meanings_en, ["today"]);
                assert!(f.common);
            }
            other => panic!("{other:?}"),
        }
        match lookup(&conn, "今日", "きのう").unwrap() {
            Lookup::ReadingMismatch(f) => assert_eq!(f.reading, "きょう"),
            other => panic!("{other:?}"),
        }
        assert_eq!(
            lookup(&conn, "明後日", "あさって").unwrap(),
            Lookup::NotFound
        );
        // Dạng kana của mục có chữ Hán; katakana tính như hiragana.
        assert!(matches!(
            lookup(&conn, "きょう", "キョウ").unwrap(),
            Lookup::Match(_)
        ));
    }
}
