//! Gọi API thật qua TCP (không cần thư viện HTTP client): trả lời một thẻ thì có thêm một dòng
//! nhật ký và hạn ôn của thẻ đổi; bỏ từ thì từ không còn trong hàng đợi và thẻ cũ của từ đó không
//! chấm được nữa.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use lingora::content::{self, ItemSpec, KIND_WORD, LANG_JA};
use lingora::{db, http, memory};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

async fn start() -> (SocketAddr, Arc<Mutex<rusqlite::Connection>>, i64) {
    let conn = db::open_in_memory().unwrap();
    let now = db::ts(chrono::Utc::now());
    let word = content::upsert_item(
        &conn,
        &ItemSpec {
            lang: LANG_JA,
            kind: KIND_WORD,
            key: "学生|がくせい",
            jlpt_level: Some(5),
            is_common: true,
            sort_rank: Some(63),
            source_ref: None,
        },
        &now,
    )
    .unwrap();
    content::set_source_field(&conn, word, "written", "学生", "test", &now).unwrap();
    content::set_source_field(&conn, word, "reading", "がくせい", "test", &now).unwrap();
    content::set_source_field(&conn, word, "meanings_en", r#"["student"]"#, "test", &now).unwrap();

    let shared = Arc::new(Mutex::new(conn));
    let app = http::router(http::AppState::shared(shared.clone()), None);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (addr, shared, word)
}

/// Gửi một yêu cầu HTTP/1.1 tối giản, trả (mã trạng thái, thân JSON).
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
async fn answering_a_card_logs_it_and_moves_its_due_date() {
    let (addr, shared, word) = start().await;

    let (status, queue) = call(addr, "GET", "/api/review/queue", None).await;
    assert_eq!(status, 200, "{queue}");
    let cards = queue["cards"].as_array().unwrap();
    assert_eq!(cards.len(), 2, "thẻ hiểu nghĩa và thẻ đọc được");
    let card = &cards[0];
    assert_eq!(card["skill"], "meaning");
    assert_eq!(card["word"]["written"], "学生");
    let card_id = card["card_id"].as_i64().unwrap();
    let due_before = card["due"].as_str().unwrap().to_string();
    // Xem trước khoảng chờ cho 4 nút chấm (giây): thẻ mới, «Quên» hẹn 1 phút, mức sau lâu hơn mức trước.
    let iv = &card["next_intervals"];
    let secs = |k: &str| iv[k].as_i64().unwrap_or_else(|| panic!("thiếu {k}: {iv}"));
    assert_eq!(secs("again"), 60);
    assert!(
        secs("again") < secs("hard") && secs("hard") < secs("good") && secs("good") < secs("easy")
    );

    let shown_at = db::ts(chrono::Utc::now() - chrono::Duration::seconds(3));
    let body = format!(r#"{{"rating":"good","response_ms":3000,"shown_at":"{shown_at}"}}"#);
    let (status, out) = call(
        addr,
        "POST",
        &format!("/api/cards/{card_id}/answer"),
        Some(&body),
    )
    .await;
    assert_eq!(status, 200, "{out}");
    assert_ne!(out["due"].as_str().unwrap(), due_before);

    {
        let conn = shared.lock().unwrap();
        let logs = memory::logs_of_card(&conn, card_id).unwrap();
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].response_ms, 3000);
        assert_eq!(logs[0].rating, 3);
        let card_now = memory::get_card(&conn, card_id).unwrap().unwrap();
        assert_ne!(db::ts(card_now.due), due_before);
        assert_eq!(card_now.reps, 1);
    }

    // Sai dữ liệu thì báo 400, không ghi nhật ký.
    let bad = format!(r#"{{"rating":"perfect","response_ms":10,"shown_at":"{shown_at}"}}"#);
    let (status, _) = call(
        addr,
        "POST",
        &format!("/api/cards/{card_id}/answer"),
        Some(&bad),
    )
    .await;
    assert_eq!(status, 400);
    let (status, _) = call(addr, "POST", "/api/cards/999999/answer", Some(&body)).await;
    assert_eq!(status, 404);
    assert_eq!(memory::log_count(&shared.lock().unwrap()).unwrap(), 1);

    // «Bỏ từ này»: từ không còn trong hàng đợi.
    let other_card = cards[1]["card_id"].as_i64().unwrap();
    let other_before = memory::get_card(&shared.lock().unwrap(), other_card)
        .unwrap()
        .unwrap();
    let (status, _) = call(addr, "POST", &format!("/api/items/{word}/drop"), None).await;
    assert_eq!(status, 200);
    let (_, queue) = call(addr, "GET", "/api/review/queue", None).await;
    assert!(queue["cards"].as_array().unwrap().is_empty());

    // Thiết bị khác còn giữ danh sách cũ và chấm thẻ của từ đã bỏ: máy chủ từ chối (409),
    // không đổi lịch, không ghi nhật ký.
    let (status, out) = call(
        addr,
        "POST",
        &format!("/api/cards/{other_card}/answer"),
        Some(&body),
    )
    .await;
    assert_eq!(status, 409, "{out}");
    assert_eq!(out["code"], "item_hidden");
    {
        let conn = shared.lock().unwrap();
        assert_eq!(memory::log_count(&conn).unwrap(), 1);
        assert_eq!(
            memory::get_card(&conn, other_card).unwrap().unwrap(),
            other_before
        );
    }

    // «Đã biết» cũng chặn như vậy.
    let (status, _) = call(addr, "POST", &format!("/api/items/{word}/known"), None).await;
    assert_eq!(status, 200);
    let (status, _) = call(
        addr,
        "POST",
        &format!("/api/cards/{card_id}/answer"),
        Some(&body),
    )
    .await;
    assert_eq!(status, 409);
    assert_eq!(memory::log_count(&shared.lock().unwrap()).unwrap(), 1);
}

#[tokio::test]
async fn unknown_api_and_missing_kanji_return_404() {
    let (addr, _, _) = start().await;
    let (status, body) = call(addr, "GET", "/api/khong-co", None).await;
    assert_eq!(status, 404);
    assert!(body["error"].is_string());
    // %E9%AC%B1 = 鬱: kho mẫu không có kanji nào.
    let (status, _) = call(addr, "GET", "/api/kanji/%E9%AC%B1", None).await;
    assert_eq!(status, 404);
    let (status, _) = call(addr, "GET", "/api/kanji/ab", None).await;
    assert_eq!(status, 400);
    let (status, health) = call(addr, "GET", "/api/health", None).await;
    assert_eq!(status, 200);
    assert_eq!(health["words"], 1);
}

/// Từ không còn trong danh sách đã đối chiếu (ví dụ do bộ nạp cũ nạp sai): ra khỏi hàng đợi; thẻ
/// lấy từ danh sách cũ không chấm được (409), lịch và nhật ký giữ nguyên.
#[tokio::test]
async fn retired_word_leaves_queue_and_rejects_answers() {
    let (addr, shared, word) = start().await;
    let (_, queue) = call(addr, "GET", "/api/review/queue", None).await;
    let card_id = queue["cards"][0]["card_id"].as_i64().unwrap();

    let card_before = {
        let conn = shared.lock().unwrap();
        let none = std::collections::HashSet::new();
        let now = db::ts(chrono::Utc::now());
        assert_eq!(
            content::retire_missing(&conn, LANG_JA, KIND_WORD, &none, &now).unwrap(),
            1
        );
        memory::get_card(&conn, card_id).unwrap().unwrap()
    };

    let (status, queue) = call(addr, "GET", "/api/review/queue", None).await;
    assert_eq!(status, 200);
    assert!(queue["cards"].as_array().unwrap().is_empty(), "{queue}");

    let shown_at = db::ts(chrono::Utc::now() - chrono::Duration::seconds(3));
    let body = format!(r#"{{"rating":"good","response_ms":3000,"shown_at":"{shown_at}"}}"#);
    let (status, out) = call(
        addr,
        "POST",
        &format!("/api/cards/{card_id}/answer"),
        Some(&body),
    )
    .await;
    assert_eq!(status, 409, "{out}");
    assert_eq!(out["code"], "item_retired");
    let conn = shared.lock().unwrap();
    assert_eq!(memory::log_count(&conn).unwrap(), 0);
    assert_eq!(
        memory::get_card(&conn, card_id).unwrap().unwrap(),
        card_before
    );
    assert_eq!(memory::cards_of_item(&conn, word).unwrap().len(), 2);
}

// ---------------------------------------------------------------------------------------------
// Mốc 2

mod common;

/// Máy chủ trên kho mẫu của `common` (không nối codex-server).
async fn start_seeded() -> (SocketAddr, Arc<Mutex<rusqlite::Connection>>, common::Seed) {
    let conn = db::open_in_memory().unwrap();
    let s = common::seed(&conn);
    let shared = Arc::new(Mutex::new(conn));
    let app = http::router(http::AppState::shared(shared.clone()), None);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (addr, shared, s)
}

fn shown_at() -> String {
    db::ts(chrono::Utc::now() - chrono::Duration::seconds(4))
}

/// Bài theo cấp: tạo, xem, sửa nghĩa ngay trên thẻ, thêm vào lịch; chưa nối AI thì việc AI chờ.
#[tokio::test]
async fn lesson_flow_without_codex_server() {
    let (addr, shared, s) = start_seeded().await;
    let (status, page) = call(addr, "POST", "/api/lessons", Some(r#"{"level":5}"#)).await;
    assert_eq!(status, 200, "{page}");
    let id = page["id"].as_i64().unwrap();
    assert_eq!(page["title"], "N5 · Bài 1");
    assert_eq!(page["words"].as_array().unwrap().len(), 6);
    assert_eq!(page["ai_enabled"], false);
    let job = &page["jobs"][s.gakusei.to_string()];
    assert_eq!(job["status"], "pending", "{page}");

    let (status, _) = call(addr, "POST", "/api/lessons", Some(r#"{"level":9}"#)).await;
    assert_eq!(status, 400);
    let (status, _) = call(
        addr,
        "POST",
        "/api/lessons",
        Some(r#"{"topic":"khong-co"}"#),
    )
    .await;
    assert_eq!(status, 400);

    // Sửa nghĩa ngay trên thẻ.
    let (status, out) = call(
        addr,
        "PUT",
        &format!("/api/items/{}/fields/meanings_vi", s.gakusei),
        Some(r#"{"value":"học sinh; sinh viên"}"#),
    )
    .await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out["origin"], "manual");
    let (status, _) = call(
        addr,
        "PUT",
        &format!("/api/items/{}/fields/written", s.gakusei),
        Some(r#"{"value":"x"}"#),
    )
    .await;
    assert_eq!(status, 400, "trường gốc không sửa tay được");
    let (_, page) = call(addr, "GET", &format!("/api/lessons/{id}"), None).await;
    let w = page["words"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == s.gakusei)
        .unwrap();
    assert_eq!(
        w["meanings_vi"]["value"],
        serde_json::json!(["học sinh", "sinh viên"])
    );
    assert_eq!(w["meanings_vi"]["origin"], "manual");

    let (status, out) = call(addr, "POST", &format!("/api/lessons/{id}/schedule"), None).await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out["new_cards"], 12);
    let (_, summary) = call(addr, "GET", "/api/summary", None).await;
    assert_eq!(
        summary["new_today"], 0,
        "từ của bài không tính vào giới hạn ngày"
    );

    // «Soạn lại» khi chưa nối AI: chỉ xếp hàng, không lỗi.
    let (status, out) = call(addr, "POST", &format!("/api/lessons/{id}/regenerate"), None).await;
    assert_eq!(status, 200, "{out}");
    let (_, jobs) = call(addr, "GET", "/api/ai/jobs", None).await;
    assert_eq!(jobs["enabled"], false);
    assert!(jobs["counts"]["pending"].as_i64().unwrap() > 0);
    let _ = shared;
}

/// «Chọn nghĩa»: máy chủ trả danh sách nghĩa đúng (`expected_list`) để giao diện tô được phương án
/// đúng kể cả khi chính một nghĩa chứa «; » (ticket #54, ảnh 1: 間違える «mắc lỗi; làm sai»).
#[tokio::test]
async fn choice_answer_returns_expected_list_with_semicolon_meanings() {
    let (addr, shared, s) = start_seeded().await;
    let meaning = {
        let mut c = shared.lock().unwrap();
        let now = db::ts(chrono::Utc::now());
        for (id, m) in [
            (s.gakusei, vec!["mắc lỗi; làm sai", "nhầm lẫn"]),
            (s.sensei, vec!["giáo viên"]),
            (s.watashi, vec!["tôi"]),
            (s.hon, vec!["sách"]),
        ] {
            content::set_ai_field(
                &c,
                id,
                "meanings_vi",
                &serde_json::to_string(&m).unwrap(),
                &now,
            )
            .unwrap();
        }
        let t = chrono::Utc::now() - chrono::Duration::days(3);
        let meaning = memory::ensure_card(&c, s.gakusei, memory::Skill::Meaning, t).unwrap();
        lingora::profile::start_learning(&c, s.gakusei, t).unwrap();
        let ans = memory::Answer {
            grade: memory::Grade::Good,
            shown_at: t,
            response_ms: 3000,
            exercise_type: "flip".into(),
            session_id: None,
        };
        memory::answer(&mut c, meaning, &ans, t).unwrap().unwrap();
        meaning
    };
    let (_, queue) = call(addr, "GET", "/api/review/queue", None).await;
    let cards = queue["cards"].as_array().unwrap();
    let mc = cards.iter().find(|c| c["card_id"] == meaning).unwrap();
    assert_eq!(mc["exercise"]["type"], "choice", "{mc}");
    // Phương án đúng trên màn là nguyên nghĩa đầu, có chứa «; ».
    let options: Vec<&str> = mc["exercise"]["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o.as_str().unwrap())
        .collect();
    assert!(options.contains(&"mắc lỗi; làm sai"), "{options:?}");

    let body = format!(
        r#"{{"exercise_type":"choice","choice":"giáo viên","response_ms":2000,"shown_at":"{}"}}"#,
        shown_at()
    );
    let (status, out) = call(
        addr,
        "POST",
        &format!("/api/cards/{meaning}/answer"),
        Some(&body),
    )
    .await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out["correct"], false);
    assert_eq!(out["expected"], "mắc lỗi; làm sai; nhầm lẫn");
    assert_eq!(
        out["expected_list"],
        serde_json::json!(["mắc lỗi; làm sai", "nhầm lẫn"])
    );
}

/// «Chọn nghĩa» và «gõ cách đọc» chấm ở máy chủ.
#[tokio::test]
async fn choice_and_kana_answers_are_graded_by_server() {
    let (addr, shared, s) = start_seeded().await;
    let (meaning, reading) = {
        let mut c = shared.lock().unwrap();
        let now = db::ts(chrono::Utc::now());
        for (id, m) in [
            (s.gakusei, "học sinh"),
            (s.sensei, "giáo viên"),
            (s.watashi, "tôi"),
            (s.hon, "sách"),
        ] {
            content::set_ai_field(
                &c,
                id,
                "meanings_vi",
                &serde_json::to_string(&[m]).unwrap(),
                &now,
            )
            .unwrap();
        }
        let t = chrono::Utc::now() - chrono::Duration::days(3);
        let meaning = memory::ensure_card(&c, s.gakusei, memory::Skill::Meaning, t).unwrap();
        let reading = memory::ensure_card(&c, s.gakusei, memory::Skill::Reading, t).unwrap();
        lingora::profile::start_learning(&c, s.gakusei, t).unwrap();
        for card in [meaning, reading] {
            let ans = memory::Answer {
                grade: memory::Grade::Good,
                shown_at: t,
                response_ms: 3000,
                exercise_type: "flip".into(),
                session_id: None,
            };
            memory::answer(&mut c, card, &ans, t).unwrap().unwrap();
        }
        (meaning, reading)
    };
    let (_, queue) = call(addr, "GET", "/api/review/queue", None).await;
    let cards = queue["cards"].as_array().unwrap();
    let mc = cards.iter().find(|c| c["card_id"] == meaning).unwrap();
    assert_eq!(mc["exercise"]["type"], "choice", "{mc}");
    assert_eq!(mc["exercise"]["options"].as_array().unwrap().len(), 4);
    let rc = cards.iter().find(|c| c["card_id"] == reading).unwrap();
    assert_eq!(rc["exercise"]["type"], "kana_input");

    let body = format!(
        r#"{{"exercise_type":"choice","choice":"giáo viên","response_ms":2000,"shown_at":"{}"}}"#,
        shown_at()
    );
    let (status, out) = call(
        addr,
        "POST",
        &format!("/api/cards/{meaning}/answer"),
        Some(&body),
    )
    .await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out["correct"], false);
    assert_eq!(out["rating"], "again");
    assert_eq!(out["expected"], "học sinh");

    let body = format!(
        r#"{{"exercise_type":"kana_input","typed":" ガクセイ ","response_ms":2000,"shown_at":"{}"}}"#,
        shown_at()
    );
    let (status, out) = call(
        addr,
        "POST",
        &format!("/api/cards/{reading}/answer"),
        Some(&body),
    )
    .await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out["correct"], true);
    assert_eq!(out["rating"], "good");
    assert!(out.get("expected_list").is_none(), "{out}");

    // Dạng bài không hợp kỹ năng: 400, không ghi.
    let before = memory::log_count(&shared.lock().unwrap()).unwrap();
    let body = format!(
        r#"{{"exercise_type":"kana_input","typed":"がくせい","response_ms":2000,"shown_at":"{}"}}"#,
        shown_at()
    );
    let (status, _) = call(
        addr,
        "POST",
        &format!("/api/cards/{meaning}/answer"),
        Some(&body),
    )
    .await;
    assert_eq!(status, 400);
    assert_eq!(memory::log_count(&shared.lock().unwrap()).unwrap(), before);
    let logs = memory::logs_of_card(&shared.lock().unwrap(), meaning).unwrap();
    assert_eq!(logs.last().unwrap().exercise_type, "choice");
}

/// Chữ viết có nhiều cách đọc (今日: きょう «today», こんにち «these days») là hai mục riêng. Câu
/// «gõ cách đọc» gửi kèm nghĩa của đúng mục đang hỏi để giao diện hiện, và chấm theo cách đọc của
/// mục đó.
#[tokio::test]
async fn kana_input_for_a_multi_reading_word_carries_its_meaning() {
    let (addr, shared, _) = start_seeded().await;
    let reading = {
        let mut c = shared.lock().unwrap();
        let kyou = common::word(&c, "今日", "きょう", 5, 20, "today");
        common::word(&c, "今日", "こんにち", 5, 21, "these days");
        let t = chrono::Utc::now() - chrono::Duration::days(3);
        lingora::profile::start_learning(&c, kyou, t).unwrap();
        let reading = memory::ensure_card(&c, kyou, memory::Skill::Reading, t).unwrap();
        let ans = memory::Answer {
            grade: memory::Grade::Good,
            shown_at: t,
            response_ms: 3000,
            exercise_type: "flip".into(),
            session_id: None,
        };
        memory::answer(&mut c, reading, &ans, t).unwrap().unwrap();
        reading
    };
    let (_, queue) = call(addr, "GET", "/api/review/queue", None).await;
    let rc = queue["cards"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["card_id"] == reading)
        .unwrap()
        .clone();
    assert_eq!(rc["exercise"]["type"], "kana_input");
    assert_eq!(rc["word"]["written"], "今日");
    assert_eq!(rc["word"]["meanings"], serde_json::json!(["today"]));

    let body = format!(
        r#"{{"exercise_type":"kana_input","typed":"こんにち","response_ms":2000,"shown_at":"{}"}}"#,
        shown_at()
    );
    let (status, out) = call(
        addr,
        "POST",
        &format!("/api/cards/{reading}/answer"),
        Some(&body),
    )
    .await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out["correct"], false);
    assert_eq!(out["expected"], "きょう");
}

/// Hai cách đọc của một chữ viết mà gợi ý nghĩa hiện ra trùng nhau: nghĩa không đủ phân biệt, câu
/// hỏi chuyển sang thẻ lật thay vì chấm sai một cách đọc hợp lệ.
#[tokio::test]
async fn kana_input_falls_back_to_flip_when_meaning_hint_is_ambiguous() {
    let (addr, shared, _) = start_seeded().await;
    let reading = {
        let mut c = shared.lock().unwrap();
        let kyou = common::word(&c, "今日", "きょう", 5, 20, "today");
        common::word(&c, "今日", "こんにち", 5, 21, "today");
        let t = chrono::Utc::now() - chrono::Duration::days(3);
        lingora::profile::start_learning(&c, kyou, t).unwrap();
        let reading = memory::ensure_card(&c, kyou, memory::Skill::Reading, t).unwrap();
        let ans = memory::Answer {
            grade: memory::Grade::Good,
            shown_at: t,
            response_ms: 3000,
            exercise_type: "flip".into(),
            session_id: None,
        };
        memory::answer(&mut c, reading, &ans, t).unwrap().unwrap();
        reading
    };
    let (_, queue) = call(addr, "GET", "/api/review/queue", None).await;
    let rc = queue["cards"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["card_id"] == reading)
        .unwrap()
        .clone();
    assert_eq!(rc["exercise"]["type"], "flip");
}

/// Thẻ kỹ năng vừa mở của từ đã học (thẻ «nhớ ra từ» sau khi đã ôn nghĩa) không phải kiến thức mới:
/// chế độ ôn, không có màn giới thiệu lại. Từ chưa từng trả lời thì vẫn là «mới».
#[tokio::test]
async fn a_new_skill_card_of_a_learned_word_is_not_new_knowledge() {
    let (addr, shared, _) = start_seeded().await;
    let (recall, fresh) = {
        let mut c = shared.lock().unwrap();
        let hito = common::word(&c, "人", "ひと", 5, 30, "person");
        let other = common::word(&c, "犬", "いぬ", 5, 31, "dog");
        let t = chrono::Utc::now() - chrono::Duration::days(3);
        lingora::profile::start_learning(&c, hito, t).unwrap();
        lingora::profile::start_learning(&c, other, t).unwrap();
        let meaning = memory::ensure_card(&c, hito, memory::Skill::Meaning, t).unwrap();
        let ans = memory::Answer {
            grade: memory::Grade::Good,
            shown_at: t,
            response_ms: 3000,
            exercise_type: "flip".into(),
            session_id: None,
        };
        memory::answer(&mut c, meaning, &ans, t).unwrap().unwrap();
        let recall = memory::ensure_card(&c, hito, memory::Skill::Recall, t).unwrap();
        let fresh = memory::ensure_card(&c, other, memory::Skill::Meaning, t).unwrap();
        (recall, fresh)
    };
    let (_, queue) = call(addr, "GET", "/api/review/queue", None).await;
    let mode_of = |id: i64| {
        queue["cards"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["card_id"] == id)
            .unwrap_or_else(|| panic!("không có thẻ {id}: {queue}"))["mode"]
            .clone()
    };
    assert_eq!(mode_of(recall), "review");
    assert_eq!(mode_of(fresh), "new");
}

/// Sếp đã sửa nghĩa tiếng Việt của `きょう` thành «hôm nay» nhưng `こんにち` còn nghĩa gốc `today`:
/// hai gợi ý hiện khác chữ mà cùng nghĩa, nên câu «gõ cách đọc» chuyển sang thẻ lật.
#[tokio::test]
async fn kana_input_falls_back_to_flip_when_source_meanings_overlap() {
    let (addr, shared, _) = start_seeded().await;
    let reading = {
        let mut c = shared.lock().unwrap();
        let kyou = common::word(&c, "今日", "きょう", 5, 20, "today");
        common::word(&c, "今日", "こんにち", 5, 21, "today");
        let t = chrono::Utc::now() - chrono::Duration::days(3);
        lingora::content::set_manual_field(
            &c,
            kyou,
            "meanings_vi",
            r#"["hôm nay"]"#,
            &lingora::db::ts(t),
        )
        .unwrap();
        lingora::profile::start_learning(&c, kyou, t).unwrap();
        let reading = memory::ensure_card(&c, kyou, memory::Skill::Reading, t).unwrap();
        let ans = memory::Answer {
            grade: memory::Grade::Good,
            shown_at: t,
            response_ms: 3000,
            exercise_type: "flip".into(),
            session_id: None,
        };
        memory::answer(&mut c, reading, &ans, t).unwrap().unwrap();
        reading
    };
    let (_, queue) = call(addr, "GET", "/api/review/queue", None).await;
    let rc = queue["cards"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["card_id"] == reading)
        .unwrap()
        .clone();
    assert_eq!(rc["exercise"]["type"], "flip");
}

/// Buổi 5 phút khi chưa nối codex-server (và có việc AI đang chờ): vào học ngay, trả lời trong buổi,
/// tổng kết đếm đúng theo buổi; hai lựa chọn khi hết gói.
#[tokio::test]
async fn quick_session_works_without_codex_server() {
    let (addr, shared, s) = start_seeded().await;
    {
        let c = shared.lock().unwrap();
        lingora::ai::enqueue_word(&c, s.gakusei, chrono::Utc::now(), false).unwrap();
    }
    let (status, start) = call(addr, "POST", "/api/quick/start", None).await;
    assert_eq!(status, 200, "{start}");
    let sid = start["session_id"].as_i64().unwrap();
    let cards = start["cards"].as_array().unwrap();
    assert!(!cards.is_empty(), "có 1 mục mới: {start}");
    assert_eq!(start["new_item"], s.gakusei);
    // Mục mới vào gói ở chế độ «học mới».
    assert_eq!(cards[0]["mode"], "new", "{start}");
    let since = chrono::Utc::now() - chrono::Duration::seconds(5);

    for (i, card) in cards.iter().enumerate() {
        let id = card["card_id"].as_i64().unwrap();
        // Câu đầu quên: màn kết thúc phải liệt kê mục đó.
        let rating = if i == 0 { "again" } else { "good" };
        let body = format!(
            r#"{{"rating":"{rating}","response_ms":4000,"shown_at":"{}","session_id":{sid}}}"#,
            shown_at()
        );
        let (status, out) = call(
            addr,
            "POST",
            &format!("/api/cards/{id}/answer"),
            Some(&body),
        )
        .await;
        assert_eq!(status, 200, "{out}");
    }
    let body = format!(
        r#"{{"rating":"good","response_ms":4000,"shown_at":"{}","session_id":999}}"#,
        shown_at()
    );
    let first = cards[0]["card_id"].as_i64().unwrap();
    let (status, _) = call(
        addr,
        "POST",
        &format!("/api/cards/{first}/answer"),
        Some(&body),
    )
    .await;
    assert_eq!(status, 400, "buổi không có");

    // Tổng kết trước khi chọn: mục cần củng cố của buổi và cờ mục tiêu ngày.
    let (status, open) = call(addr, "GET", &format!("/api/quick/{sid}"), None).await;
    assert_eq!(status, 200, "{open}");
    let weak = open["weak"].as_array().unwrap();
    assert!(
        weak.iter().any(|w| w["item_id"] == cards[0]["item_id"]),
        "{open}"
    );
    assert!(open["goal_reached"].is_boolean(), "{open}");
    // Màn kết thúc của Ôn tập: cùng danh sách, tính theo thời điểm bắt đầu.
    let since = since.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let (status, ws) = call(addr, "GET", &format!("/api/weak?since={since}"), None).await;
    assert_eq!(status, 200, "{ws}");
    assert_eq!(ws["items"], open["weak"]);
    let (status, _) = call(addr, "GET", "/api/weak?since=hom-qua", None).await;
    assert_eq!(status, 400);

    let (status, sum) = call(
        addr,
        "POST",
        &format!("/api/quick/{sid}/finish"),
        Some(r#"{"outcome":"done"}"#),
    )
    .await;
    assert_eq!(status, 200, "{sum}");
    assert_eq!(sum["cards_reviewed"], cards.len());
    // Gói lấy nhiều mục mới trong suất của ngày (ticket #54); tổng kết đếm đúng số đó.
    let new_items = start["new_items"].as_array().unwrap();
    assert!(!new_items.is_empty());
    assert_eq!(new_items[0], s.gakusei);
    assert_eq!(sum["new_items"], new_items.len());
    assert_eq!(sum["minutes"], 1);
    assert_eq!(sum["outcome"], "done");
    let (status, _) = call(
        addr,
        "POST",
        &format!("/api/quick/{sid}/finish"),
        Some(r#"{"outcome":"later"}"#),
    )
    .await;
    assert_eq!(status, 400);
    // Việc AI vẫn chờ, không ai gọi codex-server.
    let (_, jobs) = call(addr, "GET", "/api/ai/jobs", None).await;
    assert_eq!(jobs["counts"]["pending"], 1);
}

/// «Luyện tập chữ này»: chữ vào lịch ôn ngay; màn hình kanji thấy thẻ; gợi ý không có chữ đó.
#[tokio::test]
async fn practice_kanji_button_adds_card() {
    let (addr, _shared, _s) = start_seeded().await;
    // %E4%BC%91 = 休
    let (_, page) = call(addr, "GET", "/api/kanji/%E4%BC%91", None).await;
    assert!(page["card"].is_null(), "{page}");
    let (status, out) = call(addr, "POST", "/api/kanji/%E4%BC%91/practice", None).await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out["created"], true);
    let (_, page) = call(addr, "GET", "/api/kanji/%E4%BC%91", None).await;
    assert_eq!(page["card"]["state"], "new");
    assert_eq!(page["literal"], "休");
    let (status, sugg) = call(addr, "GET", "/api/kanji/suggestions", None).await;
    assert_eq!(status, 200, "{sugg}");
    let list = sugg["suggestions"].as_array().unwrap();
    assert!(list.iter().all(|g| g["ch"] != "休" && g["ch"] != "木"));
    let (_, queue) = call(addr, "GET", "/api/review/queue", None).await;
    let kanji_card = queue["cards"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["skill"] == "kanji")
        .expect("thẻ kanji trong hàng đợi");
    assert_eq!(kanji_card["kanji"]["literal"], "休");
    assert_eq!(kanji_card["exercise"]["type"], "flip");
}

/// Mẫu ngữ pháp qua API: bài chấm ngay không cần AI, câu sai ghi thành «câu sai» chờ phân tích,
/// «tính là đúng» sửa được một lần và lưu đáp án mới.
#[tokio::test]
async fn grammar_answer_is_graded_immediately_and_can_be_counted_as_correct() {
    use lingora::content::exercise::{self, Payload};
    use lingora::content::KIND_GRAMMAR;
    use lingora::planner;

    let (addr, shared, _word) = start().await;
    let now_ts = chrono::Utc::now();
    let now = db::ts(now_ts);
    let (item, ex_id, card_id) = {
        let conn = shared.lock().unwrap();
        let item = content::upsert_item(
            &conn,
            &ItemSpec {
                lang: LANG_JA,
                kind: KIND_GRAMMAR,
                key: "〜から",
                jlpt_level: Some(5),
                is_common: false,
                sort_rank: Some(1),
                source_ref: None,
            },
            &now,
        )
        .unwrap();
        content::set_source_field(&conn, item, "pattern", "〜から", "test", &now).unwrap();
        let payload: Payload = serde_json::from_value(serde_json::json!({
            "type": "cloze",
            "stem": "私は毎日＿＿を読みます。",
            "hint_vi": "Điền danh từ: “sách” hoặc “tạp chí”.",
            "answers": ["本", "雑誌"],
            "readings": ["ほん", "ざっし"]
        }))
        .unwrap();
        exercise::validate_payload(&payload).unwrap();
        let ex_id = exercise::insert_exercise(
            &conn,
            item,
            exercise::PURPOSE_PRACTICE,
            None,
            &payload,
            "ai",
            &now,
        )
        .unwrap();
        planner::schedule_grammar_item(&conn, item, "test", now_ts, planner::local_day(now_ts))
            .unwrap();
        let card = memory::card_of(&conn, item, memory::Skill::Usage)
            .unwrap()
            .unwrap();
        (item, ex_id, card.id)
    };

    let (status, list) = call(addr, "GET", "/api/grammar", None).await;
    assert_eq!(status, 200, "{list}");
    assert!(list.to_string().contains("〜から"), "{list}");
    let (status, page) = call(addr, "GET", &format!("/api/grammar/{item}"), None).await;
    assert_eq!(status, 200, "{page}");
    // Trang mẫu không lộ đáp án của bài.
    assert!(!page.to_string().contains("雑誌"), "{page}");

    // Trả lời sai trên thẻ: chấm ngay (không chờ AI), ghi thành câu sai.
    let shown_at = db::ts(chrono::Utc::now() - chrono::Duration::seconds(3));
    let body = format!(
        r#"{{"exercise_type":"cloze","exercise_id":{ex_id},"typed":"冊子","response_ms":3000,"shown_at":"{shown_at}"}}"#
    );
    let (status, out) = call(
        addr,
        "POST",
        &format!("/api/cards/{card_id}/answer"),
        Some(&body),
    )
    .await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out["correct"], false);
    assert_eq!(out["rating"], "again");
    assert!(out["mistake_id"].as_i64().is_some(), "{out}");
    let log_id = out["log_id"].as_i64().unwrap();

    let (status, mistakes) = call(addr, "GET", "/api/mistakes", None).await;
    assert_eq!(status, 200, "{mistakes}");
    assert!(mistakes.to_string().contains("冊子"), "{mistakes}");

    // «Tính là đúng» kèm lưu câu trả lời: sửa được một lần.
    let (status, fixed) = call(
        addr,
        "POST",
        &format!("/api/logs/{log_id}/override"),
        Some(r#"{"save_answer":true}"#),
    )
    .await;
    assert_eq!(status, 200, "{fixed}");
    assert_eq!(fixed["saved_answer"], true);
    assert_eq!(fixed["rating"], "good");
    let (status, again) = call(
        addr,
        "POST",
        &format!("/api/logs/{log_id}/override"),
        Some(r#"{"save_answer":false}"#),
    )
    .await;
    assert_eq!(status, 409, "{again}");
    assert_eq!(again["code"], "already_overridden");

    // Câu trả lời đã lưu giờ được chấm đúng; lượt gốc vẫn còn trong nhật ký (thêm lượt mới).
    let shown_at = db::ts(chrono::Utc::now() - chrono::Duration::seconds(2));
    let body = format!(
        r#"{{"exercise_type":"cloze","exercise_id":{ex_id},"typed":"冊子","response_ms":2000,"shown_at":"{shown_at}"}}"#
    );
    let (status, out) = call(
        addr,
        "POST",
        &format!("/api/cards/{card_id}/answer"),
        Some(&body),
    )
    .await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out["correct"], true);
    assert_eq!(memory::log_count(&shared.lock().unwrap()).unwrap(), 2);
}

/// 51#4: lượt ôn đã tải thẻ mới của một mẫu; AI thêm mẫu cần biết trước (chưa vững) trong lúc sếp
/// đang làm các thẻ đầu. Trả lời thẻ đã tải của mẫu đó: máy chủ từ chối (409), không ghi nhật ký.
#[tokio::test]
async fn answering_a_loaded_pattern_whose_prerequisite_arrived_later_is_refused() {
    let (addr, shared, _) = start().await;
    let (base, next) = {
        let conn = shared.lock().unwrap();
        let base = common::pattern(&conn, "〜です", 5, 1);
        let next = common::pattern(&conn, "〜でした", 5, 2);
        let at = chrono::Utc::now();
        let day = lingora::planner::local_day(at);
        let g = lingora::profile::goal::NewGoal {
            kind: lingora::profile::goal::GOAL_GENERAL.into(),
            target_level: None,
            self_level: None,
            exam_date: None,
            minutes_per_day: 20,
            skipped_skills: vec![
                lingora::profile::goal::SKILL_VOCABULARY.into(),
                lingora::profile::goal::SKILL_KANJI.into(),
            ],
        };
        lingora::planner::roadmap::change_goal(&conn, &g, "Tập trung ngữ pháp", at, day)
            .unwrap()
            .unwrap();
        lingora::planner::roadmap::finalize(&conn, at, day)
            .unwrap()
            .unwrap();
        (base, next)
    };
    let (status, queue) = call(addr, "GET", "/api/review/queue", None).await;
    assert_eq!(status, 200, "{queue}");
    let card_of = |item: i64| {
        queue["cards"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["item_id"].as_i64() == Some(item))
            .and_then(|c| c["card_id"].as_i64())
    };
    assert!(card_of(base).is_some(), "{queue}");
    let next_card = card_of(next).expect("mẫu sau có trong lượt đã tải");
    // Sếp xác nhận «cần biết trước» (liên kết AI đề xuất không chặn).
    content::grammar::add_manual_link(
        &shared.lock().unwrap(),
        next,
        base,
        content::LINK_PREREQUISITE,
        &db::ts(chrono::Utc::now()),
    )
    .unwrap()
    .unwrap();
    let before = memory::log_count(&shared.lock().unwrap()).unwrap();
    let shown_at = db::ts(chrono::Utc::now() - chrono::Duration::seconds(3));
    let body = format!(r#"{{"rating":"good","response_ms":3000,"shown_at":"{shown_at}"}}"#);
    let (status, out) = call(
        addr,
        "POST",
        &format!("/api/cards/{next_card}/answer"),
        Some(&body),
    )
    .await;
    assert_eq!(status, 409, "{out}");
    assert_eq!(out["code"], "item_held");
    assert_eq!(memory::log_count(&shared.lock().unwrap()).unwrap(), before);
}

/// Mục #40: đọc và lưu cài đặt model/effort; giá trị lạ bị 400; lọc hàng đợi theo trạng thái;
/// chưa nối codex-server thì `/api/ai/health` báo chưa cấu hình (không gọi AI).
#[tokio::test]
async fn ai_settings_round_trip_and_reject_unknown_values() {
    let (addr, _shared, _word) = start().await;

    let (status, out) = call(addr, "GET", "/api/ai/settings", None).await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out["settings"]["model"], "gpt-6-luna");
    assert_eq!(out["settings"]["reasoning"], "low");
    assert_eq!(out["kinds"].as_array().unwrap().len(), 26);
    assert!(out["models"]
        .as_array()
        .unwrap()
        .contains(&Value::from("gpt-6-luna")));

    let body = r#"{"model":"gpt-6-sol","reasoning":"medium",
        "overrides":[{"kind":"reading_passage","reasoning":"high"}]}"#;
    let (status, out) = call(addr, "PUT", "/api/ai/settings", Some(body)).await;
    assert_eq!(status, 200, "{out}");
    let (_, out) = call(addr, "GET", "/api/ai/settings", None).await;
    assert_eq!(out["settings"]["model"], "gpt-6-sol");
    assert_eq!(out["settings"]["overrides"][0]["kind"], "reading_passage");
    assert_eq!(out["settings"]["overrides"][0]["reasoning"], "high");

    for bad in [
        r#"{"model":"gpt-6-luna","reasoning":"ultra"}"#,
        r#"{"model":"khong-co","reasoning":"low"}"#,
        r#"{"model":"gpt-6-luna","reasoning":"low","overrides":[{"kind":"nope","reasoning":"high"}]}"#,
    ] {
        let (status, out) = call(addr, "PUT", "/api/ai/settings", Some(bad)).await;
        assert_eq!(status, 400, "{bad}: {out}");
    }
    // Lưu hỏng thì cài đặt cũ giữ nguyên.
    let (_, out) = call(addr, "GET", "/api/ai/settings", None).await;
    assert_eq!(out["settings"]["model"], "gpt-6-sol");

    let (status, out) = call(addr, "GET", "/api/ai/health", None).await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out["configured"], false);
    assert_eq!(out["ok"], false);

    let (status, out) = call(addr, "GET", "/api/ai/jobs?status=failed&limit=5", None).await;
    assert_eq!(status, 200, "{out}");
    assert!(out["recent"].as_array().unwrap().is_empty());
    let (status, _) = call(addr, "GET", "/api/ai/jobs?status=xyz", None).await;
    assert_eq!(status, 400);
}

/// Đã nối codex-server (bản giả): `/api/ai/health` hỏi `/health` của client, trả số request.
#[tokio::test]
async fn ai_health_reports_connected_client() {
    let conn = db::open_in_memory().unwrap();
    let client: Arc<dyn lingora::ai::client::AiClient> =
        Arc::new(lingora::ai::client::ScriptedAi::failing());
    let state = http::AppState::new(conn).with_ai(lingora::ai::AiHandle::with_client(client));
    let app = http::router(state, None);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let (status, out) = call(addr, "GET", "/api/ai/health", None).await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(out["configured"], true);
    assert_eq!(out["ok"], true);
    assert_eq!(out["queued_requests"], 0);
    let (_, jobs) = call(addr, "GET", "/api/ai/jobs", None).await;
    assert_eq!(jobs["enabled"], true);
}

/// Thẻ «nhìn nghĩa nhớ từ» xen kẽ thẻ lật với «điền từ vào câu» dựng từ câu ví dụ đã lưu: đề kèm bản dịch,
/// nhận chữ viết và cách đọc đúng dạng trong câu; từ có từ khác cùng nghĩa thì vẫn lật thẻ.
#[tokio::test]
async fn recall_cards_alternate_with_filling_the_word_in_a_saved_sentence() {
    use lingora::content::{self, sentence};
    let (addr, shared, _) = start_seeded().await;
    let (au, kochira) = {
        let mut c = shared.lock().unwrap();
        let t = chrono::Utc::now() - chrono::Duration::days(3);
        let now = t.to_rfc3339();
        let mut make = |w: &str, r: &str, vi: &str, ja: &str, surface: &str, tr: &str| {
            let id = common::word(&c, w, r, 5, 30, "x");
            let vi = serde_json::to_string(&[vi]).unwrap();
            content::set_ai_field(&c, id, content::FIELD_MEANINGS_VI, &vi, &now).unwrap();
            let s = sentence::save_plain_example(&c, id, 0, ja, None, tr, &now).unwrap();
            let tokens = json!([{"surface": surface, "base": w, "reading": r, "content": true,
                                 "item_id": id}]);
            content::set_ai_field(&c, s, sentence::FIELD_TOKENS, &tokens.to_string(), &now)
                .unwrap();
            lingora::profile::start_learning(&c, id, t).unwrap();
            let card = memory::ensure_card(&c, id, memory::Skill::Recall, t).unwrap();
            let ans = memory::Answer {
                grade: memory::Grade::Good,
                shown_at: t,
                response_ms: 3000,
                exercise_type: "flip".into(),
                session_id: None,
            };
            memory::answer(&mut c, card, &ans, t).unwrap().unwrap();
            card
        };
        let au = make(
            "会う",
            "あう",
            "gặp gỡ",
            "友だちに会います。",
            "会い",
            "Tôi gặp bạn.",
        );
        let kochira = make(
            "こちら",
            "こちら",
            "phía bên này",
            "こちらは駅です。",
            "こちら",
            "Bên này là nhà ga.",
        );
        let kocchi = common::word(&c, "こっち", "こっち", 5, 31, "here");
        let vi = r#"["đây", "phía bên này"]"#;
        content::set_ai_field(&c, kocchi, content::FIELD_MEANINGS_VI, vi, &now).unwrap();
        (au, kochira)
    };
    let (_, queue) = call(addr, "GET", "/api/review/queue", None).await;
    let card = |id: i64| {
        queue["cards"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["card_id"] == id)
            .unwrap_or_else(|| panic!("không có thẻ {id}: {queue}"))
            .clone()
    };
    let ex = card(au)["exercise"].clone();
    assert_eq!(ex["type"], "cloze", "{ex}");
    assert_eq!(ex["data"]["stem"], "友だちに＿＿ます。");
    assert_eq!(ex["translation_vi"], "Tôi gặp bạn.");
    assert!(ex.get("exercise_id").is_none());
    assert_eq!(
        card(kochira)["exercise"]["type"],
        "flip",
        "có từ cùng nghĩa"
    );

    let shown = chrono::Utc::now().to_rfc3339();
    let body = |typed: &str| {
        json!({"exercise_type": "cloze", "typed": typed, "shown_at": shown, "response_ms": 4000})
            .to_string()
    };
    let path = format!("/api/cards/{au}/answer");
    // Dạng từ điển ghép vào câu thành «あうます»: nhắc gõ lại, lượt chưa được ghi.
    for typed in ["あう", "会います"] {
        let (s, v) = call(addr, "POST", &path, Some(&body(typed))).await;
        assert_eq!((s, &v["code"]), (422, &json!("wrong_form")), "{typed}: {v}");
    }
    let (s, v) = call(addr, "POST", &path, Some(&body("あい"))).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["correct"], true);
    assert_eq!(v["expected"], "会い (あい), từ 会う");
    // Lượt sau là thẻ lật, nhưng thẻ tải từ trước vẫn chấm được theo chính từ đó.
    let (s, v) = call(addr, "POST", &path, Some(&body("買い"))).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["correct"], false);
    assert!(v["mistake_id"].is_number());
    let (s, v) = call(addr, "POST", &path, Some(&body("会い"))).await;
    assert_eq!((s, &v["correct"]), (200, &json!(true)), "{v}");
}
