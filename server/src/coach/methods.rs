//! Kho phương pháp học (Learning Method Registry): đọc `server/science/methods.json`, cùng tệp mà
//! màn “Khoa học đằng sau Lingora” của giao diện dùng. Dữ liệu tĩnh do người quản lý: tên, mức bằng
//! chứng, cách app áp dụng, giới hạn và nguồn đã tra. AI chỉ được nhắc tới phương pháp bằng `id`;
//! code kiểm `id` có trong kho và tự lấy tên, mức bằng chứng. AI không viết nguồn nghiên cứu hay DOI.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

const RAW: &str = include_str!("../../science/methods.json");

#[derive(Debug, Clone, Deserialize)]
struct EvidenceLevel {
    label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Method {
    pub id: String,
    pub name: String,
    pub term: String,
    /// Mã mức bằng chứng (`strong`, `contextual`, `framework`, `tip`).
    pub evidence: String,
    pub principle: String,
    pub caveat: String,
    /// Cách app áp dụng.
    pub rules: String,
    /// Tình huống áp dụng (`review`, `quick`, `today_plan`…).
    pub applicable_to: Vec<String>,
    /// `code` (app tự xác định được) hoặc `ai` (Coach chọn).
    pub decided_by: String,
    #[serde(default)]
    pub sources: Vec<String>,
}

/// Một cách dạy theo bản chất kiến thức (Pedagogy Skill). AI soạn bài giảng chọn đúng một.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TeachingSkill {
    pub id: String,
    pub name: String,
    /// Loại kiến thức hợp với cách dạy này.
    pub for_vi: String,
    /// Khối bắt buộc có (ít nhất một).
    pub key_blocks: Vec<String>,
    /// Khối nên dùng.
    pub blocks: Vec<String>,
    pub guide: String,
}

#[derive(Debug, Deserialize)]
struct Registry {
    evidence: HashMap<String, EvidenceLevel>,
    methods: Vec<Method>,
    #[serde(default)]
    teaching_skills: Vec<TeachingSkill>,
}

fn registry() -> &'static Registry {
    static REG: OnceLock<Registry> = OnceLock::new();
    REG.get_or_init(|| {
        // Tệp nằm trong mã nguồn và có test đọc được: hỏng thì coi như kho rỗng thay vì dừng app.
        serde_json::from_str(RAW).unwrap_or(Registry {
            evidence: HashMap::new(),
            methods: Vec::new(),
            teaching_skills: Vec::new(),
        })
    })
}

/// Mọi phương pháp trong kho, theo thứ tự của tệp.
pub fn all() -> &'static [Method] {
    &registry().methods
}

/// Các cách dạy (Pedagogy Skills), theo thứ tự của tệp.
pub fn teaching_skills() -> &'static [TeachingSkill] {
    &registry().teaching_skills
}

pub fn skill_by_id(id: &str) -> Option<&'static TeachingSkill> {
    teaching_skills().iter().find(|s| s.id == id)
}

/// Phương pháp khoa học bài giảng thật sự áp dụng, suy từ khối có trong bài (không theo cách dạy AI
/// khai): ví dụ có tách thành phần → ví dụ có phân tích; so sánh → học qua so sánh; sơ đồ → học bằng
/// hình và chữ.
pub fn lesson_methods(block_types: &[&str]) -> Vec<&'static Method> {
    let mut ids = Vec::new();
    if block_types.contains(&"examples") {
        ids.push("worked-examples");
    }
    if block_types.contains(&"comparison") {
        ids.push("case-comparison");
    }
    if block_types
        .iter()
        .any(|b| matches!(*b, "direction" | "timeline" | "logic" | "conjugation"))
    {
        ids.push("multimedia-learning");
    }
    ids.into_iter().filter_map(by_id).collect()
}

pub fn by_id(id: &str) -> Option<&'static Method> {
    all().iter().find(|m| m.id == id)
}

/// Nhãn tiếng Việt của mức bằng chứng (“Bằng chứng nghiên cứu mạnh”, “Mẹo thực hành”…).
pub fn evidence_label(m: &Method) -> &'static str {
    registry()
        .evidence
        .get(&m.evidence)
        .map_or("", |e| e.label.as_str())
}

/// Một phương pháp đã thật sự được áp dụng với sếp, kèm dấu vết code đếm được.
#[derive(Debug, Clone)]
pub struct Applied {
    pub method: &'static Method,
    /// Căn cứ ngắn, ví dụ “412 lượt trả lời”.
    pub trace: String,
}

/// Phương pháp đã áp dụng với sếp: chỉ phương pháp có dấu vết trong dữ liệu học mới được gắn chỉ
/// báo ở lời Coach. Phương pháp có trong app mà sếp chưa gặp (chưa mở gợi ý, chưa có cặp dễ nhầm…)
/// không tính.
pub fn applied(conn: &rusqlite::Connection) -> anyhow::Result<Vec<Applied>> {
    let answers = crate::memory::log_count(conn)?;
    let hinted = crate::memory::hinted_answer_count(conn)?;
    let quick = crate::planner::quick::session_count(conn)?;
    let drills = crate::planner::recheck::drill_count(conn)?;
    let goal = crate::profile::goal::current_goal(conn)?.is_some();
    let lessons = crate::ai::studied_lesson_methods(conn)?;
    let mut out = Vec::new();
    for m in all() {
        let trace = match m.id.as_str() {
            "spaced-repetition" | "active-recall" | "immediate-feedback" | "progress-tracking"
                if answers > 0 =>
            {
                Some(format!("{answers} lượt trả lời"))
            }
            "five-minute-rule" if quick > 0 => Some(format!("{quick} buổi Lingora Quick")),
            "goal-chunking" if goal => Some("mục tiêu đã chia chặng và cột mốc".to_string()),
            "hint-ladder" if hinted > 0 => Some(format!("{hinted} lượt có mở gợi ý")),
            "interleaving-confusables" if drills > 0 => {
                Some(format!("{drills} lần đối chiếu cặp dễ nhầm"))
            }
            id => lessons
                .iter()
                .find(|(k, _)| k == id)
                .map(|(_, n)| format!("{n} mẫu ngữ pháp học bằng bài giảng có cấu trúc")),
        };
        if let Some(trace) = trace {
            out.push(Applied { method: m, trace });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teaching_skills_use_known_blocks_and_lesson_methods_have_verified_sources() {
        let blocks = crate::ai::lesson_schema::BLOCK_TYPES;
        assert!(teaching_skills().len() >= 6);
        for s in teaching_skills() {
            assert!(!s.key_blocks.is_empty(), "{}", s.id);
            for b in s.key_blocks.iter().chain(&s.blocks) {
                assert!(blocks.contains(&b.as_str()), "{}: khối lạ {b}", s.id);
            }
        }
        let ms = lesson_methods(&["core", "examples", "comparison", "direction"]);
        assert_eq!(ms.len(), 3);
        for m in ms {
            assert!(!m.sources.is_empty(), "{} phải có nguồn đã kiểm", m.id);
        }
        assert!(lesson_methods(&["core", "pitfall"]).is_empty());
    }

    #[test]
    fn registry_loads_and_every_method_has_a_fixed_evidence_level() {
        assert!(all().len() >= 8);
        for m in all() {
            assert!(!evidence_label(m).is_empty(), "{}", m.id);
            assert!(!m.rules.trim().is_empty(), "{}", m.id);
            assert!(matches!(m.decided_by.as_str(), "code" | "ai"), "{}", m.id);
            assert!(!m.applicable_to.is_empty(), "{}", m.id);
        }
        assert!(by_id("spaced-repetition").is_some());
        assert!(by_id("khong-co").is_none());
    }
}
