//! Knowledge Radar MVP: câu thăm dò phần chưa học (sai không là lỗi, không thành lỗ hổng, không vào
//! lịch học), xác nhận khi đúng đủ số lần cách nhau thật (chỉ nhận diện thì ba lần; mục thành «biết
//! từ trước», không tạo thẻ, không ghi lịch sử ôn giả), sai mới thì mở lại, mở bài giảng không phải
//! là biết, lời sếp kể chỉ đẩy mục lên đầu hàng thăm dò, thông báo của Coach chỉ khi đủ căn cứ và
//! đóng được.

mod common;

use common::{kana_words, noon};
use lingora::assessment::practice;
use lingora::db;
use lingora::memory;
use lingora::planner::{self, probe, radar};
use lingora::profile::{self, goal, ItemState};

fn expected(ids: &[i64], item: i64) -> String {
    format!("w5-{}", ids.iter().position(|i| *i == item).unwrap())
}

/// Thăm dò `item` vào ngày `d` và trả lời (đúng hoặc «Không biết»).
fn explore(
    conn: &mut rusqlite::Connection,
    ids: &[i64],
    item: i64,
    d: i64,
    right: bool,
) -> probe::ProbeOutcome {
    let now = noon(d);
    let day = planner::local_day(now);
    let cards = probe::explore_todays(conn, now, day, 1, &[item]).unwrap();
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].purpose, probe::PURPOSE_EXPLORE);
    assert_eq!(cards[0].question.item_id, item);
    let ans = expected(ids, item);
    let tx = conn.transaction().unwrap();
    let mut out = probe::answer(
        &tx,
        cards[0].id,
        right.then_some(ans.as_str()),
        4000,
        None,
        now,
        day,
    )
    .unwrap()
    .unwrap();
    out.radar_confirmed = radar::after_evidence(&tx, item, now, day)
        .unwrap()
        .is_some();
    tx.commit().unwrap();
    out
}

fn count(conn: &rusqlite::Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn wrong_explore_probe_is_not_a_mistake_or_a_gap() {
    let mut conn = db::open_in_memory().unwrap();
    let ids = kana_words(&conn, 5, 12, 100);
    let item = ids[3];
    assert!(radar::add_claim(&conn, item, "học cùng bạn", noon(0)).unwrap());
    // Lời kể đã ghi thì không ghi trùng.
    assert!(!radar::add_claim(&conn, item, "học cùng bạn", noon(0)).unwrap());
    // Mục sếp kể đứng đầu hàng thăm dò.
    let cands = radar::explore_candidates(&conn, noon(1), planner::local_day(noon(1))).unwrap();
    assert_eq!(cands.first(), Some(&item));

    let out = explore(&mut conn, &ids, item, 1, false);
    assert!(!out.correct && !out.reopened && !out.radar_confirmed);
    assert_eq!(out.purpose, probe::PURPOSE_EXPLORE);
    assert_eq!(
        profile::state_of(&conn, item).unwrap(),
        None,
        "không vào lịch học"
    );
    assert!(
        memory::cards_of_item(&conn, item).unwrap().is_empty(),
        "không tạo thẻ"
    );
    assert!(
        !goal::gap_ids(&conn).unwrap().contains(&item),
        "không thành lỗ hổng"
    );
    assert!(
        probe::results(&conn).unwrap().is_empty(),
        "câu thăm dò không tính vào câu dò «đã biết»"
    );
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM radar_claim WHERE status = 'not_yet'"
        ),
        1
    );
    // Sai rồi thì chưa thăm dò lại trong 30 ngày.
    let later = noon(5);
    let cands = radar::explore_candidates(&conn, later, planner::local_day(later)).unwrap();
    assert!(!cands.contains(&item));
}

#[test]
fn recognition_needs_three_spaced_occasions_and_confirms_without_fake_history() {
    let mut conn = db::open_in_memory().unwrap();
    let ids = kana_words(&conn, 5, 12, 100);
    let item = ids[5];
    radar::add_claim(&conn, item, "xem video", noon(0)).unwrap();

    // Lần 1 đúng: chưa xác nhận; mục chờ thêm bằng chứng và đứng đầu hàng thăm dò.
    let out = explore(&mut conn, &ids, item, 1, true);
    assert!(out.correct && !out.radar_confirmed);
    assert_eq!(profile::state_of(&conn, item).unwrap(), None);
    assert_eq!(
        radar::stage_of(&conn, item).unwrap(),
        radar::Stage::Approached
    );
    let s = radar::summary(&conn, noon(1)).unwrap();
    assert_eq!(s.pending.len(), 1);
    assert_eq!(s.pending[0].item_id, item);
    assert!(
        s.pending[0].note.contains("cần thêm 2 lần đúng"),
        "{}",
        s.pending[0].note
    );
    assert!(s.pending[0].note.contains("chỉ nhận diện"));
    // Cùng ngày: không hỏi lại mục vừa thăm dò.
    let cands = radar::explore_candidates(&conn, noon(1), planner::local_day(noon(1))).unwrap();
    assert!(!cands.contains(&item));
    let cands = radar::explore_candidates(&conn, noon(2), planner::local_day(noon(2))).unwrap();
    assert_eq!(cands.first(), Some(&item));

    // Lần 2 đúng: chỉ nhận diện (chọn đáp án) nên hai lần chưa đủ.
    let out = explore(&mut conn, &ids, item, 2, true);
    assert!(!out.radar_confirmed);
    // Lần 3 đúng: xác nhận, mục thành «biết từ trước».
    let out = explore(&mut conn, &ids, item, 3, true);
    assert!(out.radar_confirmed);
    assert_eq!(
        profile::state_of(&conn, item).unwrap(),
        Some(ItemState::KnownBefore)
    );
    assert_eq!(
        radar::stage_of(&conn, item).unwrap(),
        radar::Stage::KnownBefore
    );
    assert!(
        memory::cards_of_item(&conn, item).unwrap().is_empty(),
        "không tạo thẻ"
    );
    assert_eq!(
        count(&conn, "SELECT COUNT(*) FROM review_log"),
        0,
        "không ghi lịch sử ôn giả"
    );
    let ev: String = conn
        .query_row(
            "SELECT evidence FROM radar_confirm WHERE item_id = ?1",
            [item],
            |r| r.get(0),
        )
        .unwrap();
    let ev: serde_json::Value = serde_json::from_str(&ev).unwrap();
    assert_eq!(ev.as_array().unwrap().len(), 3);
    assert!(ev.as_array().unwrap().iter().all(|e| e["correct"] == true
        && e["source"] == "probe"
        && e["kind"] == "recognition"
        && e["hinted"] == false));
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM radar_claim WHERE status = 'verified'"
        ),
        1
    );
    // Mục đã xác nhận không còn trong hàng thăm dò, không nhận lời kể mới.
    let cands = radar::explore_candidates(&conn, noon(4), planner::local_day(noon(4))).unwrap();
    assert!(!cands.contains(&item));
    assert!(!radar::add_claim(&conn, item, "lại học", noon(4)).unwrap());
    // Xác nhận rồi vẫn được hỏi lại bằng câu dò «đã biết» sau 30 ngày.
    let far = noon(40);
    let verify = probe::todays(&conn, far, planner::local_day(far), 5).unwrap();
    let card = verify
        .iter()
        .find(|c| c.question.item_id == item && c.purpose == probe::PURPOSE_VERIFY)
        .expect("câu dò lại mục Radar đã xác nhận");

    // Sai mới: mục mở lại, về lịch học, thôi tính là đã xác nhận.
    let tx = conn.transaction().unwrap();
    let out = probe::answer(&tx, card.id, None, 3000, None, far, planner::local_day(far))
        .unwrap()
        .unwrap();
    tx.commit().unwrap();
    assert!(out.reopened);
    assert_eq!(
        profile::state_of(&conn, item).unwrap(),
        Some(ItemState::Learning)
    );
    assert!(!memory::cards_of_item(&conn, item).unwrap().is_empty());
    assert!(radar::confirmed_at(&conn, item).unwrap().is_none());
    let s = radar::summary(&conn, far).unwrap();
    assert_eq!(s.confirmed_total, 0);
    assert_eq!(s.reopened.len(), 1);
    assert_eq!(s.reopened[0].item_id, item);
}

#[test]
fn two_answers_across_midnight_are_one_occasion() {
    let mut conn = db::open_in_memory().unwrap();
    let ids = kana_words(&conn, 5, 12, 100);
    let item = ids[4];
    for (d, h) in [(1, 23), (2, 1)] {
        let now = noon(d) + chrono::Duration::hours(h - 12);
        let day = planner::local_day(now);
        let cards = probe::explore_todays(&conn, now, day, 1, &[item]).unwrap();
        let tx = conn.transaction().unwrap();
        let ans = expected(&ids, item);
        probe::answer(&tx, cards[0].id, Some(ans.as_str()), 3000, None, now, day)
            .unwrap()
            .unwrap();
        tx.commit().unwrap();
    }
    let ev = radar::evidence_of(&conn, item).unwrap();
    assert_eq!(ev.len(), 2);
    assert_eq!(radar::occasions(&ev), 1, "hai ngày nhưng chỉ cách hai giờ");
}

#[test]
fn opening_a_lesson_is_not_knowing_it() {
    let conn = db::open_in_memory().unwrap();
    let ids = kana_words(&conn, 5, 12, 100);
    let item = ids[2];
    assert_eq!(radar::stage_of(&conn, item).unwrap(), radar::Stage::New);
    radar::add_claim(&conn, item, "học cùng bạn", noon(0)).unwrap();
    practice::record_lesson_open(&conn, item, noon(0)).unwrap();
    let stage = radar::stage_of(&conn, item).unwrap();
    assert_eq!(stage, radar::Stage::Opened);
    assert!(!stage.skips_new_learning());
    assert_eq!(profile::state_of(&conn, item).unwrap(), None);
    // Vẫn được thăm dò như mọi mục chưa biết.
    let cands = radar::explore_candidates(&conn, noon(1), planner::local_day(noon(1))).unwrap();
    assert!(cands.contains(&item));
}

#[test]
fn coach_notice_needs_enough_evidence_and_can_be_dismissed() {
    let mut conn = db::open_in_memory().unwrap();
    let ids = kana_words(&conn, 5, 12, 100);
    // Chưa có gì: không thông báo.
    assert!(radar::notice(&conn, noon(1)).unwrap().is_none());
    // Hai mục xác nhận (sáu câu thăm dò đều đúng, mỗi mục ba ngày): tín hiệu thăm dò đủ nên báo.
    for item in [ids[1], ids[2]] {
        for d in 1..=3 {
            explore(&mut conn, &ids, item, d, true);
        }
    }
    let n = radar::notice(&conn, noon(3))
        .unwrap()
        .expect("đủ căn cứ thì báo");
    assert_eq!(n.confirmed.len(), 2);
    assert_eq!(n.stats.answered, 6);
    assert_eq!(n.stats.correct, 6);
    assert!(n.stats.signal);
    assert!(
        n.text.contains("6 câu") && n.text.contains("2 mục"),
        "{}",
        n.text
    );
    // Không có mục tiêu thì simulator không tính được ngày: không nói lộ trình ngắn lại.
    assert_eq!(n.days_saved, None);
    assert!(
        !n.title.contains("sớm hơn") && !n.text.contains("sớm hơn"),
        "{}",
        n.text
    );
    // Không khẳng định sếp học ở đâu: chỉ hỏi.
    assert!(n.ask.ends_with('.') && n.ask.contains('?'));
    for word in ["YouTube", "video", "bạn bè"] {
        assert!(!n.text.contains(word), "không đoán nguồn học: {}", n.text);
    }
    radar::dismiss_notice(&conn, noon(3)).unwrap();
    assert!(radar::notice(&conn, noon(3)).unwrap().is_none());
    // Một câu đúng nữa (tín hiệu vẫn còn) nhưng chưa có mục mới xác nhận và vừa đóng: không báo lại.
    explore(&mut conn, &ids, ids[3], 4, true);
    assert!(radar::notice(&conn, noon(4)).unwrap().is_none());
}

#[test]
fn explore_count_follows_the_five_percent_share() {
    assert_eq!(radar::explore_count(0), 0);
    assert_eq!(radar::explore_count(10), 1);
    assert_eq!(radar::explore_count(40), 2);
}

#[test]
fn a_new_mistake_reopens_only_radar_confirmed_items() {
    let mut conn = db::open_in_memory().unwrap();
    let ids = kana_words(&conn, 5, 12, 100);
    let (radar_item, marked) = (ids[6], ids[7]);
    for d in 1..=3 {
        explore(&mut conn, &ids, radar_item, d, true);
    }
    profile::mark_known(&conn, marked, noon(3)).unwrap();
    let now = noon(5);
    let day = planner::local_day(now);
    // Mục sếp tự đánh dấu «đã biết»: giữ luật cũ, chỉ câu dò lại mới mở.
    assert!(!radar::after_error(&conn, marked, now, day).unwrap());
    assert_eq!(
        profile::state_of(&conn, marked).unwrap(),
        Some(ItemState::KnownBefore)
    );
    // Mục Radar xác nhận: sai mới (làm thử sai) thì về lịch học, có thẻ đến hạn, có lý do.
    assert!(radar::after_error(&conn, radar_item, now, day).unwrap());
    assert_eq!(
        profile::state_of(&conn, radar_item).unwrap(),
        Some(ItemState::Learning)
    );
    assert!(!memory::cards_of_item(&conn, radar_item).unwrap().is_empty());
    assert!(radar::confirmed_at(&conn, radar_item).unwrap().is_none());
    // Đã mở lại thì không mở lần nữa.
    assert!(!radar::after_error(&conn, radar_item, now, day).unwrap());
}
