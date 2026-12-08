//! Nạp dữ liệu gốc thành đơn vị kiến thức và liên kết.
//!
//! Thứ tự: KANJIDIC2 (kanji) → KRADFILE (thành phần, liên kết kanji → thành phần) → Unihan
//! (âm Hán Việt) → danh sách JLPT đối chiếu JMdict (từ, liên kết từ → kanji) → xếp thứ tự từ.
//!
//! Trước khi nạp, đối chiếu SHA-256 của từng tệp với `VERSIONS.txt` (xem [`fingerprint`]): bộ
//! nguồn tải dở hoặc lẫn tệp cũ thì không nạp.
//!
//! Nạp là «tất cả hoặc không»: mọi nguồn nạp trong một giao dịch; chỉ cần một nguồn lỗi hoặc thiếu
//! phần bắt buộc thì huỷ cả giao dịch, kho giữ nguyên bản hợp lệ trước đó và phiên bản nguồn không
//! được ghi, nên lần khởi động sau sẽ nạp lại. Báo cáo của lần thất bại được lưu riêng để xem.
//!
//! Nạp lại an toàn: dùng UPSERT, chỉ cập nhật trường có `origin = 'source'`; không đụng thẻ ôn,
//! nhật ký trả lời, trạng thái mục hay bản sửa tay. Từ có trong kho nhưng không còn trong danh sách
//! đã đối chiếu (ví dụ do bộ nạp cũ nạp sai) không bị xoá mà bị đánh dấu `retired_at`: mất tư cách
//! bài mới và hàng đợi ôn, nhưng thẻ, nhật ký và trạng thái vẫn giữ.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

use anyhow::{anyhow, bail, Context, Result};
use chrono::{DateTime, Utc};
use rusqlite::Connection;
use serde::Serialize;

use super::coverage::{self, FIELD_UNIHAN};
use super::fingerprint;
use super::import_jlpt::{self, Index, Outcome, Wanted};
use super::import_jmdict::{self, JmWord};
use super::import_kanjidic::{self, KdChar};
use super::import_kradfile::{display_component, KradRoot};
use super::import_unihan;
use super::json_stream::for_each_in_array;
use super::{
    add_link, count_items, count_words, delete_meta, get_meta, ids_by_key, is_kanji,
    retire_missing, set_meta, set_source_field, upsert_item, ItemSpec, FIELD_KANJI_RANK,
    KIND_COMPONENT, KIND_KANJI, KIND_WORD, LANG_JA, LINK_COMPONENT, LINK_KANJI_IN_WORD,
    NO_FREQ_RANK,
};
use crate::db;

/// Báo cáo của lần nạp thành công gần nhất.
pub const META_REPORT: &str = "import_report";
/// Dấu của lần nạp thành công gần nhất: bản bộ nạp kèm nội dung `VERSIONS.txt` (xem [`stamp`]).
/// Không có khi lần nạp đó không có `VERSIONS.txt`.
pub const META_VERSION: &str = "sources_version";
/// Bản bộ nạp ([`IMPORTER_REVISION`]) của lần nạp thành công gần nhất, lưu riêng để so được cả
/// khi thư mục nguồn không có `VERSIONS.txt`.
pub const META_IMPORTER: &str = "importer_revision";
/// Bản của bộ nạp. Tăng số này khi đổi cách nạp (đối chiếu, xếp thứ tự, đánh dấu mục…) để kho
/// tạo bằng bộ nạp cũ được nạp lại một lần, kể cả khi dữ liệu gốc không đổi.
/// - 1, 2: ticket #30 vòng 1–2 (chưa ghi số này).
/// - 3: kiểm đủ năm cấp JLPT; đánh dấu từ không còn trong danh sách đã đối chiếu. Từ vòng 4 số
///   này được lưu riêng ở [`META_IMPORTER`]; kho của vòng 3 chỉ có nó ở dòng đầu [`META_VERSION`].
pub const IMPORTER_REVISION: u32 = 3;
/// Năm cấp JLPT phải có trong mỗi lần nạp (N5 … N1).
pub const JLPT_LEVELS: [i64; 5] = [5, 4, 3, 2, 1];
/// Báo cáo của lần nạp thất bại gần nhất (xoá khi nạp thành công).
pub const META_LAST_FAILURE: &str = "import_last_failure";

/// Số ví dụ dòng không khớp hoặc mơ hồ giữ lại cho mỗi cấp.
const MAX_EXAMPLES: usize = 15;
/// Tệp mà một bộ nguồn có dấu vân tay bắt buộc phải liệt kê (ngoài ra phải có ít nhất một tệp
/// trong `unihan/`).
const REQUIRED_FILES: [&str; 8] = [
    "jmdict-eng.json",
    "kanjidic2-all.json",
    "kradfile.json",
    "jlpt/n5.csv",
    "jlpt/n4.csv",
    "jlpt/n3.csv",
    "jlpt/n2.csv",
    "jlpt/n1.csv",
];
const VERSIONS_FILE: &str = "VERSIONS.txt";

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
        self.dir.join("kanjidic2-all.json")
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
        self.dir.join(VERSIONS_FILE)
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
    /// Dòng có số mục JMdict nhưng mục đó không chứa cặp chữ–âm của dòng.
    pub mismatched: usize,
    /// Phần trăm dòng khớp đúng cặp chữ–âm (`matched / listed`).
    pub match_percent: f64,
    pub unmatched_examples: Vec<String>,
    pub ambiguous_examples: Vec<String>,
    pub mismatched_examples: Vec<String>,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct ImportReport {
    pub sources_version: Option<String>,
    /// Số tệp đã đối chiếu đúng SHA-256 với `VERSIONS.txt` (0 khi thư mục nguồn không có tệp đó).
    pub fingerprints_checked: usize,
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
    /// Từ có trong kho nhưng không còn trong danh sách đã đối chiếu, vừa bị đánh dấu ở lần nạp này
    /// (giữ thẻ, nhật ký và trạng thái; không vào hàng đợi ôn).
    pub words_retired: usize,
    /// Lỗi làm lần nạp thất bại. Lần nạp thành công thì danh sách này rỗng.
    pub errors: Vec<String>,
}

/// Lần nạp không đủ: giao dịch đã bị huỷ, kho giữ nguyên bản trước đó.
#[derive(Debug)]
pub struct ImportFailed {
    pub report: ImportReport,
}

impl std::fmt::Display for ImportFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "nạp dữ liệu gốc thất bại, giữ nguyên kho cũ: {}",
            self.report.errors.join("; ")
        )
    }
}

impl std::error::Error for ImportFailed {}

/// Dấu ghi vào [`META_VERSION`] khi nạp thành công: bản bộ nạp và nội dung `VERSIONS.txt`.
/// `None` khi không có `VERSIONS.txt`.
pub fn stamp(paths: &SourcePaths) -> Option<String> {
    paths
        .version()
        .map(|v| format!("importer {IMPORTER_REVISION}\n{v}"))
}

/// Bản bộ nạp của lần nạp thành công gần nhất: lấy ở [`META_IMPORTER`]; kho của vòng 3 thì lấy ở
/// dòng đầu `importer N` của [`META_VERSION`]; kho cũ hơn không có số này.
pub fn stored_importer_revision(conn: &Connection) -> Result<Option<u32>> {
    if let Some(v) = get_meta(conn, META_IMPORTER)? {
        return Ok(v.trim().parse().ok());
    }
    Ok(get_meta(conn, META_VERSION)?.and_then(|s| {
        s.lines()
            .next()?
            .strip_prefix("importer ")?
            .trim()
            .parse()
            .ok()
    }))
}

/// Cần nạp (khi có thư mục nguồn) nếu:
/// - kho còn trống (không có kanji, hoặc không có từ N5 thông dụng nào để ôn);
/// - bản bộ nạp của lần nạp gần nhất khác [`IMPORTER_REVISION`], xét riêng, không phụ thuộc
///   `VERSIONS.txt` (kho tạo bằng bộ nạp cũ được nạp lại một lần, kể cả khi thiếu tệp đó);
/// - dấu hiện tại ([`stamp`]) khác dấu đã lưu, kể cả khi `VERSIONS.txt` vừa xuất hiện hay vừa mất.
pub fn needs_import(conn: &Connection, paths: &SourcePaths) -> Result<bool> {
    if !paths.dir.is_dir() {
        return Ok(false);
    }
    let incomplete = count_items(conn, KIND_KANJI)? == 0 || count_words(conn, 5, true)? == 0;
    if incomplete || stored_importer_revision(conn)? != Some(IMPORTER_REVISION) {
        return Ok(true);
    }
    Ok(get_meta(conn, META_VERSION)? != stamp(paths))
}

/// Đối chiếu bộ nguồn với dấu vân tay trong `VERSIONS.txt`. Trả về số tệp khớp, hoặc danh sách
/// vấn đề. Không có `VERSIONS.txt` (bộ nguồn tự đặt tay) thì không có gì để đối chiếu: trả 0.
/// Có `VERSIONS.txt` thì phải đủ: có dấu cho mọi tệp bắt buộc, mọi tệp trong thư mục (trừ tệp ẩn)
/// đều có dấu, và mọi dấu đều khớp. `VERSIONS.txt` không có dòng `sha256:` nào (script bị ngắt
/// giữa chừng, hoặc do script cũ ghi) cũng tính là không đủ.
pub fn verify_fingerprints(paths: &SourcePaths) -> std::result::Result<usize, Vec<String>> {
    let Some(text) = paths.version() else {
        return Ok(0);
    };
    let listed = fingerprint::parse_lines(&text).map_err(|e| vec![format!("{e:#}")])?;
    if listed.is_empty() {
        return Err(vec![format!(
            "{VERSIONS_FILE} không có dòng {} nào: bộ nguồn chưa tải xong hoặc do script cũ ghi",
            fingerprint::LINE_PREFIX
        )]);
    }
    let mut problems = Vec::new();
    for req in REQUIRED_FILES {
        if !listed.contains_key(req) {
            problems.push(format!("{VERSIONS_FILE} thiếu dấu của {req}"));
        }
    }
    if !listed.keys().any(|p| p.starts_with("unihan/")) {
        problems.push(format!("{VERSIONS_FILE} thiếu dấu của tệp Unihan nào"));
    }
    let present = match fingerprint::list_files(&paths.dir, VERSIONS_FILE) {
        Ok(files) => files,
        Err(e) => return Err(vec![format!("{e:#}")]),
    };
    for file in &present {
        if !listed.contains_key(file) {
            problems.push(format!("tệp {file} không có trong {VERSIONS_FILE}"));
        }
    }
    let mut matched = 0;
    for (file, want) in &listed {
        if !present.contains(file) {
            problems.push(format!("thiếu tệp {file} (có dấu trong {VERSIONS_FILE})"));
            continue;
        }
        match fingerprint::sha256_file(&paths.dir.join(file)) {
            Ok(got) if &got == want => matched += 1,
            Ok(_) => problems.push(format!(
                "tệp {file} khác SHA-256 ghi trong {VERSIONS_FILE} (tải dở hoặc lẫn bản khác)"
            )),
            Err(e) => problems.push(format!("{e:#}")),
        }
    }
    if problems.is_empty() {
        Ok(matched)
    } else {
        Err(problems)
    }
}

/// Các phần bắt buộc mà một lần nạp phải có; thiếu phần nào thì coi là thất bại.
fn missing_parts(rep: &ImportReport) -> Vec<String> {
    let mut out = Vec::new();
    if rep.kanji == 0 {
        out.push("KANJIDIC2: không nạp được chữ nào".to_string());
    }
    if rep.components == 0 {
        out.push("KRADFILE: không nạp được thành phần nào".to_string());
    }
    if rep.unihan_lines == 0 {
        out.push("Unihan: không có dòng kVietnamese nào".to_string());
    }
    if rep.words_n5_common == 0 {
        out.push("JLPT/JMdict: không có từ N5 thông dụng nào".to_string());
    }
    // Mỗi cấp phải có danh sách và có dòng khớp JMdict; thiếu một cấp thì không ghi nhận lần nạp,
    // để lần khởi động sau (khi đã bổ sung tệp) thử lại với cùng phiên bản nguồn.
    for level in JLPT_LEVELS {
        let stats = rep.jlpt.iter().find(|s| s.level == level);
        let listed = stats.map_or(0, |s| s.listed);
        let matched = stats.map_or(0, |s| s.matched);
        if listed == 0 {
            out.push(format!("JLPT N{level}: danh sách không có dòng nào"));
        } else if matched == 0 {
            out.push(format!(
                "JLPT N{level}: không dòng nào khớp JMdict ({listed} dòng)"
            ));
        }
    }
    out
}

/// Nạp mọi nguồn trong một giao dịch. Chỉ ghi nhận (commit, lưu phiên bản) khi dấu vân tay khớp
/// ([`verify_fingerprints`]) và mọi nguồn nạp đủ; nếu không, huỷ giao dịch, lưu báo cáo thất bại vào [`META_LAST_FAILURE`] và trả lỗi
/// [`ImportFailed`].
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
    // Vẫn chạy các bước nạp khi dấu vân tay sai (rồi huỷ), để báo cáo thất bại đủ mọi vấn đề.
    let fingerprint_errors: Vec<String> = match verify_fingerprints(paths) {
        Ok(n) => {
            rep.fingerprints_checked = n;
            Vec::new()
        }
        Err(problems) => problems
            .into_iter()
            .map(|p| format!("Dấu vân tay: {p}"))
            .collect(),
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
    match words_step(&tx, paths, &now_s, &mut rep) {
        Ok(placed) => {
            if let Err(e) = rank_words(&tx, &placed, &now_s) {
                rep.errors.push(format!("Xếp thứ tự từ: {e:#}"));
            }
            let keep: HashSet<i64> = placed.iter().map(|p| p.id).collect();
            match retire_missing(&tx, LANG_JA, KIND_WORD, &keep, &now_s) {
                Ok(n) => rep.words_retired = n,
                Err(e) => rep.errors.push(format!("Đánh dấu từ cũ: {e:#}")),
            }
        }
        Err(e) => rep.errors.push(format!("JLPT/JMdict: {e:#}")),
    }
    if rep.errors.is_empty() {
        rep.errors = missing_parts(&rep);
    }
    rep.errors.splice(0..0, fingerprint_errors);
    rep.finished_at = db::ts(Utc::now());

    if !rep.errors.is_empty() {
        tx.rollback()?;
        for err in &rep.errors {
            tracing::error!("nạp dữ liệu: {err}");
        }
        set_meta(
            conn,
            META_LAST_FAILURE,
            &serde_json::to_string(&rep)?,
            &now_s,
        )?;
        return Err(anyhow!(ImportFailed { report: rep }));
    }

    set_meta(&tx, META_REPORT, &serde_json::to_string(&rep)?, &now_s)?;
    match stamp(paths) {
        Some(v) => set_meta(&tx, META_VERSION, &v, &now_s)?,
        None => delete_meta(&tx, META_VERSION)?,
    }
    set_meta(&tx, META_IMPORTER, &IMPORTER_REVISION.to_string(), &now_s)?;
    delete_meta(&tx, META_LAST_FAILURE)?;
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
            add_link(
                conn,
                kanji_id,
                comp_id,
                LINK_COMPONENT,
                Some(pos as i64),
                now,
            )?;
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

/// Một từ đã nạp, để xếp thứ tự học sau khi nạp xong.
#[derive(Debug, Clone)]
struct Placed {
    id: i64,
    level: i64,
    /// Vị trí của dòng trong danh sách JLPT của cấp đó.
    list_pos: usize,
    written: String,
}

fn words_step(
    conn: &Connection,
    paths: &SourcePaths,
    now: &str,
    rep: &mut ImportReport,
) -> Result<Vec<Placed>> {
    let entries = import_jlpt::load_dir(&paths.jlpt_dir())?;
    if entries.is_empty() {
        bail!(
            "không có danh sách JLPT trong {}",
            paths.jlpt_dir().display()
        );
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
    let mut placed = Vec::new();

    for e in &entries {
        let st = stats.entry(e.level).or_insert_with(|| LevelStats {
            level: e.level,
            ..Default::default()
        });
        st.listed += 1;
        let list_pos = st.listed;
        let form = match index.resolve(e) {
            Outcome::Matched(seq) => index
                .word(&seq)
                .and_then(|w| import_jmdict::form_for(w, e.written.as_deref(), &e.kana))
                .map(|f| (seq, f)),
            Outcome::Unmatched => None,
            Outcome::Ambiguous(seqs) => {
                st.ambiguous += 1;
                if st.ambiguous_examples.len() < MAX_EXAMPLES {
                    st.ambiguous_examples.push(format!(
                        "{} → JMdict {}",
                        e.label(),
                        seqs.join(", ")
                    ));
                }
                continue;
            }
            Outcome::PairMismatch(seq) => {
                st.mismatched += 1;
                if st.mismatched_examples.len() < MAX_EXAMPLES {
                    st.mismatched_examples
                        .push(format!("{} ≠ JMdict {seq}", e.label()));
                }
                continue;
            }
        };
        let Some((seq, form)) = form else {
            st.unmatched += 1;
            if st.unmatched_examples.len() < MAX_EXAMPLES {
                st.unmatched_examples.push(e.label());
            }
            continue;
        };
        // Chỉ tính khớp khi đã có đúng cặp chữ–âm trong mục JMdict.
        st.matched += 1;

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
                add_link(
                    conn,
                    id,
                    kanji_id,
                    LINK_KANJI_IN_WORD,
                    Some(pos as i64),
                    now,
                )?;
                rep.word_kanji_links += 1;
            }
        }

        rep.words += 1;
        if e.level == 5 && form.common {
            rep.words_n5_common += 1;
        }
        placed.push(Placed {
            id,
            level: e.level,
            list_pos,
            written: form.written,
        });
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
    Ok(placed)
}

/// Từ của một cấp: (id, vị trí trong danh sách, hạng chữ Hán) cho từ có chữ Hán và
/// (id, vị trí trong danh sách) cho từ chỉ có kana.
type LevelWords = (Vec<(i64, usize, i64)>, Vec<(i64, usize)>);

/// Xếp thứ tự học trong từng cấp JLPT. Quy tắc đã chốt thay cho «tần suất từ của JMdict» (ticket
/// #30, ý 16#2; lý do ở `docs/architecture.md`, mục «Dữ liệu Mốc 1»): bản JSON đã ghim của
/// jmdict-simplified không có nhãn tần suất từ, nên dùng hạng tần suất chữ của KANJIDIC2:
/// - từ có chữ Hán: theo hạng tần suất KANJIDIC2 của chữ Hán ít gặp nhất trong từ (chữ không có
///   hạng tính là [`NO_FREQ_RANK`]), cùng hạng thì theo thứ tự danh sách JLPT;
/// - từ chỉ có kana: giữ thứ tự danh sách JLPT và chèn xen đều giữa các từ có chữ Hán theo tỉ lệ
///   (xem [`interleave`]), không dồn lên đầu.
///
/// Ghi `sort_rank` = vị trí (từ 1) trong cấp, và trường `kanji_rank` cho từ có chữ Hán.
fn rank_words(conn: &Connection, placed: &[Placed], now: &str) -> Result<()> {
    let mut freq: HashMap<String, Option<i64>> = HashMap::new();
    {
        let mut stmt = conn
            .prepare("SELECT key, sort_rank FROM knowledge_item WHERE lang = ?1 AND kind = ?2")?;
        let rows = stmt.query_map(rusqlite::params![LANG_JA, KIND_KANJI], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?))
        })?;
        for row in rows {
            let (k, v) = row?;
            freq.insert(k, v);
        }
    }
    let mut by_level: BTreeMap<i64, LevelWords> = BTreeMap::new();
    for p in placed {
        let ranks: Vec<i64> = p
            .written
            .chars()
            .filter(|c| is_kanji(*c))
            .map(|c| {
                freq.get(&c.to_string())
                    .copied()
                    .flatten()
                    .unwrap_or(NO_FREQ_RANK)
            })
            .collect();
        let (with_kanji, kana) = by_level.entry(p.level).or_default();
        match ranks.into_iter().max() {
            Some(r) => with_kanji.push((p.id, p.list_pos, r)),
            None => kana.push((p.id, p.list_pos)),
        }
    }
    let mut update = conn.prepare("UPDATE knowledge_item SET sort_rank = ?2 WHERE id = ?1")?;
    for (_, (mut with_kanji, mut kana)) in by_level {
        with_kanji.sort_by_key(|&(_, pos, rank)| (rank, pos));
        kana.sort_by_key(|&(_, pos)| pos);
        for &(id, _, rank) in &with_kanji {
            set_source_field(
                conn,
                id,
                FIELD_KANJI_RANK,
                &rank.to_string(),
                "kanjidic2",
                now,
            )?;
        }
        let order = interleave(
            with_kanji.into_iter().map(|(id, _, _)| id).collect(),
            kana.into_iter().map(|(id, _)| id).collect(),
        );
        for (i, id) in order.into_iter().enumerate() {
            update.execute(rusqlite::params![id, i as i64 + 1])?;
        }
    }
    Ok(())
}

/// Trộn hai danh sách đã xếp, giữ thứ tự trong mỗi danh sách và rải danh sách `b` đều giữa `a`:
/// phần tử thứ i của danh sách dài n đứng ở mốc (i + 0,5) / n; cùng mốc thì `a` trước.
pub(crate) fn interleave<T>(a: Vec<T>, b: Vec<T>) -> Vec<T> {
    let (na, nb) = (a.len(), b.len());
    let mut out = Vec::with_capacity(na + nb);
    let mut a = a.into_iter().peekable();
    let mut b = b.into_iter().peekable();
    let (mut ia, mut ib) = (0usize, 0usize);
    loop {
        let take_a = match (a.peek().is_some(), b.peek().is_some()) {
            (false, false) => break,
            (true, false) => true,
            (false, true) => false,
            // (ia + 0,5) / na <= (ib + 0,5) / nb, nhân chéo để khỏi dùng số thực.
            (true, true) => (2 * ia + 1) * nb <= (2 * ib + 1) * na,
        };
        if take_a {
            out.extend(a.next());
            ia += 1;
        } else {
            out.extend(b.next());
            ib += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::interleave;

    #[test]
    fn interleave_spreads_short_list_evenly() {
        let out = interleave(vec!["A1", "A2", "A3", "A4"], vec!["b1", "b2"]);
        assert_eq!(out, ["A1", "b1", "A2", "A3", "b2", "A4"]);
        let out = interleave(vec!["A1", "A2", "A3", "A4", "A5", "A6"], vec!["b1"]);
        assert_eq!(out, ["A1", "A2", "A3", "b1", "A4", "A5", "A6"]);
        assert_eq!(interleave(Vec::<i32>::new(), vec![1, 2]), [1, 2]);
        assert_eq!(interleave(vec![1, 2], Vec::new()), [1, 2]);
    }
}
