//! Unit Teaching Plan, bước 1: soạn trước kế hoạch cho Unit đang học rồi Unit kế tiếp (mỗi lần một
//! việc), lưu phiên bản, giữ phần sếp sửa tay khi AI soạn lại, không dùng nhầm kế hoạch khi đổi mục
//! tiêu, và kiến thức nền gửi AI kèm trạng thái theo kỹ năng do code tính.

mod common;

use std::sync::{Arc, Mutex};

use common::{kana_words, noon};
use lingora::ai::client::{AiRequest, ScriptedAi};
use lingora::ai::unit_plan_schema::{self as ups, RawAnchor, UnitPlanInput};
use lingora::ai::{self, schema, RunOutcome};
use lingora::db;
use lingora::memory::{self, Answer, Grade, Skill};
use lingora::planner::{self, roadmap, unit_plan, units};
use lingora::profile::goal;
use rusqlite::Connection;
use serde_json::{json, Value};

fn new_goal(target: i64) -> goal::NewGoal {
    goal::NewGoal {
        kind: "jlpt".into(),
        target_level: Some(target),
        self_level: None,
        exam_date: None,
        minutes_per_day: 15,
        skipped_skills: vec!["listening".into()],
    }
}

fn set_goal(conn: &Connection, g: &goal::NewGoal, at: chrono::DateTime<chrono::Utc>) {
    let day = planner::local_day(at);
    roadmap::change_goal(conn, g, "thử", at, day)
        .unwrap()
        .unwrap();
    let _ = roadmap::finalize(conn, at, day).unwrap();
}

/// Kế hoạch hợp lệ cho một Unit gồm các từ kana `words` (mã, chữ).
fn plan_reply(words: &[(i64, String)], objective: &str) -> String {
    let (a, b) = (&words[0], &words[1]);
    json!({
        "objective": objective,
        "teaching_points": [
            {"text": "Hai từ này đi cùng nhau khi kể về một ngày bình thường của sếp.",
             "item_ids": [a.0, b.0], "anchor": "a1"}
        ],
        "relations": [
            {"from": a.0, "to": b.0, "kind": "same_context", "note": "Cùng xuất hiện khi kể một ngày."}
        ],
        "anchors": [
            {"key": "a1", "ja": format!("{}と{}です。", a.1, b.1), "kana": format!("{}と{}です。", a.1, b.1),
             "vi": "Là hai thứ đó.", "uses": [a.0, b.0], "focus": []}
        ],
        "intro_order": words.iter().map(|w| w.0).collect::<Vec<_>>(),
        "practice": [
            {"item_ids": [a.0, b.0], "form": "cloze", "guided": true, "anchor": "a1"},
            {"item_ids": [a.0, b.0], "form": "matching", "guided": false}
        ]
    })
    .to_string()
}

fn unit_words(conn: &Connection, ids: &[i64]) -> Vec<(i64, String)> {
    ids.iter()
        .map(|id| {
            let l = lingora::content::item_label(conn, *id).unwrap().unwrap();
            (*id, l.text)
        })
        .collect()
}

fn plan_jobs(conn: &Connection) -> Vec<(String, String)> {
    let mut stmt = conn
        .prepare("SELECT input_key, status FROM ai_job WHERE kind = ?1 ORDER BY id")
        .unwrap();
    stmt.query_map([schema::KIND_UNIT_PLAN], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[tokio::test]
async fn plans_are_prepared_for_the_current_unit_then_the_next_and_keep_manual_edits() {
    let conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 80, 100);
    let now = noon(0);
    let day = planner::local_day(now);
    set_goal(&conn, &new_goal(5), now);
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
    let w1 = unit_words(&conn, &first);
    let w2 = unit_words(&conn, &second);
    let replies = move |req: &AiRequest| -> anyhow::Result<String> {
        Ok(match req.kind.as_str() {
            schema::KIND_PATH_UNITS => units_reply.clone(),
            _ if req.prompt.contains("Unit: Một ngày của sếp") => plan_reply(
                &w1,
                "Sếp có thể kể vài việc trong một ngày bằng câu rất ngắn.",
            ),
            _ => plan_reply(
                &w2,
                "Sếp có thể gọi tên vài đồ vật trong nhà bằng câu ngắn.",
            ),
        })
    };
    let db = Arc::new(Mutex::new(conn));
    let fake = ScriptedAi::new(replies);

    // Nhóm Unit xong thì xếp ngay kế hoạch cho Unit đang học (chưa xếp Unit kế tiếp).
    let out = ai::run_once(&db, &fake, now).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");
    let key1 = unit_plan::unit_key(g.id, &first);
    let key2 = unit_plan::unit_key(g.id, &second);
    {
        let conn = db.lock().unwrap();
        assert_eq!(
            plan_jobs(&conn),
            vec![(format!("plan:{key1}"), "pending".to_string())]
        );
        let job_input: String = conn
            .query_row(
                "SELECT input FROM ai_job WHERE kind = ?1",
                [schema::KIND_UNIT_PLAN],
                |r| r.get(0),
            )
            .unwrap();
        let job_input: UnitPlanInput = serde_json::from_str(&job_input).unwrap();
        assert_eq!(
            job_input.items.iter().map(|i| i.id).collect::<Vec<_>>(),
            first
        );
        assert_eq!(job_input.title, "Một ngày của sếp");
    }

    // Kế hoạch Unit đang học xong: lưu bản 1, rồi xếp Unit kế tiếp.
    let out = ai::run_once(&db, &fake, now).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");
    {
        let conn = db.lock().unwrap();
        let p = unit_plan::active(&conn, &key1).unwrap().unwrap();
        assert_eq!((p.version, p.origin.as_str()), (1, "ai"));
        assert_eq!(
            p.model.as_deref(),
            Some("gpt-6-sol"),
            "Sol medium từ migration"
        );
        assert!(p.plan.dropped.is_empty(), "{:?}", p.plan.dropped);
        assert!(p.plan.anchors[0].ai_filled);
        assert_eq!(plan_jobs(&conn).len(), 2);
        assert_eq!(plan_jobs(&conn)[1].0, format!("plan:{key2}"));
        // Quan hệ AI đề xuất chỉ nằm trong kế hoạch, không vào kho dùng chung.
        let ai_links: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM link WHERE kind = 'same_context'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(ai_links, 0);
    }
    let out = ai::run_once(&db, &fake, now).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");
    let conn = db.lock().unwrap();
    assert!(unit_plan::active(&conn, &key2).unwrap().is_some());
    assert!(
        !unit_plan::maybe_enqueue(&conn, now).unwrap(),
        "Unit đang học và Unit kế tiếp đã có kế hoạch"
    );
    let view = unit_plan::overview(&conn).unwrap();
    assert_eq!(view.len(), 2);
    assert!(view.iter().all(|v| v.target && v.plan.is_some()));

    // Sếp sửa tay: câu ví dụ và mục tiêu. Câu khai dùng từ mà không có từ đó thì bị từ chối.
    let unit1 = &units::stored(&conn, g.id).unwrap()[0];
    let input1 = unit_plan::build_input(&conn, &g, unit1, now).unwrap();
    let (a, b) = (
        unit_words(&conn, &first)[0].clone(),
        unit_words(&conn, &first)[1].clone(),
    );
    let bad = unit_plan::PlanEdit {
        anchors: Some(vec![RawAnchor {
            key: "s1".into(),
            ja: "これはペンです。".into(),
            kana: "これはぺんです。".into(),
            vi: "Đây là cái bút.".into(),
            uses: vec![a.0],
            focus: vec![],
        }]),
        ..Default::default()
    };
    assert!(unit_plan::edit(&conn, &input1, &bad, now).unwrap().is_err());
    assert_eq!(unit_plan::history(&conn, &key1).unwrap().len(), 1);
    let good = unit_plan::PlanEdit {
        objective: Some("Sếp có thể nói hai việc mình làm buổi sáng bằng câu ngắn.".into()),
        anchors: Some(vec![RawAnchor {
            key: "s1".into(),
            ja: format!("あさは{}と{}。", a.1, b.1),
            kana: format!("あさは{}と{}。", a.1, b.1),
            vi: "Buổi sáng thì hai việc đó.".into(),
            uses: vec![a.0, b.0],
            focus: vec![],
        }]),
        ..Default::default()
    };
    let v2 = unit_plan::edit(&conn, &input1, &good, now)
        .unwrap()
        .unwrap();
    assert_eq!((v2.version, v2.origin.as_str()), (2, "manual"));
    assert_eq!(v2.edited_fields, vec!["anchors", "objective"]);
    assert!(!v2.plan.anchors[0].ai_filled);
    // Điểm giảng và bước luyện dựa trên anchor “a1” cũ bị bỏ theo; quan hệ vẫn được dùng ở câu mới.
    assert!(v2.plan.teaching_points.is_empty());
    assert_eq!(v2.plan.practice.len(), 1);
    assert_eq!(v2.plan.relations.len(), 1);

    // AI soạn lại (ví dụ khi đổi khuôn): giữ phần sếp sửa tay, phần còn lại theo bản mới.
    let fresh = ups::validate(
        &input1,
        serde_json::from_str::<Value>(&plan_reply(
            &unit_words(&conn, &first),
            "Sếp có thể kể vài việc trong một ngày bằng câu rất ngắn.",
        ))
        .unwrap(),
    )
    .unwrap();
    let v3 = unit_plan::save_ai(&conn, &key1, g.id, None, Some("gpt-6-sol"), &fresh, now).unwrap();
    assert_eq!((v3.version, v3.origin.as_str()), (3, "mixed"));
    assert_eq!(v3.plan.objective, v2.plan.objective);
    assert_eq!(v3.plan.anchors, v2.plan.anchors);
    // Điểm giảng của bản mới dựa trên anchor “a1” không còn (sếp đã thay câu): bị bỏ theo.
    assert!(v3.plan.teaching_points.is_empty());
    let hist = unit_plan::history(&conn, &key1).unwrap();
    assert_eq!(hist.len(), 3);
    assert_eq!(
        hist.iter().filter(|h| h.status == "active").count(),
        1,
        "chỉ một bản đang dùng"
    );

    // Đổi mục tiêu: Unit của mục tiêu mới có khoá mới, kế hoạch cũ không bị dùng, lịch sử còn nguyên.
    set_goal(&conn, &new_goal(4), noon(1));
    let g2 = goal::current_goal(&conn).unwrap().unwrap();
    assert_ne!(g2.id, g.id);
    assert!(unit_plan::overview(&conn).unwrap().is_empty());
    assert_ne!(unit_plan::unit_key(g2.id, &first), key1);
    assert_eq!(unit_plan::history(&conn, &key1).unwrap().len(), 3);
}

#[test]
fn prior_knowledge_carries_skill_states_from_real_answers() {
    let mut conn = db::open_in_memory().unwrap();
    let kj = common::kanji(&conn, "学", &["học"], Some(63), "study");
    let w = common::word(&conn, "学生", "がくせい", 5, 1, "student");
    let other = common::word(&conn, "先生", "せんせい", 5, 2, "teacher");
    let now = noon(0);
    set_goal(&conn, &new_goal(5), now);
    let g = goal::current_goal(&conn).unwrap().unwrap();
    // Sếp đã học chữ 学: một lần sai, một lần đúng không gợi ý.
    lingora::profile::start_learning(&conn, kj, now).unwrap();
    let card = memory::ensure_card(&conn, kj, Skill::Kanji, now).unwrap();
    for (i, grade) in [Grade::Again, Grade::Good].into_iter().enumerate() {
        let at = now + chrono::Duration::minutes(i as i64 + 1);
        let a = Answer {
            grade,
            shown_at: at,
            response_ms: 3000,
            exercise_type: "choice".into(),
            session_id: None,
        };
        memory::answer(&mut conn, card, &a, at).unwrap().unwrap();
    }
    let unit = units::Unit {
        seq: 1,
        title: "Ở trường".into(),
        can_do: "Sếp có thể nói về người ở trường.".into(),
        why: "Các từ chỉ người ở trường.".into(),
        item_ids: vec![w, other],
    };
    let input = unit_plan::build_input(&conn, &g, &unit, noon(1)).unwrap();
    assert_eq!(input.items.len(), 2);
    let prior = input
        .prior
        .iter()
        .find(|p| p.id == kj)
        .expect("chữ 学 là kiến thức nền của 学生");
    assert_eq!(
        prior.skills.get("kanji").map(String::as_str),
        Some("weak"),
        "vừa sai chữ này trong thời hạn can thiệp: đang yếu, không mặc định là đã vững"
    );
    assert!(input
        .known_relations
        .iter()
        .any(|r| r.from == w && r.to == kj && r.kind == "kanji_in_word"));
    assert!(ups::prompt(&input).contains("chữ Hán đang yếu"));
}
