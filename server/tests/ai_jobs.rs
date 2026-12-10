//! Việc AI chạy ở nền: kiểm khuôn, không gọi lại cho cùng đầu vào, không ghi đè bản sửa tay, nối
//! câu ví dụ với từ trong câu, kiểm âm Hán Việt, gắn chủ đề; và phần gọi HTTP tới codex-server
//! (máy chủ giả chạy trên cổng ngẫu nhiên).

mod common;

use std::sync::{Arc, Mutex};

use chrono::Duration;
use common::{gakusei_reply, seed, simple_reply, t0};
use lingora::ai::client::{AiClient, AiRequest, HttpAiClient, ScriptedAi};
use lingora::ai::schema::{KIND_KANJI_ENRICH, KIND_WORD_ENRICH};
use lingora::ai::{self, RunOutcome};
use lingora::content::{self, sentence, topic, LINK_EXAMPLE_OF, LINK_WORD_IN_SENTENCE};
use lingora::{db, planner};
use rusqlite::Connection;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn setup() -> (Arc<Mutex<Connection>>, common::Seed) {
    let conn = db::open_in_memory().unwrap();
    let s = seed(&conn);
    (Arc::new(Mutex::new(conn)), s)
}

#[tokio::test]
async fn malformed_result_is_dropped_and_error_recorded() {
    let (db, s) = setup();
    let fake = ScriptedAi::new(|_| Ok(r#"{"meanings_vi": "học sinh"}"#.to_string()));
    ai::enqueue_word(&db.lock().unwrap(), s.gakusei, t0(), false).unwrap();

    let out = ai::run_once(&db, &fake, t0()).await.unwrap().unwrap();
    let RunOutcome::Failed {
        error, will_retry, ..
    } = out
    else {
        panic!("phải lỗi: {out:?}");
    };
    assert!(error.contains("sai khuôn"), "{error}");
    assert!(will_retry);
    {
        let c = db.lock().unwrap();
        assert!(content::field_with_origin(&c, s.gakusei, "meanings_vi")
            .unwrap()
            .is_none());
        let job = ai::job_for_item(&c, KIND_WORD_ENRICH, s.gakusei)
            .unwrap()
            .unwrap();
        assert_eq!(job.status, "pending");
        assert!(job.error.unwrap().contains("sai khuôn"));
    }
    // Chưa đủ 15 phút thì không gọi lại.
    let mut later = t0() + Duration::minutes(14);
    assert!(ai::run_once(&db, &fake, later).await.unwrap().is_none());
    // Cứ 15 phút thử lại một lần, tới lần thứ MAX_ATTEMPTS (20) thì dừng ở «lỗi», vẫn không lưu gì.
    for attempt in 2..=ai::MAX_ATTEMPTS {
        later = t0() + Duration::minutes(15 * (attempt - 1));
        let out = ai::run_once(&db, &fake, later).await.unwrap().unwrap();
        let RunOutcome::Failed { will_retry, .. } = out else {
            panic!("phải lỗi: {out:?}");
        };
        assert_eq!(will_retry, attempt < ai::MAX_ATTEMPTS, "lần {attempt}");
    }
    assert_eq!(fake.calls(), 20);
    // Đã dừng: không tự thử nữa.
    let next_day = later + Duration::days(1);
    assert!(ai::run_once(&db, &fake, next_day).await.unwrap().is_none());
    // «Thử lại» bằng tay đặt về chờ.
    let c = db.lock().unwrap();
    let job = ai::job_for_item(&c, KIND_WORD_ENRICH, s.gakusei)
        .unwrap()
        .unwrap();
    assert_eq!(job.status, "failed");
    assert!(content::field_with_origin(&c, s.gakusei, "meanings_vi")
        .unwrap()
        .is_none());
    assert!(ai::retry(&c, job.id, later).unwrap());
}

#[tokio::test]
async fn same_input_is_called_once_and_result_is_reused() {
    let (db, s) = setup();
    let fake = ScriptedAi::new(|_| Ok(gakusei_reply("học sinh")));
    {
        let c = db.lock().unwrap();
        let a = ai::enqueue_word(&c, s.gakusei, t0(), false).unwrap();
        let b = ai::enqueue_word(&c, s.gakusei, t0(), false).unwrap();
        assert_eq!(a, b, "cùng đầu vào chỉ một việc");
    }
    let out = ai::run_once(&db, &fake, t0()).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");
    assert!(ai::run_once(&db, &fake, t0()).await.unwrap().is_none());
    // Xếp lại (không phải «Soạn lại») khi đã có kết quả: không gọi lại.
    ai::enqueue_word(&db.lock().unwrap(), s.gakusei, t0(), false).unwrap();
    assert!(ai::run_once(&db, &fake, t0()).await.unwrap().is_none());
    assert_eq!(fake.calls(), 1);

    let req = &fake.requests()[0];
    assert_eq!(req.kind, KIND_WORD_ENRICH);
    assert_eq!(req.schema_version, 1);
    assert!(req.prompt.contains("学生"));

    let c = db.lock().unwrap();
    let w = content::word_view(&c, s.gakusei).unwrap().unwrap();
    let m = w.meanings_vi.unwrap();
    assert_eq!(m.value, ["học sinh", "sinh viên"]);
    assert_eq!(m.origin, "ai");
    assert_eq!(w.han_viet.unwrap().value, "học sinh");
    assert!(w.han_viet_warning.unwrap().value.contains("đại học"));
}

#[tokio::test]
async fn example_sentence_links_each_word_and_flags_unknown_ones() {
    let (db, s) = setup();
    let fake = ScriptedAi::new(|_| Ok(gakusei_reply("học sinh")));
    ai::enqueue_word(&db.lock().unwrap(), s.gakusei, t0(), false).unwrap();
    ai::run_once(&db, &fake, t0()).await.unwrap().unwrap();

    let c = db.lock().unwrap();
    let w = content::word_view(&c, s.gakusei).unwrap().unwrap();
    assert_eq!(w.examples.len(), 1);
    let ex = &w.examples[0];
    assert_eq!(ex.text, "私は大学の学生です。");
    assert_eq!(ex.origin, "ai");
    // 私 và 学生 có trong kho: có liên kết; 大学 không có: bị đánh dấu để sếp duyệt.
    let linked = content::links_from(&c, ex.id, LINK_WORD_IN_SENTENCE).unwrap();
    assert_eq!(linked, [s.watashi, s.gakusei]);
    assert_eq!(ex.unmatched, ["大学"]);
    assert_eq!(
        content::links_from(&c, ex.id, LINK_EXAMPLE_OF).unwrap(),
        [s.gakusei]
    );
    let tok = ex.tokens.iter().find(|t| t.surface == "学生").unwrap();
    assert_eq!(tok.item_id, Some(s.gakusei));
}

#[tokio::test]
async fn regenerate_keeps_manual_edits() {
    let (db, s) = setup();
    let reply = Arc::new(Mutex::new(gakusei_reply("học sinh")));
    let r = reply.clone();
    let fake = ScriptedAi::new(move |_| Ok(r.lock().unwrap().clone()));
    ai::enqueue_word(&db.lock().unwrap(), s.gakusei, t0(), false).unwrap();
    ai::run_once(&db, &fake, t0()).await.unwrap().unwrap();

    {
        let c = db.lock().unwrap();
        let out = content::edit_field(
            &c,
            s.gakusei,
            "meanings_vi",
            &json!(["sinh viên (sếp sửa)"]),
            &db::ts(t0()),
        )
        .unwrap()
        .unwrap();
        assert_eq!(out, r#"["sinh viên (sếp sửa)"]"#);
        let ex = content::word_view(&c, s.gakusei).unwrap().unwrap().examples[0].id;
        content::edit_field(
            &c,
            ex,
            "translation_vi",
            &json!("Tôi là SV."),
            &db::ts(t0()),
        )
        .unwrap()
        .unwrap();
        // Không sửa được trường ngoài danh sách.
        assert_eq!(
            content::edit_field(&c, s.gakusei, "written", &json!("x"), &db::ts(t0())).unwrap(),
            Err(content::EditError::NotEditable)
        );
    }

    // «Soạn lại»: AI trả nghĩa khác và câu khác.
    *reply.lock().unwrap() = simple_reply("学生", "がくせい", "người đi học", Some("học sinh"));
    ai::enqueue_word(&db.lock().unwrap(), s.gakusei, t0(), true).unwrap();
    let out = ai::run_once(&db, &fake, t0()).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");
    assert_eq!(fake.calls(), 2);

    let c = db.lock().unwrap();
    let w = content::word_view(&c, s.gakusei).unwrap().unwrap();
    let m = w.meanings_vi.unwrap();
    assert_eq!(m.value, ["sinh viên (sếp sửa)"]);
    assert_eq!(m.origin, "manual");
    // Câu sếp đã sửa bản dịch được giữ; câu mới của AI được thêm.
    let texts: Vec<&str> = w.examples.iter().map(|e| e.text.as_str()).collect();
    assert!(texts.contains(&"私は大学の学生です。"), "{texts:?}");
    assert!(texts.contains(&"学生。"), "{texts:?}");
    let kept = w
        .examples
        .iter()
        .find(|e| e.text == "私は大学の学生です。")
        .unwrap();
    assert_eq!(kept.translation_vi.as_ref().unwrap().value, "Tôi là SV.");
    assert_eq!(kept.translation_vi.as_ref().unwrap().origin, "manual");
    // Cảnh báo cũ của AI được gỡ (lần này AI không cảnh báo).
    assert_eq!(w.han_viet_warning.unwrap().value, "");
}

#[tokio::test]
async fn han_viet_outside_unihan_is_rejected() {
    let (db, s) = setup();
    let bad = gakusei_reply("học sinh").replace("\"học sinh\"", "\"hoạ sinh\"");
    let fake = ScriptedAi::new(move |_| Ok(bad.clone()));
    ai::enqueue_word(&db.lock().unwrap(), s.gakusei, t0(), false).unwrap();
    let out = ai::run_once(&db, &fake, t0()).await.unwrap().unwrap();
    let RunOutcome::Failed { error, .. } = out else {
        panic!("phải bị từ chối: {out:?}");
    };
    assert!(error.contains("hoạ"), "{error}");
    let c = db.lock().unwrap();
    assert!(content::word_view(&c, s.gakusei)
        .unwrap()
        .unwrap()
        .han_viet
        .is_none());
    // Không có câu nào được lưu.
    assert!(content::word_view(&c, s.gakusei)
        .unwrap()
        .unwrap()
        .examples
        .is_empty());
}

#[tokio::test]
async fn kanji_ai_fills_missing_han_viet_with_mark_and_never_overrides_source() {
    let (db, s) = setup();
    let missing = {
        let c = db.lock().unwrap();
        common::kanji(&c, "峠", &[], Some(2000), "mountain pass")
    };
    let fake = ScriptedAi::new(|req: &AiRequest| {
        assert_eq!(req.kind, KIND_KANJI_ENRICH);
        Ok(json!({
            "meanings_vi": ["đèo"],
            "han_viet": ["đèo"],
            "mnemonic": "Núi 山 có lên 上 có xuống 下: đó là con đèo."
        })
        .to_string())
    });
    {
        let c = db.lock().unwrap();
        ai::enqueue_kanji(&c, missing, t0(), false).unwrap();
        ai::enqueue_kanji(&c, s.k_gaku, t0(), false).unwrap();
    }
    ai::run_once(&db, &fake, t0()).await.unwrap().unwrap();
    ai::run_once(&db, &fake, t0()).await.unwrap().unwrap();

    let c = db.lock().unwrap();
    let toge = content::kanji_view(&c, "峠").unwrap().unwrap();
    assert_eq!(toge.han_viet, ["đèo"]);
    assert_eq!(toge.han_viet_origin.as_deref(), Some("ai"));
    assert_eq!(toge.mnemonic.as_ref().unwrap().origin, "ai");
    // 学 có âm Unihan: âm AI trả bị bỏ, âm gốc giữ nguyên.
    let gaku = content::kanji_view(&c, "学").unwrap().unwrap();
    assert_eq!(gaku.han_viet, ["học"]);
    assert_eq!(gaku.han_viet_origin.as_deref(), Some("source"));
    assert!(content::field_with_origin(&c, s.k_gaku, "han_viet_ai")
        .unwrap()
        .is_none());
    // Sếp sửa âm Hán Việt và mẹo nhớ: thắng cả Unihan lẫn AI.
    content::edit_field(&c, missing, "han_viet", &json!("đèo"), &db::ts(t0()))
        .unwrap()
        .unwrap();
    let toge = content::kanji_view(&c, "峠").unwrap().unwrap();
    assert_eq!(toge.han_viet_origin.as_deref(), Some("manual"));
    // Sếp xoá trắng âm: giữ rỗng («không có âm»), không hiện lại âm AI điền.
    content::edit_field(&c, missing, "han_viet", &json!(""), &db::ts(t0()))
        .unwrap()
        .unwrap();
    let toge = content::kanji_view(&c, "峠").unwrap().unwrap();
    assert!(toge.han_viet.is_empty(), "{:?}", toge.han_viet);
    assert_eq!(toge.han_viet_origin.as_deref(), Some("manual"));
}

/// Chữ chưa có âm Hán Việt trong dữ liệu gốc: AI trả `null` (không chắc) thì vẫn là «chưa có, cần
/// bổ sung» (không nguồn); AI trả `[]` thì là «không có âm Hán Việt» (nguồn `ai`).
#[tokio::test]
async fn kanji_without_han_viet_keeps_missing_apart_from_none() {
    let (db, _) = setup();
    let (unsure, none) = {
        let c = db.lock().unwrap();
        (
            common::kanji(&c, "峠", &[], Some(2000), "mountain pass"),
            common::kanji(&c, "畑", &[], Some(1500), "field"),
        )
    };
    let fake = ScriptedAi::new(move |req: &AiRequest| {
        let han_viet = if req.prompt.contains("峠") {
            serde_json::Value::Null
        } else {
            json!([])
        };
        Ok(json!({"meanings_vi": ["x"], "han_viet": han_viet, "mnemonic": "y"}).to_string())
    });
    {
        let c = db.lock().unwrap();
        ai::enqueue_kanji(&c, unsure, t0(), false).unwrap();
        ai::enqueue_kanji(&c, none, t0(), false).unwrap();
    }
    ai::run_once(&db, &fake, t0()).await.unwrap().unwrap();
    ai::run_once(&db, &fake, t0()).await.unwrap().unwrap();

    let c = db.lock().unwrap();
    let toge = content::kanji_view(&c, "峠").unwrap().unwrap();
    assert!(toge.han_viet.is_empty());
    assert_eq!(toge.han_viet_origin, None, "chưa điền được: cần bổ sung");
    let hatake = content::kanji_view(&c, "畑").unwrap().unwrap();
    assert!(hatake.han_viet.is_empty());
    assert_eq!(hatake.han_viet_origin.as_deref(), Some("ai"), "không có âm");
}

#[tokio::test]
async fn topic_tags_allow_lessons_by_topic() {
    let (db, s) = setup();
    let fake = ScriptedAi::new(|req: &AiRequest| {
        // Gắn mọi từ vào «school_work», trừ ある.
        let input = req.prompt.clone();
        let mut tags = Vec::new();
        for line in input.lines().filter(|l| l.starts_with("- id ")) {
            let id: i64 = line[5..].split(':').next().unwrap().trim().parse().unwrap();
            let topic = if line.contains("ある") {
                "other"
            } else {
                "school_work"
            };
            tags.push(json!({"id": id, "topic": topic}));
        }
        Ok(json!({ "tags": tags }).to_string())
    });
    let n = ai::enqueue_topic_tags(&db.lock().unwrap(), 5, t0()).unwrap();
    assert_eq!(n, 1);
    let out = ai::run_once(&db, &fake, t0()).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");

    let mut c = db.lock().unwrap();
    assert!(topic::has_topic(&c, s.gakusei).unwrap());
    let school = topic::words_in_topic(&c, "school_work").unwrap();
    assert!(school.contains(&s.sensei) && !school.contains(&s.aru));
    let lesson = planner::create_lesson(
        &mut c,
        &planner::LessonBasis::Topic("school_work".into()),
        t0(),
    )
    .unwrap()
    .unwrap();
    let items = content::lesson::lesson_items(&c, lesson).unwrap();
    assert!(!items.is_empty() && !items.contains(&s.aru));
    // Đã gắn hết thì không xếp việc gắn nữa.
    assert_eq!(ai::enqueue_topic_tags(&c, 5, t0()).unwrap(), 0);
}

/// 今日【きょう】 và 今日【こんにち】 là hai mục cùng mặt chữ: câu dùng 今日 đọc こんにち không được lưu
/// làm ví dụ cho 今日【きょう】; câu đúng cách đọc thì nối với đúng mục.
#[tokio::test]
async fn example_must_use_the_same_reading_as_the_word() {
    let (db, _) = setup();
    let (kyou, konnichi) = {
        let c = db.lock().unwrap();
        (
            common::word(&c, "今日", "きょう", 5, 20, "today"),
            common::word(&c, "今日", "こんにち", 5, 21, "these days"),
        )
    };
    let reply = Arc::new(Mutex::new(simple_reply(
        "今日",
        "こんにち",
        "hôm nay",
        None,
    )));
    let r = reply.clone();
    let fake = ScriptedAi::new(move |_| Ok(r.lock().unwrap().clone()));
    ai::enqueue_word(&db.lock().unwrap(), kyou, t0(), false).unwrap();
    let out = ai::run_once(&db, &fake, t0()).await.unwrap().unwrap();
    let RunOutcome::Failed { error, .. } = out else {
        panic!("phải bị từ chối: {out:?}");
    };
    assert!(error.contains("きょう"), "{error}");
    {
        let c = db.lock().unwrap();
        let w = content::word_view(&c, kyou).unwrap().unwrap();
        assert!(w.examples.is_empty());
        assert!(w.meanings_vi.is_none(), "kết quả bị bỏ cả, không ghi dở");
    }

    *reply.lock().unwrap() = simple_reply("今日", "きょう", "hôm nay", None);
    let later = t0() + Duration::hours(2);
    let out = ai::run_once(&db, &fake, later).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");
    let c = db.lock().unwrap();
    let w = content::word_view(&c, kyou).unwrap().unwrap();
    assert_eq!(w.examples.len(), 1);
    let ex = &w.examples[0];
    assert_eq!(
        content::links_from(&c, ex.id, LINK_WORD_IN_SENTENCE).unwrap(),
        [kyou]
    );
    assert_eq!(ex.tokens[0].item_id, Some(kyou));
    assert!(content::word_view(&c, konnichi)
        .unwrap()
        .unwrap()
        .examples
        .is_empty());
}

#[tokio::test]
async fn sentence_tokens_match_kana_words_and_katakana_readings() {
    let (db, s) = setup();
    let c = db.lock().unwrap();
    let tok = |base: &str, reading: &str| sentence::SentenceToken {
        surface: base.into(),
        base: base.into(),
        reading: reading.into(),
        content: true,
    };
    assert_eq!(
        sentence::match_token(&c, &tok("ある", "ある")).unwrap(),
        Some(s.aru)
    );
    assert_eq!(
        sentence::match_token(&c, &tok("学生", "ガクセイ")).unwrap(),
        Some(s.gakusei)
    );
    assert_eq!(
        sentence::match_token(&c, &tok("大学", "だいがく")).unwrap(),
        None
    );
}

/// Máy chủ giả: nhận một yêu cầu, trả một thân chunked có trường `output`.
#[tokio::test]
async fn http_client_posts_prompt_and_reads_chunked_reply() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let n = sock.read(&mut chunk).await.unwrap();
            buf.extend_from_slice(&chunk[..n]);
            let text = String::from_utf8_lossy(&buf).to_string();
            if let Some((head, body)) = text.split_once("\r\n\r\n") {
                let len: usize = head
                    .lines()
                    .find_map(|l| l.strip_prefix("Content-Length: "))
                    .unwrap()
                    .trim()
                    .parse()
                    .unwrap();
                if body.len() >= len {
                    break;
                }
            }
            if n == 0 {
                break;
            }
        }
        let request = String::from_utf8(buf).unwrap();
        let payload = json!({"output": "{\"ok\":true}"}).to_string();
        let half = payload.len() / 2;
        let reply = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{}\r\n{:x}\r\n{}\r\n0\r\n\r\n",
            half,
            &payload[..half],
            payload.len() - half,
            &payload[half..]
        );
        sock.write_all(reply.as_bytes()).await.unwrap();
        request
    });
    let client = HttpAiClient::from_url(&format!("http://{addr}/run")).unwrap();
    let req = AiRequest {
        kind: KIND_WORD_ENRICH.into(),
        schema_version: 1,
        prompt: "Từ: 学生".into(),
    };
    let text = client.complete(&req).await.unwrap();
    assert_eq!(text, "{\"ok\":true}");
    let request = server.await.unwrap();
    assert!(request.starts_with("POST /run HTTP/1.1\r\n"), "{request}");
    let body = request.split_once("\r\n\r\n").unwrap().1;
    let body: serde_json::Value = serde_json::from_str(body).unwrap();
    // `/chat` của codex-server trả 400 khi thân có trường lạ: chỉ gửi `prompt`.
    assert_eq!(body, json!({"prompt": "Từ: 学生"}));
}

#[tokio::test]
async fn http_client_reports_unreachable_server() {
    // Cổng vừa đóng: không ai nghe.
    let addr = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap()
    };
    let client = HttpAiClient::from_url(&format!("http://{addr}/"))
        .unwrap()
        .with_timeout(std::time::Duration::from_secs(5));
    let req = AiRequest {
        kind: KIND_WORD_ENRICH.into(),
        schema_version: 1,
        prompt: "x".into(),
    };
    let err = format!("{:#}", client.complete(&req).await.unwrap_err());
    assert!(!err.contains(&addr.to_string()), "không ghi địa chỉ: {err}");
}

/// codex-server trả mã lỗi: thông báo lỗi (được lưu và ghi nhật ký) chỉ có mã HTTP, không có thân
/// trả về hay địa chỉ.
#[tokio::test]
async fn http_client_error_keeps_only_the_status_code() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let reply = "HTTP/1.1 401 Unauthorized\r\nContent-Length: 14\r\n\r\ntoken=bi-mat-1";
        sock.write_all(reply.as_bytes()).await.unwrap();
        sock.shutdown().await.unwrap();
        // Đọc hết yêu cầu tới khi client đóng, để không cắt ngang kết nối.
        let mut rest = Vec::new();
        let _ = sock.read_to_end(&mut rest).await;
    });
    let client = HttpAiClient::from_url(&format!("http://{addr}/run")).unwrap();
    let req = AiRequest {
        kind: KIND_WORD_ENRICH.into(),
        schema_version: 1,
        prompt: "x".into(),
    };
    let err = format!("{:#}", client.complete(&req).await.unwrap_err());
    assert!(err.contains("401"), "{err}");
    assert!(!err.contains("bi-mat"), "không ghi thân lỗi: {err}");
    assert!(!err.contains(&addr.to_string()), "{err}");
    server.await.unwrap();
}
