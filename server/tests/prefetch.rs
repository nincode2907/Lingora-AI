//! Soạn trước nội dung tiếng Việt: mục sắp đề xuất mà chưa có nghĩa tiếng Việt được xếp việc AI ở
//! nền (không gọi AI), không xếp cho mục đã có nghĩa (kể cả bản sếp sửa tay), không vượt giới hạn
//! nhìn trước, không xếp trùng khi gọi lại.

mod common;

use common::{kana_words, noon, pattern, seed};
use lingora::ai::schema::{
    KIND_GRAMMAR_ENRICH, KIND_GRAMMAR_EXERCISES, KIND_KANJI_ENRICH, KIND_WORD_ENRICH,
};
use lingora::ai::{self};
use lingora::content;
use lingora::planner::prefetch::{self, LOOKAHEAD_WORDS, MAX_OPEN};
use lingora::planner::{self, roadmap};
use lingora::profile::goal;
use lingora::{db, planner::local_day};
use rusqlite::Connection;

fn jobs_of(conn: &Connection, kind: &str) -> i64 {
    ai::open_jobs(conn, kind).unwrap()
}

fn mem() -> Connection {
    db::open_in_memory().unwrap()
}

#[test]
fn proposed_words_without_vietnamese_are_queued_and_a_second_call_adds_nothing() {
    let conn = mem();
    let ids = kana_words(&conn, 5, 10, 100);
    let n = prefetch::enqueue_lookahead(&conn, &ids, noon(0)).unwrap();
    assert_eq!(n, 10);
    assert_eq!(jobs_of(&conn, KIND_WORD_ENRICH), 10);
    assert_eq!(ai::open_enrich_jobs(&conn).unwrap(), 10);
    // Gọi lại (cả hai kiểu) không thêm việc nào.
    assert_eq!(
        prefetch::enqueue_lookahead(&conn, &ids, noon(0)).unwrap(),
        0
    );
    assert_eq!(prefetch::enqueue_shown(&conn, &ids, noon(1)).unwrap(), 0);
    assert_eq!(jobs_of(&conn, KIND_WORD_ENRICH), 10);
}

#[test]
fn items_that_already_have_vietnamese_or_a_manual_edit_are_skipped() {
    let conn = mem();
    let ids = kana_words(&conn, 5, 4, 100);
    let now = common::now_s();
    // 0: nghĩa do AI soạn; 1: nghĩa sếp sửa tay; 2, 3: chưa có.
    content::set_ai_field(&conn, ids[0], "meanings_vi", r#"["a"]"#, &now).unwrap();
    content::set_manual_field(&conn, ids[1], "meanings_vi", r#"["b"]"#, &now).unwrap();
    let n = prefetch::enqueue_lookahead(&conn, &ids, noon(0)).unwrap();
    assert_eq!(n, 2);
    for id in &ids[..2] {
        assert!(ai::job_for_item(&conn, KIND_WORD_ENRICH, *id)
            .unwrap()
            .is_none());
    }
    for id in &ids[2..] {
        assert!(ai::job_for_item(&conn, KIND_WORD_ENRICH, *id)
            .unwrap()
            .is_some());
    }
    // Bản sếp sửa tay vẫn nguyên.
    let (value, origin) = content::field_with_origin(&conn, ids[1], "meanings_vi")
        .unwrap()
        .unwrap();
    assert_eq!((value.as_str(), origin.as_str()), (r#"["b"]"#, "manual"));
}

#[test]
fn a_finished_or_failed_job_is_not_queued_again() {
    let conn = mem();
    let ids = kana_words(&conn, 5, 2, 100);
    prefetch::enqueue_lookahead(&conn, &ids, noon(0)).unwrap();
    conn.execute(
        "UPDATE ai_job SET status = 'failed', error = 'x' WHERE input_key = ?1",
        [ai::item_key(ids[0])],
    )
    .unwrap();
    conn.execute(
        "UPDATE ai_job SET status = 'done' WHERE input_key = ?1",
        [ai::item_key(ids[1])],
    )
    .unwrap();
    assert_eq!(
        prefetch::enqueue_shown(&conn, &ids, noon(1)).unwrap(),
        0,
        "việc đã dừng hay đã xong chờ sếp bấm “Thử lại”, không tự xếp lại"
    );
    let job = ai::job_for_item(&conn, KIND_WORD_ENRICH, ids[0])
        .unwrap()
        .unwrap();
    assert_eq!(job.status, "failed");
}

#[test]
fn lookahead_stops_at_the_open_job_cap_but_shown_items_do_not() {
    let conn = mem();
    let ids = kana_words(&conn, 5, 100, 100);
    // Danh sách dài: chỉ xét phần đầu và không vượt trần việc đang chờ.
    let n = prefetch::enqueue_lookahead(&conn, &ids, noon(0)).unwrap();
    assert!(n > 0 && n as i64 <= MAX_OPEN, "{n}");
    assert!(
        ai::job_for_item(&conn, KIND_WORD_ENRICH, ids[99])
            .unwrap()
            .is_none(),
        "mục cuối danh sách rất dài không được soạn trước"
    );
    // Chất tới trần rồi thì soạn trước dừng.
    let more = kana_words(&conn, 4, 80, 100);
    prefetch::enqueue_lookahead(&conn, &more, noon(0)).unwrap();
    assert!(ai::open_enrich_jobs(&conn).unwrap() <= MAX_OPEN);
    let open = ai::open_enrich_jobs(&conn).unwrap();
    assert_eq!(open, MAX_OPEN);
    let extra = kana_words(&conn, 3, 3, 100);
    assert_eq!(
        prefetch::enqueue_lookahead(&conn, &extra, noon(0)).unwrap(),
        0
    );
    // Mục đang hiện hôm nay thì vẫn được xếp.
    assert_eq!(prefetch::enqueue_shown(&conn, &extra, noon(0)).unwrap(), 3);
}

#[test]
fn kanji_and_grammar_get_only_the_vietnamese_job() {
    let conn = mem();
    let s = seed(&conn);
    let g = pattern_with_meaning(&conn);
    let n = prefetch::enqueue_lookahead(&conn, &[s.k_gaku, g, s.gakusei], noon(0)).unwrap();
    assert_eq!(n, 3);
    assert_eq!(jobs_of(&conn, KIND_KANJI_ENRICH), 1);
    assert_eq!(jobs_of(&conn, KIND_GRAMMAR_ENRICH), 1);
    assert_eq!(jobs_of(&conn, KIND_WORD_ENRICH), 1);
    assert_eq!(
        jobs_of(&conn, KIND_GRAMMAR_EXERCISES),
        0,
        "bài tập ngữ pháp chỉ xếp khi mẫu được chọn học"
    );
}

fn pattern_with_meaning(conn: &Connection) -> i64 {
    let id = pattern(conn, "〜から", 5, 1);
    content::set_source_field(conn, id, "meaning_en", "because", "test", &common::now_s()).unwrap();
    id
}

#[test]
fn retired_and_unknown_items_are_ignored() {
    let conn = mem();
    let ids = kana_words(&conn, 5, 2, 100);
    conn.execute(
        "UPDATE knowledge_item SET retired_at = ?2 WHERE id = ?1",
        rusqlite::params![ids[0], common::now_s()],
    )
    .unwrap();
    let n = prefetch::enqueue_lookahead(&conn, &[ids[0], ids[1], 9_999_999], noon(0)).unwrap();
    assert_eq!(n, 1);
}

fn general_goal() -> goal::NewGoal {
    goal::NewGoal {
        kind: goal::GOAL_GENERAL.into(),
        target_level: None,
        self_level: None,
        exam_date: None,
        minutes_per_day: 20,
        skipped_skills: Vec::new(),
    }
}

#[test]
fn picking_new_words_queues_them_and_the_next_ones_within_the_lookahead() {
    let mut conn = mem();
    let ids = kana_words(&conn, 5, 100, 100);
    let now = noon(0);
    let day = local_day(now);
    roadmap::change_goal(&conn, &general_goal(), "Khảo sát đầu tiên", now, day)
        .unwrap()
        .unwrap();
    roadmap::finalize(&conn, now, day).unwrap().unwrap();
    // Một từ đã có nghĩa tiếng Việt thì không xếp việc.
    content::set_ai_field(&conn, ids[0], "meanings_vi", r#"["x"]"#, &common::now_s()).unwrap();
    let picked = planner::top_up_new_words(&mut conn, now, day).unwrap();
    let words: Vec<i64> = picked.iter().copied().filter(|i| ids.contains(i)).collect();
    assert!(!words.is_empty());
    for id in &words {
        let has_vi = *id == ids[0];
        assert_eq!(
            ai::job_for_item(&conn, KIND_WORD_ENRICH, *id)
                .unwrap()
                .is_some(),
            !has_vi,
            "từ chọn hôm nay {id}"
        );
    }
    let queued = jobs_of(&conn, KIND_WORD_ENRICH) as usize;
    assert!(
        queued <= words.len() + LOOKAHEAD_WORDS,
        "{queued} việc vượt phần chọn hôm nay + nhìn trước"
    );
    assert!(queued > words.len() - 1, "phải soạn trước cả phần kế tiếp");
    // Mở lại Hôm nay nhiều lần: không thêm việc.
    for _ in 0..3 {
        planner::today::today(&mut conn, now, day).unwrap();
    }
    assert_eq!(jobs_of(&conn, KIND_WORD_ENRICH) as usize, queued);
}

#[test]
fn opening_today_queues_picks_that_have_no_job_yet() {
    let mut conn = mem();
    let ids = kana_words(&conn, 5, 5, 100);
    let now = noon(0);
    let day = local_day(now);
    // Từ được chọn bằng đường khác (không qua soạn trước): Hôm nay xếp việc cho nó.
    conn.execute(
        "INSERT INTO plan_pick (item_id, reason, picked_at, local_day, kind)
         VALUES (?1, 'thử', ?2, ?3, 'daily')",
        rusqlite::params![ids[0], db::ts(now), day.format("%Y-%m-%d").to_string()],
    )
    .unwrap();
    assert_eq!(jobs_of(&conn, KIND_WORD_ENRICH), 0);
    planner::today::today(&mut conn, now, day).unwrap();
    assert!(ai::job_for_item(&conn, KIND_WORD_ENRICH, ids[0])
        .unwrap()
        .is_some());
}

/// C2 (nhanxet 12/12): mẫu sắp học có giải thích tiếng Việt thì được soạn trước bài giảng có cấu trúc;
/// chưa có giải thích thì chờ (đầu vào chưa đủ), đã có bài giảng hay đã có việc thì thôi, và mỗi lần chỉ
/// soạn một ít để kiểm chất lượng thật trước khi soạn hàng loạt.
#[test]
fn upcoming_patterns_get_their_lesson_prepared_a_few_at_a_time() {
    use lingora::ai::schema::KIND_GRAMMAR_LESSON;
    let conn = mem();
    let now = noon(0);
    let ts = db::ts(now);
    let ids: Vec<i64> = (0..6)
        .map(|i| pattern(&conn, &format!("〜パターン{i}"), 5, i))
        .collect();
    // Chưa có giải thích: chưa soạn bài giảng.
    assert_eq!(prefetch::enqueue_lessons(&conn, &ids, now).unwrap(), 0);
    for id in &ids {
        content::set_ai_field(
            &conn,
            *id,
            content::FIELD_EXPLANATION_VI,
            "Giải thích.",
            &ts,
        )
        .unwrap();
    }
    // Mẫu đầu đã có bài giảng (bản sửa tay cũng tính): bỏ qua.
    content::set_ai_field(&conn, ids[0], content::FIELD_LESSON, "{}", &ts).unwrap();
    let n = prefetch::enqueue_lessons(&conn, &ids, now).unwrap();
    assert_eq!(n as i64, prefetch::MAX_OPEN_LESSONS);
    assert_eq!(
        jobs_of(&conn, KIND_GRAMMAR_LESSON),
        prefetch::MAX_OPEN_LESSONS
    );
    assert!(
        ai::job_by_key(&conn, KIND_GRAMMAR_LESSON, &ai::item_key(ids[0]))
            .unwrap()
            .is_none()
    );
    // Hàng chờ đã đủ: gọi lại không thêm.
    assert_eq!(prefetch::enqueue_lessons(&conn, &ids, now).unwrap(), 0);
}
