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

#[derive(Debug, Deserialize)]
struct Registry {
    evidence: HashMap<String, EvidenceLevel>,
    methods: Vec<Method>,
}

fn registry() -> &'static Registry {
    static REG: OnceLock<Registry> = OnceLock::new();
    REG.get_or_init(|| {
        // Tệp nằm trong mã nguồn và có test đọc được: hỏng thì coi như kho rỗng thay vì dừng app.
        serde_json::from_str(RAW).unwrap_or(Registry {
            evidence: HashMap::new(),
            methods: Vec::new(),
        })
    })
}

/// Mọi phương pháp trong kho, theo thứ tự của tệp.
pub fn all() -> &'static [Method] {
    &registry().methods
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

#[cfg(test)]
mod tests {
    use super::*;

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
