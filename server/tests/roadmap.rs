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
    // Lời báo nói rõ là học trước phần kế tiếp của lộ trình, quy ra ngày học, không hứa ngày hoàn thành.
    assert!(
        added.message.contains("để học trước hôm nay"),
        "{}",
        added.message
    );
    assert!(
        added.message.contains("ngày học (nhịp"),
        "{}",
        added.message
    );
    assert!(
        added
            .message
            .contains("tính lại sau khi sếp học các mục này"),
        "{}",
        added.message
    );
    let ahead = roadmap::ahead_today(&conn, now, day).unwrap().unwrap();
    assert_eq!(ahead.items, roadmap::EXTRA_BATCH);
    assert_eq!(ahead.per_day, before_q.planned_items());
    assert!(ahead.line.starts_with(&format!(
        "Hôm nay sếp đã học trước {} mục",
        roadmap::EXTRA_BATCH
    )));
    // Các mục học trước được nhận ra (để không xếp chúng vào khối «Lấp lỗ hổng»).
    let mut extra: Vec<i64> = roadmap::extra_item_ids(&conn, day)
        .unwrap()
        .into_iter()
        .collect();
    let mut want = added.added.clone();
    extra.sort_unstable();
    want.sort_unstable();
    assert_eq!(extra, want);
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
        assert!(p.reason.contains("chữ Hán"), "{}", p.reason);
        assert!(!p.reason.contains("KANJIDIC2"), "{}", p.reason);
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

/// 5 phút mỗi ngày, mỗi câu khoảng 20 giây: chữ Hán không đủ một chữ mỗi ngày. Trước 16/12/2026 suất làm
/// tròn về 0 nên chữ Hán không bao giờ được học và không ước được ngày xong (46#1, 51#1); nay vài ngày một
/// chữ, «Bài kế tiếp» hẹn đúng khoảng đó.
#[test]
fn a_short_budget_still_schedules_every_kind() {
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
    let kanji = r.quota.rates()[2];
    assert!(kanji > 0.0 && kanji < 1.0, "{:?}", r.quota);
    assert!(r.eta.remaining_kanji > 0, "còn chữ Hán chưa học");
    let days: Vec<_> = r
        .next_items
        .iter()
        .filter(|n| n.kind == content::KIND_KANJI)
        .map(|n| n.day)
        .collect();
    assert!(days.len() >= 2, "chữ Hán có hẹn ngày: {:?}", r.next_items);
    // Nhịp tính giữ phần lẻ (2,5 ngày một chữ: lúc 2, lúc 3 ngày), chữ hiện ra thì làm tròn.
    let gap = (1.0 / kanji).round() as i64;
    assert!(
        days.windows(2)
            .all(|w| ((w[1] - w[0]).num_days() - gap).abs() <= 1),
        "{gap} ngày một chữ: {days:?}"
    );
    assert!(r.eta.date.is_some(), "{}", r.eta.note);
}

/// 51#1: ngày dự kiến không muộn hơn loại chậm nhất tính theo suất riêng của nó, và không sớm hơn tổng số
/// thẻ còn lại chia số thẻ mỗi ngày (loại học xong trước nhường chỗ cho loại còn lại).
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
    let rates = r.quota.rates();
    let slowest = (0..2)
        .map(|i| (left[i] as f64 / rates[i]).ceil() as i64)
        .max()
        .unwrap();
    let pooled = (left[0] * 2 + left[1]) as f64 / (rates[0] * 2.0 + rates[1]);
    let days = (r.eta.intro_done.unwrap() - day).num_days();
    assert!(
        days <= slowest && days as f64 >= pooled - 1.0,
        "{days} ngày, {pooled}–{slowest}: {} | {:?}",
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
        &new_goal(goal::GOAL_GENERAL, None, 15, &[]),
        "Khảo sát đầu tiên",
        now,
    );
    planner::top_up_new_words(&mut conn, now, day).unwrap();
    roadmap::add_extra(&mut conn, now, day).unwrap();
    let r = roadmap::roadmap(&conn, now, day).unwrap().unwrap();
    assert!(
        r.quota.extra > 0 && r.quota.rates().iter().all(|&p| p > 0.0),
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
                .filter(|n| n.day > day && n.day <= d && n.kind == kind)
                .count() as i64;
            let want = dealt(&r.quota, i, (d - day).num_days());
            assert_eq!(n, want, "{kind} tới ngày {d}: suất {:?}", r.quota);
        }
        d += Duration::days(1);
    }
}

/// Số mục loại `kind` bộ xếp giao trong `days` ngày học sau hôm nay, theo suất và phần lẻ để lại.
fn dealt(q: &roadmap::DailyQuota, kind: usize, days: i64) -> i64 {
    (q.carry[kind] + q.rates()[kind] * days as f64 + 1e-6).floor() as i64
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
        &new_goal(goal::GOAL_GENERAL, None, 15, &[]),
        "Khảo sát đầu tiên",
        now,
    );
    goal::mark_known_bulk(&conn, &[p, kj], now).unwrap();
    planner::top_up_new_words(&mut conn, now, day).unwrap();
    planner::top_up_kanji(&conn, now, day).unwrap();
    let r = roadmap::roadmap(&conn, now, day).unwrap().unwrap();
    let planned = r.quota.rates();
    assert!(
        planned[0] > 0.0 && planned[1] + planned[2] > 0.0,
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
        let n = r.next_items.iter().filter(|n| n.day <= d).count() as i64;
        assert_eq!(n, dealt(&r.quota, 0, k), "tới ngày {d}: suất {:?}", r.quota);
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
    // Suất chia theo phần còn lại của từng loại (1 từ, 12 mẫu): mỗi ngày vẫn có 1 từ, nên từ duy nhất
    // này được xếp hết trong ngày.
    kana_words(&conn, 5, 1, 100);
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
    // AI soạn xong mẫu: chỉ lưu «nên học trước» (cùng hàm `ai` dùng khi nhận kết quả), không chặn.
    content::grammar::set_ai_recommended(&conn, next, &[base], &common::now_s())
        .unwrap()
        .unwrap();
    assert!(
        served(&mut conn, now).contains(&next),
        "liên kết AI đề xuất chỉ cảnh báo, không chặn"
    );
    assert!(!planner::held_new_items(&conn).unwrap().contains(&next));
    // Sếp xác nhận là «cần biết trước»: từ đây mới chặn.
    content::grammar::add_manual_link(&conn, next, base, LINK_PREREQUISITE, &common::now_s())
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
        &new_goal(goal::GOAL_GENERAL, None, 60, &[]),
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
        &new_goal(goal::GOAL_GENERAL, None, 60, &[goal::SKILL_VOCABULARY]),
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
        "khối “Học mới” không đếm thẻ đã gác: {new_block:?}"
    );
    // Đổi lại mục tiêu: thẻ được giao lại.
    set_goal(
        &conn,
        &new_goal(goal::GOAL_GENERAL, None, 60, &[]),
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

/// Ngày thi, cấp cao nhất N3: phạm vi nhiều cấp, đủ từ, mẫu và chữ Hán để các chương có nhiều loại.
fn multi_level_setup(minutes: i64, exam: Option<chrono::NaiveDate>) -> Connection {
    let conn = db::open_in_memory().unwrap();
    common::seed(&conn);
    kana_words(&conn, 5, 260, 100);
    kana_words(&conn, 4, 200, 1_000);
    kana_words(&conn, 3, 120, 2_000);
    for i in 0..24 {
        pattern(&conn, &format!("〜ご{i}"), 5, i);
    }
    for i in 0..20 {
        pattern(&conn, &format!("〜よ{i}"), 4, i);
    }
    let mut g = new_goal(goal::GOAL_JLPT, Some(3), minutes, &[]);
    g.exam_date = exam.map(|d| d.format("%Y-%m-%d").to_string());
    set_goal(&conn, &g, "Thi N3", noon(0));
    conn
}

/// Một lịch cho cả ngày dự kiến, chặng và chương: «học hết» là ngày cuối của chặng cuối và của chương
/// cuối; ngày dự kiến đạt mục tiêu là «học hết» cộng 14 ngày.
#[test]
fn eta_stages_and_path_share_one_schedule() {
    let conn = multi_level_setup(30, None);
    let now = noon(0);
    let day = planner::local_day(now);
    let r = roadmap::roadmap(&conn, now, day).unwrap().unwrap();
    let done = r.eta.intro_done.expect("ước được");
    assert_eq!(
        r.eta.date,
        Some(done + Duration::days(roadmap::SOLID_LAG_DAYS))
    );
    assert_eq!(r.eta.solid_lag_days, roadmap::SOLID_LAG_DAYS);
    let last = r.stages.last().unwrap();
    assert_eq!(last.end, done, "chặng cuối kết thúc đúng ngày học hết");
    let path_end = r.path.chapters.iter().filter_map(|c| c.end).max().unwrap();
    assert_eq!(path_end, done, "chương cuối trên đường đi cũng vậy");
    // Các chặng liền nhau, không chồng ngày.
    for w in r.stages.windows(2) {
        assert_eq!(w[0].end + Duration::days(1), w[1].start, "{:?}", r.stages);
    }
    assert_eq!(r.stages[0].start, day);
}

/// Nhịp thật khác kế hoạch (đã học 7 ngày) thì chặng vẫn kết thúc đúng ngày dự kiến hiện hành, không
/// theo bản lưu cũ.
#[test]
fn stages_follow_the_live_eta_after_the_pace_changes() {
    let mut conn = multi_level_setup(30, None);
    for d in 0..=8 {
        let at = noon(d);
        planner::top_up_new_words(&mut conn, at, planner::local_day(at)).unwrap();
        answer_new_cards(&mut conn, at);
    }
    let now = noon(8);
    let day = planner::local_day(now);
    let r = roadmap::roadmap(&conn, now, day).unwrap().unwrap();
    assert_eq!(r.pace.basis, "observed");
    let done = r.eta.intro_done.expect("ước được");
    assert_eq!(r.stages.last().unwrap().end, done);
}

/// Tên chặng và số mục đúng với nội dung: mục từng cấp được ghi rõ, tên chỉ nêu cấp thật sự có mặt.
#[test]
fn stage_names_and_level_counts_are_honest() {
    let conn = multi_level_setup(30, None);
    let now = noon(0);
    let day = planner::local_day(now);
    let r = roadmap::roadmap(&conn, now, day).unwrap().unwrap();
    assert!(!r.stages.is_empty());
    let mut mixed = 0;
    for s in &r.stages {
        let sum = |f: fn(&roadmap::StageLevel) -> usize| s.levels.iter().map(f).sum::<usize>();
        assert_eq!(sum(|l| l.words), s.words_total, "{s:?}");
        assert_eq!(sum(|l| l.grammar), s.grammar_total, "{s:?}");
        assert_eq!(sum(|l| l.kanji), s.kanji_total, "{s:?}");
        let total = s.words_total + s.grammar_total + s.kanji_total;
        // Mọi cấp được gọi tên trong tên chặng chiếm từ 20% số mục của chặng.
        for l in 2..=5 {
            if s.name.contains(&format!("N{l}")) {
                let n: usize = s
                    .levels
                    .iter()
                    .filter(|x| x.level == l)
                    .map(|x| x.words + x.grammar + x.kanji)
                    .sum();
                assert!(n * 5 >= total, "{} có {n}/{total} mục N{l}", s.name);
            }
        }
        if s.levels.len() > 1 {
            mixed += 1;
        }
    }
    // Từ, mẫu, chữ Hán đi theo suất riêng nên có chặng trộn nhiều cấp: lúc đó tên nêu cả các cấp.
    assert!(mixed > 0, "{:?}", r.stages);
    for s in r.stages.iter().filter(|s| {
        let total = (s.words_total + s.grammar_total + s.kanji_total) as f64;
        s.levels
            .iter()
            .filter(|l| (l.words + l.grammar + l.kanji) as f64 >= total * 0.2)
            .count()
            > 1
    }) {
        assert!(s.name.contains(" và "), "{}", s.name);
    }
}

/// Mẫu N5 của một chặng không vượt tổng mẫu N5 trong kho (không còn «162 mẫu» khi tổng là 81).
#[test]
fn grammar_counts_per_level_never_exceed_the_level_total() {
    let conn = multi_level_setup(30, None);
    let now = noon(0);
    let day = planner::local_day(now);
    let r = roadmap::roadmap(&conn, now, day).unwrap().unwrap();
    for c in &r.coverage {
        let from_stages: usize = r
            .stages
            .iter()
            .flat_map(|s| s.levels.iter())
            .filter(|l| l.level == c.base.level)
            .map(|l| l.grammar)
            .sum();
        assert!(
            from_stages <= c.base.grammar.total,
            "N{}: {from_stages} > {}",
            c.base.level,
            c.base.grammar.total
        );
    }
}

/// 30 phút mỗi ngày với người mới: số mục mới mỗi ngày vừa sức (không phải ~22). Từ C1 (nhanxet
/// 12/12) suất tính cả thời gian giới thiệu từng mục trước khi hỏi (giả định ban đầu khi chưa đo), nên
/// ít hơn công thức chỉ nhìn thời gian trả lời thẻ (15 thẻ, ~10 mục).
#[test]
fn a_new_learner_at_30_minutes_has_about_ten_new_items_a_day() {
    let conn = multi_level_setup(30, None);
    let now = noon(0);
    let day = planner::local_day(now);
    let q = roadmap::daily_quota(&conn, now, day).unwrap();
    assert_eq!(q.due_reviews, 0);
    assert_eq!(q.new_cards, 13, "{q:?}");
    assert!((6..=10).contains(&q.planned_items()), "{q:?}");
}

#[test]
fn path_has_one_chapter_per_level_with_small_nodes_and_one_current_node() {
    let conn = multi_level_setup(30, None);
    let now = noon(0);
    let day = planner::local_day(now);
    let r = roadmap::roadmap(&conn, now, day).unwrap().unwrap();
    let p = &r.path;
    assert_eq!(
        p.chapters.iter().map(|c| c.level).collect::<Vec<_>>(),
        vec![5, 4, 3]
    );
    assert_eq!(p.chapters[0].title, "Nền tảng N5");
    assert_eq!(p.chapters[1].title, "Mở rộng N4");
    assert_eq!(p.chapters[2].title, "Chinh phục N3");
    assert_eq!(p.chapters[0].index, 1);
    assert_eq!(p.current_chapter, Some(0));
    assert_eq!(p.chapters[0].status, "current");
    assert_eq!(p.chapters[1].status, "upcoming");

    let mut ids = std::collections::HashSet::new();
    let mut currents = 0;
    for c in &p.chapters {
        let learning: Vec<_> = c.nodes.iter().filter(|n| !n.star).collect();
        assert_eq!(c.node_count, learning.len());
        // Nút nhỏ: không quá NODE_MAX_ITEMS mục, nút đầu tiên khoảng một nhịp 3–5 ngày.
        for n in &learning {
            assert!(n.total > 0 && n.total <= 60, "{n:?}");
            assert_eq!(n.total, n.words + n.grammar + n.kanji);
            assert!(!n.samples.is_empty() && n.samples.len() <= 4, "{n:?}");
            assert!(ids.insert(n.id.clone()), "id trùng {}", n.id);
        }
        // Tổng mục của các nút học bằng tổng của chương (chưa có mục nào biết sẵn).
        assert_eq!(c.known, 0);
        let sum: usize = learning.iter().map(|n| n.total).sum();
        assert_eq!(sum, c.words_total + c.grammar_total + c.kanji_total);
        // Cột mốc: cứ tối đa 4 nút học có một ngôi sao; hết chương có cột mốc cuối.
        let mut run = 0;
        for n in &c.nodes {
            if n.star {
                assert!(run <= 4, "{} nút liền không có cột mốc", run);
                run = 0;
                assert!(ids.insert(n.id.clone()));
            } else {
                run += 1;
            }
        }
        let last = c.nodes.last().unwrap();
        assert!(last.star && last.chapter_end, "{last:?}");
        assert_eq!(last.id, format!("c{}-end", c.level));
        currents += c.nodes.iter().filter(|n| n.status == "current").count();
    }
    assert_eq!(currents, 1);
    let first = &p.chapters[0].nodes[0];
    assert_eq!(first.status, "current");
    assert_eq!(p.current_node.as_deref(), Some(first.id.as_str()));
    // Nút gần nhất nhỏ (30–50 mục), không phải cả trăm mục.
    assert!((24..=60).contains(&first.total), "{first:?}");
    // Mỗi chương có tổng khớp độ phủ của cấp đó (từ và mẫu).
    for c in &p.chapters {
        let cov = r.coverage.iter().find(|x| x.base.level == c.level).unwrap();
        assert_eq!(c.words_total, cov.base.words.total, "N{} từ", c.level);
        assert_eq!(c.grammar_total, cov.base.grammar.total, "N{} mẫu", c.level);
    }
    // Cột mốc của chương hiện tại do máy chủ nêu khớp nút hiện tại.
    let ms = r.milestone.as_ref().unwrap();
    assert!(ms.title.contains(&first.label), "{}", ms.title);
    assert!((3..=7).contains(&ms.days));
}

/// Học xong các mục của nút đầu thì nút đó chuyển sang «đã xong», nút kế thành nút hiện tại; không
/// khoá nút nào (nút sắp tới vẫn có mục để xem).
#[test]
fn finishing_items_moves_the_current_node_forward_and_nothing_is_locked() {
    let mut conn = multi_level_setup(30, None);
    let now = noon(0);
    let day = planner::local_day(now);
    let before = roadmap::roadmap(&conn, now, day).unwrap().unwrap();
    let first_total = before.path.chapters[0].nodes[0].total;
    // Học các bài của nhiều ngày liền.
    let mut learned = 0;
    for d in 0..6 {
        let at = noon(d);
        planner::top_up_new_words(&mut conn, at, planner::local_day(at)).unwrap();
        answer_new_cards(&mut conn, at);
        let r = roadmap::roadmap(&conn, at, planner::local_day(at))
            .unwrap()
            .unwrap();
        learned = r.path.chapters[0]
            .nodes
            .iter()
            .filter(|n| !n.star)
            .map(|n| n.done)
            .sum::<usize>();
    }
    assert!(
        learned >= first_total,
        "đã học {learned}, nút đầu {first_total}"
    );
    let at = noon(5);
    let r = roadmap::roadmap(&conn, at, planner::local_day(at))
        .unwrap()
        .unwrap();
    let nodes = &r.path.chapters[0].nodes;
    assert_eq!(nodes[0].status, "done");
    assert_eq!(nodes[0].done, nodes[0].total);
    assert_ne!(r.path.current_node.as_deref(), Some(nodes[0].id.as_str()));
    let cur = nodes
        .iter()
        .find(|n| Some(&n.id) == r.path.current_node.as_ref())
        .unwrap();
    assert_eq!(cur.status, "current");
    assert!(cur.done < cur.total);
    // Mọi nút còn lại đều có mục để xem trước (không bị khoá).
    for c in &r.path.chapters {
        for n in c.nodes.iter().filter(|n| !n.star && n.status != "done") {
            assert!(!n.samples.is_empty(), "{n:?}");
        }
    }
    // Tổng của chương không đổi khi học (mục đã học vẫn tính vào chương).
    assert_eq!(
        r.path.chapters[0].words_total,
        before.path.chapters[0].words_total
    );
}

/// Bảng «nếu học N phút»: dòng của số phút mục tiêu trùng ngày dự kiến thật; nhiều phút hơn thì không
/// muộn hơn; khoảng sớm/chậm so với ngày thi do máy chủ tính.
#[test]
fn simulator_matches_the_real_eta_and_more_minutes_never_finish_later() {
    let exam = noon(0).date_naive() + Duration::days(400);
    let conn = multi_level_setup(30, Some(exam));
    let now = noon(0);
    let day = planner::local_day(now);
    let r = roadmap::roadmap(&conn, now, day).unwrap().unwrap();
    let sim = &r.simulator;
    assert_eq!(sim.exam_date, Some(exam));
    assert_eq!(
        sim.options.iter().map(|o| o.minutes).collect::<Vec<_>>(),
        vec![15, 30, 45, 60, 90]
    );
    let cur = sim.options.iter().find(|o| o.current).unwrap();
    assert_eq!(cur.minutes, 30);
    assert_eq!(cur.date, r.eta.date);
    assert_eq!(cur.intro_done, r.eta.intro_done);
    assert_eq!(cur.per_day, (r.pace.per_day * 10.0).round() / 10.0);
    assert_eq!([cur.words, cur.grammar, cur.kanji], r.quota.rates());
    let mut prev = None;
    for o in &sim.options {
        let d = o.date.expect("ước được");
        if let Some(p) = prev {
            assert!(d <= p, "{} phút muộn hơn mức ít phút hơn", o.minutes);
        }
        prev = Some(d);
        assert_eq!(o.slack_days, Some((exam - d).num_days()));
        assert_eq!(
            o.intro_done,
            Some(d - Duration::days(roadmap::SOLID_LAG_DAYS))
        );
    }
    // Chỉ xem thử: mục tiêu không đổi.
    assert_eq!(
        goal::current_goal(&conn).unwrap().unwrap().minutes_per_day,
        30
    );
}

/// Số phút mục tiêu không nằm trong các mốc chuẩn thì vẫn có dòng riêng; không có ngày thi thì không có
/// khoảng sớm/chậm.
#[test]
fn simulator_adds_the_goal_minutes_and_has_no_slack_without_an_exam() {
    let conn = multi_level_setup(20, None);
    let now = noon(0);
    let r = roadmap::roadmap(&conn, now, planner::local_day(now))
        .unwrap()
        .unwrap();
    let minutes: Vec<i64> = r.simulator.options.iter().map(|o| o.minutes).collect();
    assert_eq!(minutes, vec![15, 20, 30, 45, 60, 90]);
    assert!(r.simulator.options.iter().all(|o| o.slack_days.is_none()));
    assert!(
        r.simulator
            .options
            .iter()
            .find(|o| o.minutes == 20)
            .unwrap()
            .current
    );
}

/// Độ phủ có chữ Hán theo cấp.
#[test]
fn coverage_includes_kanji_per_level() {
    let conn = multi_level_setup(30, None);
    let now = noon(0);
    let r = roadmap::roadmap(&conn, now, planner::local_day(now))
        .unwrap()
        .unwrap();
    let n5 = r.coverage.iter().find(|c| c.base.level == 5).unwrap();
    assert!(n5.kanji.total > 0, "{n5:?}");
    assert_eq!(n5.kanji_percent, n5.kanji.percent());
    let json = serde_json::to_value(&r.coverage[0]).unwrap();
    assert!(json["kanji"]["total"].is_number());
    assert!(
        json["words"]["total"].is_number(),
        "phần của từ giữ nguyên chỗ cũ"
    );
}

/// Gửi lại đúng mục tiêu hiện hành (bấm hai lần, làm lại khảo sát): không thêm phiên bản trùng.
#[test]
fn resubmitting_the_same_goal_keeps_one_version() {
    let conn = db::open_in_memory().unwrap();
    let g = new_goal(goal::GOAL_JLPT, Some(2), 30, &[]);
    let first = goal::add_goal(&conn, &g, "Khảo sát đầu tiên", noon(0))
        .unwrap()
        .unwrap();
    let again = goal::add_goal(
        &conn,
        &g,
        "Khảo sát đầu tiên",
        noon(0) + Duration::minutes(5),
    )
    .unwrap()
    .unwrap();
    assert_eq!(first, again);
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM learner_goal", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 1);
    // Đổi số phút thì là phiên bản mới.
    let g2 = new_goal(goal::GOAL_JLPT, Some(2), 45, &[]);
    let changed = goal::add_goal(&conn, &g2, "Có thêm thời gian", noon(1))
        .unwrap()
        .unwrap();
    assert_ne!(first, changed);
}

// ---------------------------------------------------------------------------------------------
// Unit do Lingora Coach nhóm (đợt 3b)

#[tokio::test]
async fn coach_groups_the_next_window_into_units_and_the_planner_follows_them() {
    use lingora::ai::coach_schema::UnitsInput;
    use lingora::planner::units;

    let conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 80, 100);
    let now = noon(0);
    let day = planner::local_day(now);
    set_goal(
        &conn,
        &new_goal("jlpt", Some(5), 15, &["listening"]),
        "thử",
        now,
    );
    assert!(units::maybe_enqueue(&conn, now, day).unwrap());
    assert!(
        !units::maybe_enqueue(&conn, now, day).unwrap(),
        "đang có việc chờ: không xếp thêm"
    );
    let input: String = conn
        .query_row(
            "SELECT input FROM ai_job WHERE kind = ?1",
            [schema::KIND_PATH_UNITS],
            |r| r.get(0),
        )
        .unwrap();
    let input: UnitsInput = serde_json::from_str(&input).unwrap();
    let ids: Vec<i64> = input.items.iter().map(|i| i.id).collect();
    assert!(ids.len() >= 12, "{}", ids.len());
    // Cửa sổ là đúng phần đầu hàng chờ của code.
    let g = goal::current_goal(&conn).unwrap().unwrap();
    let ctx = score::Context::load(&conn, &g).unwrap();
    let head: Vec<i64> = ctx
        .candidates(content::KIND_WORD)
        .0
        .iter()
        .take(ids.len())
        .map(|s| s.item.id)
        .collect();
    assert_eq!(head, ids);

    // Coach chia hai Unit, đảo thứ tự trong mỗi Unit.
    let half = ids.len() / 2;
    let mut first: Vec<i64> = ids[..half].to_vec();
    let mut second: Vec<i64> = ids[half..].to_vec();
    first.reverse();
    second.reverse();
    let reply = json!({"units": [
        {
            "title": "Đồ vật quanh nhà",
            "can_do": "Sếp có thể gọi tên các đồ vật quen thuộc trong nhà",
            "why": "Các từ này cùng chỉ đồ vật trong nhà nên dễ gặp lại trong một bài đọc ngắn.",
            "item_ids": second,
        },
        {
            "title": "Một ngày của sếp",
            "can_do": "Sếp có thể đọc những câu đơn giản về sinh hoạt hằng ngày",
            "why": "Các từ này dùng cùng nhau khi kể một ngày bình thường, sếp sẽ gặp lại chúng trong ngữ cảnh.",
            "item_ids": first,
        },
    ]})
    .to_string();
    let db = Arc::new(Mutex::new(conn));
    let ai_client = ScriptedAi::new(move |_| Ok(reply.clone()));
    let out = ai::run_once(&db, &ai_client, now).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Done { .. }), "{out:?}");
    let conn = db.lock().unwrap();

    // Thứ tự giữa các Unit theo code (Unit chứa mục đứng sớm đi trước), trong Unit theo Coach.
    let stored = units::stored(&conn, g.id).unwrap();
    assert_eq!(stored.len(), 2);
    assert_eq!(stored[0].title, "Một ngày của sếp");
    assert_eq!(stored[0].seq, 1);
    let ctx = score::Context::load(&conn, &g).unwrap();
    let (cands, _) = ctx.candidates(content::KIND_WORD);
    assert_eq!(
        cands[0].item.id,
        ids[half - 1],
        "bộ xếp theo thứ tự trong Unit"
    );
    assert!(cands[0]
        .detail
        .parts
        .iter()
        .any(|p| p.code == "unit" && p.label.contains("Một ngày của sếp")));
    // Đủ mục trong Unit cho vài ngày: chưa nhóm tiếp.
    assert!(!units::maybe_enqueue(&conn, now, day).unwrap());

    // Đường đi: mỗi Unit là một nút mang tên, năng lực và bốn trạng thái.
    let r = roadmap::roadmap(&conn, now, day).unwrap().unwrap();
    let nodes: Vec<_> = r
        .path
        .chapters
        .iter()
        .flat_map(|c| c.nodes.iter())
        .filter(|n| n.unit.is_some())
        .collect();
    assert_eq!(nodes.len(), 2);
    assert_eq!(nodes[0].label, "Một ngày của sếp");
    let u = nodes[0].unit.as_ref().unwrap();
    assert_eq!(u.states.total, half);
    assert_eq!(u.states.learned, 0);
    assert_eq!(u.phase, "learning");
    assert!(u.can_do.starts_with("Sếp có thể"));
    assert_eq!(nodes[0].total, half);
    // Màn Lộ trình nói rõ đã có Unit của Coach; dữ liệu còn ít nên dự báo là “Dữ liệu ban đầu”.
    assert_eq!(r.path.units_status, units::UNITS_READY);
    assert_eq!(r.confidence.level, "initial");
}

#[tokio::test]
async fn units_that_skip_an_item_are_rejected_and_the_path_stays_code_built() {
    use lingora::planner::units;

    let conn = db::open_in_memory().unwrap();
    kana_words(&conn, 5, 40, 100);
    let now = noon(0);
    let day = planner::local_day(now);
    set_goal(
        &conn,
        &new_goal("jlpt", Some(5), 15, &["listening"]),
        "thử",
        now,
    );
    assert!(units::maybe_enqueue(&conn, now, day).unwrap());
    let g = goal::current_goal(&conn).unwrap().unwrap();
    let r = roadmap::roadmap(&conn, now, day).unwrap().unwrap();
    assert_eq!(r.path.units_status, units::UNITS_ORGANIZING);
    assert_eq!(
        units::status(&conn, g.id, false).unwrap(),
        units::UNITS_ORGANIZING
    );
    let db = Arc::new(Mutex::new(conn));
    let bad = ScriptedAi::new(|_| {
        Ok(json!({"units": [{
            "title": "Một ngày của sếp",
            "can_do": "Sếp có thể đọc những câu đơn giản về sinh hoạt hằng ngày",
            "why": "Các từ này dùng cùng nhau khi kể một ngày bình thường của sếp.",
            "item_ids": [1, 2, 3, 4, 5, 6],
        }]})
        .to_string())
    });
    let out = ai::run_once(&db, &bad, now).await.unwrap().unwrap();
    assert!(matches!(out, RunOutcome::Failed { .. }), "{out:?}");
    let conn = db.lock().unwrap();
    assert!(units::stored(&conn, g.id).unwrap().is_empty());
    let r = roadmap::roadmap(&conn, now, day).unwrap().unwrap();
    // Nhóm không thành: màn Lộ trình nói sếp tiếp tục theo lộ trình cơ bản.
    assert_eq!(r.path.units_status, units::UNITS_FAILED);
    assert!(r
        .path
        .chapters
        .iter()
        .flat_map(|c| c.nodes.iter())
        .all(|n| n.unit.is_none()));
}

#[test]
fn learning_ahead_is_converted_to_study_days_at_the_current_pace() {
    assert_eq!(roadmap::ahead_of(0, 10), None);
    assert_eq!(roadmap::ahead_of(5, 0), None);
    let line = |items, per_day| roadmap::ahead_of(items, per_day).unwrap().line;
    assert_eq!(
        line(2, 10),
        "bằng chưa tới nửa ngày học (nhịp 10 mục mỗi ngày)"
    );
    assert_eq!(
        line(5, 10),
        "bằng khoảng nửa ngày học (nhịp 10 mục mỗi ngày)"
    );
    assert_eq!(
        line(10, 10),
        "bằng khoảng 1 ngày học (nhịp 10 mục mỗi ngày)"
    );
    assert_eq!(
        line(15, 10),
        "bằng khoảng 1,5 ngày học (nhịp 10 mục mỗi ngày)"
    );
    assert_eq!(
        line(21, 10),
        "bằng khoảng 2 ngày học (nhịp 10 mục mỗi ngày)"
    );
    assert!((roadmap::ahead_of(5, 10).unwrap().days - 0.5).abs() < 1e-9);
}
