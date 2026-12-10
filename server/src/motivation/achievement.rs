//! Thành tựu theo năng lực (Mốc 5) và nhật ký hành trình.
//!
//! Thành tựu gắn với việc làm được thật (nhớ được bao nhiêu lượt, bao nhiêu mục vững, bài đọc đúng hết,
//! quay lại sau thời gian nghỉ, sửa được lỗi, xong một chặng). Không có điểm, cấp hay phần thưởng ảo.
//! Mỗi thành tựu có mã riêng, chỉ ghi một lần và không bao giờ bị xoá, kể cả khi lộ trình đổi.
//!
//! Bảng: `achievement`.

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::{params, Connection};
use serde::Serialize;

use crate::assessment::{mistake, reading};
use crate::content;
use crate::db;
use crate::memory;
use crate::planner::{self, roadmap};
use crate::profile::goal;

/// Mốc số lượt ôn lại nhớ được.
pub const RECALLED_STEPS: [i64; 3] = [25, 100, 500];
/// Mốc số mục vững.
pub const SOLID_STEPS: [i64; 6] = [10, 50, 100, 250, 500, 1000];
/// Mốc số chữ Hán vững.
pub const KANJI_SOLID_STEP: i64 = 100;
/// Nghỉ từ chừng này ngày rồi học lại thì tính «quay lại».
pub const COMEBACK_AFTER_DAYS: i64 = 7;
/// Số lượt đúng liền sau lần sai để tính «đã sửa lỗi».
pub const FIXED_AFTER_CORRECT: i64 = 3;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Achievement {
    pub code: String,
    pub title: String,
    pub detail: String,
    pub local_day: String,
    pub created_at: String,
}

/// Lời hiển thị của thành tựu theo mã: nói bằng ngôn ngữ người học («ghi nhớ ổn định»), không dùng
/// từ của thuật toán. Dùng cả khi hiển thị thành tựu đã ghi từ trước (lời cũ lưu trong CSDL không bị
/// sửa, chỉ lời hiển thị đổi theo mã). `None` khi mã không có lời riêng (giữ lời đã lưu).
pub fn copy_for(code: &str) -> Option<(String, String)> {
    if let Some(n) = code
        .strip_prefix("solid_")
        .and_then(|n| n.parse::<i64>().ok())
    {
        return Some((
            format!("{n} kiến thức ghi nhớ ổn định"),
            format!(
                "{n} mục sếp đã nhớ đủ chắc: lịch ôn giãn từ {} ngày trở lên ở mọi kỹ năng chính.",
                memory::SOLID_DAYS
            ),
        ));
    }
    if let Some(n) = code
        .strip_prefix("kanji_solid_")
        .and_then(|n| n.parse::<i64>().ok())
    {
        return Some((
            format!("{n} chữ Hán ghi nhớ ổn định"),
            format!("{n} chữ Hán sếp nhớ chắc cả nghĩa và cách đọc."),
        ));
    }
    None
}

/// Ghi một thành tựu nếu chưa có. Trả thành tựu khi vừa ghi.
pub fn award(
    conn: &Connection,
    code: &str,
    title: &str,
    detail: &str,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Option<Achievement>> {
    let n = conn.execute(
        "INSERT OR IGNORE INTO achievement (code, title, detail, local_day, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            code,
            title,
            detail,
            today.format("%Y-%m-%d").to_string(),
            db::ts(now)
        ],
    )?;
    Ok((n > 0).then(|| Achievement {
        code: code.into(),
        title: title.into(),
        detail: detail.into(),
        local_day: today.format("%Y-%m-%d").to_string(),
        created_at: db::ts(now),
    }))
}

/// Xét mọi thành tựu theo số liệu hiện tại. Trả các thành tựu vừa đạt.
pub fn check(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<Vec<Achievement>> {
    let mut out = Vec::new();
    let mut give = |code: &str, title: &str, detail: &str| -> Result<()> {
        if let Some(a) = award(conn, code, title, detail, now, today)? {
            out.push(a);
        }
        Ok(())
    };
    let recalled = memory::recalled_count(conn)?;
    for step in RECALLED_STEPS {
        if recalled >= step {
            give(
                &format!("recalled_{step}"),
                &format!("Nhớ được {step} lượt ôn"),
                &format!("{step} lượt ôn lại thẻ đã học mà vẫn nhớ (chọn «Được» hoặc «Dễ», hay trả lời đúng)."),
            )?;
        }
    }
    let solid = goal::solid_items(conn)?;
    let n_solid = solid.len() as i64;
    for step in SOLID_STEPS {
        if n_solid >= step {
            let code = format!("solid_{step}");
            let (title, detail) = copy_for(&code).unwrap_or_default();
            give(&code, &title, &detail)?;
        }
    }
    let kinds = content::item_kinds(conn)?;
    let kanji_solid = solid
        .iter()
        .filter(|i| kinds.get(i).map(String::as_str) == Some(content::KIND_KANJI))
        .count() as i64;
    if kanji_solid >= KANJI_SOLID_STEP {
        let code = format!("kanji_solid_{KANJI_SOLID_STEP}");
        let (title, detail) = copy_for(&code).unwrap_or_default();
        give(&code, &title, &detail)?;
    }
    if reading::first_perfect_first_try(conn)?.is_some() {
        give(
            "reading_perfect_first",
            "Bài đọc đầu tiên đúng hết",
            "Làm đúng mọi câu hỏi của một bài đọc ngay lần đầu.",
        )?;
    }
    // Quay lại: hôm nay có lượt trả lời, và lượt trước đó cách từ 7 ngày.
    let start = planner::day_start_utc(today);
    let end = planner::day_start_utc(today + Duration::days(1));
    if !memory::answers_between(conn, start, end)?.is_empty() {
        if let Some(prev) = memory::last_answer_before(conn, start)? {
            let gap = (start - prev).num_days();
            if gap >= COMEBACK_AFTER_DAYS {
                give(
                    &format!("comeback:{}", today.format("%Y-%m-%d")),
                    "Quay lại sau thời gian nghỉ",
                    &format!("Học lại sau {gap} ngày nghỉ."),
                )?;
            }
        }
    }
    for item in mistake::items_with_mistakes(conn)? {
        let last = memory::last_ratings(conn, item, FIXED_AFTER_CORRECT)?;
        if last.len() as i64 == FIXED_AFTER_CORRECT && last.iter().all(|r| *r >= 3) {
            give(
                "error_fixed",
                "Sửa được lỗi đầu tiên",
                &format!(
                    "Một mục từng trả lời sai đã đúng {FIXED_AFTER_CORRECT} lượt liền sau đó."
                ),
            )?;
            break;
        }
    }
    Ok(out)
}

/// Mọi thành tựu, mới trước.
pub fn list(conn: &Connection) -> Result<Vec<Achievement>> {
    let mut stmt = conn.prepare(
        "SELECT code, title, detail, local_day, created_at FROM achievement
         ORDER BY created_at DESC, id DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(Achievement {
            code: r.get(0)?,
            title: r.get(1)?,
            detail: r.get(2)?,
            local_day: r.get(3)?,
            created_at: r.get(4)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        let mut a = row?;
        if let Some((title, detail)) = copy_for(&a.code) {
            a.title = title;
            a.detail = detail;
        }
        out.push(a);
    }
    Ok(out)
}

pub fn count(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row("SELECT COUNT(*) FROM achievement", [], |r| r.get(0))?)
}

/// Một dòng nhật ký hành trình.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct JourneyEntry {
    pub at: String,
    /// `goal`, `plan`, `achievement`.
    pub kind: String,
    pub title: String,
    pub detail: String,
}

/// Nhật ký hành trình: các lần đặt hoặc đổi mục tiêu, các bản lộ trình, thành tựu; mới trước.
///
/// Khảo sát chưa chốt có thể được gửi lại (bấm hai lần, tải lại trang, «làm lại khảo sát») và mỗi lần
/// gửi thêm một phiên bản mục tiêu y hệt. Nhật ký chỉ ghi lần đầu của các phiên bản liên tiếp giống
/// nhau về nội dung (loại, cấp, ngày thi, số phút, kỹ năng bỏ qua), nên không còn hai dòng «Đặt mục
/// tiêu» trùng nhau.
pub fn journey(conn: &Connection) -> Result<Vec<JourneyEntry>> {
    let mut out = Vec::new();
    let mut goals = goal::goal_history(conn)?;
    goals.reverse();
    let mut prev: Option<goal::Goal> = None;
    for g in goals {
        let same = prev.as_ref().is_some_and(|p| {
            (
                &p.kind,
                p.target_level,
                p.self_level,
                p.exam_date,
                p.minutes_per_day,
                &p.skipped_skills,
            ) == (
                &g.kind,
                g.target_level,
                g.self_level,
                g.exam_date,
                g.minutes_per_day,
                &g.skipped_skills,
            )
        });
        if same {
            continue;
        }
        let verb = if prev.is_none() {
            "Đặt mục tiêu"
        } else {
            "Đổi mục tiêu"
        };
        out.push(JourneyEntry {
            at: g.created_at.clone(),
            kind: "goal".into(),
            title: format!("{verb}: {}", g.label()),
            detail: format!("{} phút mỗi ngày. {}", g.minutes_per_day, g.reason),
        });
        prev = Some(g);
    }
    for v in roadmap::versions(conn)? {
        let eta = v
            .eta
            .map(|d| format!(" Dự kiến đạt: {}.", d.format("%d/%m/%Y")))
            .unwrap_or_default();
        out.push(JourneyEntry {
            at: v.created_at.clone(),
            kind: "plan".into(),
            title: "Bản lộ trình mới".into(),
            detail: format!("{}{eta}", v.reason),
        });
    }
    for a in list(conn)? {
        out.push(JourneyEntry {
            at: a.created_at,
            kind: "achievement".into(),
            title: a.title,
            detail: a.detail,
        });
    }
    out.sort_by(|a, b| b.at.cmp(&a.at));
    Ok(out)
}
