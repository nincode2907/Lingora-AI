//! «Điền từ vào câu» cho thẻ «nhìn nghĩa nhớ từ»: chỗ trống nằm trong câu ví dụ đã lưu của chính từ đó.
//! Code tự dựng và tự chấm, không gọi AI và không lưu thành bài riêng: cùng một thẻ và cùng số lượt ôn
//! thì luôn ra cùng một câu, nên lúc chấm và lúc xin gợi ý dựng lại được.
//!
//! Câu hỏi luôn hiện kèm bản dịch và nghĩa của từ, vì câu tiếng Nhật có chỗ trống thường nhận nhiều từ.
//! Từ có từ khác cùng nghĩa trong kho (あちら, あっち, あそこ) thì không hỏi dạng này: gõ từ kia cũng đúng mà
//! máy lại chấm sai.

use anyhow::Result;
use rusqlite::{params, Connection};

use crate::assessment;
use crate::content::exercise::BLANK;
use crate::content::sentence::{self, SentenceView, StoredToken};
use crate::content::{self, WordView};
use crate::memory::CardRow;

/// Phần còn lại của câu ngắn hơn chừng này chữ (không tính dấu câu) thì câu không gợi được gì
/// («＿＿です»).
const MIN_CONTEXT_CHARS: usize = 3;

/// Một câu điền từ đã dựng.
#[derive(Debug, Clone, PartialEq)]
pub struct WordCloze {
    pub sentence_id: i64,
    /// Câu có đúng một chỗ trống.
    pub stem: String,
    pub translation_vi: String,
    /// Chữ đúng như trong câu (động từ đã chia thì là phần trước ます).
    pub surface: String,
    pub surface_reading: String,
}

/// Cách đọc của chữ trong câu. Từ còn nguyên dạng từ điển thì là cách đọc của từ; động từ, tính từ đã chia
/// thì thay phần đuôi kana (会う・あう, 会い → あい). `None` khi không suy ra chắc chắn (一 trong 一つ).
fn surface_reading(written: &str, reading: &str, surface: &str) -> Option<String> {
    if surface == written || surface == reading {
        return Some(reading.to_string());
    }
    let (w, r): (Vec<char>, Vec<char>) = (written.chars().collect(), reading.chars().collect());
    let tail = w
        .iter()
        .rev()
        .zip(r.iter().rev())
        .take_while(|(a, b)| a == b && ('\u{3041}'..='\u{3096}').contains(*a))
        .count();
    if tail == 0 || tail >= w.len() {
        return None;
    }
    let head: String = w[..w.len() - tail].iter().collect();
    let rest = surface.strip_prefix(&head)?;
    if rest.is_empty() || !content::exercise::is_kana_text(rest) {
        return None;
    }
    let head_reading: String = r[..r.len() - tail].iter().collect();
    Some(format!("{head_reading}{rest}"))
}

fn from_sentence(word: &WordView, s: &SentenceView) -> Option<WordCloze> {
    let translation = s.translation_vi.as_ref()?.value.trim();
    let hits: Vec<&StoredToken> = s
        .tokens
        .iter()
        .filter(|t| t.item_id == Some(word.id))
        .collect();
    let [token] = hits.as_slice() else {
        return None;
    };
    // Chữ của từ hiện lần nữa trong câu (今年はいい年です) thì đề tự lộ đáp án.
    if translation.is_empty() || s.text.matches(token.surface.as_str()).count() != 1 {
        return None;
    }
    let surface_reading = surface_reading(&word.written, &word.reading, &token.surface)?;
    let stem = s.text.replacen(token.surface.as_str(), BLANK, 1);
    let context = stem
        .replace(BLANK, "")
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '。' | '、' | '！' | '？'))
        .count();
    (context >= MIN_CONTEXT_CHARS).then(|| WordCloze {
        sentence_id: s.id,
        stem,
        translation_vi: translation.to_string(),
        surface: token.surface.clone(),
        surface_reading,
    })
}

/// Trong kho có từ khác mang đúng một nghĩa tiếng Việt của từ này.
fn has_synonym(conn: &Connection, word: &WordView, meanings: &[String]) -> Result<bool> {
    let mut stmt = conn.prepare_cached(
        "SELECT EXISTS (
            SELECT 1 FROM item_field f JOIN knowledge_item k ON k.id = f.item_id
            WHERE f.field = ?1 AND k.kind = 'word' AND k.retired_at IS NULL AND k.id <> ?2
              AND instr(lower(f.value), lower(?3)) > 0)",
    )?;
    for m in meanings {
        // Nghĩa lưu là mảng JSON: so cả dấu nháy để «to» không khớp «to lớn».
        let quoted = serde_json::to_string(m.trim())?;
        if stmt.query_row(params![content::FIELD_MEANINGS_VI, word.id, quoted], |r| {
            r.get::<_, bool>(0)
        })? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Câu điền từ cho lượt này của thẻ, hoặc `None` (lượt này lật thẻ). Xen kẽ với thẻ lật: điền từ kiểm được
/// khách quan, còn lật thẻ kiểm nhớ từ khi không có câu đỡ.
pub fn for_card(conn: &Connection, card: &CardRow) -> Result<Option<WordCloze>> {
    if card.reps % 2 == 0 {
        return Ok(None);
    }
    let Some(word) = content::word_view(conn, card.item_id)? else {
        return Ok(None);
    };
    let Some(meanings) = word
        .meanings_vi
        .as_ref()
        .map(|m| &m.value)
        .filter(|m| !m.is_empty())
    else {
        return Ok(None);
    };
    let all: Vec<WordCloze> = sentence::examples_of(conn, word.id)?
        .iter()
        .filter_map(|s| from_sentence(&word, s))
        .collect();
    if all.is_empty() || has_synonym(conn, &word, meanings)? {
        return Ok(None);
    }
    let turn = usize::try_from(card.reps / 2).unwrap_or(0);
    Ok(Some(all[turn % all.len()].clone()))
}

/// Kết quả chấm một câu điền từ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Right,
    Wrong,
    /// Nhớ đúng từ nhưng chưa đúng dạng câu cần (gõ 会う vào «友だちに＿＿ます»). Không chấm, không ghi lượt:
    /// nhận là đúng thì câu ghép ra sai («あうます»), chấm sai thì oan vì bài kiểm nhớ từ. Nhắc gõ lại.
    WrongForm,
}

/// Chấm: nhận chữ viết hoặc cách đọc, đúng dạng đứng được trong câu. Thẻ tải từ lượt trước mà lượt này
/// không dựng được câu (`cloze` là `None`) thì so với dạng từ điển.
pub fn check(cloze: Option<&WordCloze>, word: &WordView, typed: &str) -> Verdict {
    let t = assessment::normalize_answer(typed);
    if t.is_empty() {
        return Verdict::Wrong;
    }
    let is = |a: &str| !a.is_empty() && t == assessment::normalize_answer(a);
    let dictionary = is(&word.written) || is(&word.reading);
    let Some(c) = cloze else {
        return if dictionary {
            Verdict::Right
        } else {
            Verdict::Wrong
        };
    };
    if is(&c.surface) || is(&c.surface_reading) {
        return Verdict::Right;
    }
    // Gõ cả phần đã có sẵn sau chỗ trống (会います vào «＿＿ます»).
    let after = c.stem.split(BLANK).nth(1).unwrap_or("");
    let repeats_tail = (1..=after.chars().count()).any(|n| {
        let tail: String = after.chars().take(n).collect();
        is(&format!("{}{tail}", c.surface)) || is(&format!("{}{tail}", c.surface_reading))
    });
    if dictionary || repeats_tail {
        Verdict::WrongForm
    } else {
        Verdict::Wrong
    }
}

/// Lời nhắc khi đúng từ mà chưa đúng dạng. Không nói đáp án.
pub const MSG_WRONG_FORM: &str =
    "Đúng từ rồi. Câu này cần dạng khác của từ: sếp gõ lại đúng phần nằm trong chỗ trống.";

/// Đáp án hiện lại sau khi trả lời: «会い (あい), từ 会う»; từ chỉ có kana thì không lặp cách đọc.
pub fn expected(cloze: Option<&WordCloze>, word: &WordView) -> String {
    let with_reading = |w: &str, r: &str| {
        if w == r {
            w.to_string()
        } else {
            format!("{w} ({r})")
        }
    };
    match cloze {
        Some(c) if c.surface != word.written && c.surface != word.reading => format!(
            "{}, từ {}",
            with_reading(&c.surface, &c.surface_reading),
            word.written
        ),
        _ => with_reading(&word.written, &word.reading),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_of_an_inflected_form_comes_from_the_dictionary_form() {
        let r = |w, rd, s| surface_reading(w, rd, s);
        assert_eq!(r("会う", "あう", "会い").as_deref(), Some("あい"));
        assert_eq!(r("見せる", "みせる", "見せ").as_deref(), Some("みせ"));
        assert_eq!(r("出る", "でる", "出ます").as_deref(), Some("でます"));
        assert_eq!(r("本", "ほん", "本").as_deref(), Some("ほん"));
        // 一つ không đọc là いちつ: từ không có đuôi kana thì chỉ nhận nguyên dạng.
        assert_eq!(r("一", "いち", "一つ"), None);
        assert_eq!(r("本", "ほん", "本屋"), None);
    }

    #[test]
    fn dictionary_form_is_not_accepted_where_the_sentence_needs_another_form() {
        let word = |w: &str, r: &str| WordView {
            written: w.into(),
            reading: r.into(),
            ..WordView::default()
        };
        let cloze = |stem: &str, s: &str, r: &str| WordCloze {
            sentence_id: 1,
            stem: stem.into(),
            translation_vi: String::new(),
            surface: s.into(),
            surface_reading: r.into(),
        };
        let au = word("会う", "あう");
        let c = cloze("友だちに＿＿ます。", "会い", "あい");
        for ok in ["会い", "あい", "アイ", " あい。"] {
            assert_eq!(check(Some(&c), &au, ok), Verdict::Right, "{ok}");
        }
        for form in ["会う", "あう", "会います", "あいます"] {
            assert_eq!(check(Some(&c), &au, form), Verdict::WrongForm, "{form}");
        }
        assert_eq!(check(Some(&c), &au, "かい"), Verdict::Wrong);
        assert_eq!(check(Some(&c), &au, ""), Verdict::Wrong);
        // Danh từ: dạng từ điển chính là dạng trong câu.
        let hon = word("本", "ほん");
        let c = cloze("＿＿を読みます。", "本", "ほん");
        assert_eq!(check(Some(&c), &hon, "ほん"), Verdict::Right);
        assert_eq!(check(None, &au, "会う"), Verdict::Right);
        assert_eq!(check(None, &au, "会い"), Verdict::Wrong);
    }
}
