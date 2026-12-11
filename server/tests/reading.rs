//! Mốc 4 · Đọc hiểu: bài «từ mục đã học» (AI viết, kiểm độ dài và mục có mặt) và bài «trích tài
//! liệu» (app trích nguyên văn, AI chỉ ra câu hỏi), giữ sẵn một bài chưa làm, chấm ngay, lượt làm
//! chỉ thêm không sửa, không tạo thẻ ôn (G4), hồ sơ kỹ năng «Đọc hiểu»; route HTTP chạy được khi
//! AI tắt.

mod common;

use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex};

use chrono::Duration;
use common::{seed, t0};
use lingora::ai::client::ScriptedAi;
use lingora::ai::{self, RunOutcome};
use lingora::assessment::reading::{self as reading_assessment, Answer};
use lingora::content::document::{self, NewDocument};
use lingora::content::reading as reading_content;
use lingora::planner::document::{ensure_reading_ready, unattempted_passages};
use lingora::{db, http, profile};
use rusqlite::Connection;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn long_text() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/documents/long.txt"),
    )
    .unwrap()
}

fn add_document(conn: &Connection, text: &str) -> i64 {
    document::create(
        conn,
        &NewDocument {
            title: Some("Tài liệu dài"),
            source_kind: document::SOURCE_PASTE,
            file_name: None,
            text,
        },
        &db::ts(t0()),
    )
    .unwrap()
    .unwrap()
    .id
}

fn questions() -> Value {
    json!([
        {"type": "choice", "stem": "学生は毎日何をしますか。", "hint_vi": "Học sinh làm gì mỗi ngày?",
         "correct": "本を読みます", "distractors": ["寝ます", "走ります", "食べます"]},
        {"type": "choice", "stem": "この文はいくつありますか。", "hint_vi": "Có bao nhiêu câu?",
         "correct": "たくさん", "distractors": ["ひとつ", "ない", "ふたつ"]}
    ])
}

/// Tách đoạn văn thành câu theo «。» cho khuôn v2 (bản dịch giả).
fn sentences(text: &str) -> Vec<Value> {
    text.split_inclusive('。')
        .filter(|s| !s.trim().is_empty())
        .map(|ja| json!({ "ja": ja.trim(), "vi": "câu" }))
        .collect()
}

/// Bài trích tài liệu: AI chép nguyên văn từng câu của đoạn trích (đọc từ lời nhắc).
fn document_reply(prompt: &str) -> String {
    let excerpt = prompt
        .split_once("<<<\n")
        .and_then(|(_, rest)| rest.split_once("\n>>>"))
        .map(|(e, _)| e)
        .expect("lời nhắc có đoạn trích");
    json!({
        "title": "毎日の文",
        "translation_vi": "Hôm nay là câu thứ mấy. Học sinh đọc sách mỗi ngày.",
        "sentences": sentences(excerpt),
        "questions": questions(),
        "evidence": [0, 1]
    })
    .to_string()
}

fn learned_passage() -> String {
    "学生と先生は本を読みます。".repeat(12)
}

fn learned_reply(passage: &str) -> String {
    json!({
        "title": "学生と先生",
        "passage": passage,
        "translation_vi": "Học sinh và thầy giáo đọc sách.",
        "sentences": sentences(passage),
        "questions": questions(),
        "evidence": [0, 1]
    })
    .to_string()
}

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn nothing_to_read_without_learned_items_or_documents() {
    let conn = db::open_in_memory().unwrap();
    let prep = ensure_reading_ready(&conn, t0()).unwrap();
    assert!(prep.no_material);
    assert!(!prep.pending);
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM ai_job"), 0);
}

#[tokio::test]
async fn document_passage_is_a_verbatim_excerpt_and_answers_are_append_only() {
    let conn = db::open_in_memory().unwrap();
    let doc = add_document(&conn, &long_text());
    let prep = ensure_reading_ready(&conn, t0()).unwrap();
    assert!(prep.pending && prep.ready.is_none());
    // Gọi lại khi việc còn chờ: không xếp thêm.
    ensure_reading_ready(&conn, t0()).unwrap();
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM ai_job"), 1);

    let db = Arc::new(Mutex::new(conn));
    // AI trả cả đoạn văn cho bài trích tài liệu: sai luật, không lưu.
    let bad = ScriptedAi::new(|_| Ok(learned_reply(&learned_passage())));
    let out = ai::run_once(&db, &bad, t0()).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Failed { .. }), "{out:?}");
    assert_eq!(
        count(&db.lock().unwrap(), "SELECT COUNT(*) FROM reading_passage"),
        0
    );

    let good = ScriptedAi::new(|req| Ok(document_reply(&req.prompt)));
    let later = t0() + Duration::hours(1);
    let out = ai::run_once(&db, &good, later).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");

    let mut c = db.lock().unwrap();
    let ids = unattempted_passages(&c).unwrap();
    assert_eq!(ids.len(), 1);
    let p = reading_content::passage(&c, ids[0]).unwrap().unwrap();
    assert_eq!(p.source, reading_content::SOURCE_DOCUMENT);
    assert_eq!(p.document_id, Some(doc));
    let body = document::body(&c, doc).unwrap().unwrap();
    assert!(
        body.contains(&p.body),
        "đoạn trích phải nguyên văn: {:?}",
        p.body
    );
    let n = p.body.chars().count();
    assert!(
        (reading_content::MIN_PASSAGE_CHARS..=reading_content::MAX_PASSAGE_CHARS).contains(&n),
        "{n}"
    );
    assert_eq!(ensure_reading_ready(&c, later).unwrap().ready, Some(p.id));

    // Phương án hiện ra không lộ đáp án nằm ở vị trí cố định nào đó: đủ 4 phương án, có đáp án.
    let qs = reading_content::questions(&c, p.id).unwrap();
    let public = reading_content::public_questions(&qs);
    assert_eq!(public.len(), 2);
    assert!(public.iter().all(|q| q.options.len() == 4));
    assert!(public[0].options.contains(&"本を読みます".to_string()));

    let cards_before = count(&c, "SELECT COUNT(*) FROM review_card");
    // Thiếu câu: lỗi của giao diện, không ghi gì.
    let tx = c.transaction().unwrap();
    let missing = reading_assessment::submit(
        &tx,
        p.id,
        &[Answer {
            question_id: qs[0].id,
            choice: "本を読みます".into(),
            response_ms: 10,
        }],
        later,
        later,
        later.date_naive(),
    )
    .unwrap()
    .unwrap();
    assert!(missing.is_err());
    tx.commit().unwrap();
    assert_eq!(count(&c, "SELECT COUNT(*) FROM reading_attempt"), 0);

    let answered = later + Duration::seconds(40);
    let result = reading_assessment::submit(
        &c,
        p.id,
        &[
            Answer {
                question_id: qs[0].id,
                choice: "本を読みます".into(),
                response_ms: 15_000,
            },
            Answer {
                question_id: qs[1].id,
                choice: "ひとつ".into(),
                response_ms: 30_000,
            },
        ],
        later,
        answered,
        answered.date_naive(),
    )
    .unwrap()
    .unwrap()
    .unwrap();
    assert_eq!((result.correct, result.total), (1, 2));
    assert!(result.answers[0].correct);
    assert!(!result.answers[1].correct);
    assert_eq!(result.answers[1].expected, "たくさん");
    let ms: i64 = c
        .query_row("SELECT response_ms FROM reading_attempt", [], |r| r.get(0))
        .unwrap();
    assert_eq!(ms, 40_000);

    // G4: đọc hiểu không tạo thẻ ôn.
    assert_eq!(count(&c, "SELECT COUNT(*) FROM review_card"), cards_before);
    // Lượt làm chỉ thêm, không sửa hay xoá.
    assert!(c
        .execute("UPDATE reading_attempt SET correct = 2", [])
        .is_err());
    assert!(c.execute("DELETE FROM reading_answer", []).is_err());

    // Hồ sơ «Đọc hiểu».
    let skills = profile::skills(&c, answered + Duration::days(1)).unwrap();
    assert_eq!(skills.reading.attempts, 1);
    assert!(skills.reading.last_at.is_some());
    let week = skills.reading.recent.iter().find(|r| r.days == 7).unwrap();
    assert_eq!((week.correct, week.total, week.percent), (1, 2, Some(50)));
    let later_skills = profile::skills(&c, answered + Duration::days(10)).unwrap();
    let week = later_skills
        .reading
        .recent
        .iter()
        .find(|r| r.days == 7)
        .unwrap();
    assert_eq!((week.attempts, week.percent), (0, None));
    let month = later_skills
        .reading
        .recent
        .iter()
        .find(|r| r.days == 30)
        .unwrap();
    assert_eq!(month.attempts, 1);

    // Bài đã làm: lần sau xếp việc soạn bài mới (đoạn trích kế tiếp).
    let prep = ensure_reading_ready(&c, answered).unwrap();
    assert!(prep.ready.is_none() && prep.pending);
}

#[test]
fn review_queue_prepares_a_learned_passage_without_documents() {
    // Sếp chỉ học từ trong luồng ôn, chưa nhập tài liệu: bài đọc được xếp ngay khi hàng ôn tạo đủ
    // mục đang học, không đợi sếp mở «Đọc hiểu».
    let mut conn = db::open_in_memory().unwrap();
    seed(&conn);
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM ai_job WHERE kind = 'reading_passage'"
        ),
        0
    );
    lingora::planner::review_queue(&mut conn, t0(), t0().date_naive(), 50).unwrap();
    assert!(
        profile::learning_items(&conn).unwrap().len() >= 3,
        "điều kiện của test"
    );
    let mode: String = conn
        .query_row(
            "SELECT json_extract(input, '$.mode') FROM ai_job
             WHERE kind = 'reading_passage' AND status = 'pending'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(mode, "learned");
}

#[test]
fn scheduling_a_lesson_prepares_a_learned_passage() {
    // Sếp học từ qua «Bài học» rồi bấm «Thêm vào lịch ôn»: bài đọc được xếp ngay, không đợi sếp
    // mở «Đọc hiểu» hay «Ôn tập».
    let mut conn = db::open_in_memory().unwrap();
    seed(&conn);
    let id =
        lingora::planner::create_lesson(&mut conn, &lingora::planner::LessonBasis::Level(5), t0())
            .unwrap()
            .unwrap();
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM ai_job WHERE kind = 'reading_passage'"
        ),
        0
    );
    lingora::planner::schedule_lesson(&mut conn, id, t0(), t0().date_naive())
        .unwrap()
        .unwrap();
    assert!(
        profile::learning_items(&conn).unwrap().len() >= 3,
        "điều kiện của test"
    );
    let mode: String = conn
        .query_row(
            "SELECT json_extract(input, '$.mode') FROM ai_job
             WHERE kind = 'reading_passage' AND status = 'pending'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(mode, "learned");
}

#[tokio::test]
async fn learned_passage_must_use_the_items_and_sources_alternate() {
    let conn = db::open_in_memory().unwrap();
    let s = seed(&conn);
    for id in [s.gakusei, s.sensei, s.hon] {
        profile::start_learning(&conn, id, t0()).unwrap();
    }
    add_document(&conn, &long_text());
    // Chưa có bài nào: bắt đầu bằng bài «từ mục đã học».
    ensure_reading_ready(&conn, t0()).unwrap();
    let input: String = conn
        .query_row(
            "SELECT input FROM ai_job WHERE kind = 'reading_passage'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let input: Value = serde_json::from_str(&input).unwrap();
    assert_eq!(input["mode"], "learned");
    assert_eq!(input["items"].as_array().unwrap().len(), 3);

    let db = Arc::new(Mutex::new(conn));
    // Đoạn ngắn quá: lỗi khuôn.
    let short = ScriptedAi::new(|_| Ok(learned_reply("学生と先生は本を読みます。")));
    let out = ai::run_once(&db, &short, t0()).await.unwrap().unwrap();
    let RunOutcome::Failed { error, .. } = out else {
        panic!("phải lỗi: {out:?}");
    };
    assert!(error.contains("ký tự"), "{error}");

    let passage = learned_passage();
    let good = ScriptedAi::new(move |_| Ok(learned_reply(&passage)));
    let later = t0() + Duration::hours(1);
    let out = ai::run_once(&db, &good, later).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");

    let c = db.lock().unwrap();
    let id = unattempted_passages(&c).unwrap()[0];
    let p = reading_content::passage(&c, id).unwrap().unwrap();
    assert_eq!(p.source, reading_content::SOURCE_LEARNED);
    let mut used = p.item_ids.clone();
    used.sort_unstable();
    let mut want = vec![s.gakusei, s.sensei, s.hon];
    want.sort_unstable();
    assert_eq!(used, want);

    // Làm xong bài «từ mục đã học» thì bài sau là «trích tài liệu».
    let qs = reading_content::questions(&c, id).unwrap();
    let answers: Vec<Answer> = qs
        .iter()
        .map(|q| Answer {
            question_id: q.id,
            choice: q.choice.correct.clone(),
            response_ms: 1,
        })
        .collect();
    reading_assessment::submit(&c, id, &answers, later, later, later.date_naive())
        .unwrap()
        .unwrap()
        .unwrap();
    ensure_reading_ready(&c, later).unwrap();
    let mode: String = c
        .query_row(
            "SELECT json_extract(input, '$.mode') FROM ai_job
             WHERE kind = 'reading_passage' AND status = 'pending'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(mode, "document");
}

// ---------------------------------------------------------------------------------------------
// HTTP (AI tắt)

async fn start(conn: Connection) -> (SocketAddr, Arc<Mutex<Connection>>) {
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
async fn http_documents_and_reading_work_with_ai_off() {
    let (addr, shared) = start(db::open_in_memory().unwrap()).await;

    let (status, body) = call(addr, "GET", "/api/reading/next", None).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["status"], "no_material");
    assert_eq!(body["ai_enabled"], false);

    let too_long = json!({ "text": "あ".repeat(document::MAX_DOC_CHARS + 1) }).to_string();
    let (status, body) = call(addr, "POST", "/api/documents", Some(&too_long)).await;
    assert_eq!(status, 413, "{body}");
    assert_eq!(body["code"], "too_long");

    let doc = json!({ "title": "Thư", "text": long_text(), "source_kind": "paste" }).to_string();
    let (status, body) = call(addr, "POST", "/api/documents", Some(&doc)).await;
    assert_eq!(status, 200, "{body}");
    let id = body["id"].as_i64().unwrap();
    assert!(body["queued"].as_u64().unwrap() >= 2);

    let (status, page) = call(addr, "GET", &format!("/api/documents/{id}"), None).await;
    assert_eq!(status, 200, "{page}");
    assert_eq!(page["title"], "Thư");
    assert_eq!(page["progress"]["done"], 0);
    assert!(page["progress"]["pending"].as_u64().unwrap() >= 2);
    assert!(page["candidates"].as_array().unwrap().is_empty());
    assert_eq!(
        page["enriching"], 0,
        "chưa nối mục nào: không có việc soạn theo tài liệu"
    );

    // Việc soạn bài đọc được xếp ngay khi lưu tài liệu, chưa cần mở «Đọc hiểu».
    fn reading_jobs(c: &Connection) -> i64 {
        count(
            c,
            "SELECT COUNT(*) FROM ai_job WHERE kind = 'reading_passage' AND status = 'pending'",
        )
    }
    assert_eq!(reading_jobs(&shared.lock().unwrap()), 1);

    // AI tắt: tài liệu đã lưu; mở «Đọc hiểu» lần đầu báo «đang chờ», không xếp thêm việc.
    let (status, body) = call(addr, "GET", "/api/reading/next", None).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["status"], "pending");
    assert_eq!(reading_jobs(&shared.lock().unwrap()), 1);

    // Bài đã soạn trước vẫn làm được khi AI tắt.
    let passage_id = {
        let c = shared.lock().unwrap();
        use lingora::content::exercise::{ChoicePayload, Payload};
        let qs: Vec<ChoicePayload> = serde_json::from_value::<Vec<Payload>>(questions())
            .unwrap()
            .into_iter()
            .map(|p| match p {
                Payload::Choice(c) => c,
                other => panic!("{other:?}"),
            })
            .collect();
        reading_content::insert_passage(
            &c,
            &reading_content::NewPassage {
                source: reading_content::SOURCE_DOCUMENT,
                document_id: Some(id),
                title: "毎日の文",
                body: "学生は毎日本を読みます。",
                translation_vi: Some("Học sinh đọc sách mỗi ngày."),
                item_ids: &[],
                input_key: "test:1",
                questions: &qs,
            },
            &db::ts(t0()),
        )
        .unwrap()
    };
    let (status, body) = call(addr, "GET", "/api/reading/next", None).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["status"], "ready");
    assert_eq!(body["passage"]["id"], passage_id);
    assert_eq!(body["passage"]["document"]["id"], id);
    let qs = body["passage"]["questions"].as_array().unwrap();
    assert!(
        qs.iter().all(|q| q.get("correct").is_none()),
        "không lộ đáp án"
    );
    let answers: Vec<Value> = qs
        .iter()
        .map(|q| json!({ "question_id": q["id"], "choice": q["options"][0], "response_ms": 500 }))
        .collect();
    let req = json!({ "answers": answers, "response_ms": 2000 }).to_string();
    let (status, body) = call(
        addr,
        "POST",
        &format!("/api/reading/{passage_id}/answer"),
        Some(&req),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["total"], 2);
    assert_eq!(body["translation_vi"], "Học sinh đọc sách mỗi ngày.");

    let (status, body) = call(addr, "GET", "/api/profile/skills", None).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["reading"]["attempts"], 1);

    // Thiếu câu trả lời: 400.
    let req = json!({ "answers": [], "response_ms": 10 }).to_string();
    let (status, _) = call(
        addr,
        "POST",
        &format!("/api/reading/{passage_id}/answer"),
        Some(&req),
    )
    .await;
    assert_eq!(status, 400);
}

#[tokio::test]
async fn http_pdf_without_extractor_reports_unsupported() {
    // Chương trình đọc PDF không có: báo 501, giao diện hướng dẫn dán chữ.
    std::env::set_var(lingora::content::pdf::ENV_BIN, "/khong/co/pdftotext");
    let (addr, _) = start(db::open_in_memory().unwrap()).await;
    let (status, body) = call(
        addr,
        "POST",
        "/api/documents/pdf?name=a.pdf",
        Some("%PDF-1.4 gia"),
    )
    .await;
    assert_eq!(status, 501, "{body}");
    assert_eq!(body["code"], "pdf_unsupported");
}

// ---------------------------------------------------------------------------------------------
// Reading Studio (Coach đợt 6): câu, tra từ trong kho, tô mục đã học, câu dẫn chứng sau khi nộp.

#[tokio::test]
async fn studio_passage_has_sentences_word_lookup_marks_and_evidence() {
    use lingora::content::exercise::{ChoicePayload, Payload};
    use lingora::content::reading::{Sentence, Word};
    use lingora::content::{self, ItemSpec, KIND_GRAMMAR, LANG_JA};
    use lingora::memory::{self, Skill};

    let conn = db::open_in_memory().unwrap();
    let s = seed(&conn);
    // 学生 đã có thẻ ôn (đã học); 先生 có nghĩa tiếng Việt đã soạn; 本 là mục bài này dùng.
    memory::create_card_if_missing(&conn, s.gakusei, Skill::Meaning, t0()).unwrap();
    content::set_ai_field(
        &conn,
        s.sensei,
        "meanings_vi",
        r#"["giáo viên"]"#,
        &db::ts(t0()),
    )
    .unwrap();
    let teiru = content::upsert_item(
        &conn,
        &ItemSpec {
            lang: LANG_JA,
            kind: KIND_GRAMMAR,
            key: "〜ています",
            jlpt_level: Some(5),
            is_common: true,
            sort_rank: Some(1),
            source_ref: None,
        },
        &db::ts(t0()),
    )
    .unwrap();
    memory::create_card_if_missing(&conn, teiru, Skill::Usage, t0()).unwrap();

    let qs: Vec<ChoicePayload> = serde_json::from_value::<Vec<Payload>>(questions())
        .unwrap()
        .into_iter()
        .map(|p| match p {
            Payload::Choice(c) => c,
            other => panic!("{other:?}"),
        })
        .collect();
    let body = "学生と先生は本を読んでいます。大学は大きいです。";
    let id = reading_content::insert_passage(
        &conn,
        &reading_content::NewPassage {
            source: reading_content::SOURCE_LEARNED,
            document_id: None,
            title: "学生と先生",
            body,
            translation_vi: Some("Học sinh và giáo viên đang đọc sách. Trường đại học thì lớn."),
            item_ids: &[s.hon],
            input_key: "test:studio",
            questions: &qs,
        },
        &db::ts(t0()),
    )
    .unwrap();
    let w = |surface: &str, base: &str, reading: &str| Word {
        surface: surface.into(),
        base: base.into(),
        reading: reading.into(),
    };
    let sentences = vec![
        Sentence {
            ja: "学生と先生は本を読んでいます。".into(),
            vi: "Học sinh và giáo viên đang đọc sách.".into(),
            words: vec![
                w("学生", "学生", "がくせい"),
                w("先生", "先生", "せんせい"),
                w("本", "本", "ほん"),
            ],
        },
        Sentence {
            ja: "大学は大きいです。".into(),
            vi: "Trường đại học thì lớn.".into(),
            words: vec![w("大学", "大学", "だいがく")],
        },
    ];
    reading_content::store_structure(&conn, id, &sentences, &[0, 1]).unwrap();
    // Gọi lại không ghi đè (cùng khoá việc là cùng nội dung).
    reading_content::store_structure(&conn, id, &[], &[1, 0]).unwrap();
    let card_count = |c: &Connection| count(c, "SELECT COUNT(*) FROM review_card");
    let cards_before = card_count(&conn);

    let (addr, shared) = start(conn).await;
    let (status, next) = call(addr, "GET", "/api/reading/next", None).await;
    assert_eq!(status, 200, "{next}");
    assert_eq!(next["passage"]["id"], id);
    let ss = next["passage"]["sentences"].as_array().unwrap();
    assert_eq!(ss.len(), 2);
    assert_eq!(ss[0]["vi"], "Học sinh và giáo viên đang đọc sách.");
    let words = ss[0]["words"].as_array().unwrap();
    assert_eq!(words[0]["surface"], "学生");
    assert_eq!(words[0]["item_id"], s.gakusei);
    assert_eq!(words[0]["mark"], "learned");
    assert_eq!(
        words[0]["meaning"], "student",
        "chưa có nghĩa Việt: nghĩa Anh của kho"
    );
    assert_eq!(words[0]["meaning_vi"], false);
    assert_eq!(words[1]["meaning"], "giáo viên");
    assert_eq!(words[1]["meaning_vi"], true);
    assert_eq!(words[1]["mark"], "");
    assert_eq!(words[2]["mark"], "focus", "mục bài này dùng");
    let daigaku = &ss[1]["words"][0];
    assert!(daigaku["item_id"].is_null() && daigaku["meaning"].is_null());
    let grammar = next["passage"]["grammar"].as_array().unwrap();
    assert_eq!(grammar.len(), 1, "{grammar:?}");
    assert_eq!(grammar[0]["core"], "でいます", "biến âm て → で");
    assert_eq!(grammar[0]["mark"], "learned");
    // Câu hỏi chưa lộ câu dẫn chứng lẫn đáp án.
    let qs = next["passage"]["questions"].as_array().unwrap();
    assert!(qs.iter().all(|q| q.get("evidence").is_none()));

    let answers: Vec<Value> = qs
        .iter()
        .map(|q| json!({ "question_id": q["id"], "choice": q["options"][0], "response_ms": 500 }))
        .collect();
    let req = json!({ "answers": answers, "response_ms": 2000 }).to_string();
    let (status, res) = call(
        addr,
        "POST",
        &format!("/api/reading/{id}/answer"),
        Some(&req),
    )
    .await;
    assert_eq!(status, 200, "{res}");
    let ev = res["evidence"].as_array().unwrap();
    assert_eq!(ev.len(), 2);
    assert_eq!(ev[0]["question_id"], qs[0]["id"]);
    assert_eq!(ev[0]["sentence"], 0);
    assert_eq!(ev[1]["sentence"], 1);
    // Tra từ và tô mục chỉ đọc: không tạo thẻ, không gọi AI.
    let c = shared.lock().unwrap();
    assert_eq!(card_count(&c), cards_before);
}

#[tokio::test]
async fn old_v1_passage_still_serves_without_studio_parts() {
    let conn = db::open_in_memory().unwrap();
    conn.execute(
        "INSERT INTO reading_passage (lang, source, title, body, input_key, schema_version, created_at)
         VALUES ('ja', 'learned', '古い', '古い文です。', 'old:1', 1, '2026-01-01T00:00:00Z')",
        [],
    )
    .unwrap();
    let pid = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO reading_question (passage_id, position, payload) VALUES (?1, 0, ?2)",
        rusqlite::params![
            pid,
            json!({"type": "choice", "stem": "何ですか。", "hint_vi": "Gì?", "correct": "文",
                   "distractors": ["本", "人", "木"]})
            .to_string()
        ],
    )
    .unwrap();
    let (addr, _) = start(conn).await;
    let (status, next) = call(addr, "GET", "/api/reading/next", None).await;
    assert_eq!(status, 200, "{next}");
    assert_eq!(next["passage"]["id"], pid);
    assert!(next["passage"]["sentences"].is_null());
    let qid = next["passage"]["questions"][0]["id"].clone();
    let req = json!({ "answers": [{"question_id": qid, "choice": "文", "response_ms": 10}],
                      "response_ms": 100 })
    .to_string();
    let (status, res) = call(
        addr,
        "POST",
        &format!("/api/reading/{pid}/answer"),
        Some(&req),
    )
    .await;
    assert_eq!(status, 200, "{res}");
    assert_eq!(res["correct"], 1);
    assert_eq!(res["evidence"], json!([]));
}
