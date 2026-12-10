//! Cài đặt model và mức effort (`reasoning`) gửi codex-server (bảng `ai_setting`, mục #40).
//!
//! Có một mức chung (dòng `kind = '*'`) và tuỳ chọn mức riêng cho từng loại việc; trường nào của
//! mức riêng để trống thì lấy theo mức chung. Cài đặt đọc lại mỗi lần nhận việc, nên đổi xong có
//! hiệu lực ngay với việc chạy sau đó; việc đã xong không chạy lại vì đổi cài đặt (chỉ «Soạn lại»
//! mới chạy lại).
//!
//! Danh sách model và effort cho phép lấy từ catalog của codex-server (`data/models.json`, bản
//! `checked_on` 2026-10-02, đọc ngày 10/12/2026): chỉ các model `included` trong gói, mọi model
//! trong danh sách đều nhận cả bốn mức dưới đây. `/chat` nhận
//! `reasoning ∈ {minimal, low, medium, high, xhigh, max, ultra, persistent}` (`src/schema.ts`) và
//! trả 400 với giá trị lạ, nên app chỉ cho chọn trong danh sách này. Không mở `max`/`ultra`: dễ vượt
//! thời gian chờ 180 giây của một lời gọi.

use anyhow::Result;
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use super::schema;
use crate::db;

/// Model mặc định khi chưa có cài đặt.
pub const DEFAULT_MODEL: &str = "gpt-6-luna";
/// Mức effort mặc định khi chưa có cài đặt.
pub const DEFAULT_REASONING: &str = "low";
/// Model cho chọn (đúng tên id trong catalog của codex-server).
pub const MODELS: [&str; 4] = ["gpt-6-luna", "gpt-6-sol", "gpt-6-astra", "gpt-6.1-terra"];
/// Mức effort cho chọn, từ thấp tới cao.
pub const REASONING_LEVELS: [&str; 4] = ["low", "medium", "high", "xhigh"];
/// Khoá của dòng mức chung trong `ai_setting`.
const ALL: &str = "*";

/// Model và effort dùng cho một lời gọi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelChoice {
    pub model: String,
    pub reasoning: String,
}

impl Default for ModelChoice {
    fn default() -> Self {
        Self {
            model: DEFAULT_MODEL.to_string(),
            reasoning: DEFAULT_REASONING.to_string(),
        }
    }
}

/// Mức riêng của một loại việc; trường `None` lấy theo mức chung.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KindOverride {
    pub kind: String,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub reasoning: Option<String>,
}

/// Toàn bộ cài đặt: mức chung và các mức riêng.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiSettings {
    pub model: String,
    pub reasoning: String,
    #[serde(default)]
    pub overrides: Vec<KindOverride>,
}

fn check_model(model: &str) -> Result<(), String> {
    if MODELS.contains(&model) {
        Ok(())
    } else {
        Err(format!(
            "model «{model}» không có trong danh sách: {}",
            MODELS.join(", ")
        ))
    }
}

fn check_reasoning(reasoning: &str) -> Result<(), String> {
    if REASONING_LEVELS.contains(&reasoning) {
        Ok(())
    } else {
        Err(format!(
            "effort «{reasoning}» không hợp lệ, chỉ nhận: {}",
            REASONING_LEVELS.join(", ")
        ))
    }
}

/// Kiểm cài đặt trước khi lưu: model, effort trong danh sách; loại việc có thật, không trùng.
pub fn validate(s: &AiSettings) -> Result<(), String> {
    check_model(&s.model)?;
    check_reasoning(&s.reasoning)?;
    let mut seen = std::collections::HashSet::new();
    for o in &s.overrides {
        if !schema::ALL_KINDS.contains(&o.kind.as_str()) {
            return Err(format!("loại việc AI lạ: {}", o.kind));
        }
        if !seen.insert(o.kind.as_str()) {
            return Err(format!("loại việc {} bị lặp", o.kind));
        }
        if let Some(m) = &o.model {
            check_model(m)?;
        }
        if let Some(r) = &o.reasoning {
            check_reasoning(r)?;
        }
    }
    Ok(())
}

/// Đọc cài đặt hiện hành (chưa có thì mặc định `gpt-6-luna` / `low`, không có mức riêng).
pub fn load(conn: &Connection) -> Result<AiSettings> {
    let base: ModelChoice = conn
        .query_row(
            "SELECT model, reasoning FROM ai_setting WHERE kind = ?1",
            [ALL],
            |r| {
                Ok(ModelChoice {
                    model: r.get(0)?,
                    reasoning: r.get(1)?,
                })
            },
        )
        .optional()?
        .unwrap_or_default();
    let mut stmt = conn.prepare(
        "SELECT kind, model, reasoning FROM ai_setting
         WHERE kind != ?1 AND (model IS NOT NULL OR reasoning IS NOT NULL) ORDER BY kind",
    )?;
    let rows = stmt.query_map([ALL], |r| {
        Ok(KindOverride {
            kind: r.get(0)?,
            model: r.get(1)?,
            reasoning: r.get(2)?,
        })
    })?;
    let mut overrides = Vec::new();
    for row in rows {
        overrides.push(row?);
    }
    // Giữ thứ tự loại việc như trong app.
    overrides.sort_by_key(|o| {
        schema::ALL_KINDS
            .iter()
            .position(|k| *k == o.kind)
            .unwrap_or(usize::MAX)
    });
    Ok(AiSettings {
        model: base.model,
        reasoning: base.reasoning,
        overrides,
    })
}

/// Lưu toàn bộ cài đặt (thay hẳn bản cũ), trong một giao dịch. Gọi [`validate`] trước.
pub fn save(conn: &mut Connection, s: &AiSettings, now: DateTime<Utc>) -> Result<()> {
    let now = db::ts(now);
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM ai_setting", [])?;
    tx.execute(
        "INSERT INTO ai_setting (kind, model, reasoning, updated_at) VALUES (?1, ?2, ?3, ?4)",
        params![ALL, s.model, s.reasoning, now],
    )?;
    for o in &s.overrides {
        if o.model.is_none() && o.reasoning.is_none() {
            continue;
        }
        tx.execute(
            "INSERT INTO ai_setting (kind, model, reasoning, updated_at) VALUES (?1, ?2, ?3, ?4)",
            params![o.kind, o.model, o.reasoning, now],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Model và effort cho một việc thuộc loại `kind`: mức riêng của loại đó nếu có, thiếu trường nào
/// thì lấy theo mức chung.
pub fn choice_for(conn: &Connection, kind: &str) -> Result<ModelChoice> {
    let s = load(conn)?;
    let o = s.overrides.iter().find(|o| o.kind == kind);
    Ok(ModelChoice {
        model: o
            .and_then(|o| o.model.clone())
            .unwrap_or_else(|| s.model.clone()),
        reasoning: o
            .and_then(|o| o.reasoning.clone())
            .unwrap_or_else(|| s.reasoning.clone()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(model: &str, reasoning: &str, overrides: Vec<KindOverride>) -> AiSettings {
        AiSettings {
            model: model.into(),
            reasoning: reasoning.into(),
            overrides,
        }
    }

    #[test]
    fn defaults_to_luna_low() {
        let conn = db::open_in_memory().unwrap();
        let s = load(&conn).unwrap();
        assert_eq!(
            (s.model.as_str(), s.reasoning.as_str()),
            ("gpt-6-luna", "low")
        );
        assert!(s.overrides.is_empty());
        assert_eq!(
            choice_for(&conn, schema::KIND_WORD_ENRICH).unwrap(),
            ModelChoice::default()
        );
    }

    #[test]
    fn kind_override_wins_and_missing_fields_fall_back() {
        let mut conn = db::open_in_memory().unwrap();
        let s = settings(
            "gpt-6-luna",
            "low",
            vec![
                KindOverride {
                    kind: schema::KIND_READING_PASSAGE.into(),
                    model: None,
                    reasoning: Some("high".into()),
                },
                KindOverride {
                    kind: schema::KIND_GRAMMAR_CONTRAST.into(),
                    model: Some("gpt-6-sol".into()),
                    reasoning: None,
                },
            ],
        );
        validate(&s).unwrap();
        save(&mut conn, &s, Utc::now()).unwrap();
        let c = choice_for(&conn, schema::KIND_READING_PASSAGE).unwrap();
        assert_eq!(
            (c.model.as_str(), c.reasoning.as_str()),
            ("gpt-6-luna", "high")
        );
        let c = choice_for(&conn, schema::KIND_GRAMMAR_CONTRAST).unwrap();
        assert_eq!(
            (c.model.as_str(), c.reasoning.as_str()),
            ("gpt-6-sol", "low")
        );
        let c = choice_for(&conn, schema::KIND_WORD_ENRICH).unwrap();
        assert_eq!(
            (c.model.as_str(), c.reasoning.as_str()),
            ("gpt-6-luna", "low")
        );
        // Đọc lại đúng thứ tự loại việc của app.
        let loaded = load(&conn).unwrap();
        assert_eq!(loaded.overrides[0].kind, schema::KIND_GRAMMAR_CONTRAST);
        // Lưu lại không có mức riêng thì mức riêng cũ bị gỡ.
        save(
            &mut conn,
            &settings("gpt-6-sol", "medium", vec![]),
            Utc::now(),
        )
        .unwrap();
        let c = choice_for(&conn, schema::KIND_READING_PASSAGE).unwrap();
        assert_eq!(
            (c.model.as_str(), c.reasoning.as_str()),
            ("gpt-6-sol", "medium")
        );
    }

    #[test]
    fn rejects_unknown_values() {
        assert!(validate(&settings("gpt-6-luna", "ultra", vec![])).is_err());
        assert!(validate(&settings("gpt-4", "low", vec![])).is_err());
        let over = |kind: &str, r: &str| KindOverride {
            kind: kind.into(),
            model: None,
            reasoning: Some(r.into()),
        };
        assert!(validate(&settings("gpt-6-luna", "low", vec![over("nope", "high")])).is_err());
        assert!(validate(&settings(
            "gpt-6-luna",
            "low",
            vec![over("word_enrich", "foo")]
        ))
        .is_err());
        assert!(validate(&settings(
            "gpt-6-luna",
            "low",
            vec![over("word_enrich", "high"), over("word_enrich", "medium")]
        ))
        .is_err());
        assert!(validate(&settings(
            "gpt-6-luna",
            "low",
            vec![over("word_enrich", "xhigh")]
        ))
        .is_ok());
    }
}
