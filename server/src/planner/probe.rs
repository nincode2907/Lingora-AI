//! Câu dò (Mốc 5): mỗi buổi (một lượt «Ôn tập», một buổi 5 phút) xen 1–[`PROBES_PER_SESSION`] câu
//! chọn đáp án cho mục «đã biết» (bài dò đúng, sếp đánh dấu). Câu đã xếp hôm nay mà chưa trả lời
//! được hỏi trước ở buổi kế tiếp. Câu dựng từ dữ liệu đã lưu như bài dò đầu vào
//! (`assessment::placement::question_for`), không gọi AI.
//!
//! Trả lời sai thì mục quay lại lịch học: trạng thái về «đang học», có thẻ ôn (thẻ chưa có thì tạo;
//! thẻ đã học thì đến hạn ngay như sau một lượt «Quên», nhật ký ôn cũ giữ nguyên), ghi lý do vào
//! `plan_pick`, và mục thành lỗ hổng cho tới khi vững lại.
//!
//! Câu thăm dò (Knowledge Radar, `purpose = explore`): cùng bảng, hỏi mục chưa học do
//! `planner::radar` chọn. Sai không tính là lỗi: không đưa mục vào lịch học, không thành lỗ hổng.
//!
//! Bảng: `probe`.

use std::collections::HashSet;

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use super::{day_key, record_pick, WORD_SKILLS};
use crate::assessment::placement::{self, PublicQuestion, Question};
use crate::content::{self, KIND_GRAMMAR, KIND_KANJI, KIND_WORD};
use crate::db;
use crate::memory::{self, Skill};
use crate::profile::{self, ItemState};

/// Số câu dò tối đa mỗi buổi «Ôn tập» (buổi 5 phút: 1 câu).
pub const PROBES_PER_SESSION: usize = 2;
/// Mục đã dò (hoặc đúng ở bài dò đầu vào) trong khoảng này thì chưa dò lại.
pub const PROBE_AGAIN_AFTER_DAYS: i64 = 30;
/// Loại lần chọn khi câu dò sai đưa mục về lịch học.
pub const PICK_PROBE: &str = "probe";
/// Câu dò lại mục «đã biết».
pub const PURPOSE_VERIFY: &str = "verify";
/// Câu thăm dò mục chưa học (Knowledge Radar).
pub const PURPOSE_EXPLORE: &str = "explore";

/// Một câu dò đang mở, như giao diện cần.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProbeCard {
    pub id: i64,
    pub question: PublicQuestion,
    /// [`PURPOSE_VERIFY`] hoặc [`PURPOSE_EXPLORE`].
    pub purpose: &'static str,
}

fn open_today(conn: &Connection, today: NaiveDate, purpose: &str) -> Result<Vec<(i64, Question)>> {
    let mut stmt = conn.prepare(
        "SELECT id, question FROM probe WHERE local_day = ?1 AND answered_at IS NULL AND purpose = ?2
         ORDER BY id",
    )?;
    let rows = stmt.query_map(params![day_key(today), purpose], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, q) = row?;
        if let Ok(q) = serde_json::from_str::<Question>(&q) {
            out.push((id, q));
        }
    }
    Ok(out)
}

fn probed_since(conn: &Connection, since: DateTime<Utc>) -> Result<HashSet<i64>> {
    let mut stmt = conn.prepare("SELECT DISTINCT item_id FROM probe WHERE created_at >= ?1")?;
    let rows = stmt.query_map([db::ts(since)], |r| r.get::<_, i64>(0))?;
    let mut out = HashSet::new();
    for row in rows {
        out.insert(row?);
    }
    Ok(out)
}

/// Mục «đã biết» có thể dò: từ, mẫu hoặc kanji còn trong dữ liệu gốc, chưa dò và chưa đúng ở bài dò
/// trong [`PROBE_AGAIN_AFTER_DAYS`] ngày. Thứ tự giả ngẫu nhiên theo ngày (cùng ngày cho cùng thứ tự).
fn candidates(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<Vec<i64>> {
    let since = now - Duration::days(PROBE_AGAIN_AFTER_DAYS);
    let recent = probed_since(conn, since)?;
    let verified = placement::verified_since(conn, since)?;
    let retired = content::retired_items(conn)?;
    let salt = i64::from(today.format("%j").to_string().parse::<i32>().unwrap_or(0));
    let mut ids: Vec<i64> = profile::goal::all_states(conn)?
        .into_iter()
        .filter(|(id, s)| {
            *s == ItemState::KnownBefore
                && !recent.contains(id)
                && !verified.contains(id)
                && !retired.contains(id)
        })
        .map(|(id, _)| id)
        .collect();
    ids.sort_by_key(|id| {
        (
            (id.wrapping_mul(2_654_435_761) + salt * 7919) % 1_000_003,
            *id,
        )
    });
    Ok(ids)
}

/// Câu dò cho một buổi, tối đa `want` câu: câu đã xếp hôm nay mà chưa trả lời trước, thiếu thì xếp
/// thêm. Không giới hạn theo ngày: buổi sau trong ngày vẫn có câu khi còn mục «đã biết» chưa dò. Không
/// có mục nào dò được thì trả rỗng.
pub fn todays(
    conn: &Connection,
    now: DateTime<Utc>,
    today: NaiveDate,
    want: usize,
) -> Result<Vec<ProbeCard>> {
    let candidates = candidates(conn, now, today)?;
    open_or_add(conn, now, today, want, PURPOSE_VERIFY, &candidates)
}

/// Câu thăm dò cho một buổi, tối đa `want` câu, từ các mục `items` (thứ tự ưu tiên do
/// `planner::radar` chọn): câu đã xếp hôm nay mà chưa trả lời được hỏi trước.
pub fn explore_todays(
    conn: &Connection,
    now: DateTime<Utc>,
    today: NaiveDate,
    want: usize,
    items: &[i64],
) -> Result<Vec<ProbeCard>> {
    open_or_add(conn, now, today, want, PURPOSE_EXPLORE, items)
}

fn open_or_add(
    conn: &Connection,
    now: DateTime<Utc>,
    today: NaiveDate,
    want: usize,
    purpose: &'static str,
    candidates: &[i64],
) -> Result<Vec<ProbeCard>> {
    let mut out: Vec<ProbeCard> = open_today(conn, today, purpose)?
        .into_iter()
        .map(|(id, q)| ProbeCard {
            id,
            question: q.public(),
            purpose,
        })
        .collect();
    if out.len() >= want {
        out.truncate(want);
        return Ok(out);
    }
    for &item in candidates {
        if out.len() >= want {
            break;
        }
        let Some(q) =
            placement::question_for(conn, item, item.wrapping_add(now.timestamp() / 86_400))?
        else {
            continue;
        };
        conn.execute(
            "INSERT INTO probe (item_id, local_day, question, created_at, purpose)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                item,
                day_key(today),
                serde_json::to_string(&q)?,
                db::ts(now),
                purpose
            ],
        )?;
        out.push(ProbeCard {
            id: conn.last_insert_rowid(),
            question: q.public(),
            purpose,
        });
    }
    Ok(out)
}

/// Kết quả trả lời một câu dò.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProbeOutcome {
    pub probe_id: i64,
    pub item_id: i64,
    pub correct: bool,
    pub expected: String,
    /// Mọi phương án được tính là đúng (một nghĩa có thể chứa "; " nên giao diện không tách `expected`).
    pub expected_list: Vec<String>,
    /// Câu sai: mục đã quay lại lịch học.
    pub reopened: bool,
    /// [`PURPOSE_VERIFY`] hoặc [`PURPOSE_EXPLORE`].
    pub purpose: String,
    /// Câu thăm dò này làm Knowledge Radar xác nhận mục (người gọi điền).
    pub radar_confirmed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeError {
    NotFound,
    AlreadyAnswered,
}

/// Trả lời câu dò (`choice` = `None` là «Không biết»). Sai thì mục quay lại lịch học (xem đầu tệp).
/// Chạy trong giao dịch của người gọi.
#[allow(clippy::too_many_arguments)]
pub fn answer(
    conn: &Connection,
    probe_id: i64,
    choice: Option<&str>,
    response_ms: i64,
    session_id: Option<i64>,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<std::result::Result<ProbeOutcome, ProbeError>> {
    let row: Option<(i64, String, Option<String>, String)> = conn
        .query_row(
            "SELECT item_id, question, answered_at, purpose FROM probe WHERE id = ?1",
            [probe_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let Some((item, q, answered, purpose)) = row else {
        return Ok(Err(ProbeError::NotFound));
    };
    if answered.is_some() {
        return Ok(Err(ProbeError::AlreadyAnswered));
    }
    let q: Question = serde_json::from_str(&q)?;
    let choice = choice.map(str::trim).filter(|c| !c.is_empty());
    let correct = q.is_correct(choice);
    conn.execute(
        "UPDATE probe SET answered_at = ?2, choice = ?3, correct = ?4, response_ms = ?5, session_id = ?6
         WHERE id = ?1",
        params![
            probe_id,
            db::ts(now),
            choice,
            correct as i64,
            response_ms.max(0),
            session_id
        ],
    )?;
    let mut reopened = false;
    // Câu thăm dò sai: mục chưa học thì chưa biết là bình thường, không đưa vào lịch học.
    if !correct && purpose == PURPOSE_VERIFY {
        let reason = format!(
            "Câu dò sai: “{}” trước đó đánh dấu “đã biết”, nay quay lại lịch học và là lỗ hổng cần lấp.",
            q.prompt
        );
        reopened = reopen_item(conn, item, &q.kind, &reason, now, today)?;
        if reopened {
            super::radar::note_reopened(conn, item, now)?;
        }
    }
    Ok(Ok(ProbeOutcome {
        probe_id,
        item_id: item,
        correct,
        expected: q.expected,
        expected_list: q.accepted,
        reopened,
        purpose,
        radar_confirmed: false,
    }))
}

/// Đưa một mục «đã biết» về lịch học sau một lỗi mới (câu dò sai, hay làm thử sai ở mục Knowledge
/// Radar đã xác nhận): thẻ chưa có thì tạo (đến hạn ngay); thẻ đã học (kể cả thẻ đang hẹn lịch dài)
/// đến hạn ngay và không còn «vững» (`memory::lapse_card`), nhật ký cũ giữ nguyên. Ghi `reason` vào
/// `plan_pick`. Mục đã bị bỏ thì giữ nguyên.
pub fn reopen_item(
    conn: &Connection,
    item: i64,
    kind: &str,
    reason: &str,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<bool> {
    if profile::state_of(conn, item)? == Some(ItemState::Dropped) {
        return Ok(false);
    }
    profile::set_state(conn, item, ItemState::Learning, now)?;
    let skills: &[Skill] = match kind {
        KIND_WORD => &WORD_SKILLS,
        KIND_GRAMMAR => &[Skill::Usage],
        KIND_KANJI => &[Skill::Kanji],
        _ => &[],
    };
    for s in skills {
        if !memory::create_card_if_missing(conn, item, *s, now)? {
            if let Some(card) = memory::card_of(conn, item, *s)? {
                memory::lapse_card(conn, card.id, now)?;
            }
        }
    }
    record_pick(conn, item, reason, PICK_PROBE, now, today)?;
    Ok(true)
}

/// Mọi câu dò lại mục «đã biết» đã trả lời: (mục, đúng, lúc trả lời). Dùng để tính lỗ hổng; câu
/// thăm dò không tính (sai ở mục chưa học không phải lỗ hổng).
pub fn results(conn: &Connection) -> Result<Vec<(i64, bool, String)>> {
    let mut stmt = conn.prepare(
        "SELECT item_id, correct, answered_at FROM probe
         WHERE answered_at IS NOT NULL AND purpose = 'verify'
         ORDER BY answered_at, id",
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

/// Một lượt trả lời câu dò: (lúc trả lời, mili giây, buổi học).
pub type AnswerTime = (DateTime<Utc>, i64, Option<i64>);

/// Thời gian trả lời câu dò từ `since`.
pub fn answer_times(conn: &Connection, since: DateTime<Utc>) -> Result<Vec<AnswerTime>> {
    let mut stmt = conn.prepare(
        "SELECT answered_at, response_ms, session_id FROM probe
         WHERE answered_at IS NOT NULL AND answered_at >= ?1",
    )?;
    let rows = stmt.query_map([db::ts(since)], |r| {
        Ok((
            db::ts_col(r, 0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, Option<i64>>(2)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Tổng mili giây (mỗi câu tối đa 60 giây) và số câu dò đã trả lời trong một buổi học.
pub fn session_time(conn: &Connection, session_id: i64) -> Result<(i64, i64)> {
    Ok(conn.query_row(
        "SELECT COALESCE(SUM(MIN(response_ms, ?2)), 0), COUNT(*) FROM probe
         WHERE session_id = ?1 AND answered_at IS NOT NULL",
        params![session_id, memory::MAX_COUNTED_MS],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?)
}

/// Số câu dò trả lời trong ngày.
pub fn answered_on(conn: &Connection, today: NaiveDate) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM probe WHERE local_day = ?1 AND answered_at IS NOT NULL",
        [day_key(today)],
        |r| r.get(0),
    )?)
}

/// Một lượt trả lời câu thăm dò: (mục, đúng, lúc trả lời, ngày học).
pub type ExploreResult = (i64, bool, DateTime<Utc>, String);

/// Các câu thăm dò đã trả lời từ `since` (cả mọi mục), theo thời gian.
pub fn explore_results(conn: &Connection, since: DateTime<Utc>) -> Result<Vec<ExploreResult>> {
    let mut stmt = conn.prepare(
        "SELECT item_id, correct, answered_at, local_day FROM probe
         WHERE purpose = 'explore' AND answered_at IS NOT NULL AND answered_at >= ?1
         ORDER BY answered_at, id",
    )?;
    let rows = stmt.query_map([db::ts(since)], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, bool>(1)?,
            db::ts_col(r, 2)?,
            r.get::<_, String>(3)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Mục đã có câu thăm dò từ `since` (đã hoặc chưa trả lời).
pub fn explored_since(conn: &Connection, since: DateTime<Utc>) -> Result<HashSet<i64>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT item_id FROM probe WHERE purpose = 'explore' AND created_at >= ?1",
    )?;
    let rows = stmt.query_map([db::ts(since)], |r| r.get::<_, i64>(0))?;
    let mut out = HashSet::new();
    for row in rows {
        out.insert(row?);
    }
    Ok(out)
}

/// Các câu thăm dò đã trả lời của một mục, theo thời gian.
pub fn explore_results_of(conn: &Connection, item: i64) -> Result<Vec<ExploreResult>> {
    let mut stmt = conn.prepare(
        "SELECT item_id, correct, answered_at, local_day FROM probe
         WHERE purpose = 'explore' AND answered_at IS NOT NULL AND item_id = ?1
         ORDER BY answered_at, id",
    )?;
    let rows = stmt.query_map([item], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, bool>(1)?,
            db::ts_col(r, 2)?,
            r.get::<_, String>(3)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}
