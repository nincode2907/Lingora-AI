//! Chat với Coach: câu gợi ý do code trả lời bằng số thật khi không có AI, luồng hai bước AI (chọn
//! công cụ → viết lời đáp), câu hỏi nối tiếp, phần kiểm lời đáp, từng công cụ và tính chỉ đọc.

mod common;

use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, NaiveDate, Utc};
use common::{kana_words, pattern, seed};
use lingora::ai::chat_schema::{ToolArgs, ToolCall, READ_TOOLS};
use lingora::ai::client::ScriptedAi;
use lingora::ai::schema::{KIND_COACH_CHAT_ANSWER, KIND_COACH_CHAT_PLAN};
use lingora::ai::{self, RunOutcome};
use lingora::coach::chat::{self, tools, Ask, AskError};
use lingora::coach::{proposal, store};
use lingora::content;
use lingora::db;
use lingora::memory::{self, Grade, Skill};
use lingora::planner::{self, roadmap};
use lingora::profile::goal::{self, NewGoal};
use rusqlite::Connection;
use serde_json::json;

const DAY: &str = "2026-12-10";

fn d(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

fn at(day: &str, k: i64) -> DateTime<Utc> {
    planner::day_start_utc(d(day)) + Duration::hours(12) + Duration::seconds(k)
}

struct World {
    conn: Connection,
    words: Vec<i64>,
    grammar: Vec<i64>,
}

fn feed(conn: &mut Connection, item: i64, skill: Skill, when: DateTime<Utc>, good: bool) {
    let card = memory::ensure_card(conn, item, skill, when).unwrap();
    let ans = memory::Answer {
        grade: if good { Grade::Good } else { Grade::Again },
        shown_at: when - Duration::seconds(5),
        response_ms: 5000,
        exercise_type: "choice".into(),
        session_id: None,
    };
    memory::answer(conn, card, &ans, when).unwrap().unwrap();
}

/// Kho mẫu, mục tiêu 30 phút mỗi ngày, bốn ngày học (có mục sai lặp lại ở hai ngày).
fn world() -> World {
    let mut conn = db::open_in_memory().unwrap();
    let s = seed(&conn);
    let mut words = vec![s.gakusei, s.sensei, s.watashi, s.hon, s.yasumu, s.aru];
    words.extend(kana_words(&conn, 5, 30, 100));
    let grammar = vec![
        pattern(&conn, "〜ている", 5, 1),
        pattern(&conn, "〜てから", 5, 2),
    ];
    roadmap::change_goal(
        &conn,
        &NewGoal {
            kind: "general".into(),
            target_level: None,
            self_level: None,
            exam_date: None,
            minutes_per_day: 30,
            skipped_skills: vec![],
        },
        "Khảo sát đầu tiên",
        at("2026-12-05", 0),
        d("2026-12-05"),
    )
    .unwrap()
    .unwrap();
    for (di, day) in ["2026-12-06", "2026-12-07", "2026-12-08", "2026-12-09"]
        .iter()
        .enumerate()
    {
        for (i, w) in words.iter().take(8).enumerate() {
            // Hai từ đầu sai ở mọi ngày: thành mục gặp khó lặp lại.
            feed(
                &mut conn,
                *w,
                Skill::Meaning,
                at(day, (di * 100 + i) as i64),
                i >= 2,
            );
        }
        feed(
            &mut conn,
            grammar[0],
            Skill::Usage,
            at(day, (di * 100 + 50) as i64),
            true,
        );
    }
    World {
        conn,
        words,
        grammar,
    }
}

fn ask_q(w: &World, question: &str, suggestion: Option<&str>, ai: bool, k: i64) -> chat::TurnView {
    chat::ask(
        &w.conn,
        &Ask {
            question: question.into(),
            screen: Some("home".into()),
            item_id: None,
            suggestion: suggestion.map(str::to_string),
            thread_id: Some(1),
        },
        ai,
        at(DAY, k),
        d(DAY),
    )
    .unwrap()
    .map(|a| a.turn)
    .unwrap()
}

fn rows(conn: &Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

/// Toàn bộ nội dung database (mọi bảng, mọi dòng, mọi cột, theo thứ tự rowid) và lược đồ, dạng chữ để
/// so trước và sau: bắt cả lệnh UPDATE không đổi số dòng.
fn snapshot(conn: &Connection) -> String {
    let mut out = String::new();
    let tables: Vec<(String, String)> = conn
        .prepare("SELECT name, COALESCE(sql, '') FROM sqlite_master WHERE type IN ('table', 'index', 'trigger', 'view') ORDER BY type, name")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    for (name, sql) in &tables {
        out.push_str(&format!("## {name}\n{sql}\n"));
        let is_table: bool = conn
            .query_row(
                "SELECT type = 'table' FROM sqlite_master WHERE name = ?1",
                [name],
                |r| r.get(0),
            )
            .unwrap();
        if !is_table {
            continue;
        }
        let without_rowid = sql.to_uppercase().contains("WITHOUT ROWID");
        let order = if without_rowid { "" } else { " ORDER BY rowid" };
        let mut stmt = conn
            .prepare(&format!("SELECT * FROM \"{name}\"{order}"))
            .unwrap();
        let n = stmt.column_count();
        let mut rows = stmt.query([]).unwrap();
        while let Some(r) = rows.next().unwrap() {
            for i in 0..n {
                let v: rusqlite::types::Value = r.get(i).unwrap();
                out.push_str(&format!("{v:?}|"));
            }
            out.push('\n');
        }
    }
    let uv: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    out.push_str(&format!("user_version={uv}\n"));
    out
}

fn text_of(t: &chat::TurnView) -> String {
    t.answer.as_ref().unwrap()["text"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn the_five_sample_questions_are_answered_by_code_with_real_numbers_when_ai_is_off() {
    let w = world();
    for (i, (id, must_have)) in [
        ("why_few_new", "đến hạn"),
        ("enough_for_goal", "chưa học"),
        ("more_minutes", "Thêm 5 phút"),
        // Mã cũ, màn mở từ trước còn gửi.
        ("plus_one", "Thêm 5 phút"),
        ("exam_minutes", "ngày thi"),
        ("busy_5min", "5 phút"),
        ("weak_where", "yếu"),
        // «Hôm nay học gì rồi»: phần đã làm (nhật ký), không phải phần còn lại (nhanxet mục 5).
        ("today_done", "nay"),
    ]
    .iter()
    .enumerate()
    {
        let text = chat::SUGGESTIONS
            .iter()
            .find(|s| s.id == *id)
            .map_or("Nếu tăng thêm 1 từ mỗi ngày thì sao?", |s| s.text);
        let t = ask_q(&w, text, Some(id), false, i as i64);
        assert_eq!(t.status, "done", "{id}");
        assert_eq!(t.source.as_deref(), Some("code"), "{id}");
        let text = text_of(&t);
        assert!(text.contains(must_have), "{id}: {text}");
        assert!(!text.contains('{'), "{id}: còn mã chưa điền: {text}");
        assert!(
            text.chars().any(|c| c.is_ascii_digit()),
            "{id}: lời do code soạn phải có số thật: {text}"
        );
        let a = t.answer.as_ref().unwrap();
        assert!(
            !a["evidence"].as_array().unwrap().is_empty(),
            "{id}: thiếu căn cứ"
        );
    }
    // Không việc AI nào được xếp.
    assert_eq!(rows(&w.conn, "ai_job"), 0);
}

#[test]
fn a_free_question_without_ai_says_so_and_points_to_the_suggestions() {
    let w = world();
    let t = ask_q(&w, "Trợ từ に khác で thế nào?", None, false, 0);
    assert_eq!(t.source.as_deref(), Some("code"));
    assert!(text_of(&t).contains("câu gợi ý"));
}

#[test]
fn every_tool_returns_data_and_leaves_no_trace() {
    let w = world();
    roadmap::finalize(&w.conn, at(DAY, 0), d(DAY)).unwrap();
    let before = snapshot(&w.conn);
    assert!(
        before.contains("## review_log"),
        "ảnh chụp phải có các bảng"
    );
    let calls: Vec<ToolCall> = READ_TOOLS
        .iter()
        .map(|(name, _)| ToolCall {
            name: (*name).to_string(),
            args: match *name {
                "get_item_details" | "get_related_items" => ToolArgs {
                    item_id: Some(w.grammar[0]),
                    ..ToolArgs::default()
                },
                "search_knowledge" => ToolArgs {
                    query: Some("学生".into()),
                    ..ToolArgs::default()
                },
                "simulate_learning_pace" => ToolArgs {
                    minutes: Some(45),
                    ..ToolArgs::default()
                },
                _ => ToolArgs::default(),
            },
        })
        .collect();
    let ctx = tools::Ctx {
        now: at(DAY, 0),
        today: d(DAY),
    };
    // Mỗi lần tối đa bốn công cụ như khi AI chọn; ở đây chạy lần lượt từng cái.
    for call in &calls {
        let out = tools::run(&w.conn, std::slice::from_ref(call), 1, ctx).unwrap();
        let o = &out[0];
        assert_eq!(o.name, call.name);
        assert!(
            !o.facts.is_empty() || !o.notes.is_empty(),
            "{} không trả gì",
            o.name
        );
        assert!(
            !o.notes.iter().any(|n| n.contains("chưa lấy được dữ liệu")),
            "{} lỗi: {:?}",
            o.name,
            o.notes
        );
        for f in &o.facts {
            assert!(
                f.key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
                "mã số liệu lạ: {}",
                f.key
            );
            assert!(!f.value.trim().is_empty(), "{}", f.key);
        }
    }
    // So từng ô của mọi bảng, không chỉ số dòng: một lệnh UPDATE lọt ra ngoài cũng bị bắt.
    let after = snapshot(&w.conn);
    assert!(
        before == after,
        "công cụ chat phải chỉ đọc: nội dung database đã đổi"
    );
    // Chạy cả bốn công cụ trong một vòng như khi AI chọn: vẫn không để lại dấu.
    tools::run(&w.conn, &calls[..4], 1, ctx).unwrap();
    tools::run(&w.conn, &calls[4..8], 2, ctx).unwrap();
    assert!(
        snapshot(&w.conn) == before,
        "một vòng nhiều công cụ cũng phải chỉ đọc"
    );

    // Vài công cụ cụ thể.
    let one = |name: &str, args: ToolArgs| {
        tools::run(
            &w.conn,
            &[ToolCall {
                name: name.into(),
                args,
            }],
            1,
            ctx,
        )
        .unwrap()
        .remove(0)
    };
    let plan = one("get_today_plan", ToolArgs::default());
    assert!(plan.value("plan_due").is_some());
    assert_eq!(plan.value("plan_minutes"), Some("30 phút"));
    let sim = one(
        "simulate_learning_pace",
        ToolArgs {
            minutes: Some(45),
            ..ToolArgs::default()
        },
    );
    assert_eq!(sim.value("sim45_minutes"), Some("45 phút"));
    assert!(sim.offers.iter().any(|o| o.id == "pace_45"));
    assert!(sim.blocks.iter().any(|b| b.kind == "table"));
    assert!(sim.blocks.iter().any(|b| b.kind == "simulator"));
    let found = one(
        "search_knowledge",
        ToolArgs {
            query: Some("学生".into()),
            ..ToolArgs::default()
        },
    );
    assert!(found.notes.iter().any(|n| n.contains("学生")));
    let gaps = one("get_knowledge_gaps", ToolArgs::default());
    assert_eq!(gaps.value("gaps_repeat"), Some("2 mục"));
    let fc = one("get_review_forecast", ToolArgs::default());
    assert!(fc.signal.is_some());
    assert!(fc.blocks.iter().any(|b| b.kind == "chart"));
    let methods = one("get_learning_methods", ToolArgs::default());
    let ids: Vec<&str> = methods.methods.iter().map(|m| m.id.as_str()).collect();
    // Chỉ phương pháp có dấu vết áp dụng: sếp đã trả lời và có mục tiêu, nhưng chưa mở gợi ý,
    // chưa mở buổi 5 phút, chưa có bước đối chiếu cặp dễ nhầm.
    assert!(ids.contains(&"spaced-repetition"), "{ids:?}");
    assert!(ids.contains(&"goal-chunking"), "{ids:?}");
    for not_yet in [
        "hint-ladder",
        "five-minute-rule",
        "interleaving-confusables",
    ] {
        assert!(
            !ids.contains(&not_yet),
            "{not_yet} chưa áp dụng mà vẫn được gắn: {ids:?}"
        );
    }
    assert!(methods
        .notes
        .iter()
        .any(|n| n.contains("chưa áp dụng với sếp")));

    // Lời do code soạn cho “app đang dùng phương pháp nào” cũng chỉ kể phương pháp đã áp dụng.
    let t = ask_q(
        &w,
        "App đang dùng phương pháp học nào cho tôi?",
        Some("which_method"),
        false,
        40,
    );
    let shown: Vec<String> = t.answer.as_ref().unwrap()["methods"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap().to_string())
        .collect();
    assert!(!shown.is_empty());
    assert!(!shown.iter().any(|x| x == "hint-ladder"), "{shown:?}");
    assert!(text_of(&t).contains("chưa gặp"), "{}", text_of(&t));
    let detail = one(
        "get_item_details",
        ToolArgs {
            item_id: Some(w.words[0]),
            ..ToolArgs::default()
        },
    );
    assert!(detail.blocks.iter().any(|b| b.kind == "items"));
}

async fn drain(
    db: &Arc<Mutex<Connection>>,
    ai: &ScriptedAi,
    now: DateTime<Utc>,
) -> Vec<RunOutcome> {
    let mut out = Vec::new();
    while let Some(o) = ai::run_once(db, ai, now).await.unwrap() {
        out.push(o);
        assert!(out.len() < 10, "hàng đợi không dừng");
    }
    out
}

fn turn(db: &Arc<Mutex<Connection>>, id: i64) -> chat::TurnView {
    chat::turn_view(&db.lock().unwrap(), id).unwrap().unwrap()
}

const PLAN_TODAY: &str = r#"{"topic": "Kế hoạch hôm nay", "intent": "Sếp hỏi vì sao hôm nay ít mục mới.",
  "kind": "advice", "tools": [{"name": "get_today_plan"}, {"name": "get_review_forecast"}]}"#;

const ANSWER_TODAY: &str = r#"{"text": "Hôm nay sếp còn {plan_due} đến hạn, nên em để thẻ ôn đi trước và phần còn lại mới dành cho mục mới. Trong ba mươi ngày tới mỗi ngày học cần khoảng {fc_avg}; khi lượng ôn giảm thì mục mới tăng lại.",
  "blocks": ["b1"], "evidence_keys": ["plan_minutes"], "methods": ["spaced-repetition"],
  "next": "Ôn hết thẻ đến hạn trước rồi mới học mục mới.", "proposal": null, "insight": null, "more_tools": []}"#;

#[tokio::test]
async fn a_free_question_runs_two_ai_steps_and_stores_a_grounded_answer() {
    let w = world();
    let t = ask_q(&w, "Tại sao hôm nay học ít từ mới?", None, true, 0);
    assert_eq!(t.status, "pending");
    // Một câu đang chờ mỗi lúc.
    let again = chat::ask(
        &w.conn,
        &Ask {
            question: "Câu nữa".into(),
            ..Ask::default()
        },
        true,
        at(DAY, 1),
        d(DAY),
    )
    .unwrap();
    assert_eq!(again.err(), Some(AskError::Busy(t.id)));

    let ai = ScriptedAi::new(|req| {
        Ok(if req.kind == KIND_COACH_CHAT_PLAN {
            PLAN_TODAY.to_string()
        } else {
            ANSWER_TODAY.to_string()
        })
    });
    let db = Arc::new(Mutex::new(w.conn));
    let outs = drain(&db, &ai, at(DAY, 5)).await;
    assert_eq!(outs.len(), 2, "{outs:?}");
    assert!(outs.iter().all(|o| matches!(o, RunOutcome::Done { .. })));
    // Chat dùng model riêng của nó (migration 0014).
    let reqs = ai.requests();
    assert_eq!(reqs[1].kind, KIND_COACH_CHAT_ANSWER);
    assert_eq!(
        (reqs[1].model.as_str(), reqs[1].reasoning.as_str()),
        ("gpt-6-sol", "medium")
    );
    // Lời nhắc bước hai chỉ đưa số dưới dạng mã.
    assert!(reqs[1].prompt.contains("{plan_due}"));

    let t = turn(&db, t.id);
    assert_eq!(t.status, "done");
    assert_eq!(t.source.as_deref(), Some("ai"));
    // Độ trễ từng bước được ghi để đo khi chạy codex-server thật.
    let timing = t.timing.clone().unwrap();
    assert_eq!(timing["plan"]["model"], "gpt-6-luna");
    assert!(timing["plan"]["ms"].as_i64().is_some());
    assert_eq!(timing["answer"].as_array().unwrap().len(), 1);
    assert_eq!(timing["answer"][0]["model"], "gpt-6-sol");
    assert_eq!(
        t.intent.as_deref(),
        Some("Sếp hỏi vì sao hôm nay ít mục mới.")
    );
    let a = t.answer.unwrap();
    let text = a["text"].as_str().unwrap();
    assert!(!text.contains('{'), "{text}");
    assert!(text.contains("thẻ"), "{text}");
    let ev: Vec<&str> = a["evidence"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["key"].as_str().unwrap())
        .collect();
    assert_eq!(ev, vec!["plan_minutes", "plan_due", "fc_avg"]);
    assert_eq!(a["blocks"].as_array().unwrap().len(), 1);
    assert_eq!(a["blocks"][0]["kind"], "metrics");
    assert_eq!(a["methods"][0]["name"], "Lặp lại ngắt quãng");
    assert_eq!(a["kind"], "advice");
}

#[tokio::test]
async fn a_follow_up_is_understood_and_becomes_a_proposal_that_waits_for_approval() {
    let w = world();
    let first = ask_q(&w, "Nếu học 45 phút mỗi ngày thì sao?", None, true, 0);
    let ai = ScriptedAi::new(|req| {
        Ok(if req.kind == KIND_COACH_CHAT_PLAN {
            json!({"topic": "Nhịp học", "intent": "Sếp muốn xem nhịp bốn mươi lăm phút mỗi ngày.",
                   "kind": "compare",
                   "tools": [{"name": "simulate_learning_pace", "args": {"minutes": 45}}]})
            .to_string()
        } else if req.prompt.contains("Áp dụng phương án đó") {
            json!({"text": "Em đã chuẩn bị thẻ đề xuất nhịp {sim45_minutes} để sếp duyệt. Trong mô phỏng, nhịp này có {sim45_over_days} vượt ngân sách.",
                   "blocks": ["b2"], "proposal": {"type": "pace", "offer": "pace_45"}})
            .to_string()
        } else {
            json!({"text": "Với {sim45_minutes}, bảng dưới cho thấy lượng tiếp cận và thời gian ôn theo từng mốc. Số ngày vượt ngân sách trong mô phỏng là {sim45_over_days}.",
                   "blocks": ["b2"]})
            .to_string()
        })
    });
    let db = Arc::new(Mutex::new(w.conn));
    drain(&db, &ai, at(DAY, 5)).await;
    let t1 = turn(&db, first.id);
    assert_eq!(t1.source.as_deref(), Some("ai"), "{:?}", t1.answer);
    assert_eq!(t1.answer.as_ref().unwrap()["blocks"][0]["kind"], "table");

    // Câu nối tiếp trong cùng cuộc trò chuyện.
    let second = {
        let c = db.lock().unwrap();
        chat::ask(
            &c,
            &Ask {
                question: "Áp dụng phương án đó giúp tôi".into(),
                screen: Some("roadmap".into()),
                thread_id: Some(t1.thread_id),
                ..Ask::default()
            },
            true,
            at(DAY, 60),
            d(DAY),
        )
        .unwrap()
        .unwrap()
        .turn
    };
    assert_eq!(second.thread_id, t1.thread_id);
    drain(&db, &ai, at(DAY, 65)).await;
    // Bước chọn công cụ của câu thứ hai nhận lại lượt trước và phương án đã bàn.
    let plan_prompt = ai
        .requests()
        .into_iter()
        .rfind(|r| r.kind == KIND_COACH_CHAT_PLAN)
        .unwrap()
        .prompt;
    assert!(plan_prompt.contains("Nếu học 45 phút mỗi ngày thì sao?"));
    assert!(plan_prompt.contains("pace_45 = 45 phút mỗi ngày"));
    assert!(plan_prompt.contains("Mục đích cuộc trò chuyện tới lúc này: Nhịp học"));

    let t2 = turn(&db, second.id);
    let a = t2.answer.unwrap();
    assert_eq!(a["proposal"]["type"], "pace");
    assert_eq!(a["proposal"]["minutes"], 45);
    assert_eq!(a["proposal"]["current_minutes"], 30);
    // Coach không tự đổi nhịp: mục tiêu vẫn 30 phút cho tới khi sếp bấm áp dụng.
    let c = db.lock().unwrap();
    assert_eq!(goal::current_goal(&c).unwrap().unwrap().minutes_per_day, 30);
}

#[tokio::test]
async fn a_rejected_answer_is_retried_once_then_code_answers_with_the_tool_data() {
    let w = world();
    let t = ask_q(&w, "Tại sao hôm nay học ít từ mới?", None, true, 0);
    let ai = ScriptedAi::new(|req| {
        Ok(if req.kind == KIND_COACH_CHAT_PLAN {
            PLAN_TODAY.to_string()
        } else {
            // Tự viết chữ số: bị bỏ.
            json!({"text": "Hôm nay sếp còn 42 thẻ đến hạn nên em để thẻ ôn đi trước rồi mới tới mục mới."})
                .to_string()
        })
    });
    let db = Arc::new(Mutex::new(w.conn));
    let outs = drain(&db, &ai, at(DAY, 5)).await;
    // Chọn công cụ xong; lời đáp sai khuôn hai lần (lần hai kèm lý do) rồi dừng.
    assert_eq!(outs.len(), 3, "{outs:?}");
    assert!(matches!(
        outs[1],
        RunOutcome::Failed {
            will_retry: true,
            ..
        }
    ));
    assert!(matches!(
        outs[2],
        RunOutcome::Failed {
            will_retry: false,
            ..
        }
    ));
    assert!(ai.requests()[2].prompt.contains("LƯU Ý"));
    let t = turn(&db, t.id);
    assert_eq!(t.status, "done");
    assert_eq!(t.source.as_deref(), Some("code"));
    let a = t.answer.unwrap();
    assert!(!a["blocks"].as_array().unwrap().is_empty());
    assert!(!a["evidence"].as_array().unwrap().is_empty());
    assert!(!a["text"].as_str().unwrap().contains("42"));
}

#[tokio::test]
async fn when_ai_is_down_a_suggested_question_still_gets_the_code_answer() {
    let w = world();
    let s = chat::SUGGESTIONS
        .iter()
        .find(|s| s.id == "more_minutes")
        .unwrap();
    let t = ask_q(&w, s.text, Some("more_minutes"), true, 0);
    assert_eq!(t.status, "pending");
    let ai = ScriptedAi::failing();
    let db = Arc::new(Mutex::new(w.conn));
    let outs = drain(&db, &ai, at(DAY, 5)).await;
    assert_eq!(outs.len(), 1);
    let t = turn(&db, t.id);
    assert_eq!(t.source.as_deref(), Some("code"));
    assert!(text_of(&t).contains("Thêm 5 phút"));
    // Hết kẹt: gửi được câu kế tiếp.
    let c = db.lock().unwrap();
    assert!(chat::ask(
        &c,
        &Ask {
            question: "Câu kế tiếp".into(),
            thread_id: Some(t.thread_id),
            ..Ask::default()
        },
        false,
        at(DAY, 9),
        d(DAY)
    )
    .unwrap()
    .is_ok());
}

#[tokio::test]
async fn a_second_tool_round_an_insight_and_a_method_proposal_are_stored() {
    let w = world();
    let t = ask_q(&w, "Tôi đang yếu ở phần nào?", None, true, 0);
    let ai = ScriptedAi::new(|req| {
        Ok(if req.kind == KIND_COACH_CHAT_PLAN {
            json!({"topic": "Điểm yếu", "intent": "Sếp hỏi mình đang yếu ở phần nào.",
                   "kind": "advice", "tools": [{"name": "get_error_patterns"}]})
            .to_string()
        } else if !req.prompt.contains("{gaps_repeat}") {
            json!({"more_tools": [{"name": "get_knowledge_gaps"}]}).to_string()
        } else {
            json!({"text": "Hai tuần gần đây có {gaps_repeat} sếp gặp khó ở nhiều ngày học, nên em muốn ưu tiên củng cố các mục đó trước khi mở rộng thêm.",
                   "blocks": [], "evidence_keys": [],
                   "next": "Thử nói to câu ví dụ trước khi lật thẻ ở các mục này.",
                   "proposal": {"type": "method", "text": "Nói to câu ví dụ trước khi lật thẻ với các mục gặp khó lặp lại."},
                   "insight": {"kind": "weakness", "text": "Sếp gặp khó lặp lại ở một nhóm nhỏ từ vựng thay vì dàn đều.", "evidence_keys": ["gaps_repeat"]}})
            .to_string()
        })
    });
    let db = Arc::new(Mutex::new(w.conn));
    let outs = drain(&db, &ai, at(DAY, 5)).await;
    assert_eq!(outs.len(), 3, "{outs:?}");
    assert!(outs.iter().all(|o| matches!(o, RunOutcome::Done { .. })));
    let t = turn(&db, t.id);
    let a = t.answer.unwrap();
    assert_eq!(a["proposal"]["type"], "method");
    assert_eq!(a["insight_saved"], true);
    let c = db.lock().unwrap();
    assert!(proposal::has_pending(&c).unwrap());
    let insights = store::list_insights(&c, 5).unwrap();
    assert_eq!(insights[0].event, "chat");
    assert_eq!(insights[0].evidence[0]["value"], "2 mục");
    // Chính bước viết lời đáp (Sol) xin thêm công cụ; không quay lại bước chọn công cụ (Luna).
    let reqs = ai.requests();
    let kinds: Vec<&str> = reqs.iter().map(|r| r.kind.as_str()).collect();
    assert_eq!(
        kinds,
        vec![
            KIND_COACH_CHAT_PLAN,
            KIND_COACH_CHAT_ANSWER,
            KIND_COACH_CHAT_ANSWER
        ]
    );
    assert_eq!(
        (reqs[1].model.as_str(), reqs[2].model.as_str()),
        ("gpt-6-sol", "gpt-6-sol")
    );
    assert_eq!(reqs[0].model, "gpt-6-luna");
    // Vòng một được mời xin thêm; vòng hai có số liệu của công cụ mới và không còn được xin thêm.
    assert!(reqs[1].prompt.contains("xin thêm công cụ MỘT lần"));
    assert!(reqs[2].prompt.contains("{gaps_repeat}"));
    assert!(!reqs[2].prompt.contains("xin thêm công cụ MỘT lần"));
}

/// Đề xuất → sếp duyệt → thực thi: lời đáp chỉ tạo thẻ (nhịp) hoặc đề xuất chờ duyệt (phương pháp);
/// không gì đổi cho tới khi sếp bấm; sau khi sếp quyết, thẻ đọc lại đúng trạng thái.
#[tokio::test]
async fn proposals_change_nothing_until_approved_and_remember_the_decision() {
    let w = world();
    let pace_q = ask_q(&w, "Học 45 phút mỗi ngày được không?", None, true, 0);
    // Lời nhắc của câu sau có cả lượt trước, nên nhận câu theo nội dung riêng của nó.
    let ai = ScriptedAi::new(|req| {
        let method = req.prompt.contains("Mấy từ hay quên");
        Ok(if req.kind == KIND_COACH_CHAT_PLAN {
            if method {
                json!({"topic": "Cách học", "intent": "Sếp hỏi cách học mục khó.", "kind": "advice",
                       "tools": [{"name": "get_knowledge_gaps"}]})
            } else {
                json!({"topic": "Nhịp học", "intent": "Sếp muốn đổi sang bốn mươi lăm phút.", "kind": "compare",
                       "tools": [{"name": "simulate_learning_pace", "args": {"minutes": 45}}]})
            }
            .to_string()
        } else if req.prompt.contains("{gaps_repeat}") {
            json!({"text": "Có {gaps_repeat} sếp gặp khó ở nhiều ngày học, nên em đề xuất thử một cách ôn khác cho nhóm này.",
                   "blocks": [], "proposal": {"type": "method", "text": "Nói to câu ví dụ trước khi lật thẻ với các mục gặp khó lặp lại."}})
            .to_string()
        } else {
            json!({"text": "Với {sim45_minutes}, mô phỏng có {sim45_over_days} vượt ngân sách, nên nhịp này vẫn nằm trong sức sếp. Em chuẩn bị sẵn thẻ đề xuất để sếp tự duyệt.",
                   "blocks": ["b2"], "proposal": {"type": "pace", "offer": "pace_45"}})
            .to_string()
        })
    });
    let db = Arc::new(Mutex::new(w.conn));
    drain(&db, &ai, at(DAY, 5)).await;

    // Nhịp học: thẻ còn mở, mục tiêu chưa đổi, không có bản lộ trình mới.
    let versions = |c: &Connection| rows(c, "learner_goal");
    let (goals_before, t) = {
        let c = db.lock().unwrap();
        (
            versions(&c),
            chat::turn_view(&c, pace_q.id).unwrap().unwrap(),
        )
    };
    let p = &t.answer.as_ref().unwrap()["proposal"];
    assert_eq!(p["type"], "pace", "{:?}", t.answer);
    assert_eq!(p["status"], "open");
    {
        let c = db.lock().unwrap();
        assert_eq!(goal::current_goal(&c).unwrap().unwrap().minutes_per_day, 30);
        // Sếp bấm áp dụng: cùng đường với POST /api/roadmap/pace.
        let g = goal::current_goal(&c).unwrap().unwrap();
        let ng = NewGoal {
            kind: g.kind.clone(),
            target_level: g.target_level,
            self_level: g.self_level,
            exam_date: g.exam_date.map(|d| d.to_string()),
            minutes_per_day: 45,
            skipped_skills: g.skipped_skills.clone(),
        };
        roadmap::change_goal(
            &c,
            &ng,
            "Đổi nhịp học: 30 → 45 phút mỗi ngày (sếp đồng ý đề xuất của Coach trong chat)",
            at(DAY, 30),
            d(DAY),
        )
        .unwrap()
        .unwrap();
        assert_eq!(goal::current_goal(&c).unwrap().unwrap().minutes_per_day, 45);
        assert_eq!(versions(&c), goals_before + 1);
        // Tải lại cuộc trò chuyện: thẻ ghi đã áp dụng.
        let t = chat::turn_view(&c, pace_q.id).unwrap().unwrap();
        assert_eq!(t.answer.unwrap()["proposal"]["status"], "applied");
    }

    // Phương pháp: vào hàng chờ duyệt, trạng thái đọc từ coach_proposal.
    let method_q = {
        let c = db.lock().unwrap();
        chat::ask(
            &c,
            &Ask {
                question: "Mấy từ hay quên thì học sao?".into(),
                thread_id: Some(pace_q.thread_id),
                ..Ask::default()
            },
            true,
            at(DAY, 60),
            d(DAY),
        )
        .unwrap()
        .unwrap()
        .turn
    };
    drain(&db, &ai, at(DAY, 65)).await;
    let c = db.lock().unwrap();
    let t = chat::turn_view(&c, method_q.id).unwrap().unwrap();
    let p = t.answer.unwrap()["proposal"].clone();
    assert_eq!(p["type"], "method");
    assert_eq!(p["status"], "pending");
    let id = p["id"].as_i64().unwrap();
    proposal::accept(&c, id, at(DAY, 70), d(DAY))
        .unwrap()
        .unwrap();
    let thread = chat::thread(&c, Some(pace_q.thread_id), at(DAY, 71), d(DAY)).unwrap();
    let last = thread.last().unwrap();
    assert_eq!(
        last.answer.as_ref().unwrap()["proposal"]["status"],
        "accepted"
    );
    // Lượt trước vẫn ghi đã áp dụng nhịp.
    assert_eq!(
        thread[0].answer.as_ref().unwrap()["proposal"]["status"],
        "applied"
    );
    // Đề xuất đã quyết không quyết lại được.
    assert!(proposal::reject(&c, id, at(DAY, 72), d(DAY))
        .unwrap()
        .is_err());
}

#[test]
fn a_question_stuck_too_long_is_settled_by_code_when_the_thread_is_read() {
    let w = world();
    let t = ask_q(&w, "Tôi đang yếu ở phần nào?", Some("weak_where"), true, 0);
    assert_eq!(t.status, "pending");
    let soon = chat::thread(&w.conn, None, at(DAY, 60), d(DAY)).unwrap();
    assert_eq!(soon[0].status, "pending");
    let late = chat::thread(&w.conn, None, at(DAY, chat::STALE_AFTER_SECS + 5), d(DAY)).unwrap();
    assert_eq!(late[0].status, "done");
    assert_eq!(late[0].source.as_deref(), Some("code"));
}

#[test]
fn suggestions_follow_the_screen_and_the_item_in_view() {
    let ids = |screen: &str, item: bool| -> Vec<&str> {
        chat::suggestions_for(screen, item)
            .into_iter()
            .map(|s| s.id)
            .collect()
    };
    assert!(ids("home", false).contains(&"why_few_new"));
    assert_eq!(ids("home", false)[0], "today_done");
    assert!(ids("roadmap", false).contains(&"more_minutes"));
    assert_eq!(ids("grammar", true)[0], "explain_item");
    for screen in ["home", "roadmap", "review", "progress", "khong-co"] {
        let n = ids(screen, false).len();
        assert!((3..=4).contains(&n), "{screen}: {n}");
    }
    let w = world();
    let found = content::search(&w.conn, content::LANG_JA, "学生", 5).unwrap();
    assert_eq!(found[0].text, "学生");
}

/// Mục tiêu có ngày thi: Coach trả số phút cần tính ngược từ ngày thi, và so được thêm vài phút.
#[test]
fn exam_question_is_computed_backwards_from_the_exam_date() {
    let w = world();
    roadmap::change_goal(
        &w.conn,
        &NewGoal {
            kind: "jlpt".into(),
            target_level: Some(5),
            self_level: None,
            exam_date: Some("2027-07-04".into()),
            minutes_per_day: 20,
            skipped_skills: vec![],
        },
        "Đặt ngày thi",
        at(DAY, 0),
        d(DAY),
    )
    .unwrap()
    .unwrap();
    let ctx = tools::Ctx {
        now: at(DAY, 1),
        today: d(DAY),
    };
    let outs = tools::run(
        &w.conn,
        &[ToolCall {
            name: "simulate_learning_pace".into(),
            args: ToolArgs::default(),
        }],
        1,
        ctx,
    )
    .unwrap();
    let o = &outs[0];
    assert!(o.value("sim_exam_days").is_some(), "{:?}", o.facts);
    assert!(o.value("sim_exam_words").unwrap().ends_with(" từ"));
    assert!(o.value("sim_more5_items").is_some());
    let t = ask_q(&w, "Cần bao nhiêu phút?", Some("exam_minutes"), false, 2);
    let text = text_of(&t);
    assert!(
        text.contains("ngày thi") && text.contains("phút mỗi ngày"),
        "{text}"
    );
}

/// Thẻ «nhìn nghĩa nhớ từ» vừa mở của một từ đã học không được đếm là mục mới hôm nay.
#[test]
fn a_new_skill_of_a_learned_word_is_not_a_new_item_today() {
    let mut w = world();
    let word = w.words[2];
    feed(&mut w.conn, word, Skill::Recall, at(DAY, 1), true);
    let fresh = w.words[20];
    feed(&mut w.conn, fresh, Skill::Meaning, at(DAY, 2), true);
    let ctx = tools::Ctx {
        now: at(DAY, 5),
        today: d(DAY),
    };
    let call = |name: &str, id: Option<i64>| ToolCall {
        name: name.into(),
        args: ToolArgs {
            item_id: id,
            ..ToolArgs::default()
        },
    };
    let outs = tools::run(
        &w.conn,
        &[
            call("get_today_log", None),
            call("get_item_details", Some(word)),
            call("get_item_details", Some(w.words[25])),
        ],
        1,
        ctx,
    )
    .unwrap();
    assert!(
        outs[0].value("log_new").unwrap().starts_with("1 mục"),
        "{:?}",
        outs[0].facts
    );
    assert_eq!(outs[0].value("log_new_skills"), Some("1 thẻ"));
    assert_eq!(
        outs[1].value(&format!("item{word}_first")),
        Some("06/12/2026")
    );
    assert!(outs[2]
        .notes
        .iter()
        .any(|n| n.contains("chưa học mục này trong app")));
}

/// Hỏi vì sao ngày dự kiến đổi: Coach tự lấy được ngày cũ, ngày mới và các số đổi cùng lúc.
#[test]
fn coach_can_look_up_why_the_date_moved() {
    let w = world();
    roadmap::finalize(&w.conn, at("2026-12-09", 0), d("2026-12-09")).unwrap();
    roadmap::living::refresh(&w.conn, at("2026-12-09", 1), d("2026-12-09")).unwrap();
    let ctx = tools::Ctx {
        now: at(DAY, 1),
        today: d(DAY),
    };
    let outs = tools::run(
        &w.conn,
        &[ToolCall {
            name: "get_forecast_history".into(),
            args: ToolArgs::default(),
        }],
        1,
        ctx,
    )
    .unwrap();
    let o = &outs[0];
    for key in [
        "hist_now",
        "hist_prev",
        "hist_left_before",
        "hist_left_after",
    ] {
        assert!(
            o.value(key).is_some(),
            "thiếu {key}: {:?} {:?}",
            o.facts,
            o.notes
        );
    }
    assert!(o.blocks.iter().any(|b| b.kind == "table"));
    let t = ask_q(&w, "Vì sao đổi?", Some("why_date_moved"), false, 3);
    assert!(
        text_of(&t).contains("Ngày dự kiến hiện nay là"),
        "{}",
        text_of(&t)
    );
}
