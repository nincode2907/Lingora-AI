//! Đọc danh sách mẫu ngữ pháp theo cấp JLPT (CSV) và nạp thành đơn vị kiến thức `grammar`.
//!
//! Khuôn tệp `grammar/grammar.csv` (dòng đầu là tiêu đề, thứ tự cột tuỳ ý, nhận cả chữ hoa):
//!
//! ```text
//! pattern,level,meaning_en,source
//! 〜ので,4,because (objective reason),tên nguồn hoặc đường dẫn
//! ```
//!
//! Tệp thật là `grammar/grammar.csv` do `scripts/merge-grammar.sh` gộp từ 5 tệp OpenJLPT; ngoài bốn
//! cột trên nó còn các cột `id, reading, romaji, formation, example_ja, example_en, tags, notes`.
//!
//! - `pattern` (bắt buộc): chính mẫu, là khoá của mục (không trùng trong cả tệp; dòng đầu tiên thắng).
//! - `level` (bắt buộc): `5`..`1` hoặc `N5`..`N1`. Cấp lấy từ tệp, AI không tự gán cấp.
//! - `meaning_en`, `source` (tuỳ chọn): nghĩa tiếng Anh và nguồn của dòng, ghi vào trường gốc.
//! - `formation`, `notes`, `example_ja`, `example_en` (tuỳ chọn): cách ghép, ghi chú, câu ví dụ gốc
//!   (tiếng Anh/Nhật), ghi vào trường gốc để AI dựa vào khi soạn giải thích tiếng Việt.
//!
//! Thứ tự trong tệp (theo từng cấp) là thứ tự học (`sort_rank`). Dòng sai (thiếu mẫu, cấp lạ, mẫu
//! quá dài) không được nạp và được ghi lại trong báo cáo.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

use anyhow::{bail, Context, Result};
use rusqlite::Connection;
use serde::Serialize;

use super::import_jlpt::parse_csv;
use super::{
    retire_missing, set_source_field, upsert_item, ItemSpec, FIELD_EXAMPLE_EN, FIELD_EXAMPLE_JA,
    FIELD_FORMATION, FIELD_MEANING_EN, FIELD_NOTES, FIELD_PATTERN, KIND_GRAMMAR, LANG_JA,
};

/// Độ dài tối đa (ký tự) của một mẫu.
pub const MAX_PATTERN_CHARS: usize = 60;
/// Nguồn ghi vào trường khi dòng không có cột `source`.
pub const DEFAULT_SOURCE: &str = "grammar-list";
/// Số dòng sai giữ lại trong báo cáo.
const MAX_INVALID_EXAMPLES: usize = 15;

#[derive(Debug, Clone, PartialEq)]
pub struct GrammarEntry {
    /// Dòng trong tệp (tính từ 1).
    pub line: usize,
    pub pattern: String,
    pub level: i64,
    pub meaning_en: String,
    pub source: String,
    /// Trường gốc phụ (rỗng nếu tệp không có cột hoặc ô trống).
    pub formation: String,
    pub notes: String,
    pub example_ja: String,
    pub example_en: String,
}

/// Kết quả đọc tệp: các dòng dùng được và các dòng sai.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ParsedList {
    pub entries: Vec<GrammarEntry>,
    pub invalid: Vec<String>,
    /// Dòng trùng mẫu đã có ở dòng trước (bỏ).
    pub duplicates: usize,
}

fn parse_level(s: &str) -> Option<i64> {
    let t = s.trim().trim_start_matches(['N', 'n']);
    match t.parse::<i64>() {
        Ok(l) if (1..=5).contains(&l) => Some(l),
        _ => None,
    }
}

fn column(header: &[String], name: &str) -> Option<usize> {
    header.iter().position(|h| {
        h.trim()
            .trim_start_matches('\u{feff}')
            .eq_ignore_ascii_case(name)
    })
}

/// Đọc nội dung CSV.
pub fn parse_list(text: &str) -> Result<ParsedList> {
    let mut records = parse_csv(text).into_iter();
    let Some((_, header)) = records.next() else {
        bail!("tệp mẫu ngữ pháp rỗng");
    };
    let Some(c_pattern) = column(&header, "pattern") else {
        bail!("tệp mẫu ngữ pháp thiếu cột `pattern`");
    };
    let Some(c_level) = column(&header, "level") else {
        bail!("tệp mẫu ngữ pháp thiếu cột `level`");
    };
    let c_meaning = column(&header, "meaning_en");
    let c_source = column(&header, "source");
    let c_formation = column(&header, "formation");
    let c_notes = column(&header, "notes");
    let c_example_ja = column(&header, "example_ja");
    let c_example_en = column(&header, "example_en");

    let mut out = ParsedList::default();
    let mut seen: HashSet<String> = HashSet::new();
    for (line, row) in records {
        if row.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let cell = |i: usize| row.get(i).map(|c| c.trim().to_string()).unwrap_or_default();
        let pattern = cell(c_pattern);
        let bad = |why: &str, out: &mut ParsedList| {
            if out.invalid.len() < MAX_INVALID_EXAMPLES {
                out.invalid.push(format!("dòng {line}: {why}"));
            }
        };
        if pattern.is_empty() {
            bad("thiếu mẫu", &mut out);
            continue;
        }
        if pattern.chars().count() > MAX_PATTERN_CHARS {
            bad("mẫu dài quá giới hạn", &mut out);
            continue;
        }
        let Some(level) = parse_level(&cell(c_level)) else {
            bad("cấp JLPT không hợp lệ", &mut out);
            continue;
        };
        if !seen.insert(pattern.clone()) {
            out.duplicates += 1;
            continue;
        }
        let source = c_source.map(&cell).filter(|s| !s.is_empty());
        out.entries.push(GrammarEntry {
            line,
            pattern,
            level,
            meaning_en: c_meaning.map(&cell).unwrap_or_default(),
            source: source.unwrap_or_else(|| DEFAULT_SOURCE.to_string()),
            formation: c_formation.map(&cell).unwrap_or_default(),
            notes: c_notes.map(&cell).unwrap_or_default(),
            example_ja: c_example_ja.map(&cell).unwrap_or_default(),
            example_en: c_example_en.map(&cell).unwrap_or_default(),
        });
    }
    Ok(out)
}

/// Đọc tệp; không có tệp thì `None` (chưa có nguồn mẫu ngữ pháp, không phải lỗi).
pub fn load(path: &Path) -> Result<Option<ParsedList>> {
    if !path.is_file() {
        return Ok(None);
    }
    let text =
        fs::read_to_string(path).with_context(|| format!("không đọc được {}", path.display()))?;
    parse_list(&text).map(Some)
}

/// Số liệu lần nạp mẫu ngữ pháp.
#[derive(Debug, Clone, Default, Serialize)]
pub struct GrammarStats {
    pub imported: usize,
    pub duplicates: usize,
    pub invalid: Vec<String>,
    pub by_level: BTreeMap<i64, usize>,
    /// Mẫu có trong kho nhưng không còn trong tệp, vừa bị đánh dấu (giữ thẻ, nhật ký, trạng thái).
    pub retired: usize,
}

/// Nạp các dòng thành mục `grammar` (UPSERT: id giữ nguyên, chỉ cập nhật trường gốc, không đụng
/// trường AI soạn hay sếp sửa, liên kết, thẻ ôn). Mẫu không còn trong tệp bị đánh dấu `retired_at`.
pub fn import(conn: &Connection, list: &ParsedList, now: &str) -> Result<GrammarStats> {
    let mut stats = GrammarStats {
        duplicates: list.duplicates,
        invalid: list.invalid.clone(),
        ..Default::default()
    };
    let mut rank_in_level: BTreeMap<i64, i64> = BTreeMap::new();
    let mut keep: HashSet<i64> = HashSet::new();
    for e in &list.entries {
        let rank = rank_in_level.entry(e.level).or_insert(0);
        *rank += 1;
        let id = upsert_item(
            conn,
            &ItemSpec {
                lang: LANG_JA,
                kind: KIND_GRAMMAR,
                key: &e.pattern,
                jlpt_level: Some(e.level),
                is_common: false,
                sort_rank: Some(*rank),
                source_ref: Some(&e.source),
            },
            now,
        )?;
        set_source_field(conn, id, FIELD_PATTERN, &e.pattern, &e.source, now)?;
        for (field, value) in [
            (FIELD_MEANING_EN, &e.meaning_en),
            (FIELD_FORMATION, &e.formation),
            (FIELD_NOTES, &e.notes),
            (FIELD_EXAMPLE_JA, &e.example_ja),
            (FIELD_EXAMPLE_EN, &e.example_en),
        ] {
            if !value.is_empty() {
                set_source_field(conn, id, field, value, &e.source, now)?;
            }
        }
        keep.insert(id);
        *stats.by_level.entry(e.level).or_insert(0) += 1;
        stats.imported += 1;
    }
    stats.retired = retire_missing(conn, LANG_JA, KIND_GRAMMAR, &keep, now)?;
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_columns_in_any_order_and_levels_with_n_prefix() {
        let p = parse_list("Level,Pattern,source\n N4 ,〜ので,x\n5,〜たい,\n").unwrap();
        assert_eq!(p.entries.len(), 2);
        assert_eq!(
            (p.entries[0].level, p.entries[0].pattern.as_str()),
            (4, "〜ので")
        );
        assert_eq!(p.entries[0].source, "x");
        assert_eq!(p.entries[1].source, DEFAULT_SOURCE);
        assert_eq!(p.entries[1].meaning_en, "");
        assert_eq!(p.entries[1].formation, "");
    }

    #[test]
    fn reads_the_merged_openjlpt_layout() {
        let csv = "id,pattern,reading,romaji,level,meaning_en,formation,example_ja,example_en,tags,notes,source\n\
                   ga-subject,〜が（subject）,,ga,N5,marks the subject,Noun + が,雨が降っています。,\"It is raining, again.\",particle,\"Use が with 好き, \"\"ほしい\"\".\",OpenJLPT\n";
        let p = parse_list(csv).unwrap();
        assert!(p.invalid.is_empty(), "{:?}", p.invalid);
        let e = &p.entries[0];
        assert_eq!((e.pattern.as_str(), e.level), ("〜が（subject）", 5));
        assert_eq!(e.meaning_en, "marks the subject");
        assert_eq!(e.source, "OpenJLPT");
        assert_eq!(e.formation, "Noun + が");
        assert_eq!(e.example_ja, "雨が降っています。");
        assert_eq!(e.example_en, "It is raining, again.");
        assert_eq!(e.notes, "Use が with 好き, \"ほしい\".");
    }

    #[test]
    fn bad_rows_are_reported_not_loaded_and_duplicates_keep_first() {
        let p = parse_list("pattern,level\n〜ので,4\n,5\n〜から,9\n〜ので,5\n").unwrap();
        assert_eq!(p.entries.len(), 1);
        assert_eq!(p.entries[0].level, 4);
        assert_eq!(p.duplicates, 1);
        assert_eq!(p.invalid.len(), 2);
    }

    #[test]
    fn missing_required_column_is_an_error() {
        assert!(parse_list("pattern,meaning_en\na,b\n").is_err());
        assert!(parse_list("").is_err());
    }
}
