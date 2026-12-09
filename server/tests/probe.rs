//! Mốc 5 · Câu dò cho mục «đã biết»: sai thì mục về «đang học», có thẻ ôn và có lý do trong
//! `plan_pick`; đúng thì giữ nguyên; mỗi câu trả lời một lần; câu dò chỉ xen khi có thẻ để ôn.

mod common;

use std::collections::HashSet;

use common::{kana_words, noon};
use lingora::db;
use lingora::memory;
use lingora::planner::{self, probe};
use lingora::profile::{self, goal, ItemState};

#[test]
fn wrong_probe_puts_the_item_back_into_learning_with_cards_and_a_reason() {
    let mut conn = db::open_in_memory().unwrap();
    let ids = kana_words(&conn, 5, 30, 100);
    goal::mark_known_bulk(&conn, &ids[..10], noon(0)).unwrap();
    let now = noon(1);
    let day = planner::local_day(now);
    let cards = probe::todays(&conn, now, day, probe::PROBES_PER_DAY).unwrap();
    assert_eq!(cards.len(), probe::PROBES_PER_DAY);
    let known: HashSet<i64> = ids[..10].iter().copied().collect();
    assert!(cards.iter().all(|c| known.contains(&c.question.item_id)), "chỉ dò mục «đã biết»");
    // Mở lại trong ngày: cùng các câu đó, không thêm.
    let again = probe::todays(&conn, now, day, probe::PROBES_PER_DAY).unwrap();
    assert_eq!(
        again.iter().map(|c| c.id).collect::<Vec<_>>(),
        cards.iter().map(|c| c.id).collect::<Vec<_>>()
    );

    let wrong_item = cards[0].question.item_id;
    let tx = conn.transaction().unwrap();
    let out = probe::answer(&tx, cards[0].id, None, 5000, None, now, day).unwrap().unwrap();
    tx.commit().unwrap();
    assert!(!out.correct);
    assert!(out.reopened);
    assert_eq!(profile::state_of(&conn, wrong_item).unwrap(), Some(ItemState::Learning));
    assert!(!memory::cards_of_item(&conn, wrong_item).unwrap().is_empty(), "phải có thẻ ôn");
    let pick = planner::picks_on(&conn, day)
        .unwrap()
        .into_iter()
        .find(|p| p.item_id == wrong_item)
        .expect("phải có lần chọn kèm lý do");
    assert_eq!(pick.kind, probe::PICK_PROBE);
    assert!(!pick.reason.is_empty());
    assert!(goal::gap_ids(&conn).unwrap().contains(&wrong_item), "câu dò sai là lỗ hổng");

    // Câu thứ hai trả lời đúng: giữ «đã biết».
    let right_item = cards[1].question.item_id;
    let expected = format!("w5-{}", ids.iter().position(|i| *i == right_item).unwrap());
    let out = probe::answer(&conn, cards[1].id, Some(&expected), 3000, None, now, day)
        .unwrap()
        .unwrap();
    assert!(out.correct && !out.reopened);
    assert_eq!(profile::state_of(&conn, right_item).unwrap(), Some(ItemState::KnownBefore));
    // Mỗi câu trả lời một lần.
    assert_eq!(
        probe::answer(&conn, cards[1].id, None, 3000, None, now, day).unwrap(),
        Err(probe::ProbeError::AlreadyAnswered)
    );
    // Hết lượt dò hôm nay: không mở câu mới.
    assert!(probe::todays(&conn, now, day, probe::PROBES_PER_DAY).unwrap().is_empty());
    // Mục vừa dò đúng không bị dò lại ngay hôm sau.
    let next = noon(2);
    let tomorrow = probe::todays(&conn, next, planner::local_day(next), probe::PROBES_PER_DAY).unwrap();
    assert!(tomorrow.iter().all(|c| c.question.item_id != right_item));
}

#[test]
fn probes_join_the_review_queue_only_when_there_are_cards() {
    let mut conn = db::open_in_memory().unwrap();
    let ids = kana_words(&conn, 5, 30, 100);
    goal::mark_known_bulk(&conn, &ids[..20], noon(0)).unwrap();
    let now = noon(1);
    let day = planner::local_day(now);
    let q = planner::review_queue(&mut conn, now, day, 50).unwrap();
    assert!(!q.cards.is_empty(), "còn 10 từ mới cho hôm nay");
    assert_eq!(q.probes.len(), probe::PROBES_PER_DAY);

    let mut empty = db::open_in_memory().unwrap();
    let ids = kana_words(&empty, 5, 5, 100);
    goal::mark_known_bulk(&empty, &ids, noon(0)).unwrap();
    let q = planner::review_queue(&mut empty, now, day, 50).unwrap();
    assert!(q.cards.is_empty());
    assert!(q.probes.is_empty(), "không có thẻ để ôn thì không tự mở câu dò");
}
