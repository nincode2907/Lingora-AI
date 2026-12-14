//! Câu ví dụ: mỗi câu là một đơn vị kiến thức riêng (`kind = 'sentence'`, khoá là chính câu đó).
//!
//! Câu nối với từ được minh hoạ bằng liên kết `example_of` (câu → từ) và với từng từ trong kho xuất
//! hiện trong câu bằng `word_in_sentence` (câu → từ, `position` là thứ tự thành phần). Thành phần
//! nội dung không khớp được với kho thì câu bị đánh dấu để sếp duyệt (trường `unmatched`).
//!
//! Nội dung câu do AI soạn (trường `origin = 'ai'`); app tự đối chiếu và dựng liên kết, AI không tự
//! ghi liên kết.

use std::collections::HashSet;

use anyhow::Result;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::{
    add_link_with_origin, fields_with_origin, item_id, links_to, set_ai_field, sourced_text,
    upsert_item, words_by_written, ItemSpec, Sourced, FIELD_HAN_VIET, FIELD_HAN_VIET_WARNING,
    FIELD_MEANINGS_VI, FIELD_TRANSLATION_VI, KIND_SENTENCE, KIND_WORD, LANG_JA, LINK_EXAMPLE_OF,
    LINK_WORD_IN_SENTENCE, ORIGIN_AI, ORIGIN_MANUAL,
};

/// Trường của câu: chính câu tiếng Nhật.
pub const FIELD_TEXT: &str = "text";
/// Trường của câu: cách đọc cả câu bằng kana (có thể trống).
pub const FIELD_READING: &str = "reading";
/// Trường của câu: các thành phần (mảng JSON [`StoredToken`]).
pub const FIELD_TOKENS: &str = "tokens";
/// Trường của câu: các thành phần nội dung không khớp được với kho (mảng JSON chuỗi).
pub const FIELD_UNMATCHED: &str = "unmatched";

/// Số câu ví dụ tối đa hiện cho mỗi từ.
pub const EXAMPLES_PER_WORD: usize = 3;

/// Một thành phần của câu, đã qua kiểm khuôn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SentenceToken {
    /// Đúng như trong câu (ghép các `surface` lại ra đúng câu gốc).
    pub surface: String,
    /// Dạng từ điển.
    pub base: String,
    /// Cách đọc của dạng từ điển, bằng kana (trống với dấu câu).
    pub reading: String,
    /// `true` cho từ nội dung (danh từ, động từ, tính từ, trạng từ...); `false` cho trợ từ, trợ
    /// động từ, dấu câu. Chỉ thành phần nội dung mới phải khớp với kho.
    pub content: bool,
}

/// Một câu ví dụ đã qua kiểm khuôn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExampleSentence {
    pub ja: String,
    pub reading: Option<String>,
    pub vi: String,
    pub tokens: Vec<SentenceToken>,
}

/// Nội dung AI soạn cho một từ, đã qua kiểm khuôn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WordAiContent {
    pub meanings_vi: Vec<String>,
    pub han_viet: Option<String>,
    pub han_viet_warning: Option<String>,
    pub examples: Vec<ExampleSentence>,
}

/// Thành phần lưu kèm câu: thêm id từ trong kho nếu khớp.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredToken {
    pub surface: String,
    pub base: String,
    pub reading: String,
    pub content: bool,
    pub item_id: Option<i64>,
}

/// Từ hỗ trợ trong một câu: từ sếp chưa học, không phải mục đang dạy (Knowledge-aware Content,
/// nhanxet 14/12/2026). Cách đọc và nghĩa lấy từ kho (dữ liệu gốc hoặc nghĩa đã lưu kèm nguồn), không
/// gọi AI. Không thêm thẻ ôn.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SupportWord {
    /// Như trong câu (dạng đã chia thì là phần khớp).
    pub surface: String,
    /// Id từ trong kho; `None` khi chữ không khớp được từ nào trong kho.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_id: Option<i64>,
    /// Dạng từ điển.
    pub written: String,
    pub reading: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meaning: Option<Sourced<String>>,
}

/// Một câu ví dụ như giao diện cần.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SentenceView {
    pub id: i64,
    pub text: String,
    pub reading: Option<String>,
    pub translation_vi: Option<Sourced<String>>,
    pub tokens: Vec<StoredToken>,
    /// Thành phần nội dung không khớp với kho; không rỗng thì câu cần sếp duyệt.
    pub unmatched: Vec<String>,
    /// Nguồn của nội dung câu (`ai`).
    pub origin: String,
    /// Từ hỗ trợ sếp chưa học (do `planner::scope` điền theo hồ sơ người học; rỗng khi chưa xét).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub support: Vec<SupportWord>,
}

/// Kết quả ghi nội dung AI cho một từ.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ApplyReport {
    /// Trường đã ghi.
    pub written: Vec<String>,
    /// Trường giữ nguyên vì sếp đã sửa tay (hoặc là dữ liệu gốc).
    pub kept: Vec<String>,
    /// Id các câu đã lưu.
    pub sentences: Vec<i64>,
    /// Thành phần không khớp kho, theo câu.
    pub unmatched: Vec<String>,
}

fn record(report: &mut ApplyReport, field: &str, written: bool) {
    if written {
        report.written.push(field.to_string());
    } else {
        report.kept.push(field.to_string());
    }
}

/// Đổi katakana sang hiragana (để so cách đọc).
pub fn to_hiragana(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{30A1}'..='\u{30F6}' => char::from_u32(c as u32 - 0x60).unwrap_or(c),
            _ => c,
        })
        .collect()
}

/// Thành phần là chính từ được minh hoạ: từ nội dung, dạng từ điển là chữ viết (hoặc dạng kana) của
/// từ, và cách đọc trùng cách đọc của từ (katakana tính như hiragana).
pub fn is_target_token(t: &SentenceToken, written: &str, reading: &str) -> bool {
    t.content
        && (t.base == written || t.base == reading)
        && to_hiragana(t.reading.trim()) == to_hiragana(reading)
}

/// Kiểm trước khi lưu: trong mỗi câu, thành phần là từ được minh hoạ phải đối chiếu ra đúng mục
/// `word_id` (hoặc chưa có trong kho, như dạng kana của từ có chữ Hán), không phải một mục khác.
/// Trả `Err` kèm lý do khi có câu không đạt.
pub fn check_example_targets(
    conn: &Connection,
    word_id: i64,
    examples: &[ExampleSentence],
) -> Result<std::result::Result<(), String>> {
    let Some(key) = super::item_key(conn, word_id)? else {
        return Ok(Err(format!("không còn từ {word_id}")));
    };
    let (written, reading) = super::split_word_key(&key);
    for (i, ex) in examples.iter().enumerate() {
        let mut found = false;
        for t in ex
            .tokens
            .iter()
            .filter(|t| is_target_token(t, &written, &reading))
        {
            match match_token(conn, t)? {
                Some(other) if other != word_id => {
                    return Ok(Err(format!(
                        "câu ví dụ {}: “{}【{}】” khớp với mục {other} trong kho, không phải từ “{written}【{reading}】”",
                        i + 1,
                        t.base,
                        t.reading
                    )));
                }
                _ => found = true,
            }
        }
        if !found {
            return Ok(Err(format!(
                "câu ví dụ {} không có thành phần nào là từ “{written}【{reading}】”",
                i + 1
            )));
        }
    }
    Ok(Ok(()))
}

/// Tìm từ trong kho cho một thành phần: ưu tiên đúng cặp chữ viết – cách đọc, rồi đúng chữ viết
/// (chỉ khi chữ viết đó chỉ ứng với một từ, hoặc khớp cách đọc), rồi từ chỉ có kana.
pub fn match_token(conn: &Connection, token: &SentenceToken) -> Result<Option<i64>> {
    let base = token.base.trim();
    if base.is_empty() {
        return Ok(None);
    }
    let reading = to_hiragana(token.reading.trim());
    let candidates = words_by_written(conn, LANG_JA, base)?;
    if let Some((id, _)) = candidates
        .iter()
        .find(|(_, r)| !reading.is_empty() && to_hiragana(r) == reading)
    {
        return Ok(Some(*id));
    }
    if candidates.len() == 1 && reading.is_empty() {
        return Ok(Some(candidates[0].0));
    }
    // Từ viết bằng kana trong kho có khoá «kana|kana».
    if !reading.is_empty() {
        let kana_key = format!("{reading}|{reading}");
        if let Some(id) = item_id(conn, LANG_JA, KIND_WORD, &kana_key)? {
            if to_hiragana(base) == reading {
                return Ok(Some(id));
            }
        }
    }
    Ok(None)
}

/// Lưu một câu (tạo mục mới hoặc dùng lại câu đã có) rồi nối với từ được minh hoạ và từng từ
/// trong câu. Thành phần là từ được minh hoạ (xem [`is_target_token`]) nối thẳng với `word_id`;
/// gọi [`check_example_targets`] trước để chắc nó không trỏ sang mục khác. Bản dịch sếp đã sửa tay
/// không bị ghi đè. Trả về (id câu, thành phần không khớp).
pub fn save_example(
    conn: &Connection,
    word_id: i64,
    position: i64,
    ex: &ExampleSentence,
    now: &str,
) -> Result<(i64, Vec<String>)> {
    let (written, reading) = super::item_key(conn, word_id)?
        .map(|k| super::split_word_key(&k))
        .unwrap_or_default();
    let id = upsert_item(
        conn,
        &ItemSpec {
            lang: LANG_JA,
            kind: KIND_SENTENCE,
            key: &ex.ja,
            jlpt_level: None,
            is_common: false,
            sort_rank: None,
            source_ref: None,
        },
        now,
    )?;
    // Câu dùng chung có thể đã được tách khác ở lần soạn trước: gỡ liên kết từ-trong-câu của AI cũ,
    // nối lại theo lần tách này (thành phần câu không sửa tay được).
    conn.execute(
        "DELETE FROM link WHERE from_id = ?1 AND kind = ?2 AND origin = 'ai'",
        rusqlite::params![id, LINK_WORD_IN_SENTENCE],
    )?;
    let mut stored = Vec::with_capacity(ex.tokens.len());
    let mut unmatched = Vec::new();
    for (i, t) in ex.tokens.iter().enumerate() {
        let matched = if is_target_token(t, &written, &reading) {
            Some(word_id)
        } else if t.content {
            match_token(conn, t)?
        } else {
            None
        };
        if t.content && matched.is_none() {
            unmatched.push(t.surface.clone());
        }
        if let Some(target) = matched {
            add_link_with_origin(
                conn,
                id,
                target,
                LINK_WORD_IN_SENTENCE,
                Some(i as i64),
                ORIGIN_AI,
                now,
            )?;
        }
        stored.push(StoredToken {
            surface: t.surface.clone(),
            base: t.base.clone(),
            reading: t.reading.clone(),
            content: t.content,
            item_id: matched,
        });
    }
    set_ai_field(conn, id, FIELD_TEXT, &ex.ja, now)?;
    if let Some(r) = &ex.reading {
        set_ai_field(conn, id, FIELD_READING, r, now)?;
    }
    set_ai_field(conn, id, FIELD_TRANSLATION_VI, &ex.vi, now)?;
    set_ai_field(
        conn,
        id,
        FIELD_TOKENS,
        &serde_json::to_string(&stored)?,
        now,
    )?;
    set_ai_field(
        conn,
        id,
        FIELD_UNMATCHED,
        &serde_json::to_string(&unmatched)?,
        now,
    )?;
    add_link_with_origin(
        conn,
        id,
        word_id,
        LINK_EXAMPLE_OF,
        Some(position),
        ORIGIN_AI,
        now,
    )?;
    Ok((id, unmatched))
}

/// Câu có trường sếp sửa tay thì giữ lại khi soạn lại.
fn has_manual_field(conn: &Connection, id: i64) -> Result<bool> {
    Ok(fields_with_origin(conn, id)?
        .values()
        .any(|(_, o)| o == ORIGIN_MANUAL))
}

/// Ghi nội dung AI soạn cho một từ. Trường sếp đã sửa tay giữ nguyên; câu ví dụ cũ do AI soạn
/// (chưa sửa tay) được gỡ khỏi từ và thay bằng câu mới; câu đã sửa tay được giữ.
pub fn apply_word_content(
    conn: &Connection,
    word_id: i64,
    content: &WordAiContent,
    now: &str,
) -> Result<ApplyReport> {
    let mut report = ApplyReport::default();
    // Nghĩa soạn theo ngữ cảnh tài liệu của sếp thắng nghĩa soạn chung.
    let written = if is_document_field(conn, word_id, FIELD_MEANINGS_VI)? {
        false
    } else {
        set_ai_field(
            conn,
            word_id,
            FIELD_MEANINGS_VI,
            &serde_json::to_string(&content.meanings_vi)?,
            now,
        )?
    };
    record(&mut report, FIELD_MEANINGS_VI, written);
    if let Some(hv) = &content.han_viet {
        let written = set_ai_field(conn, word_id, FIELD_HAN_VIET, hv, now)?;
        record(&mut report, FIELD_HAN_VIET, written);
    }
    // Không có cảnh báo thì ghi chữ rỗng (để soạn lại cũng gỡ được cảnh báo cũ của AI).
    let warning = content.han_viet_warning.clone().unwrap_or_default();
    let written = set_ai_field(conn, word_id, FIELD_HAN_VIET_WARNING, &warning, now)?;
    record(&mut report, FIELD_HAN_VIET_WARNING, written);

    // Gỡ câu cũ do AI soạn (chưa sửa tay) khỏi từ này.
    for old in links_to(conn, word_id, LINK_EXAMPLE_OF)? {
        if has_manual_field(conn, old)? || is_document_field(conn, old, FIELD_TEXT)? {
            continue;
        }
        conn.execute(
            "DELETE FROM link WHERE from_id = ?1 AND to_id = ?2 AND kind = ?3 AND origin = 'ai'",
            rusqlite::params![old, word_id, LINK_EXAMPLE_OF],
        )?;
    }
    let mut seen = HashSet::new();
    for (i, ex) in content.examples.iter().enumerate() {
        if !seen.insert(ex.ja.clone()) {
            continue;
        }
        let (id, unmatched) = save_example(conn, word_id, i as i64, ex, now)?;
        report.sentences.push(id);
        report.unmatched.extend(unmatched);
    }
    Ok(report)
}

/// Nguồn của nội dung soạn theo tài liệu sếp nhập (cột `source` của `item_field`).
pub const SOURCE_DOCUMENT: &str = "document";

/// Trường đang là bản AI soạn theo tài liệu (việc soạn chung của mục không ghi đè, không gỡ).
pub fn is_document_field(conn: &Connection, item_id: i64, field: &str) -> Result<bool> {
    Ok(super::field_source(conn, item_id, field)?.as_deref() == Some(SOURCE_DOCUMENT))
}

/// Đánh dấu câu ví dụ là câu soạn theo tài liệu (chữ câu chưa sửa tay thì đổi nguồn sang `document`).
pub fn mark_document_sentence(conn: &Connection, sentence_id: i64, now: &str) -> Result<()> {
    conn.execute(
        "UPDATE item_field SET source = ?3, updated_at = ?4
         WHERE item_id = ?1 AND field = ?2 AND origin = 'ai'",
        rusqlite::params![sentence_id, FIELD_TEXT, SOURCE_DOCUMENT, now],
    )?;
    Ok(())
}

/// Lưu một câu ví dụ không tách thành phần (dùng cho mẫu ngữ pháp) và nối `example_of` với
/// `item_id`. Câu đánh dấu nguồn `document`; bản dịch sếp đã sửa tay không bị ghi đè. Trả id câu.
pub fn save_plain_example(
    conn: &Connection,
    item_id: i64,
    position: i64,
    ja: &str,
    reading: Option<&str>,
    vi: &str,
    now: &str,
) -> Result<i64> {
    let id = upsert_item(
        conn,
        &ItemSpec {
            lang: LANG_JA,
            kind: KIND_SENTENCE,
            key: ja,
            jlpt_level: None,
            is_common: false,
            sort_rank: None,
            source_ref: None,
        },
        now,
    )?;
    super::set_ai_field_from(conn, id, FIELD_TEXT, ja, SOURCE_DOCUMENT, now)?;
    if let Some(r) = reading {
        set_ai_field(conn, id, FIELD_READING, r, now)?;
    }
    set_ai_field(conn, id, FIELD_TRANSLATION_VI, vi, now)?;
    add_link_with_origin(
        conn,
        id,
        item_id,
        LINK_EXAMPLE_OF,
        Some(position),
        ORIGIN_AI,
        now,
    )?;
    Ok(id)
}

/// Câu ví dụ của một từ, theo thứ tự.
pub fn examples_of(conn: &Connection, word_id: i64) -> Result<Vec<SentenceView>> {
    let mut out = Vec::new();
    for id in links_to(conn, word_id, LINK_EXAMPLE_OF)?
        .into_iter()
        .take(EXAMPLES_PER_WORD)
    {
        if let Some(v) = sentence_view(conn, id)? {
            out.push(v);
        }
    }
    Ok(out)
}

pub fn sentence_view(conn: &Connection, id: i64) -> Result<Option<SentenceView>> {
    let Some(key) = super::item_key(conn, id)? else {
        return Ok(None);
    };
    let fo = fields_with_origin(conn, id)?;
    let text = fo.get(FIELD_TEXT).map(|(v, _)| v.clone()).unwrap_or(key);
    let tokens: Vec<StoredToken> = fo
        .get(FIELD_TOKENS)
        .and_then(|(v, _)| serde_json::from_str(v).ok())
        .unwrap_or_default();
    let unmatched: Vec<String> = fo
        .get(FIELD_UNMATCHED)
        .and_then(|(v, _)| serde_json::from_str(v).ok())
        .unwrap_or_default();
    let origin = fo
        .get(FIELD_TEXT)
        .map(|(_, o)| o.clone())
        .unwrap_or_else(|| ORIGIN_AI.to_string());
    Ok(Some(SentenceView {
        id,
        text,
        reading: fo.get(FIELD_READING).map(|(v, _)| v.clone()),
        translation_vi: sourced_text(&fo, FIELD_TRANSLATION_VI),
        tokens,
        unmatched,
        origin,
        support: Vec::new(),
    }))
}

/// Âm Hán Việt cần kiểm cho từ: từng kanji trong chữ viết, kèm âm không do AI điền của chữ đó
/// (rỗng nếu kho chưa có chữ hoặc chữ chưa có âm).
pub fn han_viet_hints(conn: &Connection, written: &str) -> Result<Vec<(String, Vec<String>)>> {
    let mut out = Vec::new();
    for c in written.chars().filter(|c| super::is_kanji(*c)) {
        let ch = c.to_string();
        let hints = match item_id(conn, LANG_JA, super::KIND_KANJI, &ch)? {
            Some(id) => super::kanji_han_viet_trusted(conn, id)?,
            None => Vec::new(),
        };
        out.push((ch, hints));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn katakana_becomes_hiragana() {
        assert_eq!(to_hiragana("ガクセイ"), "がくせい");
        assert_eq!(to_hiragana("コーヒー"), "こーひー");
        assert_eq!(to_hiragana("がくせい"), "がくせい");
    }
}
