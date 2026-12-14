//! Màn Tiến bộ nhìn như «hành trình» (Lingora Growth): bản đồ năng lực, số liệu theo kỳ cho phần mở
//! đầu, chi tiết từng ngày của lịch và các cặp «trước – sau» làm bằng chứng. Toàn bộ do app tính từ
//! nhật ký trả lời; không gọi AI, không có điểm hay cấp.
//!
//! Cổng dữ liệu: một kỹ năng chỉ có `value` khi đủ [`SKILL_MIN_ANSWERS`] lượt trong cửa sổ; chưa đủ
//! thì `value` là `null` và `enough` là `false` (giao diện vẽ nét đứt, không vẽ số 0 giả).

use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::Connection;
use serde::Serialize;

use super::achievement::FIXED_AFTER_CORRECT;
use super::progress::SolidIndex;
use super::{rhythm, time};
use crate::assessment::{self, reading};
use crate::content::{self, KIND_GRAMMAR, KIND_KANJI, KIND_WORD};
use crate::memory;
use crate::planner;
use crate::profile::goal;

/// Số lượt trả lời tối thiểu trong một cửa sổ để nói về một kỹ năng. Dưới mức này thì không đưa số
/// (vài câu đầu quá ít để gọi là «năng lực»).
pub const SKILL_MIN_ANSWERS: i64 = 20;
/// Độ dài cửa sổ của bản đồ năng lực; «30 ngày trước» là cửa sổ liền kề ngay trước đó.
pub const SKILL_WINDOW_DAYS: i64 = 30;
/// Chỉ xét các lượt trong chừng này ngày gần nhất khi tìm cặp «trước – sau».
pub const PROOF_WINDOW_DAYS: i64 = 90;
/// Số cặp «trước – sau» tối đa trả về.
pub const PROOF_MAX: usize = 3;
/// Số chữ mẫu tối đa trong chi tiết một ngày.
pub const DAY_SAMPLE: usize = 5;
/// Số chữ Hán học lần đầu tối đa nêu trong một kỳ.
pub const STARTED_KANJI_MAX: usize = 12;
/// Cách nhau bao nhiêu giờ giữa hai điểm của đường «Hôm nay».
pub const TODAY_STEP_HOURS: i64 = 2;

// ---------------------------------------------------------------------------------------------
// Bản đồ năng lực

/// Số lượt đúng trên tổng của một cửa sổ.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tally {
    pub total: i64,
    pub correct: i64,
}

impl Tally {
    fn add(&mut self, ok: bool) {
        self.total += 1;
        self.correct += i64::from(ok);
    }

    /// Tỉ lệ đúng 0–1 (làm tròn 2 số lẻ) khi đủ mẫu.
    pub fn value(&self) -> Option<f64> {
        (self.total >= SKILL_MIN_ANSWERS)
            .then(|| (self.correct as f64 / self.total as f64 * 100.0).round() / 100.0)
    }
}

/// Một trục của bản đồ năng lực.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SkillScore {
    pub key: String,
    pub label: String,
    /// Tỉ lệ đúng 0–1 trong 30 ngày gần nhất; `None` khi chưa đủ mẫu.
    pub value: Option<f64>,
    /// Tỉ lệ đúng của 30 ngày liền trước đó; `None` khi chưa đủ mẫu.
    pub prev: Option<f64>,
    /// Số lượt trong 30 ngày gần nhất.
    pub answers: i64,
    /// Số lượt trong 30 ngày liền trước đó.
    pub prev_answers: i64,
    /// Số lượt tối thiểu để có số ([`SKILL_MIN_ANSWERS`]).
    pub need: i64,
    pub enough: bool,
    /// Lượt thẻ lật tự chấm của loại mục này trong 30 ngày gần nhất: công sức đã ghi nhận, không phải
    /// bằng chứng kiểm chứng khách quan (nhanxet 14/12/2026, mục 4). Chỉ có ở ba trục loại mục.
    #[serde(skip_serializing_if = "is_zero")]
    pub self_rated: i64,
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

/// Dựng một trục từ hai cửa sổ (hàm thuần, để kiểm riêng).
pub fn score(key: &str, label: &str, cur: Tally, prev: Tally) -> SkillScore {
    SkillScore {
        key: key.into(),
        label: label.into(),
        value: cur.value(),
        prev: prev.value(),
        answers: cur.total,
        prev_answers: prev.total,
        need: SKILL_MIN_ANSWERS,
        enough: cur.total >= SKILL_MIN_ANSWERS,
        self_rated: 0,
    }
}

/// Lượt trả lời có chấm đúng sai bằng máy (chọn đáp án, gõ kana, điền chỗ trống, sắp xếp, ghép cặp).
/// Thẻ lật (`flip`) là sếp tự chấm nên không phải bằng chứng năng lực.
pub fn is_checked_exercise(exercise_type: &str) -> bool {
    exercise_type != assessment::EXERCISE_FLIP
}

/// Chỉ số trong bảng tính của [`tally_skills`].
const T_VOCAB: usize = 0;
const T_KANJI: usize = 1;
const T_GRAMMAR: usize = 2;
const T_READING: usize = 3;
const T_RETENTION: usize = 4;

/// Gom lượt trả lời vào năm trục (Từ vựng, Kanji, Ngữ pháp, Cách đọc, Ghi nhớ) × [hiện tại, trước]
/// (hàm thuần, để kiểm riêng). Ba trục loại mục và Cách đọc chỉ tính lượt có chấm
/// ([`is_checked_exercise`]); Ghi nhớ tính mọi lượt ôn thẻ đã ở giai đoạn ôn dài hạn, kể cả thẻ lật
/// tự chấm (đó chính là «nhớ được không»). Lượt đầu của thẻ mới không tính.
pub fn tally_skills(
    rows: &[memory::AnswerRow],
    kinds: &HashMap<i64, String>,
    cur_start: DateTime<Utc>,
) -> [[Tally; 2]; 5] {
    let mut t = [[Tally::default(); 2]; 5];
    for a in rows {
        if a.state_before == "new" {
            continue;
        }
        let w = usize::from(a.answered_at < cur_start);
        let ok = a.rating >= 3;
        if is_checked_exercise(&a.exercise_type) {
            match kinds.get(&a.item_id).map(String::as_str) {
                Some(KIND_WORD) => t[T_VOCAB][w].add(ok),
                Some(KIND_KANJI) => t[T_KANJI][w].add(ok),
                Some(KIND_GRAMMAR) => t[T_GRAMMAR][w].add(ok),
                _ => {}
            }
            if a.skill == memory::Skill::Reading.as_str() {
                t[T_READING][w].add(ok);
            }
        }
        if a.state_before == "review" {
            t[T_RETENTION][w].add(ok);
        }
    }
    t
}

/// Sáu trục. Điểm năng lực (Từ vựng, Kanji, Ngữ pháp, Cách đọc) chỉ tính lượt có chấm đúng sai
/// (chọn, gõ kana, điền chỗ trống, sắp xếp, ghép cặp); thẻ lật tự chấm không vào đây. Ghi nhớ: lượt
/// ôn thẻ đã ở giai đoạn ôn dài hạn, kể cả thẻ lật (độ nhớ thật theo lịch FSRS). Đọc hiểu: câu hỏi
/// bài đọc (luôn có chấm).
pub fn skills(conn: &Connection, today: NaiveDate) -> Result<Vec<SkillScore>> {
    let cur_from = today - Duration::days(SKILL_WINDOW_DAYS - 1);
    let prev_from = cur_from - Duration::days(SKILL_WINDOW_DAYS);
    let cur_start = planner::day_start_utc(cur_from);
    let end = planner::day_start_utc(today + Duration::days(1));
    let kinds = content::item_kinds(conn)?;
    let rows = memory::answers_between(conn, planner::day_start_utc(prev_from), end)?;
    let t = tally_skills(&rows, &kinds, cur_start);
    let read = |from: NaiveDate, to: NaiveDate| -> Result<Tally> {
        let r = reading::tally_between_days(conn, from, to)?;
        Ok(Tally {
            total: r.total,
            correct: r.correct,
        })
    };
    let comp_cur = read(cur_from, today)?;
    let comp_prev = read(prev_from, cur_from - Duration::days(1))?;
    let labels = [
        ("vocab", "Từ vựng"),
        ("kanji", "Kanji"),
        ("grammar", "Ngữ pháp"),
        ("reading", "Cách đọc"),
        ("retention", "Ghi nhớ"),
    ];
    let mut out: Vec<SkillScore> = labels
        .iter()
        .zip(t)
        .map(|((k, l), w)| score(k, l, w[0], w[1]))
        .collect();
    // Lượt tự chấm (thẻ lật) của ba loại mục trong cửa sổ hiện tại, để «0/20» không bị hiểu là công
    // sức học chưa được ghi nhận. Không cộng vào điểm năng lực.
    for a in rows
        .iter()
        .filter(|a| a.answered_at >= cur_start && !is_checked_exercise(&a.exercise_type))
    {
        let axis = match kinds.get(&a.item_id).map(String::as_str) {
            Some(KIND_WORD) => T_VOCAB,
            Some(KIND_KANJI) => T_KANJI,
            Some(KIND_GRAMMAR) => T_GRAMMAR,
            _ => continue,
        };
        out[axis].self_rated += 1;
    }
    out.push(score("comprehension", "Đọc hiểu", comp_cur, comp_prev));
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Phần mở đầu: số liệu theo kỳ

/// Số mục theo loại.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct ByKind {
    pub words: i64,
    pub kanji: i64,
    pub grammar: i64,
    pub total: i64,
}

impl ByKind {
    fn from_ids(ids: impl IntoIterator<Item = i64>, kinds: &HashMap<i64, String>) -> Self {
        let mut out = ByKind::default();
        for id in ids {
            match kinds.get(&id).map(String::as_str) {
                Some(KIND_WORD) => out.words += 1,
                Some(KIND_KANJI) => out.kanji += 1,
                Some(KIND_GRAMMAR) => out.grammar += 1,
                _ => continue,
            }
            out.total += 1;
        }
        out
    }
}

/// Một điểm của đường tích luỹ: nhãn («start», giờ `HH:00` hoặc ngày `YYYY-MM-DD`) và số kiến thức
/// ghi nhớ ổn định lúc đó. Điểm đầu tiên luôn là số lúc bắt đầu kỳ (nhãn `start`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SeriesPoint {
    pub label: String,
    pub value: i64,
}

/// Số liệu của một kỳ cho phần mở đầu.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HeroPeriod {
    pub key: String,
    pub label: String,
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// Số kiến thức ghi nhớ ổn định lúc này và lúc bắt đầu kỳ.
    pub stable_now: i64,
    pub stable_start: i64,
    /// Mục mới thành ghi nhớ ổn định trong kỳ, theo loại.
    pub stabilised: ByKind,
    /// Mục được học lần đầu trong kỳ (lượt trả lời đầu tiên nằm trong kỳ), theo loại. Khác
    /// `stabilised`: mục mới học hôm nay chưa thể ổn định ngay, nên giao diện hiện cả hai con số để
    /// “+0 ổn định” không bị hiểu là “hôm nay chưa học được gì”.
    pub started: ByKind,
    /// Chữ Hán học lần đầu trong kỳ (tối đa [`STARTED_KANJI_MAX`] chữ), để màn tổng kết ngày nêu rõ
    /// chữ nào đã tiếp cận.
    pub started_kanji: Vec<String>,
    pub minutes: i64,
    pub days_studied: i64,
    /// Số ngày của kỳ tính từ ngày sếp bắt đầu dùng app (kỳ 7 ngày mà mới dùng 2 ngày thì là 2), để
    /// giao diện nói “học 2/2 ngày”, không nói “2/7 ngày” như một nhận xét về thói quen khi chưa đủ dữ liệu.
    pub span_days: i64,
    pub answers: i64,
    pub series: Vec<SeriesPoint>,
}

fn hero_period(
    conn: &Connection,
    idx: &SolidIndex,
    kinds: &HashMap<i64, String>,
    now: DateTime<Utc>,
    (key, label): (&str, &str),
    from: NaiveDate,
    to: NaiveDate,
) -> Result<HeroPeriod> {
    let start = planner::day_start_utc(from);
    let end = planner::day_start_utc(to + Duration::days(1)).min(now);
    let before = idx.solid_at(start);
    let after = idx.solid_at(end);
    let stabilised = ByKind::from_ids(after.difference(&before).copied(), kinds);
    let mut started_ids: Vec<(DateTime<Utc>, i64)> = memory::first_answer_by_item(conn)?
        .into_iter()
        .filter(|(_, at)| *at >= start && *at < end)
        .map(|(id, at)| (at, id))
        .collect();
    started_ids.sort_unstable();
    let started = ByKind::from_ids(started_ids.iter().map(|(_, id)| *id), kinds);
    let mut started_kanji = Vec::new();
    for (_, id) in started_ids
        .iter()
        .filter(|(_, id)| kinds.get(id).map(String::as_str) == Some(KIND_KANJI))
        .take(STARTED_KANJI_MAX)
    {
        if let Some(k) = content::item_key(conn, *id)? {
            started_kanji.push(k);
        }
    }
    let acts = time::activity_by_day(conn, from, to)?;
    let seconds: i64 = acts.values().map(|a| a.seconds()).sum();
    let mut series = vec![SeriesPoint {
        label: "start".into(),
        value: before.len() as i64,
    }];
    if from == to {
        // Hôm nay: cứ vài giờ một điểm, điểm cuối là «bây giờ».
        let mut h = TODAY_STEP_HOURS;
        while start + Duration::hours(h) < end {
            series.push(SeriesPoint {
                label: format!("{:02}:00", h),
                value: idx.solid_at(start + Duration::hours(h)).len() as i64,
            });
            h += TODAY_STEP_HOURS;
        }
        series.push(SeriesPoint {
            label: "now".into(),
            value: after.len() as i64,
        });
    } else {
        let mut d = from;
        while d <= to {
            let t = planner::day_start_utc(d + Duration::days(1)).min(now);
            series.push(SeriesPoint {
                label: d.format("%Y-%m-%d").to_string(),
                value: idx.solid_at(t).len() as i64,
            });
            d += Duration::days(1);
        }
    }
    let full = (to - from).num_days() + 1;
    let mut span_days = match memory::first_answer_at(conn)? {
        Some(first) => ((to - planner::local_day(first).max(from)).num_days() + 1).clamp(1, full),
        None => full,
    };
    // Kỳ nhiều ngày kết thúc ở hôm nay mà hôm nay chưa học: ngày chưa kết thúc, chưa tính vào mẫu số
    // («2/2 ngày», không phải «2/3 ngày»).
    let today_open = to == planner::local_day(now) && !acts.get(&to).is_some_and(|a| a.studied());
    if from < to && today_open && span_days > 1 {
        span_days -= 1;
    }
    Ok(HeroPeriod {
        key: key.into(),
        label: label.into(),
        from,
        to,
        stable_now: after.len() as i64,
        stable_start: before.len() as i64,
        stabilised,
        started,
        started_kanji,
        minutes: time::minutes_of(seconds),
        days_studied: acts.values().filter(|a| a.studied()).count() as i64,
        span_days,
        answers: acts.values().map(|a| a.answers).sum(),
        series,
    })
}

/// Ba kỳ cho phần mở đầu: Hôm nay, 7 ngày, 30 ngày.
pub fn hero(
    conn: &Connection,
    idx: &SolidIndex,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Vec<HeroPeriod>> {
    let kinds = content::item_kinds(conn)?;
    Ok(vec![
        hero_period(conn, idx, &kinds, now, ("today", "Hôm nay"), today, today)?,
        hero_period(
            conn,
            idx,
            &kinds,
            now,
            ("7d", "7 ngày"),
            today - Duration::days(6),
            today,
        )?,
        hero_period(
            conn,
            idx,
            &kinds,
            now,
            ("30d", "30 ngày"),
            today - Duration::days(29),
            today,
        )?,
    ])
}

// ---------------------------------------------------------------------------------------------
// Bằng chứng «trước – sau»

/// Chữ hiển thị của một mục: chữ viết của từ, chữ kanji, mẫu ngữ pháp.
fn item_text(conn: &Connection, id: i64, kind: &str) -> Result<String> {
    let key = content::item_key(conn, id)?.unwrap_or_default();
    Ok(match kind {
        KIND_WORD => content::split_word_key(&key).0,
        KIND_GRAMMAR => content::grammar::display_pattern_of(conn, id, &key)?,
        _ => key,
    })
}

/// Một mục từng trả lời sai mà nay đã nhớ đúng, lấy từ nhật ký.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProofItem {
    pub item_id: i64,
    pub kind: String,
    pub text: String,
    /// Ngày của lượt sai gần nhất trước khi sửa được.
    pub wrong_day: NaiveDate,
    /// Ngày của lượt đúng thứ [`FIXED_AFTER_CORRECT`] liền sau đó (lúc coi là đã sửa được).
    pub fixed_day: NaiveDate,
    /// Số lượt đúng liền từ lượt sai đó tới nay.
    pub correct_since: i64,
    /// Số lượt sai của mục trong cửa sổ.
    pub wrong_total: i64,
    /// Lịch ôn hiện giãn bao nhiêu ngày (nhỏ nhất trong các thẻ kỹ năng chính).
    pub interval_days: i64,
    /// Mục đã ghi nhớ ổn định theo tiêu chí của app.
    pub stable: bool,
}

/// Cặp «trước – sau» từ nhật ký của [`PROOF_WINDOW_DAYS`] ngày gần nhất: mục có lượt sai, rồi trả lời
/// đúng liền ít nhất [`FIXED_AFTER_CORRECT`] lượt và lượt cuối cùng vẫn đúng. Mới sửa được trước.
pub fn proof(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<Vec<ProofItem>> {
    let kinds = content::item_kinds(conn)?;
    let hidden = planner::excluded_items(conn)?;
    let from = planner::day_start_utc(today - Duration::days(PROOF_WINDOW_DAYS - 1));
    let mut by_item: BTreeMap<i64, Vec<(DateTime<Utc>, bool)>> = BTreeMap::new();
    for a in memory::answers_between(conn, from, now + Duration::seconds(1))? {
        if kinds.contains_key(&a.item_id) && !hidden.contains(&a.item_id) {
            by_item
                .entry(a.item_id)
                .or_default()
                .push((a.answered_at, a.rating >= 3));
        }
    }
    let solid = goal::solid_items(conn)?;
    let mut found: Vec<(NaiveDate, i64, ProofItem)> = Vec::new();
    for (id, log) in by_item {
        let Some(last_wrong) = log.iter().rposition(|(_, ok)| !ok) else {
            continue;
        };
        let after = &log[last_wrong + 1..];
        if (after.len() as i64) < FIXED_AFTER_CORRECT {
            continue;
        }
        let kind = kinds.get(&id).cloned().unwrap_or_default();
        let mut interval: Option<i64> = None;
        for skill in goal::main_skills(&kind) {
            let days = memory::card_of(conn, id, *skill)?
                .map(|c| c.scheduled_days)
                .unwrap_or(0);
            interval = Some(interval.map_or(days, |m: i64| m.min(days)));
        }
        let fixed_at = after[FIXED_AFTER_CORRECT as usize - 1].0;
        let item = ProofItem {
            item_id: id,
            text: item_text(conn, id, &kind)?,
            kind,
            wrong_day: planner::local_day(log[last_wrong].0),
            fixed_day: planner::local_day(fixed_at),
            correct_since: after.len() as i64,
            wrong_total: log.iter().filter(|(_, ok)| !ok).count() as i64,
            interval_days: interval.unwrap_or(0),
            stable: solid.contains(&id),
        };
        found.push((item.fixed_day, item.correct_since, item));
    }
    found.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then(b.1.cmp(&a.1))
            .then(a.2.item_id.cmp(&b.2.item_id))
    });
    Ok(found.into_iter().take(PROOF_MAX).map(|f| f.2).collect())
}

// ---------------------------------------------------------------------------------------------
// Ba bước đầu tiên của người mới

/// Việc đã làm được của người mới (cho danh sách ba bước).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct FirstSteps {
    pub goal_set: bool,
    /// Đã hoàn thành một buổi học (buổi 5 phút xong, hoặc một ngày ôn xong thẻ đến hạn).
    pub first_session: bool,
    /// Đã có một bằng chứng tiến bộ thật: một mục ghi nhớ ổn định hoặc một cặp «trước – sau».
    pub first_proof: bool,
}

pub fn first_steps(conn: &Connection, stable_now: i64, proof_len: usize) -> Result<FirstSteps> {
    let day_done = rhythm::marks(conn)?.values().any(|m| m.counts());
    Ok(FirstSteps {
        goal_set: goal::current_goal(conn)?.is_some(),
        first_session: super::sessions_completed(conn)? > 0 || day_done,
        first_proof: stable_now > 0 || proof_len > 0,
    })
}

// ---------------------------------------------------------------------------------------------
// Chi tiết một ngày

/// Một mục nêu làm ví dụ trong chi tiết ngày.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SampleItem {
    pub item_id: i64,
    pub kind: String,
    pub text: String,
    /// Đã có lượt sai trong ngày.
    pub missed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DayReading {
    pub attempts: i64,
    pub correct: i64,
    pub total: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DayAchievement {
    pub title: String,
    pub detail: String,
}

/// Điều sếp đã làm trong một ngày.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DayDetail {
    pub day: NaiveDate,
    /// Có học (bất kỳ lượt nào).
    pub studied: bool,
    /// Mức hoạt động 0–3.
    pub activity: u8,
    /// Ngày nghỉ của tuần (chuỗi vẫn giữ).
    pub rest: bool,
    pub minutes: i64,
    pub answers: i64,
    /// Số lượt nhớ được («Được», «Dễ» hay đúng).
    pub correct: i64,
    /// Mục học lần đầu trong ngày, theo loại.
    pub learned: ByKind,
    /// Mục ôn lại trong ngày (đã học trước ngày đó), theo loại.
    pub reviewed: ByKind,
    /// Mục thành ghi nhớ ổn định trong ngày, theo loại.
    pub stabilised: ByKind,
    pub learned_items: Vec<SampleItem>,
    pub reviewed_items: Vec<SampleItem>,
    pub sessions: i64,
    pub reading: DayReading,
    pub achievements: Vec<DayAchievement>,
}

/// Chi tiết của ngày `day` (không sau `today`). Ngày không học thì mọi số là 0 và `studied` là sai.
pub fn day_detail(
    conn: &Connection,
    idx: &SolidIndex,
    now: DateTime<Utc>,
    day: NaiveDate,
    today: NaiveDate,
) -> Result<DayDetail> {
    let start = planner::day_start_utc(day);
    let end = planner::day_start_utc(day + Duration::days(1));
    let kinds = content::item_kinds(conn)?;
    let first = memory::first_answer_by_item(conn)?;
    let answers = memory::answers_between(conn, start, end)?;

    let learned_ids: HashSet<i64> = first
        .iter()
        .filter(|(id, t)| **t >= start && **t < end && kinds.contains_key(id))
        .map(|(id, _)| *id)
        .collect();
    let mut missed: HashSet<i64> = HashSet::new();
    let mut seen: Vec<i64> = Vec::new();
    for a in &answers {
        if !kinds.contains_key(&a.item_id) {
            continue;
        }
        if !seen.contains(&a.item_id) {
            seen.push(a.item_id);
        }
        if a.rating < 3 {
            missed.insert(a.item_id);
        }
    }
    let reviewed_ids: Vec<i64> = seen
        .iter()
        .copied()
        .filter(|id| !learned_ids.contains(id))
        .collect();

    let sample = |ids: &[i64]| -> Result<Vec<SampleItem>> {
        // Mục từng sai trước: đó là chỗ sếp đã nỗ lực nhiều nhất.
        let mut ids = ids.to_vec();
        ids.sort_by_key(|id| !missed.contains(id));
        let mut out = Vec::new();
        for id in ids.into_iter().take(DAY_SAMPLE) {
            let kind = kinds.get(&id).cloned().unwrap_or_default();
            out.push(SampleItem {
                item_id: id,
                text: item_text(conn, id, &kind)?,
                kind,
                missed: missed.contains(&id),
            });
        }
        Ok(out)
    };
    let mut learned_sorted: Vec<i64> = learned_ids.iter().copied().collect();
    learned_sorted.sort_by_key(|id| first.get(id).copied());
    let cal = rhythm::calendar(conn, day, today.max(day))?
        .into_iter()
        .next();
    let act = time::activity_by_day(conn, day, day)?
        .get(&day)
        .copied()
        .unwrap_or_default();
    let r = reading::tally_between_days(conn, day, day)?;
    let achievements = super::achievement::list(conn)?
        .into_iter()
        .filter(|a| a.local_day == day.format("%Y-%m-%d").to_string())
        .map(|a| DayAchievement {
            title: a.title,
            detail: a.detail,
        })
        .collect();
    let gained = idx.solid_at(end.min(now));
    let stabilised = ByKind::from_ids(gained.difference(&idx.solid_at(start)).copied(), &kinds);
    Ok(DayDetail {
        day,
        studied: act.studied(),
        activity: cal.as_ref().map_or(0, |c| c.activity),
        rest: cal.as_ref().is_some_and(|c| c.rest),
        minutes: time::minutes_of(act.seconds()),
        answers: act.answers,
        correct: answers.iter().filter(|a| a.rating >= 3).count() as i64,
        learned: ByKind::from_ids(learned_ids.iter().copied(), &kinds),
        reviewed: ByKind::from_ids(reviewed_ids.iter().copied(), &kinds),
        stabilised,
        learned_items: sample(&learned_sorted)?,
        reviewed_items: sample(&reviewed_ids)?,
        sessions: sessions_on(conn, day)?,
        reading: DayReading {
            attempts: r.attempts,
            correct: r.correct,
            total: r.total,
        },
        achievements,
    })
}

/// Số buổi học hoàn thành bắt đầu trong ngày `day`.
fn sessions_on(conn: &Connection, day: NaiveDate) -> Result<i64> {
    super::completed_sessions_on(conn, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skill_below_the_minimum_sample_has_no_number() {
        let few = Tally {
            total: SKILL_MIN_ANSWERS - 1,
            correct: SKILL_MIN_ANSWERS - 1,
        };
        let s = score("vocab", "Từ vựng", few, Tally::default());
        assert_eq!(s.value, None);
        assert_eq!(s.prev, None);
        assert!(!s.enough);
        assert_eq!(s.answers, SKILL_MIN_ANSWERS - 1);
    }

    #[test]
    fn a_skill_with_enough_answers_has_a_ratio_and_its_own_previous_window() {
        let cur = Tally {
            total: 40,
            correct: 30,
        };
        let prev = Tally {
            total: 25,
            correct: 10,
        };
        let s = score("kanji", "Kanji", cur, prev);
        assert_eq!(s.value, Some(0.75));
        assert_eq!(s.prev, Some(0.4));
        assert!(s.enough);
        // Cửa sổ trước thiếu mẫu thì không có `prev`, dù cửa sổ này đủ.
        let s = score(
            "kanji",
            "Kanji",
            cur,
            Tally {
                total: 3,
                correct: 3,
            },
        );
        assert_eq!(s.value, Some(0.75));
        assert_eq!(s.prev, None);
    }

    fn row(
        item: i64,
        skill: &str,
        state: &str,
        rating: i64,
        ex: &str,
        at: DateTime<Utc>,
    ) -> memory::AnswerRow {
        memory::AnswerRow {
            log_id: 1,
            card_id: 1,
            item_id: item,
            skill: skill.into(),
            state_before: state.into(),
            rating,
            exercise_type: ex.into(),
            response_ms: 3000,
            answered_at: at,
            session_id: None,
            hints_used: 0,
            gave_up: false,
        }
    }

    #[test]
    fn self_graded_flips_count_only_toward_retention() {
        let cur_start = "2026-12-01T00:00:00Z".parse::<DateTime<Utc>>().unwrap();
        let now = cur_start + Duration::days(3);
        let kinds: HashMap<i64, String> = [
            (1, KIND_WORD.to_string()),
            (2, KIND_KANJI.to_string()),
            (3, KIND_GRAMMAR.to_string()),
        ]
        .into();
        let mut rows = Vec::new();
        // Thẻ lật (tự chấm), ở giai đoạn ôn: chỉ vào Ghi nhớ.
        for _ in 0..4 {
            rows.push(row(1, "meaning", "review", 3, "flip", now));
            rows.push(row(2, "kanji", "review", 1, "flip", now));
            rows.push(row(1, "reading", "review", 3, "flip", now));
        }
        // Bài có chấm: vào trục loại mục (và Cách đọc khi là thẻ đọc), và Ghi nhớ nếu đang ôn.
        rows.push(row(1, "meaning", "review", 3, "choice", now));
        rows.push(row(1, "meaning", "learning", 1, "choice", now));
        rows.push(row(1, "reading", "review", 3, "kana_input", now));
        rows.push(row(3, "usage", "review", 3, "cloze", now));
        rows.push(row(3, "usage", "review", 1, "ordering", now));
        rows.push(row(3, "usage", "learning", 3, "matching", now));
        // Lượt đầu của thẻ mới không tính ở đâu cả; cửa sổ trước đi vào cột [1].
        rows.push(row(1, "meaning", "new", 3, "choice", now));
        rows.push(row(
            2,
            "kanji",
            "review",
            3,
            "choice",
            cur_start - Duration::days(2),
        ));
        rows.push(row(
            2,
            "kanji",
            "review",
            3,
            "flip",
            cur_start - Duration::days(2),
        ));

        let t = tally_skills(&rows, &kinds, cur_start);
        // Từ vựng: choice đúng, choice sai (đang học), kana_input đúng = 3 lượt có chấm, 2 đúng.
        assert_eq!(
            t[T_VOCAB][0],
            Tally {
                total: 3,
                correct: 2
            }
        );
        // Kanji hiện tại: chỉ có thẻ lật nên 0 lượt; cửa sổ trước có một choice.
        assert_eq!(t[T_KANJI][0], Tally::default());
        assert_eq!(
            t[T_KANJI][1],
            Tally {
                total: 1,
                correct: 1
            }
        );
        // Ngữ pháp: cloze, ordering, matching.
        assert_eq!(
            t[T_GRAMMAR][0],
            Tally {
                total: 3,
                correct: 2
            }
        );
        // Cách đọc: chỉ kana_input (thẻ lật của kỹ năng đọc không tính).
        assert_eq!(
            t[T_READING][0],
            Tally {
                total: 1,
                correct: 1
            }
        );
        // Ghi nhớ: mọi lượt đang ôn, kể cả thẻ lật: 12 lật (8 đúng) + choice, kana_input, cloze
        // đúng + ordering sai = 16 lượt, 11 đúng.
        assert_eq!(
            t[T_RETENTION][0],
            Tally {
                total: 16,
                correct: 11
            }
        );
        assert_eq!(
            t[T_RETENTION][1],
            Tally {
                total: 2,
                correct: 2
            }
        );
    }

    #[test]
    fn only_flip_is_unchecked() {
        for ex in ["choice", "kana_input", "cloze", "ordering", "matching"] {
            assert!(is_checked_exercise(ex), "{ex}");
        }
        assert!(!is_checked_exercise("flip"));
        for ex in assessment::EXERCISE_TYPES {
            assert_eq!(is_checked_exercise(ex), *ex != "flip");
        }
    }
}
