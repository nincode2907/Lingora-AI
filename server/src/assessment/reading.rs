//! Chấm bài đọc hiểu (Mốc 4): mỗi câu hỏi là một câu «chọn đáp án»; chấm ngay theo đáp án đã lưu,
//! không gọi AI. Mỗi lượt làm ghi một dòng `reading_attempt` và từng câu trả lời vào `reading_answer`
//! (chỉ thêm, không sửa hay xoá). Đọc hiểu không tạo thẻ ôn (`review_card`).

use std::collections::HashSet;

use anyhow::Result;
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use super::check_exercise_choice;
use crate::content::reading::{self as reading_content, QuestionRow};
use crate::db;

/// Câu trả lời của sếp cho một câu hỏi.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub question_id: i64,
    pub choice: String,
    pub response_ms: i64,
}

/// Kết quả chấm một câu.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AnswerResult {
    pub question_id: i64,
    pub choice: String,
    pub correct: bool,
    /// Đáp án đúng để hiện lại.
    pub expected: String,
}

/// Kết quả một lượt làm bài đọc.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AttemptResult {
    pub attempt_id: i64,
    pub passage_id: i64,
    pub correct: i64,
    pub total: i64,
    pub answers: Vec<AnswerResult>,
}

/// Chấm các câu trả lời theo câu hỏi đã lưu. `Err` (lỗi của giao diện) khi thiếu câu, trả lời
/// trùng một câu, hay trả lời câu không thuộc bài.
pub fn grade(questions: &[QuestionRow], answers: &[Answer]) -> Result<Vec<AnswerResult>, String> {
    if questions.is_empty() {
        return Err("bài đọc không có câu hỏi".into());
    }
    let mut seen = HashSet::new();
    for a in answers {
        if !questions.iter().any(|q| q.id == a.question_id) {
            return Err(format!("câu hỏi {} không thuộc bài này", a.question_id));
        }
        if !seen.insert(a.question_id) {
            return Err(format!("câu hỏi {} trả lời hai lần", a.question_id));
        }
        if a.response_ms < 0 {
            return Err("thời gian trả lời âm".into());
        }
    }
    if seen.len() != questions.len() {
        return Err("chưa trả lời đủ các câu hỏi".into());
    }
    Ok(questions
        .iter()
        .map(|q| {
            let a = answers
                .iter()
                .find(|a| a.question_id == q.id)
                .expect("đã kiểm đủ câu");
            AnswerResult {
                question_id: q.id,
                choice: a.choice.clone(),
                correct: check_exercise_choice(&a.choice, &q.choice.correct),
                expected: q.choice.correct.clone(),
            }
        })
        .collect())
}

/// Chấm và ghi một lượt làm. Ngoài `Err` của cơ sở dữ liệu, trả `Ok(None)` khi không có bài,
/// `Ok(Some(Err))` khi câu trả lời không hợp lệ.
pub fn submit(
    conn: &Connection,
    passage_id: i64,
    answers: &[Answer],
    shown_at: DateTime<Utc>,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Option<Result<AttemptResult, String>>> {
    if reading_content::passage(conn, passage_id)?.is_none() {
        return Ok(None);
    }
    let questions = reading_content::questions(conn, passage_id)?;
    let graded = match grade(&questions, answers) {
        Ok(g) => g,
        Err(e) => return Ok(Some(Err(e))),
    };
    let correct = graded.iter().filter(|a| a.correct).count() as i64;
    let total = graded.len() as i64;
    let shown_at = shown_at.min(now);
    let response_ms = (now - shown_at).num_milliseconds().max(0);
    conn.execute(
        "INSERT INTO reading_attempt
             (passage_id, shown_at, answered_at, local_day, correct, total, response_ms)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            passage_id,
            db::ts(shown_at),
            db::ts(now),
            today.format("%Y-%m-%d").to_string(),
            correct,
            total,
            response_ms
        ],
    )?;
    let attempt_id = conn.last_insert_rowid();
    for g in &graded {
        let ms = answers
            .iter()
            .find(|a| a.question_id == g.question_id)
            .map(|a| a.response_ms)
            .unwrap_or(0);
        conn.execute(
            "INSERT INTO reading_answer (attempt_id, question_id, choice, correct, response_ms)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![attempt_id, g.question_id, g.choice, g.correct as i64, ms],
        )?;
    }
    Ok(Some(Ok(AttemptResult {
        attempt_id,
        passage_id,
        correct,
        total,
        answers: graded,
    })))
}

/// Tổng câu đúng và tổng câu đã trả lời của các lượt làm từ `since` (gồm cả `since`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Tally {
    pub attempts: i64,
    pub correct: i64,
    pub total: i64,
}

pub fn tally_since(conn: &Connection, since: Option<DateTime<Utc>>) -> Result<Tally> {
    let since = since.map(db::ts).unwrap_or_default();
    Ok(conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(correct), 0), COALESCE(SUM(total), 0)
         FROM reading_attempt WHERE answered_at >= ?1",
        [since],
        |r| {
            Ok(Tally {
                attempts: r.get(0)?,
                correct: r.get(1)?,
                total: r.get(2)?,
            })
        },
    )?)
}

/// Thời điểm làm bài đọc gần nhất.
pub fn last_attempt_at(conn: &Connection) -> Result<Option<DateTime<Utc>>> {
    let s: Option<String> = conn
        .query_row(
            "SELECT answered_at FROM reading_attempt ORDER BY answered_at DESC, id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()?;
    s.as_deref().map(db::parse_ts).transpose()
}

/// Bài đọc đã làm ít nhất một lượt.
pub fn attempted_passages(conn: &Connection) -> Result<HashSet<i64>> {
    let mut stmt = conn.prepare("SELECT DISTINCT passage_id FROM reading_attempt")?;
    let rows = stmt.query_map([], |r| r.get::<_, i64>(0))?;
    let mut out = HashSet::new();
    for row in rows {
        out.insert(row?);
    }
    Ok(out)
}

/// Số lượt làm bài đọc trong khoảng [start, end).
pub fn attempts_between(
    conn: &Connection,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM reading_attempt WHERE answered_at >= ?1 AND answered_at < ?2",
        params![db::ts(start), db::ts(end)],
        |r| r.get(0),
    )?)
}

/// Thời gian trung vị của một lượt làm bài đọc (để ước số phút khối «Đọc hiểu»).
pub fn median_attempt_ms(conn: &Connection) -> Result<Option<i64>> {
    let mut stmt = conn.prepare(
        "SELECT response_ms FROM reading_attempt ORDER BY answered_at DESC, id DESC LIMIT 20",
    )?;
    let mut v: Vec<i64> = stmt
        .query_map([], |r| r.get::<_, i64>(0))?
        .collect::<rusqlite::Result<_>>()?;
    if v.is_empty() {
        return Ok(None);
    }
    v.sort_unstable();
    Ok(Some(v[v.len() / 2]))
}

/// Thời gian riêng của từng câu bài đọc, của các lượt nộp trong khoảng [start, end): (lúc nộp, mili
/// giây của câu). Giao diện gửi mỗi câu mốc giờ chọn đáp án tính từ lúc mở bài (cộng dồn), nên thời
/// gian riêng của một câu là khoảng từ câu chọn trước đó (hoặc lúc mở bài) tới lúc chọn câu này, theo
/// thứ tự thời gian. Thời gian chờ sau câu cuối tới lúc bấm «Nộp bài» không tính.
pub fn question_times(
    conn: &Connection,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<Vec<(DateTime<Utc>, i64)>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, t.answered_at, a.response_ms
         FROM reading_answer a JOIN reading_attempt t ON t.id = a.attempt_id
         WHERE t.answered_at >= ?1 AND t.answered_at < ?2
         ORDER BY t.id, a.response_ms, a.id",
    )?;
    let rows = stmt.query_map(params![db::ts(start), db::ts(end)], |r| {
        Ok((r.get::<_, i64>(0)?, db::ts_col(r, 1)?, r.get::<_, i64>(2)?))
    })?;
    let mut out = Vec::new();
    let mut prev: Option<(i64, i64)> = None;
    for row in rows {
        let (attempt, at, ms) = row?;
        let before = match prev {
            Some((a, m)) if a == attempt => m,
            _ => 0,
        };
        out.push((at, (ms - before).max(0)));
        prev = Some((attempt, ms));
    }
    Ok(out)
}

/// Thời điểm trả lời và thời gian (ms, tính từ lúc mở bài) của từng câu bài đọc trong khoảng [start,
/// end). Chỉ để đếm số câu đã trả lời; thời gian học lấy theo [`question_times`].
pub fn answer_times(
    conn: &Connection,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<Vec<(DateTime<Utc>, i64)>> {
    let mut stmt = conn.prepare(
        "SELECT t.answered_at, a.response_ms
         FROM reading_answer a JOIN reading_attempt t ON t.id = a.attempt_id
         WHERE t.answered_at >= ?1 AND t.answered_at < ?2",
    )?;
    let rows = stmt.query_map(params![db::ts(start), db::ts(end)], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (at, ms) = row?;
        out.push((db::parse_ts(&at)?, ms));
    }
    Ok(out)
}

/// Lần đầu làm đúng hết một bài đọc ngay lượt đầu tiên của bài đó (thành tựu «bài đọc đầu tiên đúng
/// hết»).
pub fn first_perfect_first_try(conn: &Connection) -> Result<Option<DateTime<Utc>>> {
    let s: Option<String> = conn
        .query_row(
            "SELECT t.answered_at FROM reading_attempt t
             WHERE t.total > 0 AND t.correct = t.total
               AND NOT EXISTS (SELECT 1 FROM reading_attempt p
                               WHERE p.passage_id = t.passage_id AND p.id < t.id)
             ORDER BY t.answered_at, t.id LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()?;
    s.as_deref().map(db::parse_ts).transpose()
}

/// Kết quả các lượt làm bài đọc trong khoảng ngày [from, to] (theo `local_day`).
pub fn tally_between_days(conn: &Connection, from: NaiveDate, to: NaiveDate) -> Result<Tally> {
    Ok(conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(correct), 0), COALESCE(SUM(total), 0)
         FROM reading_attempt WHERE local_day >= ?1 AND local_day <= ?2",
        params![
            from.format("%Y-%m-%d").to_string(),
            to.format("%Y-%m-%d").to_string()
        ],
        |r| {
            Ok(Tally {
                attempts: r.get(0)?,
                correct: r.get(1)?,
                total: r.get(2)?,
            })
        },
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::exercise::ChoicePayload;

    fn q(id: i64, correct: &str) -> QuestionRow {
        QuestionRow {
            id,
            passage_id: 1,
            position: id,
            choice: ChoicePayload {
                assessment_intent: None,
                stem: format!("câu {id}"),
                hint_vi: String::new(),
                feedback_vi: String::new(),
                correct: correct.into(),
                distractors: vec!["x".into(), "y".into()],
            },
        }
    }

    fn a(id: i64, choice: &str) -> Answer {
        Answer {
            question_id: id,
            choice: choice.into(),
            response_ms: 100,
        }
    }

    #[test]
    fn grades_each_question_against_stored_answer() {
        let qs = [q(1, "はい"), q(2, "いいえ")];
        let r = grade(&qs, &[a(2, "x"), a(1, "はい")]).unwrap();
        assert_eq!(r.len(), 2);
        assert!(r[0].correct);
        assert!(!r[1].correct);
        assert_eq!(r[1].expected, "いいえ");
    }

    #[test]
    fn rejects_missing_duplicate_or_foreign_answers() {
        let qs = [q(1, "a"), q(2, "b")];
        assert!(grade(&qs, &[a(1, "a")]).is_err());
        assert!(grade(&qs, &[a(1, "a"), a(1, "a")]).is_err());
        assert!(grade(&qs, &[a(1, "a"), a(3, "b")]).is_err());
        assert!(grade(&[], &[]).is_err());
    }
}
