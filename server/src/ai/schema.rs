//! Khuôn dữ liệu cố định cho từng loại việc AI, kèm phần kiểm. Kết quả sai khuôn bị bỏ (không lưu)
//! và ghi lỗi; không nới điều kiện để AI «qua».
//!
//! Đổi khuôn thì tăng phiên bản của loại việc đó: việc cũ giữ nguyên kết quả, việc mới xếp hàng
//! theo phiên bản mới.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::content::exercise::{self, Payload};
use crate::content::grammar::{Candidate, MAX_PREREQUISITES};
use crate::content::sentence::{self, ExampleSentence, SentenceToken, WordAiContent};
use crate::content::topic::is_topic;
use crate::content::{is_kanji, KanjiAiContent};

pub const KIND_WORD_ENRICH: &str = "word_enrich";
pub const KIND_KANJI_ENRICH: &str = "kanji_enrich";
pub const KIND_TOPIC_TAG: &str = "topic_tag";
/// Mốc 3: giải thích tiếng Việt và mẫu cần biết trước của một mẫu ngữ pháp.
pub const KIND_GRAMMAR_ENRICH: &str = "grammar_enrich";
/// Mốc 3: bài tập (≥ 3 dạng khác nhau) cho một mẫu ngữ pháp.
pub const KIND_GRAMMAR_EXERCISES: &str = "grammar_exercises";
/// Mốc 3: phân tích nhóm lỗi và nguyên nhân của một câu sai.
pub const KIND_MISTAKE_ANALYSIS: &str = "mistake_analysis";
/// Mốc 3: bài đối chiếu giữa hai mẫu dễ nhầm.
pub const KIND_GRAMMAR_CONTRAST: &str = "grammar_contrast";
/// Mốc 3: giảng lại một mẫu theo cách khác sau khi sai cùng nhóm lỗi nhiều lần.
pub const KIND_GRAMMAR_REEXPLAIN: &str = "grammar_reexplain";
/// Dịch nhanh theo lô nghĩa ngắn và ghi chú trong ngoặc của mẫu ngữ pháp (khuôn ở `ai/gloss.rs`).
pub const KIND_GRAMMAR_GLOSS: &str = "grammar_gloss";
/// Dịch nhanh theo lô nghĩa ngắn tiếng Việt của từ chỉ có nghĩa tiếng Anh (khuôn ở `ai/word_gloss.rs`).
pub const KIND_WORD_GLOSS: &str = "word_gloss";
/// Mốc 4: rút từ và mẫu ngữ pháp từ một đoạn tài liệu.
pub const KIND_DOC_EXTRACT: &str = "doc_extract";
/// Mốc 4: nghĩa, ví dụ (và bài tập với mẫu ngữ pháp) cho mục lấy từ tài liệu, dựa vào tài liệu.
pub const KIND_DOC_ITEM_ENRICH: &str = "doc_item_enrich";
/// Mốc 4: bài đọc hiểu (đoạn văn ngắn + 2–3 câu chọn đáp án).
pub const KIND_READING_PASSAGE: &str = "reading_passage";
/// Mốc 5: lần rà lộ trình hằng tuần (đề xuất, sếp duyệt mới áp dụng).
pub const KIND_PLAN_REVIEW: &str = "plan_review";
/// Mốc 5: đoạn «bằng chứng tiến bộ» hằng tuần (dùng lại khuôn và phần kiểm của `reading_passage`).
pub const KIND_PROGRESS_EVIDENCE: &str = "progress_evidence";
/// Lingora Coach: xem lại buổi học vừa xong (thẻ «Hôm nay», nhận định, trí nhớ). Khuôn ở `coach_schema`.
pub const KIND_COACH_SESSION: &str = "coach_session";
/// Lingora Coach: tổng kết tuần, đánh giá đề xuất trước, đề xuất mới (sếp duyệt).
pub const KIND_COACH_WEEKLY: &str = "coach_weekly";
/// Lingora Coach: đổi mục tiêu, cập nhật trí nhớ và chiến lược.
pub const KIND_COACH_GOAL: &str = "coach_goal";
/// Lingora Coach: lời chào đầu ngày (lần mở app đầu tiên trong ngày), nối buổi trước với kế hoạch hôm nay.
pub const KIND_COACH_DAILY: &str = "coach_daily";
/// Lingora Coach: so ba phương án nhịp học của lộ trình bằng con số của bộ mô phỏng (đợt 3).
pub const KIND_COACH_PACE: &str = "coach_pace";
/// Lingora Coach: nhóm các mục code đã chọn (cửa sổ vài ngày tới) thành Unit có tên, năng lực đầu ra và
/// lý do (đợt 3b).
pub const KIND_PATH_UNITS: &str = "path_units";
/// Chat với Coach, bước một: AI chọn công cụ cho câu sếp hỏi.
pub const KIND_COACH_CHAT_PLAN: &str = "coach_chat_plan";
/// Chat với Coach, bước hai: AI viết lời đáp từ kết quả công cụ.
pub const KIND_COACH_CHAT_ANSWER: &str = "coach_chat_answer";
/// Grammar Studio: bài giảng có cấu trúc (khối cố định) cho một mẫu, theo cách dạy hợp bản chất mẫu.
pub const KIND_GRAMMAR_LESSON: &str = "grammar_lesson";
/// Grammar Studio: gắn nhóm chức năng cho mẫu theo lô (sếp bấm ở màn quản lý AI).
pub const KIND_GRAMMAR_GROUP: &str = "grammar_group";
/// Unit Teaching Plan: kế hoạch dạy của một Unit (khuôn ở `unit_plan_schema`, lưu ở bảng `unit_plan`).
pub const KIND_UNIT_PLAN: &str = "unit_plan";

pub const WORD_ENRICH_VERSION: i64 = 1;
pub const KANJI_ENRICH_VERSION: i64 = 1;
pub const TOPIC_TAG_VERSION: i64 = 1;
pub const GRAMMAR_ENRICH_VERSION: i64 = 1;
pub const GRAMMAR_EXERCISES_VERSION: i64 = 1;
/// v2: gọi «sếp», nói vì sao sai và một điểm để nhớ (16/12/2026).
pub const MISTAKE_ANALYSIS_VERSION: i64 = 2;
pub const GRAMMAR_CONTRAST_VERSION: i64 = 1;
pub const GRAMMAR_REEXPLAIN_VERSION: i64 = 1;
pub const GRAMMAR_GLOSS_VERSION: i64 = 1;
pub const WORD_GLOSS_VERSION: i64 = 1;
pub const DOC_EXTRACT_VERSION: i64 = 1;
pub const DOC_ITEM_ENRICH_VERSION: i64 = 1;
/// v2 (Coach đợt 6): đoạn văn trả theo từng câu (bản dịch, từ để tra) và câu dẫn chứng của từng câu hỏi.
pub const READING_PASSAGE_VERSION: i64 = 2;
pub const PLAN_REVIEW_VERSION: i64 = 1;
/// Cùng khuôn với `reading_passage` nên lên v2 cùng lúc.
pub const PROGRESS_EVIDENCE_VERSION: i64 = 2;
pub const COACH_SESSION_VERSION: i64 = super::coach_schema::SESSION_VERSION;
pub const COACH_WEEKLY_VERSION: i64 = super::coach_schema::WEEKLY_VERSION;
pub const COACH_GOAL_VERSION: i64 = super::coach_schema::GOAL_VERSION;
pub const COACH_DAILY_VERSION: i64 = super::coach_schema::DAILY_VERSION;
pub const COACH_PACE_VERSION: i64 = super::coach_schema::PACE_VERSION;
pub const PATH_UNITS_VERSION: i64 = super::coach_schema::UNITS_VERSION;
pub const COACH_CHAT_PLAN_VERSION: i64 = super::chat_schema::CHAT_PLAN_VERSION;
pub const COACH_CHAT_ANSWER_VERSION: i64 = super::chat_schema::CHAT_ANSWER_VERSION;
pub const GRAMMAR_LESSON_VERSION: i64 = 1;
pub const GRAMMAR_GROUP_VERSION: i64 = 1;
pub const UNIT_PLAN_VERSION: i64 = super::unit_plan_schema::UNIT_PLAN_VERSION;

/// Mọi loại việc AI (theo thứ tự các mốc). Thêm loại mới thì thêm cả ở [`version_of`].
pub const ALL_KINDS: [&str; 26] = [
    KIND_WORD_ENRICH,
    KIND_KANJI_ENRICH,
    KIND_TOPIC_TAG,
    KIND_GRAMMAR_ENRICH,
    KIND_GRAMMAR_EXERCISES,
    KIND_MISTAKE_ANALYSIS,
    KIND_GRAMMAR_CONTRAST,
    KIND_GRAMMAR_REEXPLAIN,
    KIND_GRAMMAR_GLOSS,
    KIND_DOC_EXTRACT,
    KIND_DOC_ITEM_ENRICH,
    KIND_READING_PASSAGE,
    KIND_PLAN_REVIEW,
    KIND_PROGRESS_EVIDENCE,
    KIND_COACH_SESSION,
    KIND_COACH_WEEKLY,
    KIND_COACH_GOAL,
    KIND_COACH_DAILY,
    KIND_COACH_PACE,
    KIND_PATH_UNITS,
    KIND_COACH_CHAT_PLAN,
    KIND_COACH_CHAT_ANSWER,
    KIND_GRAMMAR_LESSON,
    KIND_GRAMMAR_GROUP,
    KIND_UNIT_PLAN,
    KIND_WORD_GLOSS,
];

/// Phiên bản khuôn hiện hành của một loại việc.
pub fn version_of(kind: &str) -> Option<i64> {
    match kind {
        KIND_WORD_ENRICH => Some(WORD_ENRICH_VERSION),
        KIND_KANJI_ENRICH => Some(KANJI_ENRICH_VERSION),
        KIND_TOPIC_TAG => Some(TOPIC_TAG_VERSION),
        KIND_GRAMMAR_ENRICH => Some(GRAMMAR_ENRICH_VERSION),
        KIND_GRAMMAR_EXERCISES => Some(GRAMMAR_EXERCISES_VERSION),
        KIND_MISTAKE_ANALYSIS => Some(MISTAKE_ANALYSIS_VERSION),
        KIND_GRAMMAR_CONTRAST => Some(GRAMMAR_CONTRAST_VERSION),
        KIND_GRAMMAR_REEXPLAIN => Some(GRAMMAR_REEXPLAIN_VERSION),
        KIND_GRAMMAR_GLOSS => Some(GRAMMAR_GLOSS_VERSION),
        KIND_WORD_GLOSS => Some(WORD_GLOSS_VERSION),
        KIND_DOC_EXTRACT => Some(DOC_EXTRACT_VERSION),
        KIND_DOC_ITEM_ENRICH => Some(DOC_ITEM_ENRICH_VERSION),
        KIND_READING_PASSAGE => Some(READING_PASSAGE_VERSION),
        KIND_PLAN_REVIEW => Some(PLAN_REVIEW_VERSION),
        KIND_PROGRESS_EVIDENCE => Some(PROGRESS_EVIDENCE_VERSION),
        KIND_COACH_SESSION => Some(COACH_SESSION_VERSION),
        KIND_COACH_WEEKLY => Some(COACH_WEEKLY_VERSION),
        KIND_COACH_GOAL => Some(COACH_GOAL_VERSION),
        KIND_COACH_DAILY => Some(COACH_DAILY_VERSION),
        KIND_COACH_PACE => Some(COACH_PACE_VERSION),
        KIND_PATH_UNITS => Some(PATH_UNITS_VERSION),
        KIND_COACH_CHAT_PLAN => Some(COACH_CHAT_PLAN_VERSION),
        KIND_COACH_CHAT_ANSWER => Some(COACH_CHAT_ANSWER_VERSION),
        KIND_GRAMMAR_LESSON => Some(GRAMMAR_LESSON_VERSION),
        KIND_GRAMMAR_GROUP => Some(GRAMMAR_GROUP_VERSION),
        KIND_UNIT_PLAN => Some(UNIT_PLAN_VERSION),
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
            "âm Hán Việt “{han_viet}” có {} tiếng nhưng từ có {} chữ Hán",
            syllables.len(),
            kanji.len()
        ));
    }
    for (i, (syl, ch)) in syllables.iter().zip(kanji.iter()).enumerate() {
        if !is_han_viet_syllable(syl) {
            return Err(format!(
                "tiếng thứ {} “{syl}” không phải âm Hán Việt hợp lệ",
                i + 1
            ));
        }
        let ch = ch.to_string();
        if let Some(hint) = input.kanji.iter().find(|k| k.ch == ch) {
            if !hint.han_viet.is_empty() && !hint.han_viet.iter().any(|h| h.to_lowercase() == *syl)
            {
                return Err(format!(
                    "“{syl}” không có trong âm Hán Việt của {ch} ({})",
                    hint.han_viet.join(", ")
                ));
            }
        }
    }
    Ok(syllables.join(" "))
}

fn check_example(
    input: &WordInput,
    ex: RawExample,
    n: usize,
    max_chars: usize,
) -> Result<ExampleSentence, String> {
    let ja = ex.ja.trim().to_string();
    if ja.is_empty() {
        return Err(format!("câu ví dụ {n} rỗng"));
    }
    if chars(&ja) > max_chars {
        return Err(format!("câu ví dụ {n} dài quá {max_chars} ký tự"));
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
                    "câu {n}, thành phần {}: kind “{other}” phải là content hoặc function",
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
                    "câu {n}, thành phần “{}”: cách đọc phải viết bằng kana",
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
            "câu {n}: ghép các thành phần ra “{joined}”, khác câu gốc “{ja}”"
        ));
    }
    // Đúng cả chữ viết lẫn cách đọc: 今日 đọc こんにち không minh hoạ cho 今日【きょう】.
    if !tokens
        .iter()
        .any(|t| sentence::is_target_token(t, &input.written, &input.reading))
    {
        return Err(format!(
            "câu {n} không có thành phần nào là từ “{}【{}】” (dạng từ điển, đúng cách đọc)",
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
        examples.push(check_example(input, ex, i + 1, MAX_SENTENCE_CHARS)?);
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
                    return Err(format!("“{bad}” không phải âm Hán Việt hợp lệ (một tiếng)"));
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
            return Err(format!("chủ đề “{}” không có trong danh sách", t.topic));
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

// ---------------------------------------------------------------------------------------------
// Mốc 3: ngữ pháp, bài tập, phân tích lỗi

/// Giới hạn của chữ giải thích: bằng giới hạn sửa tay để sếp sửa lại không bị cắt.
pub const MAX_EXPLANATION_CHARS: usize = 1000;
pub const MIN_EXPLANATION_CHARS: usize = 20;
pub const MAX_CAUSE_CHARS: usize = 300;
pub const MAX_GRAMMAR_MEANINGS: usize = 4;
pub const MIN_EXERCISES: usize = 3;
pub const MAX_EXERCISES: usize = 8;
/// Số dạng bài khác nhau tối thiểu trong kết quả của một mẫu.
pub const MIN_EXERCISE_KINDS: usize = 3;
pub const MIN_CONTRAST_EXERCISES: usize = 2;
pub const MAX_CONTRAST_EXERCISES: usize = 4;

/// Đầu vào soạn giải thích và mẫu cần biết trước.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GrammarInput {
    pub item_id: i64,
    pub pattern: String,
    pub level: Option<i64>,
    pub meaning_en: String,
    /// Cách ghép, ghi chú và câu ví dụ của dữ liệu gốc (tiếng Anh/Nhật); rỗng nếu nguồn không có.
    /// AI dựa vào đây khi soạn giải thích tiếng Việt. Việc đã xếp hàng trước khi có các trường này
    /// vẫn đọc được (mặc định rỗng).
    #[serde(default)]
    pub formation: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub example_ja: String,
    #[serde(default)]
    pub example_en: String,
    /// Mẫu đã có trong kho mà AI được chọn làm «cần biết trước» (chỉ chọn trong danh sách này).
    pub candidates: Vec<Candidate>,
}

/// Đầu vào soạn bài tập cho một mẫu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GrammarExercisesInput {
    pub item_id: i64,
    pub pattern: String,
    pub level: Option<i64>,
    pub meaning_en: String,
    /// Vài mẫu cùng cấp (gợi ý phương án nhiễu).
    pub similar: Vec<String>,
    /// Bài của mẫu này đã bị gỡ vì sai đề (sếp báo hoặc cổng kiểm chất lượng): «đề — lý do». AI không
    /// soạn lại kiểu bài đó (vòng Repair & Regression của Content Quality Gate).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub avoid: Vec<String>,
    /// Soạn thêm cho mẫu đã có bài: đề của các bài đang dùng. Có danh sách này thì bài mới được thêm vào,
    /// không thay bài cũ, và không được trùng ý.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keep: Vec<String>,
}

/// Đầu vào phân tích một câu sai.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MistakeInput {
    pub mistake_id: i64,
    pub item_id: i64,
    /// `grammar`, `word`...
    pub item_kind: String,
    /// Mẫu hoặc từ (chữ viết 【cách đọc】).
    pub subject: String,
    pub level: Option<i64>,
    pub meaning: String,
    pub exercise_type: String,
    /// Câu hỏi (chữ), để AI hiểu sếp đã trả lời gì cho câu nào.
    pub question: String,
    pub expected: String,
    pub given: String,
    /// Mẫu có thể bị nhầm (chỉ chọn trong danh sách này); rỗng với mục không phải mẫu ngữ pháp.
    pub candidates: Vec<Candidate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContrastSide {
    pub id: i64,
    pub pattern: String,
    pub meaning_en: String,
    pub explanation_vi: Option<String>,
}

/// Đầu vào soạn bài đối chiếu (`a.id` < `b.id`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContrastInput {
    pub a: ContrastSide,
    pub b: ContrastSide,
}

/// Đầu vào giảng lại theo cách khác.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReexplainInput {
    pub item_id: i64,
    pub pattern: String,
    pub level: Option<i64>,
    pub meaning_en: String,
    pub explanation_vi: String,
    pub category: String,
    pub category_label: String,
    /// Nguyên nhân của vài lần sai gần nhất.
    pub causes: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGrammarEnrich {
    meanings_vi: Vec<String>,
    explanation_vi: String,
    prerequisite_ids: Vec<i64>,
}

/// Kết quả đã kiểm của việc soạn giải thích.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GrammarEnrichResult {
    pub meanings_vi: Vec<String>,
    pub explanation_vi: String,
    pub prerequisite_ids: Vec<i64>,
}

fn check_explanation(text: &str, what: &str) -> Result<String, String> {
    let t = text.trim().to_string();
    let n = chars(&t);
    if n < MIN_EXPLANATION_CHARS {
        return Err(format!(
            "{what} quá ngắn (dưới {MIN_EXPLANATION_CHARS} ký tự)"
        ));
    }
    if n > MAX_EXPLANATION_CHARS {
        return Err(format!("{what} dài quá {MAX_EXPLANATION_CHARS} ký tự"));
    }
    Ok(t)
}

pub fn validate_grammar_enrich(
    input: &GrammarInput,
    value: Value,
) -> Result<GrammarEnrichResult, String> {
    let raw: RawGrammarEnrich =
        serde_json::from_value(value).map_err(|e| format!("sai khuôn: {e}"))?;
    let meanings_vi = clean_list(
        raw.meanings_vi,
        "meanings_vi",
        MAX_GRAMMAR_MEANINGS,
        MAX_MEANING_CHARS,
    )?;
    let explanation_vi = check_explanation(&raw.explanation_vi, "giải thích")?;
    let allowed: HashSet<i64> = input.candidates.iter().map(|c| c.id).collect();
    let mut seen = HashSet::new();
    for id in &raw.prerequisite_ids {
        if *id == input.item_id {
            return Err("mẫu không thể tự là điều kiện của chính nó".to_string());
        }
        if !allowed.contains(id) {
            return Err(format!(
                "mẫu cần biết trước {id} không nằm trong danh sách mẫu đã có trong kho"
            ));
        }
        if !seen.insert(*id) {
            return Err(format!("mẫu cần biết trước {id} bị lặp"));
        }
    }
    if raw.prerequisite_ids.len() > MAX_PREREQUISITES {
        return Err(format!("quá {MAX_PREREQUISITES} mẫu cần biết trước"));
    }
    Ok(GrammarEnrichResult {
        meanings_vi,
        explanation_vi,
        prerequisite_ids: raw.prerequisite_ids,
    })
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawExercises {
    exercises: Vec<Payload>,
}

/// Điền phần AI hay bỏ sót mà code suy ra chắc được, để một trường thiếu không làm hỏng cả bộ bài:
/// bài sửa câu sai luôn kiểm lỗi ngữ pháp, bài chọn hay điền trong bộ luyện mặc định là luyện đúng mẫu
/// đang học; lý do sai thiếu thì lấy lời phản hồi của chính bài đó.
fn fill_intent(p: &mut Payload) {
    use crate::content::exercise::Intent;
    match p {
        Payload::Choice(c) => {
            c.assessment_intent.get_or_insert(Intent::TargetPattern);
        }
        Payload::Cloze(c) => {
            c.assessment_intent.get_or_insert(Intent::TargetPattern);
        }
        Payload::Correction(c) => {
            c.assessment_intent.get_or_insert(Intent::GrammarError);
            if c.error_reason_vi.trim().is_empty() {
                c.error_reason_vi = c.feedback_vi.clone();
            }
        }
        _ => {}
    }
}

/// Kiểm danh sách bài tập của một mẫu: từng bài đúng khuôn, tối thiểu [`MIN_EXERCISE_KINDS`] dạng
/// khác nhau. Một bài sai khuôn thì bỏ cả kết quả (không lưu nửa vời). Bài đúng khuôn mà cổng kiểm chất
/// lượng chặn (hai đáp án cùng đúng, câu không tự nhiên, hỏi lệch mẫu `pattern`) thì chỉ bỏ bài đó, giữ
/// các bài tốt; còn lại không đủ số bài hay số dạng thì mới bỏ cả kết quả để soạn lại.
pub fn validate_grammar_exercises(pattern: &str, value: Value) -> Result<Vec<Payload>, String> {
    let mut raw: RawExercises =
        serde_json::from_value(value).map_err(|e| format!("sai khuôn: {e}"))?;
    raw.exercises.iter_mut().for_each(fill_intent);
    if raw.exercises.len() < MIN_EXERCISES || raw.exercises.len() > MAX_EXERCISES {
        return Err(format!(
            "cần {MIN_EXERCISES}–{MAX_EXERCISES} bài, có {}",
            raw.exercises.len()
        ));
    }
    let mut kinds = HashSet::new();
    let mut good = Vec::new();
    let mut blocked = Vec::new();
    for (i, p) in raw.exercises.into_iter().enumerate() {
        exercise::validate_payload(&p).map_err(|e| format!("bài {}: {e}", i + 1))?;
        // Content Quality Gate (tầng ngữ nghĩa bằng code): bài chỉ nhận một đáp án thì không được có
        // hai đáp án cùng đúng; bài sửa câu sai phải có lỗi thật; chỗ trống phải hỏi đúng mẫu.
        if let Some(why) = super::knowledge_check::ambiguous_exercise(&p)
            .or_else(|| super::exercise_gate::off_target(pattern, &p))
        {
            blocked.push(format!("bài {}: {why}", i + 1));
            continue;
        }
        if p.kind() == "correction" && p.error_reason_vi().trim().is_empty() {
            return Err(format!(
                "bài {}: bài sửa câu sai thiếu error_reason_vi",
                i + 1
            ));
        }
        kinds.insert(p.kind());
        good.push(p);
    }
    if !blocked.is_empty() && (good.len() < MIN_EXERCISES || kinds.len() < MIN_EXERCISE_KINDS) {
        return Err(blocked.join("; "));
    }
    if kinds.len() < MIN_EXERCISE_KINDS {
        return Err(format!(
            "cần ít nhất {MIN_EXERCISE_KINDS} dạng bài khác nhau, có {}",
            kinds.len()
        ));
    }
    Ok(good)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawMistake {
    category: String,
    cause_vi: String,
    confused_pattern_id: Option<i64>,
}

/// Phân tích lỗi đã kiểm.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MistakeResult {
    pub category: String,
    pub cause_vi: String,
    pub confused_pattern_id: Option<i64>,
}

/// Chữ nằm ngoài ngoặc kép “…”.
fn outside_quotes(text: &str) -> String {
    let mut depth = 0;
    text.chars()
        .filter(|c| match c {
            '“' => {
                depth += 1;
                false
            }
            '”' => {
                depth = 0;
                false
            }
            _ => depth == 0,
        })
        .collect()
}

pub fn validate_mistake(input: &MistakeInput, value: Value) -> Result<MistakeResult, String> {
    let raw: RawMistake = serde_json::from_value(value).map_err(|e| format!("sai khuôn: {e}"))?;
    if !crate::assessment::is_category(&raw.category) {
        return Err(format!(
            "nhóm lỗi “{}” không có trong danh sách cố định",
            raw.category
        ));
    }
    let cause = raw.cause_vi.trim().to_string();
    if cause.is_empty() {
        return Err("nguyên nhân rỗng".to_string());
    }
    if chars(&cause) > MAX_CAUSE_CHARS {
        return Err(format!("nguyên nhân dài quá {MAX_CAUSE_CHARS} ký tự"));
    }
    // Nghĩa trích trong ngoặc kép (友だち “bạn”) không phải lời xưng hô.
    let spoken = outside_quotes(&cause);
    if super::coach_schema::uses_wrong_address(&spoken)
        || spoken.to_lowercase().contains("người học")
    {
        return Err("nguyên nhân gọi người học là “bạn” hay “người học”: phải gọi “sếp”".into());
    }
    let confusable = raw.category == crate::assessment::CATEGORY_CONFUSABLE;
    match (confusable, raw.confused_pattern_id) {
        (true, None) => {
            return Err(
                "nhóm “nhầm hai mẫu” phải kèm mẫu bị nhầm (confused_pattern_id)".to_string(),
            )
        }
        (false, Some(_)) => {
            return Err("chỉ nhóm “nhầm hai mẫu” mới có confused_pattern_id".to_string())
        }
        (true, Some(id)) => {
            if id == input.item_id {
                return Err("mẫu bị nhầm không thể là chính mẫu đang hỏi".to_string());
            }
            if !input.candidates.iter().any(|c| c.id == id) {
                return Err(format!(
                    "mẫu bị nhầm {id} không nằm trong danh sách ứng viên"
                ));
            }
        }
        (false, None) => {}
    }
    Ok(MistakeResult {
        category: raw.category,
        cause_vi: cause,
        confused_pattern_id: raw.confused_pattern_id,
    })
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawContrastExercise {
    about_id: i64,
    exercise: Payload,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawContrast {
    explanation_vi: String,
    exercises: Vec<RawContrastExercise>,
}

/// Một bài đối chiếu đã kiểm: bài luyện mẫu `about_id` trong thế đối chiếu với mẫu còn lại.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContrastExercise {
    pub about_id: i64,
    pub exercise: Payload,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContrastResult {
    pub explanation_vi: String,
    pub exercises: Vec<ContrastExercise>,
}

pub fn validate_contrast(input: &ContrastInput, value: Value) -> Result<ContrastResult, String> {
    let raw: RawContrast = serde_json::from_value(value).map_err(|e| format!("sai khuôn: {e}"))?;
    let explanation_vi = check_explanation(&raw.explanation_vi, "giải thích đối chiếu")?;
    let n = raw.exercises.len();
    if !(MIN_CONTRAST_EXERCISES..=MAX_CONTRAST_EXERCISES).contains(&n) {
        return Err(format!(
            "cần {MIN_CONTRAST_EXERCISES}–{MAX_CONTRAST_EXERCISES} bài đối chiếu, có {n}"
        ));
    }
    let mut about = HashSet::new();
    let mut out = Vec::new();
    for (i, e) in raw.exercises.into_iter().enumerate() {
        if e.about_id != input.a.id && e.about_id != input.b.id {
            return Err(format!(
                "bài {}: about_id {} không phải một trong hai mẫu",
                i + 1,
                e.about_id
            ));
        }
        exercise::validate_payload(&e.exercise).map_err(|m| format!("bài {}: {m}", i + 1))?;
        if let Some(why) = super::knowledge_check::ambiguous_exercise(&e.exercise) {
            return Err(format!("bài {}: {why}", i + 1));
        }
        about.insert(e.about_id);
        out.push(ContrastExercise {
            about_id: e.about_id,
            exercise: e.exercise,
        });
    }
    if about.len() < 2 {
        return Err("bài đối chiếu phải có bài cho cả hai mẫu".to_string());
    }
    Ok(ContrastResult {
        explanation_vi,
        exercises: out,
    })
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawReexplain {
    explanation_alt_vi: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReexplainResult {
    pub explanation_alt_vi: String,
}

pub fn validate_reexplain(input: &ReexplainInput, value: Value) -> Result<ReexplainResult, String> {
    let raw: RawReexplain = serde_json::from_value(value).map_err(|e| format!("sai khuôn: {e}"))?;
    let alt = check_explanation(&raw.explanation_alt_vi, "cách giảng khác")?;
    if alt == input.explanation_vi.trim() {
        return Err("cách giảng khác trùng giải thích cũ".to_string());
    }
    Ok(ReexplainResult {
        explanation_alt_vi: alt,
    })
}

// ---------------------------------------------------------------------------------------------
// Mốc 4: tài liệu và đọc hiểu

/// Số từ tối đa AI được rút từ một đoạn.
pub const MAX_DOC_WORDS: usize = 80;
/// Số mẫu ngoài danh sách tối đa AI được báo trong một đoạn.
pub const MAX_DOC_UNLISTED: usize = 20;
/// Độ dài tối đa của chữ một từ hay một mẫu AI rút ra.
pub const MAX_DOC_TERM_CHARS: usize = 30;
/// Câu tài liệu dài hơn mức này không được gửi làm ngữ cảnh (và không làm câu ví dụ).
pub const MAX_DOC_SENTENCE_CHARS: usize = 200;
/// Số câu tài liệu tối đa gửi kèm khi soạn nội dung cho một mục.
pub const DOC_CONTEXT_SENTENCES: usize = 3;
pub const MIN_DOC_EXERCISES: usize = 2;
pub const MAX_DOC_EXERCISES: usize = 4;
pub const MAX_READING_TITLE_CHARS: usize = 60;
pub const MAX_READING_TRANSLATION_CHARS: usize = 1500;
/// Độ dài một câu của bài đọc (ký tự) và bản dịch của câu đó.
pub const MAX_READING_SENTENCE_CHARS: usize = 120;
pub const MAX_READING_SENTENCE_VI_CHARS: usize = 300;
/// Dạng từ điển của một từ để tra.
pub const MAX_READING_BASE_CHARS: usize = 20;
/// Cần ít nhất chừng này mục đang học mới soạn bài «từ mục đã học»; đoạn văn phải dùng đủ mọi mục
/// đã gửi.
pub const READING_MIN_ITEMS: usize = 3;

/// Đầu vào rút từ một đoạn tài liệu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocExtractInput {
    pub document_id: i64,
    pub chunk_id: i64,
    pub text: String,
    /// Mẫu ngữ pháp trong kho có thể xuất hiện trong đoạn (AI chỉ được chọn id trong danh sách này).
    pub grammar: Vec<Candidate>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDocWord {
    surface: String,
    written: String,
    reading: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDocExtract {
    words: Vec<RawDocWord>,
    grammar_ids: Vec<i64>,
    grammar_unlisted: Vec<String>,
}

/// Một từ AI rút được (dạng từ điển và cách đọc do AI đưa; app đối chiếu JMdict sau).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExtractedWord {
    /// Đúng như trong đoạn.
    pub surface: String,
    pub written: String,
    /// Cách đọc dạng từ điển (kana; katakana đã đổi sang hiragana).
    pub reading: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocExtractResult {
    pub words: Vec<ExtractedWord>,
    /// Từ bị loại vì `surface` không có nguyên văn trong đoạn.
    pub dropped: Vec<String>,
    pub grammar_ids: Vec<i64>,
    /// Mẫu AI thấy nhưng không có trong danh sách (chỉ để sếp biết, không thêm được).
    pub grammar_unlisted: Vec<String>,
}

fn is_reading_text(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| is_kana(c) || c == '・')
}

/// Kiểm kết quả `doc_extract` v1. Sai khuôn (thiếu hay thừa trường, cách đọc không phải kana, mẫu
/// ngoài danh sách ứng viên...) thì bỏ cả kết quả. Từ có `surface` không nằm nguyên văn trong đoạn
/// thì bị loại riêng (ghi vào `dropped`), các từ khác vẫn giữ.
pub fn validate_doc_extract(
    input: &DocExtractInput,
    value: Value,
) -> Result<DocExtractResult, String> {
    let raw: RawDocExtract =
        serde_json::from_value(value).map_err(|e| format!("sai khuôn doc_extract v1: {e}"))?;
    if raw.words.len() > MAX_DOC_WORDS {
        return Err(format!("quá {MAX_DOC_WORDS} từ trong một đoạn"));
    }
    let mut seen = HashSet::new();
    let mut words = Vec::new();
    let mut dropped = Vec::new();
    for (i, w) in raw.words.into_iter().enumerate() {
        let surface = w.surface.trim().to_string();
        let written = w.written.trim().to_string();
        let reading = sentence::to_hiragana(w.reading.trim());
        if surface.is_empty() || written.is_empty() {
            return Err(format!("từ {}: surface hoặc written rỗng", i + 1));
        }
        if chars(&surface) > MAX_DOC_TERM_CHARS || chars(&written) > MAX_DOC_TERM_CHARS {
            return Err(format!("từ {}: dài quá {MAX_DOC_TERM_CHARS} ký tự", i + 1));
        }
        if !is_reading_text(&reading) {
            return Err(format!(
                "từ “{written}”: cách đọc “{}” phải viết bằng kana",
                w.reading
            ));
        }
        if !input.text.contains(&surface) {
            dropped.push(surface);
            continue;
        }
        if seen.insert((written.clone(), reading.clone())) {
            words.push(ExtractedWord {
                surface,
                written,
                reading,
            });
        }
    }
    let allowed: HashSet<i64> = input.grammar.iter().map(|c| c.id).collect();
    let mut grammar_ids = Vec::new();
    for id in raw.grammar_ids {
        if !allowed.contains(&id) {
            return Err(format!("mẫu {id} không nằm trong danh sách mẫu gửi kèm"));
        }
        if !grammar_ids.contains(&id) {
            grammar_ids.push(id);
        }
    }
    if raw.grammar_unlisted.len() > MAX_DOC_UNLISTED {
        return Err(format!("quá {MAX_DOC_UNLISTED} mẫu ngoài danh sách"));
    }
    let listed: HashSet<&str> = input.grammar.iter().map(|c| c.pattern.as_str()).collect();
    let mut grammar_unlisted = Vec::new();
    for p in raw.grammar_unlisted {
        let p = p.trim().to_string();
        if p.is_empty() || chars(&p) > MAX_DOC_TERM_CHARS {
            return Err(format!(
                "mẫu ngoài danh sách rỗng hoặc dài quá {MAX_DOC_TERM_CHARS} ký tự"
            ));
        }
        if !listed.contains(p.as_str()) && !grammar_unlisted.contains(&p) {
            grammar_unlisted.push(p);
        }
    }
    Ok(DocExtractResult {
        words,
        dropped,
        grammar_ids,
        grammar_unlisted,
    })
}

/// Đầu vào soạn nội dung cho một mục lấy từ tài liệu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocItemInput {
    pub item_id: i64,
    pub document_id: i64,
    /// `word` hoặc `grammar`.
    pub kind: String,
    /// Từ: chữ viết và cách đọc; mẫu: chính mẫu (ở `written`), `reading` rỗng.
    pub written: String,
    pub reading: String,
    pub level: Option<i64>,
    pub meanings_en: Vec<String>,
    /// Âm Hán Việt đáng tin của chữ Hán trong từ (để kiểm như `word_enrich`; không soạn ở việc này).
    pub kanji: Vec<KanjiHint>,
    /// Câu nguyên văn trong tài liệu có chứa mục (tối đa [`DOC_CONTEXT_SENTENCES`]).
    pub sentences: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDocWordEnrich {
    meanings_vi: Vec<String>,
    examples: Vec<RawExample>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPlainExample {
    ja: String,
    #[serde(default)]
    reading: Option<String>,
    vi: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDocGrammarEnrich {
    meanings_vi: Vec<String>,
    examples: Vec<RawPlainExample>,
    exercises: Vec<Payload>,
}

/// Câu ví dụ không tách thành phần (ví dụ của mẫu ngữ pháp).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlainExample {
    pub ja: String,
    pub reading: Option<String>,
    pub vi: String,
}

/// Kết quả đã kiểm của `doc_item_enrich`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DocItemResult {
    Word {
        meanings_vi: Vec<String>,
        examples: Vec<ExampleSentence>,
    },
    Grammar {
        meanings_vi: Vec<String>,
        examples: Vec<PlainExample>,
        exercises: Vec<Payload>,
    },
}

fn has_verbatim(examples: &[String], sentences: &[String]) -> bool {
    examples
        .iter()
        .any(|e| sentences.iter().any(|s| s.trim() == e.trim()))
}

/// Kiểm kết quả `doc_item_enrich` v1: ít nhất một câu ví dụ phải đúng nguyên văn một câu của tài
/// liệu; với từ, câu ví dụ phải tách thành phần đúng như `word_enrich`; với mẫu, bài tập phải thuộc
/// 4 dạng cố định. Sai một chỗ thì bỏ cả kết quả.
pub fn validate_doc_item(input: &DocItemInput, value: Value) -> Result<DocItemResult, String> {
    if input.sentences.is_empty() {
        return Err("không có câu tài liệu nào để đối chiếu".to_string());
    }
    if input.kind == crate::content::KIND_GRAMMAR {
        let raw: RawDocGrammarEnrich = serde_json::from_value(value)
            .map_err(|e| format!("sai khuôn doc_item_enrich v1 (mẫu): {e}"))?;
        let meanings_vi = clean_list(
            raw.meanings_vi,
            "meanings_vi",
            MAX_GRAMMAR_MEANINGS,
            MAX_MEANING_CHARS,
        )?;
        if raw.examples.is_empty() || raw.examples.len() > MAX_EXAMPLES {
            return Err(format!("examples phải có 1–{MAX_EXAMPLES} câu"));
        }
        let core = crate::content::grammar::core_of(&input.written);
        let mut examples = Vec::new();
        for (i, ex) in raw.examples.into_iter().enumerate() {
            let ja = ex.ja.trim().to_string();
            let vi = ex.vi.trim().to_string();
            if ja.is_empty() || chars(&ja) > MAX_DOC_SENTENCE_CHARS {
                return Err(format!(
                    "câu ví dụ {} rỗng hoặc dài quá {MAX_DOC_SENTENCE_CHARS} ký tự",
                    i + 1
                ));
            }
            if vi.is_empty() || chars(&vi) > MAX_TRANSLATION_CHARS {
                return Err(format!(
                    "bản dịch câu {} rỗng hoặc dài quá {MAX_TRANSLATION_CHARS} ký tự",
                    i + 1
                ));
            }
            if !core.is_empty() && !ja.contains(&core) {
                return Err(format!("câu ví dụ {} không có mẫu “{core}”", i + 1));
            }
            examples.push(PlainExample {
                ja,
                reading: ex
                    .reading
                    .map(|r| r.trim().to_string())
                    .filter(|r| !r.is_empty()),
                vi,
            });
        }
        let texts: Vec<String> = examples.iter().map(|e| e.ja.clone()).collect();
        if !has_verbatim(&texts, &input.sentences) {
            return Err("không có câu ví dụ nào đúng nguyên văn câu trong tài liệu".to_string());
        }
        let n = raw.exercises.len();
        if !(MIN_DOC_EXERCISES..=MAX_DOC_EXERCISES).contains(&n) {
            return Err(format!(
                "cần {MIN_DOC_EXERCISES}–{MAX_DOC_EXERCISES} bài tập, có {n}"
            ));
        }
        for (i, p) in raw.exercises.iter().enumerate() {
            exercise::validate_payload(p).map_err(|e| format!("bài {}: {e}", i + 1))?;
            if let Some(why) = super::knowledge_check::ambiguous_exercise(p) {
                return Err(format!("bài {}: {why}", i + 1));
            }
        }
        return Ok(DocItemResult::Grammar {
            meanings_vi,
            examples,
            exercises: raw.exercises,
        });
    }
    let raw: RawDocWordEnrich = serde_json::from_value(value)
        .map_err(|e| format!("sai khuôn doc_item_enrich v1 (từ): {e}"))?;
    let meanings_vi = clean_list(
        raw.meanings_vi,
        "meanings_vi",
        MAX_MEANINGS_WORD,
        MAX_MEANING_CHARS,
    )?;
    if raw.examples.is_empty() || raw.examples.len() > MAX_EXAMPLES {
        return Err(format!("examples phải có 1–{MAX_EXAMPLES} câu"));
    }
    let word = WordInput {
        item_id: input.item_id,
        written: input.written.clone(),
        reading: input.reading.clone(),
        meanings_en: input.meanings_en.clone(),
        jlpt_level: input.level,
        kanji: input.kanji.clone(),
    };
    let mut examples = Vec::new();
    for (i, ex) in raw.examples.into_iter().enumerate() {
        examples.push(check_example(&word, ex, i + 1, MAX_DOC_SENTENCE_CHARS)?);
    }
    let texts: Vec<String> = examples.iter().map(|e| e.ja.clone()).collect();
    if !has_verbatim(&texts, &input.sentences) {
        return Err("không có câu ví dụ nào đúng nguyên văn câu trong tài liệu".to_string());
    }
    Ok(DocItemResult::Word {
        meanings_vi,
        examples,
    })
}

/// Một mục đã học gửi cho AI viết đoạn văn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadingItem {
    pub id: i64,
    /// `word` hoặc `grammar`.
    pub kind: String,
    /// Từ: chữ viết; mẫu: chính mẫu.
    pub text: String,
    pub reading: String,
    pub meaning: String,
}

/// Đầu vào soạn một bài đọc. `mode` = `learned` (AI viết đoạn từ `items`) hoặc `document` (đoạn
/// `excerpt` trích nguyên văn từ tài liệu, AI chỉ soạn câu hỏi).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadingInput {
    pub mode: String,
    pub level: Option<i64>,
    pub items: Vec<ReadingItem>,
    pub document_id: Option<i64>,
    pub excerpt: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawReading {
    title: String,
    #[serde(default)]
    passage: Option<String>,
    #[serde(default)]
    translation_vi: Option<String>,
    sentences: Vec<RawReadingSentence>,
    questions: Vec<Payload>,
    evidence: Vec<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawReadingSentence {
    ja: String,
    vi: String,
    #[serde(default)]
    words: Vec<RawReadingWord>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawReadingWord {
    surface: String,
    base: String,
    reading: String,
}

/// Bài đọc đã kiểm.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadingResult {
    pub title: String,
    /// Đoạn văn lưu: AI viết (`learned`) hoặc đúng đoạn trích (`document`).
    pub passage: String,
    pub translation_vi: String,
    pub questions: Vec<exercise::ChoicePayload>,
    /// Mục đã học có mặt trong đoạn văn.
    pub item_ids: Vec<i64>,
    /// Các câu của đoạn văn, ghép lại đúng đoạn văn (bỏ qua khoảng trắng).
    pub sentences: Vec<crate::content::reading::Sentence>,
    /// Câu dẫn chứng của từng câu hỏi (chỉ số trong `sentences`), cùng thứ tự với `questions`.
    pub evidence: Vec<usize>,
}

fn without_spaces(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Kiểm các câu của bài đọc: 1–[`MAX_SENTENCES`] câu không rỗng, có bản dịch. Từ để tra phải xuất
/// hiện đúng như viết trong câu, theo thứ tự, cách đọc chỉ gồm kana; từ sai khuôn bị bỏ (chỉ mất
/// furigana và tra từ ở chỗ đó), không bỏ cả bài.
fn check_reading_sentences(
    raw: Vec<RawReadingSentence>,
) -> Result<Vec<crate::content::reading::Sentence>, String> {
    use crate::content::reading::{Sentence, Word, MAX_SENTENCES, MAX_WORDS_PER_SENTENCE};
    if raw.is_empty() || raw.len() > MAX_SENTENCES {
        return Err(format!("cần 1–{MAX_SENTENCES} câu, có {}", raw.len()));
    }
    let mut out = Vec::new();
    for (i, s) in raw.into_iter().enumerate() {
        let n = i + 1;
        let ja = s.ja.trim().to_string();
        let vi = s.vi.trim().to_string();
        if ja.is_empty() || chars(&ja) > MAX_READING_SENTENCE_CHARS {
            return Err(format!(
                "câu {n} rỗng hoặc dài quá {MAX_READING_SENTENCE_CHARS} ký tự"
            ));
        }
        if vi.is_empty() || chars(&vi) > MAX_READING_SENTENCE_VI_CHARS {
            return Err(format!(
                "bản dịch câu {n} rỗng hoặc dài quá {MAX_READING_SENTENCE_VI_CHARS} ký tự"
            ));
        }
        let mut words = Vec::new();
        let mut pos = 0;
        for w in s.words {
            if words.len() >= MAX_WORDS_PER_SENTENCE {
                break;
            }
            let surface = w.surface.trim();
            let base = w.base.trim();
            let reading = w.reading.trim();
            if surface.is_empty() {
                continue;
            }
            let Some(at) = ja[pos..].find(surface) else {
                continue;
            };
            if base.is_empty()
                || chars(base) > MAX_READING_BASE_CHARS
                || reading.is_empty()
                || !reading.chars().all(|c| is_kana(c) || c == 'ー')
            {
                continue;
            }
            pos += at + surface.len();
            words.push(Word {
                surface: surface.to_string(),
                base: base.to_string(),
                reading: sentence::to_hiragana(reading),
            });
        }
        out.push(Sentence { ja, vi, words });
    }
    Ok(out)
}

/// Mục có mặt trong đoạn văn: đúng nguyên dạng như đã gửi (chữ viết, hoặc cách đọc từ 2 ký tự),
/// không đoán dạng chia; yêu cầu soạn bài ([`crate::ai::prompt::reading_passage`]) dặn AI cùng quy
/// tắc này. Mẫu thì phần lõi bỏ «〜».
pub fn item_appears(passage: &str, item: &ReadingItem) -> bool {
    if item.kind == crate::content::KIND_GRAMMAR {
        let core = crate::content::grammar::core_of(&item.text);
        return !core.is_empty() && passage.contains(&core);
    }
    (!item.text.is_empty() && passage.contains(&item.text))
        || (chars(&item.reading) >= 2 && passage.contains(&item.reading))
}

/// Kiểm kết quả `reading_passage` v2: 2–3 câu dạng `choice` đúng khuôn, câu hỏi không trùng, mỗi
/// câu hỏi có một câu dẫn chứng trong đoạn; đoạn văn trả theo từng câu (`sentences`) có bản dịch.
/// Bài `learned`: các câu ghép lại thành đoạn văn 150–400 ký tự chứa đủ mọi mục đã gửi (`passage`
/// nếu có thì phải trùng). Bài `document`: không được trả `passage`, các câu ghép lại phải đúng đoạn
/// trích (app giữ nguyên đoạn trích). Bản dịch cả đoạn không có thì ghép từ bản dịch từng câu.
pub fn validate_reading(input: &ReadingInput, value: Value) -> Result<ReadingResult, String> {
    use crate::content::reading::{
        MAX_PASSAGE_CHARS, MAX_QUESTIONS, MIN_PASSAGE_CHARS, MIN_QUESTIONS, SOURCE_DOCUMENT,
        SOURCE_LEARNED,
    };
    let raw: RawReading =
        serde_json::from_value(value).map_err(|e| format!("sai khuôn reading_passage v2: {e}"))?;
    let title = raw.title.trim().to_string();
    if title.is_empty() || chars(&title) > MAX_READING_TITLE_CHARS {
        return Err(format!(
            "tên bài rỗng hoặc dài quá {MAX_READING_TITLE_CHARS} ký tự"
        ));
    }
    let sentences = check_reading_sentences(raw.sentences)?;
    let joined: String = sentences.iter().map(|s| s.ja.as_str()).collect();
    let translation_vi = match raw.translation_vi.map(|t| t.trim().to_string()) {
        Some(t) if !t.is_empty() => t,
        _ => sentences
            .iter()
            .map(|s| s.vi.as_str())
            .collect::<Vec<_>>()
            .join(" "),
    };
    if chars(&translation_vi) > MAX_READING_TRANSLATION_CHARS {
        return Err(format!(
            "bản dịch dài quá {MAX_READING_TRANSLATION_CHARS} ký tự"
        ));
    }
    let (passage, item_ids) = match input.mode.as_str() {
        SOURCE_LEARNED => {
            let passage = match raw.passage.map(|p| p.trim().to_string()) {
                Some(p) if !p.is_empty() => {
                    if without_spaces(&p) != without_spaces(&joined) {
                        return Err("các câu ghép lại không đúng passage".to_string());
                    }
                    p
                }
                _ => joined.clone(),
            };
            let n = chars(&passage);
            if !(MIN_PASSAGE_CHARS..=MAX_PASSAGE_CHARS).contains(&n) {
                return Err(format!(
                    "đoạn văn cần {MIN_PASSAGE_CHARS}–{MAX_PASSAGE_CHARS} ký tự, có {n}"
                ));
            }
            let missing: Vec<&str> = input
                .items
                .iter()
                .filter(|it| !item_appears(&passage, it))
                .map(|it| it.text.as_str())
                .collect();
            if !missing.is_empty() {
                return Err(format!(
                    "đoạn văn thiếu {} trong {} mục đã gửi: {}",
                    missing.len(),
                    input.items.len(),
                    missing.join("、")
                ));
            }
            (passage, input.items.iter().map(|it| it.id).collect())
        }
        SOURCE_DOCUMENT => {
            if raw.passage.is_some() {
                return Err("bài trích từ tài liệu không được trả passage".to_string());
            }
            let excerpt = input
                .excerpt
                .clone()
                .ok_or_else(|| "đầu vào thiếu đoạn trích".to_string())?;
            if without_spaces(&excerpt) != without_spaces(&joined) {
                return Err(
                    "các câu ghép lại không đúng đoạn trích (phải chép nguyên văn từng câu)"
                        .to_string(),
                );
            }
            (excerpt, Vec::new())
        }
        other => return Err(format!("mode lạ: {other}")),
    };
    let n = raw.questions.len();
    if !(MIN_QUESTIONS..=MAX_QUESTIONS).contains(&n) {
        return Err(format!(
            "cần {MIN_QUESTIONS}–{MAX_QUESTIONS} câu hỏi, có {n}"
        ));
    }
    let mut stems = HashSet::new();
    let mut questions = Vec::new();
    for (i, q) in raw.questions.into_iter().enumerate() {
        exercise::validate_payload(&q).map_err(|e| format!("câu hỏi {}: {e}", i + 1))?;
        let Payload::Choice(c) = q else {
            return Err(format!("câu hỏi {} phải là dạng choice", i + 1));
        };
        if !stems.insert(c.stem.trim().to_lowercase()) {
            return Err(format!("câu hỏi {} trùng câu trước", i + 1));
        }
        questions.push(c);
    }
    if raw.evidence.len() != questions.len() {
        return Err(format!(
            "evidence cần đúng {} chỉ số câu (mỗi câu hỏi một), có {}",
            questions.len(),
            raw.evidence.len()
        ));
    }
    let mut evidence = Vec::new();
    for (i, e) in raw.evidence.into_iter().enumerate() {
        if e < 0 || e as usize >= sentences.len() {
            return Err(format!(
                "câu hỏi {}: câu dẫn chứng {e} không có trong {} câu (đếm từ 0)",
                i + 1,
                sentences.len()
            ));
        }
        evidence.push(e as usize);
    }
    Ok(ReadingResult {
        title,
        passage,
        translation_vi,
        questions,
        item_ids,
        sentences,
        evidence,
    })
}

// ---------------------------------------------------------------------------------------------
// Mốc 5: rà lộ trình hằng tuần

/// Số liệu một tuần gửi AI rà lộ trình (app tự tính từ lịch sử học thật).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanReviewInput {
    /// Thứ Hai của tuần được rà (YYYY-MM-DD).
    pub week_start: String,
    /// Phiên bản mục tiêu lúc xếp việc (không gửi AI; để biết đề xuất đã cũ khi mục tiêu đổi).
    #[serde(default)]
    pub goal_id: Option<i64>,
    pub goal: String,
    pub minutes_per_day: i64,
    pub skipped_skills: Vec<String>,
    /// Mục mới mỗi ngày theo kế hoạch.
    pub planned_new_per_day: i64,
    /// Trung bình phút học thật mỗi ngày trong 7 ngày.
    pub avg_minutes: f64,
    pub days_studied: i64,
    /// Số buổi 5 phút sếp chọn «học thêm 5 phút» / «xong hôm nay».
    pub quick_more: i64,
    pub quick_done: i64,
    pub new_items: i64,
    /// Tỉ lệ nhớ lại (phần trăm) của lượt ôn trong tuần.
    pub recall_percent: Option<i64>,
    /// Thẻ đang đến hạn lúc rà.
    pub due_backlog: i64,
    /// Nhóm lỗi nhiều nhất (tên, số lần).
    pub top_errors: Vec<(String, i64)>,
    pub eta: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPlanReview {
    summary_vi: String,
    minutes_per_day: i64,
    reason_vi: String,
}

/// Đề xuất đã kiểm.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanReviewProposal {
    pub summary_vi: String,
    pub minutes_per_day: i64,
    pub reason_vi: String,
}

pub const PLAN_REVIEW_SUMMARY_CHARS: (usize, usize) = (20, 600);
pub const PLAN_REVIEW_REASON_CHARS: (usize, usize) = (10, 400);

/// Kiểm kết quả `plan_review` v1: đúng ba trường; số phút 5–240 và không đổi quá gấp đôi hay quá một
/// nửa so với hiện tại (đề xuất chỉnh dần, sếp vẫn đổi tay được); chữ tiếng Việt đủ dài, không quá dài.
pub fn validate_plan_review(
    input: &PlanReviewInput,
    value: Value,
) -> Result<PlanReviewProposal, String> {
    let raw: RawPlanReview =
        serde_json::from_value(value).map_err(|e| format!("sai khuôn plan_review v1: {e}"))?;
    let summary = raw.summary_vi.trim().to_string();
    let reason = raw.reason_vi.trim().to_string();
    let (lo, hi) = PLAN_REVIEW_SUMMARY_CHARS;
    if !(lo..=hi).contains(&chars(&summary)) {
        return Err(format!("summary_vi cần {lo}–{hi} ký tự"));
    }
    let (lo, hi) = PLAN_REVIEW_REASON_CHARS;
    if !(lo..=hi).contains(&chars(&reason)) {
        return Err(format!("reason_vi cần {lo}–{hi} ký tự"));
    }
    let m = raw.minutes_per_day;
    if !(5..=240).contains(&m) {
        return Err("minutes_per_day phải từ 5 tới 240".into());
    }
    let cur = input.minutes_per_day.max(1);
    if m > cur * 2 || m * 2 < cur {
        return Err(format!(
            "minutes_per_day {m} đổi quá xa so với {cur} hiện tại (chỉ trong khoảng một nửa tới gấp đôi)"
        ));
    }
    Ok(PlanReviewProposal {
        summary_vi: summary,
        minutes_per_day: m,
        reason_vi: reason,
    })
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

    fn reading_item(id: i64, text: &str, reading: &str) -> ReadingItem {
        ReadingItem {
            id,
            kind: crate::content::KIND_WORD.into(),
            text: text.into(),
            reading: reading.into(),
            meaning: String::new(),
        }
    }

    #[test]
    fn reading_item_appears_only_in_the_form_sent() {
        let iku = reading_item(1, "行く", "いく");
        assert!(item_appears("明日、学校に行く。", &iku));
        assert!(
            !item_appears("学校に行って、友達に会いました。", &iku),
            "chỉ nhận nguyên dạng đã gửi"
        );
        let kaeru = reading_item(2, "帰る", "かえる");
        assert!(
            !item_appears("子どもを帰さない。", &kaeru),
            "帰す là động từ khác"
        );
        let taberu = reading_item(3, "食べる", "たべる");
        assert!(
            !item_appears("食事の時間です。", &taberu),
            "chỉ trùng chữ Hán 食"
        );
        assert!(
            item_appears("パンをたべる。", &taberu),
            "viết bằng cách đọc cũng tính"
        );
    }

    #[test]
    fn learned_reading_must_use_every_item_sent() {
        let items = vec![
            reading_item(1, "学生", "がくせい"),
            reading_item(2, "先生", "せんせい"),
            reading_item(3, "本", "ほん"),
            reading_item(4, "食べる", "たべる"),
            reading_item(5, "休む", "やすむ"),
        ];
        let input = ReadingInput {
            mode: crate::content::reading::SOURCE_LEARNED.into(),
            level: Some(5),
            items,
            document_id: None,
            excerpt: None,
        };
        let reply = |passage: &str| {
            json!({
                "title": "学生と先生",
                "sentences": reading_sentences(passage),
                "translation_vi": "Học sinh và thầy giáo.",
                "questions": [
                    {"type": "choice", "stem": "学生は何をしますか。", "hint_vi": "Học sinh làm gì?",
                     "correct": "本を読みます", "distractors": ["寝ます", "走ります", "泳ぎます"]},
                    {"type": "choice", "stem": "先生はどこにいますか。", "hint_vi": "Thầy ở đâu?",
                     "correct": "学校", "distractors": ["家", "駅", "店"]}
                ],
                "evidence": [0, 0]
            })
        };
        // Chỉ dùng 3/5 mục, và 食事 / 休日 chỉ trùng chữ Hán với 食べる / 休む: bị loại.
        let partial = "学生と先生は本を読みます。食事のあとは休日です。".repeat(8);
        let err = validate_reading(&input, reply(&partial)).unwrap_err();
        assert!(
            err.contains("thiếu 2 trong 5") && err.contains("食べる") && err.contains("休む"),
            "{err}"
        );
        // Dùng đủ cả năm mục, đúng nguyên dạng đã gửi: nhận, ghi đủ năm id.
        let full = "学生と先生は本を読む。ご飯を食べる。少し休む。".repeat(7);
        let ok = validate_reading(&input, reply(&full)).unwrap();
        assert_eq!(ok.item_ids, vec![1, 2, 3, 4, 5]);
    }

    /// Tách một đoạn văn mẫu thành câu theo «。» cho khuôn v2 (bản dịch giả).
    fn reading_sentences(passage: &str) -> Vec<Value> {
        passage
            .split_inclusive('。')
            .map(|ja| json!({"ja": ja, "vi": "câu"}))
            .collect()
    }

    fn doc_input(excerpt: &str) -> ReadingInput {
        ReadingInput {
            mode: crate::content::reading::SOURCE_DOCUMENT.into(),
            level: Some(5),
            items: vec![],
            document_id: Some(9),
            excerpt: Some(excerpt.into()),
        }
    }

    fn two_questions() -> Value {
        json!([
            {"type": "choice", "stem": "どこへ行きましたか。", "hint_vi": "Đi đâu?",
             "correct": "公園", "distractors": ["駅", "店", "家"]},
            {"type": "choice", "stem": "何を食べましたか。", "hint_vi": "Ăn gì?",
             "correct": "昼ご飯", "distractors": ["パン", "すし", "りんご"]}
        ])
    }

    #[test]
    fn reading_v2_keeps_sentences_words_and_evidence_and_drops_bad_words() {
        let excerpt = "日曜日は公園へ行きました。\n公園で昼ご飯を食べました。";
        let v = json!({
            "title": "日曜日",
            "sentences": [
                {"ja": "日曜日は公園へ行きました。", "vi": "Chủ nhật tôi đã đi công viên.",
                 "words": [
                    {"surface": "日曜日", "base": "日曜日", "reading": "にちようび"},
                    {"surface": "公園", "base": "公園", "reading": "コウエン"},
                    {"surface": "行きました", "base": "行く", "reading": "いきました"},
                    {"surface": "学校", "base": "学校", "reading": "がっこう"},
                    {"surface": "へ", "base": "へ", "reading": "he"}
                 ]},
                {"ja": "公園で昼ご飯を食べました。", "vi": "Tôi ăn trưa ở công viên."}
            ],
            "questions": two_questions(),
            "evidence": [0, 1]
        });
        let r = validate_reading(&doc_input(excerpt), v).unwrap();
        assert_eq!(r.passage, excerpt, "bài trích giữ nguyên đoạn trích");
        assert_eq!(r.sentences.len(), 2);
        let words: Vec<&str> = r.sentences[0]
            .words
            .iter()
            .map(|w| w.surface.as_str())
            .collect();
        // 学校 không có trong câu, «he» không phải kana: bị bỏ; katakana đổi sang hiragana.
        assert_eq!(words, ["日曜日", "公園", "行きました"]);
        assert_eq!(r.sentences[0].words[1].reading, "こうえん");
        assert_eq!(r.evidence, vec![0, 1]);
        assert_eq!(
            r.translation_vi, "Chủ nhật tôi đã đi công viên. Tôi ăn trưa ở công viên.",
            "không có bản dịch cả đoạn thì ghép từ từng câu"
        );
    }

    #[test]
    fn reading_v2_rejects_changed_excerpt_bad_evidence_and_v1_shape() {
        let excerpt = "日曜日は公園へ行きました。公園で昼ご飯を食べました。";
        let base = |sentences: Value, evidence: Value| {
            json!({"title": "日曜日", "sentences": sentences, "questions": two_questions(),
                   "evidence": evidence})
        };
        let good = json!([{"ja": "日曜日は公園へ行きました。", "vi": "a"},
                          {"ja": "公園で昼ご飯を食べました。", "vi": "b"}]);
        let changed = json!([{"ja": "日曜日は公園に行った。", "vi": "a"},
                             {"ja": "公園で昼ご飯を食べました。", "vi": "b"}]);
        let err = validate_reading(&doc_input(excerpt), base(changed, json!([0, 1]))).unwrap_err();
        assert!(err.contains("đoạn trích"), "{err}");
        let err =
            validate_reading(&doc_input(excerpt), base(good.clone(), json!([0]))).unwrap_err();
        assert!(err.contains("evidence"), "{err}");
        let err =
            validate_reading(&doc_input(excerpt), base(good.clone(), json!([0, 2]))).unwrap_err();
        assert!(err.contains("dẫn chứng"), "{err}");
        // Khuôn v1 (passage + translation_vi, không có sentences) không còn được nhận.
        let v1 = json!({"title": "日曜日", "translation_vi": "dịch", "questions": two_questions()});
        assert!(validate_reading(&doc_input(excerpt), v1).is_err());
        assert!(validate_reading(&doc_input(excerpt), base(good, json!([0, 1]))).is_ok());
    }

    #[test]
    fn mistake_cause_addresses_the_learner_properly() {
        let input = MistakeInput {
            mistake_id: 1,
            item_id: 1,
            item_kind: "word".into(),
            subject: "十日【とおか】".into(),
            level: Some(5),
            meaning: "ngày mồng mười".into(),
            exercise_type: "kana_input".into(),
            question: "Gõ cách đọc bằng kana của 十日".into(),
            expected: "とおか".into(),
            given: "とうか".into(),
            candidates: vec![],
        };
        let v =
            |t: &str| json!({"category": "reading", "cause_vi": t, "confused_pattern_id": null});
        for bad in ["Bạn đã gõ とうか.", "Người học gõ sai âm dài."] {
            assert!(validate_mistake(&input, v(bad)).is_err(), "{bad}");
        }
        for ok in [
            "Sếp viết âm dài bằng う; 十日 là cách đọc riêng, âm dài viết bằng お.",
            "Sếp nhầm với 友だち “bạn”.",
        ] {
            assert!(validate_mistake(&input, v(ok)).is_ok(), "{ok}");
        }
    }
}
