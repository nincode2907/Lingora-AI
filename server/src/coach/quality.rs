//! Kiểm chất lượng lời Coach (không chỉ khuôn): dùng cho lời AI trước khi lưu và cho lời do code soạn
//! trong test. Mỗi lỗi là một điều văn mẫu `docs/coach-mau.md` đã nói «không nói».
//!
//! Đây là phần kiểm câu chữ. Phần «được nhận định về chủ đề gì» kiểm bằng loại nhận định và căn cứ
//! (`coach::eligibility`), không bằng danh sách từ khoá.

/// Một lỗi chất lượng.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Issue {
    /// Gọi người học là «bạn».
    WrongAddress,
    /// Khen chung chung («tuyệt vời», «cố lên»): khen phải chỉ ra điều cụ thể.
    EmptyPraise(&'static str),
    /// Nhận xét về giai đoạn trước khi sếp dùng app.
    BeforeApp(&'static str),
    /// Một câu lặp lại nguyên văn.
    RepeatedSentence,
    /// Ngoặc rỗng, dấu cách đôi, dấu câu đôi: dấu vết của chỗ điền bị trống.
    Broken(&'static str),
    /// Không kết thúc bằng dấu câu.
    NoEndPunctuation,
    /// Quá nhiều câu cho một lớp lời.
    TooManySentences(usize),
    /// Có chữ số (con số sống phải do code hiển thị, không nằm trong chữ của AI). «N5»…«N1» không tính.
    LiveNumber,
}

const PRAISE: [&str; 7] = [
    "tuyệt vời",
    "xuất sắc",
    "giỏi lắm",
    "rất giỏi",
    "làm rất tốt",
    "cố lên",
    "quá đỉnh",
];

const BEFORE_APP: [&str; 4] = [
    "trước khi dùng app",
    "trước khi dùng lingora",
    "trước đây sếp",
    "trước khi bắt đầu dùng",
];

/// Tách câu theo «.», «!», «?», «…» (không tách trong số thập phân vì lời AI không có số).
pub fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in text.chars() {
        cur.push(c);
        if matches!(c, '.' | '!' | '?' | '…' | '。') {
            let s = cur.trim().to_string();
            if s.chars().any(char::is_alphanumeric) {
                out.push(s);
            }
            cur.clear();
        }
    }
    let rest = cur.trim();
    if rest.chars().any(char::is_alphanumeric) {
        out.push(rest.to_string());
    }
    out
}

/// Có chữ số ngoài tên cấp JLPT («N5»).
pub fn has_live_number(text: &str) -> bool {
    let mut prev: Option<char> = None;
    for c in text.chars() {
        if c.is_ascii_digit() && !matches!(prev, Some('N' | 'n')) {
            return true;
        }
        prev = Some(c);
    }
    false
}

/// Các lỗi câu chữ chung (không tính số câu và chữ số, xem [`lint_ai`]).
pub fn lint(text: &str) -> Vec<Issue> {
    let mut out = Vec::new();
    let low = text.to_lowercase();
    if crate::ai::coach_schema::uses_wrong_address(text) {
        out.push(Issue::WrongAddress);
    }
    if let Some(p) = PRAISE.iter().find(|p| low.contains(**p)) {
        out.push(Issue::EmptyPraise(p));
    }
    if let Some(p) = BEFORE_APP.iter().find(|p| low.contains(**p)) {
        out.push(Issue::BeforeApp(p));
    }
    let list = sentences(text);
    let mut seen = std::collections::HashSet::new();
    if list.iter().any(|s| !seen.insert(s.to_lowercase())) {
        out.push(Issue::RepeatedSentence);
    }
    for (bad, what) in [
        ("()", "ngoặc rỗng"),
        ("( )", "ngoặc rỗng"),
        ("  ", "dấu cách đôi"),
        ("..", "dấu chấm đôi"),
        (" ,", "dấu phẩy sau dấu cách"),
        (" .", "dấu chấm sau dấu cách"),
        (",.", "dấu câu đôi"),
    ] {
        if text.contains(bad) && !text.contains("...") {
            out.push(Issue::Broken(what));
            break;
        }
    }
    if !text
        .trim_end()
        .ends_with(['.', '!', '?', '…', '”', ')', '」'])
    {
        out.push(Issue::NoEndPunctuation);
    }
    out
}

/// Kiểm một lớp lời do AI viết: các lỗi chung, không có chữ số, tối đa `max_sentences` câu.
pub fn lint_ai(text: &str, max_sentences: usize) -> Vec<Issue> {
    let mut out = lint(text);
    let n = sentences(text).len();
    if n > max_sentences {
        out.push(Issue::TooManySentences(n));
    }
    if has_live_number(text) {
        out.push(Issue::LiveNumber);
    }
    out
}

/// Đổi «hôm qua» thành «buổi gần nhất» khi ngày học gần nhất không phải hôm qua (`last_day_ago` khác
/// 1). Câu nói chính việc hôm qua không học («Hôm qua sếp không học») thì giữ.
pub fn fix_yesterday(text: &str, last_day_ago: Option<i64>) -> String {
    if last_day_ago == Some(1) {
        return text.to_string();
    }
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = ["hôm qua", "Hôm qua"]
        .iter()
        .filter_map(|w| rest.find(w))
        .min()
    {
        let (before, tail) = rest.split_at(at);
        let (word, after) = tail.split_at("hôm qua".len());
        let clause = after.split(['.', ',', ';', '!', '?']).next().unwrap_or("");
        out.push_str(before);
        if ["không học", "chưa học", "nghỉ"]
            .iter()
            .any(|w| clause.contains(w))
        {
            out.push_str(word);
        } else if before.to_lowercase().ends_with("buổi ") {
            out.push_str("gần nhất");
        } else if word.starts_with('H') {
            out.push_str("Buổi gần nhất");
        } else {
            out.push_str("buổi gần nhất");
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Nhận định lưu lại để đọc ở những ngày sau: «hôm nay», «hôm qua» đổi thành ngày cụ thể của `day` (ngày
/// mà lời đó nói tới).
pub fn dated(text: &str, day: chrono::NaiveDate) -> String {
    let today = day.format("%d/%m").to_string();
    let before = (day - chrono::Duration::days(1))
        .format("%d/%m")
        .to_string();
    text.replace("hôm nay", &format!("ngày {today}"))
        .replace("Hôm nay", &format!("Ngày {today}"))
        .replace("hôm qua", &format!("ngày {before}"))
        .replace("Hôm qua", &format!("Ngày {before}"))
}

/// Câu tiếng Việt mô tả một lỗi (để báo lại cho AI khi thử lại).
pub fn describe(i: &Issue) -> String {
    match i {
        Issue::WrongAddress => "gọi người học là “bạn” (phải gọi “sếp”)".into(),
        Issue::EmptyPraise(p) => format!("khen chung chung “{p}” (khen phải chỉ ra điều cụ thể)"),
        Issue::BeforeApp(p) => format!("nhận xét về giai đoạn trước khi dùng app (“{p}”)"),
        Issue::RepeatedSentence => "có câu lặp lại".into(),
        Issue::Broken(w) => format!("câu bị hỏng ({w})"),
        Issue::NoEndPunctuation => "không kết thúc bằng dấu câu".into(),
        Issue::TooManySentences(n) => format!("quá nhiều câu ({n})"),
        Issue::LiveNumber => {
            "có chữ số: con số do app tự hiển thị, chữ của Coach không viết số".into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn good_coach_lines_pass() {
        for ok in [
            "Buổi hôm qua sếp còn chưa nhớ nghĩa của 以上; em sẽ cho từ này quay lại sớm trong lượt ôn.",
            "Em muốn xử lý phần lấp lỗ hổng trước khi mở rộng kiến thức mới.",
            "Mục tiêu JLPT N2 vẫn giữ nguyên.",
        ] {
            assert_eq!(lint_ai(ok, 2), vec![], "{ok}");
        }
    }

    #[test]
    fn yesterday_is_only_said_when_the_last_study_day_was_yesterday() {
        let t = "Hôm qua, 拾う vẫn cần củng cố.";
        assert_eq!(fix_yesterday(t, Some(1)), t);
        assert_eq!(
            fix_yesterday(t, Some(2)),
            "Buổi gần nhất, 拾う vẫn cần củng cố."
        );
        assert_eq!(
            fix_yesterday(
                "Buổi hôm qua còn lỗi; em nối tiếp kết quả hôm qua.",
                Some(3)
            ),
            "Buổi gần nhất còn lỗi; em nối tiếp kết quả buổi gần nhất."
        );
        let off = "Hôm qua sếp không học, hôm nay mình ôn trước.";
        assert_eq!(fix_yesterday(off, Some(2)), off);
    }

    #[test]
    fn bad_coach_lines_are_caught() {
        assert!(lint("Cố lên, bạn làm rất tốt!").contains(&Issue::WrongAddress));
        assert!(matches!(
            lint("Hôm nay sếp làm tuyệt vời.")[0],
            Issue::EmptyPraise(_)
        ));
        assert!(matches!(
            lint("Trước đây sếp học không đều.")[0],
            Issue::BeforeApp(_)
        ));
        assert!(lint("Ôn trước. Ôn trước.").contains(&Issue::RepeatedSentence));
        assert!(lint("Buổi hôm qua còn mục cần củng cố ().")
            .iter()
            .any(|i| matches!(i, Issue::Broken(_))));
        assert!(lint("Mình bắt đầu nhé").contains(&Issue::NoEndPunctuation));
        assert!(lint_ai("Còn 14 thẻ đến hạn.", 2).contains(&Issue::LiveNumber));
        assert!(lint_ai("Một. Hai. Ba.", 2).contains(&Issue::TooManySentences(3)));
    }

    #[test]
    fn jlpt_levels_are_not_live_numbers() {
        assert!(!has_live_number("Hành trình N2 và N5"));
        assert!(has_live_number("ngày 2"));
        assert_eq!(sentences("Một câu. Câu hai!"), vec!["Một câu.", "Câu hai!"]);
    }

    /// Nhận định của buổi 14/12 mà việc AI chạy xong hôm 16/12: đọc lại ngày nào cũng đúng.
    #[test]
    fn stored_lines_name_the_day_instead_of_today() {
        let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        assert_eq!(
            dated("掛 từng sai nhưng hôm nay sếp tự trả lời đúng.", day),
            "掛 từng sai nhưng ngày 14/12 sếp tự trả lời đúng."
        );
        assert_eq!(
            dated("Hôm qua sếp sai 大人.", day),
            "Ngày 13/12 sếp sai 大人."
        );
        assert_eq!(dated("Không có gì đổi.", day), "Không có gì đổi.");
    }
}
