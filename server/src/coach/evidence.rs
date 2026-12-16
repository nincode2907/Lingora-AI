//! Bằng chứng của Coach: các «sự kiện» về người học do code tính từ lịch sử trả lời, không có AI.
//!
//! Hàm tính ([`Snapshot::compute`], [`facts`]) thuần, nhận dữ liệu đã nạp nên test được không cần CSDL.
//! Mỗi sự kiện ([`Fact`]) mang cỡ mẫu `n` và cờ `enough`; dưới ngưỡng thì chỉ là «chưa đủ dữ liệu»:
//! Coach không được nhận định về nó (cổng dữ liệu, xem `docs/architecture.md`).
//!
//! «Đúng» là mức (đã sửa nếu sếp bấm «tính là đúng») từ «Được» trở lên, cùng cách tính với tỷ lệ nhớ
//! ở màn Tiến bộ.

use std::collections::{BTreeSet, HashMap};

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::Connection;

use super::{
    BREAK_DAYS, MIN_CATEGORY_ANSWERS, MIN_LAPSES, MIN_TOTAL_ANSWERS, REGULARITY_MIN_DAYS,
    REPEAT_WRONG_DAYS, WINDOW_DAYS,
};
use crate::assessment::weak::{self, WeakItem, WeakReason};
use crate::content::{self, grammar as grammar_content};
use crate::memory;
use crate::planner::today::PlanCounts;
use crate::planner::{self, roadmap};

/// Loại mục có thẻ ôn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Word,
    Kanji,
    Grammar,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Word, Kind::Kanji, Kind::Grammar];

    pub fn from_code(code: &str) -> Option<Kind> {
        match code {
            content::KIND_WORD => Some(Kind::Word),
            content::KIND_KANJI => Some(Kind::Kanji),
            content::KIND_GRAMMAR => Some(Kind::Grammar),
            _ => None,
        }
    }

    /// Mã chủ đề dùng cho cổng dữ liệu (`word`, `kanji`, `grammar`).
    pub fn topic(self) -> &'static str {
        match self {
            Kind::Word => "word",
            Kind::Kanji => "kanji",
            Kind::Grammar => "grammar",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Word => "Từ vựng",
            Kind::Kanji => "Chữ Hán",
            Kind::Grammar => "Ngữ pháp",
        }
    }
}

/// Kỹ năng của thẻ từ vựng được so sánh với nhau: (mã kỹ năng, mã chủ đề, tên).
pub const WORD_SKILLS: [(&str, &str, &str); 3] = [
    ("meaning", "skill_meaning", "Chọn nghĩa"),
    ("reading", "skill_reading", "Gõ cách đọc (kana)"),
    ("recall", "skill_recall", "Nhìn nghĩa nhớ từ"),
];

/// Từ khoá cho biết một đoạn chữ nói về chủ đề nào (để kiểm kết quả AI không nhắc tới chủ đề thiếu
/// dữ liệu). Viết thường.
pub const TOPIC_TERMS: [(&str, &[&str]); 7] = [
    ("word", &["từ vựng"]),
    ("kanji", &["kanji", "chữ hán"]),
    ("grammar", &["ngữ pháp"]),
    ("skill_meaning", &["chọn nghĩa", "hiểu nghĩa"]),
    ("skill_reading", &["gõ kana", "gõ cách đọc", "cách đọc"]),
    ("skill_recall", &["nhớ từ", "nhìn nghĩa"]),
    (
        TOPIC_REGULARITY,
        // Cụm nhận xét nhịp học của sếp. «ôn lại đều đặn» là lời khuyên, «thưa sếp» là lời gọi:
        // không chặn.
        &[
            "còn thưa",
            "thưa thớt",
            "học thưa",
            "nhịp thưa",
            "không đều",
            "chưa đều",
            "thiếu đều đặn",
            "đều đặn hơn",
            "nhịp học chưa",
        ],
    ),
];

/// Chủ đề «độ đều đặn»: chỉ được nhận định khi sếp đã dùng app từ [`REGULARITY_MIN_DAYS`] ngày.
pub const TOPIC_REGULARITY: &str = "regularity";

/// Một lượt trả lời đã gắn loại mục, kỹ năng và ngày.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub item_id: i64,
    pub kind: Kind,
    pub skill: String,
    pub day: NaiveDate,
    pub rating: i64,
    pub response_ms: i64,
    /// Thẻ đã học trước đó (không phải lượt đầu của thẻ mới).
    pub is_review: bool,
    /// Thẻ đang ôn mà quên.
    pub lapse: bool,
}

impl Answer {
    pub fn correct(&self) -> bool {
        self.rating >= 3
    }
}

/// Số lượt và số lượt đúng.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stat {
    pub n: i64,
    pub correct: i64,
}

impl Stat {
    fn add(&mut self, correct: bool) {
        self.n += 1;
        self.correct += i64::from(correct);
    }

    /// Đủ lượt để nhận định (ngưỡng [`MIN_CATEGORY_ANSWERS`]).
    pub fn enough(self) -> bool {
        self.n >= MIN_CATEGORY_ANSWERS
    }

    pub fn percent(self) -> Option<i64> {
        (self.n > 0).then(|| (self.correct * 100 + self.n / 2) / self.n)
    }

    /// Tỷ lệ 0–1, `None` khi chưa có lượt nào.
    pub fn rate(self) -> Option<f64> {
        (self.n > 0).then(|| self.correct as f64 / self.n as f64)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct KindStat {
    pub kind: Kind,
    pub cur: Stat,
    pub prev: Stat,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SkillStat {
    pub skill: &'static str,
    pub topic: &'static str,
    pub label: &'static str,
    pub cur: Stat,
    pub prev: Stat,
}

/// Số liệu của hai khoảng 7 ngày liền nhau: `cur` = 7 ngày kết thúc ở `end`, `prev` = 7 ngày trước đó.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub end: NaiveDate,
    pub answers_cur: i64,
    pub answers_prev: i64,
    pub kinds: Vec<KindStat>,
    pub skills: Vec<SkillStat>,
    /// Chỉ lượt ôn lại (không tính thẻ mới): cùng nghĩa với «tỷ lệ nhớ» ở màn Tiến bộ.
    pub recall_cur: Stat,
    pub recall_prev: Stat,
    pub median_ms_cur: Option<i64>,
    pub median_ms_prev: Option<i64>,
    pub study_days_cur: i64,
    pub study_days_prev: i64,
    /// Số ngày từ lần học gần nhất tới `today` (0 = hôm nay); `None` khi chưa học lần nào.
    pub days_since_last: Option<i64>,
    /// Quãng nghỉ liền dài nhất trong 14 ngày (ngày không học giữa hai ngày có học, hoặc tới `end`).
    pub longest_break: i64,
    /// Mục sai ở ít nhất [`REPEAT_WRONG_DAYS`] ngày học khác nhau trong 14 ngày: (mục, số ngày sai),
    /// nhiều ngày trước. Sai hai lần trong cùng một buổi/ngày không tính là «lặp lại».
    pub repeat_wrong: Vec<(i64, i64)>,
    /// Mục sai ít nhất một lần trong 14 ngày (để tìm cặp dễ nhầm cùng sai).
    pub wrong_items: Vec<i64>,
    /// Mục từng sai ở một ngày trước `end` mà trong ngày `end` chỉ có lượt tự trả lời đúng (không gợi
    /// ý, không sai): Coach nối dữ kiện này với lịch sử lỗi thay vì chỉ liệt kê lỗi cũ (nhanxet
    /// 14/12/2026, mục 8). Chưa phải bằng chứng đã vững: cần lần ôn sau khoảng nghỉ.
    pub recovered: Vec<i64>,
    pub lapses: i64,
    /// Ngày đầu tiên sếp trả lời (ngày bắt đầu dùng app), nếu đã học.
    pub first_day: Option<NaiveDate>,
    /// Hôm nay là ngày thứ mấy kể từ ngày bắt đầu (ngày bắt đầu là ngày 1).
    pub day_number: Option<i64>,
}

fn median(mut v: Vec<i64>) -> Option<i64> {
    if v.is_empty() {
        return None;
    }
    v.sort_unstable();
    let mid = v.len() / 2;
    Some(if v.len() % 2 == 1 {
        v[mid]
    } else {
        (v[mid - 1] + v[mid]) / 2
    })
}

/// Trung vị thời gian trả lời chỉ tính khi đủ [`MIN_CATEGORY_ANSWERS`] lượt.
fn median_if_enough(v: Vec<i64>) -> Option<i64> {
    if (v.len() as i64) < MIN_CATEGORY_ANSWERS {
        return None;
    }
    median(v)
}

impl Snapshot {
    /// Tính từ các lượt trả lời trong 14 ngày kết thúc ở `end`. `last_answer_day` là ngày học gần nhất
    /// bất kể xa bao nhiêu; `today` để tính số ngày nghỉ.
    pub fn compute(
        answers: &[Answer],
        end: NaiveDate,
        today: NaiveDate,
        last_answer_day: Option<NaiveDate>,
    ) -> Snapshot {
        let cur_from = end - Duration::days(WINDOW_DAYS - 1);
        let prev_from = cur_from - Duration::days(WINDOW_DAYS);
        let in_cur = |a: &Answer| a.day >= cur_from && a.day <= end;
        let in_prev = |a: &Answer| a.day >= prev_from && a.day < cur_from;
        let in_14 = |a: &Answer| a.day >= prev_from && a.day <= end;

        let mut kinds: Vec<KindStat> = Kind::ALL
            .iter()
            .map(|k| KindStat {
                kind: *k,
                cur: Stat::default(),
                prev: Stat::default(),
            })
            .collect();
        let mut skills: Vec<SkillStat> = WORD_SKILLS
            .iter()
            .map(|(skill, topic, label)| SkillStat {
                skill,
                topic,
                label,
                cur: Stat::default(),
                prev: Stat::default(),
            })
            .collect();
        let (mut recall_cur, mut recall_prev) = (Stat::default(), Stat::default());
        let (mut ms_cur, mut ms_prev) = (Vec::new(), Vec::new());
        let (mut days_cur, mut days_prev) = (BTreeSet::new(), BTreeSet::new());
        let mut days_14 = BTreeSet::new();
        let (mut answers_cur, mut answers_prev, mut lapses) = (0, 0, 0);
        let mut wrong: HashMap<i64, i64> = HashMap::new();
        let mut wrong_days: HashMap<i64, BTreeSet<NaiveDate>> = HashMap::new();

        for a in answers.iter().filter(|a| in_14(a)) {
            let cur = in_cur(a);
            debug_assert!(cur || in_prev(a));
            let ok = a.correct();
            if let Some(k) = kinds.iter_mut().find(|k| k.kind == a.kind) {
                let st = if cur { &mut k.cur } else { &mut k.prev };
                st.add(ok);
            }
            if a.kind == Kind::Word {
                if let Some(s) = skills.iter_mut().find(|s| s.skill == a.skill) {
                    let st = if cur { &mut s.cur } else { &mut s.prev };
                    st.add(ok);
                }
            }
            if a.is_review {
                let st = if cur {
                    &mut recall_cur
                } else {
                    &mut recall_prev
                };
                st.add(ok);
            }
            if cur {
                answers_cur += 1;
                ms_cur.push(a.response_ms);
                days_cur.insert(a.day);
            } else {
                answers_prev += 1;
                ms_prev.push(a.response_ms);
                days_prev.insert(a.day);
            }
            days_14.insert(a.day);
            if !ok {
                *wrong.entry(a.item_id).or_insert(0) += 1;
                wrong_days.entry(a.item_id).or_default().insert(a.day);
            }
            if a.lapse {
                lapses += 1;
            }
        }

        // Kết quả trong ngày `end` theo mục: (có lượt tự đúng, có lượt sai hay nhờ gợi ý).
        let mut on_end: HashMap<i64, (bool, bool)> = HashMap::new();
        for a in answers.iter().filter(|a| a.day == end) {
            let e = on_end.entry(a.item_id).or_insert((false, false));
            if a.correct() {
                e.0 = true;
            } else {
                e.1 = true;
            }
        }
        let mut recovered: Vec<i64> = wrong_days
            .iter()
            .filter(|(_, days)| days.iter().any(|d| *d < end))
            .filter(|(i, _)| on_end.get(i) == Some(&(true, false)))
            .map(|(i, _)| *i)
            .collect();
        recovered.sort_unstable();
        let mut repeat_wrong: Vec<(i64, i64)> = wrong_days
            .iter()
            .map(|(i, days)| (*i, days.len() as i64))
            .filter(|(_, n)| *n >= REPEAT_WRONG_DAYS)
            .collect();
        repeat_wrong.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut wrong_items: Vec<(i64, i64)> = wrong.into_iter().collect();
        wrong_items.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));

        let mut longest_break = 0;
        let ordered: Vec<NaiveDate> = days_14.iter().copied().collect();
        for w in ordered.windows(2) {
            longest_break = longest_break.max((w[1] - w[0]).num_days() - 1);
        }
        if let Some(last) = ordered.last() {
            longest_break = longest_break.max((end - *last).num_days());
        }

        Snapshot {
            end,
            answers_cur,
            answers_prev,
            kinds,
            skills,
            recall_cur,
            recall_prev,
            median_ms_cur: median_if_enough(ms_cur),
            median_ms_prev: median_if_enough(ms_prev),
            study_days_cur: days_cur.len() as i64,
            study_days_prev: days_prev.len() as i64,
            days_since_last: last_answer_day.map(|d| (today - d).num_days().max(0)),
            longest_break,
            repeat_wrong,
            wrong_items: wrong_items.into_iter().map(|(i, _)| i).collect(),
            recovered,
            lapses,
            first_day: None,
            day_number: None,
        }
    }

    /// Ghi ngày bắt đầu dùng app; `today` để tính «ngày thứ mấy».
    pub fn with_start(mut self, first_day: Option<NaiveDate>, today: NaiveDate) -> Snapshot {
        self.first_day = first_day;
        self.day_number = first_day.map(|f| (today - f).num_days().max(0) + 1);
        self
    }

    /// Đã dùng app đủ lâu để nói về độ đều đặn chưa.
    pub fn regularity_known(&self) -> bool {
        self.day_number.is_some_and(|n| n >= REGULARITY_MIN_DAYS)
    }

    /// Độ dài cửa sổ «số ngày học» thật: 7 ngày, hoặc ít hơn nếu sếp mới bắt đầu (không tính các
    /// ngày trước khi dùng app).
    pub fn study_window(&self) -> i64 {
        self.day_number
            .map_or(WINDOW_DAYS, |n| n.clamp(1, WINDOW_DAYS))
    }

    /// Số lượt trong 14 ngày.
    pub fn answers_14d(&self) -> i64 {
        self.answers_cur + self.answers_prev
    }

    /// Đủ dữ liệu để Coach nói gì đó về việc học (ngưỡng [`MIN_TOTAL_ANSWERS`]).
    pub fn enough_overall(&self) -> bool {
        self.answers_14d() >= MIN_TOTAL_ANSWERS
    }

    /// Còn thiếu khoảng bao nhiêu lượt để nhận định (0 khi đã đủ).
    pub fn answers_missing(&self) -> i64 {
        (MIN_TOTAL_ANSWERS - self.answers_14d()).max(0)
    }

    /// Đang nghỉ từ [`BREAK_DAYS`] ngày trở lên (đã từng học).
    pub fn on_break(&self) -> Option<i64> {
        self.days_since_last.filter(|d| *d >= BREAK_DAYS)
    }

    pub fn kind_stat(&self, kind: Kind) -> &KindStat {
        // `compute` luôn dựng đủ ba loại.
        self.kinds
            .iter()
            .find(|k| k.kind == kind)
            .unwrap_or(&self.kinds[0])
    }

    /// Mã các chủ đề (loại mục, kỹ năng) đã đủ lượt để nhận định trong 7 ngày gần nhất.
    pub fn allowed_topics(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        for k in &self.kinds {
            if k.cur.enough() {
                out.push(k.kind.topic());
            }
        }
        for s in &self.skills {
            if s.cur.enough() {
                out.push(s.topic);
            }
        }
        if self.regularity_known() {
            out.push(TOPIC_REGULARITY);
        }
        out
    }

    /// Tên các chủ đề chưa đủ dữ liệu (cho lời nhắc: không được nhận định về chúng).
    pub fn missing_topic_labels(&self) -> Vec<String> {
        let mut out = Vec::new();
        for k in &self.kinds {
            if !k.cur.enough() {
                out.push(k.kind.label().to_string());
            }
        }
        for s in &self.skills {
            if !s.cur.enough() {
                out.push(s.label.to_string());
            }
        }
        if !self.regularity_known() {
            out.push(match self.day_number {
                Some(n) => format!("Độ đều đặn (sếp mới dùng app {n} ngày)"),
                None => "Độ đều đặn".to_string(),
            });
        }
        out
    }
}

// ---------------------------------------------------------------------------------------------
// Sự kiện kèm cỡ mẫu

/// Một sự kiện về người học. `value` là chữ hiển thị làm căn cứ; không có số nào ngoài `value` và `n`.
#[derive(Debug, Clone, PartialEq)]
pub struct Fact {
    pub key: String,
    pub label: String,
    pub value: String,
    /// Cỡ mẫu.
    pub n: i64,
    pub enough: bool,
    /// Chủ đề (loại mục hoặc kỹ năng) mà sự kiện nói về; `None` nếu chung.
    pub topic: Option<&'static str>,
}

/// Cột mốc gần nhất của lộ trình và tiến độ của chặng hiện tại.
#[derive(Debug, Clone, PartialEq)]
pub struct MilestoneFact {
    pub title: String,
    pub days_left: i64,
    pub done: usize,
    pub total: usize,
}

/// Dữ liệu kèm theo ngoài lịch sử trả lời.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Extras {
    pub item_labels: HashMap<i64, String>,
    /// Cặp mẫu «dễ nhầm» mà cả hai cùng bị sai trong 14 ngày.
    pub confusable: Vec<(i64, i64)>,
    pub due_now: Option<i64>,
    pub milestone: Option<MilestoneFact>,
    /// Buổi học gần nhất trước hôm nay (ngày có học gần nhất).
    pub last_day: Option<LastDay>,
    /// Kế hoạch hôm nay (số thẻ, số mục mới theo loại), khi người gọi có.
    pub plan: Option<PlanCounts>,
    /// Kết quả hôm nay (khi hôm nay đã có lượt trả lời): cho việc xem lại buổi học vừa xong.
    pub today: Option<LastDay>,
}

/// Kết quả ngày học gần nhất trước hôm nay: số lượt, số lượt đúng, mục cần củng cố.
#[derive(Debug, Clone, PartialEq)]
pub struct LastDay {
    pub day: NaiveDate,
    pub answers: i64,
    pub correct: i64,
    pub weak: Vec<WeakItem>,
}

/// Số mục cần củng cố của buổi trước được nêu tên (thẻ «Tiếp nối», số liệu gửi AI).
pub const LAST_DAY_WEAK_LIMIT: usize = 4;

/// «dd/mm».
pub fn short_day(d: NaiveDate) -> String {
    d.format("%d/%m").to_string()
}

/// Một mục cần củng cố viết gọn: «以上 (いじょう): chưa nhớ nghĩa», «拾う (ひろう): sai 1 lần (nghĩa)».
pub fn weak_line(w: &WeakItem) -> String {
    let head = match &w.reading {
        Some(r) => format!("{} ({r})", w.text),
        None => w.text.clone(),
    };
    format!("{head}: {}", w.note.to_lowercase())
}

/// Câu mô tả phần mới của kế hoạch: «4 từ, 2 chữ, 1 mẫu». Rỗng khi không có mục mới.
pub fn new_items_text(p: &PlanCounts) -> String {
    let mut bits = Vec::new();
    if p.new_items.words > 0 {
        bits.push(format!("{} từ", p.new_items.words));
    }
    if p.new_items.kanji > 0 {
        bits.push(format!("{} chữ Hán", p.new_items.kanji));
    }
    if p.new_items.grammar > 0 {
        bits.push(format!("{} mẫu", p.new_items.grammar));
    }
    match bits.len() {
        0 => String::new(),
        1 => bits.remove(0),
        _ => {
            let last = bits.pop().unwrap_or_default();
            format!("{} và {last}", bits.join(", "))
        }
    }
}

pub fn fmt_percent(s: Stat) -> String {
    format!("{}% đúng ({} lượt)", s.percent().unwrap_or(0), s.n)
}

pub fn fmt_seconds(ms: i64) -> String {
    format!("{:.1} giây", ms as f64 / 1000.0).replace('.', ",")
}

fn compare_text(cur: Stat, prev: Stat, window: &str) -> String {
    if prev.enough() {
        format!(
            "{}; {window} trước đó: {}% ({} lượt)",
            fmt_percent(cur),
            prev.percent().unwrap_or(0),
            prev.n
        )
    } else {
        fmt_percent(cur)
    }
}

/// Các sự kiện của `snap` và `x`. Sự kiện chưa đủ dữ liệu vẫn có mặt (`enough = false`) để người gọi
/// biết còn thiếu gì; chỉ sự kiện `enough` được gửi AI và được dùng làm căn cứ.
pub fn facts(snap: &Snapshot, x: &Extras) -> Vec<Fact> {
    let mut out = Vec::new();
    for k in &snap.kinds {
        out.push(Fact {
            key: format!("acc_{}", k.kind.topic()),
            label: format!("{} {} ngày", k.kind.label(), WINDOW_DAYS),
            value: compare_text(k.cur, k.prev, "7 ngày"),
            n: k.cur.n,
            enough: k.cur.enough(),
            topic: Some(k.kind.topic()),
        });
    }
    for s in &snap.skills {
        out.push(Fact {
            key: format!("acc_{}", s.topic),
            label: format!("{} {} ngày", s.label, WINDOW_DAYS),
            value: compare_text(s.cur, s.prev, "7 ngày"),
            n: s.cur.n,
            enough: s.cur.enough(),
            topic: Some(s.topic),
        });
    }
    let med_n = snap.answers_cur;
    out.push(Fact {
        key: "median_time".into(),
        label: "Thời gian trả lời (trung vị)".into(),
        value: match (snap.median_ms_cur, snap.median_ms_prev) {
            (Some(c), Some(p)) => format!(
                "{} mỗi câu ({} lượt); 7 ngày trước đó: {}",
                fmt_seconds(c),
                med_n,
                fmt_seconds(p)
            ),
            (Some(c), None) => format!("{} mỗi câu ({} lượt)", fmt_seconds(c), med_n),
            _ => "chưa đủ lượt".into(),
        },
        n: med_n,
        enough: snap.median_ms_cur.is_some(),
        topic: None,
    });
    if let (Some(n), Some(first)) = (snap.day_number, snap.first_day) {
        out.push(Fact {
            key: "day_number".into(),
            label: "Ngày dùng Lingora".into(),
            value: format!("ngày thứ {n} (bắt đầu {})", short_day(first)),
            n,
            enough: true,
            topic: None,
        });
    }
    // Không tính các ngày trước khi sếp bắt đầu dùng app; dưới 7 ngày thì chưa nói về độ đều đặn.
    let window = snap.study_window();
    out.push(Fact {
        key: "study_days".into(),
        label: format!("Số ngày học trong {window} ngày"),
        value: format!("{}/{window} ngày", snap.study_days_cur),
        n: snap.answers_14d(),
        enough: snap.answers_14d() > 0 && snap.regularity_known(),
        topic: Some(TOPIC_REGULARITY),
    });
    if let Some(l) = &x.last_day {
        let mut value = format!(
            "{}: {} lượt, {} lượt đúng",
            short_day(l.day),
            l.answers,
            l.correct
        );
        if l.weak.is_empty() {
            value.push_str("; không có mục sai hay phải dùng gợi ý");
        } else {
            let lines: Vec<String> = l.weak.iter().map(weak_line).collect();
            value.push_str(&format!("; cần củng cố: {}", lines.join("; ")));
        }
        out.push(Fact {
            key: "last_day".into(),
            label: "Buổi học gần nhất".into(),
            value,
            n: l.answers,
            enough: l.answers > 0,
            topic: None,
        });
    }
    if let Some(t) = &x.today {
        for (key, label, reasons) in [
            (
                "today_wrong",
                "Mục sai hôm nay",
                &[WeakReason::Wrong, WeakReason::GaveUp][..],
            ),
            (
                "today_hinted",
                "Mục phải dùng gợi ý hôm nay",
                &[WeakReason::Hinted][..],
            ),
        ] {
            let items: Vec<&WeakItem> = t
                .weak
                .iter()
                .filter(|w| reasons.contains(&w.reason))
                .collect();
            let lines: Vec<String> = items.iter().map(|w| weak_line(w)).collect();
            out.push(Fact {
                key: key.into(),
                label: label.into(),
                value: if lines.is_empty() {
                    "không có".into()
                } else {
                    lines.join("; ")
                },
                n: items.len() as i64,
                enough: !items.is_empty(),
                topic: None,
            });
        }
    }
    if let Some(p) = &x.plan {
        let new = new_items_text(p);
        out.push(Fact {
            key: "plan_today".into(),
            label: "Kế hoạch hôm nay".into(),
            value: format!(
                "{} thẻ ôn đến hạn, {} thẻ lấp lỗ hổng, {} thẻ mới{}",
                p.review_left,
                p.gap_left,
                p.new_cards_left,
                if new.is_empty() {
                    String::new()
                } else {
                    format!(" ({new})")
                }
            ),
            n: p.review_left + p.gap_left + p.new_cards_left,
            enough: true,
            topic: None,
        });
    }
    if let Some(d) = snap.on_break() {
        out.push(Fact {
            key: "break".into(),
            label: "Đang nghỉ".into(),
            value: format!("{d} ngày chưa học"),
            n: d,
            enough: true,
            topic: None,
        });
    }
    let names = |ids: &[i64]| -> String {
        ids.iter()
            .take(5)
            .map(|i| {
                x.item_labels
                    .get(i)
                    .cloned()
                    .unwrap_or_else(|| format!("#{i}"))
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let repeat_ids: Vec<i64> = snap.repeat_wrong.iter().map(|(i, _)| *i).collect();
    let fixed_today: Vec<i64> = repeat_ids
        .iter()
        .copied()
        .filter(|i| snap.recovered.contains(i))
        .collect();
    out.push(Fact {
        key: "repeat_wrong".into(),
        label: "Mục sai lặp lại (14 ngày)".into(),
        value: format!(
            "{} mục sai ở từ {REPEAT_WRONG_DAYS} ngày học khác nhau: {}{}",
            repeat_ids.len(),
            names(&repeat_ids),
            if fixed_today.is_empty() {
                String::new()
            } else {
                format!(
                    "; trong đó hôm nay đã tự trả lời đúng: {}",
                    names(&fixed_today)
                )
            }
        ),
        n: repeat_ids.len() as i64,
        enough: !repeat_ids.is_empty(),
        topic: None,
    });
    out.push(Fact {
        key: "recovered_today".into(),
        label: "Mục từng sai, hôm nay tự trả lời đúng (không gợi ý)".into(),
        value: if snap.recovered.is_empty() {
            "không có".into()
        } else {
            format!(
                "{} mục: {} (chưa phải đã vững: cần lần ôn sau khoảng nghỉ để xác nhận)",
                snap.recovered.len(),
                names(&snap.recovered)
            )
        },
        n: snap.recovered.len() as i64,
        enough: !snap.recovered.is_empty(),
        topic: None,
    });
    let pair_names: Vec<String> = x
        .confusable
        .iter()
        .take(3)
        .map(|(a, b)| {
            format!(
                "{} ↔ {}",
                x.item_labels
                    .get(a)
                    .cloned()
                    .unwrap_or_else(|| format!("#{a}")),
                x.item_labels
                    .get(b)
                    .cloned()
                    .unwrap_or_else(|| format!("#{b}"))
            )
        })
        .collect();
    out.push(Fact {
        key: "confusable".into(),
        label: "Cặp dễ nhầm cùng sai (14 ngày)".into(),
        value: format!("{} cặp: {}", x.confusable.len(), pair_names.join("; ")),
        n: x.confusable.len() as i64,
        enough: !x.confusable.is_empty(),
        topic: Some("grammar"),
    });
    out.push(Fact {
        key: "lapses".into(),
        label: "Thẻ quên lại (14 ngày)".into(),
        value: format!("{} thẻ đang ôn bị quên", snap.lapses),
        n: snap.lapses,
        enough: snap.lapses >= MIN_LAPSES,
        topic: None,
    });
    if let Some(m) = &x.milestone {
        out.push(Fact {
            key: "milestone".into(),
            label: "Cột mốc gần nhất".into(),
            value: format!(
                "“{}”: còn {} ngày; chặng hiện tại đã làm {}/{} mục",
                m.title, m.days_left, m.done, m.total
            ),
            n: m.total as i64,
            enough: m.total > 0,
            topic: None,
        });
    }
    if let Some(due) = x.due_now {
        out.push(Fact {
            key: "due_now".into(),
            label: "Thẻ đến hạn".into(),
            value: format!("{due} thẻ"),
            n: due,
            enough: true,
            topic: None,
        });
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Nạp dữ liệu

/// Mọi thứ Coach cần biết ở một thời điểm.
#[derive(Debug, Clone, PartialEq)]
pub struct Gathered {
    pub snap: Snapshot,
    pub extras: Extras,
    pub facts: Vec<Fact>,
    /// Tổng số lượt trả lời đã ghi (để biết «bao nhiêu lượt mới từ lần Coach xem gần nhất»).
    pub total_logs: i64,
}

impl Gathered {
    /// Ngày học gần nhất trước hôm nay cách hôm nay mấy ngày (1 là hôm qua); `None` khi chưa có.
    pub fn last_day_ago(&self, today: NaiveDate) -> Option<i64> {
        let l = self.extras.last_day.as_ref()?;
        Some((today - l.day).num_days()).filter(|n| *n > 0)
    }
}

/// Lượt trả lời trong 14 ngày kết thúc ở `end` (ngày địa phương), kèm loại mục.
pub fn load_answers(conn: &Connection, end: NaiveDate) -> Result<Vec<Answer>> {
    load_range(conn, end - Duration::days(2 * WINDOW_DAYS - 1), end)
}

/// Lượt trả lời từ ngày `from` tới hết ngày `to` (ngày địa phương), kèm loại mục. Lượt của mục không
/// phải từ, chữ Hán, mẫu ngữ pháp thì bỏ.
pub fn load_range(conn: &Connection, from: NaiveDate, to: NaiveDate) -> Result<Vec<Answer>> {
    let rows = memory::answers_between(
        conn,
        planner::day_start_utc(from),
        planner::day_start_utc(to + Duration::days(1)),
    )?;
    let mut kinds: HashMap<i64, Option<Kind>> = HashMap::new();
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let kind = match kinds.get(&r.item_id) {
            Some(k) => *k,
            None => {
                let k = content::item_kind(conn, r.item_id)?
                    .as_deref()
                    .and_then(Kind::from_code);
                kinds.insert(r.item_id, k);
                k
            }
        };
        let Some(kind) = kind else { continue };
        out.push(Answer {
            item_id: r.item_id,
            kind,
            skill: r.skill,
            day: planner::local_day(r.answered_at),
            rating: r.rating,
            response_ms: r.response_ms,
            is_review: r.state_before != "new",
            lapse: r.rating == 1 && matches!(r.state_before.as_str(), "review" | "relearning"),
        });
    }
    Ok(out)
}

fn item_label(conn: &Connection, id: i64) -> Result<String> {
    Ok(match content::item_kind(conn, id)?.as_deref() {
        Some(content::KIND_GRAMMAR) => match grammar_content::brief(conn, id)? {
            Some(g) => grammar_content::display_pattern_of(conn, id, &g.pattern)?,
            None => String::new(),
        },
        _ => content::item_key(conn, id)?
            .map(|k| k.split('|').next().unwrap_or("").to_string())
            .unwrap_or_default(),
    })
}

/// Thẻ đến hạn mà sếp thấy được (không tính mục đã «biết», «bỏ», tạm gác).
pub fn due_now(conn: &Connection, now: DateTime<Utc>) -> Result<i64> {
    let hidden = planner::undeliverable_items(conn)?;
    Ok(memory::due_cards(conn, now)?
        .iter()
        .filter(|c| !hidden.contains(&c.item_id))
        .count() as i64)
}

/// Nạp và tính bằng chứng tại `now`. Chỉ đọc, trừ `with_roadmap` (lấy cột mốc, xem [`add_milestone`]).
pub fn gather(
    conn: &Connection,
    now: DateTime<Utc>,
    today: NaiveDate,
    with_roadmap: bool,
) -> Result<Gathered> {
    gather_for(conn, now, today, today, with_roadmap)
}

/// Như [`gather`] nhưng hai khoảng 7 ngày kết thúc ở `end` (≤ `today`): dùng cho tổng kết một tuần đã
/// qua. Số thẻ đến hạn và cột mốc vẫn tính theo `today`.
pub fn gather_for(
    conn: &Connection,
    now: DateTime<Utc>,
    today: NaiveDate,
    end: NaiveDate,
    with_roadmap: bool,
) -> Result<Gathered> {
    let answers = load_answers(conn, end)?;
    let last_day =
        memory::last_answer_before(conn, planner::day_start_utc(end + Duration::days(1)))?
            .map(planner::local_day);
    let first_day = memory::first_answer_at(conn)?.map(planner::local_day);
    let snap = Snapshot::compute(&answers, end, end, last_day).with_start(first_day, today);
    // Hôm nay còn «đang nghỉ» bao lâu: tính theo `today`, không theo `end`.
    let snap = if end == today {
        snap
    } else {
        Snapshot {
            days_since_last: last_day.map(|d| (today - d).num_days().max(0)),
            ..snap
        }
    };

    let mut x = Extras {
        due_now: Some(due_now(conn, now)?),
        last_day: last_study_day(conn, today)?,
        today: day_result(conn, today)?,
        ..Extras::default()
    };
    for id in snap
        .repeat_wrong
        .iter()
        .map(|(id, _)| id)
        .chain(snap.recovered.iter())
    {
        x.item_labels.insert(*id, item_label(conn, *id)?);
    }
    // Cặp dễ nhầm cùng sai: chỉ xét các mục sai nhiều nhất (vài chục cặp xét là đủ).
    let wrong: Vec<i64> = snap.wrong_items.iter().copied().take(30).collect();
    for (i, a) in wrong.iter().enumerate() {
        for b in &wrong[i + 1..] {
            let linked = content::has_link(conn, *a, *b, content::LINK_CONFUSABLE)?
                || content::has_link(conn, *b, *a, content::LINK_CONFUSABLE)?;
            if linked {
                x.confusable.push((*a.min(b), *a.max(b)));
                for id in [a, b] {
                    if !x.item_labels.contains_key(id) {
                        x.item_labels.insert(*id, item_label(conn, *id)?);
                    }
                }
            }
        }
    }
    let facts = facts(&snap, &x);
    let mut g = Gathered {
        snap,
        extras: x,
        facts,
        total_logs: memory::log_count(conn)?,
    };
    if with_roadmap {
        add_milestone(conn, now, today, &mut g)?;
    }
    Ok(g)
}

/// Ngày có học gần nhất trước `today` và kết quả của ngày đó (mục cần củng cố kèm nhãn).
pub fn last_study_day(conn: &Connection, today: NaiveDate) -> Result<Option<LastDay>> {
    let Some(at) = memory::last_answer_before(conn, planner::day_start_utc(today))? else {
        return Ok(None);
    };
    day_result(conn, planner::local_day(at))
}

/// Kết quả của một ngày học (`None` khi ngày đó chưa có lượt nào).
pub fn day_result(conn: &Connection, day: NaiveDate) -> Result<Option<LastDay>> {
    let rows = memory::answers_between(
        conn,
        planner::day_start_utc(day),
        planner::day_start_utc(day + Duration::days(1)),
    )?;
    if rows.is_empty() {
        return Ok(None);
    }
    let hidden = planner::undeliverable_items(conn)?;
    let shown: Vec<_> = rows
        .iter()
        .filter(|r| !hidden.contains(&r.item_id))
        .cloned()
        .collect();
    Ok(Some(LastDay {
        day,
        answers: rows.len() as i64,
        correct: rows.iter().filter(|r| r.rating >= 3).count() as i64,
        weak: weak::weak_items(conn, &shown, LAST_DAY_WEAK_LIMIT)?,
    }))
}

/// Thêm kế hoạch hôm nay vào `g` (sự kiện `plan_today`).
pub fn add_plan(g: &mut Gathered, plan: PlanCounts) {
    g.extras.plan = Some(plan);
    g.facts = facts(&g.snap, &g.extras);
}

/// Thêm cột mốc gần nhất của lộ trình vào `g`. `roadmap::roadmap` có thể ghi (bản lộ trình, thành
/// tựu), nên chỉ gọi khi dựng đầu vào cho việc AI, không gọi ở GET.
pub fn add_milestone(
    conn: &Connection,
    now: DateTime<Utc>,
    today: NaiveDate,
    g: &mut Gathered,
) -> Result<()> {
    if let Some(rm) = roadmap::roadmap(conn, now, today)? {
        if let (Some(m), Some(stage)) = (&rm.milestone, rm.stages.iter().find(|s| s.current)) {
            g.extras.milestone = Some(MilestoneFact {
                title: m.title.clone(),
                days_left: (m.due - today).num_days().max(0),
                done: stage.words_done + stage.grammar_done + stage.kanji_done,
                total: stage.words_total + stage.grammar_total + stage.kanji_total,
            });
            g.facts = facts(&g.snap, &g.extras);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn ans(item: i64, kind: Kind, skill: &str, day: &str, rating: i64, ms: i64) -> Answer {
        Answer {
            item_id: item,
            kind,
            skill: skill.into(),
            day: d(day),
            rating,
            response_ms: ms,
            is_review: true,
            lapse: rating == 1,
        }
    }

    /// `n` lượt của một loại/kỹ năng trong ngày `day`, `wrong` lượt đầu là sai.
    fn batch(kind: Kind, skill: &str, day: &str, n: i64, wrong: i64) -> Vec<Answer> {
        (0..n)
            .map(|i| {
                ans(
                    1000 + i,
                    kind,
                    skill,
                    day,
                    if i < wrong { 1 } else { 3 },
                    4000 + i * 10,
                )
            })
            .collect()
    }

    #[test]
    fn category_below_threshold_is_not_enough() {
        let today = d("2026-12-10");
        let mut a = batch(Kind::Word, "meaning", "2026-12-09", 19, 2);
        a.extend(batch(Kind::Grammar, "usage", "2026-12-09", 20, 10));
        let s = Snapshot::compute(&a, today, today, Some(d("2026-12-09")));
        let w = s.kind_stat(Kind::Word);
        assert_eq!((w.cur.n, w.cur.correct), (19, 17));
        assert!(!w.cur.enough(), "19 < 20 lượt");
        let g = s.kind_stat(Kind::Grammar);
        assert!(g.cur.enough());
        assert_eq!(g.cur.percent(), Some(50));
        assert_eq!(s.allowed_topics(), vec!["grammar"]);
        assert!(s.missing_topic_labels().contains(&"Từ vựng".to_string()));

        let f = facts(&s, &Extras::default());
        let word = f.iter().find(|f| f.key == "acc_word").unwrap();
        assert!(!word.enough);
        assert_eq!(word.n, 19);
        let gram = f.iter().find(|f| f.key == "acc_grammar").unwrap();
        assert!(gram.enough);
        assert!(
            gram.value.starts_with("50% đúng (20 lượt)"),
            "{}",
            gram.value
        );
    }

    #[test]
    fn compares_this_week_with_previous_week() {
        let today = d("2026-12-10");
        let mut a = batch(Kind::Grammar, "usage", "2026-12-02", 25, 15); // tuần trước: 40%
        a.extend(batch(Kind::Grammar, "usage", "2026-12-08", 25, 12)); // tuần này: 52%
        let s = Snapshot::compute(&a, today, today, Some(d("2026-12-08")));
        let g = s.kind_stat(Kind::Grammar);
        assert_eq!(g.cur.percent(), Some(52));
        assert_eq!(g.prev.percent(), Some(40));
        let f = facts(&s, &Extras::default());
        let gram = f.iter().find(|f| f.key == "acc_grammar").unwrap();
        assert_eq!(
            gram.value,
            "52% đúng (25 lượt); 7 ngày trước đó: 40% (25 lượt)"
        );
        assert_eq!(s.answers_cur, 25);
        assert_eq!(s.answers_prev, 25);
    }

    #[test]
    fn word_skills_are_separated() {
        let today = d("2026-12-10");
        let mut a = batch(Kind::Word, "meaning", "2026-12-09", 20, 2);
        a.extend(batch(Kind::Word, "reading", "2026-12-09", 20, 12));
        a.extend(batch(Kind::Word, "recall", "2026-12-09", 5, 0));
        let s = Snapshot::compute(&a, today, today, Some(today));
        let by = |code: &str| s.skills.iter().find(|k| k.skill == code).unwrap();
        assert_eq!(by("meaning").cur.percent(), Some(90));
        assert_eq!(by("reading").cur.percent(), Some(40));
        assert!(!by("recall").cur.enough());
        // Mục chữ Hán không lẫn vào kỹ năng của từ.
        let mut b = a.clone();
        b.extend(batch(Kind::Kanji, "kanji", "2026-12-09", 30, 0));
        let s2 = Snapshot::compute(&b, today, today, Some(today));
        assert_eq!(
            s2.skills
                .iter()
                .find(|k| k.skill == "meaning")
                .unwrap()
                .cur
                .n,
            20
        );
    }

    #[test]
    fn median_needs_enough_answers_and_handles_even_counts() {
        assert_eq!(median(vec![3, 1, 2]), Some(2));
        assert_eq!(median(vec![4, 1, 2, 3]), Some(2));
        assert_eq!(median(vec![]), None);
        let today = d("2026-12-10");
        let few = batch(Kind::Word, "meaning", "2026-12-09", 10, 0);
        assert_eq!(
            Snapshot::compute(&few, today, today, None).median_ms_cur,
            None
        );
        let many = batch(Kind::Word, "meaning", "2026-12-09", 20, 0);
        // 4000, 4010, ... 4190: trung vị là (4090 + 4100) / 2.
        assert_eq!(
            Snapshot::compute(&many, today, today, None).median_ms_cur,
            Some(4095)
        );
        assert_eq!(fmt_seconds(6200), "6,2 giây");
    }

    #[test]
    fn study_days_and_breaks() {
        let today = d("2026-12-10");
        let mut a = Vec::new();
        for day in ["2026-12-01", "2026-12-02", "2026-12-06"] {
            a.push(ans(1, Kind::Word, "meaning", day, 3, 3000));
        }
        let s = Snapshot::compute(&a, today, today, Some(d("2026-12-06")));
        assert_eq!(s.study_days_cur, 1, "12/04–12/10 chỉ có ngày 12/06");
        assert_eq!(s.study_days_prev, 2);
        assert_eq!(s.days_since_last, Some(4));
        assert_eq!(s.on_break(), Some(4));
        // Quãng nghỉ giữa 12/02 và 12/06 là 3 ngày; từ 12/06 tới 12/10 là 4 ngày.
        assert_eq!(s.longest_break, 4);
        let f = facts(&s, &Extras::default());
        assert_eq!(
            f.iter().find(|f| f.key == "break").unwrap().value,
            "4 ngày chưa học"
        );

        let s = Snapshot::compute(&a, today, today, Some(d("2026-12-09")));
        assert_eq!(s.on_break(), None, "nghỉ 1 ngày chưa là quãng nghỉ");
        assert!(facts(&s, &Extras::default())
            .iter()
            .all(|f| f.key != "break"));
    }

    #[test]
    fn two_wrong_answers_on_the_same_day_are_not_a_repeat() {
        let today = d("2026-12-10");
        let a = vec![
            // Mục 5: sai hai lần trong cùng một ngày (một buổi) — chưa phải «lặp lại».
            ans(5, Kind::Word, "meaning", "2026-12-09", 1, 3000),
            ans(5, Kind::Word, "meaning", "2026-12-09", 1, 3000),
            ans(5, Kind::Word, "meaning", "2026-12-09", 1, 3000),
            // Mục 6: sai ở hai ngày khác nhau, mỗi ngày một lần.
            ans(6, Kind::Word, "meaning", "2026-12-04", 1, 3000),
            ans(6, Kind::Word, "meaning", "2026-12-10", 1, 3000),
            // Mục 7: sai nhiều lần ở một ngày rồi đúng ở ngày khác — vẫn chỉ một ngày sai.
            ans(7, Kind::Word, "meaning", "2026-12-08", 1, 3000),
            ans(7, Kind::Word, "meaning", "2026-12-08", 2, 3000),
            ans(7, Kind::Word, "meaning", "2026-12-09", 3, 3000),
        ];
        let s = Snapshot::compute(&a, today, today, Some(today));
        assert_eq!(s.repeat_wrong, vec![(6, 2)]);
        assert!(s.wrong_items.contains(&5), "vẫn là mục từng sai");
        let f = facts(&s, &Extras::default());
        let rw = f.iter().find(|f| f.key == "repeat_wrong").unwrap();
        assert_eq!(rw.n, 1);
        assert!(rw.value.contains("2 ngày học khác nhau"), "{}", rw.value);

        // Chỉ có mục sai trong một ngày: không có căn cứ «sai lặp lại».
        let only_same_day: Vec<Answer> = a.into_iter().filter(|x| x.item_id == 5).collect();
        let s = Snapshot::compute(&only_same_day, today, today, Some(today));
        assert!(s.repeat_wrong.is_empty());
        let f = facts(&s, &Extras::default());
        assert!(!f.iter().find(|f| f.key == "repeat_wrong").unwrap().enough);
    }

    /// Nhanxet 14/12/2026, mục 8: mục từng sai mà hôm nay tự trả lời đúng (không gợi ý) được nêu riêng,
    /// để Coach nối với lịch sử lỗi thay vì chỉ liệt kê lỗi cũ.
    #[test]
    fn items_wrong_before_and_self_recalled_today_are_recovered() {
        let today = d("2026-12-14");
        let a = vec![
            // 大人: sai 12/12 và 13/12, hôm nay tự đúng.
            ans(1, Kind::Word, "reading", "2026-12-12", 1, 3000),
            ans(1, Kind::Word, "reading", "2026-12-13", 1, 3000),
            ans(1, Kind::Word, "reading", "2026-12-14", 3, 3000),
            // Hôm nay đúng nhờ gợi ý («Khó»): chưa tính.
            ans(2, Kind::Word, "reading", "2026-12-12", 1, 3000),
            ans(2, Kind::Word, "reading", "2026-12-14", 2, 3000),
            // Hôm nay vừa sai vừa đúng: chưa tính.
            ans(3, Kind::Word, "meaning", "2026-12-12", 1, 3000),
            ans(3, Kind::Word, "meaning", "2026-12-14", 1, 3000),
            ans(3, Kind::Word, "meaning", "2026-12-14", 3, 3000),
            // Chỉ sai hôm nay: không phải «từng sai trước đó».
            ans(4, Kind::Word, "meaning", "2026-12-14", 1, 3000),
        ];
        let s = Snapshot::compute(&a, today, today, Some(today));
        assert_eq!(s.recovered, vec![1]);
        let mut x = Extras::default();
        x.item_labels.insert(1, "大人".into());
        let f = facts(&s, &x);
        let r = f.iter().find(|f| f.key == "recovered_today").unwrap();
        assert!(r.enough);
        assert!(r.value.contains("大人"), "{}", r.value);
        let rw = f.iter().find(|f| f.key == "repeat_wrong").unwrap();
        assert!(
            rw.value.contains("hôm nay đã tự trả lời đúng: 大人"),
            "{}",
            rw.value
        );
    }

    #[test]
    fn items_wrong_on_two_different_days_in_fourteen_days_are_listed() {
        let today = d("2026-12-10");
        let a = vec![
            ans(7, Kind::Word, "meaning", "2026-12-03", 1, 3000),
            ans(7, Kind::Word, "meaning", "2026-12-09", 1, 3000),
            ans(8, Kind::Word, "meaning", "2026-12-09", 1, 3000),
            ans(9, Kind::Grammar, "usage", "2026-12-08", 3, 3000),
            ans(9, Kind::Grammar, "usage", "2026-12-09", 1, 3000),
            ans(9, Kind::Grammar, "usage", "2026-12-10", 1, 3000),
            // Ngoài 14 ngày: không tính.
            ans(8, Kind::Word, "meaning", "2026-11-20", 1, 3000),
        ];
        let s = Snapshot::compute(&a, today, today, Some(today));
        assert_eq!(s.repeat_wrong, vec![(7, 2), (9, 2)]);
        assert_eq!(s.wrong_items, vec![7, 9, 8]);
        assert_eq!(s.lapses, 5);
        let mut x = Extras::default();
        x.item_labels.insert(7, "学生".into());
        x.item_labels.insert(9, "〜ている".into());
        let f = facts(&s, &x);
        let rw = f.iter().find(|f| f.key == "repeat_wrong").unwrap();
        assert!(rw.enough);
        assert_eq!(rw.n, 2);
        assert!(
            rw.value.contains("〜ている") && rw.value.contains("学生"),
            "{}",
            rw.value
        );
        let lap = f.iter().find(|f| f.key == "lapses").unwrap();
        assert!(lap.enough, "5 lượt quên đạt ngưỡng");
    }

    #[test]
    fn no_history_means_not_enough_for_anything() {
        let today = d("2026-12-10");
        let s = Snapshot::compute(&[], today, today, None);
        assert!(!s.enough_overall());
        assert_eq!(s.answers_missing(), MIN_TOTAL_ANSWERS);
        assert_eq!(s.days_since_last, None);
        assert!(s.allowed_topics().is_empty());
        let f = facts(&s, &Extras::default());
        assert!(f
            .iter()
            .filter(|f| f.key.starts_with("acc_"))
            .all(|f| !f.enough));
        assert!(!f.iter().any(|f| f.key == "break"));
    }

    #[test]
    fn overall_gate_counts_fourteen_days() {
        let today = d("2026-12-10");
        let mut a = batch(Kind::Word, "meaning", "2026-12-09", 12, 0);
        a.extend(batch(Kind::Word, "meaning", "2026-12-01", 8, 0));
        let s = Snapshot::compute(&a, today, today, Some(d("2026-12-09")));
        assert_eq!(s.answers_14d(), 20);
        assert!(s.enough_overall());
        assert_eq!(s.answers_missing(), 0);
    }
}
