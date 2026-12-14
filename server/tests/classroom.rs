//! C3 · Kết nối kiến thức: kế hoạch dạy đi vào buổi học. Chốt phiên bản theo ngày (AI soạn bản mới
//! giữa ngày không đổi bài đang học; sếp sửa tay thì dùng ngay), thẻ kết nối khi giới thiệu mục mới,
//! mục tiêu hôm nay theo điểm giảng, bằng chứng ghi theo đúng phiên bản, và điểm yếu do code tính.

mod common;

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use common::{kana_words, noon};
use lingora::ai::client::{AiRequest, ScriptedAi};
use lingora::ai::unit_plan_schema as ups;
use lingora::ai::{self, schema, RunOutcome};
use lingora::db;
use lingora::memory::{self, Answer, Grade, Skill};
use lingora::planner::classroom::{self, DayPlans};
use lingora::planner::{self, roadmap, unit_plan, units};
use lingora::profile::goal;
use rusqlite::Connection;
use serde_json::{json, Value};

fn set_goal(conn: &Connection, at: chrono::DateTime<chrono::Utc>) {
    let g = goal::NewGoal {
        kind: "jlpt".into(),
        target_level: Some(5),
        self_level: None,
        exam_date: None,
        minutes_per_day: 15,
        skipped_skills: vec!["listening".into()],
    };
    let day = planner::local_day(at);
    roadmap::change_goal(conn, &g, "thử", at, day)
        .unwrap()
        .unwrap();
    let _ = roadmap::finalize(conn, at, day).unwrap();
}

fn words_of(conn: &Connection, ids: &[i64]) -> Vec<(i64, String)> {
    ids.iter()
        .map(|id| {
            (
                *id,
                lingora::content::item_label(conn, *id)
                    .unwrap()
                    .unwrap()
                    .text,
            )
        })
        .collect()
}

fn plan_reply(w: &[(i64, String)], title: &str) -> Value {
    json!({
        "objective": "Sếp có thể kể vài việc trong một ngày bằng câu rất ngắn.",
        "teaching_points": [
            {"title": title,
             "text": "Hai từ này đi cùng nhau khi kể về một ngày bình thường của sếp.",
             "item_ids": [w[0].0, w[1].0], "anchor": "a1"},
            {"text": "Từ thứ ba đứng một mình, dùng khi nói về thời gian trong ngày.",
             "item_ids": [w[2].0]}
        ],
        "anchors": [
            {"key": "a1", "ja": format!("{}と{}です。", w[0].1, w[1].1),
             "kana": format!("{}と{}です。", w[0].1, w[1].1),
             "vi": "Là hai thứ đó.", "uses": [w[0].0, w[1].0], "focus": []}
        ],
        "intro_order": w.iter().map(|x| x.0).collect::<Vec<_>>(),
        "practice": []
    })
}

#[tokio::test]
async fn the_plan_is_locked_for_the_day_and_feeds_the_intro_today_and_evidence() {
    let conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 80, 100);
    let now = noon(0);
    let day = planner::local_day(now);
    set_goal(&conn, now);
    let g = goal::current_goal(&conn).unwrap().unwrap();
    assert!(units::maybe_enqueue(&conn, now, day).unwrap());
    let input: String = conn
        .query_row(
            "SELECT input FROM ai_job WHERE kind = ?1",
            [schema::KIND_PATH_UNITS],
            |r| r.get(0),
        )
        .unwrap();
    let input: lingora::ai::coach_schema::UnitsInput = serde_json::from_str(&input).unwrap();
    let ids: Vec<i64> = input.items.iter().map(|i| i.id).collect();
    let half = ids.len() / 2;
    let (first, second) = (ids[..half].to_vec(), ids[half..].to_vec());
    let units_reply = json!({"units": [
        {"title": "Một ngày của sếp",
         "can_do": "Sếp có thể đọc những câu đơn giản về sinh hoạt hằng ngày",
         "why": "Các từ này dùng cùng nhau khi kể một ngày bình thường, sếp sẽ gặp lại chúng trong ngữ cảnh.",
         "item_ids": first},
        {"title": "Đồ vật quanh nhà",
         "can_do": "Sếp có thể gọi tên các đồ vật quen thuộc trong nhà",
         "why": "Các từ này cùng chỉ đồ vật trong nhà nên dễ gặp lại trong một bài đọc ngắn.",
         "item_ids": second},
    ]})
    .to_string();
    let w1 = words_of(&conn, &first);
    let reply1 = plan_reply(&w1, "Hai việc trong ngày").to_string();
    let replies = move |req: &AiRequest| -> anyhow::Result<String> {
        Ok(match req.kind.as_str() {
            schema::KIND_PATH_UNITS => units_reply.clone(),
            _ => reply1.clone(),
        })
    };
    let db = Arc::new(Mutex::new(conn));
    let fake = ScriptedAi::new(replies);
    for _ in 0..2 {
        let out = ai::run_once(&db, &fake, now).await.unwrap().unwrap();
        assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");
    }
    let mut conn = Arc::try_unwrap(db).unwrap().into_inner().unwrap();
    let key = unit_plan::unit_key(g.id, &first);
    let v1 = unit_plan::active(&conn, &key).unwrap().unwrap();

    // Thẻ kết nối của mục mới thứ hai: mục kia trước, mục đang học cuối, kèm câu ví dụ.
    let plans = DayPlans::load(&conn, &first, day, now).unwrap();
    let b = plans
        .bridge(&conn, first[1])
        .unwrap()
        .expect("có điểm giảng nối hai từ");
    assert_eq!(b.title.as_deref(), Some("Hai việc trong ngày"));
    assert_eq!(
        b.items
            .iter()
            .map(|i| (i.id, i.current))
            .collect::<Vec<_>>(),
        vec![(first[0], false), (first[1], true)]
    );
    assert_eq!(b.anchor.as_ref().unwrap().vi, "Là hai thứ đó.");
    // Điểm giảng chỉ có một mục thì không phải kết nối.
    assert!(plans.bridge(&conn, first[2]).unwrap().is_none());
    // Mục tiêu hôm nay: điểm giảng có mục mới hôm nay, không phải mục tiêu của cả Unit.
    let today: HashSet<i64> = [first[2]].into();
    let focus = plans.focus(&conn, &today).unwrap();
    assert_eq!(focus.len(), 1);
    assert!(focus[0].text.starts_with("Từ thứ ba"), "{focus:?}");
    assert_eq!(focus[0].unit_title, "Một ngày của sếp");
    let both: HashSet<i64> = [first[0], first[1], first[2]].into();
    assert_eq!(
        plans.focus(&conn, &both).unwrap()[0].title.as_deref(),
        Some("Hai việc trong ngày")
    );

    // Giữa ngày AI soạn xong bản mới: hôm nay vẫn dùng bản đã chốt.
    let unit1 = units::stored(&conn, g.id).unwrap().remove(0);
    let in1 = unit_plan::build_input(&conn, &g, &unit1, now).unwrap();
    let fresh = ups::validate(&in1, plan_reply(&w1, "Tên mới của AI")).unwrap();
    let v2 = unit_plan::save_ai(&conn, &key, g.id, None, None, &fresh, now).unwrap();
    assert_eq!(v2.version, 2);
    let same_day = classroom::plan_for_day(&conn, &key, day, now)
        .unwrap()
        .unwrap();
    assert_eq!(same_day.id, v1.id, "bài đang học không đổi giữa ngày");
    let b = DayPlans::load(&conn, &first, day, now)
        .unwrap()
        .bridge(&conn, first[1])
        .unwrap()
        .unwrap();
    assert_eq!(b.title.as_deref(), Some("Hai việc trong ngày"));

    // Lượt trả lời hôm nay ghi bằng chứng theo bản đã chốt (bản 1), không theo bản mới.
    lingora::profile::start_learning(&conn, first[0], now).unwrap();
    let card = memory::ensure_card(&conn, first[0], Skill::Meaning, now).unwrap();
    let a = Answer {
        grade: Grade::Good,
        shown_at: now,
        response_ms: 3000,
        exercise_type: "choice".into(),
        session_id: None,
    };
    let out = memory::answer(&mut conn, card, &a, now).unwrap().unwrap();
    assert!(classroom::record_evidence(&conn, out.log_id, first[0], day).unwrap());
    assert_eq!(classroom::evidence_count(&conn, v1.id).unwrap(), 1);
    assert_eq!(classroom::evidence_count(&conn, v2.id).unwrap(), 0);
    // Mục ngoài Unit có kế hoạch chốt hôm nay thì không ghi.
    assert!(!classroom::record_evidence(&conn, out.log_id, second[0], day).unwrap());

    // Ngày sau dùng bản mới.
    let next = day.succ_opt().unwrap();
    let tomorrow = classroom::plan_for_day(&conn, &key, next, noon(1))
        .unwrap()
        .unwrap();
    assert_eq!(tomorrow.id, v2.id);

    // Sếp tự sửa tay giữa ngày: dùng ngay, vì chính sếp chủ động đổi.
    let edit = unit_plan::PlanEdit {
        objective: Some("Sếp có thể nói hai việc mình làm buổi sáng bằng câu ngắn.".into()),
        ..Default::default()
    };
    let v3 = unit_plan::edit(&conn, &in1, &edit, noon(1))
        .unwrap()
        .unwrap();
    assert_eq!(v3.origin, "manual");
    let after_edit = classroom::plan_for_day(&conn, &key, next, noon(1))
        .unwrap()
        .unwrap();
    assert_eq!(after_edit.id, v3.id);
}

#[test]
fn weaknesses_come_from_learning_data_not_guesses() {
    let conn = db::open_in_memory().unwrap();
    let a = common::pattern(&conn, "〜てあげる", 4, 1);
    let b = common::pattern(&conn, "〜てもらう", 4, 2);
    let c = common::pattern(&conn, "〜てくれる", 4, 3);
    let now = noon(0);
    set_goal(&conn, now);
    let g = goal::current_goal(&conn).unwrap().unwrap();
    let unit = units::Unit {
        seq: 1,
        title: "Làm giúp".into(),
        can_do: "Sếp có thể nói ai làm giúp ai việc gì.".into(),
        why: "Ba mẫu trao nhận hành động.".into(),
        item_ids: vec![a, b, c],
    };
    // Chưa có dữ liệu học: không gán điểm yếu nào.
    let input = unit_plan::build_input(&conn, &g, &unit, now).unwrap();
    assert!(input.weaknesses.is_empty());
    assert!(!ups::prompt(&input).contains("Bảng điểm yếu"));
    // Sếp từng nhầm 〜てあげる với 〜てくれる (liên kết lưu hai chiều): một điểm yếu “nhầm hai mục”,
    // hoạt động là bài đối chiếu.
    lingora::content::grammar::add_personal_confusion(&conn, a, c, &db::ts(now)).unwrap();
    let input = unit_plan::build_input(&conn, &g, &unit, now).unwrap();
    assert_eq!(input.weaknesses.len(), 1);
    let w = &input.weaknesses[0];
    assert_eq!(
        (w.key.as_str(), w.kind.as_str(), w.item_id, w.other_id),
        ("w1", "confusion", a, Some(c))
    );
    let text = ups::prompt(&input);
    assert!(
        text.contains("Nhầm hai mục → điểm giảng đối chiếu"),
        "{text}"
    );
}

/// C4 · Luyện có hướng dẫn: bước `guided` của kế hoạch đã chốt thành bài do code dựng, chỉ hiện khi
/// mục của Unit trong bước đã được giới thiệu, chấm ở máy chủ, ghi riêng (không vào `review_log`, không
/// đổi lịch ôn), không lặp lại, và tính vào thời gian học.
#[tokio::test]
async fn guided_steps_run_after_the_intro_and_count_as_study_time_only() {
    use lingora::assessment::Response;
    use lingora::planner::guided;

    let conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 80, 100);
    let now = noon(0);
    let day = planner::local_day(now);
    set_goal(&conn, now);
    let g = goal::current_goal(&conn).unwrap().unwrap();
    assert!(units::maybe_enqueue(&conn, now, day).unwrap());
    let input: String = conn
        .query_row(
            "SELECT input FROM ai_job WHERE kind = ?1",
            [schema::KIND_PATH_UNITS],
            |r| r.get(0),
        )
        .unwrap();
    let input: lingora::ai::coach_schema::UnitsInput = serde_json::from_str(&input).unwrap();
    let ids: Vec<i64> = input.items.iter().map(|i| i.id).collect();
    let half = ids.len() / 2;
    let (first, second) = (ids[..half].to_vec(), ids[half..].to_vec());
    let units_reply = json!({"units": [
        {"title": "Một ngày của sếp",
         "can_do": "Sếp có thể đọc những câu đơn giản về sinh hoạt hằng ngày",
         "why": "Các từ này dùng cùng nhau khi kể một ngày bình thường, sếp sẽ gặp lại chúng trong ngữ cảnh.",
         "item_ids": first},
        {"title": "Đồ vật quanh nhà",
         "can_do": "Sếp có thể gọi tên các đồ vật quen thuộc trong nhà",
         "why": "Các từ này cùng chỉ đồ vật trong nhà nên dễ gặp lại trong một bài đọc ngắn.",
         "item_ids": second},
    ]})
    .to_string();
    let w1 = words_of(&conn, &first);
    let mut plan = plan_reply(&w1, "Hai việc trong ngày");
    plan["practice"] = json!([
        {"item_ids": [w1[0].0, w1[1].0], "form": "cloze", "guided": true, "anchor": "a1"},
        {"item_ids": [w1[0].0, w1[1].0, w1[2].0], "form": "matching", "guided": true},
        {"item_ids": [w1[0].0, w1[1].0], "form": "choice", "guided": false}
    ]);
    let reply1 = plan.to_string();
    let replies = move |req: &AiRequest| -> anyhow::Result<String> {
        Ok(match req.kind.as_str() {
            schema::KIND_PATH_UNITS => units_reply.clone(),
            _ => reply1.clone(),
        })
    };
    let db = Arc::new(Mutex::new(conn));
    let fake = ScriptedAi::new(replies);
    for _ in 0..2 {
        let out = ai::run_once(&db, &fake, now).await.unwrap().unwrap();
        assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");
    }
    let conn = Arc::try_unwrap(db).unwrap().into_inner().unwrap();
    let key = unit_plan::unit_key(g.id, &first);
    let v1 = unit_plan::active(&conn, &key).unwrap().unwrap();
    assert_eq!(v1.plan.practice.len(), 3, "{:?}", v1.plan.dropped);

    let none = HashSet::new();
    let plans = DayPlans::load(&conn, &first, day, now).unwrap();
    // Chỉ có mục đầu trong lô: mục kia của bước chưa được giới thiệu, chưa luyện được.
    assert!(guided::for_queue(&conn, &plans, &first[..1], &none)
        .unwrap()
        .is_empty());
    // Đủ ba mục mới: hai bước có hướng dẫn, bước kiểm độc lập thì không (là câu hỏi thường của thẻ).
    let list = guided::for_queue(&conn, &plans, &first[..3], &none).unwrap();
    assert_eq!(list.len(), 2, "{list:?}");
    let g0 = &list[0];
    assert_eq!((g0.plan_id, g0.version, g0.step), (v1.id, 1, 0));
    assert_eq!(g0.after_intro_of, vec![first[0], first[1]]);
    assert_eq!(g0.help.title.as_deref(), Some("Hai việc trong ngày"));
    assert_eq!(g0.help.anchor_vi.as_deref(), Some("Là hai thứ đó."));
    assert_eq!(
        g0.help.anchor_ja, None,
        "câu ví dụ bị khoét thì không hiện sẵn"
    );
    let shown = serde_json::to_value(&g0.data).unwrap();
    assert_eq!(shown["type"], "cloze", "{shown}");
    assert!(
        !shown.to_string().contains(&format!("\"{}\"", w1[0].1)),
        "đáp án không gửi xuống giao diện: {shown}"
    );
    assert_eq!(list[1].form, "matching");
    let today: HashSet<i64> = first[..3].iter().copied().collect();
    assert_eq!(guided::left_for(&plans, &conn, &today).unwrap(), 2);

    // Chấm ở máy chủ; không vào lịch ôn.
    let wrong = guided::answer(
        &conn,
        v1.id,
        0,
        &Response::Typed("x".into()),
        4_000,
        now,
        day,
    )
    .unwrap()
    .unwrap()
    .unwrap();
    assert!(!wrong.correct);
    assert_eq!(wrong.expected, w1[0].1);
    let logs: i64 = conn
        .query_row("SELECT COUNT(*) FROM review_log", [], |r| r.get(0))
        .unwrap();
    assert_eq!(
        logs, 0,
        "luyện có hướng dẫn không phải lượt trả lời của thẻ"
    );
    let cards: i64 = conn
        .query_row("SELECT COUNT(*) FROM review_card", [], |r| r.get(0))
        .unwrap();
    assert_eq!(cards, 0);
    assert_eq!(guided::tally(&conn, v1.id).unwrap(), (1, 0));
    // Bước đã làm không lặp lại; bước còn lại vẫn có.
    let again = guided::for_queue(&conn, &plans, &first[..3], &none).unwrap();
    assert_eq!(
        again.iter().map(|x| x.step).collect::<Vec<_>>(),
        vec![1usize]
    );
    assert_eq!(guided::left_for(&plans, &conn, &today).unwrap(), 1);
    // Bước không phải `guided` hay không có thì không chấm.
    assert!(
        guided::answer(&conn, v1.id, 2, &Response::Choice("x".into()), 1, now, day)
            .unwrap()
            .is_none()
    );
    assert!(guided::kind_of(&conn, v1.id, 9).unwrap().is_none());
    // Là thời gian học trong ngày, và ước thời gian dùng giả định khi chưa đủ số đo.
    assert_eq!(
        lingora::motivation::time::seconds_on(&conn, day).unwrap(),
        4
    );
    assert_eq!(guided::cost_ms(&conn).unwrap(), guided::DEFAULT_GUIDED_MS);
}

// ---------------------------------------------------------------------------------------------
// Knowledge-aware Content: từ hỗ trợ sếp chưa học trong câu

mod scope_words {
    use super::common;
    use lingora::content::sentence::StoredToken;
    use lingora::db;
    use lingora::planner::scope::{self, Scope};

    #[test]
    fn unlearned_words_in_a_plain_sentence_are_glossed_from_the_store() {
        let conn = db::open_in_memory().unwrap();
        let shumatsu = common::word(&conn, "週末", "しゅうまつ", 5, 1, "weekend");
        let tomodachi = common::word(&conn, "友達", "ともだち", 5, 2, "friend");
        let dekakeru = common::word(&conn, "出かける", "でかける", 5, 3, "to go out");
        let iku = common::word(&conn, "行く", "いく", 5, 4, "to go");
        let ginkou = common::word(&conn, "銀行", "ぎんこう", 5, 5, "bank");
        let scope = Scope::from_known([tomodachi, iku]);

        // 友達 đã biết, 出かける là mục đang dạy (dạng đã chia vẫn khớp), 週末 là từ hỗ trợ.
        let s = scope::in_text(&conn, &scope, "週末、友達と出かけます。", &[dekakeru]).unwrap();
        assert_eq!(s.len(), 1, "{s:?}");
        assert_eq!(
            (s[0].item_id, s[0].surface.as_str(), s[0].reading.as_str()),
            (Some(shumatsu), "週末", "しゅうまつ")
        );
        assert_eq!(s[0].meaning.as_ref().unwrap().value, "weekend");
        assert_eq!(s[0].meaning.as_ref().unwrap().origin, "en");
        assert!(scope::over_limit("週末、友達と出かけます。", &s).is_none());

        // Đoạn dài thắng: 行 của 行きます (đã biết) không che 銀行 (chưa học).
        let s = scope::in_text(&conn, &scope, "銀行へ行きます。", &[]).unwrap();
        assert_eq!(
            s.iter().map(|w| w.item_id).collect::<Vec<_>>(),
            vec![Some(ginkou)]
        );

        // Chữ Hán không khớp từ nào trong kho vẫn được báo (không có nghĩa để chú thích).
        let s = scope::in_text(&conn, &scope, "雨の週末に出かけます。", &[dekakeru]).unwrap();
        assert_eq!(
            s.iter().map(|w| w.surface.as_str()).collect::<Vec<_>>(),
            vec!["雨", "週末"]
        );
        assert!(s[0].item_id.is_none() && s[0].meaning.is_none());
        assert!(scope::over_limit("雨の週末に出かけます。", &s).is_some());
    }

    #[test]
    fn a_known_verb_stem_beats_an_unlearned_noun_with_the_same_kanji() {
        let conn = db::open_in_memory().unwrap();
        let iku = common::word(&conn, "行く", "いく", 5, 1, "to go");
        let iki = common::word(&conn, "行き", "いき", 3, 2, "the way there; outbound leg");
        let michi = common::word(&conn, "道", "みち", 5, 3, "road; path; street");
        let scope = Scope::from_known([iku]);

        // 行きます là 行く đã học: không chú thích nhầm thành danh từ 行き.
        let s = scope::in_text(&conn, &scope, "あした、スーパーへ行きます。", &[]).unwrap();
        assert!(s.is_empty(), "{s:?}");
        // Chưa học 行く thì vẫn báo (chọn đoạn dài hơn).
        let s = scope::in_text(&conn, &Scope::default(), "スーパーへ行きます。", &[]).unwrap();
        assert_eq!(
            s.iter().map(|w| w.item_id).collect::<Vec<_>>(),
            vec![Some(iki)]
        );
        assert_eq!(s[0].meaning.as_ref().unwrap().value, "the way there");

        // Nghĩa chú thích chỉ lấy đoạn đầu.
        let s = scope::in_text(&conn, &scope, "この道はきれいです。", &[]).unwrap();
        assert_eq!(
            s.iter().map(|w| w.item_id).collect::<Vec<_>>(),
            vec![Some(michi)]
        );
        assert_eq!(s[0].meaning.as_ref().unwrap().value, "road");
    }

    #[test]
    fn kana_words_and_words_outside_the_list_are_glossed() {
        let conn = db::open_in_memory().unwrap();
        let ashita = common::word(&conn, "明日", "あした", 5, 1, "tomorrow");
        let iku = common::word(&conn, "行く", "いく", 5, 2, "to go");
        common::word(&conn, "橋", "はし", 5, 3, "bridge");
        common::word(&conn, "箸", "はし", 5, 4, "chopsticks");
        common::word(&conn, "下", "した", 5, 5, "below");
        for (w, r, m) in [
            ("母", "はは", r#"["mother"]"#),
            (
                "スーパー",
                "スーパー",
                r#"["supermarket","subtitles; telop"]"#,
            ),
        ] {
            conn.execute(
                "INSERT INTO dict_form (written, reading, seq, common, meanings_en)
                 VALUES (?1, ?2, '1', 1, ?3)",
                rusqlite::params![w, r, m],
            )
            .unwrap();
        }
        let scope = Scope::from_known([iku]);

        // Câu trong đề ngữ pháp: あした (viết kana) khớp 明日; 母 và スーパー ngoài danh sách JLPT
        // được chú thích bằng JMdict; した bên trong あした không bị bắt nhầm.
        let s = scope::in_text(&conn, &scope, "あした、母＿＿スーパーへ行きます。", &[]).unwrap();
        let got: Vec<_> = s
            .iter()
            .map(|w| {
                (
                    w.surface.as_str(),
                    w.item_id,
                    w.reading.as_str(),
                    w.meaning
                        .as_ref()
                        .map(|m| (m.value.as_str(), m.origin.as_str())),
                )
            })
            .collect();
        assert_eq!(
            got,
            vec![
                ("あした", Some(ashita), "あした", Some(("tomorrow", "en"))),
                ("母", None, "はは", Some(("mother", "jmdict"))),
                (
                    "スーパー",
                    None,
                    "スーパー",
                    Some(("supermarket", "jmdict"))
                ),
            ]
        );

        // Cách đọc trùng hai từ chưa học (橋, 箸): không đoán.
        let s = scope::in_text(&conn, &scope, "はしで食べます。", &[]).unwrap();
        assert!(s.iter().all(|w| w.surface != "はし"), "{s:?}");
    }

    #[test]
    fn grammar_exercises_gloss_support_words_but_not_the_tested_ones() {
        use lingora::content::exercise::{PublicExercise, PublicPiece};
        let conn = db::open_in_memory().unwrap();
        let heya = common::word(&conn, "部屋", "へや", 5, 1, "room");
        let tsukue = common::word(&conn, "机", "つくえ", 5, 2, "desk");
        let scope = Scope::from_known([]);
        let blank = PublicExercise {
            id: 1,
            kind: "choice",
            purpose: "practice".into(),
            hint_vi: "Trong phòng có một cái bàn.".into(),
            stem: Some("部屋＿＿机があります。".into()),
            options: vec!["に".into(), "で".into(), "を".into()],
            pieces: Vec::new(),
            lefts: Vec::new(),
            rights: Vec::new(),
            form_vi: None,
        };
        // Bài kiểm trợ từ に: chưa biết 部屋, 机 không được làm sai câu trợ từ.
        let got: Vec<Option<i64>> = scope::exercise_support(&conn, &scope, &blank, &[])
            .unwrap()
            .iter()
            .map(|w| w.item_id)
            .collect();
        assert_eq!(got, vec![Some(heya), Some(tsukue)]);

        // Phương án là chính từ đang được chọn: không chú thích (lộ đáp án); từ trong câu hỏi vẫn có.
        let pick_word = PublicExercise {
            stem: Some("部屋に＿＿があります。".into()),
            options: vec!["机".into(), "いす".into()],
            ..blank.clone()
        };
        let got: Vec<Option<i64>> = scope::exercise_support(&conn, &scope, &pick_word, &[])
            .unwrap()
            .iter()
            .map(|w| w.item_id)
            .collect();
        assert_eq!(got, vec![Some(heya)]);

        // Ghép từ với nghĩa: vế trái là chính từ đang kiểm; mảnh câu thì vẫn chú thích.
        let matching = PublicExercise {
            kind: "matching",
            stem: None,
            options: Vec::new(),
            lefts: vec!["部屋".into()],
            rights: vec!["căn phòng".into()],
            pieces: vec![PublicPiece {
                index: 0,
                text: "机に".into(),
            }],
            ..blank
        };
        let got: Vec<Option<i64>> = scope::exercise_support(&conn, &scope, &matching, &[])
            .unwrap()
            .iter()
            .map(|w| w.item_id)
            .collect();
        assert_eq!(got, vec![Some(tsukue)]);
    }

    #[test]
    fn tokenized_sentences_use_the_token_ids_and_catch_kana_words() {
        let conn = db::open_in_memory().unwrap();
        let totemo = common::word(&conn, "とても", "とても", 5, 1, "very");
        let neko = common::word(&conn, "猫", "ねこ", 5, 2, "cat");
        let tok = |surface: &str, content: bool, id: Option<i64>| StoredToken {
            surface: surface.into(),
            base: surface.into(),
            reading: String::new(),
            content,
            item_id: id,
        };
        let tokens = vec![
            tok("猫", true, Some(neko)),
            tok("は", false, None),
            tok("とても", true, Some(totemo)),
            tok("かわいい", true, None),
            tok("雨", true, None),
            tok("。", false, None),
        ];
        let s = scope::in_tokens(&conn, &Scope::default(), &tokens, &[neko]).unwrap();
        assert_eq!(
            s.iter()
                .map(|w| (w.surface.as_str(), w.item_id))
                .collect::<Vec<_>>(),
            // かわいい chỉ có kana và không khớp kho: bỏ qua; 雨 là chữ Hán lạ: vẫn báo.
            vec![("とても", Some(totemo)), ("雨", None)]
        );
        let s = scope::in_tokens(&conn, &Scope::from_known([totemo]), &tokens, &[neko]).unwrap();
        assert_eq!(s.len(), 1);
    }
}
