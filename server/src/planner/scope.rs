//! Knowledge-aware Content (nhanxet 14/12/2026, mục 2): nội dung nhận biết phạm vi kiến thức của sếp.
//!
//! Câu ví dụ, câu neo của kế hoạch dạy và đề bài được dùng từ sếp chưa học, nhưng có kiểm soát: code
//! tìm các từ đó (gọi là «từ hỗ trợ») và chú thích ngay cách đọc, nghĩa lấy từ kho. Không thêm thẻ ôn
//! cho từ hỗ trợ, không gọi AI.
//!
//! - Câu đã tách thành phần (`tokens` của câu ví dụ, mỗi thành phần khớp về id từ trong kho): dùng
//!   đúng id của thành phần nội dung, bắt được cả từ chỉ có kana.
//! - Câu chưa tách (câu neo của kế hoạch, đề bài ngữ pháp): đối chiếu chuỗi với từ có chữ Hán trong
//!   kho (cả thân của dạng đã chia), chọn đoạn phủ nhiều chữ Hán trước. Từ viết bằng kana (あした của
//!   明日, スーパー) được đối chiếu theo cách đọc, nhưng chỉ khi đứng riêng như một từ: katakana trọn cả
//!   cụm; hiragana thì đứng đầu câu hay sau dấu câu, theo sau là chữ khác loại hay một trợ từ. Cách
//!   đọc trùng nhiều từ chưa học (はし: 橋, 箸) thì bỏ qua, không đoán.
//! - Chữ Hán hay cụm katakana không khớp từ nào trong kho (từ ngoài danh sách JLPT: 母, スーパー):
//!   tra JMdict, chú thích cách đọc và nghĩa tiếng Anh (nguồn `jmdict`); JMdict cũng không có thì
//!   vẫn báo chữ, không có nghĩa.
//!
//! «Đã biết» là mục đã có thẻ ôn hoặc có trạng thái học (kể cả «đã biết từ trước»), trừ mục đã bỏ.

use std::collections::HashSet;

use anyhow::Result;
use rusqlite::Connection;

use crate::content::sentence::{StoredToken, SupportWord};
use crate::content::{self, Sourced, LANG_JA};
use crate::{memory, profile};

/// Số từ hỗ trợ tối đa của một câu ngắn (≤ [`SHORT_SENTENCE`] ký tự) và của câu dài hơn. Là quy tắc
/// thiết kế ban đầu để thử nghiệm (nhanxet 14/12/2026), không phải ngưỡng khoa học.
pub const MAX_SUPPORT_SHORT: usize = 1;
pub const MAX_SUPPORT_LONG: usize = 2;
/// Độ dài (ký tự) của một câu ngắn.
pub const SHORT_SENTENCE: usize = 20;

/// Giới hạn từ hỗ trợ của câu `text`.
pub fn support_limit(text: &str) -> usize {
    if text.chars().count() <= SHORT_SENTENCE {
        MAX_SUPPORT_SHORT
    } else {
        MAX_SUPPORT_LONG
    }
}

/// Phạm vi kiến thức của sếp lúc này.
#[derive(Debug, Clone, Default)]
pub struct Scope {
    known: HashSet<i64>,
}

impl Scope {
    pub fn load(conn: &Connection) -> Result<Self> {
        let mut known = memory::items_with_cards(conn)?;
        known.extend(profile::known_or_learning_items(conn)?);
        let dropped = profile::dropped_items(conn)?;
        known.retain(|id| !dropped.contains(id));
        Ok(Self { known })
    }

    pub fn from_known(known: impl IntoIterator<Item = i64>) -> Self {
        Self {
            known: known.into_iter().collect(),
        }
    }

    pub fn knows(&self, id: i64) -> bool {
        self.known.contains(&id)
    }
}

/// Nguồn của nghĩa lấy từ JMdict cho từ ngoài kho (giao diện ghi «ngoài danh sách học»).
pub const ORIGIN_JMDICT: &str = "jmdict";

/// Trợ từ thường đứng ngay sau một từ: ranh giới phải của từ viết bằng hiragana.
const PARTICLES: &[char] = &[
    'は', 'が', 'を', 'に', 'へ', 'で', 'と', 'も', 'の', 'や', 'か', 'ね', 'よ',
];

fn is_hira(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{3096}')
}

fn is_kata(c: char) -> bool {
    matches!(c, '\u{30A1}'..='\u{30FA}' | 'ー')
}

/// Đoạn kana `chars[start..end]` đứng riêng như một từ (xem đầu module).
fn kana_bounded(chars: &[char], start: usize, end: usize) -> bool {
    let left = start.checked_sub(1).map(|i| chars[i]);
    let right = chars.get(end).copied();
    let span = &chars[start..end];
    if span.iter().all(|c| is_kata(*c)) {
        return !left.is_some_and(is_kata) && !right.is_some_and(is_kata);
    }
    if !span.iter().all(|c| is_hira(*c)) {
        return false;
    }
    let left_ok = left.is_none_or(|c| !content::kanji_reading::is_kana(c) && !content::is_kanji(c));
    let right_ok = right.is_none_or(|c| !is_hira(c) || PARTICLES.contains(&c));
    left_ok && right_ok
}

/// Từ hỗ trợ ngoài kho, chú thích bằng JMdict (`None` khi JMdict không có `written`).
fn dict_word(conn: &Connection, written: &str, surface: &str) -> Result<Option<SupportWord>> {
    let Some((form, gloss)) = content::dictionary::gloss_by_written(conn, written)? else {
        return Ok(None);
    };
    Ok(Some(SupportWord {
        surface: surface.to_string(),
        item_id: None,
        written: form.written,
        reading: form.reading,
        meaning: (!gloss.is_empty()).then(|| Sourced {
            value: gloss,
            origin: ORIGIN_JMDICT.to_string(),
        }),
    }))
}

fn bare_word(surface: &str) -> SupportWord {
    SupportWord {
        surface: surface.to_string(),
        item_id: None,
        written: surface.to_string(),
        reading: String::new(),
        meaning: None,
    }
}

fn support_of(conn: &Connection, id: i64, surface: &str) -> Result<SupportWord> {
    let key = content::item_key(conn, id)?.unwrap_or_else(|| surface.to_string());
    let (written, reading) = content::split_word_key(&key);
    Ok(SupportWord {
        surface: surface.to_string(),
        item_id: Some(id),
        written,
        reading,
        meaning: content::word_gloss(conn, id)?,
    })
}

/// Từ hỗ trợ của câu đã tách thành phần: thành phần nội dung khớp một từ sếp chưa học (không phải
/// mục `targets`), hoặc không khớp từ nào trong kho. Mỗi từ một lần, theo thứ tự trong câu.
pub fn in_tokens(
    conn: &Connection,
    scope: &Scope,
    tokens: &[StoredToken],
    targets: &[i64],
) -> Result<Vec<SupportWord>> {
    let mut out: Vec<SupportWord> = Vec::new();
    for t in tokens.iter().filter(|t| t.content) {
        let w = match t.item_id {
            Some(id) if scope.knows(id) || targets.contains(&id) => continue,
            Some(id) => support_of(conn, id, &t.surface)?,
            None => {
                // Thành phần hiragana không khớp kho (trợ từ, đại từ chỉ định…): bỏ qua. Chữ Hán
                // hay katakana ngoài kho: tra JMdict.
                let has_kanji = t.surface.chars().any(content::is_kanji);
                if !has_kanji && !t.surface.chars().all(is_kata) {
                    continue;
                }
                match dict_word(conn, &t.base, &t.surface)? {
                    Some(w) => w,
                    None if has_kanji => SupportWord {
                        written: t.base.clone(),
                        reading: content::sentence::to_hiragana(&t.reading),
                        ..bare_word(&t.surface)
                    },
                    None => continue,
                }
            }
        };
        if !out
            .iter()
            .any(|o| o.written == w.written && o.item_id == w.item_id)
        {
            out.push(w);
        }
    }
    Ok(out)
}

/// Từ hỗ trợ của một câu chưa tách thành phần (xem đầu module): đoạn chữ Hán khớp một từ sếp chưa học
/// (không phải mục `targets`), hoặc không khớp từ nào trong kho. Theo thứ tự trong câu.
pub fn in_text(
    conn: &Connection,
    scope: &Scope,
    text: &str,
    targets: &[i64],
) -> Result<Vec<SupportWord>> {
    let chars: Vec<char> = text.chars().collect();
    let mut cands = content::words_in_text(conn, LANG_JA, text)?;
    let n_kanji = cands.len();
    cands.extend(content::kana_words_in_text(conn, LANG_JA, text)?);
    let knows = |id: i64| scope.knows(id) || targets.contains(&id);
    // Cách đọc trùng nhiều từ chưa học: không đoán (trừ khi một trong số đó đã biết).
    let ambiguous: HashSet<&str> = {
        let mut seen: std::collections::HashMap<&str, (HashSet<&str>, bool)> = Default::default();
        for c in &cands[n_kanji..] {
            let e = seen.entry(c.matched.as_str()).or_default();
            e.0.insert(c.written.as_str());
            e.1 |= knows(c.id);
        }
        seen.into_iter()
            .filter(|(_, (w, known))| w.len() > 1 && !known)
            .map(|(m, _)| m)
            .collect()
    };
    struct Span {
        start: usize,
        len: usize,
        cand: usize,
        kanji: usize,
        known: bool,
        full: bool,
    }
    let mut spans = Vec::new();
    for (i, c) in cands.iter().enumerate() {
        let m: Vec<char> = c.matched.chars().collect();
        if m.is_empty() || m.len() > chars.len() {
            continue;
        }
        let kana = i >= n_kanji;
        if kana && ambiguous.contains(c.matched.as_str()) {
            continue;
        }
        for start in 0..=chars.len() - m.len() {
            if chars[start..start + m.len()] == m[..]
                && (!kana || kana_bounded(&chars, start, start + m.len()))
            {
                spans.push(Span {
                    start,
                    len: m.len(),
                    kanji: m.iter().filter(|c| content::is_kanji(**c)).count(),
                    cand: i,
                    known: knows(c.id),
                    full: c.matched == c.written,
                });
            }
        }
    }
    // Đoạn phủ nhiều chữ Hán trước; cùng số chữ Hán thì từ đã biết trước (行きます: thân 行 của 行く
    // đã học thắng danh từ 行き), rồi đoạn dài, khớp nguyên chữ viết, cấp dễ. Thà bỏ sót một từ lạ
    // hơn chú thích sai một từ sếp đã biết.
    spans.sort_by(|a, b| {
        b.kanji
            .cmp(&a.kanji)
            .then(b.known.cmp(&a.known))
            .then(b.len.cmp(&a.len))
            .then(b.full.cmp(&a.full))
            .then(
                cands[b.cand]
                    .jlpt_level
                    .unwrap_or(0)
                    .cmp(&cands[a.cand].jlpt_level.unwrap_or(0)),
            )
            .then(a.start.cmp(&b.start))
    });
    let mut covered = vec![false; chars.len()];
    let mut found: Vec<(usize, SupportWord)> = Vec::new();
    for s in &spans {
        if covered[s.start..s.start + s.len].iter().any(|c| *c) {
            continue;
        }
        covered[s.start..s.start + s.len]
            .iter_mut()
            .for_each(|c| *c = true);
        if !s.known {
            let surface: String = chars[s.start..s.start + s.len].iter().collect();
            found.push((s.start, support_of(conn, cands[s.cand].id, &surface)?));
        }
    }
    // Chữ Hán (cả cụm liền nhau) hay cụm katakana không khớp từ nào trong kho: tra JMdict; không có
    // thì chữ Hán vẫn được báo, katakana thì bỏ qua.
    let mut i = 0;
    while i < chars.len() {
        let run_of: Option<fn(char) -> bool> = if covered[i] {
            None
        } else if content::is_kanji(chars[i]) {
            Some(content::is_kanji)
        } else if is_kata(chars[i]) && chars[i] != 'ー' {
            Some(is_kata)
        } else {
            None
        };
        let Some(same) = run_of else {
            i += 1;
            continue;
        };
        let start = i;
        while i < chars.len() && !covered[i] && same(chars[i]) {
            i += 1;
        }
        let run: String = chars[start..i].iter().collect();
        let kanji = content::is_kanji(chars[start]);
        if !kanji && i - start < 2 {
            continue;
        }
        match dict_word(conn, &run, &run)? {
            Some(w) => found.push((start, w)),
            None if kanji => found.push((start, bare_word(&run))),
            None => {}
        }
    }
    found.sort_by_key(|(start, _)| *start);
    let mut out: Vec<SupportWord> = Vec::new();
    for (_, w) in found {
        if !out
            .iter()
            .any(|o| o.written == w.written && o.item_id == w.item_id)
        {
            out.push(w);
        }
    }
    Ok(out)
}

/// Phần chữ Nhật của một bài để tìm từ hỗ trợ: câu hỏi, các phương án, các mảnh (sắp xếp đã xáo, sửa
/// câu sai) và các vế ghép cặp, nối bằng «、» để mỗi phần đứng riêng. `None` khi bài không có chữ Nhật.
/// Mảnh sắp xếp lấy theo thứ tự đã xáo nên danh sách từ hỗ trợ (theo vị trí) không lộ thứ tự đúng.
pub fn exercise_text(d: &content::exercise::PublicExercise) -> Option<String> {
    let japanese = |t: &&str| {
        t.chars()
            .any(|c| content::is_kanji(c) || content::kanji_reading::is_kana(c))
    };
    let parts: Vec<&str> = d
        .stem
        .iter()
        .map(String::as_str)
        .chain(d.options.iter().map(String::as_str))
        .chain(d.pieces.iter().map(|p| p.text.as_str()))
        .chain(d.lefts.iter().map(String::as_str))
        .chain(d.rights.iter().map(String::as_str))
        .filter(japanese)
        .collect();
    (!parts.is_empty()).then(|| parts.join("、"))
}

/// Từ hỗ trợ của một bài ngữ pháp, theo kỹ năng đang kiểm (nhanxet 14/12/2026 vòng sau, mục 1): hỗ trợ
/// kiến thức ngoài mục tiêu, không lộ kiến thức đang kiểm. Bài ngữ pháp kiểm mẫu chứ không kiểm từ, nên
/// từ chưa học trong câu hỏi, phương án, mảnh câu và vế ghép đều được chú thích (bài trợ từ に không
/// được sai chỉ vì chưa biết 部屋, 机). Riêng từ đứng một mình làm trọn một phương án hay một vế ghép
/// thì chính nó đang được kiểm (chọn từ, ghép từ với nghĩa): không chú thích. Mục của thẻ (`targets`)
/// không bao giờ được chú thích.
pub fn exercise_support(
    conn: &Connection,
    scope: &Scope,
    d: &content::exercise::PublicExercise,
    targets: &[i64],
) -> Result<Vec<SupportWord>> {
    let Some(text) = exercise_text(d) else {
        return Ok(Vec::new());
    };
    let tested: Vec<&str> = d
        .options
        .iter()
        .chain(d.lefts.iter())
        .chain(d.rights.iter())
        .map(|t| t.trim().trim_end_matches(['。', '.']))
        .collect();
    Ok(in_text(conn, scope, &text, targets)?
        .into_iter()
        .filter(|w| {
            !tested
                .iter()
                .any(|t| *t == w.surface.trim() || *t == w.written.as_str())
        })
        .collect())
}

/// Id của từ hỗ trợ trong kho mà nghĩa chú thích còn là tiếng Anh (cần việc dịch nhanh).
pub fn english_only(words: &[SupportWord]) -> Vec<i64> {
    words
        .iter()
        .filter(|w| w.meaning.as_ref().is_some_and(|m| m.origin == "en"))
        .filter_map(|w| w.item_id)
        .collect()
}

/// Điền từ hỗ trợ cho các câu ví dụ của một từ và đưa câu ít từ lạ lên trước (thứ tự cũ giữ nguyên
/// giữa các câu bằng nhau). Câu đầu là câu được hiện ở trang giới thiệu.
pub fn annotate_word(conn: &Connection, scope: &Scope, word: &mut content::WordView) -> Result<()> {
    let targets = [word.id];
    for ex in &mut word.examples {
        ex.support = if ex.tokens.is_empty() {
            in_text(conn, scope, &ex.text, &targets)?
        } else {
            in_tokens(conn, scope, &ex.tokens, &targets)?
        };
    }
    word.examples.sort_by_key(|ex| ex.support.len());
    Ok(())
}

/// Lời ghi lý do khi câu có nhiều từ hỗ trợ hơn giới hạn, hoặc `None` khi trong giới hạn.
pub fn over_limit(text: &str, support: &[SupportWord]) -> Option<String> {
    let limit = support_limit(text);
    if support.len() <= limit {
        return None;
    }
    let words: Vec<&str> = support.iter().map(|w| w.surface.as_str()).collect();
    Some(format!(
        "câu “{text}” có {} từ sếp chưa học ({}), quá giới hạn {limit} từ hỗ trợ",
        support.len(),
        words.join("、")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exercise_text_joins_every_japanese_part_including_the_choices() {
        use content::exercise::{PublicExercise, PublicPiece};
        let ex = PublicExercise {
            id: 1,
            kind: "matching",
            purpose: "practice".into(),
            hint_vi: "Ghép mỗi cụm từ với nghĩa phù hợp.".into(),
            stem: None,
            options: vec!["に".into(), "で".into()],
            pieces: vec![PublicPiece {
                index: 0,
                text: "いもうとは".into(),
            }],
            lefts: vec!["へやに".into(), "つくえの上に".into()],
            rights: vec!["trong phòng".into(), "trên bàn".into()],
            form_vi: None,
        };
        assert_eq!(
            exercise_text(&ex).as_deref(),
            Some("に、で、いもうとは、へやに、つくえの上に")
        );
        let vi_only = PublicExercise {
            options: Vec::new(),
            pieces: Vec::new(),
            lefts: Vec::new(),
            ..ex
        };
        assert_eq!(exercise_text(&vi_only), None);
    }

    #[test]
    fn short_sentences_allow_one_support_word_longer_ones_two() {
        assert_eq!(support_limit("週末、友達と出かけます。"), 1);
        assert_eq!(
            support_limit("週末は天気がよかったので、友達と公園へ出かけました。"),
            2
        );
        let w = |s: &str| SupportWord {
            surface: s.into(),
            item_id: None,
            written: s.into(),
            reading: String::new(),
            meaning: None,
        };
        assert!(over_limit("週末に出かけます。", &[w("週末")]).is_none());
        let why = over_limit("週末に公園へ出かけます。", &[w("週末"), w("公園")]).unwrap();
        assert!(why.contains("2 từ") && why.contains("週末、公園"), "{why}");
    }
}
