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
    let focus = plans.focus(&today);
    assert_eq!(focus.len(), 1);
    assert!(focus[0].text.starts_with("Từ thứ ba"), "{focus:?}");
    assert_eq!(focus[0].unit_title, "Một ngày của sếp");
    let both: HashSet<i64> = [first[0], first[1], first[2]].into();
    assert_eq!(
        plans.focus(&both)[0].title.as_deref(),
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
