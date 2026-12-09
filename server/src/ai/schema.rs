//! Khuôn dữ liệu cố định cho từng loại việc AI, kèm phần kiểm. Kết quả sai khuôn bị bỏ (không lưu)
//! và ghi lỗi; không nới điều kiện để AI «qua».
//!
//! Đổi khuôn thì tăng phiên bản của loại việc đó: việc cũ giữ nguyên kết quả, việc mới xếp hàng
//! theo phiên bản mới.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::content::sentence::{self, ExampleSentence, SentenceToken, WordAiContent};
use crate::content::topic::is_topic;
use crate::content::{is_kanji, KanjiAiContent};

pub const KIND_WORD_ENRICH: &str = "word_enrich";
pub const KIND_KANJI_ENRICH: &str = "kanji_enrich";
pub const KIND_TOPIC_TAG: &str = "topic_tag";

pub const WORD_ENRICH_VERSION: i64 = 1;
pub const KANJI_ENRICH_VERSION: i64 = 1;
pub const TOPIC_TAG_VERSION: i64 = 1;

/// Phiên bản khuôn hiện hành của một loại việc.
pub fn version_of(kind: &str) -> Option<i64> {
    match kind {
        KIND_WORD_ENRICH => Some(WORD_ENRICH_VERSION),
        KIND_KANJI_ENRICH => Some(KANJI_ENRICH_VERSION),
        KIND_TOPIC_TAG => Some(TOPIC_TAG_VERSION),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------
// Đầu vào (app dựng từ dữ liệu đã lưu)

/// Âm Hán Việt đáng tin (Unihan hoặc sếp sửa) của một kanji trong từ.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KanjiHint {
    pub ch: String,
    pub han_viet: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WordInput {
    pub item_id: i64,
    pub written: String,
    pub reading: String,
    pub meanings_en: Vec<String>,
    pub jlpt_level: Option<i64>,
    pub kanji: Vec<KanjiHint>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KanjiInput {
    pub item_id: i64,
    pub literal: String,
    pub on: Vec<String>,
    pub kun: Vec<String>,
    pub meanings_en: Vec<String>,
    /// Âm Hán Việt đáng tin đã có; rỗng thì AI phải điền.
    pub han_viet: Vec<String>,
    pub components: Vec<String>,
    /// Vài từ trong kho có chữ này (để AI hiểu nghĩa thường gặp).
    pub sample_words: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TopicWord {
    pub id: i64,
    pub written: String,
    pub reading: String,
    pub meanings_en: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TopicInput {
    pub words: Vec<TopicWord>,
}

// ---------------------------------------------------------------------------------------------
// Kết quả thô AI trả (khuôn v1). `deny_unknown_fields`: thừa trường cũng là sai khuôn.

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawToken {
    surface: String,
    base: String,
    #[serde(default)]
    reading: String,
    kind: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawExample {
    ja: String,
    #[serde(default)]
    reading: Option<String>,
    vi: String,
    tokens: Vec<RawToken>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawWord {
    meanings_vi: Vec<String>,
    han_viet: Option<String>,
    han_viet_warning: Option<String>,
    examples: Vec<RawExample>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawKanji {
    meanings_vi: Vec<String>,
    han_viet: Option<Vec<String>>,
    mnemonic: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTag {
    id: i64,
    topic: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTopics {
    tags: Vec<RawTag>,
}

/// Một từ được gắn chủ đề.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TopicTag {
    pub id: i64,
    pub topic: String,
}

// ---------------------------------------------------------------------------------------------
// Giới hạn

pub const MAX_MEANINGS_WORD: usize = 5;
pub const MAX_MEANINGS_KANJI: usize = 4;
pub const MAX_MEANING_CHARS: usize = 100;
pub const MAX_EXAMPLES: usize = 2;
pub const MAX_SENTENCE_CHARS: usize = 60;
pub const MAX_TRANSLATION_CHARS: usize = 200;
pub const MAX_TOKENS: usize = 40;
pub const MAX_WARNING_CHARS: usize = 300;
pub const MAX_MNEMONIC_CHARS: usize = 400;
pub const MAX_HAN_VIET_PER_KANJI: usize = 3;

// ---------------------------------------------------------------------------------------------
// Đọc JSON từ chữ AI trả

/// Lấy đối tượng JSON từ chữ AI trả: nhận JSON thuần hoặc JSON trong khối ```json ... ```.
/// Không có đúng một đối tượng JSON thì là sai khuôn.
pub fn parse_json_object(text: &str) -> Result<Value, String> {
    let t = text.trim();
    let t = t
        .strip_prefix("```json")
        .or_else(|| t.strip_prefix("```"))
        .map(|rest| rest.trim_end().trim_end_matches("```").trim())
        .unwrap_or(t);
    let v: Value = serde_json::from_str(t).map_err(|e| format!("không phải JSON hợp lệ: {e}"))?;
    if !v.is_object() {
        return Err("kết quả phải là một đối tượng JSON".to_string());
    }
    Ok(v)
}

fn chars(s: &str) -> usize {
    s.chars().count()
}

fn clean_list(
    items: Vec<String>,
    what: &str,
    max_items: usize,
    max_chars: usize,
) -> Result<Vec<String>, String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for m in items {
        let m = m.trim().to_string();
        if m.is_empty() {
            return Err(format!("{what} có phần tử rỗng"));
        }
        if chars(&m) > max_chars {
            return Err(format!("{what} có phần tử dài quá {max_chars} ký tự"));
        }
        if seen.insert(m.to_lowercase()) {
            out.push(m);
        }
    }
    if out.is_empty() {
        return Err(format!("{what} rỗng"));
    }
    if out.len() > max_items {
        return Err(format!("{what} có quá {max_items} phần tử"));
    }
    Ok(out)
}

fn is_kana(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{3096}' | '\u{30A1}'..='\u{30FA}' | 'ー' | 'ゝ' | 'ゞ' | 'ヽ' | 'ヾ')
}

/// Một âm Hán Việt: một tiếng, chỉ gồm chữ cái (kể cả chữ có dấu tiếng Việt), viết thường.
pub fn is_han_viet_syllable(s: &str) -> bool {
    let n = chars(s);
    (1..=8).contains(&n)
        && s.chars()
            .all(|c| c.is_alphabetic() && !is_kanji(c) && !is_kana(c))
        && s.to_lowercase() == s
}

/// Kiểm âm Hán Việt của cả từ: số tiếng bằng số kanji trong chữ viết; tiếng nào ứng với chữ có âm
/// đáng tin (Unihan hoặc sếp sửa) thì phải nằm trong danh sách âm của chữ đó.
pub fn check_word_han_viet(input: &WordInput, han_viet: &str) -> Result<String, String> {
    let kanji: Vec<char> = input.written.chars().filter(|c| is_kanji(*c)).collect();
    let syllables: Vec<String> = han_viet
        .split_whitespace()
        .map(|s| s.to_lowercase())
        .collect();
    if syllables.len() != kanji.len() {
        return Err(format!(
            "âm Hán Việt «{han_viet}» có {} tiếng nhưng từ có {} chữ Hán",
            syllables.len(),
            kanji.len()
        ));
    }
    for (i, (syl, ch)) in syllables.iter().zip(kanji.iter()).enumerate() {
        if !is_han_viet_syllable(syl) {
            return Err(format!(
                "tiếng thứ {} «{syl}» không phải âm Hán Việt hợp lệ",
                i + 1
            ));
        }
        let ch = ch.to_string();
        if let Some(hint) = input.kanji.iter().find(|k| k.ch == ch) {
            if !hint.han_viet.is_empty() && !hint.han_viet.iter().any(|h| h.to_lowercase() == *syl)
            {
                return Err(format!(
                    "«{syl}» không có trong âm Hán Việt của {ch} ({})",
                    hint.han_viet.join(", ")
                ));
            }
        }
    }
    Ok(syllables.join(" "))
}

fn check_example(input: &WordInput, ex: RawExample, n: usize) -> Result<ExampleSentence, String> {
    let ja = ex.ja.trim().to_string();
    if ja.is_empty() {
        return Err(format!("câu ví dụ {n} rỗng"));
    }
    if chars(&ja) > MAX_SENTENCE_CHARS {
        return Err(format!("câu ví dụ {n} dài quá {MAX_SENTENCE_CHARS} ký tự"));
    }
    let vi = ex.vi.trim().to_string();
    if vi.is_empty() || chars(&vi) > MAX_TRANSLATION_CHARS {
        return Err(format!(
            "bản dịch câu {n} rỗng hoặc dài quá {MAX_TRANSLATION_CHARS} ký tự"
        ));
    }
    if ex.tokens.is_empty() || ex.tokens.len() > MAX_TOKENS {
        return Err(format!("câu {n} phải có 1–{MAX_TOKENS} thành phần"));
    }
    let mut tokens = Vec::with_capacity(ex.tokens.len());
    for (i, t) in ex.tokens.into_iter().enumerate() {
        let content = match t.kind.as_str() {
            "content" => true,
            "function" => false,
            other => {
                return Err(format!(
                    "câu {n}, thành phần {}: kind «{other}» phải là content hoặc function",
                    i + 1
                ))
            }
        };
        if t.surface.is_empty() {
            return Err(format!("câu {n}, thành phần {} rỗng", i + 1));
        }
        let base = t.base.trim().to_string();
        let reading = t.reading.trim().to_string();
        if content {
            if base.is_empty() {
                return Err(format!("câu {n}, thành phần {} thiếu dạng từ điển", i + 1));
            }
            if reading.is_empty() || !reading.chars().all(is_kana) {
                return Err(format!(
                    "câu {n}, thành phần «{}»: cách đọc phải viết bằng kana",
                    t.surface
                ));
            }
        }
        tokens.push(SentenceToken {
            surface: t.surface,
            base,
            reading,
            content,
        });
    }
    let joined: String = tokens.iter().map(|t| t.surface.as_str()).collect();
    if joined != ja {
        return Err(format!(
            "câu {n}: ghép các thành phần ra «{joined}», khác câu gốc «{ja}»"
        ));
    }
    // Đúng cả chữ viết lẫn cách đọc: 今日 đọc こんにち không minh hoạ cho 今日【きょう】.
    if !tokens
        .iter()
        .any(|t| sentence::is_target_token(t, &input.written, &input.reading))
    {
        return Err(format!(
            "câu {n} không có thành phần nào là từ «{}【{}】» (dạng từ điển, đúng cách đọc)",
            input.written, input.reading
        ));
    }
    let reading = ex
        .reading
        .map(|r| r.trim().to_string())
        .filter(|r| !r.is_empty());
    Ok(ExampleSentence {
        ja,
        reading,
        vi,
        tokens,
    })
}

/// Kiểm kết quả `word_enrich` v1.
pub fn validate_word(input: &WordInput, value: Value) -> Result<WordAiContent, String> {
    let raw: RawWord =
        serde_json::from_value(value).map_err(|e| format!("sai khuôn word_enrich v1: {e}"))?;
    let meanings_vi = clean_list(
        raw.meanings_vi,
        "meanings_vi",
        MAX_MEANINGS_WORD,
        MAX_MEANING_CHARS,
    )?;
    let has_kanji = input.written.chars().any(is_kanji);
    let han_viet = match raw.han_viet.map(|h| h.trim().to_string()) {
        None => None,
        Some(h) if h.is_empty() => None,
        Some(h) => {
            if !has_kanji {
                return Err("từ không có chữ Hán thì han_viet phải là null".to_string());
            }
            Some(check_word_han_viet(input, &h)?)
        }
    };
    let han_viet_warning = match raw.han_viet_warning.map(|w| w.trim().to_string()) {
        None => None,
        Some(w) if w.is_empty() => None,
        Some(w) => {
            if han_viet.is_none() {
                return Err("có han_viet_warning nhưng không có han_viet".to_string());
            }
            if chars(&w) > MAX_WARNING_CHARS {
                return Err(format!(
                    "han_viet_warning dài quá {MAX_WARNING_CHARS} ký tự"
                ));
            }
            Some(w)
        }
    };
    if raw.examples.is_empty() || raw.examples.len() > MAX_EXAMPLES {
        return Err(format!("examples phải có 1–{MAX_EXAMPLES} câu"));
    }
    let mut examples = Vec::new();
    for (i, ex) in raw.examples.into_iter().enumerate() {
        examples.push(check_example(input, ex, i + 1)?);
    }
    Ok(WordAiContent {
        meanings_vi,
        han_viet,
        han_viet_warning,
        examples,
    })
}

/// Kiểm kết quả `kanji_enrich` v1. Chữ đã có âm Hán Việt đáng tin thì bỏ âm AI trả; chữ chưa có
/// thì âm AI điền phải đúng dạng âm Hán Việt.
pub fn validate_kanji(input: &KanjiInput, value: Value) -> Result<KanjiAiContent, String> {
    let raw: RawKanji =
        serde_json::from_value(value).map_err(|e| format!("sai khuôn kanji_enrich v1: {e}"))?;
    let meanings_vi = clean_list(
        raw.meanings_vi,
        "meanings_vi",
        MAX_MEANINGS_KANJI,
        MAX_MEANING_CHARS,
    )?;
    let mnemonic = raw.mnemonic.trim().to_string();
    if mnemonic.is_empty() || chars(&mnemonic) > MAX_MNEMONIC_CHARS {
        return Err(format!(
            "mnemonic rỗng hoặc dài quá {MAX_MNEMONIC_CHARS} ký tự"
        ));
    }
    let han_viet = if !input.han_viet.is_empty() {
        None
    } else {
        match raw.han_viet {
            // AI không chắc: để trống, giao diện báo «chưa có, cần bổ sung».
            None => None,
            // Chữ thực sự không có âm Hán Việt (ví dụ chữ do Nhật tự tạo).
            Some(list) if list.is_empty() => Some(Vec::new()),
            Some(list) => {
                let list: Vec<String> = list.into_iter().map(|s| s.trim().to_lowercase()).collect();
                let list = clean_list(list, "han_viet", MAX_HAN_VIET_PER_KANJI, 8)?;
                if let Some(bad) = list.iter().find(|s| !is_han_viet_syllable(s)) {
                    return Err(format!("«{bad}» không phải âm Hán Việt hợp lệ (một tiếng)"));
                }
                Some(list)
            }
        }
    };
    Ok(KanjiAiContent {
        meanings_vi,
        han_viet,
        mnemonic,
    })
}

/// Kiểm kết quả `topic_tag` v1: mỗi id phải có trong đầu vào, không trùng; chủ đề phải thuộc danh
/// sách cố định.
pub fn validate_topics(input: &TopicInput, value: Value) -> Result<Vec<TopicTag>, String> {
    let raw: RawTopics =
        serde_json::from_value(value).map_err(|e| format!("sai khuôn topic_tag v1: {e}"))?;
    let ids: HashSet<i64> = input.words.iter().map(|w| w.id).collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for t in raw.tags {
        if !ids.contains(&t.id) {
            return Err(format!("id {} không có trong danh sách gửi đi", t.id));
        }
        if !seen.insert(t.id) {
            return Err(format!("id {} bị gắn hai lần", t.id));
        }
        if !is_topic(&t.topic) {
            return Err(format!("chủ đề «{}» không có trong danh sách", t.topic));
        }
        out.push(TopicTag {
            id: t.id,
            topic: t.topic,
        });
    }
    if out.is_empty() {
        return Err("tags rỗng".to_string());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn gakusei() -> WordInput {
        WordInput {
            item_id: 1,
            written: "学生".into(),
            reading: "がくせい".into(),
            meanings_en: vec!["student".into()],
            jlpt_level: Some(5),
            kanji: vec![
                KanjiHint {
                    ch: "学".into(),
                    han_viet: vec!["học".into()],
                },
                KanjiHint {
                    ch: "生".into(),
                    han_viet: vec!["sinh".into(), "sanh".into()],
                },
            ],
        }
    }

    fn good_word() -> Value {
        json!({
            "meanings_vi": ["học sinh", "sinh viên"],
            "han_viet": "học sinh",
            "han_viet_warning": null,
            "examples": [{
                "ja": "私は学生です。",
                "reading": "わたしはがくせいです。",
                "vi": "Tôi là sinh viên.",
                "tokens": [
                    {"surface": "私", "base": "私", "reading": "わたし", "kind": "content"},
                    {"surface": "は", "base": "は", "reading": "は", "kind": "function"},
                    {"surface": "学生", "base": "学生", "reading": "がくせい", "kind": "content"},
                    {"surface": "です", "base": "です", "reading": "です", "kind": "function"},
                    {"surface": "。", "base": "。", "reading": "", "kind": "function"}
                ]
            }]
        })
    }

    #[test]
    fn accepts_well_formed_word() {
        let out = validate_word(&gakusei(), good_word()).unwrap();
        assert_eq!(out.meanings_vi, ["học sinh", "sinh viên"]);
        assert_eq!(out.han_viet.as_deref(), Some("học sinh"));
        assert_eq!(out.examples.len(), 1);
        assert_eq!(out.examples[0].tokens.len(), 5);
    }

    #[test]
    fn rejects_extra_or_missing_fields() {
        let mut v = good_word();
        v["note"] = json!("thêm");
        assert!(validate_word(&gakusei(), v).is_err());
        let mut v = good_word();
        v.as_object_mut().unwrap().remove("examples");
        assert!(validate_word(&gakusei(), v).is_err());
    }

    #[test]
    fn rejects_han_viet_outside_unihan_or_wrong_count() {
        let mut v = good_word();
        v["han_viet"] = json!("học sanh");
        assert!(validate_word(&gakusei(), v).is_ok(), "sanh có trong Unihan");
        let mut v = good_word();
        v["han_viet"] = json!("hoc sinh");
        let err = validate_word(&gakusei(), v).unwrap_err();
        assert!(err.contains("hoc"), "{err}");
        let mut v = good_word();
        v["han_viet"] = json!("học");
        assert!(validate_word(&gakusei(), v).is_err());
    }

    #[test]
    fn rejects_tokens_that_do_not_rebuild_sentence() {
        let mut v = good_word();
        v["examples"][0]["tokens"][4]["surface"] = json!("！");
        let err = validate_word(&gakusei(), v).unwrap_err();
        assert!(err.contains("ghép"), "{err}");
    }

    #[test]
    fn rejects_sentence_without_target_word() {
        let mut v = good_word();
        v["examples"][0]["tokens"][2]["base"] = json!("先生");
        assert!(validate_word(&gakusei(), v).is_err());
        // Đúng chữ viết nhưng khác cách đọc (từ khác cùng mặt chữ): bị từ chối.
        let mut v = good_word();
        v["examples"][0]["tokens"][2]["reading"] = json!("がくしょう");
        let err = validate_word(&gakusei(), v).unwrap_err();
        assert!(err.contains("がくせい"), "{err}");
        // Cách đọc viết bằng katakana vẫn là cùng từ.
        let mut v = good_word();
        v["examples"][0]["tokens"][2]["reading"] = json!("ガクセイ");
        assert!(validate_word(&gakusei(), v).is_ok());
    }

    #[test]
    fn kana_word_must_not_have_han_viet() {
        let input = WordInput {
            written: "ある".into(),
            reading: "ある".into(),
            kanji: vec![],
            ..gakusei()
        };
        let v = json!({
            "meanings_vi": ["có"],
            "han_viet": "hữu",
            "han_viet_warning": null,
            "examples": [{"ja": "ある。", "vi": "Có.", "tokens": [
                {"surface": "ある", "base": "ある", "reading": "ある", "kind": "content"},
                {"surface": "。", "base": "。", "kind": "function"}
            ]}]
        });
        assert!(validate_word(&input, v).is_err());
    }

    #[test]
    fn kanji_han_viet_only_used_when_missing() {
        let mut input = KanjiInput {
            item_id: 2,
            literal: "峠".into(),
            on: vec![],
            kun: vec!["とうげ".into()],
            meanings_en: vec!["mountain pass".into()],
            han_viet: vec![],
            components: vec![],
            sample_words: vec![],
        };
        let v = json!({"meanings_vi": ["đèo"], "han_viet": ["đèo"], "mnemonic": "Núi 山 lên 上 xuống 下 là đèo."});
        let out = validate_kanji(&input, v.clone()).unwrap();
        assert_eq!(out.han_viet, Some(vec!["đèo".to_string()]));
        input.han_viet = vec!["thượng".into()];
        let out = validate_kanji(&input, v).unwrap();
        assert_eq!(out.han_viet, None);
        input.han_viet = vec![];
        let bad = json!({"meanings_vi": ["đèo"], "han_viet": ["đèo núi"], "mnemonic": "x"});
        assert!(validate_kanji(&input, bad).is_err());
        // [] là «chữ không có âm Hán Việt», null là «chưa điền được»: giữ khác nhau.
        let none = json!({"meanings_vi": ["đèo"], "han_viet": [], "mnemonic": "x"});
        assert_eq!(validate_kanji(&input, none).unwrap().han_viet, Some(vec![]));
        let unsure = json!({"meanings_vi": ["đèo"], "han_viet": null, "mnemonic": "x"});
        assert_eq!(validate_kanji(&input, unsure).unwrap().han_viet, None);
    }

    #[test]
    fn topics_must_be_from_fixed_list_and_known_ids() {
        let input = TopicInput {
            words: vec![TopicWord {
                id: 7,
                written: "水".into(),
                reading: "みず".into(),
                meanings_en: vec!["water".into()],
            }],
        };
        assert!(validate_topics(&input, json!({"tags": [{"id": 7, "topic": "food"}]})).is_ok());
        assert!(validate_topics(&input, json!({"tags": [{"id": 7, "topic": "drinks"}]})).is_err());
        assert!(validate_topics(&input, json!({"tags": [{"id": 8, "topic": "food"}]})).is_err());
    }

    #[test]
    fn json_is_read_from_plain_text_or_code_fence() {
        assert!(parse_json_object("{\"a\":1}").is_ok());
        assert!(parse_json_object("```json\n{\"a\":1}\n```").is_ok());
        assert!(parse_json_object("Đây là kết quả: {\"a\":1}").is_err());
        assert!(parse_json_object("[1,2]").is_err());
    }
}
