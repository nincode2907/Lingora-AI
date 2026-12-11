//! Coach đợt 6 · Quản trị AI: `/api/ai/stats` đếm soạn lại, thử lại và thời gian trung vị theo loại
//! việc, chỉ đọc bảng `ai_job`, chạy được khi AI tắt.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use chrono::Utc;
use lingora::ai::{self, schema};
use lingora::{db, http};
use rusqlite::Connection;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

async fn start(conn: Connection) -> SocketAddr {
    let shared = Arc::new(Mutex::new(conn));
    let app = http::router(http::AppState::shared(shared), None);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    addr
}

async fn get(addr: SocketAddr, path: &str) -> (u16, Value) {
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let request = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).await.unwrap();
    let text = String::from_utf8(buf).unwrap();
    let (head, payload) = text.split_once("\r\n\r\n").unwrap();
    let status: u16 = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, serde_json::from_str(payload).unwrap())
}

#[tokio::test]
async fn stats_count_regenerations_retries_and_median_without_calling_ai() {
    let conn = db::open_in_memory().unwrap();
    let now = Utc::now();
    let set = |id: i64, status: &str, total: i64, regen: i64, ms: Option<i64>| {
        conn.execute(
            "UPDATE ai_job SET status = ?2, total_attempts = ?3, regenerations = ?4,
                 duration_ms = ?5 WHERE id = ?1",
            rusqlite::params![id, status, total, regen, ms],
        )
        .unwrap();
    };
    let word = schema::KIND_WORD_ENRICH;
    let a = ai::enqueue(&conn, word, "item:1", &json!({}), now, false).unwrap();
    let b = ai::enqueue(&conn, word, "item:2", &json!({}), now, false).unwrap();
    let c = ai::enqueue(&conn, word, "item:3", &json!({}), now, false).unwrap();
    set(a, "done", 1, 0, Some(1200));
    set(b, "done", 4, 1, Some(3000)); // 1 lần soạn lại, 2 lần thử lại
    set(c, "failed", 3, 0, Some(10)); // việc lỗi: không vào trung vị
    let lesson = schema::KIND_GRAMMAR_LESSON;
    ai::enqueue(&conn, lesson, "item:9", &json!({}), now, false).unwrap();

    let addr = start(conn).await;
    let (status, body) = get(addr, "/api/ai/stats").await;
    assert_eq!(status, 200, "{body}");
    let kinds = body["kinds"].as_array().unwrap();
    let of = |k: &str| kinds.iter().find(|x| x["kind"] == k).unwrap().clone();
    let w = of(word);
    assert_eq!(w["total"], 3);
    assert_eq!(w["done"], 2);
    assert_eq!(w["failed"], 1);
    assert_eq!(w["calls"], 8);
    assert_eq!(w["regenerations"], 1);
    assert_eq!(
        w["retries"], 4,
        "8 lần gọi − 3 việc đã chạy − 1 lần soạn lại"
    );
    assert_eq!(w["median_ms"], 2100);
    let l = of(lesson);
    assert_eq!(l["open"], 1);
    assert_eq!(l["calls"], 0);
    assert!(l["median_ms"].is_null());
}
