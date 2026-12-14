//! Grammar Studio (Coach đợt 5): migration 0015 đổi liên kết AI sang «nên học trước» và giữ bài tập
//! cũ; bài giảng có cấu trúc qua hàng đợi (lưu, gắn nhóm, liên kết liên quan, không ghi đè bản sửa
//! tay); Coach đổi cách dạy khi sai lặp; gắn nhóm theo lô; «Học ngay» và làm thử không tạo thẻ, không
//! ghi lượt ôn; ba dạng bài mới chấm đúng.

mod common;

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use common::{now_s, pattern, t0};
use lingora::ai::client::{AiRequest, ScriptedAi};
use lingora::ai::schema::{KIND_GRAMMAR_GROUP, KIND_GRAMMAR_LESSON};
use lingora::ai::{self, lesson_schema, RunOutcome};
use lingora::assessment::{self, Response};
use lingora::content::exercise::{
    self, ConjugationPayload, CorrectionPayload, Payload, SituationPayload, PURPOSE_PRACTICE,
};
use lingora::content::{self, grammar};
use lingora::{db, http};
use rusqlite::Connection;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn migration_0015_turns_ai_prerequisites_into_recommendations_and_keeps_exercises() {
    let mut conn = db::open_in_memory_unmigrated().unwrap();
    db::migrate_to(&mut conn, 14).unwrap();
    let a = pattern(&conn, "〜ので", 4, 1);
    let b = pattern(&conn, "〜から", 5, 1);
    let c = pattern(&conn, "〜ため", 3, 1);
    let ts = now_s();
    for (from, to, kind, origin) in [
        (a, b, "prerequisite", "ai"),
        (c, b, "prerequisite", "manual"),
        (a, c, "confusable", "ai"),
        (c, a, "confusable", "ai"),
    ] {
        conn.execute(
            "INSERT INTO link (from_id, to_id, kind, position, origin, created_at)
             VALUES (?1, ?2, ?3, NULL, ?4, ?5)",
            rusqlite::params![from, to, kind, origin, ts],
        )
        .unwrap();
    }
    conn.execute(
        "INSERT INTO link_dismissed (from_id, to_id, kind, created_at) VALUES (?1, ?2, 'prerequisite', ?3)",
        rusqlite::params![c, a, ts],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO exercise (item_id, kind, purpose, payload, origin, schema_version, created_at)
         VALUES (?1, 'choice', 'practice', '{\"type\":\"choice\"}', 'ai', 1, ?2)",
        rusqlite::params![a, ts],
    )
    .unwrap();
    let ex_id: i64 = conn.last_insert_rowid();

    db::migrate(&mut conn).unwrap();

    let kind_of = |from: i64, to: i64| -> Vec<(String, String)> {
        let mut st = conn
            .prepare(
                "SELECT kind, origin FROM link WHERE from_id = ?1 AND to_id = ?2 ORDER BY kind",
            )
            .unwrap();
        st.query_map([from, to], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    // AI đề xuất → chỉ «nên học trước»; sếp thêm → vẫn «cần biết trước».
    assert_eq!(
        kind_of(a, b),
        vec![("recommended_before".into(), "ai".into())]
    );
    assert_eq!(
        kind_of(c, b),
        vec![("prerequisite".into(), "manual".into())]
    );
    // «Dễ nhầm» AI nối từ lỗi thật → thêm «sếp từng nhầm», giữ «dễ nhầm».
    assert_eq!(
        kind_of(a, c),
        vec![
            ("confusable".into(), "ai".into()),
            ("personal_confusion".into(), "ai".into())
        ]
    );
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM link_dismissed WHERE kind = 'recommended_before'"
        ),
        1
    );
    // Bài tập cũ giữ nguyên id; bảng mới nhận dạng bài mới.
    assert_eq!(
        count(
            &conn,
            &format!("SELECT COUNT(*) FROM exercise WHERE id = {ex_id}")
        ),
        1
    );
    conn.execute(
        "INSERT INTO exercise (item_id, kind, purpose, payload, origin, schema_version, created_at)
         VALUES (?1, 'correction', 'practice', '{}', 'ai', 1, ?2)",
        rusqlite::params![a, ts],
    )
    .unwrap();
}

/// Bài giảng mẫu cho 〜わけにはいかない (Mẫu 14 trong docs/coach-mau.md), đọc id ứng viên trong
/// lời nhắc.
fn lesson_reply(item: i64, other: i64) -> String {
    json!({
        "skill": "nuance-contrast",
        "objective_vi": "Biết khi nào nói không thể làm vì hoàn cảnh",
        "groups": ["obligation_permission", "ability"],
        "blocks": [
            {"type": "core", "text_vi": "Không thể làm vì trách nhiệm, hoàn cảnh hoặc lẽ thường."},
            {"type": "examples", "items": [
                {"ja": "明日は会議があるので、休むわけにはいかない。", "vi": "Mai có họp nên không thể nghỉ."},
                {"ja": "約束したから、行かないわけにはいきません。", "vi": "Đã hứa nên không thể không đi."}
            ]},
            {"type": "comparison", "items": [
                {"pattern_id": item, "use_vi": "Hoàn cảnh khiến mình không thể làm"},
                {"pattern_id": other, "use_vi": "Không được phép làm"}
            ], "point_vi": "Lý do đến từ hoàn cảnh hay từ quy định"}
        ],
        "related_ids": [other]
    })
    .to_string()
}

#[tokio::test]
async fn a_structured_lesson_is_stored_with_groups_links_and_code_derived_methods() {
    let conn = db::open_in_memory().unwrap();
    let item = pattern(&conn, "〜わけにはいかない", 3, 10);
    let other = pattern(&conn, "〜てはいけない", 3, 11);
    assert!(ai::enqueue_grammar_lesson(&conn, item, t0(), false)
        .unwrap()
        .is_some());
    let db = Arc::new(Mutex::new(conn));
    let fake = ScriptedAi::new(move |req: &AiRequest| {
        assert_eq!(req.kind, KIND_GRAMMAR_LESSON);
        assert!(req.prompt.contains("sentence-anatomy") && req.prompt.contains("direction"));
        Ok(lesson_reply(item, other))
    });
    let out = ai::run_once(&db, &fake, t0()).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");

    let c = db.lock().unwrap();
    let (lesson, origin) = ai::stored_lesson(&c, item, content::FIELD_LESSON)
        .unwrap()
        .unwrap();
    assert_eq!(origin, "ai");
    assert_eq!(lesson.skill, "nuance-contrast");
    assert_eq!(
        lesson_schema::applied_method_ids(&lesson),
        vec!["worked-examples", "case-comparison"]
    );
    let row = grammar::list(&c, Some(3))
        .unwrap()
        .into_iter()
        .find(|r| r.id == item)
        .unwrap();
    assert!(row.has_lesson);
    assert_eq!(row.groups, vec!["obligation_permission", "ability"]);
    let related = grammar::linked(&c, item, content::LINK_RELATED).unwrap();
    assert_eq!(related.len(), 1);
    assert_eq!(related[0].id, other);
    // Liên kết liên quan không chặn lộ trình.
    assert!(!grammar::prerequisite_reaches(&c, item, other).unwrap());

    // Coach chỉ kể phương pháp bài giảng là «đã áp dụng» khi sếp đã học qua bài đó.
    let applied = |c: &Connection| -> Vec<String> {
        lingora::coach::methods::applied(c)
            .unwrap()
            .into_iter()
            .map(|a| a.method.id.clone())
            .collect()
    };
    assert!(!applied(&c).contains(&"worked-examples".to_string()));
    let ex = exercise::insert_exercise(
        &c,
        item,
        PURPOSE_PRACTICE,
        None,
        &Payload::Situation(SituationPayload {
            hint_vi: "Lý do từ đâu".into(),
            feedback_vi: String::new(),
            question_vi: "Tình huống nào hợp?".into(),
            correct: "Mai có họp quan trọng".into(),
            distractors: vec!["Biển cấm hút thuốc".into()],
        }),
        "ai",
        &now_s(),
    )
    .unwrap();
    assessment::practice::record(
        &c,
        item,
        ex,
        true,
        false,
        "Mai có họp quan trọng",
        1000,
        t0(),
    )
    .unwrap();
    let now_applied = applied(&c);
    assert!(now_applied.contains(&"worked-examples".to_string()));
    assert!(now_applied.contains(&"case-comparison".to_string()));
    assert!(!now_applied.contains(&"multimedia-learning".to_string()));
}

#[tokio::test]
async fn a_manually_edited_lesson_and_groups_are_never_overwritten() {
    let conn = db::open_in_memory().unwrap();
    let item = pattern(&conn, "〜わけにはいかない", 3, 10);
    let other = pattern(&conn, "〜てはいけない", 3, 11);
    content::edit_field(
        &conn,
        item,
        content::FIELD_GROUPS,
        &json!(["particle"]),
        &now_s(),
    )
    .unwrap()
    .unwrap();
    // Nhóm lạ bị từ chối khi sửa tay.
    assert!(content::edit_field(
        &conn,
        item,
        content::FIELD_GROUPS,
        &json!(["magic"]),
        &now_s()
    )
    .unwrap()
    .is_err());
    conn.execute(
        "INSERT INTO item_field (item_id, field, value, origin, source, updated_at)
         VALUES (?1, 'lesson', '{\"sếp\":1}', 'manual', 'manual', ?2)",
        rusqlite::params![item, now_s()],
    )
    .unwrap();
    ai::enqueue_grammar_lesson(&conn, item, t0(), false).unwrap();
    let db = Arc::new(Mutex::new(conn));
    let fake = ScriptedAi::new(move |_req: &AiRequest| Ok(lesson_reply(item, other)));
    ai::run_once(&db, &fake, t0()).await.unwrap().unwrap();
    let c = db.lock().unwrap();
    let (raw, origin) = content::field_with_origin(&c, item, content::FIELD_LESSON)
        .unwrap()
        .unwrap();
    assert_eq!((raw.as_str(), origin.as_str()), ("{\"sếp\":1}", "manual"));
    let (groups, origin) = content::field_with_origin(&c, item, content::FIELD_GROUPS)
        .unwrap()
        .unwrap();
    assert_eq!(
        (groups.as_str(), origin.as_str()),
        ("[\"particle\"]", "manual")
    );
}

#[tokio::test]
async fn a_bad_lesson_is_dropped_and_nothing_is_saved() {
    let conn = db::open_in_memory().unwrap();
    let item = pattern(&conn, "〜わけにはいかない", 3, 10);
    ai::enqueue_grammar_lesson(&conn, item, t0(), false).unwrap();
    let db = Arc::new(Mutex::new(conn));
    // So sánh với mẫu không có trong kho.
    let fake = ScriptedAi::new(move |_req: &AiRequest| Ok(lesson_reply(item, 99_999)));
    let out = ai::run_once(&db, &fake, t0()).await.unwrap().unwrap();
    assert!(!matches!(out, RunOutcome::Done { .. }), "{out:?}");
    let c = db.lock().unwrap();
    assert!(ai::stored_lesson(&c, item, content::FIELD_LESSON)
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn coach_switches_the_teaching_skill_when_the_old_one_did_not_work() {
    let conn = db::open_in_memory().unwrap();
    let item = pattern(&conn, "〜わけにはいかない", 3, 10);
    let other = pattern(&conn, "〜てはいけない", 3, 11);
    // Chưa có bài giảng có cấu trúc: không xếp cách giảng khác (dùng giảng lại bằng chữ).
    assert!(ai::enqueue_lesson_alt(&conn, item, "confusable", t0())
        .unwrap()
        .is_none());
    ai::enqueue_grammar_lesson(&conn, item, t0(), false).unwrap();
    let db = Arc::new(Mutex::new(conn));
    let first = ScriptedAi::new(move |_req: &AiRequest| Ok(lesson_reply(item, other)));
    ai::run_once(&db, &first, t0()).await.unwrap().unwrap();

    {
        let c = db.lock().unwrap();
        assert!(ai::enqueue_lesson_alt(&c, item, "confusable", t0())
            .unwrap()
            .is_some());
        // Mỗi mẫu một việc: xếp lại không tạo thêm.
        ai::enqueue_lesson_alt(&c, item, "confusable", t0()).unwrap();
        assert_eq!(
            count(
                &c,
                "SELECT COUNT(*) FROM ai_job WHERE kind = 'grammar_lesson' AND input_key LIKE '%:alt'"
            ),
            1
        );
    }
    // AI lặp lại cách dạy cũ → bị bỏ.
    let same = ScriptedAi::new(move |req: &AiRequest| {
        assert!(req.prompt.contains("KHÔNG dùng lại “nuance-contrast”"));
        Ok(lesson_reply(item, other))
    });
    let out = ai::run_once(&db, &same, t0()).await.unwrap().unwrap();
    assert!(!matches!(out, RunOutcome::Done { .. }));

    let mut v: Value = serde_json::from_str(&lesson_reply(item, other)).unwrap();
    v["skill"] = json!("logic");
    v["blocks"][2] = json!({"type": "logic", "steps": [
        {"role": "cause", "text_vi": "Có trách nhiệm hoặc hoàn cảnh"},
        {"role": "result", "text_vi": "Không thể làm việc đó"}]});
    let text = v.to_string();
    let alt = ScriptedAi::new(move |_req: &AiRequest| Ok(text.clone()));
    let later = t0() + chrono::Duration::hours(1);
    let out = ai::run_once(&db, &alt, later).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");
    let c = db.lock().unwrap();
    let (alt, _) = ai::stored_lesson(&c, item, content::FIELD_LESSON_ALT)
        .unwrap()
        .unwrap();
    assert_eq!(alt.skill, "logic");
    // Bài chính giữ nguyên.
    let (main, _) = ai::stored_lesson(&c, item, content::FIELD_LESSON)
        .unwrap()
        .unwrap();
    assert_eq!(main.skill, "nuance-contrast");
}

#[tokio::test]
async fn group_tagging_runs_in_batches_and_fills_the_list() {
    let conn = db::open_in_memory().unwrap();
    let ids: Vec<i64> = (0..3)
        .map(|i| pattern(&conn, &format!("〜ほげ{i}"), 4, i + 1))
        .collect();
    let r = ai::group_tag::enqueue_missing(&conn, t0()).unwrap();
    assert_eq!(r.queued, 3);
    // Bấm lại khi việc đang chờ: không xếp trùng.
    let again = ai::group_tag::enqueue_missing(&conn, t0()).unwrap();
    assert_eq!((again.queued, again.already), (0, 3));
    let db = Arc::new(Mutex::new(conn));
    let fake = ScriptedAi::new(move |req: &AiRequest| {
        assert_eq!(req.kind, KIND_GRAMMAR_GROUP);
        let items: Vec<Value> = req
            .prompt
            .lines()
            .filter_map(|l| l.strip_prefix("- id "))
            .map(|rest| {
                let id: i64 = rest.split(':').next().unwrap().parse().unwrap();
                json!({"id": id, "groups": ["condition"]})
            })
            .collect();
        Ok(json!({ "items": items }).to_string())
    });
    let out = ai::run_once(&db, &fake, t0()).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");
    let c = db.lock().unwrap();
    for r in grammar::list(&c, Some(4)).unwrap() {
        assert!(ids.contains(&r.id));
        assert_eq!(r.groups, vec!["condition"]);
    }
    let p = ai::group_tag::progress(&c).unwrap();
    assert_eq!(p["tagged"], 3);
    assert_eq!(p["per_group"]["condition"], 3);
}

#[test]
fn the_three_new_exercise_kinds_validate_and_grade() {
    let conn = db::open_in_memory().unwrap();
    let item = pattern(&conn, "〜て形", 5, 1);
    let correction = Payload::Correction(CorrectionPayload {
        assessment_intent: None,
        error_reason_vi: String::new(),
        hint_vi: "Xem trợ từ chỉ phương tiện".into(),
        feedback_vi: String::new(),
        pieces: vec!["電車".into(), "に".into(), "行きます".into()],
        wrong_index: 1,
        answers: vec!["で".into()],
    });
    let conjugation = Payload::Conjugation(ConjugationPayload {
        hint_vi: "Nhóm 1, đuôi く".into(),
        feedback_vi: String::new(),
        base: "書く".into(),
        form_vi: "thể て".into(),
        answers: vec!["書いて".into()],
        readings: vec!["かいて".into()],
    });
    let situation = Payload::Situation(SituationPayload {
        hint_vi: "Ai làm cho ai".into(),
        feedback_vi: String::new(),
        question_vi: "Tình huống nào hợp với てあげる?".into(),
        correct: "Mình giúp bạn mang đồ".into(),
        distractors: vec!["Bạn giúp mình mang đồ".into()],
    });
    for p in [&correction, &conjugation, &situation] {
        exercise::validate_payload(p).unwrap();
    }
    let mut bad = conjugation.clone();
    if let Payload::Conjugation(c) = &mut bad {
        c.answers.clear();
    }
    assert!(exercise::validate_payload(&bad).is_err());

    let ts = now_s();
    let ids: Vec<i64> = [&correction, &conjugation, &situation]
        .iter()
        .map(|p| {
            exercise::insert_exercise(&conn, item, PURPOSE_PRACTICE, None, p, "ai", &ts).unwrap()
        })
        .collect();
    let row = |id: i64| exercise::exercise(&conn, id).unwrap().unwrap();

    let ok = assessment::grade_exercise(
        &row(ids[0]),
        &Response::Correction {
            index: 1,
            typed: "で".into(),
        },
    )
    .unwrap();
    assert!(ok.correct);
    let wrong_piece = assessment::grade_exercise(
        &row(ids[0]),
        &Response::Correction {
            index: 0,
            typed: "で".into(),
        },
    )
    .unwrap();
    assert!(!wrong_piece.correct);

    assert!(
        assessment::grade_exercise(&row(ids[1]), &Response::Typed("かいて".into()))
            .unwrap()
            .correct
    );
    assert!(
        !assessment::grade_exercise(&row(ids[1]), &Response::Typed("書きて".into()))
            .unwrap()
            .correct
    );
    assert!(
        assessment::grade_exercise(
            &row(ids[2]),
            &Response::Choice("Mình giúp bạn mang đồ".into())
        )
        .unwrap()
        .correct
    );

    // Giao diện không thấy đáp án của bài sửa câu sai và bài chia thể.
    let public = serde_json::to_value(exercise::public_view(&row(ids[1]), 7)).unwrap();
    assert!(!public.to_string().contains("書いて"), "{public}");
    let public = serde_json::to_value(exercise::public_view(&row(ids[0]), 7)).unwrap();
    assert!(!public.to_string().contains("\"で\""), "{public}");
}

// ---------------------------------------------------------------------------------------------
// HTTP: «Học ngay» và làm thử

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
        serde_json::from_str(payload).unwrap_or_else(|e| panic!("{e}: {payload}"))
    };
    (status, json)
}

#[tokio::test]
async fn learning_now_and_practice_never_touch_the_review_schedule() {
    let conn = db::open_in_memory().unwrap();
    let item = pattern(&conn, "〜て形", 5, 1);
    let ex = exercise::insert_exercise(
        &conn,
        item,
        PURPOSE_PRACTICE,
        None,
        &Payload::Conjugation(ConjugationPayload {
            hint_vi: "Nhóm 1, đuôi く".into(),
            feedback_vi: "く → いて".into(),
            base: "書く".into(),
            form_vi: "thể て".into(),
            answers: vec!["書いて".into()],
            readings: vec!["かいて".into()],
        }),
        "ai",
        &now_s(),
    )
    .unwrap();
    let (addr, shared) = start(conn).await;

    let (status, page) = call(addr, "POST", &format!("/api/grammar/{item}/learn"), None).await;
    assert_eq!(status, 200, "{page}");
    assert!(page["card"].is_null());
    assert!(
        page["lesson"].is_null(),
        "chưa có bài giảng thì dùng giải thích cũ"
    );
    assert!(page["lesson_job"].is_object(), "{page}");

    let body = json!({"exercise_id": ex, "typed": "書きて", "response_ms": 3000}).to_string();
    let (status, v) = call(
        addr,
        "POST",
        &format!("/api/grammar/{item}/practice"),
        Some(&body),
    )
    .await;
    assert_eq!(status, 200, "{v}");
    assert_eq!(v["correct"], false);
    assert_eq!(v["in_review"], false);
    assert_eq!(v["feedback_vi"], "く → いて");
    let body = json!({"exercise_id": ex, "typed": "書いて", "response_ms": 2000}).to_string();
    let (_, v) = call(
        addr,
        "POST",
        &format!("/api/grammar/{item}/practice"),
        Some(&body),
    )
    .await;
    assert_eq!(v["correct"], true);
    assert_eq!(v["practice"]["attempts"], 2);
    assert_eq!(v["practice"]["correct"], 1);
    // Làm thử là bằng chứng cho Knowledge Radar nhưng chưa đủ để xác nhận (lượt đầu sai, cần câu thăm
    // dò ở buổi sau); mẫu vẫn chưa có trạng thái nên vẫn tự thêm vào lịch ôn được.
    assert_eq!(v["radar_confirmed"], false);
    let (status, radar) = call(addr, "GET", "/api/radar", None).await;
    assert_eq!(status, 200, "{radar}");
    assert_eq!(radar["confirmed_total"], 0);
    assert!(radar["notice"].is_null());

    // Không thẻ, không lượt ôn, không câu sai chờ AI; chỉ hai lượt làm thử. Bài của mẫu khác thì
    // từ chối.
    let other = {
        let c = shared.lock().unwrap();
        assert_eq!(count(&c, "SELECT COUNT(*) FROM review_card"), 0);
        assert_eq!(count(&c, "SELECT COUNT(*) FROM review_log"), 0);
        assert_eq!(count(&c, "SELECT COUNT(*) FROM mistake"), 0);
        assert_eq!(count(&c, "SELECT COUNT(*) FROM practice_attempt"), 2);
        // «Bắt đầu học» ghi một lần mở bài (phương pháp tính theo hoạt động thật, nhanxet 3.4).
        assert_eq!(count(&c, "SELECT COUNT(*) FROM lesson_open"), 1);
        assert_eq!(
            lingora::profile::state_of(&c, item).unwrap(),
            None,
            "làm thử không tự đổi trạng thái mẫu"
        );
        pattern(&c, "〜ので", 4, 1)
    };
    let body = json!({"exercise_id": ex, "typed": "書いて"}).to_string();
    let (status, _) = call(
        addr,
        "POST",
        &format!("/api/grammar/{other}/practice"),
        Some(&body),
    )
    .await;
    assert_eq!(status, 400);
}

/// Mở trang mẫu (sếp yêu cầu 12/12/2026): chưa có bài giảng thì xếp việc soạn một lần; đã có bài hay
/// đã có việc (kể cả việc hỏng) thì không xếp gì thêm.
#[tokio::test]
async fn opening_a_pattern_prepares_its_shared_lesson_only_once() {
    let conn = db::open_in_memory().unwrap();
    let item = pattern(&conn, "〜へ", 5, 1);
    let t = t0();
    let lessons = |c: &Connection| {
        count(
            c,
            &format!("SELECT COUNT(*) FROM ai_job WHERE kind = '{KIND_GRAMMAR_LESSON}'"),
        )
    };

    assert!(ai::ensure_grammar_content(&conn, item, t).unwrap());
    assert_eq!(lessons(&conn), 1);
    assert!(
        !ai::ensure_grammar_content(&conn, item, t).unwrap(),
        "đã có việc thì không xếp lại"
    );
    conn.execute(
        "UPDATE ai_job SET status = 'failed' WHERE kind = ?1",
        [KIND_GRAMMAR_LESSON],
    )
    .unwrap();
    assert!(!ai::ensure_grammar_content(&conn, item, t).unwrap());
    assert_eq!(lessons(&conn), 1, "việc hỏng chờ sếp bấm Thử lại");

    // Mẫu đã có bài giảng (việc cũ đã bị dọn): không gọi AI nữa.
    conn.execute("DELETE FROM ai_job", []).unwrap();
    let done = pattern(&conn, "〜わけにはいかない", 3, 10);
    let other = pattern(&conn, "〜てはいけない", 3, 11);
    ai::enqueue_grammar_lesson(&conn, done, t, false).unwrap();
    let db = Arc::new(Mutex::new(conn));
    let fake = ScriptedAi::new(move |_req: &AiRequest| Ok(lesson_reply(done, other)));
    let out = ai::run_once(&db, &fake, t).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");
    let c = db.lock().unwrap();
    c.execute("DELETE FROM ai_job", []).unwrap();
    assert!(ai::stored_lesson(&c, done, content::FIELD_LESSON)
        .unwrap()
        .is_some());
    assert!(!ai::ensure_grammar_content(&c, done, t).unwrap());
    assert_eq!(lessons(&c), 0, "đã có bài giảng thì không gọi AI");
}

/// Bài 〜た do AI soạn trước khi có tầng kiểm kiến thức, bảng chia thiếu nhóm: mở trang thì soạn lại
/// một lần; bài sếp sửa tay thì giữ nguyên.
#[test]
fn an_old_ai_lesson_missing_conjugation_groups_is_redone_once() {
    let conn = db::open_in_memory().unwrap();
    let item = pattern(&conn, "〜た", 5, 1);
    let t = t0();
    let row =
        |b: &str, f: &str| json!({"group_vi": "nhóm", "base": b, "form": f, "rule_vi": "quy tắc"});
    let lesson = json!({
        "skill": "conjugation-rule",
        "objective_vi": "Chia thể た",
        "groups": [],
        "blocks": [
            {"type": "core", "text_vi": "Thể た nói việc đã xảy ra."},
            {"type": "conjugation", "form_vi": "thể た", "rows": [
                row("書く", "書いた"), row("飲む", "飲んだ"), row("見る", "見た"),
                row("する", "した"), row("来る", "来た")
            ]}
        ],
        "related_ids": [],
        "extension_ids": []
    })
    .to_string();
    content::set_ai_field(&conn, item, content::FIELD_LESSON, &lesson, &now_s()).unwrap();
    ai::enqueue_grammar_lesson(&conn, item, t, false).unwrap();
    conn.execute(
        "UPDATE ai_job SET status = 'done' WHERE kind = ?1",
        [KIND_GRAMMAR_LESSON],
    )
    .unwrap();
    assert!(
        ai::stored_lesson(&conn, item, content::FIELD_LESSON)
            .unwrap()
            .is_some(),
        "bài cũ vẫn đọc được"
    );
    assert!(ai::ensure_grammar_content(&conn, item, t).unwrap());
    let status: String = conn
        .query_row(
            "SELECT status FROM ai_job WHERE kind = ?1",
            [KIND_GRAMMAR_LESSON],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(status, "pending");
    // Đang soạn lại: mở lại trang không xếp thêm.
    assert!(!ai::ensure_grammar_content(&conn, item, t).unwrap());

    // Bản sếp sửa tay: không soạn lại dù thiếu nhóm.
    conn.execute(
        "UPDATE ai_job SET status = 'done' WHERE kind = ?1",
        [KIND_GRAMMAR_LESSON],
    )
    .unwrap();
    content::set_manual_field(&conn, item, content::FIELD_LESSON, &lesson, &now_s()).unwrap();
    assert!(!ai::ensure_grammar_content(&conn, item, t).unwrap());
}
