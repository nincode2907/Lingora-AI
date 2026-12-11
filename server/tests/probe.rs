//! Mốc 5 · Câu dò cho mục «đã biết»: sai thì mục về «đang học», có thẻ ôn đến hạn ngay (kể cả thẻ đã
//! có lịch dài; nhật ký cũ giữ nguyên) và có lý do trong `plan_pick`; đúng thì giữ nguyên; mỗi câu
//! trả lời một lần; mỗi buổi có câu dò khi còn mục «đã biết» chưa dò; câu dò chỉ xen khi có thẻ để ôn;
//! số «vững» dựng từ lịch sử (Tiến bộ) tính cả mốc hạ lịch do câu dò sai.

mod common;

use std::collections::HashSet;

use chrono::Duration;
use common::{kana_words, noon};
use lingora::db;
use lingora::memory::{self, Answer, Grade};
use lingora::motivation::progress;
use lingora::planner::{self, probe};
use lingora::profile::{self, goal, ItemState};

#[test]
fn wrong_probe_puts_the_item_back_into_learning_with_cards_and_a_reason() {
    let mut conn = db::open_in_memory().unwrap();
    let ids = kana_words(&conn, 5, 30, 100);
    goal::mark_known_bulk(&conn, &ids[..10], noon(0)).unwrap();
    let now = noon(1);
    let day = planner::local_day(now);
    let cards = probe::todays(&conn, now, day, probe::PROBES_PER_SESSION).unwrap();
    assert_eq!(cards.len(), probe::PROBES_PER_SESSION);
    let known: HashSet<i64> = ids[..10].iter().copied().collect();
    assert!(
        cards.iter().all(|c| known.contains(&c.question.item_id)),
        "chỉ dò mục “đã biết”"
    );
    // Mở lại khi chưa trả lời: cùng các câu đó, không thêm.
    let again = probe::todays(&conn, now, day, probe::PROBES_PER_SESSION).unwrap();
    assert_eq!(
        again.iter().map(|c| c.id).collect::<Vec<_>>(),
        cards.iter().map(|c| c.id).collect::<Vec<_>>()
    );

    let wrong_item = cards[0].question.item_id;
    let tx = conn.transaction().unwrap();
    let out = probe::answer(&tx, cards[0].id, None, 5000, None, now, day)
        .unwrap()
        .unwrap();
    tx.commit().unwrap();
    assert!(!out.correct);
    assert!(out.reopened);
    assert_eq!(
        profile::state_of(&conn, wrong_item).unwrap(),
        Some(ItemState::Learning)
    );
    assert!(
        !memory::cards_of_item(&conn, wrong_item).unwrap().is_empty(),
        "phải có thẻ ôn"
    );
    let pick = planner::picks_on(&conn, day)
        .unwrap()
        .into_iter()
        .find(|p| p.item_id == wrong_item)
        .expect("phải có lần chọn kèm lý do");
    assert_eq!(pick.kind, probe::PICK_PROBE);
    assert!(!pick.reason.is_empty());
    assert!(
        goal::gap_ids(&conn).unwrap().contains(&wrong_item),
        "câu dò sai là lỗ hổng"
    );

    // Câu thứ hai trả lời đúng: giữ «đã biết».
    let right_item = cards[1].question.item_id;
    let expected = format!("w5-{}", ids.iter().position(|i| *i == right_item).unwrap());
    let out = probe::answer(&conn, cards[1].id, Some(&expected), 3000, None, now, day)
        .unwrap()
        .unwrap();
    assert!(out.correct && !out.reopened);
    assert_eq!(
        profile::state_of(&conn, right_item).unwrap(),
        Some(ItemState::KnownBefore)
    );
    // Mỗi câu trả lời một lần.
    assert_eq!(
        probe::answer(&conn, cards[1].id, None, 3000, None, now, day).unwrap(),
        Err(probe::ProbeError::AlreadyAnswered)
    );
    // Buổi sau trong ngày (ví dụ «Bắt đầu 5 phút» buổi tối): còn mục «đã biết» chưa dò thì có câu
    // mới, không hỏi lại mục vừa dò.
    let evening = now + Duration::hours(6);
    let later = probe::todays(&conn, evening, day, 1).unwrap();
    assert_eq!(later.len(), 1);
    let asked: HashSet<i64> = cards.iter().map(|c| c.question.item_id).collect();
    assert!(!asked.contains(&later[0].question.item_id));
    // Mục vừa dò đúng không bị dò lại ngay hôm sau.
    let next = noon(2);
    let tomorrow = probe::todays(
        &conn,
        next,
        planner::local_day(next),
        probe::PROBES_PER_SESSION,
    )
    .unwrap();
    assert!(tomorrow.iter().all(|c| c.question.item_id != right_item));
}

#[test]
fn wrong_probe_brings_a_long_scheduled_card_due_now_and_keeps_old_logs() {
    let mut conn = db::open_in_memory().unwrap();
    let ids = kana_words(&conn, 5, 10, 100);
    let item = ids[0];
    // Từ đã học tới khi lịch giãn từ 7 ngày, rồi sếp đánh dấu «đã biết».
    profile::start_learning(&conn, item, noon(0)).unwrap();
    let mut at = noon(0);
    for skill in planner::WORD_SKILLS {
        let card = memory::ensure_card(&conn, item, skill, at).unwrap();
        for _ in 0..30 {
            let row = memory::get_card(&conn, card).unwrap().unwrap();
            if row.is_solid() {
                break;
            }
            at = at.max(row.due);
            let a = Answer {
                grade: Grade::Good,
                shown_at: at,
                response_ms: 3000,
                exercise_type: "flip".into(),
                session_id: None,
            };
            memory::answer(&mut conn, card, &a, at).unwrap().unwrap();
        }
    }
    assert!(goal::solid_items(&conn).unwrap().contains(&item));
    profile::mark_known(&conn, item, at).unwrap();
    let solid_before = progress::SolidIndex::load(&conn).unwrap().solid_at(at);
    assert!(solid_before.contains(&item), "lịch sử thấy từ đã vững");
    let logs = memory::log_count(&conn).unwrap();

    let now = at + Duration::days(1);
    let day = planner::local_day(now);
    assert!(
        memory::cards_of_item(&conn, item)
            .unwrap()
            .iter()
            .all(|c| c.due > now && c.is_solid()),
        "thẻ đang hẹn lịch dài"
    );
    let cards = probe::todays(&conn, now, day, 1).unwrap();
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].question.item_id, item);
    let tx = conn.transaction().unwrap();
    let out = probe::answer(&tx, cards[0].id, None, 4000, None, now, day)
        .unwrap()
        .unwrap();
    tx.commit().unwrap();
    assert!(out.reopened);

    // Thẻ cũ đến hạn ngay, không còn «vững»; nhật ký ôn cũ giữ nguyên; mục là lỗ hổng.
    for c in memory::cards_of_item(&conn, item).unwrap() {
        assert!(c.due <= now, "{} chưa đến hạn", c.skill);
        assert!(!c.is_solid());
    }
    assert_eq!(memory::log_count(&conn).unwrap(), logs);
    assert!(goal::gap_ids(&conn).unwrap().contains(&item));
    // Số «vững» dựng từ lịch sử (màn Tiến bộ) khớp thẻ hiện tại ngay sau câu dò sai; trước mốc đó
    // lịch sử giữ nguyên.
    let idx = progress::SolidIndex::load(&conn).unwrap();
    assert_eq!(idx.solid_at(now), goal::solid_items(&conn).unwrap());
    assert!(!idx.solid_at(now).contains(&item));
    assert_eq!(idx.solid_at(at), solid_before);
    let p = progress::progress(&conn, now, day).unwrap();
    assert_eq!(p.solid_now, goal::solid_items(&conn).unwrap().len() as i64);
    let q = planner::review_queue(&mut conn, now, day, 50).unwrap();
    assert!(
        q.cards.iter().any(|c| c.item_id == item),
        "hôm nay có thẻ để ôn lại"
    );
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
    assert_eq!(q.probes.len(), probe::PROBES_PER_SESSION);

    let mut empty = db::open_in_memory().unwrap();
    let ids = kana_words(&empty, 5, 5, 100);
    goal::mark_known_bulk(&empty, &ids, noon(0)).unwrap();
    let q = planner::review_queue(&mut empty, now, day, 50).unwrap();
    assert!(q.cards.is_empty());
    assert!(
        q.probes.is_empty(),
        "không có thẻ để ôn thì không tự mở câu dò"
    );
}

/// Câu dò sai trả mọi nghĩa đúng thành danh sách: một nghĩa có thể chứa "; " (như "mắc lỗi; làm
/// sai") nên giao diện không phải tách chuỗi `expected` mới tô được phương án đúng.
#[test]
fn wrong_probe_returns_each_accepted_meaning_as_a_list() {
    let mut conn = db::open_in_memory().unwrap();
    let ids = kana_words(&conn, 5, 30, 100);
    for id in &ids {
        lingora::content::set_ai_field(
            &conn,
            *id,
            "meanings_vi",
            &serde_json::to_string(&[format!("mắc lỗi {id}; làm sai"), "nhầm lẫn".into()]).unwrap(),
            &common::now_s(),
        )
        .unwrap();
    }
    goal::mark_known_bulk(&conn, &ids[..10], noon(0)).unwrap();
    let now = noon(1);
    let day = planner::local_day(now);
    let cards = probe::todays(&conn, now, day, 1).unwrap();
    let item = cards[0].question.item_id;
    let tx = conn.transaction().unwrap();
    let out = probe::answer(&tx, cards[0].id, None, 4000, None, now, day)
        .unwrap()
        .unwrap();
    tx.commit().unwrap();
    assert!(!out.correct);
    let first = format!("mắc lỗi {item}; làm sai");
    assert_eq!(
        out.expected_list,
        vec![first.clone(), "nhầm lẫn".to_string()]
    );
    assert!(
        cards[0].question.options.contains(&first),
        "phương án đúng là nghĩa đầu, nguyên văn: {:?}",
        cards[0].question.options
    );
}
