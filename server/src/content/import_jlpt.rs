//! Đọc danh sách từ JLPT của cộng đồng (CSV) và đối chiếu với JMdict.
//!
//! Nhận hai kiểu cột:
//! - có cột `jmdict_seq` (ví dụ bản của stephenmk/yomitan-jlpt-vocab): dùng số mục để tra mục
//!   JMdict, rồi kiểm cặp (chữ viết, cách đọc) của dòng có đúng trong mục đó không;
//! - chỉ có chữ viết và cách đọc (`kanji`/`expression` và `kana`/`reading`): khớp theo cặp.
//!
//! Chỉ tính «khớp» khi cặp chữ–âm có nguyên dạng trong mục JMdict. Dòng khớp nhiều mục thì báo
//! «mơ hồ» và không tự đoán; dòng có số mục nhưng lệch cặp thì báo «lệch cặp»; dòng không khớp thì
//! bỏ qua. Cả ba loại đều không được nạp và đều ghi lại trong báo cáo.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use anyhow::{bail, Context, Result};

use super::import_jmdict::JmWord;

#[derive(Debug, Clone, PartialEq)]
pub struct JlptEntry {
    /// 5 = N5 ... 1 = N1.
    pub level: i64,
    /// Dòng trong tệp CSV (tính từ 1).
    pub line: usize,
    pub seq: Option<String>,
    /// `None` khi danh sách ghi từ bằng kana.
    pub written: Option<String>,
    pub kana: String,
}

impl JlptEntry {
    pub fn label(&self) -> String {
        match &self.written {
            Some(w) => format!("N{} dòng {}: {w}【{}】", self.level, self.line, self.kana),
            None => format!("N{} dòng {}: {}", self.level, self.line, self.kana),
        }
    }
}

/// Chữ Hán (CJK Unified Ideographs, các khối mở rộng và khối tương thích).
pub fn is_kanji(c: char) -> bool {
    matches!(
        c as u32,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x3134F
    )
}

pub fn has_kanji(s: &str) -> bool {
    s.chars().any(is_kanji)
}

/// Tách CSV thành các bản ghi kèm số dòng bắt đầu. Hỗ trợ ngoặc kép, `""` và xuống dòng trong ngoặc.
pub fn parse_csv(text: &str) -> Vec<(usize, Vec<String>)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut records = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut line = 1;
    let mut row_line = 1;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    cur.push('"');
                    chars.next();
                }
                '"' => in_quotes = false,
                '\n' => {
                    line += 1;
                    cur.push(c);
                }
                _ => cur.push(c),
            }
            continue;
        }
        match c {
            '"' => in_quotes = true,
            ',' => row.push(std::mem::take(&mut cur)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut cur));
                records.push((row_line, std::mem::take(&mut row)));
                line += 1;
                row_line = line;
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() || !row.is_empty() {
        row.push(cur);
        records.push((row_line, row));
    }
    records
        .into_iter()
        .filter(|(_, r)| r.iter().any(|f| !f.trim().is_empty()))
        .collect()
}

/// Lấy dạng đầu tiên khi một ô ghi nhiều dạng (`会う; 逢う`).
fn first_variant(s: &str) -> String {
    s.split(&[';', '；', '、', ',', '，', '/', '／'][..])
        .map(str::trim)
        .find(|p| !p.is_empty())
        .unwrap_or("")
        .to_string()
}

/// Đọc một tệp danh sách của một cấp.
pub fn parse_list(text: &str, level: i64) -> Result<Vec<JlptEntry>> {
    let mut records = parse_csv(text).into_iter();
    let Some((_, header)) = records.next() else {
        return Ok(Vec::new());
    };
    let cols: Vec<String> = header.iter().map(|h| h.trim().to_lowercase()).collect();
    let find = |names: &[&str]| cols.iter().position(|c| names.contains(&c.as_str()));
    let seq_col = find(&["jmdict_seq", "jmdict_id", "seq"]);
    let kanji_col = find(&["kanji", "expression", "word", "vocab"]);
    let kana_col = find(&["kana", "reading", "hiragana", "furigana"])
        .with_context(|| format!("không thấy cột cách đọc trong tiêu đề: {}", cols.join(",")))?;

    let mut out = Vec::new();
    for (line, rec) in records {
        let cell = |i: Option<usize>| {
            i.and_then(|i| rec.get(i))
                .map(|s| first_variant(s.as_str()))
        };
        let kana = cell(Some(kana_col)).unwrap_or_default();
        let written = cell(kanji_col).filter(|w| !w.is_empty() && has_kanji(w) && *w != kana);
        let kana = if kana.is_empty() {
            // Một số bản để trống cách đọc khi từ viết bằng kana.
            match cell(kanji_col) {
                Some(w) if !w.is_empty() && !has_kanji(&w) => w,
                _ => continue,
            }
        } else {
            kana
        };
        let seq = seq_col
            .and_then(|i| rec.get(i))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        out.push(JlptEntry {
            level,
            line,
            seq,
            written,
            kana,
        });
    }
    Ok(out)
}

/// Đọc `n5.csv` … `n1.csv` trong thư mục (theo thứ tự N5 trước). Phải đủ năm tệp và tệp nào
/// cũng phải có ít nhất một dòng từ; thiếu hoặc rỗng thì báo lỗi (nêu mọi tệp có vấn đề), để lần
/// nạp bị huỷ thay vì ghi nhận một kho thiếu cấp.
pub fn load_dir(dir: &Path) -> Result<Vec<JlptEntry>> {
    let mut out = Vec::new();
    let mut problems = Vec::new();
    for level in [5, 4, 3, 2, 1] {
        let path = dir.join(format!("n{level}.csv"));
        if !path.is_file() {
            problems.push(format!("thiếu tệp {}", path.display()));
            continue;
        }
        let text = fs::read_to_string(&path)
            .with_context(|| format!("không đọc được {}", path.display()))?;
        let entries = parse_list(&text, level).with_context(|| format!("{}", path.display()))?;
        if entries.is_empty() {
            problems.push(format!("tệp {} không có dòng từ nào", path.display()));
            continue;
        }
        out.extend(entries);
    }
    if !problems.is_empty() {
        bail!("danh sách JLPT không đủ năm cấp: {}", problems.join("; "));
    }
    Ok(out)
}

/// Những gì danh sách JLPT cần tìm trong JMdict.
#[derive(Debug, Default)]
pub struct Wanted {
    seqs: HashSet<String>,
    pairs: HashSet<(String, String)>,
    kanas: HashSet<String>,
}

impl Wanted {
    pub fn from_entries(entries: &[JlptEntry]) -> Self {
        let mut w = Wanted::default();
        for e in entries {
            if let Some(s) = &e.seq {
                w.seqs.insert(s.clone());
            }
            match &e.written {
                Some(k) => {
                    w.pairs.insert((k.clone(), e.kana.clone()));
                }
                None => {
                    w.kanas.insert(e.kana.clone());
                }
            }
        }
        w
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Khớp đúng cặp chữ–âm trong một mục JMdict duy nhất.
    Matched(String),
    Unmatched,
    Ambiguous(Vec<String>),
    /// Số mục JMdict của dòng có trong từ điển nhưng mục đó không có cặp chữ–âm của dòng.
    PairMismatch(String),
}

/// Mục JMdict có chứa đúng cặp chữ–âm của dòng không. Dòng ghi bằng kana thì chỉ cần cách đọc có
/// trong mục (từ thường viết bằng kana như ある vẫn có dạng chữ Hán 有る trong JMdict).
pub fn entry_fits(w: &JmWord, e: &JlptEntry) -> bool {
    match &e.written {
        Some(k) => w.pairs().iter().any(|(pk, pr)| pk == k && *pr == e.kana),
        None => w.kana.iter().any(|r| r.text == e.kana),
    }
}

/// Các mục JMdict liên quan tới danh sách, giữ lại khi đọc lướt cả từ điển.
#[derive(Debug, Default)]
pub struct Index {
    words: HashMap<String, JmWord>,
    by_pair: HashMap<(String, String), Vec<String>>,
    kana_without_kanji: HashMap<String, Vec<String>>,
    kana_any: HashMap<String, Vec<String>>,
}

impl Index {
    /// Xem một mục JMdict; giữ lại nếu danh sách cần.
    pub fn offer(&mut self, w: JmWord, wanted: &Wanted) {
        let mut keep = wanted.seqs.contains(&w.id);
        for pair in w.pairs() {
            if wanted.pairs.contains(&pair) {
                self.by_pair.entry(pair).or_default().push(w.id.clone());
                keep = true;
            }
        }
        for kana in &w.kana {
            if wanted.kanas.contains(&kana.text) {
                if w.kanji.is_empty() {
                    self.kana_without_kanji
                        .entry(kana.text.clone())
                        .or_default()
                        .push(w.id.clone());
                }
                self.kana_any
                    .entry(kana.text.clone())
                    .or_default()
                    .push(w.id.clone());
                keep = true;
            }
        }
        if keep {
            self.words.insert(w.id.clone(), w);
        }
    }

    pub fn word(&self, seq: &str) -> Option<&JmWord> {
        self.words.get(seq)
    }

    pub fn resolve(&self, e: &JlptEntry) -> Outcome {
        if let Some(seq) = &e.seq {
            if let Some(w) = self.words.get(seq) {
                return if entry_fits(w, e) {
                    Outcome::Matched(seq.clone())
                } else {
                    Outcome::PairMismatch(seq.clone())
                };
            }
            // Số mục không còn trong bản JMdict này: thử khớp theo cặp như danh sách không có số mục.
        }
        let mut candidates: Vec<String> = match &e.written {
            Some(w) => self
                .by_pair
                .get(&(w.clone(), e.kana.clone()))
                .cloned()
                .unwrap_or_default(),
            None => match self.kana_without_kanji.get(&e.kana) {
                Some(found) if !found.is_empty() => found.clone(),
                _ => self.kana_any.get(&e.kana).cloned().unwrap_or_default(),
            },
        };
        candidates.sort();
        candidates.dedup();
        match candidates.len() {
            0 => Outcome::Unmatched,
            1 => Outcome::Matched(candidates.remove(0)),
            _ => Outcome::Ambiguous(candidates),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_handles_quotes_bom_and_blank_lines() {
        let recs =
            parse_csv("\u{feff}a,b\r\n\"x, y\",\"he said \"\"hi\"\"\"\n\n\"multi\nline\",z\n");
        assert_eq!(recs.len(), 3);
        assert_eq!(recs[0], (1, vec!["a".to_string(), "b".to_string()]));
        assert_eq!(recs[1].1, ["x, y", "he said \"hi\""]);
        assert_eq!(
            recs[2],
            (4, vec!["multi\nline".to_string(), "z".to_string()])
        );
    }

    #[test]
    fn reads_list_with_seq_column() {
        let text =
            "jmdict_seq,kana,kanji,waller_definition\n100,がくせい,学生,student\n200,ある,,to be\n";
        let e = parse_list(text, 5).unwrap();
        assert_eq!(e.len(), 2);
        assert_eq!(e[0].seq.as_deref(), Some("100"));
        assert_eq!(e[0].written.as_deref(), Some("学生"));
        assert_eq!(e[1].written, None);
        assert_eq!(e[1].kana, "ある");
    }

    #[test]
    fn reads_list_with_expression_column_and_variants() {
        let text =
            "expression,reading,meaning,tags\n会う; 逢う,あう,to meet,N4\nあう,あう,to match,N4\n";
        let e = parse_list(text, 4).unwrap();
        assert_eq!(e[0].written.as_deref(), Some("会う"));
        assert_eq!(e[0].seq, None);
        // Biểu thức chỉ có kana thì coi như từ viết bằng kana.
        assert_eq!(e[1].written, None);
    }

    fn jm(json: &str) -> JmWord {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn resolves_by_seq_pair_and_reports_ambiguity() {
        let entry = |level: i64, seq: Option<&str>, written: Option<&str>, kana: &str| JlptEntry {
            level,
            line: 2,
            seq: seq.map(str::to_string),
            written: written.map(str::to_string),
            kana: kana.to_string(),
        };
        let entries = vec![
            entry(5, Some("1"), Some("学生"), "がくせい"),
            entry(4, None, Some("林"), "はやし"),
            entry(4, None, None, "あう"),
            entry(4, None, None, "ぬるぬる"),
        ];
        let wanted = Wanted::from_entries(&entries);
        let mut index = Index::default();
        for w in [
            r#"{"id":"1","kanji":[{"text":"学生"}],"kana":[{"text":"がくせい","appliesToKanji":["*"]}]}"#,
            r#"{"id":"2","kanji":[{"text":"林"}],"kana":[{"text":"はやし","appliesToKanji":["*"]}]}"#,
            r#"{"id":"3","kanji":[{"text":"会う"}],"kana":[{"text":"あう","appliesToKanji":["*"]}]}"#,
            r#"{"id":"4","kanji":[{"text":"合う"}],"kana":[{"text":"あう","appliesToKanji":["*"]}]}"#,
            r#"{"id":"5","kanji":[{"text":"森"}],"kana":[{"text":"もり","appliesToKanji":["*"]}]}"#,
        ] {
            index.offer(jm(w), &wanted);
        }
        assert_eq!(index.resolve(&entries[0]), Outcome::Matched("1".into()));
        assert_eq!(index.resolve(&entries[1]), Outcome::Matched("2".into()));
        assert_eq!(
            index.resolve(&entries[2]),
            Outcome::Ambiguous(vec!["3".into(), "4".into()])
        );
        assert_eq!(index.resolve(&entries[3]), Outcome::Unmatched);
        // Mục không ai cần thì không giữ.
        assert!(index.word("5").is_none());
    }

    #[test]
    fn seq_found_but_pair_differs_is_not_a_match() {
        let entry = |seq: &str, written: Option<&str>, kana: &str| JlptEntry {
            level: 5,
            line: 2,
            seq: Some(seq.to_string()),
            written: written.map(str::to_string),
            kana: kana.to_string(),
        };
        let entries = vec![
            entry("1", Some("木"), "き"),
            // Cùng số mục, cách đọc không có trong mục.
            entry("1", Some("木"), "もく"),
            // Cùng số mục, chữ viết không có trong mục.
            entry("1", Some("樹"), "き"),
            // Dòng ghi bằng kana: cách đọc có trong mục là đủ.
            entry("2", None, "ある"),
            entry("2", None, "あり"),
            // Số mục không có trong từ điển: khớp theo cặp.
            entry("99", Some("木"), "き"),
        ];
        let wanted = Wanted::from_entries(&entries);
        let mut index = Index::default();
        for w in [
            r#"{"id":"1","kanji":[{"text":"木"}],"kana":[{"text":"き","appliesToKanji":["*"]}]}"#,
            r#"{"id":"2","kanji":[{"text":"有る"}],"kana":[{"text":"ある","appliesToKanji":["*"]}]}"#,
        ] {
            index.offer(jm(w), &wanted);
        }
        let got: Vec<Outcome> = entries.iter().map(|e| index.resolve(e)).collect();
        assert_eq!(
            got,
            [
                Outcome::Matched("1".into()),
                Outcome::PairMismatch("1".into()),
                Outcome::PairMismatch("1".into()),
                Outcome::Matched("2".into()),
                Outcome::PairMismatch("2".into()),
                Outcome::Matched("1".into()),
            ]
        );
    }

    #[test]
    fn kanji_detection() {
        assert!(is_kanji('学'));
        assert!(!is_kanji('が'));
        assert!(!is_kanji('ア'));
        assert!(!is_kanji('々'));
        assert!(has_kanji("休む"));
        assert!(!has_kanji("ある"));
    }
}
