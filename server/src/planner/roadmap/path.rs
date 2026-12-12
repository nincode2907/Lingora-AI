//! Đường đi của lộ trình (Lingora Path): chương theo cấp JLPT trong phạm vi mục tiêu, mỗi chương gồm
//! các nút nhỏ (mỗi nút chừng 3–5 ngày học) và các nút «Cột mốc».
//!
//! Dựng hoàn toàn bằng luật từ cùng [`Schedule`] mà ngày dự kiến và chặng dùng, nên ngày kết thúc của
//! chương cuối trùng ngày «học hết». Mục chưa học nằm ở chương theo cấp của chính nó (mục ngoài phạm
//! vi như lỗ hổng, tài liệu vào chương đầu); mục đã học xếp trước, theo ngày trả lời đầu tiên. Vì từ,
//! mẫu và chữ Hán tiến theo suất riêng nên các chương có thể chồng ngày nhau: ngày của mỗi chương và
//! nút là ngày của chính các mục trong đó. Nút không bị khoá.
//!
//! Khi Lingora Coach đã nhóm Unit (`planner::units`), mỗi Unit là một nút (tên, năng lực đầu ra, lý do
//! và bốn trạng thái), nằm ở chương của phần lớn mục trong Unit; phần còn lại vẫn chia nút bằng code.
//! Nút Unit “xong” khi đã học hết mục, nhưng hiện rõ còn đang củng cố hay đã vững.

use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::Connection;
use serde::Serialize;

use super::{Plan, KINDS};
use crate::content::{self, KIND_WORD, LANG_JA};
use crate::memory;
use crate::planner::local_day;
use crate::planner::score::Context;
use crate::planner::units::{self, UnitStates};
use crate::profile::goal::{self, Goal};
use crate::profile::ItemState;

/// Một nút ứng với chừng này ngày học theo nhịp hiện tại.
pub const NODE_DAYS: f64 = 4.0;
/// Số mục của một nút nằm trong khoảng này (nút gần nhất nhỏ, không phình ra 150 mục).
pub const NODE_MIN_ITEMS: usize = 24;
pub const NODE_MAX_ITEMS: usize = 60;
/// Nút kéo dài quá chừng này ngày (khi loại mục của nó đến thưa) thì đóng, miễn đủ [`NODE_MIN_ITEMS`].
pub const NODE_MAX_SPAN_DAYS: i64 = 6;
/// Cứ chừng này nút học thì có một «Cột mốc» (ôn lại các nút vừa học).
pub const CHECKPOINT_EVERY: usize = 4;
/// Số mục mẫu hiện trong nút để xem trước.
pub const SAMPLES: usize = 4;
/// Một loại chiếm từ ngần này phần trăm nút trở lên thì nút gọi theo loại đó, không thì «Tổng hợp».
const FOCUS_SHARE_PCT: usize = 60;

pub const STATUS_DONE: &str = "done";
pub const STATUS_CURRENT: &str = "current";
pub const STATUS_UPCOMING: &str = "upcoming";

/// Một nút trên đường.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PathNode {
    /// Ổn định giữa các lần tải: `c5-3` (nút học), `c5-m1` (cột mốc), `c5-end` (hết chương N5).
    pub id: String,
    /// `gap` (lấp lỗ hổng), `words`, `grammar`, `kanji`, `mixed`, `docs` (tài liệu), `checkpoint`.
    pub kind: &'static str,
    pub label: String,
    /// Cột mốc (hiện ngôi sao); `chapter_end` là cột mốc cuối chương.
    pub star: bool,
    pub chapter_end: bool,
    pub words: usize,
    pub grammar: usize,
    pub kanji: usize,
    pub total: usize,
    pub done: usize,
    /// `done`, `current` hoặc `upcoming`. Chỉ một nút `current` trên cả đường.
    pub status: &'static str,
    pub start: Option<NaiveDate>,
    pub end: Option<NaiveDate>,
    /// Vài mục để xem trước (chữ hiển thị); mục chưa học trước.
    pub samples: Vec<String>,
    /// Nút là một Unit do Lingora Coach nhóm.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<UnitNode>,
}

/// Thông tin Unit của một nút.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UnitNode {
    pub seq: usize,
    pub title: String,
    pub can_do: String,
    pub why: String,
    pub states: UnitStates,
    /// `learning`, `consolidating` hoặc `solid` ([`UnitStates::phase`]).
    pub phase: &'static str,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PathChapter {
    pub level: i64,
    /// Thứ tự chương từ 1.
    pub index: usize,
    pub title: String,
    pub status: &'static str,
    pub start: Option<NaiveDate>,
    /// Ngày của mục muộn nhất trong chương.
    pub end: Option<NaiveDate>,
    /// Ngày học xong 90% số mục chưa học của chương: mục lẻ của chương (ví dụ từ ít gặp xếp sau từ
    /// thông dụng của cấp dễ hơn) có thể học muộn hơn nhiều so với phần chính.
    pub core_end: Option<NaiveDate>,
    pub words_total: usize,
    pub words_done: usize,
    pub grammar_total: usize,
    pub grammar_done: usize,
    pub kanji_total: usize,
    pub kanji_done: usize,
    /// Số mục đã biết sẵn (bài dò, «đã biết», «đã thuộc») nằm trong tổng và số đã xong.
    pub known: usize,
    /// Số nút học (không tính cột mốc).
    pub node_count: usize,
    pub nodes: Vec<PathNode>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Path {
    pub chapters: Vec<PathChapter>,
    /// Chỉ số (trong `chapters`) của chương đang ở.
    pub current_chapter: Option<usize>,
    /// Id nút đang ở: nút học đầu tiên chưa xong của chương đang ở.
    pub current_node: Option<String>,
    pub node_size: usize,
    /// Trạng thái nhóm Unit ([`units::status`]): `basic`, `organizing`, `ready` hoặc `failed`.
    pub units_status: &'static str,
}

struct Entry {
    /// Unit (chỉ số trong `Context::units`) và thứ tự trong Unit.
    unit: Option<(usize, usize)>,
    kind: usize,
    text: String,
    gap: bool,
    doc: bool,
    /// Ngày học dự kiến (từ hôm nay) của mục chưa học.
    day: Option<i64>,
    done: bool,
    /// Ngày trả lời đầu tiên của mục đã học.
    answered: Option<NaiveDate>,
    order: usize,
}

#[derive(Default)]
struct Chapter {
    entries: Vec<Entry>,
    known: [usize; 3],
}

const SKILLS: [&str; 3] = [
    goal::SKILL_VOCABULARY,
    goal::SKILL_GRAMMAR,
    goal::SKILL_KANJI,
];

/// Tên chương theo cấp: gọi theo vai trò, cấp đích luôn là «Chinh phục».
pub fn chapter_title(level: i64, floor: i64) -> String {
    if level <= floor || level == 1 {
        return format!("Chinh phục N{level}");
    }
    match level {
        5 => "Nền tảng N5".to_string(),
        4 => "Mở rộng N4".to_string(),
        3 => "Nâng cao N3".to_string(),
        _ => format!("Tiến sâu N{level}"),
    }
}

/// Số mục mỗi nút theo nhịp (mục mới mỗi ngày).
pub fn node_size(per_day: f64) -> usize {
    ((per_day.max(0.0) * NODE_DAYS).round() as usize).clamp(NODE_MIN_ITEMS, NODE_MAX_ITEMS)
}

/// Ngày (so với hôm nay) của một mục: ngày trả lời đầu tiên của mục đã học, ngày học dự kiến của mục chưa học.
fn entry_day(e: &Entry, today: NaiveDate) -> i64 {
    match (e.done, e.answered, e.day) {
        (true, Some(a), _) => (a - today).num_days(),
        (_, _, Some(d)) => d,
        _ => i64::MAX,
    }
}

/// Cắt các mục (đã xếp theo thứ tự học) thành nút: đủ `size` mục thì đóng nút; loại mục đến thưa thì
/// đóng sau [`NODE_MAX_SPAN_DAYS`] ngày, miễn có từ [`NODE_MIN_ITEMS`] mục. Nút cuối còn quá ít mục thì
/// nhập vào nút trước.
fn chunk_entries(entries: &[Entry], size: usize, today: NaiveDate) -> Vec<&[Entry]> {
    let mut out: Vec<&[Entry]> = Vec::new();
    let mut from = 0usize;
    for i in 0..entries.len() {
        let len = i + 1 - from;
        let first = entry_day(&entries[from], today);
        let day = entry_day(&entries[i], today);
        let sparse = day != i64::MAX && first != i64::MAX && day - first >= NODE_MAX_SPAN_DAYS;
        if len >= size || (sparse && len >= NODE_MIN_ITEMS) {
            out.push(&entries[from..=i]);
            from = i + 1;
        }
    }
    if from < entries.len() {
        match out.last_mut() {
            Some(prev) if entries.len() - from < NODE_MIN_ITEMS / 2 => {
                let start = entries.len() - prev.len() - (entries.len() - from);
                *prev = &entries[start..];
            }
            _ => out.push(&entries[from..]),
        }
    }
    out
}

/// Chữ hiện của một mục trên đường đi: mẫu ngữ pháp bỏ ghi chú tiếng Anh của khoá, thay bằng nhãn
/// tiếng Việt nếu có (“〜に（người nhận）”), từ và chữ Hán giữ nguyên.
fn shown_text(conn: &Connection, kind: usize, id: i64, text: &str) -> Result<String> {
    if KINDS.get(kind) == Some(&content::KIND_GRAMMAR) {
        content::grammar::display_pattern_of(conn, id, text)
    } else {
        Ok(text.to_string())
    }
}

/// Vài mục xem trước: xen kẽ các loại, mục chưa học trước, không trùng chữ.
fn samples_of(chunk: &[Entry]) -> Vec<String> {
    let mut lanes: [Vec<&Entry>; 3] = Default::default();
    for e in chunk
        .iter()
        .filter(|e| !e.done)
        .chain(chunk.iter().filter(|e| e.done))
    {
        lanes[e.kind].push(e);
    }
    let mut out: Vec<String> = Vec::new();
    let mut at = [0usize; 3];
    while out.len() < SAMPLES {
        let mut moved = false;
        for k in 0..3 {
            while at[k] < lanes[k].len() && out.len() < SAMPLES {
                let t = &lanes[k][at[k]].text;
                at[k] += 1;
                if !out.contains(t) {
                    out.push(t.clone());
                    moved = true;
                    break;
                }
            }
        }
        if !moved {
            break;
        }
    }
    out
}

fn focus(chunk: &[Entry]) -> &'static str {
    let n = chunk.len();
    let gaps = chunk.iter().filter(|e| e.gap).count();
    let docs = chunk.iter().filter(|e| e.doc).count();
    if gaps * 2 >= n {
        return "gap";
    }
    if docs * 2 >= n {
        return "docs";
    }
    let mut by = [0usize; 3];
    for e in chunk {
        by[e.kind] += 1;
    }
    for (k, name) in ["words", "grammar", "kanji"].into_iter().enumerate() {
        if by[k] * 100 >= FOCUS_SHARE_PCT * n {
            return name;
        }
    }
    "mixed"
}

fn base_label(kind: &str, level: i64) -> String {
    match kind {
        "gap" => format!("Lấp lỗ hổng N{level}"),
        "docs" => "Từ và mẫu trong tài liệu".to_string(),
        "words" => format!("Từ vựng N{level}"),
        "grammar" => format!("Ngữ pháp N{level}"),
        "kanji" => format!("Chữ Hán N{level}"),
        _ => format!("Tổng hợp N{level}"),
    }
}

fn span(chunk: &[Entry], today: NaiveDate) -> (Option<NaiveDate>, Option<NaiveDate>) {
    let dates: Vec<NaiveDate> = chunk
        .iter()
        .filter_map(|e| {
            if e.done {
                e.answered
            } else {
                e.day.map(|d| today + Duration::days(d))
            }
        })
        .collect();
    (dates.iter().min().copied(), dates.iter().max().copied())
}

fn counts(chunk: &[Entry]) -> ([usize; 3], usize) {
    let mut by = [0usize; 3];
    for e in chunk {
        by[e.kind] += 1;
    }
    (by, chunk.iter().filter(|e| e.done).count())
}

/// Dựng đường đi. `per_day`: nhịp (mục mới mỗi ngày) để chia nút.
pub(super) fn build(
    conn: &Connection,
    ctx: &Context,
    plan: &Plan,
    per_day: f64,
    today: NaiveDate,
    now: DateTime<Utc>,
) -> Result<Path> {
    let goal: &Goal = &ctx.goal;
    let scope = goal.scope_levels();
    let floor = goal.floor_level();
    let first = scope.first().copied().unwrap_or(5);
    let chapter_of = |level: Option<i64>| level.filter(|l| scope.contains(l)).unwrap_or(first);
    // Unit nằm ở chương của phần lớn mục của nó (cấp dễ hơn khi hoà).
    let unit_list = ctx.units();
    let unit_chapter: Vec<i64> = unit_list
        .iter()
        .map(|u| {
            let mut by: BTreeMap<std::cmp::Reverse<i64>, usize> = BTreeMap::new();
            for id in &u.item_ids {
                *by.entry(std::cmp::Reverse(chapter_of(ctx.level_of(*id))))
                    .or_default() += 1;
            }
            by.iter()
                .max_by_key(|(_, n)| **n)
                .map_or(first, |(l, _)| l.0)
        })
        .collect();
    let chapter_for = |id: i64, level: Option<i64>| match ctx.unit_of(id) {
        Some((u, _)) => unit_chapter[u],
        None => chapter_of(level),
    };

    let mut chapters: HashMap<i64, Chapter> = HashMap::new();
    let mut in_pool: HashSet<i64> = HashSet::new();
    for (k, list) in plan.pool.order.iter().enumerate() {
        for (j, it) in list.iter().enumerate() {
            in_pool.insert(it.id);
            chapters
                .entry(chapter_for(it.id, it.level))
                .or_default()
                .entries
                .push(Entry {
                    unit: ctx.unit_of(it.id),
                    kind: k,
                    text: shown_text(conn, k, it.id, &it.text)?,
                    gap: it.gap,
                    doc: it.doc,
                    day: plan.sched.days[k][j],
                    done: false,
                    answered: None,
                    order: j,
                });
        }
    }
    // Mục đã có trạng thái trong phạm vi: đã học (có lượt trả lời), đang học chưa trả lời, hoặc biết sẵn.
    let states = goal::all_states(conn)?;
    let answers = memory::first_answer_by_item(conn)?;
    let mut universe = content::leveled_items(conn, LANG_JA)?;
    universe.extend(content::kanji_scope(conn, LANG_JA)?);
    for it in universe {
        if in_pool.contains(&it.id) || !goal.in_scope(it.level) {
            continue;
        }
        let Some(k) = KINDS.iter().position(|x| *x == it.kind) else {
            continue;
        };
        if goal.skips(SKILLS[k]) {
            continue;
        }
        let Some(state) = states.get(&it.id) else {
            continue;
        };
        if *state == ItemState::Dropped {
            continue;
        }
        let ch = chapters.entry(chapter_for(it.id, it.level)).or_default();
        let answered = answers.get(&it.id).map(|t| local_day(*t));
        if answered.is_none() && *state != ItemState::Learning {
            ch.known[k] += 1;
            continue;
        }
        ch.entries.push(Entry {
            unit: ctx.unit_of(it.id),
            kind: k,
            text: if it.kind == KIND_WORD {
                content::split_word_key(&it.key).0
            } else {
                shown_text(conn, k, it.id, &it.key)?
            },
            gap: false,
            doc: false,
            // Đang học mà chưa trả lời: thuộc bài hôm nay.
            day: answered.is_none().then_some(0),
            done: answered.is_some(),
            answered,
            order: 0,
        });
    }

    let size = node_size(per_day);
    let unit_states = units::states(conn, unit_list, now, crate::coach::GAP_LOOKBACK_DAYS)?;
    let unit_nodes: Vec<UnitNode> = unit_list
        .iter()
        .zip(&unit_states)
        .map(|(u, st)| UnitNode {
            seq: u.seq,
            title: u.title.clone(),
            can_do: u.can_do.clone(),
            why: u.why.clone(),
            states: *st,
            phase: st.phase(),
        })
        .collect();
    let mut out = Vec::new();
    for level in &scope {
        let Some(mut ch) = chapters.remove(level) else {
            continue;
        };
        if ch.entries.is_empty() && ch.known.iter().sum::<usize>() == 0 {
            continue;
        }
        // Đã học trước (theo ngày), rồi bài hôm nay và mục chưa học theo lịch. Mục của một Unit đứng
        // liền nhau ở chỗ của mục sớm nhất trong Unit, theo thứ tự trong Unit.
        type Key = (bool, i64, Option<NaiveDate>, usize, usize);
        let key = |e: &Entry| -> Key {
            (
                !e.done,
                if e.done { 0 } else { e.day.unwrap_or(i64::MAX) },
                e.answered,
                e.kind,
                e.order,
            )
        };
        let mut anchor: HashMap<usize, Key> = HashMap::new();
        for e in &ch.entries {
            if let Some((u, _)) = e.unit {
                let k = key(e);
                anchor
                    .entry(u)
                    .and_modify(|a| *a = (*a).min(k))
                    .or_insert(k);
            }
        }
        ch.entries.sort_by_key(|e| match e.unit {
            Some((u, j)) => (anchor[&u], u, j),
            None => (key(e), usize::MAX, 0),
        });
        out.push(chapter(
            *level,
            floor,
            ch,
            size,
            today,
            out.len() + 1,
            &unit_nodes,
        ));
    }

    // Trạng thái: chương đang ở là chương đầu tiên còn nút chưa xong; nút đang ở là nút học đầu tiên
    // chưa xong của chương đó.
    let current_chapter = out
        .iter()
        .position(|c| c.nodes.iter().any(|n| !n.star && n.done < n.total));
    let mut current_node = None;
    for (ci, ch) in out.iter_mut().enumerate() {
        ch.status = if Some(ci) == current_chapter {
            STATUS_CURRENT
        } else if ch.nodes.iter().all(|n| n.done >= n.total) {
            STATUS_DONE
        } else {
            STATUS_UPCOMING
        };
        let mut found = false;
        for n in &mut ch.nodes {
            let complete = n.done >= n.total;
            n.status = if complete {
                STATUS_DONE
            } else if !n.star && Some(ci) == current_chapter && !found {
                found = true;
                current_node = Some(n.id.clone());
                STATUS_CURRENT
            } else {
                STATUS_UPCOMING
            };
        }
    }
    Ok(Path {
        chapters: out,
        current_chapter,
        current_node,
        node_size: size,
        units_status: units::status(conn, goal.id, !unit_list.is_empty())?,
    })
}

/// Cắt các mục thành nút: mỗi dãy liền nhau của cùng một Unit là một nút; phần không thuộc Unit chia
/// như [`chunk_entries`].
fn chunk_with_units(entries: &[Entry], size: usize, today: NaiveDate) -> Vec<&[Entry]> {
    let mut out = Vec::new();
    let mut from = 0usize;
    while from < entries.len() {
        let tag = entries[from].unit.map(|(u, _)| u);
        let mut to = from + 1;
        while to < entries.len() && entries[to].unit.map(|(u, _)| u) == tag {
            to += 1;
        }
        match tag {
            Some(_) => out.push(&entries[from..to]),
            None => out.extend(chunk_entries(&entries[from..to], size, today)),
        }
        from = to;
    }
    out
}

fn chapter(
    level: i64,
    floor: i64,
    ch: Chapter,
    size: usize,
    today: NaiveDate,
    index: usize,
    unit_nodes: &[UnitNode],
) -> PathChapter {
    let chunks = chunk_with_units(&ch.entries, size, today);
    let unit_of = |c: &[Entry]| c.first().and_then(|e| e.unit).map(|(u, _)| u);
    // Tên nút; cùng tên trong một chương thì đánh số «phần k» (nút Unit mang tên riêng).
    let kinds: Vec<&'static str> = chunks.iter().map(|c| focus(c)).collect();
    let mut totals: HashMap<&str, usize> = HashMap::new();
    for (i, k) in kinds.iter().enumerate() {
        if unit_of(chunks[i]).is_none() {
            *totals.entry(k).or_default() += 1;
        }
    }
    let mut seen: HashMap<&str, usize> = HashMap::new();
    let mut nodes: Vec<PathNode> = Vec::new();
    let mut group_start = 0usize;
    let mut group_nodes = 0usize;
    let mut cp = 0usize;
    for (i, chunk) in chunks.iter().enumerate() {
        let kind = kinds[i];
        let unit = unit_of(chunk).and_then(|u| unit_nodes.get(u)).cloned();
        let label = match &unit {
            Some(u) => u.title.clone(),
            None => {
                let part = seen.entry(kind).or_default();
                *part += 1;
                let mut label = base_label(kind, level);
                if totals[kind] > 1 {
                    label = format!("{label} · phần {part}");
                }
                label
            }
        };
        let (by, done) = counts(chunk);
        let (start, end) = span(chunk, today);
        let samples = samples_of(chunk);
        nodes.push(PathNode {
            id: format!("c{level}-{}", i + 1),
            kind,
            label,
            star: false,
            chapter_end: false,
            words: by[0],
            grammar: by[1],
            kanji: by[2],
            total: chunk.len(),
            done,
            status: STATUS_UPCOMING,
            start,
            end,
            samples,
            unit,
        });
        let last = i + 1 == chunks.len();
        if last || (i + 1) % CHECKPOINT_EVERY == 0 {
            // Cột mốc: ôn lại cụm nút vừa học; cuối chương thì ôn cả chương.
            let group: Vec<&Entry> = if last {
                ch.entries.iter().collect()
            } else {
                chunks[group_start..=i]
                    .iter()
                    .flat_map(|c| c.iter())
                    .collect()
            };
            let mut by = [0usize; 3];
            for e in &group {
                by[e.kind] += 1;
            }
            let done = group.iter().filter(|e| e.done).count();
            cp += 1;
            let dates: Vec<NaiveDate> = nodes[if last { 0 } else { group_nodes }..]
                .iter()
                .filter(|nd| !nd.star)
                .flat_map(|nd| [nd.start, nd.end])
                .flatten()
                .collect();
            nodes.push(PathNode {
                id: if last {
                    format!("c{level}-end")
                } else {
                    format!("c{level}-m{cp}")
                },
                kind: "checkpoint",
                label: if last {
                    format!("Xong chương N{level}")
                } else {
                    format!("Cột mốc {cp}")
                },
                star: true,
                chapter_end: last,
                words: by[0],
                grammar: by[1],
                kanji: by[2],
                total: group.len(),
                done,
                status: STATUS_UPCOMING,
                start: dates.iter().min().copied(),
                end: dates.iter().max().copied(),
                samples: Vec::new(),
                unit: None,
            });
            group_start = i + 1;
            group_nodes = nodes.len();
        }
    }
    let (mut total, mut done) = ([ch.known[0], ch.known[1], ch.known[2]], [0usize; 3]);
    for e in &ch.entries {
        total[e.kind] += 1;
        done[e.kind] += usize::from(e.done);
    }
    for k in 0..3 {
        done[k] += ch.known[k];
    }
    let dates: BTreeMap<NaiveDate, ()> = nodes
        .iter()
        .flat_map(|nd| [nd.start, nd.end])
        .flatten()
        .map(|d| (d, ()))
        .collect();
    let mut ahead: Vec<i64> = ch
        .entries
        .iter()
        .filter(|e| !e.done)
        .map(|e| entry_day(e, today))
        .filter(|d| *d != i64::MAX)
        .collect();
    ahead.sort_unstable();
    let core_end = (!ahead.is_empty())
        .then(|| ahead[(ahead.len() * 9).div_ceil(10) - 1])
        .map(|d| today + Duration::days(d));
    PathChapter {
        level,
        index,
        title: chapter_title(level, floor),
        status: STATUS_UPCOMING,
        start: dates.keys().next().copied(),
        end: dates.keys().next_back().copied(),
        core_end,
        words_total: total[0],
        words_done: done[0],
        grammar_total: total[1],
        grammar_done: done[1],
        kanji_total: total[2],
        kanji_done: done[2],
        known: ch.known.iter().sum(),
        node_count: nodes.iter().filter(|nd| !nd.star).count(),
        nodes,
    }
}
