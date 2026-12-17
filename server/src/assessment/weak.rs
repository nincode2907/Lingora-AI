//! «Mục cần củng cố» của một loạt lượt trả lời (một buổi học, một ngày): mục trả lời sai, phải xem đáp
//! án, hoặc chỉ đúng khi có gợi ý. App tự tính từ nhật ký trả lời, không gọi AI. Dùng cho màn tổng kết
//! buổi học, thẻ «Tiếp nối từ lần học trước» ở Hôm nay và số liệu gửi Lingora Coach.

use std::collections::HashMap;

use anyhow::Result;
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::Connection;
use serde::Serialize;

use crate::content;
use crate::memory::AnswerRow;

/// Vì sao mục cần củng cố, theo mức nặng giảm dần.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WeakReason {
    /// Trả lời sai (mức «Quên», không tính lượt xem đáp án).
    Wrong,
    /// Bấm «Xem đáp án».
    GaveUp,
    /// Trả lời đúng nhưng đã dùng gợi ý.
    Hinted,
}

/// Một mục cần củng cố kèm nhãn hiển thị.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WeakItem {
    pub item_id: i64,
    pub kind: String,
    pub text: String,
    pub reading: Option<String>,
    pub meaning: Option<String>,
    pub reason: WeakReason,
    /// Kỹ năng của thẻ gặp khó (`meaning`, `reading`, `recall`, `kanji`, `usage`).
    pub skill: String,
    /// Câu ngắn tiếng Việt: «Chưa nhớ nghĩa», «Đúng khi có gợi ý (cách đọc)»…
    pub note: String,
    /// Coach phân tích vì sao sai (lần sai gần nhất ở kỹ năng này), khi đã có.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cause: Option<String>,
}

fn skill_phrase(skill: &str) -> &'static str {
    match skill {
        "meaning" => "nghĩa",
        "reading" => "cách đọc",
        "recall" => "nhìn nghĩa nhớ từ",
        "kanji" => "chữ Hán",
        "usage" => "cách dùng trong câu",
        _ => "mục này",
    }
}

/// Câu ghi chú của một lý do và kỹ năng.
pub fn note_of(reason: WeakReason, skill: &str) -> String {
    let s = skill_phrase(skill);
    match reason {
        WeakReason::Wrong => format!("Chưa nhớ {s}"),
        WeakReason::GaveUp => format!("Đã xem đáp án ({s})"),
        WeakReason::Hinted => format!("Đúng khi có gợi ý ({s})"),
    }
}

/// Lý do của một lượt, `None` khi lượt đó tự trả lời đúng. Thẻ lật tự chấm «Khó» không tính: đó là
/// đánh giá của sếp, không phải dấu hiệu sai.
pub fn reason_of(a: &AnswerRow) -> Option<WeakReason> {
    if a.gave_up {
        Some(WeakReason::GaveUp)
    } else if a.rating <= 1 {
        Some(WeakReason::Wrong)
    } else if a.hints_used > 0 {
        Some(WeakReason::Hinted)
    } else {
        None
    }
}

/// Ghi chú của mục `item` trong các lượt `rows`. Sai đúng một lần thì nói «Sai 1 lần», chưa đủ để nói
/// «Chưa nhớ» (bấm nhầm hay lỡ tay cũng ra một lần sai); sau đó tự trả lời đúng thì nói thêm.
fn note_in(rows: &[AnswerRow], item: i64, skill: &str, reason: WeakReason) -> String {
    if reason != WeakReason::Wrong {
        return note_of(reason, skill);
    }
    let of_item: Vec<&AnswerRow> = rows.iter().filter(|a| a.item_id == item).collect();
    let missed =
        |a: &AnswerRow| matches!(reason_of(a), Some(WeakReason::Wrong | WeakReason::GaveUp));
    if of_item.iter().filter(|a| missed(a)).count() > 1 {
        return note_of(reason, skill);
    }
    let s = skill_phrase(skill);
    let after = of_item.iter().skip_while(|a| !missed(a)).skip(1);
    if after
        .into_iter()
        .any(|a| a.skill == skill && reason_of(a).is_none())
    {
        format!("Sai 1 lần ({s}), sau đó trả lời đúng")
    } else {
        format!("Sai 1 lần ({s})")
    }
}

/// (mục, kỹ năng, lý do nặng nhất) của các lượt, mục nặng trước, cùng mức thì theo thứ tự gặp.
/// Mỗi mục chỉ giữ kỹ năng có lý do nặng nhất.
pub fn tally(rows: &[AnswerRow]) -> Vec<(i64, String, WeakReason)> {
    let mut best: HashMap<i64, (usize, String, WeakReason)> = HashMap::new();
    for (i, a) in rows.iter().enumerate() {
        let Some(reason) = reason_of(a) else { continue };
        match best.get_mut(&a.item_id) {
            Some(cur) if reason < cur.2 => *cur = (cur.0, a.skill.clone(), reason),
            Some(_) => {}
            None => {
                best.insert(a.item_id, (i, a.skill.clone(), reason));
            }
        }
    }
    let mut out: Vec<(usize, i64, String, WeakReason)> = best
        .into_iter()
        .map(|(id, (i, skill, reason))| (i, id, skill, reason))
        .collect();
    out.sort_by(|a, b| a.3.cmp(&b.3).then(a.0.cmp(&b.0)));
    out.into_iter().map(|(_, id, s, r)| (id, s, r)).collect()
}

/// Tối đa `limit` mục cần củng cố của các lượt `rows`, kèm nhãn. Mục đã ẩn khỏi kho thì bỏ.
pub fn weak_items(conn: &Connection, rows: &[AnswerRow], limit: usize) -> Result<Vec<WeakItem>> {
    let mut out = Vec::new();
    for (id, skill, reason) in tally(rows) {
        if out.len() >= limit {
            break;
        }
        let Some(label) = content::item_label(conn, id)? else {
            continue;
        };
        out.push(WeakItem {
            item_id: id,
            kind: label.kind,
            text: label.text,
            reading: label.reading,
            meaning: label.meaning,
            reason,
            note: note_in(rows, id, &skill, reason),
            cause: match reason {
                WeakReason::Wrong => super::mistake::latest_cause(conn, id, &skill)?,
                _ => None,
            },
            skill,
        });
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Vòng đời của một lỗ hổng

/// Một lỗ hổng (một mục, một kỹ năng) đang ở đâu sau lần gặp khó gần nhất. Trả lời đúng một lần chưa
/// có nghĩa là đã khắc phục: đúng ngay sau khi xem đáp án có thể chỉ là nhớ đáp án vừa thấy.
///
/// Tính trên từng kỹ năng: đúng cách đọc không đóng lỗ hổng về nghĩa. Gặp khó lại (sai, xem đáp án,
/// đúng nhờ gợi ý) thì lỗ hổng mở lại. Ghi nhớ lâu và vận dụng là hai chiều khác nhau: dùng đúng trong
/// câu ngay sau khi được giảng chưa phải bằng chứng nhớ lâu, nên chỉ tính là vận dụng khi đã qua khoảng
/// nghỉ như mức «nhớ lâu».
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GapStage {
    /// Trả lời sai, chưa có lượt nào sau đó.
    Open,
    /// Đã xem đáp án (đã tiếp cận), chưa tự trả lời lại.
    Exposed,
    /// Trả lời đúng lại nhưng chưa qua khoảng nghỉ (cùng ngày, hoặc chưa đủ [`RETENTION_MIN_HOURS`]
    /// giờ), hoặc nhờ gợi ý, hoặc tự chấm «Khó»: có thể vẫn đang nhớ đáp án vừa xem.
    ShortTerm,
    /// Tự nhớ đúng, không gợi ý, ở ngày học sau và cách lần gặp khó ít nhất [`RETENTION_MIN_HOURS`] giờ.
    Retained,
    /// Như `Retained`, ở câu đặt mục trong ngữ cảnh (điền chỗ trống, sắp xếp câu, cách dùng).
    Applied,
}

impl GapStage {
    /// Lỗ hổng coi là đã khắc phục (lời Coach về nó hết hiệu lực, Coach thôi can thiệp).
    pub fn resolved(self) -> bool {
        self >= GapStage::Retained
    }

    pub fn label(self) -> &'static str {
        match self {
            GapStage::Open => "Chưa nhớ",
            GapStage::Exposed => "Đã xem đáp án",
            GapStage::ShortTerm => "Đúng lại ngay sau đó, chưa chắc",
            GapStage::Retained => "Đã nhớ lại sau một khoảng nghỉ",
            GapStage::Applied => "Đã dùng đúng trong câu sau một khoảng nghỉ",
        }
    }
}

/// Loại bằng chứng của lượt đúng mạnh nhất kể từ lần gặp khó: chọn đúng trong các phương án (nhận diện)
/// khác với tự gõ, tự sắp xếp hay tự nhớ ra (chủ động nhớ lại). Không đánh đồng hai loại.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Evidence {
    Recognition,
    Recall,
}

impl Evidence {
    fn of(a: &AnswerRow) -> Evidence {
        Evidence::of_exercise(&a.exercise_type)
    }

    /// Loại bằng chứng của một dạng bài. Knowledge Radar dùng cùng cách phân loại này cho câu thăm dò
    /// (chọn đáp án) và lượt làm thử.
    pub fn of_exercise(exercise_type: &str) -> Evidence {
        match exercise_type {
            "choice" | "matching" => Evidence::Recognition,
            _ => Evidence::Recall,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Evidence::Recognition => "nhận diện trong các phương án",
            Evidence::Recall => "tự nhớ ra",
        }
    }
}

/// Giai đoạn của lỗ hổng kèm loại bằng chứng mạnh nhất từ lần gặp khó gần nhất.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Gap {
    pub stage: GapStage,
    pub evidence: Option<Evidence>,
}

/// Khoảng nghỉ thực tế tối thiểu (giờ) giữa lần gặp khó và lượt đúng để tính là nhớ lâu. Chỉ đổi ngày
/// thì chưa đủ: 23:59 sai và 00:01 đúng là hai ngày học nhưng cách nhau hai phút. 8 giờ bao được một
/// đêm ngủ (học tối, ôn sáng hôm sau). Đây là luật kỹ thuật khởi đầu để tách “vừa xem đáp án” khỏi
/// “tự nhớ lại”, không phải mốc khoa học xác nhận trí nhớ dài hạn; lịch ôn FSRS vẫn tiếp tục kiểm.
pub const RETENTION_MIN_HOURS: i64 = 8;

/// Dạng bài đặt mục trong ngữ cảnh câu.
const CONTEXT_EXERCISES: [&str; 2] = ["cloze", "ordering"];

fn in_context(a: &AnswerRow) -> bool {
    a.skill == "usage" || CONTEXT_EXERCISES.contains(&a.exercise_type.as_str())
}

/// Giai đoạn của một lỗ hổng từ các lượt của đúng một mục và một kỹ năng, theo thứ tự thời gian.
/// `day` đổi thời điểm thành ngày học địa phương. `None` khi trong các lượt không có lần gặp khó nào
/// (không có lỗ hổng).
pub fn gap_stage(
    rows: &[&AnswerRow],
    day: impl Fn(DateTime<Utc>) -> NaiveDate,
) -> Option<GapStage> {
    gap_of(rows, day).map(|g| g.stage)
}

/// Như [`gap_stage`], kèm loại bằng chứng.
pub fn gap_of(rows: &[&AnswerRow], day: impl Fn(DateTime<Utc>) -> NaiveDate) -> Option<Gap> {
    let mut gap: Option<Gap> = None;
    let mut last_trouble: Option<DateTime<Utc>> = None;
    for a in rows {
        let stage = match reason_of(a) {
            Some(WeakReason::Wrong) => GapStage::Open,
            Some(WeakReason::GaveUp) => GapStage::Exposed,
            // Đúng nhờ gợi ý: chưa tự nhớ, cũng là một lần gặp khó.
            Some(WeakReason::Hinted) => GapStage::ShortTerm,
            None => {
                let (Some(cur), Some(t)) = (gap, last_trouble) else {
                    continue;
                };
                let rested = day(a.answered_at) > day(t)
                    && a.answered_at - t >= chrono::Duration::hours(RETENTION_MIN_HOURS);
                // «Khó» tự chấm ở thẻ lật: nhớ được nhưng chưa chắc.
                let sure = a.rating >= 3;
                let stage = if rested && sure {
                    if in_context(a) {
                        GapStage::Applied
                    } else {
                        cur.stage.max(GapStage::Retained)
                    }
                } else {
                    cur.stage.max(GapStage::ShortTerm)
                };
                let ev = Evidence::of(a);
                gap = Some(Gap {
                    stage,
                    evidence: Some(cur.evidence.map_or(ev, |e| e.max(ev))),
                });
                continue;
            }
        };
        gap = Some(Gap {
            stage,
            evidence: None,
        });
        last_trouble = Some(a.answered_at);
    }
    gap
}

/// Trạng thái xử lý của một lỗ hổng theo thời gian, khác với giai đoạn: hết thời hạn can thiệp không có
/// nghĩa là đã khắc phục. Không học thêm thì lỗ hổng “chưa kiểm chứng”, không phải “đã xong”.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GapStatus {
    /// Gặp khó gần đây, chưa tự nhớ lại sau khoảng nghỉ: đang xử lý.
    Active,
    /// Gặp khó đã lâu (quá thời hạn can thiệp) mà chưa có bằng chứng nhớ lại: tạm dừng can thiệp, chưa
    /// kiểm chứng.
    Unverified,
    /// Đã từng nhớ lại sau khoảng nghỉ rồi lại gặp khó: mở lại.
    Reopened,
    /// Tự nhớ đúng sau khoảng nghỉ: đã củng cố.
    Consolidated,
    /// Dùng đúng trong câu sau khoảng nghỉ: có bằng chứng vận dụng.
    Applied,
}

impl GapStatus {
    pub fn resolved(self) -> bool {
        matches!(self, GapStatus::Consolidated | GapStatus::Applied)
    }

    pub fn label(self) -> &'static str {
        match self {
            GapStatus::Active => "Đang xử lý",
            GapStatus::Unverified => "Chưa kiểm chứng, tạm dừng can thiệp",
            GapStatus::Reopened => "Mở lại",
            GapStatus::Consolidated => "Đã củng cố",
            GapStatus::Applied => "Có bằng chứng vận dụng",
        }
    }
}

/// Trạng thái của một lỗ hổng (một mục, một kỹ năng) từ các lượt theo thứ tự thời gian. `active_days`:
/// thời hạn can thiệp tính từ lần gặp khó gần nhất. `None` khi không có lần gặp khó nào.
pub fn gap_status_of(
    rows: &[&AnswerRow],
    day: impl Fn(DateTime<Utc>) -> NaiveDate,
    now: DateTime<Utc>,
    active_days: i64,
) -> Option<GapStatus> {
    let mut reopened = false;
    let mut last_trouble = None;
    for (i, a) in rows.iter().enumerate() {
        if reason_of(a).is_some() {
            // Gặp khó lại sau khi đã củng cố: mở lại.
            if gap_of(&rows[..i], &day).is_some_and(|g| g.stage.resolved()) {
                reopened = true;
            }
            last_trouble = Some(a.answered_at);
        }
    }
    let gap = gap_of(rows, &day)?;
    Some(match gap.stage {
        GapStage::Applied => GapStatus::Applied,
        GapStage::Retained => GapStatus::Consolidated,
        _ if reopened => GapStatus::Reopened,
        _ if last_trouble.is_some_and(|t| now - t > chrono::Duration::days(active_days)) => {
            GapStatus::Unverified
        }
        _ => GapStatus::Active,
    })
}

/// Trạng thái lỗ hổng của từng mục trong `ids`, xét toàn bộ lịch sử trả lời của các mục đó: thiếu dữ
/// liệu không bao giờ là bằng chứng đã nhớ, nên lỗ hổng cũ bao lâu cũng vẫn “chưa kiểm chứng” cho tới
/// khi có lượt tự nhớ lại. Một mục lấy trạng thái chưa xong nếu có kỹ năng nào chưa xong.
pub fn gap_statuses(
    conn: &Connection,
    ids: &[i64],
    now: DateTime<Utc>,
    active_days: i64,
) -> Result<HashMap<i64, GapStatus>> {
    let mut out: HashMap<i64, GapStatus> = HashMap::new();
    if ids.is_empty() {
        return Ok(out);
    }
    let rows = crate::memory::answers_of_items(conn, ids)?;
    let mut by_card: HashMap<(i64, &str), Vec<&AnswerRow>> = HashMap::new();
    for a in rows.iter().filter(|a| a.answered_at <= now) {
        by_card
            .entry((a.item_id, a.skill.as_str()))
            .or_default()
            .push(a);
    }
    for ((item, _), list) in by_card {
        if let Some(st) = gap_status_of(&list, crate::planner::local_day, now, active_days) {
            out.entry(item)
                .and_modify(|s| {
                    if s.resolved() && !st.resolved() {
                        *s = st;
                    }
                })
                .or_insert(st);
        }
    }
    Ok(out)
}

/// Lỗ hổng chưa khắc phục theo từng (mục, kỹ năng) của các mục trong `ids`, xét toàn bộ lịch sử trả
/// lời tới `now`: giai đoạn còn dưới [`GapStage::Retained`]. Lingora Quick dùng để chọn câu củng cố.
pub fn open_gaps(
    conn: &Connection,
    ids: &[i64],
    now: DateTime<Utc>,
) -> Result<HashMap<(i64, String), GapStage>> {
    let mut out = HashMap::new();
    if ids.is_empty() {
        return Ok(out);
    }
    let rows = crate::memory::answers_of_items(conn, ids)?;
    let mut by_card: HashMap<(i64, &str), Vec<&AnswerRow>> = HashMap::new();
    for a in rows.iter().filter(|a| a.answered_at <= now) {
        by_card
            .entry((a.item_id, a.skill.as_str()))
            .or_default()
            .push(a);
    }
    for ((item, skill), list) in by_card {
        if let Some(stage) = gap_stage(&list, crate::planner::local_day).filter(|s| !s.resolved()) {
            out.insert((item, skill.to_string()), stage);
        }
    }
    Ok(out)
}

/// Giai đoạn lỗ hổng của từng mục trong `ids`, xét các lượt từ `from` tới `now`. Mỗi mục lấy giai
/// đoạn thấp nhất trong các kỹ năng từng gặp khó; mục không gặp khó trong khoảng đó thì không có mặt.
pub fn gap_stages(
    conn: &Connection,
    ids: &[i64],
    from: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Result<HashMap<i64, GapStage>> {
    let mut out = HashMap::new();
    if ids.is_empty() || now <= from {
        return Ok(out);
    }
    let rows = crate::memory::answers_between(conn, from, now + chrono::Duration::seconds(1))?;
    let mut by_card: HashMap<(i64, &str), Vec<&AnswerRow>> = HashMap::new();
    for a in rows.iter().filter(|a| ids.contains(&a.item_id)) {
        by_card
            .entry((a.item_id, a.skill.as_str()))
            .or_default()
            .push(a);
    }
    for ((item, _), list) in by_card {
        if let Some(stage) = gap_stage(&list, crate::planner::local_day) {
            out.entry(item)
                .and_modify(|s: &mut GapStage| *s = (*s).min(stage))
                .or_insert(stage);
        }
    }
    Ok(out)
}

/// Mục gặp khó lặp lại: sai hoặc phải xem đáp án ở ít nhất vài ngày học khác nhau, lỗ hổng chưa khắc
/// phục. Đây là lúc Coach can thiệp (giảng lại, đối chiếu) thay vì chỉ đổi lịch ôn.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Trouble {
    /// Số ngày học khác nhau có gặp khó.
    pub days: i64,
    /// Kỹ năng của lần gặp khó gần nhất.
    pub skill: String,
    pub stage: GapStage,
}

/// Các mục gặp khó (sai, xem đáp án) ở ít nhất `min_days` ngày học khác nhau trong `rows` (theo thứ
/// tự thời gian) mà lỗ hổng chưa khắc phục. Đúng nhờ gợi ý không tính là gặp khó ở đây.
pub fn repeat_troubles(
    rows: &[AnswerRow],
    day: impl Fn(DateTime<Utc>) -> NaiveDate,
    min_days: usize,
) -> HashMap<i64, Trouble> {
    let mut days: HashMap<i64, (std::collections::BTreeSet<NaiveDate>, String)> = HashMap::new();
    let mut by_card: HashMap<(i64, &str), Vec<&AnswerRow>> = HashMap::new();
    for a in rows {
        by_card
            .entry((a.item_id, a.skill.as_str()))
            .or_default()
            .push(a);
        if matches!(reason_of(a), Some(WeakReason::Wrong | WeakReason::GaveUp)) {
            let e = days.entry(a.item_id).or_default();
            e.0.insert(day(a.answered_at));
            e.1 = a.skill.clone();
        }
    }
    let mut stages: HashMap<i64, GapStage> = HashMap::new();
    for ((item, _), list) in &by_card {
        if let Some(st) = gap_stage(list, &day) {
            stages
                .entry(*item)
                .and_modify(|s| *s = (*s).min(st))
                .or_insert(st);
        }
    }
    days.into_iter()
        .filter(|(_, (d, _))| d.len() >= min_days)
        .filter_map(|(item, (d, skill))| {
            let stage = *stages.get(&item)?;
            (!stage.resolved()).then_some((
                item,
                Trouble {
                    days: d.len() as i64,
                    skill,
                    stage,
                },
            ))
        })
        .collect()
}

/// Mục gặp khó lặp lại có áp vào thẻ kỹ năng `skill` không: Coach chỉ can thiệp ở đúng thẻ của kỹ năng
/// đang yếu (yếu cách đọc thì thẻ “hiểu nghĩa” của cùng mục vẫn là câu ôn thường; trả lời đúng nghĩa
/// không giải quyết lỗ hổng về cách đọc).
pub fn trouble_on<'a>(
    troubles: &'a HashMap<i64, Trouble>,
    item_id: i64,
    skill: &str,
) -> Option<&'a Trouble> {
    troubles.get(&item_id).filter(|t| t.skill == skill)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coach_intervenes_only_on_the_card_of_the_weak_skill() {
        let mut troubles = HashMap::new();
        troubles.insert(
            7,
            Trouble {
                days: 2,
                skill: "reading".to_string(),
                stage: GapStage::Open,
            },
        );
        assert!(trouble_on(&troubles, 7, "reading").is_some());
        assert!(trouble_on(&troubles, 7, "meaning").is_none());
        assert!(trouble_on(&troubles, 8, "reading").is_none());
    }

    fn row(item: i64, skill: &str, rating: i64, hints: i64, gave_up: bool) -> AnswerRow {
        AnswerRow {
            log_id: 1,
            card_id: item,
            item_id: item,
            skill: skill.into(),
            state_before: "review".into(),
            rating,
            exercise_type: "choice".into(),
            response_ms: 3000,
            answered_at: DateTime::<Utc>::default(),
            session_id: None,
            hints_used: hints,
            gave_up,
        }
    }

    #[test]
    fn correct_unaided_answers_are_not_weak() {
        assert_eq!(reason_of(&row(1, "meaning", 3, 0, false)), None);
        // «Khó» tự chấm ở thẻ lật không phải câu sai.
        assert_eq!(reason_of(&row(1, "meaning", 2, 0, false)), None);
        assert!(tally(&[row(1, "meaning", 4, 0, false)]).is_empty());
    }

    #[test]
    fn wrong_outranks_reveal_and_hint_and_keeps_that_skill() {
        let rows = [
            row(1, "reading", 2, 1, false),
            row(2, "meaning", 1, 0, true),
            row(1, "meaning", 1, 0, false),
            row(3, "reading", 2, 2, false),
            row(1, "meaning", 3, 0, false),
        ];
        let t = tally(&rows);
        assert_eq!(
            t,
            vec![
                (1, "meaning".to_string(), WeakReason::Wrong),
                (2, "meaning".to_string(), WeakReason::GaveUp),
                (3, "reading".to_string(), WeakReason::Hinted),
            ]
        );
    }

    #[test]
    fn notes_name_the_skill() {
        assert_eq!(note_of(WeakReason::Wrong, "meaning"), "Chưa nhớ nghĩa");
        assert_eq!(
            note_of(WeakReason::Hinted, "reading"),
            "Đúng khi có gợi ý (cách đọc)"
        );
        assert_eq!(
            note_of(WeakReason::GaveUp, "usage"),
            "Đã xem đáp án (cách dùng trong câu)"
        );
    }
}

#[cfg(test)]
mod gap_tests {
    use super::*;
    use chrono::TimeZone;

    /// Lượt lúc `h` giờ của ngày `d` (tháng 12/2026), kiểu bài `ex`.
    fn at(
        d: u32,
        h: u32,
        skill: &str,
        ex: &str,
        rating: i64,
        hints: i64,
        gave_up: bool,
    ) -> AnswerRow {
        AnswerRow {
            log_id: 1,
            card_id: 1,
            item_id: 1,
            skill: skill.into(),
            state_before: "review".into(),
            rating,
            exercise_type: ex.into(),
            response_ms: 3000,
            answered_at: Utc.with_ymd_and_hms(2026, 12, d, h, 0, 0).unwrap(),
            session_id: None,
            hints_used: hints,
            gave_up,
        }
    }

    fn stage(rows: &[AnswerRow]) -> Option<GapStage> {
        let refs: Vec<&AnswerRow> = rows.iter().collect();
        gap_stage(&refs, |t| t.date_naive())
    }

    #[test]
    fn right_after_seeing_the_answer_is_not_yet_fixed() {
        // 以上: 07:00 sai nghĩa, 07:01 xem đáp án, 07:03 đúng.
        let mut rows = vec![at(10, 7, "meaning", "choice", 1, 0, false)];
        assert_eq!(stage(&rows), Some(GapStage::Open));
        rows.push(at(10, 7, "meaning", "choice", 1, 0, true));
        assert_eq!(stage(&rows), Some(GapStage::Exposed));
        rows.push(at(10, 8, "meaning", "choice", 3, 0, false));
        assert_eq!(stage(&rows), Some(GapStage::ShortTerm));
        assert!(!stage(&rows).unwrap().resolved());
        // Ngày sau tự nhớ đúng, không gợi ý: đã củng cố.
        rows.push(at(11, 7, "meaning", "choice", 3, 0, false));
        assert_eq!(stage(&rows), Some(GapStage::Retained));
        assert!(stage(&rows).unwrap().resolved());
        // Gặp trong câu mới và đúng: đã vận dụng.
        rows.push(at(12, 7, "meaning", "cloze", 3, 0, false));
        assert_eq!(stage(&rows), Some(GapStage::Applied));
        // Sai lại: lỗ hổng mở lại.
        rows.push(at(13, 7, "meaning", "choice", 1, 0, false));
        assert_eq!(stage(&rows), Some(GapStage::Open));
    }

    #[test]
    fn a_date_change_alone_is_not_retention() {
        // 23:00 sai, 00:30 hôm sau đúng: hai ngày học nhưng chưa qua một đêm.
        let rows = [
            at(10, 23, "meaning", "choice", 1, 0, false),
            at(11, 0, "meaning", "choice", 3, 0, false),
        ];
        assert_eq!(stage(&rows), Some(GapStage::ShortTerm));
        // Sáng hôm sau (8 giờ sau lần sai): đã nhớ lâu.
        let rows = [
            at(10, 23, "meaning", "choice", 1, 0, false),
            at(11, 7, "meaning", "choice", 3, 0, false),
        ];
        assert_eq!(stage(&rows), Some(GapStage::Retained));
    }

    #[test]
    fn quiet_days_are_unverified_not_resolved() {
        let status = |rows: &[AnswerRow], now_day: u32| {
            let r: Vec<&AnswerRow> = rows.iter().collect();
            let now = Utc.with_ymd_and_hms(2026, 12, now_day, 12, 0, 0).unwrap();
            gap_status_of(&r, |t| t.date_naive(), now, 14)
        };
        // Sai ngày 1, không học gì sau đó.
        let wrong = [at(1, 9, "meaning", "choice", 1, 0, false)];
        assert_eq!(status(&wrong, 5), Some(GapStatus::Active));
        assert_eq!(status(&wrong, 20), Some(GapStatus::Unverified));
        // Nghỉ rất lâu (hơn 90 ngày) cũng không tự thành đã củng cố.
        let r: Vec<&AnswerRow> = wrong.iter().collect();
        for days in [90, 91, 400] {
            let now = wrong[0].answered_at + chrono::Duration::days(days);
            assert_eq!(
                gap_status_of(&r, |t| t.date_naive(), now, 14),
                Some(GapStatus::Unverified),
                "{days} ngày"
            );
        }
        assert!(!GapStatus::Unverified.resolved());
        // Tự nhớ lại sau khoảng nghỉ: đã củng cố, dù đã lâu.
        let fixed = [
            at(1, 9, "meaning", "choice", 1, 0, false),
            at(2, 9, "meaning", "typing", 3, 0, false),
        ];
        assert_eq!(status(&fixed, 20), Some(GapStatus::Consolidated));
        // Củng cố rồi sai lại: mở lại.
        let again = [
            at(1, 9, "meaning", "choice", 1, 0, false),
            at(2, 9, "meaning", "typing", 3, 0, false),
            at(5, 9, "meaning", "typing", 1, 0, false),
        ];
        assert_eq!(status(&again, 6), Some(GapStatus::Reopened));
        // Dùng đúng trong câu sau khoảng nghỉ.
        let used = [
            at(1, 9, "usage", "choice", 1, 0, false),
            at(2, 9, "usage", "cloze", 3, 0, false),
        ];
        assert_eq!(status(&used, 3), Some(GapStatus::Applied));
    }

    #[test]
    fn applying_right_after_teaching_is_not_applied() {
        // Sai rồi điền đúng trong câu ngay trong buổi: chưa phải vận dụng.
        let rows = [
            at(10, 7, "usage", "choice", 1, 0, false),
            at(10, 8, "usage", "cloze", 3, 0, false),
        ];
        assert_eq!(stage(&rows), Some(GapStage::ShortTerm));
    }

    #[test]
    fn evidence_keeps_recognition_apart_from_recall() {
        let refs = |rows: &[AnswerRow]| -> Option<Gap> {
            let r: Vec<&AnswerRow> = rows.iter().collect();
            gap_of(&r, |t| t.date_naive())
        };
        let rows = [
            at(10, 7, "meaning", "choice", 1, 0, false),
            at(11, 7, "meaning", "choice", 3, 0, false),
        ];
        let g = refs(&rows).unwrap();
        assert_eq!(g.stage, GapStage::Retained);
        assert_eq!(g.evidence, Some(Evidence::Recognition));
        let rows = [
            at(10, 7, "reading", "kana_input", 1, 0, false),
            at(11, 7, "reading", "kana_input", 3, 0, false),
        ];
        assert_eq!(refs(&rows).unwrap().evidence, Some(Evidence::Recall));
        // Gặp khó lại thì bằng chứng cũ không còn.
        let rows = [
            at(10, 7, "reading", "kana_input", 1, 0, false),
            at(11, 7, "reading", "kana_input", 3, 0, false),
            at(12, 7, "reading", "kana_input", 1, 0, false),
        ];
        assert_eq!(refs(&rows).unwrap().evidence, None);
    }

    #[test]
    fn hints_and_self_rated_hard_do_not_consolidate() {
        let rows = [
            at(10, 7, "meaning", "choice", 1, 0, false),
            at(11, 7, "meaning", "choice", 3, 1, false),
        ];
        assert_eq!(stage(&rows), Some(GapStage::ShortTerm), "đúng nhờ gợi ý");
        let rows = [
            at(10, 7, "meaning", "flip", 1, 0, false),
            at(11, 7, "meaning", "flip", 2, 0, false),
        ];
        assert_eq!(stage(&rows), Some(GapStage::ShortTerm), "tự chấm “Khó”");
        // Gợi ý ở ngày sau là một lần gặp khó mới: phải tự nhớ ở ngày sau nữa.
        let rows = [
            at(10, 7, "meaning", "choice", 1, 0, false),
            at(11, 7, "meaning", "choice", 3, 1, false),
            at(11, 9, "meaning", "choice", 3, 0, false),
        ];
        assert_eq!(stage(&rows), Some(GapStage::ShortTerm));
    }

    #[test]
    fn repeated_trouble_needs_two_days_and_an_open_gap() {
        let mut r1 = vec![
            at(10, 7, "meaning", "choice", 1, 0, false),
            at(10, 8, "meaning", "choice", 1, 0, false),
        ];
        // Hai lần sai trong cùng một ngày: chưa phải lặp lại.
        assert!(repeat_troubles(&r1, |t| t.date_naive(), 2).is_empty());
        r1.push(at(12, 7, "meaning", "choice", 1, 0, true));
        let t = repeat_troubles(&r1, |t| t.date_naive(), 2);
        assert_eq!(t[&1].days, 2);
        assert_eq!(t[&1].stage, GapStage::Exposed);
        // Ngày sau tự nhớ đúng: đã củng cố, Coach không cần can thiệp nữa.
        r1.push(at(13, 7, "meaning", "choice", 3, 0, false));
        assert!(repeat_troubles(&r1, |t| t.date_naive(), 2).is_empty());
        // Chỉ đúng nhờ gợi ý ở hai ngày: không tính là sai lặp lại.
        let hinted = [
            at(10, 7, "meaning", "choice", 3, 1, false),
            at(11, 7, "meaning", "choice", 3, 1, false),
        ];
        assert!(repeat_troubles(&hinted, |t| t.date_naive(), 2).is_empty());
    }

    #[test]
    fn no_trouble_means_no_gap() {
        assert_eq!(stage(&[at(10, 7, "meaning", "choice", 3, 0, false)]), None);
        assert_eq!(stage(&[]), None);
    }
}
