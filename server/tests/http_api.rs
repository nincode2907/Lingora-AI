//! Gọi API thật qua TCP (không cần thư viện HTTP client): trả lời một thẻ thì có thêm một dòng
//! nhật ký và hạn ôn của thẻ đổi; bỏ từ thì từ không còn trong hàng đợi và thẻ cũ của từ đó không
//! chấm được nữa.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use lingora::content::{self, ItemSpec, KIND_WORD, LANG_JA};
use lingora::{db, http, memory};
use serde_json::Value;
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
