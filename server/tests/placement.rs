//! Mốc 5 · Bài dò đầu vào: dựng từ dữ liệu đã lưu, câu đúng → «biết từ trước», câu sai hoặc «Không
//! biết» → lỗ hổng; mục «đã biết» không bao giờ được chọn làm bài mới; kho thiếu thì bài dò rút câu và
//! nói rõ vì sao (H4); đánh dấu hàng loạt không đụng mục đã học và giữ mục vừa trả lời sai; lộ trình
//! chỉ chốt sau bài dò (khảo sát dở thì chưa xếp bài mới, bài dò vẫn hỏi đủ mục).

mod common;

use std::collections::{HashMap, HashSet};

use common::{kana_words, noon, seed};
use lingora::assessment::placement::{self, Answer};
use lingora::db;
use lingora::planner::{self, roadmap};
use lingora::profile::{self, goal, ItemState};
use rusqlite::Connection;

fn general_goal(minutes: i64) -> goal::NewGoal {
    goal::NewGoal {
        kind: goal::GOAL_GENERAL.into(),
        target_level: None,
        self_level: None,
        exam_date: None,
        minutes_per_day: minutes,
        skipped_skills: Vec::new(),
    }
}

/// Đáp án đúng của từng câu theo nghĩa đã dựng (`w{level}-{i}`).
fn meanings(ids: &[i64], level: i64) -> HashMap<i64, String> {
    ids.iter()
        .enumerate()
        .map(|(i, id)| (*id, format!("w{level}-{i}")))
        .collect()
}

fn setup() -> (Connection, Vec<i64>) {
    let conn = db::open_in_memory().unwrap();
    let ids = kana_words(&conn, 5, 40, 100);
    (conn, ids)
}

#[test]
fn right_answers_become_known_wrong_ones_become_gaps_and_known_items_are_never_new() {
    let (mut conn, ids) = setup();
    let now = noon(0);
    let day = planner::local_day(now);
    roadmap::change_goal(&conn, &general_goal(20), "Khảo sát đầu tiên", now, day)
        .unwrap()
        .unwrap();
    let g = goal::current_goal(&conn).unwrap().unwrap();
    let started = placement::start(&conn, Some(g.id), None, now).unwrap();
    assert_eq!(started.questions.len(), placement::TARGET_QUESTIONS);
    assert!(started.note.is_none(), "{:?}", started.note);
    let right = meanings(&ids, 5);
    let mut answers = Vec::new();
    let mut known = HashSet::new();
    let mut wrong = HashSet::new();
    for (pos, q) in started.questions.iter().enumerate() {
        let expected = &right[&q.item_id];
        assert!(
            q.options.contains(expected),
            "phương án phải có đáp án đúng"
        );
        assert_eq!(q.options.len(), placement::OPTIONS);
        let choice = match pos % 4 {
            // Đúng.
            0 | 1 => {
                known.insert(q.item_id);
                Some(expected.clone())
            }
            // Sai.
            2 => {
                wrong.insert(q.item_id);
                q.options.iter().find(|o| *o != expected).cloned()
            }
            // «Không biết».
            _ => {
                wrong.insert(q.item_id);
                None
            }
        };
        answers.push(Answer {
            position: pos,
            choice,
            response_ms: 4000,
        });
    }
    let tx = conn.transaction().unwrap();
    let out = placement::submit(&tx, started.test_id, &answers, now)
        .unwrap()
        .unwrap();
    tx.commit().unwrap();
    roadmap::finalize(&conn, now, day).unwrap().unwrap();
    assert_eq!(out.total, 20);
    assert_eq!(out.correct, known.len() as i64);
    assert_eq!(out.known_marked, known.len());
    assert_eq!(out.gaps, wrong.len());
    for id in &known {
        assert_eq!(
            profile::state_of(&conn, *id).unwrap(),
            Some(ItemState::KnownBefore)
        );
    }
    let gaps: HashSet<i64> = goal::gaps(&conn)
        .unwrap()
        .iter()
        .map(|g| g.item_id)
        .collect();
    assert_eq!(
        gaps, wrong,
        "mọi câu sai hoặc «Không biết» là lỗ hổng, câu đúng thì không"
    );

    // Nộp lại: bị từ chối, không ghi thêm.
    let again = placement::submit(&conn, started.test_id, &answers, now).unwrap();
    assert_eq!(again, Err(placement::SubmitError::AlreadyFinished));
    // Lượt trả lời bài dò chỉ thêm.
    assert!(conn
        .execute("UPDATE placement_answer SET correct = 1", [])
        .is_err());

    // Chọn bài mới nhiều ngày liền: không bao giờ chọn mục «đã biết»; lỗ hổng được ưu tiên.
    let mut picked = HashSet::new();
    for d in 0..5 {
        let at = noon(d);
        for id in planner::top_up_new_words(&mut conn, at, planner::local_day(at)).unwrap() {
            picked.insert(id);
        }
    }
    assert!(
        picked.is_disjoint(&known),
        "mục «đã biết» bị chọn làm bài mới"
    );
    let first_day: Vec<_> = planner::picks_on(&conn, day).unwrap();
    assert!(
        first_day.iter().any(|p| wrong.contains(&p.item_id)),
        "lỗ hổng phải được ưu tiên ngay ngày đầu"
    );
    let with_detail = first_day.iter().filter(|p| p.score.is_some()).count();
    assert_eq!(
        with_detail,
        first_day.len(),
        "mỗi lần chọn theo lộ trình có thành phần điểm"
    );
}

#[test]
fn short_store_gives_a_shorter_test_and_says_why_without_inventing_questions() {
    let conn = db::open_in_memory().unwrap();
    seed(&conn); // 6 từ N5.
    let started = placement::start(&conn, None, None, noon(0)).unwrap();
    assert_eq!(started.questions.len(), 6);
    let note = started.note.expect("phải nói rõ vì sao ít câu");
    assert!(note.contains("N5: 6/20"), "{note}");
}

#[test]
fn self_level_centers_the_test_and_bulk_known_keeps_items_already_learning() {
    let conn = db::open_in_memory().unwrap();
    let n5 = kana_words(&conn, 5, 30, 100);
    let n4 = kana_words(&conn, 4, 30, 200);
    let n3 = kana_words(&conn, 3, 30, 300);
    let started = placement::start(&conn, None, Some(4), noon(0)).unwrap();
    let by_level = |ids: &[i64]| {
        started
            .questions
            .iter()
            .filter(|q| ids.contains(&q.item_id))
            .count()
    };
    assert_eq!((by_level(&n5), by_level(&n4), by_level(&n3)), (5, 8, 7));

    // Một từ N4 đang học: đánh dấu hàng loạt cả cấp N4 giữ nguyên nó.
    profile::start_learning(&conn, n4[0], noon(0)).unwrap();
    let out = goal::mark_known_bulk(&conn, &n4, noon(0)).unwrap();
    assert_eq!((out.marked, out.kept), (29, 1));
    assert_eq!(
        profile::state_of(&conn, n4[0]).unwrap(),
        Some(ItemState::Learning)
    );
    assert_eq!(
        profile::state_of(&conn, n4[1]).unwrap(),
        Some(ItemState::KnownBefore)
    );
}

/// Trả lời đúng mọi câu trừ câu có vị trí trong `wrong_at`; trả id các mục trả lời sai.
fn answer_all(
    conn: &mut Connection,
    started: &placement::Started,
    right: &HashMap<i64, String>,
    wrong_at: &[usize],
) -> HashSet<i64> {
    let mut wrong = HashSet::new();
    let answers: Vec<Answer> = started
        .questions
        .iter()
        .enumerate()
        .map(|(pos, q)| {
            let choice = if wrong_at.contains(&pos) {
                wrong.insert(q.item_id);
                None
            } else {
                Some(right[&q.item_id].clone())
            };
            Answer {
                position: pos,
                choice,
                response_ms: 4000,
            }
        })
        .collect();
    let tx = conn.transaction().unwrap();
    placement::submit(&tx, started.test_id, &answers, noon(0))
        .unwrap()
        .unwrap();
    tx.commit().unwrap();
    wrong
}

#[test]
fn survey_finalizes_the_roadmap_only_after_the_placement_test() {
    let (mut conn, ids) = setup();
    let now = noon(0);
    let day = planner::local_day(now);
    // Gửi khảo sát: có mục tiêu nhưng chưa lập lộ trình.
    let v = roadmap::change_goal(&conn, &general_goal(20), "Khảo sát đầu tiên", now, day)
        .unwrap()
        .unwrap();
    assert!(v.is_none(), "khảo sát dở thì chưa lập bản lộ trình");
    assert!(!roadmap::finalized(&conn).unwrap());
    assert!(roadmap::roadmap(&conn, now, day).unwrap().is_none());
    // Mở «Hôm nay» (hoặc ôn tập, 5 phút) giữa chừng: chưa tự xếp bài mới.
    let t = planner::today::today(&mut conn, now, day).unwrap();
    assert!(t.survey_pending);
    assert!(planner::picks_on(&conn, day).unwrap().is_empty());
    assert!(planner::top_up_new_words(&mut conn, now, day)
        .unwrap()
        .is_empty());
    assert!(planner::quick::build_pack(&mut conn, now, day)
        .unwrap()
        .new_item
        .is_none());
    // Tải lại giữa bài dò rồi gửi lại khảo sát: vẫn chưa chốt, bài dò vẫn hỏi các từ N5 đầu.
    roadmap::change_goal(&conn, &general_goal(20), "Khảo sát đầu tiên", now, day)
        .unwrap()
        .unwrap();
    assert!(!roadmap::finalized(&conn).unwrap());
    let g = goal::current_goal(&conn).unwrap().unwrap();
    let started = placement::start(&conn, Some(g.id), None, now).unwrap();
    assert_eq!(started.questions.len(), placement::TARGET_QUESTIONS);
    assert!(
        started.questions.iter().any(|q| q.item_id == ids[0]),
        "từ đầu tiên chưa bị app tự xếp"
    );
    let right = meanings(&ids, 5);
    let wrong = answer_all(&mut conn, &started, &right, &[1]);
    let known: HashSet<i64> = started
        .questions
        .iter()
        .map(|q| q.item_id)
        .filter(|id| !wrong.contains(id))
        .collect();

    // Chốt sau bài dò: bản đầu tiên, chặng và bài kế tiếp không gồm mục «đã biết», có lỗ hổng.
    let v = roadmap::finalize(&conn, now, day).unwrap().unwrap();
    assert_eq!(
        roadmap::finalize(&conn, now, day).unwrap(),
        Some(v),
        "chốt lại thì giữ nguyên"
    );
    assert_eq!(roadmap::version_count(&conn).unwrap(), 1);
    let r = roadmap::roadmap(&conn, now, day)
        .unwrap()
        .expect("đã chốt thì có lộ trình");
    let next: HashSet<i64> = r.next_items.iter().map(|n| n.item_id).collect();
    assert!(next.is_disjoint(&known));
    assert!(next.is_superset(&wrong), "lỗ hổng là bài kế tiếp");
    assert!(r.stages.iter().map(|s| s.words_total).sum::<usize>() <= ids.len() - known.len());
    let picked = planner::top_up_new_words(&mut conn, now, day).unwrap();
    assert!(!picked.is_empty() && picked.iter().all(|id| !known.contains(id)));
}

#[test]
fn bulk_known_after_the_placement_test_keeps_wrong_answers_as_gaps() {
    let (mut conn, ids) = setup();
    let now = noon(0);
    let day = planner::local_day(now);
    roadmap::change_goal(&conn, &general_goal(20), "Khảo sát đầu tiên", now, day)
        .unwrap()
        .unwrap();
    let started = placement::start(&conn, None, None, now).unwrap();
    let right = meanings(&ids, 5);
    let wrong = answer_all(&mut conn, &started, &right, &[3]);
    assert_eq!(wrong.len(), 1);
    let wrong_item = *wrong.iter().next().unwrap();

    // «Đánh dấu cả N5 là đã biết»: mục trả lời sai giữ nguyên, vẫn là lỗ hổng và vẫn là bài mới.
    let out = goal::mark_known_bulk(&conn, &ids, now).unwrap();
    assert_eq!(out.gaps_kept, 1);
    assert_eq!(out.marked + out.kept + out.gaps_kept, ids.len());
    assert_eq!(profile::state_of(&conn, wrong_item).unwrap(), None);
    assert!(goal::gap_ids(&conn).unwrap().contains(&wrong_item));
    roadmap::finalize(&conn, now, day).unwrap().unwrap();
    let picked = planner::top_up_new_words(&mut conn, now, day).unwrap();
    assert!(picked.contains(&wrong_item), "{picked:?}");
}

/// 51#2: mở «Hôm nay» lần đầu (chưa có mục tiêu) rồi mới làm khảo sát: màn hình không tự xếp từ nào,
/// nên bài dò vẫn hỏi đủ câu và «Đánh dấu cả N5 là đã biết» không để lọt thẻ mới vào lượt ôn.
#[test]
fn opening_today_before_the_survey_picks_nothing_for_the_placement_test_or_bulk_known() {
    let (mut conn, ids) = setup();
    let now = noon(0);
    let day = planner::local_day(now);
    let t = planner::today::today(&mut conn, now, day).unwrap();
    assert!(!t.has_goal);
    assert!(planner::picks_on(&conn, day).unwrap().is_empty());
    assert!(profile::touched_items(&conn).unwrap().is_empty());

    roadmap::change_goal(&conn, &general_goal(20), "Khảo sát đầu tiên", now, day)
        .unwrap()
        .unwrap();
    let started = placement::start(&conn, None, None, now).unwrap();
    assert_eq!(started.questions.len(), placement::TARGET_QUESTIONS);

    let out = goal::mark_known_bulk(&conn, &ids, now).unwrap();
    assert_eq!(out.marked, ids.len());
    let q = planner::review_queue(&mut conn, now, day, 50).unwrap();
    assert!(
        q.cards.iter().all(|c| !ids.contains(&c.item_id)),
        "mục đã đánh dấu «đã biết» không được thành thẻ mới"
    );
}

/// Tự đánh giá N3: phạm vi lộ trình gồm N5, nên bài dò cũng hỏi vài câu N5 (lấy từ phần của N4). Đúng
/// hết thì gợi ý «đánh dấu cả N5 đã biết»; đánh dấu xong, lộ trình không đưa từ N5 làm bài mới (trừ
/// lỗ hổng). Sai một câu N5 thì không gợi ý cấp đó, câu sai thành lỗ hổng.
#[test]
fn self_assessed_n3_also_samples_easier_levels_and_can_mark_them_known() {
    let run = |wrong_n5: bool| {
        let mut conn = db::open_in_memory().unwrap();
        let mut right = HashMap::new();
        let mut by_level = HashMap::new();
        for (lv, rank) in [(5, 100), (4, 200), (3, 300), (2, 400)] {
            let ids = kana_words(&conn, lv, 30, rank);
            right.extend(meanings(&ids, lv));
            by_level.insert(lv, ids);
        }
        let now = noon(0);
        let day = planner::local_day(now);
        let mut g = general_goal(20);
        g.self_level = Some(3);
        roadmap::change_goal(&conn, &g, "Khảo sát đầu tiên", now, day)
            .unwrap()
            .unwrap();
        let started = placement::start(&conn, None, Some(3), now).unwrap();
        let count = |lv: i64| {
            started
                .questions
                .iter()
                .filter(|q| by_level[&lv].contains(&q.item_id))
                .count()
        };
        assert_eq!((count(5), count(4), count(3), count(2)), (3, 3, 7, 7));
        let wrong_at: Vec<usize> = if wrong_n5 {
            let pos = started
                .questions
                .iter()
                .position(|q| by_level[&5].contains(&q.item_id))
                .unwrap();
            vec![pos]
        } else {
            Vec::new()
        };
        let answers: Vec<Answer> = started
            .questions
            .iter()
            .enumerate()
            .map(|(pos, q)| Answer {
                position: pos,
                choice: (!wrong_at.contains(&pos)).then(|| right[&q.item_id].clone()),
                response_ms: 4000,
            })
            .collect();
        let tx = conn.transaction().unwrap();
        let out = placement::submit(&tx, started.test_id, &answers, now)
            .unwrap()
            .unwrap();
        tx.commit().unwrap();
        (conn, out, by_level)
    };

    let (mut conn, out, by_level) = run(false);
    assert!(out.suggest_bulk_levels.contains(&5), "{:?}", out.by_level);
    assert!(out.suggest_bulk_levels.contains(&4), "{:?}", out.by_level);
    let now = noon(0);
    let day = planner::local_day(now);
    goal::mark_known_bulk(&conn, &by_level[&5], now).unwrap();
    roadmap::finalize(&conn, now, day).unwrap().unwrap();
    let picked = planner::top_up_new_words(&mut conn, now, day).unwrap();
    assert!(!picked.is_empty());
    assert!(
        picked.iter().all(|id| !by_level[&5].contains(id)),
        "tự đánh giá N3 đã xác nhận N5: không học lại từ N5"
    );

    let (conn, out, by_level) = run(true);
    assert!(!out.suggest_bulk_levels.contains(&5), "{:?}", out.by_level);
    let wrong: Vec<i64> = out
        .answers
        .iter()
        .filter(|a| !a.correct)
        .map(|a| a.item_id)
        .collect();
    assert_eq!(wrong.len(), 1);
    assert!(by_level[&5].contains(&wrong[0]));
    assert!(goal::gap_ids(&conn).unwrap().contains(&wrong[0]));
}

/// Khảo sát: không cho bỏ cả năm kỹ năng, không cho ngày thi đã qua (giữ nguyên ngày thi cũ thì được).
#[test]
fn goal_rejects_skipping_every_skill_and_a_past_exam_date() {
    let conn = db::open_in_memory().unwrap();
    let now = noon(0);
    let day = planner::local_day(now);
    let mut g = general_goal(20);
    g.skipped_skills = goal::SKILLS.iter().map(|(c, _)| c.to_string()).collect();
    assert!(roadmap::change_goal(&conn, &g, "x", now, day)
        .unwrap()
        .is_err());
    let mut jlpt = general_goal(20);
    jlpt.kind = goal::GOAL_JLPT.into();
    jlpt.target_level = Some(4);
    jlpt.exam_date = Some((day - chrono::Duration::days(1)).to_string());
    assert!(roadmap::change_goal(&conn, &jlpt, "x", now, day)
        .unwrap()
        .is_err());
    jlpt.exam_date = Some((day + chrono::Duration::days(30)).to_string());
    roadmap::change_goal(&conn, &jlpt, "Thi N4", now, day)
        .unwrap()
        .unwrap();
    // Kỳ thi đã qua: đổi phần khác mà giữ nguyên ngày thi vẫn được.
    let later = now + chrono::Duration::days(40);
    let mut same = jlpt.clone();
    same.minutes_per_day = 30;
    roadmap::change_goal(
        &conn,
        &same,
        "Thêm thời gian",
        later,
        planner::local_day(later),
    )
    .unwrap()
    .unwrap();
}

// ---------------------------------------------------------------------------------------------
// Phương án nhiễu: một ngôn ngữ, không lặp lại qua các câu

fn set_vi(conn: &Connection, id: i64, vi: &str) {
    let value = serde_json::to_string(&[vi]).unwrap();
    lingora::content::set_ai_field(conn, id, "meanings_vi", &value, &common::now_s()).unwrap();
}

/// Mọi phương án của câu cùng một ngôn ngữ: toàn `vi-…` hoặc toàn `w5-…`.
fn language_of(options: &[String]) -> &'static str {
    let vi = options.iter().filter(|o| o.starts_with("vi-")).count();
    if vi == options.len() {
        "vi"
    } else if vi == 0 {
        "en"
    } else {
        panic!("câu trộn tiếng Việt và tiếng Anh: {options:?}")
    }
}

#[test]
fn few_vietnamese_meanings_do_not_make_the_same_three_options_repeat() {
    // Tái hiện lỗi: chỉ 5 từ có nghĩa tiếng Việt; bản cũ dùng tiếng Việt cho các từ đó và lấy nhiễu
    // từ đúng 4 từ còn lại, nên cùng ba phương án lặp ở mọi câu.
    let conn = db::open_in_memory().unwrap();
    let ids = kana_words(&conn, 5, 100, 100);
    for (i, id) in ids.iter().enumerate().take(5) {
        set_vi(&conn, *id, &format!("vi-{i}"));
    }
    let (questions, _) = placement::build_questions(&conn, None).unwrap();
    assert_eq!(questions.len(), placement::TARGET_QUESTIONS);
    for q in &questions {
        assert_eq!(language_of(&q.options), "en", "{q:?}");
    }
    // Phương án nhiễu không lặp lại giữa các câu (kho đủ lớn).
    let mut seen = HashSet::new();
    for q in &questions {
        for o in q.options.iter().filter(|o| !q.accepted.contains(o)) {
            assert!(seen.insert(o.clone()), "nhiễu «{o}» lặp lại ở nhiều câu");
        }
    }
    assert_eq!(seen.len(), 3 * questions.len());
}

#[test]
fn vietnamese_is_used_only_when_the_pool_is_big_and_never_mixed_with_english() {
    let conn = db::open_in_memory().unwrap();
    let ids = kana_words(&conn, 5, 60, 100);
    // Vượt ngưỡng một chút có nghĩa tiếng Việt, còn lại chỉ có tiếng Anh.
    let n_vi = placement::MIN_VI_POOL + 2;
    for (i, id) in ids.iter().enumerate().take(n_vi) {
        set_vi(&conn, *id, &format!("vi-{i}"));
    }
    let with_vi = placement::question_for(&conn, ids[0], 3).unwrap().unwrap();
    assert_eq!(language_of(&with_vi.options), "vi");
    assert!(with_vi.options.contains(&"vi-0".to_string()));
    // Từ chưa có tiếng Việt thì cả câu bằng tiếng Anh, dù kho có nghĩa tiếng Việt.
    for id in &ids[n_vi..n_vi + 6] {
        let q = placement::question_for(&conn, *id, 7).unwrap().unwrap();
        assert_eq!(language_of(&q.options), "en", "{q:?}");
    }
    // Cả bài dò: mỗi câu một ngôn ngữ.
    let (questions, _) = placement::build_questions(&conn, None).unwrap();
    for q in &questions {
        language_of(&q.options);
    }
}

#[test]
fn small_vietnamese_pool_falls_back_to_english_for_kanji_too() {
    let conn = db::open_in_memory().unwrap();
    let chars = [
        "山", "川", "田", "木", "林", "森", "火", "水", "土", "金", "日", "月", "人", "口", "目",
        "手",
    ];
    let ids: Vec<i64> = chars
        .iter()
        .enumerate()
        .map(|(i, c)| common::kanji(&conn, c, &[], Some(i as i64 + 1), &format!("en-{i}")))
        .collect();
    for id in ids.iter().take(3) {
        set_vi(&conn, *id, "vi-x");
    }
    let q = placement::question_for(&conn, ids[0], 1).unwrap().unwrap();
    assert!(q.options.iter().all(|o| o.starts_with("en-")), "{q:?}");
    assert_eq!(q.options.len(), placement::OPTIONS);
}

#[test]
fn used_distractors_are_avoided_but_reused_when_nothing_else_is_left() {
    let conn = db::open_in_memory().unwrap();
    let ids = kana_words(&conn, 5, 12, 100);
    let first = placement::question_for(&conn, ids[0], 1).unwrap().unwrap();
    let used: HashSet<String> = first
        .options
        .iter()
        .map(|o| lingora::content::norm_meaning(o))
        .collect();
    // Còn đủ nghĩa chưa hiện: nhiễu của câu sau không trùng nhiễu của câu trước.
    let next = placement::question_for_avoiding(&conn, ids[11], 1, &used)
        .unwrap()
        .unwrap();
    for o in next.options.iter().filter(|o| !next.accepted.contains(o)) {
        assert!(
            !used.contains(o.as_str()),
            "dùng lại «{o}» khi còn nghĩa mới"
        );
    }
    // Hết nghĩa mới: vẫn dựng được câu (dùng lại) thay vì bỏ câu.
    let all: HashSet<String> = (0..12).map(|i| format!("w5-{i}")).collect();
    let q = placement::question_for_avoiding(&conn, ids[11], 1, &all)
        .unwrap()
        .unwrap();
    assert_eq!(q.options.len(), placement::OPTIONS);
}

#[test]
fn same_seed_gives_the_same_options() {
    let conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 50, 100);
    let a = placement::build_questions(&conn, None).unwrap();
    let b = placement::build_questions(&conn, None).unwrap();
    assert_eq!(a, b);
}
