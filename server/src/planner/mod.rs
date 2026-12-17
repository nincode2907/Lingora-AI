//! `planner`: bộ xếp lộ trình. Trả lời «học gì tiếp» bằng luật, có lưu lý do.
//!
//! Bảng của module này: `plan_pick`.
//!
//! Luật Mốc 1: chọn từ N5 thông dụng chưa học theo thứ tự học do `content` xếp lúc nạp (từ có chữ
//! Hán theo độ thông dụng của chữ Hán ít gặp nhất; từ chỉ có kana xen đều theo thứ tự danh sách
//! JLPT), tối đa [`NEW_WORDS_PER_DAY`] từ mới mỗi ngày theo giờ địa phương. Mỗi từ có hai thẻ ôn
//! («hiểu nghĩa» và «đọc được»). Hàng đợi ôn gồm thẻ đến hạn, bỏ các mục «đã biết» hoặc «bỏ» và
//! các từ không còn trong dữ liệu gốc (ví dụ do bộ nạp cũ nạp sai; thẻ và nhật ký của chúng vẫn
//! giữ).
//!
//! Mốc 2 thêm: bài học theo cấp hoặc chủ đề (từ của bài sếp thêm vào lịch không tính vào giới hạn
//! từ mới mỗi ngày), mở thẻ «nhìn nghĩa nhớ từ» khi hai thẻ kia đã vững, thẻ kanji cho chữ trong từ
//! đang học (tối đa [`NEW_KANJI_PER_DAY`] chữ tự mở mỗi ngày) và gợi ý chữ mới theo nhóm chung thành
//! phần, chọn dạng bài cho từng thẻ, và gói câu cho buổi 5 phút (`quick`).
//!
//! Mốc 3 thêm: bài ngữ pháp (nhóm [`GRAMMAR_PER_LESSON`] mẫu theo cấp), thẻ «dùng trong câu»
//! (`usage`) cho mẫu ngữ pháp với dạng bài xoay vòng giữa các bài AI đã sinh, và câu kiểm tra lại
//! hẹn sang ngày sau cho hai mẫu bị nhầm (`recheck`). Thẻ mẫu ngữ pháp sếp bấm «Thêm vào lịch ôn»
//! không tính vào giới hạn từ mới mỗi ngày.
//!
//! Mốc 5 thêm: khi sếp đã đặt mục tiêu (`profile::goal`), bài mới (từ, mẫu ngữ pháp và chữ Hán) chọn
//! theo điểm (`score`), số thẻ mới mỗi ngày tính theo thời gian sếp có và lượng thẻ ôn (`roadmap`),
//! «học thêm», câu dò cho mục «đã biết» (`probe`), màn hình hôm nay (`today`) và đề xuất chỉnh lộ
//! trình hằng tuần của AI chờ sếp duyệt (`review`). Chưa có mục tiêu thì luật cũ giữ nguyên. Đã có mục
//! tiêu mà lộ trình chưa chốt (khảo sát và bài dò còn dở) thì chưa tự xếp bài mới nào, để bài dò hỏi
//! đúng những mục sếp chưa học.
//!
//! Mẫu cần biết trước (Mốc 5): bài mới app tự chọn không bao giờ đòi mẫu cần biết trước mà sếp chưa
//! vững. Chặn ở hai chỗ: lúc chọn (`score`) và lúc giao thẻ ([`held_new_items`]), vì liên kết «cần
//! biết trước» có thể do AI thêm sau khi mẫu đã được chọn. Bài ngữ pháp app tự lập
//! ([`create_grammar_lesson`]) bỏ qua mẫu còn thiếu mẫu cần biết trước. Sếp tự bấm «Thêm vào lịch ôn»
//! (một mẫu hoặc cả bài) thì vẫn thêm theo ý sếp, kèm cảnh báo các mẫu còn thiếu
//! ([`missing_prerequisite_patterns`], ghi cả vào lý do).
//!
//! Đổi mục tiêu: thẻ mới chưa từng trả lời của mục app tự chọn theo mục tiêu cũ mà mục tiêu mới không
//! còn học (tạm bỏ kỹ năng đó, hoặc ngoài phạm vi) không được giao ([`held_new_items`]); thẻ đã trả
//! lời giữ nguyên lịch ôn. Thẻ không bị xoá: đổi lại mục tiêu thì thẻ được giao lại.

pub mod classroom;
pub mod contrast;
pub mod document;
pub mod guided;
pub mod hint;
pub mod prefetch;
pub mod probe;
pub mod quick;
pub mod radar;
pub mod recheck;
pub mod review;
pub mod roadmap;
pub mod scope;
pub mod score;
pub mod strategy;
pub mod today;
pub mod unit_plan;
pub mod units;
pub mod word_cloze;

pub use document::PICK_DOCUMENT;

use std::collections::{HashMap, HashSet, VecDeque};

use anyhow::Result;
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{params, Connection};
use serde::Serialize;

use crate::content::exercise::{self, ExerciseRow};
use crate::content::{self, lesson, topic, WordCandidate, LANG_JA, NO_FREQ_RANK};
use crate::memory::{self, CardRow, Skill};
use crate::{ai, assessment, profile};

/// Số từ mới tối đa mỗi ngày.
pub const NEW_WORDS_PER_DAY: i64 = 10;
/// Cấp JLPT của mốc này.
pub const START_LEVEL: i64 = 5;
/// Số từ mỗi bài học.
pub const WORDS_PER_LESSON: usize = 10;
/// Số mẫu mỗi bài ngữ pháp.
pub const GRAMMAR_PER_LESSON: usize = 5;
/// Số kanji tự mở thẻ mỗi ngày (chữ trong từ đang học). «Luyện tập chữ này» không tính vào đây.
pub const NEW_KANJI_PER_DAY: i64 = 5;
/// Số chữ gợi ý tối đa.
pub const KANJI_SUGGESTIONS: usize = 12;

/// Loại lần chọn (cột `plan_pick.kind`).
pub const PICK_DAILY: &str = "daily";
pub const PICK_LESSON: &str = "lesson";
pub const PICK_KANJI: &str = "kanji";
pub const PICK_KANJI_MANUAL: &str = "kanji_manual";
pub const PICK_QUICK: &str = "quick";
pub const PICK_RECALL: &str = "recall";
/// Mẫu ngữ pháp tự chọn hằng ngày theo lộ trình (Mốc 5).
pub const PICK_DAILY_GRAMMAR: &str = "daily_grammar";

/// Ngày theo giờ địa phương (múi giờ `TZ` của máy) của một thời điểm UTC.
pub fn local_day(t: DateTime<Utc>) -> NaiveDate {
    t.with_timezone(&chrono::Local).date_naive()
}

pub(crate) fn day_key(day: NaiveDate) -> String {
    day.format("%Y-%m-%d").to_string()
}

/// Thời điểm UTC của 0 giờ ngày `day` theo giờ địa phương.
pub fn day_start_utc(day: NaiveDate) -> DateTime<Utc> {
    use chrono::TimeZone;
    let naive = day.and_hms_opt(0, 0, 0).unwrap_or_default();
    chrono::Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|t| t.with_timezone(&Utc))
        .unwrap_or_else(|| Utc.from_utc_datetime(&naive))
}

/// Một lần chọn của một ngày.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PickRow {
    pub item_id: i64,
    pub kind: String,
    pub reason: String,
    pub score: Option<score::ScoreDetail>,
}

/// Mọi lần chọn của ngày `day`, theo thứ tự ghi.
pub fn picks_on(conn: &Connection, day: NaiveDate) -> Result<Vec<PickRow>> {
    let mut stmt = conn.prepare_cached(
        "SELECT item_id, kind, reason, score_detail FROM plan_pick WHERE local_day = ?1 ORDER BY id",
    )?;
    let rows = stmt.query_map([day_key(day)], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, Option<String>>(3)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (item_id, kind, reason, detail) = row?;
        out.push(PickRow {
            item_id,
            kind,
            reason,
            score: detail.and_then(|d| serde_json::from_str(&d).ok()),
        });
    }
    Ok(out)
}

/// Số từ mới tự chọn trong ngày (chỉ tính lần chọn hằng ngày, không tính từ của bài học).
pub fn picked_on(conn: &Connection, day: NaiveDate) -> Result<i64> {
    picked_kind_on(conn, day, PICK_DAILY)
}

pub(crate) fn picked_kind_on(conn: &Connection, day: NaiveDate, kind: &str) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM plan_pick WHERE local_day = ?1 AND kind = ?2",
        params![day_key(day), kind],
        |r| r.get(0),
    )?)
}

/// Ghi một lần chọn kèm lý do.
pub(crate) fn record_pick(
    conn: &Connection,
    item_id: i64,
    reason: &str,
    kind: &str,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<()> {
    record_pick_scored(conn, item_id, reason, kind, None, now, today)
}

/// Ghi một lần chọn kèm lý do và các thành phần điểm.
pub(crate) fn record_pick_scored(
    conn: &Connection,
    item_id: i64,
    reason: &str,
    kind: &str,
    detail: Option<&score::ScoreDetail>,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<()> {
    let detail = detail.map(serde_json::to_string).transpose()?;
    conn.execute(
        "INSERT INTO plan_pick (item_id, reason, picked_at, local_day, kind, score_detail)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            item_id,
            reason,
            crate::db::ts(now),
            day_key(today),
            kind,
            detail
        ],
    )?;
    Ok(())
}

/// Kỹ năng cần ôn cho một từ: mọi từ đều có hai thẻ riêng, «hiểu nghĩa» và «đọc được»
/// (từ viết bằng kana thì thẻ «đọc được» là đọc to từ kana).
pub const WORD_SKILLS: [Skill; 2] = [Skill::Meaning, Skill::Reading];

/// Lý do chọn một từ khi chưa có mục tiêu, bằng lời thường. Thứ tự học N5 xếp từ có chữ Hán hay gặp
/// lên trước (theo hạng tần suất KANJIDIC2 của chữ ít gặp nhất trong từ), từ viết bằng kana xen đều.
fn reason_for(word: &WordCandidate) -> String {
    match word.kanji_rank {
        None => format!("Từ thông dụng N{START_LEVEL}, viết bằng kana nên dễ bắt đầu."),
        Some(r) if r >= NO_FREQ_RANK => {
            format!("Từ N{START_LEVEL} có chữ Hán ít gặp, nên xếp sau.")
        }
        Some(r) if r <= score::COMMON_KANJI_RANK => {
            format!("Từ thông dụng N{START_LEVEL}, chữ Hán trong từ rất hay gặp nên học sớm.")
        }
        Some(_) => {
            format!("Từ thông dụng N{START_LEVEL}, học theo thứ tự chữ Hán từ hay gặp đến ít gặp.")
        }
    }
}

/// Chọn thêm bài mới cho tới số thẻ mới của ngày; tạo thẻ ôn và lưu lý do. Trả về id các mục vừa
/// chọn.
///
/// Chưa có mục tiêu: luật cũ, từ N5 thông dụng theo thứ tự học, [`NEW_WORDS_PER_DAY`] từ mỗi ngày
/// (cộng các lần «học thêm»). Có mục tiêu: từ, mẫu ngữ pháp và chữ Hán điểm cao nhất (`score`), số
/// lượng theo `roadmap::daily_quota`; mẫu có mẫu cần biết trước chưa vững thì không được chọn. Lộ
/// trình chưa chốt (khảo sát còn dở): không chọn gì.
pub fn top_up_new_words(
    conn: &mut Connection,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Vec<i64>> {
    let tx = conn.transaction()?;
    let out = top_up_in(&tx, now, today)?;
    tx.commit()?;
    Ok(out)
}

/// Như [`top_up_new_words`], trong giao dịch của người gọi.
pub(crate) fn top_up_in(tx: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<Vec<i64>> {
    Ok(match profile::goal::current_goal(tx)? {
        None => legacy_top_up(tx, now, today)?,
        Some(_) if !roadmap::finalized(tx)? => Vec::new(),
        Some(g) => goal_top_up(tx, &g, now, today)?,
    })
}

fn legacy_top_up(tx: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<Vec<i64>> {
    let picked = picked_on(tx, today)?;
    let limit = NEW_WORDS_PER_DAY + roadmap::extra_by_kind(tx, today)?[0];
    let room = limit - picked;
    if room <= 0 {
        return Ok(Vec::new());
    }
    let touched = profile::touched_items(tx)?;
    let candidates = content::word_candidates(tx, LANG_JA, START_LEVEL, true)?;
    let fresh: Vec<WordCandidate> = candidates
        .into_iter()
        .filter(|w| !touched.contains(&w.item_id))
        .collect();
    // Từ hôm nay và các từ N5 kế tiếp: soạn nghĩa tiếng Việt ở nền trước khi tới lượt học.
    let upcoming: Vec<i64> = fresh
        .iter()
        .take(usize::try_from(room).unwrap_or(0) + prefetch::LOOKAHEAD_WORDS)
        .map(|w| w.item_id)
        .collect();
    let mut out = Vec::new();
    for word in fresh.into_iter().take(usize::try_from(room).unwrap_or(0)) {
        profile::start_learning(tx, word.item_id, now)?;
        for skill in WORD_SKILLS {
            memory::ensure_card(tx, word.item_id, skill, now)?;
        }
        let reason = reason_for(&word);
        record_pick(tx, word.item_id, &reason, PICK_DAILY, now, today)?;
        out.push(word.item_id);
    }
    prefetch::best_effort(prefetch::enqueue_lookahead(tx, &upcoming, now));
    Ok(out)
}

fn goal_top_up(
    tx: &Connection,
    g: &profile::goal::Goal,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Vec<i64>> {
    let quota = roadmap::daily_quota(tx, now, today)?;
    let picked_w = picked_on(tx, today)?;
    let picked_g = picked_kind_on(tx, today, PICK_DAILY_GRAMMAR)?;
    let picked_k = picked_kind_on(tx, today, PICK_KANJI)?;
    let room_w = usize::try_from(quota.words - picked_w).unwrap_or(0);
    let room_g = usize::try_from(quota.grammar - picked_g).unwrap_or(0);
    let room_k = usize::try_from(quota.kanji - picked_k).unwrap_or(0);
    if room_w == 0 && room_g == 0 && room_k == 0 {
        return Ok(Vec::new());
    }
    let ctx = score::Context::load(tx, g)?;
    let mut out = Vec::new();
    let (words, _) = ctx.candidates(content::KIND_WORD);
    // Từ chọn hôm nay và các từ kế tiếp: soạn nghĩa tiếng Việt ở nền trước khi tới lượt học.
    let upcoming_words: Vec<i64> = words
        .iter()
        .take(room_w + prefetch::LOOKAHEAD_WORDS)
        .map(|s| s.item.id)
        .collect();
    for s in words.into_iter().take(room_w) {
        profile::start_learning(tx, s.item.id, now)?;
        for skill in WORD_SKILLS {
            memory::ensure_card(tx, s.item.id, skill, now)?;
        }
        let reason = s.detail.reason();
        record_pick_scored(
            tx,
            s.item.id,
            &reason,
            PICK_DAILY,
            Some(&s.detail),
            now,
            today,
        )?;
        out.push(s.item.id);
    }
    let (grammar, _) = ctx.candidates(content::KIND_GRAMMAR);
    let upcoming_grammar: Vec<i64> = grammar
        .iter()
        .take(room_g + prefetch::LOOKAHEAD_GRAMMAR)
        .map(|s| s.item.id)
        .collect();
    for s in grammar.into_iter().take(room_g) {
        profile::start_learning(tx, s.item.id, now)?;
        memory::create_card_if_missing(tx, s.item.id, Skill::Usage, now)?;
        let reason = format!("{} Mẫu cần biết trước (nếu có) đã vững.", s.detail.reason());
        record_pick_scored(
            tx,
            s.item.id,
            &reason,
            PICK_DAILY_GRAMMAR,
            Some(&s.detail),
            now,
            today,
        )?;
        ai::enqueue_grammar(tx, s.item.id, now, false)?;
        out.push(s.item.id);
    }
    out.extend(goal_pick_kanji(tx, &ctx, room_k, now, today)?);
    prefetch::best_effort(prefetch::enqueue_lookahead(tx, &upcoming_words, now));
    prefetch::best_effort(prefetch::enqueue_lookahead(tx, &upcoming_grammar, now));
    // Bài giảng có cấu trúc của mẫu hôm nay và mẫu kế tiếp (mẫu nào đã có giải thích; C2).
    prefetch::best_effort(prefetch::enqueue_lessons(tx, &upcoming_grammar, now));
    Ok(out)
}

/// Chữ Hán mới theo lộ trình: chữ điểm cao nhất (`score`), tối đa `room` chữ; mở thẻ kanji, ghi lý
/// do kèm thành phần điểm, xếp việc AI soạn chữ ở nền.
fn goal_pick_kanji(
    conn: &Connection,
    ctx: &score::Context,
    room: usize,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Vec<i64>> {
    let mut out = Vec::new();
    if room == 0 {
        return Ok(out);
    }
    let (kanji, _) = ctx.candidates(content::KIND_KANJI);
    // Chữ kế tiếp sau các chữ chọn hôm nay: soạn trước ở nền (chữ chọn hôm nay đã xếp việc bên dưới).
    let upcoming: Vec<i64> = kanji
        .iter()
        .skip(room)
        .take(prefetch::LOOKAHEAD_KANJI)
        .map(|s| s.item.id)
        .collect();
    for s in kanji.into_iter().take(room) {
        profile::start_learning(conn, s.item.id, now)?;
        memory::create_card_if_missing(conn, s.item.id, Skill::Kanji, now)?;
        let reason = s.detail.reason();
        record_pick_scored(
            conn,
            s.item.id,
            &reason,
            PICK_KANJI,
            Some(&s.detail),
            now,
            today,
        )?;
        ai::enqueue_kanji(conn, s.item.id, now, false)?;
        out.push(s.item.id);
    }
    prefetch::best_effort(prefetch::enqueue_lookahead(conn, &upcoming, now));
    Ok(out)
}

/// Mục không được vào hàng đợi ôn: «đã biết», «bỏ», và mục không còn trong dữ liệu gốc.
pub fn excluded_items(conn: &Connection) -> Result<HashSet<i64>> {
    let mut out = profile::hidden_items(conn)?;
    out.extend(content::retired_items(conn)?);
    Ok(out)
}

/// Mục không giao thẻ lúc này: [`excluded_items`] cộng [`held_new_items`]. Dùng chung cho hàng đợi
/// ôn, gói Lingora Quick, màn hình hôm nay và số thẻ đến hạn.
pub fn undeliverable_items(conn: &Connection) -> Result<HashSet<i64>> {
    let mut out = excluded_items(conn)?;
    out.extend(held_new_items(conn)?);
    Ok(out)
}

/// Loại lần chọn do app tự chọn theo số thẻ mới của ngày (không phải sếp tự thêm).
const AUTO_PICK_KINDS: &[&str] = &[PICK_DAILY, PICK_DAILY_GRAMMAR, PICK_KANJI];

/// Các loại lần chọn của từng mục.
fn pick_kinds_by_item(conn: &Connection) -> Result<HashMap<i64, HashSet<String>>> {
    let mut stmt = conn.prepare("SELECT DISTINCT item_id, kind FROM plan_pick")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    let mut out: HashMap<i64, HashSet<String>> = HashMap::new();
    for row in rows {
        let (id, kind) = row?;
        out.entry(id).or_default().insert(kind);
    }
    Ok(out)
}

/// Mẫu cần biết trước (chữ mẫu) mà sếp chưa vững, chưa «đã biết», chưa «đã thuộc».
pub fn missing_prerequisite_patterns(conn: &Connection, item_id: i64) -> Result<Vec<String>> {
    let prereq = content::grammar::prerequisite_map(conn)?;
    let Some(reqs) = prereq.get(&item_id) else {
        return Ok(Vec::new());
    };
    let ready = score::ready_items(conn)?;
    let mut out = Vec::new();
    for r in reqs.iter().filter(|r| !ready.contains(r)) {
        out.push(content::item_key(conn, *r)?.unwrap_or_else(|| format!("#{r}")));
    }
    Ok(out)
}

/// Mục có thẻ mà chưa thẻ nào từng được trả lời, tạm chưa giao (gác lúc giao thẻ; thẻ và lịch không
/// bị xoá, hết lý do thì giao lại):
///
/// - mẫu ngữ pháp app tự chọn còn mẫu cần biết trước chưa vững (kể cả liên kết AI thêm sau khi đã
///   chọn mẫu). Mẫu sếp tự thêm vào lịch thì giao theo ý sếp (đã có cảnh báo lúc thêm);
/// - mục app tự chọn theo mục tiêu cũ mà mục tiêu hiện hành không còn học: tạm bỏ kỹ năng của loại mục
///   đó, hoặc mục có cấp JLPT ngoài phạm vi mà không thuộc tài liệu của sếp hay lỗ hổng;
/// - cách đọc phụ của một từ ([`content::variant`]) app đã tự chọn từ trước khi có luật gộp.
///
/// Mục đã có lượt trả lời không bao giờ bị gác ở đây (giữ lịch ôn).
pub fn held_new_items(conn: &Connection) -> Result<HashSet<i64>> {
    let answered = memory::first_answer_by_item(conn)?;
    let excluded = excluded_items(conn)?;
    let fresh: Vec<i64> = memory::items_with_cards(conn)?
        .into_iter()
        .filter(|id| !answered.contains_key(id) && !excluded.contains(id))
        .collect();
    let mut out = HashSet::new();
    if fresh.is_empty() {
        return Ok(out);
    }
    let picks = pick_kinds_by_item(conn)?;
    let auto_only = |id: &i64| {
        picks.get(id).is_some_and(|k| {
            !k.is_empty() && k.iter().all(|k| AUTO_PICK_KINDS.contains(&k.as_str()))
        })
    };
    let prereq = content::grammar::prerequisite_map(conn)?;
    let ready = if fresh.iter().any(|id| prereq.contains_key(id)) {
        score::ready_items(conn)?
    } else {
        HashSet::new()
    };
    let goal = profile::goal::current_goal(conn)?;
    let secondary = content::variant::secondary_readings(conn, LANG_JA)?;
    let mut docs: Option<HashSet<i64>> = None;
    let mut gaps: Option<HashSet<i64>> = None;
    let mut kanji_levels: Option<HashMap<i64, Option<i64>>> = None;
    for id in fresh {
        if !auto_only(&id) {
            continue;
        }
        if secondary.contains_key(&id) {
            out.insert(id);
            continue;
        }
        let kind = content::item_kind(conn, id)?.unwrap_or_default();
        if kind == content::KIND_GRAMMAR
            && prereq
                .get(&id)
                .is_some_and(|reqs| reqs.iter().any(|r| !ready.contains(r)))
        {
            out.insert(id);
            continue;
        }
        let Some(g) = &goal else { continue };
        let skipped = match kind.as_str() {
            content::KIND_WORD => g.skips(profile::goal::SKILL_VOCABULARY),
            content::KIND_GRAMMAR => g.skips(profile::goal::SKILL_GRAMMAR),
            content::KIND_KANJI => g.skips(profile::goal::SKILL_KANJI),
            _ => false,
        };
        if skipped {
            out.insert(id);
            continue;
        }
        // Cùng cấp bộ xếp dùng khi chọn: từ, mẫu theo cấp JLPT; chữ Hán theo cấp dễ nhất của các từ
        // chứa chữ (`content::kanji_scope`).
        let level = match kind.as_str() {
            content::KIND_WORD | content::KIND_GRAMMAR => content::jlpt_level_of(conn, id)?,
            content::KIND_KANJI => {
                let levels = match &kanji_levels {
                    Some(l) => l,
                    None => kanji_levels.insert(
                        content::kanji_scope(conn, LANG_JA)?
                            .into_iter()
                            .map(|i| (i.id, i.level))
                            .collect(),
                    ),
                };
                levels.get(&id).copied().flatten()
            }
            _ => None,
        };
        if level.is_some() && !g.in_scope(level) {
            let docs = match &docs {
                Some(d) => d,
                None => docs.insert(
                    content::document_items(conn)?
                        .into_iter()
                        .map(|i| i.id)
                        .collect(),
                ),
            };
            let gaps = match &gaps {
                Some(g) => g,
                None => gaps.insert(profile::goal::gap_ids(conn)?),
            };
            if !docs.contains(&id) && !gaps.contains(&id) {
                out.insert(id);
            }
        }
    }
    Ok(out)
}

/// Lý do đã lưu cho các lần chọn của một mục.
pub fn reasons_for(conn: &Connection, item_id: i64) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT reason FROM plan_pick WHERE item_id = ?1 ORDER BY id")?;
    let rows = stmt.query_map([item_id], |r| r.get::<_, String>(0))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

#[derive(Debug, Clone)]
pub struct Queue {
    pub cards: Vec<CardRow>,
    /// Hạn sớm nhất của thẻ chưa đến hạn (để báo «lần ôn kế tiếp»).
    pub next_due: Option<DateTime<Utc>>,
    pub new_today: i64,
    /// Số từ mới của ngày (theo lộ trình, gồm «học thêm»).
    pub new_limit: i64,
    /// Câu dò cho mục «đã biết» xen vào lượt ôn (tối đa [`probe::PROBES_PER_SESSION`] mỗi lượt).
    pub probes: Vec<probe::ProbeCard>,
    /// Bước đối chiếu cặp dễ nhầm (xem [`contrast`]), theo id thẻ; các thẻ này đứng đầu `cards`,
    /// mỗi cặp hai thẻ liền nhau.
    pub contrast: HashMap<i64, contrast::Step>,
}

/// Thẻ «dùng trong câu» của các mẫu có câu kiểm tra lại đã tới ngày `today`, kể cả khi lịch FSRS của
/// thẻ chưa đến hạn. Mỗi mẫu một thẻ. Dùng chung cho hàng đợi ôn và gói Lingora Quick.
pub fn recheck_cards(
    conn: &Connection,
    today: NaiveDate,
    hidden: &HashSet<i64>,
) -> Result<Vec<CardRow>> {
    let mut out: Vec<CardRow> = Vec::new();
    for r in recheck::due(conn, today)? {
        if hidden.contains(&r.item_id) || out.iter().any(|c| c.item_id == r.item_id) {
            continue;
        }
        if let Some(card) = memory::card_of(conn, r.item_id, Skill::Usage)? {
            out.push(card);
        }
    }
    Ok(out)
}

/// Hàng đợi ôn: chọn thêm từ mới nếu còn chỗ, rồi lấy thẻ đến hạn, bỏ mục «đã biết», «bỏ» và mục
/// không còn trong dữ liệu gốc.
pub fn review_queue(
    conn: &mut Connection,
    now: DateTime<Utc>,
    today: NaiveDate,
    limit: usize,
) -> Result<Queue> {
    top_up_new_words(conn, now, today)?;
    // Luồng ôn vừa có thể tạo đủ mục đang học: xếp sẵn bài đọc ngay, không đợi sếp mở «Đọc hiểu».
    document::ensure_reading_ready(conn, now)?;
    unlock_recall_cards(conn, now, today)?;
    top_up_kanji(conn, now, today)?;
    // Không giao thẻ mới của mẫu còn thiếu mẫu cần biết trước (kiểm lại mỗi lần, vì liên kết có thể
    // vừa được AI thêm) hay của mục mục tiêu hiện hành không còn học.
    let hidden = undeliverable_items(conn)?;
    let due: Vec<CardRow> = memory::due_today(conn, now)?
        .into_iter()
        .filter(|c| !hidden.contains(&c.item_id))
        .collect();
    let mut cards = spread_by(due, |c| c.item_id);
    // Câu kiểm tra lại đã tới ngày đứng đầu hàng; thẻ chưa đến hạn của mẫu đó cũng được đưa vào.
    let mut front = recheck_cards(conn, today, &hidden)?;
    front.retain(|f| !cards.iter().any(|c| c.id == f.id));
    if !front.is_empty() {
        front.append(&mut cards);
        cards = front;
    }
    // Bước đối chiếu cặp dễ nhầm đứng trước cả câu kiểm tra lại, hai thẻ của một cặp liền nhau.
    let (steps, contrast_cards) = contrast_front(conn, today, &hidden)?;
    if !steps.is_empty() {
        cards.retain(|c| !steps.contains_key(&c.id));
        cards.splice(0..0, contrast_cards);
    }
    cards.truncate(limit);
    let next_due = memory::upcoming_cards(conn, now, 500)?
        .into_iter()
        .find(|c| !hidden.contains(&c.item_id) && !c.gathered(now))
        .map(|c| c.due);
    let probes = if cards.is_empty() {
        Vec::new()
    } else {
        let mut p = probe::todays(conn, now, today, probe::PROBES_PER_SESSION)?;
        // Knowledge Radar: vài câu thăm dò phần chưa học (khoảng 5% số thẻ).
        let want = radar::explore_count(cards.len());
        if want > 0 {
            let items = radar::explore_candidates(conn, now, today)?;
            p.extend(probe::explore_todays(conn, now, today, want, &items)?);
        }
        p
    };
    Ok(Queue {
        cards,
        next_due,
        new_today: picked_on(conn, today)?,
        new_limit: roadmap::daily_quota(conn, now, today)?.words,
        probes,
        contrast: steps,
    })
}

/// Các bước đối chiếu cho lần lấy hàng đợi này: bảng theo id thẻ và thẻ theo thứ tự hỏi. Dùng chung
/// cho hàng đợi ôn và gói Lingora Quick.
pub fn contrast_front(
    conn: &Connection,
    today: NaiveDate,
    hidden: &HashSet<i64>,
) -> Result<(HashMap<i64, contrast::Step>, Vec<CardRow>)> {
    let steps = contrast::steps(conn, today, hidden, contrast::MAX_PAIRS_PER_SESSION)?;
    let cards = steps.iter().map(|s| s.card.clone()).collect();
    Ok((steps.into_iter().map(|s| (s.card.id, s)).collect(), cards))
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    /// Mọi thẻ trong lượt học lúc này (thẻ ôn đến hạn và thẻ mới đã xếp).
    pub due_now: usize,
    /// Chỉ thẻ ôn đến hạn và thẻ lấp lỗ hổng, không gồm thẻ của mục mới: số trên tab «Ôn tập», cùng
    /// cách đếm với kế hoạch Hôm nay ([`today::plan_counts`]).
    pub due_review: usize,
    pub new_today: i64,
    pub new_limit: i64,
    /// Số từ N5 thông dụng chưa học còn lại.
    pub new_available: usize,
    pub n5_common_total: usize,
}

/// Số liệu cho màn hình chính. Không chọn thêm từ mới.
pub fn summary(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<Summary> {
    let hidden = undeliverable_items(conn)?;
    let touched = profile::touched_items(conn)?;
    let due: Vec<_> = memory::due_today(conn, now)?
        .into_iter()
        .filter(|c| !hidden.contains(&c.item_id))
        .collect();
    let due_now = due.len();
    let plan = today::plan_counts(conn, now, today)?;
    let due_review = usize::try_from(plan.review_left + plan.gap_left).unwrap_or(0);
    let candidates = content::word_candidates(conn, LANG_JA, START_LEVEL, true)?;
    let new_available = candidates
        .iter()
        .filter(|w| !touched.contains(&w.item_id))
        .count();
    Ok(Summary {
        due_now,
        due_review,
        new_today: picked_on(conn, today)?,
        new_limit: roadmap::daily_quota(conn, now, today)?.words,
        new_available,
        n5_common_total: candidates.len(),
    })
}

// ---------------------------------------------------------------------------------------------
// Bài học

/// Cách chọn từ cho bài mới.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LessonBasis {
    /// Theo cấp JLPT (từ thông dụng trước, theo thứ tự học).
    Level(i64),
    /// Theo chủ đề (mã chủ đề trong danh sách cố định).
    Topic(String),
}

/// Tạo bài mới: lấy tối đa [`WORDS_PER_LESSON`] từ chưa học, chưa nằm trong bài nào, rồi xếp việc
/// AI soạn từ và kanji của các từ đó (chạy ở nền; chưa nối codex-server thì việc chờ). Trả `None`
/// khi không còn từ hợp lệ.
pub fn create_lesson(
    conn: &mut Connection,
    basis: &LessonBasis,
    now: DateTime<Utc>,
) -> Result<Option<i64>> {
    let tx = conn.transaction()?;
    let now_s = crate::db::ts(now);
    let touched = profile::touched_items(&tx)?;
    let in_lessons = lesson::items_in_lessons(&tx)?;
    let fresh = |id: &i64| !touched.contains(id) && !in_lessons.contains(id);
    let (ids, title, basis_str, level, topic_id) = match basis {
        LessonBasis::Level(level) => {
            let mut ids: Vec<i64> = content::word_candidates(&tx, LANG_JA, *level, true)?
                .into_iter()
                .map(|w| w.item_id)
                .filter(|id| fresh(id))
                .take(WORDS_PER_LESSON)
                .collect();
            if ids.len() < WORDS_PER_LESSON {
                let more: Vec<i64> = content::word_candidates(&tx, LANG_JA, *level, false)?
                    .into_iter()
                    .map(|w| w.item_id)
                    .filter(|id| fresh(id) && !ids.contains(id))
                    .take(WORDS_PER_LESSON - ids.len())
                    .collect();
                ids.extend(more);
            }
            let n = lesson::count_like(
                &tx,
                lesson::BASIS_LEVEL,
                Some(*level),
                None,
                lesson::ITEMS_WORD,
            )? + 1;
            (
                ids,
                format!("N{level} · Bài {n}"),
                lesson::BASIS_LEVEL,
                Some(*level),
                None,
            )
        }
        LessonBasis::Topic(slug) => {
            let Some(name) = topic::topic_name(slug) else {
                return Ok(None);
            };
            let topic_id = topic::ensure_topic(&tx, slug, &now_s)?;
            let ids: Vec<i64> = topic::words_in_topic(&tx, slug)?
                .into_iter()
                .filter(|id| fresh(id))
                .take(WORDS_PER_LESSON)
                .collect();
            let n = lesson::count_like(
                &tx,
                lesson::BASIS_TOPIC,
                None,
                Some(topic_id),
                lesson::ITEMS_WORD,
            )? + 1;
            (
                ids,
                format!("{name} · Bài {n}"),
                lesson::BASIS_TOPIC,
                None,
                Some(topic_id),
            )
        }
    };
    if ids.is_empty() {
        return Ok(None);
    }
    let id = lesson::insert_lesson(
        &tx,
        &lesson::NewLesson {
            title: &title,
            basis: basis_str,
            jlpt_level: level,
            topic_id,
            item_kind: lesson::ITEMS_WORD,
            items: &ids,
        },
        &now_s,
    )?;
    for w in &ids {
        ai::enqueue_word(&tx, *w, now, false)?;
    }
    for k in content::kanji_of_words(&tx, &ids)? {
        ai::enqueue_kanji(&tx, k, now, false)?;
    }
    tx.commit()?;
    Ok(Some(id))
}

/// «Soạn lại» cả bài: xếp lại việc AI cho mọi từ và kanji của bài. Bản sếp sửa tay vẫn giữ.
/// Trả số việc đã xếp, `None` nếu không có bài.
pub fn regenerate_lesson(
    conn: &Connection,
    lesson_id: i64,
    now: DateTime<Utc>,
) -> Result<Option<usize>> {
    let Some(row) = lesson::lesson_row(conn, lesson_id)? else {
        return Ok(None);
    };
    let ids = lesson::lesson_items(conn, lesson_id)?;
    let mut n = 0;
    if row.item_kind == lesson::ITEMS_GRAMMAR {
        for g in &ids {
            n += ai::enqueue_grammar(conn, *g, now, true)?;
        }
        return Ok(Some(n));
    }
    for w in &ids {
        if ai::enqueue_word(conn, *w, now, true)?.is_some() {
            n += 1;
        }
    }
    for k in content::kanji_of_words(conn, &ids)? {
        if ai::enqueue_kanji(conn, k, now, true)?.is_some() {
            n += 1;
        }
    }
    Ok(Some(n))
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ScheduleOutcome {
    /// Mẫu của bài còn thiếu mẫu cần biết trước (chưa vững): vẫn thêm theo ý sếp, kèm cảnh báo.
    pub missing_prerequisites: Vec<String>,
    /// Số từ của bài đang ở lịch ôn (bỏ từ «đã biết», «bỏ», không còn trong dữ liệu gốc).
    pub words: usize,
    /// Số thẻ vừa tạo.
    pub new_cards: usize,
    /// Số thẻ kanji vừa mở (chữ trong từ đang học, theo giới hạn mỗi ngày).
    pub kanji_cards: usize,
}

/// «Thêm vào lịch ôn»: mỗi từ của bài có thẻ «hiểu nghĩa» và «đọc được» (thẻ đã có thì giữ lịch).
/// Từ của bài không tính vào giới hạn từ mới mỗi ngày; lý do ghi vào `plan_pick`.
pub fn schedule_lesson(
    conn: &mut Connection,
    lesson_id: i64,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Option<ScheduleOutcome>> {
    let tx = conn.transaction()?;
    let Some(row) = lesson::lesson_row(&tx, lesson_id)? else {
        return Ok(None);
    };
    let hidden = excluded_items(&tx)?;
    let mut out = ScheduleOutcome::default();
    if row.item_kind == lesson::ITEMS_GRAMMAR {
        for item in lesson::lesson_items(&tx, lesson_id)? {
            if hidden.contains(&item) {
                continue;
            }
            let reason = format!(
                "Mẫu ngữ pháp trong bài “{}”, sếp thêm vào lịch ôn; không tính vào giới hạn {NEW_WORDS_PER_DAY} từ mới mỗi ngày.",
                row.title
            );
            out.words += 1;
            if schedule_grammar_item(&tx, item, &reason, now, today)? {
                out.new_cards += 1;
            }
            if !missing_prerequisite_patterns(&tx, item)?.is_empty() {
                out.missing_prerequisites
                    .push(content::item_key(&tx, item)?.unwrap_or_default());
            }
        }
        lesson::mark_scheduled(&tx, lesson_id, &crate::db::ts(now))?;
        tx.commit()?;
        document::ensure_reading_ready(conn, now)?;
        return Ok(Some(out));
    }
    for item in lesson::lesson_items(&tx, lesson_id)? {
        if hidden.contains(&item) {
            continue;
        }
        profile::start_learning(&tx, item, now)?;
        let mut created = 0;
        for skill in WORD_SKILLS {
            if memory::create_card_if_missing(&tx, item, skill, now)? {
                created += 1;
            }
        }
        out.words += 1;
        out.new_cards += created;
        if created > 0 {
            let reason = format!(
                "Từ trong bài “{}”, sếp thêm vào lịch ôn; không tính vào giới hạn {NEW_WORDS_PER_DAY} từ mới mỗi ngày.",
                row.title
            );
            record_pick(&tx, item, &reason, PICK_LESSON, now, today)?;
        }
    }
    lesson::mark_scheduled(&tx, lesson_id, &crate::db::ts(now))?;
    tx.commit()?;
    out.kanji_cards = top_up_kanji(conn, now, today)?.len();
    // Vừa có thêm mục đang học: xếp sẵn bài đọc ngay, không đợi sếp mở «Đọc hiểu».
    document::ensure_reading_ready(conn, now)?;
    Ok(Some(out))
}

// ---------------------------------------------------------------------------------------------
// Bài ngữ pháp

/// Tạo bài ngữ pháp: lấy tối đa [`GRAMMAR_PER_LESSON`] mẫu của cấp `level` chưa học, chưa nằm trong
/// bài nào (theo thứ tự học của danh sách), rồi xếp việc AI soạn giải thích, mẫu cần biết trước và
/// bài tập cho từng mẫu (chạy ở nền). Trả `None` khi không còn mẫu hợp lệ.
pub fn create_grammar_lesson(
    conn: &mut Connection,
    level: i64,
    now: DateTime<Utc>,
) -> Result<Option<i64>> {
    let tx = conn.transaction()?;
    let now_s = crate::db::ts(now);
    let touched = profile::touched_items(&tx)?;
    let in_lessons = lesson::items_in_lessons(&tx)?;
    // Mẫu đã biết là còn thiếu mẫu cần biết trước (chưa vững) thì để bài sau.
    let prereq = content::grammar::prerequisite_map(&tx)?;
    let ready = score::ready_items(&tx)?;
    let blocked = |id: &i64| {
        prereq
            .get(id)
            .is_some_and(|reqs| reqs.iter().any(|r| !ready.contains(r)))
    };
    let ids: Vec<i64> = content::grammar::list(&tx, Some(level))?
        .into_iter()
        .map(|g| g.id)
        .filter(|id| !touched.contains(id) && !in_lessons.contains(id) && !blocked(id))
        .take(GRAMMAR_PER_LESSON)
        .collect();
    if ids.is_empty() {
        return Ok(None);
    }
    let n = lesson::count_like(
        &tx,
        lesson::BASIS_LEVEL,
        Some(level),
        None,
        lesson::ITEMS_GRAMMAR,
    )? + 1;
    let id = lesson::insert_lesson(
        &tx,
        &lesson::NewLesson {
            title: &format!("Ngữ pháp N{level} · Bài {n}"),
            basis: lesson::BASIS_LEVEL,
            jlpt_level: Some(level),
            topic_id: None,
            item_kind: lesson::ITEMS_GRAMMAR,
            items: &ids,
        },
        &now_s,
    )?;
    for g in &ids {
        ai::enqueue_grammar(&tx, *g, now, false)?;
    }
    tx.commit()?;
    Ok(Some(id))
}

/// Đưa một mẫu ngữ pháp vào lịch ôn theo ý sếp: tạo thẻ «dùng trong câu» (thẻ đã có thì giữ lịch) và
/// ghi lý do. Không tính vào giới hạn từ mới mỗi ngày. Trả `true` khi vừa tạo thẻ.
///
/// Mẫu còn thiếu mẫu cần biết trước vẫn được thêm (sếp tự chọn), lý do ghi kèm cảnh báo; người gọi
/// lấy danh sách bằng [`missing_prerequisite_patterns`] để hiện cho sếp.
pub fn schedule_grammar_item(
    conn: &Connection,
    item_id: i64,
    reason: &str,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<bool> {
    profile::start_learning(conn, item_id, now)?;
    let created = memory::create_card_if_missing(conn, item_id, Skill::Usage, now)?;
    if created {
        let missing = missing_prerequisite_patterns(conn, item_id)?;
        let reason = if missing.is_empty() {
            reason.to_string()
        } else {
            format!(
                "{reason} Cảnh báo: mẫu cần biết trước chưa vững: {}.",
                missing.join(", ")
            )
        };
        record_pick(conn, item_id, &reason, PICK_LESSON, now, today)?;
    }
    Ok(created)
}

// ---------------------------------------------------------------------------------------------
// Thẻ «nhìn nghĩa nhớ từ»

/// Số thẻ «nhìn nghĩa nhớ từ» mở tối đa mỗi ngày: một buổi vững hàng loạt từ không được dồn thành một
/// buổi sau nặng gấp đôi.
pub const RECALL_UNLOCKS_PER_DAY: i64 = 5;

/// Mở thẻ «nhìn nghĩa nhớ từ» cho từ mà cả thẻ «hiểu nghĩa» lẫn «đọc được» đã vững (lịch giãn từ
/// [`memory::SOLID_DAYS`] ngày), tối đa [`RECALL_UNLOCKS_PER_DAY`] thẻ mỗi ngày. Thẻ vừa mở hẹn từ ngày
/// mai, để không chen vào buổi đang học. Trả id các từ vừa mở.
pub fn unlock_recall_cards(
    conn: &Connection,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Vec<i64>> {
    let solid = memory::items_solid_in(conn, &WORD_SKILLS)?;
    let has_recall = memory::items_with_skill(conn, Skill::Recall)?;
    let hidden = excluded_items(conn)?;
    let mut ids: Vec<i64> = solid
        .into_iter()
        .filter(|id| !has_recall.contains(id) && !hidden.contains(id))
        .collect();
    ids.sort_unstable();
    let room = RECALL_UNLOCKS_PER_DAY - picked_kind_on(conn, today, PICK_RECALL)?;
    let room = usize::try_from(room).unwrap_or(0);
    let tomorrow = today
        .succ_opt()
        .map_or(now + chrono::Duration::days(1), day_start_utc)
        .max(now);
    let mut out = Vec::new();
    for id in ids {
        if out.len() >= room {
            break;
        }
        if content::item_kind(conn, id)?.as_deref() != Some(content::KIND_WORD) {
            continue;
        }
        if memory::create_card_due(conn, id, Skill::Recall, tomorrow, now)? {
            record_pick(
                conn,
                id,
                &format!(
                    "Thẻ “hiểu nghĩa” và “đọc được” đều đã vững (lịch giãn từ {} ngày): mở thẻ “nhìn nghĩa nhớ từ”.",
                    memory::SOLID_DAYS
                ),
                PICK_RECALL,
                now,
                today,
            )?;
            out.push(id);
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Kanji

/// Từ đang học (có trạng thái «đang học»), theo id.
pub(crate) fn learning_words(conn: &Connection) -> Result<Vec<i64>> {
    let mut ids: Vec<i64> = profile::learning_items(conn)?.into_iter().collect();
    ids.sort_unstable();
    let mut out = Vec::new();
    for id in ids {
        if content::item_kind(conn, id)?.as_deref() == Some(content::KIND_WORD)
            && !content::is_retired(conn, id)?
        {
            out.push(id);
        }
    }
    Ok(out)
}

/// Thành phần của các chữ đã có thẻ kanji (biết 休 thì có 亻 và 木). Chữ đã bỏ không tính: thẻ của
/// nó không còn được ôn nên không làm thành phần của nó thành «đã biết».
pub(crate) fn known_parts(conn: &Connection, carded: &HashSet<i64>) -> Result<HashSet<String>> {
    let mut out = HashSet::new();
    for k in carded {
        if profile::state_of(conn, *k)? == Some(profile::ItemState::Dropped) {
            continue;
        }
        out.extend(content::component_keys(conn, *k)?);
    }
    Ok(out)
}

/// Mở thẻ kanji cho chữ có trong từ đang học, tối đa [`NEW_KANJI_PER_DAY`] chữ mỗi ngày, chữ thông
/// dụng trước. Thành phần không bao giờ thành thẻ, và chữ là thành phần của chữ đã có thẻ (biết 休
/// thì 木) không tự mở; sếp vẫn thêm được bằng «Luyện tập chữ này». Trả id các kanji vừa mở.
///
/// Có mục tiêu (Mốc 5): chữ chọn theo điểm của lộ trình (`score`, gồm cả chữ trong phạm vi mục tiêu
/// chưa có trong từ đang học), số chữ theo `roadmap::daily_quota` (0 khi tạm bỏ chữ Hán); lộ trình
/// chưa chốt thì chưa chọn.
pub fn top_up_kanji(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<Vec<i64>> {
    if let Some(g) = profile::goal::current_goal(conn)? {
        if !roadmap::finalized(conn)? {
            return Ok(Vec::new());
        }
        let quota = roadmap::daily_quota(conn, now, today)?;
        let picked = picked_kind_on(conn, today, PICK_KANJI)?;
        let room = usize::try_from(quota.kanji - picked).unwrap_or(0);
        if room == 0 {
            return Ok(Vec::new());
        }
        let ctx = score::Context::load(conn, &g)?;
        return goal_pick_kanji(conn, &ctx, room, now, today);
    }
    let limit = roadmap::daily_quota(conn, now, today)?.kanji;
    let room = limit - picked_kind_on(conn, today, PICK_KANJI)?;
    if room <= 0 {
        return Ok(Vec::new());
    }
    let carded = memory::items_with_skill(conn, Skill::Kanji)?;
    let hidden = excluded_items(conn)?;
    let parts = known_parts(conn, &carded)?;
    let mut first_word: HashMap<i64, i64> = HashMap::new();
    let mut order = Vec::new();
    for w in learning_words(conn)? {
        for k in content::links_from(conn, w, content::LINK_KANJI_IN_WORD)? {
            if carded.contains(&k) || hidden.contains(&k) || first_word.contains_key(&k) {
                continue;
            }
            if content::item_key(conn, k)?.is_some_and(|ch| parts.contains(&ch)) {
                continue;
            }
            first_word.insert(k, w);
            order.push(k);
        }
    }
    let mut ranked = Vec::with_capacity(order.len());
    for k in order {
        ranked.push((content::kanji_freq(conn, k)?.unwrap_or(i64::MAX), k));
    }
    ranked.sort();
    let mut out = Vec::new();
    for (_, k) in ranked.into_iter().take(usize::try_from(room).unwrap_or(0)) {
        profile::start_learning(conn, k, now)?;
        memory::create_card_if_missing(conn, k, Skill::Kanji, now)?;
        let word = first_word
            .get(&k)
            .and_then(|w| content::item_key(conn, *w).ok().flatten())
            .map(|key| content::split_word_key(&key).0)
            .unwrap_or_default();
        let reason = format!(
            "Chữ có trong từ đang học “{word}”; tự mở tối đa {limit} chữ mỗi ngày, chữ thông dụng trước."
        );
        record_pick(conn, k, &reason, PICK_KANJI, now, today)?;
        ai::enqueue_kanji(conn, k, now, false)?;
        out.push(k);
    }
    Ok(out)
}

/// «Luyện tập chữ này»: chữ vào lịch ôn ngay (không tính vào giới hạn mỗi ngày). Trả `true` khi
/// vừa tạo thẻ mới.
pub fn practice_kanji(
    conn: &Connection,
    kanji_id: i64,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<bool> {
    match profile::state_of(conn, kanji_id)? {
        Some(s) if s.hides_from_review() => {
            profile::set_state(conn, kanji_id, profile::ItemState::Learning, now)?
        }
        Some(_) => {}
        None => profile::start_learning(conn, kanji_id, now)?,
    }
    let created = memory::create_card_if_missing(conn, kanji_id, Skill::Kanji, now)?;
    if created {
        record_pick(
            conn,
            kanji_id,
            "Sếp bấm “Luyện tập chữ này” trên màn hình kanji.",
            PICK_KANJI_MANUAL,
            now,
            today,
        )?;
    }
    ai::enqueue_kanji(conn, kanji_id, now, false)?;
    Ok(created)
}

#[derive(Debug, Clone, Serialize)]
pub struct KanjiSuggestion {
    pub ch: String,
    pub han_viet: Vec<String>,
    pub han_viet_origin: Option<String>,
    pub meaning: Option<String>,
    /// `meaning` là nghĩa tiếng Anh của KANJIDIC2 (chưa có nghĩa tiếng Việt): giao diện gắn nhãn «EN».
    pub meaning_en: bool,
    /// Id mục, để xếp việc soạn nghĩa tiếng Việt ở nền cho chữ đang hiện.
    pub item_id: i64,
    /// Thành phần chung với chữ đã có thẻ.
    pub shared: Vec<String>,
    pub in_learning_word: bool,
    pub reason: String,
}

/// Gợi ý chữ mới: chữ trong từ đang học hoặc trong từ N5, chưa có thẻ, xếp theo số thành phần chung
/// với chữ đã có thẻ (nhiều trước), rồi chữ trong từ đang học, rồi chữ thông dụng. Không khoá tầng:
/// chữ là thành phần của chữ đã có thẻ (biết 休 thì 木) không được gợi ý, và thành phần không bao
/// giờ là điều kiện phải học trước.
pub fn kanji_suggestions(conn: &Connection, limit: usize) -> Result<Vec<KanjiSuggestion>> {
    let carded = memory::items_with_skill(conn, Skill::Kanji)?;
    let hidden = excluded_items(conn)?;
    let known_parts = known_parts(conn, &carded)?;
    let learning_kanji: HashSet<i64> = content::kanji_of_words(conn, &learning_words(conn)?)?
        .into_iter()
        .collect();
    let mut pool: HashSet<i64> = content::kanji_in_level(conn, LANG_JA, START_LEVEL)?;
    pool.extend(learning_kanji.iter().copied());

    struct Cand {
        id: i64,
        ch: String,
        shared: Vec<String>,
        in_learning: bool,
        freq: i64,
    }
    let mut cands = Vec::new();
    for id in pool {
        if carded.contains(&id) || hidden.contains(&id) {
            continue;
        }
        let Some(ch) = content::item_key(conn, id)? else {
            continue;
        };
        if known_parts.contains(&ch) {
            continue;
        }
        let shared: Vec<String> = content::component_keys(conn, id)?
            .into_iter()
            .filter(|c| known_parts.contains(c))
            .collect();
        cands.push(Cand {
            id,
            ch,
            shared,
            in_learning: learning_kanji.contains(&id),
            freq: content::kanji_freq(conn, id)?.unwrap_or(i64::MAX),
        });
    }
    cands.sort_by(|a, b| {
        b.shared
            .len()
            .cmp(&a.shared.len())
            .then(b.in_learning.cmp(&a.in_learning))
            .then(a.freq.cmp(&b.freq))
            .then_with(|| a.ch.cmp(&b.ch))
    });
    let mut out = Vec::new();
    for c in cands.into_iter().take(limit) {
        let Some(brief) = content::kanji_brief(conn, c.id)? else {
            continue;
        };
        let reason = if !c.shared.is_empty() {
            format!("Chung thành phần {} với chữ đã học", c.shared.join(", "))
        } else if c.in_learning {
            "Có trong từ đang học".to_string()
        } else {
            format!("Có trong từ N{START_LEVEL}")
        };
        let vi = brief
            .meanings_vi
            .as_ref()
            .and_then(|m| m.value.first().cloned());
        let meaning_en = vi.is_none();
        let meaning = vi.or_else(|| brief.meanings.first().cloned());
        out.push(KanjiSuggestion {
            meaning_en,
            item_id: c.id,
            ch: c.ch,
            han_viet: brief.han_viet,
            han_viet_origin: brief.han_viet_origin,
            meaning,
            shared: c.shared,
            in_learning_word: c.in_learning,
            reason,
        });
    }
    // Chữ đã có nghĩa tiếng Việt lên trước (giữ thứ tự cũ trong mỗi nhóm).
    out.sort_by_key(|s| s.meaning_en);
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Dạng bài cho từng thẻ

/// Số phương án của câu «chọn nghĩa».
pub const CHOICE_OPTIONS: usize = 4;

/// Dạng bài máy chủ chọn cho một thẻ; giao diện tự dựng theo dạng.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Exercise {
    #[serde(rename = "type")]
    pub kind: &'static str,
    /// Phương án của câu «chọn nghĩa» (có đúng một nghĩa đúng).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// Bài ngữ pháp: id bài đã lưu (giao diện gửi lại khi trả lời).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exercise_id: Option<i64>,
    /// Bài ngữ pháp: dữ liệu để dựng (không chứa đáp án).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<exercise::PublicExercise>,
    /// Câu này là câu kiểm tra lại hẹn từ một lần nhầm hai mẫu (giao diện gửi lại khi trả lời).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recheck_id: Option<i64>,
    /// Số gợi ý của thang gợi ý (0 = chỉ có «Xem đáp án»); xem [`hint`].
    #[serde(skip_serializing_if = "is_zero")]
    pub hint_steps: usize,
    /// «Điền từ vào câu» của thẻ từ: bản dịch của câu, hiện cùng đề (không có thì nhiều từ điền vừa).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translation_vi: Option<String>,
    /// Câu ví dụ dùng làm đề «điền từ vào câu»: từ hỗ trợ lấy theo câu gốc, vì tách từ trên câu đã khoét
    /// dễ ra từ lạ (ます đứng riêng sau chỗ trống).
    #[serde(skip)]
    pub sentence_id: Option<i64>,
    /// Đề bài: từ hỗ trợ sếp chưa học (xem [`scope`]), giao diện chú thích dưới đề.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub support: Vec<crate::content::sentence::SupportWord>,
    /// Thẻ «đọc được» của chữ viết có nhiều từ (方: かた, ほう): giao diện hiện nghĩa và câu ngữ cảnh để biết
    /// đang hỏi từ nào.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub homograph: Option<Homograph>,
}

/// Ngữ cảnh của câu hỏi cách đọc khi chữ viết có nhiều từ.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Homograph {
    /// Câu ví dụ đã lưu có từ này, chữ thường không kèm cách đọc.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sentence: Option<String>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl Exercise {
    fn new(kind: &'static str, options: Vec<String>) -> Self {
        Self {
            kind,
            options,
            exercise_id: None,
            data: None,
            recheck_id: None,
            hint_steps: 0,
            translation_vi: None,
            sentence_id: None,
            support: Vec::new(),
            homograph: None,
        }
    }

    /// Câu đối chiếu cặp dễ nhầm dựng bằng code (không có bài đã lưu).
    pub fn contrast(step: &contrast::Step) -> Self {
        Self {
            kind: assessment::EXERCISE_CHOICE,
            options: Vec::new(),
            exercise_id: None,
            data: Some(exercise::PublicExercise {
                id: 0,
                kind: exercise::KIND_CHOICE,
                purpose: exercise::PURPOSE_CONTRAST.to_string(),
                hint_vi: String::new(),
                stem: Some(step.question.stem.clone()),
                options: step.question.options.clone(),
                pieces: Vec::new(),
                lefts: Vec::new(),
                rights: Vec::new(),
                form_vi: None,
            }),
            recheck_id: step.recheck_id,
            hint_steps: 0,
            translation_vi: None,
            sentence_id: None,
            support: Vec::new(),
            homograph: None,
        }
    }

    fn flip() -> Self {
        Self::new(assessment::EXERCISE_FLIP, Vec::new())
    }

    /// «Điền từ vào câu» dựng từ câu ví dụ đã lưu (không có bài đã lưu riêng).
    fn word_cloze(c: word_cloze::WordCloze) -> Self {
        let mut out = Self::new(assessment::EXERCISE_CLOZE, Vec::new());
        out.data = Some(exercise::PublicExercise {
            id: 0,
            kind: exercise::KIND_CLOZE,
            purpose: exercise::PURPOSE_PRACTICE.to_string(),
            hint_vi: String::new(),
            stem: Some(c.stem),
            options: Vec::new(),
            pieces: Vec::new(),
            lefts: Vec::new(),
            rights: Vec::new(),
            form_vi: None,
        });
        out.translation_vi = Some(c.translation_vi);
        out.sentence_id = Some(c.sentence_id);
        out
    }

    /// Bài ngữ pháp của thẻ ôn. Gợi ý tiếng Việt không đi kèm bài: sếp xin ở bước 1 của thang gợi ý.
    fn grammar(row: &ExerciseRow, seed: u64, recheck_id: Option<i64>) -> Self {
        let mut data = exercise::public_view(row, seed);
        data.hint_vi = String::new();
        Self {
            kind: row.payload.kind(),
            options: Vec::new(),
            exercise_id: Some(row.id),
            data: Some(data),
            recheck_id,
            hint_steps: 0,
            translation_vi: None,
            sentence_id: None,
            support: Vec::new(),
            homograph: None,
        }
    }
}

/// Luật chọn dạng bài (không gọi AI):
/// - lần đầu gặp thẻ (chưa trả lời lần nào): thẻ lật, để thấy đủ nghĩa và cách đọc;
/// - «hiểu nghĩa»: «chọn nghĩa» khi từ có nghĩa tiếng Việt đã lưu và đủ 3 phương án nhiễu (nghĩa
///   tiếng Việt đã lưu của từ khác); không đủ thì thẻ lật;
/// - «đọc được»: «gõ cách đọc bằng kana» khi từ có chữ Hán và nghĩa hiện ra đủ phân biệt với từ cùng
///   chữ viết khác cách đọc; từ chỉ có kana hoặc gợi ý trùng thì thẻ lật;
/// - «dùng trong câu» (mẫu ngữ pháp): xem [`exercise_for_on`];
/// - «nhìn nghĩa nhớ từ»: xen kẽ «điền từ vào câu» ([`word_cloze`]) và thẻ lật; không có câu ví dụ dùng
///   được thì thẻ lật.
pub fn exercise_for(conn: &Connection, card: &CardRow) -> Result<Exercise> {
    exercise_for_on(conn, card, local_day(Utc::now()))
}

/// Như [`exercise_for`] với ngày hôm nay cho trước (câu kiểm tra lại chỉ hiện từ ngày hẹn).
///
/// Thẻ «dùng trong câu»: câu kiểm tra lại đã tới ngày thì hỏi trước; không thì xoay vòng giữa các dạng
/// bài đã lưu của mẫu (chọn đáp án, điền chỗ trống, sắp xếp câu, ghép cặp) theo số lượt đã ôn, trong
/// một dạng thì xoay giữa các bài. Mẫu chưa có bài nào (AI chưa soạn xong, hoặc ngắt codex-server)
/// thì thẻ lật với phần giải thích.
pub fn exercise_for_on(conn: &Connection, card: &CardRow, today: NaiveDate) -> Result<Exercise> {
    let mut out = exercise_kind(conn, card, today)?;
    if Skill::parse(&card.skill) == Some(Skill::Reading) {
        if let Some(w) = content::word_view(conn, card.item_id)? {
            out.homograph = homograph_of(conn, &w)?;
        }
    }
    Ok(out)
}

fn exercise_kind(conn: &Connection, card: &CardRow, today: NaiveDate) -> Result<Exercise> {
    if Skill::parse(&card.skill) == Some(Skill::Usage) {
        return usage_exercise(conn, card, today);
    }
    if card.reps == 0 {
        return Ok(Exercise::flip());
    }
    match Skill::parse(&card.skill) {
        Some(Skill::Meaning) => {
            let Some(w) = content::word_view(conn, card.item_id)? else {
                return Ok(Exercise::flip());
            };
            let Some(m) = w.meanings_vi.as_ref().filter(|m| !m.value.is_empty()) else {
                return Ok(Exercise::flip());
            };
            let seed = card.id.wrapping_mul(31).wrapping_add(card.reps);
            let mut options = content::meaning_distractors(
                conn,
                w.id,
                w.jlpt_level,
                &m.value,
                CHOICE_OPTIONS - 1,
                seed,
            )?;
            if options.len() < CHOICE_OPTIONS - 1 {
                return Ok(Exercise::flip());
            }
            let pos = usize::try_from(seed.rem_euclid(CHOICE_OPTIONS as i64)).unwrap_or(0);
            options.insert(pos, m.value[0].clone());
            Ok(Exercise::new(assessment::EXERCISE_CHOICE, options))
        }
        // Thẻ kanji: «chọn nghĩa» khi chữ có nghĩa tiếng Việt và đủ phương án nhiễu (nghĩa đầu của chữ
        // khác, ưu tiên cùng cấp). Trước đây thẻ kanji luôn là thẻ lật tự chấm, nên trục Kanji ở màn Tiến
        // bộ (chỉ tính câu có chấm) đứng mãi ở 0/20 (nhanxet 14/12/2026, mục 9.2).
        Some(Skill::Kanji) => {
            let Some(m) = content::kanji_meanings_vi(conn, card.item_id)? else {
                return Ok(Exercise::flip());
            };
            let level: Option<i64> = conn.query_row(
                "SELECT jlpt_level FROM knowledge_item WHERE id = ?1",
                [card.item_id],
                |r| r.get(0),
            )?;
            let seed = card.id.wrapping_mul(31).wrapping_add(card.reps);
            let mut options = content::meaning_distractors_in(
                conn,
                content::KIND_KANJI,
                content::FIELD_MEANINGS_VI,
                card.item_id,
                level,
                &m,
                CHOICE_OPTIONS - 1,
                seed,
            )?;
            if options.len() < CHOICE_OPTIONS - 1 {
                return Ok(Exercise::flip());
            }
            let pos = usize::try_from(seed.rem_euclid(CHOICE_OPTIONS as i64)).unwrap_or(0);
            options.insert(pos, m[0].clone());
            Ok(Exercise::new(assessment::EXERCISE_CHOICE, options))
        }
        Some(Skill::Reading) => {
            let Some(w) = content::word_view(conn, card.item_id)? else {
                return Ok(Exercise::flip());
            };
            // Nghĩa không đủ phân biệt thì câu ngữ cảnh phân biệt được.
            let in_context = || -> Result<bool> {
                Ok(homograph_of(conn, &w)?.is_some_and(|h| h.sentence.is_some()))
            };
            Ok(
                if w.has_kanji() && (!reading_hint_ambiguous(conn, &w)? || in_context()?) {
                    Exercise::new(assessment::EXERCISE_KANA_INPUT, Vec::new())
                } else {
                    Exercise::flip()
                },
            )
        }
        Some(Skill::Recall) => {
            Ok(word_cloze::for_card(conn, card)?.map_or_else(Exercise::flip, Exercise::word_cloze))
        }
        _ => Ok(Exercise::flip()),
    }
}

fn usage_exercise(conn: &Connection, card: &CardRow, today: NaiveDate) -> Result<Exercise> {
    let seed = (card.id as u64)
        .wrapping_mul(31)
        .wrapping_add(card.reps as u64);
    if let Some(r) = recheck::due_for_item(conn, card.item_id, today)? {
        if let Some(row) = recheck::question_for(conn, &r)? {
            return Ok(Exercise::grammar(&row, seed, Some(r.id)));
        }
    }
    let rows = exercise::practice_exercises(conn, card.item_id)?;
    let kinds: Vec<&str> = exercise::KINDS
        .iter()
        .copied()
        .filter(|k| rows.iter().any(|r| r.payload.kind() == *k))
        .collect();
    if kinds.is_empty() {
        return Ok(Exercise::flip());
    }
    let reps = usize::try_from(card.reps.max(0)).unwrap_or(0);
    let kind = kinds[reps % kinds.len()];
    let of_kind: Vec<&ExerciseRow> = rows.iter().filter(|r| r.payload.kind() == kind).collect();
    let row = of_kind[(reps / kinds.len()) % of_kind.len()];
    Ok(Exercise::grammar(row, seed, None))
}

/// Từ này có từ khác cùng chữ viết không (không kể cách đọc phụ của chính nó), kèm câu ngữ cảnh đã lưu.
fn homograph_of(conn: &Connection, w: &content::WordView) -> Result<Option<Homograph>> {
    if !w.has_kanji() {
        return Ok(None);
    }
    let shared = content::words_by_written(conn, LANG_JA, &w.written)?
        .into_iter()
        .any(|(id, reading)| id != w.id && !w.also_read.contains(&reading));
    // Câu phải được tách từ đúng về từ này: câu của từ kia thì gợi sai.
    let sentence = w
        .examples
        .iter()
        .find(|s| {
            s.tokens
                .iter()
                .any(|t| t.item_id == Some(w.id) && t.surface == w.written)
        })
        .map(|s| s.text.clone());
    Ok(shared.then_some(Homograph { sentence }))
}

/// Số nghĩa giao diện hiện làm gợi ý cho câu «gõ cách đọc» (khớp `KanaInput.svelte`).
const KANA_HINT_MEANINGS: usize = 2;

/// Gợi ý nghĩa của câu «gõ cách đọc» có chưa đủ phân biệt từ này với từ cùng chữ viết khác cách
/// đọc không: không có nghĩa nào để hiện, một từ cùng chữ viết hiện trùng một nghĩa, hoặc hai từ
/// có nghĩa gốc (dữ liệu nguồn) trùng nhau — khi đó nghĩa tiếng Việt đã sửa cho một từ vẫn đúng với
/// từ kia nên gợi ý không đủ căn cứ phân biệt.
fn reading_hint_ambiguous(conn: &Connection, w: &content::WordView) -> Result<bool> {
    let shown = |w: &content::WordView| -> Vec<String> {
        w.display_meanings()
            .iter()
            .take(KANA_HINT_MEANINGS)
            .cloned()
            .collect()
    };
    let mine = shown(w);
    for (id, reading) in content::words_by_written(conn, LANG_JA, &w.written)? {
        // Cách đọc phụ của chính từ này gõ vào cũng đúng, nên không làm câu hỏi mập mờ.
        if id == w.id || w.also_read.contains(&reading) {
            continue;
        }
        let Some(other) = content::word_view(conn, id)? else {
            continue;
        };
        let same_source = other.meanings.iter().any(|m| {
            let m = m.trim().to_lowercase();
            w.meanings.iter().any(|x| x.trim().to_lowercase() == m)
        });
        if mine.is_empty() || same_source || shown(&other).iter().any(|m| mine.contains(m)) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Giữ thứ tự nhưng tránh hai phần tử cùng khoá đứng liền nhau khi còn phần tử khác để chen vào.
pub fn spread_by<T, F: Fn(&T) -> i64>(items: Vec<T>, key: F) -> Vec<T> {
    let mut rest: VecDeque<T> = items.into();
    let mut out: Vec<T> = Vec::with_capacity(rest.len());
    while let Some(item) = rest.pop_front() {
        let clashes = out.last().is_some_and(|last| key(last) == key(&item));
        if clashes {
            if let Some(pos) = rest.iter().position(|other| key(other) != key(&item)) {
                if let Some(other) = rest.remove(pos) {
                    out.push(other);
                    rest.push_front(item);
                    continue;
                }
            }
        }
        out.push(item);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{set_source_field, upsert_item, ItemSpec, KIND_WORD};
    use crate::db;
    use chrono::{Duration, TimeZone};

    fn t0() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 1, 2, 0, 0).unwrap()
    }

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
    }

    fn word(conn: &Connection, written: &str, reading: &str, level: i64, common: bool) -> i64 {
        let now = db::ts(t0());
        let key = format!("{written}|{reading}");
        let id = upsert_item(
            conn,
            &ItemSpec {
                lang: LANG_JA,
                kind: KIND_WORD,
                key: &key,
                jlpt_level: Some(level),
                is_common: common,
                sort_rank: Some(1),
                source_ref: None,
            },
            &now,
        )
        .unwrap();
        set_source_field(conn, id, "written", written, "test", &now).unwrap();
        set_source_field(conn, id, "reading", reading, "test", &now).unwrap();
        id
    }

    #[test]
    fn picks_only_untouched_n5_common_words_within_daily_limit() {
        let mut conn = db::open_in_memory().unwrap();
        let mut n5_common = Vec::new();
        for i in 0..12 {
            n5_common.push(word(&conn, &format!("語{i}"), &format!("ご{i}"), 5, true));
        }
        let rare = word(&conn, "稀", "まれ", 5, false);
        let n4 = word(&conn, "林", "はやし", 4, true);

        let first = top_up_new_words(&mut conn, t0(), day(1)).unwrap();
        assert_eq!(first.len() as i64, NEW_WORDS_PER_DAY);
        assert!(first.iter().all(|id| n5_common.contains(id)));
        assert!(!first.contains(&rare) && !first.contains(&n4));

        // Cùng ngày: không chọn thêm.
        assert!(top_up_new_words(&mut conn, t0(), day(1))
            .unwrap()
            .is_empty());

        // Ngày sau: chọn nốt 2 từ còn lại, không chọn lại từ cũ.
        let second = top_up_new_words(&mut conn, t0() + Duration::days(1), day(2)).unwrap();
        assert_eq!(second.len(), 2);
        assert!(second.iter().all(|id| !first.contains(id)));

        let reasons = reasons_for(&conn, first[0]).unwrap();
        assert_eq!(reasons.len(), 1);
        assert!(reasons[0].contains("N5"));
    }

    #[test]
    fn every_word_gets_meaning_and_reading_cards() {
        let mut conn = db::open_in_memory().unwrap();
        let kana = word(&conn, "ある", "ある", 5, true);
        let kanji = word(&conn, "学生", "がくせい", 5, true);
        top_up_new_words(&mut conn, t0(), day(1)).unwrap();
        assert_eq!(skills_of(&conn, kana), ["meaning", "reading"]);
        assert_eq!(skills_of(&conn, kanji), ["meaning", "reading"]);
    }

    #[test]
    fn queue_hides_known_and_dropped_items() {
        let mut conn = db::open_in_memory().unwrap();
        let a = word(&conn, "学生", "がくせい", 5, true);
        let b = word(&conn, "先生", "せんせい", 5, true);
        let c = word(&conn, "本", "ほん", 5, true);

        let q = review_queue(&mut conn, t0(), day(1), 50).unwrap();
        let items: Vec<i64> = q.cards.iter().map(|c| c.item_id).collect();
        assert!(items.contains(&a) && items.contains(&b) && items.contains(&c));
        assert_eq!(q.cards.len(), 6);

        profile::mark_dropped(&conn, a, t0()).unwrap();
        profile::mark_known(&conn, b, t0()).unwrap();
        let q = review_queue(&mut conn, t0(), day(1), 50).unwrap();
        assert!(q.cards.iter().all(|card| card.item_id == c));
        assert_eq!(q.cards.len(), 2);

        let s = summary(&conn, t0(), day(1)).unwrap();
        assert_eq!(s.due_now, 2);
        assert_eq!(s.new_today, 3);
        assert_eq!(s.new_available, 0);
    }

    fn good_answer(at: DateTime<Utc>) -> memory::Answer {
        memory::Answer {
            grade: memory::Grade::Good,
            shown_at: at,
            response_ms: 2000,
            exercise_type: "flip".into(),
            session_id: None,
        }
    }

    fn skills_of(conn: &Connection, item: i64) -> Vec<String> {
        memory::cards_of_item(conn, item)
            .unwrap()
            .into_iter()
            .map(|c| c.skill)
            .collect()
    }

    /// Từ không còn trong dữ liệu gốc: ra khỏi hàng đợi và danh sách bài mới, thẻ và nhật ký giữ.
    #[test]
    fn retired_words_leave_queue_but_keep_cards_and_logs() {
        let mut conn = db::open_in_memory().unwrap();
        let kept = word(&conn, "学生", "がくせい", 5, true);
        let wrong = word(&conn, "合う", "あう", 5, true);
        review_queue(&mut conn, t0(), day(1), 50).unwrap();
        let card = memory::cards_of_item(&conn, wrong).unwrap()[0].id;
        memory::answer(&mut conn, card, &good_answer(t0()), t0())
            .unwrap()
            .unwrap();
        let cards_before = memory::cards_of_item(&conn, wrong).unwrap();

        let keep = HashSet::from([kept]);
        let n = content::retire_missing(&conn, LANG_JA, KIND_WORD, &keep, &db::ts(t0())).unwrap();
        assert_eq!(n, 1);
        assert!(content::is_retired(&conn, wrong).unwrap());

        let later = t0() + Duration::days(30);
        let q = review_queue(&mut conn, later, day(31), 50).unwrap();
        assert!(!q.cards.is_empty());
        assert!(q.cards.iter().all(|c| c.item_id == kept));
        let s = summary(&conn, later, day(31)).unwrap();
        assert_eq!(s.n5_common_total, 1);
        assert_eq!(s.due_now, q.cards.len());

        assert_eq!(memory::cards_of_item(&conn, wrong).unwrap(), cards_before);
        assert_eq!(memory::log_count(&conn).unwrap(), 1);
        assert_eq!(
            profile::state_of(&conn, wrong).unwrap(),
            Some(profile::ItemState::Learning)
        );
        // Nạp lại mà từ xuất hiện lại thì bỏ dấu.
        word(&conn, "合う", "あう", 5, true);
        assert!(!content::is_retired(&conn, wrong).unwrap());
    }

    #[test]
    fn spread_avoids_adjacent_same_key() {
        let out = spread_by(vec![1, 1, 2, 2, 3, 3], |x| *x);
        assert_eq!(out, [1, 2, 1, 2, 3, 3]);
        let out = spread_by(vec![7, 7], |x| *x);
        assert_eq!(out, [7, 7]);
    }
}
