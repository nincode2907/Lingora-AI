//! Đề xuất chiến lược của Coach (`coach_proposal`): chờ sếp duyệt, áp dụng trong 7–14 ngày, hết hạn
//! thì thành `expired`, được đánh giá lại thì thành `evaluated`.
//!
//! Giới hạn của một đề xuất do code kiểm (`planner::strategy`): tỉ lệ là số nguyên tổng 100, mỗi phần
//! 10–70, mỗi loại đổi tối đa 20 điểm, thời gian 7–14 ngày. Đề xuất «phương pháp» chỉ là chữ, áp dụng
//! dưới dạng ghi chú. Duyệt đề xuất tỉ lệ thì `planner::strategy::activate` ghi tỉ lệ đang áp dụng.

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};

use super::{EvidenceItem, PENDING_PROPOSAL_DAYS};
use crate::planner::{day_key, strategy};
use crate::{db, planner};

pub const KIND_MIX: &str = "mix";
pub const KIND_METHOD: &str = "method";

pub const STATUS_PENDING: &str = "pending";
pub const STATUS_ACCEPTED: &str = "accepted";
pub const STATUS_REJECTED: &str = "rejected";
pub const STATUS_EXPIRED: &str = "expired";
pub const STATUS_EVALUATED: &str = "evaluated";

/// Đề xuất như API trả.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProposalView {
    pub id: i64,
    pub title: String,
    pub rationale: String,
    pub evidence: Value,
    pub change: Value,
    pub duration_days: i64,
    pub status: String,
    pub created_at: String,
    pub decided_at: Option<String>,
    pub evaluation: Option<Value>,
    /// Mức quyền (`approval` với mọi đề xuất hiện có).
    pub level: String,
    pub starts_on: Option<String>,
    pub ends_on: Option<String>,
}

const COLUMNS: &str = "id, kind, title, rationale, evidence, change, duration_days, status, \
                       created_at, decided_at, evaluation, level, starts_on, ends_on";

fn parse_json(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or(Value::Null)
}

fn read(r: &rusqlite::Row<'_>) -> rusqlite::Result<(String, ProposalView)> {
    let evidence: String = r.get(4)?;
    let change: String = r.get(5)?;
    let evaluation: Option<String> = r.get(10)?;
    Ok((
        r.get(1)?,
        ProposalView {
            id: r.get(0)?,
            title: r.get(2)?,
            rationale: r.get(3)?,
            evidence: parse_json(&evidence),
            change: parse_json(&change),
            duration_days: r.get(6)?,
            status: r.get(7)?,
            created_at: r.get(8)?,
            decided_at: r.get(9)?,
            evaluation: evaluation.map(|e| parse_json(&e)),
            level: r.get(11)?,
            starts_on: r.get(12)?,
            ends_on: r.get(13)?,
        },
    ))
}

/// Chữ «thay đổi» theo dạng API.
pub fn mix_change(current: strategy::Mix, proposed: strategy::Mix) -> Value {
    json!({ "type": "mix", "current": current, "proposed": proposed })
}

pub fn method_change(text: &str) -> Value {
    json!({ "type": "method", "text": text })
}

pub struct NewProposal<'a> {
    pub kind: &'a str,
    pub title: &'a str,
    pub rationale: &'a str,
    pub evidence: &'a [EvidenceItem],
    pub change: &'a Value,
    pub duration_days: i64,
    pub week_start: Option<&'a str>,
    pub job_id: Option<i64>,
}

/// Lưu một đề xuất mới (chờ duyệt). Người gọi đã kiểm giới hạn.
pub fn insert(conn: &Connection, p: &NewProposal<'_>, now: &str) -> Result<i64> {
    conn.execute(
        "INSERT INTO coach_proposal (kind, level, title, rationale, evidence, change,
                                     duration_days, status, week_start, job_id, created_at)
         VALUES (?1, 'approval', ?2, ?3, ?4, ?5, ?6, 'pending', ?7, ?8, ?9)",
        params![
            p.kind,
            p.title,
            p.rationale,
            serde_json::to_string(p.evidence)?,
            p.change.to_string(),
            p.duration_days,
            p.week_start,
            p.job_id,
            now
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn get(conn: &Connection, id: i64) -> Result<Option<ProposalView>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM coach_proposal WHERE id = ?1"),
            [id],
            read,
        )
        .optional()?
        .map(|(_, v)| v))
}

fn list_where(conn: &Connection, filter: &str) -> Result<Vec<ProposalView>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM coach_proposal WHERE {filter} ORDER BY created_at DESC, id DESC"
    ))?;
    let rows = stmt.query_map([], read)?;
    Ok(rows
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .map(|(_, v)| v)
        .collect())
}

/// (chờ duyệt, lịch sử). Lịch sử gồm mọi đề xuất đã quyết hoặc hết hạn, mới trước.
pub fn lists(conn: &Connection) -> Result<(Vec<ProposalView>, Vec<ProposalView>)> {
    Ok((
        list_where(conn, "status = 'pending'")?,
        list_where(conn, "status != 'pending'")?,
    ))
}

pub fn has_pending(conn: &Connection) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM coach_proposal WHERE status = 'pending')",
        [],
        |r| r.get(0),
    )?)
}

/// Đề xuất đang áp dụng (đã duyệt, chưa hết hạn) vào ngày `today`.
pub fn active(conn: &Connection, today: NaiveDate) -> Result<Option<ProposalView>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {COLUMNS} FROM coach_proposal
                 WHERE status = 'accepted' AND starts_on <= ?1 AND ends_on > ?1
                 ORDER BY id DESC LIMIT 1"
            ),
            [day_key(today)],
            read,
        )
        .optional()?
        .map(|(_, v)| v))
}

/// Dọn hạn: đề xuất đã duyệt quá ngày kết thúc thành `expired` (chờ đánh giá); đề xuất chờ duyệt quá
/// [`PENDING_PROPOSAL_DAYS`] ngày thành `expired` (chưa từng áp dụng). Trả số dòng đã đổi.
pub fn expire(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<usize> {
    let a = conn.execute(
        "UPDATE coach_proposal SET status = 'expired'
         WHERE status = 'accepted' AND ends_on <= ?1",
        [day_key(today)],
    )?;
    let cutoff = db::ts(now - Duration::days(PENDING_PROPOSAL_DAYS));
    let b = conn.execute(
        "UPDATE coach_proposal SET status = 'expired'
         WHERE status = 'pending' AND created_at < ?1",
        [cutoff],
    )?;
    Ok(a + b)
}

/// Lý do không duyệt, từ chối được.
#[derive(Debug, Clone, PartialEq)]
pub enum DecideError {
    NotFound,
    /// Đề xuất không còn chờ duyệt (đã quyết, hết hạn…); kèm trạng thái hiện tại.
    NotPending(String),
}

fn pending_row(conn: &Connection, id: i64) -> Result<Result<(String, ProposalView), DecideError>> {
    let row = conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM coach_proposal WHERE id = ?1"),
            [id],
            read,
        )
        .optional()?;
    Ok(match row {
        None => Err(DecideError::NotFound),
        Some((_, v)) if v.status != STATUS_PENDING => Err(DecideError::NotPending(v.status)),
        Some(r) => Ok(r),
    })
}

/// Sếp duyệt: áp dụng từ `today` trong `duration_days` ngày. Đề xuất tỉ lệ thì ghi tỉ lệ đang áp dụng
/// (đề xuất cùng loại đang áp dụng khác kết thúc hôm nay). Chỉ đề xuất đang chờ mới duyệt được.
pub fn accept(
    conn: &Connection,
    id: i64,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Result<ProposalView, DecideError>> {
    expire(conn, now, today)?;
    let (kind, view) = match pending_row(conn, id)? {
        Ok(r) => r,
        Err(e) => return Ok(Err(e)),
    };
    let ends = today + Duration::days(view.duration_days);
    // Đề xuất cùng loại đang áp dụng bị thay: kết thúc hôm nay để đánh giá được đúng quãng đã áp dụng.
    conn.execute(
        "UPDATE coach_proposal SET status = 'expired', ends_on = ?2
         WHERE status = 'accepted' AND kind = ?1",
        params![kind, day_key(today)],
    )?;
    conn.execute(
        "UPDATE coach_proposal SET status = 'accepted', decided_at = ?2, starts_on = ?3, ends_on = ?4
         WHERE id = ?1",
        params![id, db::ts(now), day_key(today), day_key(ends)],
    )?;
    if kind == KIND_MIX {
        let proposed: strategy::Mix =
            serde_json::from_value(view.change.get("proposed").cloned().unwrap_or(Value::Null))?;
        strategy::activate(conn, id, proposed, today, view.duration_days)?;
    }
    Ok(Ok(get(conn, id)?.unwrap_or(view)))
}

/// Sếp từ chối: giữ nguyên chiến lược hiện có.
pub fn reject(
    conn: &Connection,
    id: i64,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Result<ProposalView, DecideError>> {
    expire(conn, now, today)?;
    let (_, view) = match pending_row(conn, id)? {
        Ok(r) => r,
        Err(e) => return Ok(Err(e)),
    };
    conn.execute(
        "UPDATE coach_proposal SET status = 'rejected', decided_at = ?2 WHERE id = ?1",
        params![id, db::ts(now)],
    )?;
    Ok(Ok(get(conn, id)?.unwrap_or(view)))
}

/// Đề xuất đã áp dụng xong (`expired`, từng được duyệt) mà chưa đánh giá: ứng viên cho lần tổng kết
/// tuần. Trả đề xuất kết thúc gần nhất.
pub fn awaiting_evaluation(conn: &Connection) -> Result<Option<ProposalView>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {COLUMNS} FROM coach_proposal
                 WHERE status = 'expired' AND starts_on IS NOT NULL AND evaluation IS NULL
                 ORDER BY ends_on DESC, id DESC LIMIT 1"
            ),
            [],
            read,
        )
        .optional()?
        .map(|(_, v)| v))
}

/// Ghi kết quả đánh giá và đưa đề xuất sang `evaluated`.
pub fn set_evaluation(conn: &Connection, id: i64, evaluation: &Value) -> Result<()> {
    conn.execute(
        "UPDATE coach_proposal SET status = 'evaluated', evaluation = ?2
         WHERE id = ?1 AND status IN ('expired', 'accepted')",
        params![id, evaluation.to_string()],
    )?;
    Ok(())
}

/// Đề xuất đã đánh giá có kết luận `verdict` (cho phần «cách làm đã hiệu quả / chưa»).
pub fn evaluated_with(conn: &Connection, verdict: &str) -> Result<Vec<ProposalView>> {
    let all = list_where(conn, "status = 'evaluated'")?;
    Ok(all
        .into_iter()
        .filter(|p| {
            p.evaluation
                .as_ref()
                .and_then(|e| e.get("verdict"))
                .and_then(Value::as_str)
                == Some(verdict)
        })
        .collect())
}

/// Tỉ lệ «hiện tại» để so khi đề xuất: tỉ lệ đang áp dụng nếu có, không thì suy từ số thẻ mới dự kiến
/// mỗi ngày `[từ, mẫu, chữ Hán]` (đơn vị mục; một từ có hai thẻ).
pub fn current_mix(
    conn: &Connection,
    today: NaiveDate,
    planned_items: [f64; 3],
) -> Result<strategy::Mix> {
    if let Some(m) = strategy::active_mix(conn, today)? {
        return Ok(m);
    }
    let [w, g, k] = planned_items;
    // Nhịp có phần lẻ: nhân lên trước khi làm tròn để mẫu «hai ngày một» không thành 0.
    Ok(strategy::Mix::from_cards(
        [w * 2.0, g, k].map(|n| (n * 100.0).round() as i64),
    ))
}

/// Ngày địa phương của một mốc UTC dạng chuỗi lưu trong CSDL.
pub fn local_day_of(ts: &str) -> Option<NaiveDate> {
    db::parse_ts(ts).ok().map(planner::local_day)
}
