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
use lingora::motivation::{self, achievement, evidence, progress, rhythm, time};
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
    let a = Answer {
        grade: grade_for(item),
        shown_at: at - Duration::milliseconds(MS),
        response_ms: MS,
        exercise_type: "flip".into(),
        session_id: session,
    };
    memory::answer(conn, card, &a, at).unwrap().unwrap();
}

/// Một ngày học thường: chọn từ mới rồi ôn tới khi hết thẻ đến hạn (thẻ vừa học lại đến hạn sau vài
/// phút thì ôn tiếp, như hàng ôn của app). Như máy chủ, ghi mức của ngày sau mỗi lượt. Trả số lượt.
fn study_day(conn: &mut Connection, d: i64) -> i64 {
    let at = noon(d);
    let day = planner::local_day(at);
    planner::top_up_new_words(conn, at, day).unwrap();
    let mut t = at;
    let mut n = 0;
    for _ in 0..1000 {
        let due = memory::due_cards(conn, t).unwrap();
        let Some(c) = due.first() else { break };
        t += Duration::seconds(7);
        answer(conn, c.id, c.item_id, t, None);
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
    // Một bài đọc ngày READING_DAY, 2 câu, mỗi câu 12 giây.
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
        "toàn «Được»/«Dễ» thì không giảm"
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
    assert_eq!((r.regular_days, r.window_days), (13, 28));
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
    assert!(!added.is_empty(), "còn từ N5 để học thêm");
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
    assert!(!added.is_empty(), "còn từ N5 để học thêm");
    let v = planner::today::today(&mut conn, t, day).unwrap();
    assert!(v.levels.goal && v.quota.extra > 0);
    assert!(
        !v.extra,
        "mới bấm «Học thêm», chưa trả lời thẻ nào trong lô mới"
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

/// Ghi một bài đọc 2 câu làm lúc 15:00 ngày `d`, mỗi câu 12 giây. Trả số giây đã tính.
fn read_one_passage(conn: &Connection, d: i64) -> i64 {
    conn.execute(
        "INSERT INTO reading_passage (lang, source, title, body, input_key, schema_version, created_at)
         VALUES ('ja', 'learned', 'Thử', 'ねこ', 'test:reading-time', 1, ?1)",
        [db::ts(noon(d))],
    )
    .unwrap();
    let pid = conn.last_insert_rowid();
    for pos in 0..2 {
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
        .map(|q| reading::Answer {
            question_id: q.id,
            choice: q.choice.correct.clone(),
            response_ms: 12_000,
        })
        .collect();
    let at = noon(d) + Duration::hours(3);
    reading::submit(conn, pid, &ans, at - Duration::seconds(24), at, day_of(d))
        .unwrap()
        .unwrap()
        .unwrap();
    24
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
    assert!(
        pending.stats.answers > 0,
        "số liệu tuần vẫn hiện khi chưa có đoạn văn"
    );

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
    let (s, v) = call(addr, "GET", "/api/progress/evidence", None).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["status"], "not_enough");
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
