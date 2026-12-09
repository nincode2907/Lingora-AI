//! Khuôn KANJIDIC2 của jmdict-simplified (bản JSON) và cách lưu một chữ thành đơn vị kiến thức.

use anyhow::Result;
use rusqlite::Connection;
use serde::Deserialize;

use super::{is_joyo_grade, set_source_field, upsert_item, ItemSpec, KIND_KANJI, LANG_JA};

pub const SOURCE: &str = "kanjidic2";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KdChar {
    pub literal: String,
    #[serde(default)]
    pub misc: KdMisc,
    #[serde(default)]
    pub reading_meaning: Option<KdReadingMeaning>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KdMisc {
    #[serde(default)]
    pub grade: Option<i64>,
    #[serde(default)]
    pub stroke_counts: Vec<i64>,
    #[serde(default)]
    pub frequency: Option<i64>,
    /// Cấp JLPT cũ (4 cấp) của KANJIDIC2, không phải N5–N1.
    #[serde(default)]
    pub jlpt_level: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct KdReadingMeaning {
    #[serde(default)]
    pub groups: Vec<KdGroup>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct KdGroup {
    #[serde(default)]
    pub readings: Vec<KdReading>,
    #[serde(default)]
    pub meanings: Vec<KdMeaning>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct KdReading {
    #[serde(rename = "type")]
    pub kind: String,
    pub value: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct KdMeaning {
    #[serde(default)]
    pub lang: Option<String>,
    pub value: String,
}

/// Các âm và nghĩa đã gom từ mọi nhóm.
#[derive(Debug, Default, PartialEq)]
pub struct Readings {
    pub on: Vec<String>,
    pub kun: Vec<String>,
    /// Âm Hán Việt ghi trong KANJIDIC2 (loại `vietnam`). Chỉ để đo tham khảo, chưa hiển thị.
    pub vietnam: Vec<String>,
    pub meanings_en: Vec<String>,
}

impl KdChar {
    pub fn readings(&self) -> Readings {
        let mut out = Readings::default();
        let Some(rm) = &self.reading_meaning else {
            return out;
        };
        for g in &rm.groups {
            for r in &g.readings {
                let list = match r.kind.as_str() {
                    "ja_on" => &mut out.on,
                    "ja_kun" => &mut out.kun,
                    "vietnam" => &mut out.vietnam,
                    _ => continue,
                };
                if !list.contains(&r.value) {
                    list.push(r.value.clone());
                }
            }
            for m in &g.meanings {
                if matches!(m.lang.as_deref(), None | Some("en") | Some("eng")) {
                    out.meanings_en.push(m.value.clone());
                }
            }
        }
        out
    }

    pub fn is_joyo(&self) -> bool {
        self.misc.grade.is_some_and(is_joyo_grade)
    }
}

/// Kết quả lưu một chữ, để đếm trong báo cáo nạp.
pub struct Stored {
    pub joyo: bool,
    pub has_vietnam: bool,
}

pub fn store(conn: &Connection, c: &KdChar, now: &str) -> Result<Stored> {
    let joyo = c.is_joyo();
    let id = upsert_item(
        conn,
        &ItemSpec {
            lang: LANG_JA,
            kind: KIND_KANJI,
            key: &c.literal,
            jlpt_level: None,
            is_common: joyo,
            sort_rank: c.misc.frequency,
            source_ref: None,
        },
        now,
    )?;
    let r = c.readings();
    put_list(conn, id, "on", &r.on, now)?;
    put_list(conn, id, "kun", &r.kun, now)?;
    put_list(conn, id, "meanings_en", &r.meanings_en, now)?;
    put_list(conn, id, "han_viet_kanjidic2", &r.vietnam, now)?;
    if let Some(s) = c.misc.stroke_counts.first() {
        set_source_field(conn, id, "strokes", &s.to_string(), SOURCE, now)?;
    }
    if let Some(g) = c.misc.grade {
        set_source_field(conn, id, "grade", &g.to_string(), SOURCE, now)?;
    }
    if let Some(f) = c.misc.frequency {
        set_source_field(conn, id, "freq", &f.to_string(), SOURCE, now)?;
    }
    if let Some(j) = c.misc.jlpt_level {
        set_source_field(conn, id, "jlpt_old", &j.to_string(), SOURCE, now)?;
    }
    Ok(Stored {
        joyo,
        has_vietnam: !r.vietnam.is_empty(),
    })
}

fn put_list(conn: &Connection, id: i64, field: &str, values: &[String], now: &str) -> Result<()> {
    if values.is_empty() {
        return Ok(());
    }
    set_source_field(
        conn,
        id,
        field,
        &serde_json::to_string(values)?,
        SOURCE,
        now,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_readings_by_type() {
        let c: KdChar = serde_json::from_str(
            r#"{"literal":"学","misc":{"grade":1,"strokeCounts":[8],"frequency":63,"jlptLevel":4},
                "readingMeaning":{"groups":[{"readings":[
                    {"type":"pinyin","value":"xue2"},
                    {"type":"ja_on","value":"ガク"},
                    {"type":"ja_kun","value":"まな.ぶ"},
                    {"type":"vietnam","value":"Học"}],
                  "meanings":[{"lang":"en","value":"study"},{"lang":"fr","value":"étude"}]}],
                  "nanori":[]}}"#,
        )
        .unwrap();
        let r = c.readings();
        assert_eq!(r.on, ["ガク"]);
        assert_eq!(r.kun, ["まな.ぶ"]);
        assert_eq!(r.vietnam, ["Học"]);
        assert_eq!(r.meanings_en, ["study"]);
        assert!(c.is_joyo());
    }

    #[test]
    fn missing_reading_meaning_is_fine() {
        let c: KdChar =
            serde_json::from_str(r#"{"literal":"鬱","misc":{"strokeCounts":[29]}}"#).unwrap();
        assert_eq!(c.readings(), Readings::default());
        assert!(!c.is_joyo());
    }
}
