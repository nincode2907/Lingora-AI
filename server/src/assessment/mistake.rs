//! Học từ lỗi sai: mỗi câu sai tự chấm có một dòng `mistake`; AI phân tích nhóm lỗi và nguyên nhân ở
//! nền (việc `mistake_analysis`), kết quả được ghi vào hồ sơ (`profile::item_error`). Nhầm giữa hai
//! mẫu ngữ pháp thì hai mẫu được nối «dễ nhầm», AI soạn bài đối chiếu và một câu kiểm tra lại được
//! hẹn sang ngày sau. Sai cùng nhóm lỗi đủ [`profile::REEXPLAIN_AFTER`] lần thì AI giảng lại: mẫu đã
//! có bài giảng có cấu trúc thì soạn cách giảng khác bằng cách dạy khác, chưa có thì giảng lại bằng chữ.
//!
//! Bảng của module này: `mistake`.

use anyhow::Result;
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use super::{category_label, CATEGORY_CONFUSABLE};
use crate::content::exercise::{self, Payload};
use crate::memory::{self, OverrideResult};
use crate::{ai, db, planner, profile};

/// Một câu sai vừa được chấm.
pub struct WrongAnswer<'a> {
    pub log_id: i64,
    pub card_id: i64,
    pub item_id: i64,
    pub exercise_id: Option<i64>,
    pub exercise_type: &'a str,
    pub given: &'a str,
    pub expected: &'a str,
}

/// Ghi một câu sai (trạng thái chờ phân tích) và xếp việc AI phân tích. Không chờ AI: ngắt
/// codex-server thì dòng lỗi vẫn được ghi, việc phân tích chạy khi AI trở lại.
pub fn record_wrong(conn: &Connection, w: &WrongAnswer<'_>, now: DateTime<Utc>) -> Result<i64> {
    conn.execute(
        "INSERT INTO mistake (log_id, card_id, item_id, exercise_id, exercise_type, given, expected,
                              status, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'pending', ?8)",
        params![
            w.log_id,
            w.card_id,
            w.item_id,
            w.exercise_id,
            w.exercise_type,
            w.given,
            w.expected,
            db::ts(now)
        ],
    )?;
    let id = conn.last_insert_rowid();
    ai::enqueue_mistake(conn, id, now)?;
    Ok(id)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MistakeRow {
    pub id: i64,
    pub log_id: i64,
    pub card_id: i64,
    pub item_id: i64,
    pub exercise_id: Option<i64>,
    pub exercise_type: String,
    pub given: String,
    pub expected: String,
    /// `pending` (chờ phân tích), `analyzed`, `cancelled` (sếp bấm «tính là đúng»).
    pub status: String,
    pub category: Option<String>,
    pub category_label: Option<String>,
    pub cause: Option<String>,
    pub confused_item_id: Option<i64>,
    pub created_at: String,
    pub analyzed_at: Option<String>,
}

const COLUMNS: &str = "id, log_id, card_id, item_id, exercise_id, exercise_type, given, expected,
    status, category, cause, confused_item_id, created_at, analyzed_at";

fn read_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<MistakeRow> {
    let category: Option<String> = r.get(9)?;
    Ok(MistakeRow {
        id: r.get(0)?,
        log_id: r.get(1)?,
        card_id: r.get(2)?,
        item_id: r.get(3)?,
        exercise_id: r.get(4)?,
        exercise_type: r.get(5)?,
        given: r.get(6)?,
        expected: r.get(7)?,
        status: r.get(8)?,
        category_label: category
            .as_deref()
            .and_then(category_label)
            .map(str::to_string),
        category,
        cause: r.get(10)?,
        confused_item_id: r.get(11)?,
        created_at: r.get(12)?,
        analyzed_at: r.get(13)?,
    })
}

pub fn get(conn: &Connection, id: i64) -> Result<Option<MistakeRow>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM mistake WHERE id = ?1"),
            [id],
            read_row,
        )
        .optional()?)
}

pub fn by_log(conn: &Connection, log_id: i64) -> Result<Option<MistakeRow>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM mistake WHERE log_id = ?1"),
            [log_id],
            read_row,
        )
        .optional()?)
}

/// Các câu sai gần nhất (mới trước), không tính câu đã được sửa bằng «tính là đúng».
pub fn recent(conn: &Connection, limit: i64) -> Result<Vec<MistakeRow>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM mistake WHERE status != 'cancelled' ORDER BY id DESC LIMIT ?1"
    ))?;
    let rows = stmt.query_map([limit], read_row)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Các câu sai gần nhất của một mục (mới trước), không tính câu đã sửa.
pub fn of_item(conn: &Connection, item_id: i64, limit: i64) -> Result<Vec<MistakeRow>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM mistake WHERE item_id = ?1 AND status != 'cancelled'
         ORDER BY id DESC LIMIT ?2"
    ))?;
    let rows = stmt.query_map(params![item_id, limit], read_row)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Mục có ít nhất một câu sai còn hiệu lực (không bị «tính là đúng»).
pub fn items_with_mistakes(conn: &Connection) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT item_id FROM mistake WHERE status != 'cancelled' ORDER BY item_id",
    )?;
    let rows = stmt.query_map([], |r| r.get::<_, i64>(0))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn count_by_status(conn: &Connection, status: &str) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM mistake WHERE status = ?1",
        [status],
        |r| r.get(0),
    )?)
}

/// Kết quả AI phân tích (đã qua phần kiểm khuôn).
#[derive(Debug, Clone, PartialEq)]
pub struct Analysis {
    pub category: String,
    pub cause_vi: String,
    /// Mẫu bị nhầm; chỉ có khi nhóm lỗi là «nhầm hai mẫu».
    pub confused_pattern_id: Option<i64>,
}

/// Điều đã xảy ra khi ghi kết quả phân tích.
#[derive(Debug, Clone, PartialEq)]
pub enum Applied {
    /// Dòng lỗi không còn chờ phân tích (đã sửa bằng «tính là đúng» hoặc đã phân tích): không ghi gì.
    Skipped,
    Analyzed {
        /// Số lỗi của (mục, nhóm) sau khi ghi.
        error_count: i64,
        /// Hai mẫu đã được nối «dễ nhầm» (kèm bài đối chiếu và câu kiểm tra lại).
        confusable_linked: bool,
        /// Đã xếp việc giảng lại theo cách khác.
        reexplain_queued: bool,
    },
}

/// Ghi kết quả phân tích: nhóm lỗi và nguyên nhân vào dòng lỗi, đếm vào hồ sơ; đủ ngưỡng thì xếp
/// việc giảng lại; nhầm hai mẫu thì nối «dễ nhầm», xếp việc soạn bài đối chiếu và hẹn câu kiểm tra
/// lại sang ngày sau (theo giờ địa phương của lúc sai). Chạy trong giao dịch của người gọi.
pub fn apply_analysis(
    conn: &Connection,
    mistake_id: i64,
    analysis: &Analysis,
    now: DateTime<Utc>,
) -> Result<Applied> {
    let Some(m) = get(conn, mistake_id)? else {
        return Ok(Applied::Skipped);
    };
    if m.status != "pending" {
        return Ok(Applied::Skipped);
    }
    conn.execute(
        "UPDATE mistake SET status = 'analyzed', category = ?2, cause = ?3, confused_item_id = ?4,
             analyzed_at = ?5
         WHERE id = ?1",
        params![
            mistake_id,
            analysis.category,
            analysis.cause_vi,
            analysis.confused_pattern_id,
            db::ts(now)
        ],
    )?;
    let error_count = profile::record_error(conn, m.item_id, &analysis.category, now)?;
    let mut reexplain_queued = false;
    if error_count >= profile::REEXPLAIN_AFTER {
        // Mẫu đã học bằng bài giảng có cấu trúc: Coach đổi cách dạy (cấm lặp cách cũ). Chưa có bài
        // giảng thì giảng lại bằng chữ như trước. Mỗi sự kiện một việc AI.
        let alt = ai::enqueue_lesson_alt(conn, m.item_id, &analysis.category, now)?;
        reexplain_queued = match alt {
            Some(_) => true,
            None => ai::enqueue_reexplain(conn, m.item_id, &analysis.category, now)?.is_some(),
        };
    }
    let mut confusable_linked = false;
    if analysis.category == CATEGORY_CONFUSABLE {
        if let Some(other) = analysis.confused_pattern_id {
            // Lỗi thật của sếp: ghi cả «sếp từng nhầm» bên cạnh «dễ nhầm».
            crate::content::grammar::add_personal_confusion(conn, m.item_id, other, &db::ts(now))?;
            if crate::content::grammar::add_ai_confusable(conn, m.item_id, other, &db::ts(now))? {
                confusable_linked = true;
                ai::enqueue_contrast(conn, m.item_id, other, now)?;
                let wrong_day = db::parse_ts(&m.created_at)
                    .map(planner::local_day)
                    .unwrap_or_else(|_| planner::local_day(now));
                planner::recheck::schedule(
                    conn,
                    &planner::recheck::NewRecheck {
                        item_id: m.item_id,
                        pair_item_id: other,
                        mistake_id,
                        exercise_id: m.exercise_id,
                        due_day: wrong_day + chrono::Duration::days(1),
                    },
                    now,
                )?;
            }
        }
    }
    Ok(Applied::Analyzed {
        error_count,
        confusable_linked,
        reexplain_queued,
    })
}

/// Kết quả nút «tính là đúng».
#[derive(Debug, Clone, PartialEq)]
pub enum CountOutcome {
    Done {
        outcome: memory::AnswerOutcome,
        /// Câu trả lời đã được lưu thành đáp án hợp lệ của bài (chỉ với điền chỗ trống, sắp xếp câu).
        saved_answer: bool,
    },
    Rejected(OverrideResult),
}

/// Lưu câu trả lời của dòng lỗi thành đáp án hợp lệ của bài (đánh dấu `manual`). Chỉ với điền chỗ
/// trống, chia thể, sửa câu sai và sắp xếp câu; chọn đáp án, chọn tình huống và ghép cặp có đáp án
/// cố định.
fn savable(conn: &Connection, m: &MistakeRow) -> Result<Option<String>> {
    let Some(ex_id) = m.exercise_id else {
        return Ok(None);
    };
    let Some(row) = exercise::exercise(conn, ex_id)? else {
        return Ok(None);
    };
    Ok(match &row.payload {
        Payload::Cloze(_) | Payload::Conjugation(_) => {
            let t = m.given.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        }
        // Sửa câu sai: chỉ lưu chữ sửa khi sếp đã chọn đúng mảnh sai (`given` là “mảnh → chữ sửa”).
        Payload::Correction(c) => m
            .given
            .split_once(" → ")
            .filter(|(piece, _)| c.pieces.get(c.wrong_index).is_some_and(|w| w == piece))
            .map(|(_, typed)| typed.trim().to_string())
            .filter(|t| !t.is_empty()),
        Payload::Ordering(o) => {
            let order: Vec<usize> = serde_json::from_str(&m.given).unwrap_or_default();
            if exercise::is_permutation(&order, o.pieces.len()) {
                Some(serde_json::to_string(&order)?)
            } else {
                None
            }
        }
        _ => None,
    })
}

/// Thu hồi liên kết «dễ nhầm» do AI nối từ lỗi vừa bị sửa chấm oan, trừ khi sếp tự thêm liên kết
/// (origin `manual`) hoặc còn một lỗi khác đã phân tích làm căn cứ cho đúng cặp đó.
fn retract_confusable(conn: &Connection, m: &MistakeRow) -> Result<()> {
    if m.category.as_deref() != Some(CATEGORY_CONFUSABLE) {
        return Ok(());
    }
    let Some(other) = m.confused_item_id else {
        return Ok(());
    };
    let supported: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM mistake
             WHERE id != ?1 AND status = 'analyzed' AND category = ?4
               AND ((item_id = ?2 AND confused_item_id = ?3) OR (item_id = ?3 AND confused_item_id = ?2)))",
        params![m.id, m.item_id, other, CATEGORY_CONFUSABLE],
        |r| r.get(0),
    )?;
    if !supported {
        conn.execute(
            "DELETE FROM link WHERE kind = 'confusable' AND origin = 'ai'
               AND ((from_id = ?1 AND to_id = ?2) OR (from_id = ?2 AND to_id = ?1))",
            params![m.item_id, other],
        )?;
    }
    Ok(())
}

/// Rút một câu sai khỏi hồ sơ: bớt lỗi đã phân tích, huỷ dòng lỗi (`cancelled`), huỷ câu kiểm tra lại
/// hẹn từ lỗi đó, thu hồi liên kết «dễ nhầm» chỉ dựa vào lỗi đó.
fn withdraw(conn: &Connection, m: &MistakeRow) -> Result<()> {
    if m.status == "cancelled" {
        return Ok(());
    }
    if m.status == "analyzed" {
        if let Some(cat) = &m.category {
            profile::retract_error(conn, m.item_id, cat)?;
        }
    }
    conn.execute(
        "UPDATE mistake SET status = 'cancelled' WHERE id = ?1",
        [m.id],
    )?;
    planner::recheck::cancel_for_mistake(conn, m.id)?;
    retract_confusable(conn, m)
}

/// Loại các lượt sai ở bài đã xác nhận có vấn đề (cổng kiểm gỡ, hoặc sếp báo ở một lượt khác): lỗi của
/// đề, không phải của sếp. Dòng nhật ký gốc giữ, lịch ôn dựng lại, câu sai rút khỏi hồ sơ lỗi, nhận định
/// dựa vào nó hết hiệu lực. Lượt đúng giữ nguyên. Chạy lại bao nhiêu lần cũng chỉ loại một lần. Trả số
/// lượt vừa loại. Chạy trong giao dịch của người gọi.
pub fn void_flawed(conn: &Connection, now: DateTime<Utc>) -> Result<usize> {
    let mut stmt = conn.prepare(
        "SELECT m.id, i.exercise_id, i.reason FROM mistake m
         JOIN exercise_issue i ON i.exercise_id = m.exercise_id AND i.status = 'confirmed'
         WHERE m.status != 'cancelled'
           AND NOT EXISTS (SELECT 1 FROM review_void v WHERE v.log_id = m.log_id)
         GROUP BY m.id ORDER BY m.id",
    )?;
    let rows: Vec<(i64, i64, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut n = 0;
    for (id, exercise_id, reason) in rows {
        let Some(m) = get(conn, id)? else { continue };
        let reason = format!("Bài sai đề, đã gỡ: {reason}");
        if let memory::VoidResult::Done { .. } =
            memory::void_answer(conn, m.log_id, Some(exercise_id), &reason, now)?
        {
            n += 1;
        }
        withdraw(conn, &m)?;
        invalidate_insights(conn, m.item_id, m.log_id, now)?;
    }
    Ok(n)
}

/// Nhận định Coach viết sau lượt `log_id` mà lấy mục này làm căn cứ: hết hiệu lực (thẻ «Hôm nay» tự
/// kiểm lúc đọc, xem `coach::brief`).
fn invalidate_insights(
    conn: &Connection,
    item_id: i64,
    log_id: i64,
    now: DateTime<Utc>,
) -> Result<usize> {
    let answered_at: String = conn.query_row(
        "SELECT answered_at FROM review_log WHERE id = ?1",
        [log_id],
        |r| r.get(0),
    )?;
    crate::coach::store::invalidate_insights_about(
        conn,
        item_id,
        db::parse_ts(&answered_at)?,
        "Lượt trả lời làm căn cứ ở bài sai đề đã bị gỡ",
        now,
    )
}

/// Viết lại lời nguyên nhân của một lỗi đã phân tích (đổi lời nhắc). Không đụng nhóm lỗi và số lần sai.
pub fn rewrite_cause(conn: &Connection, mistake_id: i64, cause: &str) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE mistake SET cause = ?2 WHERE id = ?1 AND status = 'analyzed'",
        params![mistake_id, cause],
    )? > 0)
}

/// Lỗi đã phân tích còn hiệu lực (để xếp việc viết lại nguyên nhân khi khuôn đổi).
pub fn analyzed_ids(conn: &Connection) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare("SELECT id FROM mistake WHERE status = 'analyzed' ORDER BY id")?;
    let rows = stmt.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Nguyên nhân đã phân tích của lần sai gần nhất của mục ở kỹ năng `skill`, nếu có.
pub fn latest_cause(conn: &Connection, item_id: i64, skill: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT m.cause FROM mistake m JOIN review_card c ON c.id = m.card_id
             WHERE m.item_id = ?1 AND c.skill = ?2 AND m.status = 'analyzed' AND m.cause IS NOT NULL
             ORDER BY m.id DESC LIMIT 1",
            params![item_id, skill],
            |r| r.get(0),
        )
        .optional()?)
}

/// Kết quả «Bài này có vấn đề?».
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReportOutcome {
    pub log_id: i64,
    pub exercise_id: i64,
    pub card_id: i64,
    /// Lượt trả lời đã được loại khỏi đánh giá (lần báo đầu tiên).
    pub voided: bool,
    /// Lịch ôn của thẻ đã được dựng lại từ các lượt hợp lệ.
    pub rescheduled: bool,
    /// Số lượt hợp lệ sau bài sai đề được chấm lại trên lịch dựng lại.
    pub replayed: usize,
    /// Câu sai của lượt đó đã được rút khỏi hồ sơ lỗi.
    pub mistake_withdrawn: bool,
    /// Đã xếp việc soạn lại bài luyện (mẫu còn quá ít bài).
    pub refill_queued: bool,
    /// Số nhận định Coach dựa trên lượt đó vừa hết hiệu lực.
    pub insights_invalidated: usize,
    /// Hạn ôn mới của thẻ.
    pub due: String,
}

/// Lý do từ chối báo bài.
#[derive(Debug, Clone, PartialEq)]
pub enum ReportRejected {
    NoLog,
    NoExercise,
    /// Bài không thuộc mục của thẻ trong lượt đó.
    Mismatch,
}

/// «Bài này có vấn đề?» (nhanxet 14/12/2026 vòng sau, mục 5 và 6). Bản cá nhân: báo của sếp được xác
/// nhận ngay. Bài bị gỡ (không dùng lại, ghi `exercise_issue` để làm ca hồi quy); lượt trả lời bị vô
/// hiệu (dòng gốc giữ, lịch FSRS dựng lại từ các lượt hợp lệ, xem [`memory::void_answer`]); câu sai của
/// lượt đó rút khỏi hồ sơ lỗi; mẫu còn ít bài thì xếp một việc soạn lại. Thời gian đã học giữ nguyên.
/// Chạy trong giao dịch của người gọi.
pub fn report_exercise(
    conn: &Connection,
    log_id: i64,
    exercise_id: i64,
    reason: &str,
    now: DateTime<Utc>,
) -> Result<std::result::Result<ReportOutcome, ReportRejected>> {
    let card_id: Option<i64> = conn
        .query_row(
            "SELECT card_id FROM review_log WHERE id = ?1",
            [log_id],
            |r| r.get(0),
        )
        .optional()?;
    let Some(card) = card_id
        .map(|id| memory::get_card(conn, id))
        .transpose()?
        .flatten()
    else {
        return Ok(Err(ReportRejected::NoLog));
    };
    let Some(row) = exercise::exercise(conn, exercise_id)? else {
        return Ok(Err(ReportRejected::NoExercise));
    };
    if row.item_id != card.item_id {
        return Ok(Err(ReportRejected::Mismatch));
    }
    let reason = reason.trim();
    let reason = if reason.is_empty() {
        "Sếp báo bài có vấn đề"
    } else {
        reason
    };
    let (voided, rescheduled, replayed, due) =
        match memory::void_answer(conn, log_id, Some(exercise_id), reason, now)? {
            memory::VoidResult::Done {
                rescheduled,
                replayed,
                due,
                ..
            } => (true, rescheduled, replayed, due),
            memory::VoidResult::AlreadyVoid | memory::VoidResult::NoLog => {
                let c = memory::get_card(conn, card.id)?.unwrap_or(card.clone());
                (false, false, 0, c.due)
            }
        };
    let mut mistake_withdrawn = false;
    if let Some(m) = by_log(conn, log_id)? {
        mistake_withdrawn = m.status != "cancelled";
        withdraw(conn, &m)?;
    }
    if voided {
        exercise::retire_with_issue(
            conn,
            exercise_id,
            Some(log_id),
            exercise::ISSUE_LEARNER,
            reason,
            now,
        )?;
    }
    let refill_queued = ai::refill_grammar_exercises(conn, card.item_id, now)?
        || ai::top_up_practice(conn, card.item_id, now)?;
    let insights_invalidated = if voided {
        invalidate_insights(conn, card.item_id, log_id, now)?
    } else {
        0
    };
    Ok(Ok(ReportOutcome {
        log_id,
        exercise_id,
        card_id: card.id,
        voided,
        rescheduled,
        replayed,
        mistake_withdrawn,
        refill_queued,
        insights_invalidated,
        due: db::ts(due),
    }))
}

/// «Tính là đúng» cho một lượt bị chấm sai oan: ghi thêm bản sửa (lượt gốc giữ nguyên), xếp lại lịch
/// như lượt trả lời «Được», rút lỗi khỏi hồ sơ, huỷ câu kiểm tra lại hẹn từ lỗi đó, thu hồi liên kết «dễ nhầm» chỉ dựa vào lỗi đó; nếu `save_answer`
/// thì lưu câu trả lời thành đáp án hợp lệ. Chạy trong giao dịch của người gọi.
pub fn count_as_correct(
    conn: &Connection,
    log_id: i64,
    save_answer: bool,
    now: DateTime<Utc>,
) -> Result<CountOutcome> {
    let mistake = by_log(conn, log_id)?;
    let to_save = match (&mistake, save_answer) {
        (Some(m), true) => savable(conn, m)?,
        _ => None,
    };
    let result = memory::override_answer(conn, log_id, to_save.is_some(), now)?;
    let outcome = match result {
        OverrideResult::Done(o) => o,
        other => return Ok(CountOutcome::Rejected(other)),
    };
    let mut saved_answer = false;
    if let Some(m) = &mistake {
        withdraw(conn, m)?;
        if let (Some(answer), Some(ex_id)) = (&to_save, m.exercise_id) {
            saved_answer = exercise::add_extra_answer(conn, ex_id, answer, &db::ts(now))?;
        }
    }
    Ok(CountOutcome::Done {
        outcome,
        saved_answer,
    })
}
