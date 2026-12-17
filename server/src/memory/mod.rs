//! `memory`: lịch FSRS của từng thẻ ôn và nhật ký lượt trả lời.
//!
//! Bảng của module này: `review_card`, `review_log` (chỉ thêm, trigger chặn sửa và xoá),
//! `review_override` (bản sửa của nút «tính là đúng»; không sửa dòng nhật ký gốc), `review_void`
//! (lượt không hợp lệ vì bài sai đề; mọi phép tính đọc qua view `review_log_valid`).
//! FSRS chỉ trả lời «khi nào ôn lại»; «học gì tiếp» là việc của `planner`.

mod scheduler;

pub use scheduler::SimCard;

use std::collections::HashSet;

use anyhow::Result;
use chrono::{DateTime, Duration, Utc};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

use crate::db;
use crate::planner::{day_start_utc, local_day};

/// Mức «vững»: lịch ôn của thẻ đã giãn tới khoảng 1 tuần (xem `docs/architecture.md`).
pub const SOLID_DAYS: i64 = 7;
/// Thời gian trả lời tối đa tính cho một câu khi đo thời gian học.
pub const MAX_COUNTED_MS: i64 = 60_000;

/// Kỹ năng của một thẻ ôn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skill {
    /// Hiểu nghĩa: nhìn từ (kèm cách đọc), nhớ nghĩa.
    Meaning,
    /// Đọc được: nhìn chữ viết, nhớ cách đọc.
    Reading,
    /// Nhìn nghĩa nhớ từ: chỉ mở khi hai thẻ kia của từ đã vững.
    Recall,
    /// Kanji: nhìn chữ, nhớ nghĩa và âm Hán Việt.
    Kanji,
    /// Mẫu ngữ pháp: dùng trong câu (bài tập chọn đáp án, điền chỗ trống, ghép cặp, sắp xếp câu).
    Usage,
}

impl Skill {
    pub fn as_str(self) -> &'static str {
        match self {
            Skill::Meaning => "meaning",
            Skill::Reading => "reading",
            Skill::Recall => "recall",
            Skill::Kanji => "kanji",
            Skill::Usage => "usage",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "meaning" => Some(Skill::Meaning),
            "reading" => Some(Skill::Reading),
            "recall" => Some(Skill::Recall),
            "kanji" => Some(Skill::Kanji),
            "usage" => Some(Skill::Usage),
            _ => None,
        }
    }
}

/// Mức đánh giá một lượt trả lời (4 mức của FSRS).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grade {
    Again,
    Hard,
    Good,
    Easy,
}

impl Grade {
    /// 1 Quên, 2 Khó, 3 Được, 4 Dễ (giá trị lưu trong `review_log.rating`).
    pub fn value(self) -> i64 {
        match self {
            Grade::Again => 1,
            Grade::Hard => 2,
            Grade::Good => 3,
            Grade::Easy => 4,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CardRow {
    pub id: i64,
    pub item_id: i64,
    pub skill: String,
    pub due: DateTime<Utc>,
    pub stability: f64,
    pub difficulty: f64,
    pub elapsed_days: i64,
    pub scheduled_days: i64,
    pub reps: i64,
    pub lapses: i64,
    /// new, learning, review, relearning.
    pub state: String,
    pub last_review: Option<DateTime<Utc>>,
}

const CARD_COLUMNS: &str = "id, item_id, skill, due, stability, difficulty, elapsed_days, \
                            scheduled_days, reps, lapses, state, last_review";

fn read_card(r: &Row<'_>) -> rusqlite::Result<CardRow> {
    Ok(CardRow {
        id: r.get(0)?,
        item_id: r.get(1)?,
        skill: r.get(2)?,
        due: db::ts_col(r, 3)?,
        stability: r.get(4)?,
        difficulty: r.get(5)?,
        elapsed_days: r.get(6)?,
        scheduled_days: r.get(7)?,
        reps: r.get(8)?,
        lapses: r.get(9)?,
        state: r.get(10)?,
        last_review: db::ts_col_opt(r, 11)?,
    })
}

impl CardRow {
    /// Thẻ đã «vững»: không còn là thẻ mới và lịch ôn giãn từ [`SOLID_DAYS`] ngày trở lên.
    pub fn is_solid(&self) -> bool {
        self.state != "new" && self.scheduled_days >= SOLID_DAYS
    }

    /// Xác suất còn nhớ lúc `now` theo FSRS (0..1); thẻ chưa học lần nào trả `None`.
    pub fn retrievability(&self, now: DateTime<Utc>) -> Option<f64> {
        scheduler::retrievability(self, now)
    }

    /// Thẻ được gom lên đầu ngày: hẹn ôn trong hôm nay nhưng chưa tới giờ. Chỉ thẻ đã vào lịch theo
    /// ngày và đã nghỉ từ [`GATHER_REST_HOURS`] giờ; bước học trong ngày (5–10 phút) và thẻ vừa trả
    /// lời hôm nay giữ đúng giờ hẹn.
    pub fn gathered(&self, now: DateTime<Utc>) -> bool {
        let today = local_day(now);
        self.state == "review"
            && self.due > now
            && local_day(self.due) == today
            && self.last_review.is_some_and(|t| {
                local_day(t) < today && now - t >= Duration::hours(GATHER_REST_HOURS)
            })
    }
}

/// Thẻ vừa ôn khuya chưa được gom ngay sau nửa đêm: phải nghỉ đủ để một lần nhớ được tính là cách
/// nhau thật.
pub const GATHER_REST_HOURS: i64 = crate::assessment::weak::RETENTION_MIN_HOURS;

/// Tạo thẻ cho một kỹ năng của mục nếu chưa có; thẻ mới đến hạn ngay. Thẻ đã có thì giữ nguyên
/// (không đổi lịch). Trả `true` khi vừa tạo thẻ mới.
pub fn create_card_if_missing(
    conn: &Connection,
    item_id: i64,
    skill: Skill,
    now: DateTime<Utc>,
) -> Result<bool> {
    create_card_due(conn, item_id, skill, now, now)
}

/// Như [`create_card_if_missing`], thẻ mới hẹn lần đầu vào lúc `due`.
pub fn create_card_due(
    conn: &Connection,
    item_id: i64,
    skill: Skill,
    due: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Result<bool> {
    let created = conn.execute(
        "INSERT INTO review_card (item_id, skill, due, state, created_at)
         VALUES (?1, ?2, ?3, 'new', ?4)
         ON CONFLICT (item_id, skill) DO NOTHING",
        params![item_id, skill.as_str(), db::ts(due), db::ts(now)],
    )?;
    Ok(created > 0)
}

/// Tạo thẻ (nếu chưa có) cho một kỹ năng của mục; thẻ mới đến hạn ngay. Trả về id thẻ.
pub fn ensure_card(
    conn: &Connection,
    item_id: i64,
    skill: Skill,
    now: DateTime<Utc>,
) -> Result<i64> {
    create_card_if_missing(conn, item_id, skill, now)?;
    Ok(conn.query_row(
        "SELECT id FROM review_card WHERE item_id = ?1 AND skill = ?2",
        params![item_id, skill.as_str()],
        |r| r.get(0),
    )?)
}

pub fn get_card(conn: &Connection, card_id: i64) -> Result<Option<CardRow>> {
    Ok(conn
        .query_row(
            &format!("SELECT {CARD_COLUMNS} FROM review_card WHERE id = ?1"),
            [card_id],
            read_card,
        )
        .optional()?)
}

pub fn cards_of_item(conn: &Connection, item_id: i64) -> Result<Vec<CardRow>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {CARD_COLUMNS} FROM review_card WHERE item_id = ?1 ORDER BY id"
    ))?;
    let rows = stmt.query_map([item_id], read_card)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Mọi thẻ đã đến hạn, hạn sớm trước; thẻ cùng hạn thì «hiểu nghĩa» trước «đọc được».
pub fn due_cards(conn: &Connection, now: DateTime<Utc>) -> Result<Vec<CardRow>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {CARD_COLUMNS} FROM review_card WHERE due <= ?1
         ORDER BY due, CASE skill WHEN 'meaning' THEN 0 ELSE 1 END, id"
    ))?;
    let rows = stmt.query_map([db::ts(now)], read_card)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Thẻ cần ôn hôm nay: thẻ đã đến hạn và thẻ hẹn muộn hơn trong ngày được gom lên (xem
/// [`CardRow::gathered`]), hạn sớm trước. Ôn một lần buổi sáng là xong phần ôn của ngày.
pub fn due_today(conn: &Connection, now: DateTime<Utc>) -> Result<Vec<CardRow>> {
    let end = day_start_utc(local_day(now) + Duration::days(1));
    let mut cards = due_cards(conn, end)?;
    cards.retain(|c| c.due <= now || c.gathered(now));
    Ok(cards)
}

/// Các thẻ chưa đến hạn, hạn sớm trước (tối đa `limit`).
pub fn upcoming_cards(conn: &Connection, now: DateTime<Utc>, limit: i64) -> Result<Vec<CardRow>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {CARD_COLUMNS} FROM review_card WHERE due > ?1 ORDER BY due, id LIMIT ?2"
    ))?;
    let rows = stmt.query_map(params![db::ts(now), limit], read_card)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Thẻ đã học (không còn là thẻ mới) nhưng chưa đến hạn, hạn sớm trước. Dùng cho «ôn sớm» khi
/// buổi 5 phút hết thẻ đến hạn và hết suất mục mới.
pub fn learned_not_due(conn: &Connection, now: DateTime<Utc>) -> Result<Vec<CardRow>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {CARD_COLUMNS} FROM review_card WHERE due > ?1 AND state <> 'new' ORDER BY due, id"
    ))?;
    let rows = stmt.query_map([db::ts(now)], read_card)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Mục đang có thẻ mới chờ học (đã vào lịch, chưa trả lời lần nào), để AI soạn nội dung cho chúng trước.
pub fn items_with_new_cards(conn: &Connection) -> Result<Vec<i64>> {
    let mut stmt =
        conn.prepare_cached("SELECT DISTINCT item_id FROM review_card WHERE state = 'new'")?;
    let rows = stmt.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Mọi thẻ đã học (không còn là thẻ mới), cho dự báo lịch ôn.
pub fn scheduled_cards(conn: &Connection) -> Result<Vec<CardRow>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {CARD_COLUMNS} FROM review_card WHERE state <> 'new' ORDER BY due, id"
    ))?;
    let rows = stmt.query_map([], read_card)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Một lượt trả lời gửi từ giao diện.
#[derive(Debug, Clone)]
pub struct Answer {
    pub grade: Grade,
    /// Lúc câu hỏi hiện lên.
    pub shown_at: DateTime<Utc>,
    /// Thời gian trả lời, tính từ lúc hiện câu tới lúc bấm mức đánh giá.
    pub response_ms: i64,
    /// Dạng bài: `flip`, `choice`, `kana_input`, `cloze`, `matching`, `ordering`.
    pub exercise_type: String,
    /// Buổi học chứa lượt này (buổi 5 phút), nếu có.
    pub session_id: Option<i64>,
}

/// Gợi ý sếp đã dùng trước khi trả lời một câu. Câu trả lời sau bất kỳ gợi ý nào không được tính là
/// «Được» sạch (xem `assessment::grade_with_hints`); xem đáp án tính là «Quên».
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HintUse {
    /// Số gợi ý đã mở (0–[`MAX_HINT_STEPS`]).
    pub steps: i64,
    /// Đã bấm «Xem đáp án».
    pub gave_up: bool,
    /// Trong các gợi ý đã mở có gợi ý lộ một phần đáp án (âm đầu, chữ đầu, mảnh đầu câu, cặp ghép
    /// sẵn): câu đúng không được tính là tự nhớ (nhanxet 14/12/2026, FSRS Rating Policy).
    pub revealed: bool,
}

/// Số gợi ý tối đa của một câu (bước 3 là «Xem đáp án», không đếm vào đây).
pub const MAX_HINT_STEPS: i64 = 2;

impl HintUse {
    pub fn any(&self) -> bool {
        self.steps > 0 || self.gave_up
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnswerOutcome {
    pub card_id: i64,
    pub log_id: i64,
    pub due: DateTime<Utc>,
    pub state: String,
    pub scheduled_days: i64,
}

/// Ảnh chụp lịch của thẻ ngay trước một lượt trả lời (lưu ở `review_log.card_before`), để «tính là
/// đúng» xếp lại lịch như thể đã trả lời đúng ngay từ đầu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct CardSnapshot {
    due: String,
    stability: f64,
    difficulty: f64,
    elapsed_days: i64,
    scheduled_days: i64,
    reps: i64,
    lapses: i64,
    state: String,
    last_review: Option<String>,
}

impl CardSnapshot {
    fn of(card: &CardRow) -> Self {
        Self {
            due: db::ts(card.due),
            stability: card.stability,
            difficulty: card.difficulty,
            elapsed_days: card.elapsed_days,
            scheduled_days: card.scheduled_days,
            reps: card.reps,
            lapses: card.lapses,
            state: card.state.clone(),
            last_review: card.last_review.map(db::ts),
        }
    }

    fn into_card(self, id: i64, item_id: i64, skill: &str) -> Result<CardRow> {
        Ok(CardRow {
            id,
            item_id,
            skill: skill.to_string(),
            due: db::parse_ts(&self.due)?,
            stability: self.stability,
            difficulty: self.difficulty,
            elapsed_days: self.elapsed_days,
            scheduled_days: self.scheduled_days,
            reps: self.reps,
            lapses: self.lapses,
            state: self.state,
            last_review: match self.last_review {
                Some(t) => Some(db::parse_ts(&t)?),
                None => None,
            },
        })
    }
}

/// Khoảng chờ tới lần ôn kế tiếp (giây) nếu trả lời từng mức. Chỉ để xem trước trên nút chấm;
/// không đổi lịch, không ghi nhật ký.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct NextIntervals {
    pub again: i64,
    pub hard: i64,
    pub good: i64,
    pub easy: i64,
}

/// Xem trước lịch kế tiếp của thẻ cho cả 4 mức, dùng đúng hàm tính lịch của lượt trả lời thật
/// (cùng tham số FSRS) nên kết quả khớp với `answer` lúc `now`.
pub fn next_intervals(card: &CardRow, now: DateTime<Utc>) -> Result<NextIntervals> {
    let secs = |g: Grade| -> Result<i64> {
        Ok((scheduler::schedule(card, g, now)?.due - now)
            .num_seconds()
            .max(0))
    };
    Ok(NextIntervals {
        again: secs(Grade::Again)?,
        hard: secs(Grade::Hard)?,
        good: secs(Grade::Good)?,
        easy: secs(Grade::Easy)?,
    })
}

/// Áp FSRS cho một lượt trả lời: đổi lịch của đúng thẻ đó và ghi một dòng nhật ký,
/// trong cùng một giao dịch. Trả `None` nếu không có thẻ.
pub fn answer(
    conn: &mut Connection,
    card_id: i64,
    ans: &Answer,
    now: DateTime<Utc>,
) -> Result<Option<AnswerOutcome>> {
    let tx = conn.transaction()?;
    let out = answer_in(&tx, card_id, ans, now)?;
    tx.commit()?;
    Ok(out)
}

/// Như [`answer`] nhưng chạy trong giao dịch của người gọi (để ghi thêm dòng «câu sai» cùng giao
/// dịch). Người gọi tự commit.
pub fn answer_in(
    conn: &Connection,
    card_id: i64,
    ans: &Answer,
    now: DateTime<Utc>,
) -> Result<Option<AnswerOutcome>> {
    answer_hinted_in(conn, card_id, ans, HintUse::default(), now)
}

/// Như [`answer_in`], ghi thêm gợi ý đã dùng (`review_log.hints_used`, `gave_up`).
pub fn answer_hinted_in(
    conn: &Connection,
    card_id: i64,
    ans: &Answer,
    hints: HintUse,
    now: DateTime<Utc>,
) -> Result<Option<AnswerOutcome>> {
    let Some(card) = get_card(conn, card_id)? else {
        return Ok(None);
    };
    let next = scheduler::schedule(&card, ans.grade, now)?;
    conn.execute(
        "UPDATE review_card SET due = ?2, stability = ?3, difficulty = ?4, elapsed_days = ?5,
             scheduled_days = ?6, reps = ?7, lapses = ?8, state = ?9, last_review = ?10
         WHERE id = ?1",
        params![
            card_id,
            db::ts(next.due),
            next.stability,
            next.difficulty,
            next.elapsed_days,
            next.scheduled_days,
            next.reps,
            next.lapses,
            next.state,
            db::ts(next.last_review)
        ],
    )?;
    // Không dùng gợi ý thì không đụng hai cột gợi ý (mặc định 0): cũng chạy được trên CSDL chưa lên
    // migration `0012` (bài test nâng cấp từ bản cũ).
    let snapshot = serde_json::to_string(&CardSnapshot::of(&card))?;
    let (shown, answered) = (db::ts(ans.shown_at), db::ts(now));
    let (due_before, due_after) = (db::ts(card.due), db::ts(next.due));
    let common: [&dyn rusqlite::ToSql; 14] = [
        &card_id,
        &ans.grade.value(),
        &ans.exercise_type,
        &shown,
        &answered,
        &ans.response_ms,
        &card.state,
        &due_before,
        &due_after,
        &next.stability,
        &next.difficulty,
        &next.scheduled_days,
        &ans.session_id,
        &snapshot,
    ];
    let columns = "card_id, rating, exercise_type, shown_at, answered_at, response_ms,
             state_before, due_before, due_after, stability_after, difficulty_after,
             scheduled_days_after, session_id, card_before";
    if hints.any() {
        let mut all = common.to_vec();
        all.push(&hints.steps);
        all.push(&hints.gave_up);
        all.push(&hints.revealed);
        conn.execute(
            &format!(
                "INSERT INTO review_log ({columns}, hints_used, gave_up, hint_revealed)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)"
            ),
            all.as_slice(),
        )?;
    } else {
        conn.execute(
            &format!(
                "INSERT INTO review_log ({columns})
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)"
            ),
            common.as_slice(),
        )?;
    }
    let log_id = conn.last_insert_rowid();
    Ok(Some(AnswerOutcome {
        card_id,
        log_id,
        due: next.due,
        state: next.state.to_string(),
        scheduled_days: next.scheduled_days,
    }))
}

/// Đưa một thẻ đã học về lịch ôn ngay, như sau một lượt «Quên»: dùng FSRS với mức «Quên» rồi đặt hạn
/// là `now`, nên thẻ đến hạn ngay và không còn «vững». Dùng khi câu dò của `planner` trả lời sai cho
/// mục «đã biết». Không ghi dòng nhật ký (lượt dò lưu ở bảng của `planner`); nhật ký cũ giữ nguyên.
/// Thẻ chưa học lần nào giữ nguyên (đã đến hạn sẵn). Trả `true` khi đã đổi lịch.
pub fn lapse_card(conn: &Connection, card_id: i64, now: DateTime<Utc>) -> Result<bool> {
    let Some(card) = get_card(conn, card_id)? else {
        return Ok(false);
    };
    if card.state == "new" {
        return Ok(false);
    }
    let next = scheduler::schedule(&card, Grade::Again, now)?;
    conn.execute(
        "UPDATE review_card SET due = ?2, stability = ?3, difficulty = ?4, elapsed_days = ?5,
             scheduled_days = 0, reps = ?6, lapses = ?7, state = ?8, last_review = ?9
         WHERE id = ?1",
        params![
            card_id,
            db::ts(now),
            next.stability,
            next.difficulty,
            next.elapsed_days,
            next.reps,
            next.lapses,
            next.state,
            db::ts(next.last_review)
        ],
    )?;
    Ok(true)
}

/// Kết quả «tính là đúng».
#[derive(Debug, Clone, PartialEq)]
pub enum OverrideResult {
    /// Đã sửa; lịch thẻ là lịch của lượt trả lời «Được».
    Done(AnswerOutcome),
    /// Không có lượt này.
    NoLog,
    /// Lượt này không phải lượt mới nhất của thẻ (thẻ đã được trả lời tiếp, lịch đã đi xa hơn).
    NotLatest,
    /// Lượt này đã được sửa rồi.
    AlreadyOverridden,
    /// Lượt này không bị chấm sai (đã từ «Được» trở lên).
    NotWrong,
    /// Lượt ghi trước khi có ảnh chụp thẻ nên không dựng lại lịch được.
    NoSnapshot,
    /// «Em đoán thôi»: lượt này không được chấm là nhớ (đã «Quên»), hoặc là thẻ lật tự chấm.
    NotRemembered,
}

/// Nút «tính là đúng»: ghi thêm một bản sửa (không sửa hay xoá dòng nhật ký gốc) và xếp lại lịch của
/// thẻ như thể lượt đó đã được trả lời «Được» ngay từ đầu. Chỉ sửa được lượt mới nhất của thẻ, và chỉ
/// lượt bị chấm «Quên» hay «Khó». Chạy trong giao dịch của người gọi.
pub fn override_answer(
    conn: &Connection,
    log_id: i64,
    saved_answer: bool,
    now: DateTime<Utc>,
) -> Result<OverrideResult> {
    let Some(log) = amendable(conn, log_id)? else {
        return Ok(OverrideResult::NoLog);
    };
    if let Some(reason) = log.blocked.clone() {
        return Ok(reason);
    }
    // Xem đáp án không phải chấm sai oan. Đã dùng gợi ý thì «tính là đúng» chỉ nâng tới «Khó», như
    // lúc chấm (một câu đúng sau gợi ý không được tính là «Được»). Gợi ý đã lộ một phần đáp án thì
    // lượt đó vẫn là «Quên»: bản sửa chỉ rút lỗi, lịch giữ như cũ.
    let best = if log.revealed {
        Grade::Again
    } else if log.hints_used > 0 {
        Grade::Hard
    } else {
        Grade::Good
    };
    if log.gave_up || log.rating > best.value() || (log.rating == best.value() && !log.revealed) {
        return Ok(OverrideResult::NotWrong);
    }
    rewrite(conn, &log, best, "count_correct", saved_answer, now)
}

/// Lượt trả lời đang xét sửa: dữ liệu cần để dựng lại lịch, kèm lý do không sửa được (nếu có).
struct Amendable {
    log_id: i64,
    card_id: i64,
    rating: i64,
    exercise_type: String,
    answered_at: String,
    before: Option<String>,
    hints_used: i64,
    gave_up: bool,
    revealed: bool,
    blocked: Option<OverrideResult>,
}

fn amendable(conn: &Connection, log_id: i64) -> Result<Option<Amendable>> {
    let row = conn
        .query_row(
            "SELECT card_id, rating, exercise_type, answered_at, card_before, hints_used, gave_up,
                    hint_revealed
             FROM review_log WHERE id = ?1",
            [log_id],
            |r| {
                Ok(Amendable {
                    log_id,
                    card_id: r.get(0)?,
                    rating: r.get(1)?,
                    exercise_type: r.get(2)?,
                    answered_at: r.get(3)?,
                    before: r.get(4)?,
                    hints_used: r.get(5)?,
                    gave_up: r.get(6)?,
                    revealed: r.get(7)?,
                    blocked: None,
                })
            },
        )
        .optional()?;
    let Some(mut log) = row else {
        return Ok(None);
    };
    let done: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM review_override WHERE log_id = ?1)",
        [log_id],
        |r| r.get(0),
    )?;
    let latest: Option<i64> = conn.query_row(
        "SELECT MAX(id) FROM review_log_valid WHERE card_id = ?1",
        [log.card_id],
        |r| r.get(0),
    )?;
    log.blocked = if done || is_void(conn, log_id)? {
        Some(OverrideResult::AlreadyOverridden)
    } else if latest != Some(log_id) {
        Some(OverrideResult::NotLatest)
    } else {
        None
    };
    Ok(Some(log))
}

/// Dựng lại lịch của thẻ từ ảnh chụp trước lượt `log`, chấm lại bằng `best` ở đúng thời điểm trả
/// lời, rồi ghi bản sửa (dòng nhật ký gốc giữ nguyên).
fn rewrite(
    conn: &Connection,
    log: &Amendable,
    best: Grade,
    kind: &str,
    saved_answer: bool,
    now: DateTime<Utc>,
) -> Result<OverrideResult> {
    let (log_id, card_id, rating) = (log.log_id, log.card_id, log.rating);
    let Some(before) = log.before.as_deref() else {
        return Ok(OverrideResult::NoSnapshot);
    };
    let Some(card) = get_card(conn, card_id)? else {
        return Ok(OverrideResult::NoLog);
    };
    let snapshot: CardSnapshot = serde_json::from_str(before)?;
    let restored = snapshot.into_card(card.id, card.item_id, &card.skill)?;
    let at = db::parse_ts(&log.answered_at)?;
    let next = scheduler::schedule(&restored, best, at)?;
    conn.execute(
        "UPDATE review_card SET due = ?2, stability = ?3, difficulty = ?4, elapsed_days = ?5,
             scheduled_days = ?6, reps = ?7, lapses = ?8, state = ?9, last_review = ?10
         WHERE id = ?1",
        params![
            card_id,
            db::ts(next.due),
            next.stability,
            next.difficulty,
            next.elapsed_days,
            next.scheduled_days,
            next.reps,
            next.lapses,
            next.state,
            db::ts(next.last_review)
        ],
    )?;
    conn.execute(
        "INSERT INTO review_override (log_id, old_rating, new_rating, due_after, stability_after,
             difficulty_after, scheduled_days_after, saved_answer, created_at, kind)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            log_id,
            rating,
            best.value(),
            db::ts(next.due),
            next.stability,
            next.difficulty,
            next.scheduled_days,
            saved_answer,
            db::ts(now),
            kind
        ],
    )?;
    Ok(OverrideResult::Done(AnswerOutcome {
        card_id,
        log_id,
        due: next.due,
        state: next.state.to_string(),
        scheduled_days: next.scheduled_days,
    }))
}

/// «Em đoán thôi» (nhanxet 14/12/2026, mục 3.2): câu máy chấm đúng nhưng sếp biết mình chỉ đoán.
/// Ghi bản sửa «Quên» (dòng nhật ký gốc giữ nguyên) và xếp lại lịch như thể đã trả lời «Quên» ngay
/// từ đầu, nên thẻ quay lại sớm và các phép đếm (dùng mức sau sửa) không tính là nhớ. Chỉ lượt mới
/// nhất của thẻ, chỉ câu có máy chấm (thẻ lật đã có 4 nút). Chạy trong giao dịch của người gọi.
pub fn mark_guessed(conn: &Connection, log_id: i64, now: DateTime<Utc>) -> Result<OverrideResult> {
    let Some(log) = amendable(conn, log_id)? else {
        return Ok(OverrideResult::NoLog);
    };
    if let Some(reason) = log.blocked.clone() {
        return Ok(reason);
    }
    if log.exercise_type == "flip" || log.rating <= Grade::Again.value() {
        return Ok(OverrideResult::NotRemembered);
    }
    rewrite(conn, &log, Grade::Again, "guessed", false, now)
}

/// Lượt trả lời đã bị vô hiệu (bài sai đề) chưa.
pub fn is_void(conn: &Connection, log_id: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM review_void WHERE log_id = ?1)",
        [log_id],
        |r| r.get(0),
    )?)
}

/// Mục có lượt trả lời ghi tới lúc `at` mà bị vô hiệu sau lúc đó: lời viết lúc `at` (nhận định, thẻ
/// Coach) đã dựa trên lượt sai đề của các mục này.
pub fn voided_after(conn: &Connection, at: DateTime<Utc>) -> Result<Vec<i64>> {
    let at = db::ts(at);
    let mut stmt = conn.prepare(
        "SELECT DISTINCT c.item_id FROM review_void v
         JOIN review_log l ON l.id = v.log_id JOIN review_card c ON c.id = l.card_id
         WHERE l.answered_at <= ?1 AND v.created_at > ?1
         ORDER BY c.item_id",
    )?;
    let rows = stmt.query_map([at], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Kết quả vô hiệu một lượt trả lời.
#[derive(Debug, Clone, PartialEq)]
pub enum VoidResult {
    /// Đã vô hiệu. `replayed`: số lượt hợp lệ sau đó được chấm lại trên lịch dựng lại; `rescheduled`:
    /// lịch của thẻ đã được dựng lại (lượt ghi trước khi có ảnh chụp thẻ thì giữ lịch hiện tại).
    Done {
        card_id: i64,
        item_id: i64,
        replayed: usize,
        rescheduled: bool,
        due: DateTime<Utc>,
    },
    NoLog,
    AlreadyVoid,
}

fn grade_of(value: i64) -> Grade {
    match value {
        1 => Grade::Again,
        2 => Grade::Hard,
        4 => Grade::Easy,
        _ => Grade::Good,
    }
}

/// Vô hiệu một lượt trả lời vì bài sai đề (nhanxet 14/12/2026, mục 6). Dòng nhật ký gốc giữ để truy
/// vết; lượt bị loại khỏi mọi phép tính (view `review_log_valid`). Lịch FSRS của thẻ được dựng lại từ
/// ảnh chụp ngay trước lượt đó rồi chấm lại lần lượt các lượt hợp lệ sau nó (mức đã sửa nếu có), đúng
/// thời điểm trả lời: lượt ôn hợp lệ lúc 08:05 hay 12:00 sau bài sai đề lúc 08:00 vẫn giữ tác dụng.
/// Thời gian đã học không bị trừ. Chạy trong giao dịch của người gọi.
pub fn void_answer(
    conn: &Connection,
    log_id: i64,
    exercise_id: Option<i64>,
    reason: &str,
    now: DateTime<Utc>,
) -> Result<VoidResult> {
    let row: Option<(i64, Option<String>)> = conn
        .query_row(
            "SELECT card_id, card_before FROM review_log WHERE id = ?1",
            [log_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((card_id, before)) = row else {
        return Ok(VoidResult::NoLog);
    };
    if is_void(conn, log_id)? {
        return Ok(VoidResult::AlreadyVoid);
    }
    let Some(card) = get_card(conn, card_id)? else {
        return Ok(VoidResult::NoLog);
    };
    conn.execute(
        "INSERT INTO review_void (log_id, exercise_id, reason, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![log_id, exercise_id, reason, db::ts(now)],
    )?;
    let Some(before) = before else {
        return Ok(VoidResult::Done {
            card_id,
            item_id: card.item_id,
            replayed: 0,
            rescheduled: false,
            due: card.due,
        });
    };
    let snapshot: CardSnapshot = serde_json::from_str(&before)?;
    let mut state = snapshot.into_card(card.id, card.item_id, &card.skill)?;
    let mut stmt = conn.prepare(
        "SELECT COALESCE((SELECT new_rating FROM review_override WHERE log_id = l.id), l.rating),
                l.answered_at
         FROM review_log_valid l WHERE l.card_id = ?1 AND l.id > ?2 ORDER BY l.id",
    )?;
    let later: Vec<(i64, DateTime<Utc>)> = stmt
        .query_map(params![card_id, log_id], |r| {
            Ok((r.get(0)?, db::ts_col(r, 1)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    for (rating, at) in &later {
        let next = scheduler::schedule(&state, grade_of(*rating), *at)?;
        state = CardRow {
            due: next.due,
            stability: next.stability,
            difficulty: next.difficulty,
            elapsed_days: next.elapsed_days,
            scheduled_days: next.scheduled_days,
            reps: next.reps,
            lapses: next.lapses,
            state: next.state.to_string(),
            last_review: Some(next.last_review),
            ..state
        };
    }
    conn.execute(
        "UPDATE review_card SET due = ?2, stability = ?3, difficulty = ?4, elapsed_days = ?5,
             scheduled_days = ?6, reps = ?7, lapses = ?8, state = ?9, last_review = ?10
         WHERE id = ?1",
        params![
            card_id,
            db::ts(state.due),
            state.stability,
            state.difficulty,
            state.elapsed_days,
            state.scheduled_days,
            state.reps,
            state.lapses,
            state.state,
            state.last_review.map(db::ts)
        ],
    )?;
    Ok(VoidResult::Done {
        card_id,
        item_id: card.item_id,
        replayed: later.len(),
        rescheduled: true,
        due: state.due,
    })
}

/// Số lượt trả lời đã bị vô hiệu.
pub fn void_count(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row("SELECT COUNT(*) FROM review_void", [], |r| r.get(0))?)
}

/// Số dòng bản sửa «tính là đúng» (để test và thống kê).
pub fn override_count(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row("SELECT COUNT(*) FROM review_override", [], |r| r.get(0))?)
}

/// Lượt trả lời của thẻ đã được sửa bằng «tính là đúng» chưa.
pub fn is_overridden(conn: &Connection, log_id: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM review_override WHERE log_id = ?1)",
        [log_id],
        |r| r.get(0),
    )?)
}

/// Một dòng nhật ký trả lời.
#[derive(Debug, Clone, PartialEq)]
pub struct LogRow {
    pub id: i64,
    pub card_id: i64,
    pub rating: i64,
    pub exercise_type: String,
    pub shown_at: DateTime<Utc>,
    pub answered_at: DateTime<Utc>,
    pub response_ms: i64,
}

pub fn logs_of_card(conn: &Connection, card_id: i64) -> Result<Vec<LogRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, card_id, rating, exercise_type, shown_at, answered_at, response_ms
         FROM review_log_valid WHERE card_id = ?1 ORDER BY id",
    )?;
    let rows = stmt.query_map([card_id], |r| {
        Ok(LogRow {
            id: r.get(0)?,
            card_id: r.get(1)?,
            rating: r.get(2)?,
            exercise_type: r.get(3)?,
            shown_at: db::ts_col(r, 4)?,
            answered_at: db::ts_col(r, 5)?,
            response_ms: r.get(6)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn log_count(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row("SELECT COUNT(*) FROM review_log", [], |r| r.get(0))?)
}

/// Số lượt trả lời có mở gợi ý hoặc xem đáp án (thang gợi ý đã thật sự được dùng).
pub fn hinted_answer_count(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM review_log WHERE hints_used > 0 OR gave_up = 1",
        [],
        |r| r.get(0),
    )?)
}

/// Thời gian trả lời của tối đa `limit` lượt gần nhất (mới trước).
pub fn recent_response_ms(conn: &Connection, limit: i64) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare(
        "SELECT response_ms FROM review_log ORDER BY answered_at DESC, id DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map([limit], |r| r.get::<_, i64>(0))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Như [`recent_response_ms`], chỉ các lượt trước lúc `before`: số đo của dự báo chốt theo ngày, để học
/// trong ngày không làm ngày dự kiến nhảy theo từng buổi. Ngày đầu tiên (chưa có lượt nào trước đó) thì
/// dùng các lượt hiện có.
pub fn response_ms_before(
    conn: &Connection,
    before: DateTime<Utc>,
    limit: i64,
) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare(
        "SELECT response_ms FROM review_log WHERE answered_at < ?1
         ORDER BY answered_at DESC, id DESC LIMIT ?2",
    )?;
    let out: Vec<i64> = stmt
        .query_map(params![db::ts(before), limit], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if out.is_empty() {
        return recent_response_ms(conn, limit);
    }
    Ok(out)
}

/// Thời gian giới thiệu một mục mới (trang “Kiến thức mới” trước khi hỏi) khi chưa đo đủ, theo loại
/// [từ, mẫu ngữ pháp, chữ Hán], ở độ khó thường gặp: giả định ban đầu. Mẫu ngữ pháp còn đổi theo cấp
/// ([`default_intro_ms`]).
pub const DEFAULT_INTRO_MS: [i64; 3] = [15_000, 60_000, 25_000];
/// Dưới chừng này lần xem đầy đủ của một loại thì chỉ dùng giả định.
pub const INTRO_MIN_SAMPLES: usize = 5;
/// Từ chừng này lần trở lên, số đo cá nhân được tin nhiều hơn giả định (xem [`intro_weight`]).
pub const INTRO_TRUSTED_SAMPLES: usize = 20;
/// Số đo cá nhân không bao giờ thay hẳn giả định: trọng số tối đa.
pub const INTRO_MAX_WEIGHT: f64 = 0.8;
/// Trung vị lấy trên chừng này lần xem đầy đủ gần nhất mỗi loại.
const INTRO_SAMPLE: i64 = 40;
/// Một lần xem tính tối đa chừng này (để máy trên bàn cả buổi không làm lệch).
pub const MAX_INTRO_MS: i64 = 5 * 60_000;
/// Ngắn hơn chừng này phần thời lượng dự kiến là đọc lướt.
const SKIM_SHARE: f64 = 0.25;
/// Dài hơn chừng này lần thời lượng dự kiến là để trang mở (rời máy): chặn ở mức này.
const LONG_TIMES: i64 = 4;
/// Tỉ lệ cá nhân / dự kiến được chặn trong khoảng này (một vài lần đo lạ không kéo cả loại).
const RATIO_RANGE: (f64, f64) = (0.3, 3.0);
const INTRO_KINDS: [&str; 3] = ["word", "grammar", "kanji"];

/// Chỉ số loại trong [`DEFAULT_INTRO_MS`]: 0 từ, 1 mẫu ngữ pháp, 2 chữ Hán.
pub fn intro_kind_index(kind: &str) -> Option<usize> {
    INTRO_KINDS.iter().position(|k| *k == kind)
}

/// Thời lượng giới thiệu dự kiến của một mục theo loại và cấp JLPT (độ khó). Từ và chữ Hán dùng một
/// mức; mẫu ngữ pháp N3 trở lên nhiều sắc thái hơn nên dài hơn. Đây là giả định ban đầu.
pub fn default_intro_ms(k: usize, level: Option<i64>) -> i64 {
    match (k, level) {
        (1, Some(3)) => 75_000,
        (1, Some(1 | 2)) => 90_000,
        _ => DEFAULT_INTRO_MS[k],
    }
}

/// Trọng số của số đo cá nhân khi có `n` lần xem đầy đủ: 0 dưới [`INTRO_MIN_SAMPLES`], rồi tăng dần
/// (5 lần 0,2; 20 lần 0,5; 40 lần 0,67), không vượt [`INTRO_MAX_WEIGHT`].
pub fn intro_weight(n: usize) -> f64 {
    if n < INTRO_MIN_SAMPLES {
        return 0.0;
    }
    (n as f64 / (n as f64 + INTRO_TRUSTED_SAMPLES as f64)).min(INTRO_MAX_WEIGHT)
}

/// Loại một lần xem theo thời lượng dự kiến của mục: `skip` khi sếp bấm bỏ qua, `skim` khi quá ngắn,
/// `long` khi quá dài (trả thời lượng đã chặn), còn lại `full`.
pub fn classify_intro(ms: i64, expected: i64, skipped: bool) -> (&'static str, i64) {
    let ms = ms.clamp(0, MAX_INTRO_MS);
    if skipped {
        return ("skip", ms);
    }
    if (ms as f64) < expected as f64 * SKIM_SHARE {
        return ("skim", ms);
    }
    let cap = (expected * LONG_TIMES).min(MAX_INTRO_MS);
    if ms > cap {
        return ("long", cap);
    }
    ("full", ms)
}

/// Ghi một lần xem trang giới thiệu (nhật ký thời gian, không phải lượt trả lời). Trả loại đã ghi.
pub fn record_intro(
    conn: &Connection,
    item_id: i64,
    kind: &str,
    level: Option<i64>,
    shown_ms: i64,
    skipped: bool,
    now: DateTime<Utc>,
) -> Result<&'static str> {
    let expected = intro_kind_index(kind)
        .map(|k| default_intro_ms(k, level))
        .unwrap_or(DEFAULT_INTRO_MS[0]);
    let (quality, ms) = classify_intro(shown_ms, expected, skipped);
    conn.execute(
        "INSERT INTO intro_view (item_id, kind, shown_ms, viewed_at, quality, level)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![item_id, kind, ms, db::ts(now), quality, level],
    )?;
    Ok(quality)
}

/// Các lần xem trang giới thiệu có `start <= lúc xem < end`: (lúc xem, mili giây đã chặn trần). Mọi loại
/// lần xem đều là thời gian học thật.
pub fn intros_between(
    conn: &Connection,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<Vec<(DateTime<Utc>, i64)>> {
    let mut stmt = conn.prepare(
        "SELECT viewed_at, shown_ms FROM intro_view WHERE viewed_at >= ?1 AND viewed_at < ?2",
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

/// Thời gian giới thiệu theo loại [từ, mẫu, chữ Hán]: `ms` là thời lượng ở độ khó thường gặp đã hiệu
/// chỉnh, `factor` là hệ số cá nhân đã trộn với giả định (1 = đúng giả định), `samples` là số lần xem
/// đầy đủ, `weight` là phần tin vào số đo cá nhân.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct IntroCost {
    pub ms: [i64; 3],
    pub factor: [f64; 3],
    pub samples: [usize; 3],
    pub weight: [f64; 3],
}

impl IntroCost {
    pub const DEFAULT: IntroCost = IntroCost {
        ms: DEFAULT_INTRO_MS,
        factor: [1.0; 3],
        samples: [0; 3],
        weight: [0.0; 3],
    };

    /// Loại đã có số đo cá nhân góp vào (dù chỉ một phần).
    pub fn measured(&self, k: usize) -> bool {
        self.weight[k] > 0.0
    }

    /// Thời lượng dự kiến của một mục cụ thể: giả định theo cấp nhân hệ số cá nhân.
    pub fn item_ms(&self, k: usize, level: Option<i64>) -> i64 {
        (default_intro_ms(k, level) as f64 * self.factor[k]).round() as i64
    }
}

/// Hiệu chỉnh dần thời gian giới thiệu: mỗi lần xem đầy đủ đổi thành tỉ lệ so với thời lượng dự kiến của
/// chính mục đó (mẫu N2 không so với mẫu N5); trung vị các tỉ lệ (bền với số lạ) được trộn với giả định
/// theo [`intro_weight`]. Lần lướt, bỏ qua, để trang mở quá lâu không dùng để hiệu chỉnh.
pub fn intro_cost(conn: &Connection) -> Result<IntroCost> {
    intro_cost_before(conn, DateTime::<Utc>::MAX_UTC)
}

/// Như [`intro_cost`], chỉ các lần xem trước lúc `before` (số đo của dự báo chốt theo ngày).
pub fn intro_cost_before(conn: &Connection, before: DateTime<Utc>) -> Result<IntroCost> {
    let before = if before == DateTime::<Utc>::MAX_UTC {
        "9999".to_string()
    } else {
        db::ts(before)
    };
    let mut out = IntroCost::DEFAULT;
    for (k, kind) in INTRO_KINDS.iter().enumerate() {
        let mut stmt = conn.prepare(
            "SELECT shown_ms, level FROM intro_view WHERE kind = ?1 AND quality = 'full' AND viewed_at < ?3
             ORDER BY viewed_at DESC, id DESC LIMIT ?2",
        )?;
        let mut ratios: Vec<f64> = stmt
            .query_map(params![kind, INTRO_SAMPLE, before], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?))
            })?
            .map(|row| row.map(|(ms, level)| ms as f64 / default_intro_ms(k, level) as f64))
            .collect::<rusqlite::Result<_>>()?;
        let n = ratios.len();
        let w = intro_weight(n);
        out.samples[k] = n;
        out.weight[k] = w;
        if w > 0.0 {
            ratios.sort_by(|a, b| a.total_cmp(b));
            let r = ratios[n / 2].clamp(RATIO_RANGE.0, RATIO_RANGE.1);
            out.factor[k] = 1.0 - w + w * r;
            out.ms[k] = (DEFAULT_INTRO_MS[k] as f64 * out.factor[k]).round() as i64;
        }
    }
    Ok(out)
}

/// Mục có ít nhất một thẻ ôn (bất kỳ kỹ năng nào).
pub fn items_with_cards(conn: &Connection) -> Result<HashSet<i64>> {
    let mut stmt = conn.prepare("SELECT DISTINCT item_id FROM review_card")?;
    let rows = stmt.query_map([], |r| r.get::<_, i64>(0))?;
    let mut out = HashSet::new();
    for row in rows {
        out.insert(row?);
    }
    Ok(out)
}

/// Mục có thẻ của một kỹ năng.
pub fn items_with_skill(conn: &Connection, skill: Skill) -> Result<HashSet<i64>> {
    let mut stmt = conn.prepare("SELECT item_id FROM review_card WHERE skill = ?1")?;
    let rows = stmt.query_map([skill.as_str()], |r| r.get::<_, i64>(0))?;
    let mut out = HashSet::new();
    for row in rows {
        out.insert(row?);
    }
    Ok(out)
}

/// Mục mà thẻ của mọi kỹ năng trong `skills` đều đã «vững» (xem [`CardRow::is_solid`]).
pub fn items_solid_in(conn: &Connection, skills: &[Skill]) -> Result<HashSet<i64>> {
    let mut out: Option<HashSet<i64>> = None;
    for skill in skills {
        let mut stmt = conn.prepare(
            "SELECT item_id FROM review_card
             WHERE skill = ?1 AND state != 'new' AND scheduled_days >= ?2",
        )?;
        let rows = stmt.query_map(params![skill.as_str(), SOLID_DAYS], |r| r.get::<_, i64>(0))?;
        let mut set = HashSet::new();
        for row in rows {
            set.insert(row?);
        }
        out = Some(match out {
            None => set,
            Some(prev) => prev.intersection(&set).copied().collect(),
        });
    }
    Ok(out.unwrap_or_default())
}

/// Thẻ của một mục theo kỹ năng.
pub fn card_of(conn: &Connection, item_id: i64, skill: Skill) -> Result<Option<CardRow>> {
    Ok(conn
        .query_row(
            &format!("SELECT {CARD_COLUMNS} FROM review_card WHERE item_id = ?1 AND skill = ?2"),
            params![item_id, skill.as_str()],
            read_card,
        )
        .optional()?)
}

/// Một lượt trả lời trong một buổi học, kèm mục của thẻ.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionLog {
    pub card_id: i64,
    pub item_id: i64,
    pub rating: i64,
    /// Đây là lượt đầu tiên của cả mục (chưa thẻ nào của mục từng được ôn), không phải của riêng thẻ.
    pub first_of_item: bool,
    pub response_ms: i64,
}

/// Mục đã có lượt ôn nào (của bất kỳ thẻ nào) chưa. Thẻ mới mở của mục đã ôn (như «nhìn nghĩa nhớ
/// từ») không làm mục thành «mới».
pub fn item_reviewed(conn: &Connection, item_id: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM review_log_valid l JOIN review_card c ON c.id = l.card_id
                        WHERE c.item_id = ?1)",
        [item_id],
        |r| r.get(0),
    )?)
}

/// Số lượt trả lời ghi trong một buổi học.
pub fn session_answer_count(conn: &Connection, session_id: i64) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM review_log WHERE session_id = ?1",
        [session_id],
        |r| r.get(0),
    )?)
}

/// Mọi lượt trả lời ghi trong một buổi học, theo thứ tự ghi.
pub fn logs_of_session(conn: &Connection, session_id: i64) -> Result<Vec<SessionLog>> {
    let mut stmt = conn.prepare(
        "SELECT l.card_id, c.item_id,
                COALESCE((SELECT new_rating FROM review_override WHERE log_id = l.id), l.rating),
                l.response_ms,
                NOT EXISTS (SELECT 1 FROM review_log_valid l2 JOIN review_card c2 ON c2.id = l2.card_id
                            WHERE c2.item_id = c.item_id AND l2.id < l.id)
         FROM review_log_valid l JOIN review_card c ON c.id = l.card_id
         WHERE l.session_id = ?1 ORDER BY l.id",
    )?;
    let rows = stmt.query_map([session_id], |r| {
        Ok(SessionLog {
            card_id: r.get(0)?,
            item_id: r.get(1)?,
            rating: r.get(2)?,
            response_ms: r.get(3)?,
            first_of_item: r.get(4)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Mốc 5: số liệu cho bộ xếp lộ trình và phần động lực (chỉ đọc)

/// Một lượt trả lời kèm mục và kỹ năng của thẻ; `rating` là mức đã sửa («tính là đúng») nếu có.
#[derive(Debug, Clone, PartialEq)]
pub struct AnswerRow {
    pub log_id: i64,
    pub card_id: i64,
    pub item_id: i64,
    pub skill: String,
    pub state_before: String,
    pub rating: i64,
    /// Dạng bài của lượt (`review_log.exercise_type`): `flip` là thẻ lật tự chấm, còn lại là bài có chấm.
    pub exercise_type: String,
    pub response_ms: i64,
    pub answered_at: DateTime<Utc>,
    pub session_id: Option<i64>,
    /// Số gợi ý đã dùng trước khi trả lời (0–2).
    pub hints_used: i64,
    /// Đã bấm «Xem đáp án».
    pub gave_up: bool,
}

/// Lượt trả lời đầu tiên từng ghi (ngày sếp bắt đầu học); `None` khi chưa học lần nào.
pub fn first_answer_at(conn: &Connection) -> Result<Option<DateTime<Utc>>> {
    Ok(conn
        .query_row(
            "SELECT answered_at FROM review_log ORDER BY answered_at, id LIMIT 1",
            [],
            |r| db::ts_col(r, 0),
        )
        .optional()?)
}

/// Số lượt ôn diễn ra sau một khoảng nghỉ ít nhất `min_days` ngày kể từ lượt trước của cùng thẻ
/// (bằng chứng lịch ôn đã chạy qua những khoảng dài, không chỉ trong ngày).
pub fn spaced_review_count(conn: &Connection, min_days: i64) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM (
             SELECT julianday(answered_at)
                    - julianday(LAG(answered_at) OVER (PARTITION BY card_id ORDER BY answered_at, id)) AS gap
             FROM review_log_valid
         ) WHERE gap >= ?1",
        [min_days],
        |r| r.get(0),
    )?)
}

const ANSWER_ROW_SQL: &str = "SELECT l.id, l.card_id, c.item_id, c.skill, l.state_before,
            COALESCE((SELECT new_rating FROM review_override WHERE log_id = l.id), l.rating),
            l.exercise_type, l.response_ms, l.answered_at, l.session_id,
            l.hints_used, l.gave_up
     FROM review_log_valid l JOIN review_card c ON c.id = l.card_id";

fn answer_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<AnswerRow> {
    Ok(AnswerRow {
        log_id: r.get(0)?,
        card_id: r.get(1)?,
        item_id: r.get(2)?,
        skill: r.get(3)?,
        state_before: r.get(4)?,
        rating: r.get(5)?,
        exercise_type: r.get(6)?,
        response_ms: r.get(7)?,
        answered_at: db::ts_col(r, 8)?,
        session_id: r.get(9)?,
        hints_used: r.get(10)?,
        gave_up: r.get(11)?,
    })
}

/// Toàn bộ lượt trả lời (không giới hạn thời gian) của các mục `ids`, theo thứ tự ghi. Dùng khi việc
/// thiếu dữ liệu không được coi là bằng chứng (trạng thái lỗ hổng).
pub fn answers_of_items(conn: &Connection, ids: &[i64]) -> Result<Vec<AnswerRow>> {
    let mut out = Vec::new();
    for chunk in ids.chunks(400) {
        let marks = vec!["?"; chunk.len()].join(",");
        let mut stmt = conn.prepare(&format!(
            "{ANSWER_ROW_SQL} WHERE c.item_id IN ({marks}) ORDER BY l.id"
        ))?;
        let rows = stmt.query_map(rusqlite::params_from_iter(chunk.iter()), answer_row)?;
        for row in rows {
            out.push(row?);
        }
    }
    out.sort_by_key(|a| a.log_id);
    Ok(out)
}

/// Lượt trả lời có `from <= answered_at < to`, theo thứ tự ghi.
pub fn answers_between(
    conn: &Connection,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<Vec<AnswerRow>> {
    let mut stmt = conn.prepare_cached(&format!(
        "{ANSWER_ROW_SQL} WHERE l.answered_at >= ?1 AND l.answered_at < ?2 ORDER BY l.id"
    ))?;
    let rows = stmt.query_map(params![db::ts(from), db::ts(to)], answer_row)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Lượt trả lời của một buổi học, theo thứ tự ghi (kèm gợi ý đã dùng).
pub fn answers_of_session(conn: &Connection, session_id: i64) -> Result<Vec<AnswerRow>> {
    let mut stmt = conn.prepare_cached(&format!(
        "{ANSWER_ROW_SQL} WHERE l.session_id = ?1 ORDER BY l.id"
    ))?;
    let rows = stmt.query_map([session_id], answer_row)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Lịch sử «khoảng ôn» của một thẻ: sau mỗi lượt trả lời, lịch giãn bao nhiêu ngày (mức đã sửa nếu
/// lượt đó được «tính là đúng»). Dựng lại được độ vững ở bất kỳ ngày nào mà không cần bảng chụp số liệu.
#[derive(Debug, Clone, PartialEq)]
pub struct CardHistory {
    pub card_id: i64,
    pub item_id: i64,
    pub skill: String,
    /// (lúc trả lời, số ngày lịch giãn sau lượt đó), theo thời gian.
    pub points: Vec<(DateTime<Utc>, i64)>,
}

impl CardHistory {
    /// Thẻ đã «vững» vào lúc `t` (lượt gần nhất trước `t` hẹn từ [`SOLID_DAYS`] ngày).
    pub fn solid_at(&self, t: DateTime<Utc>) -> bool {
        self.points
            .iter()
            .rev()
            .find(|(at, _)| *at <= t)
            .is_some_and(|(_, days)| *days >= SOLID_DAYS)
    }
}

/// Lịch sử khoảng ôn của mọi thẻ đã có lượt trả lời.
pub fn card_histories(conn: &Connection) -> Result<Vec<CardHistory>> {
    let mut stmt = conn.prepare(
        "SELECT l.card_id, c.item_id, c.skill, l.answered_at,
                COALESCE((SELECT scheduled_days_after FROM review_override WHERE log_id = l.id),
                         l.scheduled_days_after)
         FROM review_log_valid l JOIN review_card c ON c.id = l.card_id
         ORDER BY l.card_id, l.answered_at, l.id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, String>(2)?,
            db::ts_col(r, 3)?,
            r.get::<_, i64>(4)?,
        ))
    })?;
    let mut out: Vec<CardHistory> = Vec::new();
    for row in rows {
        let (card, item, skill, at, days) = row?;
        match out.last_mut() {
            Some(h) if h.card_id == card => h.points.push((at, days)),
            _ => out.push(CardHistory {
                card_id: card,
                item_id: item,
                skill,
                points: vec![(at, days)],
            }),
        }
    }
    Ok(out)
}

/// Lần trả lời đầu tiên của từng mục (bất kỳ thẻ nào).
pub fn first_answer_by_item(
    conn: &Connection,
) -> Result<std::collections::HashMap<i64, DateTime<Utc>>> {
    let mut stmt = conn.prepare(
        "SELECT c.item_id, MIN(l.answered_at) FROM review_log_valid l
         JOIN review_card c ON c.id = l.card_id GROUP BY c.item_id",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, db::ts_col(r, 1)?)))?;
    let mut out = std::collections::HashMap::new();
    for row in rows {
        let (id, at) = row?;
        out.insert(id, at);
    }
    Ok(out)
}

/// Số lượt ôn lại (thẻ đã học trước đó) nhớ được: mức (đã sửa) «Được» hoặc «Dễ».
pub fn recalled_count(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM review_log_valid l
         WHERE l.state_before != 'new'
           AND COALESCE((SELECT new_rating FROM review_override WHERE log_id = l.id), l.rating) >= 3",
        [],
        |r| r.get(0),
    )?)
}

/// Lượt trả lời gần nhất trước `before`.
pub fn last_answer_before(
    conn: &Connection,
    before: DateTime<Utc>,
) -> Result<Option<DateTime<Utc>>> {
    Ok(conn
        .query_row(
            "SELECT answered_at FROM review_log WHERE answered_at < ?1
             ORDER BY answered_at DESC, id DESC LIMIT 1",
            [db::ts(before)],
            |r| db::ts_col(r, 0),
        )
        .optional()?)
}

/// Số lượt trả lời của mọi thẻ thuộc một mục trước thời điểm `before`.
pub fn answers_before_count(conn: &Connection, item_id: i64, before: DateTime<Utc>) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM review_log_valid l JOIN review_card c ON c.id = l.card_id
         WHERE c.item_id = ?1 AND l.answered_at < ?2",
        params![item_id, db::ts(before)],
        |r| r.get(0),
    )?)
}

/// Mức (đã sửa) của tối đa `n` lượt gần nhất của mọi thẻ thuộc một mục, mới trước.
pub fn last_ratings(conn: &Connection, item_id: i64, n: i64) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare(
        "SELECT COALESCE((SELECT new_rating FROM review_override WHERE log_id = l.id), l.rating)
         FROM review_log_valid l JOIN review_card c ON c.id = l.card_id
         WHERE c.item_id = ?1 ORDER BY l.answered_at DESC, l.id DESC LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![item_id, n], |r| r.get::<_, i64>(0))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{self, ItemSpec};
    use chrono::{Duration, TimeZone};

    fn t0() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 1, 2, 0, 0).unwrap()
    }

    #[test]
    fn intro_cost_blends_in_the_measured_ratio_step_by_step() {
        let (conn, id) = setup();
        assert_eq!(intro_cost(&conn).unwrap(), IntroCost::DEFAULT);
        let at = |i: i64| t0() + Duration::minutes(i);
        // Lần lướt, bỏ qua, để trang mở quá lâu: ghi lại nhưng không dùng để hiệu chỉnh.
        let q = |ms, skip, i| record_intro(&conn, id, "word", Some(5), ms, skip, at(i)).unwrap();
        assert_eq!(q(2_000, false, 0), "skim");
        assert_eq!(q(9_000, true, 1), "skip");
        assert_eq!(q(3_600_000, false, 2), "long");
        assert_eq!(
            intros_between(&conn, at(0), at(3)).unwrap()[2].1,
            60_000,
            "trần là bốn lần dự kiến"
        );
        for i in 0..4 {
            assert_eq!(q(30_000, false, 10 + i), "full");
        }
        // Bốn lần đầy đủ: chưa đủ, vẫn là giả định ban đầu.
        let c = intro_cost(&conn).unwrap();
        assert_eq!((c.ms[0], c.samples[0], c.measured(0)), (15_000, 4, false));
        // Lần thứ năm: trộn 20% số đo (gấp đôi dự kiến) vào giả định.
        q(30_000, false, 20);
        let c = intro_cost(&conn).unwrap();
        assert!((c.weight[0] - 0.2).abs() < 1e-9);
        assert_eq!(c.ms[0], 18_000);
        assert_eq!(c.ms[1], DEFAULT_INTRO_MS[1]);
        // Hai mươi lần: một nửa.
        for i in 0..15 {
            q(30_000, false, 30 + i);
        }
        let c = intro_cost(&conn).unwrap();
        assert!((c.weight[0] - 0.5).abs() < 1e-9);
        assert_eq!(c.ms[0], 22_500);
        assert!(intro_weight(10_000) <= INTRO_MAX_WEIGHT);
    }

    #[test]
    fn grammar_intro_time_follows_the_pattern_level() {
        assert_eq!(default_intro_ms(1, Some(5)), 60_000);
        assert_eq!(default_intro_ms(1, Some(3)), 75_000);
        assert_eq!(default_intro_ms(1, Some(2)), 90_000);
        assert_eq!(default_intro_ms(0, Some(1)), 15_000);
        // Một mẫu N2 đọc 90 giây là đúng dự kiến, không làm mẫu N5 thành 90 giây.
        let (conn, id) = setup();
        for i in 0..5 {
            record_intro(
                &conn,
                id,
                "grammar",
                Some(2),
                90_000,
                false,
                t0() + Duration::minutes(i),
            )
            .unwrap();
        }
        let c = intro_cost(&conn).unwrap();
        assert_eq!(c.item_ms(1, Some(5)), 60_000);
        assert_eq!(c.item_ms(1, Some(2)), 90_000);
    }

    fn setup() -> (Connection, i64) {
        let conn = db::open_in_memory().unwrap();
        let id = content::upsert_item(
            &conn,
            &ItemSpec {
                lang: content::LANG_JA,
                kind: content::KIND_WORD,
                key: "学生|がくせい",
                jlpt_level: Some(5),
                is_common: true,
                sort_rank: None,
                source_ref: None,
            },
            &db::ts(t0()),
        )
        .unwrap();
        (conn, id)
    }

    fn ans(grade: Grade, at: DateTime<Utc>) -> Answer {
        Answer {
            grade,
            shown_at: at - Duration::milliseconds(4200),
            response_ms: 4200,
            exercise_type: "flip".into(),
            session_id: None,
        }
    }

    #[test]
    fn new_card_is_due_immediately_and_created_once() {
        let (conn, item) = setup();
        let a = ensure_card(&conn, item, Skill::Meaning, t0()).unwrap();
        let b = ensure_card(&conn, item, Skill::Meaning, t0() + Duration::hours(1)).unwrap();
        assert_eq!(a, b);
        let due = due_cards(&conn, t0()).unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].state, "new");
    }

    #[test]
    fn next_intervals_match_what_answering_would_schedule() {
        let (mut conn, item) = setup();
        let mut now = t0();
        // Thẻ mới, rồi thẻ đang học, rồi thẻ đã ôn nhiều lần: mỗi giai đoạn đều phải khớp.
        for step in 0..5 {
            let card_id = ensure_card(&conn, item, Skill::Meaning, now).unwrap();
            let card = get_card(&conn, card_id).unwrap().unwrap();
            let preview = next_intervals(&card, now).unwrap();
            for (grade, secs) in [
                (Grade::Again, preview.again),
                (Grade::Hard, preview.hard),
                (Grade::Good, preview.good),
                (Grade::Easy, preview.easy),
            ] {
                // Trả lời thử trên bản sao của thẻ trong DB trong bộ nhớ riêng.
                let (mut c2, item2) = setup();
                let id2 = ensure_card(&c2, item2, Skill::Meaning, now).unwrap();
                c2.execute(
                    "UPDATE review_card SET due = ?2, stability = ?3, difficulty = ?4,
                         elapsed_days = ?5, scheduled_days = ?6, reps = ?7, lapses = ?8,
                         state = ?9, last_review = ?10 WHERE id = ?1",
                    params![
                        id2,
                        db::ts(card.due),
                        card.stability,
                        card.difficulty,
                        card.elapsed_days,
                        card.scheduled_days,
                        card.reps,
                        card.lapses,
                        card.state,
                        card.last_review.map(db::ts)
                    ],
                )
                .unwrap();
                let out = answer(&mut c2, id2, &ans(grade, now), now)
                    .unwrap()
                    .unwrap();
                assert_eq!(
                    (out.due - now).num_seconds(),
                    secs,
                    "bước {step}, mức {grade:?}"
                );
            }
            // Xem trước không được đổi thẻ.
            assert_eq!(get_card(&conn, card_id).unwrap().unwrap(), card);
            assert!(preview.again <= preview.hard && preview.hard <= preview.good);
            assert!(preview.good <= preview.easy);
            // Đi tiếp: trả lời «Được» đúng lúc đến hạn.
            let out = answer(&mut conn, card_id, &ans(Grade::Good, now), now)
                .unwrap()
                .unwrap();
            now = out.due;
        }
    }

    #[test]
    fn again_and_good_give_different_due() {
        let (mut conn, item) = setup();
        let again = ensure_card(&conn, item, Skill::Meaning, t0()).unwrap();
        let good = ensure_card(&conn, item, Skill::Reading, t0()).unwrap();
        let a = answer(&mut conn, again, &ans(Grade::Again, t0()), t0())
            .unwrap()
            .unwrap();
        let g = answer(&mut conn, good, &ans(Grade::Good, t0()), t0())
            .unwrap()
            .unwrap();
        assert_ne!(a.due, g.due);
        assert!(g.due > a.due, "Được phải hẹn muộn hơn Quên");
        assert!(a.due > t0());
    }

    #[test]
    fn interval_grows_with_repeated_good_answers() {
        let (mut conn, item) = setup();
        let card = ensure_card(&conn, item, Skill::Meaning, t0()).unwrap();
        let mut at = t0();
        let mut gaps = Vec::new();
        for _ in 0..4 {
            let out = answer(&mut conn, card, &ans(Grade::Good, at), at)
                .unwrap()
                .unwrap();
            gaps.push(out.due - at);
            at = out.due;
        }
        assert!(gaps[3] > gaps[0], "khoảng cách ôn phải giãn ra: {gaps:?}");
        assert_eq!(get_card(&conn, card).unwrap().unwrap().reps, 4);
    }

    #[test]
    fn answering_one_skill_leaves_the_other_untouched() {
        let (mut conn, item) = setup();
        let meaning = ensure_card(&conn, item, Skill::Meaning, t0()).unwrap();
        let reading = ensure_card(&conn, item, Skill::Reading, t0()).unwrap();
        let before = get_card(&conn, reading).unwrap().unwrap();
        answer(&mut conn, meaning, &ans(Grade::Easy, t0()), t0())
            .unwrap()
            .unwrap();
        let after = get_card(&conn, reading).unwrap().unwrap();
        assert_eq!(before, after);
        assert_ne!(get_card(&conn, meaning).unwrap().unwrap().state, "new");
    }

    #[test]
    fn every_answer_is_logged_with_response_time() {
        let (mut conn, item) = setup();
        let card = ensure_card(&conn, item, Skill::Meaning, t0()).unwrap();
        answer(&mut conn, card, &ans(Grade::Again, t0()), t0())
            .unwrap()
            .unwrap();
        let later = t0() + Duration::minutes(5);
        answer(&mut conn, card, &ans(Grade::Good, later), later)
            .unwrap()
            .unwrap();
        let logs = logs_of_card(&conn, card).unwrap();
        assert_eq!(logs.len(), 2);
        assert_eq!(logs[0].rating, 1);
        assert_eq!(logs[1].rating, 3);
        assert!(logs.iter().all(|l| l.response_ms == 4200));
        assert_eq!(logs[1].answered_at, later);
        assert_eq!(logs[1].shown_at, later - Duration::milliseconds(4200));
        assert_eq!(logs[0].exercise_type, "flip");
    }

    #[test]
    fn review_log_rejects_update_and_delete() {
        let (mut conn, item) = setup();
        let card = ensure_card(&conn, item, Skill::Meaning, t0()).unwrap();
        answer(&mut conn, card, &ans(Grade::Good, t0()), t0())
            .unwrap()
            .unwrap();
        assert!(conn
            .execute("UPDATE review_log SET rating = 4", [])
            .is_err());
        assert!(conn.execute("DELETE FROM review_log", []).is_err());
        assert_eq!(log_count(&conn).unwrap(), 1);
    }

    #[test]
    fn unknown_card_returns_none() {
        let (mut conn, _) = setup();
        assert!(answer(&mut conn, 999, &ans(Grade::Good, t0()), t0())
            .unwrap()
            .is_none());
        assert_eq!(log_count(&conn).unwrap(), 0);
    }

    #[test]
    fn skill_names_round_trip() {
        for s in [
            Skill::Meaning,
            Skill::Reading,
            Skill::Recall,
            Skill::Kanji,
            Skill::Usage,
        ] {
            assert_eq!(Skill::parse(s.as_str()), Some(s));
        }
        assert_eq!(Skill::parse("grammar"), None);
        assert_eq!(Skill::parse("usage"), Some(Skill::Usage));
    }

    #[test]
    fn retrievability_drops_over_time_and_new_cards_have_none() {
        let (mut conn, item) = setup();
        let card = ensure_card(&conn, item, Skill::Meaning, t0()).unwrap();
        assert!(get_card(&conn, card)
            .unwrap()
            .unwrap()
            .retrievability(t0())
            .is_none());
        answer(&mut conn, card, &ans(Grade::Good, t0()), t0())
            .unwrap()
            .unwrap();
        let row = get_card(&conn, card).unwrap().unwrap();
        let soon = row.retrievability(t0() + Duration::hours(1)).unwrap();
        let late = row.retrievability(t0() + Duration::days(30)).unwrap();
        assert!(soon > late, "{soon} > {late}");
        assert!((0.0..=1.0).contains(&soon) && (0.0..=1.0).contains(&late));
    }

    #[test]
    fn solid_means_interval_of_a_week() {
        let (mut conn, item) = setup();
        let card = ensure_card(&conn, item, Skill::Meaning, t0()).unwrap();
        assert!(!get_card(&conn, card).unwrap().unwrap().is_solid());
        let mut at = t0();
        for _ in 0..8 {
            let out = answer(&mut conn, card, &ans(Grade::Good, at), at)
                .unwrap()
                .unwrap();
            at = out.due;
        }
        let row = get_card(&conn, card).unwrap().unwrap();
        assert!(row.scheduled_days >= SOLID_DAYS, "{}", row.scheduled_days);
        assert!(row.is_solid());
    }

    /// Thẻ trong lịch ôn: ôn lần cuối lúc `last`, hẹn lại sau `days` ngày.
    fn scheduled(conn: &Connection, item: i64, last: DateTime<Utc>, days: i64) -> i64 {
        let id = ensure_card(conn, item, Skill::Meaning, last).unwrap();
        conn.execute(
            "UPDATE review_card SET due = ?2, stability = ?3, difficulty = 5.0, scheduled_days = ?3,
                 reps = 2, state = 'review', last_review = ?4 WHERE id = ?1",
            params![id, db::ts(last + Duration::days(days)), days, db::ts(last)],
        )
        .unwrap();
        id
    }

    /// Giờ `h` (địa phương) của ngày thứ `d` kể từ ngày gốc.
    fn local(d: i64, h: i64) -> DateTime<Utc> {
        day_start_utc(local_day(t0()) + Duration::days(d)) + Duration::hours(h)
    }

    #[test]
    fn cards_due_later_today_are_gathered_in_the_morning() {
        let (conn, item) = setup();
        let id = scheduled(&conn, item, local(0, 20), 3);
        assert!(
            due_today(&conn, local(2, 23)).unwrap().is_empty(),
            "ngày trước chưa tới lượt"
        );
        let morning = local(3, 7);
        assert!(due_cards(&conn, morning).unwrap().is_empty());
        let got: Vec<i64> = due_today(&conn, morning)
            .unwrap()
            .iter()
            .map(|c| c.id)
            .collect();
        assert_eq!(got, [id]);
    }

    #[test]
    fn same_day_steps_and_late_night_reviews_are_not_gathered() {
        let (mut conn, item) = setup();
        // Bước học trong ngày giữ đúng giờ hẹn.
        let id = ensure_card(&conn, item, Skill::Reading, local(0, 8)).unwrap();
        let at = local(0, 8);
        let out = answer(&mut conn, id, &ans(Grade::Good, at), at)
            .unwrap()
            .unwrap();
        assert!(out.due > at && local_day(out.due) == local_day(at));
        assert!(due_today(&conn, at).unwrap().is_empty());
        assert_eq!(due_today(&conn, out.due).unwrap().len(), 1);
        let (conn, item) = setup();
        // Ôn lúc 23 giờ, hẹn 1 ngày: chưa hỏi lại ngay sau nửa đêm, đủ giờ nghỉ thì gom.
        scheduled(&conn, item, local(0, 23), 1);
        assert!(due_today(&conn, local(1, 1)).unwrap().is_empty());
        assert_eq!(due_today(&conn, local(1, 7)).unwrap().len(), 1);
    }

    #[test]
    fn a_gathered_review_counts_as_on_time() {
        for (days, hour) in [(1, 7), (1, 19), (4, 7)] {
            let (mut early, item) = setup();
            let a = scheduled(&early, item, local(0, 20), days);
            let (mut on_time, item2) = setup();
            let b = scheduled(&on_time, item2, local(0, 20), days);
            let now = local(days, hour);
            let x = answer(&mut early, a, &ans(Grade::Good, now), now)
                .unwrap()
                .unwrap();
            let due = local(days, 20);
            let y = answer(&mut on_time, b, &ans(Grade::Good, due), due)
                .unwrap()
                .unwrap();
            assert_eq!(x.scheduled_days, y.scheduled_days);
            let (x, y) = (
                get_card(&early, a).unwrap().unwrap(),
                get_card(&on_time, b).unwrap().unwrap(),
            );
            assert!((x.stability - y.stability).abs() < 1e-9);
            assert!(x.stability > days as f64, "độ ổn định phải tăng");
            assert_eq!(x.last_review, Some(now), "giờ ôn thật giữ nguyên");
        }
    }

    #[test]
    fn reviewing_a_bit_earlier_each_day_still_spreads_the_card() {
        let (mut conn, item) = setup();
        let id = scheduled(&conn, item, local(0, 20), 1);
        let mut day = 1;
        for i in 0..4 {
            let now = local(day, 18 - 2 * i);
            assert_eq!(due_today(&conn, now).unwrap().len(), 1, "lượt {i}");
            let out = answer(&mut conn, id, &ans(Grade::Good, now), now)
                .unwrap()
                .unwrap();
            day += out.scheduled_days;
        }
        assert!(get_card(&conn, id).unwrap().unwrap().scheduled_days > 7);
    }
}
