//! Dịch nhanh nghĩa từ (`word_gloss`): chỉ xếp từ còn chỉ có nghĩa tiếng Anh, theo lô, không xếp
//! trùng; kết quả đúng khuôn ghi `gloss_vi` (dùng cho danh sách và từ hỗ trợ), không ghi đè nghĩa
//! tiếng Việt đã có; kết quả sai khuôn không lưu gì và từ đó không bị tự xếp lại.

mod common;

use std::sync::{Arc, Mutex};

use common::{now_s, t0, word};
use lingora::ai::client::{AiRequest, ScriptedAi};
use lingora::ai::word_gloss::{self, BATCH};
use lingora::ai::{self, RunOutcome};
use lingora::{content, db};
use rusqlite::Connection;
use serde_json::json;

fn jobs(conn: &Connection) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM ai_job WHERE kind = 'word_gloss'",
        [],
        |r| r.get(0),
    )
    .unwrap()
}

fn good_reply(req: &AiRequest) -> anyhow::Result<String> {
    let mut items = Vec::new();
    for line in req.prompt.lines() {
        let Some(rest) = line.strip_prefix("- id ") else {
            continue;
        };
        let id: i64 = rest.split(':').next().unwrap().parse().unwrap();
        items.push(json!({ "id": id, "meaning_vi": format!("nghĩa {id}") }));
    }
    Ok(json!({ "glosses": items }).to_string())
}

#[tokio::test]
async fn english_only_words_get_a_short_vietnamese_gloss() {
    let db = Arc::new(Mutex::new(db::open_in_memory().unwrap()));
    let (taisetsu, daigaku, otona) = {
        let c = db.lock().unwrap();
        let a = word(&c, "大切", "たいせつ", 5, 1, "important; significant");
        let b = word(&c, "大学", "だいがく", 5, 2, "university; college");
        let o = word(&c, "大人", "おとな", 5, 3, "adult");
        content::set_ai_field(&c, o, "meanings_vi", r#"["người lớn"]"#, &now_s()).unwrap();
        (a, b, o)
    };
    {
        let c = db.lock().unwrap();
        // 大人 đã có nghĩa tiếng Việt: không xếp. Gọi lại không xếp trùng.
        let n = word_gloss::enqueue_ids(&c, &[taisetsu, daigaku, otona, daigaku], t0()).unwrap();
        assert_eq!(n, 2);
        assert_eq!(
            word_gloss::enqueue_ids(&c, &[taisetsu, daigaku], t0()).unwrap(),
            0
        );
        assert_eq!(jobs(&c), 1);
    }

    let fake = ScriptedAi::new(good_reply);
    let out = ai::run_once(&db, &fake, t0()).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");

    let c = db.lock().unwrap();
    let w = content::word_view(&c, taisetsu).unwrap().unwrap();
    assert_eq!(
        w.gloss_vi.as_ref().unwrap().value,
        format!("nghĩa {taisetsu}")
    );
    assert_eq!(w.gloss_vi.as_ref().unwrap().origin, "ai");
    assert!(
        w.meanings_vi.is_none(),
        "không ghi meanings_vi để word_enrich vẫn chạy"
    );
    let g = content::word_gloss(&c, daigaku).unwrap().unwrap();
    assert_eq!(
        (g.value.as_str(), g.origin.as_str()),
        (format!("nghĩa {daigaku}").as_str(), "ai")
    );
    // Đã có nghĩa ngắn: không còn gì để xếp.
    assert_eq!(
        word_gloss::enqueue_ids(&c, &[taisetsu, daigaku], t0()).unwrap(),
        0
    );
}

#[tokio::test]
async fn a_bad_answer_saves_nothing_and_is_not_requeued_automatically() {
    let db = Arc::new(Mutex::new(db::open_in_memory().unwrap()));
    let ids: Vec<i64> = {
        let c = db.lock().unwrap();
        (0..BATCH + 3)
            .map(|i| {
                word(
                    &c,
                    &format!("語{i}"),
                    &format!("ご{i}"),
                    5,
                    i as i64,
                    "word",
                )
            })
            .collect()
    };
    {
        let c = db.lock().unwrap();
        assert_eq!(word_gloss::enqueue_ids(&c, &ids, t0()).unwrap(), BATCH + 3);
        assert_eq!(jobs(&c), 2, "chia lô {BATCH} từ");
    }
    // Trả lại nguyên tiếng Anh: sai khuôn.
    let fake = ScriptedAi::new(|req| {
        let mut items = Vec::new();
        for line in req.prompt.lines() {
            if let Some(rest) = line.strip_prefix("- id ") {
                let id: i64 = rest.split(':').next().unwrap().parse().unwrap();
                items.push(json!({ "id": id, "meaning_vi": "word" }));
            }
        }
        Ok(json!({ "glosses": items }).to_string())
    });
    for _ in 0..6 {
        let _ = ai::run_once(&db, &fake, t0() + chrono::Duration::days(1)).await;
    }
    let c = db.lock().unwrap();
    let saved: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM item_field WHERE field = 'gloss_vi'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(saved, 0);
    let before = jobs(&c);
    assert_eq!(word_gloss::enqueue_ids(&c, &ids, t0()).unwrap(), 0);
    assert_eq!(jobs(&c), before);
}
