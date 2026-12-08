//! Nạp dữ liệu gốc thành đơn vị kiến thức và liên kết.
//!
//! Thứ tự: KANJIDIC2 (kanji) → KRADFILE (thành phần, liên kết kanji → thành phần) → Unihan
//! (âm Hán Việt) → danh sách JLPT đối chiếu JMdict (từ, liên kết từ → kanji) → xếp hạng từ.
//!
//! Nạp lại an toàn: dùng UPSERT, chỉ cập nhật trường có `origin = 'source'`; không đụng thẻ ôn,
//! nhật ký trả lời, trạng thái mục hay bản sửa tay.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

use anyhow::{bail, Context, Result};
use chrono::{DateTime, Utc};
use rusqlite::Connection;
use serde::Serialize;

use super::coverage::{self, FIELD_UNIHAN};
use super::import_jlpt::{self, Index, Outcome, Wanted};
use super::import_jmdict::{self, JmWord};
use super::import_kanjidic::{self, KdChar};
use super::import_kradfile::{display_component, KradRoot};
use super::import_unihan;
use super::json_stream::for_each_in_array;
use super::{
    add_link, count_items, get_meta, ids_by_key, is_kanji, set_meta, set_source_field,
    upsert_item, ItemSpec, KIND_COMPONENT, KIND_KANJI, KIND_WORD, LANG_JA, LINK_COMPONENT,
    LINK_KANJI_IN_WORD, NO_FREQ_RANK,
};
use crate::db;

pub const META_REPORT: &str = "import_report";
pub const META_VERSION: &str = "sources_version";

/// Số ví dụ dòng không khớp hoặc mơ hồ giữ lại cho mỗi cấp.
const MAX_EXAMPLES: usize = 15;

/// Vị trí các tệp dữ liệu gốc (tên tệp do `scripts/fetch-sources.sh` đặt).
#[derive(Debug, Clone)]
pub struct SourcePaths {
    pub dir: PathBuf,
}

impl SourcePaths {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }
    pub fn jmdict(&self) -> PathBuf {
        self.dir.join("jmdict-eng.json")
    }
    pub fn kanjidic(&self) -> PathBuf {
        self.dir.join("kanjidic2-en.json")
    }
    pub fn kradfile(&self) -> PathBuf {
        self.dir.join("kradfile.json")
    }
    pub fn jlpt_dir(&self) -> PathBuf {
        self.dir.join("jlpt")
    }
    pub fn unihan_dir(&self) -> PathBuf {
        self.dir.join("unihan")
    }
    pub fn versions_file(&self) -> PathBuf {
        self.dir.join("VERSIONS.txt")
    }
    /// Nội dung `VERSIONS.txt`: ghi URL và phiên bản của từng nguồn đã tải.
    pub fn version(&self) -> Option<String> {
        fs::read_to_string(self.versions_file())
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct LevelStats {
    pub level: i64,
    pub listed: usize,
    pub matched: usize,
    pub unmatched: usize,
    pub ambiguous: usize,
    pub match_percent: f64,
    pub unmatched_examples: Vec<String>,
    pub ambiguous_examples: Vec<String>,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct ImportReport {
    pub sources_version: Option<String>,
    pub started_at: String,
    pub finished_at: String,
    pub kanji: usize,
    pub kanji_joyo: usize,
    pub kanji_with_kanjidic2_vietnam: usize,
    pub components: usize,
    pub component_links: usize,
    pub kradfile_unknown_kanji: usize,
    pub unihan_lines: usize,
    pub unihan_matched: usize,
    pub jlpt: Vec<LevelStats>,
    pub words: usize,
    pub words_n5_common: usize,
    pub word_kanji_links: usize,
    /// Dòng JLPT trùng một từ đã nạp ở cấp dễ hơn.
    pub duplicates: usize,
    /// Dòng JLPT mà chữ viết hoặc cách đọc không có nguyên dạng trong mục JMdict đã khớp.
    pub written_mismatch: usize,
    pub errors: Vec<String>,
}

/// Cần nạp khi kho còn trống, hoặc khi `VERSIONS.txt` khác lần nạp trước.
pub fn needs_import(conn: &Connection, paths: &SourcePaths) -> Result<bool> {
    if !paths.dir.is_dir() {
        return Ok(false);
    }
    let empty = count_items(conn, KIND_KANJI)? == 0 && count_items(conn, KIND_WORD)? == 0;
    if empty {
        return Ok(true);
    }
    let current = paths.version();
    Ok(current.is_some() && get_meta(conn, META_VERSION)? != current)
}

/// Nạp mọi nguồn trong một giao dịch. Lỗi của một nguồn được ghi vào báo cáo, các nguồn khác vẫn nạp.
pub fn import_all(
    conn: &mut Connection,
    paths: &SourcePaths,
    now: DateTime<Utc>,
) -> Result<ImportReport> {
    let now_s = db::ts(now);
    let mut rep = ImportReport {
        sources_version: paths.version(),
        started_at: now_s.clone(),
        ..Default::default()
    };
    let tx = conn.transaction()?;

    if let Err(e) = kanjidic_step(&tx, paths, &now_s, &mut rep) {
        rep.errors.push(format!("KANJIDIC2: {e:#}"));
    }
    if let Err(e) = kradfile_step(&tx, paths, &now_s, &mut rep) {
        rep.errors.push(format!("KRADFILE: {e:#}"));
    }
    if let Err(e) = unihan_step(&tx, paths, &now_s, &mut rep) {
        rep.errors.push(format!("Unihan: {e:#}"));
    }
    if let Err(e) = words_step(&tx, paths, &now_s, &mut rep) {
        rep.errors.push(format!("JLPT/JMdict: {e:#}"));
    }
    rank_words(&tx)?;

    for err in &rep.errors {
        tracing::warn!("nạp dữ liệu: {err}");
    }
    rep.finished_at = db::ts(Utc::now());
    set_meta(&tx, META_REPORT, &serde_json::to_string(&rep)?, &now_s)?;
    if let Some(v) = &rep.sources_version {
        set_meta(&tx, META_VERSION, v, &now_s)?;
    }
    tx.commit()?;

    let cov = coverage::coverage_for_field(conn, FIELD_UNIHAN)?;
    for c in &cov {
        tracing::info!(
            "độ phủ Unihan ({}): {}/{} = {}%",
            c.label,
            c.covered,
            c.total,
            c.percent
        );
    }
    Ok(rep)
}

fn read(path: &std::path::Path) -> Result<Vec<u8>> {
    fs::read(path).with_context(|| format!("không đọc được {}", path.display()))
}

fn kanjidic_step(
    conn: &Connection,
    paths: &SourcePaths,
    now: &str,
    rep: &mut ImportReport,
) -> Result<()> {
    let bytes = read(&paths.kanjidic())?;
    let found = for_each_in_array::<KdChar, _>(&bytes, "characters", |c| {
        let stored = import_kanjidic::store(conn, &c, now)?;
        rep.kanji += 1;
        if stored.joyo {
            rep.kanji_joyo += 1;
        }
        if stored.has_vietnam {
            rep.kanji_with_kanjidic2_vietnam += 1;
        }
        Ok(())
    })?;
    if !found {
        bail!("không thấy mảng `characters`");
    }
    Ok(())
}

fn kradfile_step(
    conn: &Connection,
    paths: &SourcePaths,
    now: &str,
    rep: &mut ImportReport,
) -> Result<()> {
    let bytes = read(&paths.kradfile())?;
    let root: KradRoot = serde_json::from_slice(&bytes).context("KRADFILE sai khuôn")?;
    let kanji_ids = ids_by_key(conn, LANG_JA, KIND_KANJI)?;
    let mut comp_ids: HashMap<String, i64> = HashMap::new();
    let mut entries: Vec<(String, Vec<String>)> = root.kanji.into_iter().collect();
    entries.sort();
    for (kanji, parts) in entries {
        let Some(&kanji_id) = kanji_ids.get(&kanji) else {
            rep.kradfile_unknown_kanji += 1;
            continue;
        };
        for (pos, raw) in parts.iter().enumerate() {
            let shown = display_component(raw);
            if shown.is_empty() {
                continue;
            }
            let comp_id = match comp_ids.get(&shown) {
                Some(&id) => id,
                None => {
                    let id = upsert_item(
                        conn,
                        &ItemSpec {
                            lang: LANG_JA,
                            kind: KIND_COMPONENT,
                            key: &shown,
                            jlpt_level: None,
                            is_common: false,
                            sort_rank: None,
                            source_ref: None,
                        },
                        now,
                    )?;
                    if shown != raw.trim() {
                        set_source_field(conn, id, "kradfile_raw", raw.trim(), "kradfile", now)?;
                    }
                    comp_ids.insert(shown.clone(), id);
                    id
                }
            };
            add_link(conn, kanji_id, comp_id, LINK_COMPONENT, Some(pos as i64), now)?;
            rep.component_links += 1;
        }
    }
    rep.components = comp_ids.len();
    Ok(())
}

fn unihan_step(
    conn: &Connection,
    paths: &SourcePaths,
    now: &str,
    rep: &mut ImportReport,
) -> Result<()> {
    let dir = paths.unihan_dir();
    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
        .with_context(|| format!("không đọc được thư mục {}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .collect();
    files.sort();
    if files.is_empty() {
        bail!("không có tệp .txt trong {}", dir.display());
    }
    let kanji_ids = ids_by_key(conn, LANG_JA, KIND_KANJI)?;
    for file in files {
        let text = fs::read_to_string(&file)
            .with_context(|| format!("không đọc được {}", file.display()))?;
        for (ch, readings) in import_unihan::parse_kvietnamese(&text) {
            rep.unihan_lines += 1;
            if let Some(&id) = kanji_ids.get(&ch.to_string()) {
                let value = serde_json::to_string(&readings)?;
                set_source_field(conn, id, FIELD_UNIHAN, &value, "unihan", now)?;
                rep.unihan_matched += 1;
            }
        }
    }
    Ok(())
}

fn words_step(
    conn: &Connection,
    paths: &SourcePaths,
    now: &str,
    rep: &mut ImportReport,
) -> Result<()> {
    let entries = import_jlpt::load_dir(&paths.jlpt_dir())?;
    if entries.is_empty() {
        bail!("không có danh sách JLPT trong {}", paths.jlpt_dir().display());
    }
    let wanted = Wanted::from_entries(&entries);
    let mut index = Index::default();
    {
        let bytes = read(&paths.jmdict())?;
        let found = for_each_in_array::<JmWord, _>(&bytes, "words", |w| {
            index.offer(w, &wanted);
            Ok(())
        })?;
        if !found {
            bail!("không thấy mảng `words` trong JMdict");
        }
    }

    let kanji_ids = ids_by_key(conn, LANG_JA, KIND_KANJI)?;
    let mut stats: BTreeMap<i64, LevelStats> = BTreeMap::new();
    let mut seen: HashSet<(String, String)> = HashSet::new();

    for e in &entries {
        let st = stats.entry(e.level).or_insert_with(|| LevelStats {
            level: e.level,
            ..Default::default()
        });
        st.listed += 1;
        let seq = match index.resolve(e) {
            Outcome::Matched(seq) => seq,
            Outcome::Unmatched => {
                st.unmatched += 1;
                if st.unmatched_examples.len() < MAX_EXAMPLES {
                    st.unmatched_examples.push(e.label());
                }
                continue;
            }
            Outcome::Ambiguous(seqs) => {
                st.ambiguous += 1;
                if st.ambiguous_examples.len() < MAX_EXAMPLES {
                    st.ambiguous_examples
                        .push(format!("{} → JMdict {}", e.label(), seqs.join(", ")));
                }
                continue;
            }
        };
        let Some(word) = index.word(&seq) else {
            st.unmatched += 1;
            continue;
        };
        st.matched += 1;

        let form = import_jmdict::choose_form(word, e.written.as_deref(), &e.kana);
        if form.mismatch {
            rep.written_mismatch += 1;
        }
        if !seen.insert((form.written.clone(), form.reading.clone())) {
            rep.duplicates += 1;
            continue;
        }

        let key = format!("{}|{}", form.written, form.reading);
        let source_ref = format!("jmdict:{seq}");
        let id = upsert_item(
            conn,
            &ItemSpec {
                lang: LANG_JA,
                kind: KIND_WORD,
                key: &key,
                jlpt_level: Some(e.level),
                is_common: form.common,
                sort_rank: None,
                source_ref: Some(&source_ref),
            },
            now,
        )?;
        set_source_field(conn, id, "written", &form.written, "jmdict", now)?;
        set_source_field(conn, id, "reading", &form.reading, "jmdict", now)?;
        if !form.meanings.is_empty() {
            let meanings = serde_json::to_string(&form.meanings)?;
            set_source_field(conn, id, "meanings_en", &meanings, "jmdict", now)?;
        }

        let mut linked: HashSet<char> = HashSet::new();
        for (pos, ch) in form.written.chars().enumerate() {
            if !is_kanji(ch) || !linked.insert(ch) {
                continue;
            }
            if let Some(&kanji_id) = kanji_ids.get(&ch.to_string()) {
                add_link(conn, id, kanji_id, LINK_KANJI_IN_WORD, Some(pos as i64), now)?;
                rep.word_kanji_links += 1;
            }
        }

        rep.words += 1;
        if e.level == 5 && form.common {
            rep.words_n5_common += 1;
        }
    }

    // N5 trước, N1 sau.
    rep.jlpt = stats
        .into_values()
        .rev()
        .map(|mut s| {
            s.match_percent = coverage::percent(s.matched as i64, s.listed as i64);
            s
        })
        .collect();
    Ok(())
}

/// Hạng của từ = hạng tần suất (KANJIDIC2) của chữ Hán ít gặp nhất trong từ; từ không có
/// chữ Hán xếp hạng 0. Chữ không có hạng tính là [`NO_FREQ_RANK`].
fn rank_words(conn: &Connection) -> Result<()> {
    conn.execute(
        "UPDATE knowledge_item SET sort_rank = COALESCE((
             SELECT MAX(COALESCE(k.sort_rank, ?1))
             FROM link l JOIN knowledge_item k ON k.id = l.to_id
             WHERE l.from_id = knowledge_item.id AND l.kind = 'kanji_in_word'
         ), CASE WHEN EXISTS (
             SELECT 1 FROM item_field f
             WHERE f.item_id = knowledge_item.id AND f.field = 'written'
               AND f.value <> (SELECT r.value FROM item_field r
                               WHERE r.item_id = knowledge_item.id AND r.field = 'reading')
         ) THEN ?1 ELSE 0 END)
         WHERE kind = 'word' AND lang = ?2",
        rusqlite::params![NO_FREQ_RANK, LANG_JA],
    )?;
    Ok(())
}
