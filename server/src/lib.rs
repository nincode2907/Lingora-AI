//! Lingora AI: máy chủ.
//!
//! Bảy phần nghiệp vụ (`profile`, `planner`, `memory`, `content`, `assessment`, `motivation`,
//! `coach`) gọi nhau qua hàm công khai; không module nào đọc thẳng bảng của module khác.
//! `db` lo kết nối và migration, `http` lo route và phục vụ giao diện đã build.

pub mod ai;
pub mod assessment;
pub mod coach;
pub mod content;
pub mod db;
pub mod http;
pub mod memory;
pub mod motivation;
pub mod planner;
pub mod profile;
