//! `coach`: Lingora Coach hiểu người học, nhớ họ, nhận định, tổng kết tuần và đề xuất chiến lược.
//!
//! Đây là phần thứ bảy của máy chủ (ngoài sáu phần nghiệp vụ đầu), vì Coach cắt ngang nhiều phần: đọc lịch
//! sử trả lời (`memory`), mục tiêu (`profile`), lộ trình (`planner`), rồi lưu nhận định của riêng nó.
//! Lý do tách riêng và ranh giới: xem «Lingora Coach» trong `docs/architecture.md`.
//!
//! - `evidence`: bằng chứng do code tính (không AI), mỗi sự kiện kèm cỡ mẫu và cờ «đủ dữ liệu».
//! - `state`: trạng thái người học theo hai chiều (vòng đời, tình trạng học tập).
//! - `eligibility`: loại nhận định và chiến lược nào đủ dữ liệu, dựa vào sự kiện nào.
//! - `quality`: kiểm chất lượng lời Coach (khen chung chung, câu lặp, chữ số trong lời AI…).
//! - `trigger`: khi nào xếp việc AI (`coach_session`, `coach_weekly`, `coach_goal`) và cổng dữ liệu.
//! - `apply`: ghi kết quả AI đã qua kiểm khuôn (`ai::coach_schema`) vào các bảng `coach_*`.
//! - `brief`, `store`, `weekly`, `proposal`, `remember`: đọc và ghi từng bảng; phần GET chỉ đọc.
//!
//! Bảng: `coach_insight`, `coach_brief`, `coach_report`, `coach_proposal`, `coach_memory` (và
//! `coach_strategy` của `planner::strategy`). Luật: không AI ở GET hay lúc bấm nút; AI chỉ chạy nền
//! sau sự kiện, chỉ thấy số liệu code đã tính; Coach không sửa dữ liệu học, không tính lịch ôn.

pub mod apply;
pub mod brief;
pub mod chat;
pub mod eligibility;
pub mod evidence;
pub mod methods;
pub mod pace;
pub mod proposal;
pub mod quality;
pub mod remember;
pub mod state;
pub mod store;
pub mod trigger;
pub mod weekly;

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------------------------
// Ngưỡng của cổng dữ liệu: Coach chỉ nhận định khi số liệu đủ lớn.

/// Độ dài một khoảng so sánh (ngày): 7 ngày gần nhất so với 7 ngày trước đó.
pub const WINDOW_DAYS: i64 = 7;
/// Một nhóm (loại mục hoặc kỹ năng) cần ít nhất chừng này lượt trong 7 ngày mới được nhận định;
/// ít hơn thì chỉ là «chưa đủ dữ liệu». Cũng là số lượt tối thiểu của mỗi bên khi so trước/sau.
pub const MIN_CATEGORY_ANSWERS: i64 = 20;
/// Coach chỉ nói về việc học khi 14 ngày gần nhất có ít nhất chừng này lượt trả lời.
pub const MIN_TOTAL_ANSWERS: i64 = 20;
/// Tổng kết tuần cần ít nhất chừng này ngày học trong tuần…
pub const WEEKLY_MIN_STUDY_DAYS: i64 = 3;
/// …hoặc ít nhất chừng này lượt trả lời.
pub const WEEKLY_MIN_ANSWERS: i64 = 60;
/// «Quên lại nhiều» cần ít nhất chừng này thẻ đang ôn bị quên trong 14 ngày.
pub const MIN_LAPSES: i64 = 5;
/// Mục sai ở ít nhất chừng này ngày học KHÁC NHAU trong 14 ngày mới là «sai lặp lại» (sai hai lần
/// trong cùng một buổi/ngày thì chưa tính).
pub const REPEAT_WRONG_DAYS: i64 = 2;
/// Xét giai đoạn lỗ hổng trên các lượt của chừng này ngày gần nhất (cùng cửa sổ với «sai lặp lại»).
pub const GAP_LOOKBACK_DAYS: i64 = 14;

/// Vòng can thiệp từ đó Coach đổi cách giảng (vòng 1 nhắc lại lời giảng đã lưu; đọc lại cùng một lời
/// mà vẫn sai thì vòng sau dùng cách khác: tách chữ Hán của từ, các từ chứa chữ, cách giảng khác của
/// mẫu).
pub const INTERVENE_SWITCH_ROUND: i64 = 2;

/// Cách giảng lại ở một vòng can thiệp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeachMethod {
    /// Nhắc lại lời giảng và ví dụ đã lưu.
    Restate,
    /// Cách khác bằng dữ liệu đã lưu.
    Alternate,
}

impl TeachMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            TeachMethod::Restate => "restate",
            TeachMethod::Alternate => "alternate",
        }
    }
}

/// Vòng đời can thiệp. Bắt đầu: mục gặp khó ở [`REPEAT_WRONG_DAYS`] ngày học khác nhau trong
/// [`GAP_LOOKBACK_DAYS`] ngày mà lỗ hổng còn mở (vòng 1). Mỗi ngày gặp khó thêm là một vòng mới. Kết thúc:
/// lỗ hổng tới mức nhớ lâu (`GapStage::Retained`: đã củng cố), hoặc tạm dừng khi không gặp khó trong
/// [`GAP_LOOKBACK_DAYS`] ngày. Tạm dừng không phải đã khắc phục: lỗ hổng ở trạng thái “chưa kiểm chứng”
/// (`assessment::weak::GapStatus::Unverified`) cho tới khi có lượt tự nhớ lại sau khoảng nghỉ.
/// Trả (vòng, cách giảng) từ số ngày gặp khó.
pub fn intervention(trouble_days: i64) -> (i64, TeachMethod) {
    let round = (trouble_days - REPEAT_WRONG_DAYS + 1).max(1);
    let method = if round >= INTERVENE_SWITCH_ROUND {
        TeachMethod::Alternate
    } else {
        TeachMethod::Restate
    };
    (round, method)
}

#[cfg(test)]
mod intervention_tests {
    use super::*;

    #[test]
    fn method_changes_when_restating_did_not_help() {
        assert_eq!(intervention(2), (1, TeachMethod::Restate));
        assert_eq!(intervention(3), (2, TeachMethod::Alternate));
        assert_eq!(intervention(5), (4, TeachMethod::Alternate));
        assert_eq!(intervention(1), (1, TeachMethod::Restate));
    }
}
/// Chỉ nhận định độ đều đặn khi sếp đã dùng app từ chừng này ngày (ngày bắt đầu tính là ngày 1):
/// ngày thứ hai mà nói «học còn thưa» là tính cả những ngày trước khi sếp bắt đầu.
pub const REGULARITY_MIN_DAYS: i64 = 7;
/// Nghỉ từ chừng này ngày liền là «quãng nghỉ».
pub const BREAK_DAYS: i64 = 3;
/// Tỷ lệ đúng (%) từ mức này trở lên của nhóm đủ dữ liệu là điểm mạnh; từ mức dưới đây trở xuống là
/// điểm yếu.
pub const STRONG_PERCENT: i64 = 85;
pub const WEAK_PERCENT: i64 = 70;

// ---------------------------------------------------------------------------------------------
// Khi nào xếp việc

/// Hai việc `coach_session` cách nhau ít nhất chừng này giờ.
pub const SESSION_MIN_GAP_HOURS: i64 = 3;
/// Xong một buổi 5 phút thì cần ít nhất chừng này lượt mới (kể từ lần Coach xem trước) mới xếp việc.
pub const QUICK_MIN_NEW_ANSWERS: i64 = 8;
/// Ôn ngoài buổi 5 phút: đủ chừng này lượt mới thì xếp việc.
pub const REVIEW_MIN_NEW_ANSWERS: i64 = 20;
/// Đổi mục tiêu quá chừng này ngày thì không còn là «sự kiện» để Coach phản ứng.
pub const GOAL_EVENT_DAYS: i64 = 3;
/// Thẻ Coach đã lưu còn «mới» trong chừng này giờ.
pub const BRIEF_FRESH_HOURS: i64 = 30;
/// Đề xuất chưa được trả lời quá chừng này ngày thì hết hạn.
pub const PENDING_PROPOSAL_DAYS: i64 = 14;
/// Một việc AI sinh tối đa chừng này nhận định.
pub const MAX_INSIGHTS_PER_JOB: usize = 3;
/// Đánh giá đề xuất: chênh từ chừng này điểm phần trăm mới tính là «khác».
pub const VERDICT_DELTA_POINTS: i64 = 3;

// ---------------------------------------------------------------------------------------------
// Quyền của Coach (ba mức, xem docs/architecture.md)

/// Ba mức quyền. Coach không bao giờ sửa dữ liệu học hay lịch ôn ở mức nào.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    /// Tự làm: đổi ví dụ, cách giải thích, chọn dạng bài; thẻ «Hôm nay», nhận định, trí nhớ, báo cáo.
    Auto,
    /// Điều chỉnh trong giới hạn sếp cho phép, có ghi lịch sử. Chưa có giới hạn nào để sếp đặt, nên
    /// chưa hành động nào dùng mức này.
    Bounded,
    /// Chờ sếp duyệt: đổi chiến lược lớn (tỉ lệ kỹ năng, phương pháp), mục tiêu, số phút, lộ trình.
    Approval,
}

impl Permission {
    pub fn as_str(self) -> &'static str {
        match self {
            Permission::Auto => "auto",
            Permission::Bounded => "bounded",
            Permission::Approval => "approval",
        }
    }
}

/// Mức quyền của một loại hành động của Coach. Hành động lạ thì mức cao nhất (chờ duyệt).
pub fn permission_of(action: &str) -> Permission {
    match action {
        "brief" | "insight" | "memory" | "report" | "example" | "explanation"
        | "exercise_style" => Permission::Auto,
        "mix_within_limits" => Permission::Bounded,
        _ => Permission::Approval,
    }
}

// ---------------------------------------------------------------------------------------------
// Chung

/// Một căn cứ: nhãn và con số do code tính (không phải chữ của AI).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvidenceItem {
    pub label: String,
    pub value: String,
}

/// Ngữ cảnh mà một việc Coach được dựng trên đó: lưu trong đầu vào của việc và cạnh kết quả, để biết
/// kết quả đến muộn còn hợp không (sang ngày khác, đã đổi mục tiêu).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Context {
    /// Ngày địa phương `YYYY-MM-DD` lúc xếp việc.
    pub day: String,
    /// Phiên bản mục tiêu lúc xếp việc (`goal.id`; đổi mục tiêu là một dòng mới).
    pub goal_id: Option<i64>,
    /// Tổng số lượt trả lời lúc xếp việc.
    pub total_logs: i64,
}

impl Context {
    /// Chuỗi phiên bản ngắn để lưu và so: «2026-12-11|goal:3|logs:120».
    pub fn version(&self) -> String {
        format!(
            "{}|goal:{}|logs:{}",
            self.day,
            self.goal_id.map_or("none".to_string(), |g| g.to_string()),
            self.total_logs
        )
    }
}

/// Mục tiêu ghi trong chuỗi phiên bản ngữ cảnh: `Some(None)` khi chưa đặt mục tiêu, `None` khi chuỗi
/// không đọc được.
pub fn goal_of_context(version: &str) -> Option<Option<i64>> {
    let part = version.split('|').find_map(|p| p.strip_prefix("goal:"))?;
    if part == "none" {
        Some(None)
    } else {
        part.parse().ok().map(Some)
    }
}

/// Ngữ cảnh lúc này.
pub fn current_context(
    conn: &rusqlite::Connection,
    today: chrono::NaiveDate,
) -> anyhow::Result<Context> {
    Ok(Context {
        day: today.to_string(),
        goal_id: crate::profile::goal::current_goal(conn)?.map(|g| g.id),
        total_logs: crate::memory::log_count(conn)?,
    })
}

/// Khoá việc AI của Coach cho một buổi học đã có `total_logs` lượt trả lời.
pub fn session_key(total_logs: i64) -> String {
    format!("session:{total_logs}")
}

pub fn weekly_key(week_start: &str) -> String {
    format!("week:{week_start}")
}

pub fn daily_key(day: &str) -> String {
    format!("day:{day}")
}

pub fn goal_key(goal_id: i64) -> String {
    format!("goal:{goal_id}")
}

/// Câu tóm tắt tiếng Việt của một việc Coach cho màn Lingora Coach; `None` với loại việc khác.
pub fn job_summary(kind: &str, key: &str) -> Option<String> {
    use crate::ai::schema::{
        KIND_COACH_CHAT_ANSWER, KIND_COACH_CHAT_PLAN, KIND_COACH_DAILY, KIND_COACH_GOAL,
        KIND_COACH_PACE, KIND_COACH_SESSION, KIND_COACH_WEEKLY, KIND_GRAMMAR_LESSON,
        KIND_PATH_UNITS, KIND_UNIT_PLAN,
    };
    match kind {
        KIND_GRAMMAR_LESSON if key.ends_with(":alt") => {
            Some("Coach đổi cách giảng một mẫu sếp sai lặp lại".to_string())
        }
        KIND_COACH_SESSION => Some("Coach xem lại buổi học vừa xong".to_string()),
        KIND_COACH_WEEKLY => {
            let week = key.strip_prefix("week:").unwrap_or("");
            let date = chrono::NaiveDate::parse_from_str(week, "%Y-%m-%d")
                .map(|d| d.format("%d/%m").to_string())
                .unwrap_or_default();
            Some(if date.is_empty() {
                "Coach tổng kết tuần vừa rồi".to_string()
            } else {
                format!("Coach tổng kết tuần bắt đầu {date}")
            })
        }
        KIND_COACH_GOAL => Some("Coach cập nhật chiến lược theo mục tiêu mới".to_string()),
        KIND_COACH_PACE => Some("Coach so sánh các phương án nhịp học".to_string()),
        KIND_PATH_UNITS => Some("Coach nhóm các bài sắp học thành Unit".to_string()),
        KIND_UNIT_PLAN => Some("Coach soạn kế hoạch dạy cho Unit sắp học".to_string()),
        KIND_COACH_CHAT_PLAN => {
            Some("Coach đọc câu hỏi của sếp và chọn số liệu cần xem".to_string())
        }
        KIND_COACH_CHAT_ANSWER => Some("Coach viết lời đáp cho câu hỏi của sếp".to_string()),
        KIND_COACH_DAILY => {
            let day = key.strip_prefix("day:").unwrap_or("");
            Some(match chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d") {
                Ok(d) => format!("Coach chuẩn bị lời chào ngày {}", d.format("%d/%m")),
                Err(_) => "Coach chuẩn bị lời chào đầu ngày".to_string(),
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_levels() {
        assert_eq!(permission_of("brief"), Permission::Auto);
        assert_eq!(permission_of("exercise_style"), Permission::Auto);
        assert_eq!(permission_of("mix_within_limits"), Permission::Bounded);
        for a in ["mix", "method", "goal", "minutes", "roadmap", "chưa biết"] {
            assert_eq!(permission_of(a), Permission::Approval, "{a}");
        }
        assert_eq!(Permission::Approval.as_str(), "approval");
    }

    #[test]
    fn context_version_round_trips_the_goal() {
        let c = Context {
            day: "2026-12-11".into(),
            goal_id: Some(3),
            total_logs: 120,
        };
        assert_eq!(c.version(), "2026-12-11|goal:3|logs:120");
        assert_eq!(goal_of_context(&c.version()), Some(Some(3)));
        let none = Context::default();
        assert_eq!(goal_of_context(&none.version()), Some(None));
        assert_eq!(goal_of_context("lạ"), None);
    }

    #[test]
    fn job_summaries_are_plain_vietnamese() {
        assert_eq!(
            job_summary("coach_weekly", "week:2026-12-07").as_deref(),
            Some("Coach tổng kết tuần bắt đầu 07/12")
        );
        assert!(job_summary("coach_session", "session:40")
            .unwrap()
            .contains("buổi học"));
        assert!(job_summary("coach_goal", "goal:2").is_some());
        assert_eq!(job_summary("word_enrich", "item:1"), None);
    }
}
