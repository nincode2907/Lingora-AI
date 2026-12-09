//! KRADFILE (bản JSON của jmdict-simplified): thành phần cấu tạo của từng chữ.
//!
//! KRADFILE gốc dùng một số chữ thay thế cho bộ không có trong JIS X 0208 (ví dụ `化` đứng cho `亻`).
//! Hàm [`display_component`] đổi các chữ thay thế đó sang dạng hiển thị. Nếu bản JSON đã đổi sẵn
//! thì bảng này không ảnh hưởng gì.

use std::collections::HashMap;

use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct KradRoot {
    pub kanji: HashMap<String, Vec<String>>,
}

/// Chữ thay thế trong KRADFILE → dạng hiển thị.
const SUBSTITUTES: &[(&str, &str)] = &[
    ("化", "亻"),
    ("个", "𠆢"),
    ("并", "丷"),
    ("刈", "刂"),
    ("込", "辶"),
    ("尚", "⺌"),
    ("忙", "忄"),
    ("扎", "扌"),
    ("汁", "氵"),
    ("犯", "犭"),
    ("艾", "艹"),
    ("邦", "⻏"),
    ("阡", "⻖"),
    ("老", "耂"),
    ("杰", "灬"),
    ("礼", "礻"),
    ("疔", "疒"),
    ("禹", "禸"),
    ("初", "衤"),
    ("買", "罒"),
    ("滴", "啇"),
    ("乞", "𠂉"),
];

/// Đổi chữ thay thế của KRADFILE sang dạng hiển thị; chữ khác giữ nguyên.
pub fn display_component(raw: &str) -> String {
    let raw = raw.trim();
    SUBSTITUTES
        .iter()
        .find(|(from, _)| *from == raw)
        .map(|(_, to)| (*to).to_string())
        .unwrap_or_else(|| raw.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn substitutes_become_display_forms() {
        assert_eq!(display_component("化"), "亻");
        assert_eq!(display_component("尚"), "⺌");
        assert_eq!(display_component("汁"), "氵");
        assert_eq!(display_component("木"), "木");
        assert_eq!(display_component(" 口 "), "口");
    }

    #[test]
    fn parses_json_shape() {
        let root: KradRoot =
            serde_json::from_str(r#"{"version":"x","kanji":{"休":["化","木"]}}"#).unwrap();
        let parts: Vec<String> = root.kanji["休"]
            .iter()
            .map(|p| display_component(p.as_str()))
            .collect();
        assert_eq!(parts, ["亻", "木"]);
    }
}
