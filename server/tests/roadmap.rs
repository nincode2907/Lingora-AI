//! Mốc 5 · Bộ xếp lộ trình: chưa có mục tiêu thì giữ luật cũ (H6); có mục tiêu thì chọn theo điểm kèm
//! lý do; mẫu thiếu «cần biết trước» bị chặn; đổi mục tiêu thì bài kế tiếp và ngày dự kiến đổi, bản cũ
//! còn kèm lý do, thành tựu không mất; «học thêm» tăng thẻ mới và tính lại ngày dự kiến; cảnh báo bỏ
//! phần thi; lần rà hằng tuần chỉ là đề xuất chờ duyệt, kết quả sai khuôn không ghi gì; chữ Hán được
//! chấm điểm và chọn theo mục tiêu (kể cả khi tạm bỏ từ vựng); đổi riêng số phút sau một tuần học thì
//! nhịp, ngày dự kiến và bài kế tiếp đổi theo.

mod common;

use std::sync::{Arc, Mutex};

use chrono::Duration;
use common::{kana_words, noon, pattern};
use lingora::ai::client::ScriptedAi;
use lingora::ai::{self, schema, RunOutcome};
use lingora::content::{self, KIND_GRAMMAR, LINK_PREREQUISITE};
use lingora::db;
use lingora::memory::{self, Answer, Grade, Skill};
use lingora::motivation::achievement;
use lingora::planner::{self, review, roadmap, score};
use lingora::profile::goal;
use rusqlite::Connection;
use serde_json::json;

fn new_goal(kind: &str, target: Option<i64>, minutes: i64, skipped: &[&str]) -> goal::NewGoal {
    goal::NewGoal {
        kind: kind.into(),
        target_level: target,
        self_level: None,
        exam_date: None,
        minutes_per_day: minutes,
        skipped_skills: skipped.iter().map(|s| s.to_string()).collect(),
    }
}

/// Đặt hoặc đổi mục tiêu; lần đầu thì chốt lộ trình ngay (như sau khảo sát và bài dò).
fn set_goal(conn: &Connection, g: &goal::NewGoal, reason: &str, at: chrono::DateTime<chrono::Utc>) {
    let day = planner::local_day(at);
    roadmap::change_goal(conn, g, reason, at, day)
        .unwrap()
        .unwrap();
    roadmap::finalize(conn, at, day).unwrap().unwrap();
}

#[test]
fn without_a_goal_the_old_rule_stays_ten_n5_words_a_day() {
    let mut conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 30, 100);
    kana_words(&conn, 4, 30, 200);
    let now = noon(0);
    let day = planner::local_day(now);
    let picked = planner::top_up_new_words(&mut conn, now, day).unwrap();
    assert_eq!(picked.len(), planner::NEW_WORDS_PER_DAY as usize);
    let q = roadmap::daily_quota(&conn, now, day).unwrap();
    assert!(!q.has_goal);
    assert_eq!(q.words, 10);
    for p in planner::picks_on(&conn, day).unwrap() {
        assert_eq!(content::jlpt_level_of(&conn, p.item_id).unwrap(), Some(5));
        assert!(p.score.is_none(), "luật cũ không ghi thành phần điểm");
    }
    assert!(roadmap::roadmap(&conn, now, day).unwrap().is_none());
}

#[test]
fn prerequisite_blocks_a_pattern_until_the_required_one_is_solid() {
    let mut conn = db::open_in_memory().unwrap();
    let base = pattern(&conn, "〜です", 5, 1);
    let next = pattern(&conn, "〜でした", 5, 2);
    content::add_link(&conn, next, base, LINK_PREREQUISITE, None, &common::now_s()).unwrap();
    set_goal(
        &conn,
        &new_goal(goal::GOAL_JLPT, Some(5), 20, &[]),
        "Thi N5",
        noon(0),
    );
    let g = goal::current_goal(&conn).unwrap().unwrap();

    let (cands, blocked) = score::Context::load(&conn, &g)
        .unwrap()
        .candidates(KIND_GRAMMAR);
    let ids: Vec<i64> = cands.iter().map(|c| c.item.id).collect();
    assert_eq!(ids, vec![base]);
    assert_eq!(blocked.len(), 1);
    assert_eq!(blocked[0].item_id, next);
    assert_eq!(blocked[0].missing, vec!["〜です".to_string()]);
    assert!(
        cands[0].detail.has("unlocks"),
        "mẫu mở đường cho mẫu khác được cộng điểm"
    );

    // Đang học nhưng chưa vững: vẫn chặn.
    let card = memory::ensure_card(&conn, base, Skill::Usage, noon(0)).unwrap();
    lingora::profile::start_learning(&conn, base, noon(0)).unwrap();
    let mut at = noon(0);
    let ans = |at| Answer {
        grade: Grade::Good,
        shown_at: at,
        response_ms: 3000,
        exercise_type: "cloze".into(),
        session_id: None,
    };
    memory::answer(&mut conn, card, &ans(at), at)
        .unwrap()
        .unwrap();
    let ctx = score::Context::load(&conn, &g).unwrap();
    assert_eq!(ctx.missing_prereqs(next), vec![base]);
    // Ôn tới khi lịch giãn từ 7 ngày: mẫu sau được chọn.
    for _ in 0..30 {
        let row = memory::get_card(&conn, card).unwrap().unwrap();
        if row.state != "new" && row.scheduled_days >= memory::SOLID_DAYS {
            break;
        }
        at = at.max(row.due);
        memory::answer(&mut conn, card, &ans(at), at)
            .unwrap()
            .unwrap();
    }
    let (cands, blocked) = score::Context::load(&conn, &g)
        .unwrap()
        .candidates(KIND_GRAMMAR);
    assert!(blocked.is_empty());
    assert_eq!(
        cands.iter().map(|c| c.item.id).collect::<Vec<_>>(),
        vec![next]
    );
}

#[test]
fn changing_the_goal_changes_next_items_and_eta_keeps_old_versions_and_achievements() {
    let conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 60, 100);
    for i in 0..8 {
        pattern(&conn, &format!("〜ぱ{i}"), 5, i);
    }
    let now = noon(0);
    let day = planner::local_day(now);
    set_goal(
        &conn,
        &new_goal(goal::GOAL_GENERAL, None, 10, &[]),
        "Khảo sát đầu tiên",
        now,
    );
    let before = roadmap::roadmap(&conn, now, day).unwrap().unwrap();
    assert!(before
        .next_items
        .iter()
        .any(|n| n.kind == content::KIND_WORD));
    assert!(before.eta.date.is_some(), "{}", before.eta.note);
    achievement::award(&conn, "test_badge", "Thử", "Thành tựu dựng tay", now, day).unwrap();
    let badges = achievement::count(&conn).unwrap();

    // Tạm bỏ từ vựng và tăng thời gian: chỉ còn mẫu ngữ pháp, ngày dự kiến sớm hơn.
    let later = now + Duration::hours(1);
    set_goal(
        &conn,
        &new_goal(goal::GOAL_GENERAL, None, 60, &[goal::SKILL_VOCABULARY]),
        "Tập trung ngữ pháp trước",
        later,
    );
    let after = roadmap::roadmap(&conn, later, day).unwrap().unwrap();
    assert!(!after.next_items.is_empty());
    assert!(after.next_items.iter().all(|n| n.kind == KIND_GRAMMAR));
    assert_ne!(before.eta.date, after.eta.date);
    assert!(after.eta.date < before.eta.date);
    assert_eq!(after.quota.words, 0);
    // Bản cũ còn, mỗi bản có lý do.
    assert_eq!(after.versions.len(), 2);
    let reasons: Vec<&str> = after.versions.iter().map(|v| v.reason.as_str()).collect();
    assert!(reasons.contains(&"Tập trung ngữ pháp trước"), "{reasons:?}");
    assert!(
        reasons.iter().any(|r| r.contains("Chốt lộ trình")),
        "{reasons:?}"
    );
    assert_eq!(goal::goal_history(&conn).unwrap().len(), 2);
    assert!(
        achievement::count(&conn).unwrap() >= badges,
        "thành tựu không bao giờ mất"
    );
    // Bản lộ trình chỉ thêm.
    assert!(conn.execute("DELETE FROM plan_version", []).is_err());
}

#[test]
fn learn_more_adds_new_cards_today_and_recomputes_the_eta() {
    let mut conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 80, 100);
    let now = noon(0);
    let day = planner::local_day(now);
    set_goal(
        &conn,
        &new_goal(goal::GOAL_JLPT, Some(5), 10, &[]),
        "Thi N5",
        now,
    );
    planner::top_up_new_words(&mut conn, now, day).unwrap();
    let before_q = roadmap::daily_quota(&conn, now, day).unwrap();
    let before = roadmap::roadmap(&conn, now, day).unwrap().unwrap();
    let picked_before = planner::picks_on(&conn, day).unwrap().len();

    let added = roadmap::add_extra(&mut conn, now, day).unwrap();
    assert_eq!(added.status, roadmap::EXTRA_ADDED);
    assert_eq!(added.added.len() as i64, roadmap::EXTRA_BATCH);
    assert_eq!(added.by_kind, [roadmap::EXTRA_BATCH, 0, 0]);
    let after_q = roadmap::daily_quota(&conn, now, day).unwrap();
    assert_eq!(after_q.words, before_q.words + roadmap::EXTRA_BATCH);
    assert_eq!(after_q.extra, roadmap::EXTRA_BATCH);
    assert_eq!(
        planner::picks_on(&conn, day).unwrap().len(),
        picked_before + roadmap::EXTRA_BATCH as usize
    );
    let after = roadmap::roadmap(&conn, now, day).unwrap().unwrap();
    assert_eq!(
        after.eta.remaining_words + roadmap::EXTRA_BATCH as usize,
        before.eta.remaining_words
    );
    assert!(after.eta.date <= before.eta.date);
    if before.pace.per_day <= roadmap::EXTRA_BATCH as f64 {
        assert!(
            after.eta.date < before.eta.date,
            "học thêm một lô phải kéo ngày dự kiến sớm hơn"
        );
    }
}

#[test]
fn kanji_are_scored_into_the_roadmap_even_when_vocabulary_is_skipped() {
    let mut conn = db::open_in_memory().unwrap();
    let s = common::seed(&conn);
    let now = noon(0);
    let day = planner::local_day(now);
    set_goal(
        &conn,
        &new_goal(goal::GOAL_GENERAL, None, 20, &[]),
        "Khảo sát đầu tiên",
        now,
    );
    let r = roadmap::roadmap(&conn, now, day).unwrap().unwrap();
    assert!(r.quota.kanji > 0);
    assert!(r.eta.remaining_kanji > 0);
    assert!(
        r.next_items.iter().any(|n| n.kind == content::KIND_KANJI),
        "chữ Hán có trong bài kế tiếp"
    );
    planner::top_up_new_words(&mut conn, now, day).unwrap();
    let kanji_picks: Vec<_> = planner::picks_on(&conn, day)
        .unwrap()
        .into_iter()
        .filter(|p| p.kind == planner::PICK_KANJI)
        .collect();
    assert!(!kanji_picks.is_empty());
    for p in &kanji_picks {
        let d = p
            .score
            .as_ref()
            .expect("chữ chọn theo lộ trình có thành phần điểm");
        assert!(d.has("scope") && d.has("common"), "{}", p.reason);
        assert!(p.reason.contains("Chữ mới thứ"), "{}", p.reason);
    }
    assert_eq!(kanji_picks[0].item_id, s.k_hon, "chữ hay gặp nhất trước");

    // Tạm bỏ từ vựng để tập trung chữ Hán: vẫn có chữ mới, chọn theo điểm.
    let later = noon(1);
    let day1 = planner::local_day(later);
    set_goal(
        &conn,
        &new_goal(goal::GOAL_GENERAL, None, 20, &[goal::SKILL_VOCABULARY]),
        "Tập trung chữ Hán",
        later,
    );
    let q = roadmap::daily_quota(&conn, later, day1).unwrap();
    assert_eq!(q.words, 0);
    assert!(q.kanji > 0);
    let r = roadmap::roadmap(&conn, later, day1).unwrap().unwrap();
    assert!(!r.next_items.is_empty());
    assert!(r.next_items.iter().all(|n| n.kind == content::KIND_KANJI));
    planner::top_up_new_words(&mut conn, later, day1).unwrap();
    let picks: Vec<_> = planner::picks_on(&conn, day1)
        .unwrap()
        .into_iter()
        .filter(|p| p.kind == planner::PICK_KANJI)
        .collect();
    assert!(!picks.is_empty(), "tạm bỏ từ vựng vẫn có chữ Hán mới");
    assert!(picks.iter().all(|p| p.score.is_some()));
}

#[test]
fn changing_only_minutes_after_a_week_changes_pace_eta_and_next_items() {
    let mut conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 300, 100);
    set_goal(
        &conn,
        &new_goal(goal::GOAL_GENERAL, None, 30, &[]),
        "Khảo sát đầu tiên",
        noon(0),
    );
    // Nhịp thật đếm mục đã trả lời (48#2), nên mỗi ngày học hết thẻ mới vừa xếp.
    for d in 0..=8 {
        let at = noon(d);
        planner::top_up_new_words(&mut conn, at, planner::local_day(at)).unwrap();
        answer_new_cards(&mut conn, at);
    }
    let now = noon(8);
    let day = planner::local_day(now);
    let before = roadmap::roadmap(&conn, now, day).unwrap().unwrap();
    assert_eq!(before.pace.basis, "observed");

    // Chỉ giảm số phút (không đổi kỹ năng): nhịp theo ngân sách mới ngay. (5 phút: thẻ ôn của các
    // ngày đã học chiếm gần hết, nên số từ mỗi ngày nhỏ hẳn và ngày hẹn của bài kế tiếp giãn ra.)
    let later = now + Duration::hours(1);
    set_goal(
        &conn,
        &new_goal(goal::GOAL_GENERAL, None, 5, &[]),
        "Bớt thời gian",
        later,
    );
    let after = roadmap::roadmap(&conn, later, day).unwrap().unwrap();
    assert_eq!(after.pace.basis, "planned");
    assert!(after.quota.new_items() < before.quota.new_items());
    assert!(
        after.pace.per_day < before.pace.per_day,
        "{:?} {:?}",
        before.pace,
        after.pace
    );
    assert!(
        after.eta.date > before.eta.date,
        "{:?} {:?}",
        before.eta,
        after.eta
    );
    let days = |r: &roadmap::Roadmap| -> Vec<_> {
        r.next_items.iter().map(|n| (n.item_id, n.day)).collect()
    };
    assert_ne!(
        days(&before),
        days(&after),
        "ngày học dự kiến của bài kế tiếp đổi theo"
    );
    assert_eq!(after.versions[0].reason, "Bớt thời gian");
}

/// Trả lời «Dễ» mọi thẻ mới đang đến hạn lúc `at` (học xong bài mới của ngày).
fn answer_new_cards(conn: &mut Connection, at: chrono::DateTime<chrono::Utc>) {
    let cards: Vec<i64> = memory::due_cards(conn, at)
        .unwrap()
        .into_iter()
        .filter(|c| c.state == "new")
        .map(|c| c.id)
        .collect();
    for (i, id) in cards.into_iter().enumerate() {
        let t = at + Duration::seconds(5 * (i as i64 + 1));
        let a = Answer {
            grade: Grade::Easy,
            shown_at: t - Duration::seconds(4),
            response_ms: 4000,
            exercise_type: "flip".into(),
            session_id: None,
        };
        memory::answer(conn, id, &a, t).unwrap().unwrap();
    }
}

#[test]
fn next_items_dated_today_follow_the_room_left_for_each_kind() {
    let mut conn = db::open_in_memory().unwrap();
    common::seed(&conn);
    kana_words(&conn, 5, 80, 100);
    let now = noon(0);
    let day = planner::local_day(now);
    // Hôm nay đã xếp bài theo 20 phút (đủ suất chữ Hán), rồi tăng lên 60 phút: suất còn lại chủ yếu
    // là từ, khác tỉ lệ từ/chữ Hán mỗi ngày.
    set_goal(
        &conn,
        &new_goal(goal::GOAL_GENERAL, None, 20, &[]),
        "Khảo sát đầu tiên",
        now,
    );
    planner::top_up_new_words(&mut conn, now, day).unwrap();
    let later = now + Duration::hours(1);
    set_goal(
        &conn,
        &new_goal(goal::GOAL_GENERAL, None, 60, &[]),
        "Thêm thời gian",
        later,
    );
    let r = roadmap::roadmap(&conn, later, day).unwrap().unwrap();
    // Bộ xếp chọn đúng các mục Lộ trình ghi «hôm nay», không mục nào ghi ngày sau.
    let picked: Vec<i64> = planner::top_up_new_words(&mut conn, later, day).unwrap();
    assert!(
        !picked.is_empty(),
        "tăng thời gian thì còn chỗ cho bài mới hôm nay"
    );
    let today_ids: Vec<i64> = r
        .next_items
        .iter()
        .filter(|n| n.day == day)
        .map(|n| n.item_id)
        .collect();
    for n in &r.next_items {
        assert_eq!(
            picked.contains(&n.item_id),
            n.day == day,
            "{} ({}) ghi ngày {}",
            n.text,
            n.kind,
            n.day
        );
    }
    assert_eq!(today_ids.len(), picked.len().min(roadmap::NEXT_ITEMS));
    // Ngày sau hôm nay: mỗi loại không hẹn nhiều hơn suất mỗi ngày của chính loại đó.
    let planned = r.quota.planned_by_kind();
    for k in 1..=3 {
        let d = day + Duration::days(k);
        let kinds = [content::KIND_WORD, KIND_GRAMMAR, content::KIND_KANJI];
        for (i, kind) in kinds.into_iter().enumerate() {
            let n = r
                .next_items
                .iter()
                .filter(|n| n.day == d && n.kind == kind)
                .count() as i64;
            assert!(
                n <= planned[i],
                "{kind} ngày {d}: {n} mục, suất {planned:?}"
            );
        }
    }
}

/// 46#1: 5 phút mỗi ngày, mỗi câu khoảng 20 giây: suất chữ Hán mỗi ngày bằng 0 nên «Bài kế tiếp»
/// không hẹn ngày cho chữ Hán nào, dù còn chữ chưa học.
#[test]
fn next_items_do_not_date_a_kind_with_no_daily_quota() {
    let mut conn = db::open_in_memory().unwrap();
    common::seed(&conn);
    // Nhịp thật khoảng 20 giây mỗi câu, ghi từ trước trên vài từ N4 đang học.
    let past = noon(-3);
    for id in kana_words(&conn, 4, 10, 500) {
        lingora::profile::start_learning(&conn, id, past).unwrap();
        let card = memory::ensure_card(&conn, id, Skill::Meaning, past).unwrap();
        let ans = Answer {
            grade: Grade::Good,
            shown_at: past,
            response_ms: 20_000,
            exercise_type: "choice".into(),
            session_id: None,
        };
        memory::answer(&mut conn, card, &ans, past)
            .unwrap()
            .unwrap();
    }
    let now = noon(0);
    let day = planner::local_day(now);
    set_goal(
        &conn,
        &new_goal(goal::GOAL_GENERAL, None, 5, &[]),
        "Khảo sát đầu tiên",
        now,
    );
    planner::top_up_new_words(&mut conn, now, day).unwrap();
    let r = roadmap::roadmap(&conn, now, day).unwrap().unwrap();
    assert_eq!(r.quota.planned_by_kind()[2], 0, "{:?}", r.quota);
    assert!(r.eta.remaining_kanji > 0, "còn chữ Hán chưa học");
    assert!(!r.next_items.is_empty());
    assert!(
        r.next_items.iter().all(|n| n.kind != content::KIND_KANJI),
        "chữ Hán không có suất thì không hẹn ngày: {:?}",
        r.next_items
            .iter()
            .map(|n| (&n.kind, n.day))
            .collect::<Vec<_>>()
    );
    // 51#1: chữ Hán không có suất thì ngày dự kiến cũng không tính như thể sẽ học hết chữ Hán.
    assert_eq!(r.eta.date, None, "{}", r.eta.note);
    assert_eq!(r.eta.intro_done, None);
    assert!(r.eta.note.contains("chữ Hán"), "{}", r.eta.note);
}

/// 51#1: mọi loại đều có suất thì ngày dự kiến theo loại chậm nhất (số còn lại chia suất của loại),
/// không theo tổng chia nhịp chung.
#[test]
fn eta_follows_the_slowest_kind_by_its_own_quota() {
    let mut conn = db::open_in_memory().unwrap();
    common::seed(&conn);
    kana_words(&conn, 5, 80, 100);
    for i in 0..30 {
        pattern(&conn, &format!("〜ぱ{i}"), 5, i);
    }
    let now = noon(0);
    let day = planner::local_day(now);
    set_goal(
        &conn,
        &new_goal(goal::GOAL_GENERAL, None, 30, &[goal::SKILL_KANJI]),
        "Khảo sát đầu tiên",
        now,
    );
    planner::top_up_new_words(&mut conn, now, day).unwrap();
    let r = roadmap::roadmap(&conn, now, day).unwrap().unwrap();
    let planned = r.quota.planned_by_kind();
    assert!(planned[0] > 0 && planned[1] > 0, "{:?}", r.quota);
    assert_eq!(r.pace.basis, "planned");
    let left = [r.eta.remaining_words as i64, r.eta.remaining_grammar as i64];
    // Hôm nay đã xếp đủ suất nên số còn lại là của các ngày sau.
    let days = (0..2)
        .filter(|&i| left[i] > 0)
        .map(|i| (left[i] + planned[i] - 1) / planned[i])
        .max()
        .unwrap();
    assert_eq!(
        r.eta.intro_done,
        Some(day + Duration::days(days)),
        "{} | {:?}",
        r.eta.note,
        r.quota
    );
}

/// 46#2: suất 2 từ, 1 mẫu, 1 chữ Hán mỗi ngày; sau «Học thêm» danh sách vẫn đủ mỗi loại theo suất
/// gốc ở từng ngày trước ngày cuối của danh sách (không bỏ mẫu, chữ Hán ngày gần để lấy từ ngày xa).
#[test]
fn next_items_after_learn_more_keep_each_kinds_nearest_days() {
    let mut conn = db::open_in_memory().unwrap();
    common::seed(&conn);
    kana_words(&conn, 5, 80, 100);
    for i in 0..12 {
        pattern(&conn, &format!("〜ぱ{i}"), 5, i);
    }
    let now = noon(0);
    let day = planner::local_day(now);
    set_goal(
        &conn,
        &new_goal(goal::GOAL_GENERAL, None, 5, &[]),
        "Khảo sát đầu tiên",
        now,
    );
    planner::top_up_new_words(&mut conn, now, day).unwrap();
    roadmap::add_extra(&mut conn, now, day).unwrap();
    let r = roadmap::roadmap(&conn, now, day).unwrap().unwrap();
    let planned = r.quota.planned_by_kind();
    assert!(
        r.quota.extra > 0 && planned.iter().all(|&p| p > 0),
        "{:?}",
        r.quota
    );
    assert_eq!(r.next_items.len(), roadmap::NEXT_ITEMS);
    let days: Vec<_> = r.next_items.iter().map(|n| n.day).collect();
    assert!(
        days.windows(2).all(|w| w[0] <= w[1]),
        "xếp theo ngày: {days:?}"
    );
    let last = *days.last().unwrap();
    let kinds = [content::KIND_WORD, KIND_GRAMMAR, content::KIND_KANJI];
    let mut d = day + Duration::days(1);
    while d < last {
        for (i, kind) in kinds.into_iter().enumerate() {
            let n = r
                .next_items
                .iter()
                .filter(|n| n.day == d && n.kind == kind)
                .count() as i64;
            assert_eq!(n, planned[i], "{kind} ngày {d}: suất {:?}", r.quota);
        }
        d += Duration::days(1);
    }
}

/// 45#2: suất mẫu và chữ Hán còn mà không có mục để học (đã biết hết) thì không làm từ được hẹn sớm
/// hơn: ngày mai và ngày kia mỗi ngày đúng số từ theo suất từ.
#[test]
fn next_items_after_today_follow_each_kinds_daily_quota() {
    let mut conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 80, 100);
    let p = pattern(&conn, "〜です", 5, 1);
    let kj = common::kanji(&conn, "学", &["học"], Some(63), "study");
    let now = noon(0);
    let day = planner::local_day(now);
    set_goal(
        &conn,
        &new_goal(goal::GOAL_GENERAL, None, 5, &[]),
        "Khảo sát đầu tiên",
        now,
    );
    goal::mark_known_bulk(&conn, &[p, kj], now).unwrap();
    planner::top_up_new_words(&mut conn, now, day).unwrap();
    planner::top_up_kanji(&conn, now, day).unwrap();
    let r = roadmap::roadmap(&conn, now, day).unwrap().unwrap();
    let planned = r.quota.planned_by_kind();
    assert!(
        planned[0] > 0 && planned[1] + planned[2] > 0,
        "{:?}",
        r.quota
    );
    assert!(
        r.next_items
            .iter()
            .all(|n| n.kind == content::KIND_WORD && n.day > day),
        "chỉ còn từ, và hôm nay đã xếp đủ: {:?}",
        r.next_items
            .iter()
            .map(|n| (&n.kind, n.day))
            .collect::<Vec<_>>()
    );
    for k in 1..=2 {
        let d = day + Duration::days(k);
        let n = r.next_items.iter().filter(|n| n.day == d).count() as i64;
        assert_eq!(n, planned[0], "ngày {d}: suất {:?}", r.quota);
    }
}

#[test]
fn jlpt_goal_skipping_listening_warns_but_documents_goal_does_not() {
    let conn = db::open_in_memory().unwrap();
    let now = noon(0);
    set_goal(
        &conn,
        &new_goal(goal::GOAL_JLPT, Some(4), 30, &[goal::SKILL_LISTENING]),
        "Thi N4",
        now,
    );
    let g = goal::current_goal(&conn).unwrap().unwrap();
    let w = roadmap::exam_warnings(&g);
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(
        w[0].contains("Nghe hiểu") && w[0].contains("19/60"),
        "{}",
        w[0]
    );

    set_goal(
        &conn,
        &new_goal(goal::GOAL_DOCUMENTS, None, 30, &[goal::SKILL_LISTENING]),
        "Đọc tài liệu",
        now,
    );
    let g = goal::current_goal(&conn).unwrap().unwrap();
    assert!(roadmap::exam_warnings(&g).is_empty());
}

#[test]
fn goal_survey_rejects_bad_input_and_goal_versions_are_append_only() {
    let conn = db::open_in_memory().unwrap();
    let now = noon(0);
    let day = planner::local_day(now);
    let bad = roadmap::change_goal(
        &conn,
        &new_goal(goal::GOAL_JLPT, None, 30, &[]),
        "x",
        now,
        day,
    )
    .unwrap();
    assert!(bad.is_err(), "thi JLPT phải có cấp");
    let bad = roadmap::change_goal(
        &conn,
        &new_goal(goal::GOAL_GENERAL, None, 1, &[]),
        "x",
        now,
        day,
    )
    .unwrap();
    assert!(bad.is_err(), "số phút ngoài 5–240");
    assert!(goal::current_goal(&conn).unwrap().is_none());
    set_goal(
        &conn,
        &new_goal(goal::GOAL_GENERAL, None, 30, &[]),
        "Khảo sát đầu tiên",
        now,
    );
    assert!(conn
        .execute("UPDATE learner_goal SET minutes_per_day = 99", [])
        .is_err());
    assert!(conn.execute("DELETE FROM learner_goal", []).is_err());
}

// ---------------------------------------------------------------------------------------------
// Lần rà hằng tuần

fn proposal(minutes: i64) -> String {
    json!({
        "summary_vi": "Tuần qua sếp học đều sáu ngày, nhớ tốt, thẻ ôn không dồn.",
        "minutes_per_day": minutes,
        "reason_vi": "Nhịp ổn định, tăng nhẹ thời gian để kịp ngày thi."
    })
    .to_string()
}

#[tokio::test]
async fn weekly_review_is_a_proposal_until_approved_and_bad_schema_stores_nothing() {
    let conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 40, 100);
    set_goal(
        &conn,
        &new_goal(goal::GOAL_JLPT, Some(5), 20, &[]),
        "Thi N5",
        noon(0),
    );
    // Tuần đầu chưa rà.
    assert!(!review::maybe_enqueue(&conn, noon(3), planner::local_day(noon(3))).unwrap());
    let now = noon(8);
    let day = planner::local_day(now);
    assert!(review::maybe_enqueue(&conn, now, day).unwrap());
    assert!(
        !review::maybe_enqueue(&conn, now, day).unwrap(),
        "mỗi tuần một lần"
    );
    let db = Arc::new(Mutex::new(conn));

    // Kết quả sai khuôn (đổi số phút quá gấp đôi, thừa trường): không ghi gì.
    let bad = ScriptedAi::new(|req| {
        assert_eq!(req.kind, schema::KIND_PLAN_REVIEW);
        Ok(
            json!({"summary_vi": "Tuần ổn định, học đều.", "minutes_per_day": 200,
                  "reason_vi": "Tăng mạnh cho nhanh.", "extra": 1})
            .to_string(),
        )
    });
    let out = ai::run_once(&db, &bad, now).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Failed { .. }), "{out:?}");
    {
        let c = db.lock().unwrap();
        assert!(review::list(&c).unwrap().is_empty());
        assert_eq!(goal::current_goal(&c).unwrap().unwrap().minutes_per_day, 20);
    }

    // Lần thử lại trả đúng khuôn: chỉ là đề xuất, mục tiêu chưa đổi.
    let good = ScriptedAi::new(|_| Ok(proposal(30)));
    let retry_at = now + Duration::seconds(ai::RETRY_DELAY_SECS + 1);
    let out = ai::run_once(&db, &good, retry_at).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");
    let c = db.lock().unwrap();
    let list = review::list(&c).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].status, "pending");
    assert_eq!(list[0].minutes_per_day, 30);
    assert_eq!(goal::current_goal(&c).unwrap().unwrap().minutes_per_day, 20);
    let versions = roadmap::version_count(&c).unwrap();

    // Sếp duyệt: phiên bản mục tiêu mới và bản lộ trình mới kèm lý do.
    let v = review::decide(&c, list[0].id, true, retry_at, day)
        .unwrap()
        .unwrap();
    assert!(v.is_some());
    assert_eq!(goal::current_goal(&c).unwrap().unwrap().minutes_per_day, 30);
    assert_eq!(roadmap::version_count(&c).unwrap(), versions + 1);
    let latest = &roadmap::versions(&c).unwrap()[0];
    assert!(latest.reason.contains("Duyệt đề xuất"), "{}", latest.reason);
    assert_eq!(
        review::decide(&c, list[0].id, false, retry_at, day).unwrap(),
        Err(review::DecideError::AlreadyDecided)
    );
}

// ---------------------------------------------------------------------------------------------
// Vòng 8: «học thêm» nguyên tử, cổng «cần biết trước» lúc giao thẻ, đổi mục tiêu với hàng ôn,
// nhịp thật theo lượt trả lời, đề xuất hằng tuần đã cũ.

fn extra_rows(conn: &Connection) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM plan_extra", [], |r| r.get(0))
        .unwrap()
}

/// Bấm «Học thêm» khi đã hết mục: không ghi gì, bấm nhiều lần không làm số thẻ mới phình ra.
#[test]
fn learn_more_with_nothing_left_records_nothing_even_after_repeated_clicks() {
    let mut conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 7, 100);
    let now = noon(0);
    let day = planner::local_day(now);
    set_goal(
        &conn,
        &new_goal(goal::GOAL_JLPT, Some(5), 30, &[]),
        "Thi N5",
        now,
    );
    planner::top_up_new_words(&mut conn, now, day).unwrap();
    // Lô đầu lấy nốt các từ còn lại (ít hơn một lô): chỉ ghi đúng số đã chọn.
    let first = roadmap::add_extra(&mut conn, now, day).unwrap();
    let left = first.by_kind[0];
    assert!(left < roadmap::EXTRA_BATCH, "{first:?}");
    assert_eq!(roadmap::extra_on(&conn, day).unwrap(), left);
    let q = roadmap::daily_quota(&conn, now, day).unwrap();
    for _ in 0..3 {
        let out = roadmap::add_extra(&mut conn, now, day).unwrap();
        assert_eq!(out.status, roadmap::EXTRA_NONE, "{out:?}");
        assert!(out.added.is_empty());
        assert!(!out.message.is_empty());
    }
    assert_eq!(roadmap::extra_on(&conn, day).unwrap(), left);
    assert_eq!(extra_rows(&conn), i64::from(left > 0));
    assert_eq!(roadmap::daily_quota(&conn, now, day).unwrap(), q);
    // Có thêm từ sau đó (nạp kho mới): lần chọn kế tiếp không bị dồn 5×N thẻ, chỉ tới suất của ngày.
    kana_words(&conn, 5, 40, 500);
    planner::top_up_new_words(&mut conn, now, day).unwrap();
    assert_eq!(planner::picked_on(&conn, day).unwrap(), q.words);
}

/// Đã học hết từ trong phạm vi, còn mẫu ngữ pháp: «Học thêm» cấp suất cho mẫu (48#4).
#[test]
fn learn_more_moves_to_grammar_when_vocabulary_is_exhausted() {
    let mut conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 3, 100);
    for i in 0..12 {
        pattern(&conn, &format!("〜ぱ{i}"), 5, i);
    }
    let now = noon(0);
    let day = planner::local_day(now);
    set_goal(
        &conn,
        &new_goal(goal::GOAL_GENERAL, None, 15, &[]),
        "Khảo sát đầu tiên",
        now,
    );
    planner::top_up_new_words(&mut conn, now, day).unwrap();
    let q = roadmap::daily_quota(&conn, now, day).unwrap();
    assert!(q.words > 0, "{q:?}");
    let grammar_before = planner::picks_on(&conn, day)
        .unwrap()
        .iter()
        .filter(|p| p.kind == planner::PICK_DAILY_GRAMMAR)
        .count() as i64;
    let out = roadmap::add_extra(&mut conn, now, day).unwrap();
    assert_eq!(out.status, roadmap::EXTRA_ADDED, "{out:?}");
    assert_eq!(out.by_kind[0], 0, "hết từ: không cấp suất cho từ");
    assert_eq!(out.by_kind[1], roadmap::EXTRA_BATCH);
    let grammar_after = planner::picks_on(&conn, day)
        .unwrap()
        .iter()
        .filter(|p| p.kind == planner::PICK_DAILY_GRAMMAR)
        .count() as i64;
    assert_eq!(grammar_after, grammar_before + roadmap::EXTRA_BATCH);
    let after = roadmap::daily_quota(&conn, now, day).unwrap();
    assert_eq!(after.grammar, q.grammar + roadmap::EXTRA_BATCH);
    assert_eq!(after.words, q.words);
    assert_eq!(after.planned_by_kind(), q.planned_by_kind());
}

/// Khảo sát còn dở (lộ trình chưa chốt): «Học thêm» không ghi gì, không chọn gì.
#[test]
fn learn_more_before_the_roadmap_is_finalized_does_nothing() {
    let mut conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 40, 100);
    let now = noon(0);
    let day = planner::local_day(now);
    roadmap::change_goal(
        &conn,
        &new_goal(goal::GOAL_GENERAL, None, 20, &[]),
        "Khảo sát đầu tiên",
        now,
        day,
    )
    .unwrap()
    .unwrap();
    let out = roadmap::add_extra(&mut conn, now, day).unwrap();
    assert_eq!(out.status, roadmap::EXTRA_SURVEY_PENDING);
    assert!(out.added.is_empty());
    assert_eq!(extra_rows(&conn), 0);
    assert!(planner::picks_on(&conn, day).unwrap().is_empty());
}

/// Trả lời thẻ «dùng trong câu» của `item` cho tới khi lịch giãn từ 7 ngày (vững). Trả thời điểm cuối.
fn make_solid(
    conn: &mut Connection,
    item: i64,
    mut at: chrono::DateTime<chrono::Utc>,
) -> chrono::DateTime<chrono::Utc> {
    let card = memory::card_of(conn, item, Skill::Usage)
        .unwrap()
        .unwrap()
        .id;
    for _ in 0..30 {
        let row = memory::get_card(conn, card).unwrap().unwrap();
        if row.state != "new" && row.scheduled_days >= memory::SOLID_DAYS {
            break;
        }
        at = at.max(row.due) + Duration::seconds(1);
        let a = Answer {
            grade: Grade::Good,
            shown_at: at,
            response_ms: 3000,
            exercise_type: "cloze".into(),
            session_id: None,
        };
        memory::answer(conn, card, &a, at).unwrap().unwrap();
    }
    at
}

/// 48#1: mẫu mới được chọn khi chưa có liên kết; AI lưu liên kết «cần biết trước» sau đó; hàng ôn và
/// gói 5 phút không giao thẻ mới của mẫu đó tới khi mẫu nền vững.
#[test]
fn a_pattern_whose_prerequisite_link_arrives_after_the_pick_is_not_served_until_ready() {
    let mut conn = db::open_in_memory().unwrap();
    let base = pattern(&conn, "〜です", 5, 1);
    let next = pattern(&conn, "〜でした", 5, 2);
    let now = noon(0);
    let day = planner::local_day(now);
    set_goal(
        &conn,
        &new_goal(
            goal::GOAL_GENERAL,
            None,
            20,
            &[goal::SKILL_VOCABULARY, goal::SKILL_KANJI],
        ),
        "Tập trung ngữ pháp",
        now,
    );
    let picked = planner::top_up_new_words(&mut conn, now, day).unwrap();
    assert!(
        picked.contains(&base) && picked.contains(&next),
        "{picked:?}"
    );
    let served = |conn: &mut Connection, at| -> Vec<i64> {
        planner::review_queue(conn, at, planner::local_day(at), 100)
            .unwrap()
            .cards
            .iter()
            .map(|c| c.item_id)
            .collect()
    };
    assert!(
        served(&mut conn, now).contains(&next),
        "chưa có liên kết thì được giao"
    );
    // AI soạn xong mẫu: lưu liên kết «cần biết trước» (cùng hàm `ai` dùng khi nhận kết quả).
    content::grammar::set_ai_prerequisites(&conn, next, &[base], &common::now_s())
        .unwrap()
        .unwrap();
    let q = served(&mut conn, now);
    assert!(q.contains(&base), "{q:?}");
    assert!(!q.contains(&next), "mẫu nền chưa vững: không giao mẫu sau");
    let pack = planner::quick::build_pack(&mut conn, now, day).unwrap();
    assert!(pack.cards.iter().all(|c| c.item_id != next));
    assert!(planner::held_new_items(&conn).unwrap().contains(&next));
    // Mẫu nền vững: mẫu sau được giao lại (thẻ không bị xoá).
    let at = make_solid(&mut conn, base, now);
    assert!(served(&mut conn, at).contains(&next));
}

/// Sếp tự thêm mẫu còn thiếu mẫu cần biết trước: vẫn thêm, kèm cảnh báo; bài ngữ pháp app tự lập bỏ
/// qua mẫu đó.
#[test]
fn manual_grammar_paths_warn_or_skip_on_missing_prerequisites() {
    let mut conn = db::open_in_memory().unwrap();
    let base = pattern(&conn, "〜です", 5, 1);
    let next = pattern(&conn, "〜でした", 5, 2);
    content::add_link(&conn, next, base, LINK_PREREQUISITE, None, &common::now_s()).unwrap();
    let now = noon(0);
    let day = planner::local_day(now);
    let lesson = planner::create_grammar_lesson(&mut conn, 5, now)
        .unwrap()
        .unwrap();
    let items = lingora::content::lesson::lesson_items(&conn, lesson).unwrap();
    assert_eq!(items, vec![base], "mẫu thiếu mẫu cần biết trước để bài sau");
    assert_eq!(
        planner::missing_prerequisite_patterns(&conn, next).unwrap(),
        vec!["〜です".to_string()]
    );
    assert!(planner::schedule_grammar_item(&conn, next, "Sếp thêm.", now, day).unwrap());
    let reasons = planner::reasons_for(&conn, next).unwrap();
    assert!(
        reasons[0].contains("Cảnh báo") && reasons[0].contains("〜です"),
        "{reasons:?}"
    );
    // Sếp tự thêm thì vẫn được giao.
    let q = planner::review_queue(&mut conn, now, day, 100).unwrap();
    assert!(q.cards.iter().any(|c| c.item_id == next));
}

/// 48#3: đổi mục tiêu bỏ từ vựng: thẻ từ mới tự xếp mà chưa trả lời không còn được giao; thẻ đã trả
/// lời giữ lịch ôn.
#[test]
fn changing_the_goal_hides_unanswered_auto_picked_cards_but_keeps_answered_ones() {
    let mut conn = db::open_in_memory().unwrap();
    let words = kana_words(&conn, 5, 40, 100);
    for i in 0..8 {
        pattern(&conn, &format!("〜ぱ{i}"), 5, i);
    }
    let now = noon(0);
    let day = planner::local_day(now);
    set_goal(
        &conn,
        &new_goal(goal::GOAL_GENERAL, None, 20, &[]),
        "Khảo sát đầu tiên",
        now,
    );
    let picked = planner::top_up_new_words(&mut conn, now, day).unwrap();
    let picked_words: Vec<i64> = picked
        .iter()
        .copied()
        .filter(|id| words.contains(id))
        .collect();
    assert!(picked_words.len() >= 2, "{picked:?}");
    // Học một từ (trả lời «Quên»: thẻ đến hạn lại sau vài phút).
    let learned = picked_words[0];
    let mut t = now;
    for c in memory::cards_of_item(&conn, learned).unwrap() {
        t += Duration::seconds(5);
        let a = Answer {
            grade: Grade::Again,
            shown_at: t,
            response_ms: 3000,
            exercise_type: "flip".into(),
            session_id: None,
        };
        memory::answer(&mut conn, c.id, &a, t).unwrap().unwrap();
    }
    let later = now + Duration::hours(1);
    set_goal(
        &conn,
        &new_goal(goal::GOAL_GENERAL, None, 20, &[goal::SKILL_VOCABULARY]),
        "Tạm bỏ từ vựng",
        later,
    );
    let q = planner::review_queue(&mut conn, later, day, 200).unwrap();
    let served: Vec<i64> = q.cards.iter().map(|c| c.item_id).collect();
    assert!(served.contains(&learned), "thẻ đã trả lời giữ lịch ôn");
    for w in &picked_words[1..] {
        assert!(
            !served.contains(w),
            "thẻ từ mới theo mục tiêu cũ vẫn được giao"
        );
    }
    assert!(
        served.iter().any(|id| !words.contains(id)),
        "mẫu ngữ pháp vẫn được giao"
    );
    let today = planner::today::today(&mut conn, later, day).unwrap();
    let new_block = today
        .blocks
        .iter()
        .find(|b| b.key == planner::today::BLOCK_NEW);
    assert!(
        new_block.is_none_or(|b| b.total < picked.len() as i64),
        "khối «Học mới» không đếm thẻ đã gác: {new_block:?}"
    );
    // Đổi lại mục tiêu: thẻ được giao lại.
    set_goal(
        &conn,
        &new_goal(goal::GOAL_GENERAL, None, 20, &[]),
        "Học lại từ vựng",
        later + Duration::minutes(1),
    );
    let q = planner::review_queue(&mut conn, later + Duration::minutes(2), day, 200).unwrap();
    assert!(q.cards.iter().any(|c| c.item_id == picked_words[1]));
}

/// 51#3: mục tiêu N4, mở Hôm nay (xếp chữ 書, cấp N4 theo từ 書く), chưa học thì đổi xuống N5: chữ
/// ngoài phạm vi mới không được giao làm thẻ mới; đổi lại N4 thì giao lại.
#[test]
fn narrowing_the_goal_holds_unanswered_kanji_outside_the_new_scope() {
    let mut conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 40, 100);
    let kj = common::kanji(&conn, "書", &["thư"], Some(169), "write");
    common::word(&conn, "書く", "かく", 4, 1, "to write");
    let now = noon(0);
    let day = planner::local_day(now);
    set_goal(
        &conn,
        &new_goal(goal::GOAL_JLPT, Some(4), 30, &[]),
        "Khảo sát đầu tiên",
        now,
    );
    planner::today::today(&mut conn, now, day).unwrap();
    assert!(
        planner::picks_on(&conn, day)
            .unwrap()
            .iter()
            .any(|p| p.item_id == kj),
        "chữ N4 được xếp theo mục tiêu N4"
    );
    let later = now + Duration::hours(1);
    set_goal(
        &conn,
        &new_goal(goal::GOAL_JLPT, Some(5), 30, &[]),
        "Thu hẹp về N5",
        later,
    );
    let q = planner::review_queue(&mut conn, later, day, 200).unwrap();
    assert!(
        q.cards.iter().all(|c| c.item_id != kj),
        "chữ ngoài phạm vi N5 không được giao làm thẻ mới"
    );
    assert!(!q.cards.is_empty(), "từ N5 vẫn được giao");
    set_goal(
        &conn,
        &new_goal(goal::GOAL_JLPT, Some(4), 30, &[]),
        "Quay lại N4",
        later + Duration::minutes(1),
    );
    let q = planner::review_queue(&mut conn, later + Duration::minutes(2), day, 200).unwrap();
    assert!(q.cards.iter().any(|c| c.item_id == kj));
}

/// 48#2: mở Hôm nay nhiều ngày mà không trả lời: nhịp thật và tiến độ chặng không tăng.
#[test]
fn opening_today_without_answering_does_not_count_as_learning() {
    let mut conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 200, 100);
    set_goal(
        &conn,
        &new_goal(goal::GOAL_GENERAL, None, 20, &[]),
        "Khảo sát đầu tiên",
        noon(0),
    );
    for d in 0..=8 {
        let at = noon(d);
        planner::today::today(&mut conn, at, planner::local_day(at)).unwrap();
    }
    let now = noon(8);
    let day = planner::local_day(now);
    assert!(
        !planner::picks_on(&conn, day).unwrap().is_empty(),
        "có xếp bài"
    );
    let r = roadmap::roadmap(&conn, now, day).unwrap().unwrap();
    assert_eq!(r.pace.basis, "observed");
    assert_eq!(r.pace.observed, 0.0, "{:?}", r.pace);
    assert!(
        r.stages.iter().all(|s| s.words_done == 0 && !s.done),
        "{:?}",
        r.stages
    );
    // Trả lời thì mới tính.
    answer_new_cards(&mut conn, now);
    let r = roadmap::roadmap(&conn, now, day).unwrap().unwrap();
    assert!(r.pace.observed > 0.0);
    assert!(r.stages.iter().any(|s| s.words_done > 0));
}

/// Sếp tự đổi số phút sau khi việc rà đã xếp: đề xuất của AI (dựa trên số phút cũ) không ghi đè, được
/// đánh dấu «cũ».
#[tokio::test]
async fn a_weekly_proposal_based_on_an_old_goal_is_outdated_on_approval() {
    let conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 40, 100);
    set_goal(
        &conn,
        &new_goal(goal::GOAL_JLPT, Some(5), 20, &[]),
        "Thi N5",
        noon(0),
    );
    let now = noon(8);
    let day = planner::local_day(now);
    assert!(review::maybe_enqueue(&conn, now, day).unwrap());
    // Trong lúc việc rà còn chờ, sếp tự đổi sang 25 phút.
    set_goal(
        &conn,
        &new_goal(goal::GOAL_JLPT, Some(5), 25, &[]),
        "Sếp tự đổi",
        now + Duration::minutes(1),
    );
    let db = Arc::new(Mutex::new(conn));
    let good = ScriptedAi::new(|_| Ok(proposal(30)));
    let out = ai::run_once(&db, &good, now + Duration::minutes(2))
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");
    let c = db.lock().unwrap();
    let list = review::list(&c).unwrap();
    assert_eq!(list.len(), 1);
    let versions = roadmap::version_count(&c).unwrap();
    assert_eq!(
        review::decide(&c, list[0].id, true, now + Duration::minutes(3), day).unwrap(),
        Err(review::DecideError::Outdated)
    );
    assert_eq!(goal::current_goal(&c).unwrap().unwrap().minutes_per_day, 25);
    assert_eq!(roadmap::version_count(&c).unwrap(), versions);
    assert_eq!(review::list(&c).unwrap()[0].status, review::STATUS_OUTDATED);
    assert_eq!(
        review::decide(&c, list[0].id, true, now + Duration::minutes(4), day).unwrap(),
        Err(review::DecideError::AlreadyDecided)
    );
}
