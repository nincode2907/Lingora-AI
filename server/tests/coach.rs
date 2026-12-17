//! Lingora Coach: bằng chứng, cổng dữ liệu, khi nào xếp việc, kiểm khuôn kết quả AI, giới hạn đề
//! xuất, duyệt → tỉ lệ đang áp dụng, hết hạn, đánh giá lại do code tính, thẻ do code viết, và GET
//! không bao giờ gọi AI.
//!
//! Phần thư viện dùng ngày ảo cố định (truyền `now` và `today`); phần HTTP dùng đồng hồ thật.

mod common;

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, NaiveDate, Utc};
use common::{kana_words, pattern, seed};
use lingora::ai::client::{AiClient, ScriptedAi};
use lingora::ai::coach_schema::{DailyInput, SessionInput, WeeklyInput};
use lingora::ai::schema::{
    KIND_COACH_DAILY, KIND_COACH_GOAL, KIND_COACH_SESSION, KIND_COACH_WEEKLY,
};
use lingora::ai::{self, AiHandle, RunOutcome};
use lingora::coach::eligibility::InsightType;
use lingora::coach::state::Lifecycle;
use lingora::coach::{evidence, proposal, store, trigger, weekly};
use lingora::content::{self, LINK_CONFUSABLE};
use lingora::memory::{self, Grade, Skill};
use lingora::planner::strategy::{self, Mix};
use lingora::planner::{self, roadmap};
use lingora::profile::goal::NewGoal;
use lingora::{db, http};
use rusqlite::Connection;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn d(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

/// Trưa ngày địa phương `day`, lệch `k` giây (để các lượt cùng ngày có thứ tự).
fn at(day: &str, k: i64) -> DateTime<Utc> {
    planner::day_start_utc(d(day)) + Duration::hours(12) + Duration::seconds(k)
}

struct World {
    conn: Connection,
    words: Vec<i64>,
    kanji: Vec<i64>,
    grammar: Vec<i64>,
}

fn world() -> World {
    let conn = db::open_in_memory().unwrap();
    let s = seed(&conn);
    let mut words = vec![s.gakusei, s.sensei, s.watashi, s.hon, s.yasumu, s.aru];
    words.extend(kana_words(&conn, 5, 4, 100));
    let kanji = vec![s.k_gaku, s.k_sei, s.k_yasumu, s.k_ki];
    let grammar = vec![
        pattern(&conn, "〜ている", 5, 1),
        pattern(&conn, "〜てから", 5, 2),
        pattern(&conn, "〜ながら", 5, 3),
    ];
    World {
        conn,
        words,
        kanji,
        grammar,
    }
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

/// `n` lượt trong ngày `day` cho các mục `items` (xoay vòng), `right` lượt đầu đúng.
fn batch(w: &mut World, kind: &str, skill: Skill, day: &str, n: i64, right: i64, k0: i64) {
    let items = match kind {
        "word" => w.words.clone(),
        "kanji" => w.kanji.clone(),
        _ => w.grammar.clone(),
    };
    for i in 0..n {
        let item = items[(i as usize) % items.len()];
        feed(&mut w.conn, item, skill, at(day, k0 + i), i < right);
    }
}

/// Ba loại, mỗi loại 25 lượt trong các ngày `days` (rải đều), grammar đúng `g_right`/25 mỗi ngày
/// ghép lại, từ vựng và chữ Hán đúng 20/25.
fn week_of_data(w: &mut World, days: &[&str], per_day: [i64; 3], g_right_per_day: i64) {
    for (di, day) in days.iter().enumerate() {
        let k0 = (di as i64) * 1000;
        batch(
            w,
            "word",
            Skill::Meaning,
            day,
            per_day[0],
            per_day[0] * 4 / 5,
            k0,
        );
        batch(
            w,
            "kanji",
            Skill::Kanji,
            day,
            per_day[1],
            per_day[1] * 4 / 5,
            k0 + 300,
        );
        batch(
            w,
            "grammar",
            Skill::Usage,
            day,
            per_day[2],
            g_right_per_day,
            k0 + 600,
        );
    }
}

fn enabled_fake(reply: impl Fn(&str) -> String + Send + Sync + 'static) -> ScriptedAi {
    ScriptedAi::new(move |req| Ok(reply(&req.kind)))
}

/// Bản giả trả lời theo lời nhắc (để chọn đúng loại chiến lược app cho phép lúc xếp việc).
fn prompt_fake(reply: impl Fn(&str) -> String + Send + Sync + 'static) -> ScriptedAi {
    ScriptedAi::new(move |req| Ok(reply(&req.prompt)))
}

/// Loại chiến lược đầu tiên app cho phép, đọc từ lời nhắc.
fn allowed_strategy(prompt: &str) -> String {
    let line = prompt
        .lines()
        .find_map(|l| l.strip_prefix("Chiến lược được chọn (`strategy.type`): "))
        .expect("lời nhắc có danh sách chiến lược");
    line.split(" (").next().unwrap().to_string()
}

/// Sửa một chỗ trong lời trả lời mẫu.
fn tweak(reply: String, edit: impl FnOnce(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(&reply).unwrap();
    edit(&mut v);
    v.to_string()
}

fn coach_jobs(conn: &Connection, kind: &str) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM ai_job WHERE kind = ?1", [kind], |r| {
        r.get(0)
    })
    .unwrap()
}

fn count(conn: &Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

fn job_input<T: serde::de::DeserializeOwned>(conn: &Connection, kind: &str) -> T {
    let s: String = conn
        .query_row(
            "SELECT input FROM ai_job WHERE kind = ?1 ORDER BY id DESC LIMIT 1",
            [kind],
            |r| r.get(0),
        )
        .unwrap();
    serde_json::from_str(&s).unwrap()
}

// ---------------------------------------------------------------------------------------------
// Bằng chứng từ cơ sở dữ liệu

#[test]
fn evidence_is_computed_from_the_answer_history_with_sample_sizes() {
    let mut w = world();
    let today = d("2026-12-10");
    // Tuần trước: ngữ pháp 40% (25 lượt). Tuần này: 52% (25 lượt). Từ vựng chỉ 10 lượt.
    batch(&mut w, "grammar", Skill::Usage, "2026-12-02", 25, 10, 0);
    batch(&mut w, "grammar", Skill::Usage, "2026-12-08", 25, 13, 100);
    batch(&mut w, "word", Skill::Meaning, "2026-12-08", 10, 10, 500);
    // Hai mẫu dễ nhầm cùng sai ≥ 2 lần.
    let (a, b) = (w.grammar[0], w.grammar[1]);
    content::add_link(
        &w.conn,
        a,
        b,
        LINK_CONFUSABLE,
        None,
        &db::ts(at("2026-12-01", 0)),
    )
    .unwrap();
    for i in 0..2 {
        feed(
            &mut w.conn,
            a,
            Skill::Usage,
            at("2026-12-09", 900 + i),
            false,
        );
        feed(
            &mut w.conn,
            b,
            Skill::Usage,
            at("2026-12-09", 910 + i),
            false,
        );
    }
    let now = at("2026-12-10", 3600);
    let g = evidence::gather(&w.conn, now, today, false).unwrap();
    let f = |key: &str| g.facts.iter().find(|f| f.key == key).unwrap();

    let gram = f("acc_grammar");
    assert!(gram.enough, "{gram:?}");
    assert_eq!(gram.n, 29, "25 + 4 lượt thêm");
    assert!(gram.value.contains("lượt"), "{}", gram.value);
    let word = f("acc_word");
    assert!(!word.enough, "từ vựng 10 lượt chưa đủ");
    assert_eq!(word.n, 10);
    assert!(g.snap.allowed_topics().contains(&"grammar"));
    assert!(!g.snap.allowed_topics().contains(&"word"));

    let rw = f("repeat_wrong");
    assert!(rw.enough);
    assert!(
        rw.value.contains("〜ている") && rw.value.contains("〜てから"),
        "{}",
        rw.value
    );
    let conf = f("confusable");
    assert!(conf.enough, "hai mẫu nối “dễ nhầm” cùng sai");
    assert_eq!(conf.n, 1);
    assert!(f("study_days").enough);
    assert!(!g.snap.on_break().is_some());
    assert_eq!(g.total_logs, memory::log_count(&w.conn).unwrap());
}

// ---------------------------------------------------------------------------------------------
// Khi nào xếp việc

fn session_world() -> (World, NaiveDate) {
    let mut w = world();
    // 7 ngày gần nhất: ngữ pháp 25 lượt (12 đúng), từ vựng 25 lượt (20 đúng), chữ Hán 10 lượt.
    batch(&mut w, "grammar", Skill::Usage, "2026-12-08", 25, 12, 0);
    batch(&mut w, "word", Skill::Meaning, "2026-12-08", 25, 24, 100);
    batch(&mut w, "kanji", Skill::Kanji, "2026-12-09", 10, 10, 200);
    (w, d("2026-12-10"))
}

#[test]
fn session_job_needs_enough_data_then_dedupes_and_respects_the_gap() {
    let today = d("2026-12-10");
    let now = at("2026-12-10", 100);

    // Chưa đủ dữ liệu: 10 lượt, không xếp việc.
    let mut thin = world();
    batch(&mut thin, "word", Skill::Meaning, "2026-12-09", 10, 8, 0);
    assert!(!trigger::on_quick_finished(&thin.conn, now, today).unwrap());
    assert_eq!(coach_jobs(&thin.conn, KIND_COACH_SESSION), 0);

    let (mut w, _) = session_world();
    assert!(trigger::on_quick_finished(&w.conn, now, today).unwrap());
    assert_eq!(coach_jobs(&w.conn, KIND_COACH_SESSION), 1);
    let input: SessionInput = job_input(&w.conn, KIND_COACH_SESSION);
    assert_eq!(input.trigger, "quick");
    assert_eq!(input.total_logs, 60);
    // Chỉ sự kiện đủ dữ liệu được gửi; chữ Hán (10 lượt) nằm ở «chưa đủ dữ liệu».
    assert!(input.basis.facts.iter().any(|f| f.key == "acc_grammar"));
    assert!(input.basis.facts.iter().all(|f| f.key != "acc_kanji"));
    assert!(input.basis.missing_topics.contains(&"Chữ Hán".to_string()));
    // Không gửi lịch sử thô: chỉ số liệu đã tính.
    let raw: Value = serde_json::from_str(
        &w.conn
            .query_row(
                "SELECT input FROM ai_job WHERE kind = ?1",
                [KIND_COACH_SESSION],
                |r| r.get::<_, String>(0),
            )
            .unwrap(),
    )
    .unwrap();
    for k in ["answers", "log", "history", "rows"] {
        assert!(raw.get(k).is_none(), "không gửi {k}");
    }
    let key: String = w
        .conn
        .query_row(
            "SELECT input_key FROM ai_job WHERE kind = ?1",
            [KIND_COACH_SESSION],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(key, "session:60");

    // Đã có việc chờ: không xếp thêm; cùng khoá không bao giờ có hai việc.
    assert!(!trigger::on_quick_finished(&w.conn, now + Duration::hours(1), today).unwrap());
    assert_eq!(coach_jobs(&w.conn, KIND_COACH_SESSION), 1);
    w.conn
        .execute(
            "UPDATE ai_job SET status = 'done' WHERE kind = ?1",
            [KIND_COACH_SESSION],
        )
        .unwrap();

    // Việc xong, nhưng chưa tới 3 giờ và chưa đủ lượt mới: không xếp.
    batch(&mut w, "word", Skill::Meaning, "2026-12-10", 10, 9, 300);
    assert!(!trigger::on_quick_finished(&w.conn, now + Duration::hours(1), today).unwrap());
    // Đủ 3 giờ nhưng chỉ 5 lượt mới (< 8) sau lần trước: lúc này đã 10 lượt mới nên xếp.
    assert!(trigger::on_quick_finished(&w.conn, now + Duration::hours(4), today).unwrap());
    assert_eq!(coach_jobs(&w.conn, KIND_COACH_SESSION), 2);
    let latest: SessionInput = job_input(&w.conn, KIND_COACH_SESSION);
    assert_eq!(latest.total_logs, 70);
}

#[test]
fn review_answers_trigger_only_after_twenty_new_ones() {
    let (mut w, today) = session_world();
    let now = at("2026-12-10", 100);
    // Lần đầu: 60 lượt chưa từng được Coach xem, đủ 20.
    assert!(trigger::on_answers(&w.conn, now, today).unwrap());
    w.conn
        .execute("UPDATE ai_job SET status = 'done'", [])
        .unwrap();
    batch(&mut w, "word", Skill::Meaning, "2026-12-10", 19, 19, 300);
    assert!(
        !trigger::on_answers(&w.conn, now + Duration::hours(5), today).unwrap(),
        "19 < 20"
    );
    batch(&mut w, "word", Skill::Meaning, "2026-12-10", 1, 1, 400);
    assert!(trigger::on_answers(&w.conn, now + Duration::hours(5), today).unwrap());
    let input: SessionInput = job_input(&w.conn, KIND_COACH_SESSION);
    assert_eq!(input.trigger, "answers");
}

fn new_goal(minutes: i64) -> NewGoal {
    NewGoal {
        kind: "general".into(),
        target_level: None,
        self_level: None,
        exam_date: None,
        minutes_per_day: minutes,
        skipped_skills: vec![],
    }
}

#[test]
fn goal_change_queues_one_job_and_not_for_the_first_goal() {
    let (w, today) = session_world();
    let now = at("2026-12-10", 100);
    // Chưa có mục tiêu, rồi mục tiêu đầu tiên: không phải «đổi».
    assert!(!trigger::on_goal_changed(&w.conn, now, today).unwrap());
    roadmap::change_goal(&w.conn, &new_goal(20), "Khảo sát đầu tiên", now, today)
        .unwrap()
        .unwrap();
    assert!(!trigger::on_goal_changed(&w.conn, now, today).unwrap());
    // Đổi mục tiêu: xếp một việc.
    roadmap::change_goal(&w.conn, &new_goal(30), "Có thêm thời gian", now, today)
        .unwrap()
        .unwrap();
    assert!(trigger::on_goal_changed(&w.conn, now, today).unwrap());
    assert_eq!(coach_jobs(&w.conn, KIND_COACH_GOAL), 1);
    assert!(
        !trigger::on_goal_changed(&w.conn, now, today).unwrap(),
        "cùng mục tiêu: một việc"
    );
    assert_eq!(coach_jobs(&w.conn, KIND_COACH_GOAL), 1);
    // Mục tiêu đổi đã lâu thì không còn là sự kiện.
    let (w2, _) = session_world();
    roadmap::change_goal(&w2.conn, &new_goal(20), "a", at("2026-11-01", 0), today)
        .unwrap()
        .unwrap();
    roadmap::change_goal(&w2.conn, &new_goal(30), "b", at("2026-11-02", 0), today)
        .unwrap()
        .unwrap();
    assert!(!trigger::on_goal_changed(&w2.conn, now, today).unwrap());
}

#[test]
fn weekly_job_is_queued_lazily_once_per_week_and_only_with_enough_data() {
    let today = d("2026-12-10"); // thứ Năm; tuần cần tổng kết: 30/11–06/12
    let now = at("2026-12-10", 100);
    assert_eq!(weekly::target_week(today), d("2026-11-30"));

    // 2 ngày học, 30 lượt: chưa đủ.
    let mut thin = world();
    week_of_data(&mut thin, &["2026-12-01", "2026-12-02"], [5, 5, 5], 3);
    assert!(!trigger::lazy(&thin.conn, now, today));
    assert_eq!(coach_jobs(&thin.conn, KIND_COACH_WEEKLY), 0);

    // 3 ngày học: đủ. Gọi lại nhiều lần vẫn một việc.
    let mut w = world();
    week_of_data(
        &mut w,
        &["2026-12-01", "2026-12-02", "2026-12-03"],
        [6, 6, 6],
        3,
    );
    assert!(trigger::lazy(&w.conn, now, today));
    assert!(!trigger::lazy(&w.conn, now + Duration::hours(1), today));
    assert_eq!(coach_jobs(&w.conn, KIND_COACH_WEEKLY), 1);
    let key: String = w
        .conn
        .query_row(
            "SELECT input_key FROM ai_job WHERE kind = ?1",
            [KIND_COACH_WEEKLY],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(key, "week:2026-11-30");
    // Phiên (session) và mục tiêu không bị xếp theo.
    assert_eq!(coach_jobs(&w.conn, KIND_COACH_SESSION), 0);
    assert_eq!(coach_jobs(&w.conn, KIND_COACH_GOAL), 0);

    // 60 lượt trong 2 ngày cũng đủ.
    let mut many = world();
    week_of_data(&mut many, &["2026-12-01", "2026-12-02"], [10, 10, 10], 5);
    assert!(trigger::lazy(&many.conn, now, today));
}

// ---------------------------------------------------------------------------------------------
// Kiểm khuôn và lưu kết quả AI

fn good_session_reply(prompt: &str) -> String {
    json!({
        "brief": {
            "title": "Hôm nay ôn ngữ pháp trước",
            "insight": {
                "type": "skill_weakness",
                "text": "Ngữ pháp bảy ngày qua mới đúng khoảng một nửa số lượt.",
                "evidence_keys": ["acc_grammar"]
            },
            "strategy": {
                "type": allowed_strategy(prompt),
                "text": "Em muốn sếp ôn lại các mẫu ngữ pháp còn sai trước rồi mới học thêm.",
                "evidence_keys": ["acc_grammar"]
            }
        },
        "insights": [{
            "kind": "weakness",
            "text": "Ngữ pháp là chỗ sếp hay sai nhất trong tuần này.",
            "evidence_keys": ["acc_grammar"]
        }, {
            "kind": "strength",
            "text": "Từ vựng sếp nhớ rất chắc trong tuần này.",
            "evidence_keys": ["acc_word"]
        }],
        "memory": {
            "entries": [
                {"id": "weakness:acc_grammar", "text": "Ngữ pháp còn sai nhiều, cần ôn lại đều đặn."},
                {"id": "strength:acc_word", "text": "Từ vựng là điểm mạnh của sếp."}
            ],
            "current_strategy": "Ôn mẫu ngữ pháp sai trước, rồi mới học bài mới."
        }
    })
    .to_string()
}

async fn run_one(
    conn: Connection,
    ai: &ScriptedAi,
    now: DateTime<Utc>,
) -> (Arc<Mutex<Connection>>, RunOutcome) {
    let db = Arc::new(Mutex::new(conn));
    let out = ai::run_once(&db, ai, now).await.unwrap().unwrap();
    (db, out)
}

#[tokio::test]
async fn good_session_result_is_stored_with_evidence_from_code() {
    let (w, today) = session_world();
    let now = at("2026-12-10", 100);
    assert!(trigger::on_quick_finished(&w.conn, now, today).unwrap());
    let fake = prompt_fake(good_session_reply);
    let (db, out) = run_one(w.conn, &fake, now).await;
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");
    {
        let c = db.lock().unwrap();

        // Lời nhắc gửi AI: xưng hô, cấm bịa, cấm chủ đề thiếu dữ liệu, chỉ số liệu code tính.
        let prompt = &fake.requests()[0].prompt;
        assert!(prompt.contains("em") && prompt.contains("sếp"));
        assert!(prompt.contains("[acc_grammar]"));
        assert!(prompt.contains("Chưa đủ dữ liệu") && prompt.contains("Chữ Hán"));
        assert!(prompt.contains("Không tự bịa"));
        // Cổng dữ liệu theo loại: loại được nói kèm sự kiện của nó, loại chưa đủ dữ liệu bị cấm.
        assert!(prompt.contains("- skill_weakness ("), "{prompt}");
        assert!(prompt.contains("CHƯA đủ dữ liệu") && prompt.contains("long_term_ability"));
        assert!(prompt.contains("không viết chữ số nào"));

        let brief = store::latest_brief(&c).unwrap().unwrap();
        assert_eq!(brief.title, "Hôm nay ôn ngữ pháp trước");
        assert_eq!(brief.day, Some(today));
        let layers = brief.layers.as_ref().unwrap();
        assert_eq!(layers["insight"]["type"], "skill_weakness");
        assert_eq!(
            layers["insight"]["text"],
            "Ngữ pháp bảy ngày qua mới đúng khoảng một nửa số lượt."
        );
        assert!(layers["strategy"]["type"].is_string());
        // Nguồn gốc: ngữ cảnh, phiên bản lời nhắc, việc AI.
        assert_eq!(brief.prompt_version, Some(3));
        assert!(brief.context.as_deref().unwrap().starts_with("2026-12-10|"));
        let (ctx, pv, job): (String, i64, i64) = c
            .query_row(
                "SELECT context, prompt_version, job_id FROM coach_insight LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert!(ctx.starts_with("2026-12-10|"), "{ctx}");
        assert_eq!(pv, 3);
        assert!(job > 0);
        assert_eq!(brief.evidence[0]["label"], "Ngữ pháp 7 ngày");
        assert!(brief.evidence[0]["value"]
            .as_str()
            .unwrap()
            .starts_with("48% đúng (25 lượt)"));

        let insights = store::list_insights(&c, 10).unwrap();
        assert_eq!(insights.len(), 2);
        assert!(insights.iter().all(|i| i.event == "session" && i.unseen));
        let weak = insights.iter().find(|i| i.kind == "weakness").unwrap();
        assert!(weak.evidence[0]["value"]
            .as_str()
            .unwrap()
            .contains("25 lượt"));

        // Trí nhớ: chữ do AI diễn đạt, căn cứ do code viết.
        let (profile, _) = store::latest_memory(&c).unwrap().unwrap();
        assert_eq!(
            profile["weaknesses"][0]["text"],
            "Ngữ pháp còn sai nhiều, cần ôn lại đều đặn."
        );
        assert_eq!(profile["weaknesses"][0]["evidence"], "48% đúng (25 lượt)");
        assert_eq!(profile["strengths"][0]["evidence"], "96% đúng (25 lượt)");
        assert_eq!(
            profile["current_strategy"],
            "Ôn mẫu ngữ pháp sai trước, rồi mới học bài mới."
        );

        // Cùng một nhận định không lưu hai lần: xếp việc thứ hai trả cùng chữ.
    }
    {
        let mut c = db.lock().unwrap();
        c.execute("UPDATE ai_job SET status = 'done'", []).unwrap();
        let item = w_item(&c);
        for i in 0..10 {
            feed(
                &mut c,
                item,
                Skill::Meaning,
                at("2026-12-10", 400 + i),
                true,
            );
        }
        assert!(trigger::on_quick_finished(&c, now + Duration::hours(4), today).unwrap());
    }
    // Việc mới có khoá khác; AI lại trả đúng nhận định cũ.
    let fake2 = prompt_fake(good_session_reply);
    let out = ai::run_once(&db, &fake2, now + Duration::hours(4))
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");
    let c = db.lock().unwrap();
    assert_eq!(
        store::list_insights(&c, 10).unwrap().len(),
        2,
        "không trùng nhận định"
    );
    assert_eq!(count(&c, "coach_brief"), 2);
}

#[tokio::test]
async fn bad_session_output_is_rejected_and_stores_nothing() {
    type Reply = Box<dyn Fn(&str) -> String + Send + Sync>;
    let edit = |f: fn(&mut Value)| -> Reply { Box::new(move |p| tweak(good_session_reply(p), f)) };
    let cases: Vec<(&str, Reply)> = vec![
        (
            "không phải JSON",
            Box::new(|_| "ôn ngữ pháp đi".to_string()),
        ),
        ("thừa trường", edit(|v| v["verdict"] = json!("tốt"))),
        (
            "căn cứ không có thật",
            edit(|v| v["brief"]["insight"]["evidence_keys"] = json!(["acc_kanji"])),
        ),
        (
            "nhắc chủ đề chưa đủ dữ liệu",
            edit(|v| {
                v["insights"][0]["text"] = json!("Chữ Hán của sếp rất tốt, cứ giữ như vậy nhé.")
            }),
        ),
        (
            "gọi người học là bạn",
            edit(|v| {
                v["brief"]["strategy"]["text"] =
                    json!("Bạn nên ôn ngữ pháp trước vì ngữ pháp còn sai nhiều.")
            }),
        ),
        (
            "loại nhận định chưa đủ dữ liệu",
            edit(|v| v["brief"]["insight"]["type"] = json!("long_term_ability")),
        ),
        (
            "căn cứ của loại khác",
            edit(|v| v["brief"]["insight"]["evidence_keys"] = json!(["acc_word"])),
        ),
        (
            "chiến lược không hợp kế hoạch",
            edit(|v| v["brief"]["strategy"]["type"] = json!("light_return")),
        ),
        (
            "đọc lại con số sống",
            edit(|v| {
                v["brief"]["strategy"]["text"] =
                    json!("Còn 12 thẻ đến hạn, nên em xếp phần ôn trước rồi mới học mới.")
            }),
        ),
        (
            "khen không căn cứ",
            edit(|v| {
                v["brief"]["insight"]["text"] =
                    json!("Tuyệt vời, ngữ pháp của sếp đang đi đúng hướng.")
            }),
        ),
        (
            "nhận định trong danh sách sai loại",
            edit(|v| {
                v["insights"][1]["kind"] = json!("habit");
                v["insights"][1]["evidence_keys"] = json!(["acc_word"]);
            }),
        ),
    ];
    for (name, reply) in cases {
        let (w, today) = session_world();
        let now = at("2026-12-10", 100);
        assert!(trigger::on_quick_finished(&w.conn, now, today).unwrap());
        let fake = prompt_fake(move |p| reply(p));
        let (db, out) = run_one(w.conn, &fake, now).await;
        let RunOutcome::Failed {
            error, will_retry, ..
        } = out
        else {
            panic!("{name}: phải lỗi");
        };
        assert!(will_retry, "{name}");
        assert!(
            error.contains("sai khuôn") || error.contains("JSON"),
            "{name}: {error}"
        );
        let c = db.lock().unwrap();
        for t in [
            "coach_brief",
            "coach_insight",
            "coach_memory",
            "coach_report",
            "coach_proposal",
        ] {
            assert_eq!(count(&c, t), 0, "{name}: {t} phải trống");
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Tổng kết tuần, đề xuất, duyệt, hết hạn, đánh giá lại

/// Dữ liệu cho hai tuần 23/11–29/11 và 30/11–06/12 (ngữ pháp 40%), tính tới ngày 10/12.
fn weekly_world() -> World {
    let mut w = world();
    goal_in(&w, "2026-11-20");
    let prev = ["2026-11-24", "2026-11-25", "2026-11-26", "2026-11-27"];
    let target = [
        "2026-12-01",
        "2026-12-02",
        "2026-12-03",
        "2026-12-04",
        "2026-12-05",
        "2026-12-06",
    ];
    // Mỗi ngày: từ 6 (5 đúng), chữ Hán 6 (5 đúng), ngữ pháp 10 (4 đúng = 40%).
    week_of_data(&mut w, &prev, [6, 6, 10], 4);
    week_of_data(&mut w, &target, [6, 6, 10], 4);
    // Cửa sổ «trước» của đánh giá (03/12–09/12) đã có từ tuần 30/11; thêm 07–09/12 cho đủ.
    week_of_data(
        &mut w,
        &["2026-12-07", "2026-12-08", "2026-12-09"],
        [6, 6, 10],
        4,
    );
    w
}

fn goal_in(w: &World, day: &str) {
    roadmap::change_goal(
        &w.conn,
        &new_goal(30),
        "Khảo sát đầu tiên",
        at(day, 0),
        d(day),
    )
    .unwrap()
    .unwrap();
}

fn weekly_reply(mix: Option<Mix>, duration: i64, review: Option<&str>) -> String {
    let proposal = match mix {
        Some(m) => json!({
            "kind": "mix",
            "title": "Tăng ngữ pháp trong 7 ngày tới",
            "rationale": "Ngữ pháp chỉ đúng khoảng 40%, thấp hơn các phần khác, nên em đề xuất tăng phần ngữ pháp.",
            "evidence_keys": ["acc_grammar"],
            "mix": {"words": m.words, "kanji": m.kanji, "grammar": m.grammar},
            "method_text": null,
            "duration_days": duration
        }),
        None => Value::Null,
    };
    json!({
        "headline": "Tuần này sếp học đều, ngữ pháp còn yếu",
        "wins": ["Sếp học đủ nhiều ngày trong tuần."],
        "focus": ["Ngữ pháp cần thêm thời gian ôn."],
        "strategy": "Tuần tới em đề xuất tăng ngữ pháp.",
        "review_text": review,
        "evidence_keys": ["acc_grammar", "study_days"],
        "proposal": proposal
    })
    .to_string()
}

/// Tỉ lệ đề xuất hợp lệ so với `cur`: chuyển 10 điểm từ phần lớn nhất sang ngữ pháp.
fn shifted(cur: Mix) -> Mix {
    let mut m = cur;
    if cur.words >= cur.kanji {
        m.words -= 10;
    } else {
        m.kanji -= 10;
    }
    m.grammar += 10;
    m
}

#[tokio::test]
async fn weekly_result_stores_report_and_one_pending_proposal_within_bounds() {
    let w = weekly_world();
    let today = d("2026-12-10");
    let now = at("2026-12-10", 100);
    assert!(trigger::lazy(&w.conn, now, today));
    let input: WeeklyInput = job_input(&w.conn, KIND_COACH_WEEKLY);
    assert_eq!(input.week_start, "2026-11-30");
    assert!(input.can_propose);
    let cur = input
        .mix
        .expect("có mục tiêu, kho đủ loại: được đề xuất tỉ lệ");
    assert_eq!(cur.total(), 100);
    // Số liệu tuần do code tính, gồm cả so sánh ngữ pháp hai tuần.
    let g = input
        .metrics
        .iter()
        .find(|m| m.key == "acc_grammar")
        .unwrap();
    assert_eq!((g.prev, g.cur), (0.4, 0.4));
    assert!(input.metrics.iter().any(|m| m.key == "study_days"));
    assert!(input.review.is_none());

    // Đề xuất vượt giới hạn bị bỏ, không lưu gì.
    let too_far = Mix {
        words: cur.words - 30,
        kanji: cur.kanji,
        grammar: cur.grammar + 30,
    };
    let bad = enabled_fake(move |_| weekly_reply(Some(too_far), 7, None));
    let db = Arc::new(Mutex::new(w.conn));
    let out = ai::run_once(&db, &bad, now).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Failed { .. }), "{out:?}");
    {
        let c = db.lock().unwrap();
        assert_eq!(count(&c, "coach_report"), 0);
        assert_eq!(count(&c, "coach_proposal"), 0);
    }
    // Thời gian áp dụng ngoài 7–14 ngày cũng bị bỏ.
    for days in [6, 15] {
        db.lock().unwrap().execute("UPDATE ai_job SET next_try_at = '2000-01-01T00:00:00.000Z', status = 'pending' WHERE id = (SELECT MAX(id) FROM ai_job)", []).unwrap();
        let bad = enabled_fake(move |_| weekly_reply(Some(shifted(cur)), days, None));
        let out = ai::run_once(&db, &bad, now).await.unwrap().unwrap();
        assert!(
            matches!(out, RunOutcome::Failed { .. }),
            "{days} ngày: {out:?}"
        );
    }
    assert_eq!(count(&db.lock().unwrap(), "coach_proposal"), 0);

    // Đúng giới hạn: lưu báo cáo và một đề xuất chờ duyệt, căn cứ do code viết.
    db.lock().unwrap().execute("UPDATE ai_job SET next_try_at = '2000-01-01T00:00:00.000Z', status = 'pending' WHERE id = (SELECT MAX(id) FROM ai_job)", []).unwrap();
    let good = enabled_fake(move |_| weekly_reply(Some(shifted(cur)), 7, None));
    let out = ai::run_once(&db, &good, now).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");
    let c = db.lock().unwrap();
    let report = store::latest_report(&c).unwrap().unwrap();
    assert_eq!(report["week_start"], "2026-11-30");
    assert_eq!(report["headline"], "Tuần này sếp học đều, ngữ pháp còn yếu");
    assert!(report["review_of_previous"].is_null());
    let metrics = report["metrics"].as_array().unwrap();
    assert!(metrics
        .iter()
        .any(|m| m["key"] == "study_days" && m["unit"] == "days" && m["better"] == "up"));
    let (pending, history) = proposal::lists(&c).unwrap();
    assert_eq!((pending.len(), history.len()), (1, 0));
    let p = &pending[0];
    assert_eq!(p.status, "pending");
    assert_eq!(p.duration_days, 7);
    assert_eq!(p.change["type"], "mix");
    assert_eq!(p.change["current"]["words"], cur.words);
    assert_eq!(p.change["proposed"]["grammar"], cur.grammar + 10);
    assert_eq!(p.evidence[0]["label"], "Ngữ pháp 7 ngày");
    assert_eq!(p.level, "approval");
}

#[tokio::test]
async fn accepting_a_proposal_sets_the_active_mix_for_its_duration_then_it_expires() {
    let w = weekly_world();
    let today = d("2026-12-10");
    let now = at("2026-12-10", 100);
    trigger::lazy(&w.conn, now, today);
    let cur = job_input::<WeeklyInput>(&w.conn, KIND_COACH_WEEKLY)
        .mix
        .unwrap();
    let want = shifted(cur);
    let fake = enabled_fake(move |_| weekly_reply(Some(want), 7, None));
    let (db, _) = run_one(w.conn, &fake, now).await;
    let c = db.lock().unwrap();
    let id = proposal::lists(&c).unwrap().0[0].id;

    // Từ chối rồi duyệt lại: 409. Id lạ: không có.
    assert_eq!(
        strategy::active_mix(&c, today).unwrap(),
        None,
        "chưa duyệt thì chưa áp dụng"
    );
    let accepted = proposal::accept(&c, id, now, today).unwrap().unwrap();
    assert_eq!(accepted.status, "accepted");
    assert_eq!(accepted.starts_on.as_deref(), Some("2026-12-10"));
    assert_eq!(accepted.ends_on.as_deref(), Some("2026-12-17"));
    assert!(accepted.decided_at.is_some());
    assert_eq!(strategy::active_mix(&c, today).unwrap(), Some(want));
    assert_eq!(
        strategy::active_mix(&c, d("2026-12-16")).unwrap(),
        Some(want)
    );
    assert_eq!(strategy::active_mix(&c, d("2026-12-17")).unwrap(), None);
    assert!(matches!(
        proposal::accept(&c, id, now, today).unwrap(),
        Err(proposal::DecideError::NotPending(s)) if s == "accepted"
    ));
    assert!(matches!(
        proposal::reject(&c, id, now, today).unwrap(),
        Err(proposal::DecideError::NotPending(_))
    ));
    assert!(matches!(
        proposal::accept(&c, 999, now, today).unwrap(),
        Err(proposal::DecideError::NotFound)
    ));
    assert_eq!(proposal::active(&c, today).unwrap().unwrap().id, id);

    // Hết hạn: sau ngày kết thúc đề xuất thành `expired`, tỉ lệ không còn áp dụng.
    assert_eq!(
        proposal::expire(&c, at("2026-12-16", 0), d("2026-12-16")).unwrap(),
        0
    );
    assert_eq!(proposal::get(&c, id).unwrap().unwrap().status, "accepted");
    assert_eq!(
        proposal::expire(&c, at("2026-12-17", 0), d("2026-12-17")).unwrap(),
        1
    );
    assert_eq!(proposal::get(&c, id).unwrap().unwrap().status, "expired");
    assert!(proposal::active(&c, d("2026-12-17")).unwrap().is_none());
    assert_eq!(proposal::awaiting_evaluation(&c).unwrap().unwrap().id, id);
}

#[tokio::test]
async fn rejecting_keeps_the_plan_and_stale_pending_proposals_expire() {
    let w = weekly_world();
    let today = d("2026-12-10");
    let now = at("2026-12-10", 100);
    trigger::lazy(&w.conn, now, today);
    let cur = job_input::<WeeklyInput>(&w.conn, KIND_COACH_WEEKLY)
        .mix
        .unwrap();
    let fake = enabled_fake(move |_| weekly_reply(Some(shifted(cur)), 7, None));
    let (db, _) = run_one(w.conn, &fake, now).await;
    let c = db.lock().unwrap();
    let id = proposal::lists(&c).unwrap().0[0].id;
    let rejected = proposal::reject(&c, id, now, today).unwrap().unwrap();
    assert_eq!(rejected.status, "rejected");
    assert_eq!(strategy::active_mix(&c, today).unwrap(), None);
    let (pending, history) = proposal::lists(&c).unwrap();
    assert!(pending.is_empty());
    assert_eq!(history[0].id, id);

    // Đề xuất không ai trả lời quá 14 ngày thì hết hạn.
    proposal::insert(
        &c,
        &proposal::NewProposal {
            kind: "method",
            title: "Tăng bài gõ kana",
            rationale: "vì cách đọc còn yếu",
            evidence: &[],
            change: &proposal::method_change("Tăng bài gõ kana, giảm chọn nghĩa"),
            duration_days: 7,
            week_start: None,
            job_id: None,
        },
        &db::ts(now),
    )
    .unwrap();
    assert_eq!(
        proposal::expire(&c, now + Duration::days(13), d("2026-12-23")).unwrap(),
        0
    );
    assert_eq!(
        proposal::expire(&c, now + Duration::days(15), d("2026-12-25")).unwrap(),
        1
    );
    assert!(proposal::lists(&c).unwrap().0.is_empty());
}

#[tokio::test]
async fn previous_proposal_is_evaluated_by_code_and_ai_only_writes_the_text() {
    let mut w = weekly_world();
    let today = d("2026-12-10");
    let now = at("2026-12-10", 100);
    trigger::lazy(&w.conn, now, today);
    let cur = job_input::<WeeklyInput>(&w.conn, KIND_COACH_WEEKLY)
        .mix
        .unwrap();
    let want = shifted(cur);
    let fake = enabled_fake(move |_| weekly_reply(Some(want), 7, None));
    let db = Arc::new(Mutex::new(std::mem::replace(
        &mut w.conn,
        db::open_in_memory().unwrap(),
    )));
    ai::run_once(&db, &fake, now).await.unwrap().unwrap();
    let id = proposal::lists(&db.lock().unwrap()).unwrap().0[0].id;
    proposal::accept(&db.lock().unwrap(), id, now, today)
        .unwrap()
        .unwrap();

    // Thời gian áp dụng 10/12–16/12: ngữ pháp tăng từ 40% lên 60%, các loại khác giữ nguyên.
    {
        let mut c = db.lock().unwrap();
        let mut ww = World {
            conn: std::mem::replace(&mut *c, db::open_in_memory().unwrap()),
            words: w.words.clone(),
            kanji: w.kanji.clone(),
            grammar: w.grammar.clone(),
        };
        let days = [
            "2026-12-10",
            "2026-12-11",
            "2026-12-12",
            "2026-12-13",
            "2026-12-14",
            "2026-12-15",
            "2026-12-16",
        ];
        week_of_data(&mut ww, &days, [6, 6, 10], 6);
        *c = ww.conn;
    }
    // 21/12 (thứ Hai): tuần cần tổng kết là 14/12–20/12.
    let today2 = d("2026-12-21");
    let now2 = at("2026-12-21", 100);
    {
        let c = db.lock().unwrap();
        assert!(trigger::lazy(&c, now2, today2));
        assert_eq!(
            proposal::get(&c, id).unwrap().unwrap().status,
            "expired",
            "đã dọn hạn"
        );
    }
    let input2: WeeklyInput = job_input(&db.lock().unwrap(), KIND_COACH_WEEKLY);
    assert_eq!(input2.week_start, "2026-12-14");
    let review = input2.review.clone().expect("có đề xuất đã áp dụng xong");
    assert_eq!(review.proposal_id, id);
    // Kết luận do code tính từ số liệu trước/sau.
    assert_eq!(review.verdict, "worked", "{}", review.numbers);
    assert!(
        review.numbers.contains("trước 40%") && review.numbers.contains("sau 60%"),
        "{}",
        review.numbers
    );

    // AI cố đổi kết luận: khuôn không có trường verdict nên bị bỏ.
    let mut sneaky: Value =
        serde_json::from_str(&weekly_reply(None, 7, Some("Cách này không có tác dụng."))).unwrap();
    sneaky["verdict"] = json!("no_effect");
    let sneaky = sneaky.to_string();
    let bad = enabled_fake(move |_| sneaky.clone());
    let out = ai::run_once(&db, &bad, now2).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Failed { .. }), "{out:?}");
    assert_eq!(
        proposal::get(&db.lock().unwrap(), id)
            .unwrap()
            .unwrap()
            .status,
        "expired"
    );

    // Thiếu chữ giải thích khi có đề xuất cũ cũng bị bỏ.
    db.lock().unwrap().execute("UPDATE ai_job SET next_try_at = '2000-01-01T00:00:00.000Z', status = 'pending' WHERE id = (SELECT MAX(id) FROM ai_job)", []).unwrap();
    let missing = enabled_fake(|_| weekly_reply(None, 7, None));
    let out = ai::run_once(&db, &missing, now2).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Failed { .. }), "{out:?}");

    // Đúng khuôn: lưu giải thích của AI cạnh kết luận của code; đề xuất thành `evaluated`.
    db.lock().unwrap().execute("UPDATE ai_job SET next_try_at = '2000-01-01T00:00:00.000Z', status = 'pending' WHERE id = (SELECT MAX(id) FROM ai_job)", []).unwrap();
    let good = enabled_fake(|_| {
        weekly_reply(
            None,
            7,
            Some(
                "Ngữ pháp tăng từ 40% lên 60% khi em tăng phần ngữ pháp, nên cách này có hiệu quả.",
            ),
        )
    });
    let out = ai::run_once(&db, &good, now2).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");
    assert!(good.requests()[0].prompt.contains("có hiệu quả"));
    let c = db.lock().unwrap();
    let p = proposal::get(&c, id).unwrap().unwrap();
    assert_eq!(p.status, "evaluated");
    let ev = p.evaluation.unwrap();
    assert_eq!(ev["verdict"], "worked");
    assert!(ev["text"].as_str().unwrap().contains("40% lên 60%"));
    assert_eq!(ev["target_before"], 40);
    assert_eq!(ev["target_after"], 60);
    let report = store::latest_report(&c).unwrap().unwrap();
    assert_eq!(report["week_start"], "2026-12-14");
    assert_eq!(report["review_of_previous"]["verdict"], "worked");
    assert_eq!(
        report["review_of_previous"]["proposal_title"],
        "Tăng ngữ pháp trong 7 ngày tới"
    );
    // Cách đã hiệu quả được nhớ lại trong trí nhớ, kèm con số.
    let g = evidence::gather(&c, now2, today2, false).unwrap();
    let (profile, needs) =
        lingora::coach::remember::profile_view(&c, &g.snap, &g.extras, now2, today2).unwrap();
    assert!(needs.is_none());
    let profile = profile.unwrap();
    assert_eq!(
        profile["methods_worked"][0]["text"],
        "Tăng ngữ pháp trong 7 ngày tới"
    );
    assert!(profile["methods_worked"][0]["evidence"]
        .as_str()
        .unwrap()
        .contains("trước 40%"));
    assert!(profile["methods_not_worked"].as_array().unwrap().is_empty());
}

// ---------------------------------------------------------------------------------------------
// HTTP: thẻ do code viết, GET không gọi AI, duyệt/từ chối, việc AI hiện trong /api/ai/jobs

async fn serve(db: Arc<Mutex<Connection>>, handle: AiHandle) -> SocketAddr {
    let app = http::router(http::AppState::shared(db).with_ai(handle), None);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    addr
}

async fn call(addr: SocketAddr, method: &str, path: &str) -> (u16, Value) {
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\n\
         Content-Length: 0\r\nConnection: close\r\n\r\n"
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

fn real_today() -> NaiveDate {
    planner::local_day(Utc::now())
}

fn real_day(days_ago: i64) -> String {
    (real_today() - Duration::days(days_ago))
        .format("%Y-%m-%d")
        .to_string()
}

fn real_at(days_ago: i64, k: i64) -> DateTime<Utc> {
    at(
        &(real_today() - Duration::days(days_ago))
            .format("%Y-%m-%d")
            .to_string(),
        k,
    )
}

fn handle_with_client() -> AiHandle {
    let client: Arc<dyn AiClient> = Arc::new(ScriptedAi::failing());
    AiHandle::with_client(client)
}

#[tokio::test]
async fn brief_without_data_says_what_is_missing() {
    let w = world();
    let db = Arc::new(Mutex::new(w.conn));
    let addr = serve(db.clone(), AiHandle::disabled()).await;
    let (status, b) = call(addr, "GET", "/api/coach/brief").await;
    assert_eq!(status, 200, "{b}");
    assert_eq!(b["state"], "needs_data");
    assert_eq!(b["source"], "rule");
    assert!(b["message"].is_null());
    assert!(b["generated_at"].is_null());
    assert_eq!(b["title"], "Em đang làm quen với cách học của sếp");
    assert!(
        b["needs"]
            .as_str()
            .unwrap()
            .contains("Cần thêm khoảng 20 lượt trả lời"),
        "{b}"
    );

    // Có 5 lượt: còn thiếu 15.
    {
        let mut c = db.lock().unwrap();
        let item = content::item_id(&c, "ja", "word", "学生|がくせい")
            .unwrap()
            .unwrap();
        for i in 0..5 {
            feed(
                &mut c,
                item,
                Skill::Meaning,
                Utc::now() - Duration::minutes(10 - i),
                true,
            );
        }
    }
    let (_, b) = call(addr, "GET", "/api/coach/brief").await;
    assert!(
        b["needs"].as_str().unwrap().contains("khoảng 15 lượt"),
        "{b}"
    );
    // Weekly và memory cũng nói thiếu gì (không có báo cáo, không có hồ sơ).
    let (_, wk) = call(addr, "GET", "/api/coach/weekly").await;
    assert!(wk["report"].is_null());
    assert!(wk["needs"].as_str().unwrap().contains("3 ngày học"), "{wk}");
    let (_, m) = call(addr, "GET", "/api/coach/memory").await;
    assert!(m["profile"].is_null());
    assert!(
        m["needs"].as_str().unwrap().contains("khoảng 15 lượt"),
        "{m}"
    );
    let (_, ins) = call(addr, "GET", "/api/coach/insights").await;
    assert_eq!(ins["items"].as_array().unwrap().len(), 0);
    let (_, pr) = call(addr, "GET", "/api/coach/proposals").await;
    assert_eq!(
        (
            pr["pending"].as_array().unwrap().len(),
            pr["history"].as_array().unwrap().len()
        ),
        (0, 0)
    );
    assert_eq!(coach_jobs(&db.lock().unwrap(), KIND_COACH_WEEKLY), 0);
}

#[tokio::test]
async fn rule_brief_covers_due_cards_and_breaks_and_offline_vs_ready() {
    let mut w = world();
    // 20 lượt cách đây 8 ngày (đủ dữ liệu cho 14 ngày, không có đợt nghỉ vì 8 ngày...) — dùng 4 ngày.
    for i in 0..20 {
        feed(
            &mut w.conn,
            w.words[(i % 6) as usize],
            Skill::Meaning,
            real_at(4, i),
            true,
        );
    }
    let db = Arc::new(Mutex::new(w.conn));
    let addr = serve(db.clone(), AiHandle::disabled()).await;
    let (_, b) = call(addr, "GET", "/api/coach/brief").await;
    assert_eq!(b["source"], "rule");
    let insight = "Sếp nghỉ 4 ngày rồi. Những gì sếp đã học vẫn còn giá trị.";
    assert_eq!(b["layers"]["insight"]["text"], insight, "{b}");
    assert_eq!(b["layers"]["insight"]["type"], "break_return");
    assert_eq!(b["layers"]["insight"]["source"], "rule");
    assert_eq!(b["layers"]["strategy"]["type"], "light_return");
    assert_eq!(
        b["layers"]["strategy"]["text"],
        "Không cần học bù hết hôm nay; ôn những thẻ quan trọng nhất trước là đủ."
    );
    assert!(b["message"].as_str().unwrap().starts_with(insight));
    assert_eq!(b["learner"]["lifecycle"], "returning", "{b}");
    assert!(b["provenance"].is_null());
    assert_eq!(
        b["state"], "offline",
        "codex-server chưa nối và không có thẻ AI"
    );
    assert_eq!(b["action"]["href"], "#/quick");
    assert_eq!(b["action"]["minutes"], 5);
    assert!(b["generated_at"].is_null());
    assert!(b["needs"].is_null(), "20 lượt là đủ");

    // Học lại hôm nay, rồi có thẻ đến hạn: thẻ do code viết nói số thẻ.
    {
        let mut c = db.lock().unwrap();
        let item = w_item(&c);
        feed(
            &mut c,
            item,
            Skill::Meaning,
            Utc::now() - Duration::minutes(30),
            true,
        );
        let now = Utc::now();
        for id in [
            common::word(&c, "窓", "まど", 5, 90, "window"),
            common::word(&c, "机", "つくえ", 5, 91, "desk"),
        ] {
            for s in [Skill::Meaning, Skill::Reading] {
                // Thẻ mới đến hạn ngay.
                memory::ensure_card(&c, id, s, now - Duration::hours(1)).unwrap();
            }
        }
        c.execute(
            "UPDATE review_card SET due = ?1 WHERE state = 'new'",
            [db::ts(now - Duration::hours(1))],
        )
        .unwrap();
    }
    // Thẻ mới không tính là «đến hạn»: lời nói số mục mới theo loại.
    let (_, b) = call(addr, "GET", "/api/coach/brief").await;
    // Đã học hôm nay: không nhắc lại buổi trước; chiến lược nêu lý do, con số nằm ở lớp trực tiếp.
    assert!(b["layers"]["insight"].is_null(), "{b}");
    assert_eq!(
        b["layers"]["strategy"]["text"],
        "Hôm nay chưa có thẻ nào đến hạn, nên mình dành phần lớn thời gian cho kiến thức mới."
    );
    assert_eq!(
        b["layers"]["live"]["text"],
        "Còn 4 thẻ mới (2 từ). Mình vào bài học hôm nay nhé, em giới thiệu từng mục trước khi hỏi."
    );
    assert_eq!(b["layers"]["live"]["source"], "code");
    assert_eq!(b["evidence"][0]["label"], "Ngày dùng Lingora");
    assert_eq!(b["evidence"][0]["value"], "ngày 5");
    assert_eq!(b["evidence"][1]["label"], "Thẻ đến hạn");
    assert_eq!(b["evidence"][1]["value"], "0");
    assert_eq!(b["evidence"][2]["value"], "4 thẻ · 2 từ");
    assert_eq!(b["state"], "offline");

    // Đã nối codex-server mà chưa có thẻ AI: cùng thẻ do code viết nhưng trạng thái sẵn sàng.
    let addr2 = serve(db.clone(), handle_with_client()).await;
    let (_, b) = call(addr2, "GET", "/api/coach/brief").await;
    assert_eq!(b["state"], "ready");
    assert_eq!(b["source"], "rule");
}

fn w_item(c: &Connection) -> i64 {
    content::item_id(c, "ja", "word", "学生|がくせい")
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn brief_is_analyzing_while_a_job_runs_then_shows_the_ai_card() {
    let (w, _) = {
        let mut w = world();
        batch(&mut w, "grammar", Skill::Usage, &real_day(1), 25, 12, 0);
        batch(&mut w, "word", Skill::Meaning, &real_day(1), 25, 24, 100);
        (w, 0)
    };
    let db = Arc::new(Mutex::new(w.conn));
    let addr = serve(db.clone(), handle_with_client()).await;
    let now = Utc::now();
    assert!(trigger::on_quick_finished(&db.lock().unwrap(), now, real_today()).unwrap());
    let (_, b) = call(addr, "GET", "/api/coach/brief").await;
    assert_eq!(b["state"], "analyzing", "{b}");
    assert_eq!(b["title"], "Em đang xem lại buổi học của sếp");

    let fake = prompt_fake(good_session_reply);
    let out = ai::run_once(&db, &fake, now).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");
    let (_, b) = call(addr, "GET", "/api/coach/brief").await;
    assert_eq!(b["state"], "ready");
    assert_eq!(b["source"], "ai");
    assert_eq!(b["title"], "Hôm nay ôn ngữ pháp trước");
    let ins = &b["layers"]["insight"];
    assert_eq!(ins["source"], "ai", "{b}");
    assert_eq!(ins["evidence"][0]["label"], "Ngữ pháp 7 ngày");
    assert_eq!(b["layers"]["strategy"]["source"], "ai", "{b}");
    assert_eq!(b["layers"]["live"]["source"], "code");
    assert_eq!(b["provenance"]["prompt_version"], 3);
    assert!(b["previous"].is_null());
    assert!(b["generated_at"].is_string());
    // Mất kết nối vẫn thấy thẻ AI còn mới.
    let addr_off = serve(db.clone(), AiHandle::disabled()).await;
    let (_, b) = call(addr_off, "GET", "/api/coach/brief").await;
    assert_eq!(
        (b["state"].as_str(), b["source"].as_str()),
        (Some("ready"), Some("ai"))
    );
    // Thẻ cũ hơn 30 giờ thì không còn «mới»: quay về thẻ do code viết, trạng thái offline.
    db.lock()
        .unwrap()
        .execute(
            "UPDATE coach_brief SET generated_at = '2020-01-01T00:00:00.000Z'",
            [],
        )
        .unwrap();
    let (_, b) = call(addr_off, "GET", "/api/coach/brief").await;
    assert_eq!(b["source"], "rule");
    assert_ne!(b["state"], "ready");

    // Nhận định: chưa xem → đánh dấu đã xem.
    let (_, ins) = call(addr, "GET", "/api/coach/insights?limit=5").await;
    let items = ins["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert!(items
        .iter()
        .all(|i| i["unseen"] == true && i["event"] == "session"));
    assert!(items[0]["evidence"][0]["value"].is_string());
    let (st, seen) = call(addr, "POST", "/api/coach/insights/seen").await;
    assert_eq!(st, 200);
    assert_eq!(seen["updated"], 2);
    let (_, ins) = call(addr, "GET", "/api/coach/insights").await;
    assert!(ins["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|i| i["unseen"] == false));

    // Hồ sơ nhớ: chữ AI + căn cứ code; mục tiêu hiển thị khi có.
    let (_, m) = call(addr, "GET", "/api/coach/memory").await;
    let p = &m["profile"];
    assert_eq!(p["weaknesses"][0]["evidence"], "48% đúng (25 lượt)");
    assert!(p["strengths"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s["text"] == "Từ vựng là điểm mạnh của sếp."));
    assert!(p["methods_worked"].as_array().unwrap().is_empty());
    assert_eq!(
        p["current_strategy"],
        "Ôn mẫu ngữ pháp sai trước, rồi mới học bài mới."
    );
    assert!(p["updated_at"].is_string());
    assert!(m["needs"].is_null());

    // Việc Coach hiện trong hàng đợi với câu tóm tắt tiếng Việt.
    let (_, jobs) = call(addr, "GET", "/api/ai/jobs").await;
    let recent = jobs["recent"].as_array().unwrap();
    let s = recent
        .iter()
        .find(|j| j["kind"] == "coach_session")
        .unwrap();
    assert_eq!(s["summary"], "Coach xem lại buổi học vừa xong");
    assert_eq!(s["status"], "done");
}

#[tokio::test]
async fn memory_is_written_by_code_when_ai_is_off_and_never_from_thin_data() {
    let mut w = world();
    let day = (real_today() - Duration::days(1))
        .format("%Y-%m-%d")
        .to_string();
    // Từ vựng 25 lượt 96%, ngữ pháp 25 lượt 40%, chữ Hán 10 lượt (không đủ).
    batch(&mut w, "word", Skill::Meaning, &day, 25, 24, 0);
    batch(&mut w, "grammar", Skill::Usage, &day, 25, 10, 100);
    batch(&mut w, "kanji", Skill::Kanji, &day, 10, 10, 200);
    let db = Arc::new(Mutex::new(w.conn));
    let addr = serve(db.clone(), AiHandle::disabled()).await;
    let (_, m) = call(addr, "GET", "/api/coach/memory").await;
    let p = &m["profile"];
    let strengths = p["strengths"].as_array().unwrap();
    let weaknesses = p["weaknesses"].as_array().unwrap();
    assert!(
        strengths
            .iter()
            .any(|s| s["text"].as_str().unwrap().starts_with("Từ vựng")),
        "{p}"
    );
    assert!(
        weaknesses
            .iter()
            .any(|s| s["text"].as_str().unwrap().starts_with("Ngữ pháp")),
        "{p}"
    );
    let all = format!("{strengths:?}{weaknesses:?}");
    assert!(!all.contains("Chữ Hán"), "chữ Hán chưa đủ dữ liệu: {all}");
    assert!(strengths[0]["evidence"].as_str().unwrap().contains("lượt"));
    assert!(p["goal_text"].is_null());
    assert_eq!(coach_jobs(&db.lock().unwrap(), KIND_COACH_SESSION), 0);
}

#[tokio::test]
async fn get_endpoints_never_call_ai_and_only_the_weekly_job_is_queued_lazily() {
    let mut w = world();
    goal_in(&w, "2026-11-01");
    // Dữ liệu đủ để mọi cổng đều mở: tuần vừa qua có ≥ 3 ngày, và rất nhiều lượt mới.
    let target = weekly::target_week(real_today());
    for k in 0..4 {
        let day = (target + Duration::days(k)).format("%Y-%m-%d").to_string();
        week_of_data(&mut w, &[day.as_str()], [8, 8, 8], 4);
    }
    // Rất nhiều lượt gần đây: nếu GET được phép xếp việc theo lượt thì đã xếp coach_session.
    for i in 0..60 {
        feed(
            &mut w.conn,
            w.words[(i % 6) as usize],
            Skill::Meaning,
            Utc::now() - Duration::minutes(120 - i),
            true,
        );
    }
    roadmap::change_goal(
        &w.conn,
        &new_goal(45),
        "Đổi mục tiêu",
        Utc::now(),
        real_today(),
    )
    .unwrap()
    .unwrap();
    let db = Arc::new(Mutex::new(w.conn));
    let client = Arc::new(ScriptedAi::new(|_| Ok("{}".into())));
    let handle = AiHandle::with_client(client.clone());
    let addr = serve(db.clone(), handle).await;

    for _ in 0..2 {
        for path in [
            "/api/coach/brief",
            "/api/coach/insights",
            "/api/coach/weekly",
            "/api/coach/proposals",
            "/api/coach/memory",
        ] {
            let (st, body) = call(addr, "GET", path).await;
            assert_eq!(st, 200, "{path}: {body}");
        }
    }
    assert_eq!(client.calls(), 0, "GET không bao giờ gọi AI");
    let c = db.lock().unwrap();
    assert_eq!(
        coach_jobs(&c, KIND_COACH_SESSION),
        0,
        "GET không xếp việc theo lượt học"
    );
    // Đổi mục tiêu cũng chỉ được xếp lười (đã có sự kiện gần đây): tối đa một việc, không lặp.
    assert!(coach_jobs(&c, KIND_COACH_GOAL) <= 1);
    assert_eq!(
        coach_jobs(&c, KIND_COACH_WEEKLY),
        1,
        "tổng kết tuần mới được xếp lười đúng một lần"
    );
}

#[tokio::test]
async fn accept_and_reject_over_http_and_active_mix() {
    let w = weekly_world();
    let db = Arc::new(Mutex::new(w.conn));
    // Đề xuất do việc AI thật sự sinh ra (ngày ảo), rồi duyệt qua HTTP bằng đồng hồ thật.
    let today = d("2026-12-10");
    let now = at("2026-12-10", 100);
    trigger::lazy(&db.lock().unwrap(), now, today);
    let cur = job_input::<WeeklyInput>(&db.lock().unwrap(), KIND_COACH_WEEKLY)
        .mix
        .unwrap();
    let fake = enabled_fake(move |_| weekly_reply(Some(shifted(cur)), 10, None));
    ai::run_once(&db, &fake, now).await.unwrap().unwrap();
    let addr = serve(db.clone(), AiHandle::disabled()).await;

    let (_, pr) = call(addr, "GET", "/api/coach/proposals").await;
    let p = &pr["pending"][0];
    let id = p["id"].as_i64().unwrap();
    assert_eq!(p["status"], "pending");
    assert_eq!(p["duration_days"], 10);
    assert_eq!(p["change"]["type"], "mix");
    assert!(p["decided_at"].is_null() && p["evaluation"].is_null());

    let (st, acc) = call(addr, "POST", &format!("/api/coach/proposals/{id}/accept")).await;
    assert_eq!(st, 200, "{acc}");
    assert_eq!(acc["status"], "accepted");
    assert!(acc["decided_at"].is_string());
    let mix = strategy::active_mix(&db.lock().unwrap(), real_today())
        .unwrap()
        .unwrap();
    assert_eq!(mix, shifted(cur));
    let (st, again) = call(addr, "POST", &format!("/api/coach/proposals/{id}/accept")).await;
    assert_eq!(
        (st, again["code"].as_str()),
        (409, Some("proposal_not_pending"))
    );
    let (st, _) = call(addr, "POST", &format!("/api/coach/proposals/{id}/reject")).await;
    assert_eq!(st, 409);
    let (st, _) = call(addr, "POST", "/api/coach/proposals/9999/accept").await;
    assert_eq!(st, 404);
    let (_, pr) = call(addr, "GET", "/api/coach/proposals").await;
    assert!(pr["pending"].as_array().unwrap().is_empty());
    assert_eq!(pr["history"][0]["status"], "accepted");
    // Hồ sơ nhớ ghi chiến lược đang áp dụng.
    let (_, m) = call(addr, "GET", "/api/coach/memory").await;
    assert!(m["profile"]["current_strategy"]
        .as_str()
        .unwrap()
        .starts_with("Đang áp dụng: Tăng ngữ pháp"));

    // Đề xuất khác: từ chối.
    let id2 = {
        let c = db.lock().unwrap();
        proposal::insert(
            &c,
            &proposal::NewProposal {
                kind: "method",
                title: "Tăng bài gõ kana",
                rationale: "Cách đọc còn yếu hơn nghĩa.",
                evidence: &[],
                change: &proposal::method_change("Tăng bài gõ kana, giảm chọn nghĩa"),
                duration_days: 7,
                week_start: None,
                job_id: None,
            },
            &db::ts(Utc::now()),
        )
        .unwrap()
    };
    let (st, rej) = call(addr, "POST", &format!("/api/coach/proposals/{id2}/reject")).await;
    assert_eq!(st, 200);
    assert_eq!(rej["status"], "rejected");
    assert_eq!(rej["change"]["type"], "method");
    // Từ chối không đổi tỉ lệ đang áp dụng.
    assert_eq!(
        strategy::active_mix(&db.lock().unwrap(), real_today()).unwrap(),
        Some(shifted(cur))
    );
}

#[test]
fn ai_kinds_are_registered_with_plain_summaries() {
    use lingora::ai::schema::{version_of, ALL_KINDS};
    // Thẻ «Hôm nay» ba lớp (v2): việc session và daily lên phiên bản 2. Lời so nhịp học v2: mã số liệu
    // ghép vào câu phải xuôi.
    for (k, v) in [
        (KIND_COACH_SESSION, 2),
        (KIND_COACH_DAILY, 2),
        (KIND_COACH_WEEKLY, 1),
        (KIND_COACH_GOAL, 1),
        (lingora::ai::schema::KIND_COACH_PACE, 2),
        (lingora::ai::schema::KIND_PATH_UNITS, 1),
        (lingora::ai::schema::KIND_COACH_CHAT_PLAN, 1),
        (lingora::ai::schema::KIND_COACH_CHAT_ANSWER, 1),
    ] {
        assert_eq!(version_of(k), Some(v), "{k}");
        assert!(ALL_KINDS.contains(&k));
        assert!(lingora::coach::job_summary(k, "x").is_some());
        // Mọi loại việc đều có lời nhắc và phần kiểm khuôn (không rơi vào «loại việc lạ»).
        let err = ai::prompt_for(k, "{}").unwrap_err();
        assert!(err.contains("đầu vào đã lưu hỏng"), "{k}: {err}");
        let err = ai::check_shape(k, "{}", "{}").unwrap_err();
        assert!(!err.contains("loại việc AI lạ"), "{k}: {err}");
    }
}

#[test]
fn migration_creates_the_coach_tables() {
    let conn = db::open_in_memory().unwrap();
    for t in [
        "coach_insight",
        "coach_brief",
        "coach_report",
        "coach_proposal",
        "coach_memory",
        "coach_strategy",
    ] {
        assert_eq!(count(&conn, t), 0, "{t}");
    }
    // Đề xuất ngoài giới hạn bị chính CSDL chặn.
    let bad = conn.execute(
        "INSERT INTO coach_proposal (kind, title, rationale, evidence, change, duration_days, created_at)
         VALUES ('mix', 't', 'r', '[]', '{}', 30, 'x')",
        [],
    );
    assert!(bad.is_err(), "duration_days 30 phải bị chặn");
    let bad = conn.execute(
        "INSERT INTO coach_strategy (proposal_id, words, grammar, kanji, starts_on, ends_on, created_at)
         VALUES (1, 50, 30, 30, 'a', 'b', 'c')",
        [],
    );
    assert!(bad.is_err(), "tổng khác 100 phải bị chặn");
}

// ---------------------------------------------------------------------------------------------
// Đợt 1: ngày thứ hai — Coach biết sếp mới bắt đầu hôm qua và nhớ buổi hôm qua.

/// Hôm qua (ngày đầu tiên) sếp học 12 lượt, sai nghĩa của 学生; hôm nay có thẻ mới của 2 từ.
fn day_two_world() -> World {
    let mut w = world();
    let gakusei = w.words[0];
    feed(&mut w.conn, gakusei, Skill::Meaning, real_at(1, 1), false);
    for i in 0..11 {
        feed(
            &mut w.conn,
            w.words[1 + (i % 5) as usize],
            Skill::Meaning,
            real_at(1, 2 + i),
            true,
        );
    }
    let now = Utc::now();
    for id in [w.words[6], w.words[7]] {
        for s in [Skill::Meaning, Skill::Reading] {
            memory::ensure_card(&w.conn, id, s, now - Duration::hours(1)).unwrap();
        }
    }
    w.conn
        .execute(
            "UPDATE review_card SET due = ?1 WHERE state = 'new'",
            [db::ts(now - Duration::hours(1))],
        )
        .unwrap();
    w
}

#[tokio::test]
async fn day_two_brief_links_yesterday_and_never_calls_the_rhythm_thin() {
    let w = day_two_world();
    let db = Arc::new(Mutex::new(w.conn));
    let addr = serve(db.clone(), AiHandle::disabled()).await;
    let (status, b) = call(addr, "GET", "/api/coach/brief").await;
    assert_eq!(status, 200, "{b}");
    assert_eq!(b["source"], "rule");
    assert_eq!(b["day_number"], 2, "{b}");
    let msg = b["message"].as_str().unwrap();
    assert!(
        msg.starts_with("Buổi hôm qua còn 1 mục cần củng cố (学生)"),
        "{msg}"
    );
    assert!(msg.contains("(2 từ)"), "{msg}");
    assert_eq!(b["layers"]["insight"]["type"], "recent_mistakes");
    assert_eq!(b["learner"]["lifecycle"], "starting", "{b}");
    for bad in ["thưa", "đều đặn", "không đều"] {
        assert!(!msg.contains(bad), "{msg}");
    }
    assert_eq!(b["plan"]["new_items"]["words"], 2, "{b}");
    assert_eq!(b["plan"]["new_cards_left"], 4, "{b}");
    assert_eq!(b["action"]["href"], "#/review");
    assert_eq!(b["action"]["label"], "Bắt đầu bài học hôm nay");
    let items = b["followup"]["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{b}");
    assert_eq!(items[0]["text"], "学生");
    assert_eq!(items[0]["reason"], "wrong");
    assert_eq!(items[0]["note"], "Sai 1 lần (nghĩa)");
    assert_eq!(b["followup"]["when"], "hôm qua");

    // Số liệu gửi AI: ngày thứ hai, «số ngày học» chưa đủ để nhận định, độ đều đặn nằm trong danh
    // sách chưa đủ dữ liệu.
    let c = db.lock().unwrap();
    let g = evidence::gather(&c, Utc::now(), real_today(), false).unwrap();
    assert_eq!(g.snap.day_number, Some(2));
    let days = g.facts.iter().find(|f| f.key == "study_days").unwrap();
    assert!(!days.enough, "{days:?}");
    assert_eq!(days.value, "1/2 ngày");
    assert!(g
        .snap
        .missing_topic_labels()
        .iter()
        .any(|m| m.starts_with("Độ đều đặn")));
}

#[tokio::test]
async fn first_open_of_the_day_queues_one_daily_greeting() {
    let w = day_two_world();
    let db = Arc::new(Mutex::new(w.conn));
    let addr = serve(db.clone(), handle_with_client()).await;
    // Hai tab mở cùng lúc: vẫn một việc.
    let ((s1, _), (s2, _)) = tokio::join!(
        call(addr, "GET", "/api/today"),
        call(addr, "GET", "/api/today")
    );
    assert_eq!((s1, s2), (200, 200));
    let (_, t) = call(addr, "GET", "/api/today").await;
    assert_eq!(t["new_items"]["words"], 2, "{t}");
    let c = db.lock().unwrap();
    assert_eq!(coach_jobs(&c, KIND_COACH_DAILY), 1, "mỗi ngày một việc");
    let input: DailyInput = job_input(&c, KIND_COACH_DAILY);
    assert_eq!(input.day, real_today().to_string());
    assert_eq!(input.day_number, Some(2));
    assert_eq!(input.plan.new_items.words, 2);
    let keys: Vec<&str> = input.basis.facts.iter().map(|f| f.key.as_str()).collect();
    for k in ["day_number", "last_day", "plan_today"] {
        assert!(keys.contains(&k), "{keys:?}");
    }
    assert!(!keys.contains(&"study_days"), "chưa đủ 7 ngày: {keys:?}");
    assert!(input.basis.allowed_topics.contains(&"word".to_string()));
    assert!(!input
        .basis
        .allowed_topics
        .contains(&"regularity".to_string()));
    // Ngữ cảnh và cổng dữ liệu theo loại đi kèm việc.
    assert_eq!(input.context.day, real_today().to_string());
    assert_eq!(input.context.goal_id, None);
    let el = &input.eligibility;
    assert_eq!(el.learner.lifecycle, Lifecycle::Starting);
    assert_eq!(el.learner.age_days, Some(2));
    assert!(el.insight(InsightType::EarlyLearning).is_some());
    let mistakes = el.insight(InsightType::RecentMistakes).unwrap();
    assert!(mistakes.keys.contains(&"last_day".to_string()), "{el:?}");
    assert_eq!(el.weak_item_ids.len(), 1);
    for t in [
        InsightType::HabitConsistency,
        InsightType::WeeklyTrend,
        InsightType::LongTermAbility,
    ] {
        assert!(el.ineligible.contains(&t), "{t:?}");
    }
}

/// Lời chào ngày hai theo khuôn ba lớp.
fn daily_reply(insight: Value, strategy: (&str, &str)) -> String {
    json!({"brief": {
        "title": "Hôm nay là cơ hội để tiến thêm một bước",
        "insight": insight,
        "strategy": {"type": strategy.0, "text": strategy.1, "evidence_keys": ["plan_today"]}
    }})
    .to_string()
}

const LEARN_NEW: (&str, &str) = (
    "learn_new",
    "Sáng nay lịch ôn nhẹ, nên chúng ta có thể dành nhiều thời gian hơn cho kiến thức mới.",
);

/// Sai đúng một lần mà AI viết «chưa nhớ»: nói quá số liệu, không lưu.
#[tokio::test]
async fn one_slip_must_not_be_called_not_remembered() {
    let w = day_two_world();
    let db = Arc::new(Mutex::new(w.conn));
    let now = Utc::now();
    queue_daily(&db, now);
    let fake = enabled_fake(|_| {
        daily_reply(
            json!({"type": "recent_mistakes",
                   "text": "Buổi trước sếp còn chưa nhớ nghĩa của 学生.",
                   "evidence_keys": ["last_day"]}),
            LEARN_NEW,
        )
    });
    let out = ai::run_once(&db, &fake, now).await.unwrap().unwrap();
    match out {
        RunOutcome::Failed { error, .. } => assert!(error.contains("sai một lần"), "{error}"),
        other => panic!("{other:?}"),
    }
}

/// Xếp việc chào ngày mới của hôm nay.
fn queue_daily(db: &Arc<Mutex<Connection>>, now: DateTime<Utc>) {
    let c = db.lock().unwrap();
    let plan = planner::today::plan_counts(&c, now, real_today()).unwrap();
    assert!(trigger::on_new_day(&c, now, real_today(), plan).unwrap());
    assert!(!trigger::on_new_day(&c, now, real_today(), plan).unwrap());
}

#[tokio::test]
async fn daily_greeting_that_calls_a_new_learner_irregular_is_rejected() {
    let bad = [
        // Loại nhận định chưa đủ dữ liệu.
        daily_reply(
            json!({"type": "habit_consistency",
                   "text": "Nhịp học trong tuần còn thưa, sếp nên duy trì các buổi học đều hơn.",
                   "evidence_keys": ["day_number"]}),
            LEARN_NEW,
        ),
        // Loại hợp lệ nhưng câu chữ vẫn kết luận về nhịp học (lớp chặn phụ bằng từ khoá).
        daily_reply(
            json!({"type": "early_learning",
                   "text": "Hôm qua sếp đã bắt đầu, nhưng nhịp học còn thưa.",
                   "evidence_keys": ["day_number"]}),
            LEARN_NEW,
        ),
    ];
    for reply in bad {
        let db = Arc::new(Mutex::new(day_two_world().conn));
        let now = Utc::now();
        queue_daily(&db, now);
        let fake = enabled_fake(move |_| reply.clone());
        let out = ai::run_once(&db, &fake, now).await.unwrap().unwrap();
        assert!(!matches!(out, RunOutcome::Done { .. }), "{out:?}");
        assert_eq!(count(&db.lock().unwrap(), "coach_brief"), 0);
    }
}

#[tokio::test]
async fn daily_layers_survive_new_answers_and_expire_on_their_own_conditions() {
    let w = day_two_world();
    let other = w.words[1];
    let db = Arc::new(Mutex::new(w.conn));
    let now = Utc::now();
    queue_daily(&db, now);
    let fake = enabled_fake(|_| {
        daily_reply(
            json!({"type": "early_learning",
                   "text": "Hôm qua sếp đã bắt đầu hành trình.",
                   "evidence_keys": ["day_number"]}),
            LEARN_NEW,
        )
    });
    let out = ai::run_once(&db, &fake, now).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");
    let addr = serve(db.clone(), AiHandle::disabled()).await;
    let (_, b) = call(addr, "GET", "/api/coach/brief").await;
    assert_eq!(
        (b["state"].as_str(), b["source"].as_str()),
        (Some("ready"), Some("ai")),
        "{b}"
    );
    assert_eq!(b["title"], "Hôm nay là cơ hội để tiến thêm một bước");
    let l = &b["layers"];
    assert_eq!(
        (
            l["insight"]["source"].as_str(),
            l["strategy"]["source"].as_str(),
            l["live"]["source"].as_str()
        ),
        (Some("ai"), Some("ai"), Some("code"))
    );
    assert_eq!(l["insight"]["text"], "Hôm qua sếp đã bắt đầu hành trình.");
    // Con số sống do code viết lúc đọc.
    assert!(
        l["live"]["text"].as_str().unwrap().contains("(2 từ)"),
        "{b}"
    );
    assert_eq!(b["evidence"][0]["label"], "Ngày dùng Lingora");
    // Còn thẻ mới: nút chính dẫn vào bài học hôm nay.
    assert_eq!(b["action"]["href"], "#/review");
    assert_eq!(b["provenance"]["prompt_version"], 2);

    // Một lượt trả lời mới không làm mất lời AI (chỉ lớp số liệu đổi).
    {
        let mut c = db.lock().unwrap();
        feed(&mut c, other, Skill::Meaning, Utc::now(), true);
    }
    let (_, b) = call(addr, "GET", "/api/coach/brief").await;
    assert_eq!(b["source"], "ai", "{b}");
    assert_eq!(b["layers"]["strategy"]["source"], "ai", "{b}");

    // Đổi mục tiêu: chiến lược dựa trên mục tiêu cũ hết hiệu lực, nhận định vẫn đúng.
    roadmap::change_goal(
        &db.lock().unwrap(),
        &new_goal(20),
        "Đổi mục tiêu",
        Utc::now(),
        real_today(),
    )
    .unwrap()
    .unwrap();
    let (_, b) = call(addr, "GET", "/api/coach/brief").await;
    assert_eq!(b["layers"]["insight"]["source"], "ai", "{b}");
    assert_eq!(b["layers"]["strategy"]["source"], "rule", "{b}");
    assert_ne!(b["title"], "Hôm nay là cơ hội để tiến thêm một bước");

    // Sang ngày sau: lời hôm qua không làm lời chính, phần nhận định hiện ở «Nhận xét sau buổi».
    let yesterday = real_today() - Duration::days(1);
    db.lock()
        .unwrap()
        .execute(
            "UPDATE coach_brief SET day = ?1, generated_at = ?2",
            rusqlite::params![
                yesterday.to_string(),
                db::ts(planner::day_start_utc(yesterday) + Duration::hours(9))
            ],
        )
        .unwrap();
    let (_, b) = call(addr, "GET", "/api/coach/brief").await;
    assert_eq!(b["source"], "rule", "{b}");
    assert_eq!(b["previous"]["text"], "Hôm qua sếp đã bắt đầu hành trình.");
    assert_eq!(b["previous"]["when"], "hôm qua");
    assert_eq!(b["previous"]["source"], "ai");
}

#[tokio::test]
async fn mistake_layers_expire_once_the_gap_is_consolidated() {
    let w = day_two_world();
    let (gakusei, other) = (w.words[0], w.words[1]);
    let db = Arc::new(Mutex::new(w.conn));
    let now = Utc::now();
    queue_daily(&db, now);
    let fake = enabled_fake(|_| {
        daily_reply(
            json!({"type": "recent_mistakes",
                   "text": "Buổi trước sếp trả lời sai nghĩa của 学生 một lần.",
                   "evidence_keys": ["last_day"]}),
            (
                "consolidate_first",
                "Em sẽ cho từ này quay lại trong lượt ôn để kiểm tra khả năng tự nhớ.",
            ),
        )
    });
    let out = ai::run_once(&db, &fake, now).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");
    {
        let c = db.lock().unwrap();
        let layers = store::latest_brief(&c).unwrap().unwrap().layers.unwrap();
        assert_eq!(layers["insight"]["evidence_ids"], json!([gakusei]));
        assert_eq!(layers["strategy"]["evidence_ids"], json!([gakusei]));
        // Lượt trả lời sau đây tính là sau lúc viết.
        c.execute(
            "UPDATE coach_brief SET generated_at = ?1",
            [db::ts(Utc::now() - Duration::minutes(1))],
        )
        .unwrap();
    }
    let addr = serve(db.clone(), AiHandle::disabled()).await;

    // Trả lời đúng một từ khác: lời AI vẫn đúng.
    feed(
        &mut db.lock().unwrap(),
        other,
        Skill::Meaning,
        Utc::now(),
        true,
    );
    let (_, b) = call(addr, "GET", "/api/coach/brief").await;
    assert_eq!(b["layers"]["insight"]["source"], "ai", "{b}");
    assert_eq!(b["layers"]["strategy"]["source"], "ai", "{b}");

    // Đúng cách đọc của 学生 không đóng lỗ hổng về nghĩa.
    feed(
        &mut db.lock().unwrap(),
        gakusei,
        Skill::Reading,
        Utc::now(),
        true,
    );
    let (_, b) = call(addr, "GET", "/api/coach/brief").await;
    assert_eq!(b["layers"]["insight"]["source"], "ai", "{b}");

    // Hôm nay (ngày sau lần sai) tự nhớ đúng nghĩa 学生, không gợi ý: lỗ hổng đã củng cố, nhận định
    // về mục sai và chiến lược «củng cố trước» hết đúng.
    feed(
        &mut db.lock().unwrap(),
        gakusei,
        Skill::Meaning,
        Utc::now(),
        true,
    );
    let (_, b) = call(addr, "GET", "/api/coach/brief").await;
    assert_eq!(b["source"], "rule", "{b}");
    assert!(b["layers"]["insight"].is_null(), "{b}");
    assert_eq!(b["layers"]["strategy"]["source"], "rule", "{b}");
}

#[test]
fn daily_job_written_for_another_day_or_goal_is_not_saved() {
    use lingora::ai::coach_schema::{BriefOut, DailyResult, LayerOut};
    let result = DailyResult {
        brief: BriefOut {
            title: "Lời của hôm qua".into(),
            insight: None,
            strategy: LayerOut {
                kind: "learn_new".into(),
                text: "Lịch ôn nhẹ, nên mình dành thời gian cho kiến thức mới.".into(),
                evidence_keys: vec!["plan_today".into()],
            },
        },
    };
    for case in ["ngày đã qua", "mục tiêu đã đổi", "đúng ngữ cảnh"] {
        let w = day_two_world();
        let now = Utc::now();
        let plan = planner::today::plan_counts(&w.conn, now, real_today()).unwrap();
        assert!(trigger::on_new_day(&w.conn, now, real_today(), plan).unwrap());
        let mut input: DailyInput = job_input(&w.conn, KIND_COACH_DAILY);
        match case {
            "ngày đã qua" => {
                input.day = real_day(1);
                input.context.day = real_day(1);
            }
            "mục tiêu đã đổi" => {
                roadmap::change_goal(&w.conn, &new_goal(20), "Đổi", now, real_today())
                    .unwrap()
                    .unwrap();
            }
            _ => {}
        }
        let job: i64 = w
            .conn
            .query_row(
                "SELECT id FROM ai_job WHERE kind = ?1",
                [KIND_COACH_DAILY],
                |r| r.get(0),
            )
            .unwrap();
        lingora::coach::apply::daily(&w.conn, job, &input, &result, &db::ts(now)).unwrap();
        let want = i64::from(case == "đúng ngữ cảnh");
        assert_eq!(count(&w.conn, "coach_brief"), want, "{case}");
    }
}

// ---------------------------------------------------------------------------------------------
// Kết quả AI đến muộn, đổi mục tiêu trong lúc chờ, thử lại sau khi codex-server ngắt

#[tokio::test]
async fn session_result_arriving_after_midnight_keeps_insights_but_not_the_today_card() {
    let (w, today) = session_world();
    let now = at("2026-12-10", 100);
    assert!(trigger::on_quick_finished(&w.conn, now, today).unwrap());
    let fake = prompt_fake(good_session_reply);
    let (db, out) = run_one(w.conn, &fake, at("2026-12-11", 100)).await;
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");
    let c = db.lock().unwrap();
    assert_eq!(
        count(&c, "coach_brief"),
        0,
        "thẻ «Hôm nay» viết cho hôm qua"
    );
    assert_eq!(
        count(&c, "coach_insight"),
        2,
        "nhận định về buổi đã qua vẫn đúng"
    );
    assert_eq!(count(&c, "coach_memory"), 1);
}

#[tokio::test]
async fn goal_changed_while_the_session_job_waits_drops_the_card_and_memory() {
    let (w, today) = session_world();
    let now = at("2026-12-10", 100);
    assert!(trigger::on_quick_finished(&w.conn, now, today).unwrap());
    roadmap::change_goal(&w.conn, &new_goal(20), "Đổi trong lúc chờ", now, today)
        .unwrap()
        .unwrap();
    let fake = prompt_fake(good_session_reply);
    let (db, out) = run_one(w.conn, &fake, now + Duration::minutes(1)).await;
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");
    let c = db.lock().unwrap();
    assert_eq!(count(&c, "coach_brief"), 0);
    assert_eq!(count(&c, "coach_insight"), 2);
    assert_eq!(
        count(&c, "coach_memory"),
        0,
        "chiến lược dựa trên mục tiêu cũ"
    );
}

#[tokio::test]
async fn failed_session_job_is_retried_later_and_applied_once() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let (w, today) = session_world();
    let now = at("2026-12-10", 100);
    assert!(trigger::on_quick_finished(&w.conn, now, today).unwrap());
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let fake = ScriptedAi::new(move |req| {
        if seen.fetch_add(1, Ordering::SeqCst) == 0 {
            Err(anyhow::anyhow!("codex-server bị ngắt (giả)"))
        } else {
            Ok(good_session_reply(&req.prompt))
        }
    });
    let (db, out) = run_one(w.conn, &fake, now).await;
    assert!(
        matches!(
            out,
            RunOutcome::Failed {
                will_retry: true,
                ..
            }
        ),
        "{out:?}"
    );
    assert_eq!(count(&db.lock().unwrap(), "coach_brief"), 0);
    // Chưa tới giờ thử lại.
    assert!(ai::run_once(&db, &fake, now + Duration::minutes(1))
        .await
        .unwrap()
        .is_none());
    let later = now + Duration::seconds(ai::RETRY_DELAY_SECS + 1);
    let out = ai::run_once(&db, &fake, later).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");
    assert!(ai::run_once(&db, &fake, later + Duration::hours(1))
        .await
        .unwrap()
        .is_none());
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    let c = db.lock().unwrap();
    assert_eq!(count(&c, "coach_brief"), 1);
    assert_eq!(count(&c, "coach_insight"), 2);
}
