//! Living Roadmap (nhanxet 14/12/2026 vòng sau, mục 2): ảnh chụp dự báo mỗi ngày (`forecast_snapshot`)
//! và câu thông báo khi ngày dự kiến đạt mục tiêu đổi đáng kể so với ảnh chụp trước.
//!
//! - Mỗi ngày một dòng `daily`, ghi đè trong ngày (giữ trạng thái cuối ngày); thêm một dòng `change` khi
//!   giả định đổi (mục tiêu, số phút mỗi ngày, số ngày học mỗi tuần, phiên bản thuật toán). Không ghi
//!   sau mỗi câu trả lời: chỉ tính lại khi có lượt trả lời mới kể từ lần chụp trước.
//! - Chỉ so hai ảnh chụp cùng giả định chính (cùng mục tiêu, số phút, số ngày học, phiên bản thuật
//!   toán). Đổi giả định thì không so (câu thông báo sẽ quy nhầm nguyên nhân).
//! - Câu thông báo không khẳng định nguyên nhân: ngày sớm hơn có thể do học thêm, do tốc độ trả lời
//!   hay tỉ lệ nhớ được hiệu chỉnh, do FSRS đổi lịch. Code chỉ nêu các con số đã đo (số kiến thức ngoài
//!   kế hoạch hôm nay, giả định tính đã hiệu chỉnh hay chưa), không gọi AI.

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use super::{daily_quota, eta, finalized, forecast, introduced_by_day, pace, Plan};
use crate::db;
use crate::memory;
use crate::planner::score::Context;
use crate::profile::goal;

/// Phiên bản thuật toán dự báo. Tăng khi đổi cách tính ngày dự kiến: ảnh chụp khác phiên bản không
/// được đem ra so.
pub const FORECAST_VERSION: i64 = 4;

/// Ngày dự kiến đổi ít nhất chừng này ngày mới thông báo (đổi 1 ngày là dao động thường).
pub const MIN_SHIFT_DAYS: i64 = 2;

/// Một ảnh chụp dự báo.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ForecastSnapshot {
    pub snapshot_date: NaiveDate,
    pub kind: String,
    pub forecast_version: i64,
    pub goal_id: i64,
    pub daily_minutes: i64,
    /// Nhịp thật, có phần lẻ; hai ảnh chụp so được với nhau khi cùng số ngày làm tròn.
    pub study_days_per_week: f64,
    pub remaining_items: i64,
    pub review_backlog: i64,
    pub estimated_completion: Option<NaiveDate>,
    pub confidence_level: String,
    pub input_hash: String,
    pub new_items_today: i64,
    pub beyond_plan_today: i64,
    pub recall_percent: i64,
    pub ms_per_card: i64,
    pub updated_at: DateTime<Utc>,
}

impl ForecastSnapshot {
    /// Cùng giả định chính (so được với nhau).
    fn comparable(&self, other: &ForecastSnapshot) -> bool {
        self.forecast_version == other.forecast_version
            && self.goal_id == other.goal_id
            && self.daily_minutes == other.daily_minutes
            && self.study_days_per_week.round() == other.study_days_per_week.round()
    }
}

/// FNV-1a 64 bit: ổn định giữa các bản Rust (khác `DefaultHasher`).
fn fnv(text: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// Mã băm các giả định tính: hai ảnh chụp cùng mã thì khác nhau chỉ vì tiến độ học (phạm vi còn lại,
/// thẻ ôn), không vì tốc độ trả lời hay tỉ lệ nhớ được hiệu chỉnh.
pub fn input_hash(s: &ForecastSnapshot) -> String {
    fnv(&format!(
        "v{}|g{}|m{}|d{}|r{}|ms{}",
        s.forecast_version,
        s.goal_id,
        s.daily_minutes,
        s.study_days_per_week,
        s.recall_percent,
        // Làm tròn 0,5 giây: dao động nhỏ của thời gian trả lời không tính là đổi giả định.
        (s.ms_per_card + 250) / 500 * 500
    ))
}

const COLUMNS: &str = "snapshot_date, kind, forecast_version, goal_id, daily_minutes,
    study_days_per_week, remaining_items, review_backlog, estimated_completion, confidence_level,
    input_hash, new_items_today, beyond_plan_today, recall_percent, ms_per_card, updated_at";

fn read(r: &rusqlite::Row<'_>) -> rusqlite::Result<ForecastSnapshot> {
    let day = |i: usize| -> rusqlite::Result<Option<NaiveDate>> {
        let t: Option<String> = r.get(i)?;
        Ok(t.and_then(|t| t.parse().ok()))
    };
    Ok(ForecastSnapshot {
        snapshot_date: day(0)?.unwrap_or_default(),
        kind: r.get(1)?,
        forecast_version: r.get(2)?,
        goal_id: r.get(3)?,
        daily_minutes: r.get(4)?,
        study_days_per_week: r.get(5)?,
        remaining_items: r.get(6)?,
        review_backlog: r.get(7)?,
        estimated_completion: day(8)?,
        confidence_level: r.get(9)?,
        input_hash: r.get(10)?,
        new_items_today: r.get(11)?,
        beyond_plan_today: r.get(12)?,
        recall_percent: r.get(13)?,
        ms_per_card: r.get(14)?,
        updated_at: db::ts_col(r, 15)?,
    })
}

/// Ảnh chụp `daily` của một ngày.
pub fn daily(conn: &Connection, day: NaiveDate) -> Result<Option<ForecastSnapshot>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {COLUMNS} FROM forecast_snapshot WHERE kind = 'daily' AND snapshot_date = ?1"
            ),
            [day.to_string()],
            read,
        )
        .optional()?)
}

/// Mọi ảnh chụp `daily` từ ngày `from`, theo ngày (cho biểu đồ và để kiểm).
pub fn daily_since(conn: &Connection, from: NaiveDate) -> Result<Vec<ForecastSnapshot>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM forecast_snapshot WHERE kind = 'daily' AND snapshot_date >= ?1
         ORDER BY snapshot_date"
    ))?;
    let rows = stmt.query_map([from.to_string()], read)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn latest(conn: &Connection) -> Result<Option<ForecastSnapshot>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM forecast_snapshot ORDER BY id DESC LIMIT 1"),
            [],
            read,
        )
        .optional()?)
}

/// Ghi ảnh chụp: dòng `daily` của ngày được ghi đè; giả định chính khác ảnh chụp gần nhất thì thêm một
/// dòng `change` (lúc đổi mục tiêu, số phút…).
pub fn record(conn: &Connection, snap: &ForecastSnapshot, now: DateTime<Utc>) -> Result<()> {
    let at = db::ts(now);
    let values = |kind: &str| -> Vec<Box<dyn rusqlite::ToSql>> {
        vec![
            Box::new(snap.snapshot_date.to_string()),
            Box::new(kind.to_string()),
            Box::new(snap.forecast_version),
            Box::new(snap.goal_id),
            Box::new(snap.daily_minutes),
            Box::new(snap.study_days_per_week),
            Box::new(snap.remaining_items),
            Box::new(snap.review_backlog),
            Box::new(snap.estimated_completion.map(|d| d.to_string())),
            Box::new(snap.confidence_level.clone()),
            Box::new(snap.input_hash.clone()),
            Box::new(snap.new_items_today),
            Box::new(snap.beyond_plan_today),
            Box::new(snap.recall_percent),
            Box::new(snap.ms_per_card),
            Box::new(at.clone()),
        ]
    };
    let insert = |kind: &str| -> Result<()> {
        let v = values(kind);
        conn.execute(
            &format!(
                "INSERT INTO forecast_snapshot ({COLUMNS}, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?16)"
            ),
            rusqlite::params_from_iter(v.iter().map(|b| b.as_ref())),
        )?;
        Ok(())
    };
    if latest(conn)?.is_some_and(|prev| !prev.comparable(snap)) {
        insert("change")?;
    }
    let updated = {
        let v = values("daily");
        conn.execute(
            "UPDATE forecast_snapshot SET forecast_version = ?3, goal_id = ?4, daily_minutes = ?5,
                 study_days_per_week = ?6, remaining_items = ?7, review_backlog = ?8,
                 estimated_completion = ?9, confidence_level = ?10, input_hash = ?11,
                 new_items_today = ?12, beyond_plan_today = ?13, recall_percent = ?14,
                 ms_per_card = ?15, updated_at = ?16
             WHERE snapshot_date = ?1 AND kind = ?2",
            rusqlite::params_from_iter(v.iter().map(|b| b.as_ref())),
        )?
    };
    if updated == 0 {
        insert("daily")?;
    }
    Ok(())
}

/// Lúc dữ liệu học đổi lần gần nhất: lượt trả lời mới nhất hoặc lần vô hiệu một lượt (bài sai đề).
fn last_change_at(conn: &Connection) -> Result<Option<DateTime<Utc>>> {
    let t: Option<String> = conn.query_row(
        "SELECT MAX(t) FROM (SELECT MAX(answered_at) AS t FROM review_log
                             UNION ALL SELECT MAX(created_at) FROM review_void)",
        [],
        |r| r.get(0),
    )?;
    Ok(t.and_then(|t| db::parse_ts(&t).ok()))
}

/// Ghi ảnh chụp từ các phần lộ trình vừa tính (màn Lộ trình đã tính sẵn, không mô phỏng lại).
#[allow(clippy::too_many_arguments)]
pub(super) fn record_from(
    conn: &Connection,
    g: &goal::Goal,
    plan: &Plan,
    basis: &forecast::Basis,
    est: Option<NaiveDate>,
    planned_items: i64,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<()> {
    let [rw, rg, rk] = plan.pool.counts();
    let new_today: i64 = introduced_by_day(conn, today, today)?.values().sum();
    let mut snap = ForecastSnapshot {
        snapshot_date: today,
        kind: "daily".into(),
        forecast_version: FORECAST_VERSION,
        goal_id: g.id,
        daily_minutes: g.minutes_per_day,
        study_days_per_week: basis.days_per_week,
        remaining_items: (rw + rg + rk) as i64,
        review_backlog: memory::due_today(conn, now)?.len() as i64,
        estimated_completion: est,
        confidence_level: basis.confidence.level.to_string(),
        input_hash: String::new(),
        new_items_today: new_today,
        beyond_plan_today: (new_today - planned_items).max(0),
        recall_percent: (basis.recall.rate * 100.0).round() as i64,
        ms_per_card: basis.ms_per_card,
        updated_at: now,
    };
    snap.input_hash = input_hash(&snap);
    record(conn, &snap, now)
}

/// Chụp lại dự báo của hôm nay nếu cần: chưa có ảnh chụp của ngày, mục tiêu hay số phút đã đổi, hoặc
/// có lượt trả lời mới (hay lượt bị vô hiệu) sau lần chụp trước. Không có mục tiêu hay lộ trình chưa
/// chốt thì bỏ qua. Trả `true` khi đã chụp lại.
pub fn refresh(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<bool> {
    let Some(g) = goal::current_goal(conn)? else {
        return Ok(false);
    };
    if !finalized(conn)? {
        return Ok(false);
    }
    if let Some(s) = daily(conn, today)? {
        let fresh = s.goal_id == g.id
            && s.daily_minutes == g.minutes_per_day
            && s.forecast_version == FORECAST_VERSION
            && last_change_at(conn)?.is_none_or(|t| t <= s.updated_at);
        if fresh {
            return Ok(false);
        }
    }
    let quota = daily_quota(conn, now, today)?;
    let ctx = Context::load(conn, &g)?;
    let pace = pace(conn, &g, &quota, today)?;
    let basis = forecast::Basis::from_ctx(conn, g.clone(), &ctx, now)?;
    let plan = Plan::load(conn, &ctx, &quota, &basis, today)?;
    let est = eta(&g, &plan, &pace, today).date;
    record_from(
        conn,
        &g,
        &plan,
        &basis,
        est,
        quota.planned_items(),
        now,
        today,
    )?;
    Ok(true)
}

/// Thay đổi dự báo so với ảnh chụp cùng giả định gần nhất của một ngày trước.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ForecastChange {
    /// `earlier` (sớm hơn) hoặc `later` (muộn hơn).
    pub direction: &'static str,
    pub days: i64,
    pub previous_date: NaiveDate,
    pub previous: NaiveDate,
    pub current: NaiveDate,
    pub beyond_plan_today: i64,
    pub daily_minutes: i64,
    /// Tốc độ trả lời hay tỉ lệ nhớ đã được hiệu chỉnh giữa hai ảnh chụp (mã băm giả định khác).
    pub recalibrated: bool,
    pub title: String,
    /// Câu đầu: ngày cũ, ngày mới.
    pub summary: String,
    /// Các câu sau (số liệu đi kèm, không quy nguyên nhân); thẻ ở màn Lộ trình chỉ hiện phần này vì đã
    /// vẽ hai ngày.
    pub notes: Vec<String>,
    /// `summary` và `notes` nối lại (cho Coach và nơi chỉ hiện chữ).
    pub message: String,
    pub caveat: String,
}

/// Câu thông báo khi ngày dự kiến của hôm nay đổi từ [`MIN_SHIFT_DAYS`] ngày trở lên so với ảnh chụp
/// cùng giả định gần nhất trước hôm nay. `None` khi chưa đủ hai ảnh chụp so được, hay đổi ít.
pub fn change(conn: &Connection, today: NaiveDate) -> Result<Option<ForecastChange>> {
    let Some(cur) = daily(conn, today)? else {
        return Ok(None);
    };
    let Some(current) = cur.estimated_completion else {
        return Ok(None);
    };
    let prev = conn
        .query_row(
            &format!(
                "SELECT {COLUMNS} FROM forecast_snapshot
                 WHERE kind = 'daily' AND snapshot_date < ?1 AND forecast_version = ?2
                   AND goal_id = ?3 AND daily_minutes = ?4 AND ROUND(study_days_per_week) = ROUND(?5)
                   AND estimated_completion IS NOT NULL
                 ORDER BY snapshot_date DESC LIMIT 1"
            ),
            params![
                today.to_string(),
                cur.forecast_version,
                cur.goal_id,
                cur.daily_minutes,
                cur.study_days_per_week
            ],
            read,
        )
        .optional()?;
    // Giả định chính đổi sau ảnh chụp đó (có dòng `change` ở giữa) thì không so.
    let Some(prev) = prev else {
        return Ok(None);
    };
    let Some(previous) = prev.estimated_completion else {
        return Ok(None);
    };
    let changed_between: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM forecast_snapshot
                        WHERE kind = 'change' AND snapshot_date > ?1 AND snapshot_date <= ?2)",
        params![prev.snapshot_date.to_string(), today.to_string()],
        |r| r.get(0),
    )?;
    if changed_between {
        return Ok(None);
    }
    let shift = (previous - current).num_days();
    if shift.abs() < MIN_SHIFT_DAYS {
        return Ok(None);
    }
    Ok(Some(describe(&prev, &cur, previous, current, today)))
}

fn describe(
    prev: &ForecastSnapshot,
    cur: &ForecastSnapshot,
    previous: NaiveDate,
    current: NaiveDate,
    today: NaiveDate,
) -> ForecastChange {
    let shift = (previous - current).num_days();
    let earlier = shift > 0;
    let days = shift.abs();
    let since = if prev.snapshot_date == today - Duration::days(1) {
        "hôm qua".to_string()
    } else {
        format!("ngày {}", prev.snapshot_date.format("%d/%m"))
    };
    let recalibrated = prev.input_hash != cur.input_hash;
    let fmt = |d: NaiveDate| d.format("%d/%m/%Y").to_string();
    let summary = format!(
        "Dự báo mới {} {days} ngày so với {since}: {} → {}.",
        if earlier { "sớm hơn" } else { "muộn hơn" },
        fmt(previous),
        fmt(current)
    );
    let mut notes = Vec::new();
    if cur.beyond_plan_today > 0 {
        notes.push(format!(
            "Hôm nay sếp cũng đã học thêm {} kiến thức ngoài kế hoạch.",
            cur.beyond_plan_today
        ));
    }
    if !earlier && cur.review_backlog > prev.review_backlog {
        notes.push(format!(
            "Thẻ ôn tồn: {} → {}.",
            prev.review_backlog, cur.review_backlog
        ));
    }
    if recalibrated {
        notes.push(
            "Tốc độ trả lời và tỉ lệ nhớ cũng vừa được hiệu chỉnh theo dữ liệu mới, nên thay đổi không chỉ do số bài đã học."
                .to_string(),
        );
    }
    notes.push(format!(
        "Mục tiêu {} phút mỗi ngày vẫn giữ nguyên.",
        cur.daily_minutes
    ));
    let message = std::iter::once(summary.clone())
        .chain(notes.iter().cloned())
        .collect::<Vec<_>>()
        .join(" ");
    ForecastChange {
        direction: if earlier { "earlier" } else { "later" },
        days,
        previous_date: prev.snapshot_date,
        previous,
        current,
        beyond_plan_today: cur.beyond_plan_today,
        daily_minutes: cur.daily_minutes,
        recalibrated,
        title: if earlier {
            format!("Sớm hơn {days} ngày")
        } else {
            format!("Muộn hơn {days} ngày")
        },
        summary,
        notes,
        message,
        caveat: "Đây là thay đổi dự báo, không phải cam kết ngày hoàn thành.".to_string(),
    }
}

/// Số ngày tối đa của biểu đồ lịch sử dự báo.
pub const HISTORY_DAYS: i64 = 30;

/// Một điểm của biểu đồ lịch sử dự báo.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HistoryPoint {
    pub date: NaiveDate,
    pub estimated_completion: NaiveDate,
    /// Sớm hơn ngày dự kiến ở điểm đầu bao nhiêu ngày (âm: muộn hơn).
    pub days_earlier: i64,
}

/// Lịch sử dự báo cho biểu đồ «Hành trình đến mục tiêu» (nhanxet 14/12/2026 mục 2.3): chỉ gồm các ảnh
/// chụp hằng ngày cùng giả định chính với ảnh chụp mới nhất, liền nhau, không có lần đổi giả định ở
/// giữa. Không đặt ra mặc định ở Hôm nay, tránh biến việc học thành cuộc đua rút ngắn ngày hoàn thành.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ForecastHistory {
    pub points: Vec<HistoryPoint>,
    /// Ngày dự kiến ở điểm cuối sớm hơn điểm đầu bao nhiêu ngày (âm: muộn hơn).
    pub days_earlier: i64,
    pub daily_minutes: i64,
    pub title: String,
    pub summary: String,
    /// Giả định chính đã đổi trước điểm đầu (ngày đổi): biểu đồ bắt đầu từ đó.
    pub since_change: Option<NaiveDate>,
    pub caveat: String,
}

/// Lịch sử dự báo tới `today`, tối đa [`HISTORY_DAYS`] ngày. `None` khi chưa có hai ảnh chụp so được.
pub fn history(conn: &Connection, today: NaiveDate) -> Result<Option<ForecastHistory>> {
    let from = today - Duration::days(HISTORY_DAYS - 1);
    let snaps: Vec<ForecastSnapshot> = daily_since(conn, from)?
        .into_iter()
        .filter(|s| s.snapshot_date <= today && s.estimated_completion.is_some())
        .collect();
    let Some(last) = snaps.last().cloned() else {
        return Ok(None);
    };
    let changes: Vec<NaiveDate> = {
        let mut stmt = conn.prepare(
            "SELECT snapshot_date FROM forecast_snapshot WHERE kind = 'change' AND snapshot_date >= ?1
             ORDER BY snapshot_date",
        )?;
        let rows = stmt.query_map([from.to_string()], |r| r.get::<_, String>(0))?;
        rows.filter_map(|r| r.ok().and_then(|t| t.parse().ok()))
            .collect()
    };
    // Đi lùi từ ảnh chụp mới nhất, dừng ở ảnh chụp khác giả định hay có lần đổi giả định ở giữa.
    let mut kept: Vec<&ForecastSnapshot> = vec![snaps.last().expect("có ảnh chụp")];
    let mut since_change = None;
    for s in snaps.iter().rev().skip(1) {
        let next = kept.last().expect("có điểm").snapshot_date;
        let changed = changes
            .iter()
            .find(|d| **d > s.snapshot_date && **d <= next);
        if !s.comparable(&last) || changed.is_some() {
            since_change = changed.copied().or(Some(next));
            break;
        }
        kept.push(s);
    }
    if kept.len() < 2 {
        return Ok(None);
    }
    kept.reverse();
    let base = kept[0].estimated_completion.expect("đã lọc");
    let points: Vec<HistoryPoint> = kept
        .iter()
        .map(|s| {
            let eta = s.estimated_completion.expect("đã lọc");
            HistoryPoint {
                date: s.snapshot_date,
                estimated_completion: eta,
                days_earlier: (base - eta).num_days(),
            }
        })
        .collect();
    let shift = points.last().map_or(0, |p| p.days_earlier);
    let first = points[0].date.format("%d/%m");
    let title = match shift {
        0 => "Không đổi".to_string(),
        d if d > 0 => format!("Sớm hơn {d} ngày"),
        d => format!("Muộn hơn {} ngày", -d),
    };
    let summary = match shift {
        0 => format!(
            "Ngày dự kiến giữ nguyên so với ngày {first} (cùng mục tiêu, {} phút mỗi ngày).",
            last.daily_minutes
        ),
        d => format!(
            "So với ngày {first} (cùng mục tiêu, {} phút mỗi ngày), ngày dự kiến {} {} ngày: {} → {}.",
            last.daily_minutes,
            if d > 0 { "sớm hơn" } else { "muộn hơn" },
            d.abs(),
            base.format("%d/%m/%Y"),
            points.last().expect("có điểm").estimated_completion.format("%d/%m/%Y")
        ),
    };
    Ok(Some(ForecastHistory {
        days_earlier: shift,
        daily_minutes: last.daily_minutes,
        title,
        summary,
        since_change,
        caveat: "Chỉ so các ngày cùng giả định. Học đều, vừa sức quan trọng hơn rút ngắn ngày hoàn thành."
            .to_string(),
        points,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(day: &str, eta: &str, beyond: i64, recall: i64) -> ForecastSnapshot {
        let mut s = ForecastSnapshot {
            snapshot_date: day.parse().unwrap(),
            kind: "daily".into(),
            forecast_version: FORECAST_VERSION,
            goal_id: 1,
            daily_minutes: 20,
            study_days_per_week: 6.0,
            remaining_items: 900,
            review_backlog: 10,
            estimated_completion: Some(eta.parse().unwrap()),
            confidence_level: "low".into(),
            input_hash: String::new(),
            new_items_today: 12,
            beyond_plan_today: beyond,
            recall_percent: recall,
            ms_per_card: 9000,
            updated_at: Utc::now(),
        };
        s.input_hash = input_hash(&s);
        s
    }

    #[test]
    fn describes_an_earlier_forecast_without_claiming_the_cause() {
        let prev = snap("2026-12-13", "2029-03-08", 0, 90);
        let cur = snap("2026-12-14", "2029-03-05", 6, 90);
        let c = describe(
            &prev,
            &cur,
            prev.estimated_completion.unwrap(),
            cur.estimated_completion.unwrap(),
            "2026-12-14".parse().unwrap(),
        );
        assert_eq!(c.direction, "earlier");
        assert_eq!(c.days, 3);
        assert_eq!(c.title, "Sớm hơn 3 ngày");
        assert!(c
            .message
            .starts_with("Dự báo mới sớm hơn 3 ngày so với hôm qua: 08/03/2029 → 05/03/2029."));
        assert!(c
            .message
            .contains("Hôm nay sếp cũng đã học thêm 6 kiến thức ngoài kế hoạch."));
        assert!(c
            .message
            .contains("Mục tiêu 20 phút mỗi ngày vẫn giữ nguyên."));
        assert!(!c.recalibrated);
        assert!(!c.message.contains("nhờ"), "không quy nguyên nhân");
    }

    #[test]
    fn says_so_when_the_assumptions_were_recalibrated() {
        let prev = snap("2026-12-10", "2029-03-08", 0, 88);
        let cur = snap("2026-12-14", "2029-03-01", 0, 91);
        let c = describe(
            &prev,
            &cur,
            prev.estimated_completion.unwrap(),
            cur.estimated_completion.unwrap(),
            "2026-12-14".parse().unwrap(),
        );
        assert!(c.recalibrated);
        assert!(c.message.contains("so với ngày 10/12"));
        assert!(c.message.contains("vừa được hiệu chỉnh"));
        assert!(!c.message.contains("ngoài kế hoạch"));
    }

    #[test]
    fn small_timing_jitter_keeps_the_same_input_hash() {
        let a = snap("2026-12-13", "2029-03-08", 0, 90);
        let mut b = a.clone();
        b.ms_per_card = 9100;
        b.input_hash = input_hash(&b);
        assert_eq!(a.input_hash, b.input_hash);
        b.daily_minutes = 30;
        assert_ne!(a.input_hash, input_hash(&b));
    }
}
