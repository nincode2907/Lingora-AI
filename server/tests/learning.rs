//! Luật học của Mốc 2 (không gọi AI): bài học theo cấp, thẻ «nhìn nghĩa nhớ từ» chỉ mở khi hai thẻ
//! kia đã vững, thẻ kanji và gợi ý chữ mới (không khoá tầng), dạng bài cho từng thẻ, gói 5 phút và
//! tổng kết buổi, nâng cấp kho Mốc 1.

mod common;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use common::{seed, t0};
use lingora::content::{self, lesson, ItemSpec, KIND_WORD, LANG_JA};
use lingora::memory::{self, Answer, Grade, Skill};
use lingora::planner::{self, quick};
use lingora::{db, motivation, profile};
use rusqlite::Connection;

fn day() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()
}

fn answer(conn: &mut Connection, card: i64, grade: Grade, at: DateTime<Utc>, ms: i64) {
    let ans = Answer {
        grade,
        shown_at: at - Duration::milliseconds(ms),
        response_ms: ms,
        exercise_type: "flip".into(),
        session_id: None,
    };
    memory::answer(conn, card, &ans, at).unwrap().unwrap();
}

fn answer_in(conn: &mut Connection, card: i64, grade: Grade, at: DateTime<Utc>, session: i64) {
    let ans = Answer {
        grade,
        shown_at: at - Duration::seconds(5),
        response_ms: 5000,
        exercise_type: "flip".into(),
        session_id: Some(session),
    };
    memory::answer(conn, card, &ans, at).unwrap().unwrap();
}

/// Trả lời «Được» cho tới khi lịch giãn từ `days` ngày; trả thời điểm sau lượt cuối.
fn grow(conn: &mut Connection, card: i64, mut at: DateTime<Utc>, days: i64) -> DateTime<Utc> {
    for _ in 0..30 {
        let row = memory::get_card(conn, card).unwrap().unwrap();
        if row.state != "new" && row.scheduled_days >= days {
            return at;
        }
        at = at.max(row.due);
        answer(conn, card, Grade::Good, at, 3000);
    }
    panic!("lịch không giãn tới {days} ngày");
}

#[test]
fn lesson_by_level_picks_fresh_words_and_does_not_eat_daily_quota() {
    let mut conn = db::open_in_memory().unwrap();
    let s = seed(&conn);
    let id = planner::create_lesson(&mut conn, &planner::LessonBasis::Level(5), t0())
        .unwrap()
        .unwrap();
    let items = lesson::lesson_items(&conn, id).unwrap();
    assert_eq!(items.len(), 6, "kho mẫu có 6 từ N5");
    assert_eq!(items[0], s.gakusei, "theo thứ tự học");
    // Bài mới đã xếp việc AI cho từ và kanji (chạy ở nền).
    assert!(lingora::ai::job_for_item(&conn, "word_enrich", s.gakusei)
        .unwrap()
        .is_some());
    assert!(lingora::ai::job_for_item(&conn, "kanji_enrich", s.k_gaku)
        .unwrap()
        .is_some());
    // Hết từ thì không tạo bài rỗng.
    assert!(
        planner::create_lesson(&mut conn, &planner::LessonBasis::Level(5), t0())
            .unwrap()
            .is_none()
    );

    let out = planner::schedule_lesson(&mut conn, id, t0(), day())
        .unwrap()
        .unwrap();
    assert_eq!(out.words, 6);
    assert_eq!(out.new_cards, 12);
    assert!(out.kanji_cards > 0 && out.kanji_cards <= planner::NEW_KANJI_PER_DAY as usize);
    assert_eq!(planner::picked_on(&conn, day()).unwrap(), 0);
    let reasons = planner::reasons_for(&conn, s.gakusei).unwrap();
    assert!(
        reasons[0].contains("không tính vào giới hạn"),
        "{reasons:?}"
    );
    assert!(lesson::scheduled_at(&conn, id).unwrap().is_some());
    // Thêm lần nữa: không tạo thẻ trùng.
    let again = planner::schedule_lesson(&mut conn, id, t0(), day())
        .unwrap()
        .unwrap();
    assert_eq!(again.new_cards, 0);
}

#[test]
fn recall_card_opens_only_when_meaning_and_reading_are_both_solid() {
    let mut conn = db::open_in_memory().unwrap();
    let s = seed(&conn);
    profile::start_learning(&conn, s.gakusei, t0()).unwrap();
    let meaning = memory::ensure_card(&conn, s.gakusei, Skill::Meaning, t0()).unwrap();
    let reading = memory::ensure_card(&conn, s.gakusei, Skill::Reading, t0()).unwrap();

    let at = grow(&mut conn, meaning, t0(), memory::SOLID_DAYS);
    assert!(planner::unlock_recall_cards(&conn, at, day())
        .unwrap()
        .is_empty());
    assert!(memory::card_of(&conn, s.gakusei, Skill::Recall)
        .unwrap()
        .is_none());

    // Thẻ «đọc được» mới giãn 1–2 ngày: vẫn chưa mở.
    let at = grow(&mut conn, reading, at, 1);
    let r = memory::get_card(&conn, reading).unwrap().unwrap();
    assert!(r.scheduled_days < memory::SOLID_DAYS);
    assert!(planner::unlock_recall_cards(&conn, at, day())
        .unwrap()
        .is_empty());

    let at = grow(&mut conn, reading, at, memory::SOLID_DAYS);
    assert_eq!(
        planner::unlock_recall_cards(&conn, at, planner::local_day(at)).unwrap(),
        [s.gakusei]
    );
    let recall = memory::card_of(&conn, s.gakusei, Skill::Recall)
        .unwrap()
        .unwrap();
    assert_eq!(recall.state, "new");
    // Hẹn từ ngày mai: không chen vào buổi đang học.
    assert!(recall.due > at, "{} > {at}", recall.due);
    // Mở một lần.
    assert!(planner::unlock_recall_cards(&conn, at, day())
        .unwrap()
        .is_empty());
}

#[test]
fn kanji_cards_only_for_words_being_learned_and_practice_adds_immediately() {
    let mut conn = db::open_in_memory().unwrap();
    let s = seed(&conn);
    // Chưa học từ nào: không có thẻ kanji nào.
    assert!(planner::top_up_kanji(&conn, t0(), day())
        .unwrap()
        .is_empty());
    assert!(memory::items_with_skill(&conn, Skill::Kanji)
        .unwrap()
        .is_empty());

    profile::start_learning(&conn, s.gakusei, t0()).unwrap();
    let opened = planner::top_up_kanji(&conn, t0(), day()).unwrap();
    // 学 và 生 (生 thông dụng hơn nên trước); không có chữ ngoài từ đang học.
    assert_eq!(opened, [s.k_sei, s.k_gaku]);
    let carded = memory::items_with_skill(&conn, Skill::Kanji).unwrap();
    assert!(!carded.contains(&s.k_hayashi) && !carded.contains(&s.k_ki));

    // «Luyện tập chữ này»: vào lịch ngay, không tính vào giới hạn mỗi ngày.
    assert!(planner::practice_kanji(&conn, s.k_hayashi, t0(), day()).unwrap());
    let card = memory::card_of(&conn, s.k_hayashi, Skill::Kanji)
        .unwrap()
        .unwrap();
    assert!(card.due <= t0());
    assert!(!planner::practice_kanji(&conn, s.k_hayashi, t0(), day()).unwrap());
    let q = planner::review_queue(&mut conn, t0(), day(), 100).unwrap();
    assert!(q
        .cards
        .iter()
        .any(|c| c.item_id == s.k_hayashi && c.skill == "kanji"));
    // Thành phần không bao giờ thành thẻ.
    for c in &q.cards {
        assert_ne!(
            content::item_kind(&conn, c.item_id).unwrap().as_deref(),
            Some(content::KIND_COMPONENT)
        );
    }
}

#[test]
fn daily_kanji_limit_is_respected() {
    let mut conn = db::open_in_memory().unwrap();
    let s = seed(&conn);
    for w in [s.gakusei, s.sensei, s.watashi, s.hon, s.yasumu] {
        profile::start_learning(&conn, w, t0()).unwrap();
    }
    let opened = planner::top_up_kanji(&conn, t0(), day()).unwrap();
    assert_eq!(opened.len() as i64, planner::NEW_KANJI_PER_DAY);
    assert!(planner::top_up_kanji(&conn, t0(), day())
        .unwrap()
        .is_empty());
    let next = day().succ_opt().unwrap();
    assert!(
        !planner::top_up_kanji(&conn, t0() + Duration::days(1), next)
            .unwrap()
            .is_empty()
    );
    let _ = &mut conn;
}

#[test]
fn knowing_a_kanji_never_asks_to_relearn_its_parts() {
    let conn = db::open_in_memory().unwrap();
    let s = seed(&conn);
    // Từ N5 木: chữ 木 nằm trong phạm vi gợi ý.
    let ki = common::word(&conn, "木", "き", 5, 9, "tree");
    // Sếp luyện 休 (亻 + 木).
    planner::practice_kanji(&conn, s.k_yasumu, t0(), day()).unwrap();
    // Chưa học từ nào: không tự sinh thẻ cho 木 hay chữ nào khác.
    assert!(planner::top_up_kanji(&conn, t0(), day())
        .unwrap()
        .is_empty());
    assert_eq!(
        memory::items_with_skill(&conn, Skill::Kanji).unwrap().len(),
        1
    );
    let sugg = planner::kanji_suggestions(&conn, 20).unwrap();
    let chars: Vec<&str> = sugg.iter().map(|g| g.ch.as_str()).collect();
    assert!(
        !chars.contains(&"木"),
        "không bắt học lại thành phần: {chars:?}"
    );
    assert!(!chars.contains(&"亻"));
    assert!(!chars.contains(&"休"), "đã có thẻ");
    // 本 (木 + 一) chung 木 với 休: đứng đầu.
    let first = &sugg[0];
    assert_eq!(first.ch, "本", "{chars:?}");
    assert_eq!(first.shared, ["木"]);
    for w in sugg.windows(2) {
        assert!(
            w[0].shared.len() >= w[1].shared.len(),
            "xếp theo số thành phần chung"
        );
    }

    // Sếp học từ 木: lịch ôn cũng không tự mở thẻ cho 木 (thành phần của 休 đã biết).
    profile::start_learning(&conn, ki, t0()).unwrap();
    assert!(planner::top_up_kanji(&conn, t0(), day())
        .unwrap()
        .is_empty());
    assert!(memory::card_of(&conn, s.k_ki, Skill::Kanji)
        .unwrap()
        .is_none());
    // «Luyện tập chữ này» vẫn thêm được.
    assert!(planner::practice_kanji(&conn, s.k_ki, t0(), day()).unwrap());
}

/// Sếp bỏ chữ 休: thành phần 木 của nó không còn được xem là đã biết, nên từ 木 vẫn mở thẻ kanji.
#[test]
fn dropped_kanji_no_longer_counts_as_known_parts() {
    let conn = db::open_in_memory().unwrap();
    let s = seed(&conn);
    let ki = common::word(&conn, "木", "き", 5, 9, "tree");
    planner::practice_kanji(&conn, s.k_yasumu, t0(), day()).unwrap();
    profile::set_state(&conn, s.k_yasumu, profile::ItemState::Dropped, t0()).unwrap();
    profile::start_learning(&conn, ki, t0()).unwrap();
    let opened = planner::top_up_kanji(&conn, t0(), day()).unwrap();
    assert!(opened.contains(&s.k_ki), "{opened:?}");
}

#[test]
fn suggestions_rank_by_shared_components() {
    let conn = db::open_in_memory().unwrap();
    let s = seed(&conn);
    // Từ N5 chứa 林 và 体 để hai chữ vào phạm vi gợi ý.
    common::word(&conn, "林", "はやし", 5, 7, "grove");
    common::word(&conn, "体", "からだ", 5, 8, "body");
    planner::practice_kanji(&conn, s.k_yasumu, t0(), day()).unwrap();
    let sugg = planner::kanji_suggestions(&conn, 20).unwrap();
    let pos = |ch: &str| sugg.iter().position(|g| g.ch == ch);
    let karada = pos("体").expect("体 chung 亻");
    let hayashi = pos("林").expect("林 chung 木");
    let gaku = pos("学").expect("学 không chung thành phần");
    assert!(karada < gaku && hayashi < gaku, "{sugg:?}");
    assert_eq!(sugg[karada].shared, ["亻"]);
    assert!(sugg[karada].reason.contains("亻"));
}

/// Từ có nghĩa tiếng Việt đã lưu (giả như AI đã soạn).
fn with_vi(conn: &Connection, id: i64, meaning: &str) {
    content::set_ai_field(
        conn,
        id,
        "meanings_vi",
        &serde_json::to_string(&[meaning]).unwrap(),
        &db::ts(t0()),
    )
    .unwrap();
}

/// Thẻ kanji có câu «chọn nghĩa» do máy chấm (nhanxet 14/12/2026, mục 9.2: trục Kanji ở Tiến bộ chỉ
/// tính câu có chấm nên từng đứng mãi ở 0/20 khi thẻ kanji luôn là thẻ lật).
#[test]
fn a_kanji_card_becomes_a_checked_meaning_choice() {
    let mut conn = db::open_in_memory().unwrap();
    let s = seed(&conn);
    for (id, m) in [
        (s.k_gaku, "học"),
        (s.k_ki, "cây"),
        (s.k_hayashi, "rừng thưa"),
        (s.k_hon, "gốc; sách"),
    ] {
        with_vi(&conn, id, m);
    }
    let card = memory::ensure_card(&conn, s.k_gaku, Skill::Kanji, t0()).unwrap();
    let get = |c: &Connection| memory::get_card(c, card).unwrap().unwrap();
    // Lượt đầu vẫn là thẻ lật (giới thiệu).
    assert_eq!(
        planner::exercise_for(&conn, &get(&conn)).unwrap().kind,
        "flip"
    );
    answer(&mut conn, card, Grade::Good, t0(), 3000);
    let ex = planner::exercise_for(&conn, &get(&conn)).unwrap();
    assert_eq!(ex.kind, "choice");
    assert_eq!(ex.options.len(), planner::CHOICE_OPTIONS);
    assert_eq!(ex.options.iter().filter(|o| *o == "học").count(), 1);
    // Chữ chưa có nghĩa tiếng Việt: vẫn thẻ lật (không lấy nghĩa tiếng Anh làm đáp án).
    let other = memory::ensure_card(&conn, s.k_sei, Skill::Kanji, t0()).unwrap();
    answer(&mut conn, other, Grade::Good, t0(), 3000);
    let o = memory::get_card(&conn, other).unwrap().unwrap();
    assert_eq!(planner::exercise_for(&conn, &o).unwrap().kind, "flip");
    // Động từ nhận theo nghĩa JMdict “to …”.
    assert!(content::is_verb(&conn, s.yasumu).unwrap());
    assert!(!content::is_verb(&conn, s.hon).unwrap());
}

#[test]
fn exercise_types_follow_rules() {
    let mut conn = db::open_in_memory().unwrap();
    let s = seed(&conn);
    for (id, m) in [
        (s.gakusei, "học sinh"),
        (s.sensei, "giáo viên"),
        (s.watashi, "tôi"),
        (s.hon, "sách"),
    ] {
        with_vi(&conn, id, m);
    }
    let meaning = memory::ensure_card(&conn, s.gakusei, Skill::Meaning, t0()).unwrap();
    let reading = memory::ensure_card(&conn, s.gakusei, Skill::Reading, t0()).unwrap();
    let kana_reading = memory::ensure_card(&conn, s.aru, Skill::Reading, t0()).unwrap();
    let card = |c: &Connection, id| memory::get_card(c, id).unwrap().unwrap();

    // Lần đầu: thẻ lật.
    assert_eq!(
        planner::exercise_for(&conn, &card(&conn, meaning))
            .unwrap()
            .kind,
        "flip"
    );
    answer(&mut conn, meaning, Grade::Good, t0(), 3000);
    answer(&mut conn, reading, Grade::Good, t0(), 3000);
    answer(&mut conn, kana_reading, Grade::Good, t0(), 3000);

    let ex = planner::exercise_for(&conn, &card(&conn, meaning)).unwrap();
    assert_eq!(ex.kind, "choice");
    assert_eq!(ex.options.len(), planner::CHOICE_OPTIONS);
    assert_eq!(ex.options.iter().filter(|o| *o == "học sinh").count(), 1);
    // Cùng thẻ, cùng số lượt: cùng phương án (không ngẫu nhiên mỗi lần tải).
    assert_eq!(
        planner::exercise_for(&conn, &card(&conn, meaning)).unwrap(),
        ex
    );

    assert_eq!(
        planner::exercise_for(&conn, &card(&conn, reading))
            .unwrap()
            .kind,
        "kana_input"
    );
    // Từ chỉ có kana: «đọc được» vẫn là thẻ lật (đọc to).
    assert_eq!(
        planner::exercise_for(&conn, &card(&conn, kana_reading))
            .unwrap()
            .kind,
        "flip"
    );

    // Không đủ phương án nhiễu (chỉ 1 từ khác có nghĩa tiếng Việt): thẻ lật.
    let mut conn2 = db::open_in_memory().unwrap();
    let s2 = seed(&conn2);
    with_vi(&conn2, s2.gakusei, "học sinh");
    with_vi(&conn2, s2.sensei, "giáo viên");
    let m2 = memory::ensure_card(&conn2, s2.gakusei, Skill::Meaning, t0()).unwrap();
    answer(&mut conn2, m2, Grade::Good, t0(), 3000);
    assert_eq!(
        planner::exercise_for(&conn2, &card(&conn2, m2))
            .unwrap()
            .kind,
        "flip"
    );
}

#[test]
fn quick_pack_size_follows_real_response_times() {
    let mut conn = db::open_in_memory().unwrap();
    let s = seed(&conn);
    for w in [s.gakusei, s.sensei, s.watashi, s.hon, s.yasumu, s.aru] {
        profile::start_learning(&conn, w, t0()).unwrap();
        for sk in planner::WORD_SKILLS {
            memory::ensure_card(&conn, w, sk, t0()).unwrap();
        }
    }
    let pack = quick::build_pack(&mut conn, t0(), day()).unwrap();
    assert_eq!(pack.target, 25, "chưa có dữ liệu: 12 giây một câu");

    // Sếp trả lời chậm (40 giây một câu): gói nhỏ lại.
    let cards: Vec<i64> = memory::due_cards(&conn, t0())
        .unwrap()
        .iter()
        .map(|c| c.id)
        .collect();
    for (i, c) in cards.iter().enumerate() {
        answer(
            &mut conn,
            *c,
            Grade::Good,
            t0() + Duration::seconds(i as i64),
            40_000,
        );
    }
    let later = t0() + Duration::days(30);
    let pack = quick::build_pack(&mut conn, later, day()).unwrap();
    assert_eq!(pack.target, 8);
    assert_eq!(pack.ms_per_card, 40_000);
}

/// Thẻ đến hạn vào trước; còn chỗ thì thêm nhiều mục mới (từ bài đã soạn trước); hết mục mới thì
/// ôn sớm thẻ đã học chưa đến hạn (ticket #54: gói phải đủ dài đúng 5 phút).
#[test]
fn quick_pack_takes_due_cards_then_new_items_then_early_reviews() {
    let mut conn = db::open_in_memory().unwrap();
    let s = seed(&conn);
    // Bài đã soạn nhưng chưa thêm vào lịch: nguồn mục mới.
    let lesson_id = planner::create_lesson(&mut conn, &planner::LessonBasis::Level(5), t0())
        .unwrap()
        .unwrap();
    let lesson_items = lesson::lesson_items(&conn, lesson_id).unwrap();
    let first = lesson_items[0];
    // Hai từ đang học, đã ôn vài lượt.
    let mut learned = Vec::new();
    for w in [s.sensei, s.hon] {
        profile::start_learning(&conn, w, t0()).unwrap();
        for sk in planner::WORD_SKILLS {
            let c = memory::ensure_card(&conn, w, sk, t0()).unwrap();
            answer(&mut conn, c, Grade::Good, t0(), 4000);
            learned.push(c);
        }
    }
    let at = t0() + Duration::minutes(20);
    let due_ids: Vec<i64> = memory::due_cards(&conn, at)
        .unwrap()
        .iter()
        .map(|c| c.id)
        .collect();
    let pack = quick::build_pack(&mut conn, at, day()).unwrap();
    assert_eq!(pack.new_item, Some(first));
    let ids: Vec<i64> = pack.cards.iter().map(|c| c.id).collect();
    for d in &due_ids {
        assert!(ids.contains(d), "thẻ đến hạn phải vào gói");
    }
    // Nhiều mục mới (không còn giới hạn 1 mục), trong suất từ mới của ngày.
    let quota = planner::roadmap::daily_quota(&conn, at, day()).unwrap();
    let new_in_pack: std::collections::HashSet<i64> = pack
        .cards
        .iter()
        .filter(|c| c.state == "new")
        .map(|c| c.item_id)
        .collect();
    assert!(new_in_pack.len() > 1, "{new_in_pack:?}");
    assert!(
        pack.new_items.len() as i64 <= quota.words,
        "{:?}",
        pack.new_items
    );
    assert_eq!(
        new_in_pack,
        pack.new_items.iter().copied().collect(),
        "new_items khớp các mục mới trong gói"
    );
    // Từ của bài không tính vào giới hạn ngày; chỉ từ lấy theo thứ tự học mới tính.
    let from_order = pack
        .new_items
        .iter()
        .filter(|i| !lesson_items.contains(i))
        .count() as i64;
    assert_eq!(planner::picked_on(&conn, day()).unwrap(), from_order);
    // Hết mục mới (kho thử chỉ có 6 từ) thì thẻ đã học chưa đến hạn vào gói dưới dạng «ôn sớm».
    for c in &learned {
        let card = memory::get_card(&conn, *c).unwrap().unwrap();
        if card.due > at {
            assert!(
                pack.early.contains(c),
                "thẻ chưa đến hạn {c} phải là ôn sớm"
            );
        } else {
            assert!(!pack.early.contains(c), "thẻ đến hạn {c} không phải ôn sớm");
        }
    }
    for e in &pack.early {
        assert!(ids.contains(e));
    }
}

/// Ít thẻ đến hạn mà ngày còn suất từ mới: gói lấy nhiều mục mới theo thứ tự học, đủ ít nhất
/// [`quick::MIN_CARDS`] câu (không còn gói 2–3 câu như ticket #54).
#[test]
fn quick_pack_with_few_due_cards_fills_with_new_items_from_daily_quota() {
    let mut conn = db::open_in_memory().unwrap();
    let mut words = Vec::new();
    for i in 0..12 {
        words.push(common::word(
            &conn,
            &format!("語{i}"),
            &format!("ご{i}"),
            5,
            i + 1,
            "word",
        ));
    }
    // Một từ đã học, thẻ của nó đến hạn.
    profile::start_learning(&conn, words[0], t0()).unwrap();
    let c = memory::ensure_card(&conn, words[0], Skill::Meaning, t0()).unwrap();
    answer(&mut conn, c, Grade::Good, t0(), 3000);
    let at = t0() + Duration::days(30);
    let pack = quick::build_pack(&mut conn, at, day()).unwrap();
    assert!(
        pack.cards.len() >= quick::MIN_CARDS,
        "gói có {} câu",
        pack.cards.len()
    );
    assert!(pack.new_items.len() >= 2, "{:?}", pack.new_items);
    let quota = planner::roadmap::daily_quota(&conn, at, day()).unwrap();
    assert!(pack.new_items.len() as i64 <= quota.words);
    assert_eq!(
        planner::picked_on(&conn, day()).unwrap(),
        pack.new_items.len() as i64,
        "mục mới theo thứ tự học tính vào suất của ngày"
    );
    assert!(
        pack.early.is_empty(),
        "không có thẻ đã học nào chưa đến hạn"
    );
}

/// Luồng thật: Hôm nay xếp đủ suất từ mới của ngày rồi mới bấm Quick. Thẻ mới của các từ đã xếp
/// phải vào gói (không bị suất còn lại của ngày, lúc này bằng 0, lọc mất), gói đủ ít nhất
/// [`quick::MIN_CARDS`] câu; không xếp thêm từ ngoài suất.
#[test]
fn quick_pack_after_today_screen_takes_new_cards_already_scheduled_today() {
    let mut conn = db::open_in_memory().unwrap();
    common::kana_words(&conn, 5, 30, 100);
    let now = common::noon(0);
    let today = planner::local_day(now);
    let g = lingora::profile::goal::NewGoal {
        kind: lingora::profile::goal::GOAL_JLPT.into(),
        target_level: Some(5),
        self_level: None,
        exam_date: None,
        minutes_per_day: 20,
        skipped_skills: Vec::new(),
    };
    planner::roadmap::change_goal(&conn, &g, "Thi N5", now, today)
        .unwrap()
        .unwrap();
    planner::roadmap::finalize(&conn, now, today)
        .unwrap()
        .unwrap();
    planner::today::today(&mut conn, now, today).unwrap();
    let quota = planner::roadmap::daily_quota(&conn, now, today).unwrap();
    let picked = planner::picked_on(&conn, today).unwrap();
    assert!(picked >= 2, "Hôm nay phải xếp từ mới trước: {picked}");
    assert_eq!(picked, quota.words, "Hôm nay đã dùng hết suất từ mới");
    let pack = quick::build_pack(&mut conn, now, today).unwrap();
    assert!(
        pack.cards.len() >= quick::MIN_CARDS,
        "gói có {} câu",
        pack.cards.len()
    );
    assert!(pack.new_items.len() >= 2, "{:?}", pack.new_items);
    assert_eq!(
        planner::picked_on(&conn, today).unwrap(),
        picked,
        "Quick không xếp thêm từ ngoài suất"
    );
}

/// Hôm nay đã dùng hết suất từ mới, gói còn chỗ và còn bài từ vựng soạn sẵn chưa thêm vào lịch:
/// Quick không tự xếp từ của bài (review 87#2).
#[test]
fn quick_pack_after_today_screen_skips_prepared_lesson_words_when_quota_is_used() {
    let mut conn = db::open_in_memory().unwrap();
    common::kana_words(&conn, 5, 30, 100);
    let now = common::noon(0);
    let today = planner::local_day(now);
    let g = lingora::profile::goal::NewGoal {
        kind: lingora::profile::goal::GOAL_JLPT.into(),
        target_level: Some(5),
        self_level: None,
        exam_date: None,
        minutes_per_day: 20,
        skipped_skills: Vec::new(),
    };
    planner::roadmap::change_goal(&conn, &g, "Thi N5", now, today)
        .unwrap()
        .unwrap();
    planner::roadmap::finalize(&conn, now, today)
        .unwrap()
        .unwrap();
    planner::today::today(&mut conn, now, today).unwrap();
    let quota = planner::roadmap::daily_quota(&conn, now, today).unwrap();
    assert_eq!(planner::picked_on(&conn, today).unwrap(), quota.words);
    let lesson_id = planner::create_lesson(&mut conn, &planner::LessonBasis::Level(5), now)
        .unwrap()
        .unwrap();
    let lesson_items = lesson::lesson_items(&conn, lesson_id).unwrap();
    assert!(!lesson_items.is_empty());
    let pack = quick::build_pack(&mut conn, now, today).unwrap();
    assert!(
        pack.cards.len() < pack.target,
        "gói phải còn chỗ thì ca này mới có nghĩa: {} / {}",
        pack.cards.len(),
        pack.target
    );
    for i in &pack.new_items {
        assert!(
            !lesson_items.contains(i),
            "Quick tự xếp từ {i} của bài soạn sẵn"
        );
    }
    let quick_picks = planner::picks_on(&conn, today)
        .unwrap()
        .into_iter()
        .filter(|p| p.kind == planner::PICK_QUICK)
        .count();
    assert_eq!(quick_picks, 0, "Quick không ghi lượt chọn từ mới nào");
}

/// Hết suất mục mới (mọi từ đã học) và không thẻ nào đến hạn: ôn sớm thẻ đã học, độ nhớ thấp nhất
/// trước, đủ ít nhất [`quick::MIN_CARDS`] câu.
#[test]
fn quick_pack_without_due_or_new_items_reviews_early_weakest_first() {
    let mut conn = db::open_in_memory().unwrap();
    let mut cards = Vec::new();
    let mut last = t0();
    for i in 0..12 {
        let w = common::word(
            &conn,
            &format!("語{i}"),
            &format!("ご{i}"),
            5,
            i + 1,
            "word",
        );
        profile::start_learning(&conn, w, t0()).unwrap();
        let c = memory::ensure_card(&conn, w, Skill::Meaning, t0()).unwrap();
        // Cùng lịch giãn tới 30 ngày, lệch nhau từng giờ: thẻ ôn sớm hơn có độ nhớ thấp hơn lúc này.
        last = last.max(grow(&mut conn, c, t0() + Duration::hours(i), 30));
        cards.push(c);
    }
    // Ngay sau lượt ôn cuối: chưa thẻ nào đến hạn.
    let now = last + Duration::hours(1);
    assert!(memory::due_cards(&conn, now).unwrap().is_empty());
    let pack = quick::build_pack(&mut conn, now, day()).unwrap();
    assert!(pack.new_items.is_empty());
    assert!(
        pack.cards.len() >= quick::MIN_CARDS,
        "gói có {} câu",
        pack.cards.len()
    );
    assert_eq!(pack.early.len(), pack.cards.len(), "mọi câu đều là ôn sớm");
    let r: Vec<f64> = pack
        .early
        .iter()
        .map(|id| {
            memory::get_card(&conn, *id)
                .unwrap()
                .unwrap()
                .retrievability(now)
                .unwrap()
        })
        .collect();
    let mut sorted = r.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(r, sorted, "độ nhớ thấp nhất trước");
}

/// Lấp chỗ trống theo mục đích (nhanxet 14/12/2026): kỹ năng còn lỗ hổng chưa khắc phục vào trước
/// với nhãn «Củng cố», phần còn lại mới là «ôn sớm». Lượt đúng ngay sau lần sai chưa phải nhớ lâu.
#[test]
fn quick_fill_consolidates_open_gaps_before_early_reviews() {
    let mut conn = db::open_in_memory().unwrap();
    let mut cards = Vec::new();
    let mut last = t0();
    for i in 0..12 {
        let w = common::word(
            &conn,
            &format!("語{i}"),
            &format!("ご{i}"),
            5,
            i + 1,
            "word",
        );
        profile::start_learning(&conn, w, t0()).unwrap();
        let c = memory::ensure_card(&conn, w, Skill::Meaning, t0()).unwrap();
        last = last.max(grow(&mut conn, c, t0() + Duration::hours(i), 30));
        cards.push(c);
    }
    // Một thẻ vừa sai rồi đúng lại ngay sau đó: lỗ hổng còn mở (chưa qua khoảng nghỉ).
    let weak = cards[7];
    let at = last + Duration::hours(1);
    answer(&mut conn, weak, Grade::Again, at, 4000);
    let after = grow(&mut conn, weak, at + Duration::minutes(10), 1);
    // Vừa trả lời xong thì chưa hỏi lại: hỏi ngay chỉ là nhớ đáp án vừa thấy.
    let pack = quick::build_pack(&mut conn, after + Duration::minutes(1), day()).unwrap();
    assert!(pack.cards.iter().all(|c| c.id != weak));
    let now = after + Duration::minutes(90);
    assert!(memory::due_cards(&conn, now).unwrap().is_empty());
    let pack = quick::build_pack(&mut conn, now, day()).unwrap();
    assert_eq!(pack.fill.get(&weak), Some(&quick::Fill::Weak));
    assert!(
        !pack.early.contains(&weak),
        "thẻ củng cố không gắn nhãn ôn sớm"
    );
    for c in &pack.cards {
        if c.id != weak {
            assert_eq!(pack.fill.get(&c.id), Some(&quick::Fill::Early));
        }
    }
    assert_eq!(pack.early.len(), pack.cards.len() - 1);
    // Cả gói là củng cố và ôn sớm: nói rõ buổi này không làm lộ trình ngắn lại; buổi kế tiếp cũng vậy.
    assert!(pack
        .fill_note
        .as_deref()
        .unwrap()
        .contains("không làm lộ trình ngắn lại"));
    let next = quick::preview(&conn, now, day()).unwrap();
    assert_eq!((next.kind, next.due, next.new_items), ("fill", 0, 0));
    assert!(
        next.line.starts_with("Đã xong thẻ đến hạn"),
        "{}",
        next.line
    );
    assert!(next.line.contains("buổi tiếp theo"), "{}", next.line);
    assert!(
        !next.can_learn_ahead,
        "chưa có lộ trình thì không mời học trước"
    );
    // Có thẻ đến hạn: buổi kế tiếp là ôn, gói không có câu củng cố chung.
    let later = now + Duration::days(60);
    let next = quick::preview(&conn, later, day()).unwrap();
    assert_eq!(next.kind, "review");
    assert_eq!(next.due, 12);
    assert_eq!(next.line, "Buổi tiếp theo: ôn 12 thẻ đến hạn.");
}

/// Kho gần trống: gói ngắn hơn cỡ ước và có lý do.
#[test]
fn quick_pack_short_when_nothing_left_has_reason() {
    let mut conn = db::open_in_memory().unwrap();
    let w = common::word(&conn, "語", "ご", 5, 1, "word");
    profile::start_learning(&conn, w, t0()).unwrap();
    let c = memory::ensure_card(&conn, w, Skill::Meaning, t0()).unwrap();
    answer(&mut conn, c, Grade::Good, t0(), 3000);
    let pack = quick::build_pack(&mut conn, t0() + Duration::minutes(1), day()).unwrap();
    assert!(pack.cards.len() < pack.target);
    assert!(!pack.cards.is_empty());
    let reason = pack.short_reason.expect("gói ngắn phải có lý do");
    assert!(
        reason.contains(&format!("{} câu", pack.cards.len())),
        "{reason}"
    );
}

/// Thẻ «nhìn nghĩa nhớ từ» vừa mở của từ đã học vẫn vào gói (không chiếm suất mục mới), và tổng kết
/// buổi không đếm từ đó là mục mới.
#[test]
fn quick_pack_keeps_unlocked_recall_cards_without_using_the_new_item_slot() {
    let mut conn = db::open_in_memory().unwrap();
    let s = seed(&conn);
    let mut at = t0();
    for w in [s.gakusei, s.sensei] {
        profile::start_learning(&conn, w, t0()).unwrap();
        for sk in planner::WORD_SKILLS {
            let c = memory::ensure_card(&conn, w, sk, t0()).unwrap();
            at = grow(&mut conn, c, at, memory::SOLID_DAYS);
        }
    }
    // Mở hôm nay thì hẹn từ ngày mai: buổi hôm nay không có, buổi ngày mai có.
    let opened = planner::unlock_recall_cards(&conn, at, planner::local_day(at)).unwrap();
    assert_eq!(opened.len(), 2);
    let at = at + chrono::Duration::days(1);
    let pack = quick::build_pack(&mut conn, at, day()).unwrap();
    let recall: Vec<i64> = [s.gakusei, s.sensei]
        .iter()
        .map(|w| {
            memory::card_of(&conn, *w, Skill::Recall)
                .unwrap()
                .expect("thẻ recall đã mở")
                .id
        })
        .collect();
    let ids: Vec<i64> = pack.cards.iter().map(|c| c.id).collect();
    for r in &recall {
        assert!(ids.contains(r), "thẻ recall đến hạn phải vào gói: {ids:?}");
    }
    assert!(
        pack.new_item
            .is_none_or(|i| i != s.gakusei && i != s.sensei),
        "từ đã học không phải mục mới: {:?}",
        pack.new_item
    );

    let sid = motivation::start_session(&conn, 10, &recall, at, day()).unwrap();
    answer_in(&mut conn, recall[0], Grade::Good, at, sid);
    let sum = motivation::summary(&conn, sid).unwrap().unwrap();
    assert_eq!(sum.cards_reviewed, 1);
    assert_eq!(sum.new_items, 0, "từ đã ôn từ trước không phải mục mới");
}

/// Bài vừa thêm vào lịch: thẻ mới của nhiều từ cùng đến hạn; gói lấy nhiều mục mới, không quá suất
/// từ mới còn lại của ngày.
#[test]
fn quick_pack_after_scheduling_a_lesson_takes_new_items_within_quota() {
    let mut conn = db::open_in_memory().unwrap();
    seed(&conn);
    let lesson_id = planner::create_lesson(&mut conn, &planner::LessonBasis::Level(5), t0())
        .unwrap()
        .unwrap();
    planner::schedule_lesson(&mut conn, lesson_id, t0(), day())
        .unwrap()
        .unwrap();
    // Mục mới đã có thẻ đến hạn (từ của bài và chữ Hán của các từ đó).
    let due_new: std::collections::HashSet<i64> = memory::due_cards(&conn, t0())
        .unwrap()
        .iter()
        .filter(|c| c.state == "new")
        .map(|c| c.item_id)
        .collect();
    let pack = quick::build_pack(&mut conn, t0(), day()).unwrap();
    let new_items: std::collections::HashSet<i64> = pack
        .cards
        .iter()
        .filter(|c| c.state == "new")
        .map(|c| c.item_id)
        .collect();
    assert!(new_items.len() > 1, "{new_items:?}");
    // Mục đã xếp vào lịch không bị suất của ngày lọc lại: gói lấy tới khi đủ cỡ.
    assert!(
        new_items.is_superset(&due_new) || pack.cards.len() >= pack.target,
        "{new_items:?} / {due_new:?}"
    );
    assert_eq!(pack.new_item, pack.new_items.first().copied());
    assert_eq!(new_items, pack.new_items.iter().copied().collect());
}

#[test]
fn quick_pack_starts_easy_and_ends_light() {
    let mut conn = db::open_in_memory().unwrap();
    // 16 từ, mỗi từ một thẻ, độ nhớ khác nhau: ôn lần cuối cách nhau từ 1 tới 16 ngày.
    let mut cards = Vec::new();
    for i in 0..16 {
        let w = common::word(&conn, &format!("語{i}"), &format!("ご{i}"), 5, i, "word");
        let c = memory::ensure_card(&conn, w, Skill::Meaning, t0()).unwrap();
        cards.push((w, c));
    }
    let base = t0() - Duration::days(60);
    for (i, (w, c)) in cards.iter().enumerate() {
        profile::start_learning(&conn, *w, base).unwrap();
        let mut at = base;
        // Mỗi thẻ ôn số lượt khác nhau nên độ ổn định khác nhau.
        for _ in 0..(1 + i % 4) {
            answer(&mut conn, *c, Grade::Good, at, 3000);
            at = memory::get_card(&conn, *c).unwrap().unwrap().due;
        }
    }
    let now = t0() + Duration::days(40);
    let pack = quick::build_pack(&mut conn, now, day()).unwrap();
    assert!(pack.cards.len() >= 8);
    let r: Vec<f64> = pack
        .cards
        .iter()
        .map(|c| c.retrievability(now).unwrap_or(0.0))
        .collect();
    let mut sorted = r.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = sorted.len();
    let median = if n % 2 == 1 {
        sorted[n / 2]
    } else {
        (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0
    };
    assert!(r[0] >= median, "câu đầu dễ: {r:?}");
    assert!(r[n - 1] >= median, "câu cuối nhẹ: {r:?}");
    assert_eq!(r[0], sorted[n - 1], "mở đầu bằng câu dễ nhất");
    let middle_min = r[1..n - 1].iter().cloned().fold(f64::MAX, f64::min);
    assert_eq!(middle_min, sorted[0], "câu khó nhất nằm giữa");
}

#[test]
fn session_summary_counts_by_session_id() {
    let mut conn = db::open_in_memory().unwrap();
    let s = seed(&conn);
    let first = profile::start_learning(&conn, s.gakusei, t0());
    first.unwrap();
    let a = memory::ensure_card(&conn, s.gakusei, Skill::Meaning, t0()).unwrap();
    let b = memory::ensure_card(&conn, s.gakusei, Skill::Reading, t0()).unwrap();
    let c = memory::ensure_card(&conn, s.sensei, Skill::Meaning, t0()).unwrap();
    // Một lượt ngoài buổi: không tính.
    answer(&mut conn, c, Grade::Good, t0(), 9000);

    let sid = motivation::start_session(&conn, 10, &[a, b], t0(), day()).unwrap();
    answer_in(&mut conn, a, Grade::Good, t0() + Duration::seconds(10), sid);
    answer_in(
        &mut conn,
        b,
        Grade::Again,
        t0() + Duration::seconds(20),
        sid,
    );
    answer_in(&mut conn, b, Grade::Good, t0() + Duration::minutes(2), sid);
    let sum = motivation::finish_session(&conn, sid, motivation::Outcome::More, t0())
        .unwrap()
        .unwrap();
    assert_eq!(sum.planned, 2);
    assert_eq!(sum.cards_reviewed, 2);
    assert_eq!(sum.answers, 3);
    assert_eq!(sum.good_answers, 2);
    assert_eq!(sum.new_items, 1, "学生 lần đầu ôn trong buổi");
    assert_eq!(sum.seconds, 15);
    assert_eq!(sum.minutes, 1);
    assert_eq!(sum.outcome.as_deref(), Some("more"));
    // Kết thúc lần nữa không đổi lựa chọn đầu.
    let again = motivation::finish_session(&conn, sid, motivation::Outcome::Done, t0())
        .unwrap()
        .unwrap();
    assert_eq!(again.outcome.as_deref(), Some("more"));
}

/// Kho Mốc 1 (migration 1–2) có dữ liệu học: nâng lên bản mới thì mục, trường, liên kết, thẻ, nhật
/// ký và trạng thái giữ nguyên; khoá ngoại không lỗi; thêm được loại mục mới.
#[test]
fn upgrading_a_milestone_1_store_keeps_everything() {
    let mut conn = db::open_in_memory_unmigrated().unwrap();
    db::migrate_to(&mut conn, 2).unwrap();
    let s = seed(&conn);
    profile::start_learning(&conn, s.gakusei, t0()).unwrap();
    let card = memory::ensure_card(&conn, s.gakusei, Skill::Meaning, t0()).unwrap();
    // Nhật ký ghi bằng SQL của Mốc 1 (chưa có cột session_id).
    conn.execute(
        "INSERT INTO review_log (card_id, rating, exercise_type, shown_at, answered_at, response_ms,
             state_before, due_before, due_after, stability_after, difficulty_after,
             scheduled_days_after)
         VALUES (?1, 3, 'flip', ?2, ?2, 3000, 'new', ?2, ?2, 1.0, 5.0, 0)",
        rusqlite::params![card, db::ts(t0())],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO plan_pick (item_id, reason, picked_at, local_day) VALUES (?1, 'x', ?2, '2026-12-01')",
        rusqlite::params![s.gakusei, db::ts(t0())],
    )
    .unwrap();
    content::set_manual_field(
        &conn,
        s.gakusei,
        "meanings_vi",
        r#"["học sinh"]"#,
        &db::ts(t0()),
    )
    .unwrap();

    let snapshot = |c: &Connection| -> Vec<i64> {
        [
            "SELECT COUNT(*) FROM knowledge_item",
            "SELECT COUNT(*) FROM item_field",
            "SELECT COUNT(*) FROM link",
            "SELECT COUNT(*) FROM item_state",
            "SELECT COUNT(*) FROM review_card",
            "SELECT COUNT(*) FROM review_log",
            "SELECT COUNT(*) FROM plan_pick",
            "SELECT MAX(id) FROM knowledge_item",
        ]
        .iter()
        .map(|q| c.query_row(q, [], |r| r.get(0)).unwrap())
        .collect()
    };
    let before = snapshot(&conn);
    let card_before = memory::get_card(&conn, card).unwrap().unwrap();

    db::migrate(&mut conn).unwrap();

    assert_eq!(snapshot(&conn), before);
    assert_eq!(memory::get_card(&conn, card).unwrap().unwrap(), card_before);
    let fk_errors: i64 = {
        let mut stmt = conn.prepare("PRAGMA foreign_key_check").unwrap();
        let mut rows = stmt.query([]).unwrap();
        let mut n = 0;
        while rows.next().unwrap().is_some() {
            n += 1;
        }
        n
    };
    assert_eq!(fk_errors, 0);
    let fk_on: i64 = conn
        .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
        .unwrap();
    assert_eq!(fk_on, 1, "khoá ngoại bật lại sau migration");
    // Lần chọn cũ là «hằng ngày»; nhật ký cũ không thuộc buổi nào; trigger chỉ thêm vẫn còn.
    assert_eq!(planner::picked_on(&conn, day()).unwrap(), 1);
    assert!(conn.execute("DELETE FROM review_log", []).is_err());
    let w = content::word_view(&conn, s.gakusei).unwrap().unwrap();
    assert_eq!(w.meanings_vi.unwrap().origin, "manual");
    // Loại mục mới dùng được.
    content::upsert_item(
        &conn,
        &ItemSpec {
            lang: LANG_JA,
            kind: content::KIND_SENTENCE,
            key: "私は学生です。",
            jlpt_level: None,
            is_common: false,
            sort_rank: None,
            source_ref: None,
        },
        &db::ts(t0()),
    )
    .unwrap();
    assert!(content::item_id(&conn, LANG_JA, KIND_WORD, "学生|がくせい")
        .unwrap()
        .is_some());
}

/// Thẻ kỹ năng mở thêm của từ đã học từ hôm trước là ôn, không phải «từ mới» (16/12/2026: Hôm nay ghi
/// 10 từ mới trong khi chỉ có 6). Từ học lần đầu hôm nay thì vẫn là mới cả khi còn thẻ kỹ năng thứ hai.
#[test]
fn a_new_skill_card_of_a_learned_word_is_not_counted_as_a_new_word() {
    let mut conn = db::open_in_memory().unwrap();
    let s = seed(&conn);
    profile::start_learning(&conn, s.gakusei, t0()).unwrap();
    let c = memory::ensure_card(&conn, s.gakusei, Skill::Meaning, t0()).unwrap();
    answer(&mut conn, c, Grade::Easy, t0(), 3000);
    let now = t0() + Duration::days(1);
    let today = planner::local_day(now);
    let recall = memory::ensure_card(&conn, s.gakusei, Skill::Recall, now).unwrap();
    for sk in planner::WORD_SKILLS {
        memory::ensure_card(&conn, s.sensei, sk, now).unwrap();
    }
    profile::start_learning(&conn, s.sensei, now).unwrap();
    let p = planner::today::plan_counts(&conn, now, today).unwrap();
    assert_eq!((p.new_items.words, p.new_cards_left), (1, 2));
    assert_eq!(p.review_left, 1, "thẻ nhớ lại nằm trong khối ôn");
    let sum = planner::summary(&conn, now, today).unwrap();
    assert_eq!(sum.due_review, 1, "số trên tab Ôn tập cùng cách đếm");
    let t = planner::today::today(&mut conn, now, today).unwrap();
    assert_eq!(t.new_items.words, 1);
    let block = |key: &str| t.blocks.iter().find(|b| b.key == key).unwrap().total;
    assert_eq!((block("review"), block("new")), (1, 2));
    // Học một thẻ của từ mới: vẫn đếm là mục mới của hôm nay.
    let first = memory::card_of(&conn, s.sensei, Skill::Meaning)
        .unwrap()
        .unwrap();
    answer(&mut conn, first.id, Grade::Good, now, 3000);
    answer(&mut conn, recall, Grade::Good, now, 3000);
    let t = planner::today::today(&mut conn, now + Duration::minutes(1), today).unwrap();
    assert_eq!(t.new_items.words, 1);
    let p = planner::today::plan_counts(&conn, now + Duration::minutes(1), today).unwrap();
    assert_eq!(
        p.new_cards_done, 1,
        "thẻ nhớ lại không tính là thẻ mới đã học"
    );
}

/// Thẻ hẹn chiều nay: buổi sáng đã nằm trong hàng ôn, gói Quick, kế hoạch hôm nay và số của Coach,
/// không bị coi là «ôn sớm»; ôn xong thì phần ôn của ngày hết hẳn.
#[test]
fn cards_due_later_today_count_everywhere_from_the_morning() {
    let mut conn = db::open_in_memory().unwrap();
    let s = seed(&conn);
    let today = planner::local_day(t0()) + Duration::days(5);
    let start = planner::day_start_utc(today);
    let morning = start + Duration::hours(7);
    let mut cards = Vec::new();
    for w in [s.gakusei, s.sensei, s.hon] {
        profile::start_learning(&conn, w, t0()).unwrap();
        let c = memory::ensure_card(&conn, w, Skill::Meaning, t0()).unwrap();
        conn.execute(
            "UPDATE review_card SET state = 'review', stability = 3, difficulty = 5, reps = 2,
                 scheduled_days = 3, due = ?2, last_review = ?3 WHERE id = ?1",
            rusqlite::params![
                c,
                db::ts(start + Duration::hours(15)),
                db::ts(start + Duration::hours(15) - Duration::days(3))
            ],
        )
        .unwrap();
        cards.push(c);
    }
    let plan = planner::today::plan_counts(&conn, morning, today).unwrap();
    assert_eq!(plan.review_left, 3);
    assert!(lingora::coach::evidence::due_now(&conn, morning).unwrap() >= 3);
    let pack = quick::build_pack(&mut conn, morning, today).unwrap();
    for c in &cards {
        assert!(pack.cards.iter().any(|x| x.id == *c));
        assert!(!pack.early.contains(c) && !pack.fill.contains_key(c));
    }
    let queue = planner::review_queue(&mut conn, morning, today, 100).unwrap();
    assert!(cards.iter().all(|c| queue.cards.iter().any(|x| x.id == *c)));
    for c in cards {
        answer(&mut conn, c, Grade::Good, morning, 4000);
    }
    for at in [morning, start + Duration::hours(16)] {
        let plan = planner::today::plan_counts(&conn, at, today).unwrap();
        assert_eq!(plan.review_left, 0, "ôn một lần là xong cả ngày");
    }
}
