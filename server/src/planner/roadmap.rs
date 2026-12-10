//! Lộ trình (Lingora Path, Mốc 5): số thẻ mới mỗi ngày, «học thêm», ngày dự kiến đạt mục tiêu, chặng
//! 2–4 tuần, cột mốc gần nhất 3–7 ngày, các bản lộ trình kèm lý do, cảnh báo bỏ phần thi.
//!
//! Tính hoàn toàn bằng luật từ dữ liệu đã có (trạng thái mục, thẻ ôn, nhật ký, liên kết «cần biết
//! trước», lần chọn) và mục tiêu hiện hành; không gọi AI.
//!
//! Lộ trình «chốt» khi có bản đầu tiên ([`finalize`], sau khảo sát và bài dò). Trước đó (khảo sát còn
//! dở) chưa có màn hình lộ trình và bộ xếp chưa tự chọn bài mới.
//!
//! Bảng: `plan_day` (số thẻ mới của ngày), `plan_extra` («học thêm»), `plan_version` (bản lộ trình).

use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use super::score::{Blocked, Context, Scored};
use super::{
    day_key, day_start_utc, excluded_items, local_day, quick, NEW_KANJI_PER_DAY, NEW_WORDS_PER_DAY,
};
use crate::content::{self, KIND_GRAMMAR, KIND_KANJI, KIND_WORD};
use crate::memory;
use crate::profile;
use crate::profile::goal::{self, Gap, Goal, LevelCoverage};
use crate::{db, motivation};

/// Mỗi thẻ mới tốn khoảng chừng này lượt trả lời (ngày đầu vài lượt, cộng phần ôn những ngày sau).
pub const ANSWERS_PER_NEW_CARD: i64 = 4;
/// Ngày đủ thời gian (từ 15 phút) thì để dành chừng này cho một bài đọc hiểu.
pub const READING_RESERVE_MS: i64 = 180_000;
pub const READING_MIN_MINUTES: i64 = 15;
/// Số thẻ mới tối thiểu mỗi ngày (khi thẻ ôn chưa dồn quá gấp đôi thời gian có).
pub const MIN_NEW_CARDS: i64 = 2;
pub const MAX_NEW_CARDS: i64 = 60;
/// Mỗi lần bấm «học thêm» thêm chừng này mục mới cho ngày đó.
pub const EXTRA_BATCH: i64 = 5;
/// Từ lúc học hết mục mới trong phạm vi tới lúc các mục đó vững (lịch giãn ~1 tuần): ước chừng.
pub const SOLID_LAG_DAYS: i64 = 14;
/// Đủ chừng này ngày từ lúc đặt (hoặc đổi) mục tiêu hiện hành thì nhịp tính theo 7 ngày gần nhất
/// (trước đó: theo kế hoạch của mục tiêu hiện hành).
pub const PACE_WINDOW_DAYS: i64 = 7;
/// Độ dài chặng (ngày).
pub const STAGE_MIN_DAYS: i64 = 14;
pub const STAGE_MAX_DAYS: i64 = 28;
/// Cột mốc gần nhất (ngày).
pub const MILESTONE_MIN_DAYS: i64 = 3;
pub const MILESTONE_MAX_DAYS: i64 = 7;
/// Số bài kế tiếp hiện trên màn hình lộ trình.
pub const NEXT_ITEMS: usize = 10;

/// Loại lần chọn tính là «mục mới» (để đo nhịp học thật).
const INTRO_KINDS: &[&str] = &[
    super::PICK_DAILY,
    super::PICK_DAILY_GRAMMAR,
    super::PICK_LESSON,
    super::PICK_QUICK,
    super::PICK_DOCUMENT,
    super::PICK_KANJI,
];
/// Loại lần chọn tự động theo số thẻ mới của ngày.
const DAILY_KINDS: &[&str] = &[
    super::PICK_DAILY,
    super::PICK_DAILY_GRAMMAR,
    super::PICK_KANJI,
];

// ---------------------------------------------------------------------------------------------
// Số thẻ mới mỗi ngày

/// Số thẻ mới của một ngày.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DailyQuota {
    /// Có mục tiêu (không có: luật cũ, [`NEW_WORDS_PER_DAY`] từ N5 mỗi ngày).
    pub has_goal: bool,
    pub minutes: Option<i64>,
    /// Thời gian mỗi câu (mili giây), theo thời gian trả lời thật.
    pub ms_per_card: i64,
    /// Thẻ ôn (không tính thẻ mới) của ngày lúc tính.
    pub due_reviews: i64,
    pub review_minutes: i64,
    pub reading_minutes: i64,
    /// Tổng thẻ mới dự kiến.
    pub new_cards: i64,
    pub words: i64,
    pub grammar: i64,
    pub kanji: i64,
    /// Mục «học thêm» của ngày (đã cộng vào loại đã nhận suất, xem `extra_by_kind`).
    #[serde(default)]
    pub extra: i64,
    /// «Học thêm» theo loại [từ, mẫu, chữ Hán]: số mục thật sự chọn được của từng loại.
    #[serde(default)]
    pub extra_by_kind: [i64; 3],
    pub note: Option<String>,
}

impl DailyQuota {
    /// Mục mới (từ + mẫu + chữ Hán) của ngày, gồm «học thêm».
    pub fn new_items(&self) -> i64 {
        self.words + self.grammar + self.kanji
    }

    /// Mục mới mỗi ngày theo kế hoạch, không tính «học thêm».
    pub fn planned_items(&self) -> i64 {
        (self.new_items() - self.extra).max(0)
    }

    /// Suất từ, mẫu, chữ Hán mỗi ngày theo kế hoạch: bỏ «học thêm» khỏi đúng loại đã nhận nó.
    pub fn planned_by_kind(&self) -> [i64; 3] {
        let mut k = [self.words, self.grammar, self.kanji];
        for (v, e) in k.iter_mut().zip(self.extra_by_kind) {
            *v = (*v - e).max(0);
        }
        k
    }
}

fn legacy_quota(ms_per_card: i64) -> DailyQuota {
    DailyQuota {
        has_goal: false,
        minutes: None,
        ms_per_card,
        due_reviews: 0,
        review_minutes: 0,
        reading_minutes: 0,
        new_cards: NEW_WORDS_PER_DAY * 2 + NEW_KANJI_PER_DAY,
        words: NEW_WORDS_PER_DAY,
        grammar: 0,
        kanji: NEW_KANJI_PER_DAY,
        extra: 0,
        extra_by_kind: [0; 3],
        note: None,
    }
}

fn minutes_of(ms: i64) -> i64 {
    (ms + 59_999) / 60_000
}

/// Thẻ ôn của ngày (không tính thẻ mới và thẻ của mục vừa chọn hôm nay): thẻ đã ôn hôm nay cộng
/// thẻ còn đến hạn tới hết ngày. Ôn bớt thẻ trong ngày không làm con số giảm.
pub fn review_load(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<i64> {
    let start = day_start_utc(today);
    let end = day_start_utc(today + Duration::days(1));
    let hidden = excluded_items(conn)?;
    let picked: HashSet<i64> = super::picks_on(conn, today)?
        .into_iter()
        .map(|p| p.item_id)
        .collect();
    let mut cards: HashSet<i64> = HashSet::new();
    for c in memory::due_cards(conn, end.max(now))? {
        if c.state != "new" && !hidden.contains(&c.item_id) && !picked.contains(&c.item_id) {
            cards.insert(c.id);
        }
    }
    for a in memory::answers_between(conn, start, end)? {
        if a.state_before != "new" && !hidden.contains(&a.item_id) && !picked.contains(&a.item_id) {
            cards.insert(a.card_id);
        }
    }
    Ok(cards.len() as i64)
}

fn compute_quota(
    conn: &Connection,
    g: &Goal,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<DailyQuota> {
    let recent = memory::recent_response_ms(conn, quick::RESPONSE_SAMPLE)?;
    let spc = quick::seconds_per_card_ms(&recent);
    let due = review_load(conn, now, today)?;
    let budget = g.minutes_per_day * 60_000;
    let review_ms = due * spc;
    let reading_ms = if !g.skips(goal::SKILL_READING) && g.minutes_per_day >= READING_MIN_MINUTES {
        READING_RESERVE_MS
    } else {
        0
    };
    let left = budget - review_ms - reading_ms;
    let backlog = review_ms > 2 * budget;
    let mut cards = if left > 0 {
        left / (spc * ANSWERS_PER_NEW_CARD)
    } else {
        0
    };
    if !backlog {
        cards = cards.max(MIN_NEW_CARDS);
    }
    cards = cards.min(MAX_NEW_CARDS);
    let vocab = !g.skips(goal::SKILL_VOCABULARY);
    // Chữ Hán có suất riêng, không phụ thuộc từ vựng (mục tiêu tập trung chữ Hán vẫn có chữ mới).
    let kanji_on = !g.skips(goal::SKILL_KANJI) && content::count_items(conn, KIND_KANJI)? > 0;
    let grammar_on = !g.skips(goal::SKILL_GRAMMAR) && content::count_items(conn, KIND_GRAMMAR)? > 0;
    let mut kanji = if kanji_on {
        (cards / 5).min(NEW_KANJI_PER_DAY)
    } else {
        0
    };
    let mut grammar = if grammar_on {
        (cards / 5).max(i64::from(cards >= 3))
    } else {
        0
    };
    let word_cards = (cards - kanji - grammar).max(0);
    let words = if vocab {
        (word_cards / 2).max(i64::from(cards > 0))
    } else {
        // Tạm bỏ từ vựng: phần của từ chia cho mẫu ngữ pháp và chữ Hán (mỗi mục một thẻ).
        match (grammar_on, kanji_on) {
            (true, true) => {
                let k = word_cards / 2;
                kanji += k;
                grammar += word_cards - k;
            }
            (true, false) => grammar += word_cards,
            (false, true) => kanji += word_cards,
            (false, false) => {}
        }
        0
    };
    let note = if backlog {
        Some(format!(
            "Thẻ ôn đang dồn (khoảng {} phút, quá gấp đôi {} phút mỗi ngày): hôm nay không thêm bài mới để kịp ôn.",
            minutes_of(review_ms),
            g.minutes_per_day
        ))
    } else if left <= 0 {
        Some("Thẻ ôn chiếm gần hết thời gian hôm nay: chỉ thêm ít bài mới.".to_string())
    } else {
        None
    };
    Ok(DailyQuota {
        has_goal: true,
        minutes: Some(g.minutes_per_day),
        ms_per_card: spc,
        due_reviews: due,
        review_minutes: minutes_of(review_ms),
        reading_minutes: minutes_of(reading_ms),
        new_cards: cards,
        words,
        grammar,
        kanji,
        extra: 0,
        extra_by_kind: [0; 3],
        note,
    })
}

/// Số «học thêm» của ngày.
pub fn extra_on(conn: &Connection, today: NaiveDate) -> Result<i64> {
    Ok(extra_by_kind(conn, today)?.iter().sum())
}

/// Số «học thêm» của ngày theo loại [từ, mẫu, chữ Hán].
pub fn extra_by_kind(conn: &Connection, today: NaiveDate) -> Result<[i64; 3]> {
    Ok(conn.query_row(
        "SELECT COALESCE(SUM(words), 0), COALESCE(SUM(grammar), 0), COALESCE(SUM(kanji), 0)
         FROM plan_extra WHERE local_day = ?1",
        [day_key(today)],
        |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?]),
    )?)
}

/// Số thẻ mới của ngày `today`. Có mục tiêu: tính một lần đầu ngày rồi giữ (tính lại khi mục tiêu
/// đổi); không có: luật cũ. Cộng thêm các lần «học thêm» của ngày.
pub fn daily_quota(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<DailyQuota> {
    let extra = extra_by_kind(conn, today)?;
    let mut q = match goal::current_goal(conn)? {
        None => {
            let recent = memory::recent_response_ms(conn, quick::RESPONSE_SAMPLE)?;
            legacy_quota(quick::seconds_per_card_ms(&recent))
        }
        Some(g) => {
            let stored: Option<(i64, String)> = conn
                .query_row(
                    "SELECT goal_id, quota FROM plan_day WHERE local_day = ?1",
                    [day_key(today)],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            match stored
                .filter(|(gid, _)| *gid == g.id)
                .and_then(|(_, q)| serde_json::from_str::<DailyQuota>(&q).ok())
            {
                Some(q) => q,
                None => {
                    let q = compute_quota(conn, &g, now, today)?;
                    conn.execute(
                        "INSERT INTO plan_day (local_day, goal_id, quota, created_at) VALUES (?1, ?2, ?3, ?4)
                         ON CONFLICT (local_day) DO UPDATE SET goal_id = excluded.goal_id,
                             quota = excluded.quota, created_at = excluded.created_at",
                        params![day_key(today), g.id, serde_json::to_string(&q)?, db::ts(now)],
                    )?;
                    q
                }
            }
        }
    };
    q.extra = extra.iter().sum();
    q.extra_by_kind = extra;
    q.words += extra[0];
    q.grammar += extra[1];
    q.kanji += extra[2];
    Ok(q)
}

/// Kết quả một lần bấm «Học thêm».
pub const EXTRA_ADDED: &str = "added";
/// Không còn mục mới nào hợp lệ (đã học hết, đã biết hết, hoặc loại còn lại đang tạm bỏ).
pub const EXTRA_NONE: &str = "none";
/// Có mục tiêu mà lộ trình chưa chốt (khảo sát và bài dò còn dở): chưa tự xếp bài mới.
pub const EXTRA_SURVEY_PENDING: &str = "survey_pending";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Extra {
    /// `added`, `none` hoặc `survey_pending`.
    pub status: &'static str,
    /// Id các mục vừa chọn thêm.
    pub added: Vec<i64>,
    /// Số mục chọn thêm theo loại [từ, mẫu, chữ Hán].
    pub by_kind: [i64; 3],
    pub message: String,
}

/// Số ứng viên còn chọn được của từng loại [từ, mẫu, chữ Hán] (cùng luật bộ xếp đang dùng).
fn available_by_kind(conn: &Connection, g: Option<&Goal>) -> Result<[i64; 3]> {
    Ok(match g {
        Some(g) => {
            let ctx = Context::load(conn, g)?;
            let n = |k: &str| ctx.candidates(k).0.len() as i64;
            [n(KIND_WORD), n(KIND_GRAMMAR), n(KIND_KANJI)]
        }
        None => {
            let touched = profile::touched_items(conn)?;
            let words = content::word_candidates(conn, content::LANG_JA, super::START_LEVEL, true)?
                .iter()
                .filter(|w| !touched.contains(&w.item_id))
                .count() as i64;
            [words, 0, 0]
        }
    })
}

/// Chia một lô «học thêm» `batch` mục cho các loại còn ứng viên: loại đang có suất mỗi ngày trước
/// (từ, mẫu, chữ Hán), rồi tới loại khác còn ứng viên; mỗi loại không quá số ứng viên của nó.
pub fn allocate_extra(batch: i64, planned: [i64; 3], available: [i64; 3]) -> [i64; 3] {
    let mut out = [0; 3];
    let mut left = batch.max(0);
    let order = (0..3)
        .filter(|&i| planned[i] > 0)
        .chain((0..3).filter(|&i| planned[i] <= 0));
    for i in order {
        let take = left.min(available[i].max(0));
        out[i] = take;
        left -= take;
    }
    out
}

fn picked_by_kind(conn: &Connection, today: NaiveDate) -> Result<[i64; 3]> {
    let mut out = [0; 3];
    for (v, kind) in out.iter_mut().zip(DAILY_KINDS) {
        *v = super::picked_kind_on(conn, today, kind)?;
    }
    Ok(out)
}

/// «Học thêm»: thêm tối đa [`EXTRA_BATCH`] mục mới cho hôm nay rồi chọn ngay, trong một giao dịch.
/// Lô chia cho các loại còn ứng viên ([`allocate_extra`]); chỉ ghi vào `plan_extra` số mục thật sự
/// chọn được, nên bấm nhiều lần khi đã hết mục không làm số thẻ mới của ngày phình ra. Lộ trình chưa
/// chốt hoặc không còn mục nào: không ghi gì, trả trạng thái rõ ràng.
pub fn add_extra(conn: &mut Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<Extra> {
    let tx = conn.transaction()?;
    let g = goal::current_goal(&tx)?;
    if g.is_some() && !finalized(&tx)? {
        return Ok(Extra {
            status: EXTRA_SURVEY_PENDING,
            added: Vec::new(),
            by_kind: [0; 3],
            message: "Lộ trình chưa chốt: làm xong khảo sát và bài dò trước khi học thêm."
                .to_string(),
        });
    }
    // Chỗ trống thường của hôm nay chọn trước, để lô «học thêm» chỉ tính phần vượt suất.
    let mut added = super::top_up_in(&tx, now, today)?;
    let quota = daily_quota(&tx, now, today)?;
    let alloc = allocate_extra(
        EXTRA_BATCH,
        quota.planned_by_kind(),
        available_by_kind(&tx, g.as_ref())?,
    );
    let total: i64 = alloc.iter().sum();
    let mut used = [0; 3];
    if total > 0 {
        tx.execute(
            "INSERT INTO plan_extra (local_day, amount, words, grammar, kanji, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                day_key(today),
                total,
                alloc[0],
                alloc[1],
                alloc[2],
                db::ts(now)
            ],
        )?;
        let row = tx.last_insert_rowid();
        let before = picked_by_kind(&tx, today)?;
        added.extend(super::top_up_in(&tx, now, today)?);
        let after = picked_by_kind(&tx, today)?;
        for i in 0..3 {
            used[i] = (after[i] - before[i]).clamp(0, alloc[i]);
        }
        let n: i64 = used.iter().sum();
        if n == 0 {
            tx.execute("DELETE FROM plan_extra WHERE id = ?1", [row])?;
        } else if used != alloc {
            tx.execute(
                "UPDATE plan_extra SET amount = ?2, words = ?3, grammar = ?4, kanji = ?5
                 WHERE id = ?1",
                params![row, n, used[0], used[1], used[2]],
            )?;
        }
    }
    tx.commit()?;
    let n: i64 = used.iter().sum();
    let (status, message) = if n > 0 {
        let mut parts = Vec::new();
        for (count, label) in used.iter().zip(["từ", "mẫu ngữ pháp", "chữ Hán"]) {
            if *count > 0 {
                parts.push(format!("{count} {label}"));
            }
        }
        (
            EXTRA_ADDED,
            format!("Đã thêm {} mới cho hôm nay.", parts.join(", ")),
        )
    } else {
        (
            EXTRA_NONE,
            "Chưa có mục mới phù hợp để học thêm: các mục trong phạm vi đã học hoặc đã biết, hoặc đang tạm bỏ."
                .to_string(),
        )
    };
    Ok(Extra {
        status,
        added,
        by_kind: used,
        message,
    })
}

// ---------------------------------------------------------------------------------------------
// Cảnh báo bỏ phần thi

/// Một phần thi JLPT có điểm sàn và các kỹ năng của app thuộc phần đó.
struct Section {
    name: &'static str,
    skills: &'static [&'static str],
    pass_mark: &'static str,
}

/// Phần thi theo cấp. Nguồn: quy định chấm điểm công khai của JLPT (jlpt.jp, mục «Scoring»): N1–N3
/// có ba phần tính điểm, mỗi phần 0–60 điểm, điểm sàn 19; N4–N5 gộp «Kiến thức ngôn ngữ (chữ, từ
/// vựng, ngữ pháp)・Đọc hiểu» 0–120 điểm, điểm sàn 38, và «Nghe hiểu» 0–60, điểm sàn 19. Không đạt
/// điểm sàn một phần là trượt dù tổng điểm đủ. Ghi cứng ở đây; sếp nên xem lại khi quy định đổi.
fn sections(level: i64) -> Vec<Section> {
    if level >= 4 {
        vec![
            Section {
                name: "Kiến thức ngôn ngữ và Đọc hiểu",
                skills: &[
                    goal::SKILL_VOCABULARY,
                    goal::SKILL_KANJI,
                    goal::SKILL_GRAMMAR,
                    goal::SKILL_READING,
                ],
                pass_mark: "38/120",
            },
            Section {
                name: "Nghe hiểu",
                skills: &[goal::SKILL_LISTENING],
                pass_mark: "19/60",
            },
        ]
    } else {
        vec![
            Section {
                name: "Kiến thức ngôn ngữ (chữ, từ vựng, ngữ pháp)",
                skills: &[
                    goal::SKILL_VOCABULARY,
                    goal::SKILL_KANJI,
                    goal::SKILL_GRAMMAR,
                ],
                pass_mark: "19/60",
            },
            Section {
                name: "Đọc hiểu",
                skills: &[goal::SKILL_READING],
                pass_mark: "19/60",
            },
            Section {
                name: "Nghe hiểu",
                skills: &[goal::SKILL_LISTENING],
                pass_mark: "19/60",
            },
        ]
    }
}

/// Cảnh báo khi mục tiêu là thi JLPT mà sếp bỏ hẳn một phần thi có điểm sàn. Mục tiêu khác: rỗng.
pub fn exam_warnings(g: &Goal) -> Vec<String> {
    if g.kind != goal::GOAL_JLPT {
        return Vec::new();
    }
    let level = g.floor_level();
    sections(level)
        .into_iter()
        .filter(|s| s.skills.iter().all(|k| g.skips(k)))
        .map(|s| {
            format!(
                "Sếp đang bỏ hẳn phần thi «{}» của N{level}. Phần này có điểm sàn {}: không đạt điểm sàn một phần là trượt dù tổng điểm đủ.",
                s.name, s.pass_mark
            )
        })
        .collect()
}

/// Ghi chú về kỹ năng (không phải cảnh báo): bỏ một phần của phần thi, phần app chưa có bài luyện.
pub fn skill_notes(g: &Goal) -> Vec<String> {
    let mut out = Vec::new();
    if g.kind == goal::GOAL_JLPT {
        for s in sections(g.floor_level()) {
            let skipped: Vec<&str> = s
                .skills
                .iter()
                .filter(|k| g.skips(k))
                .filter_map(|k| goal::skill_label(k))
                .collect();
            if !skipped.is_empty() && skipped.len() < s.skills.len() {
                out.push(format!(
                    "Tạm bỏ {} sẽ mất điểm ở phần «{}».",
                    skipped.join(", "),
                    s.name
                ));
            }
        }
        if !g.skips(goal::SKILL_LISTENING) {
            out.push("App chưa có bài luyện nghe: phần Nghe hiểu cần luyện ngoài app.".to_string());
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Nhịp học và ngày dự kiến

/// Mục từng được chọn làm bài mới (các loại [`INTRO_KINDS`]).
fn introduced_items(conn: &Connection) -> Result<HashSet<i64>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT DISTINCT item_id FROM plan_pick WHERE kind IN ({})",
        INTRO_KINDS
            .iter()
            .map(|k| format!("'{k}'"))
            .collect::<Vec<_>>()
            .join(", ")
    ))?;
    let rows = stmt.query_map([], |r| r.get::<_, i64>(0))?;
    let mut out = HashSet::new();
    for row in rows {
        out.insert(row?);
    }
    Ok(out)
}

/// Số mục mới thật sự học mỗi ngày trong khoảng [from, to]: mục được chọn làm bài mới, tính vào ngày
/// của lượt trả lời đầu tiên. Mục mới chỉ được xếp (mở Hôm nay rồi thoát) mà chưa trả lời thì không
/// tính.
pub fn introduced_by_day(
    conn: &Connection,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<BTreeMap<NaiveDate, i64>> {
    let intro = introduced_items(conn)?;
    let mut out = BTreeMap::new();
    for (id, at) in memory::first_answer_by_item(conn)? {
        let d = local_day(at);
        if d >= from && d <= to && intro.contains(&id) {
            *out.entry(d).or_insert(0) += 1;
        }
    }
    Ok(out)
}

/// Nhịp học: số mục mới mỗi ngày dùng để tính ngày dự kiến.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pace {
    pub per_day: f64,
    /// `planned` (theo kế hoạch của mục tiêu hiện hành, chưa đủ 7 ngày học thật từ lúc đặt hoặc đổi)
    /// hoặc `observed` (7 ngày gần nhất).
    pub basis: String,
    pub planned: i64,
    pub observed: f64,
}

/// Nhịp học. Tính từ ngày đặt mục tiêu hiện hành (`g.created_at`): đổi mục tiêu hoặc số phút thì nhịp
/// theo kế hoạch mới ngay, không giữ nhịp của ngân sách cũ.
pub fn pace(conn: &Connection, g: &Goal, quota: &DailyQuota, today: NaiveDate) -> Result<Pace> {
    let planned = quota.planned_items().max(1);
    let start = db::parse_ts(&g.created_at)
        .map(local_day)
        .unwrap_or(today)
        .min(today);
    let days = (today - start).num_days() + 1;
    if days >= PACE_WINDOW_DAYS {
        let from = today - Duration::days(PACE_WINDOW_DAYS - 1);
        let n: i64 = introduced_by_day(conn, from, today)?.values().sum();
        let observed = n as f64 / PACE_WINDOW_DAYS as f64;
        return Ok(Pace {
            per_day: observed,
            basis: "observed".into(),
            planned,
            observed,
        });
    }
    let n: i64 = introduced_by_day(conn, start, today)?.values().sum();
    let observed = n as f64 / days as f64;
    Ok(Pace {
        per_day: planned as f64,
        basis: "planned".into(),
        planned,
        observed,
    })
}

/// Ngày dự kiến đạt mục tiêu.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Eta {
    /// Mục trong phạm vi chưa học (từ, mẫu, chữ Hán).
    pub remaining_words: usize,
    pub remaining_grammar: usize,
    pub remaining_kanji: usize,
    /// Ngày học hết mục mới trong phạm vi.
    pub intro_done: Option<NaiveDate>,
    /// Ngày dự kiến đạt mục tiêu (học hết + khoảng [`SOLID_LAG_DAYS`] ngày để vững).
    pub date: Option<NaiveDate>,
    pub note: String,
    /// Có ngày thi: có kịp không.
    pub fits_exam: Option<bool>,
}

/// Số từ, mẫu, chữ Hán mới hôm nay còn chọn được: suất từng loại trừ số đã chọn của loại đó (cùng
/// cách bộ xếp tính chỗ trống khi chọn bài mới).
fn today_rooms(conn: &Connection, quota: &DailyQuota, today: NaiveDate) -> Result<[i64; 3]> {
    let mut out = [quota.words, quota.grammar, quota.kanji];
    for (room, kind) in out.iter_mut().zip(DAILY_KINDS) {
        *room = (*room - super::picked_kind_on(conn, today, kind)?).max(0);
    }
    Ok(out)
}

fn eta(
    conn: &Connection,
    g: &Goal,
    ctx: &Context,
    quota: &DailyQuota,
    pace: &Pace,
    today: NaiveDate,
) -> Result<Eta> {
    let rw = ctx.remaining(KIND_WORD);
    let rg = ctx.remaining(KIND_GRAMMAR);
    let rk = ctx.remaining(KIND_KANJI);
    let remaining = (rw + rg + rk) as i64;
    // Bộ xếp giao theo suất từng loại, nên mỗi loại học hết theo nhịp riêng: nhịp chung chia theo tỉ
    // lệ suất kế hoạch của loại. Loại còn mục mà không có suất thì không bao giờ học hết.
    let rooms = today_rooms(conn, quota, today)?;
    let planned = quota.planned_by_kind();
    let planned_sum: i64 = planned.iter().sum();
    let kind_names = ["từ", "mẫu", "chữ Hán"];
    let mut days_needed = 0i64;
    let mut no_quota = Vec::new();
    for (i, left) in [rw, rg, rk].into_iter().enumerate() {
        let after = (left as i64 - rooms[i]).max(0);
        if after == 0 {
            continue;
        }
        let rate = if planned_sum > 0 {
            pace.per_day * planned[i] as f64 / planned_sum as f64
        } else {
            0.0
        };
        if rate <= 0.0 {
            no_quota.push(format!("{left} {}", kind_names[i]));
        } else {
            days_needed = days_needed.max((after as f64 / rate).ceil() as i64);
        }
    }
    let (intro_done, date, note) = if remaining == 0 {
        (
            Some(today),
            Some(today + Duration::days(SOLID_LAG_DAYS)),
            "Đã bắt đầu học mọi mục trong phạm vi; ước thêm khoảng 2 tuần để các mục vững."
                .to_string(),
        )
    } else if pace.per_day <= 0.0 {
        (
            None,
            None,
            "Chưa ước được: 7 ngày qua chưa học mục mới nào.".to_string(),
        )
    } else if !no_quota.is_empty() {
        (
            None,
            None,
            format!(
                "Chưa ước được: còn {} chưa học trong phạm vi nhưng số phút mỗi ngày chưa đủ chỗ cho loại này (suất mỗi ngày bằng 0). Tăng số phút mỗi ngày hoặc tạm bỏ kỹ năng đó.",
                no_quota.join(", ")
            ),
        )
    } else {
        let done = today + Duration::days(days_needed);
        let basis = if pace.basis == "observed" {
            format!(
                "nhịp thật 7 ngày gần nhất ({:.1} mục mới mỗi ngày)",
                pace.per_day
            )
        } else {
            format!(
                "kế hoạch {} mục mới mỗi ngày (chưa đủ 7 ngày học thật để tính theo nhịp thật)",
                pace.per_day.round() as i64
            )
        };
        (
            Some(done),
            Some(done + Duration::days(SOLID_LAG_DAYS)),
            format!(
                "Còn {rw} từ, {rg} mẫu và {rk} chữ Hán chưa học trong phạm vi; theo {basis} thì học hết vào {}, cộng khoảng 2 tuần để vững. Danh sách JLPT là của cộng đồng nên tổng số mục có thể lệch.",
                done.format("%d/%m/%Y")
            ),
        )
    };
    let fits_exam = match (g.exam_date, date) {
        (Some(exam), Some(d)) => Some(d <= exam),
        (Some(_), None) => Some(false),
        _ => None,
    };
    Ok(Eta {
        remaining_words: rw,
        remaining_grammar: rg,
        remaining_kanji: rk,
        intro_done,
        date,
        note,
        fits_exam,
    })
}

/// Ngày dự kiến đạt mục tiêu hiện hành (cho lần rà hằng tuần); `None` khi chưa có mục tiêu hoặc chưa
/// ước được.
pub fn roadmap_eta(
    conn: &Connection,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Option<NaiveDate>> {
    let Some(g) = goal::current_goal(conn)? else {
        return Ok(None);
    };
    let quota = daily_quota(conn, now, today)?;
    let ctx = Context::load(conn, &g)?;
    let pace = pace(conn, &g, &quota, today)?;
    Ok(eta(conn, &g, &ctx, &quota, &pace, today)?.date)
}

// ---------------------------------------------------------------------------------------------
// Chặng và cột mốc

/// Một chặng 2–4 tuần (lưu trong bản lộ trình).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StagePlan {
    pub name: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
    /// Mục của chặng theo thứ tự dự kiến học.
    pub items: Vec<i64>,
}

/// Ghép các loại (danh sách id, số mục mỗi ngày) theo tỉ lệ số mục mới mỗi ngày của từng loại, giữ
/// thứ tự trong từng loại. Loại có tỉ lệ 0 xếp sau cùng.
fn merge_order(lists: &[(Vec<i64>, i64)]) -> Vec<i64> {
    let total: usize = lists.iter().map(|(l, _)| l.len()).sum();
    let mut idx = vec![0usize; lists.len()];
    let mut out = Vec::with_capacity(total);
    while out.len() < total {
        let key = |i: usize| -> (u8, f64) {
            let w = lists[i].1;
            if w > 0 {
                (0, (idx[i] as f64 + 1.0) / w as f64)
            } else {
                (1, idx[i] as f64)
            }
        };
        let pick = (0..lists.len())
            .filter(|&i| idx[i] < lists[i].0.len())
            .min_by(|&a, &b| {
                let (ka, kb) = (key(a), key(b));
                ka.0.cmp(&kb.0).then(ka.1.total_cmp(&kb.1)).then(a.cmp(&b))
            });
        let Some(i) = pick else { break };
        out.push(lists[i].0[idx[i]]);
        idx[i] += 1;
    }
    out
}

/// Thứ tự học dự kiến của mọi mục mới trong phạm vi: từ, mẫu (mẫu đang chờ mẫu cần biết trước xếp
/// sau, mở khi mẫu kia vững) và chữ Hán, ghép theo số mục mới mỗi ngày của từng loại.
fn learning_order(ctx: &Context, quota: &DailyQuota) -> Vec<i64> {
    let ids = |v: Vec<Scored>| -> Vec<i64> { v.into_iter().map(|s| s.item.id).collect() };
    let (words, _) = ctx.candidates(KIND_WORD);
    let (grammar, blocked) = ctx.candidates(KIND_GRAMMAR);
    let (kanji, _) = ctx.candidates(KIND_KANJI);
    let mut grammar_ids = ids(grammar);
    grammar_ids.extend(blocked.iter().map(|b| b.item_id));
    merge_order(&[
        (ids(words), quota.words),
        (grammar_ids, quota.grammar),
        (ids(kanji), quota.kanji),
    ])
}

fn stage_name(ctx: &Context, items: &[i64], floor: i64) -> String {
    if items.is_empty() {
        return "Ôn và củng cố".to_string();
    }
    let n = items.len();
    let gaps = items.iter().filter(|i| ctx.is_gap(**i)).count();
    let docs = items.iter().filter(|i| ctx.is_document(**i)).count();
    let mut levels: BTreeMap<i64, usize> = BTreeMap::new();
    for i in items {
        if let Some(l) = ctx.level_of(*i) {
            *levels.entry(l).or_default() += 1;
        }
    }
    let level = levels
        .iter()
        .max_by_key(|(l, c)| (**c, **l))
        .map(|(l, _)| *l);
    if gaps * 2 >= n {
        format!("Lấp lỗ hổng N{}", level.unwrap_or(floor))
    } else if docs * 2 >= n {
        "Từ và mẫu trong tài liệu của sếp".to_string()
    } else {
        match level {
            Some(5) if floor < 5 => "Củng cố nền tảng N5".to_string(),
            Some(l) if l == floor => format!("Trọng tâm N{l}"),
            Some(l) => format!("Mở rộng N{l}"),
            None => "Mục ngoài danh sách JLPT".to_string(),
        }
    }
}

/// Dựng chặng cho phần còn lại của lộ trình, từ hôm nay: thứ tự học dự kiến chia theo nhịp, mỗi chặng
/// 14–28 ngày.
fn build_stages(order: &[i64], ctx: &Context, pace: &Pace, today: NaiveDate) -> Vec<StagePlan> {
    if order.is_empty() || pace.per_day <= 0.0 {
        return Vec::new();
    }
    let per_day = pace.per_day.max(0.1);
    let total_days = ((order.len() as f64) / per_day).ceil().max(1.0) as i64;
    let n = ((total_days + STAGE_MAX_DAYS - 1) / STAGE_MAX_DAYS).max(1);
    let len = ((total_days + n - 1) / n).max(STAGE_MIN_DAYS);
    let mut stages = Vec::new();
    let floor = ctx.goal.floor_level();
    let mut idx = 0usize;
    let mut s = 0i64;
    while idx < order.len() {
        let end_day = (s + 1) * len;
        let mut items = Vec::new();
        while idx < order.len() && (((idx as f64) / per_day).floor() as i64) < end_day {
            items.push(order[idx]);
            idx += 1;
        }
        let start = today + Duration::days(s * len);
        stages.push(StagePlan {
            name: stage_name(ctx, &items, floor),
            start,
            end: start + Duration::days(len - 1),
            items,
        });
        s += 1;
    }
    stages
}

/// Một chặng như màn hình cần: tên, ngày, tiến độ (số mục của chặng đã học thật — có lượt trả lời —
/// hoặc đã xác nhận biết, đã thuộc, đã bỏ; mục chỉ mới được xếp thì chưa tính).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StageView {
    pub index: usize,
    pub name: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
    pub words_total: usize,
    pub words_done: usize,
    pub grammar_total: usize,
    pub grammar_done: usize,
    pub kanji_total: usize,
    pub kanji_done: usize,
    pub current: bool,
    pub done: bool,
}

/// Cột mốc gần nhất (3–7 ngày).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Milestone {
    pub title: String,
    pub stage: String,
    pub days: i64,
    pub due: NaiveDate,
    pub words: usize,
    pub grammar: usize,
    pub kanji: usize,
}

/// Mục coi là «đã làm» trong chặng: có lượt trả lời, hoặc trạng thái «đã biết», «đã thuộc», «bỏ».
fn resolved_items(conn: &Connection) -> Result<HashSet<i64>> {
    let mut out: HashSet<i64> = memory::first_answer_by_item(conn)?.into_keys().collect();
    for (id, st) in goal::all_states(conn)? {
        if st != profile::ItemState::Learning {
            out.insert(id);
        }
    }
    Ok(out)
}

fn stage_views(conn: &Connection, stages: &[StagePlan]) -> Result<(Vec<StageView>, Vec<Vec<i64>>)> {
    let touched = resolved_items(conn)?;
    let kinds = content::item_kinds(conn)?;
    let mut views = Vec::new();
    let mut rest = Vec::new();
    let mut current_set = false;
    for (i, s) in stages.iter().enumerate() {
        let (mut wt, mut wd, mut gt, mut gd, mut kt, mut kd) = (0, 0, 0, 0, 0, 0);
        let mut left = Vec::new();
        for id in &s.items {
            let done = touched.contains(id);
            match kinds.get(id).map(String::as_str) {
                Some(KIND_WORD) => {
                    wt += 1;
                    wd += usize::from(done);
                }
                Some(KIND_GRAMMAR) => {
                    gt += 1;
                    gd += usize::from(done);
                }
                Some(KIND_KANJI) => {
                    kt += 1;
                    kd += usize::from(done);
                }
                _ => continue,
            }
            if !done {
                left.push(*id);
            }
        }
        let done = left.is_empty();
        let current = !done && !current_set;
        current_set |= current;
        views.push(StageView {
            index: i,
            name: s.name.clone(),
            start: s.start,
            end: s.end,
            words_total: wt,
            words_done: wd,
            grammar_total: gt,
            grammar_done: gd,
            kanji_total: kt,
            kanji_done: kd,
            current,
            done,
        });
        rest.push(left);
    }
    Ok((views, rest))
}

fn milestone(
    conn: &Connection,
    views: &[StageView],
    rest: &[Vec<i64>],
    pace: &Pace,
    today: NaiveDate,
) -> Result<Option<Milestone>> {
    let Some(cur) = views.iter().position(|v| v.current) else {
        return Ok(None);
    };
    let left = &rest[cur];
    let per_day = pace.per_day.max(0.1);
    let days = ((left.len() as f64) / per_day)
        .ceil()
        .clamp(MILESTONE_MIN_DAYS as f64, MILESTONE_MAX_DAYS as f64) as i64;
    let take = ((per_day * days as f64).ceil() as usize).min(left.len());
    let kinds = content::item_kinds(conn)?;
    let count = |kind: &str| {
        left[..take]
            .iter()
            .filter(|i| kinds.get(i).map(String::as_str) == Some(kind))
            .count()
    };
    let (words, grammar, kanji) = (count(KIND_WORD), count(KIND_GRAMMAR), count(KIND_KANJI));
    let mut parts = Vec::new();
    if words > 0 {
        parts.push(format!("{words} từ"));
    }
    if grammar > 0 {
        parts.push(format!("{grammar} mẫu ngữ pháp"));
    }
    if kanji > 0 {
        parts.push(format!("{kanji} chữ Hán"));
    }
    let what = match parts.len() {
        0 => "0 mục".to_string(),
        1 => parts.remove(0),
        _ => {
            let last = parts.pop().unwrap_or_default();
            format!("{} và {last}", parts.join(", "))
        }
    };
    let name = &views[cur].name;
    let title = if take == left.len() {
        format!("Còn {what} để xong chặng «{name}»")
    } else {
        format!("Học thêm {what} của chặng «{name}»")
    };
    Ok(Some(Milestone {
        title,
        stage: name.clone(),
        days,
        due: today + Duration::days(days),
        words,
        grammar,
        kanji,
    }))
}

// ---------------------------------------------------------------------------------------------
// Bản lộ trình

/// Ảnh chụp lưu trong `plan_version.snapshot`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub goal_id: i64,
    pub goal_label: String,
    pub minutes_per_day: i64,
    pub eta: Option<NaiveDate>,
    pub pace_per_day: f64,
    pub words_per_day: i64,
    pub grammar_per_day: i64,
    #[serde(default)]
    pub kanji_per_day: i64,
    pub stages: Vec<StagePlan>,
    /// Bài kế tiếp lúc lập (id).
    pub next_items: Vec<i64>,
    pub warnings: Vec<String>,
}

/// Một bản lộ trình (không kèm danh sách mục của chặng).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VersionView {
    pub id: i64,
    pub created_at: String,
    pub reason: String,
    pub goal_label: String,
    pub minutes_per_day: i64,
    pub eta: Option<NaiveDate>,
    pub pace_per_day: f64,
    pub stages: Vec<String>,
    pub next_items: Vec<String>,
}

fn latest_snapshot(conn: &Connection) -> Result<Option<(i64, Snapshot)>> {
    let row: Option<(i64, String)> = conn
        .query_row(
            "SELECT id, snapshot FROM plan_version ORDER BY id DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    Ok(row.and_then(|(id, s)| serde_json::from_str(&s).ok().map(|s| (id, s))))
}

/// Mọi bản lộ trình, mới trước.
pub fn versions(conn: &Connection) -> Result<Vec<VersionView>> {
    let mut stmt =
        conn.prepare("SELECT id, created_at, reason, snapshot FROM plan_version ORDER BY id DESC")?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, created_at, reason, snap) = row?;
        let Ok(s) = serde_json::from_str::<Snapshot>(&snap) else {
            continue;
        };
        let mut next = Vec::new();
        for i in &s.next_items {
            next.push(item_text(conn, *i)?);
        }
        out.push(VersionView {
            id,
            created_at,
            reason,
            goal_label: s.goal_label,
            minutes_per_day: s.minutes_per_day,
            eta: s.eta,
            pace_per_day: s.pace_per_day,
            stages: s.stages.iter().map(|x| x.name.clone()).collect(),
            next_items: next,
        });
    }
    Ok(out)
}

/// Số bản lộ trình.
pub fn version_count(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row("SELECT COUNT(*) FROM plan_version", [], |r| r.get(0))?)
}

fn item_text(conn: &Connection, id: i64) -> Result<String> {
    let key = content::item_key(conn, id)?.unwrap_or_default();
    Ok(
        if content::item_kind(conn, id)?.as_deref() == Some(KIND_WORD) {
            content::split_word_key(&key).0
        } else {
            key
        },
    )
}

/// Lập (lại) lộ trình theo mục tiêu hiện hành và lưu một bản mới kèm lý do. Bản trước vẫn giữ.
/// Trả id bản mới; `None` khi chưa có mục tiêu.
pub fn save_version(
    conn: &Connection,
    reason: &str,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Option<i64>> {
    let Some(g) = goal::current_goal(conn)? else {
        return Ok(None);
    };
    let quota = daily_quota(conn, now, today)?;
    let ctx = Context::load(conn, &g)?;
    let pace = pace(conn, &g, &quota, today)?;
    let eta = eta(conn, &g, &ctx, &quota, &pace, today)?;
    let stages = build_stages(&learning_order(&ctx, &quota), &ctx, &pace, today);
    let next = next_items(&ctx, &quota, today_rooms(conn, &quota, today)?, today);
    let snap = Snapshot {
        goal_id: g.id,
        goal_label: g.label(),
        minutes_per_day: g.minutes_per_day,
        eta: eta.date,
        pace_per_day: (pace.per_day * 10.0).round() / 10.0,
        words_per_day: quota.words,
        grammar_per_day: quota.grammar,
        kanji_per_day: quota.kanji,
        stages,
        next_items: next.iter().map(|(s, _)| s.item.id).collect(),
        warnings: exam_warnings(&g),
    };
    conn.execute(
        "INSERT INTO plan_version (goal_id, reason, snapshot, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![g.id, reason, serde_json::to_string(&snap)?, db::ts(now)],
    )?;
    Ok(Some(conn.last_insert_rowid()))
}

/// Lộ trình đã chốt (đã có ít nhất một bản). Có mục tiêu mà chưa chốt: khảo sát và bài dò còn dở.
pub fn finalized(conn: &Connection) -> Result<bool> {
    Ok(version_count(conn)? > 0)
}

/// Chốt lộ trình sau khảo sát và bài dò: lập bản đầu tiên theo mục tiêu hiện hành và kết quả bài dò
/// (số thẻ mới của hôm nay tính lại từ đầu). Đã chốt rồi thì giữ nguyên. Trả id bản mới nhất; `None`
/// khi chưa có mục tiêu.
pub fn finalize(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<Option<i64>> {
    if goal::current_goal(conn)?.is_none() {
        return Ok(None);
    }
    if finalized(conn)? {
        return Ok(conn.query_row("SELECT MAX(id) FROM plan_version", [], |r| r.get(0))?);
    }
    conn.execute(
        "DELETE FROM plan_day WHERE local_day = ?1",
        [day_key(today)],
    )?;
    save_version(conn, "Chốt lộ trình sau khảo sát và bài dò", now, today)
}

/// Đặt hoặc đổi mục tiêu (hoặc thời gian học): thêm phiên bản mục tiêu và tính lại số thẻ mới của hôm
/// nay. Lộ trình đã chốt thì lưu bản lộ trình mới kèm lý do (trả id bản đó); khảo sát còn dở thì chưa
/// lập bản nào (trả `None`, lộ trình chốt sau bài dò bằng [`finalize`]). Thành tựu và dữ liệu học
/// không bị đụng.
pub fn change_goal(
    conn: &Connection,
    g: &goal::NewGoal,
    reason: &str,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<std::result::Result<Option<i64>, String>> {
    if let Err(e) = goal::add_goal(conn, g, reason, now)? {
        return Ok(Err(e));
    }
    conn.execute(
        "DELETE FROM plan_day WHERE local_day = ?1",
        [day_key(today)],
    )?;
    if !finalized(conn)? {
        return Ok(Ok(None));
    }
    Ok(Ok(save_version(conn, reason, now, today)?))
}

/// Bài kế tiếp: các mục bộ xếp sẽ chọn tới đây, tối đa [`NEXT_ITEMS`], kèm ngày dự kiến. Đứng đầu là
/// các mục hôm nay còn chọn (`rooms`: chỗ còn lại của từ, mẫu, chữ Hán, như bộ xếp lấy mục điểm cao
/// nhất từng loại), sau đó các mục ghép theo số mục mới mỗi ngày của từng loại (cùng cách ghép với
/// chặng). Mục sau hôm nay chọn và hẹn ngày theo suất kế hoạch của chính loại đó (không tính «học
/// thêm» của hôm nay), nên suất trống của loại khác không làm ngày hẹn sớm hơn mức bộ xếp sẽ giao;
/// loại có suất 0 không có mục nào sau hôm nay. Xếp theo ngày rồi mới cắt còn [`NEXT_ITEMS`] mục.
/// Mẫu đang chờ mẫu cần biết trước không có ở đây.
fn next_items(
    ctx: &Context,
    quota: &DailyQuota,
    rooms: [i64; 3],
    today: NaiveDate,
) -> Vec<(Scored, NaiveDate)> {
    let mut by_id: HashMap<i64, (Scored, NaiveDate)> = HashMap::new();
    let mut now_lists = Vec::new();
    let mut later_lists = Vec::new();
    for ((kind, room), per) in [KIND_WORD, KIND_GRAMMAR, KIND_KANJI]
        .into_iter()
        .zip(rooms)
        .zip(quota.planned_by_kind())
    {
        let (scored, _) = ctx.candidates(kind);
        let n_now = usize::try_from(room).unwrap_or(0).min(NEXT_ITEMS);
        // Không có suất mỗi ngày thì bộ xếp không giao mục loại này sau hôm nay: không hẹn ngày.
        let keep = if per > 0 { NEXT_ITEMS } else { n_now };
        let top: Vec<Scored> = scored.into_iter().take(keep).collect();
        let mut ids: Vec<i64> = top.iter().map(|s| s.item.id).collect();
        let later = ids.split_off(n_now.min(ids.len()));
        now_lists.push((ids, per));
        later_lists.push((later, per));
        by_id.extend(top.into_iter().enumerate().map(|(i, s)| {
            let day = match i.checked_sub(n_now) {
                None => today,
                Some(j) => today + Duration::days(1 + j as i64 / per),
            };
            (s.item.id, (s, day))
        }));
    }
    let mut out: Vec<(Scored, NaiveDate)> = merge_order(&now_lists)
        .into_iter()
        .chain(merge_order(&later_lists))
        .filter_map(|id| by_id.remove(&id))
        .collect();
    // Sắp xếp ổn định: cùng ngày giữ thứ tự ghép.
    out.sort_by_key(|(_, day)| *day);
    out.truncate(NEXT_ITEMS);
    out
}

// ---------------------------------------------------------------------------------------------
// Màn hình lộ trình

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NextItem {
    pub item_id: i64,
    pub kind: String,
    pub text: String,
    pub level: Option<i64>,
    pub score: i64,
    pub reason: String,
    /// Ngày dự kiến học bài này: hôm nay nếu còn chỗ, sau đó theo suất mỗi ngày của loại mục này.
    pub day: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Roadmap {
    pub goal: Goal,
    pub goal_label: String,
    pub skipped_labels: Vec<String>,
    pub warnings: Vec<String>,
    pub notes: Vec<String>,
    pub quota: DailyQuota,
    pub pace: Pace,
    pub eta: Eta,
    pub coverage: Vec<LevelCoverage>,
    pub kanji_solid: usize,
    pub gaps: Vec<Gap>,
    pub stages: Vec<StageView>,
    pub milestone: Option<Milestone>,
    pub next_items: Vec<NextItem>,
    pub blocked: Vec<Blocked>,
    pub versions: Vec<VersionView>,
    pub grammar_available: bool,
}

/// Màn hình lộ trình; `None` khi chưa có mục tiêu hoặc lộ trình chưa chốt (khảo sát còn dở).
pub fn roadmap(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<Option<Roadmap>> {
    let Some(g) = goal::current_goal(conn)? else {
        return Ok(None);
    };
    if !finalized(conn)? {
        return Ok(None);
    }
    let snap = match latest_snapshot(conn)? {
        Some((_, s)) if s.goal_id == g.id => s,
        _ => {
            save_version(conn, "Lập lộ trình theo mục tiêu hiện hành", now, today)?;
            latest_snapshot(conn)?
                .map(|(_, s)| s)
                .unwrap_or_else(|| Snapshot {
                    goal_id: g.id,
                    goal_label: g.label(),
                    minutes_per_day: g.minutes_per_day,
                    eta: None,
                    pace_per_day: 0.0,
                    words_per_day: 0,
                    grammar_per_day: 0,
                    kanji_per_day: 0,
                    stages: Vec::new(),
                    next_items: Vec::new(),
                    warnings: Vec::new(),
                })
        }
    };
    let quota = daily_quota(conn, now, today)?;
    let ctx = Context::load(conn, &g)?;
    let pace = pace(conn, &g, &quota, today)?;
    let eta = eta(conn, &g, &ctx, &quota, &pace, today)?;
    let (views, rest) = stage_views(conn, &snap.stages)?;
    for v in views
        .iter()
        .filter(|v| v.done && v.words_total + v.grammar_total + v.kanji_total > 0)
    {
        motivation::achievement::award(
            conn,
            &format!("stage:{}:{}:{}", snap.goal_id, v.index, v.name),
            &format!("Xong chặng «{}»", v.name),
            &format!(
                "Đã học hoặc đã biết mọi mục của chặng: {} từ, {} mẫu ngữ pháp, {} chữ Hán.",
                v.words_total, v.grammar_total, v.kanji_total
            ),
            now,
            today,
        )?;
    }
    let ms = milestone(conn, &views, &rest, &pace, today)?;
    // Ngày dự kiến học từng bài: mục còn chỗ hôm nay của đúng loại đó, rồi theo suất mỗi ngày của loại.
    let next = next_items(&ctx, &quota, today_rooms(conn, &quota, today)?, today)
        .into_iter()
        .map(|(s, day)| NextItem {
            item_id: s.item.id,
            kind: s.item.kind.clone(),
            text: s.text(),
            level: s.item.level,
            score: s.detail.total,
            reason: s.detail.reason(),
            day,
        })
        .collect();
    let (_, blocked) = ctx.candidates(KIND_GRAMMAR);
    let grammar_available = content::count_items(conn, KIND_GRAMMAR)? > 0;
    let mut notes = skill_notes(&g);
    if !grammar_available {
        notes.push(
            "Kho chưa có mẫu ngữ pháp (chưa nạp danh sách mẫu): độ phủ và câu dò ngữ pháp để trống."
                .to_string(),
        );
    }
    if let (Some(false), Some(exam)) = (eta.fits_exam, g.exam_date) {
        notes.push(format!(
            "Theo nhịp hiện tại không kịp học hết phạm vi trước ngày thi {}: lộ trình ưu tiên cấp dễ hơn và từ thông dụng (phần dễ lấy điểm), mục ít gặp để sau.",
            exam.format("%d/%m/%Y")
        ));
    }
    if let Some(n) = &quota.note {
        notes.push(n.clone());
    }
    let kanji_solid = {
        let solid = goal::solid_items(conn)?;
        let kinds = content::item_kinds(conn)?;
        solid
            .iter()
            .filter(|i| kinds.get(i).map(String::as_str) == Some(content::KIND_KANJI))
            .count()
    };
    Ok(Some(Roadmap {
        goal_label: g.label(),
        skipped_labels: g
            .skipped_skills
            .iter()
            .filter_map(|s| goal::skill_label(s).map(str::to_string))
            .collect(),
        warnings: exam_warnings(&g),
        notes,
        quota,
        pace,
        eta,
        coverage: goal::coverage(conn)?,
        kanji_solid,
        gaps: goal::gaps(conn)?,
        stages: views,
        milestone: ms,
        next_items: next,
        blocked,
        versions: versions(conn)?,
        grammar_available,
        goal: g,
    }))
}
