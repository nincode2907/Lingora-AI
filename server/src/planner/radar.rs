//! Knowledge Radar MVP: nhận ra kiến thức sếp đã có mà app chưa dạy (học ở ngoài, học cùng bạn), kiểm
//! chứng nhẹ rồi để lộ trình tự rút phần học lại. Toàn bộ bằng code và dữ liệu đã lưu, không gọi AI.
//!
//! Giai đoạn của một mục ([`Stage`]) tách bạch: mới mở bài giảng, đã tiếp cận (có lượt làm thử hay
//! câu thăm dò), đã tự nhớ được (đúng ở dạng tự nhớ sau một khoảng nghỉ thật), đang học, biết từ
//! trước, thành thạo. Chỉ «biết từ trước» và «thành thạo» làm lộ trình bỏ phần học mới; mở bài hay
//! làm thử không bao giờ đủ.
//!
//! Nguồn bằng chứng (chỉ cho mục chưa có trạng thái), cùng luật với bộ tính lỗ hổng
//! (`assessment::weak`): lượt có gợi ý không tính là đúng, chọn trong phương án (nhận diện) khác tự
//! gõ hay tự sắp xếp (tự nhớ), và hai lần đúng chỉ tính là hai khi cách nhau ít nhất
//! `weak::RETENTION_MIN_HOURS` giờ thật (đổi ngày lúc nửa đêm không đủ):
//! - câu thăm dò (`probe` với `purpose = explore`): mỗi buổi «Ôn tập» xen khoảng [`EXPLORE_SHARE`] số
//!   thẻ (1–[`MAX_EXPLORE_PER_SESSION`] câu), sai không tính là lỗi;
//! - lượt làm thử ở trang mẫu ngữ pháp (`assessment::practice`): một ngày tính là đúng khi lượt đầu
//!   của ít nhất [`PRACTICE_MIN_EXERCISES`] bài khác nhau đều đúng, tính là sai khi có lượt đầu sai;
//! - lời kể của sếp qua Chat với Coach (`radar_claim`): chỉ đẩy mục lên đầu hàng thăm dò, không bao
//!   giờ tự thành bằng chứng.
//!
//! Xác nhận ([`enough`]): kể từ lần sai gần nhất, mục đúng ở ít nhất [`CONFIRM_OCCASIONS`] lần cách
//! nhau thật nếu có bằng chứng tự nhớ, [`CONFIRM_OCCASIONS_RECOGNITION`] lần nếu chỉ có bằng chứng
//! nhận diện (chọn đáp án có thể là đoán), trong đó có ít nhất một câu thăm dò (hỏi ngoài bối cảnh
//! bài học; làm thử ngay sau khi đọc bài giảng là đang học trong app, chưa phải bằng chứng đã biết từ
//! trước). Đủ thì mục thành «biết từ trước» (`profile::mark_known`): lộ trình bỏ phần học mới của
//! mục, ngày dự kiến tự tính lại, và câu dò «đã biết» hỏi lại mục sau
//! [`super::probe::PROBE_AGAIN_AFTER_DAYS`] ngày. Xác nhận theo từng mục, không bao giờ theo cả Unit
//! hay cả cấp. Không tạo thẻ, không ghi lịch sử ôn giả.
//!
//! Mở lại: mục Radar đã xác nhận mà sai mới (câu dò sai, làm thử sai) thì về lịch học như mục «đã
//! biết» dò sai (`probe::reopen_item`) và `radar_confirm.reopened_at` được ghi ([`after_error`]).
//!
//! Thông báo của Coach chỉ hiện khi đủ căn cứ (xem [`notice`]); chỉ nói lộ trình ngắn lại khi bộ tính
//! lộ trình (simulator) tính ra chênh lệch thật ngay lúc xác nhận. Lời do code soạn theo văn mẫu,
//! không khẳng định sếp học ở đâu khi app không biết.
//!
//! Bảng: `radar_claim`, `radar_confirm`, `radar_notice`, `lesson_open` (migration 0018).

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::json;

use super::{day_start_utc, local_day, probe, roadmap, units};
use crate::assessment::practice;
use crate::assessment::weak::{self, Evidence as EvidenceKind};
use crate::content::{self, KIND_GRAMMAR, KIND_KANJI};
use crate::db;
use crate::profile::{self, goal, ItemState};

/// Tỉ lệ câu thăm dò trong một buổi: đề xuất thử nghiệm ban đầu, không phải ngưỡng đã được nghiên cứu.
pub const EXPLORE_SHARE: f64 = 0.05;
/// Số câu thăm dò tối đa mỗi buổi.
pub const MAX_EXPLORE_PER_SESSION: usize = 2;
/// Số lần đúng cách nhau thật để xác nhận một mục khi có bằng chứng tự nhớ.
pub const CONFIRM_OCCASIONS: usize = 2;
/// Số lần đúng cách nhau thật khi chỉ có bằng chứng nhận diện (đoán đúng hai câu bốn phương án liền
/// còn khoảng 6%, ba câu khoảng 1,6%).
pub const CONFIRM_OCCASIONS_RECOGNITION: usize = 3;
/// Số bài khác nhau làm đúng ngay lượt đầu trong một ngày để lượt làm thử tính là bằng chứng.
pub const PRACTICE_MIN_EXERCISES: usize = 2;
/// Mục thăm dò sai thì chừng này ngày sau mới thăm dò lại.
pub const RETRY_AFTER_WRONG_DAYS: i64 = 30;
/// Cửa sổ tính tín hiệu «tiến bộ ngoài dự kiến».
pub const SIGNAL_WINDOW_DAYS: i64 = 14;
/// Số câu thăm dò tối thiểu trong cửa sổ để nói về tín hiệu.
pub const SIGNAL_MIN_PROBES: usize = 4;
/// Tỉ lệ đúng tối thiểu của câu thăm dò (đoán bừa bốn phương án chỉ khoảng 25%).
pub const SIGNAL_MIN_RATE: f64 = 0.7;
/// Số mục mới xác nhận (chưa báo) đủ để Coach báo dù chưa có tín hiệu thăm dò.
pub const NOTICE_MIN_CONFIRMED: usize = 3;
/// Bỏ qua chừng này ngày mục mới sắp học (suất mỗi ngày × số ngày): mục sắp dạy thì thăm dò ít lợi.
pub const SKIP_NEXT_DAYS: i64 = 2;

/// Số câu thăm dò cho một buổi có `cards` thẻ.
pub fn explore_count(cards: usize) -> usize {
    if cards == 0 {
        return 0;
    }
    ((cards as f64 * EXPLORE_SHARE).round() as usize).clamp(1, MAX_EXPLORE_PER_SESSION)
}

/// Một bằng chứng về một mục.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Evidence {
    pub at: DateTime<Utc>,
    pub day: NaiveDate,
    /// `probe` (câu thăm dò) hoặc `practice` (làm thử, gộp theo ngày).
    pub source: &'static str,
    /// Nhận diện (chọn trong phương án) hay tự nhớ (gõ, sắp xếp), như `assessment::weak`.
    pub kind: EvidenceKind,
    /// Kỹ năng được hỏi: `meaning` (nghĩa của từ), `kanji`, `usage` (cách dùng mẫu).
    pub skill: &'static str,
    /// Đúng nhờ gợi ý: không tính là đúng (nhưng cũng không là sai).
    pub hinted: bool,
    pub correct: bool,
}

fn skill_of_kind(kind: &str) -> &'static str {
    match kind {
        KIND_GRAMMAR => "usage",
        KIND_KANJI => "kanji",
        _ => "meaning",
    }
}

/// Lượt đầu của một bài trong ngày: dạng bài, đúng, lúc làm.
type FirstAttempt = (String, bool, DateTime<Utc>);

/// Bằng chứng của một mục, theo thời gian. Câu thăm dò là câu chọn đáp án (nhận diện), gợi ý trong
/// đề hiện sẵn cho mọi câu nên không tính là «dùng gợi ý». Làm thử: lượt đầu của từng bài trong ngày.
pub fn evidence_of(conn: &Connection, item: i64) -> Result<Vec<Evidence>> {
    let skill = skill_of_kind(&content::item_kind(conn, item)?.unwrap_or_default());
    let mut out = Vec::new();
    for (it, correct, at, day) in probe::explore_results_of(conn, item)? {
        debug_assert_eq!(it, item);
        let day = NaiveDate::parse_from_str(&day, "%Y-%m-%d").unwrap_or_else(|_| local_day(at));
        out.push(Evidence {
            at,
            day,
            source: "probe",
            kind: EvidenceKind::of_exercise("choice"),
            skill,
            hinted: false,
            correct,
        });
    }
    // Làm thử: lượt đầu của từng bài trong ngày (bài, dạng, đúng, lúc làm).
    let mut by_day: HashMap<NaiveDate, HashMap<i64, FirstAttempt>> = HashMap::new();
    for (exercise, kind, correct, at) in practice::attempts(conn, item)? {
        by_day
            .entry(local_day(at))
            .or_default()
            .entry(exercise)
            .or_insert((kind, correct, at));
    }
    for (day, first) in by_day {
        let wrong_at = first.values().filter(|f| !f.1).map(|f| f.2).min();
        if let Some(at) = wrong_at {
            out.push(Evidence {
                at,
                day,
                source: "practice",
                kind: EvidenceKind::Recall,
                skill: "usage",
                hinted: false,
                correct: false,
            });
        } else if first.len() >= PRACTICE_MIN_EXERCISES {
            let at = first.values().map(|f| f.2).max().unwrap_or_default();
            let kind = first
                .values()
                .map(|f| EvidenceKind::of_exercise(&f.0))
                .max()
                .unwrap_or(EvidenceKind::Recognition);
            out.push(Evidence {
                at,
                day,
                source: "practice",
                kind,
                skill: "usage",
                hinted: false,
                correct: true,
            });
        }
    }
    out.sort_by_key(|e| (e.at, e.correct));
    Ok(out)
}

/// Bằng chứng đúng được tính: kể từ lần sai gần nhất, không dùng gợi ý.
fn counted(evidence: &[Evidence]) -> Vec<&Evidence> {
    let last_wrong = evidence.iter().filter(|e| !e.correct).map(|e| e.at).max();
    let mut out: Vec<&Evidence> = evidence
        .iter()
        .filter(|e| e.correct && !e.hinted && last_wrong.is_none_or(|w| e.at > w))
        .collect();
    out.sort_by_key(|e| e.at);
    out
}

/// Số lần đúng cách nhau thật (từ `weak::RETENTION_MIN_HOURS` giờ) kể từ lần sai gần nhất.
pub fn occasions(evidence: &[Evidence]) -> usize {
    let gap = Duration::hours(weak::RETENTION_MIN_HOURS);
    let mut n = 0;
    let mut last: Option<DateTime<Utc>> = None;
    for e in counted(evidence) {
        if last.is_none_or(|l| e.at - l >= gap) {
            n += 1;
            last = Some(e.at);
        }
    }
    n
}

/// Số lần cần để xác nhận: ít hơn khi đã có bằng chứng tự nhớ.
pub fn needed(evidence: &[Evidence]) -> usize {
    if counted(evidence)
        .iter()
        .any(|e| e.kind == EvidenceKind::Recall)
    {
        CONFIRM_OCCASIONS
    } else {
        CONFIRM_OCCASIONS_RECOGNITION
    }
}

/// Đủ để xác nhận (xem đầu tệp).
pub fn enough(evidence: &[Evidence]) -> bool {
    occasions(evidence) >= needed(evidence) && counted(evidence).iter().any(|e| e.source == "probe")
}

/// Giai đoạn của một mục. Chỉ [`Stage::skips_new_learning`] làm lộ trình bỏ phần học mới.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// Chưa gặp trong app.
    New,
    /// Mới mở bài giảng, chưa làm gì.
    Opened,
    /// Đã làm thử hoặc gặp câu thăm dò (đúng hay sai).
    Approached,
    /// Đã đúng ở dạng tự nhớ sau một khoảng nghỉ thật kể từ lần gặp đầu.
    Recalled,
    /// Đang học (có lịch ôn).
    Learning,
    /// Biết từ trước (sếp đánh dấu, bài dò đầu vào hay Radar xác nhận).
    KnownBefore,
    /// Thành thạo.
    Mastered,
    /// Sếp đã bỏ.
    Dropped,
}

impl Stage {
    pub fn label(self) -> &'static str {
        match self {
            Stage::New => "Chưa gặp",
            Stage::Opened => "Mới mở bài giảng",
            Stage::Approached => "Đã tiếp cận",
            Stage::Recalled => "Đã tự nhớ được",
            Stage::Learning => "Đang học",
            Stage::KnownBefore => "Biết từ trước",
            Stage::Mastered => "Thành thạo",
            Stage::Dropped => "Đã bỏ",
        }
    }

    /// Lộ trình bỏ phần học mới của mục.
    pub fn skips_new_learning(self) -> bool {
        matches!(self, Stage::KnownBefore | Stage::Mastered | Stage::Dropped)
    }
}

/// Giai đoạn hiện tại của `item`.
pub fn stage_of(conn: &Connection, item: i64) -> Result<Stage> {
    Ok(match profile::state_of(conn, item)? {
        Some(ItemState::Mastered) => Stage::Mastered,
        Some(ItemState::KnownBefore) => Stage::KnownBefore,
        Some(ItemState::Learning) => Stage::Learning,
        Some(ItemState::Dropped) => Stage::Dropped,
        None => {
            let ev = evidence_of(conn, item)?;
            let opened = practice::first_lesson_open(conn, item)?;
            let first = ev.iter().map(|e| e.at).chain(opened).min();
            let gap = Duration::hours(weak::RETENTION_MIN_HOURS);
            let recalled = first.is_some_and(|f| {
                counted(&ev)
                    .iter()
                    .any(|e| e.kind == EvidenceKind::Recall && e.at - f >= gap)
            });
            if recalled {
                Stage::Recalled
            } else if !ev.is_empty() {
                Stage::Approached
            } else if opened.is_some() {
                Stage::Opened
            } else {
                Stage::New
            }
        }
    })
}

/// Một mục vừa được Radar xác nhận. `eta_before` và `eta_after` do simulator lộ trình tính ngay trước
/// và ngay sau khi đánh dấu, trong cùng giao dịch.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Confirmed {
    pub item_id: i64,
    pub eta_before: Option<NaiveDate>,
    pub eta_after: Option<NaiveDate>,
}

fn evidence_json(ev: &[Evidence]) -> serde_json::Value {
    json!(ev
        .iter()
        .map(|e| json!({
            "at": db::ts(e.at),
            "day": e.day.to_string(),
            "source": e.source,
            "kind": e.kind,
            "skill": e.skill,
            "hinted": e.hinted,
            "correct": e.correct,
        }))
        .collect::<Vec<_>>())
}

/// Xem lại bằng chứng của `item` sau một câu thăm dò hay một lượt làm thử. Đủ thì xác nhận (xem đầu
/// tệp). Mục đã có trạng thái (đang học, đã biết, đã bỏ) thì không làm gì. Chạy trong giao dịch của
/// người gọi.
pub fn after_evidence(
    conn: &Connection,
    item: i64,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Option<Confirmed>> {
    if profile::state_of(conn, item)?.is_some() {
        return Ok(None);
    }
    let ev = evidence_of(conn, item)?;
    if ev.last().is_some_and(|e| !e.correct) {
        conn.execute(
            "UPDATE radar_claim SET status = 'not_yet', resolved_at = ?2
             WHERE item_id = ?1 AND status = 'open'",
            params![item, db::ts(now)],
        )?;
        return Ok(None);
    }
    if !enough(&ev) {
        return Ok(None);
    }
    let eta_before = roadmap::roadmap_eta(conn, now, today)?;
    profile::mark_known(conn, item, now)?;
    let eta_after = roadmap::roadmap_eta(conn, now, today)?;
    conn.execute(
        "INSERT OR REPLACE INTO radar_confirm (item_id, evidence, eta_before, eta_after, confirmed_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            item,
            evidence_json(&ev).to_string(),
            eta_before.map(|d| d.to_string()),
            eta_after.map(|d| d.to_string()),
            db::ts(now)
        ],
    )?;
    conn.execute(
        "UPDATE radar_claim SET status = 'verified', resolved_at = ?2
         WHERE item_id = ?1 AND status = 'open'",
        params![item, db::ts(now)],
    )?;
    Ok(Some(Confirmed {
        item_id: item,
        eta_before,
        eta_after,
    }))
}

/// Sai mới ở một mục Radar đã xác nhận (làm thử sai): mục về lịch học như mục «đã biết» dò sai, và
/// lần xác nhận được ghi là đã mở lại. Mục không do Radar xác nhận (sếp tự đánh dấu, bài dò đầu vào)
/// thì giữ nguyên luật cũ: chỉ câu dò lại mở. Trả `true` khi đã mở lại. Chạy trong giao dịch của
/// người gọi.
pub fn after_error(
    conn: &Connection,
    item: i64,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<bool> {
    if profile::state_of(conn, item)? != Some(ItemState::KnownBefore) {
        return Ok(false);
    }
    let confirmed: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM radar_confirm WHERE item_id = ?1 AND reopened_at IS NULL)",
        [item],
        |r| r.get(0),
    )?;
    if !confirmed {
        return Ok(false);
    }
    let Some(label) = content::item_label(conn, item)? else {
        return Ok(false);
    };
    let reason = format!(
        "Làm thử sai: “{}” do Knowledge Radar xác nhận đã biết, nay quay lại lịch học và là lỗ hổng cần lấp.",
        label.text
    );
    let reopened = probe::reopen_item(conn, item, &label.kind, &reason, now, today)?;
    if reopened {
        note_reopened(conn, item, now)?;
    }
    Ok(reopened)
}

/// Ghi lần xác nhận của Radar (nếu có) là đã mở lại vì sai mới.
pub fn note_reopened(conn: &Connection, item: i64, now: DateTime<Utc>) -> Result<()> {
    conn.execute(
        "UPDATE radar_confirm SET reopened_at = ?2 WHERE item_id = ?1 AND reopened_at IS NULL",
        params![item, db::ts(now)],
    )?;
    Ok(())
}

/// Ghi lời sếp kể đã học một mục ở ngoài app. Bỏ qua khi mục đã có trạng thái (đang học, đã biết, đã
/// bỏ) hoặc đã có lời kể đang chờ kiểm chứng. Trả `true` khi đã ghi.
pub fn add_claim(conn: &Connection, item: i64, note: &str, now: DateTime<Utc>) -> Result<bool> {
    if content::item_label(conn, item)?.is_none() || profile::state_of(conn, item)?.is_some() {
        return Ok(false);
    }
    let open: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM radar_claim WHERE item_id = ?1 AND status = 'open')",
        [item],
        |r| r.get(0),
    )?;
    if open {
        return Ok(false);
    }
    conn.execute(
        "INSERT INTO radar_claim (item_id, note, source, created_at) VALUES (?1, ?2, 'chat', ?3)",
        params![item, note.trim(), db::ts(now)],
    )?;
    Ok(true)
}

fn open_claims(conn: &Connection) -> Result<Vec<(i64, String, String)>> {
    let mut stmt = conn.prepare(
        "SELECT item_id, note, created_at FROM radar_claim WHERE status = 'open' ORDER BY id",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Mục nên thăm dò, theo thứ tự ưu tiên: mục sếp kể đã học, mục đã đúng một ngày (cần ngày thứ hai),
/// rồi mục ở các Unit sắp tới (bỏ phần sắp học trong [`SKIP_NEXT_DAYS`] ngày). Chỉ mục chưa có trạng
/// thái, chưa thăm dò hôm nay, không sai trong [`RETRY_AFTER_WRONG_DAYS`] ngày.
pub fn explore_candidates(
    conn: &Connection,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Vec<i64>> {
    let states = goal::all_states(conn)?;
    let retired = content::retired_items(conn)?;
    let today_ids = probe::explored_since(conn, day_start_utc(today))?;
    let mut last: HashMap<i64, (bool, DateTime<Utc>)> = HashMap::new();
    for (item, correct, at, _) in
        probe::explore_results(conn, now - Duration::days(RETRY_AFTER_WRONG_DAYS))?
    {
        last.insert(item, (correct, at));
    }
    let free = |id: &i64| {
        !states.contains_key(id)
            && !retired.contains(id)
            && !today_ids.contains(id)
            && last.get(id).is_none_or(|(c, _)| *c)
    };
    let mut out: Vec<i64> = Vec::new();
    let mut seen: HashSet<i64> = HashSet::new();
    let mut push = |id: i64, out: &mut Vec<i64>| {
        if seen.insert(id) {
            out.push(id);
        }
    };
    for (id, _, _) in open_claims(conn)? {
        if free(&id) {
            push(id, &mut out);
        }
    }
    let mut pending: Vec<(DateTime<Utc>, i64)> = last
        .iter()
        .filter(|(id, (c, _))| *c && free(id))
        .map(|(id, (_, at))| (*at, *id))
        .collect();
    // Mẫu làm thử đúng mà chưa có câu thăm dò: cần một câu hỏi ngoài bối cảnh bài học.
    for (id, at) in practice::practiced_items(conn)? {
        if free(&id) && !last.contains_key(&id) {
            let ev = evidence_of(conn, id)?;
            if ev.last().is_some_and(|e| e.correct) {
                pending.push((at, id));
            }
        }
    }
    pending.sort();
    for (_, id) in pending {
        push(id, &mut out);
    }
    if let Some(g) = goal::current_goal(conn)? {
        let q = roadmap::daily_quota(conn, now, today)?;
        let skip = ((q.words + q.grammar + q.kanji) * SKIP_NEXT_DAYS).max(0) as usize;
        let mut passed = 0usize;
        for u in units::stored(conn, g.id)? {
            for id in u.item_ids {
                if states.contains_key(&id) {
                    continue;
                }
                passed += 1;
                if passed > skip && free(&id) {
                    push(id, &mut out);
                }
            }
        }
    }
    Ok(out)
}

/// Thống kê câu thăm dò trong [`SIGNAL_WINDOW_DAYS`] ngày.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ExploreStats {
    pub window_days: i64,
    pub answered: usize,
    pub correct: usize,
    /// Đủ câu và tỉ lệ đúng đạt ngưỡng: tiến bộ ngoài dự kiến.
    pub signal: bool,
}

pub fn explore_stats(conn: &Connection, now: DateTime<Utc>) -> Result<ExploreStats> {
    let rows = probe::explore_results(conn, now - Duration::days(SIGNAL_WINDOW_DAYS))?;
    let answered = rows.len();
    let correct = rows.iter().filter(|r| r.1).count();
    let signal =
        answered >= SIGNAL_MIN_PROBES && correct as f64 >= SIGNAL_MIN_RATE * answered as f64;
    Ok(ExploreStats {
        window_days: SIGNAL_WINDOW_DAYS,
        answered,
        correct,
        signal,
    })
}

/// Một mục trong bảng Radar.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RadarItem {
    pub item_id: i64,
    pub kind: String,
    pub text: String,
    pub meaning: Option<String>,
    /// Giai đoạn hiện tại của mục.
    pub stage: Stage,
    pub stage_label: &'static str,
    /// Căn cứ ngắn do code viết.
    pub note: String,
    pub at: String,
}

fn radar_item(conn: &Connection, id: i64, note: String, at: String) -> Result<Option<RadarItem>> {
    let Some(l) = content::item_label(conn, id)? else {
        return Ok(None);
    };
    let stage = stage_of(conn, id)?;
    Ok(Some(RadarItem {
        item_id: id,
        kind: l.kind,
        text: l.text,
        meaning: l.meaning,
        stage,
        stage_label: stage.label(),
        note,
        at,
    }))
}

fn evidence_line(ev: &[Evidence]) -> String {
    let c = counted(ev);
    let probes = c.iter().filter(|e| e.source == "probe").count();
    let practice = c.iter().filter(|e| e.source == "practice").count();
    let mut parts = Vec::new();
    if probes > 0 {
        parts.push(format!("{probes} câu thăm dò đúng"));
    }
    if practice > 0 {
        parts.push(format!("{practice} ngày làm thử đúng hết"));
    }
    let kind = if c.iter().any(|e| e.kind == EvidenceKind::Recall) {
        "có tự nhớ"
    } else {
        "chỉ nhận diện"
    };
    format!(
        "{} · {} lần cách nhau từ {} giờ · {kind}",
        parts.join(", "),
        occasions(ev),
        weak::RETENTION_MIN_HOURS
    )
}

/// Thông báo «phát hiện tiến bộ» của Coach (lời do code soạn).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Notice {
    pub title: String,
    pub text: String,
    /// Câu hỏi mở, không khẳng định sếp học ở đâu.
    pub ask: String,
    pub confirmed: Vec<RadarItem>,
    pub stats: ExploreStats,
    /// Ngày dự kiến nếu không có các lần xác nhận này (`eta_after` cộng [`Notice::days_saved`]).
    pub eta_before: Option<NaiveDate>,
    /// Ngày dự kiến đang hiện ở Lộ trình (ảnh chụp hôm nay); chưa có thì lấy ngày tính lúc xác nhận.
    pub eta_after: Option<NaiveDate>,
    /// Tổng số ngày simulator tính ra sớm lên, mỗi lần xác nhận tính trước và sau trong cùng giao
    /// dịch (nên không lẫn với việc sếp học thêm hay đổi nhịp). Chỉ có khi lớn hơn 0.
    pub days_saved: Option<i64>,
}

/// Dòng `radar_confirm`: mục, căn cứ, ngày dự kiến trước, sau, lúc xác nhận.
type ConfirmRow = (i64, String, Option<String>, Option<String>, String);

fn unnotified(conn: &Connection) -> Result<Vec<ConfirmRow>> {
    let mut stmt = conn.prepare(
        "SELECT item_id, evidence, eta_before, eta_after, confirmed_at FROM radar_confirm
         WHERE notified_at IS NULL AND reopened_at IS NULL ORDER BY confirmed_at, item_id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

fn parse_evidence(s: &str) -> Vec<Evidence> {
    let v: serde_json::Value = serde_json::from_str(s).unwrap_or_default();
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|e| {
                    let day = NaiveDate::parse_from_str(e["day"].as_str()?, "%Y-%m-%d").ok()?;
                    let at = e["at"]
                        .as_str()
                        .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
                        .map(|t| t.with_timezone(&Utc))
                        .unwrap_or_else(|| super::day_start_utc(day));
                    Some(Evidence {
                        at,
                        day,
                        source: if e["source"] == "practice" {
                            "practice"
                        } else {
                            "probe"
                        },
                        kind: if e["kind"] == "recall" {
                            EvidenceKind::Recall
                        } else {
                            EvidenceKind::Recognition
                        },
                        skill: match e["skill"].as_str() {
                            Some("usage") => "usage",
                            Some("kanji") => "kanji",
                            _ => "meaning",
                        },
                        hinted: e["hinted"].as_bool().unwrap_or(false),
                        correct: e["correct"].as_bool()?,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn vn_date(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

fn parse_day(s: &Option<String>) -> Option<NaiveDate> {
    s.as_deref()
        .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
}

/// Tổng số ngày sớm lên của các lần xác nhận: mỗi lần lấy chênh lệch simulator tính ngay trước và
/// ngay sau khi đánh dấu. `None` khi tổng dưới [`roadmap::living::MIN_SHIFT_DAYS`]: đổi một ngày là dao
/// động thường của dự báo, không phải lộ trình ngắn lại.
pub fn days_saved(rows: &[(Option<NaiveDate>, Option<NaiveDate>)]) -> Option<i64> {
    let total: i64 = rows
        .iter()
        .filter_map(|(b, a)| match (b, a) {
            (Some(b), Some(a)) if a < b => Some((*b - *a).num_days()),
            _ => None,
        })
        .sum();
    (total >= roadmap::living::MIN_SHIFT_DAYS).then_some(total)
}

/// Thông báo của Coach, chỉ khi đủ căn cứ: có ít nhất [`NOTICE_MIN_CONFIRMED`] mục mới xác nhận chưa
/// báo, hoặc có tín hiệu thăm dò ([`ExploreStats::signal`]) mà chưa đóng thông báo trong cửa sổ. Chỉ
/// nói lộ trình ngắn lại khi [`days_saved`] có giá trị.
pub fn notice(conn: &Connection, now: DateTime<Utc>) -> Result<Option<Notice>> {
    let rows = unnotified(conn)?;
    let stats = explore_stats(conn, now)?;
    let dismissed_recently: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM radar_notice WHERE dismissed_at >= ?1)",
        [db::ts(now - Duration::days(SIGNAL_WINDOW_DAYS))],
        |r| r.get(0),
    )?;
    let show = rows.len() >= NOTICE_MIN_CONFIRMED
        || (stats.signal && (!rows.is_empty() || !dismissed_recently));
    if !show {
        return Ok(None);
    }
    let mut confirmed = Vec::new();
    for (id, ev, _, _, at) in &rows {
        if let Some(it) = radar_item(conn, *id, evidence_line(&parse_evidence(ev)), at.clone())? {
            confirmed.push(it);
        }
    }
    let saved = days_saved(
        &rows
            .iter()
            .map(|r| (parse_day(&r.2), parse_day(&r.3)))
            .collect::<Vec<_>>(),
    );
    // Ngày nêu ra là ngày app đang hiện ở Lộ trình, không phải ngày tính dở lúc xác nhận: hai nơi nói hai
    // ngày khác nhau thì không nơi nào đáng tin.
    let shown = roadmap::living::daily(conn, local_day(now))?.and_then(|s| s.estimated_completion);
    let eta_after = shown.or_else(|| rows.last().and_then(|r| parse_day(&r.3)));
    let eta_before = match (eta_after, saved) {
        (Some(a), Some(d)) => Some(a + Duration::days(d)),
        _ => None,
    };
    let probe_part = if stats.answered > 0 {
        format!(
            "Trong {} ngày qua em hỏi thử {} câu về phần mình chưa học cùng nhau, sếp đúng {} câu.",
            stats.window_days, stats.answered, stats.correct
        )
    } else {
        String::new()
    };
    let (title, text) = if confirmed.is_empty() {
        (
            "Sếp có vẻ đã tiến bộ hơn dự kiến".to_string(),
            format!(
                "{probe_part} Em sẽ hỏi lại ở các buổi sau; đúng đủ số lần, cách nhau ít nhất {} giờ, thì em mới bỏ phần học mới của mục đó.",
                weak::RETENTION_MIN_HOURS
            ),
        )
    } else {
        let base = format!(
            "{probe_part} Em đã xác nhận thêm {} mục sếp biết từ trước, mỗi mục đúng nhiều lần cách nhau ít nhất {} giờ và có câu thăm dò ngoài bài học, nên bỏ phần học mới của chúng; sai lại thì mục về lịch học.",
            confirmed.len(),
            weak::RETENTION_MIN_HOURS
        );
        match (saved, eta_after) {
            (Some(d), Some(a)) => (
                format!("Lộ trình sớm hơn {d} ngày"),
                format!(
                    "{base} Nhờ bớt các mục đó, ngày dự kiến hoàn thành cả củng cố sớm hơn {d} ngày, nay là {}.",
                    vn_date(a)
                ),
            ),
            _ => ("Em xác nhận thêm phần sếp đã biết".to_string(), base),
        }
    };
    Ok(Some(Notice {
        title,
        text: text.trim().to_string(),
        ask: "Gần đây sếp có học thêm ở đâu không? Sếp kể với em trong Chat, em sẽ ưu tiên kiểm chứng phần đó.".to_string(),
        confirmed,
        stats,
        eta_before,
        eta_after,
        days_saved: saved,
    }))
}

/// Sếp đóng thông báo: các mục đã xác nhận coi như đã báo.
pub fn dismiss_notice(conn: &Connection, now: DateTime<Utc>) -> Result<()> {
    conn.execute(
        "UPDATE radar_confirm SET notified_at = ?1 WHERE notified_at IS NULL",
        [db::ts(now)],
    )?;
    conn.execute(
        "INSERT INTO radar_notice (dismissed_at) VALUES (?1)",
        [db::ts(now)],
    )?;
    Ok(())
}

/// Toàn cảnh Radar cho màn Lộ trình và công cụ chat.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Summary {
    pub stats: ExploreStats,
    /// Sếp kể đã học, chưa kiểm chứng.
    pub claims: Vec<RadarItem>,
    /// Đã đúng nhưng chưa đủ bằng chứng.
    pub pending: Vec<RadarItem>,
    /// Đã xác nhận, còn hiệu lực (mới nhất trước, tối đa 20).
    pub confirmed: Vec<RadarItem>,
    pub confirmed_total: usize,
    /// Đã xác nhận rồi sai mới nên về lịch học (mới nhất trước, tối đa 20).
    pub reopened: Vec<RadarItem>,
    pub notice: Option<Notice>,
}

pub fn summary(conn: &Connection, now: DateTime<Utc>) -> Result<Summary> {
    let mut claims = Vec::new();
    for (id, note, at) in open_claims(conn)? {
        if let Some(it) = radar_item(conn, id, format!("Sếp kể: {note}"), at)? {
            claims.push(it);
        }
    }
    let states = goal::all_states(conn)?;
    let mut pending_ids: Vec<i64> = Vec::new();
    for (item, correct, _, _) in probe::explore_results(conn, now - Duration::days(90))? {
        if correct && !states.contains_key(&item) && !pending_ids.contains(&item) {
            pending_ids.push(item);
        }
    }
    for (item, _) in practice::practiced_items(conn)? {
        if !states.contains_key(&item) && !pending_ids.contains(&item) {
            pending_ids.push(item);
        }
    }
    let mut pending = Vec::new();
    for id in pending_ids {
        let ev = evidence_of(conn, id)?;
        let have = occasions(&ev);
        if have == 0 || enough(&ev) {
            continue;
        }
        let need = needed(&ev);
        let what = if have >= need {
            "cần một câu thăm dò ở buổi sau".to_string()
        } else {
            format!(
                "cần thêm {} lần đúng, cách lần trước ít nhất {} giờ",
                need - have,
                weak::RETENTION_MIN_HOURS
            )
        };
        let at = ev.last().map(|e| e.day.to_string()).unwrap_or_default();
        if let Some(it) = radar_item(conn, id, format!("{} · {what}", evidence_line(&ev)), at)? {
            pending.push(it);
        }
    }
    let mut stmt = conn.prepare(
        "SELECT item_id, evidence, confirmed_at, reopened_at FROM radar_confirm
         ORDER BY COALESCE(reopened_at, confirmed_at) DESC, item_id",
    )?;
    let rows: Vec<(i64, String, String, Option<String>)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let confirmed_total = rows.iter().filter(|r| r.3.is_none()).count();
    let mut confirmed = Vec::new();
    let mut reopened = Vec::new();
    for (id, ev, at, re) in rows {
        match re {
            None if confirmed.len() < 20 => {
                if let Some(it) = radar_item(conn, id, evidence_line(&parse_evidence(&ev)), at)? {
                    confirmed.push(it);
                }
            }
            Some(re) if reopened.len() < 20 => {
                let note = "Sai mới sau khi xác nhận: đã về lịch học".to_string();
                if let Some(it) = radar_item(conn, id, note, re)? {
                    reopened.push(it);
                }
            }
            _ => {}
        }
    }
    Ok(Summary {
        stats: explore_stats(conn, now)?,
        claims,
        pending,
        confirmed,
        confirmed_total,
        reopened,
        notice: notice(conn, now)?,
    })
}

/// Các mục Radar xác nhận từ lúc `from` và còn hiệu lực, cũ trước.
pub fn confirms_since(conn: &Connection, from: DateTime<Utc>) -> Result<Vec<(i64, DateTime<Utc>)>> {
    let mut stmt = conn.prepare(
        "SELECT item_id, confirmed_at FROM radar_confirm
         WHERE reopened_at IS NULL AND confirmed_at >= ?1 ORDER BY confirmed_at, item_id",
    )?;
    let rows = stmt.query_map([db::ts(from)], |r| Ok((r.get(0)?, db::ts_col(r, 1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Mục đã được Radar xác nhận và còn hiệu lực (để màn khác gắn nhãn «Radar xác nhận»).
pub fn confirmed_at(conn: &Connection, item: i64) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT confirmed_at FROM radar_confirm WHERE item_id = ?1 AND reopened_at IS NULL",
            [item],
            |r| r.get(0),
        )
        .optional()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at(day: u32, hour: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, day, hour, 0, 0).unwrap()
    }

    fn ev(
        day: u32,
        hour: u32,
        source: &'static str,
        kind: EvidenceKind,
        correct: bool,
    ) -> Evidence {
        Evidence {
            at: at(day, hour),
            day: at(day, hour).date_naive(),
            source,
            kind,
            skill: "usage",
            hinted: false,
            correct,
        }
    }

    use EvidenceKind::{Recall, Recognition};

    #[test]
    fn explore_share_is_about_five_percent_with_bounds() {
        assert_eq!(explore_count(0), 0);
        assert_eq!(explore_count(5), 1);
        assert_eq!(explore_count(20), 1);
        assert_eq!(explore_count(40), 2);
        assert_eq!(explore_count(200), MAX_EXPLORE_PER_SESSION);
    }

    #[test]
    fn occasions_need_a_real_gap_not_just_a_new_day() {
        // 23 giờ rồi 1 giờ sáng hôm sau: hai ngày nhưng chỉ cách hai giờ, tính là một lần.
        assert_eq!(
            occasions(&[
                ev(1, 23, "probe", Recognition, true),
                ev(2, 1, "probe", Recognition, true)
            ]),
            1
        );
        assert_eq!(
            occasions(&[
                ev(1, 12, "probe", Recognition, true),
                ev(2, 9, "probe", Recognition, true)
            ]),
            2
        );
        // Sai thì đếm lại từ sau lần sai.
        assert_eq!(
            occasions(&[
                ev(1, 12, "probe", Recognition, true),
                ev(2, 12, "probe", Recognition, false),
                ev(3, 12, "probe", Recognition, true)
            ]),
            1
        );
    }

    #[test]
    fn hinted_answers_do_not_count() {
        let mut e = ev(3, 12, "probe", Recognition, true);
        e.hinted = true;
        let list = [ev(1, 12, "probe", Recall, true), e];
        assert_eq!(occasions(&list), 1);
    }

    #[test]
    fn recognition_only_needs_more_occasions_than_recall() {
        let two = [
            ev(1, 12, "probe", Recognition, true),
            ev(2, 12, "probe", Recognition, true),
        ];
        assert_eq!(needed(&two), CONFIRM_OCCASIONS_RECOGNITION);
        assert!(!enough(&two));
        let three = [
            ev(1, 12, "probe", Recognition, true),
            ev(2, 12, "probe", Recognition, true),
            ev(3, 12, "probe", Recognition, true),
        ];
        assert!(enough(&three));
        let with_recall = [
            ev(1, 12, "practice", Recall, true),
            ev(2, 12, "probe", Recognition, true),
        ];
        assert_eq!(needed(&with_recall), CONFIRM_OCCASIONS);
        assert!(enough(&with_recall));
    }

    #[test]
    fn practice_alone_never_confirms() {
        assert!(!enough(&[
            ev(1, 12, "practice", Recall, true),
            ev(3, 12, "practice", Recall, true)
        ]));
    }

    #[test]
    fn days_saved_only_sums_real_simulator_differences() {
        let d = |m: u32| NaiveDate::from_ymd_opt(2027, 12, m);
        assert_eq!(days_saved(&[]), None);
        assert_eq!(days_saved(&[(d(20), d(20))]), None);
        assert_eq!(days_saved(&[(None, d(18))]), None);
        assert_eq!(days_saved(&[(d(20), d(22))]), None);
        assert_eq!(days_saved(&[(d(20), d(19))]), None, "một ngày là dao động");
        // Hai lần xác nhận: 2 + 1 ngày; khoảng giữa hai lần (sếp học thêm) không tính.
        assert_eq!(days_saved(&[(d(20), d(18)), (d(25), d(24))]), Some(3));
    }
}
