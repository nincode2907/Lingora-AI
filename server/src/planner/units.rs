//! Unit do Lingora Coach nhóm (Coach đợt 3b).
//!
//! Code chọn **học gì** và theo thứ tự nào (bộ chấm điểm `score`); Coach chỉ nhóm một cửa sổ vài ngày
//! học tới thành Unit có ý nghĩa sư phạm (tên, năng lực đầu ra, lý do), và xếp thứ tự trong Unit. Đây là
//! việc Coach được tự làm “trong phạm vi mục code đã chọn”:
//!
//! - Cửa sổ: các mục đứng đầu hàng chờ của từng loại, đủ cho [`UNIT_WINDOW_DAYS`] ngày theo suất mỗi
//!   ngày (tối đa [`MAX_WINDOW_ITEMS`]), trừ mục đã nằm trong Unit trước.
//! - Kết quả `path_units` được kiểm (`ai::coach_schema::validate_units`: không sót, không trùng, không mã
//!   lạ, cỡ Unit, mục cần biết trước đứng trước) rồi lưu ở chính việc AI; không thêm bảng.
//! - Thứ tự giữa các Unit giữ theo thứ tự học của code (Unit có mục đứng sớm hơn đi trước), nên Coach
//!   không tự đổi thứ tự lớn; đổi phạm vi hay thứ tự giữa các chặng vẫn chờ sếp duyệt.
//! - Bộ xếp giao mục mới theo Unit: mục chưa học của các Unit đi trước, theo thứ tự trong Unit; mục
//!   khác theo điểm như cũ. FSRS vẫn lo lịch ôn; Unit không khoá sếp ở lại.
//! - Sự kiện xếp việc: lần đầu có lộ trình, hoặc mục chưa học trong các Unit còn dưới
//!   [`UNIT_REFILL_DAYS`] ngày học (xem ở màn Lộ trình). Mỗi lần tối đa một việc; ngắt codex-server thì
//!   đường đi chia chặng bằng code như trước.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::Connection;
use serde::Serialize;
use serde_json::json;

use crate::ai;
use crate::ai::coach_schema::{UnitItemIn, UnitsInput, UnitsResult, UNIT_MIN_ITEMS};
use crate::ai::schema::KIND_PATH_UNITS;
use crate::assessment::weak::{self, RETENTION_MIN_HOURS};
use crate::content::{self, KIND_GRAMMAR, KIND_KANJI, KIND_WORD};
use crate::memory::{self, AnswerRow};
use crate::planner::score::Context;
use crate::profile::{self, goal};

/// Cửa sổ nhóm Unit: đủ cho chừng này ngày học theo suất mỗi ngày…
pub const UNIT_WINDOW_DAYS: i64 = 10;
/// …nhưng không quá chừng này mục một lần (lời nhắc gọn, Unit vừa sức).
pub const MAX_WINDOW_ITEMS: usize = 90;
/// Số Unit tối đa của một cửa sổ.
pub const MAX_UNITS_PER_WINDOW: usize = 6;
/// Mục chưa học trong các Unit còn dưới chừng này ngày học thì nhóm cửa sổ kế tiếp.
pub const UNIT_REFILL_DAYS: i64 = 3;
/// Unit coi là “đã vững” khi chừng này phần trăm mục đã vững (không cần đủ 100%: FSRS vẫn củng cố
/// phần còn lại trong lúc sếp học tiếp). Đây là quy tắc khởi đầu của Lingora, không phải ngưỡng thành
/// thạo đã được khoa học xác nhận. Nó chỉ để hiển thị: mẫu ngữ pháp cần biết trước vẫn bị chặn theo
/// từng mẫu (`score::Context::missing_prereqs`), không theo tỉ lệ của Unit.
pub const UNIT_SOLID_PCT: usize = 80;

const KINDS: [&str; 3] = [KIND_WORD, KIND_GRAMMAR, KIND_KANJI];

/// Một Unit đã kiểm, theo thứ tự học.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Unit {
    /// Số thứ tự trong mục tiêu, từ 1.
    pub seq: usize,
    pub title: String,
    pub can_do: String,
    pub why: String,
    pub item_ids: Vec<i64>,
}

fn key_prefix(goal_id: i64) -> String {
    format!("units:{goal_id}:")
}

/// Unit đã lưu của mục tiêu `goal_id`, theo thứ tự học. Trong một cửa sổ, Unit có mục đứng sớm (trung
/// bình theo thứ tự của code) đi trước; mục đã thuộc Unit trước thì bỏ (không xảy ra khi cửa sổ đúng).
pub fn stored(conn: &Connection, goal_id: i64) -> Result<Vec<Unit>> {
    let mut out: Vec<Unit> = Vec::new();
    let mut seen: HashSet<i64> = HashSet::new();
    for (input, result) in ai::done_results(conn, KIND_PATH_UNITS, &key_prefix(goal_id))? {
        let (Ok(inp), Ok(res)) = (
            serde_json::from_str::<UnitsInput>(&input),
            serde_json::from_str::<UnitsResult>(&result),
        ) else {
            continue;
        };
        let rank: HashMap<i64, usize> = inp
            .items
            .iter()
            .enumerate()
            .map(|(i, it)| (it.id, i))
            .collect();
        let avg = |ids: &[i64]| {
            let r: Vec<usize> = ids.iter().filter_map(|id| rank.get(id).copied()).collect();
            r.iter().sum::<usize>() as f64 / r.len().max(1) as f64
        };
        let mut units = res.units;
        units.sort_by(|a, b| avg(&a.item_ids).total_cmp(&avg(&b.item_ids)));
        for u in units {
            let ids: Vec<i64> = u
                .item_ids
                .into_iter()
                .filter(|id| seen.insert(*id))
                .collect();
            if ids.is_empty() {
                continue;
            }
            out.push(Unit {
                seq: out.len() + 1,
                title: u.title,
                can_do: u.can_do,
                why: u.why,
                item_ids: ids,
            });
        }
    }
    Ok(out)
}

/// Lộ trình chưa có Unit nào: các chặng chia bằng code.
pub const UNITS_BASIC: &str = "basic";
/// Lingora Coach đang nhóm Unit cho các bài sắp tới (việc AI đang chờ hoặc đang chạy).
pub const UNITS_ORGANIZING: &str = "organizing";
/// Đã có Unit do Coach nhóm.
pub const UNITS_READY: &str = "ready";
/// Lần nhóm gần nhất không thành (đã dừng, hoặc lỗi và đang chờ thử lại) và chưa có Unit nào: vẫn
/// dùng lộ trình cơ bản.
pub const UNITS_FAILED: &str = "failed";

/// Trạng thái nhóm Unit của mục tiêu, để màn Lộ trình nói rõ đang theo lộ trình cơ bản hay đã có
/// Unit của Coach. Đã có Unit thì là `ready`, kể cả khi đang nhóm cửa sổ kế tiếp.
pub fn status(conn: &Connection, goal_id: i64, has_units: bool) -> Result<&'static str> {
    if has_units {
        return Ok(UNITS_READY);
    }
    Ok(
        match ai::latest_status(conn, KIND_PATH_UNITS, &key_prefix(goal_id))? {
            Some((st, false)) if st == "pending" || st == "running" => UNITS_ORGANIZING,
            Some((st, true)) if st == "pending" || st == "running" => UNITS_FAILED,
            Some((st, _)) if st == "failed" => UNITS_FAILED,
            _ => UNITS_BASIC,
        },
    )
}

/// Vị trí (chỉ số Unit trong `units`, thứ tự trong Unit) của từng mục.
pub fn positions(units: &[Unit]) -> HashMap<i64, (usize, usize)> {
    let mut out = HashMap::new();
    for (u, unit) in units.iter().enumerate() {
        for (j, id) in unit.item_ids.iter().enumerate() {
            out.entry(*id).or_insert((u, j));
        }
    }
    out
}

/// Mã cửa sổ (FNV-1a trên các mã mục): cùng cửa sổ thì cùng việc, không xếp lại.
pub(crate) fn fingerprint(ids: &[i64]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for id in ids {
        for b in id.to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{h:016x}")
}

/// Số mục mỗi loại cho cửa sổ: suất mỗi ngày × [`UNIT_WINDOW_DAYS`], thu nhỏ đều khi quá
/// [`MAX_WINDOW_ITEMS`].
pub fn window_sizes(per_day: [f64; 3]) -> [usize; 3] {
    let want: [usize; 3] = per_day.map(|n| (n.max(0.0) * UNIT_WINDOW_DAYS as f64).round() as usize);
    let total: usize = want.iter().sum();
    if total <= MAX_WINDOW_ITEMS {
        return want;
    }
    want.map(|n| n * MAX_WINDOW_ITEMS / total)
}

/// Xếp các làn (đã theo thứ tự trong loại) thành một dãy theo ngày học dự kiến: mục thứ `i` của loại
/// có suất `q` mỗi ngày rơi vào ngày `i / q`.
pub fn interleave(lanes: [Vec<i64>; 3], per_day: [f64; 3]) -> Vec<i64> {
    let mut all: Vec<(i64, usize, usize, i64)> = Vec::new();
    for (k, lane) in lanes.iter().enumerate() {
        // Loại không có suất mà vẫn có mục (gọi thẳng): coi như một mục mỗi ngày.
        let q = if per_day[k] > 0.0 { per_day[k] } else { 1.0 };
        for (i, id) in lane.iter().enumerate() {
            all.push(((i as f64 / q + 1e-6) as i64, k, i, *id));
        }
    }
    all.sort_unstable();
    all.into_iter().map(|(_, _, _, id)| id).collect()
}

/// Dựng đầu vào của cửa sổ kế tiếp; `None` khi còn quá ít mục để nhóm.
fn window_input(
    conn: &Connection,
    ctx: &Context,
    g: &goal::Goal,
    per_day: [f64; 3],
    covered: &HashSet<i64>,
) -> Result<Option<UnitsInput>> {
    let sizes = window_sizes(per_day);
    let lanes: [Vec<i64>; 3] = std::array::from_fn(|k| {
        ctx.candidates(KINDS[k])
            .0
            .into_iter()
            .map(|s| s.item.id)
            .filter(|id| !covered.contains(id))
            .take(sizes[k])
            .collect()
    });
    let ids = interleave(lanes, per_day);
    if ids.len() < UNIT_MIN_ITEMS {
        return Ok(None);
    }
    let mut items = Vec::new();
    for id in &ids {
        let Some(l) = content::item_label(conn, *id)? else {
            continue;
        };
        items.push(UnitItemIn {
            id: *id,
            kind: l.kind,
            text: l.text,
            reading: l.reading,
            meaning: l.meaning.map(|m| m.chars().take(60).collect()),
            level: ctx.level_of(*id),
        });
    }
    let in_window: HashSet<i64> = items.iter().map(|i| i.id).collect();
    let mut prereqs = Vec::new();
    for (item, reqs) in content::grammar::prerequisite_map(conn)? {
        if !in_window.contains(&item) {
            continue;
        }
        for r in reqs {
            if in_window.contains(&r) {
                prereqs.push((r, item));
            }
        }
    }
    prereqs.sort_unstable();
    Ok(Some(UnitsInput {
        goal_id: g.id,
        goal: g.label(),
        items,
        prereqs,
        max_units: MAX_UNITS_PER_WINDOW,
    }))
}

/// Sự kiện “Unit sắp hết”: chưa có Unit, hoặc mục chưa học trong các Unit còn dưới
/// [`UNIT_REFILL_DAYS`] ngày học. Xếp một việc `path_units` cho cửa sổ kế tiếp; trả `true` khi vừa xếp.
pub fn maybe_enqueue(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<bool> {
    let Some(g) = goal::current_goal(conn)? else {
        return Ok(false);
    };
    if ai::open_jobs(conn, KIND_PATH_UNITS)? > 0 {
        return Ok(false);
    }
    let units = stored(conn, g.id)?;
    let touched = profile::touched_items(conn)?;
    let covered: HashSet<i64> = units
        .iter()
        .flat_map(|u| u.item_ids.iter().copied())
        .collect();
    let pending = covered.iter().filter(|id| !touched.contains(id)).count() as i64;
    let per_day = super::roadmap::daily_quota(conn, now, today)?.rates();
    if pending as f64 >= per_day.iter().sum::<f64>().max(1.0) * UNIT_REFILL_DAYS as f64 {
        return Ok(false);
    }
    let ctx = Context::load(conn, &g)?;
    let Some(input) = window_input(conn, &ctx, &g, per_day, &covered)? else {
        return Ok(false);
    };
    let ids: Vec<i64> = input.items.iter().map(|i| i.id).collect();
    let key = format!("{}{}", key_prefix(g.id), fingerprint(&ids));
    if ai::job_keys(conn, KIND_PATH_UNITS)?.contains(&key) {
        return Ok(false);
    }
    ai::enqueue(conn, KIND_PATH_UNITS, &key, &json!(input), now, false)?;
    Ok(true)
}

// ---------------------------------------------------------------------------------------------
// Bốn trạng thái của Unit

/// Bốn số đo của một Unit, có thể giao nhau (vận dụng và ghi nhớ không phải hai bậc nối tiếp).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct UnitStates {
    pub total: usize,
    /// Đã học: có lượt trả lời đầu tiên.
    pub learned: usize,
    /// Đang củng cố: đã học mà chưa vững, hoặc còn lỗ hổng chưa xong (gồm “chưa kiểm chứng”).
    pub consolidating: usize,
    /// Đã vững: mọi thẻ kỹ năng chính đã vững theo FSRS và không còn lỗ hổng mở.
    pub solid: usize,
    /// Đã vận dụng: dùng đúng trong câu (điền chỗ trống, sắp xếp câu), không gợi ý, sau khoảng nghỉ kể
    /// từ lần học đầu.
    pub applied: usize,
}

impl UnitStates {
    /// `learning` (còn mục chưa học), `consolidating` (học hết, chưa đủ vững) hoặc `solid`.
    pub fn phase(&self) -> &'static str {
        if self.learned < self.total {
            "learning"
        } else if self.solid * 100 >= UNIT_SOLID_PCT * self.total {
            "solid"
        } else {
            "consolidating"
        }
    }
}

/// Mục có lượt dùng đúng trong câu sau khoảng nghỉ kể từ lần trả lời đầu tiên của mục.
pub fn applied_items(rows: &[AnswerRow], first: &HashMap<i64, DateTime<Utc>>) -> HashSet<i64> {
    rows.iter()
        .filter(|a| {
            (a.skill == "usage" || matches!(a.exercise_type.as_str(), "cloze" | "ordering"))
                && a.rating >= 3
                && a.hints_used == 0
                && !a.gave_up
                && first
                    .get(&a.item_id)
                    .is_some_and(|t| a.answered_at - *t >= Duration::hours(RETENTION_MIN_HOURS))
        })
        .map(|a| a.item_id)
        .collect()
}

/// Bốn trạng thái của từng Unit (theo thứ tự `units`).
pub fn states(
    conn: &Connection,
    units: &[Unit],
    now: DateTime<Utc>,
    active_days: i64,
) -> Result<Vec<UnitStates>> {
    if units.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<i64> = units
        .iter()
        .flat_map(|u| u.item_ids.iter().copied())
        .collect();
    let first = memory::first_answer_by_item(conn)?;
    let solid = goal::solid_items(conn)?;
    let gaps = weak::gap_statuses(conn, &ids, now, active_days)?;
    let since = ids
        .iter()
        .filter_map(|id| first.get(id).copied())
        .min()
        .unwrap_or(now);
    let rows: Vec<AnswerRow> = memory::answers_between(conn, since, now + Duration::seconds(1))?
        .into_iter()
        .filter(|a| ids.contains(&a.item_id))
        .collect();
    let applied = applied_items(&rows, &first);
    Ok(units
        .iter()
        .map(|u| {
            let mut s = UnitStates {
                total: u.item_ids.len(),
                ..Default::default()
            };
            for id in &u.item_ids {
                if !first.contains_key(id) {
                    continue;
                }
                s.learned += 1;
                let open_gap = gaps.get(id).is_some_and(|g| !g.resolved());
                if solid.contains(id) && !open_gap {
                    s.solid += 1;
                } else {
                    s.consolidating += 1;
                }
                if applied.contains(id) {
                    s.applied += 1;
                }
            }
            s
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_follows_the_daily_quota_and_caps() {
        assert_eq!(window_sizes([4.0, 1.0, 1.0]), [40, 10, 10]);
        // Hai ngày một mẫu: cửa sổ mười ngày có năm mẫu, dù hôm nay không có mẫu nào.
        assert_eq!(window_sizes([4.0, 0.5, 1.0]), [40, 5, 10]);
        let s = window_sizes([10.0, 3.0, 2.0]);
        assert!(s.iter().sum::<usize>() <= MAX_WINDOW_ITEMS);
        assert_eq!(s, [60, 18, 12]);
    }

    #[test]
    fn interleave_by_expected_day() {
        let ids = interleave([vec![1, 2, 3, 4], vec![10, 11], vec![20]], [2.0, 1.0, 1.0]);
        // Ngày 0: từ 1, 2, mẫu 10, chữ 20; ngày 1: từ 3, 4, mẫu 11.
        assert_eq!(ids, vec![1, 2, 10, 20, 3, 4, 11]);
    }

    #[test]
    fn unit_phase_does_not_need_every_item_solid() {
        let s = |learned, solid| UnitStates {
            total: 10,
            learned,
            solid,
            consolidating: learned - solid,
            applied: 0,
        };
        assert_eq!(s(6, 0).phase(), "learning");
        assert_eq!(s(10, 5).phase(), "consolidating");
        assert_eq!(s(10, 8).phase(), "solid");
    }

    #[test]
    fn fingerprint_depends_on_ids() {
        assert_eq!(fingerprint(&[1, 2, 3]), fingerprint(&[1, 2, 3]));
        assert_ne!(fingerprint(&[1, 2, 3]), fingerprint(&[1, 2, 4]));
    }
}
