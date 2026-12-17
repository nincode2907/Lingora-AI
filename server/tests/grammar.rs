//! Mốc 3 · Ngữ pháp, bài tập động và học từ lỗi sai: nạp mẫu theo cấp, giải thích và «cần biết trước»
//! do AI soạn (kiểm khuôn, không ghi đè bản sửa tay), bốn dạng bài chấm ngay không cần AI, nút
//! «tính là đúng», học từ lỗi sai (nhóm lỗi, «dễ nhầm», câu kiểm tra lại, giảng lại).

mod common;

use std::path::Path;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, Utc};
use common::t0;
use lingora::ai::client::ScriptedAi;
use lingora::ai::schema::{
    KIND_GRAMMAR_CONTRAST, KIND_GRAMMAR_ENRICH, KIND_GRAMMAR_EXERCISES, KIND_GRAMMAR_REEXPLAIN,
    KIND_MISTAKE_ANALYSIS,
};
use lingora::ai::{self, RunOutcome};
use lingora::assessment::mistake::{self, Analysis, Applied, CountOutcome};
use lingora::assessment::{self, Response};
use lingora::content::exercise::{self, Payload};
use lingora::content::grammar::{self as grammar_content, LinkError};
use lingora::content::import::{import_all, SourcePaths};
use lingora::content::{
    self, KIND_GRAMMAR, LANG_JA, LINK_CONFUSABLE, LINK_PREREQUISITE, LINK_RECOMMENDED_BEFORE,
};
use lingora::memory::{self, Answer, Grade, OverrideResult, Skill};
use lingora::planner::{self, quick, recheck};
use lingora::{db, profile};
use rusqlite::Connection;
use serde_json::{json, Value};

fn fixtures() -> SourcePaths {
    SourcePaths::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sources"))
}

fn imported() -> Connection {
    let mut conn = db::open_in_memory().unwrap();
    let rep = import_all(&mut conn, &fixtures(), t0()).unwrap();
    assert!(rep.errors.is_empty(), "lỗi nạp: {:?}", rep.errors);
    conn
}

fn shared() -> Arc<Mutex<Connection>> {
    Arc::new(Mutex::new(imported()))
}

fn gid(conn: &Connection, pattern: &str) -> i64 {
    content::item_id(conn, LANG_JA, KIND_GRAMMAR, pattern)
        .unwrap()
        .unwrap_or_else(|| panic!("không có mẫu {pattern}"))
}

fn now_s() -> String {
    db::ts(t0())
}

// ---------------------------------------------------------------------------------------------
// Khuôn trả lời mẫu của AI

fn choice_json() -> Value {
    json!({
        "type": "choice",
        "stem": "雨が降っている＿＿、出かけません。",
        "hint_vi": "Chọn từ nối chỉ lý do chủ quan của người nói.",
        "correct": "から",
        "distractors": ["まで", "より", "へ"],
        "assessment_intent": "target_pattern"
    })
}

fn cloze_json() -> Value {
    json!({
        "type": "cloze",
        "stem": "私は毎日＿＿を読みます。",
        "hint_vi": "Điền danh từ: “sách” hoặc “tạp chí”.",
        "answers": ["本", "雑誌"],
        "readings": ["ほん", "ざっし"],
        "assessment_intent": "target_pattern"
    })
}

fn ordering_json() -> Value {
    json!({
        "type": "ordering",
        "hint_vi": "Sắp xếp thành câu “Tôi muốn ăn sushi”.",
        "sentence": "私はすしを食べたいです。",
        "pieces": ["私は", "すしを", "食べたい", "です。"],
        "alt_orders": [[1, 0, 2, 3]]
    })
}

fn matching_json() -> Value {
    json!({
        "type": "matching",
        "hint_vi": "Ghép mẫu với nghĩa.",
        "pairs": [
            {"left": "〜から", "right": "vì (chủ quan)"},
            {"left": "〜ので", "right": "vì (khách quan)"},
            {"left": "〜たい", "right": "muốn làm"}
        ]
    })
}

fn exercises_reply() -> String {
    json!({"exercises": [choice_json(), cloze_json(), ordering_json(), matching_json()]})
        .to_string()
}

fn enrich_reply(prereqs: &[i64]) -> String {
    json!({
        "meanings_vi": ["vì", "bởi vì"],
        "explanation_vi": "“〜から” nêu lý do theo ý chủ quan của người nói, đặt sau mệnh đề lý do.",
        "prerequisite_ids": prereqs
    })
    .to_string()
}

/// Chạy mọi việc đã tới lượt (tối đa `max` việc).
async fn drain(
    db: &Arc<Mutex<Connection>>,
    client: &ScriptedAi,
    now: DateTime<Utc>,
    max: usize,
) -> usize {
    let mut n = 0;
    while n < max {
        match ai::run_once(db, client, now).await.unwrap() {
            Some(_) => n += 1,
            None => break,
        }
    }
    n
}

// ---------------------------------------------------------------------------------------------
// 1. Nạp mẫu theo cấp

#[test]
fn import_loads_patterns_by_level_and_reimport_keeps_ids_and_manual_links() {
    let mut conn = imported();
    let counts = grammar_content::count_by_level(&conn).unwrap();
    assert_eq!(counts, vec![(5, 4), (4, 3), (3, 1)]);

    let n5: Vec<String> = grammar_content::list(&conn, Some(5))
        .unwrap()
        .into_iter()
        .map(|r| r.pattern)
        .collect();
    assert_eq!(
        n5,
        ["〜は〜です", "〜たい", "〜から", "〜てください"],
        "theo thứ tự trong tệp"
    );
    assert_eq!(grammar_content::list(&conn, None).unwrap().len(), 8);

    let kara = gid(&conn, "〜から");
    let node = gid(&conn, "〜ので");
    let b = grammar_content::brief(&conn, kara).unwrap().unwrap();
    assert_eq!(b.level, Some(5));
    assert!(b.meaning_en.unwrap().contains("because"));
    assert!(b.explanation_vi.is_none(), "chưa có giải thích: không bịa");

    // «Cần biết trước» sếp thêm tay và giải thích sếp sửa tay sống sót khi nạp lại.
    grammar_content::add_manual_link(&conn, node, kara, LINK_PREREQUISITE, &now_s())
        .unwrap()
        .unwrap();
    content::edit_field(
        &conn,
        kara,
        content::FIELD_EXPLANATION_VI,
        &json!("Giải thích do sếp viết tay."),
        &now_s(),
    )
    .unwrap()
    .unwrap();
    let rep = import_all(&mut conn, &fixtures(), t0() + Duration::days(1)).unwrap();
    assert!(rep.errors.is_empty(), "{:?}", rep.errors);
    assert_eq!(gid(&conn, "〜から"), kara, "id giữ nguyên");
    assert_eq!(
        grammar_content::list(&conn, None).unwrap().len(),
        8,
        "không tạo bản trùng"
    );
    assert!(content::has_link(&conn, node, kara, LINK_PREREQUISITE).unwrap());
    let b = grammar_content::brief(&conn, kara).unwrap().unwrap();
    let e = b.explanation_vi.unwrap();
    assert_eq!(
        (e.value.as_str(), e.origin.as_str()),
        ("Giải thích do sếp viết tay.", "manual")
    );
}

#[test]
fn missing_grammar_file_is_not_an_error() {
    let dir = std::env::temp_dir().join(format!("lingora-test-nogrammar-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // Chép các tệp nguồn (trừ thư mục grammar).
    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap() {
            let e = e.unwrap();
            if e.file_name() == "grammar" {
                continue;
            }
            let t = to.join(e.file_name());
            if e.file_type().unwrap().is_dir() {
                copy(&e.path(), &t);
            } else {
                std::fs::copy(e.path(), &t).unwrap();
            }
        }
    }
    copy(&fixtures().dir, &dir);
    let mut conn = db::open_in_memory().unwrap();
    let rep = import_all(&mut conn, &SourcePaths::new(&dir), t0()).unwrap();
    assert!(rep.errors.is_empty(), "{:?}", rep.errors);
    assert!(rep.grammar.is_none());
    assert!(grammar_content::list(&conn, None).unwrap().is_empty());
    std::fs::remove_dir_all(&dir).ok();
}

// ---------------------------------------------------------------------------------------------
// 2. AI soạn giải thích, «cần biết trước» và bài tập

#[tokio::test]
async fn ai_writes_explanation_prerequisites_and_three_or_more_exercise_kinds() {
    let db = shared();
    let (kara, desu) = {
        let c = db.lock().unwrap();
        (gid(&c, "〜から"), gid(&c, "〜は〜です"))
    };
    let fake = ScriptedAi::new(move |req| match req.kind.as_str() {
        KIND_GRAMMAR_ENRICH => Ok(enrich_reply(&[desu])),
        KIND_GRAMMAR_EXERCISES => Ok(exercises_reply()),
        other => panic!("việc lạ {other}"),
    });
    {
        let c = db.lock().unwrap();
        assert_eq!(ai::enqueue_grammar(&c, kara, t0(), false).unwrap(), 2);
        // Cùng đầu vào chỉ một việc mỗi loại.
        assert_eq!(ai::enqueue_grammar(&c, kara, t0(), false).unwrap(), 2);
    }
    assert_eq!(drain(&db, &fake, t0(), 10).await, 2);
    assert_eq!(fake.calls(), 2);

    let c = db.lock().unwrap();
    let b = grammar_content::brief(&c, kara).unwrap().unwrap();
    assert_eq!(b.explanation_vi.as_ref().unwrap().origin, "ai");
    assert!(b.explanation_vi.unwrap().value.contains("chủ quan"));
    assert_eq!(b.meanings_vi.unwrap().value, ["vì", "bởi vì"]);

    // AI chỉ đề xuất «nên học trước»; không thành điều kiện chặn.
    assert!(grammar_content::linked(&c, kara, LINK_PREREQUISITE)
        .unwrap()
        .is_empty());
    let pre = grammar_content::linked(&c, kara, LINK_RECOMMENDED_BEFORE).unwrap();
    assert_eq!(pre.len(), 1);
    assert_eq!(pre[0].id, desu);
    assert_eq!(pre[0].origin, "ai");

    let rows = exercise::practice_exercises(&c, kara).unwrap();
    // Câu điền hỏi danh từ (本) chứ không hỏi から: cổng kiểm bỏ riêng bài đó, giữ ba bài còn lại.
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|r| r.payload.kind() != "cloze"));
    let mut kinds: Vec<&str> = rows.iter().map(|r| r.payload.kind()).collect();
    kinds.sort();
    kinds.dedup();
    assert!(kinds.len() >= 3, "phải có ít nhất 3 dạng bài: {kinds:?}");
    assert!(
        rows.iter().all(|r| !r.payload.hint_vi().is_empty()),
        "bài nào cũng có gợi ý tiếng Việt"
    );
}

#[tokio::test]
async fn malformed_results_are_rejected_and_nothing_is_saved() {
    let desu = {
        let c = imported();
        gid(&c, "〜は〜です")
    };
    let two_blanks = json!({
        "type": "cloze", "stem": "＿＿は＿＿です。", "hint_vi": "x",
        "answers": ["a"], "readings": []
    });
    let bad_ordering = json!({
        "type": "ordering", "hint_vi": "x", "sentence": "私はすしを食べたいです。",
        "pieces": ["私は", "すしを", "飲みたい"], "alt_orders": []
    });
    let replies: Vec<(&str, String)> = vec![
        // Một chỗ trống thành hai.
        (
            KIND_GRAMMAR_EXERCISES,
            json!({"exercises": [choice_json(), two_blanks, ordering_json()]}).to_string(),
        ),
        // Các mảnh ghép lại không ra câu.
        (
            KIND_GRAMMAR_EXERCISES,
            json!({"exercises": [choice_json(), bad_ordering, matching_json()]}).to_string(),
        ),
        // Chỉ hai dạng bài khác nhau.
        (
            KIND_GRAMMAR_EXERCISES,
            json!({"exercises": [choice_json(), cloze_json(), choice_json()]}).to_string(),
        ),
        // Dạng bài lạ.
        (
            KIND_GRAMMAR_EXERCISES,
            json!({"exercises": [choice_json(), cloze_json(), {"type": "drawing", "hint_vi": "x"}]})
                .to_string(),
        ),
        // «Cần biết trước» là chính nó, nằm ngoài kho, bị lặp.
        (KIND_GRAMMAR_ENRICH, enrich_reply(&[-1])),
        (KIND_GRAMMAR_ENRICH, enrich_reply(&[999_999])),
        (KIND_GRAMMAR_ENRICH, enrich_reply(&[desu, desu])),
    ];
    for (kind, reply) in replies {
        let db = shared();
        let id = {
            let c = db.lock().unwrap();
            let id = gid(&c, "〜から");
            ai::enqueue_grammar(&c, id, t0(), false).unwrap();
            id
        };
        let self_ref = reply.contains("-1");
        let reply = if self_ref {
            reply.replace("-1", &id.to_string())
        } else {
            reply
        };
        let fake = ScriptedAi::new(move |_| Ok(reply.clone()));
        // AI giả trả một khuôn cho cả hai việc; việc khác loại cũng báo lỗi, không ảnh hưởng.
        drain(&db, &fake, t0(), 4).await;
        let c = db.lock().unwrap();
        let job = ai::job_for_item(&c, kind, id).unwrap().unwrap();
        assert_eq!(
            job.status, "pending",
            "{kind}: kết quả hỏng không được nhận"
        );
        assert!(job.error.unwrap().contains("sai khuôn"), "{kind}");
        assert!(
            exercise::practice_exercises(&c, id).unwrap().is_empty(),
            "{kind}"
        );
        assert!(
            grammar_content::linked(&c, id, LINK_PREREQUISITE)
                .unwrap()
                .is_empty(),
            "{kind}"
        );
        assert!(
            grammar_content::brief(&c, id)
                .unwrap()
                .unwrap()
                .explanation_vi
                .is_none(),
            "{kind}"
        );
    }
}

#[tokio::test]
async fn prerequisite_cycle_from_ai_is_rejected() {
    let db = shared();
    let (kara, node) = {
        let c = db.lock().unwrap();
        (gid(&c, "〜から"), gid(&c, "〜ので"))
    };
    {
        let c = db.lock().unwrap();
        // 〜から cần biết trước 〜ので (sếp thêm tay) → AI không được đề xuất 〜ので cần 〜から.
        grammar_content::add_manual_link(&c, kara, node, LINK_PREREQUISITE, &now_s())
            .unwrap()
            .unwrap();
        assert_eq!(
            grammar_content::add_manual_link(&c, node, kara, LINK_PREREQUISITE, &now_s()).unwrap(),
            Err(LinkError::Cycle)
        );
        assert_eq!(
            grammar_content::add_manual_link(&c, kara, kara, LINK_PREREQUISITE, &now_s()).unwrap(),
            Err(LinkError::SelfLink)
        );
        let r = grammar_content::set_ai_recommended(&c, node, &[kara], &now_s()).unwrap();
        assert!(r.is_err(), "vòng phải bị từ chối");
        assert!(grammar_content::linked(&c, node, LINK_PREREQUISITE)
            .unwrap()
            .is_empty());
    }
}

#[tokio::test]
async fn manual_edits_and_links_survive_regenerate_and_dismissed_ai_links_stay_gone() {
    let db = shared();
    let (kara, desu, tai) = {
        let c = db.lock().unwrap();
        (gid(&c, "〜から"), gid(&c, "〜は〜です"), gid(&c, "〜たい"))
    };
    let fake = ScriptedAi::new(move |req| match req.kind.as_str() {
        KIND_GRAMMAR_ENRICH => Ok(enrich_reply(&[desu, tai])),
        _ => Ok(exercises_reply()),
    });
    {
        let c = db.lock().unwrap();
        ai::enqueue_grammar(&c, kara, t0(), false).unwrap();
    }
    drain(&db, &fake, t0(), 4).await;
    {
        let c = db.lock().unwrap();
        assert_eq!(
            grammar_content::linked(&c, kara, LINK_RECOMMENDED_BEFORE)
                .unwrap()
                .len(),
            2
        );
        // Sếp sửa giải thích, gỡ một mẫu AI đề xuất.
        content::edit_field(
            &c,
            kara,
            content::FIELD_EXPLANATION_VI,
            &json!("Bản của sếp."),
            &now_s(),
        )
        .unwrap()
        .unwrap();
        assert!(
            grammar_content::remove_link(&c, kara, tai, LINK_RECOMMENDED_BEFORE, &now_s()).unwrap()
        );
        // «Soạn lại»: AI trả lại cùng đề xuất.
        ai::enqueue_grammar(&c, kara, t0() + Duration::hours(1), true).unwrap();
    }
    drain(&db, &fake, t0() + Duration::hours(1), 4).await;
    let c = db.lock().unwrap();
    let e = grammar_content::brief(&c, kara)
        .unwrap()
        .unwrap()
        .explanation_vi
        .unwrap();
    assert_eq!(
        (e.value.as_str(), e.origin.as_str()),
        ("Bản của sếp.", "manual")
    );
    let pre: Vec<i64> = grammar_content::linked(&c, kara, LINK_RECOMMENDED_BEFORE)
        .unwrap()
        .into_iter()
        .map(|p| p.id)
        .collect();
    assert_eq!(pre, [desu], "mẫu sếp đã gỡ không được AI thêm lại");
}

// ---------------------------------------------------------------------------------------------
// 3. Chấm bài (không cần AI)

fn stored(conn: &Connection, item: i64, payload: Value) -> exercise::ExerciseRow {
    let p: Payload = serde_json::from_value(payload).unwrap();
    exercise::validate_payload(&p).unwrap();
    let id = exercise::insert_exercise(
        conn,
        item,
        exercise::PURPOSE_PRACTICE,
        None,
        &p,
        "ai",
        &now_s(),
    )
    .unwrap();
    exercise::exercise(conn, id).unwrap().unwrap()
}

#[test]
fn all_four_kinds_are_graded_without_ai() {
    let conn = imported();
    let kara = gid(&conn, "〜から");

    let choice = stored(&conn, kara, choice_json());
    let v = assessment::grade_exercise(&choice, &Response::Choice("から".into())).unwrap();
    assert!(v.correct);
    let v = assessment::grade_exercise(&choice, &Response::Choice("まで".into())).unwrap();
    assert!(!v.correct);
    assert_eq!(v.expected, "から");

    // Điền chỗ trống: đáp án mẫu, đáp án thứ hai, cách đọc kana, katakana đều đúng; câu khác sai.
    let cloze = stored(&conn, kara, cloze_json());
    for ok in ["本", "雑誌", "ほん", "ホン", " ざっし "] {
        assert!(
            assessment::grade_exercise(&cloze, &Response::Typed(ok.into()))
                .unwrap()
                .correct,
            "{ok} phải đúng"
        );
    }
    let v = assessment::grade_exercise(&cloze, &Response::Typed("新聞".into())).unwrap();
    assert!(!v.correct);
    assert!(
        !assessment::grade_exercise(&cloze, &Response::Typed("".into()))
            .unwrap()
            .correct
    );

    // Sắp xếp câu: thứ tự mẫu và thứ tự AI kèm đúng; thứ tự khác và hoán vị hỏng sai.
    let ordering = stored(&conn, kara, ordering_json());
    assert!(
        assessment::grade_exercise(&ordering, &Response::Order(vec![0, 1, 2, 3]))
            .unwrap()
            .correct
    );
    assert!(
        assessment::grade_exercise(&ordering, &Response::Order(vec![1, 0, 2, 3]))
            .unwrap()
            .correct
    );
    assert!(
        !assessment::grade_exercise(&ordering, &Response::Order(vec![3, 2, 1, 0]))
            .unwrap()
            .correct
    );
    assert!(
        !assessment::grade_exercise(&ordering, &Response::Order(vec![0, 0, 2, 3]))
            .unwrap()
            .correct
    );
    assert!(
        !assessment::grade_exercise(&ordering, &Response::Order(vec![0, 1, 2]))
            .unwrap()
            .correct
    );

    // Ghép cặp.
    let matching = stored(&conn, kara, matching_json());
    let good: Vec<(String, String)> = vec![
        ("〜ので".into(), "vì (khách quan)".into()),
        ("〜から".into(), "vì (chủ quan)".into()),
        ("〜たい".into(), "muốn làm".into()),
    ];
    assert!(
        assessment::grade_exercise(&matching, &Response::Pairs(good.clone()))
            .unwrap()
            .correct
    );
    let mut swapped = good.clone();
    swapped[0].1 = "muốn làm".into();
    swapped[2].1 = "vì (khách quan)".into();
    assert!(
        !assessment::grade_exercise(&matching, &Response::Pairs(swapped))
            .unwrap()
            .correct
    );
    assert!(
        !assessment::grade_exercise(&matching, &Response::Pairs(good[..2].to_vec()))
            .unwrap()
            .correct
    );

    // Kiểu trả lời không hợp dạng bài là lỗi của giao diện, không phải câu sai.
    assert!(assessment::grade_exercise(&choice, &Response::Order(vec![0])).is_err());
}

#[test]
fn public_view_never_contains_the_answer() {
    let conn = imported();
    let kara = gid(&conn, "〜から");
    let cloze = stored(&conn, kara, cloze_json());
    let view = serde_json::to_string(&exercise::public_view(&cloze, 7)).unwrap();
    assert!(!view.contains("雑誌") && !view.contains("ざっし"), "{view}");
    let choice = stored(&conn, kara, choice_json());
    let v = serde_json::to_value(exercise::public_view(&choice, 7)).unwrap();
    let options = v["options"].as_array().expect("choice có options");
    assert_eq!(options.len(), 4);
    assert!(options.iter().any(|o| o == "から"));
}

// ---------------------------------------------------------------------------------------------
// 4. «Tính là đúng»

fn grade_usage_card(
    conn: &mut Connection,
    card: i64,
    grade: Grade,
    at: DateTime<Utc>,
) -> memory::AnswerOutcome {
    let a = Answer {
        grade,
        shown_at: at,
        response_ms: 4000,
        exercise_type: "cloze".into(),
        session_id: None,
    };
    memory::answer(conn, card, &a, at).unwrap().unwrap()
}

#[test]
fn count_as_correct_reschedules_like_good_and_keeps_the_original_log() {
    let mut conn = imported();
    let kara = gid(&conn, "〜から");
    planner::schedule_grammar_item(&conn, kara, "test", t0(), planner::local_day(t0())).unwrap();
    let card = memory::card_of(&conn, kara, Skill::Usage)
        .unwrap()
        .unwrap()
        .id;

    // Thẻ đối chứng: cùng lịch xuất phát, trả lời «Được» đúng lúc đó.
    let twin_item = gid(&conn, "〜たい");
    planner::schedule_grammar_item(&conn, twin_item, "test", t0(), planner::local_day(t0()))
        .unwrap();
    let twin = memory::card_of(&conn, twin_item, Skill::Usage)
        .unwrap()
        .unwrap()
        .id;
    let good = grade_usage_card(&mut conn, twin, Grade::Good, t0());

    let wrong = grade_usage_card(&mut conn, card, Grade::Again, t0());
    let logs_before = memory::log_count(&conn).unwrap();
    let wrong_due = memory::get_card(&conn, card).unwrap().unwrap().due;
    assert_ne!(
        wrong_due, good.due,
        "chấm sai thì lịch ngắn hơn lịch “Được”"
    );

    let out =
        mistake::count_as_correct(&conn, wrong.log_id, false, t0() + Duration::minutes(1)).unwrap();
    let CountOutcome::Done {
        outcome,
        saved_answer,
    } = out
    else {
        panic!("phải sửa được: {out:?}");
    };
    assert!(!saved_answer);
    assert_eq!(outcome.due, good.due);
    let after = memory::get_card(&conn, card).unwrap().unwrap();
    let twin_after = memory::get_card(&conn, twin).unwrap().unwrap();
    assert_eq!(after.due, twin_after.due);
    assert_eq!(after.scheduled_days, twin_after.scheduled_days);
    assert_eq!(after.state, twin_after.state);
    assert_eq!(after.reps, twin_after.reps);
    assert!((after.stability - twin_after.stability).abs() < 1e-9);

    // Nhật ký chỉ thêm: không mất dòng nào, chỉ có thêm dòng bản sửa.
    assert_eq!(memory::log_count(&conn).unwrap(), logs_before);
    assert_eq!(memory::override_count(&conn).unwrap(), 1);
    assert!(memory::is_overridden(&conn, wrong.log_id).unwrap());
    let rating: i64 = conn
        .query_row(
            "SELECT rating FROM review_log WHERE id = ?1",
            [wrong.log_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(rating, Grade::Again.value(), "dòng gốc giữ nguyên");

    // Sửa lần hai bị từ chối.
    let again = memory::override_answer(&conn, wrong.log_id, false, t0()).unwrap();
    assert_eq!(again, OverrideResult::AlreadyOverridden);
}

#[test]
fn count_as_correct_refuses_old_logs_and_correct_answers() {
    let mut conn = imported();
    let kara = gid(&conn, "〜から");
    planner::schedule_grammar_item(&conn, kara, "test", t0(), planner::local_day(t0())).unwrap();
    let card = memory::card_of(&conn, kara, Skill::Usage)
        .unwrap()
        .unwrap()
        .id;

    let first = grade_usage_card(&mut conn, card, Grade::Again, t0());
    let second = grade_usage_card(&mut conn, card, Grade::Good, t0() + Duration::days(1));
    // Lượt đầu không còn là lượt mới nhất của thẻ.
    assert_eq!(
        memory::override_answer(&conn, first.log_id, false, t0()).unwrap(),
        OverrideResult::NotLatest
    );
    // Lượt đúng không cần sửa.
    assert_eq!(
        memory::override_answer(&conn, second.log_id, false, t0()).unwrap(),
        OverrideResult::NotWrong
    );
    assert_eq!(
        memory::override_answer(&conn, 987_654, false, t0()).unwrap(),
        OverrideResult::NoLog
    );
    assert_eq!(memory::override_count(&conn).unwrap(), 0);
}

#[test]
fn saved_answer_makes_the_same_cloze_answer_correct_next_time() {
    let mut conn = imported();
    let kara = gid(&conn, "〜から");
    let cloze = stored(&conn, kara, cloze_json());
    planner::schedule_grammar_item(&conn, kara, "test", t0(), planner::local_day(t0())).unwrap();
    let card = memory::card_of(&conn, kara, Skill::Usage)
        .unwrap()
        .unwrap()
        .id;

    let typed = "冊子";
    let verdict = assessment::grade_exercise(&cloze, &Response::Typed(typed.into())).unwrap();
    assert!(!verdict.correct);
    let out = grade_usage_card(&mut conn, card, Grade::Again, t0());
    let m = mistake::record_wrong(
        &conn,
        &mistake::WrongAnswer {
            log_id: out.log_id,
            card_id: card,
            item_id: kara,
            exercise_id: Some(cloze.id),
            exercise_type: "cloze",
            given: &verdict.given,
            expected: &verdict.expected,
        },
        t0(),
    )
    .unwrap();

    let res = mistake::count_as_correct(&conn, out.log_id, true, t0()).unwrap();
    let CountOutcome::Done { saved_answer, .. } = res else {
        panic!("{res:?}");
    };
    assert!(saved_answer);
    assert_eq!(mistake::get(&conn, m).unwrap().unwrap().status, "cancelled");

    let reread = exercise::exercise(&conn, cloze.id).unwrap().unwrap();
    assert!(
        assessment::grade_exercise(&reread, &Response::Typed(typed.into()))
            .unwrap()
            .correct
    );
    // Các đáp án có sẵn vẫn đúng.
    assert!(
        assessment::grade_exercise(&reread, &Response::Typed("本".into()))
            .unwrap()
            .correct
    );
}

// ---------------------------------------------------------------------------------------------
// 5. Học từ lỗi sai

/// Ghi một câu sai trên thẻ «dùng trong câu» của `item`, trả (id dòng lỗi, id dòng nhật ký, id thẻ).
fn wrong_answer(
    conn: &mut Connection,
    item: i64,
    ex: &exercise::ExerciseRow,
    at: DateTime<Utc>,
) -> (i64, i64, i64) {
    planner::schedule_grammar_item(conn, item, "test", at, planner::local_day(at)).unwrap();
    let card = memory::card_of(conn, item, Skill::Usage)
        .unwrap()
        .unwrap()
        .id;
    let out = grade_usage_card(conn, card, Grade::Again, at);
    let m = mistake::record_wrong(
        conn,
        &mistake::WrongAnswer {
            log_id: out.log_id,
            card_id: card,
            item_id: item,
            exercise_id: Some(ex.id),
            exercise_type: ex.payload.kind(),
            given: "まで",
            expected: &exercise::expected_text(ex),
        },
        at,
    )
    .unwrap();
    (m, out.log_id, card)
}

#[test]
fn wrong_answer_is_recorded_pending_and_does_not_need_ai() {
    let mut conn = imported();
    let kara = gid(&conn, "〜から");
    let choice = stored(&conn, kara, choice_json());
    let (m, _, _) = wrong_answer(&mut conn, kara, &choice, t0());
    let row = mistake::get(&conn, m).unwrap().unwrap();
    assert_eq!(row.status, "pending");
    assert_eq!(row.given, "まで");
    assert_eq!(row.expected, "から");
    assert_eq!(row.category, None);
    // Việc phân tích được xếp để chạy ở nền, không chặn việc trả lời.
    let job: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM ai_job WHERE kind = ?1 AND status = 'pending'",
            [KIND_MISTAKE_ANALYSIS],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(job, 1);
    assert_eq!(mistake::count_by_status(&conn, "pending").unwrap(), 1);
}

#[tokio::test]
async fn confusing_two_patterns_links_them_queues_contrast_and_rechecks_next_day() {
    let db = shared();
    let (kara, node) = {
        let c = db.lock().unwrap();
        (gid(&c, "〜から"), gid(&c, "〜ので"))
    };
    let (m, choice_id) = {
        let mut c = db.lock().unwrap();
        let choice = stored(&c, kara, choice_json());
        let (m, _, _) = wrong_answer(&mut c, kara, &choice, t0());
        (m, choice.id)
    };
    let contrast_reply = json!({
        "explanation_vi": "“〜から” là lý do chủ quan, “〜ので” là lý do khách quan, lịch sự hơn.",
        "exercises": [
            {"about_id": kara, "exercise": choice_json()},
            {"about_id": node, "exercise": cloze_json()}
        ]
    })
    .to_string();
    let fake = ScriptedAi::new(move |req| match req.kind.as_str() {
        KIND_MISTAKE_ANALYSIS => Ok(json!({
            "category": "confusable",
            "cause_vi": "Nhầm “〜から” với “〜ので” khi nêu lý do.",
            "confused_pattern_id": node
        })
        .to_string()),
        KIND_GRAMMAR_CONTRAST => Ok(contrast_reply.clone()),
        other => panic!("việc lạ {other}"),
    });
    assert_eq!(drain(&db, &fake, t0(), 10).await, 2);

    let mut c = db.lock().unwrap();
    let row = mistake::get(&c, m).unwrap().unwrap();
    assert_eq!(row.status, "analyzed");
    assert_eq!(row.category.as_deref(), Some("confusable"));
    assert!(row.cause.unwrap().contains("Nhầm"));
    assert_eq!(row.confused_item_id, Some(node));
    assert_eq!(profile::error_count(&c, kara, "confusable").unwrap(), 1);

    // Hai mẫu được nối «dễ nhầm» cả hai chiều, có bài đối chiếu.
    assert!(content::has_link(&c, kara, node, LINK_CONFUSABLE).unwrap());
    assert!(content::has_link(&c, node, kara, LINK_CONFUSABLE).unwrap());
    assert!(grammar_content::contrast_note(&c, kara, node)
        .unwrap()
        .unwrap()
        .contains("khách quan"));
    assert_eq!(
        exercise::contrast_exercises(&c, kara, node).unwrap().len(),
        1
    );
    assert_eq!(
        exercise::contrast_exercises(&c, node, kara).unwrap().len(),
        1
    );

    // Câu kiểm tra lại hẹn sang ngày địa phương kế tiếp: cùng ngày chưa tới hạn, hôm sau thì tới.
    assert_eq!(recheck::open_count(&c).unwrap(), 1);
    let today = planner::local_day(t0());
    assert!(recheck::due(&c, today).unwrap().is_empty());
    let card = memory::card_of(&c, kara, Skill::Usage).unwrap().unwrap();
    let same_day = planner::exercise_for_on(&c, &card, today).unwrap();
    assert_eq!(
        same_day.recheck_id, None,
        "cùng ngày: chưa hỏi câu kiểm tra lại"
    );
    let tomorrow = today + Duration::days(1);
    let due = recheck::due(&c, tomorrow).unwrap();
    assert_eq!(due.len(), 1);
    assert_eq!((due[0].item_id, due[0].pair_item_id), (kara, node));
    let later = t0() + Duration::days(1);
    let q = planner::review_queue(&mut c, later, tomorrow, 50).unwrap();
    let first = q
        .cards
        .iter()
        .find(|k| k.item_id == kara && k.skill == "usage")
        .expect("hôm sau thẻ của mẫu phải có trong hàng ôn");

    // Hỏi bằng bài đối chiếu khi đã có; thẻ trả ra bài đúng mẫu và có recheck_id.
    let ex = planner::exercise_for_on(&c, first, tomorrow).unwrap();
    assert!(ex.recheck_id.is_some());
    let asked = exercise::exercise(&c, ex.exercise_id.unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(asked.purpose, exercise::PURPOSE_CONTRAST);
    assert_ne!(asked.id, choice_id);

    // Hỏi xong thì lần hẹn đóng, không hỏi lại.
    assert!(recheck::mark_done(&c, ex.recheck_id.unwrap(), kara, later).unwrap());
    assert!(recheck::due(&c, tomorrow).unwrap().is_empty());
}

#[tokio::test]
async fn count_as_correct_retracts_the_error_and_cancels_the_recheck() {
    let db = shared();
    let (kara, node) = {
        let c = db.lock().unwrap();
        (gid(&c, "〜から"), gid(&c, "〜ので"))
    };
    let (m, log_id) = {
        let mut c = db.lock().unwrap();
        let choice = stored(&c, kara, choice_json());
        let (m, log, _) = wrong_answer(&mut c, kara, &choice, t0());
        (m, log)
    };
    {
        let c = db.lock().unwrap();
        let applied = mistake::apply_analysis(
            &c,
            m,
            &Analysis {
                category: "confusable".into(),
                cause_vi: "Nhầm hai mẫu.".into(),
                confused_pattern_id: Some(node),
            },
            t0(),
        )
        .unwrap();
        assert!(
            matches!(
                applied,
                Applied::Analyzed {
                    confusable_linked: true,
                    ..
                }
            ),
            "{applied:?}"
        );
        assert_eq!(recheck::open_count(&c).unwrap(), 1);
        assert_eq!(profile::error_count(&c, kara, "confusable").unwrap(), 1);

        let out = mistake::count_as_correct(&c, log_id, false, t0()).unwrap();
        assert!(matches!(out, CountOutcome::Done { .. }), "{out:?}");
        assert_eq!(profile::error_count(&c, kara, "confusable").unwrap(), 0);
        assert_eq!(recheck::open_count(&c).unwrap(), 0);
        assert_eq!(mistake::get(&c, m).unwrap().unwrap().status, "cancelled");
        // Phân tích đến muộn cho dòng đã sửa: không ghi gì.
        let late = mistake::apply_analysis(
            &c,
            m,
            &Analysis {
                category: "meaning".into(),
                cause_vi: "x".into(),
                confused_pattern_id: None,
            },
            t0(),
        )
        .unwrap();
        assert_eq!(late, Applied::Skipped);
        assert_eq!(profile::error_count(&c, kara, "meaning").unwrap(), 0);
    }
}

#[tokio::test]
async fn three_errors_in_the_same_category_queue_exactly_one_reexplain_that_keeps_the_original() {
    let db = shared();
    let kara = {
        let c = db.lock().unwrap();
        let kara = gid(&c, "〜から");
        content::edit_field(
            &c,
            kara,
            content::FIELD_EXPLANATION_VI,
            &json!("Giải thích gốc của sếp."),
            &now_s(),
        )
        .unwrap()
        .unwrap();
        kara
    };
    let analysis = |category: &str| Analysis {
        category: category.into(),
        cause_vi: "Quên vị trí trợ từ.".into(),
        confused_pattern_id: None,
    };
    let mut ms = Vec::new();
    {
        let mut c = db.lock().unwrap();
        let choice = stored(&c, kara, choice_json());
        for i in 0..4 {
            let at = t0() + Duration::days(i);
            // Mỗi lần sai trên thẻ riêng của lần đó: dùng cùng thẻ, mỗi lượt là một dòng nhật ký.
            let (m, _, _) = wrong_answer(&mut c, kara, &choice, at);
            ms.push(m);
        }
    }
    {
        let c = db.lock().unwrap();
        let a1 = mistake::apply_analysis(&c, ms[0], &analysis("particle"), t0()).unwrap();
        let a2 = mistake::apply_analysis(&c, ms[1], &analysis("particle"), t0()).unwrap();
        assert!(
            matches!(
                a1,
                Applied::Analyzed {
                    error_count: 1,
                    reexplain_queued: false,
                    ..
                }
            ),
            "{a1:?}"
        );
        assert!(
            matches!(
                a2,
                Applied::Analyzed {
                    error_count: 2,
                    reexplain_queued: false,
                    ..
                }
            ),
            "{a2:?}"
        );
        let n: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM ai_job WHERE kind = ?1",
                [KIND_GRAMMAR_REEXPLAIN],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 0, "chưa đủ 3 lần");
        let a3 = mistake::apply_analysis(&c, ms[2], &analysis("particle"), t0()).unwrap();
        assert!(
            matches!(
                a3,
                Applied::Analyzed {
                    error_count: 3,
                    reexplain_queued: true,
                    ..
                }
            ),
            "{a3:?}"
        );
        // Lần thứ tư cùng nhóm: vẫn chỉ một việc giảng lại cho (mẫu, nhóm).
        mistake::apply_analysis(&c, ms[3], &analysis("particle"), t0()).unwrap();
        let n: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM ai_job WHERE kind = ?1",
                [KIND_GRAMMAR_REEXPLAIN],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1);
        // Bốn phân tích ở trên được ghi tay thay cho việc AI nền: gỡ bốn việc phân tích mà
        // `record_wrong` đã xếp sẵn, để `drain` dưới đây chỉ chạy việc giảng lại.
        let removed = c
            .execute(
                "DELETE FROM ai_job WHERE kind = ?1",
                [KIND_MISTAKE_ANALYSIS],
            )
            .unwrap();
        assert_eq!(removed, 4);
    }
    let fake = ScriptedAi::new(|req| {
        assert_eq!(req.kind, KIND_GRAMMAR_REEXPLAIN);
        assert!(
            req.prompt.contains("Quên vị trí trợ từ."),
            "cách giảng lại phải dựa vào nguyên nhân đã ghi"
        );
        Ok(
            json!({"explanation_alt_vi": "Hãy nghĩ “から” như dấu “vì thế” đặt ngay sau lý do."})
                .to_string(),
        )
    });
    assert_eq!(drain(&db, &fake, t0() + Duration::days(5), 5).await, 1);
    let c = db.lock().unwrap();
    let b = grammar_content::brief(&c, kara).unwrap().unwrap();
    let orig = b.explanation_vi.unwrap();
    assert_eq!(
        (orig.value.as_str(), orig.origin.as_str()),
        ("Giải thích gốc của sếp.", "manual")
    );
    let alt = b.explanation_alt.unwrap();
    assert!(alt.value.contains("vì thế"));
    assert_eq!(alt.origin, "ai");
}

#[tokio::test]
async fn analysis_with_a_pattern_outside_the_store_is_rejected() {
    let db = shared();
    let kara = {
        let mut c = db.lock().unwrap();
        let kara = gid(&c, "〜から");
        let choice = stored(&c, kara, choice_json());
        wrong_answer(&mut c, kara, &choice, t0());
        kara
    };
    let fake = ScriptedAi::new(|_| {
        Ok(
            json!({"category": "confusable", "cause_vi": "x", "confused_pattern_id": 999999})
                .to_string(),
        )
    });
    let out = ai::run_once(&db, &fake, t0()).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Failed { .. }), "{out:?}");
    {
        let c = db.lock().unwrap();
        assert_eq!(profile::error_count(&c, kara, "confusable").unwrap(), 0);
        assert_eq!(mistake::count_by_status(&c, "pending").unwrap(), 1);
    }
    // Nhóm lỗi ngoài danh sách cố định cũng bị bỏ.
    let fake = ScriptedAi::new(|_| {
        Ok(json!({"category": "tự bịa", "cause_vi": "x", "confused_pattern_id": null}).to_string())
    });
    let out = ai::run_once(&db, &fake, t0() + Duration::hours(1))
        .await
        .unwrap();
    // Việc đang chờ thử lại (15 phút): tới lượt thì gọi và vẫn bị bỏ.
    assert!(matches!(out, Some(RunOutcome::Failed { .. })), "{out:?}");
}

#[tokio::test]
async fn app_keeps_working_with_ai_off() {
    let db = shared();
    let kara = {
        let c = db.lock().unwrap();
        gid(&c, "〜から")
    };
    {
        let c = db.lock().unwrap();
        // Bài do sếp tự thêm vẫn chấm được khi AI tắt.
        let row = stored(&c, kara, choice_json());
        assert!(
            assessment::grade_exercise(&row, &Response::Choice("から".into()))
                .unwrap()
                .correct
        );
        ai::enqueue_grammar(&c, kara, t0(), false).unwrap();
    }
    let off = ScriptedAi::failing();
    drain(&db, &off, t0(), 2).await;
    let c = db.lock().unwrap();
    // Việc AI lỗi thì chờ thử lại; mẫu, thẻ và bài đã có vẫn dùng được.
    assert!(grammar_content::brief(&c, kara).unwrap().is_some());
    assert!(
        planner::schedule_grammar_item(&c, kara, "test", t0(), planner::local_day(t0())).unwrap()
    );
    let card = memory::card_of(&c, kara, Skill::Usage).unwrap().unwrap();
    let ex = planner::exercise_for_on(&c, &card, planner::local_day(t0())).unwrap();
    assert!(ex.kind == "flip" || ex.exercise_id.is_some());
}

// ---------------------------------------------------------------------------------------------
// Vòng 2: sửa theo review

fn confusable_analysis(node: i64) -> Analysis {
    Analysis {
        category: "confusable".into(),
        cause_vi: "Nhầm hai mẫu.".into(),
        confused_pattern_id: Some(node),
    }
}

#[test]
fn quick_pack_includes_a_due_recheck_even_when_the_fsrs_card_is_not_due() {
    let mut conn = imported();
    let (kara, node) = (gid(&conn, "〜から"), gid(&conn, "〜ので"));
    let choice = stored(&conn, kara, choice_json());
    let (m, _, card) = wrong_answer(&mut conn, kara, &choice, t0());
    mistake::apply_analysis(&conn, m, &confusable_analysis(node), t0()).unwrap();
    // Sau đó ôn đúng và thẻ được hẹn xa: lịch FSRS không đến hạn vào ngày mai.
    grade_usage_card(&mut conn, card, Grade::Easy, t0() + Duration::hours(1));

    let later = t0() + Duration::days(1);
    let tomorrow = planner::local_day(later);
    assert!(
        !memory::due_cards(&conn, later)
            .unwrap()
            .iter()
            .any(|c| c.id == card),
        "điều kiện của test: thẻ chưa đến hạn FSRS"
    );
    assert_eq!(recheck::due(&conn, tomorrow).unwrap().len(), 1);

    let pack = quick::build_pack(&mut conn, later, tomorrow).unwrap();
    assert!(
        pack.cards.iter().any(|c| c.id == card),
        "gói 5 phút phải có câu kiểm tra lại"
    );
    let q = planner::review_queue(&mut conn, later, tomorrow, 50).unwrap();
    assert!(
        q.cards.iter().any(|c| c.id == card),
        "Ôn tập cũng có (cùng quy tắc)"
    );
}

#[tokio::test]
async fn count_as_correct_retracts_the_ai_confusable_link_and_skips_the_pending_contrast() {
    let db = shared();
    let (kara, node) = {
        let c = db.lock().unwrap();
        (gid(&c, "〜から"), gid(&c, "〜ので"))
    };
    let log_id = {
        let mut c = db.lock().unwrap();
        let choice = stored(&c, kara, choice_json());
        let (m, log, _) = wrong_answer(&mut c, kara, &choice, t0());
        let applied = mistake::apply_analysis(&c, m, &confusable_analysis(node), t0()).unwrap();
        assert!(
            matches!(
                applied,
                Applied::Analyzed {
                    confusable_linked: true,
                    ..
                }
            ),
            "{applied:?}"
        );
        assert!(content::has_link(&c, kara, node, LINK_CONFUSABLE).unwrap());
        log
    };
    {
        let c = db.lock().unwrap();
        mistake::count_as_correct(&c, log_id, false, t0()).unwrap();
        assert!(!content::has_link(&c, kara, node, LINK_CONFUSABLE).unwrap());
        assert!(!content::has_link(&c, node, kara, LINK_CONFUSABLE).unwrap());
    }
    // Việc soạn bài đối chiếu đã xếp trước đó chạy sau: không lưu gì vì căn cứ đã bị thu hồi.
    let contrast_reply = json!({
        "explanation_vi": "“〜から” là lý do chủ quan, “〜ので” là lý do khách quan.",
        "exercises": [
            {"about_id": kara, "exercise": choice_json()},
            {"about_id": node, "exercise": cloze_json()}
        ]
    })
    .to_string();
    let fake = ScriptedAi::new(move |req| match req.kind.as_str() {
        KIND_GRAMMAR_CONTRAST => Ok(contrast_reply.clone()),
        _ => Ok(json!({
            "category": "confusable",
            "cause_vi": "x",
            "confused_pattern_id": node
        })
        .to_string()),
    });
    drain(&db, &fake, t0(), 10).await;
    {
        let c = db.lock().unwrap();
        assert!(grammar_content::contrast_note(&c, kara, node)
            .unwrap()
            .is_none());
        assert!(exercise::contrast_exercises(&c, kara, node)
            .unwrap()
            .is_empty());
        assert!(!content::has_link(&c, kara, node, LINK_CONFUSABLE).unwrap());
    }

    // Sau đó sếp thật sự nhầm cùng cặp: việc đối chiếu đã bị bỏ qua lần trước phải xếp lại và soạn.
    {
        let mut c = db.lock().unwrap();
        let choice = stored(&c, kara, choice_json());
        let (m, _, _) = wrong_answer(&mut c, kara, &choice, t0() + Duration::hours(3));
        let applied =
            mistake::apply_analysis(&c, m, &confusable_analysis(node), t0() + Duration::hours(3))
                .unwrap();
        assert!(
            matches!(
                applied,
                Applied::Analyzed {
                    confusable_linked: true,
                    ..
                }
            ),
            "{applied:?}"
        );
    }
    drain(&db, &fake, t0() + Duration::hours(3), 10).await;
    let c = db.lock().unwrap();
    assert!(grammar_content::contrast_note(&c, kara, node)
        .unwrap()
        .is_some());
    assert!(!exercise::contrast_exercises(&c, kara, node)
        .unwrap()
        .is_empty());
}

#[test]
fn count_as_correct_keeps_a_manual_confusable_link_or_one_backed_by_another_mistake() {
    let mut conn = imported();
    let (kara, node) = (gid(&conn, "〜から"), gid(&conn, "〜ので"));
    let choice = stored(&conn, kara, choice_json());

    // Sếp tự nối trước: lỗi bị sửa chấm oan không làm mất liên kết của sếp.
    grammar_content::add_manual_link(&conn, kara, node, LINK_CONFUSABLE, &now_s())
        .unwrap()
        .unwrap();
    let (m, log, _) = wrong_answer(&mut conn, kara, &choice, t0());
    mistake::apply_analysis(&conn, m, &confusable_analysis(node), t0()).unwrap();
    mistake::count_as_correct(&conn, log, false, t0()).unwrap();
    assert!(content::has_link(&conn, kara, node, LINK_CONFUSABLE).unwrap());
    assert!(content::has_link(&conn, node, kara, LINK_CONFUSABLE).unwrap());
}

#[test]
fn count_as_correct_keeps_the_ai_link_when_another_mistake_backs_it() {
    let mut conn = imported();
    let (kara, node) = (gid(&conn, "〜から"), gid(&conn, "〜ので"));
    let choice = stored(&conn, kara, choice_json());
    let (m1, log1, _) = wrong_answer(&mut conn, kara, &choice, t0());
    let (m2, _, _) = wrong_answer(&mut conn, kara, &choice, t0() + Duration::hours(1));
    mistake::apply_analysis(&conn, m1, &confusable_analysis(node), t0()).unwrap();
    mistake::apply_analysis(
        &conn,
        m2,
        &confusable_analysis(node),
        t0() + Duration::hours(1),
    )
    .unwrap();
    // Lượt đầu không còn là lượt mới nhất của thẻ nên không sửa được; kiểm trực tiếp phần thu hồi
    // bằng cách sửa lượt mới nhất (m2): m1 vẫn làm căn cứ.
    let log2: i64 = mistake::get(&conn, m2).unwrap().unwrap().log_id;
    assert_ne!(log1, log2);
    mistake::count_as_correct(&conn, log2, false, t0() + Duration::hours(2)).unwrap();
    assert!(content::has_link(&conn, kara, node, LINK_CONFUSABLE).unwrap());
}

#[tokio::test]
async fn regenerate_keeps_exercises_the_boss_saved_an_answer_for() {
    let db = shared();
    let kara = {
        let c = db.lock().unwrap();
        gid(&c, "〜から")
    };
    let (cloze_id, choice_id) = {
        let mut c = db.lock().unwrap();
        let cloze = stored(&c, kara, cloze_json());
        let choice = stored(&c, kara, choice_json());
        let (_, log, _) = wrong_answer(&mut c, kara, &cloze, t0());
        let res = mistake::count_as_correct(&c, log, true, t0()).unwrap();
        assert!(
            matches!(
                res,
                CountOutcome::Done {
                    saved_answer: true,
                    ..
                }
            ),
            "{res:?}"
        );
        (cloze.id, choice.id)
    };
    let fake = ScriptedAi::new(move |req| match req.kind.as_str() {
        KIND_GRAMMAR_ENRICH => Ok(enrich_reply(&[])),
        KIND_GRAMMAR_EXERCISES => Ok(exercises_reply()),
        _ => Ok(
            json!({"category": "other", "cause_vi": "x", "confused_pattern_id": null}).to_string(),
        ),
    });
    {
        let c = db.lock().unwrap();
        ai::enqueue_grammar(&c, kara, t0() + Duration::hours(1), true).unwrap();
    }
    drain(&db, &fake, t0() + Duration::hours(1), 6).await;
    let c = db.lock().unwrap();
    let ids: Vec<i64> = exercise::practice_exercises(&c, kara)
        .unwrap()
        .iter()
        .map(|r| r.id)
        .collect();
    assert!(
        ids.contains(&cloze_id),
        "bài có đáp án sếp lưu phải được giữ: {ids:?}"
    );
    assert!(
        !ids.contains(&choice_id),
        "bài AI chưa có đáp án sếp lưu được thay bằng bài mới"
    );
    // Lần soạn mới cũng sinh lại đúng câu điền đó: chỉ còn một bản, là bản có đáp án đã lưu.
    let clozes = exercise::practice_exercises(&c, kara)
        .unwrap()
        .into_iter()
        .filter(|r| r.payload.kind() == "cloze")
        .count();
    assert_eq!(clozes, 1, "không được có hai câu điền cùng đề");
    for r in exercise::practice_exercises(&c, kara).unwrap() {
        if r.payload.kind() == "cloze" {
            let g = assessment::grade_exercise(&r, &Response::Typed("まで".into())).unwrap();
            assert!(
                g.correct,
                "đáp án sếp đã lưu phải đúng trên mọi câu đang hiển thị"
            );
        }
    }
    let kept = exercise::exercise(&c, cloze_id).unwrap().unwrap();
    assert!(
        assessment::grade_exercise(&kept, &Response::Typed("まで".into()))
            .unwrap()
            .correct
    );
}

#[test]
fn prompt_key_follows_what_the_learner_sees() {
    let key = |v: Value| serde_json::from_value::<Payload>(v).unwrap().prompt_key();
    // Câu sắp xếp: cùng gợi ý và cùng các mảnh, khác thứ tự mẫu → cùng đề.
    let mut shuffled = ordering_json();
    shuffled["sentence"] = json!("すしを私は食べたいです。");
    shuffled["pieces"] = json!(["すしを", "私は", "食べたい", "です。"]);
    shuffled["alt_orders"] = json!([]);
    // Bản đảo phải đúng khuôn (qua được bước kiểm trước khi lưu) thì phép so trùng mới có nghĩa.
    exercise::validate_payload(&serde_json::from_value(shuffled.clone()).unwrap()).unwrap();
    assert_eq!(key(ordering_json()), key(shuffled));
    // Khác gợi ý hoặc khác mảnh → đề khác.
    let mut other_hint = ordering_json();
    other_hint["hint_vi"] = json!("Sắp xếp thành câu khác.");
    assert_ne!(key(ordering_json()), key(other_hint));
    // Câu điền: cùng câu khung nhưng gợi ý khác → đề khác.
    let mut other = cloze_json();
    other["hint_vi"] = json!("Điền danh từ khác.");
    assert_ne!(key(cloze_json()), key(other));
    assert_eq!(key(cloze_json()), key(cloze_json()));
}

#[test]
fn a_removed_manual_link_is_not_added_back_by_ai() {
    let conn = imported();
    let (kara, desu, node) = (
        gid(&conn, "〜から"),
        gid(&conn, "〜は〜です"),
        gid(&conn, "〜ので"),
    );
    grammar_content::add_manual_link(&conn, kara, desu, LINK_PREREQUISITE, &now_s())
        .unwrap()
        .unwrap();
    assert!(grammar_content::remove_link(&conn, kara, desu, LINK_PREREQUISITE, &now_s()).unwrap());
    grammar_content::set_ai_recommended(&conn, kara, &[desu], &now_s())
        .unwrap()
        .unwrap();
    assert!(grammar_content::linked(&conn, kara, LINK_PREREQUISITE)
        .unwrap()
        .is_empty());
    // Sếp đã gỡ «cần biết trước»: AI cũng không đề xuất lại thành «nên học trước».
    assert!(
        grammar_content::linked(&conn, kara, LINK_RECOMMENDED_BEFORE)
            .unwrap()
            .is_empty()
    );

    grammar_content::add_manual_link(&conn, kara, node, LINK_CONFUSABLE, &now_s())
        .unwrap()
        .unwrap();
    assert!(grammar_content::remove_link(&conn, kara, node, LINK_CONFUSABLE, &now_s()).unwrap());
    assert!(!grammar_content::add_ai_confusable(&conn, kara, node, &now_s()).unwrap());
    // Sếp thêm lại thì được (bỏ dấu «đã gỡ»).
    grammar_content::add_manual_link(&conn, kara, desu, LINK_PREREQUISITE, &now_s())
        .unwrap()
        .unwrap();
    assert_eq!(
        grammar_content::linked(&conn, kara, LINK_PREREQUISITE)
            .unwrap()
            .len(),
        1
    );
}

/// Soạn thêm: bài mới được thêm vào, bài đang dùng giữ nguyên; bài cũ không có phản hồi nhường chỗ khi đã
/// đủ bài có phản hồi.
#[tokio::test]
async fn topping_up_adds_exercises_and_keeps_the_ones_in_use() {
    let db = shared();
    let kara = gid(&db.lock().unwrap(), "〜から");
    let with_feedback = |v: Value, i: usize| {
        let mut v = v;
        v["feedback_vi"] = json!(format!("Vì から nêu lý do ({i})."));
        v
    };
    let reply = {
        let mut all = vec![
            with_feedback(ordering_json(), 0),
            with_feedback(matching_json(), 1),
        ];
        for (i, stem) in [
            "寒い＿＿、窓を閉めます。",
            "時間がない＿＿、急ぎます。",
            "おいしい＿＿、よく食べます。",
        ]
        .into_iter()
        .enumerate()
        {
            all.push(with_feedback(
                json!({"type": "choice", "stem": stem, "hint_vi": "g", "correct": "から",
                       "distractors": ["まで", "より", "を"]}),
                i + 2,
            ));
        }
        json!({"exercises": all}).to_string()
    };
    let old: Vec<i64> = {
        let c = db.lock().unwrap();
        let now = db::ts(t0());
        memory::create_card_if_missing(&c, kara, memory::Skill::Usage, t0()).unwrap();
        let add = |v: Value| {
            let p = serde_json::from_value(v).unwrap();
            exercise::insert_exercise(&c, kara, "practice", None, &p, "ai", &now).unwrap()
        };
        let plain = add(choice_json());
        let explained = add(with_feedback(
            json!({"type": "choice", "stem": "暗い＿＿、電気をつけます。", "hint_vi": "g",
                   "correct": "から", "distractors": ["まで", "より", "を"]}),
            9,
        ));
        assert!(ai::top_up_practice(&c, kara, t0()).unwrap());
        vec![plain, explained]
    };
    let fake = ScriptedAi::new(move |_| Ok(reply.clone()));
    assert_eq!(drain(&db, &fake, t0(), 3).await, 1);
    let c = db.lock().unwrap();
    let ids: Vec<i64> = exercise::practice_exercises(&c, kara)
        .unwrap()
        .iter()
        .map(|r| r.id)
        .collect();
    assert!(ids.contains(&old[1]), "bài tốt đang dùng phải còn: {ids:?}");
    assert!(
        !ids.contains(&old[0]),
        "bài cũ không có phản hồi nhường chỗ"
    );
    assert_eq!(ids.len(), 6);
}
