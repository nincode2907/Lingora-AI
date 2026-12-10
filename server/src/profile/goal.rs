//! Mục tiêu của người học (Mốc 5): loại mục tiêu, cấp JLPT, ngày thi, số phút mỗi ngày, kỹ năng tạm
//! bỏ. Mỗi lần đổi là một phiên bản mới kèm lý do (bảng `learner_goal`, chỉ thêm); bản mới nhất là
//! mục tiêu hiện hành.
//!
//! Cũng ở đây: đánh dấu hàng loạt mục «đã biết», độ phủ từng cấp và lỗ hổng.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

use super::{state_of, touched_items, ItemState};
use crate::content::{self, KIND_GRAMMAR, KIND_WORD, LANG_JA};
use crate::{assessment, db, memory, planner};

pub const GOAL_JLPT: &str = "jlpt";
pub const GOAL_DOCUMENTS: &str = "documents";
pub const GOAL_GENERAL: &str = "general";

/// Kỹ năng sếp có thể tạm bỏ (mã, tên hiển thị).
pub const SKILLS: &[(&str, &str)] = &[
    ("vocabulary", "Từ vựng"),
    ("kanji", "Chữ Hán"),
    ("grammar", "Ngữ pháp"),
    ("reading", "Đọc hiểu"),
    ("listening", "Nghe"),
];
pub const SKILL_VOCABULARY: &str = "vocabulary";
pub const SKILL_KANJI: &str = "kanji";
pub const SKILL_GRAMMAR: &str = "grammar";
pub const SKILL_READING: &str = "reading";
pub const SKILL_LISTENING: &str = "listening";

pub const MIN_MINUTES: i64 = 5;
pub const MAX_MINUTES: i64 = 240;
/// Lý do dài tối đa (ký tự).
pub const MAX_REASON_CHARS: usize = 300;

pub fn skill_label(code: &str) -> Option<&'static str> {
    SKILLS.iter().find(|(c, _)| *c == code).map(|(_, l)| *l)
}

/// Một phiên bản mục tiêu.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Goal {
    pub id: i64,
    pub kind: String,
    pub target_level: Option<i64>,
    pub self_level: Option<i64>,
    pub exam_date: Option<NaiveDate>,
    pub minutes_per_day: i64,
    pub skipped_skills: Vec<String>,
    pub reason: String,
    pub created_at: String,
}

impl Goal {
    pub fn skips(&self, skill: &str) -> bool {
        self.skipped_skills.iter().any(|s| s == skill)
    }

    /// Cấp khó nhất trong phạm vi mục tiêu: thi JLPT thì đúng cấp đó; mục tiêu khác thì cấp sếp chọn,
    /// không chọn thì cấp kế tiếp sau mức tự đánh giá (mới bắt đầu: N5).
    pub fn floor_level(&self) -> i64 {
        self.target_level.unwrap_or(match self.self_level {
            None => 5,
            Some(l) => (l - 1).max(1),
        })
    }

    /// Các cấp trong phạm vi, dễ trước (5 → cấp khó nhất).
    pub fn scope_levels(&self) -> Vec<i64> {
        (self.floor_level()..=5).rev().collect()
    }

    pub fn in_scope(&self, level: Option<i64>) -> bool {
        level.is_some_and(|l| (self.floor_level()..=5).contains(&l))
    }

    /// Mô tả ngắn bằng tiếng Việt.
    pub fn label(&self) -> String {
        match self.kind.as_str() {
            GOAL_JLPT => {
                let date = self
                    .exam_date
                    .map(|d| format!(", thi ngày {}", d.format("%d/%m/%Y")))
                    .unwrap_or_default();
                format!("Thi JLPT N{}{date}", self.floor_level())
            }
            GOAL_DOCUMENTS => format!(
                "Đọc được tài liệu của sếp (nền tảng tới N{})",
                self.floor_level()
            ),
            _ => format!("Học chung (tới N{})", self.floor_level()),
        }
    }
}

/// Dữ liệu khảo sát để tạo một phiên bản mục tiêu.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct NewGoal {
    pub kind: String,
    #[serde(default)]
    pub target_level: Option<i64>,
    #[serde(default)]
    pub self_level: Option<i64>,
    /// YYYY-MM-DD.
    #[serde(default)]
    pub exam_date: Option<String>,
    pub minutes_per_day: i64,
    #[serde(default)]
    pub skipped_skills: Vec<String>,
}

/// Kiểm dữ liệu khảo sát; trả lỗi tiếng Việt.
pub fn validate(g: &NewGoal) -> std::result::Result<Option<NaiveDate>, String> {
    if ![GOAL_JLPT, GOAL_DOCUMENTS, GOAL_GENERAL].contains(&g.kind.as_str()) {
        return Err("loại mục tiêu phải là jlpt, documents hoặc general".into());
    }
    let level_ok = |l: Option<i64>| l.is_none_or(|l| (1..=5).contains(&l));
    if !level_ok(g.target_level) || !level_ok(g.self_level) {
        return Err("cấp JLPT phải từ 1 tới 5".into());
    }
    if g.kind == GOAL_JLPT && g.target_level.is_none() {
        return Err("mục tiêu thi JLPT cần chọn cấp".into());
    }
    if !(MIN_MINUTES..=MAX_MINUTES).contains(&g.minutes_per_day) {
        return Err(format!(
            "thời gian mỗi ngày phải từ {MIN_MINUTES} tới {MAX_MINUTES} phút"
        ));
    }
    let mut seen = HashSet::new();
    for s in &g.skipped_skills {
        if skill_label(s).is_none() {
            return Err(format!("kỹ năng lạ: {s}"));
        }
        if !seen.insert(s) {
            return Err(format!("kỹ năng trùng: {s}"));
        }
    }
    if seen.len() == SKILLS.len() {
        return Err("không thể tạm bỏ cả năm kỹ năng: cần giữ ít nhất một kỹ năng để học".into());
    }
    let exam = match g
        .exam_date
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        None => None,
        Some(s) => Some(
            NaiveDate::parse_from_str(s, "%Y-%m-%d")
                .map_err(|_| "ngày thi phải dạng YYYY-MM-DD".to_string())?,
        ),
    };
    if exam.is_some() && g.kind != GOAL_JLPT {
        return Err("ngày thi chỉ dùng cho mục tiêu thi JLPT".into());
    }
    Ok(exam)
}

const COLUMNS: &str = "id, goal_kind, target_level, self_level, exam_date, minutes_per_day, \
                       skipped_skills, reason, created_at";

fn read_goal(r: &Row<'_>) -> rusqlite::Result<Goal> {
    let exam: Option<String> = r.get(4)?;
    let skipped: String = r.get(6)?;
    Ok(Goal {
        id: r.get(0)?,
        kind: r.get(1)?,
        target_level: r.get(2)?,
        self_level: r.get(3)?,
        exam_date: exam.and_then(|s| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok()),
        minutes_per_day: r.get(5)?,
        skipped_skills: serde_json::from_str(&skipped).unwrap_or_default(),
        reason: r.get(7)?,
        created_at: r.get(8)?,
    })
}

/// Thêm một phiên bản mục tiêu (đã qua [`validate`]). Trả id.
pub fn add_goal(
    conn: &Connection,
    g: &NewGoal,
    reason: &str,
    now: DateTime<Utc>,
) -> Result<std::result::Result<i64, String>> {
    let exam = match validate(g) {
        Ok(e) => e,
        Err(e) => return Ok(Err(e)),
    };
    // Ngày thi đã qua: chỉ chấp nhận khi giữ nguyên ngày thi của mục tiêu hiện hành (đổi phần khác,
    // ví dụ duyệt đề xuất số phút, không bị chặn vì kỳ thi cũ đã qua).
    if let Some(d) = exam {
        let today = planner::local_day(now);
        let unchanged = current_goal(conn)?.is_some_and(|c| c.exam_date == Some(d));
        if d < today && !unchanged {
            return Ok(Err(
                "ngày thi đã qua: chọn một ngày từ hôm nay trở đi".into()
            ));
        }
    }
    let reason = reason.trim();
    if reason.is_empty() || reason.chars().count() > MAX_REASON_CHARS {
        return Ok(Err(format!(
            "lý do không được trống và dài tối đa {MAX_REASON_CHARS} ký tự"
        )));
    }
    // Gửi lại đúng mục tiêu hiện hành (bấm hai lần, làm lại khảo sát chưa xong): không thêm phiên bản
    // trùng, trả lại phiên bản đang có.
    if let Some(c) = current_goal(conn)? {
        let mut old_skips = c.skipped_skills.clone();
        let mut new_skips = g.skipped_skills.clone();
        old_skips.sort();
        new_skips.sort();
        if c.kind == g.kind
            && c.target_level == g.target_level
            && c.self_level == g.self_level
            && c.exam_date == exam
            && c.minutes_per_day == g.minutes_per_day
            && old_skips == new_skips
            && c.reason == reason
        {
            return Ok(Ok(c.id));
        }
    }
    conn.execute(
        &format!(
            "INSERT INTO learner_goal ({}) VALUES (NULL, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            COLUMNS
        ),
        params![
            g.kind,
            g.target_level,
            g.self_level,
            exam.map(|d| d.format("%Y-%m-%d").to_string()),
            g.minutes_per_day,
            serde_json::to_string(&g.skipped_skills)?,
            reason,
            db::ts(now)
        ],
    )?;
    Ok(Ok(conn.last_insert_rowid()))
}

/// Mục tiêu hiện hành (phiên bản mới nhất); `None` khi sếp chưa làm khảo sát.
pub fn current_goal(conn: &Connection) -> Result<Option<Goal>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM learner_goal ORDER BY id DESC LIMIT 1"),
            [],
            read_goal,
        )
        .optional()?)
}

pub fn goal(conn: &Connection, id: i64) -> Result<Option<Goal>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM learner_goal WHERE id = ?1"),
            [id],
            read_goal,
        )
        .optional()?)
}

/// Lúc đặt mục tiêu đầu tiên (lần khảo sát đầu); `None` khi chưa có mục tiêu.
pub fn first_goal_at(conn: &Connection) -> Result<Option<DateTime<Utc>>> {
    let first: Option<String> =
        conn.query_row("SELECT MIN(created_at) FROM learner_goal", [], |r| r.get(0))?;
    Ok(first.as_deref().and_then(|s| db::parse_ts(s).ok()))
}

/// Mọi phiên bản mục tiêu, mới trước.
pub fn goal_history(conn: &Connection) -> Result<Vec<Goal>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM learner_goal ORDER BY id DESC"
    ))?;
    let rows = stmt.query_map([], read_goal)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

impl NewGoal {
    /// Bản sao của một mục tiêu (để đổi một phần rồi lưu thành phiên bản mới).
    pub fn from_goal(g: &Goal) -> Self {
        Self {
            kind: g.kind.clone(),
            target_level: g.target_level,
            self_level: g.self_level,
            exam_date: g.exam_date.map(|d| d.format("%Y-%m-%d").to_string()),
            minutes_per_day: g.minutes_per_day,
            skipped_skills: g.skipped_skills.clone(),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Đánh dấu hàng loạt «đã biết»

/// Kết quả đánh dấu hàng loạt.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct BulkKnown {
    /// Số mục vừa thành «đã biết».
    pub marked: usize,
    /// Số mục giữ nguyên vì đã có trạng thái (đang học, đã thuộc, đã bỏ...): không đụng dữ liệu học.
    pub kept: usize,
    /// Số mục giữ nguyên vì đang là lỗ hổng (trả lời sai ở bài dò hoặc câu dò gần nhất).
    pub gaps_kept: usize,
}

/// Đánh dấu «đã biết» cho các mục chưa học trong `ids`; mục đã có trạng thái giữ nguyên, và mục đang
/// là lỗ hổng (vừa trả lời sai) cũng giữ nguyên để vẫn hiện thành lỗ hổng và bài mới.
pub fn mark_known_bulk(conn: &Connection, ids: &[i64], now: DateTime<Utc>) -> Result<BulkKnown> {
    let touched = touched_items(conn)?;
    let gaps = gap_ids(conn)?;
    let mut out = BulkKnown::default();
    for id in ids {
        if touched.contains(id) {
            out.kept += 1;
            continue;
        }
        if gaps.contains(id) {
            out.gaps_kept += 1;
            continue;
        }
        super::mark_known(conn, *id, now)?;
        out.marked += 1;
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Độ vững: mục «vững» và độ phủ từng cấp

/// Kỹ năng chính của một loại mục: «vững» khi mọi thẻ kỹ năng chính đã vững (lịch giãn ~1 tuần).
pub fn main_skills(kind: &str) -> &'static [memory::Skill] {
    match kind {
        KIND_WORD => &planner::WORD_SKILLS,
        KIND_GRAMMAR => &[memory::Skill::Usage],
        content::KIND_KANJI => &[memory::Skill::Kanji],
        _ => &[],
    }
}

/// Mục đã «vững» (mọi thẻ kỹ năng chính đã vững), theo loại mục.
pub fn solid_items(conn: &Connection) -> Result<HashSet<i64>> {
    // Mỗi kỹ năng chính chỉ có ở một loại mục (từ: hiểu nghĩa và đọc được; mẫu: dùng trong câu;
    // kanji: thẻ kanji), nên hợp ba tập là đủ.
    let mut out = HashSet::new();
    for kind in [KIND_WORD, KIND_GRAMMAR, content::KIND_KANJI] {
        out.extend(memory::items_solid_in(conn, main_skills(kind))?);
    }
    Ok(out)
}

/// Độ phủ một cấp: tổng số mục đáng học (còn trong dữ liệu gốc) và số mục theo trạng thái.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct KindCoverage {
    pub total: usize,
    /// «Biết từ trước» (bài dò đúng, sếp đánh dấu).
    pub known: usize,
    /// Đã vững hoặc đã thuộc.
    pub solid: usize,
    /// Đang học (chưa vững).
    pub learning: usize,
}

impl KindCoverage {
    /// Phần trăm đã nắm (biết từ trước + vững), làm tròn.
    pub fn percent(&self) -> i64 {
        if self.total == 0 {
            return 0;
        }
        (((self.known + self.solid) * 100 + self.total / 2) / self.total) as i64
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LevelCoverage {
    pub level: i64,
    pub words: KindCoverage,
    pub grammar: KindCoverage,
    pub words_percent: i64,
    pub grammar_percent: i64,
}

/// Độ phủ từng cấp JLPT (N5 → N1): từ và mẫu ngữ pháp. Kanji không có cấp JLPT mới trong dữ liệu
/// gốc nên không chia theo cấp.
pub fn coverage(conn: &Connection) -> Result<Vec<LevelCoverage>> {
    let items = content::leveled_items(conn, LANG_JA)?;
    let states = all_states(conn)?;
    let solid = solid_items(conn)?;
    let mut by_level: HashMap<i64, (KindCoverage, KindCoverage)> = HashMap::new();
    for it in items {
        let Some(level) = it.level else { continue };
        let entry = by_level.entry(level).or_default();
        let cov = if it.kind == KIND_WORD {
            &mut entry.0
        } else if it.kind == KIND_GRAMMAR {
            &mut entry.1
        } else {
            continue;
        };
        cov.total += 1;
        match states.get(&it.id) {
            Some(ItemState::KnownBefore) => cov.known += 1,
            Some(ItemState::Mastered) => cov.solid += 1,
            Some(ItemState::Learning) if solid.contains(&it.id) => cov.solid += 1,
            Some(ItemState::Learning) => cov.learning += 1,
            _ => {}
        }
    }
    let mut out: Vec<LevelCoverage> = (1..=5)
        .rev()
        .filter_map(|l| {
            by_level.remove(&l).map(|(w, g)| LevelCoverage {
                level: l,
                words_percent: w.percent(),
                grammar_percent: g.percent(),
                words: w,
                grammar: g,
            })
        })
        .collect();
    out.sort_by_key(|a| std::cmp::Reverse(a.level));
    Ok(out)
}

/// Trạng thái của mọi mục đã có trạng thái.
pub fn all_states(conn: &Connection) -> Result<HashMap<i64, ItemState>> {
    let mut stmt = conn.prepare("SELECT item_id, state FROM item_state")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    let mut out = HashMap::new();
    for row in rows {
        let (id, s) = row?;
        if let Some(s) = ItemState::parse(&s) {
            out.insert(id, s);
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Lỗ hổng

/// Một lỗ hổng: mục trả lời sai ở bài dò đầu vào hoặc ở câu dò, chưa vững trở lại.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Gap {
    pub item_id: i64,
    pub kind: String,
    pub text: String,
    pub level: Option<i64>,
    /// `placement` (bài dò đầu vào) hoặc `probe` (câu dò).
    pub source: String,
    /// Trạng thái hiện tại: `new` (chưa học), `learning` (đang lấp).
    pub status: String,
}

/// Lỗ hổng đang có: mục sai ở bài dò hoặc câu dò mà chưa vững, chưa bị bỏ, còn trong dữ liệu gốc.
/// Mục sai rồi sau đó trả lời đúng ở bài dò hay câu dò mới hơn thì không còn là lỗ hổng.
pub fn gaps(conn: &Connection) -> Result<Vec<Gap>> {
    let mut latest: HashMap<i64, (String, bool, String)> = HashMap::new();
    for (item, correct, at) in assessment::placement::results(conn)? {
        put_latest(&mut latest, item, correct, at, "placement");
    }
    for (item, correct, at) in planner::probe::results(conn)? {
        put_latest(&mut latest, item, correct, at, "probe");
    }
    let solid = solid_items(conn)?;
    let retired = content::retired_items(conn)?;
    let mut out = Vec::new();
    for (item, (_, correct, source)) in latest {
        if correct || solid.contains(&item) || retired.contains(&item) {
            continue;
        }
        let status = match state_of(conn, item)? {
            Some(ItemState::Dropped) | Some(ItemState::KnownBefore) | Some(ItemState::Mastered) => {
                continue
            }
            Some(ItemState::Learning) => "learning",
            None => "new",
        };
        let Some(kind) = content::item_kind(conn, item)? else {
            continue;
        };
        let key = content::item_key(conn, item)?.unwrap_or_default();
        let text = if kind == KIND_WORD {
            content::split_word_key(&key).0
        } else {
            key
        };
        out.push(Gap {
            item_id: item,
            kind,
            text,
            level: content::jlpt_level_of(conn, item)?,
            source: source.to_string(),
            status: status.to_string(),
        });
    }
    out.sort_by(|a, b| {
        b.level
            .unwrap_or(0)
            .cmp(&a.level.unwrap_or(0))
            .then(a.item_id.cmp(&b.item_id))
    });
    Ok(out)
}

fn put_latest(
    map: &mut HashMap<i64, (String, bool, String)>,
    item: i64,
    correct: bool,
    at: String,
    source: &str,
) {
    match map.get(&item) {
        Some((prev, _, _)) if *prev >= at => {}
        _ => {
            map.insert(item, (at, correct, source.to_string()));
        }
    }
}

/// Id các lỗ hổng (để bộ xếp lộ trình cộng điểm).
pub fn gap_ids(conn: &Connection) -> Result<HashSet<i64>> {
    Ok(gaps(conn)?.into_iter().map(|g| g.item_id).collect())
}
