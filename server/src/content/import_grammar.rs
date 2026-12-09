//! Đọc danh sách mẫu ngữ pháp theo cấp JLPT (CSV) và nạp thành đơn vị kiến thức `grammar`.
//!
//! Khuôn tệp `grammar/grammar.csv` (dòng đầu là tiêu đề, thứ tự cột tuỳ ý, nhận cả chữ hoa):
//!
//! ```text
//! pattern,level,meaning_en,source
//! 〜ので,4,because (objective reason),tên nguồn hoặc đường dẫn
//! ```
//!
//! - `pattern` (bắt buộc): chính mẫu, là khoá của mục (không trùng trong cả tệp; dòng đầu tiên thắng).
//! - `level` (bắt buộc): `5`..`1` hoặc `N5`..`N1`. Cấp lấy từ tệp, AI không tự gán cấp.
//! - `meaning_en`, `source` (tuỳ chọn): nghĩa tiếng Anh và nguồn của dòng, ghi vào trường gốc.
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
    retire_missing, set_source_field, upsert_item, ItemSpec, FIELD_MEANING_EN, FIELD_PATTERN,
    KIND_GRAMMAR, LANG_JA,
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
        if !e.meaning_en.is_empty() {
            set_source_field(conn, id, FIELD_MEANING_EN, &e.meaning_en, &e.source, now)?;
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
