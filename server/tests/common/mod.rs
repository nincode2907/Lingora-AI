//! Dữ liệu mẫu dùng chung cho test tích hợp: từ, kanji, thành phần và liên kết dựng tay (không cần
//! bộ dữ liệu gốc).

#![allow(dead_code)]

use chrono::{DateTime, TimeZone, Utc};
use lingora::content::{
    self, ItemSpec, KIND_COMPONENT, KIND_KANJI, KIND_WORD, LANG_JA, LINK_COMPONENT,
    LINK_KANJI_IN_WORD,
};
use lingora::db;
use rusqlite::Connection;

pub fn t0() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 1, 2, 0, 0).unwrap()
}

pub fn now_s() -> String {
    db::ts(t0())
}

pub fn word(
    conn: &Connection,
    written: &str,
    reading: &str,
    level: i64,
    rank: i64,
    en: &str,
) -> i64 {
    let key = format!("{written}|{reading}");
    let id = content::upsert_item(
        conn,
        &ItemSpec {
            lang: LANG_JA,
            kind: KIND_WORD,
            key: &key,
            jlpt_level: Some(level),
            is_common: true,
            sort_rank: Some(rank),
            source_ref: None,
        },
        &now_s(),
    )
    .unwrap();
    content::set_source_field(conn, id, "written", written, "test", &now_s()).unwrap();
    content::set_source_field(conn, id, "reading", reading, "test", &now_s()).unwrap();
    let en = serde_json::to_string(&[en]).unwrap();
    content::set_source_field(conn, id, "meanings_en", &en, "test", &now_s()).unwrap();
    // Nối với kanji đã có trong kho.
    let mut pos = 0;
    for c in written.chars().filter(|c| content::is_kanji(*c)) {
        if let Some(k) = content::item_id(conn, LANG_JA, KIND_KANJI, &c.to_string()).unwrap() {
            content::add_link(conn, id, k, LINK_KANJI_IN_WORD, Some(pos), &now_s()).unwrap();
            pos += 1;
        }
    }
    id
}

pub fn kanji(conn: &Connection, ch: &str, han_viet: &[&str], freq: Option<i64>, en: &str) -> i64 {
    let id = content::upsert_item(
        conn,
        &ItemSpec {
            lang: LANG_JA,
            kind: KIND_KANJI,
            key: ch,
            jlpt_level: None,
            is_common: true,
            sort_rank: freq,
            source_ref: None,
        },
        &now_s(),
    )
    .unwrap();
    let en = serde_json::to_string(&[en]).unwrap();
    content::set_source_field(conn, id, "meanings_en", &en, "kanjidic2", &now_s()).unwrap();
    if let Some(f) = freq {
        content::set_source_field(conn, id, "freq", &f.to_string(), "kanjidic2", &now_s()).unwrap();
    }
    if !han_viet.is_empty() {
        let hv = serde_json::to_string(han_viet).unwrap();
        content::set_source_field(conn, id, "han_viet", &hv, "unihan", &now_s()).unwrap();
    }
    id
}

pub fn components(conn: &Connection, kanji_id: i64, parts: &[&str]) {
    for (i, p) in parts.iter().enumerate() {
        let comp = content::upsert_item(
            conn,
            &ItemSpec {
                lang: LANG_JA,
                kind: KIND_COMPONENT,
                key: p,
                jlpt_level: None,
                is_common: false,
                sort_rank: None,
                source_ref: None,
            },
            &now_s(),
        )
        .unwrap();
        content::add_link(
            conn,
            kanji_id,
            comp,
            LINK_COMPONENT,
            Some(i as i64),
            &now_s(),
        )
        .unwrap();
    }
}

/// Kho nhỏ: kanji 学 生 私 先 休 木 林 体 本, các từ N5 学生, 先生, 私, 本, 休む, ある.
pub struct Seed {
    pub gakusei: i64,
    pub sensei: i64,
    pub watashi: i64,
    pub hon: i64,
    pub yasumu: i64,
    pub aru: i64,
    pub k_gaku: i64,
    pub k_sei: i64,
    pub k_yasumu: i64,
    pub k_ki: i64,
    pub k_hayashi: i64,
    pub k_karada: i64,
    pub k_hon: i64,
}

pub fn seed(conn: &Connection) -> Seed {
    let k_gaku = kanji(conn, "学", &["học"], Some(63), "study");
    let k_sei = kanji(conn, "生", &["sinh", "sanh"], Some(29), "life");
    let k_watashi = kanji(conn, "私", &["tư"], Some(242), "private");
    let k_saki = kanji(conn, "先", &["tiên"], Some(173), "before");
    let k_yasumu = kanji(conn, "休", &["hưu"], Some(642), "rest");
    let k_ki = kanji(conn, "木", &["mộc"], Some(317), "tree");
    let k_hayashi = kanji(conn, "林", &["lâm"], Some(384), "grove");
    let k_karada = kanji(conn, "体", &["thể"], Some(88), "body");
    let k_hon = kanji(conn, "本", &["bản", "bổn"], Some(10), "book");
    components(conn, k_yasumu, &["亻", "木"]);
    components(conn, k_hayashi, &["木"]);
    components(conn, k_karada, &["亻", "本"]);
    components(conn, k_hon, &["木", "一"]);
    components(conn, k_ki, &["木"]);
    components(conn, k_gaku, &["子", "冖"]);
    components(conn, k_sei, &["生"]);
    components(conn, k_saki, &["儿", "土"]);
    components(conn, k_watashi, &["禾", "厶"]);
    let gakusei = word(conn, "学生", "がくせい", 5, 1, "student");
    let sensei = word(conn, "先生", "せんせい", 5, 2, "teacher");
    let watashi = word(conn, "私", "わたし", 5, 3, "I");
    let hon = word(conn, "本", "ほん", 5, 4, "book");
    let yasumu = word(conn, "休む", "やすむ", 5, 5, "to rest");
    let aru = word(conn, "ある", "ある", 5, 6, "to be");
    Seed {
        gakusei,
        sensei,
        watashi,
        hon,
        yasumu,
        aru,
        k_gaku,
        k_sei,
        k_yasumu,
        k_ki,
        k_hayashi,
        k_karada,
        k_hon,
    }
}

/// Câu trả lời đúng khuôn `word_enrich` v1 cho 学生.
pub fn gakusei_reply(meaning: &str) -> String {
    serde_json::json!({
        "meanings_vi": [meaning, "sinh viên"],
        "han_viet": "học sinh",
        "han_viet_warning": "«Học sinh» trong tiếng Nhật thường chỉ sinh viên đại học.",
        "examples": [{
            "ja": "私は大学の学生です。",
            "reading": "わたしはだいがくのがくせいです。",
            "vi": "Tôi là sinh viên đại học.",
            "tokens": [
                {"surface": "私", "base": "私", "reading": "わたし", "kind": "content"},
                {"surface": "は", "base": "は", "reading": "は", "kind": "function"},
                {"surface": "大学", "base": "大学", "reading": "だいがく", "kind": "content"},
                {"surface": "の", "base": "の", "reading": "の", "kind": "function"},
                {"surface": "学生", "base": "学生", "reading": "がくせい", "kind": "content"},
                {"surface": "です", "base": "です", "reading": "です", "kind": "function"},
                {"surface": "。", "base": "。", "reading": "", "kind": "function"}
            ]
        }]
    })
    .to_string()
}

/// Câu trả lời đúng khuôn `word_enrich` v1 cho từ bất kỳ (dùng khi chỉ cần có nghĩa tiếng Việt).
pub fn simple_reply(written: &str, reading: &str, meaning: &str, han_viet: Option<&str>) -> String {
    serde_json::json!({
        "meanings_vi": [meaning],
        "han_viet": han_viet,
        "han_viet_warning": null,
        "examples": [{
            "ja": format!("{written}。"),
            "vi": format!("{meaning}."),
            "tokens": [
                {"surface": written, "base": written, "reading": reading, "kind": "content"},
                {"surface": "。", "base": "。", "kind": "function"}
            ]
        }]
    })
    .to_string()
}

// ---------------------------------------------------------------------------------------------
// Mốc 5: kho từ dựng tay đủ lớn cho bài dò và bộ xếp lộ trình

const KANA: [&str; 20] = [
    "か", "き", "く", "け", "こ", "さ", "し", "す", "せ", "そ", "た", "ち", "つ", "て", "と", "な",
    "に", "ぬ", "ね", "の",
];

/// `n` từ cấp `level` chỉ gồm kana (không nối kanji), nghĩa tiếng Anh `w{level}-{i}`, thứ tự học
/// từ `rank0`. Trả id theo thứ tự.
pub fn kana_words(conn: &Connection, level: i64, n: usize, rank0: i64) -> Vec<i64> {
    (0..n)
        .map(|i| {
            let a = KANA[i % KANA.len()];
            let b = KANA[(i / KANA.len() + level as usize * 3) % KANA.len()];
            let c = KANA[(level as usize + 7) % KANA.len()];
            let text = format!("{a}{b}{c}{}", "ー".repeat(i / 400));
            word(
                conn,
                &text,
                &text,
                level,
                rank0 + i as i64,
                &format!("w{level}-{i}"),
            )
        })
        .collect()
}

/// Mẫu ngữ pháp cấp `level`.
pub fn pattern(conn: &Connection, key: &str, level: i64, rank: i64) -> i64 {
    content::upsert_item(
        conn,
        &ItemSpec {
            lang: LANG_JA,
            kind: content::KIND_GRAMMAR,
            key,
            jlpt_level: Some(level),
            is_common: true,
            sort_rank: Some(rank),
            source_ref: None,
        },
        &now_s(),
    )
    .unwrap()
}

/// Mốc giờ 12:00 UTC của ngày thứ `d` kể từ 01/12/2026 (không lệch ngày dù `TZ` là gì).
pub fn noon(d: i64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 1, 12, 0, 0).unwrap() + chrono::Duration::days(d)
}
