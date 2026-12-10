//! Dịch nhanh danh sách ngữ pháp (`grammar_gloss`): xếp việc theo cấp và theo lô, không xếp trùng,
//! kết quả sai khuôn không lưu gì, không ghi đè nghĩa sếp sửa tay, danh sách trả `meaning_vi` và
//! `label_vi`, soạn trước cho mẫu sắp đề xuất, và hai route.

mod common;

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use common::{noon, now_s, pattern, t0};
use lingora::ai::client::{AiRequest, ScriptedAi};
use lingora::ai::gloss::{self, BATCH, MAX_JOBS_PER_REQUEST};
use lingora::ai::schema::{KIND_GRAMMAR_ENRICH, KIND_GRAMMAR_GLOSS};
use lingora::ai::{self, RunOutcome};
use lingora::content::grammar;
use lingora::planner::prefetch;
use lingora::{content, db, http};
use rusqlite::Connection;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn mem() -> Connection {
    db::open_in_memory().unwrap()
}

/// Mẫu có nghĩa tiếng Anh (như dữ liệu OpenJLPT).
fn pat(conn: &Connection, key: &str, level: i64, rank: i64) -> i64 {
    let id = pattern(conn, key, level, rank);
    content::set_source_field(conn, id, "meaning_en", "because", "test", &now_s()).unwrap();
    id
}

/// `n` mẫu của một cấp; mẫu thứ 0 có ghi chú tiếng Anh trong ngoặc.
fn level_of(conn: &Connection, level: i64, n: usize) -> Vec<i64> {
    (0..n)
        .map(|i| {
            let key = if i == 0 {
                format!("〜が{level}（subject）")
            } else {
                format!("〜ほげ{level}{i}")
            };
            pat(conn, &key, level, i as i64 + 1)
        })
        .collect()
}

fn gloss_jobs(conn: &Connection) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM ai_job WHERE kind = 'grammar_gloss'",
        [],
        |r| r.get(0),
    )
    .unwrap()
}

/// Câu trả lời đúng khuôn: đọc các id trong lời nhắc.
fn good_reply(req: &AiRequest) -> anyhow::Result<String> {
    let mut items = Vec::new();
    for line in req.prompt.lines() {
        let Some(rest) = line.strip_prefix("- id ") else {
            continue;
        };
        let id: i64 = rest.split(':').next().unwrap().parse().unwrap();
        let has_label = !line.ends_with("(không có)");
        items.push(json!({
            "id": id,
            "meaning_vi": format!("nghĩa {id}"),
            "label_vi": if has_label { json!("chủ ngữ") } else { Value::Null },
        }));
    }
    Ok(json!({ "glosses": items }).to_string())
}

#[test]
fn label_is_only_an_english_note_at_the_end_of_the_key() {
    assert_eq!(
        grammar::label_of("〜が（subject）").as_deref(),
        Some("subject")
    );
    assert_eq!(
        grammar::label_of("〜に(place of existence)").as_deref(),
        Some("place of existence")
    );
    assert_eq!(grammar::label_of("〜場合（は）"), None);
    assert_eq!(grammar::label_of("〜(よ)うと思う"), None);
    assert_eq!(grammar::label_of("〜から"), None);
    assert_eq!(grammar::label_of("（subject）"), None);
}

#[test]
fn enqueue_by_level_batches_dedupes_and_reports_counts() {
    let conn = mem();
    level_of(&conn, 5, BATCH + 5);
    level_of(&conn, 4, 3);

    let r = gloss::enqueue_level(&conn, Some(5), noon(0)).unwrap();
    assert_eq!((r.queued, r.already, r.total, r.remaining), (30, 0, 30, 0));
    assert_eq!(gloss_jobs(&conn), 2, "25 + 5 mẫu");
    // Bấm lại: không thêm việc, mẫu nằm trong việc đang mở.
    let r = gloss::enqueue_level(&conn, Some(5), noon(0)).unwrap();
    assert_eq!((r.queued, r.already), (0, 30));
    assert_eq!(gloss_jobs(&conn), 2);
    // «Tất cả»: chỉ phần N4 là mới.
    let r = gloss::enqueue_level(&conn, None, noon(0)).unwrap();
    assert_eq!((r.queued, r.already, r.total), (3, 30, 33));
    assert_eq!(gloss_jobs(&conn), 3);
    // Việc N4 chỉ chứa mẫu N4.
    let p = gloss::progress(&conn).unwrap();
    assert_eq!(p["all"]["in_flight"], 33);
    assert_eq!(p["all"]["translated"], 0);
    let n4 = p["levels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["level"] == 4)
        .unwrap();
    assert_eq!(
        (n4["total"].clone(), n4["pending"].clone()),
        (json!(3), json!(3))
    );
}

#[test]
fn one_request_is_capped_and_reports_the_rest() {
    let conn = mem();
    level_of(&conn, 3, MAX_JOBS_PER_REQUEST * BATCH + 7);
    let r = gloss::enqueue_level(&conn, Some(3), noon(0)).unwrap();
    assert_eq!(r.queued, MAX_JOBS_PER_REQUEST * BATCH);
    assert_eq!(r.remaining, 7);
    assert_eq!(gloss_jobs(&conn), MAX_JOBS_PER_REQUEST as i64);
}

#[test]
fn rows_without_english_meaning_have_nothing_to_translate() {
    let conn = mem();
    let id = pattern(&conn, "〜だけ", 5, 1); // không có meaning_en
    let rows = grammar::gloss_rows(&conn, Some(5)).unwrap();
    assert_eq!(rows.len(), 1);
    assert!(!rows[0].pending());
    let r = gloss::enqueue_level(&conn, Some(5), noon(0)).unwrap();
    assert_eq!((r.queued, r.total), (0, 1));
    assert_eq!(gloss_jobs(&conn), 0);
    let _ = id;
}

#[tokio::test]
async fn a_good_answer_fills_the_list_and_nothing_is_queued_again() {
    let db = Arc::new(Mutex::new(mem()));
    let ids = level_of(&db.lock().unwrap(), 5, 3);
    gloss::enqueue_level(&db.lock().unwrap(), Some(5), t0()).unwrap();

    let fake = ScriptedAi::new(good_reply);
    let out = ai::run_once(&db, &fake, t0()).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");

    let c = db.lock().unwrap();
    let rows = grammar::list(&c, Some(5)).unwrap();
    assert_eq!(rows.len(), 3);
    let first = rows.iter().find(|r| r.id == ids[0]).unwrap();
    assert_eq!(
        first.meaning_vi.as_deref(),
        Some(format!("nghĩa {}", ids[0]).as_str())
    );
    assert_eq!(first.label_en.as_deref(), Some("subject"));
    assert_eq!(first.label_vi.as_deref(), Some("chủ ngữ"));
    let second = rows.iter().find(|r| r.id == ids[1]).unwrap();
    assert!(second.label_en.is_none() && second.label_vi.is_none());
    // Trường ghi là origin ai, riêng khỏi meanings_vi.
    let (_, origin) = content::field_with_origin(&c, ids[0], "gloss_vi")
        .unwrap()
        .unwrap();
    assert_eq!(origin, "ai");
    assert!(content::field_with_origin(&c, ids[0], "meanings_vi")
        .unwrap()
        .is_none());

    let p = gloss::progress(&c).unwrap();
    assert_eq!(p["all"]["translated"], 3);
    assert_eq!(p["all"]["pending"], 0);
    let r = gloss::enqueue_level(&c, Some(5), noon(1)).unwrap();
    assert_eq!((r.queued, r.already, r.total), (0, 0, 3));
    assert_eq!(gloss_jobs(&c), 1);
}

#[tokio::test]
async fn a_bad_answer_stores_nothing_and_the_job_retries() {
    let db = Arc::new(Mutex::new(mem()));
    let ids = level_of(&db.lock().unwrap(), 5, 3);
    gloss::enqueue_level(&db.lock().unwrap(), Some(5), t0()).unwrap();

    // Thiếu một id.
    let fake = ScriptedAi::new(|req| {
        let ok: Value = serde_json::from_str(&good_reply(req)?)?;
        let mut items = ok["glosses"].as_array().unwrap().clone();
        items.pop();
        Ok(json!({ "glosses": items }).to_string())
    });
    let out = ai::run_once(&db, &fake, t0()).await.unwrap().unwrap();
    let RunOutcome::Failed {
        error, will_retry, ..
    } = out
    else {
        panic!("phải lỗi: {out:?}");
    };
    assert!(error.contains("thiếu"), "{error}");
    assert!(will_retry);
    let c = db.lock().unwrap();
    for id in &ids {
        assert!(content::field_with_origin(&c, *id, "gloss_vi")
            .unwrap()
            .is_none());
        assert!(content::field_with_origin(&c, *id, "label_vi")
            .unwrap()
            .is_none());
    }
    let p = gloss::progress(&c).unwrap();
    assert_eq!(p["all"]["translated"], 0);
    assert_eq!(
        p["all"]["in_flight"], 3,
        "việc chờ thử lại vẫn tính là đang dịch"
    );
}

#[test]
fn a_failed_job_is_put_back_when_translate_is_pressed_again() {
    let conn = mem();
    level_of(&conn, 5, 2);
    gloss::enqueue_level(&conn, Some(5), noon(0)).unwrap();
    conn.execute("UPDATE ai_job SET status = 'failed', error = 'x'", [])
        .unwrap();
    let p = gloss::progress(&conn).unwrap();
    assert_eq!(
        (p["all"]["in_flight"].clone(), p["all"]["failed"].clone()),
        (json!(0), json!(2))
    );
    let r = gloss::enqueue_level(&conn, Some(5), noon(1)).unwrap();
    assert_eq!(r.queued, 2);
    assert_eq!(gloss_jobs(&conn), 1, "cùng khoá, đặt lại về chờ");
    let status: String = conn
        .query_row("SELECT status FROM ai_job", [], |r| r.get(0))
        .unwrap();
    assert_eq!(status, "pending");
}

#[tokio::test]
async fn manual_and_enriched_meanings_are_never_overwritten() {
    let db = Arc::new(Mutex::new(mem()));
    let (manual, enriched, manual_label, plain) = {
        let c = db.lock().unwrap();
        let manual = pat(&c, "〜から", 5, 1);
        content::set_manual_field(&c, manual, "meanings_vi", r#"["vì (sếp sửa)"]"#, &now_s())
            .unwrap();
        let enriched = pat(&c, "〜ので", 5, 2);
        content::set_ai_field(&c, enriched, "meanings_vi", r#"["bởi vì", "do"]"#, &now_s())
            .unwrap();
        let manual_label = pat(&c, "〜は（topic）", 5, 3);
        content::set_manual_field(&c, manual_label, "label_vi", "chủ đề (sếp sửa)", &now_s())
            .unwrap();
        let plain = pat(&c, "〜も", 5, 4);
        (manual, enriched, manual_label, plain)
    };
    // Mẫu đã có nghĩa và không có ghi chú chưa dịch thì không cần dịch.
    {
        let c = db.lock().unwrap();
        let rows = grammar::gloss_rows(&c, Some(5)).unwrap();
        let pending: Vec<i64> = rows.iter().filter(|r| r.pending()).map(|r| r.id).collect();
        assert_eq!(pending, vec![manual_label, plain]);
        gloss::enqueue_level(&c, Some(5), t0()).unwrap();
    }
    // Việc chỉ chứa hai mẫu còn cần dịch.
    let fake = ScriptedAi::new(good_reply);
    ai::run_once(&db, &fake, t0()).await.unwrap().unwrap();

    let c = db.lock().unwrap();
    let (v, o) = content::field_with_origin(&c, manual_label, "label_vi")
        .unwrap()
        .unwrap();
    assert_eq!((v.as_str(), o.as_str()), ("chủ đề (sếp sửa)", "manual"));
    // Nghĩa ngắn của mẫu có label sếp sửa nhưng chưa có nghĩa thì được ghi.
    assert!(content::field_with_origin(&c, manual_label, "gloss_vi")
        .unwrap()
        .is_some());
    assert!(content::field_with_origin(&c, plain, "gloss_vi")
        .unwrap()
        .is_some());
    // Mẫu đã có meanings_vi: không ghi gloss_vi, danh sách dùng meanings_vi.
    for id in [manual, enriched] {
        assert!(content::field_with_origin(&c, id, "gloss_vi")
            .unwrap()
            .is_none());
    }
    let rows = grammar::list(&c, Some(5)).unwrap();
    let get = |id: i64| rows.iter().find(|r| r.id == id).unwrap().meaning_vi.clone();
    assert_eq!(get(manual).as_deref(), Some("vì (sếp sửa)"));
    assert_eq!(get(enriched).as_deref(), Some("bởi vì; do"));
    // Còn dữ liệu gốc không bị đụng.
    let (en, o) = content::field_with_origin(&c, manual, "meaning_en")
        .unwrap()
        .unwrap();
    assert_eq!((en.as_str(), o.as_str()), ("because", "source"));
}

#[test]
fn set_ai_field_semantics_hold_for_the_new_fields() {
    let conn = mem();
    let id = pat(&conn, "〜が（subject）", 5, 1);
    content::set_manual_field(&conn, id, "gloss_vi", "sếp viết", &now_s()).unwrap();
    assert!(!content::set_ai_field(&conn, id, "gloss_vi", "AI viết", &now_s()).unwrap());
    let (v, o) = content::field_with_origin(&conn, id, "gloss_vi")
        .unwrap()
        .unwrap();
    assert_eq!((v.as_str(), o.as_str()), ("sếp viết", "manual"));
}

#[test]
fn prefetch_queues_a_gloss_for_proposed_patterns_without_duplicates() {
    let conn = mem();
    let ids = level_of(&conn, 5, 3);
    // Mẫu 2 đã có nghĩa ngắn và không có ghi chú: không cần dịch.
    content::set_ai_field(&conn, ids[2], "gloss_vi", "đã có", &now_s()).unwrap();

    prefetch::enqueue_lookahead(&conn, &ids, noon(0)).unwrap();
    assert_eq!(gloss_jobs(&conn), 1);
    let input: String = conn
        .query_row(
            "SELECT input FROM ai_job WHERE kind = 'grammar_gloss'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let parsed: gloss::GlossInput = serde_json::from_str(&input).unwrap();
    let got: Vec<i64> = parsed.patterns.iter().map(|p| p.id).collect();
    assert_eq!(got, vec![ids[0], ids[1]]);
    // Gọi lại cả hai kiểu: không thêm việc.
    prefetch::enqueue_lookahead(&conn, &ids, noon(0)).unwrap();
    prefetch::enqueue_shown(&conn, &ids, noon(1)).unwrap();
    assert_eq!(gloss_jobs(&conn), 1);
    // Việc soạn kỹ vẫn được xếp riêng (dịch nhanh không làm soạn trước bỏ qua nó).
    assert_eq!(ai::open_jobs(&conn, KIND_GRAMMAR_ENRICH).unwrap(), 3);
    assert_eq!(ai::open_jobs(&conn, KIND_GRAMMAR_GLOSS).unwrap(), 1);
    // Không có mẫu nào cần dịch thì không xếp gì.
    let conn2 = mem();
    let word = common::kana_words(&conn2, 5, 2, 100);
    prefetch::enqueue_lookahead(&conn2, &word, noon(0)).unwrap();
    assert_eq!(gloss_jobs(&conn2), 0);
}

#[test]
fn translate_all_is_not_blocked_by_a_prefetch_batch_and_never_double_queues() {
    let conn = mem();
    let ids = level_of(&conn, 5, 4);
    prefetch::enqueue_lookahead(&conn, &ids[..2], noon(0)).unwrap();
    assert_eq!(gloss_jobs(&conn), 1);
    let r = gloss::enqueue_level(&conn, Some(5), noon(0)).unwrap();
    assert_eq!((r.queued, r.already, r.total), (2, 2, 4));
    assert_eq!(gloss_jobs(&conn), 2);
}

// ---------------------------------------------------------------------------------------------
// Route

async fn start() -> (SocketAddr, Arc<Mutex<Connection>>) {
    let conn = mem();
    level_of(&conn, 5, 3);
    level_of(&conn, 4, 2);
    let shared = Arc::new(Mutex::new(conn));
    let app = http::router(http::AppState::shared(shared.clone()), None);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (addr, shared)
}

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
        serde_json::from_str(payload).unwrap_or_else(|e| panic!("JSON hỏng: {e}: {payload}"))
    };
    (status, json)
}

#[tokio::test]
async fn list_reports_vietnamese_fields_and_translation_progress() {
    let (addr, shared) = start().await;
    let (status, list) = call(addr, "GET", "/api/grammar", None).await;
    assert_eq!(status, 200, "{list}");
    let first = &list["items"][0];
    assert_eq!(first["label_en"], "subject");
    assert!(first["meaning_vi"].is_null() && first["label_vi"].is_null());
    assert_eq!(list["translation"]["all"]["total"], 5);
    assert_eq!(list["translation"]["all"]["translated"], 0);
    assert_eq!(list["translation"]["all"]["pending"], 5);
    assert_eq!(list["translation"]["levels"].as_array().unwrap().len(), 2);

    // Có kết quả thì danh sách đổi sang tiếng Việt và số «đã dịch» tăng.
    {
        let c = shared.lock().unwrap();
        let id = first["id"].as_i64().unwrap();
        content::set_ai_field(&c, id, "gloss_vi", "trợ từ chủ ngữ", &now_s()).unwrap();
        content::set_ai_field(&c, id, "label_vi", "chủ ngữ", &now_s()).unwrap();
    }
    let (status, page) = call(addr, "GET", &format!("/api/grammar/{}", first["id"]), None).await;
    assert_eq!(status, 200, "{page}");
    assert_eq!(page["gloss_vi"]["value"], "trợ từ chủ ngữ");
    assert_eq!(page["gloss_vi"]["origin"], "ai");
    assert_eq!(page["label_vi"]["value"], "chủ ngữ");
    let (_, list) = call(addr, "GET", "/api/grammar?level=5", None).await;
    assert_eq!(list["items"][0]["meaning_vi"], "trợ từ chủ ngữ");
    assert_eq!(list["items"][0]["label_vi"], "chủ ngữ");
    assert_eq!(
        list["translation"]["all"]["translated"], 1,
        "đếm cả kho, không theo bộ lọc"
    );
    let n5 = list["translation"]["levels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["level"] == 5)
        .unwrap();
    assert_eq!(
        (n5["total"].clone(), n5["translated"].clone()),
        (json!(3), json!(1))
    );
}

#[tokio::test]
async fn translate_route_only_queues_and_validates_the_level() {
    let (addr, shared) = start().await;
    let (status, out) = call(
        addr,
        "POST",
        "/api/grammar/translate",
        Some(r#"{"level":5}"#),
    )
    .await;
    assert_eq!(status, 200, "{out}");
    assert_eq!(
        (
            out["queued"].clone(),
            out["already"].clone(),
            out["total"].clone()
        ),
        (json!(3), json!(0), json!(3))
    );
    assert_eq!(out["ai_enabled"], false);
    assert_eq!(out["translation"]["all"]["in_flight"], 3);
    assert_eq!(gloss_jobs(&shared.lock().unwrap()), 1);

    // Bấm lại cùng cấp: không thêm; «Tất cả» (level null) thêm phần còn lại.
    let (_, again) = call(
        addr,
        "POST",
        "/api/grammar/translate",
        Some(r#"{"level":5}"#),
    )
    .await;
    assert_eq!(
        (again["queued"].clone(), again["already"].clone()),
        (json!(0), json!(3))
    );
    let (_, all) = call(
        addr,
        "POST",
        "/api/grammar/translate",
        Some(r#"{"level":null}"#),
    )
    .await;
    assert_eq!(
        (
            all["queued"].clone(),
            all["already"].clone(),
            all["total"].clone()
        ),
        (json!(2), json!(3), json!(5))
    );
    assert_eq!(gloss_jobs(&shared.lock().unwrap()), 2);

    let (status, st) = call(addr, "GET", "/api/grammar/translate", None).await;
    assert_eq!(status, 200, "{st}");
    assert_eq!(st["all"]["in_flight"], 5);
    assert_eq!(st["open_jobs"], 2);

    let (status, bad) = call(
        addr,
        "POST",
        "/api/grammar/translate",
        Some(r#"{"level":9}"#),
    )
    .await;
    assert_eq!(status, 400, "{bad}");
    // Tuyến tĩnh không nuốt mất «/grammar/{id}».
    let id = {
        let c = shared.lock().unwrap();
        grammar::list(&c, None).unwrap()[0].id
    };
    let (status, page) = call(addr, "GET", &format!("/api/grammar/{id}"), None).await;
    assert_eq!(status, 200, "{page}");
}
