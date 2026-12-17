//! Mốc 5 · Động lực trên dữ liệu thử 2 tuần dựng bằng mã (mốc giờ 12:00 UTC): số phút từng ngày và
//! tích luỹ, khớp tổng kết buổi (H3); so với hôm qua; tiến bộ tuần; ba thẻ với số «vững» dựng lại từ
//! nhật ký khớp số đếm trực tiếp (H2); lịch ô màu; độ đều đặn X/28; chuỗi ngày với ngày nghỉ mỗi tuần
//! (H5); thành tựu có ngày; bằng chứng tiến bộ chỉ dùng mục mới của tuần trước, kết quả AI sai khuôn
//! không ghi gì; AI tắt thì lộ trình, hôm nay và thống kê vẫn chạy.

mod common;

use std::collections::{BTreeMap, HashSet};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, NaiveDate, Utc};
use common::{kana_words, noon};
use lingora::ai::client::ScriptedAi;
use lingora::ai::{self, schema, RunOutcome};
use lingora::assessment::reading;
use lingora::content::reading as reading_content;
use lingora::memory::{self, Answer, Grade};
use lingora::motivation::progress::SolidIndex;
use lingora::motivation::{self, achievement, evidence, growth, progress, rhythm, time};
use lingora::planner::{self, quick};
use lingora::profile::goal;
use lingora::{db, http};
use rusqlite::Connection;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const MS: i64 = 6000;
/// Ngày nghỉ hẳn (tuần 30/11–06/12) và ngày chỉ «giữ nhịp» (tuần 07/12–13/12).
const REST_DAY: i64 = 2;
const RHYTHM_DAY: i64 = 8;
const LAST: i64 = 13;
/// Ngày có thêm một bài đọc.
const READING_DAY: i64 = 4;

fn grade_for(item: i64) -> Grade {
    if item % 3 == 0 {
        Grade::Easy
    } else {
        Grade::Good
    }
}

fn answer(conn: &mut Connection, card: i64, item: i64, at: DateTime<Utc>, session: Option<i64>) {
    answer_as(conn, card, item, at, session, "flip");
}

fn answer_as(
    conn: &mut Connection,
    card: i64,
    item: i64,
    at: DateTime<Utc>,
    session: Option<i64>,
    exercise_type: &str,
) {
    let a = Answer {
        grade: grade_for(item),
        shown_at: at - Duration::milliseconds(MS),
        response_ms: MS,
        exercise_type: exercise_type.into(),
        session_id: session,
    };
    memory::answer(conn, card, &a, at).unwrap().unwrap();
}

/// Một ngày học thường: chọn từ mới rồi ôn tới khi hết thẻ đến hạn (thẻ vừa học lại đến hạn sau vài
/// phút thì ôn tiếp, như hàng ôn của app). Như máy chủ, ghi mức của ngày sau mỗi lượt. Trả số lượt.
fn study_day(conn: &mut Connection, d: i64) -> i64 {
    study_day_as(conn, d, "flip")
}

/// Như [`study_day`], nhưng mọi lượt ghi với dạng bài `exercise_type`.
fn study_day_as(conn: &mut Connection, d: i64, exercise_type: &str) -> i64 {
    let at = noon(d);
    let day = planner::local_day(at);
    planner::top_up_new_words(conn, at, day).unwrap();
    let mut t = at;
    let mut n = 0;
    for _ in 0..1000 {
        let due = memory::due_cards(conn, t).unwrap();
        let Some(c) = due.first() else { break };
        t += Duration::seconds(7);
        answer_as(conn, c.id, c.item_id, t, None, exercise_type);
        motivation::after_activity(conn, t, day).unwrap();
        n += 1;
    }
    assert!(memory::due_cards(conn, t).unwrap().is_empty());
    n
}

/// Một buổi 5 phút; `only` giới hạn số câu trả lời. Trả (số lượt, id buổi).
fn quick_day(conn: &mut Connection, d: i64, only: Option<usize>) -> (i64, i64) {
    let at = noon(d);
    let day = planner::local_day(at);
    let pack = quick::build_pack(conn, at, day).unwrap();
    let plan: Vec<i64> = pack.cards.iter().map(|c| c.id).collect();
    let sid = motivation::start_session(conn, pack.target, &plan, at, day).unwrap();
    let mut t = at;
    let n = only.unwrap_or(pack.cards.len()).min(pack.cards.len());
    for c in &pack.cards[..n] {
        t += Duration::seconds(7);
        answer(conn, c.id, c.item_id, t, Some(sid));
    }
    motivation::finish_session(
        conn,
        sid,
        motivation::Outcome::Done,
        t + Duration::seconds(1),
    )
    .unwrap();
    motivation::after_activity(conn, t + Duration::seconds(1), day).unwrap();
    (n as i64, sid)
}

struct TwoWeeks {
    conn: Connection,
    answers: BTreeMap<i64, i64>,
    last_session: i64,
}

fn two_weeks() -> TwoWeeks {
    let mut conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 200, 100);
    let mut answers = BTreeMap::new();
    let mut last_session = 0;
    for d in 0..=LAST {
        let n = match d {
            REST_DAY => 0,
            RHYTHM_DAY => quick_day(&mut conn, d, Some(1)).0,
            LAST => {
                let (n, sid) = quick_day(&mut conn, d, None);
                last_session = sid;
                n
            }
            _ => study_day(&mut conn, d),
        };
        answers.insert(d, n);
    }
    TwoWeeks {
        conn,
        answers,
        last_session,
    }
}

fn day_of(d: i64) -> NaiveDate {
    planner::local_day(noon(d))
}

fn end() -> DateTime<Utc> {
    noon(LAST) + Duration::hours(1)
}

#[test]
fn two_weeks_of_study_time_progress_calendar_streak_and_achievements() {
    let TwoWeeks {
        mut conn,
        answers,
        last_session,
    } = two_weeks();
    let today = day_of(LAST);
    // Một bài đọc ngày READING_DAY, 2 câu, làm trong 24 giây.
    let reading_secs = read_one_passage(&conn, READING_DAY);

    // Số phút từng ngày và tích luỹ (mỗi lượt 6 giây; bài đọc cộng vào ngày của nó).
    let secs = time::seconds_by_day(&conn, day_of(0), today).unwrap();
    for (d, n) in &answers {
        let reading = if *d == READING_DAY { reading_secs } else { 0 };
        assert_eq!(secs[&day_of(*d)], n * MS / 1000 + reading, "ngày {d}");
    }
    let total: i64 = answers.values().sum();
    // Tổng tích luỹ cùng nguồn với từng ngày: gồm cả bài đọc.
    assert_eq!(
        time::total_seconds(&conn, today).unwrap(),
        secs.values().sum::<i64>()
    );
    // H3: buổi 5 phút hôm nay khớp thời gian học của ngày.
    let summary = motivation::summary(&conn, last_session).unwrap().unwrap();
    assert_eq!(summary.seconds, time::seconds_on(&conn, today).unwrap());

    let p = progress::progress(&conn, end(), today).unwrap();
    assert_eq!(
        p.total_minutes,
        time::minutes_of(total * MS / 1000 + reading_secs)
    );
    // So với hôm qua.
    assert_eq!(p.vs_yesterday.today_answers, answers[&LAST]);
    assert_eq!(p.vs_yesterday.yesterday_answers, answers[&(LAST - 1)]);
    assert_eq!(
        p.vs_yesterday.yesterday_minutes,
        time::minutes_of(answers[&(LAST - 1)] * MS / 1000)
    );
    // Tiến bộ tuần: tuần này (14/12), tuần 07/12, tuần 30/11.
    assert_eq!(
        p.weeks.len(),
        3,
        "{:?}",
        p.weeks.iter().map(|w| &w.label).collect::<Vec<_>>()
    );
    let week2: i64 = (6..=12).map(|d| answers[&d]).sum();
    let week1: i64 = (0..=5).map(|d| answers[&d]).sum();
    assert_eq!(p.weeks[1].answers, week2);
    assert_eq!(p.weeks[2].answers, week1);
    assert_eq!(p.weeks[1].days_studied, 7);
    assert_eq!(p.weeks[2].days_studied, 5);
    assert!(p.weeks[1].new_items > 0 && p.weeks[2].new_items > 0);
    // Ba thẻ: số «vững» tăng dần theo độ rộng.
    let gained: Vec<i64> = p.tabs.iter().map(|t| t.solid_gained).collect();
    assert!(
        gained[0] <= gained[1] && gained[1] <= gained[2],
        "{gained:?}"
    );
    // H2: «vững» dựng từ nhật ký khớp số đếm trực tiếp từ thẻ.
    let direct = goal::solid_items(&conn).unwrap().len() as i64;
    assert!(direct > 0);
    assert_eq!(p.solid_now, direct);
    assert_eq!(p.timeline.last().unwrap().solid, direct);
    assert!(
        p.timeline.windows(2).all(|w| w[0].solid <= w[1].solid),
        "toàn “Được”/“Dễ” thì không giảm"
    );

    // Lịch ô màu và độ đều đặn.
    let r = rhythm::rhythm(&conn, today).unwrap();
    let level = |d: i64| {
        r.calendar
            .iter()
            .find(|c| c.day == day_of(d))
            .unwrap()
            .level
            .clone()
    };
    assert_eq!(level(REST_DAY), rhythm::LEVEL_NONE);
    // Lịch phân biệt ngày nghỉ được tha với ngày trước khi bắt đầu (không gọi mọi ngày trống là «nghỉ»).
    let role = |d: NaiveDate| {
        r.calendar
            .iter()
            .find(|c| c.day == d)
            .unwrap()
            .streak
            .clone()
    };
    assert_eq!(role(day_of(REST_DAY)), rhythm::STREAK_REST);
    assert_eq!(role(day_of(RHYTHM_DAY)), rhythm::STREAK_REST);
    assert_eq!(role(day_of(0)), rhythm::STREAK_COUNTED);
    assert_eq!(role(day_of(0) - Duration::days(1)), rhythm::STREAK_BEFORE);
    assert_eq!(level(RHYTHM_DAY), rhythm::LEVEL_RHYTHM);
    for d in (0..LAST).filter(|d| ![REST_DAY, RHYTHM_DAY].contains(d)) {
        assert!(
            rhythm::mark_of(&conn, day_of(d)).unwrap().counts(),
            "ngày {d} ôn hết thẻ đến hạn phải được tính"
        );
        // Ôn hết thẻ đến hạn và học đủ từ mới của ngày: đạt mục tiêu (thanh hôm nay đầy).
        assert!(
            [rhythm::LEVEL_GOAL, rhythm::LEVEL_EXTRA].contains(&level(d).as_str()),
            "ngày {d}: {}",
            level(d)
        );
    }
    let levels: HashSet<&str> = r.calendar.iter().map(|c| c.level.as_str()).collect();
    assert!(levels.len() >= 3, "{levels:?}");
    // Độ đều đặn đếm từ ngày học đầu tiên (ngày 0), không phải cửa sổ cố định 28 ngày: 14 ngày, nghỉ
    // một ngày.
    assert_eq!((r.regular_days, r.window_days), (13, 14));
    assert_eq!(r.first_day, Some(day_of(0)));
    assert_eq!(r.total_days, 13);
    assert_eq!(r.regularity_percent, Some(93));
    // Lịch hoạt động 365 ngày; ngày nghỉ có dấu riêng, ngày chỉ giữ nhịp vẫn là ngày có học.
    assert_eq!(r.heatmap.len(), rhythm::HEATMAP_DAYS as usize);
    assert_eq!(r.calendar.len(), rhythm::REGULARITY_DAYS as usize);
    let cell = |d: i64| {
        r.heatmap
            .iter()
            .find(|c| c.day == day_of(d))
            .unwrap()
            .clone()
    };
    assert!(cell(REST_DAY).rest && cell(REST_DAY).activity == 0);
    assert!(!cell(RHYTHM_DAY).rest && cell(RHYTHM_DAY).activity >= 1);
    assert!(cell(1).activity >= 1 && !cell(1).rest);
    assert!(r.heatmap.iter().all(|c| c.activity <= 3));
    // Chuỗi: nghỉ thứ Năm 03/12 (tuần 1) và thứ Tư 09/12 chỉ giữ nhịp (tuần 2) đều được tha.
    let today_counts = rhythm::mark_of(&conn, today).unwrap().counts();
    assert_eq!(r.streak.current, 11 + i64::from(today_counts));
    assert_eq!(r.streak.best, r.streak.current);

    // Thành tựu ghi kèm ngày.
    let list = achievement::list(&conn).unwrap();
    let codes: HashSet<&str> = list.iter().map(|a| a.code.as_str()).collect();
    assert!(codes.contains("solid_10"), "{codes:?}");
    assert!(codes.contains("recalled_25"), "{codes:?}");
    for a in &list {
        let d = NaiveDate::parse_from_str(&a.local_day, "%Y-%m-%d").unwrap();
        assert!(d >= day_of(0) && d <= today);
    }
    // Thành tựu chỉ thêm.
    assert!(conn.execute("DELETE FROM achievement", []).is_err());

    // Thanh «hôm nay» lúc xong ngày LAST-1 đầy 100% đúng như lịch ghi «đạt mục tiêu» cho ngày đó.
    let d = LAST - 1;
    let last_answer = memory::answers_between(
        &conn,
        planner::day_start_utc(day_of(d)),
        planner::day_start_utc(day_of(d + 1)),
    )
    .unwrap()
    .iter()
    .map(|a| a.answered_at)
    .max()
    .unwrap();
    let t = planner::today::today(&mut conn, last_answer, day_of(d)).unwrap();
    assert!(t.levels.goal, "{:?}", t.levels);
    assert_eq!(t.fill_percent, 100);
    assert!(t.plan_done && t.required_done == t.required_total);
    assert!(rhythm::mark_of(&conn, day_of(d)).unwrap().goal);
    // Mức tính từ việc trong ngày (không dựa vào mức đã ghi) cũng là «đạt mục tiêu».
    let quick_done = motivation::quick_finished_on(&conn, day_of(d)).unwrap();
    assert!(
        planner::today::day_levels(&conn, last_answer, day_of(d), quick_done)
            .unwrap()
            .goal
    );

    // Đạt mục tiêu rồi bấm «Học thêm»: thanh vẫn đầy, vẫn «đạt mục tiêu»; phần thêm là việc không
    // bắt buộc, còn chờ học.
    let after = last_answer + Duration::minutes(1);
    let added = planner::roadmap::add_extra(&mut conn, after, day_of(d)).unwrap();
    assert!(!added.added.is_empty(), "còn từ N5 để học thêm");
    let t = planner::today::today(&mut conn, after, day_of(d)).unwrap();
    assert!(t.levels.goal, "{:?}", t.levels);
    assert_eq!(t.fill_percent, 100);
    assert!(t.quota.extra > 0);
    let new_block = t
        .blocks
        .iter()
        .find(|b| b.key == planner::today::BLOCK_NEW)
        .expect("khối học mới");
    assert!(!new_block.done && !new_block.required, "{new_block:?}");
    assert!(
        t.blocks.iter().filter(|b| b.required).all(|b| b.done),
        "{:?}",
        t.blocks
    );
}

/// Trả lời «Dễ» một thẻ lúc `at` rồi ghi mức của ngày (như máy chủ).
fn answer_easy(conn: &mut Connection, card: i64, at: DateTime<Utc>, day: NaiveDate) {
    let a = Answer {
        grade: Grade::Easy,
        shown_at: at - Duration::milliseconds(MS),
        response_ms: MS,
        exercise_type: "flip".into(),
        session_id: None,
    };
    memory::answer(conn, card, &a, at).unwrap().unwrap();
    motivation::after_activity(conn, at, day).unwrap();
}

/// Đạt mục tiêu rồi bấm «Học thêm»: nhãn vẫn là «đạt mục tiêu» tới khi đã trả lời đủ lượt thêm
/// (45#1). Thẻ đến hạn phát sinh sau khi đạt mục tiêu vẫn bắt buộc; chỉ thẻ mới của lô «Học thêm»
/// là không bắt buộc (45#3).
#[test]
fn learn_more_label_waits_for_answers_and_due_cards_stay_required() {
    let mut conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 200, 100);
    let mut t = noon(0);
    let day = planner::local_day(t);
    planner::top_up_new_words(&mut conn, t, day).unwrap();
    // Học hết thẻ mới bằng «Dễ» (sang lịch ngày sau): đạt mục tiêu ở lượt cuối, chưa có lượt thêm.
    let first: Vec<i64> = memory::due_cards(&conn, t)
        .unwrap()
        .iter()
        .map(|c| c.id)
        .collect();
    assert!(!first.is_empty());
    for id in &first {
        t += Duration::seconds(7);
        answer_easy(&mut conn, *id, t, day);
    }
    assert!(memory::due_cards(&conn, t).unwrap().is_empty());
    let mark = rhythm::mark_of(&conn, day).unwrap();
    assert!(mark.goal && !mark.extra, "{mark:?}");

    t += Duration::seconds(30);
    let added = planner::roadmap::add_extra(&mut conn, t, day).unwrap();
    assert!(!added.added.is_empty(), "còn từ N5 để học thêm");
    let v = planner::today::today(&mut conn, t, day).unwrap();
    assert!(v.levels.goal && v.quota.extra > 0);
    assert!(
        !v.extra,
        "mới bấm “Học thêm”, chưa trả lời thẻ nào trong lô mới"
    );

    // Một thẻ đã học đến hạn lại trong ngày (như thẻ FSRS đến hạn buổi chiều).
    let again = first[0];
    t += Duration::seconds(30);
    conn.execute(
        "UPDATE review_card SET due = ?1 WHERE id = ?2",
        rusqlite::params![db::ts(t), again],
    )
    .unwrap();
    t += Duration::seconds(1);
    let v = planner::today::today(&mut conn, t, day).unwrap();
    assert!(
        v.levels.goal,
        "mức đã đạt trên thanh không tụt: {:?}",
        v.levels
    );
    assert_eq!(v.fill_percent, 100);
    let block = |key: &str| v.blocks.iter().find(|b| b.key == key).cloned();
    let review = block(planner::today::BLOCK_REVIEW).expect("khối ôn đến hạn");
    assert!(!review.done && review.required, "{review:?}");
    let new_block = block(planner::today::BLOCK_NEW).expect("khối học mới");
    assert!(!new_block.done && !new_block.required, "{new_block:?}");
    // Mức của ngày giữ nguyên, nhưng kế hoạch lúc này chưa xong: màn Hôm nay không báo «đã xong».
    assert!(!v.plan_done);
    assert_eq!((v.required_done, v.required_total), (0, 1));

    // Trả lời đủ lượt sau khi đạt mục tiêu thì mới thành «Học thêm».
    let mut ids = vec![again];
    ids.extend(
        memory::due_cards(&conn, t)
            .unwrap()
            .iter()
            .filter(|c| c.state == "new")
            .map(|c| c.id),
    );
    assert!(ids.len() as i64 >= rhythm::EXTRA_ANSWERS);
    for id in ids.iter().take(rhythm::EXTRA_ANSWERS as usize) {
        t += Duration::seconds(7);
        answer_easy(&mut conn, *id, t, day);
    }
    let v = planner::today::today(&mut conn, t, day).unwrap();
    assert!(v.extra, "{:?}", rhythm::mark_of(&conn, day).unwrap());
}

/// Ghi một bài đọc 2 câu nộp lúc 15:00 ngày `d`, mở bài 24 giây trước đó. Như giao diện, thời gian
/// từng câu tính từ lúc mở bài (câu 1 trả lời ở giây 12, câu 2 ở giây 24). Trả số giây đã tính: 24
/// (12 + 12 giây riêng của từng câu), không phải 36 (cộng thẳng các mốc cộng dồn).
fn read_one_passage(conn: &Connection, d: i64) -> i64 {
    read_passage_at(conn, d, "test:reading-time", 24, &[12_000, 24_000]);
    24
}

/// Ghi một bài đọc nộp lúc 15:00 ngày `d`, mở bài `open_secs` giây trước đó; `per_question` là
/// thời gian giao diện gửi cho từng câu (cộng dồn từ lúc mở bài).
fn read_passage_at(conn: &Connection, d: i64, key: &str, open_secs: i64, per_question: &[i64]) {
    conn.execute(
        "INSERT INTO reading_passage (lang, source, title, body, input_key, schema_version, created_at)
         VALUES ('ja', 'learned', 'Thử', 'ねこ', ?2, 1, ?1)",
        rusqlite::params![db::ts(noon(d)), key],
    )
    .unwrap();
    let pid = conn.last_insert_rowid();
    for pos in 0..per_question.len() {
        let q = json!({"type": "choice", "stem": "ねこ?", "hint_vi": "", "correct": "mèo",
                       "distractors": ["chó", "cá", "chim"]});
        conn.execute(
            "INSERT INTO reading_question (passage_id, position, payload) VALUES (?1, ?2, ?3)",
            rusqlite::params![pid, pos, q.to_string()],
        )
        .unwrap();
    }
    let qs = reading_content::questions(conn, pid).unwrap();
    let ans: Vec<reading::Answer> = qs
        .iter()
        .zip(per_question)
        .map(|(q, ms)| reading::Answer {
            question_id: q.id,
            choice: q.choice.correct.clone(),
            response_ms: *ms,
        })
        .collect();
    let at = noon(d) + Duration::hours(3);
    reading::submit(
        conn,
        pid,
        &ans,
        at - Duration::seconds(open_secs),
        at,
        day_of(d),
    )
    .unwrap()
    .unwrap()
    .unwrap();
}

/// Thời gian bài đọc tính theo thời gian riêng từng câu (giao diện gửi mốc cộng dồn từ lúc mở bài,
/// thời gian riêng là khoảng từ câu chọn trước đó), mỗi câu tối đa 60 giây; thời gian chờ sau câu cuối
/// tới lúc nộp không tính (51#5). Số phút từng ngày, tổng tích luỹ, lịch và ba thẻ dùng cùng nguồn.
#[test]
fn reading_time_counts_each_question_on_its_own_capped_at_60_seconds() {
    let conn = db::open_in_memory().unwrap();
    // Bài 3 câu làm trong 90 giây: giao diện gửi 30, 60, 90 giây (mỗi câu riêng 30 giây).
    read_passage_at(&conn, 0, "test:r1", 90, &[30_000, 60_000, 90_000]);
    // Bài 2 câu, mỗi câu nghĩ 10 phút: mỗi câu tính tối đa 60 giây.
    read_passage_at(&conn, 1, "test:r2", 1200, &[600_000, 1_200_000]);
    // Trả lời cả ba câu trong 30 giây rồi để bài mở thêm vài phút mới nộp: chỉ tính 30 giây.
    read_passage_at(&conn, 2, "test:r3", 200, &[10_000, 20_000, 30_000]);
    // Chọn lại đáp án câu 1 sau câu 2: theo thứ tự thời gian (20 giây, rồi thêm 30 giây).
    read_passage_at(&conn, 3, "test:r4", 50, &[50_000, 20_000]);
    let secs = time::seconds_by_day(&conn, day_of(0), day_of(3)).unwrap();
    assert_eq!(secs[&day_of(0)], 90);
    assert_eq!(secs[&day_of(1)], 120);
    assert_eq!(secs[&day_of(2)], 30);
    assert_eq!(secs[&day_of(3)], 50);
    assert_eq!(time::total_seconds(&conn, day_of(3)).unwrap(), 290);
    let cal = rhythm::calendar(&conn, day_of(0), day_of(3)).unwrap();
    assert_eq!(cal[0].minutes, 2);
    assert_eq!(cal[1].minutes, 2);
    assert_eq!(cal[2].minutes, 1);
    let p = progress::progress(&conn, noon(3) + Duration::hours(4), day_of(3)).unwrap();
    assert_eq!(p.total_minutes, time::minutes_of(290));
    let week = p.tabs.iter().find(|t| t.key == "7d").expect("thẻ 7 ngày");
    assert_eq!(week.minutes, time::minutes_of(290));
}

/// 48#5: kho trước Mốc 5 (chưa có bảng mức ngày) nâng cấp xong, các ngày đã học vẫn được tô đúng
/// mức suy ra được từ nhật ký: ôn xong thẻ đến hạn → «có học», buổi 5 phút xong → «giữ nhịp».
#[test]
fn upgrading_a_pre_milestone_5_database_backfills_day_levels_from_old_logs() {
    let mut conn = db::open_in_memory_unmigrated().unwrap();
    db::migrate_to(&mut conn, 8).unwrap();
    let ids = kana_words(&conn, 5, 5, 100);
    let ans =
        |conn: &mut Connection, item: i64, grade: Grade, at: DateTime<Utc>, s: Option<i64>| {
            let card = memory::ensure_card(conn, item, memory::Skill::Meaning, at).unwrap();
            let a = Answer {
                grade,
                shown_at: at - Duration::milliseconds(MS),
                response_ms: MS,
                exercise_type: "flip".into(),
                session_id: s,
            };
            memory::answer(conn, card, &a, at).unwrap().unwrap();
        };
    // Ngày 0: học ba từ (thẻ «Quên» hẹn lại sau vài phút, lúc lượt cuối chưa đến hạn).
    ans(&mut conn, ids[0], Grade::Easy, noon(0), None);
    ans(
        &mut conn,
        ids[1],
        Grade::Easy,
        noon(0) + Duration::seconds(10),
        None,
    );
    ans(
        &mut conn,
        ids[3],
        Grade::Again,
        noon(0) + Duration::seconds(20),
        None,
    );
    // Ngày 2: một buổi 5 phút xong một câu, thẻ ngày 0 vẫn đến hạn chưa ôn: chỉ «giữ nhịp».
    conn.execute(
        "INSERT INTO study_session (kind, started_at, local_day, target_cards, plan, finished_at, outcome)
         VALUES ('quick', ?1, ?2, 8, '[]', ?3, 'done')",
        rusqlite::params![
            db::ts(noon(2)),
            day_of(2).to_string(),
            db::ts(noon(2) + Duration::minutes(5))
        ],
    )
    .unwrap();
    let sid = conn.last_insert_rowid();
    ans(
        &mut conn,
        ids[2],
        Grade::Again,
        noon(2) + Duration::minutes(1),
        Some(sid),
    );
    // Nâng cấp lên bản hiện tại.
    db::migrate(&mut conn).unwrap();
    let cal = rhythm::calendar(&conn, day_of(0), day_of(3)).unwrap();
    let level = |d: i64| cal[d as usize].level.clone();
    assert_eq!(level(0), rhythm::LEVEL_STUDIED);
    assert_eq!(level(1), rhythm::LEVEL_NONE);
    assert_eq!(level(2), rhythm::LEVEL_RHYTHM);
    assert!(cal[0].counted && !cal[2].counted);
    assert_eq!(cal[1].streak, rhythm::STREAK_REST);
    assert!(cal[0].minutes > 0 && cal[2].minutes > 0);
}

/// Buổi 5 phút bắt đầu trước nửa đêm, kết thúc sau nửa đêm: mức «giữ nhịp» ghi cho ngày bắt đầu.
#[test]
fn a_quick_session_crossing_midnight_keeps_rhythm_on_its_start_day() {
    let mut conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 40, 100);
    let midnight = planner::day_start_utc(day_of(1));
    let start = midnight - Duration::minutes(3);
    let day0 = planner::local_day(start);
    let pack = quick::build_pack(&mut conn, start, day0).unwrap();
    let plan: Vec<i64> = pack.cards.iter().map(|c| c.id).collect();
    let sid = motivation::start_session(&conn, pack.target, &plan, start, day0).unwrap();
    let c = &pack.cards[0];
    answer(
        &mut conn,
        c.id,
        c.item_id,
        midnight - Duration::minutes(1),
        Some(sid),
    );
    let end = midnight + Duration::minutes(2);
    let day1 = planner::local_day(end);
    assert_ne!(day0, day1);
    motivation::finish_session(&conn, sid, motivation::Outcome::Done, end).unwrap();
    motivation::after_activity(&conn, end, day1).unwrap();
    assert!(rhythm::mark_of(&conn, day0).unwrap().rhythm);
    assert!(motivation::quick_finished_on(&conn, day0).unwrap());
    assert!(!rhythm::mark_of(&conn, day1).unwrap().rhythm);
}

#[test]
fn quick_finish_alone_keeps_rhythm_but_not_the_streak_by_default() {
    const { assert!(!rhythm::RHYTHM_KEEPS_STREAK, "luật cũ đến khi sếp quyết") };
    let mark = rhythm::DayMark {
        rhythm: true,
        ..Default::default()
    };
    assert_eq!(mark.level(), rhythm::LEVEL_RHYTHM);
    assert!(!mark.counts());
}

#[tokio::test]
async fn evidence_uses_only_items_new_last_week_and_bad_ai_output_stores_nothing() {
    let TwoWeeks { conn, .. } = two_weeks();
    let today = day_of(LAST);
    assert!(evidence::maybe_enqueue(&conn, end(), today).unwrap());
    assert!(
        !evidence::maybe_enqueue(&conn, end(), today).unwrap(),
        "mỗi tuần một lần"
    );
    let input: String = conn
        .query_row(
            "SELECT input FROM ai_job WHERE kind = ?1",
            [schema::KIND_PROGRESS_EVIDENCE],
            |r| r.get(0),
        )
        .unwrap();
    let input: schema::ReadingInput = serde_json::from_str(&input).unwrap();
    assert!(
        (3..=5).contains(&input.items.len()),
        "{}",
        input.items.len()
    );
    let first = memory::first_answer_by_item(&conn).unwrap();
    let week_start = planner::day_start_utc(day_of(6));
    let week_end = planner::day_start_utc(day_of(LAST));
    for it in &input.items {
        let t = first[&it.id];
        assert!(
            t >= week_start && t < week_end,
            "mục {} học từ trước tuần vừa qua",
            it.id
        );
    }
    let pending = evidence::latest(&conn, today).unwrap();
    assert_eq!(pending.status, "pending");
    assert!(pending.passage.is_none());
    // Danh sách là danh sách đã gửi AI; mỗi mục kèm số liệu trước–sau từ nhật ký, chỉ gọi «vững» khi
    // đúng tiêu chí vững.
    let sent: Vec<String> = input.items.iter().map(|i| i.text.clone()).collect();
    assert_eq!(pending.items, sent);
    let solid = goal::solid_items(&conn).unwrap();
    for e in &pending.item_evidence {
        assert_eq!(e.answers_before, 0, "mục mới của tuần: đầu tuần chưa học");
        assert!(e.answers_now > 0 && e.correct_now > 0);
        assert_eq!(e.solid, solid.contains(&e.item_id));
        assert_eq!(e.status == evidence::STATUS_STABLE, e.solid);
        assert!(e
            .first_day
            .is_some_and(|d| d >= day_of(6) && d < day_of(LAST)));
    }
    assert_eq!(
        pending.solid_count,
        pending.item_evidence.iter().filter(|e| e.solid).count()
    );
    // Đoạn văn đã lưu dùng danh sách của chính nó (không tính lại khi mở màn hình).
    let key = evidence::evidence_key(day_of(6));
    let kept: Vec<i64> = input.items.iter().take(3).map(|i| i.id).collect();
    reading_content::insert_passage(
        &conn,
        &reading_content::NewPassage {
            source: reading_content::SOURCE_LEARNED,
            document_id: None,
            title: "Tuần qua",
            body: "ねこ",
            translation_vi: None,
            item_ids: &kept,
            input_key: &key,
            questions: &[],
        },
        &db::ts(end()),
    )
    .unwrap();
    let ready = evidence::latest(&conn, today).unwrap();
    assert_eq!(ready.status, "ready");
    assert_eq!(
        ready
            .item_evidence
            .iter()
            .map(|e| e.item_id)
            .collect::<Vec<_>>(),
        kept
    );
    assert!(ready
        .note
        .contains(&format!("{}/{}", ready.solid_count, kept.len())));
    let conn = {
        // Bỏ đoạn văn thử để phần kiểm AI sai khuôn bên dưới bắt đầu từ trạng thái «chờ».
        let mut conn = conn;
        let tx = conn.transaction().unwrap();
        tx.execute_batch(
            "DROP TRIGGER IF EXISTS reading_passage_no_delete;
             DELETE FROM reading_question;
             DELETE FROM reading_passage;",
        )
        .unwrap();
        tx.commit().unwrap();
        conn
    };
    assert!(
        pending.stats.answers > 0,
        "số liệu tuần vẫn hiện khi chưa có đoạn văn"
    );

    // Việc soạn trước nghĩa tiếng Việt cho từ đã chọn (xếp khi chọn bài mới) không thuộc phần thử này.
    conn.execute(
        "DELETE FROM ai_job WHERE kind != ?1",
        [schema::KIND_PROGRESS_EVIDENCE],
    )
    .unwrap();
    let db = Arc::new(Mutex::new(conn));
    let bad = ScriptedAi::new(|req| {
        assert_eq!(req.kind, schema::KIND_PROGRESS_EVIDENCE);
        Ok(json!({"title": "Tuần qua", "passage": "ねこ", "translation_vi": "Mèo", "questions": []}).to_string())
    });
    let out = ai::run_once(&db, &bad, end()).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Failed { .. }), "{out:?}");
    let c = db.lock().unwrap();
    let key = evidence::evidence_key(day_of(6));
    assert!(reading_content::passage_by_key(&c, &key).unwrap().is_none());
    assert!(reading_content::passage_ids(&c).unwrap().is_empty());
}

// ---------------------------------------------------------------------------------------------
// AI tắt: các màn hình mới vẫn chạy

async fn call(addr: SocketAddr, method: &str, path: &str, body: Option<&str>) -> (u16, Value) {
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let body = body.unwrap_or("");
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).await.unwrap();
    let text = String::from_utf8(buf).unwrap();
    let (head, payload) = text.split_once("\r\n\r\n").unwrap();
    let status: u16 = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    let json = if payload.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str(payload)
            .unwrap_or_else(|e| panic!("không đọc được JSON: {e}: {payload}"))
    };
    (status, json)
}

#[tokio::test]
async fn with_ai_off_survey_roadmap_today_and_progress_still_work() {
    let conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 40, 100);
    let shared = Arc::new(Mutex::new(conn));
    let app = http::router(http::AppState::shared(shared.clone()), None);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let (s, v) = call(addr, "GET", "/api/goal", None).await;
    assert_eq!(s, 200, "{v}");
    assert!(v["goal"].is_null());
    let (s, v) = call(addr, "GET", "/api/roadmap", None).await;
    assert_eq!(s, 200, "{v}");
    assert!(v["roadmap"].is_null());
    let (s, v) = call(
        addr,
        "POST",
        "/api/goal",
        Some(r#"{"kind":"jlpt","target_level":5,"minutes_per_day":15,"skipped_skills":["listening"]}"#),
    )
    .await;
    assert_eq!(s, 200, "{v}");
    // Mới khảo sát, chưa làm bài dò: lộ trình chưa chốt; tải lại vẫn biết còn dở.
    let (s, v) = call(addr, "GET", "/api/goal", None).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["survey_pending"], true, "{v}");
    let (s, v) = call(addr, "GET", "/api/roadmap", None).await;
    assert_eq!(s, 200, "{v}");
    assert!(v["roadmap"].is_null(), "{v}");
    assert_eq!(v["survey_pending"], true, "{v}");
    let (s, v) = call(addr, "POST", "/api/placement/start", Some("{}")).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["questions"].as_array().unwrap().len(), 20);
    assert!(
        v["questions"][0].get("accepted").is_none(),
        "không lộ đáp án"
    );
    let test_id = v["test_id"].as_i64().unwrap();
    let body =
        json!({"answers": [{"position": 0, "choice": null, "response_ms": 3000}]}).to_string();
    let (s, v) = call(
        addr,
        "POST",
        &format!("/api/placement/{test_id}/submit"),
        Some(&body),
    )
    .await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["gaps"], 1);
    let (s, v) = call(addr, "POST", "/api/roadmap/finalize", None).await;
    assert_eq!(s, 200, "{v}");
    assert!(v["version_id"].is_i64(), "{v}");
    let (s, v) = call(addr, "GET", "/api/roadmap", None).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["survey_pending"], false, "{v}");
    assert!(v["roadmap"]["eta"]["note"].is_string());
    assert_eq!(
        v["roadmap"]["warnings"].as_array().unwrap().len(),
        1,
        "bỏ phần nghe khi thi JLPT"
    );
    let (s, v) = call(addr, "GET", "/api/today", None).await;
    assert_eq!(s, 200, "{v}");
    assert!(v["blocks"].as_array().is_some_and(|b| !b.is_empty()), "{v}");
    let (s, v) = call(addr, "POST", "/api/plan/extra", None).await;
    assert_eq!(s, 200, "{v}");
    let (s, v) = call(addr, "GET", "/api/progress", None).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["progress"]["tabs"].as_array().unwrap().len(), 3);
    assert_eq!(v["skills"].as_array().unwrap().len(), 6);
    assert!(v["skills"][0]["value"].is_null() && v["skills"][0]["enough"] == false);
    assert_eq!(v["hero"].as_array().unwrap().len(), 3);
    assert_eq!(v["first_steps"]["goal_set"], true, "{v}");
    assert_eq!(v["rhythm"]["heatmap"].as_array().unwrap().len(), 365);
    let today = v["rhythm"]["heatmap"][364]["day"]
        .as_str()
        .unwrap()
        .to_string();
    let (s, v) = call(addr, "GET", &format!("/api/progress/day/{today}"), None).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["day"], today);
    assert_eq!(v["learned"]["total"], 0);
    let (s, _) = call(addr, "GET", "/api/progress/day/khong-phai-ngay", None).await;
    assert_eq!(s, 400);
    let (s, _) = call(addr, "GET", "/api/progress/day/2999-01-01", None).await;
    assert_eq!(s, 400, "ngày chưa tới");
    let (s, v) = call(addr, "GET", "/api/progress/evidence", None).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["status"], "not_enough");

    // Đợt 3: dự báo lịch ôn, ba phương án, bốn chỉ số, mô phỏng tích lũy (không cần AI).
    let (s, v) = call(addr, "GET", "/api/roadmap/forecast", None).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["forecast"]["known"].as_array().unwrap().len(), 30, "{v}");
    let sc = v["forecast"]["scenarios"].as_array().unwrap();
    assert_eq!(sc.len(), 3);
    assert_eq!(sc[0]["reviews"].as_array().unwrap().len(), 30);
    assert_eq!(
        v["forecast"]["recall"]["observed"], false,
        "chưa có lượt ôn"
    );
    let opts = v["options"].as_array().unwrap();
    assert_eq!(opts.len(), 3);
    assert_eq!(opts[0]["minutes"], 15);
    assert_eq!(opts[0]["current"], true);
    assert!(opts[1]["minutes"].as_i64() > opts[0]["minutes"].as_i64());
    // Chưa đủ dữ liệu: lời do app soạn, không xếp việc AI.
    assert_eq!(v["advice"]["source"], "rule", "{v}");
    assert_eq!(v["advice"]["options"].as_array().unwrap().len(), 3);
    assert!(!v["advice"]["options"][0]["tradeoff"]
        .as_str()
        .unwrap()
        .contains('{'));
    let m = v["metrics"]["items"].as_array().unwrap();
    assert_eq!(
        m.iter()
            .map(|x| x["key"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["coverage", "retention", "application", "exam"]
    );
    assert!(m[3]["percent"].is_null(), "năng lực thi chưa đo");
    assert!(m[3]["scope"].as_str().unwrap().contains("nghe"));
    let cps = v["simulation"]["base"]["checkpoints"].as_array().unwrap();
    assert_eq!(
        cps.iter()
            .map(|c| c["days"].as_i64().unwrap())
            .collect::<Vec<_>>(),
        [30, 90, 180, 365]
    );
    // Phạm vi chỉ có 40 từ N5: tích lũy chặn ở 40.
    assert!(cps[3]["words"].as_i64().unwrap() <= 40, "{v}");
    let (s, v) = call(
        addr,
        "GET",
        "/api/roadmap/simulate?minutes=30&words=6&days=5",
        None,
    )
    .await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["simulation"]["base"]["input"]["days_per_week"], 5.0);
    assert_eq!(v["simulation"]["base"]["input"]["new_per_day"][0], 6.0);
    // Sếp tự đặt số từ thì không còn theo phút: không có bảng «thêm phút».
    assert_eq!(v["simulation"]["more_minutes"], json!([]));
    let (s, v) = call(addr, "GET", "/api/roadmap/simulate?minutes=30", None).await;
    assert_eq!(s, 200, "{v}");
    let more = v["simulation"]["more_minutes"].as_array().unwrap();
    assert_eq!(
        more.iter()
            .map(|m| m["minutes"].as_i64().unwrap())
            .collect::<Vec<_>>(),
        [35, 40, 45]
    );
    // Sếp chọn phương án: đổi số phút, có bản lộ trình mới.
    let (s, v) = call(addr, "POST", "/api/roadmap/pace", Some(r#"{"minutes":30}"#)).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["changed"], true);
    assert_eq!(v["goal"]["minutes_per_day"], 30);
    assert!(
        v["goal"]["reason"]
            .as_str()
            .unwrap()
            .contains("bảng so sánh phương án"),
        "{v}"
    );
    // Áp dụng từ thẻ đề xuất trong chat: lịch sử ghi rõ sếp đồng ý đề xuất của Coach.
    let (s, v) = call(
        addr,
        "POST",
        "/api/roadmap/pace",
        Some(r#"{"minutes":35,"from":"coach_chat"}"#),
    )
    .await;
    assert_eq!(s, 200, "{v}");
    assert!(
        v["goal"]["reason"]
            .as_str()
            .unwrap()
            .contains("đề xuất của Coach trong chat"),
        "{v}"
    );
    let (s, _) = call(addr, "POST", "/api/roadmap/pace", Some(r#"{"minutes":1}"#)).await;
    assert_eq!(s, 400);

    // Đổi mục tiêu không kèm lý do: bị từ chối.
    let (s, _) = call(
        addr,
        "POST",
        "/api/goal",
        Some(r#"{"kind":"general","minutes_per_day":15}"#),
    )
    .await;
    assert_eq!(s, 400);
}

/// Lần rà lộ trình hằng tuần được xếp từ luồng học (mở hàng ôn), không cần mở màn lộ trình.
#[tokio::test]
async fn opening_the_review_queue_queues_the_weekly_plan_review() {
    let conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 40, 100);
    let at = Utc::now() - Duration::days(9);
    let day = planner::local_day(at);
    let g = goal::NewGoal {
        kind: "jlpt".into(),
        target_level: Some(5),
        self_level: None,
        exam_date: None,
        minutes_per_day: 15,
        skipped_skills: vec![],
    };
    planner::roadmap::change_goal(&conn, &g, "Khảo sát đầu tiên", at, day)
        .unwrap()
        .unwrap();
    planner::roadmap::finalize(&conn, at, day).unwrap().unwrap();
    let count = |c: &Connection| -> i64 {
        c.query_row(
            "SELECT COUNT(*) FROM ai_job WHERE kind = ?1",
            [schema::KIND_PLAN_REVIEW],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(count(&conn), 0);
    let shared = Arc::new(Mutex::new(conn));
    let app = http::router(http::AppState::shared(shared.clone()), None);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let (s, v) = call(addr, "GET", "/api/review/queue", None).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(count(&shared.lock().unwrap()), 1);
    // Mỗi tuần một lần: mở lại không xếp thêm.
    let (s, v) = call(addr, "GET", "/api/review/queue", None).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(count(&shared.lock().unwrap()), 1);
}

// ---------------------------------------------------------------------------------------------
// Màn Tiến bộ kiểu hành trình (Lingora Growth)

#[test]
fn regularity_counts_from_the_first_study_day_not_a_fixed_window() {
    let mut conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 30, 100);
    // Ngày đầu tiên: một lượt học là «1/1 ngày», chưa nêu phần trăm.
    let n = study_day(&mut conn, 0);
    assert!(n > 0);
    let r = rhythm::rhythm(&conn, day_of(0)).unwrap();
    assert_eq!((r.regular_days, r.window_days), (1, 1));
    assert_eq!(r.first_day, Some(day_of(0)));
    assert_eq!(r.regularity_percent, None);
    // Ngày thứ 4, bỏ ngày 1 và 2: 2/4 ngày, kể từ ngày đầu.
    study_day(&mut conn, 3);
    let r = rhythm::rhythm(&conn, day_of(3)).unwrap();
    assert_eq!((r.regular_days, r.window_days), (2, 4));
    assert_eq!(r.regularity_percent, Some(50));
    // Ngày thứ 5 chưa học gì: hôm nay chưa kết thúc nên chưa tính là ngày bỏ, vẫn 2/4.
    let r = rhythm::rhythm(&conn, day_of(4)).unwrap();
    assert_eq!((r.regular_days, r.window_days), (2, 4));
    // Chưa học gì: cửa sổ 0.
    let fresh = db::open_in_memory().unwrap();
    let r = rhythm::rhythm(&fresh, day_of(3)).unwrap();
    assert_eq!((r.regular_days, r.window_days, r.total_days), (0, 0, 0));
    assert_eq!(r.first_day, None);
    // Hàm thuần: cửa sổ không vượt 28 ngày.
    let studied = vec![day_of(0), day_of(40)];
    assert_eq!(
        rhythm::regularity(&studied, Some(day_of(0)), day_of(40)),
        (1, 28)
    );
    // Hôm nay (ngày 41) chưa học: cửa sổ 28 ngày dừng ở hôm qua.
    assert_eq!(
        rhythm::regularity(&studied, Some(day_of(0)), day_of(41)),
        (1, 28)
    );
}

#[test]
fn started_sessions_are_told_apart_from_completed_ones() {
    let mut conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 30, 100);
    // Hai buổi mở ra; chỉ một buổi có câu trả lời và được kết thúc.
    let (n, _) = quick_day(&mut conn, 0, Some(1));
    assert_eq!(n, 1);
    let at = noon(0) + Duration::hours(1);
    motivation::start_session(&conn, 8, &[], at, day_of(0)).unwrap();
    let p = progress::progress(&conn, noon(0) + Duration::hours(2), day_of(0)).unwrap();
    assert_eq!(p.sessions_started, 2);
    assert_eq!(p.sessions, 1);
    // Buổi bỏ dở không tính là hoàn thành dù có bấm kết thúc mà chưa trả lời câu nào.
    let sid = motivation::start_session(&conn, 8, &[], at, day_of(0)).unwrap();
    motivation::finish_session(&conn, sid, motivation::Outcome::Done, at).unwrap();
    assert_eq!(motivation::sessions_completed(&conn).unwrap(), 1);
    assert_eq!(
        motivation::completed_sessions_on(&conn, day_of(0)).unwrap(),
        1
    );
}

#[test]
fn any_study_counts_as_studied_even_when_due_cards_remain() {
    let mut conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 30, 100);
    let at = noon(0);
    let day = day_of(0);
    planner::top_up_new_words(&mut conn, at, day).unwrap();
    let c = memory::due_cards(&conn, at).unwrap();
    assert!(c.len() > 1, "còn thẻ đến hạn sau lượt đầu");
    answer(
        &mut conn,
        c[0].id,
        c[0].item_id,
        at + Duration::seconds(5),
        None,
    );
    motivation::after_activity(&conn, at + Duration::seconds(5), day).unwrap();
    // Luật chuỗi chưa ghi mức nào (còn thẻ đến hạn), nhưng ngày vẫn là ngày có học.
    let cal = rhythm::calendar(&conn, day, day).unwrap();
    assert_eq!(cal[0].minutes, 1);
    assert_eq!(cal[0].activity, 1);
    assert_ne!(cal[0].level, rhythm::LEVEL_NONE);
    assert!(!cal[0].rest);
    let r = rhythm::rhythm(&conn, day).unwrap();
    assert_eq!((r.regular_days, r.window_days, r.total_days), (1, 1, 1));
}

#[test]
fn activity_has_four_levels_from_answers_or_minutes() {
    assert_eq!(rhythm::activity_level(0, 0), 0);
    assert_eq!(rhythm::activity_level(1, 0), 1);
    assert_eq!(rhythm::activity_level(0, 1), 1);
    assert_eq!(rhythm::activity_level(60, 3), 1);
    assert_eq!(rhythm::activity_level(5 * 60, 0), 2);
    assert_eq!(
        rhythm::activity_level(10, rhythm::ACTIVITY_MEDIUM_ANSWERS),
        2
    );
    assert_eq!(rhythm::activity_level(15 * 60, 0), 3);
    assert_eq!(
        rhythm::activity_level(10, rhythm::ACTIVITY_STRONG_ANSWERS),
        3
    );
}

#[test]
fn identical_goal_versions_appear_once_in_the_journey() {
    let conn = db::open_in_memory().unwrap();
    let g = goal::NewGoal {
        kind: "jlpt".into(),
        target_level: Some(2),
        self_level: None,
        exam_date: Some("2027-12-06".into()),
        minutes_per_day: 30,
        skipped_skills: vec![],
    };
    goal::add_goal(&conn, &g, "Khảo sát đầu tiên", noon(0))
        .unwrap()
        .unwrap();
    // Dữ liệu cũ có hai phiên bản mục tiêu y hệt (trước đây khảo sát gửi hai lần thì ghi hai dòng;
    // nay `add_goal` đã chặn, nên chép thẳng một dòng để dựng lại tình huống cũ).
    conn.execute(
        "INSERT INTO learner_goal (goal_kind, target_level, self_level, exam_date, minutes_per_day,
                                   skipped_skills, reason, created_at)
         SELECT goal_kind, target_level, self_level, exam_date, minutes_per_day, skipped_skills,
                reason, ?1 FROM learner_goal",
        [db::ts(noon(0) + Duration::minutes(5))],
    )
    .unwrap();
    assert_eq!(goal::goal_history(&conn).unwrap().len(), 2);
    let goals = |conn: &Connection| -> Vec<motivation::achievement::JourneyEntry> {
        achievement::journey(conn)
            .unwrap()
            .into_iter()
            .filter(|e| e.kind == "goal")
            .collect()
    };
    let one = goals(&conn);
    assert_eq!(one.len(), 1, "{one:?}");
    assert!(one[0].title.starts_with("Đặt mục tiêu"));
    // Đổi thật (số phút) thì là một dòng mới.
    let mut g2 = g.clone();
    g2.minutes_per_day = 45;
    goal::add_goal(&conn, &g2, "Có thêm thời gian", noon(1))
        .unwrap()
        .unwrap();
    let two = goals(&conn);
    assert_eq!(two.len(), 2);
    assert!(two[0].title.starts_with("Đổi mục tiêu"));
}

#[test]
fn achievement_copy_uses_learner_language_even_for_old_rows() {
    let conn = db::open_in_memory().unwrap();
    // Hàng đã ghi từ trước với lời cũ.
    achievement::award(
        &conn,
        "solid_10",
        "10 mục vững",
        "10 mục vững…",
        noon(0),
        day_of(0),
    )
    .unwrap();
    achievement::award(
        &conn,
        "kanji_solid_100",
        "100 chữ Hán vững",
        "x",
        noon(0),
        day_of(0),
    )
    .unwrap();
    for a in achievement::list(&conn).unwrap() {
        let text = format!("{} {}", a.title, a.detail);
        assert!(
            !text.contains("mục vững") && !text.contains("thành vững"),
            "{text}"
        );
        assert!(
            text.contains("ghi nhớ ổn định") || text.contains("nhớ chắc"),
            "{text}"
        );
    }
}

#[test]
fn growth_skills_hero_day_detail_and_proof_come_from_the_logs() {
    let TwoWeeks {
        mut conn, answers, ..
    } = two_weeks();
    let today = day_of(LAST);
    let now = end();

    // Bản đồ năng lực: sáu trục; trục đủ mẫu có số, trục thiếu thì null.
    let skills = growth::skills(&conn, today).unwrap();
    let keys: Vec<&str> = skills.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "vocab",
            "kanji",
            "grammar",
            "reading",
            "retention",
            "comprehension"
        ]
    );
    let get = |k: &str| skills.iter().find(|s| s.key == k).unwrap();
    // Mọi lượt của bộ dữ liệu này là thẻ lật tự chấm: không vào điểm năng lực, chỉ vào Ghi nhớ.
    assert_eq!(get("vocab").answers, 0, "thẻ lật không tính vào Từ vựng");
    // …nhưng công sức đó vẫn được ghi nhận riêng, là lượt tự đánh giá.
    assert!(get("vocab").self_rated > 0);
    assert_eq!(
        get("retention").self_rated,
        0,
        "chỉ ba trục loại mục có lượt tự chấm"
    );
    assert!(!get("vocab").enough && get("vocab").value.is_none());
    assert!(get("retention").answers >= growth::SKILL_MIN_ANSWERS);
    assert!(get("retention").enough && get("retention").value.is_some());
    assert_eq!(get("retention").prev, None, "chưa có 30 ngày trước đó");
    assert!(!get("grammar").enough && get("grammar").value.is_none());
    assert!(!get("comprehension").enough && get("comprehension").value.is_none());
    for s in &skills {
        assert_eq!(s.enough, s.value.is_some(), "{s:?}");
        assert!(s.value.is_none_or(|v| (0.0..=1.0).contains(&v)));
    }

    // Số liệu theo kỳ khớp thẻ 7 ngày / 30 ngày của tiến bộ.
    let idx = SolidIndex::load(&conn).unwrap();
    let hero = growth::hero(&conn, &idx, now, today).unwrap();
    let p = progress::progress(&conn, now, today).unwrap();
    assert_eq!(
        hero.iter().map(|h| h.key.as_str()).collect::<Vec<_>>(),
        ["today", "7d", "30d"]
    );
    for (h, t) in hero.iter().zip(&p.tabs) {
        assert_eq!(h.stabilised.total, t.solid_gained, "{}", h.key);
        // Mục mới học trong kỳ (hiện cạnh “+N ổn định” để +0 không bị hiểu là chưa học gì).
        assert_eq!(h.started.total, t.new_items, "{}", h.key);
        assert_eq!(
            h.started.total,
            h.started.words + h.started.kanji + h.started.grammar
        );
        // Chữ Hán học lần đầu trong kỳ được nêu tên, không quá giới hạn.
        assert_eq!(
            h.started_kanji.len() as i64,
            h.started.kanji.min(growth::STARTED_KANJI_MAX as i64),
            "{}",
            h.key
        );
        assert_eq!(h.minutes, t.minutes, "{}", h.key);
        assert_eq!(h.days_studied, t.days_studied, "{}", h.key);
        assert_eq!(h.stable_now, p.solid_now);
        assert_eq!(h.series.first().unwrap().label, "start");
        assert_eq!(h.series.first().unwrap().value, h.stable_start);
        assert_eq!(h.series.last().unwrap().value, h.stable_now);
        assert!(h.series.windows(2).all(|w| w[0].value <= w[1].value));
        assert_eq!(
            h.stabilised.total,
            h.stabilised.words + h.stabilised.kanji + h.stabilised.grammar
        );
    }
    assert_eq!(hero[1].series.len(), 1 + 7);
    assert_eq!(hero[2].series.len(), 1 + 30);
    assert_eq!(hero[2].series.last().unwrap().label, today.to_string());
    assert!(hero[0].series.len() >= 2 && hero[0].series.last().unwrap().label == "now");

    // Chi tiết ngày: ngày đầu toàn mục mới; ngày nghỉ trống và có dấu nghỉ.
    let first = growth::day_detail(&conn, &idx, now, day_of(0), today).unwrap();
    assert!(first.studied && first.activity >= 1);
    assert_eq!(first.answers, answers[&0]);
    assert!(first.learned.words > 0 && first.reviewed.total == 0);
    assert!(!first.learned_items.is_empty() && first.learned_items.len() <= growth::DAY_SAMPLE);
    assert!(first.correct <= first.answers);
    let rest = growth::day_detail(&conn, &idx, now, day_of(REST_DAY), today).unwrap();
    assert!(!rest.studied && rest.rest && rest.answers == 0 && rest.learned.total == 0);
    assert!(rest.learned_items.is_empty());
    let later = growth::day_detail(&conn, &idx, now, day_of(5), today).unwrap();
    assert!(later.reviewed.total > 0, "ngày sau có ôn lại");
    // Số ổn định trong ngày cộng lại bằng số ổn định của kỳ.
    let sum: i64 = (0..=LAST)
        .map(|d| {
            growth::day_detail(&conn, &idx, now, day_of(d), today)
                .unwrap()
                .stabilised
                .total
        })
        .sum();
    assert_eq!(sum, p.solid_now);

    // Cặp trước – sau: một mục sai rồi đúng liền ba lượt.
    let victim = memory::answers_between(&conn, planner::day_start_utc(day_of(10)), now)
        .unwrap()
        .into_iter()
        .map(|a| (a.card_id, a.item_id))
        .next()
        .unwrap();
    let t = now + Duration::minutes(1);
    let a = |grade: Grade, t| Answer {
        grade,
        shown_at: t - Duration::milliseconds(MS),
        response_ms: MS,
        exercise_type: "flip".into(),
        session_id: None,
    };
    memory::answer(&mut conn, victim.0, &a(Grade::Again, t), t).unwrap();
    let before = growth::proof(&conn, t + Duration::hours(1), today).unwrap();
    assert!(
        before.iter().all(|p| p.item_id != victim.1),
        "mới sai chưa là bằng chứng"
    );
    // Ba lượt đúng liền: thẻ đến hạn lại sau vài phút nên đẩy thời gian.
    let mut t2 = t;
    for _ in 0..FIXED {
        t2 += Duration::minutes(15);
        if memory::get_card(&conn, victim.0).unwrap().is_some() {
            memory::answer(&mut conn, victim.0, &a(Grade::Good, t2), t2).unwrap();
        }
    }
    let after = growth::proof(&conn, t2 + Duration::hours(1), today).unwrap();
    let hit = after
        .iter()
        .find(|p| p.item_id == victim.1)
        .expect("cặp trước – sau");
    assert!(hit.correct_since >= achievement::FIXED_AFTER_CORRECT);
    assert!(hit.fixed_day >= hit.wrong_day);
    assert!(!hit.text.is_empty());
    assert!(after.len() <= growth::PROOF_MAX);
}

const FIXED: i64 = 3;

#[test]
fn checked_answers_feed_the_skill_scores_and_self_graded_flips_do_not() {
    let today = day_of(11);
    let skill = |conn: &Connection, key: &str| {
        growth::skills(conn, today)
            .unwrap()
            .into_iter()
            .find(|s| s.key == key)
            .unwrap()
    };

    // Cùng một quá trình học, chỉ khác dạng bài ghi lại.
    let mut flips = db::open_in_memory().unwrap();
    kana_words(&flips, 5, 200, 100);
    let mut checked = db::open_in_memory().unwrap();
    kana_words(&checked, 5, 200, 100);
    for d in 0..=11 {
        study_day_as(&mut flips, d, "flip");
        study_day_as(&mut checked, d, "choice");
    }

    let f = skill(&flips, "vocab");
    assert_eq!(
        (f.answers, f.enough, f.value),
        (0, false, None),
        "thẻ lật không tính"
    );
    let r = skill(&flips, "retention");
    assert!(
        r.answers >= growth::SKILL_MIN_ANSWERS && r.enough,
        "thẻ lật vẫn tính vào Ghi nhớ: {r:?}"
    );

    let c = skill(&checked, "vocab");
    assert!(
        c.answers >= growth::SKILL_MIN_ANSWERS && c.enough && c.value.is_some(),
        "{c:?}"
    );
    assert_eq!(c.prev, None, "chưa có 30 ngày trước đó");
    // Ghi nhớ không đổi theo dạng bài: cùng lịch, cùng số lượt ôn dài hạn.
    assert_eq!(skill(&checked, "retention").answers, r.answers);
}

#[test]
fn a_new_learner_has_no_numbers_for_skills_and_an_honest_first_steps_list() {
    let conn = db::open_in_memory().unwrap();
    let skills = growth::skills(&conn, day_of(0)).unwrap();
    assert!(skills
        .iter()
        .all(|s| !s.enough && s.value.is_none() && s.prev.is_none()));
    let steps = growth::first_steps(&conn, 0, 0).unwrap();
    assert!(!steps.goal_set && !steps.first_session && !steps.first_proof);
    let g = goal::NewGoal {
        kind: "general".into(),
        target_level: None,
        self_level: Some(5),
        exam_date: None,
        minutes_per_day: 15,
        skipped_skills: vec![],
    };
    goal::add_goal(&conn, &g, "Khảo sát đầu tiên", noon(0))
        .unwrap()
        .unwrap();
    assert!(growth::first_steps(&conn, 0, 0).unwrap().goal_set);
    // Buổi mở rồi bỏ đó chưa là «hoàn thành buổi học đầu tiên».
    motivation::start_session(&conn, 8, &[], noon(0), day_of(0)).unwrap();
    assert!(!growth::first_steps(&conn, 0, 0).unwrap().first_session);
    assert!(growth::first_steps(&conn, 1, 0).unwrap().first_proof);
}
