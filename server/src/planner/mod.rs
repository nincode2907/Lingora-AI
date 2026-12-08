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

use std::collections::{HashSet, VecDeque};

use anyhow::Result;
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{params, Connection};
use serde::Serialize;

use crate::content::{self, WordCandidate, LANG_JA, NO_FREQ_RANK};
use crate::memory::{self, CardRow, Skill};
use crate::profile;

/// Số từ mới tối đa mỗi ngày.
pub const NEW_WORDS_PER_DAY: i64 = 10;
/// Cấp JLPT của mốc này.
pub const START_LEVEL: i64 = 5;

fn day_key(day: NaiveDate) -> String {
    day.format("%Y-%m-%d").to_string()
}

/// Số từ mới đã chọn trong ngày.
pub fn picked_on(conn: &Connection, day: NaiveDate) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM plan_pick WHERE local_day = ?1",
        [day_key(day)],
        |r| r.get(0),
    )?)
}

/// Kỹ năng cần ôn cho một từ: mọi từ đều có hai thẻ riêng, «hiểu nghĩa» và «đọc được»
/// (từ viết bằng kana thì thẻ «đọc được» là đọc to từ kana).
pub const WORD_SKILLS: [Skill; 2] = [Skill::Meaning, Skill::Reading];

fn reason_for(word: &WordCandidate, nth: i64) -> String {
    let basis = match word.kanji_rank {
        None => "từ viết bằng kana, xen đều giữa các từ có chữ Hán theo thứ tự danh sách JLPT"
            .to_string(),
        Some(r) if r >= NO_FREQ_RANK => {
            "có chữ Hán không nằm trong bảng tần suất KANJIDIC2 nên xếp sau".to_string()
        }
        Some(r) => format!("chữ Hán ít gặp nhất trong từ đứng hạng {r} theo tần suất KANJIDIC2"),
    };
    let position = match word.sort_rank {
        Some(p) => format!("vị trí {p} trong thứ tự học N{START_LEVEL}"),
        None => "chưa có vị trí trong thứ tự học".to_string(),
    };
    format!(
        "Từ N{START_LEVEL} thông dụng, chưa học; {position} ({basis}). Từ mới thứ {nth}/{NEW_WORDS_PER_DAY} trong ngày."
    )
}

/// Chọn thêm từ mới cho tới giới hạn của ngày; tạo thẻ ôn cho từng kỹ năng và lưu lý do.
/// Trả về id các mục vừa chọn.
pub fn top_up_new_words(
    conn: &mut Connection,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Vec<i64>> {
    let tx = conn.transaction()?;
    let picked = picked_on(&tx, today)?;
    let room = NEW_WORDS_PER_DAY - picked;
    if room <= 0 {
        return Ok(Vec::new());
    }
    let touched = profile::touched_items(&tx)?;
    let candidates = content::word_candidates(&tx, LANG_JA, START_LEVEL, true)?;
    let mut out = Vec::new();
    for word in candidates
        .into_iter()
        .filter(|w| !touched.contains(&w.item_id))
        .take(usize::try_from(room).unwrap_or(0))
    {
        profile::start_learning(&tx, word.item_id, now)?;
        for skill in WORD_SKILLS {
            memory::ensure_card(&tx, word.item_id, skill, now)?;
        }
        let nth = picked + out.len() as i64 + 1;
        tx.execute(
            "INSERT INTO plan_pick (item_id, reason, picked_at, local_day) VALUES (?1, ?2, ?3, ?4)",
            params![
                word.item_id,
                reason_for(&word, nth),
                crate::db::ts(now),
                day_key(today)
            ],
        )?;
        out.push(word.item_id);
    }
    tx.commit()?;
    Ok(out)
}

/// Bổ sung thẻ còn thiếu cho từ đang học (kho tạo bằng bộ nạp cũ: ở ticket #30 vòng 1, từ viết
/// bằng kana chỉ có thẻ «hiểu nghĩa»). Chỉ xét từ «đang học» hoặc «đã thuộc» và còn trong dữ liệu
/// gốc; không đổi lịch thẻ đã có, không đụng mục «đã biết» hay «bỏ». Trả về số thẻ vừa tạo.
pub fn backfill_missing_cards(conn: &mut Connection, now: DateTime<Utc>) -> Result<usize> {
    let tx = conn.transaction()?;
    let retired = content::retired_items(&tx)?;
    let mut items: Vec<i64> = profile::studying_items(&tx)?
        .into_iter()
        .filter(|id| !retired.contains(id))
        .collect();
    items.sort_unstable();
    let mut created = 0;
    for item in items {
        if content::kind_of(&tx, item)?.as_deref() != Some(content::KIND_WORD) {
            continue;
        }
        for skill in WORD_SKILLS {
            if memory::create_card_if_missing(&tx, item, skill, now)? {
                created += 1;
            }
        }
    }
    tx.commit()?;
    Ok(created)
}

/// Mục không được vào hàng đợi ôn: «đã biết», «bỏ», và mục không còn trong dữ liệu gốc.
fn excluded_items(conn: &Connection) -> Result<HashSet<i64>> {
    let mut out = profile::hidden_items(conn)?;
    out.extend(content::retired_items(conn)?);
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
    let hidden = excluded_items(conn)?;
    let due: Vec<CardRow> = memory::due_cards(conn, now)?
        .into_iter()
        .filter(|c| !hidden.contains(&c.item_id))
        .collect();
    let mut cards = spread_by(due, |c| c.item_id);
    cards.truncate(limit);
    let next_due = memory::upcoming_cards(conn, now, 500)?
        .into_iter()
        .find(|c| !hidden.contains(&c.item_id))
        .map(|c| c.due);
    Ok(Queue {
        cards,
        next_due,
        new_today: picked_on(conn, today)?,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub due_now: usize,
    pub new_today: i64,
    pub new_limit: i64,
    /// Số từ N5 thông dụng chưa học còn lại.
    pub new_available: usize,
    pub n5_common_total: usize,
}

/// Số liệu cho màn hình chính. Không chọn thêm từ mới.
pub fn summary(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<Summary> {
    let hidden = excluded_items(conn)?;
    let touched = profile::touched_items(conn)?;
    let due_now = memory::due_cards(conn, now)?
        .iter()
        .filter(|c| !hidden.contains(&c.item_id))
        .count();
    let candidates = content::word_candidates(conn, LANG_JA, START_LEVEL, true)?;
    let new_available = candidates
        .iter()
        .filter(|w| !touched.contains(&w.item_id))
        .count();
    Ok(Summary {
        due_now,
        new_today: picked_on(conn, today)?,
        new_limit: NEW_WORDS_PER_DAY,
        new_available,
        n5_common_total: candidates.len(),
    })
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
        }
    }

    fn skills_of(conn: &Connection, item: i64) -> Vec<String> {
        memory::cards_of_item(conn, item)
            .unwrap()
            .into_iter()
            .map(|c| c.skill)
            .collect()
    }

    /// Kho tạo ở ticket #30 vòng 1: từ kana đang học chỉ có thẻ «hiểu nghĩa» (đã ôn).
    #[test]
    fn backfill_adds_missing_reading_card_only_for_words_still_studied() {
        let mut conn = db::open_in_memory().unwrap();
        let learning = word(&conn, "ある", "ある", 5, true);
        let known = word(&conn, "いる", "いる", 5, true);
        let dropped = word(&conn, "ない", "ない", 5, true);
        for id in [learning, known, dropped] {
            profile::start_learning(&conn, id, t0()).unwrap();
            memory::ensure_card(&conn, id, Skill::Meaning, t0()).unwrap();
        }
        let meaning = memory::ensure_card(&conn, learning, Skill::Meaning, t0()).unwrap();
        memory::answer(&mut conn, meaning, &good_answer(t0()), t0())
            .unwrap()
            .unwrap();
        profile::mark_known(&conn, known, t0()).unwrap();
        profile::mark_dropped(&conn, dropped, t0()).unwrap();
        let meaning_before = memory::get_card(&conn, meaning).unwrap().unwrap();

        let later = t0() + Duration::days(3);
        assert_eq!(backfill_missing_cards(&mut conn, later).unwrap(), 1);
        assert_eq!(backfill_missing_cards(&mut conn, later).unwrap(), 0);

        assert_eq!(skills_of(&conn, learning), ["meaning", "reading"]);
        assert_eq!(skills_of(&conn, known), ["meaning"]);
        assert_eq!(skills_of(&conn, dropped), ["meaning"]);
        // Lịch thẻ «hiểu nghĩa» và nhật ký giữ nguyên; trạng thái «đã biết», «bỏ» giữ nguyên.
        assert_eq!(
            memory::get_card(&conn, meaning).unwrap().unwrap(),
            meaning_before
        );
        assert_eq!(memory::log_count(&conn).unwrap(), 1);
        assert_eq!(
            profile::state_of(&conn, learning).unwrap(),
            Some(profile::ItemState::Learning)
        );
        assert_eq!(
            profile::state_of(&conn, known).unwrap(),
            Some(profile::ItemState::KnownBefore)
        );
        assert_eq!(
            profile::state_of(&conn, dropped).unwrap(),
            Some(profile::ItemState::Dropped)
        );

        // Thẻ «đọc được» vừa thêm đến hạn ngay và vào hàng đợi.
        let q = review_queue(&mut conn, later, day(4), 50).unwrap();
        assert!(q
            .cards
            .iter()
            .any(|c| c.item_id == learning && c.skill == "reading"));
        assert!(q.cards.iter().all(|c| c.item_id == learning));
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
        let n = content::retire_missing(&conn, LANG_JA, KIND_WORD, &keep, &db::ts(t0()))
            .unwrap();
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
        // Không bổ sung thẻ cho từ đã bị đánh dấu.
        assert_eq!(backfill_missing_cards(&mut conn, later).unwrap(), 0);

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
