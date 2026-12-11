//! Bài dò đầu vào (Mốc 5): khoảng [`TARGET_QUESTIONS`] câu chọn đáp án quanh mức sếp tự đánh giá.
//!
//! App dựng câu từ dữ liệu đã lưu, không gọi AI: từ hỏi nghĩa (tiếng Việt nếu có, không thì nghĩa
//! tiếng Anh của dữ liệu gốc; phương án nhiễu là nghĩa đầu của từ khác cùng ngôn ngữ), mẫu ngữ pháp
//! dùng bài «chọn đáp án» đã lưu. Kho không đủ câu thì bài dò ngắn hơn và ghi rõ vì sao, không lấp
//! bằng câu AI sinh tại chỗ.
//!
//! Chấm ngay khi nộp: câu đúng → mục thành «biết từ trước» (chỉ mục chưa học); câu sai hoặc «Không
//! biết» → lỗ hổng (`profile::goal::gaps`). Lượt trả lời chỉ thêm.
//!
//! Bảng: `placement_test`, `placement_answer`. Dựng câu (`question_for`) dùng chung với câu dò của
//! `planner::probe`.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::content::{self, exercise, KIND_GRAMMAR, KIND_KANJI, KIND_WORD, LANG_JA};
use crate::{db, profile};

/// Số câu dự kiến của bài dò.
pub const TARGET_QUESTIONS: usize = 20;
/// Tỉ lệ câu ngữ pháp tối đa (khi kho có bài «chọn đáp án» của mẫu).
pub const GRAMMAR_SHARE: f64 = 0.3;
/// Số phương án mỗi câu.
pub const OPTIONS: usize = 4;
/// Một cấp đúng từ tỉ lệ này (và đủ [`SUGGEST_MIN_QUESTIONS`] câu) thì gợi ý đánh dấu hàng loạt.
pub const SUGGEST_PERCENT: i64 = 90;
pub const SUGGEST_MIN_QUESTIONS: i64 = 5;
/// Cấp dễ hơn mức tự đánh giá chỉ được hỏi ít câu (cấp lấy mẫu): đúng hết và có từ chừng này câu thì
/// cũng gợi ý đánh dấu hàng loạt.
pub const SAMPLE_MIN_QUESTIONS: i64 = 2;

/// Một câu chọn đáp án dựng từ dữ liệu đã lưu, kèm đáp án (không gửi giao diện).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Question {
    pub item_id: i64,
    /// `word`, `kanji` hoặc `grammar`.
    pub kind: String,
    pub level: Option<i64>,
    /// Đề: chữ viết của từ, chữ Hán, hoặc câu có chỗ trống của bài mẫu.
    pub prompt: String,
    /// Cách đọc hiện kèm (từ có chữ Hán).
    pub reading: Option<String>,
    /// Câu hỏi, ví dụ «Từ này nghĩa là gì?».
    pub ask: String,
    pub hint: Option<String>,
    pub options: Vec<String>,
    /// Phương án được chấm đúng (mọi nghĩa đã lưu của từ; đáp án của bài mẫu).
    pub accepted: Vec<String>,
    /// Đáp án hiện lại sau khi trả lời.
    pub expected: String,
}

/// Câu gửi giao diện: không có đáp án.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PublicQuestion {
    pub item_id: i64,
    pub kind: String,
    pub level: Option<i64>,
    pub prompt: String,
    pub reading: Option<String>,
    pub ask: String,
    pub hint: Option<String>,
    pub options: Vec<String>,
}

impl Question {
    pub fn public(&self) -> PublicQuestion {
        PublicQuestion {
            item_id: self.item_id,
            kind: self.kind.clone(),
            level: self.level,
            prompt: self.prompt.clone(),
            reading: self.reading.clone(),
            ask: self.ask.clone(),
            hint: self.hint.clone(),
            options: self.options.clone(),
        }
    }

    /// Phương án đã chọn có đúng không (bỏ khoảng trắng hai đầu, không phân biệt hoa thường).
    pub fn is_correct(&self, choice: Option<&str>) -> bool {
        let Some(c) = choice else { return false };
        let c = c.trim().to_lowercase();
        !c.is_empty() && self.accepted.iter().any(|a| a.trim().to_lowercase() == c)
    }
}

fn place(mut options: Vec<String>, correct: String, seed: i64) -> Vec<String> {
    let pos = usize::try_from(seed.rem_euclid(OPTIONS as i64)).unwrap_or(0);
    options.truncate(OPTIONS - 1);
    options.insert(pos.min(options.len()), correct);
    options
}

/// Dựng câu chọn đáp án cho một mục (từ, kanji, mẫu); `None` khi không đủ dữ liệu (thiếu nghĩa,
/// thiếu phương án nhiễu, mẫu chưa có bài «chọn đáp án»). Cùng `seed` cho cùng câu.
pub fn question_for(conn: &Connection, item_id: i64, seed: i64) -> Result<Option<Question>> {
    question_for_avoiding(conn, item_id, seed, &HashSet::new())
}

/// Như [`question_for`], tránh dùng lại làm phương án nhiễu những nghĩa trong `used` (đã chuẩn hoá
/// bằng [`content::norm_meaning`]; nghĩa đã hiện ở câu trước của cùng bài dò) khi còn lựa chọn khác.
pub fn question_for_avoiding(
    conn: &Connection,
    item_id: i64,
    seed: i64,
    used: &HashSet<String>,
) -> Result<Option<Question>> {
    match content::item_kind(conn, item_id)?.as_deref() {
        Some(KIND_WORD) => word_question(conn, item_id, seed, used),
        Some(KIND_KANJI) => kanji_question(conn, item_id, seed, used),
        Some(KIND_GRAMMAR) => grammar_question(conn, item_id, seed),
        _ => Ok(None),
    }
}

/// Số nghĩa tiếng Việt khác nhau tối thiểu (ở các mục cùng loại, cùng cấp nếu có cấp) để câu chọn
/// nghĩa dùng tiếng Việt. Ít hơn thì cả câu dùng nghĩa tiếng Anh của dữ liệu gốc: vài chục mục
/// có nghĩa tiếng Việt sẽ làm cùng vài phương án nhiễu lặp lại ở mọi câu.
pub const MIN_VI_POOL: usize = 12;

/// Nghĩa đúng và phương án nhiễu của một câu chọn nghĩa: **cả bốn phương án cùng một ngôn ngữ**
/// (đáp án tiếng Việt mà nhiễu tiếng Anh thì lộ đáp án). Dùng tiếng Việt chỉ khi mục có nghĩa tiếng
/// Việt và kho có đủ [`MIN_VI_POOL`] nghĩa tiếng Việt để làm nhiễu; không thì tiếng Anh. Lượt đầu
/// chỉ lấy nhiễu chưa hiện ở câu khác (`used`), lượt sau mới cho dùng lại.
#[allow(clippy::too_many_arguments)]
fn meaning_choices(
    conn: &Connection,
    kind: &str,
    id: i64,
    level: Option<i64>,
    vi: Option<&Vec<String>>,
    en: &[String],
    seed: i64,
    used: &HashSet<String>,
) -> Result<Option<(Vec<String>, Vec<String>)>> {
    let has_text = |l: &[String]| l.iter().any(|m| !m.trim().is_empty());
    let mut langs: Vec<(&[String], &str)> = Vec::new();
    if let Some(vi) = vi.filter(|m| has_text(m)) {
        if content::meaning_pool_has(
            conn,
            kind,
            content::FIELD_MEANINGS_VI,
            id,
            level,
            vi,
            MIN_VI_POOL,
        )? {
            langs.push((vi, content::FIELD_MEANINGS_VI));
        }
    }
    if has_text(en) {
        langs.push((en, "meanings_en"));
    }
    for reuse in [false, true] {
        for (meanings, field) in &langs {
            let distractors = content::meaning_distractors_avoiding(
                conn,
                kind,
                field,
                id,
                level,
                meanings,
                used,
                reuse,
                OPTIONS - 1,
                seed,
            )?;
            if distractors.len() == OPTIONS - 1 {
                return Ok(Some((meanings.to_vec(), distractors)));
            }
        }
    }
    Ok(None)
}

fn word_question(
    conn: &Connection,
    id: i64,
    seed: i64,
    used: &HashSet<String>,
) -> Result<Option<Question>> {
    let Some(w) = content::word_view(conn, id)? else {
        return Ok(None);
    };
    let Some((meanings, distractors)) = meaning_choices(
        conn,
        KIND_WORD,
        id,
        w.jlpt_level,
        w.meanings_vi.as_ref().map(|m| &m.value),
        &w.meanings,
        seed,
        used,
    )?
    else {
        return Ok(None);
    };
    let Some(first) = meanings.iter().find(|m| !m.trim().is_empty()).cloned() else {
        return Ok(None);
    };
    Ok(Some(Question {
        item_id: id,
        kind: KIND_WORD.into(),
        level: w.jlpt_level,
        reading: (w.has_kanji() && w.reading != w.written).then(|| w.reading.clone()),
        prompt: w.written.clone(),
        ask: "Từ này nghĩa là gì?".into(),
        hint: None,
        options: place(distractors, first, seed),
        expected: meanings.join("; "),
        accepted: meanings,
    }))
}

fn kanji_question(
    conn: &Connection,
    id: i64,
    seed: i64,
    used: &HashSet<String>,
) -> Result<Option<Question>> {
    let Some(k) = content::kanji_brief(conn, id)? else {
        return Ok(None);
    };
    let Some((meanings, distractors)) = meaning_choices(
        conn,
        KIND_KANJI,
        id,
        None,
        k.meanings_vi.as_ref().map(|m| &m.value),
        &k.meanings,
        seed,
        used,
    )?
    else {
        return Ok(None);
    };
    let Some(first) = meanings.iter().find(|m| !m.trim().is_empty()).cloned() else {
        return Ok(None);
    };
    Ok(Some(Question {
        item_id: id,
        kind: KIND_KANJI.into(),
        level: None,
        prompt: content::item_key(conn, id)?.unwrap_or_default(),
        reading: None,
        ask: "Chữ này nghĩa là gì?".into(),
        hint: None,
        options: place(distractors, first, seed),
        expected: meanings.join("; "),
        accepted: meanings,
    }))
}

fn grammar_question(conn: &Connection, id: i64, seed: i64) -> Result<Option<Question>> {
    let choices: Vec<exercise::ChoicePayload> = exercise::practice_exercises(conn, id)?
        .into_iter()
        .filter_map(|r| match r.payload {
            exercise::Payload::Choice(c) => Some(c),
            _ => None,
        })
        .collect();
    if choices.is_empty() {
        return Ok(None);
    }
    let c = &choices[usize::try_from(seed.rem_euclid(choices.len() as i64)).unwrap_or(0)];
    let level = content::jlpt_level_of(conn, id)?;
    Ok(Some(Question {
        item_id: id,
        kind: KIND_GRAMMAR.into(),
        level,
        prompt: c.stem.clone(),
        reading: None,
        ask: format!(
            "Chọn đáp án đúng (mẫu {})",
            content::item_key(conn, id)?.unwrap_or_default()
        ),
        hint: Some(c.hint_vi.clone()).filter(|h| !h.trim().is_empty()),
        options: place(c.distractors.clone(), c.correct.clone(), seed),
        accepted: vec![c.correct.clone()],
        expected: c.correct.clone(),
    }))
}

// ---------------------------------------------------------------------------------------------
// Bài dò

/// Số câu mỗi cấp quanh mức tự đánh giá `self_level` (`None`: mới bắt đầu → chỉ N5), dễ trước. Mức tự
/// đánh giá L nghĩa là «đã nắm khoảng N L»: hỏi cấp dễ hơn một bậc (kiểm nền), chính cấp đó (nhiều
/// nhất) và cấp khó hơn một bậc. Phạm vi lộ trình luôn gồm mọi cấp dễ hơn (tới N5), nên mỗi cấp dễ hơn
/// nữa cũng được hỏi vài câu (cấp lấy mẫu: 3 câu khi chỉ có một cấp, 2 câu khi nhiều cấp), lấy bớt
/// từ phần của cấp dễ hơn một bậc (giữ ít nhất 3 câu) rồi tới chính cấp L; tổng vẫn
/// [`TARGET_QUESTIONS`] câu. Nhờ đó cấp nào cũng có kết quả để gợi ý «đã biết cả cấp», thay vì
/// lộ trình đưa từ N5 cho người tự đánh giá N3.
pub fn level_plan(self_level: Option<i64>) -> Vec<(i64, usize)> {
    let Some(l) = self_level else {
        return vec![(5, TARGET_QUESTIONS)];
    };
    let easier = (l < 5).then_some(l + 1);
    let harder = (l > 1).then_some(l - 1);
    let mut plan = match (easier, harder) {
        (Some(e), Some(h)) => vec![(e, 5), (l, 8), (h, 7)],
        (None, Some(h)) => vec![(l, 12), (h, 8)],
        (Some(e), None) => vec![(e, 8), (l, 12)],
        (None, None) => vec![(l, TARGET_QUESTIONS)],
    };
    let sampled = sampled_levels(self_level);
    if sampled.is_empty() {
        return plan;
    }
    let per = if sampled.len() == 1 { 3 } else { 2 };
    let mut need = per * sampled.len();
    // plan[0] là cấp dễ hơn một bậc, plan[1] là chính cấp L.
    for (i, floor) in [(0usize, 3usize), (1, 3)] {
        let take = need.min(plan[i].1.saturating_sub(floor));
        plan[i].1 -= take;
        need -= take;
    }
    let mut out: Vec<(i64, usize)> = sampled.into_iter().map(|lv| (lv, per)).collect();
    out.extend(plan);
    out
}

/// Cấp dễ hơn cấp dễ nhất được hỏi kỹ (L+2 tới N5), dễ trước: chỉ hỏi vài câu (cấp lấy mẫu).
pub fn sampled_levels(self_level: Option<i64>) -> Vec<i64> {
    match self_level {
        Some(l) if l + 2 <= 5 => (l + 2..=5).rev().collect(),
        _ => Vec::new(),
    }
}

/// Chọn `n` phần tử rải đều trên danh sách đã xếp (đại diện cho cả cấp, không dồn ở đầu).
fn spread_pick<T: Clone>(list: &[T], n: usize) -> Vec<T> {
    if list.len() <= n {
        return list.to_vec();
    }
    (0..n)
        .map(|i| list[(i * list.len() + list.len() / (2 * n)) / n].clone())
        .collect()
}

/// Dựng danh sách câu: mỗi cấp lấy từ thông dụng chưa học rải đều theo thứ tự học, và tối đa
/// [`GRAMMAR_SHARE`] câu mẫu (mẫu chưa học có bài «chọn đáp án»). Trả câu và ghi chú khi thiếu câu.
pub fn build_questions(
    conn: &Connection,
    self_level: Option<i64>,
) -> Result<(Vec<Question>, Option<String>)> {
    let touched = profile::touched_items(conn)?;
    let items = content::leveled_items(conn, LANG_JA)?;
    let mut out: Vec<Question> = Vec::new();
    // Nghĩa đã hiện ở các câu trước của bài này: tránh lặp lại cùng vài phương án nhiễu.
    let mut used: HashSet<String> = HashSet::new();
    let mut short = Vec::new();
    for (level, want) in level_plan(self_level) {
        let fresh = |kind: &str| -> Vec<i64> {
            let mut v: Vec<&content::LeveledItem> = items
                .iter()
                .filter(|i| i.kind == kind && i.level == Some(level) && !touched.contains(&i.id))
                .collect();
            // Từ thông dụng trước (giữ thứ tự học trong mỗi nhóm).
            v.sort_by_key(|i| (!i.is_common, i.sort_rank.is_none(), i.sort_rank, i.id));
            v.into_iter().map(|i| i.id).collect()
        };
        let mut grammar_q = Vec::new();
        let grammar_want = ((want as f64) * GRAMMAR_SHARE).round() as usize;
        for id in fresh(KIND_GRAMMAR) {
            if grammar_q.len() >= grammar_want {
                break;
            }
            if let Some(q) = grammar_question(conn, id, id)? {
                grammar_q.push(q);
            }
        }
        let words_want = want - grammar_q.len();
        let words = fresh(KIND_WORD);
        // Rải đều, dư vài mục phòng khi một số từ không dựng được câu.
        let mut word_q = Vec::new();
        let mut tried: HashSet<i64> = HashSet::new();
        for id in spread_pick(&words, words_want)
            .into_iter()
            .chain(words.iter().copied())
        {
            if word_q.len() >= words_want {
                break;
            }
            if !tried.insert(id) {
                continue;
            }
            if let Some(q) = word_question(conn, id, id, &used)? {
                used.extend(q.options.iter().map(|o| content::norm_meaning(o)));
                word_q.push(q);
            }
        }
        let got = grammar_q.len() + word_q.len();
        if got < want {
            short.push(format!("N{level}: {got}/{want} câu"));
        }
        // Xen câu mẫu vào giữa các câu từ.
        let mut merged = Vec::with_capacity(got);
        let mut g = grammar_q.into_iter();
        for (i, q) in word_q.into_iter().enumerate() {
            merged.push(q);
            if i % 3 == 2 {
                if let Some(x) = g.next() {
                    merged.push(x);
                }
            }
        }
        merged.extend(g);
        out.extend(merged);
    }
    let note = (!short.is_empty()).then(|| {
        format!(
            "Bài dò ngắn hơn dự kiến ({}): kho chưa đủ mục chưa học có nghĩa và phương án nhiễu, hoặc mẫu chưa có bài “chọn đáp án” đã lưu. App không tự sinh câu tại chỗ.",
            short.join(", ")
        )
    });
    Ok((out, note))
}

/// Một bài dò vừa mở.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Started {
    pub test_id: i64,
    pub questions: Vec<PublicQuestion>,
    pub note: Option<String>,
}

/// Mở bài dò mới cho mục tiêu `goal_id` quanh mức `self_level`.
pub fn start(
    conn: &Connection,
    goal_id: Option<i64>,
    self_level: Option<i64>,
    now: DateTime<Utc>,
) -> Result<Started> {
    let (questions, note) = build_questions(conn, self_level)?;
    conn.execute(
        "INSERT INTO placement_test (goal_id, self_level, questions, note, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            goal_id,
            self_level,
            serde_json::to_string(&questions)?,
            note,
            db::ts(now)
        ],
    )?;
    Ok(Started {
        test_id: conn.last_insert_rowid(),
        questions: questions.iter().map(Question::public).collect(),
        note,
    })
}

/// Câu trả lời gửi lên khi nộp bài.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Answer {
    /// Thứ tự câu trong bài (từ 0).
    pub position: usize,
    /// Phương án đã chọn; `None` là «Không biết».
    #[serde(default)]
    pub choice: Option<String>,
    pub response_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LevelResult {
    pub level: Option<i64>,
    pub correct: i64,
    pub total: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AnswerResult {
    pub position: usize,
    pub item_id: i64,
    pub correct: bool,
    pub expected: String,
}

/// Kết quả bài dò.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Outcome {
    pub test_id: i64,
    pub correct: i64,
    pub total: i64,
    pub by_level: Vec<LevelResult>,
    /// Số mục vừa thành «biết từ trước».
    pub known_marked: usize,
    /// Số lỗ hổng (câu sai hoặc «Không biết»).
    pub gaps: usize,
    /// Cấp gần như đúng hết: gợi ý đánh dấu hàng loạt «đã biết».
    pub suggest_bulk_levels: Vec<i64>,
    pub answers: Vec<AnswerResult>,
}

/// Lỗi khi nộp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubmitError {
    NotFound,
    AlreadyFinished,
    Bad(String),
}

/// Nộp bài: chấm theo đáp án đã lưu, ghi lượt trả lời, câu đúng → «biết từ trước» (mục chưa học),
/// câu sai → lỗ hổng. Câu không gửi thì không tính. Chạy trong giao dịch của người gọi.
pub fn submit(
    conn: &Connection,
    test_id: i64,
    answers: &[Answer],
    now: DateTime<Utc>,
) -> Result<std::result::Result<Outcome, SubmitError>> {
    let row: Option<(String, Option<String>, Option<i64>)> = conn
        .query_row(
            "SELECT questions, finished_at, self_level FROM placement_test WHERE id = ?1",
            [test_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((questions, finished, self_level)) = row else {
        return Ok(Err(SubmitError::NotFound));
    };
    if finished.is_some() {
        return Ok(Err(SubmitError::AlreadyFinished));
    }
    let questions: Vec<Question> = serde_json::from_str(&questions)?;
    let mut seen = HashSet::new();
    for a in answers {
        if a.position >= questions.len() {
            return Ok(Err(SubmitError::Bad(format!(
                "không có câu {}",
                a.position
            ))));
        }
        if !seen.insert(a.position) {
            return Ok(Err(SubmitError::Bad(format!(
                "câu {} gửi hai lần",
                a.position
            ))));
        }
        if !(0..=crate::http::MAX_RESPONSE_MS).contains(&a.response_ms) {
            return Ok(Err(SubmitError::Bad("response_ms không hợp lệ".into())));
        }
    }
    let now_s = db::ts(now);
    let mut by_level: HashMap<Option<i64>, (i64, i64)> = HashMap::new();
    let mut results = Vec::new();
    let mut known = Vec::new();
    let mut gaps = 0;
    for a in answers {
        let q = &questions[a.position];
        let choice = a.choice.as_deref().map(str::trim).filter(|c| !c.is_empty());
        let correct = q.is_correct(choice);
        conn.execute(
            "INSERT INTO placement_answer
                 (test_id, position, item_id, choice, correct, response_ms, answered_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                test_id,
                a.position as i64,
                q.item_id,
                choice,
                correct as i64,
                a.response_ms,
                now_s
            ],
        )?;
        let e = by_level.entry(q.level).or_default();
        e.1 += 1;
        if correct {
            e.0 += 1;
            known.push(q.item_id);
        } else {
            gaps += 1;
        }
        results.push(AnswerResult {
            position: a.position,
            item_id: q.item_id,
            correct,
            expected: q.expected.clone(),
        });
    }
    let bulk = profile::goal::mark_known_bulk(conn, &known, now)?;
    conn.execute(
        "UPDATE placement_test SET finished_at = ?2 WHERE id = ?1",
        params![test_id, now_s],
    )?;
    let mut levels: Vec<LevelResult> = by_level
        .into_iter()
        .map(|(level, (c, t))| LevelResult {
            level,
            correct: c,
            total: t,
        })
        .collect();
    levels.sort_by_key(|a| std::cmp::Reverse(a.level));
    let suggest = levels
        .iter()
        .filter(|l| suggests_bulk(l, self_level))
        .filter_map(|l| l.level)
        .collect();
    let correct = results.iter().filter(|r| r.correct).count() as i64;
    Ok(Ok(Outcome {
        test_id,
        correct,
        total: results.len() as i64,
        by_level: levels,
        known_marked: bulk.marked,
        gaps,
        suggest_bulk_levels: suggest,
        answers: results,
    }))
}

/// Cấp có nên gợi ý «đánh dấu cả cấp đã biết» không: đủ [`SUGGEST_MIN_QUESTIONS`] câu và đúng từ
/// [`SUGGEST_PERCENT`]%; cấp dễ hơn mức tự đánh giá mà bài dò chỉ hỏi ít câu (cấp lấy mẫu, hoặc cấp dễ
/// hơn một bậc bị bớt câu) thì cần đúng hết, có từ [`SAMPLE_MIN_QUESTIONS`] câu. Đánh dấu hàng loạt
/// vẫn giữ mục trả lời sai làm lỗ hổng (`profile::goal::mark_known_bulk`).
fn suggests_bulk(l: &LevelResult, self_level: Option<i64>) -> bool {
    if l.total >= SUGGEST_MIN_QUESTIONS {
        return l.correct * 100 >= SUGGEST_PERCENT * l.total;
    }
    let easier = matches!((l.level, self_level), (Some(lv), Some(s)) if lv > s);
    easier && l.total >= SAMPLE_MIN_QUESTIONS && l.correct == l.total
}

/// Mọi lượt trả lời bài dò: (mục, đúng, lúc trả lời). Dùng để tính lỗ hổng.
pub fn results(conn: &Connection) -> Result<Vec<(i64, bool, String)>> {
    let mut stmt = conn.prepare(
        "SELECT item_id, correct, answered_at FROM placement_answer ORDER BY answered_at, id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, bool>(1)?,
            r.get::<_, String>(2)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Mục đúng ở bài dò từ `since` (không hỏi lại bằng câu dò ngay sau đó).
pub fn verified_since(conn: &Connection, since: DateTime<Utc>) -> Result<HashSet<i64>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT item_id FROM placement_answer WHERE correct = 1 AND answered_at >= ?1",
    )?;
    let rows = stmt.query_map([db::ts(since)], |r| r.get::<_, i64>(0))?;
    let mut out = HashSet::new();
    for row in rows {
        out.insert(row?);
    }
    Ok(out)
}

/// Thời gian trả lời các câu bài dò từ `since`: (lúc trả lời, mili giây). Để tính thời gian học.
pub fn answer_times(conn: &Connection, since: DateTime<Utc>) -> Result<Vec<(DateTime<Utc>, i64)>> {
    let mut stmt = conn
        .prepare("SELECT answered_at, response_ms FROM placement_answer WHERE answered_at >= ?1")?;
    let rows = stmt.query_map([db::ts(since)], |r| {
        Ok((db::ts_col(r, 0)?, r.get::<_, i64>(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Đã có bài dò nào được nộp chưa.
pub fn any_finished(conn: &Connection) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM placement_test WHERE finished_at IS NOT NULL)",
        [],
        |r| r.get(0),
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_center_on_self_assessment_and_sample_every_easier_level() {
        assert_eq!(level_plan(None), vec![(5, 20)]);
        assert_eq!(level_plan(Some(5)), vec![(5, 12), (4, 8)]);
        assert_eq!(level_plan(Some(4)), vec![(5, 5), (4, 8), (3, 7)]);
        // Tự đánh giá N3: N5 (trong phạm vi lộ trình) cũng được hỏi, lấy bớt từ N4 rồi N3.
        assert_eq!(level_plan(Some(3)), vec![(5, 3), (4, 3), (3, 7), (2, 7)]);
        assert_eq!(
            level_plan(Some(2)),
            vec![(5, 2), (4, 2), (3, 3), (2, 6), (1, 7)]
        );
        assert_eq!(
            level_plan(Some(1)),
            vec![(5, 2), (4, 2), (3, 2), (2, 3), (1, 11)]
        );
        for l in [None, Some(1), Some(2), Some(3), Some(4), Some(5)] {
            let levels: Vec<i64> = level_plan(l).iter().map(|x| x.0).collect();
            // Mọi cấp từ cấp khó nhất được hỏi tới N5 đều có câu.
            let hardest = *levels.iter().min().unwrap();
            assert_eq!(levels, (hardest..=5).rev().collect::<Vec<_>>(), "{l:?}");
        }
        for l in [None, Some(1), Some(2), Some(3), Some(4), Some(5)] {
            assert_eq!(
                level_plan(l).iter().map(|x| x.1).sum::<usize>(),
                TARGET_QUESTIONS
            );
        }
    }

    #[test]
    fn sampled_easier_levels_are_suggested_only_when_all_right() {
        let r = |level, correct, total| LevelResult {
            level: Some(level),
            correct,
            total,
        };
        assert!(suggests_bulk(&r(5, 3, 3), Some(3)));
        assert!(!suggests_bulk(&r(5, 2, 3), Some(3)), "sai một câu mẫu");
        assert!(!suggests_bulk(&r(5, 1, 1), Some(3)), "quá ít câu");
        assert!(
            !suggests_bulk(&r(3, 3, 3), Some(3)),
            "chính cấp tự đánh giá cần đủ câu"
        );
        assert!(suggests_bulk(&r(3, 7, 7), Some(3)));
        assert!(!suggests_bulk(&r(3, 6, 7), Some(3)));
    }

    #[test]
    fn spread_pick_covers_the_whole_list() {
        let v: Vec<i32> = (0..100).collect();
        let p = spread_pick(&v, 4);
        assert_eq!(p.len(), 4);
        assert!(p[0] < 25 && p[3] >= 75, "{p:?}");
        assert_eq!(spread_pick(&v[..3], 5), vec![0, 1, 2]);
    }
}
