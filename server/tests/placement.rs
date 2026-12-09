//! Mốc 5 · Bài dò đầu vào: dựng từ dữ liệu đã lưu, câu đúng → «biết từ trước», câu sai hoặc «Không
//! biết» → lỗ hổng; mục «đã biết» không bao giờ được chọn làm bài mới; kho thiếu thì bài dò rút câu và
//! nói rõ vì sao (H4); đánh dấu hàng loạt không đụng mục đã học.

mod common;

use std::collections::{HashMap, HashSet};

use common::{kana_words, noon, seed};
use lingora::assessment::placement::{self, Answer};
use lingora::planner::{self, roadmap};
use lingora::profile::{self, goal, ItemState};
use lingora::db;
use rusqlite::Connection;

fn general_goal(minutes: i64) -> goal::NewGoal {
    goal::NewGoal {
        kind: goal::GOAL_GENERAL.into(),
        target_level: None,
        self_level: None,
        exam_date: None,
        minutes_per_day: minutes,
        skipped_skills: Vec::new(),
    }
}

/// Đáp án đúng của từng câu theo nghĩa đã dựng (`w{level}-{i}`).
fn meanings(ids: &[i64], level: i64) -> HashMap<i64, String> {
    ids.iter()
        .enumerate()
        .map(|(i, id)| (*id, format!("w{level}-{i}")))
        .collect()
}

fn setup() -> (Connection, Vec<i64>) {
    let conn = db::open_in_memory().unwrap();
    let ids = kana_words(&conn, 5, 40, 100);
    (conn, ids)
}

#[test]
fn right_answers_become_known_wrong_ones_become_gaps_and_known_items_are_never_new() {
    let (mut conn, ids) = setup();
    let now = noon(0);
    let day = planner::local_day(now);
    roadmap::change_goal(&conn, &general_goal(20), "Khảo sát đầu tiên", now, day)
        .unwrap()
        .unwrap();
    let g = goal::current_goal(&conn).unwrap().unwrap();
    let started = placement::start(&conn, Some(g.id), None, now).unwrap();
    assert_eq!(started.questions.len(), placement::TARGET_QUESTIONS);
    assert!(started.note.is_none(), "{:?}", started.note);
    let right = meanings(&ids, 5);
    let mut answers = Vec::new();
    let mut known = HashSet::new();
    let mut wrong = HashSet::new();
    for (pos, q) in started.questions.iter().enumerate() {
        let expected = &right[&q.item_id];
        assert!(q.options.contains(expected), "phương án phải có đáp án đúng");
        assert_eq!(q.options.len(), placement::OPTIONS);
        let choice = match pos % 4 {
            // Đúng.
            0 | 1 => {
                known.insert(q.item_id);
                Some(expected.clone())
            }
            // Sai.
            2 => {
                wrong.insert(q.item_id);
                q.options.iter().find(|o| *o != expected).cloned()
            }
            // «Không biết».
            _ => {
                wrong.insert(q.item_id);
                None
            }
        };
        answers.push(Answer {
            position: pos,
            choice,
            response_ms: 4000,
        });
    }
    let tx = conn.transaction().unwrap();
    let out = placement::submit(&tx, started.test_id, &answers, now).unwrap().unwrap();
    tx.commit().unwrap();
    assert_eq!(out.total, 20);
    assert_eq!(out.correct, known.len() as i64);
    assert_eq!(out.known_marked, known.len());
    assert_eq!(out.gaps, wrong.len());
    for id in &known {
        assert_eq!(profile::state_of(&conn, *id).unwrap(), Some(ItemState::KnownBefore));
    }
    let gaps: HashSet<i64> = goal::gaps(&conn).unwrap().iter().map(|g| g.item_id).collect();
    assert_eq!(gaps, wrong, "mọi câu sai hoặc «Không biết» là lỗ hổng, câu đúng thì không");

    // Nộp lại: bị từ chối, không ghi thêm.
    let again = placement::submit(&conn, started.test_id, &answers, now).unwrap();
    assert_eq!(again, Err(placement::SubmitError::AlreadyFinished));
    // Lượt trả lời bài dò chỉ thêm.
    assert!(conn
        .execute("UPDATE placement_answer SET correct = 1", [])
        .is_err());

    // Chọn bài mới nhiều ngày liền: không bao giờ chọn mục «đã biết»; lỗ hổng được ưu tiên.
    let mut picked = HashSet::new();
    for d in 0..5 {
        let at = noon(d);
        for id in planner::top_up_new_words(&mut conn, at, planner::local_day(at)).unwrap() {
            picked.insert(id);
        }
    }
    assert!(picked.is_disjoint(&known), "mục «đã biết» bị chọn làm bài mới");
    let first_day: Vec<_> = planner::picks_on(&conn, day).unwrap();
    assert!(
        first_day.iter().any(|p| wrong.contains(&p.item_id)),
        "lỗ hổng phải được ưu tiên ngay ngày đầu"
    );
    let with_detail = first_day.iter().filter(|p| p.score.is_some()).count();
    assert_eq!(with_detail, first_day.len(), "mỗi lần chọn theo lộ trình có thành phần điểm");
}

#[test]
fn short_store_gives_a_shorter_test_and_says_why_without_inventing_questions() {
    let conn = db::open_in_memory().unwrap();
    seed(&conn); // 6 từ N5.
    let started = placement::start(&conn, None, None, noon(0)).unwrap();
    assert_eq!(started.questions.len(), 6);
    let note = started.note.expect("phải nói rõ vì sao ít câu");
    assert!(note.contains("N5: 6/20"), "{note}");
}

#[test]
fn self_level_centers_the_test_and_bulk_known_keeps_items_already_learning() {
    let conn = db::open_in_memory().unwrap();
    let n5 = kana_words(&conn, 5, 30, 100);
    let n4 = kana_words(&conn, 4, 30, 200);
    let n3 = kana_words(&conn, 3, 30, 300);
    let started = placement::start(&conn, None, Some(4), noon(0)).unwrap();
    let by_level = |ids: &[i64]| {
        started
            .questions
            .iter()
            .filter(|q| ids.contains(&q.item_id))
            .count()
    };
    assert_eq!((by_level(&n5), by_level(&n4), by_level(&n3)), (5, 8, 7));

    // Một từ N4 đang học: đánh dấu hàng loạt cả cấp N4 giữ nguyên nó.
    profile::start_learning(&conn, n4[0], noon(0)).unwrap();
    let out = goal::mark_known_bulk(&conn, &n4, noon(0)).unwrap();
    assert_eq!((out.marked, out.kept), (29, 1));
    assert_eq!(profile::state_of(&conn, n4[0]).unwrap(), Some(ItemState::Learning));
    assert_eq!(profile::state_of(&conn, n4[1]).unwrap(), Some(ItemState::KnownBefore));
}
