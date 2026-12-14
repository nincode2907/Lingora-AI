//! Kế hoạch dạy của Unit (Unit Teaching Plan): dựng đầu vào, lưu phiên bản, sự kiện xếp việc.
//!
//! Bảng của phần này: `unit_plan`. Khuôn và phần kiểm ở `ai::unit_plan_schema`.
//!
//! Trách nhiệm (sếp chốt ngày 12/12/2026): lộ trình chọn học gì; `path_units` nhóm mục và giữ thứ tự
//! giữa các Unit; kế hoạch dạy chỉ quyết định thứ tự trình bày và hoạt động **trong** Unit; buổi học
//! hằng ngày quyết định hôm nay làm tới đâu; FSRS quyết định khi nào ôn. Kế hoạch dạy không đổi lịch
//! ôn, không thêm bớt mục.
//!
//! - Khoá Unit: mã mục tiêu và mã tập mục của Unit, nên đổi mục tiêu thì Unit mới có khoá mới và bản
//!   kế hoạch cũ không bị dùng nhầm. Lịch sử không bị xoá.
//! - Soạn trước vừa đủ: chỉ Unit đang học và Unit kế tiếp, Unit đang học trước; mỗi lần một việc.
//!   Việc lỗi thì không xếp lại (buổi học vẫn chạy bằng nội dung hiện có).
//! - Không soạn lại sau mỗi câu trả lời. AI soạn lại (ví dụ khi đổi khuôn) thì giữ các trường sếp đã
//!   sửa tay (`edited_fields`).
//! - Kiến thức nền gửi AI kèm trạng thái theo kỹ năng do code tính: `accessed` (đã gặp, chưa đúng lần
//!   nào), `recognised` (đã đúng khi còn đang học), `recalled` (đã qua giai đoạn học của FSRS),
//!   `consolidated` (lịch ôn đã giãn tới mức vững), `weak` (đang có lỗ hổng chưa khắc phục).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use anyhow::{anyhow, Result};
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::json;

use super::units::{self, Unit};
use crate::ai;
use crate::ai::schema::KIND_UNIT_PLAN;
use crate::ai::unit_plan_schema::{
    self as ups, KnownRelation, PlanItemIn, PriorItemIn, RawAnchor, UnitPlan, UnitPlanInput,
};
use crate::assessment::weak::{self, GapStatus};
use crate::content;
use crate::db;
use crate::memory::{self, AnswerRow, CardRow};
use crate::profile::{self, goal, ItemState};

/// Số mục kiến thức nền tối đa gửi AI.
pub const MAX_PRIOR: usize = 24;

/// Loại liên kết dùng chung được coi là quan hệ kiến thức (để tìm kiến thức nền và báo AI).
const KNOWLEDGE_LINKS: [&str; 8] = [
    content::LINK_KANJI_IN_WORD,
    content::LINK_PREREQUISITE,
    content::LINK_RECOMMENDED_BEFORE,
    content::LINK_RELATED,
    content::LINK_EXTENSION,
    content::LINK_CONFUSABLE,
    content::LINK_PERSONAL_CONFUSION,
    content::LINK_COMPONENT,
];

/// Khoá ổn định của một Unit: mục tiêu và tập mục (theo thứ tự trong Unit).
pub fn unit_key(goal_id: i64, item_ids: &[i64]) -> String {
    format!("{goal_id}:{}", units::fingerprint(item_ids))
}

fn job_key(unit_key: &str) -> String {
    format!("plan:{unit_key}")
}

/// Một phiên bản kế hoạch đã lưu.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StoredPlan {
    pub id: i64,
    pub unit_key: String,
    pub goal_id: i64,
    pub version: i64,
    pub schema_version: i64,
    pub status: String,
    /// `ai`, `manual` (bản do sếp sửa) hoặc `mixed` (AI soạn lại, giữ phần sếp sửa).
    pub origin: String,
    pub job_id: Option<i64>,
    pub model: Option<String>,
    pub plan: UnitPlan,
    pub edited_fields: Vec<String>,
    pub created_at: String,
}

const COLUMNS: &str = "id, unit_key, goal_id, version, schema_version, status, origin, job_id, \
                       model, plan, edited_fields, created_at";

fn read_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<(StoredPlan, String, String)> {
    Ok((
        StoredPlan {
            id: r.get(0)?,
            unit_key: r.get(1)?,
            goal_id: r.get(2)?,
            version: r.get(3)?,
            schema_version: r.get(4)?,
            status: r.get(5)?,
            origin: r.get(6)?,
            job_id: r.get(7)?,
            model: r.get(8)?,
            plan: UnitPlan {
                objective: None,
                teaching_points: Vec::new(),
                relations: Vec::new(),
                anchors: Vec::new(),
                intro_order: None,
                practice: Vec::new(),
                dropped: Vec::new(),
            },
            edited_fields: Vec::new(),
            created_at: r.get(11)?,
        },
        r.get(9)?,
        r.get(10)?,
    ))
}

fn finish_row((mut p, plan, edited): (StoredPlan, String, String)) -> Result<StoredPlan> {
    p.plan = serde_json::from_str(&plan)?;
    p.edited_fields = serde_json::from_str(&edited)?;
    Ok(p)
}

/// Bản đang dùng của Unit `key`.
pub fn active(conn: &Connection, key: &str) -> Result<Option<StoredPlan>> {
    let row = conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM unit_plan WHERE unit_key = ?1 AND status = 'active'"),
            [key],
            read_row,
        )
        .optional()?;
    row.map(finish_row).transpose()
}

/// Một phiên bản theo mã.
pub fn by_id(conn: &Connection, id: i64) -> Result<Option<StoredPlan>> {
    let row = conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM unit_plan WHERE id = ?1"),
            [id],
            read_row,
        )
        .optional()?;
    row.map(finish_row).transpose()
}

/// Mọi phiên bản của Unit `key`, mới trước.
pub fn history(conn: &Connection, key: &str) -> Result<Vec<StoredPlan>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM unit_plan WHERE unit_key = ?1 ORDER BY version DESC"
    ))?;
    let rows = stmt.query_map([key], read_row)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(finish_row(row?)?);
    }
    Ok(out)
}

/// Nguồn của một phiên bản mới.
struct Source<'a> {
    key: &'a str,
    goal_id: i64,
    origin: &'a str,
    job_id: Option<i64>,
    model: Option<&'a str>,
}

fn insert_version(
    conn: &Connection,
    src: Source<'_>,
    plan: &UnitPlan,
    edited: &BTreeSet<String>,
    now: DateTime<Utc>,
) -> Result<StoredPlan> {
    let Source {
        key,
        goal_id,
        origin,
        job_id,
        model,
    } = src;
    let version: i64 = conn.query_row(
        "SELECT COALESCE(MAX(version), 0) + 1 FROM unit_plan WHERE unit_key = ?1",
        [key],
        |r| r.get(0),
    )?;
    conn.execute(
        "UPDATE unit_plan SET status = 'superseded' WHERE unit_key = ?1 AND status = 'active'",
        [key],
    )?;
    conn.execute(
        "INSERT INTO unit_plan (unit_key, goal_id, version, schema_version, status, origin, job_id,
                                model, plan, edited_fields, created_at)
         VALUES (?1, ?2, ?3, ?4, 'active', ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            key,
            goal_id,
            version,
            ups::UNIT_PLAN_VERSION,
            origin,
            job_id,
            model,
            serde_json::to_string(plan)?,
            serde_json::to_string(edited)?,
            db::ts(now)
        ],
    )?;
    active(conn, key)?.ok_or_else(|| anyhow!("không đọc lại được kế hoạch vừa lưu"))
}

/// Trường của kế hoạch mà sếp sửa tay được (mỗi trường được bảo vệ riêng).
pub const EDITABLE_FIELDS: [&str; 3] = ["objective", "anchors", "relations"];

/// Lấy trường `field` của `from` đặt vào `to`.
fn take_field(to: &mut UnitPlan, from: &UnitPlan, field: &str) {
    match field {
        "objective" => to.objective = from.objective.clone(),
        "anchors" => to.anchors = from.anchors.clone(),
        "relations" => to.relations = from.relations.clone(),
        _ => {}
    }
}

/// Lưu kế hoạch AI vừa soạn (đã kiểm). Bản đang dùng có phần sếp sửa tay thì giữ phần đó, rồi bỏ lại
/// các phần phụ thuộc không còn khớp.
pub fn save_ai(
    conn: &Connection,
    key: &str,
    goal_id: i64,
    job_id: Option<i64>,
    model: Option<&str>,
    plan: &UnitPlan,
    now: DateTime<Utc>,
) -> Result<StoredPlan> {
    let current = active(conn, key)?;
    let edited: BTreeSet<String> = current
        .as_ref()
        .map(|c| c.edited_fields.iter().cloned().collect())
        .unwrap_or_default();
    let mut merged = plan.clone();
    if let Some(c) = &current {
        for f in &edited {
            take_field(&mut merged, &c.plan, f);
        }
        if !edited.is_empty() {
            ups::drop_dependents(&mut merged);
        }
    }
    let origin = if edited.is_empty() { "ai" } else { "mixed" };
    let src = Source {
        key,
        goal_id,
        origin,
        job_id,
        model,
    };
    insert_version(conn, src, &merged, &edited, now)
}

/// Bản sửa tay của sếp (chế độ nâng cao trong chi tiết Unit).
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct PlanEdit {
    #[serde(default)]
    pub objective: Option<String>,
    /// Thay toàn bộ câu ví dụ xuyên suốt.
    #[serde(default)]
    pub anchors: Option<Vec<RawAnchor>>,
    /// Gỡ quan hệ (từ, tới, loại).
    #[serde(default)]
    pub remove_relations: Vec<(i64, i64, String)>,
}

/// Áp bản sửa tay lên bản đang dùng: kiểm bằng cùng luật với bản AI, bỏ phần phụ thuộc không còn
/// khớp, ghi phiên bản mới `manual` và đánh dấu các trường đã sửa. Lỗi nội dung trả `Ok(Err)`.
pub fn edit(
    conn: &Connection,
    input: &UnitPlanInput,
    change: &PlanEdit,
    now: DateTime<Utc>,
) -> Result<std::result::Result<StoredPlan, String>> {
    let Some(current) = active(conn, &input.unit_key)? else {
        return Ok(Err("Unit này chưa có kế hoạch dạy".into()));
    };
    let mut plan = current.plan.clone();
    let mut edited: BTreeSet<String> = current.edited_fields.iter().cloned().collect();
    if let Some(o) = &change.objective {
        match ups::check_objective(o) {
            Ok(t) => plan.objective = Some(t),
            Err(e) => return Ok(Err(e)),
        }
        edited.insert("objective".into());
    }
    if let Some(list) = &change.anchors {
        if list.len() > ups::MAX_ANCHORS {
            return Ok(Err(format!("tối đa {} câu ví dụ", ups::MAX_ANCHORS)));
        }
        let mut out = Vec::new();
        for a in list {
            match ups::check_anchor(input, a, false) {
                Ok(x) => out.push(x),
                Err(e) => return Ok(Err(e)),
            }
        }
        plan.anchors = out;
        edited.insert("anchors".into());
    }
    if !change.remove_relations.is_empty() {
        plan.relations.retain(|r| {
            !change
                .remove_relations
                .iter()
                .any(|(f, t, k)| *f == r.from && *t == r.to && *k == r.kind)
        });
        edited.insert("relations".into());
    }
    ups::drop_dependents(&mut plan);
    let src = Source {
        key: &input.unit_key,
        goal_id: current.goal_id,
        origin: "manual",
        job_id: None,
        model: None,
    };
    Ok(Ok(insert_version(conn, src, &plan, &edited, now)?))
}

// ---------------------------------------------------------------------------------------------
// Kiến thức nền và trạng thái theo kỹ năng

/// Trạng thái một kỹ năng của mục nền (xem đầu tệp); `None` khi sếp chưa gặp kỹ năng này.
pub fn skill_state(
    card: &CardRow,
    rows: &[&AnswerRow],
    gap: Option<GapStatus>,
) -> Option<&'static str> {
    if rows.is_empty() && card.reps == 0 {
        return None;
    }
    if gap.is_some_and(|g| !g.resolved()) {
        return Some("weak");
    }
    if card.is_solid() {
        return Some("consolidated");
    }
    if card.state == "review" {
        return Some("recalled");
    }
    let correct = rows
        .iter()
        .any(|a| a.rating >= 3 && a.hints_used == 0 && !a.gave_up);
    Some(if correct { "recognised" } else { "accessed" })
}

fn known_before(conn: &Connection, id: i64) -> Result<bool> {
    Ok(matches!(
        profile::state_of(conn, id)?,
        Some(ItemState::KnownBefore | ItemState::Mastered)
    ) || super::radar::confirmed_at(conn, id)?.is_some())
}

/// Trạng thái theo kỹ năng của các mục `ids` (mục chưa gặp kỹ năng nào thì không có).
fn skill_states(
    conn: &Connection,
    ids: &[i64],
    now: DateTime<Utc>,
) -> Result<HashMap<i64, BTreeMap<String, String>>> {
    let answers = memory::answers_of_items(conn, ids)?;
    let mut by_card: HashMap<(i64, &str), Vec<&AnswerRow>> = HashMap::new();
    for a in answers.iter().filter(|a| a.answered_at <= now) {
        by_card
            .entry((a.item_id, a.skill.as_str()))
            .or_default()
            .push(a);
    }
    let mut out = HashMap::new();
    for &id in ids {
        let mut skills = BTreeMap::new();
        for card in memory::cards_of_item(conn, id)? {
            let rows = by_card
                .get(&(id, card.skill.as_str()))
                .cloned()
                .unwrap_or_default();
            let gap = weak::gap_status_of(
                &rows,
                super::local_day,
                now,
                crate::coach::GAP_LOOKBACK_DAYS,
            );
            if let Some(s) = skill_state(&card, &rows, gap) {
                skills.insert(card.skill.clone(), s.to_string());
            }
        }
        if !skills.is_empty() {
            out.insert(id, skills);
        }
    }
    Ok(out)
}

/// Số lỗi cùng nhóm tối thiểu (trong khoảng nhìn lại của lỗ hổng) để coi là điểm yếu: một lần sai có
/// thể là nhầm tay, chưa đủ căn cứ (cổng dữ liệu của Coach).
pub const MIN_SAME_MISTAKES: usize = 2;

/// Điểm yếu của mục Unit và mục nền (nhanxet 12/12/2026 vòng sau, mục 6), code tính từ dữ liệu học:
/// kỹ năng đang có lỗ hổng chưa khắc phục (nghĩa, cách đọc, dùng trong câu), lỗi đã phân tích lặp lại
/// cùng nhóm (trợ từ, chia thể, nhầm hai mẫu, nghĩa, cách đọc), và cặp sếp từng nhầm. Mục của Unit
/// trước, tối đa [`ups::MAX_WEAKNESSES`].
fn weaknesses(
    conn: &Connection,
    unit_ids: &[i64],
    prior: &[PriorItemIn],
    links: &[(i64, i64, String)],
    now: DateTime<Utc>,
) -> Result<Vec<ups::WeaknessIn>> {
    let ids: Vec<i64> = unit_ids
        .iter()
        .copied()
        .chain(prior.iter().map(|p| p.id))
        .collect();
    let known: HashSet<i64> = ids.iter().copied().collect();
    let mut states = skill_states(conn, unit_ids, now)?;
    for p in prior {
        states.insert(p.id, p.skills.clone());
    }
    let since = now - chrono::Duration::days(crate::coach::GAP_LOOKBACK_DAYS);
    let mut found: Vec<(i64, &'static str, Option<i64>, String)> = Vec::new();
    // Một điểm yếu mỗi (mục, loại); “nhầm hai mục” tính theo cặp, không kể chiều.
    let mut push = |id: i64, kind: &'static str, other: Option<i64>, basis: String| {
        let dup = found.iter().any(|(i, k, o, _)| {
            *k == kind
                && (*i == id
                    || (kind == "confusion" && *i == other.unwrap_or(-1) && *o == Some(id)))
        });
        if !dup {
            found.push((id, kind, other, basis));
        }
    };
    for &id in &ids {
        if let Some(skills) = states.get(&id) {
            for (skill, kind) in [
                ("meaning", "meaning"),
                ("reading", "reading"),
                ("usage", "usage"),
            ] {
                if skills.get(skill).map(String::as_str) == Some("weak") {
                    push(id, kind, None, "đang có lỗ hổng chưa khắc phục".into());
                }
            }
        }
        let mut by_cat: HashMap<&'static str, (usize, Option<i64>)> = HashMap::new();
        for m in crate::assessment::mistake::of_item(conn, id, 20)? {
            if m.status != "analyzed" || db::parse_ts(&m.created_at)? < since {
                continue;
            }
            let kind = match m.category.as_deref() {
                Some("meaning") => "meaning",
                Some("reading") => "reading",
                Some("particle") => "particle",
                Some("conjugation") => "conjugation",
                Some("confusable") => "confusion",
                _ => continue,
            };
            let e = by_cat.entry(kind).or_insert((0, None));
            e.0 += 1;
            if e.1.is_none() {
                e.1 = m.confused_item_id.filter(|o| known.contains(o));
            }
        }
        let mut cats: Vec<_> = by_cat.into_iter().collect();
        cats.sort_by_key(|(k, _)| *k);
        for (kind, (n, other)) in cats {
            if n < MIN_SAME_MISTAKES || (kind == "confusion" && other.is_none()) {
                continue;
            }
            push(
                id,
                kind,
                other,
                format!(
                    "sai {n} lần cùng nhóm trong {} ngày",
                    crate::coach::GAP_LOOKBACK_DAYS
                ),
            );
        }
    }
    for (a, b, kind) in links {
        if kind == content::LINK_PERSONAL_CONFUSION && known.contains(a) && known.contains(b) {
            push(
                *a,
                "confusion",
                Some(*b),
                "sếp từng nhầm hai mục này".into(),
            );
        }
    }
    let unit: HashSet<i64> = unit_ids.iter().copied().collect();
    found.sort_by_key(|(id, _, _, _)| !unit.contains(id));
    Ok(found
        .into_iter()
        .take(ups::MAX_WEAKNESSES)
        .enumerate()
        .map(|(i, (item_id, kind, other_id, basis))| ups::WeaknessIn {
            key: format!("w{}", i + 1),
            item_id,
            kind: kind.into(),
            other_id,
            basis,
        })
        .collect())
}

/// Mục nền: mục ngoài Unit, nối với mục của Unit bằng quan hệ kiến thức dùng chung, và sếp đã gặp
/// (có thẻ ôn hoặc đã đánh dấu biết).
fn prior_items(
    conn: &Connection,
    unit_ids: &[i64],
    links: &[(i64, i64, String)],
    now: DateTime<Utc>,
) -> Result<Vec<PriorItemIn>> {
    let in_unit: HashSet<i64> = unit_ids.iter().copied().collect();
    let touched = profile::touched_items(conn)?;
    let with_cards = memory::items_with_cards(conn)?;
    let mut ids: Vec<i64> = Vec::new();
    for (a, b, _) in links {
        for id in [a, b] {
            if !in_unit.contains(id)
                && (touched.contains(id) || with_cards.contains(id))
                && !ids.contains(id)
            {
                ids.push(*id);
            }
        }
    }
    ids.truncate(MAX_PRIOR);
    let mut states = skill_states(conn, &ids, now)?;
    let mut out = Vec::new();
    for id in ids {
        let Some(l) = content::item_label_raw(conn, id)? else {
            continue;
        };
        let skills = states.remove(&id).unwrap_or_default();
        out.push(PriorItemIn {
            id,
            kind: l.kind,
            text: l.text,
            reading: l.reading,
            meaning: l.meaning.map(|m| m.chars().take(60).collect()),
            skills,
            known_before: known_before(conn, id)?,
        });
    }
    Ok(out)
}

/// Dựng đầu vào kế hoạch dạy cho Unit `unit` của mục tiêu `g`.
pub fn build_input(
    conn: &Connection,
    g: &goal::Goal,
    unit: &Unit,
    now: DateTime<Utc>,
) -> Result<UnitPlanInput> {
    let mut items = Vec::new();
    for id in &unit.item_ids {
        let Some(l) = content::item_label_raw(conn, *id)? else {
            continue;
        };
        items.push(PlanItemIn {
            id: *id,
            kind: l.kind,
            text: l.text,
            reading: l.reading,
            meaning: l.meaning.map(|m| m.chars().take(60).collect()),
            level: content::jlpt_level_of(conn, *id)?,
        });
    }
    let unit_ids: Vec<i64> = items.iter().map(|i| i.id).collect();
    let links = content::links_touching(conn, &unit_ids, &KNOWLEDGE_LINKS)?;
    let prior = prior_items(conn, &unit_ids, &links, now)?;
    let known: HashSet<i64> = unit_ids
        .iter()
        .copied()
        .chain(prior.iter().map(|p| p.id))
        .collect();
    let known_relations: Vec<KnownRelation> = links
        .iter()
        .filter(|(a, b, _)| known.contains(a) && known.contains(b))
        .map(|(a, b, k)| KnownRelation {
            from: *a,
            to: *b,
            kind: k.clone(),
        })
        .collect();
    let in_unit: HashSet<i64> = unit_ids.iter().copied().collect();
    let mut prereqs = Vec::new();
    for (item, reqs) in content::grammar::prerequisite_map(conn)? {
        if !in_unit.contains(&item) {
            continue;
        }
        for r in reqs {
            if in_unit.contains(&r) {
                prereqs.push((r, item));
            }
        }
    }
    prereqs.sort_unstable();
    let dismissed = content::dismissed_touching(conn, &unit_ids)?
        .into_iter()
        .map(|(from, to, kind)| KnownRelation { from, to, kind })
        .collect();
    let weaknesses = weaknesses(conn, &unit_ids, &prior, &links, now)?;
    Ok(UnitPlanInput {
        goal_id: g.id,
        goal: g.label(),
        unit_key: unit_key(g.id, &unit.item_ids),
        title: unit.title.clone(),
        can_do: unit.can_do.clone(),
        why: unit.why.clone(),
        items,
        prior,
        known_relations,
        prereqs,
        dismissed,
        weaknesses,
    })
}

// ---------------------------------------------------------------------------------------------
// Sự kiện xếp việc

/// Unit cần có kế hoạch: Unit đang học (Unit đầu tiên còn mục chưa học) và Unit kế tiếp, theo thứ tự
/// ưu tiên.
pub fn targets<'a>(units: &'a [Unit], touched: &HashSet<i64>) -> Vec<&'a Unit> {
    let Some(cur) = units
        .iter()
        .position(|u| u.item_ids.iter().any(|id| !touched.contains(id)))
    else {
        return Vec::new();
    };
    units.iter().skip(cur).take(2).collect()
}

/// Xếp tối đa một việc `unit_plan`: cho Unit đang học nếu chưa có kế hoạch, không thì cho Unit kế
/// tiếp. Đang có việc chờ thì thôi (việc xong sẽ gọi lại để chuẩn bị Unit kế tiếp). Trả `true` khi
/// vừa xếp.
pub fn maybe_enqueue(conn: &Connection, now: DateTime<Utc>) -> Result<bool> {
    let Some(g) = goal::current_goal(conn)? else {
        return Ok(false);
    };
    if ai::open_jobs(conn, KIND_UNIT_PLAN)? > 0 {
        return Ok(false);
    }
    let all = units::stored(conn, g.id)?;
    let touched = profile::touched_items(conn)?;
    let keys = ai::job_keys(conn, KIND_UNIT_PLAN)?;
    for u in targets(&all, &touched) {
        let key = unit_key(g.id, &u.item_ids);
        if keys.contains(&job_key(&key)) || active(conn, &key)?.is_some() {
            continue;
        }
        let input = build_input(conn, &g, u, now)?;
        ai::enqueue(
            conn,
            KIND_UNIT_PLAN,
            &job_key(&key),
            &json!(input),
            now,
            false,
        )?;
        return Ok(true);
    }
    Ok(false)
}

/// Ghi kết quả của việc `unit_plan` (gọi trong giao dịch ghi kết quả của hàng đợi).
pub fn on_job_done(
    conn: &Connection,
    job_id: i64,
    input: &UnitPlanInput,
    plan: &UnitPlan,
    model: Option<&str>,
    now: DateTime<Utc>,
) -> Result<StoredPlan> {
    let mut plan = plan.clone();
    check_support(conn, &mut plan)?;
    save_ai(
        conn,
        &input.unit_key,
        input.goal_id,
        Some(job_id),
        model,
        &plan,
        now,
    )
}

/// Knowledge-aware Content: câu neo có nhiều từ sếp chưa học hơn giới hạn (ngoài mục của câu) thì bỏ
/// câu khỏi điểm giảng (câu vẫn giữ cho bước luyện) và ghi lý do. Câu trong giới hạn được giao diện chú
/// thích từ hỗ trợ khi hiện.
pub fn check_support(conn: &Connection, plan: &mut UnitPlan) -> Result<()> {
    let scope = super::scope::Scope::load(conn)?;
    for a in &plan.anchors {
        let support = super::scope::in_text(conn, &scope, &a.ja, &a.uses)?;
        let Some(why) = super::scope::over_limit(&a.ja, &support) else {
            continue;
        };
        let mut detached = false;
        for p in &mut plan.teaching_points {
            if p.anchor.as_deref() == Some(a.key.as_str()) {
                p.anchor = None;
                detached = true;
            }
        }
        if detached {
            plan.dropped.push(ups::Dropped {
                field: "teaching_points".into(),
                reason: format!("{why}, bỏ câu “{}” khỏi điểm giảng", a.key),
            });
        }
    }
    Ok(())
}

/// Kế hoạch của các Unit thuộc mục tiêu hiện tại, cho màn quản trị AI và bước xem bằng mắt: Unit,
/// khoá, bản đang dùng (nếu có) và trạng thái việc AI.
#[derive(Debug, Clone, Serialize)]
pub struct UnitPlanView {
    pub seq: usize,
    pub title: String,
    pub unit_key: String,
    pub target: bool,
    pub job_status: Option<String>,
    pub plan: Option<StoredPlan>,
}

pub fn overview(conn: &Connection) -> Result<Vec<UnitPlanView>> {
    let Some(g) = goal::current_goal(conn)? else {
        return Ok(Vec::new());
    };
    let all = units::stored(conn, g.id)?;
    let touched = profile::touched_items(conn)?;
    let target_keys: HashSet<String> = targets(&all, &touched)
        .into_iter()
        .map(|u| unit_key(g.id, &u.item_ids))
        .collect();
    let mut out = Vec::new();
    for u in &all {
        let key = unit_key(g.id, &u.item_ids);
        out.push(UnitPlanView {
            seq: u.seq,
            title: u.title.clone(),
            target: target_keys.contains(&key),
            job_status: ai::job_by_key(conn, KIND_UNIT_PLAN, &job_key(&key))?.map(|j| j.status),
            plan: active(conn, &key)?,
            unit_key: key,
        });
    }
    Ok(out)
}

/// Tấm sửa tay trong chi tiết Unit (chế độ nâng cao): bản đang dùng kèm nhãn các mục được nhắc tới.
#[derive(Debug, Clone, Serialize)]
pub struct EditView {
    pub seq: usize,
    pub title: String,
    pub plan: Option<StoredPlan>,
    /// Chữ của các mục mà kế hoạch nhắc tới (mã → chữ).
    pub labels: BTreeMap<i64, String>,
}

fn unit_by_seq(conn: &Connection, seq: usize) -> Result<Option<(goal::Goal, Unit)>> {
    let Some(g) = goal::current_goal(conn)? else {
        return Ok(None);
    };
    let unit = units::stored(conn, g.id)?
        .into_iter()
        .find(|u| u.seq == seq);
    Ok(unit.map(|u| (g, u)))
}

pub fn edit_view(conn: &Connection, seq: usize) -> Result<Option<EditView>> {
    let Some((g, u)) = unit_by_seq(conn, seq)? else {
        return Ok(None);
    };
    let plan = active(conn, &unit_key(g.id, &u.item_ids))?;
    let mut labels = BTreeMap::new();
    if let Some(p) = &plan {
        let ids = p
            .plan
            .teaching_points
            .iter()
            .flat_map(|t| t.item_ids.iter())
            .chain(p.plan.anchors.iter().flat_map(|a| a.uses.iter()))
            .chain(p.plan.relations.iter().flat_map(|r| [&r.from, &r.to]));
        for id in ids {
            if labels.contains_key(id) {
                continue;
            }
            if let Some(l) = content::item_label(conn, *id)? {
                let text = if l.kind == content::KIND_GRAMMAR {
                    content::grammar::display_pattern_of(conn, *id, &l.text)?
                } else {
                    l.text
                };
                labels.insert(*id, text);
            }
        }
    }
    Ok(Some(EditView {
        seq: u.seq,
        title: u.title,
        plan,
        labels,
    }))
}

/// Sửa tay kế hoạch của Unit thứ `seq`. `None` khi không có Unit đó; lỗi nội dung trả `Some(Err)`.
pub fn edit_unit(
    conn: &Connection,
    seq: usize,
    change: &PlanEdit,
    now: DateTime<Utc>,
) -> Result<Option<std::result::Result<StoredPlan, String>>> {
    let Some((g, u)) = unit_by_seq(conn, seq)? else {
        return Ok(None);
    };
    let input = build_input(conn, &g, &u, now)?;
    Ok(Some(edit(conn, &input, change, now)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn unit(seq: usize, ids: &[i64]) -> Unit {
        Unit {
            seq,
            title: format!("Unit {seq}"),
            can_do: String::new(),
            why: String::new(),
            item_ids: ids.to_vec(),
        }
    }

    #[test]
    fn targets_are_the_current_unit_then_the_next() {
        let units = vec![unit(1, &[1, 2]), unit(2, &[3, 4]), unit(3, &[5, 6])];
        let touched: HashSet<i64> = [1, 2, 3].into();
        let t: Vec<usize> = targets(&units, &touched).iter().map(|u| u.seq).collect();
        assert_eq!(t, vec![2, 3]);
        let all: HashSet<i64> = (1..=6).collect();
        assert!(targets(&units, &all).is_empty());
    }

    #[test]
    fn unit_key_depends_on_goal_and_items() {
        assert_eq!(unit_key(1, &[1, 2]), unit_key(1, &[1, 2]));
        assert_ne!(unit_key(1, &[1, 2]), unit_key(2, &[1, 2]));
        assert_ne!(unit_key(1, &[1, 2]), unit_key(1, &[1, 3]));
    }

    fn card(state: &str, scheduled_days: i64, reps: i64) -> CardRow {
        let t = Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).unwrap();
        CardRow {
            id: 1,
            item_id: 1,
            skill: "meaning".into(),
            due: t,
            stability: 1.0,
            difficulty: 5.0,
            elapsed_days: 0,
            scheduled_days,
            reps,
            lapses: 0,
            state: state.into(),
            last_review: Some(t),
        }
    }

    fn answer(rating: i64, hints: i64) -> AnswerRow {
        AnswerRow {
            log_id: 1,
            card_id: 1,
            item_id: 1,
            skill: "meaning".into(),
            state_before: "new".into(),
            rating,
            exercise_type: "choice".into(),
            response_ms: 3000,
            answered_at: Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).unwrap(),
            session_id: None,
            hints_used: hints,
            gave_up: false,
        }
    }

    #[test]
    fn skill_states_do_not_treat_learned_as_solid() {
        let wrong = answer(1, 0);
        let hinted = answer(3, 1);
        let right = answer(3, 0);
        assert_eq!(skill_state(&card("new", 0, 0), &[], None), None);
        assert_eq!(
            skill_state(&card("learning", 0, 1), &[&wrong], None),
            Some("accessed")
        );
        assert_eq!(
            skill_state(&card("learning", 0, 1), &[&hinted], None),
            Some("accessed")
        );
        assert_eq!(
            skill_state(&card("learning", 0, 2), &[&wrong, &right], None),
            Some("recognised")
        );
        assert_eq!(
            skill_state(&card("review", 3, 3), &[&right], None),
            Some("recalled")
        );
        assert_eq!(
            skill_state(&card("review", 9, 4), &[&right], None),
            Some("consolidated")
        );
        assert_eq!(
            skill_state(&card("review", 9, 4), &[&right], Some(GapStatus::Active)),
            Some("weak")
        );
    }
}
