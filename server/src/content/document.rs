//! Tài liệu sếp nhập (dán chữ, file text, PDF có chữ): chuẩn hoá chữ, cắt đoạn, lưu ứng viên AI rút
//! được (đã đối chiếu từ điển), nối mục với tài liệu nguồn.
//!
//! Tài liệu là một mục `knowledge_item` loại `document` (khoá `doc:<id>`) để nối với từ và mẫu ngữ
//! pháp bằng bảng liên kết chung: liên kết `source_document` đi từ mục tới tài liệu. Nội dung tài
//! liệu nằm ở bảng `document`, các đoạn ở `document_chunk`, ứng viên ở `document_candidate`.
//!
//! Đoạn văn của tài liệu không bao giờ thành thẻ ôn; chỉ mục sếp chọn mới vào lịch ôn (việc của
//! `planner`).

use std::collections::HashSet;

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use super::dictionary::DictForm;
use super::{
    add_link, add_link_with_origin, is_kanji, item_id, set_source_field, KIND_DOCUMENT, KIND_KANJI,
    KIND_WORD, LANG_JA, LINK_KANJI_IN_WORD, LINK_SOURCE_DOCUMENT, ORIGIN_MANUAL,
};

/// Số ký tự tối đa của một tài liệu (sau khi chuẩn hoá).
pub const MAX_DOC_CHARS: usize = 100_000;
/// Cỡ đoạn mục tiêu khi cắt tài liệu dài (cắt ở cuối câu).
pub const CHUNK_CHARS: usize = 1200;
/// Độ dài tối đa của tên tài liệu.
pub const MAX_TITLE_CHARS: usize = 120;
/// Tên tự đặt (lấy từ câu đầu) dài tối đa chừng này ký tự.
const AUTO_TITLE_CHARS: usize = 40;

pub const SOURCE_PASTE: &str = "paste";
pub const SOURCE_TEXT: &str = "text";
pub const SOURCE_PDF: &str = "pdf";

pub const CANDIDATE_WORD: &str = "word";
pub const CANDIDATE_GRAMMAR: &str = "grammar";

/// `dict_status` của ứng viên.
pub const STATUS_MATCH: &str = "match";
pub const STATUS_READING_MISMATCH: &str = "reading_mismatch";
pub const STATUS_NOT_FOUND: &str = "not_found";
pub const STATUS_LISTED: &str = "listed";
pub const STATUS_UNLISTED: &str = "unlisted";

// ---------------------------------------------------------------------------------------------
// Chuẩn hoá và cắt đoạn

/// Chuẩn hoá chữ: bỏ BOM, đổi xuống dòng về `\n`, bỏ ký tự điều khiển (tab và form feed thành
/// khoảng trắng hoặc xuống dòng), bỏ khoảng trắng cuối dòng, gộp quá hai dòng trống liền nhau.
pub fn normalize(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut cleaned = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\u{feff}' => {}
            '\n' => cleaned.push('\n'),
            '\u{0c}' => cleaned.push('\n'),
            '\t' => cleaned.push(' '),
            c if c.is_control() => {}
            c => cleaned.push(c),
        }
    }
    let mut out = String::with_capacity(cleaned.len());
    let mut blank_run = 0;
    for line in cleaned.split('\n') {
        let line = line.trim_end();
        if line.trim().is_empty() {
            blank_run += 1;
            if blank_run > 1 {
                continue;
            }
            out.push('\n');
            continue;
        }
        blank_run = 0;
        out.push_str(line);
        out.push('\n');
    }
    out.trim().to_string()
}

/// Ký tự kết thúc câu.
fn is_sentence_end(c: char) -> bool {
    matches!(c, '。' | '！' | '？' | '!' | '?' | '．')
}

/// Ngoặc đóng đi liền sau dấu kết thúc câu vẫn thuộc câu đó.
fn is_closing(c: char) -> bool {
    matches!(
        c,
        '」' | '』' | '）' | ')' | '】' | '”' | '’' | '"' | '〉' | '》'
    )
}

/// Ghép các dòng bị ngắt giữa câu (PDF dàn trang): dòng không kết thúc bằng dấu câu thì nối với dòng
/// sau; dòng trống vẫn là ranh giới đoạn.
pub fn join_wrapped_lines(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out = String::with_capacity(text.len());
    for (i, line) in lines.iter().enumerate() {
        let line = line.trim();
        out.push_str(line);
        let Some(next) = lines.get(i + 1).map(|n| n.trim()) else {
            break;
        };
        let ends = line.chars().last();
        let wrapped = !line.is_empty()
            && !next.is_empty()
            && ends.is_some_and(|c| !is_sentence_end(c) && !is_closing(c) && c != '：' && c != ':');
        if wrapped {
            let next_first = next.chars().next();
            if ends.is_some_and(|c| c.is_ascii_alphanumeric())
                && next_first.is_some_and(|c| c.is_ascii_alphanumeric())
            {
                out.push(' ');
            }
        } else {
            out.push('\n');
        }
    }
    out
}

/// Vị trí (byte) các câu trong chữ: cắt sau dấu kết thúc câu (kèm ngoặc đóng ngay sau) hoặc ở xuống
/// dòng. Câu rỗng bị bỏ; khoảng trắng đầu và cuối không tính.
pub(crate) fn sentence_spans(text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = 0;
    let mut iter = text.char_indices().peekable();
    while let Some((i, c)) = iter.next() {
        let mut end = None;
        if c == '\n' {
            end = Some((i, i + 1));
        } else if is_sentence_end(c) {
            let mut e = i + c.len_utf8();
            while let Some(&(j, d)) = iter.peek() {
                if is_closing(d) || is_sentence_end(d) {
                    e = j + d.len_utf8();
                    iter.next();
                } else {
                    break;
                }
            }
            end = Some((e, e));
        }
        if let Some((e, next_start)) = end {
            push_span(text, start, e, &mut spans);
            start = next_start;
        }
    }
    push_span(text, start, text.len(), &mut spans);
    spans
}

fn push_span(text: &str, start: usize, end: usize, spans: &mut Vec<(usize, usize)>) {
    let piece = &text[start..end];
    let lead = piece.len() - piece.trim_start().len();
    let trail = piece.len() - piece.trim_end().len();
    if start + lead < end - trail {
        spans.push((start + lead, end - trail));
    }
}

/// Các câu của một đoạn chữ, theo thứ tự (đúng nguyên văn, đã bỏ khoảng trắng hai đầu).
pub fn sentences(text: &str) -> Vec<String> {
    sentence_spans(text)
        .into_iter()
        .map(|(a, b)| text[a..b].to_string())
        .collect()
}

fn char_len(s: &str) -> usize {
    s.chars().count()
}

/// Cắt chữ thành các đoạn không quá `max` ký tự, chỉ cắt ở ranh giới câu; câu dài hơn `max` thì
/// đành cắt theo số ký tự. Mỗi đoạn giữ nguyên văn (kể cả xuống dòng giữa các câu).
pub fn chunk(text: &str, max: usize) -> Vec<String> {
    let max = max.max(1);
    let mut out = Vec::new();
    let mut cur: Option<(usize, usize)> = None;
    for (a, b) in sentence_spans(text) {
        if char_len(&text[a..b]) > max {
            if let Some((s, e)) = cur.take() {
                out.push(text[s..e].to_string());
            }
            let chars: Vec<char> = text[a..b].chars().collect();
            for piece in chars.chunks(max) {
                out.push(piece.iter().collect());
            }
            continue;
        }
        cur = match cur {
            None => Some((a, b)),
            Some((s, e)) if char_len(&text[s..b]) <= max => {
                let _ = e;
                Some((s, b))
            }
            Some((s, e)) => {
                out.push(text[s..e].to_string());
                Some((a, b))
            }
        };
    }
    if let Some((s, e)) = cur {
        out.push(text[s..e].to_string());
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Lưu tài liệu

/// Lỗi khi nhận tài liệu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewDocError {
    /// Không có chữ nào sau khi chuẩn hoá.
    Empty,
    /// Quá [`MAX_DOC_CHARS`] ký tự (kèm số ký tự thật).
    TooLong(usize),
}

pub struct NewDocument<'a> {
    pub title: Option<&'a str>,
    pub source_kind: &'a str,
    pub file_name: Option<&'a str>,
    /// Chữ thô (chưa chuẩn hoá).
    pub text: &'a str,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Created {
    pub id: i64,
    /// Đã có tài liệu đúng chữ này: dùng lại, không tạo thêm.
    pub existing: bool,
    pub chunk_ids: Vec<i64>,
}

fn auto_title(body: &str) -> String {
    let first = sentences(body).into_iter().next().unwrap_or_default();
    let mut t: String = first.chars().take(AUTO_TITLE_CHARS).collect();
    if char_len(&first) > AUTO_TITLE_CHARS {
        t.push('…');
    }
    t
}

/// Lưu tài liệu và các đoạn. Chữ (sau chuẩn hoá) trùng hẳn một tài liệu đã có thì trả tài liệu đó.
pub fn create(
    conn: &Connection,
    doc: &NewDocument<'_>,
    now: &str,
) -> Result<std::result::Result<Created, NewDocError>> {
    let body = normalize(doc.text);
    let n = char_len(&body);
    if n == 0 {
        return Ok(Err(NewDocError::Empty));
    }
    if n > MAX_DOC_CHARS {
        return Ok(Err(NewDocError::TooLong(n)));
    }
    let existing: Option<i64> = conn
        .query_row(
            "SELECT item_id FROM document WHERE char_count = ?1 AND body = ?2",
            params![n as i64, body],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = existing {
        let chunk_ids = chunks(conn, id)?.into_iter().map(|c| c.id).collect();
        return Ok(Ok(Created {
            id,
            existing: true,
            chunk_ids,
        }));
    }
    let title = doc
        .title
        .map(|t| t.trim().chars().take(MAX_TITLE_CHARS).collect::<String>())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| auto_title(&body));
    conn.execute(
        "INSERT INTO knowledge_item (lang, kind, key, is_common, created_at, updated_at)
         VALUES (?1, ?2, 'doc:new', 0, ?3, ?3)",
        params![LANG_JA, KIND_DOCUMENT, now],
    )?;
    let id = conn.last_insert_rowid();
    conn.execute(
        "UPDATE knowledge_item SET key = 'doc:' || id WHERE id = ?1",
        [id],
    )?;
    conn.execute(
        "INSERT INTO document (item_id, title, source_kind, file_name, body, char_count, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![id, title, doc.source_kind, doc.file_name, body, n as i64, now],
    )?;
    let mut chunk_ids = Vec::new();
    for (i, text) in chunk(&body, CHUNK_CHARS).iter().enumerate() {
        conn.execute(
            "INSERT INTO document_chunk (document_id, position, text) VALUES (?1, ?2, ?3)",
            params![id, i as i64, text],
        )?;
        chunk_ids.push(conn.last_insert_rowid());
    }
    Ok(Ok(Created {
        id,
        existing: false,
        chunk_ids,
    }))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DocumentRow {
    pub id: i64,
    pub title: String,
    pub source_kind: String,
    pub file_name: Option<String>,
    pub char_count: i64,
    pub created_at: String,
}

const DOC_COLUMNS: &str = "item_id, title, source_kind, file_name, char_count, created_at";

fn read_doc(r: &rusqlite::Row<'_>) -> rusqlite::Result<DocumentRow> {
    Ok(DocumentRow {
        id: r.get(0)?,
        title: r.get(1)?,
        source_kind: r.get(2)?,
        file_name: r.get(3)?,
        char_count: r.get(4)?,
        created_at: r.get(5)?,
    })
}

pub fn get(conn: &Connection, id: i64) -> Result<Option<DocumentRow>> {
    Ok(conn
        .query_row(
            &format!("SELECT {DOC_COLUMNS} FROM document WHERE item_id = ?1"),
            [id],
            read_doc,
        )
        .optional()?)
}

/// Tài liệu mới nhập trước.
pub fn list(conn: &Connection) -> Result<Vec<DocumentRow>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {DOC_COLUMNS} FROM document ORDER BY created_at DESC, item_id DESC"
    ))?;
    let rows = stmt.query_map([], read_doc)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn body(conn: &Connection, id: i64) -> Result<Option<String>> {
    Ok(conn
        .query_row("SELECT body FROM document WHERE item_id = ?1", [id], |r| {
            r.get(0)
        })
        .optional()?)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChunkRow {
    pub id: i64,
    pub document_id: i64,
    pub position: i64,
    pub text: String,
}

fn read_chunk(r: &rusqlite::Row<'_>) -> rusqlite::Result<ChunkRow> {
    Ok(ChunkRow {
        id: r.get(0)?,
        document_id: r.get(1)?,
        position: r.get(2)?,
        text: r.get(3)?,
    })
}

pub fn chunks(conn: &Connection, document_id: i64) -> Result<Vec<ChunkRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, document_id, position, text FROM document_chunk
         WHERE document_id = ?1 ORDER BY position",
    )?;
    let rows = stmt.query_map([document_id], read_chunk)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn chunk_row(conn: &Connection, id: i64) -> Result<Option<ChunkRow>> {
    Ok(conn
        .query_row(
            "SELECT id, document_id, position, text FROM document_chunk WHERE id = ?1",
            [id],
            read_chunk,
        )
        .optional()?)
}

/// Mọi đoạn của mọi tài liệu (cũ trước), để chọn đoạn trích cho bài đọc.
pub fn all_chunks(conn: &Connection) -> Result<Vec<ChunkRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, document_id, position, text FROM document_chunk ORDER BY document_id, position",
    )?;
    let rows = stmt.query_map([], read_chunk)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Tối đa `max` câu của tài liệu có chứa một trong các chuỗi `needles` (theo thứ tự trong tài liệu,
/// không trùng). Dùng làm ngữ cảnh khi AI soạn nội dung cho mục lấy từ tài liệu.
pub fn sentences_with(
    conn: &Connection,
    document_id: i64,
    needles: &[String],
    max: usize,
) -> Result<Vec<String>> {
    let needles: Vec<&str> = needles
        .iter()
        .map(|n| n.trim())
        .filter(|n| !n.is_empty())
        .collect();
    let Some(body) = body(conn, document_id)? else {
        return Ok(Vec::new());
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for s in sentences(&body) {
        if out.len() >= max {
            break;
        }
        if needles.iter().any(|n| s.contains(n)) && seen.insert(s.clone()) {
            out.push(s);
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Ứng viên

/// Một ứng viên để ghi (sau khi app đã đối chiếu từ điển hoặc danh sách mẫu).
#[derive(Debug, Clone, PartialEq)]
pub struct NewCandidate {
    pub document_id: i64,
    pub chunk_id: i64,
    pub kind: &'static str,
    pub ai_key: String,
    pub surface: String,
    pub ai_written: Option<String>,
    pub ai_reading: Option<String>,
    pub dict_status: &'static str,
    pub dict: Option<DictForm>,
    pub grammar_id: Option<i64>,
}

/// Ghi một ứng viên. Cùng tài liệu đã có ứng viên cùng khoá (ví dụ từ ở đoạn trước) thì giữ bản cũ.
/// Trả `true` khi vừa thêm.
pub fn insert_candidate(conn: &Connection, c: &NewCandidate, now: &str) -> Result<bool> {
    let n = conn.execute(
        "INSERT INTO document_candidate
             (document_id, chunk_id, kind, ai_key, surface, ai_written, ai_reading, dict_status,
              dict_written, dict_reading, dict_seq, grammar_id, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
         ON CONFLICT (document_id, kind, ai_key) DO NOTHING",
        params![
            c.document_id,
            c.chunk_id,
            c.kind,
            c.ai_key,
            c.surface,
            c.ai_written,
            c.ai_reading,
            c.dict_status,
            c.dict.as_ref().map(|d| d.written.clone()),
            c.dict.as_ref().map(|d| d.reading.clone()),
            c.dict.as_ref().map(|d| d.seq.clone()),
            c.grammar_id,
            now
        ],
    )?;
    Ok(n > 0)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CandidateRow {
    pub id: i64,
    pub document_id: i64,
    pub chunk_id: i64,
    pub kind: String,
    pub surface: String,
    pub ai_written: Option<String>,
    pub ai_reading: Option<String>,
    pub dict_status: String,
    pub dict_written: Option<String>,
    pub dict_reading: Option<String>,
    pub dict_seq: Option<String>,
    pub grammar_id: Option<i64>,
    pub accepted_item_id: Option<i64>,
}

const CAND_COLUMNS: &str = "id, document_id, chunk_id, kind, surface, ai_written, ai_reading, \
     dict_status, dict_written, dict_reading, dict_seq, grammar_id, accepted_item_id";

fn read_candidate(r: &rusqlite::Row<'_>) -> rusqlite::Result<CandidateRow> {
    Ok(CandidateRow {
        id: r.get(0)?,
        document_id: r.get(1)?,
        chunk_id: r.get(2)?,
        kind: r.get(3)?,
        surface: r.get(4)?,
        ai_written: r.get(5)?,
        ai_reading: r.get(6)?,
        dict_status: r.get(7)?,
        dict_written: r.get(8)?,
        dict_reading: r.get(9)?,
        dict_seq: r.get(10)?,
        grammar_id: r.get(11)?,
        accepted_item_id: r.get(12)?,
    })
}

/// Ứng viên của một tài liệu, theo thứ tự rút được.
pub fn candidates(conn: &Connection, document_id: i64) -> Result<Vec<CandidateRow>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {CAND_COLUMNS} FROM document_candidate WHERE document_id = ?1 ORDER BY id"
    ))?;
    let rows = stmt.query_map([document_id], read_candidate)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn candidate(conn: &Connection, id: i64) -> Result<Option<CandidateRow>> {
    Ok(conn
        .query_row(
            &format!("SELECT {CAND_COLUMNS} FROM document_candidate WHERE id = ?1"),
            [id],
            read_candidate,
        )
        .optional()?)
}

pub fn mark_accepted(conn: &Connection, candidate_id: i64, item_id: i64) -> Result<()> {
    conn.execute(
        "UPDATE document_candidate SET accepted_item_id = ?2 WHERE id = ?1",
        params![candidate_id, item_id],
    )?;
    Ok(())
}

/// Mục trong kho mà ứng viên trỏ tới nếu sếp chọn: từ theo dạng từ điển (`dict_*`), mẫu theo id.
/// `None` khi chưa có trong kho (từ sẽ được tạo) hoặc không thêm được.
pub fn target_item(conn: &Connection, c: &CandidateRow) -> Result<Option<i64>> {
    if c.kind == CANDIDATE_GRAMMAR {
        return Ok(c.grammar_id.filter(|_| c.dict_status == STATUS_LISTED));
    }
    match (&c.dict_written, &c.dict_reading) {
        (Some(w), Some(r)) => item_id(conn, LANG_JA, KIND_WORD, &format!("{w}|{r}")),
        _ => Ok(None),
    }
}

/// Ứng viên thêm được vào kho: từ khớp từ điển (kể cả lệch cách đọc: thêm theo dạng đúng của từ
/// điển), mẫu có trong danh sách. Từ không có trong từ điển và mẫu ngoài danh sách thì không.
pub fn is_addable(c: &CandidateRow) -> bool {
    match c.kind.as_str() {
        CANDIDATE_WORD => {
            matches!(
                c.dict_status.as_str(),
                STATUS_MATCH | STATUS_READING_MISMATCH
            ) && c.dict_written.is_some()
                && c.dict_reading.is_some()
                && c.dict_seq.is_some()
        }
        CANDIDATE_GRAMMAR => c.dict_status == STATUS_LISTED && c.grammar_id.is_some(),
        _ => false,
    }
}

// ---------------------------------------------------------------------------------------------
// Liên kết mục ↔ tài liệu

/// Tài liệu nguồn (gọn) để hiện dòng «Từ tài liệu: …».
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DocumentRef {
    pub id: i64,
    pub title: String,
}

/// Nối mục với tài liệu nguồn (sếp chọn nên nguồn là `manual`). Đã nối thì giữ nguyên.
pub fn link_item(conn: &Connection, item_id: i64, document_id: i64, now: &str) -> Result<()> {
    add_link_with_origin(
        conn,
        item_id,
        document_id,
        LINK_SOURCE_DOCUMENT,
        None,
        ORIGIN_MANUAL,
        now,
    )
}

/// Tài liệu nguồn của một mục.
pub fn documents_of_item(conn: &Connection, item_id: i64) -> Result<Vec<DocumentRef>> {
    let mut stmt = conn.prepare_cached(
        "SELECT d.item_id, d.title FROM link l JOIN document d ON d.item_id = l.to_id
         WHERE l.from_id = ?1 AND l.kind = 'source_document' ORDER BY l.created_at, d.item_id",
    )?;
    let rows = stmt.query_map([item_id], |r| {
        Ok(DocumentRef {
            id: r.get(0)?,
            title: r.get(1)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Mục đã nối với tài liệu: (id, loại), theo thứ tự nối.
pub fn items_of_document(conn: &Connection, document_id: i64) -> Result<Vec<(i64, String)>> {
    let mut stmt = conn.prepare(
        "SELECT k.id, k.kind FROM link l JOIN knowledge_item k ON k.id = l.from_id
         WHERE l.to_id = ?1 AND l.kind = 'source_document' ORDER BY l.created_at, k.id",
    )?;
    let rows = stmt.query_map([document_id], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Từ đã nối với một tài liệu nào đó (bộ nạp không đánh dấu «không còn trong dữ liệu gốc» cho
/// những từ này dù chúng không có trong danh sách JLPT).
pub fn document_word_ids(conn: &Connection) -> Result<HashSet<i64>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT l.from_id FROM link l JOIN knowledge_item k ON k.id = l.from_id
         WHERE l.kind = 'source_document' AND k.kind = 'word'",
    )?;
    let rows = stmt.query_map([], |r| r.get::<_, i64>(0))?;
    let mut out = HashSet::new();
    for row in rows {
        out.insert(row?);
    }
    Ok(out)
}

/// Tạo mục từ cho một dạng JMdict chưa có trong kho (từ ngoài danh sách JLPT: không có cấp,
/// `source_ref` là `jmdict:<số mục>`). Trường chữ viết, cách đọc, nghĩa tiếng Anh là dữ liệu gốc;
/// nối với kanji đã có trong kho. Đã có thì trả id cũ, không đổi gì.
pub fn create_dictionary_word(conn: &Connection, form: &DictForm, now: &str) -> Result<i64> {
    let key = format!("{}|{}", form.written, form.reading);
    if let Some(id) = item_id(conn, LANG_JA, KIND_WORD, &key)? {
        return Ok(id);
    }
    conn.execute(
        "INSERT INTO knowledge_item
             (lang, kind, key, jlpt_level, is_common, sort_rank, source_ref, created_at, updated_at)
         VALUES (?1, ?2, ?3, NULL, ?4, NULL, ?5, ?6, ?6)",
        params![
            LANG_JA,
            KIND_WORD,
            key,
            form.common,
            format!("jmdict:{}", form.seq),
            now
        ],
    )?;
    let id = conn.last_insert_rowid();
    set_source_field(conn, id, "written", &form.written, "jmdict", now)?;
    set_source_field(conn, id, "reading", &form.reading, "jmdict", now)?;
    if !form.meanings_en.is_empty() {
        set_source_field(
            conn,
            id,
            "meanings_en",
            &serde_json::to_string(&form.meanings_en)?,
            "jmdict",
            now,
        )?;
    }
    let mut linked = HashSet::new();
    for (pos, ch) in form.written.chars().enumerate() {
        if !is_kanji(ch) || !linked.insert(ch) {
            continue;
        }
        if let Some(k) = item_id(conn, LANG_JA, KIND_KANJI, &ch.to_string())? {
            add_link(conn, id, k, LINK_KANJI_IN_WORD, Some(pos as i64), now)?;
        }
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_cleans_line_endings_controls_and_blank_runs() {
        let raw = "\u{feff}一行目。\r\n\r\n\r\n\r\n二行目\t終わり。  \r\n\u{0007}";
        assert_eq!(normalize(raw), "一行目。\n\n二行目 終わり。");
        assert_eq!(normalize("   \n \n"), "");
    }

    #[test]
    fn sentences_split_after_end_marks_and_closing_quotes() {
        let s = sentences("彼は「行く。」と言った。本当？はい！\n次の行");
        assert_eq!(
            s,
            ["彼は「行く。」", "と言った。", "本当？", "はい！", "次の行"]
        );
    }

    #[test]
    fn chunks_never_split_a_sentence_and_respect_the_limit() {
        let text = "あいうえお。かきくけこ。さしすせそ。たちつてと。";
        let out = chunk(text, 12);
        assert_eq!(
            out,
            ["あいうえお。かきくけこ。", "さしすせそ。たちつてと。"]
        );
        for c in &out {
            assert!(c.chars().count() <= 12);
            assert!(c.ends_with('。'), "{c}");
        }
        // Mọi chữ còn nguyên, đúng thứ tự.
        assert_eq!(out.concat(), text);
        // Câu dài hơn giới hạn thì đành cắt theo số ký tự.
        let long = "あ".repeat(25);
        let out = chunk(&long, 10);
        assert_eq!(out.len(), 3);
        assert!(out.iter().all(|c| c.chars().count() <= 10));
    }

    #[test]
    fn pdf_lines_wrapped_mid_sentence_are_joined() {
        let raw =
            "これは長い文で\n途中で折り返されている。\n\n次の段落です。\nEnglish words\nhere.";
        assert_eq!(
            join_wrapped_lines(raw),
            "これは長い文で途中で折り返されている。\n\n次の段落です。\nEnglish words here."
        );
    }
}
