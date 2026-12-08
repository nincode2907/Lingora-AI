//! Nạp dữ liệu mẫu (tests/fixtures/sources, viết tay theo khuôn jmdict-simplified, Unihan và
//! danh sách JLPT) rồi kiểm liên kết, nạp lại, độ phủ và bộ xếp lộ trình.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use lingora::content::import::{
    import_all, needs_import, stamp, stored_importer_revision, ImportFailed, ImportReport,
    SourcePaths, IMPORTER_REVISION, META_IMPORTER, META_LAST_FAILURE, META_VERSION,
};
use lingora::content::{
    self, coverage, KIND_COMPONENT, KIND_KANJI, KIND_WORD, LANG_JA, LINK_COMPONENT,
    LINK_KANJI_IN_WORD,
};
use lingora::memory::{self, Answer, Grade, Skill};
use lingora::{db, planner, profile};
use rusqlite::Connection;

fn fixtures() -> SourcePaths {
    SourcePaths::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/sources"
    ))
}

fn t0() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 1, 2, 0, 0).unwrap()
}

fn imported() -> (Connection, ImportReport) {
    let mut conn = db::open_in_memory().unwrap();
    let rep = import_all(&mut conn, &fixtures(), t0()).unwrap();
    assert!(rep.errors.is_empty(), "lỗi nạp: {:?}", rep.errors);
    // VERSIONS.txt mẫu có dấu SHA-256 của cả 9 tệp mẫu và đều khớp.
    assert_eq!(rep.fingerprints_checked, 9);
    (conn, rep)
}

fn id(conn: &Connection, kind: &str, key: &str) -> i64 {
    content::item_id(conn, LANG_JA, kind, key)
        .unwrap()
        .unwrap_or_else(|| panic!("không có {kind} {key}"))
}

fn table_count(conn: &Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// Bản sao thư mục dữ liệu mẫu trong thư mục tạm riêng của test, để sửa hỏng hoặc đổi phiên bản.
fn fixture_copy(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "lingora-test-{name}-{}-{}",
        std::process::id(),
        Utc::now().timestamp_nanos_opt().unwrap_or_default()
    ));
    copy_dir(&fixtures().dir, &dir);
    dir
}

#[test]
fn links_words_to_kanji_and_kanji_to_components() {
    let (conn, _) = imported();
    let gakusei = id(&conn, KIND_WORD, "学生|がくせい");
    let gaku = id(&conn, KIND_KANJI, "学");
    let sei = id(&conn, KIND_KANJI, "生");
    assert!(content::has_link(&conn, gakusei, gaku, LINK_KANJI_IN_WORD).unwrap());
    assert!(content::has_link(&conn, gakusei, sei, LINK_KANJI_IN_WORD).unwrap());

    let kyuu = id(&conn, KIND_KANJI, "休");
    let ninben = id(&conn, KIND_COMPONENT, "亻");
    let ki = id(&conn, KIND_COMPONENT, "木");
    assert!(content::has_link(&conn, kyuu, ninben, LINK_COMPONENT).unwrap());
    assert!(content::has_link(&conn, kyuu, ki, LINK_COMPONENT).unwrap());

    // Chữ thay thế của KRADFILE không thành thành phần riêng.
    assert!(content::item_id(&conn, LANG_JA, KIND_COMPONENT, "化")
        .unwrap()
        .is_none());
    assert!(content::item_id(&conn, LANG_JA, KIND_COMPONENT, "⺌")
        .unwrap()
        .is_some());

    let word = content::word_view(&conn, gakusei).unwrap().unwrap();
    assert_eq!(word.kanji, ["学", "生"]);
    assert_eq!(word.meanings, ["student"]);
    assert_eq!(word.jlpt_level, Some(5));
    assert!(word.is_common);
}

#[test]
fn report_counts_matches_and_problems() {
    let (_, rep) = imported();
    // 15 chữ trong KANJIDIC2 mẫu, kể cả 乂 chỉ có nghĩa tiếng Pháp (bản «all»).
    assert_eq!(rep.kanji, 15);
    assert_eq!(rep.kanji_joyo, 13);
    assert_eq!(rep.kradfile_unknown_kanji, 1);
    assert_eq!(rep.components, 20);
    assert_eq!((rep.unihan_lines, rep.unihan_matched), (7, 6));

    let n5 = rep.jlpt.iter().find(|s| s.level == 5).unwrap();
    // Dòng cuối của n5.csv có số mục 9100004 (木【き】) nhưng ghi 木【もく】: không tính khớp.
    assert_eq!(
        (
            n5.listed,
            n5.matched,
            n5.unmatched,
            n5.ambiguous,
            n5.mismatched
        ),
        (9, 7, 1, 0, 1)
    );
    assert_eq!(n5.match_percent, 77.8);
    assert_eq!(n5.mismatched_examples.len(), 1);
    assert!(n5.mismatched_examples[0].contains("木【もく】"));
    let n4 = rep.jlpt.iter().find(|s| s.level == 4).unwrap();
    assert_eq!(
        (
            n4.listed,
            n4.matched,
            n4.unmatched,
            n4.ambiguous,
            n4.mismatched
        ),
        (4, 2, 1, 1, 0)
    );
    assert_eq!(rep.jlpt[0].level, 5, "N5 đứng đầu báo cáo");
    let levels: Vec<i64> = rep.jlpt.iter().map(|s| s.level).collect();
    assert_eq!(levels, [5, 4, 3, 2, 1], "đủ năm cấp");

    // 7 từ N5 + 林 (N4) + 森 (N3), 村 (N2), 体 (N1); 先生 ở N4 trùng với N5 nên không thêm.
    assert_eq!(rep.words, 11);
    assert_eq!(rep.duplicates, 1);
    assert_eq!(rep.words_n5_common, 6);
    assert_eq!(rep.words_retired, 0);
}

#[test]
fn kana_only_list_entry_matches_usually_kana_word() {
    let (conn, _) = imported();
    let aru = id(&conn, KIND_WORD, "ある|ある");
    let w = content::word_view(&conn, aru).unwrap().unwrap();
    assert!(w.kanji.is_empty());
    assert!(w.is_common);
    assert_eq!(w.meanings, ["to be; to exist"]);
}

#[test]
fn reimport_keeps_cards_logs_and_manual_edits() {
    let (mut conn, _) = imported();
    let gakusei = id(&conn, KIND_WORD, "学生|がくせい");
    content::set_manual_field(
        &conn,
        gakusei,
        "meanings_en",
        r#"["học sinh"]"#,
        &db::ts(t0()),
    )
    .unwrap();
    let card = memory::ensure_card(&conn, gakusei, Skill::Meaning, t0()).unwrap();
    let ans = Answer {
        grade: Grade::Good,
        shown_at: t0(),
        response_ms: 3000,
        exercise_type: "flip".into(),
    };
    memory::answer(&mut conn, card, &ans, t0())
        .unwrap()
        .unwrap();
    let card_before = memory::get_card(&conn, card).unwrap().unwrap();
    let counts_before: Vec<i64> = ["knowledge_item", "item_field", "link"]
        .iter()
        .map(|t| table_count(&conn, t))
        .collect();

    let rep = import_all(&mut conn, &fixtures(), t0() + Duration::days(1)).unwrap();
    assert!(rep.errors.is_empty(), "{:?}", rep.errors);

    let counts_after: Vec<i64> = ["knowledge_item", "item_field", "link"]
        .iter()
        .map(|t| table_count(&conn, t))
        .collect();
    assert_eq!(
        counts_before, counts_after,
        "nạp lại không được tạo bản trùng"
    );
    assert_eq!(memory::get_card(&conn, card).unwrap().unwrap(), card_before);
    assert_eq!(memory::log_count(&conn).unwrap(), 1);
    let (value, origin) = content::field_with_origin(&conn, gakusei, "meanings_en")
        .unwrap()
        .unwrap();
    assert_eq!(
        (value.as_str(), origin.as_str()),
        (r#"["học sinh"]"#, "manual")
    );
}

#[test]
fn needs_import_only_when_empty_or_version_changes() {
    let mut conn = db::open_in_memory().unwrap();
    assert!(needs_import(&conn, &fixtures()).unwrap());
    import_all(&mut conn, &fixtures(), t0()).unwrap();
    assert!(!needs_import(&conn, &fixtures()).unwrap());
    let missing = SourcePaths::new("/khong/co/thu/muc/nay");
    assert!(!needs_import(&conn, &missing).unwrap());
}

/// Nạp hỏng (JMdict lỗi) với kho trống: không ghi gì, không lưu phiên bản; khởi động lại với
/// cùng phiên bản vẫn phải nạp lại, và nạp được khi nguồn đã sửa.
#[test]
fn failed_import_into_empty_store_is_retried_with_same_version() {
    let dir = fixture_copy("empty");
    std::fs::write(dir.join("jmdict-eng.json"), "{\"words\": [").unwrap();
    let paths = SourcePaths::new(&dir);
    let mut conn = db::open_in_memory().unwrap();

    let err = import_all(&mut conn, &paths, t0()).unwrap_err();
    let failed = err
        .downcast_ref::<ImportFailed>()
        .expect("lỗi phải là ImportFailed");
    assert!(failed
        .report
        .errors
        .iter()
        .any(|e| e.starts_with("JLPT/JMdict")));
    // Kanji đã đọc xong trước khi JMdict lỗi nhưng cũng bị huỷ cùng giao dịch.
    assert_eq!(content::count_items(&conn, KIND_KANJI).unwrap(), 0);
    assert_eq!(content::get_meta(&conn, META_VERSION).unwrap(), None);
    assert!(content::get_meta(&conn, META_LAST_FAILURE)
        .unwrap()
        .is_some());

    // «Khởi động lại» với cùng VERSIONS.txt: vẫn cần nạp.
    assert!(needs_import(&conn, &paths).unwrap());

    std::fs::copy(fixtures().jmdict(), dir.join("jmdict-eng.json")).unwrap();
    let rep = import_all(&mut conn, &paths, t0()).unwrap();
    assert!(rep.words_n5_common > 0);
    assert!(!needs_import(&conn, &paths).unwrap());
    assert_eq!(content::get_meta(&conn, META_LAST_FAILURE).unwrap(), None);
    std::fs::remove_dir_all(&dir).ok();
}

/// Kho đã nạp đủ bản cũ, bản nguồn mới bị hỏng: giữ nguyên kho và phiên bản cũ, lần sau thử lại.
#[test]
fn failed_reimport_keeps_previous_store() {
    let dir = fixture_copy("reimport");
    let paths = SourcePaths::new(&dir);
    let mut conn = db::open_in_memory().unwrap();
    import_all(&mut conn, &paths, t0()).unwrap();
    let old_version = content::get_meta(&conn, META_VERSION).unwrap();
    let counts_before: Vec<i64> = ["knowledge_item", "item_field", "link"]
        .iter()
        .map(|t| table_count(&conn, t))
        .collect();

    std::fs::write(paths.versions_file(), "fixture-moi: bản nguồn mới\n").unwrap();
    std::fs::write(dir.join("jlpt").join("n5.csv"), "jmdict_seq,kana,kanji\n").unwrap();
    std::fs::write(dir.join("jlpt").join("n4.csv"), "jmdict_seq,kana,kanji\n").unwrap();
    assert!(needs_import(&conn, &paths).unwrap());
    let err = import_all(&mut conn, &paths, t0() + Duration::days(1)).unwrap_err();
    assert!(err.is::<ImportFailed>(), "{err:#}");

    let counts_after: Vec<i64> = ["knowledge_item", "item_field", "link"]
        .iter()
        .map(|t| table_count(&conn, t))
        .collect();
    assert_eq!(counts_before, counts_after, "kho cũ phải giữ nguyên");
    assert_eq!(content::get_meta(&conn, META_VERSION).unwrap(), old_version);
    assert!(content::count_words(&conn, 5, true).unwrap() > 0);
    // Phiên bản mới chưa được ghi nhận nên lần khởi động sau vẫn thử nạp lại.
    assert!(needs_import(&conn, &paths).unwrap());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn unihan_coverage_on_three_denominators() {
    let (conn, _) = imported();
    let cov = coverage::unihan_coverage(&conn).unwrap();
    let get = |scope: &str| {
        let c = cov.iter().find(|c| c.scope == scope).unwrap();
        (c.total, c.covered, c.percent)
    };
    // 15 kanji, 6 chữ có kVietnamese (学 chỉ có ở dạng 學 nên không tính).
    assert_eq!(get("all"), (15, 6, 40.0));
    // 13 chữ jōyō (trừ 鬱).
    assert_eq!(get("joyo"), (13, 6, 46.2));
    // Kanji trong từ N5: 学 生 先 休 木 本 霊; có âm: 生 休 木 本.
    assert_eq!(get("n5_words"), (7, 4, 57.1));
}

#[test]
fn kanji_view_and_component_map() {
    let (conn, _) = imported();
    let kyuu = content::kanji_view(&conn, "休").unwrap().unwrap();
    assert_eq!(kyuu.on, ["キュウ"]);
    assert_eq!(kyuu.kun, ["やす.む"]);
    assert_eq!(kyuu.strokes, Some(6));
    assert_eq!(kyuu.han_viet, ["hưu"]);
    let comps: Vec<&str> = kyuu.components.iter().map(|c| c.ch.as_str()).collect();
    assert_eq!(comps, ["亻", "木"]);
    let with_tree = kyuu.shared.iter().find(|g| g.component == "木").unwrap();
    assert!(with_tree.kanji.iter().any(|k| k.ch == "林"));
    assert!(with_tree.kanji.iter().all(|k| k.ch != "休"));
    assert!(kyuu.words.iter().any(|w| w.written == "休む"));

    let gaku = content::kanji_view(&conn, "学").unwrap().unwrap();
    assert!(gaku.han_viet.is_empty(), "学 không có âm trong Unihan mẫu");

    // Chữ chỉ có nghĩa tiếng Pháp vẫn vào kho, phần nghĩa tiếng Anh để trống.
    let gai = content::kanji_view(&conn, "乂").unwrap().unwrap();
    assert_eq!(gai.on, ["ガイ"]);
    assert!(gai.meanings.is_empty());

    let tree = content::kanji_view(&conn, "木").unwrap().unwrap();
    assert!(tree.as_component_count >= 7);

    let map = content::component_map(&conn, "木", false).unwrap().unwrap();
    assert!(map.has_kanji_page);
    // 鬱 không phải jōyō, không có trong từ JLPT nên bị ẩn mặc định.
    assert!(map.cells.iter().all(|c| c.ch != "鬱"));
    assert!(!map.showing_all);
    let all = content::component_map(&conn, "木", true).unwrap().unwrap();
    assert_eq!(all.cells.len(), all.total);
    assert!(all.cells.iter().any(|c| c.ch == "鬱"));
    assert_eq!(all.cells.last().unwrap().ch, "鬱");

    let ninben = content::component_map(&conn, "亻", false).unwrap().unwrap();
    assert!(!ninben.has_kanji_page);
    let chars: Vec<&str> = ninben.cells.iter().map(|c| c.ch.as_str()).collect();
    assert_eq!(chars, ["体", "休"]);
}

#[test]
fn planner_picks_only_n5_common_words_from_import() {
    let (mut conn, _) = imported();
    let today = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
    let picked = planner::top_up_new_words(&mut conn, t0(), today).unwrap();
    assert_eq!(picked.len(), 6);
    let rare = id(&conn, KIND_WORD, "木霊|こだま");
    let n4 = id(&conn, KIND_WORD, "林|はやし");
    assert!(!picked.contains(&rare));
    assert!(!picked.contains(&n4));
    // Thứ tự học: từ có chữ Hán theo hạng tần suất của chữ ít gặp nhất (本 10, 先生 43, 学生 63,
    // 木 317, 休む 642, 木霊 1312); ある (kana) chen ở giữa theo tỉ lệ 1/7, không dồn lên đầu.
    let order: Vec<i64> = [
        "本|ほん",
        "先生|せんせい",
        "学生|がくせい",
        "ある|ある",
        "木|き",
        "休む|やすむ",
    ]
    .iter()
    .map(|k| id(&conn, KIND_WORD, k))
    .collect();
    assert_eq!(picked, order);
    let reasons = planner::reasons_for(&conn, order[3]).unwrap();
    assert!(reasons[0].contains("kana"), "{reasons:?}");
    let reasons = planner::reasons_for(&conn, order[0]).unwrap();
    assert!(reasons[0].contains("hạng 10"), "{reasons:?}");
    // Mỗi từ có hai thẻ, kể cả từ chỉ có kana.
    for item in &picked {
        assert_eq!(memory::cards_of_item(&conn, *item).unwrap().len(), 2);
    }
}

fn failure_errors(err: &anyhow::Error) -> Vec<String> {
    err.downcast_ref::<ImportFailed>()
        .expect("lỗi phải là ImportFailed")
        .report
        .errors
        .clone()
}

/// Thiếu hoặc rỗng một cấp JLPT (dù N5 vẫn đủ từ thông dụng): lần nạp bị huỷ, không ghi phiên
/// bản; bổ sung tệp rồi khởi động lại với cùng `VERSIONS.txt` thì nạp được.
#[test]
fn missing_or_empty_jlpt_level_fails_and_is_retried_with_same_version() {
    let dir = fixture_copy("jlpt-level");
    let paths = SourcePaths::new(&dir);
    let n1 = dir.join("jlpt").join("n1.csv");
    let n2 = dir.join("jlpt").join("n2.csv");
    let n1_text = std::fs::read_to_string(&n1).unwrap();
    let n2_text = std::fs::read_to_string(&n2).unwrap();
    let mut conn = db::open_in_memory().unwrap();

    // Thiếu tệp N1.
    std::fs::remove_file(&n1).unwrap();
    let err = import_all(&mut conn, &paths, t0()).unwrap_err();
    let errors = failure_errors(&err);
    assert!(errors.iter().any(|e| e.contains("n1.csv")), "{errors:?}");
    assert_eq!(content::count_words(&conn, 5, true).unwrap(), 0);
    assert_eq!(content::get_meta(&conn, META_VERSION).unwrap(), None);
    assert!(needs_import(&conn, &paths).unwrap());

    // Có tệp N1 nhưng N2 chỉ còn dòng tiêu đề.
    std::fs::write(&n1, &n1_text).unwrap();
    std::fs::write(&n2, "jmdict_seq,kana,kanji,waller_definition\n").unwrap();
    let err = import_all(&mut conn, &paths, t0()).unwrap_err();
    let errors = failure_errors(&err);
    assert!(errors.iter().any(|e| e.contains("n2.csv")), "{errors:?}");
    assert!(errors.iter().all(|e| !e.contains("n1.csv")), "{errors:?}");
    assert_eq!(content::get_meta(&conn, META_VERSION).unwrap(), None);
    assert!(needs_import(&conn, &paths).unwrap());

    // N2 có dòng nhưng không dòng nào khớp JMdict: cũng không ghi nhận.
    std::fs::write(
        &n2,
        "jmdict_seq,kana,kanji,waller_definition\n9999998,なにか,何化,none\n",
    )
    .unwrap();
    let err = import_all(&mut conn, &paths, t0()).unwrap_err();
    let errors = failure_errors(&err);
    assert!(errors.iter().any(|e| e.contains("JLPT N2")), "{errors:?}");
    assert!(needs_import(&conn, &paths).unwrap());

    // Bổ sung đủ tệp, VERSIONS.txt không đổi: nạp được và ghi phiên bản.
    std::fs::write(&n2, &n2_text).unwrap();
    let rep = import_all(&mut conn, &paths, t0()).unwrap();
    assert_eq!(rep.jlpt.len(), 5);
    assert_eq!(
        content::get_meta(&conn, META_VERSION).unwrap(),
        stamp(&paths)
    );
    assert!(!needs_import(&conn, &paths).unwrap());
    std::fs::remove_dir_all(&dir).ok();
}

/// Kho tạo bằng bộ nạp vòng trước (ticket #30 vòng 1): dấu phiên bản chỉ có `VERSIONS.txt`, một
/// từ nạp sai đang học (từ dòng JLPT lệch cặp, nay không còn trong danh sách đã đối chiếu), và từ
/// kana đang học chỉ có thẻ «hiểu nghĩa». Kho này được dựng lại bằng hàm công khai, không chạy
/// bộ nạp cũ thật.
#[test]
fn upgrading_store_from_previous_importer() {
    let (mut conn, _) = imported();
    let now = db::ts(t0());
    // Bộ nạp vòng 1 nhận dòng «9100010,あう,会う» theo số mục và lưu dạng của mục 9100010.
    let wrong = content::upsert_item(
        &conn,
        &content::ItemSpec {
            lang: LANG_JA,
            kind: KIND_WORD,
            key: "合う|あう",
            jlpt_level: Some(5),
            is_common: true,
            sort_rank: Some(1),
            source_ref: Some("jmdict:9100010"),
        },
        &now,
    )
    .unwrap();
    content::set_source_field(&conn, wrong, "written", "合う", "jmdict", &now).unwrap();
    content::set_source_field(&conn, wrong, "reading", "あう", "jmdict", &now).unwrap();
    let aru = id(&conn, KIND_WORD, "ある|ある");
    let ans = Answer {
        grade: Grade::Good,
        shown_at: t0(),
        response_ms: 2500,
        exercise_type: "flip".into(),
    };
    let both: &[Skill] = &[Skill::Meaning, Skill::Reading];
    let meaning_only: &[Skill] = &[Skill::Meaning];
    for (item, skills) in [(wrong, both), (aru, meaning_only)] {
        profile::start_learning(&conn, item, t0()).unwrap();
        for &skill in skills {
            let card = memory::ensure_card(&conn, item, skill, t0()).unwrap();
            memory::answer(&mut conn, card, &ans, t0())
                .unwrap()
                .unwrap();
        }
    }
    let old_stamp = fixtures().version().unwrap();
    content::set_meta(&conn, META_VERSION, &old_stamp, &now).unwrap();
    content::delete_meta(&conn, META_IMPORTER).unwrap();
    assert_eq!(stored_importer_revision(&conn).unwrap(), None);
    let wrong_cards = memory::cards_of_item(&conn, wrong).unwrap();
    let aru_meaning = memory::cards_of_item(&conn, aru).unwrap();
    assert_eq!(aru_meaning.len(), 1);
    assert_eq!(memory::log_count(&conn).unwrap(), 3);

    // Cùng VERSIONS.txt nhưng dấu của bộ nạp cũ: phải nạp lại.
    assert!(needs_import(&conn, &fixtures()).unwrap());
    let later = t0() + Duration::days(2);
    let rep = import_all(&mut conn, &fixtures(), later).unwrap();
    assert_eq!(rep.words_retired, 1);
    assert!(content::is_retired(&conn, wrong).unwrap());
    assert!(!content::is_retired(&conn, aru).unwrap());
    assert!(!needs_import(&conn, &fixtures()).unwrap());

    // Bổ sung thẻ «đọc được» cho từ kana đang học, giữ lịch thẻ «hiểu nghĩa».
    assert_eq!(
        planner::backfill_missing_cards(&mut conn, later).unwrap(),
        1
    );
    let aru_cards = memory::cards_of_item(&conn, aru).unwrap();
    let skills: Vec<&str> = aru_cards.iter().map(|c| c.skill.as_str()).collect();
    assert_eq!(skills, ["meaning", "reading"]);
    assert_eq!(aru_cards[0], aru_meaning[0]);

    // Từ nạp sai: không còn là bài mới, không vào hàng đợi; thẻ, nhật ký, trạng thái giữ nguyên.
    let today = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
    let candidates = content::word_candidates(&conn, LANG_JA, 5, true).unwrap();
    assert!(candidates.iter().all(|w| w.item_id != wrong));
    let at = later + Duration::days(60);
    let q = planner::review_queue(&mut conn, at, today, 500).unwrap();
    assert!(q.cards.iter().all(|c| c.item_id != wrong));
    assert!(q
        .cards
        .iter()
        .any(|c| c.item_id == aru && c.skill == "reading"));
    assert_eq!(memory::cards_of_item(&conn, wrong).unwrap(), wrong_cards);
    assert_eq!(memory::log_count(&conn).unwrap(), 3);
    assert_eq!(
        profile::state_of(&conn, wrong).unwrap(),
        Some(profile::ItemState::Learning)
    );
}

fn word_count(conn: &Connection) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM knowledge_item WHERE kind = 'word'",
        [],
        |r| r.get(0),
    )
    .unwrap()
}

/// Bộ nguồn tải dở (ý 16#1): danh sách N5 bị cắt nhưng phần còn lại vẫn có từ thông dụng khớp
/// JMdict và bốn cấp kia còn từ lần trước, nên nếu không đối chiếu dấu vân tay thì lần nạp sẽ qua
/// và đánh dấu nhầm các từ đang học thuộc phần bị cắt. Đối chiếu SHA-256 phải chặn lần nạp đó.
#[test]
fn partial_or_mixed_source_set_is_refused_and_keeps_words() {
    let dir = fixture_copy("partial");
    let paths = SourcePaths::new(&dir);
    let mut conn = db::open_in_memory().unwrap();
    import_all(&mut conn, &paths, t0()).unwrap();
    let yasumu = id(&conn, KIND_WORD, "休む|やすむ");
    profile::start_learning(&conn, yasumu, t0()).unwrap();
    let card = memory::ensure_card(&conn, yasumu, Skill::Meaning, t0()).unwrap();
    let ans = Answer {
        grade: Grade::Good,
        shown_at: t0(),
        response_ms: 2000,
        exercise_type: "flip".into(),
    };
    memory::answer(&mut conn, card, &ans, t0())
        .unwrap()
        .unwrap();
    let old_version = content::get_meta(&conn, META_VERSION).unwrap();
    let words_before = word_count(&conn);
    let full_versions = std::fs::read_to_string(paths.versions_file()).unwrap();

    // N5 chỉ còn hai dòng đầu (学生, 先生: vẫn là từ N5 thông dụng khớp JMdict).
    let n5 = dir.join("jlpt").join("n5.csv");
    let n5_text = std::fs::read_to_string(&n5).unwrap();
    let cut: String = n5_text.lines().take(3).map(|l| format!("{l}\n")).collect();
    std::fs::write(&n5, cut).unwrap();

    let refused = |conn: &mut Connection, expect: &str| {
        assert!(needs_import(conn, &paths).unwrap());
        let err = import_all(conn, &paths, t0() + Duration::days(1)).unwrap_err();
        let errors = failure_errors(&err);
        assert!(
            errors
                .iter()
                .any(|e| e.starts_with("Dấu vân tay") && e.contains(expect)),
            "{errors:?}"
        );
        assert!(!content::is_retired(conn, yasumu).unwrap());
        assert_eq!(word_count(conn), words_before);
        assert_eq!(content::get_meta(conn, META_VERSION).unwrap(), old_version);
        assert_eq!(
            profile::state_of(conn, yasumu).unwrap(),
            Some(profile::ItemState::Learning)
        );
        assert_eq!(memory::log_count(conn).unwrap(), 1);
    };

    // (a) Script bị ngắt sau khi mới ghi dòng tag (cách script cũ ghi đè trực tiếp): không có dấu.
    std::fs::write(paths.versions_file(), "jmdict-simplified: 9.9.9\n").unwrap();
    refused(&mut conn, "không có dòng sha256:");

    // (b) VERSIONS.txt mới nhưng tệp N5 không khớp dấu (lẫn bản cũ hoặc tải dở).
    std::fs::write(
        paths.versions_file(),
        format!("jmdict-simplified: 9.9.9\n{full_versions}"),
    )
    .unwrap();
    refused(&mut conn, "jlpt/n5.csv");

    // (c) Thiếu hẳn một tệp có dấu, và có tệp lạ không có dấu.
    std::fs::write(&n5, &n5_text).unwrap();
    std::fs::remove_file(dir.join("jlpt").join("n3.csv")).unwrap();
    std::fs::write(
        dir.join("unihan").join("Unihan_Extra.txt"),
        "U+6728\tkVietnamese\tmộc\n",
    )
    .unwrap();
    refused(&mut conn, "jlpt/n3.csv");
    let err = import_all(&mut conn, &paths, t0()).unwrap_err();
    assert!(failure_errors(&err)
        .iter()
        .any(|e| e.contains("unihan/Unihan_Extra.txt")));

    // Bộ nguồn đủ và khớp dấu trở lại: nạp được.
    std::fs::copy(
        fixtures().jlpt_dir().join("n3.csv"),
        dir.join("jlpt").join("n3.csv"),
    )
    .unwrap();
    std::fs::remove_file(dir.join("unihan").join("Unihan_Extra.txt")).unwrap();
    let rep = import_all(&mut conn, &paths, t0() + Duration::days(1)).unwrap();
    assert_eq!(rep.fingerprints_checked, 9);
    assert_eq!(rep.words_retired, 0);
    std::fs::remove_dir_all(&dir).ok();
}

/// Kho cũ, thư mục nguồn không có `VERSIONS.txt` (ý 16#3): bản bộ nạp được xét riêng nên kho tạo
/// bằng bộ nạp cũ vẫn được nạp lại một lần.
#[test]
fn importer_revision_is_checked_without_versions_file() {
    let dir = fixture_copy("no-versions");
    let paths = SourcePaths::new(&dir);
    std::fs::remove_file(paths.versions_file()).unwrap();
    let mut conn = db::open_in_memory().unwrap();

    let rep = import_all(&mut conn, &paths, t0()).unwrap();
    assert_eq!(rep.fingerprints_checked, 0);
    assert_eq!(content::get_meta(&conn, META_VERSION).unwrap(), None);
    assert_eq!(
        stored_importer_revision(&conn).unwrap(),
        Some(IMPORTER_REVISION)
    );
    assert!(!needs_import(&conn, &paths).unwrap());

    // Kho của bộ nạp vòng 1–2: không có số bản bộ nạp nào.
    content::delete_meta(&conn, META_IMPORTER).unwrap();
    assert!(content::count_words(&conn, 5, true).unwrap() > 0);
    assert!(needs_import(&conn, &paths).unwrap());
    import_all(&mut conn, &paths, t0()).unwrap();
    assert!(!needs_import(&conn, &paths).unwrap());

    // Số bản khác (cũ hơn hay mới hơn) cũng phải nạp lại.
    let now = db::ts(t0());
    content::set_meta(&conn, META_IMPORTER, "2", &now).unwrap();
    assert!(needs_import(&conn, &paths).unwrap());
    import_all(&mut conn, &paths, t0()).unwrap();
    assert!(!needs_import(&conn, &paths).unwrap());
    std::fs::remove_dir_all(&dir).ok();
}

/// Kho của bộ nạp vòng 3 chỉ ghi số bản ở dòng đầu dấu phiên bản; kho đã nạp từ bộ có
/// `VERSIONS.txt` mà nay tệp này mất thì nạp lại một lần rồi bỏ dấu cũ.
#[test]
fn revision_from_previous_stamp_and_versions_file_removed() {
    let dir = fixture_copy("stamp-rev");
    let paths = SourcePaths::new(&dir);
    let mut conn = db::open_in_memory().unwrap();
    import_all(&mut conn, &paths, t0()).unwrap();
    content::delete_meta(&conn, META_IMPORTER).unwrap();
    assert_eq!(
        stored_importer_revision(&conn).unwrap(),
        Some(IMPORTER_REVISION)
    );
    assert!(!needs_import(&conn, &paths).unwrap());

    std::fs::remove_file(paths.versions_file()).unwrap();
    assert!(needs_import(&conn, &paths).unwrap());
    import_all(&mut conn, &paths, t0()).unwrap();
    assert_eq!(content::get_meta(&conn, META_VERSION).unwrap(), None);
    assert!(!needs_import(&conn, &paths).unwrap());
    std::fs::remove_dir_all(&dir).ok();
}
