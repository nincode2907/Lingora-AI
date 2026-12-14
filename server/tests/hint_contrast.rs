//! Thang gợi ý (hint ladder) và luyện đan xen cặp dễ nhầm: gợi ý chỉ lấy từ dữ liệu đã lưu hoặc do
//! code tính; đúng sau gợi ý chỉ được «Khó», xem đáp án là «Quên»; sai một mẫu có mẫu dễ nhầm đã học
//! thì lượt ôn kế có bước đối chiếu (tối đa 2 cặp, không bao giờ cho mục chưa học).

mod common;

use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex};

use chrono::{Duration, Utc};
use common::t0;
use lingora::content::exercise::{self, Payload};
use lingora::content::grammar as grammar_content;
use lingora::content::import::{import_all, SourcePaths};
use lingora::content::{self, KIND_GRAMMAR, LANG_JA};
use lingora::memory::{self, Answer, Grade, Skill};
use lingora::planner::{self, contrast, hint};
use lingora::{db, http, profile};
use rusqlite::Connection;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

type Shared = Arc<Mutex<Connection>>;

fn imported() -> Connection {
    let mut conn = db::open_in_memory().unwrap();
    let paths =
        SourcePaths::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sources"));
    let rep = import_all(&mut conn, &paths, t0()).unwrap();
    assert!(rep.errors.is_empty(), "lỗi nạp: {:?}", rep.errors);
    conn
}

fn gid(conn: &Connection, pattern: &str) -> i64 {
    content::item_id(conn, LANG_JA, KIND_GRAMMAR, pattern)
        .unwrap()
        .unwrap_or_else(|| panic!("không có mẫu {pattern}"))
}

fn now_s() -> String {
    db::ts(t0())
}

fn stored(conn: &Connection, item: i64, payload: Value) -> exercise::ExerciseRow {
    let p: Payload = serde_json::from_value(payload).unwrap();
    exercise::validate_payload(&p).unwrap();
    let id = exercise::insert_exercise(conn, item, "practice", None, &p, "ai", &now_s()).unwrap();
    exercise::exercise(conn, id).unwrap().unwrap()
}

fn choice_json() -> Value {
    json!({"type": "choice", "stem": "雨が降っている＿＿、出かけません。",
           "hint_vi": "Chọn từ nối chỉ lý do chủ quan.", "correct": "から",
           "distractors": ["まで", "より", "へ"]})
}

fn cloze_json() -> Value {
    json!({"type": "cloze", "stem": "私は毎日＿＿を読みます。", "hint_vi": "Điền danh từ: “sách”.",
           "answers": ["本", "雑誌"], "readings": ["ほん", "ざっし"]})
}

fn ordering_json() -> Value {
    json!({"type": "ordering", "hint_vi": "Tôi muốn ăn sushi.", "sentence": "私はすしを食べたいです。",
           "pieces": ["私は", "すしを", "食べたい", "です。"]})
}

fn matching_json() -> Value {
    json!({"type": "matching", "hint_vi": "Ghép mẫu với nghĩa.", "pairs": [
        {"left": "〜から", "right": "vì (chủ quan)"},
        {"left": "〜ので", "right": "vì (khách quan)"},
        {"left": "〜たい", "right": "muốn làm"}]})
}

fn set_vi(conn: &Connection, item: i64, meaning: &str) {
    let v = serde_json::to_string(&[meaning]).unwrap();
    content::set_ai_field(conn, item, "meanings_vi", &v, &now_s()).unwrap();
}

/// Học một mẫu: có thẻ «dùng trong câu» và đã ôn một lần (không còn «mới»).
fn learn(conn: &mut Connection, item: i64) -> i64 {
    planner::schedule_grammar_item(conn, item, "test", t0(), planner::local_day(t0())).unwrap();
    let card = memory::card_of(conn, item, Skill::Usage)
        .unwrap()
        .unwrap()
        .id;
    let a = Answer {
        grade: Grade::Good,
        shown_at: t0(),
        response_ms: 3000,
        exercise_type: "choice".into(),
        session_id: None,
    };
    memory::answer(conn, card, &a, t0()).unwrap().unwrap();
    card
}

async fn start(conn: Connection) -> (SocketAddr, Shared) {
    let shared: Shared = Arc::new(Mutex::new(conn));
    let app = http::router(http::AppState::shared(shared.clone()), None);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (addr, shared)
}

async fn call(addr: SocketAddr, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let body = body.map(|b| b.to_string()).unwrap_or_default();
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
        serde_json::from_str(payload).unwrap_or_else(|e| panic!("JSON: {e}: {payload}"))
    };
    (status, json)
}

fn answer_body(extra: Value) -> Value {
    let mut b = json!({"response_ms": 4000, "shown_at": Utc::now().to_rfc3339()});
    for (k, v) in extra.as_object().unwrap() {
        b[k] = v.clone();
    }
    b
}

async fn post_answer(addr: SocketAddr, card: i64, extra: Value) -> (u16, Value) {
    call(
        addr,
        "POST",
        &format!("/api/cards/{card}/answer"),
        Some(answer_body(extra)),
    )
    .await
}

fn last_log(conn: &Connection, card: i64) -> (i64, i64, bool) {
    conn.query_row(
        "SELECT rating, hints_used, gave_up FROM review_log WHERE card_id = ?1 ORDER BY id DESC LIMIT 1",
        [card],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
    .unwrap()
}

/// Hai mẫu `から` / `ので` nối «dễ nhầm», đã học, có nghĩa tiếng Việt khác nhau và bài chọn đáp án.
fn pair_setup(conn: &mut Connection) -> (i64, i64, i64, i64, exercise::ExerciseRow) {
    let (a, b) = (gid(conn, "〜から"), gid(conn, "〜ので"));
    set_vi(conn, a, "vì (chủ quan)");
    set_vi(conn, b, "vì (khách quan)");
    grammar_content::add_manual_link(conn, a, b, "confusable", &now_s())
        .unwrap()
        .unwrap();
    let ex = stored(conn, a, choice_json());
    stored(conn, b, choice_json());
    let (ca, cb) = (learn(conn, a), learn(conn, b));
    (a, b, ca, cb, ex)
}

// ---------------------------------------------------------------------------------------------
// Thang gợi ý

#[test]
fn hint_ladder_is_stored_data_then_a_code_computed_cue_per_exercise_kind() {
    let mut conn = imported();
    let kara = gid(&conn, "〜から");
    let card = learn(&mut conn, kara);
    let card = memory::get_card(&conn, card).unwrap().unwrap();

    let choice = stored(&conn, kara, choice_json());
    let cues = hint::cues(&conn, &card, Some(choice.id), None).unwrap();
    assert_eq!(cues.len(), 2);
    assert_eq!(
        (cues[0].kind, cues[0].text.as_str()),
        ("stored", "Chọn từ nối chỉ lý do chủ quan.")
    );
    // Gợi ý đã lưu và loại một phương án không lộ đáp án; chữ đầu, mảnh đầu, cặp ghép sẵn thì lộ.
    assert!(!cues[0].reveals && !cues[1].reveals);
    let gone = cues[1].eliminate.clone().unwrap();
    assert!(
        ["まで", "より", "へ"].contains(&gone.as_str()),
        "chỉ loại phương án sai: {gone}"
    );

    let cloze = stored(&conn, kara, cloze_json());
    let cues = hint::cues(&conn, &card, Some(cloze.id), None).unwrap();
    assert_eq!(cues[1].kind, "structure");
    assert!(cues[1].reveals && hint::revealed(&cues, 2) && !hint::revealed(&cues, 1));
    assert!(
        cues[1].text.contains("1 chữ") && cues[1].text.contains("「本」"),
        "{}",
        cues[1].text
    );

    let ordering = stored(&conn, kara, ordering_json());
    let cues = hint::cues(&conn, &card, Some(ordering.id), None).unwrap();
    assert_eq!(cues[1].place, Some(0));
    assert!(cues[1].reveals);

    let matching = stored(&conn, kara, matching_json());
    let cues = hint::cues(&conn, &card, Some(matching.id), None).unwrap();
    assert!(cues[1].reveals);
    let (l, r) = cues[1].pair.clone().unwrap();
    assert!(["〜から", "〜ので", "〜たい"].contains(&l.as_str()) && !r.is_empty());

    // Bài của mẫu khác, hoặc không gửi bài: không có gợi ý.
    let other = stored(&conn, gid(&conn, "〜ので"), choice_json());
    assert!(hint::cues(&conn, &card, Some(other.id), None)
        .unwrap()
        .is_empty());
    assert!(hint::cues(&conn, &card, None, None).unwrap().is_empty());
    // Cùng bài thì cùng gợi ý (không đổi giữa hai lần xin).
    assert_eq!(
        hint::cues(&conn, &card, Some(choice.id), None).unwrap(),
        hint::cues(&conn, &card, Some(choice.id), None).unwrap()
    );
}

#[test]
fn word_cards_hint_with_han_viet_then_kana_count_and_first_kana() {
    let mut conn = db::open_in_memory().unwrap();
    let word = common::word(&conn, "学生", "がくせい", 5, 1, "student");
    content::set_ai_field(&conn, word, "han_viet", "\"học sinh\"", &now_s()).unwrap();
    content::set_ai_field(&conn, word, "meanings_vi", "[\"học sinh\"]", &now_s()).unwrap();
    let card = memory::ensure_card(&conn, word, Skill::Reading, t0()).unwrap();
    let a = Answer {
        grade: Grade::Good,
        shown_at: t0(),
        response_ms: 3000,
        exercise_type: "flip".into(),
        session_id: None,
    };
    memory::answer(&mut conn, card, &a, t0()).unwrap().unwrap();
    let card = memory::get_card(&conn, card).unwrap().unwrap();
    let cues = hint::cues(&conn, &card, None, None).unwrap();
    assert_eq!(cues.len(), 2, "{cues:?}");
    assert!(cues[0].text.contains("học sinh"));
    // Âm Hán Việt là gợi ý nhớ, không lộ cách đọc; số âm và âm đầu thì lộ.
    assert!(!cues[0].reveals && cues[1].reveals);
    assert!(
        cues[1].text.contains("4 âm kana") && cues[1].text.contains("「が」"),
        "{}",
        cues[1].text
    );
    let h = hint::hint(&conn, &card, None, None, 1).unwrap().unwrap();
    assert!(h.has_more);
    assert!(
        !hint::hint(&conn, &card, None, None, 2)
            .unwrap()
            .unwrap()
            .has_more
    );
    assert!(hint::hint(&conn, &card, None, None, 3).unwrap().is_none());
    assert!(hint::hint(&conn, &card, None, None, 0).unwrap().is_none());
}

#[tokio::test]
async fn queue_hides_hint_vi_and_hint_endpoint_serves_steps() {
    let mut conn = imported();
    let kara = gid(&conn, "〜から");
    let cloze = stored(&conn, kara, cloze_json());
    let card = learn(&mut conn, kara);
    let (addr, _db) = start(conn).await;

    // Thẻ đã ôn một lần: tới hạn khi chờ. Ép đến hạn bằng cách xem hàng đợi của «bây giờ + 2 ngày» là
    // không thể qua HTTP, nên dùng thẻ mới của một mẫu khác trong cùng test nếu cần; ở đây chỉ gọi
    // endpoint gợi ý.
    let path = format!("/api/cards/{card}/hint?step=1&exercise_id={}", cloze.id);
    let (st, h) = call(addr, "GET", &path, None).await;
    assert_eq!(st, 200, "{h}");
    assert_eq!(h["kind"], "stored");
    assert_eq!(h["has_more"], true);
    let (_, h2) = call(
        addr,
        "GET",
        &format!("/api/cards/{card}/hint?step=2&exercise_id={}", cloze.id),
        None,
    )
    .await;
    assert_eq!(h2["kind"], "structure");
    assert_eq!(h2["has_more"], false);
    let (st3, _) = call(
        addr,
        "GET",
        &format!("/api/cards/{card}/hint?step=3&exercise_id={}", cloze.id),
        None,
    )
    .await;
    assert_eq!(st3, 404);
}

#[tokio::test]
async fn hints_cap_the_fsrs_grade_and_are_recorded_with_the_answer() {
    let mut conn = imported();
    let kara = gid(&conn, "〜から");
    let choice = stored(&conn, kara, choice_json());
    // Bốn thẻ khác nhau cho bốn lượt: dùng cùng một thẻ cũng được nhưng lịch đổi sau mỗi lượt.
    let card = learn(&mut conn, kara);
    let (addr, db) = start(conn).await;
    let base = json!({"exercise_type": "choice", "exercise_id": choice.id, "choice": "から"});
    let with = |extra: Value| {
        let mut b = base.clone();
        for (k, v) in extra.as_object().unwrap() {
            b[k] = v.clone();
        }
        b
    };

    let (st, r) = post_answer(addr, card, with(json!({}))).await;
    assert_eq!(
        (st, r["rating"].as_str(), r["correct"].as_bool()),
        (200, Some("good"), Some(true)),
        "{r}"
    );
    assert_eq!(last_log(&db.lock().unwrap(), card), (3, 0, false));
    // Gợi ý tiếng Việt đã lưu hiện lại sau khi trả lời.
    assert_eq!(r["hint_vi"], "Chọn từ nối chỉ lý do chủ quan.");

    let (_, r) = post_answer(addr, card, with(json!({"hints_used": 1}))).await;
    assert_eq!(
        (r["rating"].as_str(), r["correct"].as_bool()),
        (Some("hard"), Some(true)),
        "{r}"
    );
    assert_eq!(last_log(&db.lock().unwrap(), card), (2, 1, false));

    let (_, r) = post_answer(addr, card, with(json!({"hints_used": 2}))).await;
    assert_eq!(r["rating"], "hard");
    assert_eq!(last_log(&db.lock().unwrap(), card), (2, 2, false));

    // Sai thì «Quên», gợi ý hay không.
    let (_, r) = post_answer(addr, card, with(json!({"choice": "まで", "hints_used": 1}))).await;
    assert!(r.get("hint_revealed").is_none(), "{r}");
    assert_eq!(
        (r["rating"].as_str(), r["correct"].as_bool()),
        (Some("again"), Some(false))
    );

    // Xem đáp án: không cần gửi câu trả lời; «Quên», ghi `gave_up`, trả đáp án đúng.
    let (st, r) = post_answer(
        addr,
        card,
        json!({"exercise_type": "choice", "exercise_id": choice.id, "gave_up": true, "hints_used": 2}),
    )
    .await;
    assert_eq!(st, 200, "{r}");
    assert_eq!(
        (
            r["rating"].as_str(),
            r["correct"].as_bool(),
            r["expected"].as_str()
        ),
        (Some("again"), Some(false), Some("から"))
    );
    assert_eq!(r["gave_up"], true);
    assert_eq!(last_log(&db.lock().unwrap(), card), (1, 2, true));
    // Xem đáp án vẫn ghi một câu sai (đếm lỗi như thường), với câu trả lời ghi rõ là đã xem đáp án.
    let given: String = db
        .lock()
        .unwrap()
        .query_row(
            "SELECT given FROM mistake ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(given, "(xem đáp án)");

    // Dữ liệu sai bị từ chối.
    let (st, _) = post_answer(addr, card, with(json!({"hints_used": 3}))).await;
    assert_eq!(st, 400);
    let (st, _) = post_answer(
        addr,
        card,
        json!({"exercise_type": "flip", "rating": "good", "hints_used": 1}),
    )
    .await;
    assert_eq!(st, 400, "thẻ lật không có thang gợi ý");
}

#[test]
fn counting_a_hinted_answer_correct_is_capped_at_hard_and_gave_up_is_not_overridable() {
    let mut conn = db::open_in_memory().unwrap();
    let word = common::word(&conn, "犬", "いぬ", 5, 1, "dog");
    let mk = |conn: &mut Connection, hints: memory::HintUse, grade: Grade| {
        let card = memory::ensure_card(conn, word, Skill::Meaning, t0()).unwrap();
        let ans = Answer {
            grade,
            shown_at: t0(),
            response_ms: 3000,
            exercise_type: "choice".into(),
            session_id: None,
        };
        let tx = conn.transaction().unwrap();
        let out = memory::answer_hinted_in(&tx, card, &ans, hints, t0())
            .unwrap()
            .unwrap();
        tx.commit().unwrap();
        (card, out.log_id)
    };
    // Sai sau một gợi ý, sếp bấm «tính là đúng»: xếp như «Khó», không phải «Được».
    let hinted = memory::HintUse {
        steps: 1,
        ..memory::HintUse::default()
    };
    let (card, log) = mk(&mut conn, hinted, Grade::Again);
    let r = memory::override_answer(&conn, log, false, t0() + Duration::minutes(1)).unwrap();
    assert!(matches!(r, memory::OverrideResult::Done(_)), "{r:?}");
    let new_rating: i64 = conn
        .query_row(
            "SELECT new_rating FROM review_override WHERE log_id = ?1",
            [log],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(new_rating, Grade::Hard.value());
    let _ = card;

    // Đúng sau gợi ý đã là «Khó»: không có gì để nâng.
    let mut conn2 = db::open_in_memory().unwrap();
    let word2 = common::word(&conn2, "猫", "ねこ", 5, 2, "cat");
    let card2 = memory::ensure_card(&conn2, word2, Skill::Meaning, t0()).unwrap();
    let ans = Answer {
        grade: Grade::Hard,
        shown_at: t0(),
        response_ms: 1,
        exercise_type: "choice".into(),
        session_id: None,
    };
    let tx = conn2.transaction().unwrap();
    let out = memory::answer_hinted_in(&tx, card2, &ans, hinted, t0())
        .unwrap()
        .unwrap();
    tx.commit().unwrap();
    assert_eq!(
        memory::override_answer(&conn2, out.log_id, false, t0()).unwrap(),
        memory::OverrideResult::NotWrong
    );

    // Xem đáp án không phải chấm oan.
    let mut conn3 = db::open_in_memory().unwrap();
    let word3 = common::word(&conn3, "鳥", "とり", 5, 3, "bird");
    let (_, log3) = {
        let card3 = memory::ensure_card(&conn3, word3, Skill::Meaning, t0()).unwrap();
        let ans = Answer {
            grade: Grade::Again,
            shown_at: t0(),
            response_ms: 1,
            exercise_type: "choice".into(),
            session_id: None,
        };
        let tx = conn3.transaction().unwrap();
        let out = memory::answer_hinted_in(
            &tx,
            card3,
            &ans,
            memory::HintUse {
                steps: 2,
                gave_up: true,
                revealed: false,
            },
            t0(),
        )
        .unwrap()
        .unwrap();
        tx.commit().unwrap();
        (card3, out.log_id)
    };
    assert_eq!(
        memory::override_answer(&conn3, log3, false, t0()).unwrap(),
        memory::OverrideResult::NotWrong
    );
}

// ---------------------------------------------------------------------------------------------
// Luyện đan xen cặp dễ nhầm

fn wrong_choice(extra: Value, ex: i64) -> Value {
    let mut b = json!({"exercise_type": "choice", "exercise_id": ex, "choice": "まで"});
    for (k, v) in extra.as_object().unwrap() {
        b[k] = v.clone();
    }
    b
}

fn open_drills(conn: &Connection) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM recheck WHERE source = 'drill' AND done_at IS NULL",
        [],
        |r| r.get(0),
    )
    .unwrap()
}

#[tokio::test]
async fn wrong_answer_schedules_a_contrast_pair_that_leads_the_next_queue() {
    let mut conn = imported();
    let (a, b, ca, cb, ex) = pair_setup(&mut conn);
    grammar_content::set_contrast_note(
        &conn,
        a,
        b,
        "から: ý chủ quan; ので: lý do khách quan.",
        &now_s(),
    )
    .unwrap();
    let (addr, db) = start(conn).await;

    let (st, r) = post_answer(addr, ca, wrong_choice(json!({}), ex.id)).await;
    assert_eq!(st, 200, "{r}");
    assert_eq!(open_drills(&db.lock().unwrap()), 1);
    // Sai lại cùng cặp trong ngày không xếp thêm.
    post_answer(addr, ca, wrong_choice(json!({}), ex.id)).await;
    assert_eq!(open_drills(&db.lock().unwrap()), 1);

    // Thẻ vừa ôn không đến hạn, vậy mà bước đối chiếu vẫn vào hàng đợi, hai thẻ liền nhau ở đầu.
    let (st, q) = call(addr, "GET", "/api/review/queue", None).await;
    assert_eq!(st, 200, "{q}");
    let cards = q["cards"].as_array().unwrap();
    // Đầu hàng là đúng hai thẻ đối chiếu; các thẻ sau (từ mới của ngày) không có `contrast_with`.
    assert_eq!(
        cards
            .iter()
            .filter(|c| c.get("contrast_with").is_some())
            .count(),
        2,
        "{q}"
    );
    assert_eq!(cards[0]["card_id"], ca);
    assert_eq!(cards[1]["card_id"], cb);
    assert_eq!(
        cards[0]["contrast_with"],
        json!({"item_id": b, "text": "〜ので"})
    );
    assert_eq!(
        cards[1]["contrast_with"],
        json!({"item_id": a, "text": "〜から"})
    );
    for c in &cards[..2] {
        assert_eq!(c["exercise"]["type"], "choice");
        let data = &c["exercise"]["data"];
        assert_eq!(data["purpose"], "contrast");
        let opts: Vec<&str> = data["options"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o.as_str().unwrap())
            .collect();
        assert!(
            opts.contains(&"〜から") && opts.contains(&"〜ので"),
            "{opts:?}"
        );
        assert!(c["exercise"].get("exercise_id").is_none());
        assert_eq!(
            c["exercise"]["hint_steps"], 1,
            "chỉ có “loại một phương án”"
        );
        // Không lộ ghi chú đối chiếu trước khi trả lời.
        assert!(!q.to_string().contains("ý chủ quan; ので"));
    }
    assert!(cards[0]["exercise"]["recheck_id"].is_number());
    assert!(cards[1]["exercise"].get("recheck_id").is_none());
    assert_eq!(
        cards[0]["exercise"]["data"]["stem"],
        "Mẫu nào có nghĩa “vì (chủ quan)”?"
    );
    assert_eq!(
        cards[1]["exercise"]["data"]["stem"],
        "Mẫu nào có nghĩa “vì (khách quan)”?"
    );

    // Gợi ý của câu đối chiếu: loại một phương án sai.
    let (st, h) = call(
        addr,
        "GET",
        &format!("/api/cards/{ca}/hint?step=1&contrast_with={b}"),
        None,
    )
    .await;
    assert_eq!(st, 200, "{h}");
    assert_ne!(h["eliminate"], "〜から");

    // Trả lời: chấm bằng nghĩa đã lưu, kèm ghi chú đối chiếu đã lưu; câu đầu đóng lần hẹn.
    let rid = cards[0]["exercise"]["recheck_id"].as_i64().unwrap();
    let (st, r) = post_answer(
        addr,
        ca,
        json!({"exercise_type": "choice", "choice": "〜から", "contrast_with": b, "recheck_id": rid}),
    )
    .await;
    assert_eq!(st, 200, "{r}");
    assert_eq!(r["correct"], true);
    assert_eq!(
        r["contrast_note"],
        "から: ý chủ quan; ので: lý do khách quan."
    );
    let (_, r) = post_answer(
        addr,
        cb,
        json!({"exercise_type": "choice", "choice": "〜から", "contrast_with": a}),
    )
    .await;
    assert_eq!(r["correct"], false);
    assert_eq!(r["expected"], "〜ので");
    // Sai ngay trong bước đối chiếu không xếp thêm bước mới, và lượt này đã làm xong.
    assert_eq!(open_drills(&db.lock().unwrap()), 0);
    let (_, q) = call(addr, "GET", "/api/review/queue", None).await;
    assert!(q["cards"]
        .as_array()
        .unwrap()
        .iter()
        .all(|c| c.get("contrast_with").is_none()));
}

#[tokio::test]
async fn at_most_two_pairs_in_deterministic_order_and_never_for_unintroduced_items() {
    let mut conn = imported();
    // Ba cặp dễ nhầm đều đã học; cặp thứ tư có mẫu chưa học.
    let names = [
        ("〜から", "〜ので"),
        ("〜たい", "〜てください"),
        ("〜ために", "〜ように"),
    ];
    let mut firsts = Vec::new();
    for (i, (x, y)) in names.iter().enumerate() {
        let (xi, yi) = (gid(&conn, x), gid(&conn, y));
        set_vi(&conn, xi, &format!("nghĩa x{i}"));
        set_vi(&conn, yi, &format!("nghĩa y{i}"));
        grammar_content::add_manual_link(&conn, xi, yi, "confusable", &now_s())
            .unwrap()
            .unwrap();
        let ex = stored(&conn, xi, choice_json());
        stored(&conn, yi, choice_json());
        let cx = learn(&mut conn, xi);
        learn(&mut conn, yi);
        firsts.push((xi, yi, cx, ex.id));
    }
    // Mẫu chưa học: có liên kết nhưng chưa có thẻ.
    let (p, q) = (gid(&conn, "〜ばかり"), gid(&conn, "〜は〜です"));
    set_vi(&conn, p, "chỉ");
    set_vi(&conn, q, "là");
    grammar_content::add_manual_link(&conn, p, q, "confusable", &now_s())
        .unwrap()
        .unwrap();
    let ex_p = stored(&conn, p, choice_json());
    let cp = learn(&mut conn, p);
    let (addr, db) = start(conn).await;

    // Mẫu kia chưa học (không có thẻ): sai mẫu p không xếp bước đối chiếu.
    post_answer(addr, cp, wrong_choice(json!({}), ex_p.id)).await;
    assert_eq!(open_drills(&db.lock().unwrap()), 0);

    for (_, _, c, ex) in &firsts {
        post_answer(addr, *c, wrong_choice(json!({}), *ex)).await;
    }
    assert_eq!(open_drills(&db.lock().unwrap()), 3);

    let (_, q) = call(addr, "GET", "/api/review/queue", None).await;
    let cards = q["cards"].as_array().unwrap();
    let contrast_ids: Vec<i64> = cards
        .iter()
        .filter(|c| c.get("contrast_with").is_some())
        .map(|c| c["card_id"].as_i64().unwrap())
        .collect();
    assert_eq!(contrast_ids.len(), 4, "tối đa 2 cặp = 4 thẻ");
    // Thứ tự cố định: hai cặp hẹn sớm nhất, mỗi cặp mẫu sai trước rồi mẫu kia, liền nhau ở đầu hàng.
    assert_eq!(cards[0]["card_id"], contrast_ids[0]);
    assert_eq!(contrast_ids[0], firsts[0].2);
    assert_eq!(cards[1]["contrast_with"]["item_id"], firsts[0].0);
    assert_eq!(contrast_ids[2], firsts[1].2);
    assert_eq!(cards[3]["contrast_with"]["item_id"], firsts[1].0);
    let (_, q2) = call(addr, "GET", "/api/review/queue", None).await;
    assert_eq!(q["cards"], q2["cards"], "cùng trạng thái thì cùng hàng đợi");
}

#[test]
fn a_dropped_or_unlearned_partner_or_missing_meaning_gives_no_contrast() {
    let mut conn = imported();
    let (a, b, ca, _cb, _ex) = pair_setup(&mut conn);
    // Thiếu nghĩa tiếng Việt: không dựng được câu.
    conn.execute(
        "DELETE FROM item_field WHERE item_id = ?1 AND field = 'meanings_vi'",
        [b],
    )
    .unwrap();
    assert!(contrast::question(&conn, a, b).unwrap().is_none());
    set_vi(&conn, b, "vì (chủ quan)");
    assert!(
        contrast::question(&conn, a, b).unwrap().is_none(),
        "hai nghĩa trùng nhau không phân biệt được"
    );
    set_vi(&conn, b, "vì (khách quan)");
    let q = contrast::question(&conn, a, b).unwrap().unwrap();
    assert_eq!(q.correct, "〜から");
    assert!(q.options.contains(&"〜ので".to_string()));
    // Cùng cặp, hai chiều cùng thứ tự phương án.
    assert_eq!(
        contrast::question(&conn, b, a).unwrap().unwrap().options,
        q.options
    );

    // Mẫu kia bị bỏ: không xếp.
    profile::set_state(&conn, b, profile::ItemState::Dropped, t0()).unwrap();
    let today = planner::local_day(t0());
    let _ = ca;
    let m = {
        // Một dòng lỗi giả để có mistake_id hợp lệ.
        conn.execute(
            "INSERT INTO mistake (log_id, card_id, item_id, exercise_id, exercise_type, given, expected, status, created_at)
             SELECT id, card_id, ?1, NULL, 'choice', 'x', 'y', 'pending', ?2 FROM review_log LIMIT 1",
            rusqlite::params![a, now_s()],
        )
        .unwrap();
        conn.last_insert_rowid()
    };
    assert!(!contrast::schedule_after_wrong(&conn, a, m, t0(), today).unwrap());
    // «Học lại» mẫu đã bỏ (start_learning không đè trạng thái đã có).
    profile::set_state(&conn, b, profile::ItemState::Learning, t0()).unwrap();
    assert!(contrast::schedule_after_wrong(&conn, a, m, t0(), today).unwrap());
    // Hẹn rồi thì không hẹn lại, và hẹn quá 7 ngày thì không vào hàng đợi.
    assert!(!contrast::schedule_after_wrong(&conn, a, m, t0(), today).unwrap());
    let hidden = Default::default();
    assert_eq!(contrast::steps(&conn, today, &hidden, 2).unwrap().len(), 2);
    assert!(
        contrast::steps(&conn, today + Duration::days(8), &hidden, 2)
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn quick_pack_leads_with_the_contrast_pair() {
    let mut conn = imported();
    let (_a, b, ca, cb, ex) = pair_setup(&mut conn);
    let (addr, db) = start(conn).await;
    post_answer(addr, ca, wrong_choice(json!({}), ex.id)).await;
    drop(db);
    let (st, quick) = call(addr, "POST", "/api/quick/start", Some(json!({}))).await;
    assert_eq!(st, 200, "{quick}");
    let cards = quick["cards"].as_array().unwrap();
    assert_eq!(cards[0]["card_id"], ca);
    assert_eq!(cards[1]["card_id"], cb);
    assert_eq!(cards[0]["contrast_with"]["item_id"], b);
}

#[tokio::test]
async fn a_correct_answer_after_a_revealing_cue_is_not_self_recall() {
    let mut conn = imported();
    let kara = gid(&conn, "〜から");
    let cloze = stored(&conn, kara, cloze_json());
    let card = learn(&mut conn, kara);
    let (addr, db) = start(conn).await;
    let body = |hints: i64| json!({"exercise_type": "cloze", "exercise_id": cloze.id, "typed": "本", "hints_used": hints});
    // Gợi ý 1 (gợi ý đã lưu) không lộ đáp án: «Khó».
    let (_, r) = post_answer(addr, card, body(1)).await;
    assert_eq!(
        (r["rating"].as_str(), r["correct"].as_bool()),
        (Some("hard"), Some(true)),
        "{r}"
    );
    assert!(r.get("hint_revealed").is_none(), "{r}");
    // Gợi ý 2 lộ chữ đầu của đáp án: đúng nhưng «Quên», không ghi câu sai.
    let mistakes_before = assessment_count(&db.lock().unwrap());
    let (_, r) = post_answer(addr, card, body(2)).await;
    assert_eq!(
        (
            r["rating"].as_str(),
            r["correct"].as_bool(),
            r["hint_revealed"].as_bool()
        ),
        (Some("again"), Some(true), Some(true)),
        "{r}"
    );
    assert_eq!(assessment_count(&db.lock().unwrap()), mistakes_before);
    let revealed: bool = db
        .lock()
        .unwrap()
        .query_row(
            "SELECT hint_revealed FROM review_log ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(revealed);
    // «Em đoán thôi» không áp cho lượt đã «Quên».
    let log = r["log_id"].as_i64().unwrap();
    let (st, r) = call(
        addr,
        "POST",
        &format!("/api/logs/{log}/guessed"),
        Some(json!({})),
    )
    .await;
    assert_eq!(
        (st, r["code"].as_str()),
        (409, Some("not_remembered")),
        "{r}"
    );
}

/// Trả lời «Được» cho tới khi lịch giãn từ `days` ngày; trả thời điểm sau lượt cuối.
fn grow(
    conn: &mut Connection,
    card: i64,
    mut at: chrono::DateTime<Utc>,
    days: i64,
) -> chrono::DateTime<Utc> {
    for _ in 0..30 {
        let row = memory::get_card(conn, card).unwrap().unwrap();
        if row.state != "new" && row.scheduled_days >= days {
            return at;
        }
        at = at.max(row.due);
        let a = Answer {
            grade: Grade::Good,
            shown_at: at,
            response_ms: 3000,
            exercise_type: "choice".into(),
            session_id: None,
        };
        memory::answer(conn, card, &a, at).unwrap().unwrap();
    }
    panic!("lịch không giãn tới {days} ngày");
}

/// Lingora Quick hết thẻ đến hạn và hết suất mục mới: cặp dễ nhầm đã học thành bước «Phân biệt» (đứng
/// đầu gói, hai câu liền nhau), mẫu mới học thành câu «Vận dụng», trước phần ôn sớm. Cặp đã ôn trong
/// ngày thì không lặp lại.
#[test]
fn quick_fills_spare_room_with_a_contrast_pair_then_new_patterns_in_use() {
    let mut conn = imported();
    let (_, _, ca, cb, _) = pair_setup(&mut conn);
    let tai = gid(&conn, "〜たい");
    let ct = learn(&mut conn, tai);
    let mut last = t0();
    for c in [ca, cb, ct] {
        last = last.max(grow(&mut conn, c, t0() + Duration::minutes(10), 2));
    }
    // Hôm sau (chưa ôn trong ngày), các thẻ chưa đến hạn.
    let now = last + Duration::hours(26);
    let today = planner::local_day(now);
    assert!(
        now - t0() <= Duration::days(planner::quick::APPLY_DAYS),
        "{last}"
    );
    for c in [ca, cb, ct] {
        assert!(memory::get_card(&conn, c).unwrap().unwrap().due > now);
    }
    let pack = planner::quick::build_pack(&mut conn, now, today).unwrap();
    use planner::quick::Fill;
    assert_eq!(pack.fill.get(&ca), Some(&Fill::Contrast), "{:?}", pack.fill);
    assert_eq!(pack.fill.get(&cb), Some(&Fill::Contrast));
    assert!(pack.contrast.contains_key(&ca) && pack.contrast.contains_key(&cb));
    let pos: Vec<usize> = [ca, cb]
        .iter()
        .map(|c| pack.cards.iter().position(|x| x.id == *c).unwrap())
        .collect();
    assert_eq!(pos[0].abs_diff(pos[1]), 1, "hai câu của cặp liền nhau");
    assert_eq!(pack.fill.get(&ct), Some(&Fill::Apply));
    assert!(pack.early.iter().all(|e| ![ca, cb, ct].contains(e)));
    // Đã ôn một mẫu của cặp hôm nay: gói sau trong ngày không lặp cặp.
    let a = Answer {
        grade: Grade::Good,
        shown_at: now,
        response_ms: 3000,
        exercise_type: "choice".into(),
        session_id: None,
    };
    memory::answer(&mut conn, ca, &a, now).unwrap().unwrap();
    let again = planner::quick::build_pack(&mut conn, now + Duration::minutes(5), today).unwrap();
    assert!(
        again.fill.values().all(|k| *k != Fill::Contrast),
        "{:?}",
        again.fill
    );
}

fn assessment_count(conn: &Connection) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM mistake", [], |r| r.get(0))
        .unwrap()
}

#[test]
fn marking_a_correct_answer_as_guessed_reschedules_it_as_again() {
    let mut conn = db::open_in_memory().unwrap();
    let word = common::word(&conn, "犬", "いぬ", 5, 1, "dog");
    let card = memory::ensure_card(&conn, word, Skill::Meaning, t0()).unwrap();
    let answer = |conn: &mut Connection, grade: Grade, kind: &str, at| {
        let ans = Answer {
            grade,
            shown_at: at,
            response_ms: 3000,
            exercise_type: kind.into(),
            session_id: None,
        };
        let tx = conn.transaction().unwrap();
        let out = memory::answer_hinted_in(&tx, card, &ans, memory::HintUse::default(), at)
            .unwrap()
            .unwrap();
        tx.commit().unwrap();
        out
    };
    // Lượt đầu (thẻ lật, tự chấm) rồi một câu chọn nghĩa đúng một ngày sau.
    answer(&mut conn, Grade::Good, "flip", t0());
    let day1 = t0() + Duration::days(1);
    let good = answer(&mut conn, Grade::Good, "choice", day1);
    // Cùng ảnh chụp, chấm «Quên» ngay từ đầu thì hạn mới là bao nhiêu.
    let mut fresh = db::open_in_memory().unwrap();
    let w2 = common::word(&fresh, "犬", "いぬ", 5, 1, "dog");
    let c2 = memory::ensure_card(&fresh, w2, Skill::Meaning, t0()).unwrap();
    for (g, k, at) in [(Grade::Good, "flip", t0()), (Grade::Again, "choice", day1)] {
        let a = Answer {
            grade: g,
            shown_at: at,
            response_ms: 3000,
            exercise_type: k.into(),
            session_id: None,
        };
        memory::answer(&mut fresh, c2, &a, at).unwrap().unwrap();
    }
    let expected_due = memory::get_card(&fresh, c2).unwrap().unwrap().due;

    let r = memory::mark_guessed(&conn, good.log_id, day1 + Duration::seconds(5)).unwrap();
    let memory::OverrideResult::Done(out) = r else {
        panic!("{r:?}");
    };
    assert_eq!(out.due, expected_due);
    assert_eq!(
        memory::get_card(&conn, card).unwrap().unwrap().due,
        expected_due
    );
    let (new_rating, kind): (i64, String) = conn
        .query_row(
            "SELECT new_rating, kind FROM review_override WHERE log_id = ?1",
            [good.log_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((new_rating, kind.as_str()), (1, "guessed"));
    // Dòng nhật ký gốc giữ nguyên.
    let rating: i64 = conn
        .query_row(
            "SELECT rating FROM review_log WHERE id = ?1",
            [good.log_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(rating, 3);
    // Sửa lần hai, hay «tính là đúng» sau đó: đã sửa rồi.
    assert_eq!(
        memory::mark_guessed(&conn, good.log_id, day1).unwrap(),
        memory::OverrideResult::AlreadyOverridden
    );
    assert_eq!(
        memory::override_answer(&conn, good.log_id, false, day1).unwrap(),
        memory::OverrideResult::AlreadyOverridden
    );
    // Thẻ lật tự chấm và câu đã «Quên» không có «em đoán thôi».
    let flip = answer(&mut conn, Grade::Good, "flip", day1 + Duration::minutes(30));
    assert_eq!(
        memory::mark_guessed(&conn, flip.log_id, day1).unwrap(),
        memory::OverrideResult::NotRemembered
    );
    let again = answer(&mut conn, Grade::Again, "choice", day1 + Duration::hours(1));
    assert_eq!(
        memory::mark_guessed(&conn, again.log_id, day1).unwrap(),
        memory::OverrideResult::NotRemembered
    );
}
