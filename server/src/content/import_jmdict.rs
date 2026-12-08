//! Khuôn JMdict của jmdict-simplified (bản JSON) và cách chọn dạng chữ, nghĩa cho một từ.
//!
//! Chỉ khai báo các trường cần dùng; trường khác bị bỏ qua khi đọc.

use serde::Deserialize;

/// Số nghĩa tối đa lưu cho mỗi từ (nghĩa tạm bằng tiếng Anh).
pub const MAX_SENSES: usize = 3;

#[derive(Debug, Clone, Deserialize)]
pub struct JmWord {
    pub id: String,
    #[serde(default)]
    pub kanji: Vec<JmKanji>,
    #[serde(default)]
    pub kana: Vec<JmKana>,
    #[serde(default)]
    pub sense: Vec<JmSense>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct JmKanji {
    #[serde(default)]
    pub common: bool,
    pub text: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JmKana {
    #[serde(default)]
    pub common: bool,
    pub text: String,
    /// `["*"]` là dùng cho mọi chữ viết; rỗng là không gắn chữ viết nào.
    #[serde(default)]
    pub applies_to_kanji: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JmSense {
    #[serde(default)]
    pub applies_to_kanji: Vec<String>,
    #[serde(default)]
    pub applies_to_kana: Vec<String>,
    #[serde(default)]
    pub gloss: Vec<JmGloss>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct JmGloss {
    #[serde(default)]
    pub lang: Option<String>,
    pub text: String,
}

impl JmKana {
    pub fn applies_to(&self, kanji: &str) -> bool {
        self.applies_to_kanji.iter().any(|a| a == "*" || a == kanji)
    }
}

impl JmSense {
    fn applies(&self, kanji: Option<&str>, kana: &str) -> bool {
        let kanji_ok = match kanji {
            Some(k) => {
                self.applies_to_kanji.is_empty()
                    || self.applies_to_kanji.iter().any(|a| a == "*" || a == k)
            }
            None => true,
        };
        let kana_ok = self.applies_to_kana.is_empty()
            || self.applies_to_kana.iter().any(|a| a == "*" || a == kana);
        kanji_ok && kana_ok
    }

    fn english(&self) -> Option<String> {
        let glosses: Vec<&str> = self
            .gloss
            .iter()
            .filter(|g| matches!(g.lang.as_deref(), None | Some("eng") | Some("en")))
            .map(|g| g.text.as_str())
            .collect();
        if glosses.is_empty() {
            None
        } else {
            Some(glosses.join("; "))
        }
    }
}

impl JmWord {
    /// Mọi cặp (chữ viết, cách đọc) hợp lệ của mục.
    pub fn pairs(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for k in &self.kanji {
            for r in &self.kana {
                if r.applies_to(&k.text) {
                    out.push((k.text.clone(), r.text.clone()));
                }
            }
        }
        out
    }

    /// Nghĩa tiếng Anh dùng được cho dạng chữ đã chọn, tối đa `max` nghĩa.
    pub fn meanings_for(&self, kanji: Option<&str>, kana: &str, max: usize) -> Vec<String> {
        let picked: Vec<String> = self
            .sense
            .iter()
            .filter(|s| s.applies(kanji, kana))
            .filter_map(JmSense::english)
            .take(max)
            .collect();
        if !picked.is_empty() {
            return picked;
        }
        self.sense
            .iter()
            .filter_map(JmSense::english)
            .take(max)
            .collect()
    }
}

/// Dạng chữ của một từ sau khi đối chiếu danh sách JLPT với JMdict.
#[derive(Debug, Clone, PartialEq)]
pub struct Form {
    pub written: String,
    pub reading: String,
    pub common: bool,
    pub meanings: Vec<String>,
    /// Chữ viết hoặc cách đọc trong danh sách JLPT không có nguyên dạng trong mục JMdict.
    pub mismatch: bool,
}

fn kana_fits(r: &JmKana, kanji: Option<&JmKanji>) -> bool {
    match kanji {
        Some(k) => r.applies_to(&k.text),
        None => true,
    }
}

/// Chọn chữ viết và cách đọc của mục JMdict theo dòng trong danh sách JLPT.
/// `written = None` nghĩa là danh sách ghi từ bằng kana.
pub fn choose_form(w: &JmWord, written: Option<&str>, kana: &str) -> Form {
    let mut mismatch = false;
    let kanji_el: Option<&JmKanji> = match written {
        Some(t) => match w.kanji.iter().find(|k| k.text == t) {
            Some(k) => Some(k),
            None => {
                mismatch = true;
                w.kanji.first()
            }
        },
        None => None,
    };
    let reading_el = w
        .kana
        .iter()
        .find(|r| r.text == kana && kana_fits(r, kanji_el))
        .or_else(|| w.kana.iter().find(|r| kana_fits(r, kanji_el)))
        .or_else(|| w.kana.first());
    let reading = reading_el
        .map(|r| r.text.clone())
        .unwrap_or_else(|| kana.to_string());
    if reading != kana {
        mismatch = true;
    }
    let (written_text, common) = match kanji_el {
        Some(k) => (k.text.clone(), k.common),
        None => (reading.clone(), reading_el.is_some_and(|r| r.common)),
    };
    let meanings = w.meanings_for(kanji_el.map(|k| k.text.as_str()), &reading, MAX_SENSES);
    Form {
        written: written_text,
        reading,
        common,
        meanings,
        mismatch,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(json: &str) -> JmWord {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn picks_kanji_form_reading_and_restricted_senses() {
        let w = word(
            r#"{"id":"1","kanji":[{"common":true,"text":"今日","tags":[]}],
                "kana":[{"common":true,"text":"きょう","tags":[],"appliesToKanji":["*"]},
                        {"common":false,"text":"こんにち","tags":[],"appliesToKanji":["*"]}],
                "sense":[{"appliesToKanji":["*"],"appliesToKana":["きょう"],"gloss":[{"lang":"eng","text":"today"},{"lang":"eng","text":"this day"}]},
                         {"appliesToKanji":["*"],"appliesToKana":["こんにち"],"gloss":[{"lang":"eng","text":"these days"}]}]}"#,
        );
        let f = choose_form(&w, Some("今日"), "きょう");
        assert_eq!(f.written, "今日");
        assert_eq!(f.reading, "きょう");
        assert!(f.common);
        assert!(!f.mismatch);
        assert_eq!(f.meanings, ["today; this day"]);
    }

    #[test]
    fn kana_only_entry_uses_kana_common_flag() {
        let w = word(
            r#"{"id":"2","kanji":[{"common":false,"text":"有る"}],
                "kana":[{"common":true,"text":"ある","appliesToKanji":["*"]}],
                "sense":[{"appliesToKanji":["*"],"appliesToKana":["*"],"gloss":[{"lang":"eng","text":"to be"}]}]}"#,
        );
        let f = choose_form(&w, None, "ある");
        assert_eq!(f.written, "ある");
        assert!(f.common);
        assert_eq!(w.pairs(), [("有る".to_string(), "ある".to_string())]);
    }

    #[test]
    fn flags_mismatch_when_written_form_missing() {
        let w = word(
            r#"{"id":"3","kanji":[{"common":true,"text":"会う"}],
                "kana":[{"common":true,"text":"あう","appliesToKanji":["*"]}],
                "sense":[{"gloss":[{"lang":"eng","text":"to meet"}]}]}"#,
        );
        let f = choose_form(&w, Some("逢う"), "あう");
        assert!(f.mismatch);
        assert_eq!(f.written, "会う");
        assert_eq!(f.meanings, ["to meet"]);
    }
}
