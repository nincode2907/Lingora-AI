//! Mốc 4 · Nhập tài liệu: lưu và chia đoạn, việc rút từ (AI giả) kiểm nguyên văn và đối chiếu
//! JMdict ở app, màn duyệt bốn nhóm, nhận vào kho (thẻ ôn, `plan_pick` loại `document` không tính
//! giới hạn ngày), mục đã học chỉ được nối nguồn (G5), soạn theo tài liệu không bị việc soạn chung
//! ghi đè, nạp lại dữ liệu gốc giữ từ lấy từ tài liệu, đọc PDF qua chương trình ngoài (giả).

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration as StdDuration;

use common::t0;
use lingora::ai::client::ScriptedAi;
use lingora::ai::schema::{KIND_DOC_EXTRACT, KIND_DOC_ITEM_ENRICH, KIND_WORD_ENRICH};
use lingora::ai::{self, RunOutcome};
use lingora::content::document::{self, NewDocError, NewDocument};
use lingora::content::import::{import_all, SourcePaths};
use lingora::content::{self, pdf, sentence, KIND_GRAMMAR, KIND_WORD, LANG_JA};
use lingora::memory::{self, Answer, Grade, Skill};
use lingora::planner::{self, document::accept_document_candidates, PICK_DOCUMENT};
use lingora::{db, profile};
use rusqlite::Connection;
use serde_json::json;

fn sources() -> SourcePaths {
    SourcePaths::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sources"))
}

fn fixture(name: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/documents")
            .join(name),
    )
    .unwrap()
}

fn imported() -> Connection {
    let mut conn = db::open_in_memory().unwrap();
    let rep = import_all(&mut conn, &sources(), t0()).unwrap();
    assert!(rep.errors.is_empty(), "lỗi nạp: {:?}", rep.errors);
    conn
}

fn now_s() -> String {
    db::ts(t0())
}

fn word_id(conn: &Connection, written: &str, reading: &str) -> Option<i64> {
    content::item_id(conn, LANG_JA, KIND_WORD, &format!("{written}|{reading}")).unwrap()
}

fn grammar_id(conn: &Connection, pattern: &str) -> i64 {
    content::item_id(conn, LANG_JA, KIND_GRAMMAR, pattern)
        .unwrap()
        .unwrap()
}

fn create(conn: &Connection, text: &str) -> i64 {
    document::create(
        conn,
        &NewDocument {
            title: Some("Thư mẫu"),
            source_kind: document::SOURCE_TEXT,
            file_name: Some("sample.txt"),
            text,
        },
        &now_s(),
    )
    .unwrap()
    .unwrap()
    .id
}

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

/// Trả lời đúng khuôn `doc_extract` v1 cho tài liệu mẫu.
fn extract_reply(conn: &Connection) -> String {
    json!({
        "words": [
            {"surface": "学生", "written": "学生", "reading": "がくせい"},
            {"surface": "森", "written": "森", "reading": "もり"},
            {"surface": "在る", "written": "在る", "reading": "ある"},
            {"surface": "先生", "written": "先生", "reading": "せんせえ"},
            {"surface": "机", "written": "机", "reading": "つくえ"},
            {"surface": "猫", "written": "猫", "reading": "ねこ"}
        ],
        "grammar_ids": [grammar_id(conn, "〜から")],
        "grammar_unlisted": ["〜も"]
    })
    .to_string()
}

fn doc_word_reply() -> String {
    json!({
        "meanings_vi": ["học sinh (theo tài liệu)"],
        "examples": [{
            "ja": "学生は本を読みます。",
            "reading": "がくせいはほんをよみます。",
            "vi": "Học sinh đọc sách.",
            "tokens": [
                {"surface": "学生", "base": "学生", "reading": "がくせい", "kind": "content"},
                {"surface": "は", "base": "は", "reading": "は", "kind": "function"},
                {"surface": "本", "base": "本", "reading": "ほん", "kind": "content"},
                {"surface": "を", "base": "を", "reading": "を", "kind": "function"},
                {"surface": "読みます", "base": "読む", "reading": "よむ", "kind": "content"},
                {"surface": "。", "base": "。", "reading": "", "kind": "function"}
            ]
        }]
    })
    .to_string()
}

fn doc_grammar_reply() -> String {
    json!({
        "meanings_vi": ["vì (lý do chủ quan)"],
        "examples": [
            {"ja": "先生は森で休むから、学生も休みたい。", "vi": "Vì thầy nghỉ ở rừng nên học sinh cũng muốn nghỉ."},
            {"ja": "雨だから、家にいます。", "reading": "あめだから、いえにいます。", "vi": "Vì mưa nên tôi ở nhà."}
        ],
        "exercises": [
            {"type": "choice", "stem": "雨だ＿＿、出かけません。", "hint_vi": "Chọn từ chỉ lý do.",
             "correct": "から", "distractors": ["まで", "より", "へ"]},
            {"type": "cloze", "stem": "疲れた＿＿、休みます。", "hint_vi": "Điền từ chỉ lý do chủ quan.",
             "answers": ["から"], "readings": ["から"]}
        ]
    })
    .to_string()
}

/// AI giả: rút từ cho tài liệu mẫu, soạn theo tài liệu cho 学生 và 〜から, việc khác báo lỗi.
fn fake(conn: &Connection) -> ScriptedAi {
    let extract = extract_reply(conn);
    ScriptedAi::new(move |req| match req.kind.as_str() {
        KIND_DOC_EXTRACT => Ok(extract.clone()),
        KIND_DOC_ITEM_ENRICH if req.prompt.contains("〜から") => Ok(doc_grammar_reply()),
        KIND_DOC_ITEM_ENRICH if req.prompt.contains("学生") => Ok(doc_word_reply()),
        KIND_WORD_ENRICH if req.prompt.contains("学生") => Ok(common::gakusei_reply("học sinh")),
        other => Err(anyhow::anyhow!("test không soạn việc {other}")),
    })
}

/// Chạy hết việc đang chờ; trả số việc xong và số việc lỗi.
async fn drain(db: &Arc<Mutex<Connection>>, ai_fake: &ScriptedAi) -> (usize, usize) {
    let (mut done, mut failed) = (0, 0);
    for _ in 0..50 {
        match ai::run_once(db, ai_fake, t0()).await.unwrap() {
            None => break,
            Some(RunOutcome::Done { .. }) => done += 1,
            Some(RunOutcome::Failed { .. }) => failed += 1,
        }
    }
    (done, failed)
}

// ---------------------------------------------------------------------------------------------
// Lưu tài liệu

#[test]
fn import_fills_dictionary_lookup_table() {
    let conn = imported();
    assert!(count(&conn, "SELECT COUNT(*) FROM dict_form") > 0);
    // 有る/在る đọc ある: cả hai chữ viết lẫn dạng kana đều tra được.
    for written in ["有る", "在る", "ある"] {
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM dict_form WHERE written = ?1 AND reading = 'ある' AND seq = '9100006'",
                [written],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1, "{written}");
    }
}

#[test]
fn document_is_normalized_chunked_and_deduplicated() {
    let conn = imported();
    let text = fixture("sample.txt");
    let id = create(&conn, &text);
    let body = document::body(&conn, id).unwrap().unwrap();
    assert!(!body.contains('\r'), "xuống dòng phải chuẩn hoá: {body:?}");
    assert!(body.contains("先生は森で休むから"));
    assert_eq!(document::chunks(&conn, id).unwrap().len(), 1);
    // Nhập lại đúng chữ đó: dùng lại tài liệu cũ.
    let again = document::create(
        &conn,
        &NewDocument {
            title: None,
            source_kind: document::SOURCE_PASTE,
            file_name: None,
            text: &text,
        },
        &now_s(),
    )
    .unwrap()
    .unwrap();
    assert_eq!(again.id, id);
    assert!(again.existing);

    // Tài liệu dài chia thành nhiều đoạn, mỗi đoạn không quá CHUNK_CHARS và kết thúc ở cuối câu.
    let long = create(&conn, &fixture("long.txt"));
    let chunks = document::chunks(&conn, long).unwrap();
    assert!(chunks.len() >= 2, "{}", chunks.len());
    for c in &chunks {
        assert!(c.text.chars().count() <= document::CHUNK_CHARS);
        assert!(c.text.trim_end().ends_with('。'), "{:?}", c.text);
    }
    let joined: String = chunks
        .iter()
        .map(|c| c.text.as_str())
        .collect::<Vec<_>>()
        .join("");
    let compact = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    assert_eq!(
        compact(&joined),
        compact(&document::body(&conn, long).unwrap().unwrap())
    );
}

#[test]
fn empty_and_too_long_documents_are_rejected() {
    let conn = imported();
    let mk = |text: &str| {
        document::create(
            &conn,
            &NewDocument {
                title: None,
                source_kind: document::SOURCE_PASTE,
                file_name: None,
                text,
            },
            &now_s(),
        )
        .unwrap()
    };
    assert!(matches!(mk(" \n\t "), Err(NewDocError::Empty)));
    let long = "あ".repeat(document::MAX_DOC_CHARS + 1);
    assert!(matches!(mk(&long), Err(NewDocError::TooLong(n)) if n == document::MAX_DOC_CHARS + 1));
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM document"), 0);
}

// ---------------------------------------------------------------------------------------------
// Rút từ và màn duyệt

#[tokio::test]
async fn extraction_checks_text_and_dictionary_in_the_app() {
    let conn = imported();
    let doc = create(&conn, &fixture("sample.txt"));
    assert_eq!(ai::enqueue_document(&conn, doc, t0()).unwrap(), 1);
    let ai_fake = fake(&conn);
    let db = Arc::new(Mutex::new(conn));
    let out = ai::run_once(&db, &ai_fake, t0()).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");

    let c = db.lock().unwrap();
    let cands = document::candidates(&c, doc).unwrap();
    let by = |surface: &str| {
        cands
            .iter()
            .find(|x| x.surface == surface)
            .unwrap_or_else(|| panic!("không có ứng viên {surface}: {cands:?}"))
    };
    assert_eq!(by("学生").dict_status, document::STATUS_MATCH);
    assert_eq!(by("森").dict_status, document::STATUS_MATCH);
    assert_eq!(by("在る").dict_status, document::STATUS_MATCH);
    assert_eq!(by("在る").dict_seq.as_deref(), Some("9100006"));
    // Cách đọc AI đưa sai: app giữ cách đọc của từ điển.
    let sensei = by("先生");
    assert_eq!(sensei.dict_status, document::STATUS_READING_MISMATCH);
    assert_eq!(sensei.dict_reading.as_deref(), Some("せんせい"));
    assert_eq!(by("机").dict_status, document::STATUS_NOT_FOUND);
    assert!(!document::is_addable(by("机")));
    // Chữ không có nguyên văn trong tài liệu bị loại.
    assert!(cands.iter().all(|x| x.surface != "猫"));
    let kara = by("から");
    assert_eq!(kara.dict_status, document::STATUS_LISTED);
    assert_eq!(kara.grammar_id, Some(grammar_id(&c, "〜から")));
    let mo = by("〜も");
    assert_eq!(mo.dict_status, document::STATUS_UNLISTED);
    assert!(!document::is_addable(mo));
}

#[tokio::test]
async fn grammar_id_outside_the_list_fails_the_job() {
    let conn = imported();
    let doc = create(&conn, &fixture("sample.txt"));
    ai::enqueue_document(&conn, doc, t0()).unwrap();
    // 〜ので không có trong đoạn nên không nằm trong danh sách gửi kèm.
    let outside = grammar_id(&conn, "〜ので");
    let ai_fake = ScriptedAi::new(move |_| {
        Ok(json!({"words": [], "grammar_ids": [outside], "grammar_unlisted": []}).to_string())
    });
    let db = Arc::new(Mutex::new(conn));
    let out = ai::run_once(&db, &ai_fake, t0()).await.unwrap().unwrap();
    let RunOutcome::Failed { error, .. } = out else {
        panic!("phải lỗi: {out:?}");
    };
    assert!(error.contains("không nằm trong danh sách"), "{error}");
    assert!(document::candidates(&db.lock().unwrap(), doc)
        .unwrap()
        .is_empty());
}

// ---------------------------------------------------------------------------------------------
// Nhận vào kho

fn cands_by_surface(conn: &Connection, doc: i64, surfaces: &[&str]) -> Vec<i64> {
    let all = document::candidates(conn, doc).unwrap();
    surfaces
        .iter()
        .map(|s| all.iter().find(|c| c.surface == *s).unwrap().id)
        .collect()
}

#[tokio::test]
async fn accepting_creates_new_words_links_existing_ones_and_queues_document_enrichment() {
    let conn = imported();
    let doc = create(&conn, &fixture("sample.txt"));
    ai::enqueue_document(&conn, doc, t0()).unwrap();
    let ai_fake = fake(&conn);
    let db = Arc::new(Mutex::new(conn));
    ai::run_once(&db, &ai_fake, t0()).await.unwrap().unwrap();

    let day = planner::local_day(t0());
    let (gakusei, aru_kanji, kara) = {
        let mut c = db.lock().unwrap();
        assert!(
            word_id(&c, "在る", "ある").is_none(),
            "在る chưa có trong kho trước khi nhận"
        );
        let ids = cands_by_surface(&c, doc, &["学生", "在る", "先生", "から"]);
        let out = accept_document_candidates(&mut c, doc, &ids, t0(), day)
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(out.accepted.len(), 4);
        let action = |surface: &str| {
            let id = cands_by_surface(&c, doc, &[surface])[0];
            out.accepted
                .iter()
                .find(|a| a.candidate_id == id)
                .unwrap()
                .action
        };
        // 学生, 先生 là từ JLPT đã có trong kho (chưa học): chỉ nối nguồn, lịch ôn giữ nguyên.
        assert_eq!(action("学生"), "linked");
        assert_eq!(action("在る"), "created");
        assert_eq!(action("先生"), "linked");
        assert_eq!(action("から"), "scheduled");
        // Thẻ mới chỉ của 在る (meaning, reading) và から (usage); thẻ kanji tính riêng.
        assert_eq!(out.new_cards, 3);

        // Từ ngoài danh sách JLPT tạo theo JMdict: không có cấp, nguồn jmdict:seq.
        let aru = word_id(&c, "在る", "ある").unwrap();
        assert_eq!(content::jlpt_level_of(&c, aru).unwrap(), None);
        let src: String = c
            .query_row(
                "SELECT source_ref FROM knowledge_item WHERE id = ?1",
                [aru],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(src, "jmdict:9100006");
        for skill in [Skill::Meaning, Skill::Reading] {
            assert!(memory::card_of(&c, aru, skill).unwrap().is_some());
        }
        // Cách đọc sai của AI không tạo mục mới: nối với dạng từ điển đã có trong kho.
        let sensei = word_id(&c, "先生", "せんせい").unwrap();
        assert!(word_id(&c, "先生", "せんせえ").is_none());
        assert_eq!(document::documents_of_item(&c, sensei).unwrap().len(), 1);

        let gakusei = word_id(&c, "学生", "がくせい").unwrap();
        for (item, skill) in [
            (gakusei, Skill::Meaning),
            (gakusei, Skill::Reading),
            (sensei, Skill::Meaning),
        ] {
            assert!(memory::card_of(&c, item, skill).unwrap().is_none());
        }
        assert_eq!(profile::state_of(&c, gakusei).unwrap(), None);
        let kara = grammar_id(&c, "〜から");
        assert!(memory::card_of(&c, kara, Skill::Usage).unwrap().is_some());
        assert_eq!(
            profile::state_of(&c, kara).unwrap(),
            Some(profile::ItemState::Learning)
        );

        // Lần chọn ghi loại `document`, không tính vào giới hạn từ mới mỗi ngày.
        let picks: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM plan_pick WHERE kind = ?1",
                [PICK_DOCUMENT],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(picks, 2);
        assert_eq!(planner::picked_on(&c, day).unwrap(), 0);

        // Mục nối với tài liệu; trang từ thấy tài liệu nguồn.
        let refs = document::documents_of_item(&c, gakusei).unwrap();
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].id, doc);
        assert_eq!(
            content::word_view(&c, gakusei)
                .unwrap()
                .unwrap()
                .documents
                .len(),
            1
        );

        // «Không có trong từ điển» không thêm được.
        let bad = cands_by_surface(&c, doc, &["机"]);
        let err = accept_document_candidates(&mut c, doc, &bad, t0(), day)
            .unwrap()
            .unwrap()
            .unwrap_err();
        assert!(err.contains("không thêm được"), "{err}");

        // Việc soạn theo tài liệu đã xếp cho từ và mẫu có câu trong tài liệu.
        for item in [gakusei, kara] {
            let key = ai::doc_item_key(item, doc);
            assert!(
                ai::job_by_key(&c, KIND_DOC_ITEM_ENRICH, &key)
                    .unwrap()
                    .is_some(),
                "{key}"
            );
        }
        (gakusei, aru, kara)
    };

    // Chạy các việc nền (soạn chung cho mục mới, soạn theo tài liệu cho mọi mục đã chọn).
    drain(&db, &ai_fake).await;
    {
        let c = db.lock().unwrap();
        let (meanings, _) = content::field_with_origin(&c, gakusei, content::FIELD_MEANINGS_VI)
            .unwrap()
            .unwrap();
        assert!(meanings.contains("theo tài liệu"), "{meanings}");
        assert_eq!(
            content::field_source(&c, gakusei, content::FIELD_MEANINGS_VI)
                .unwrap()
                .as_deref(),
            Some("document")
        );
        let examples = sentence::examples_of(&c, gakusei).unwrap();
        assert!(
            examples.iter().any(|e| e.text == "学生は本を読みます。"),
            "{examples:?}"
        );

        // Mẫu: câu ví dụ nguyên văn tài liệu và bài tập gắn với tài liệu.
        let g = sentence::examples_of(&c, kara).unwrap();
        assert!(
            g.iter()
                .any(|e| e.text == "先生は森で休むから、学生も休みたい。"),
            "{g:?}"
        );
        let n: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM exercise WHERE item_id = ?1 AND document_id = ?2",
                [kara, doc],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 2);
        let _ = aru_kanji;
    }

    // Soạn chung chạy lại (ví dụ sếp bấm «Soạn lại»): không ghi đè nghĩa và không gỡ câu của tài liệu.
    {
        let c = db.lock().unwrap();
        ai::enqueue_word(&c, gakusei, t0(), true).unwrap();
    }
    let (done, _) = drain(&db, &ai_fake).await;
    assert!(done >= 1);
    let c = db.lock().unwrap();
    let (meanings, _) = content::field_with_origin(&c, gakusei, content::FIELD_MEANINGS_VI)
        .unwrap()
        .unwrap();
    assert!(meanings.contains("theo tài liệu"), "{meanings}");
    let examples = sentence::examples_of(&c, gakusei).unwrap();
    assert!(
        examples.iter().any(|e| e.text == "学生は本を読みます。"),
        "{examples:?}"
    );
}

/// Kết quả `doc_item_enrich` sai khuôn thì bỏ cả kết quả (không ghi gì); nghĩa sếp sửa tay không bị
/// việc soạn theo tài liệu ghi đè dù kết quả đúng khuôn.
#[tokio::test]
async fn bad_document_enrichment_writes_nothing_and_manual_meaning_wins() {
    let conn = imported();
    let doc = create(&conn, &fixture("sample.txt"));
    ai::enqueue_document(&conn, doc, t0()).unwrap();
    let ai_fake = fake(&conn);
    let db = Arc::new(Mutex::new(conn));
    ai::run_once(&db, &ai_fake, t0()).await.unwrap().unwrap();

    let (gakusei, kara) = {
        let mut c = db.lock().unwrap();
        let day = planner::local_day(t0());
        let ids = cands_by_surface(&c, doc, &["学生", "から"]);
        accept_document_candidates(&mut c, doc, &ids, t0(), day)
            .unwrap()
            .unwrap()
            .unwrap();
        let gakusei = word_id(&c, "学生", "がくせい").unwrap();
        content::set_manual_field(
            &c,
            gakusei,
            content::FIELD_MEANINGS_VI,
            r#"["học sinh (sếp sửa)"]"#,
            &now_s(),
        )
        .unwrap();
        (gakusei, grammar_id(&c, "〜から"))
    };

    // Từ: câu ví dụ hợp khuôn nhưng không phải câu nguyên văn của tài liệu.
    let not_verbatim = json!({
        "meanings_vi": ["học sinh (theo tài liệu)"],
        "examples": [{
            "ja": "学生は水を飲みます。",
            "reading": "がくせいはみずをのみます。",
            "vi": "Học sinh uống nước.",
            "tokens": [
                {"surface": "学生", "base": "学生", "reading": "がくせい", "kind": "content"},
                {"surface": "は", "base": "は", "reading": "は", "kind": "function"},
                {"surface": "水", "base": "水", "reading": "みず", "kind": "content"},
                {"surface": "を", "base": "を", "reading": "を", "kind": "function"},
                {"surface": "飲みます", "base": "飲む", "reading": "のむ", "kind": "content"},
                {"surface": "。", "base": "。", "reading": "", "kind": "function"}
            ]
        }]
    })
    .to_string();
    // Mẫu: có câu nguyên văn nhưng chỉ một bài tập (cần 2–4).
    let one_exercise = json!({
        "meanings_vi": ["vì (lý do chủ quan)"],
        "examples": [{"ja": "先生は森で休むから、学生も休みたい。", "vi": "Vì thầy nghỉ nên học sinh cũng muốn nghỉ."}],
        "exercises": [{"type": "choice", "stem": "雨だ＿＿、出かけません。", "hint_vi": "Chọn từ chỉ lý do.",
                       "correct": "から", "distractors": ["まで", "より", "へ"]}]
    })
    .to_string();
    let bad = ScriptedAi::new(move |req| match req.kind.as_str() {
        KIND_DOC_ITEM_ENRICH if req.prompt.contains("〜から") => Ok(one_exercise.clone()),
        KIND_DOC_ITEM_ENRICH if req.prompt.contains("学生") => Ok(not_verbatim.clone()),
        other => Err(anyhow::anyhow!("test không soạn việc {other}")),
    });
    drain(&db, &bad).await;
    {
        let c = db.lock().unwrap();
        for (item, needle) in [(gakusei, "nguyên văn"), (kara, "bài tập")] {
            let job = ai::job_by_key(&c, KIND_DOC_ITEM_ENRICH, &ai::doc_item_key(item, doc))
                .unwrap()
                .unwrap();
            assert_ne!(job.status, "done", "{job:?}");
            assert!(
                job.error.as_deref().unwrap_or("").contains(needle),
                "{job:?}"
            );
        }
        assert_eq!(
            count(
                &c,
                "SELECT COUNT(*) FROM exercise WHERE document_id IS NOT NULL"
            ),
            0
        );
        let g = sentence::examples_of(&c, kara).unwrap();
        assert!(
            g.iter()
                .all(|e| e.text != "先生は森で休むから、学生も休みたい。"),
            "{g:?}"
        );
        assert!(sentence::examples_of(&c, gakusei).unwrap().is_empty());
    }

    // Kết quả đúng khuôn (sau giờ thử lại): ví dụ được lưu, nghĩa sếp sửa vẫn nguyên.
    let later = t0() + chrono::Duration::hours(1);
    let good = ScriptedAi::new(move |req| match req.kind.as_str() {
        KIND_DOC_ITEM_ENRICH if req.prompt.contains("学生") && !req.prompt.contains("〜から") => {
            Ok(doc_word_reply())
        }
        other => Err(anyhow::anyhow!("test không soạn việc {other}")),
    });
    for _ in 0..10 {
        if ai::run_once(&db, &good, later).await.unwrap().is_none() {
            break;
        }
    }
    let c = db.lock().unwrap();
    let (meanings, origin) = content::field_with_origin(&c, gakusei, content::FIELD_MEANINGS_VI)
        .unwrap()
        .unwrap();
    assert_eq!(meanings, r#"["học sinh (sếp sửa)"]"#);
    assert_eq!(origin, "manual");
    let examples = sentence::examples_of(&c, gakusei).unwrap();
    assert!(
        examples.iter().any(|e| e.text == "学生は本を読みます。"),
        "{examples:?}"
    );
}

#[tokio::test]
async fn items_with_learning_state_are_only_linked() {
    let conn = imported();
    let doc = create(&conn, &fixture("sample.txt"));
    ai::enqueue_document(&conn, doc, t0()).unwrap();
    let ai_fake = fake(&conn);
    let db = Arc::new(Mutex::new(conn));
    ai::run_once(&db, &ai_fake, t0()).await.unwrap().unwrap();

    let mut c = db.lock().unwrap();
    let day = planner::local_day(t0());
    let gakusei = word_id(&c, "学生", "がくせい").unwrap();
    let mori = word_id(&c, "森", "もり").unwrap();
    // 学生 đang học (đã có thẻ và một lượt ôn), 森 sếp đã bấm «đã biết».
    profile::start_learning(&c, gakusei, t0()).unwrap();
    memory::ensure_card(&c, gakusei, Skill::Meaning, t0()).unwrap();
    let card = memory::card_of(&c, gakusei, Skill::Meaning)
        .unwrap()
        .unwrap();
    memory::answer_in(
        &c,
        card.id,
        &Answer {
            grade: Grade::Good,
            shown_at: t0(),
            response_ms: 1200,
            exercise_type: "flip".into(),
            session_id: None,
        },
        t0(),
    )
    .unwrap()
    .unwrap();
    profile::mark_known(&c, mori, t0()).unwrap();
    let before_cards = count(&c, "SELECT COUNT(*) FROM review_card");
    let before_logs = count(&c, "SELECT COUNT(*) FROM review_log");
    let card_before = memory::card_of(&c, gakusei, Skill::Meaning)
        .unwrap()
        .unwrap();

    let ids = cands_by_surface(&c, doc, &["学生", "森"]);
    let out = accept_document_candidates(&mut c, doc, &ids, t0(), day)
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(out.accepted.iter().all(|a| a.action == "linked"), "{out:?}");
    assert_eq!(out.new_cards, 0);
    assert_eq!(count(&c, "SELECT COUNT(*) FROM review_card"), before_cards);
    assert_eq!(count(&c, "SELECT COUNT(*) FROM review_log"), before_logs);
    let card_after = memory::card_of(&c, gakusei, Skill::Meaning)
        .unwrap()
        .unwrap();
    assert_eq!(card_after.due, card_before.due);
    assert_eq!(
        profile::state_of(&c, mori).unwrap(),
        Some(profile::ItemState::KnownBefore)
    );
    assert_eq!(
        count(&c, "SELECT COUNT(*) FROM plan_pick WHERE kind = 'document'"),
        0
    );
    // Vẫn nối nguồn tài liệu.
    assert_eq!(document::documents_of_item(&c, mori).unwrap().len(), 1);
}

#[tokio::test]
async fn reimport_keeps_words_taken_from_documents() {
    let conn = imported();
    let doc = create(&conn, &fixture("sample.txt"));
    ai::enqueue_document(&conn, doc, t0()).unwrap();
    let ai_fake = fake(&conn);
    let db = Arc::new(Mutex::new(conn));
    ai::run_once(&db, &ai_fake, t0()).await.unwrap().unwrap();
    let mut c = db.lock().unwrap();
    let ids = cands_by_surface(&c, doc, &["在る"]);
    accept_document_candidates(&mut c, doc, &ids, t0(), planner::local_day(t0()))
        .unwrap()
        .unwrap()
        .unwrap();
    let aru = word_id(&c, "在る", "ある").unwrap();
    let rep = import_all(&mut c, &sources(), t0()).unwrap();
    assert!(rep.errors.is_empty(), "{:?}", rep.errors);
    assert!(!content::is_retired(&c, aru).unwrap());
}

// ---------------------------------------------------------------------------------------------
// PDF qua chương trình ngoài (chương trình giả viết bằng sh)

fn script(name: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("lingora-pdf-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

const PDF: &[u8] = b"%PDF-1.4\n% gia\n";

#[tokio::test]
async fn pdf_text_is_extracted_and_wrapped_lines_joined() {
    let bin = script(
        "ok.sh",
        "printf '学生は本を\\n読みます。\\n\\n先生は休む。\\n'",
    );
    let text = pdf::extract_text_with(bin.to_str().unwrap(), PDF, StdDuration::from_secs(10))
        .await
        .unwrap();
    assert!(text.contains("学生は本を読みます。"), "{text:?}");
    assert!(text.contains("先生は休む。"), "{text:?}");
}

#[tokio::test]
async fn pdf_errors_are_reported() {
    let t = StdDuration::from_secs(10);
    let missing = pdf::extract_text_with("/khong/co/pdftotext", PDF, t).await;
    assert!(
        matches!(missing, Err(pdf::PdfError::Unsupported(_))),
        "{missing:?}"
    );

    let not_pdf = pdf::extract_text_with("/bin/true", b"hello", t).await;
    assert!(
        matches!(not_pdf, Err(pdf::PdfError::BadInput(_))),
        "{not_pdf:?}"
    );

    let fail = script("fail.sh", "echo 'Syntax Error' >&2; exit 3");
    let failed = pdf::extract_text_with(fail.to_str().unwrap(), PDF, t).await;
    match failed {
        Err(pdf::PdfError::Failed(msg)) => assert!(msg.contains('3'), "{msg}"),
        other => panic!("phải lỗi: {other:?}"),
    }

    let empty = script("empty.sh", "printf '\\n\\n'");
    let no_text = pdf::extract_text_with(empty.to_str().unwrap(), PDF, t).await;
    assert!(matches!(no_text, Err(pdf::PdfError::NoText)), "{no_text:?}");

    let slow = script("slow.sh", "sleep 5");
    let timeout =
        pdf::extract_text_with(slow.to_str().unwrap(), PDF, StdDuration::from_millis(300)).await;
    assert!(
        matches!(timeout, Err(pdf::PdfError::Timeout)),
        "{timeout:?}"
    );
}

// ---------------------------------------------------------------------------------------------
// Nâng cấp kho

/// Kho Mốc 3 (migration 1–7) có dữ liệu học: nâng lên 0008 (dựng lại `knowledge_item` để thêm loại
/// `document`) thì mục, trường, liên kết, thẻ và nhật ký giữ nguyên; tạo được tài liệu.
#[test]
fn upgrading_a_milestone_3_store_keeps_everything() {
    let mut conn = db::open_in_memory_unmigrated().unwrap();
    db::migrate_to(&mut conn, 7).unwrap();
    let s = common::seed(&conn);
    profile::start_learning(&conn, s.gakusei, t0()).unwrap();
    let card = memory::ensure_card(&conn, s.gakusei, Skill::Meaning, t0()).unwrap();
    memory::answer_in(
        &conn,
        card,
        &Answer {
            grade: Grade::Good,
            shown_at: t0(),
            response_ms: 900,
            exercise_type: "flip".into(),
            session_id: None,
        },
        t0(),
    )
    .unwrap()
    .unwrap();
    content::set_manual_field(&conn, s.gakusei, "meanings_vi", r#"["học sinh"]"#, &now_s())
        .unwrap();
    let snapshot = |c: &Connection| -> Vec<i64> {
        [
            "SELECT COUNT(*) FROM knowledge_item",
            "SELECT COUNT(*) FROM item_field",
            "SELECT COUNT(*) FROM link",
            "SELECT COUNT(*) FROM item_state",
            "SELECT COUNT(*) FROM review_card",
            "SELECT COUNT(*) FROM review_log",
            "SELECT MAX(id) FROM knowledge_item",
        ]
        .iter()
        .map(|q| c.query_row(q, [], |r| r.get(0)).unwrap())
        .collect()
    };
    let before = snapshot(&conn);
    let card_before = memory::get_card(&conn, card).unwrap().unwrap();

    db::migrate(&mut conn).unwrap();

    assert_eq!(snapshot(&conn), before);
    assert_eq!(memory::get_card(&conn, card).unwrap().unwrap(), card_before);
    assert_eq!(
        content::item_kind(&conn, s.gakusei).unwrap().as_deref(),
        Some(KIND_WORD)
    );
    let fk_errors: i64 = conn
        .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(fk_errors, 0);
    let doc = create(&conn, "学生は本を読みます。");
    assert_eq!(
        content::item_kind(&conn, doc).unwrap().as_deref(),
        Some(content::KIND_DOCUMENT)
    );
}
