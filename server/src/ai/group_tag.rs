//! `grammar_group`: gắn nhóm chức năng (danh sách cố định [`grammar::GROUPS`]) cho mẫu ngữ pháp theo
//! lô, để danh sách «Ngữ pháp» xem được theo nhóm mà không phải chờ soạn bài giảng từng mẫu. Một mẫu
//! có thể thuộc 1–3 nhóm. Bài giảng (`grammar_lesson`) cũng gắn nhóm; nhóm sếp sửa tay luôn thắng.
//!
//! Cả đường dọc của loại việc này nằm ở đây; `ai/mod.rs` chỉ nối vào `prompt_for`, `check_shape`,
//! `apply_result`. Việc chỉ được xếp khi sếp bấm ở màn quản lý AI (không tự chạy).

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::prompt::{level_text, RULES};
use super::schema::{version_of, KIND_GRAMMAR_GROUP};
use super::{enqueue, job_by_key};
use crate::content::grammar::{self, GROUPS};
use crate::content::{self, FIELD_GROUPS};

/// Số mẫu mỗi việc.
pub const BATCH: usize = 30;
/// Tổng việc gắn nhóm đang chờ hoặc chạy không vượt quá chừng này (đủ cho cả kho một lần).
pub const MAX_OPEN_JOBS: i64 = 24;
pub const MAX_GROUPS: usize = 3;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroupPattern {
    pub id: i64,
    pub pattern: String,
    pub level: Option<i64>,
    /// Nghĩa ngắn (tiếng Việt nếu có, không thì tiếng Anh).
    pub meaning: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroupInput {
    pub patterns: Vec<GroupPattern>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawItem {
    id: i64,
    groups: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawResult {
    items: Vec<RawItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroupItem {
    pub id: i64,
    pub groups: Vec<String>,
}

/// Kiểm kết quả `grammar_group` v1: mỗi id gửi đi được trả lời đúng một lần, 1–3 mã nhóm có trong
/// danh sách cố định. Sai một mẫu thì bỏ cả lô.
pub fn validate(input: &GroupInput, value: Value) -> Result<Vec<GroupItem>, String> {
    let raw: RawResult =
        serde_json::from_value(value).map_err(|e| format!("sai khuôn grammar_group v1: {e}"))?;
    let ids: HashSet<i64> = input.patterns.iter().map(|p| p.id).collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in raw.items {
        if !ids.contains(&item.id) {
            return Err(format!("id {} không có trong danh sách gửi đi", item.id));
        }
        if !seen.insert(item.id) {
            return Err(format!("id {} được trả lời hai lần", item.id));
        }
        let mut groups: Vec<String> = Vec::new();
        for g in item.groups {
            let g = g.trim().to_string();
            if grammar::group_label(&g).is_none() {
                return Err(format!("id {}: nhóm lạ “{g}”", item.id));
            }
            if !groups.contains(&g) {
                groups.push(g);
            }
        }
        if groups.is_empty() || groups.len() > MAX_GROUPS {
            return Err(format!("id {}: cần 1–{MAX_GROUPS} nhóm", item.id));
        }
        out.push(GroupItem {
            id: item.id,
            groups,
        });
    }
    let missing: Vec<String> = input
        .patterns
        .iter()
        .filter(|p| !seen.contains(&p.id))
        .map(|p| p.id.to_string())
        .collect();
    if !missing.is_empty() {
        return Err(format!("thiếu câu trả lời cho id {}", missing.join(", ")));
    }
    Ok(out)
}

pub fn prompt(input: &GroupInput) -> String {
    let groups: Vec<String> = GROUPS
        .iter()
        .map(|(id, label)| format!("- {id}: {label}"))
        .collect();
    let lines: Vec<String> = input
        .patterns
        .iter()
        .map(|p| {
            format!(
                "- id {}: {} ({}) — {}",
                p.id,
                p.pattern,
                level_text(p.level),
                if p.meaning.is_empty() {
                    "(chưa có nghĩa)"
                } else {
                    p.meaning.as_str()
                }
            )
        })
        .collect();
    let mut out = String::new();
    out.push_str("Bạn là Lingora Coach, trợ lý soạn bài tiếng Nhật cho người Việt.\n");
    out.push_str(RULES);
    out.push_str(
        "\n\nXếp mỗi mẫu ngữ pháp dưới đây vào nhóm chức năng (chỉ dùng mã trong danh sách):\n",
    );
    out.push_str(&groups.join("\n"));
    out.push_str("\n\nMẫu cần xếp:\n");
    out.push_str(&lines.join("\n"));
    out.push_str(&format!(
        "\n\nKhuôn JSON:\n{{\"items\": [{{\"id\": id mẫu, \"groups\": [\"mã nhóm\"]}}]}}\n\n\
         Yêu cầu:\n\
         - Trả lời đủ mọi id, mỗi id một lần.\n\
         - Mỗi mẫu 1–{MAX_GROUPS} nhóm theo chức năng chính; chỉ thêm nhóm phụ khi mẫu thật sự dùng theo nghĩa đó.\n\
         - Trợ từ (は, が, に, で…) thuộc particle; mẫu chia thể (て形, ない形…) thuộc conjugation_form.\n"
    ));
    out
}

/// Ghi nhóm (origin `ai`; không ghi đè nhóm sếp đã sửa tay).
pub fn apply(conn: &Connection, items: &[GroupItem], now: &str) -> Result<()> {
    for it in items {
        if content::item_kind(conn, it.id)?.as_deref() != Some(content::KIND_GRAMMAR) {
            continue;
        }
        content::set_ai_field(
            conn,
            it.id,
            FIELD_GROUPS,
            &serde_json::to_string(&it.groups)?,
            now,
        )?;
    }
    Ok(())
}

fn input_key(ids: &[i64]) -> String {
    let mut sorted = ids.to_vec();
    sorted.sort_unstable();
    format!(
        "ids:{}",
        sorted
            .iter()
            .map(i64::to_string)
            .collect::<Vec<_>>()
            .join(",")
    )
}

fn ids_of_key(key: &str) -> Vec<i64> {
    key.strip_prefix("ids:")
        .unwrap_or("")
        .split(',')
        .filter_map(|n| n.parse().ok())
        .collect()
}

/// Mẫu đang nằm trong việc chờ/chạy và trong việc đã dừng ở «lỗi».
fn cover(conn: &Connection) -> Result<(HashSet<i64>, HashSet<i64>, i64)> {
    let (mut open, mut failed, mut open_jobs) = (HashSet::new(), HashSet::new(), 0);
    let Some(version) = version_of(KIND_GRAMMAR_GROUP) else {
        return Ok((open, failed, open_jobs));
    };
    let mut stmt = conn.prepare(
        "SELECT input_key, status FROM ai_job
         WHERE kind = ?1 AND schema_version = ?2 AND status IN ('pending', 'running', 'failed')",
    )?;
    let rows = stmt.query_map(params![KIND_GRAMMAR_GROUP, version], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (key, status) = row?;
        if status == "failed" {
            failed.extend(ids_of_key(&key));
        } else {
            open_jobs += 1;
            open.extend(ids_of_key(&key));
        }
    }
    Ok((open, failed, open_jobs))
}

/// Kết quả một lần bấm «Gắn nhóm».
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EnqueueReport {
    pub queued: usize,
    pub already: usize,
    pub remaining: usize,
}

/// Xếp việc gắn nhóm cho các mẫu chưa có nhóm (mọi cấp, N5 trước). Không gọi AI.
pub fn enqueue_missing(conn: &Connection, now: DateTime<Utc>) -> Result<EnqueueReport> {
    let rows = grammar::list(conn, None)?;
    let (open, _, open_jobs) = cover(conn)?;
    let missing: Vec<&grammar::GrammarRow> = rows.iter().filter(|r| r.groups.is_empty()).collect();
    let already = missing.iter().filter(|r| open.contains(&r.id)).count();
    let todo: Vec<&grammar::GrammarRow> = missing
        .iter()
        .copied()
        .filter(|r| !open.contains(&r.id))
        .collect();
    let room = usize::try_from(MAX_OPEN_JOBS - open_jobs).unwrap_or(0);
    let mut queued = 0;
    for chunk in todo.chunks(BATCH).take(room) {
        let ids: Vec<i64> = chunk.iter().map(|r| r.id).collect();
        let key = input_key(&ids);
        let force = match job_by_key(conn, KIND_GRAMMAR_GROUP, &key)? {
            Some(j) if j.status == "failed" => true,
            Some(_) => continue,
            None => false,
        };
        let input = GroupInput {
            patterns: chunk
                .iter()
                .map(|r| GroupPattern {
                    id: r.id,
                    pattern: r.pattern.clone(),
                    level: r.level,
                    meaning: r
                        .meaning_vi
                        .clone()
                        .or_else(|| r.meaning_en.clone())
                        .unwrap_or_default(),
                })
                .collect(),
        };
        enqueue(
            conn,
            KIND_GRAMMAR_GROUP,
            &key,
            &serde_json::to_value(&input)?,
            now,
            force,
        )?;
        queued += chunk.len();
    }
    Ok(EnqueueReport {
        queued,
        already,
        remaining: todo.len().saturating_sub(queued),
    })
}

/// Tiến độ gắn nhóm: tổng, đã có nhóm, đang chạy, lỗi; và số mẫu mỗi nhóm.
pub fn progress(conn: &Connection) -> Result<Value> {
    let rows = grammar::list(conn, None)?;
    let (open, failed, open_jobs) = cover(conn)?;
    let mut per_group: HashMap<&str, usize> = HashMap::new();
    let (mut tagged, mut in_flight, mut failed_n) = (0, 0, 0);
    for r in &rows {
        if r.groups.is_empty() {
            if open.contains(&r.id) {
                in_flight += 1;
            } else if failed.contains(&r.id) {
                failed_n += 1;
            }
            continue;
        }
        tagged += 1;
        for g in &r.groups {
            if let Some((id, _)) = GROUPS.iter().find(|(id, _)| id == g) {
                *per_group.entry(id).or_default() += 1;
            }
        }
    }
    Ok(json!({
        "total": rows.len(),
        "tagged": tagged,
        "pending": rows.len() - tagged,
        "in_flight": in_flight,
        "failed": failed_n,
        "open_jobs": open_jobs,
        "per_group": per_group,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> GroupInput {
        GroupInput {
            patterns: vec![
                GroupPattern {
                    id: 1,
                    pattern: "〜に（destination）".into(),
                    level: Some(5),
                    meaning: "đích đến".into(),
                },
                GroupPattern {
                    id: 2,
                    pattern: "〜たら".into(),
                    level: Some(4),
                    meaning: "nếu, khi".into(),
                },
            ],
        }
    }

    #[test]
    fn every_id_once_and_only_fixed_groups() {
        let ok = json!({"items": [
            {"id": 1, "groups": ["particle"]},
            {"id": 2, "groups": ["condition", "time_order", "condition"]}
        ]});
        let out = validate(&input(), ok).unwrap();
        assert_eq!(out[1].groups, vec!["condition", "time_order"]);

        let missing = json!({"items": [{"id": 1, "groups": ["particle"]}]});
        assert!(validate(&input(), missing).unwrap_err().contains("thiếu"));
        let foreign = json!({"items": [
            {"id": 1, "groups": ["particle"]}, {"id": 2, "groups": ["condition"]},
            {"id": 9, "groups": ["particle"]}]});
        assert!(validate(&input(), foreign).is_err());
        let bad = json!({"items": [
            {"id": 1, "groups": ["magic"]}, {"id": 2, "groups": ["condition"]}]});
        assert!(validate(&input(), bad).unwrap_err().contains("nhóm lạ"));
        let empty = json!({"items": [
            {"id": 1, "groups": []}, {"id": 2, "groups": ["condition"]}]});
        assert!(validate(&input(), empty).is_err());
    }

    #[test]
    fn prompt_lists_all_groups_and_patterns() {
        let p = prompt(&input());
        for (g, _) in GROUPS {
            assert!(p.contains(g));
        }
        assert!(p.contains("id 2: 〜たら"));
    }
}
