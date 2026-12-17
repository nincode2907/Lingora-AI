//! Self-correcting Learning System (nhanxet 14/12/2026 vòng sau): cổng kiểm chất lượng bằng code cho
//! bài có hai đáp án cùng đúng, rà lại bài đã lưu, «Bài này có vấn đề?» (gỡ bài, vô hiệu lượt trả lời,
//! dựng lại lịch FSRS từ các lượt hợp lệ) và ảnh chụp dự báo của Living Roadmap.

mod common;

use std::path::Path;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use common::t0;
use lingora::ai::knowledge_check::{ambiguous_exercise, sweep_stored};
use lingora::ai::schema::KIND_GRAMMAR_EXERCISES;
use lingora::assessment::mistake::{self, ReportRejected};
use lingora::content::exercise::{self, Payload};
use lingora::content::import::{import_all, SourcePaths};
use lingora::content::{self, KIND_GRAMMAR, LANG_JA};
use lingora::memory::{self, Answer, Grade, Skill};
use lingora::planner::roadmap::living::{self, ForecastSnapshot, FORECAST_VERSION};
use lingora::{ai, db, planner};
use rusqlite::Connection;
use serde_json::{json, Value};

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

fn payload(v: Value) -> Payload {
    serde_json::from_value(v).unwrap()
}

fn store(conn: &Connection, item: i64, v: Value) -> i64 {
    let p = payload(v);
    exercise::validate_payload(&p).unwrap();
    exercise::insert_exercise(
        conn,
        item,
        exercise::PURPOSE_PRACTICE,
        None,
        &p,
        "ai",
        &db::ts(t0()),
    )
    .unwrap()
}

fn correction(pieces: &[&str], wrong: usize, answer: &str) -> Value {
    json!({
        "type": "correction",
        "hint_vi": "Em gái tôi ăn cơm.",
        "pieces": pieces,
        "wrong_index": wrong,
        "answers": [answer]
    })
}

fn choice(stem: &str, correct: &str, distractors: &[&str]) -> Value {
    json!({
        "type": "choice",
        "stem": stem,
        "hint_vi": "Chọn trợ từ.",
        "correct": correct,
        "distractors": distractors
    })
}

// ---------------------------------------------------------------------------------------------
// 1. Content Quality Gate (tầng ngữ nghĩa bằng code)

#[test]
fn a_correction_that_only_swaps_wa_and_ga_is_not_a_real_error() {
    let swap = payload(correction(
        &["いもうとは", "ごはんを", "食べます。"],
        0,
        "いもうとが",
    ));
    let why = ambiguous_exercise(&swap).expect("đổi は thành が không phải lỗi thật");
    assert!(why.contains("không thật sự sai"), "{why}");
    let bare = payload(correction(&["わたし", "が", "日本人です。"], 1, "は"));
    assert!(ambiguous_exercise(&bare).is_some());
    // に→へ chỉ đích đến của động từ di chuyển cũng vậy; から→ので chỉ nguyên nhân cũng vậy.
    let motion = payload(correction(&["学校", "に", "行きます。"], 1, "へ"));
    assert!(ambiguous_exercise(&motion).is_some());
    let cause = payload(correction(&["雨だ", "から", "行きません。"], 1, "ので"));
    assert!(ambiguous_exercise(&cause).is_some());

    // Sửa を thành に với động từ gửi mà không nhận へ: mơ hồ.
    let send = payload(correction(
        &["妹は", "母を", "はがきを", "送ります。"],
        1,
        "母に",
    ));
    assert!(ambiguous_exercise(&send).is_some());
    // Sửa を thành は mà không nhận が (cũng đúng khi không có ngữ cảnh): mơ hồ; ghi cả hai thì được.
    let topic = payload(correction(&["妹", "を", "パン", "食べます。"], 1, "は"));
    assert!(ambiguous_exercise(&topic).is_some());
    let both = payload(json!({
        "type": "correction", "hint_vi": "Em gái ăn bánh mì.",
        "pieces": ["妹", "を", "パン", "食べます。"], "wrong_index": 1, "answers": ["は", "が"]
    }));
    assert_eq!(ambiguous_exercise(&both), None);

    // Lỗi thật vẫn được: を → へ, に → で (nơi diễn ra hành động).
    let real = payload(json!({
        "type": "correction", "hint_vi": "Tôi đi thư viện.",
        "pieces": ["図書館", "を", "行きます。"], "wrong_index": 1, "answers": ["へ", "に"]
    }));
    assert_eq!(ambiguous_exercise(&real), None);
    let place = payload(correction(&["台所", "に", "料理します。"], 1, "で"));
    assert_eq!(ambiguous_exercise(&place), None);
    // Có ngữ cảnh (câu hỏi だれが) thì は sai thật.
    let ctx = payload(correction(
        &["だれが来ましたか。", "田中さんは", "来ました。"],
        1,
        "田中さんが",
    ));
    assert_eq!(ambiguous_exercise(&ctx), None);
}

#[test]
fn wa_or_ga_choices_need_context_to_have_one_answer() {
    let bare = payload(choice("わたし＿＿学生です。", "は", &["が", "を", "に"]));
    assert!(ambiguous_exercise(&bare).is_some());
    let asked = payload(choice(
        "誰がご飯を食べますか。妹＿＿ご飯を食べます。",
        "が",
        &["は", "を", "に"],
    ));
    assert_eq!(ambiguous_exercise(&asked), None);
    // Một câu trọn vẹn đứng trước cũng là ngữ cảnh (は đối chiếu, nối chủ đề).
    let before = payload(json!({
        "type": "cloze", "stem": "わたしは学生です。先生＿＿学生です。", "hint_vi": "…", "answers": ["は"]
    }));
    assert_eq!(ambiguous_exercise(&before), None);
    // Không có trợ từ còn lại làm phương án nhiễu thì không mơ hồ.
    let fine = payload(choice("わたし＿＿学生です。", "は", &["を", "に", "で"]));
    assert_eq!(ambiguous_exercise(&fine), None);
    // に chỉ thời điểm với động từ di chuyển: へ sai thật.
    let time = payload(choice(
        "７時＿＿学校へ行きます。",
        "に",
        &["へ", "を", "で"],
    ));
    assert_eq!(ambiguous_exercise(&time), None);
    let dest = payload(choice(
        "あした、京都＿＿行きます。",
        "へ",
        &["に", "を", "は"],
    ));
    assert!(ambiguous_exercise(&dest).is_some());
    // Trả lời câu hỏi だれが mà đáp án là は: sai.
    let focus = payload(choice(
        "「だれが来ますか。」「妹＿＿来ます。」",
        "は",
        &["を", "に", "へ"],
    ));
    assert!(ambiguous_exercise(&focus).is_some());
    // Câu điền へ với động từ di chuyển: phải nhận cả に.
    let fly = payload(json!({
        "type": "cloze", "stem": "鳥が空＿＿飛んでいきました。", "hint_vi": "…", "answers": ["へ"]
    }));
    assert!(ambiguous_exercise(&fly).is_some());
    // Người nhận của động từ gửi, viết: に và へ đều được.
    let letter = payload(choice(
        "友だち＿＿手紙を書きます。",
        "に",
        &["へ", "を", "は"],
    ));
    assert!(ambiguous_exercise(&letter).is_some());
    // Câu điền は/が không ngữ cảnh mà answers chỉ có một: mơ hồ; ghi cả hai thì được.
    let cloze = payload(json!({
        "type": "cloze", "stem": "ねこ＿＿います。", "hint_vi": "Có con mèo.", "answers": ["が"]
    }));
    assert!(ambiguous_exercise(&cloze).is_some());
    let both = payload(json!({
        "type": "cloze", "stem": "ねこ＿＿います。", "hint_vi": "Có con mèo.", "answers": ["が", "は"]
    }));
    assert_eq!(ambiguous_exercise(&both), None);
}

#[test]
fn verbs_of_passing_through_accept_wo_for_the_route() {
    // 空を飛ぶ: を chỉ đường đi qua, nên bài chỉ nhận へ/に là thiếu đáp án.
    let sky = payload(json!({
        "type": "cloze", "stem": "鳥が空＿＿飛びます。", "hint_vi": "…", "answers": ["へ", "に"]
    }));
    let why = ambiguous_exercise(&sky).expect("を cũng đúng");
    assert!(why.contains("を"), "{why}");
    let with_wo = payload(json!({
        "type": "cloze", "stem": "鳥が空＿＿飛びます。", "hint_vi": "…", "answers": ["へ", "に", "を"]
    }));
    assert_eq!(ambiguous_exercise(&with_wo), None);
    // Chọn へ mà phương án nhiễu có を, động từ 渡る: mơ hồ.
    let bridge = payload(choice("橋＿＿渡ります。", "へ", &["を", "が", "で"]));
    assert!(ambiguous_exercise(&bridge).is_some());
    // 歩いて行く: đi bộ chỉ cách đi, chỗ trống là đích đến; を là phương án nhiễu sai.
    let walk = payload(choice("駅＿＿歩いて行きます。", "へ", &["を", "は", "が"]));
    assert_eq!(ambiguous_exercise(&walk), None);
    // Nhưng 公園＿＿歩きます thì を đúng.
    let park = payload(choice("公園＿＿歩きます。", "に", &["を", "は", "が"]));
    assert!(ambiguous_exercise(&park).is_some());
    // Sửa 空を飛ぶ thành 空へ飛ぶ: câu gốc không sai.
    let not_wrong = payload(correction(&["鳥が", "空を", "飛びます。"], 1, "空へ"));
    assert!(ambiguous_exercise(&not_wrong)
        .unwrap()
        .contains("không thật sự sai"));
    // Lỗi thật (空が飛びます) sửa thành へ: phải nhận cả を.
    let fix = payload(correction(&["鳥が", "空が", "飛びます。"], 1, "空へ"));
    assert!(ambiguous_exercise(&fix).is_some());
    // Không có động từ đi qua thì không đụng.
    let go = payload(choice("学校＿＿行きます。", "へ", &["を", "で", "が"]));
    assert_eq!(ambiguous_exercise(&go), None);
}

#[test]
fn ai_results_with_an_ambiguous_exercise_are_rejected() {
    let mut first = choice(
        "雨が降っている＿＿、出かけません。",
        "から",
        &["まで", "より", "へ"],
    );
    first["assessment_intent"] = json!("target_pattern");
    let v = json!({"exercises": [
        first,
        correction(&["いもうとは", "ごはんを", "食べます。"], 0, "いもうとが"),
        {"type": "ordering", "hint_vi": "Tôi ăn cơm.", "sentence": "私はご飯を食べます。",
         "pieces": ["私は", "ご飯を", "食べます。"]}
    ]});
    let err = ai::schema::validate_grammar_exercises("〜から（because）", v).unwrap_err();
    assert!(err.contains("bài 2"), "{err}");
}

#[test]
fn sweeping_stored_exercises_retires_only_ambiguous_ones_once() {
    let conn = imported();
    let kara = gid(&conn, "〜から");
    let bad = store(
        &conn,
        kara,
        correction(&["いもうとは", "ごはんを", "食べます。"], 0, "いもうとが"),
    );
    let good = store(
        &conn,
        kara,
        choice(
            "雨が降っている＿＿、出かけません。",
            "から",
            &["まで", "より", "へ"],
        ),
    );
    // Bài sếp đã thêm đáp án («tính là đúng và nhớ câu này») thì sếp đã xem: không đụng.
    let kept = store(
        &conn,
        kara,
        choice("わたし＿＿学生です。", "は", &["が", "を", "に"]),
    );
    exercise::add_extra_answer(&conn, kept, "が", &db::ts(t0())).unwrap();

    let sweep = sweep_stored(&conn, t0()).unwrap();
    assert_eq!(sweep.retired, vec![(bad, kara)]);
    assert!(exercise::exercise(&conn, bad).unwrap().unwrap().retired);
    assert!(!exercise::exercise(&conn, good).unwrap().unwrap().retired);
    assert!(!exercise::exercise(&conn, kept).unwrap().unwrap().retired);
    let issues = exercise::confirmed_issues(&conn, kara, 10).unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].0.id, bad);
    // Chạy lại không gỡ thêm, không ghi thêm.
    assert!(sweep_stored(&conn, t0()).unwrap().retired.is_empty());
    assert_eq!(
        exercise::confirmed_issues(&conn, kara, 10).unwrap().len(),
        1
    );
}

// ---------------------------------------------------------------------------------------------
// 2. «Bài này có vấn đề?»: vô hiệu lượt trả lời, dựng lại lịch từ các lượt hợp lệ

fn grade(conn: &mut Connection, card: i64, g: Grade, at: DateTime<Utc>) -> memory::AnswerOutcome {
    let a = Answer {
        grade: g,
        shown_at: at,
        response_ms: 4000,
        exercise_type: "correction".into(),
        session_id: None,
    };
    memory::answer(conn, card, &a, at).unwrap().unwrap()
}

fn usage_card(conn: &Connection, item: i64) -> i64 {
    planner::schedule_grammar_item(conn, item, "test", t0(), planner::local_day(t0())).unwrap();
    memory::card_of(conn, item, Skill::Usage)
        .unwrap()
        .unwrap()
        .id
}

#[test]
fn reporting_a_bad_exercise_voids_that_answer_and_replays_the_later_valid_ones() {
    let mut conn = imported();
    let kara = gid(&conn, "〜から");
    let ex = store(
        &conn,
        kara,
        correction(&["雨だ", "まで", "行きません。"], 1, "から"),
    );
    let card = usage_card(&conn, kara);
    // Thẻ đối chứng: cùng lịch xuất phát, chỉ có hai lượt hợp lệ (08:05 «Được», 12:00 «Được»).
    let twin_item = gid(&conn, "〜たい");
    let twin = usage_card(&conn, twin_item);

    // 08:00 bài sai đề bị chấm «Quên»; 08:05 và 12:00 trả lời đúng bài khác.
    let bad = grade(&mut conn, card, Grade::Again, t0());
    mistake::record_wrong(
        &conn,
        &mistake::WrongAnswer {
            log_id: bad.log_id,
            card_id: card,
            item_id: kara,
            exercise_id: Some(ex),
            exercise_type: "correction",
            given: "まで → ので",
            expected: "雨だから行きません。",
        },
        t0(),
    )
    .unwrap();
    let t1 = t0() + Duration::minutes(5);
    let t2 = t0() + Duration::hours(4);
    grade(&mut conn, card, Grade::Good, t1);
    grade(&mut conn, card, Grade::Good, t2);
    grade(&mut conn, twin, Grade::Good, t1);
    grade(&mut conn, twin, Grade::Good, t2);
    let logs_before = memory::log_count(&conn).unwrap();
    let ms_before = memory::recent_response_ms(&conn, 100).unwrap().len();

    let out = mistake::report_exercise(
        &conn,
        bad.log_id,
        ex,
        "は cũng đúng",
        t0() + Duration::hours(5),
    )
    .unwrap()
    .unwrap();
    assert!(out.voided && out.rescheduled && out.mistake_withdrawn);
    assert_eq!(out.replayed, 2, "hai lượt hợp lệ sau đó được chấm lại");

    // Lịch dựng lại như thể chỉ có hai lượt hợp lệ.
    let after = memory::get_card(&conn, card).unwrap().unwrap();
    let twin_after = memory::get_card(&conn, twin).unwrap().unwrap();
    assert_eq!(after.due, twin_after.due);
    assert_eq!(after.reps, twin_after.reps);
    assert_eq!(after.lapses, twin_after.lapses);
    assert_eq!(after.state, twin_after.state);
    assert!((after.stability - twin_after.stability).abs() < 1e-9);

    // Dòng gốc giữ để truy vết; mọi phép tính bỏ lượt đó; thời gian trả lời vẫn tính.
    assert_eq!(memory::log_count(&conn).unwrap(), logs_before);
    assert_eq!(memory::void_count(&conn).unwrap(), 1);
    let answers = memory::answers_of_items(&conn, &[kara]).unwrap();
    assert_eq!(answers.len(), 2);
    assert!(answers.iter().all(|a| a.log_id != bad.log_id));
    assert_eq!(memory::last_ratings(&conn, kara, 5).unwrap(), vec![3, 3]);
    assert_eq!(
        memory::recent_response_ms(&conn, 100).unwrap().len(),
        ms_before
    );

    // Bài bị gỡ, câu sai bị huỷ, có dòng vấn đề nguồn learner.
    assert!(exercise::exercise(&conn, ex).unwrap().unwrap().retired);
    let m = mistake::by_log(&conn, bad.log_id).unwrap().unwrap();
    assert_eq!(m.status, "cancelled");
    let issues = exercise::confirmed_issues(&conn, kara, 5).unwrap();
    assert_eq!(issues[0].1, "は cũng đúng");

    // Bài sai đề vẫn còn là bài luyện duy nhất bị gỡ: mẫu hết bài nên xếp việc soạn lại, đầu vào kèm
    // bài đã gỡ để AI không soạn lại kiểu đó.
    assert!(out.refill_queued);
    let input: String = conn
        .query_row(
            "SELECT input FROM ai_job WHERE kind = ?1 AND status = 'pending'",
            [KIND_GRAMMAR_EXERCISES],
            |r| r.get(0),
        )
        .unwrap();
    assert!(input.contains("は cũng đúng"), "{input}");

    // Báo lần hai: không vô hiệu thêm, không lỗi.
    let again = mistake::report_exercise(&conn, bad.log_id, ex, "", t0() + Duration::hours(6))
        .unwrap()
        .unwrap();
    assert!(!again.voided);
    assert_eq!(memory::void_count(&conn).unwrap(), 1);
    // «Tính là đúng» trên lượt đã vô hiệu bị từ chối.
    assert_eq!(
        memory::override_answer(&conn, bad.log_id, false, t0()).unwrap(),
        memory::OverrideResult::AlreadyOverridden
    );
}

#[test]
fn reporting_the_latest_answer_restores_the_card_as_before_it() {
    let mut conn = imported();
    let kara = gid(&conn, "〜から");
    let ex = store(
        &conn,
        kara,
        choice(
            "雨が降っている＿＿、出かけません。",
            "から",
            &["まで", "より", "へ"],
        ),
    );
    let card = usage_card(&conn, kara);
    let before = memory::get_card(&conn, card).unwrap().unwrap();
    let out = grade(&mut conn, card, Grade::Again, t0());
    let r = mistake::report_exercise(&conn, out.log_id, ex, "", t0())
        .unwrap()
        .unwrap();
    assert!(r.voided && !r.mistake_withdrawn);
    assert_eq!(r.replayed, 0);
    let after = memory::get_card(&conn, card).unwrap().unwrap();
    assert_eq!(after.state, before.state);
    assert_eq!(after.reps, before.reps);
    assert_eq!(after.due, before.due);
    assert!(!memory::item_reviewed(&conn, kara).unwrap());
}

#[test]
fn a_report_must_name_an_exercise_of_the_same_item() {
    let mut conn = imported();
    let kara = gid(&conn, "〜から");
    let other = gid(&conn, "〜たい");
    let ex = store(
        &conn,
        other,
        choice(
            "雨が降っている＿＿、出かけません。",
            "から",
            &["まで", "より", "へ"],
        ),
    );
    let card = usage_card(&conn, kara);
    let out = grade(&mut conn, card, Grade::Again, t0());
    assert_eq!(
        mistake::report_exercise(&conn, out.log_id, ex, "", t0()).unwrap(),
        Err(ReportRejected::Mismatch)
    );
    assert_eq!(
        mistake::report_exercise(&conn, 999_999, ex, "", t0()).unwrap(),
        Err(ReportRejected::NoLog)
    );
    assert_eq!(memory::void_count(&conn).unwrap(), 0);
}

// ---------------------------------------------------------------------------------------------
// 3. Living Roadmap: ảnh chụp dự báo

fn snap(day: &str, eta: &str, minutes: i64) -> ForecastSnapshot {
    let mut s = ForecastSnapshot {
        snapshot_date: day.parse().unwrap(),
        kind: "daily".into(),
        forecast_version: FORECAST_VERSION,
        goal_id: 1,
        daily_minutes: minutes,
        study_days_per_week: 6.0,
        remaining_items: 900,
        review_backlog: 10,
        estimated_completion: Some(eta.parse().unwrap()),
        confidence_level: "low".into(),
        input_hash: String::new(),
        new_items_today: 14,
        beyond_plan_today: 6,
        recall_percent: 90,
        ms_per_card: 9000,
        updated_at: t0(),
    };
    s.input_hash = living::input_hash(&s);
    s
}

fn day(s: &str) -> NaiveDate {
    s.parse().unwrap()
}

#[test]
fn one_daily_snapshot_per_day_and_a_change_row_when_assumptions_change() {
    let conn = db::open_in_memory().unwrap();
    living::record(&conn, &snap("2026-12-13", "2029-03-08", 20), t0()).unwrap();
    // Cùng ngày ghi lại: ghi đè, không thêm dòng.
    living::record(&conn, &snap("2026-12-13", "2029-03-07", 20), t0()).unwrap();
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM forecast_snapshot", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 1);
    assert_eq!(
        living::daily(&conn, day("2026-12-13"))
            .unwrap()
            .unwrap()
            .estimated_completion,
        Some(day("2029-03-07"))
    );

    // Hôm sau sớm hơn 3 ngày, cùng giả định: có câu thông báo, không quy nguyên nhân.
    living::record(&conn, &snap("2026-12-14", "2029-03-04", 20), t0()).unwrap();
    let c = living::change(&conn, day("2026-12-14")).unwrap().unwrap();
    assert_eq!((c.direction, c.days), ("earlier", 3));
    assert!(c.message.contains("so với hôm qua"));
    assert!(c.message.contains("6 kiến thức ngoài kế hoạch"));

    // Đổi số phút mỗi ngày: thêm dòng `change`, và không đem ra so với ảnh chụp giả định cũ.
    living::record(&conn, &snap("2026-12-15", "2028-12-01", 40), t0()).unwrap();
    let kinds: Vec<String> = conn
        .prepare(
            "SELECT kind FROM forecast_snapshot WHERE snapshot_date = '2026-12-15' ORDER BY id",
        )
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(kinds, vec!["change", "daily"]);
    assert_eq!(living::change(&conn, day("2026-12-15")).unwrap(), None);
}

#[test]
fn small_shifts_are_not_announced() {
    let conn = db::open_in_memory().unwrap();
    living::record(&conn, &snap("2026-12-13", "2029-03-08", 20), t0()).unwrap();
    living::record(&conn, &snap("2026-12-14", "2029-03-07", 20), t0()).unwrap();
    assert_eq!(living::change(&conn, day("2026-12-14")).unwrap(), None);
    living::record(&conn, &snap("2026-12-15", "2029-03-11", 20), t0()).unwrap();
    let c = living::change(&conn, day("2026-12-15")).unwrap().unwrap();
    assert_eq!((c.direction, c.days), ("later", 4));
}

#[test]
fn forecast_history_keeps_only_the_latest_run_of_comparable_days() {
    let conn = db::open_in_memory().unwrap();
    assert_eq!(living::history(&conn, day("2026-12-12")).unwrap(), None);
    living::record(&conn, &snap("2026-12-10", "2029-06-01", 30), t0()).unwrap();
    // Đổi số phút: điểm cũ không vào biểu đồ.
    living::record(&conn, &snap("2026-12-11", "2029-03-10", 20), t0()).unwrap();
    assert_eq!(
        living::history(&conn, day("2026-12-11")).unwrap(),
        None,
        "một điểm thì chưa vẽ"
    );
    living::record(&conn, &snap("2026-12-12", "2029-03-08", 20), t0()).unwrap();
    living::record(&conn, &snap("2026-12-14", "2029-03-04", 20), t0()).unwrap();
    let h = living::history(&conn, day("2026-12-14")).unwrap().unwrap();
    let dates: Vec<String> = h.points.iter().map(|p| p.date.to_string()).collect();
    assert_eq!(dates, vec!["2026-12-11", "2026-12-12", "2026-12-14"]);
    let shifts: Vec<i64> = h.points.iter().map(|p| p.days_earlier).collect();
    assert_eq!(shifts, vec![0, 2, 6]);
    assert_eq!(h.days_earlier, 6);
    assert_eq!(h.title, "Sớm hơn 6 ngày");
    assert!(h.summary.contains("So với ngày 11/12"), "{}", h.summary);
    assert!(h.summary.contains("20 phút mỗi ngày"));
    assert_eq!(h.since_change, Some(day("2026-12-11")));
    assert!(!h.summary.contains("nhờ"), "không quy nguyên nhân");
}

#[test]
fn assessment_intent_has_rules_per_kind_and_is_required_in_new_ai_exercises() {
    use lingora::content::exercise::validate_payload;
    // grammar_error chỉ cho bài sửa câu sai; bài sửa câu sai chỉ nhận grammar_error.
    let mut c = choice(
        "雨が降っている＿＿、出かけません。",
        "から",
        &["まで", "より", "へ"],
    );
    c["assessment_intent"] = json!("grammar_error");
    assert!(validate_payload(&payload(c)).is_err());
    let mut fix = correction(&["わたしは", "水が", "飲みます。"], 1, "水を");
    fix["assessment_intent"] = json!("target_pattern");
    assert!(validate_payload(&payload(fix.clone())).is_err());
    fix["assessment_intent"] = json!("grammar_error");
    fix["error_reason_vi"] = json!("飲む cần tân ngữ với を, không dùng が.");
    assert_eq!(validate_payload(&payload(fix.clone())), Ok(()));
    // Chọn cách diễn đạt phải có ngữ cảnh.
    let mut bare = choice("駅で友だち＿＿会いました。", "に", &["を", "で", "が"]);
    bare["assessment_intent"] = json!("expression_choice");
    assert!(ambiguous_exercise(&payload(bare))
        .unwrap()
        .contains("ngữ cảnh"));
    let mut asked = choice(
        "「だれに会いましたか。」「友だち＿＿会いました。」",
        "に",
        &["を", "で", "が"],
    );
    asked["assessment_intent"] = json!("expression_choice");
    assert_eq!(ambiguous_exercise(&payload(asked)), None);
    // Bài sửa câu sai phải có lý do (hoặc lời phản hồi để dùng thay); thiếu mục đích thì code tự điền.
    let mut ok_choice = choice(
        "雨が降っている＿＿、出かけません。",
        "から",
        &["まで", "より", "へ"],
    );
    ok_choice["assessment_intent"] = json!("target_pattern");
    let ordering = json!({"type": "ordering", "hint_vi": "Tôi ăn cơm.", "sentence": "私はご飯を食べます。",
                          "pieces": ["私は", "ご飯を", "食べます。"]});
    let mut no_reason = fix.clone();
    no_reason["error_reason_vi"] = json!("");
    no_reason["feedback_vi"] = json!("");
    let err = ai::schema::validate_grammar_exercises(
        "〜て（reason）",
        json!({"exercises": [ok_choice.clone(), no_reason, ordering.clone()]}),
    )
    .unwrap_err();
    assert!(err.contains("error_reason_vi"), "{err}");
    let no_intent = choice(
        "雨が降っている＿＿、出かけません。",
        "から",
        &["まで", "より", "へ"],
    );
    let filled = ai::schema::validate_grammar_exercises(
        "〜て（reason）",
        json!({"exercises": [no_intent, fix.clone(), ordering.clone()]}),
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(&filled[0]).unwrap()["assessment_intent"],
        "target_pattern"
    );
    let ok = ai::schema::validate_grammar_exercises(
        "〜て（reason）",
        json!({"exercises": [ok_choice, fix, ordering]}),
    )
    .unwrap();
    assert_eq!(ok.len(), 3);
    assert_eq!(
        ok[1].error_reason_vi(),
        "飲む cần tân ngữ với を, không dùng が."
    );
}

#[test]
fn reporting_an_answer_invalidates_coach_insights_built_on_it() {
    use lingora::coach::store::{self, NewInsight, Provenance};
    let mut conn = imported();
    let kara = gid(&conn, "〜から");
    let tai = gid(&conn, "〜たい");
    let ex = store(
        &conn,
        kara,
        choice(
            "雨が降っている＿＿、出かけません。",
            "から",
            &["まで", "より", "へ"],
        ),
    );
    let card = usage_card(&conn, kara);
    let at = t0() + Duration::hours(1);
    let out = grade(&mut conn, card, Grade::Again, at);
    let insight = |conn: &Connection, ids: &[i64], when: DateTime<Utc>| {
        store::insert_insight(
            conn,
            &NewInsight {
                kind: "weakness",
                text: "Sếp hay sai 〜から.",
                evidence: &[],
                evidence_keys: &[],
                evidence_ids: ids,
                event: "session",
            },
            &Provenance::default(),
            &db::ts(when),
        )
        .unwrap()
    };
    let before = insight(&conn, &[kara], at - Duration::minutes(30));
    let built_on = insight(&conn, &[kara], at + Duration::minutes(5));
    let other = insight(&conn, &[tai], at + Duration::minutes(5));
    let report_at = at + Duration::hours(2);
    let r = mistake::report_exercise(&conn, out.log_id, ex, "", report_at)
        .unwrap()
        .unwrap();
    assert_eq!(r.insights_invalidated, 1);
    let ids: Vec<i64> = store::list_insights(&conn, 20)
        .unwrap()
        .iter()
        .map(|i| i.id)
        .collect();
    assert!(ids.contains(&before) && ids.contains(&other), "{ids:?}");
    assert!(
        !ids.contains(&built_on),
        "nhận định dựa trên lượt sai đề phải hết hiệu lực"
    );
    let (when, why): (Option<String>, Option<String>) = conn
        .query_row(
            "SELECT invalidated_at, invalidated_reason FROM coach_insight WHERE id = ?1",
            [built_on],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(when, Some(db::ts(report_at)));
    assert!(why.unwrap().contains("sai đề"));
    // Lời viết sau lượt đó (thẻ Coach) biết mục nào vừa bị gỡ căn cứ.
    assert_eq!(
        memory::voided_after(&conn, at + Duration::minutes(5)).unwrap(),
        vec![kara]
    );
    assert!(
        memory::voided_after(&conn, report_at + Duration::minutes(1))
            .unwrap()
            .is_empty()
    );
    // Báo lại lần nữa: không đổi gì thêm.
    let again = mistake::report_exercise(&conn, out.log_id, ex, "", report_at)
        .unwrap()
        .unwrap();
    assert_eq!(again.insights_invalidated, 0);
}

#[test]
fn japanese_options_must_not_carry_the_pattern_note() {
    // Bài 158 thật: phương án chép cả ghi chú của tên mẫu.
    let noted = payload(choice(
        "「だれが来ますか。」「田中さん＿＿来ます。」",
        "が",
        &["は", "を", "に（destination）"],
    ));
    assert!(ambiguous_exercise(&noted).unwrap().contains("ghi chú"));
    let clean = payload(choice(
        "「だれが来ますか。」「田中さん＿＿来ます。」",
        "が",
        &["を", "に", "で"],
    ));
    assert_eq!(ambiguous_exercise(&clean), None);
    // Phương án tiếng Việt có ngoặc (chọn nghĩa) thì không xét.
    let meaning = payload(choice(
        "〜から",
        "vì (chủ quan)",
        &["vì (khách quan)", "để", "cho đến"],
    ));
    assert_eq!(ambiguous_exercise(&meaning), None);
}

/// Bài bị cổng kiểm gỡ vì sai đề sau khi sếp đã trả lời sai: lượt sai đó bị loại, lịch dựng lại, hồ sơ
/// lỗi sạch; lượt đúng giữ nguyên; chạy lại không loại thêm.
#[test]
fn wrong_answers_on_a_retired_flawed_exercise_are_voided_once() {
    let mut conn = imported();
    let kara = gid(&conn, "〜から");
    let ex = store(
        &conn,
        kara,
        correction(&["いもうとは", "ごはんを", "食べます。"], 0, "いもうとが"),
    );
    let card = usage_card(&conn, kara);
    let twin = usage_card(&conn, gid(&conn, "〜たい"));
    let t1 = t0() + Duration::minutes(5);
    let bad = grade(&mut conn, card, Grade::Again, t0());
    let wrong = mistake::WrongAnswer {
        log_id: bad.log_id,
        card_id: card,
        item_id: kara,
        exercise_id: Some(ex),
        exercise_type: "correction",
        given: "(xem đáp án)",
        expected: "いもうとがごはんを食べます。",
    };
    mistake::record_wrong(&conn, &wrong, t0()).unwrap();
    grade(&mut conn, card, Grade::Good, t1);
    grade(&mut conn, twin, Grade::Good, t1);

    let (retired, _, voided) = ai::sweep_exercises(&conn, t0() + Duration::hours(1)).unwrap();
    assert_eq!((retired, voided), (1, 1));
    let (a, b) = (
        memory::get_card(&conn, card).unwrap().unwrap(),
        memory::get_card(&conn, twin).unwrap().unwrap(),
    );
    assert_eq!((a.due, a.reps, &a.state), (b.due, b.reps, &b.state));
    assert!((a.stability - b.stability).abs() < 1e-9);
    assert_eq!(memory::void_count(&conn).unwrap(), 1);
    assert!(mistake::analyzed_ids(&conn).unwrap().is_empty());
    let again = ai::sweep_exercises(&conn, t0() + Duration::hours(2)).unwrap();
    assert_eq!((again.0, again.2), (0, 0));
    assert_eq!(
        memory::log_count(&conn).unwrap(),
        3,
        "nhật ký gốc giữ nguyên"
    );
}

/// Viết lại lời phân tích theo khuôn mới: mỗi lỗi một việc, không đếm thêm một lần sai.
#[test]
fn old_mistake_causes_are_rewritten_without_counting_again() {
    let mut conn = imported();
    let kara = gid(&conn, "〜から");
    let card = usage_card(&conn, kara);
    let out = grade(&mut conn, card, Grade::Again, t0());
    let wrong = mistake::WrongAnswer {
        log_id: out.log_id,
        card_id: card,
        item_id: kara,
        exercise_id: None,
        exercise_type: "cloze",
        given: "まで",
        expected: "から",
    };
    mistake::record_wrong(&conn, &wrong, t0()).unwrap();
    let id: i64 = conn
        .query_row("SELECT id FROM mistake", [], |r| r.get(0))
        .unwrap();
    let old = mistake::Analysis {
        category: "other".into(),
        cause_vi: "Bạn đã nhầm.".into(),
        confused_pattern_id: None,
    };
    mistake::apply_analysis(&conn, id, &old, t0()).unwrap();
    // Lỗi phân tích từ khuôn cũ: chưa có việc của khuôn hiện hành.
    conn.execute("DELETE FROM ai_job WHERE kind = 'mistake_analysis'", [])
        .unwrap();
    assert_eq!(ai::refresh_mistake_causes(&conn, t0()).unwrap(), 1);
    assert_eq!(ai::refresh_mistake_causes(&conn, t0()).unwrap(), 0);
    let errors = || -> i64 {
        conn.query_row("SELECT SUM(count) FROM item_error", [], |r| r.get(0))
            .unwrap()
    };
    let before = errors();
    assert!(mistake::rewrite_cause(&conn, id, "Sếp lẫn から với まで.").unwrap());
    assert_eq!(errors(), before);
    assert_eq!(
        mistake::latest_cause(&conn, kara, "usage")
            .unwrap()
            .as_deref(),
        Some("Sếp lẫn から với まで.")
    );
}

/// Việc Coach lỗi của ngày đã qua hoặc mục tiêu cũ được đóng lại; việc của hôm nay vẫn chờ thử lại.
#[test]
fn failed_coach_jobs_of_a_past_day_are_closed() {
    let conn = imported();
    let today = planner::local_day(t0());
    let add = |kind: &str, key: &str, at: DateTime<Utc>| {
        ai::enqueue(&conn, kind, key, &json!({"goal_id": 99}), at, false).unwrap();
    };
    add("coach_session", "session:1", t0() - Duration::days(2));
    add("coach_session", "session:2", t0());
    add("coach_pace", "pace:99:2026-11-30", t0());
    conn.execute("UPDATE ai_job SET status = 'failed', error = 'x'", [])
        .unwrap();
    assert_eq!(ai::close_obsolete(&conn, t0(), today).unwrap(), 2);
    let left: Vec<String> = conn
        .prepare("SELECT input_key FROM ai_job WHERE status = 'failed'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(left, ["session:2"]);
    assert!(ai::latest_done(&conn, "coach_pace", "pace:99:")
        .unwrap()
        .is_none());
}

/// Việc soạn thêm bài luyện bị lỗi, lần soạn sau cho cùng mẫu đã xong: đóng lại, không báo sếp kiểm tra.
#[test]
fn a_failed_top_up_replaced_by_a_later_one_is_closed() {
    let conn = imported();
    let today = planner::local_day(t0());
    for key in ["item:7:more:1", "item:8:more:1", "item:7:more:2"] {
        ai::enqueue(&conn, "grammar_exercises", key, &json!({}), t0(), false).unwrap();
    }
    conn.execute_batch(
        "UPDATE ai_job SET status = 'failed', error = 'x' WHERE input_key LIKE '%:more:1';
         UPDATE ai_job SET status = 'done' WHERE input_key = 'item:7:more:2';",
    )
    .unwrap();
    assert_eq!(ai::close_obsolete(&conn, t0(), today).unwrap(), 1);
    let left: String = conn
        .query_row(
            "SELECT input_key FROM ai_job WHERE status = 'failed'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(left, "item:8:more:1");
}

/// Mẫu đang học còn ít bài: xếp một việc soạn thêm kèm đề các bài đang dùng; mỗi lúc một việc, có trần số
/// lần; mẫu chưa có thẻ thì không tự soạn thêm.
#[test]
fn studied_patterns_get_more_exercises_without_losing_the_good_ones() {
    let conn = imported();
    let kara = gid(&conn, "〜から");
    let good = store(
        &conn,
        kara,
        choice(
            "雨が降っている＿＿、出かけません。",
            "から",
            &["まで", "より", "を"],
        ),
    );
    assert_eq!(ai::top_up_all_practice(&conn, t0()).unwrap(), 0);
    usage_card(&conn, kara);
    assert_eq!(ai::top_up_all_practice(&conn, t0()).unwrap(), 1);
    assert_eq!(
        ai::top_up_all_practice(&conn, t0()).unwrap(),
        0,
        "đang có việc chờ"
    );
    let (key, input): (String, String) = conn
        .query_row(
            "SELECT input_key, input FROM ai_job WHERE kind = ?1",
            [KIND_GRAMMAR_EXERCISES],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(key, format!("item:{kara}:more:1"));
    assert!(input.contains("雨が降っている"), "{input}");
    let prompt = ai::prompt_for(KIND_GRAMMAR_EXERCISES, &input).unwrap();
    assert!(prompt.contains("Soạn thêm bài MỚI"));
    for n in 2..=4 {
        conn.execute("UPDATE ai_job SET status = 'done', result = '{}'", [])
            .unwrap();
        let want = usize::from(n <= 3);
        assert_eq!(
            ai::top_up_all_practice(&conn, t0()).unwrap(),
            want,
            "lần {n}"
        );
    }
    assert!(!exercise::exercise(&conn, good).unwrap().unwrap().retired);
}
