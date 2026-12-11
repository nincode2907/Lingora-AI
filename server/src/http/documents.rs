//! Route của Mốc 4: nhập tài liệu (dán chữ, tệp chữ đã giải mã ở trình duyệt, PDF), màn duyệt từ
//! và mẫu rút ra, nhận vào kho; bài đọc hiểu; kỹ năng trong hồ sơ.
//!
//! Không route nào gọi AI: rút từ, soạn theo tài liệu và soạn bài đọc đều là việc nền. AI tắt thì
//! tài liệu vẫn lưu, việc nằm chờ; bài đọc đã có vẫn làm được.

use std::collections::{HashMap, HashSet};

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{today, with_db, ApiError, AppState, MAX_RESPONSE_MS};
use crate::assessment::reading::{self as reading_assessment, Answer, AttemptResult};
use crate::content::document::{self, CandidateRow, DocumentRef, DocumentRow, NewDocError};
use crate::content::reading::{self as reading_content, PublicQuestion};
use crate::content::{self, dictionary, pdf};
use crate::planner::document::{self as plan_doc, AcceptOutcome};
use crate::{ai, db, memory, profile};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/documents", get(list_documents).post(create_document))
        .route(
            "/documents/pdf",
            post(create_pdf_document).layer(DefaultBodyLimit::max(pdf::MAX_PDF_BYTES + 1024)),
        )
        .route("/documents/{id}", get(get_document))
        .route("/documents/{id}/accept", post(accept_candidates))
        .route("/reading/next", get(next_reading))
        .route("/reading/{id}/answer", post(answer_reading))
        .route("/profile/skills", get(profile_skills))
}

/// Mã lỗi: tài liệu quá dài.
pub const CODE_TOO_LONG: &str = "too_long";
/// Mã lỗi: không có chữ nào.
pub const CODE_EMPTY: &str = "empty";
/// Mã lỗi: máy chủ chưa có công cụ đọc PDF.
pub const CODE_PDF_UNSUPPORTED: &str = "pdf_unsupported";
/// Mã lỗi: PDF hỏng hoặc đọc không được.
pub const CODE_PDF_FAILED: &str = "pdf_failed";
/// Mã lỗi: PDF không có lớp chữ (PDF ảnh quét).
pub const CODE_PDF_NO_TEXT: &str = "pdf_no_text";

fn coded(status: StatusCode, code: &'static str, message: String) -> ApiError {
    ApiError::Coded {
        status,
        code,
        message,
    }
}

fn new_doc_error(e: NewDocError) -> ApiError {
    match e {
        NewDocError::Empty => coded(
            StatusCode::BAD_REQUEST,
            CODE_EMPTY,
            "Tài liệu không có chữ nào.".to_string(),
        ),
        NewDocError::TooLong(n) => coded(
            StatusCode::PAYLOAD_TOO_LARGE,
            CODE_TOO_LONG,
            format!(
                "Tài liệu dài {n} ký tự, quá giới hạn {} ký tự. Sếp chia nhỏ rồi nhập từng phần.",
                document::MAX_DOC_CHARS
            ),
        ),
    }
}

// ---------------------------------------------------------------------------------------------
// Nhập tài liệu

#[derive(Deserialize)]
struct NewDocBody {
    #[serde(default)]
    title: Option<String>,
    text: String,
    /// `paste` (dán chữ) hoặc `text` (tệp chữ đã giải mã ở trình duyệt).
    #[serde(default = "default_source")]
    source_kind: String,
    #[serde(default)]
    file_name: Option<String>,
}

fn default_source() -> String {
    document::SOURCE_PASTE.to_string()
}

#[derive(Serialize)]
struct CreatedView {
    id: i64,
    existing: bool,
    chunks: usize,
    queued: usize,
}

/// Lưu tài liệu, xếp việc rút từ cho từng đoạn (đã có việc thì không xếp lại) và xếp sẵn việc soạn
/// bài đọc nếu chưa có bài chờ (để lần đầu mở «Đọc hiểu» đã có bài).
fn save_document(
    c: &mut Connection,
    doc: &document::NewDocument<'_>,
) -> Result<CreatedView, ApiError> {
    let now = Utc::now();
    let tx = c.transaction()?;
    let created = document::create(&tx, doc, &db::ts(now))?.map_err(new_doc_error)?;
    let queued = ai::enqueue_document(&tx, created.id, now)?;
    plan_doc::ensure_reading_ready(&tx, now)?;
    tx.commit()?;
    Ok(CreatedView {
        id: created.id,
        existing: created.existing,
        chunks: created.chunk_ids.len(),
        queued,
    })
}

async fn create_document(
    State(s): State<AppState>,
    Json(body): Json<NewDocBody>,
) -> Result<Json<CreatedView>, ApiError> {
    if body.source_kind != document::SOURCE_PASTE && body.source_kind != document::SOURCE_TEXT {
        return Err(ApiError::BadRequest(
            "source_kind phải là paste hoặc text (PDF gửi qua /api/documents/pdf)".to_string(),
        ));
    }
    let out = with_db(&s, move |c| {
        save_document(
            c,
            &document::NewDocument {
                title: body.title.as_deref(),
                source_kind: &body.source_kind,
                file_name: body.file_name.as_deref(),
                text: &body.text,
            },
        )
    })
    .await?;
    s.ai.wake();
    Ok(Json(out))
}

#[derive(Deserialize)]
struct PdfQuery {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    title: Option<String>,
}

/// PDF gửi nguyên tệp trong thân yêu cầu; tên tệp và tên tài liệu ở chuỗi truy vấn.
async fn create_pdf_document(
    State(s): State<AppState>,
    Query(q): Query<PdfQuery>,
    bytes: Bytes,
) -> Result<Json<CreatedView>, ApiError> {
    let text = pdf::extract_text(&bytes).await.map_err(|e| match e {
        pdf::PdfError::Unsupported(_) => coded(
            StatusCode::NOT_IMPLEMENTED,
            CODE_PDF_UNSUPPORTED,
            format!("{e}. Sếp mở PDF, chép chữ rồi dán vào ô “Dán chữ”."),
        ),
        pdf::PdfError::NoText => coded(
            StatusCode::UNPROCESSABLE_ENTITY,
            CODE_PDF_NO_TEXT,
            format!("{e}"),
        ),
        pdf::PdfError::BadInput(_) | pdf::PdfError::Failed(_) | pdf::PdfError::Timeout => coded(
            StatusCode::UNPROCESSABLE_ENTITY,
            CODE_PDF_FAILED,
            format!("{e}"),
        ),
    })?;
    let out = with_db(&s, move |c| {
        save_document(
            c,
            &document::NewDocument {
                title: q.title.as_deref().or(q.name.as_deref()),
                source_kind: document::SOURCE_PDF,
                file_name: q.name.as_deref(),
                text: &text,
            },
        )
    })
    .await?;
    s.ai.wake();
    Ok(Json(out))
}

// ---------------------------------------------------------------------------------------------
// Danh sách và màn duyệt

/// Tiến độ rút từ của một tài liệu (mỗi đoạn một việc).
#[derive(Serialize, Default)]
struct Progress {
    chunks: usize,
    done: usize,
    failed: usize,
    pending: usize,
}

fn progress(c: &Connection, doc: i64) -> anyhow::Result<(Progress, Vec<ai::JobBrief>)> {
    let chunks = document::chunks(c, doc)?.len();
    let jobs = ai::document_jobs(c, doc)?;
    let mut p = Progress {
        chunks,
        ..Progress::default()
    };
    for j in &jobs {
        match j.status.as_str() {
            "done" => p.done += 1,
            "failed" => p.failed += 1,
            _ => p.pending += 1,
        }
    }
    // Đoạn chưa có việc (ví dụ việc bị xoá tay) tính là đang chờ.
    p.pending += chunks.saturating_sub(jobs.len());
    let failed = jobs.into_iter().filter(|j| j.status == "failed").collect();
    Ok((p, failed))
}

#[derive(Serialize)]
struct DocumentListItem {
    #[serde(flatten)]
    doc: DocumentRow,
    progress: Progress,
    candidates: usize,
    accepted: usize,
}

async fn list_documents(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    let ai_enabled = s.ai.is_enabled();
    with_db(&s, move |c| {
        let mut items = Vec::new();
        for doc in document::list(c)? {
            let (progress, _) = progress(c, doc.id)?;
            let cands = document::candidates(c, doc.id)?;
            items.push(DocumentListItem {
                progress,
                candidates: cands.len(),
                accepted: cands
                    .iter()
                    .filter(|c| c.accepted_item_id.is_some())
                    .count(),
                doc,
            });
        }
        Ok(Json(json!({
            "items": items,
            "max_chars": document::MAX_DOC_CHARS,
            "max_pdf_bytes": pdf::MAX_PDF_BYTES,
            "ai_enabled": ai_enabled,
        })))
    })
    .await
}

/// Nhóm trên màn duyệt.
const GROUP_MATCH: &str = "match";
const GROUP_READING_MISMATCH: &str = "reading_mismatch";
const GROUP_NOT_FOUND: &str = "not_found";
const GROUP_IN_STORE: &str = "in_store";
const GROUP_GRAMMAR: &str = "grammar";
const GROUP_GRAMMAR_UNLISTED: &str = "grammar_unlisted";

#[derive(Serialize)]
struct CandidateView {
    id: i64,
    kind: String,
    group: &'static str,
    /// Chữ nguyên văn trong tài liệu.
    surface: String,
    ai_written: Option<String>,
    ai_reading: Option<String>,
    dict_status: String,
    /// Dạng từ điển (JMdict) sẽ thêm vào kho.
    dict_written: Option<String>,
    dict_reading: Option<String>,
    /// Mẫu ngữ pháp trong kho.
    pattern: Option<String>,
    level: Option<i64>,
    meanings: Vec<String>,
    /// Mục có sẵn trong kho (nếu có) và trạng thái học của nó.
    item_id: Option<i64>,
    item_state: Option<&'static str>,
    addable: bool,
    accepted_item_id: Option<i64>,
    /// Một câu của tài liệu có chứa chữ này.
    context: Option<String>,
    /// Từ đã có trong kho: câu ví dụ đã lưu và tài liệu nguồn, để xem ngay trên trang tài liệu
    /// (chưa có trang riêng cho từ).
    examples: Vec<ExampleBrief>,
    documents: Vec<DocumentRef>,
}

#[derive(Serialize)]
struct ExampleBrief {
    id: i64,
    text: String,
    reading: Option<String>,
    translation_vi: Option<String>,
}

/// Nhóm của một ứng viên trên màn duyệt. Cách đọc lệch giữ nhóm riêng (cảnh báo, không chọn sẵn)
/// kể cả khi từ đã có trong kho; chọn thì vẫn chỉ ghi nguồn cho từ đã có.
fn group_of(kind: &str, dict_status: &str, addable: bool, in_store: bool) -> &'static str {
    if kind == document::CANDIDATE_GRAMMAR {
        return if addable {
            GROUP_GRAMMAR
        } else {
            GROUP_GRAMMAR_UNLISTED
        };
    }
    match dict_status {
        document::STATUS_READING_MISMATCH => GROUP_READING_MISMATCH,
        _ if addable && in_store => GROUP_IN_STORE,
        document::STATUS_MATCH => GROUP_MATCH,
        _ => GROUP_NOT_FOUND,
    }
}

fn candidate_view(
    c: &Connection,
    row: CandidateRow,
    contexts: &mut HashMap<i64, Vec<String>>,
) -> anyhow::Result<CandidateView> {
    let item_id = document::target_item(c, &row)?;
    let item_state = match item_id {
        Some(id) => profile::state_of(c, id)?.map(|s| s.as_str()),
        None => None,
    };
    let mut meanings = Vec::new();
    let mut pattern = None;
    let mut level = None;
    let mut examples = Vec::new();
    let mut documents = Vec::new();
    if row.kind == document::CANDIDATE_GRAMMAR {
        if let Some(g) = row
            .grammar_id
            .map(|id| content::grammar::brief(c, id))
            .transpose()?
            .flatten()
        {
            meanings = g
                .meanings_vi
                .map(|m| m.value)
                .or_else(|| g.meaning_en.map(|m| vec![m]))
                .unwrap_or_default();
            pattern = Some(g.pattern);
            level = g.level;
        }
    } else if let Some(w) = item_id
        .map(|id| content::word_view(c, id))
        .transpose()?
        .flatten()
    {
        meanings = w.display_meanings().to_vec();
        level = w.jlpt_level;
        examples = w
            .examples
            .into_iter()
            .map(|e| ExampleBrief {
                id: e.id,
                text: e.text,
                reading: e.reading,
                translation_vi: e.translation_vi.map(|t| t.value),
            })
            .collect();
        documents = w.documents;
    } else if let (Some(w), Some(r), Some(seq)) =
        (&row.dict_written, &row.dict_reading, &row.dict_seq)
    {
        if let Some(f) = dictionary::form(c, w, r, seq)? {
            meanings = f.meanings_en;
        }
    }
    let addable = document::is_addable(&row);
    let group = group_of(&row.kind, &row.dict_status, addable, item_id.is_some());
    if let std::collections::hash_map::Entry::Vacant(e) = contexts.entry(row.chunk_id) {
        let sents = document::chunk_row(c, row.chunk_id)?
            .map(|ch| document::sentences(&ch.text))
            .unwrap_or_default();
        e.insert(sents);
    }
    let context = contexts.get(&row.chunk_id).and_then(|ss| {
        ss.iter()
            .find(|s| s.contains(row.surface.as_str()))
            .cloned()
    });
    Ok(CandidateView {
        id: row.id,
        kind: row.kind,
        group,
        surface: row.surface,
        ai_written: row.ai_written,
        ai_reading: row.ai_reading,
        dict_status: row.dict_status,
        dict_written: row.dict_written,
        dict_reading: row.dict_reading,
        pattern,
        level,
        meanings,
        item_id,
        item_state,
        addable,
        accepted_item_id: row.accepted_item_id,
        context,
        examples,
        documents,
    })
}

#[derive(Serialize)]
struct LinkedItem {
    id: i64,
    kind: String,
}

#[derive(Serialize)]
struct DocumentPage {
    #[serde(flatten)]
    doc: DocumentRow,
    body: String,
    progress: Progress,
    failed_jobs: Vec<ai::JobBrief>,
    candidates: Vec<CandidateView>,
    /// Mục đã nối với tài liệu.
    items: Vec<LinkedItem>,
    /// Số mục đã nối còn chờ AI soạn nghĩa và ví dụ theo tài liệu (giao diện tiếp tục cập nhật).
    enriching: usize,
    ai_enabled: bool,
}

fn document_page(c: &Connection, id: i64, ai_enabled: bool) -> Result<DocumentPage, ApiError> {
    let doc = document::get(c, id)?
        .ok_or_else(|| ApiError::NotFound(format!("Không có tài liệu {id}")))?;
    let body = document::body(c, id)?.unwrap_or_default();
    let (progress, failed_jobs) = progress(c, id)?;
    let mut contexts = HashMap::new();
    let mut candidates = Vec::new();
    for row in document::candidates(c, id)? {
        candidates.push(candidate_view(c, row, &mut contexts)?);
    }
    let items: Vec<LinkedItem> = document::items_of_document(c, id)?
        .into_iter()
        .map(|(id, kind)| LinkedItem { id, kind })
        .collect();
    let mut enriching = 0;
    for it in &items {
        let key = ai::doc_item_key(it.id, id);
        if let Some(j) = ai::job_by_key(c, ai::schema::KIND_DOC_ITEM_ENRICH, &key)? {
            if j.status == "pending" || j.status == "running" {
                enriching += 1;
            }
        }
    }
    Ok(DocumentPage {
        doc,
        body,
        progress,
        failed_jobs,
        candidates,
        items,
        enriching,
        ai_enabled,
    })
}

async fn get_document(
    State(s): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<DocumentPage>, ApiError> {
    let ai_enabled = s.ai.is_enabled();
    with_db(&s, move |c| document_page(c, id, ai_enabled))
        .await
        .map(Json)
}

#[derive(Deserialize)]
struct AcceptBody {
    candidate_ids: Vec<i64>,
}

async fn accept_candidates(
    State(s): State<AppState>,
    Path(id): Path<i64>,
    Json(body): Json<AcceptBody>,
) -> Result<Json<AcceptOutcome>, ApiError> {
    if body.candidate_ids.is_empty() {
        return Err(ApiError::BadRequest("Chưa chọn mục nào".to_string()));
    }
    let now = Utc::now();
    let day = today();
    let out = with_db(&s, move |c| {
        plan_doc::accept_document_candidates(c, id, &body.candidate_ids, now, day)?
            .ok_or_else(|| ApiError::NotFound(format!("Không có tài liệu {id}")))?
            .map_err(ApiError::BadRequest)
    })
    .await?;
    s.ai.wake();
    Ok(Json(out))
}

// ---------------------------------------------------------------------------------------------
// Đọc hiểu

#[derive(Serialize)]
struct PassageView {
    id: i64,
    source: String,
    title: String,
    body: String,
    document: Option<DocumentRef>,
    questions: Vec<PublicQuestion>,
    /// Các câu (khuôn v2) kèm từ đã tra trong kho; `None` với bài v1 (giao diện ẩn furigana, tra từ,
    /// dịch từng câu và câu dẫn chứng).
    sentences: Option<Vec<SentenceView>>,
    /// Mẫu ngữ pháp sếp đang học hoặc đã học có mặt trong đoạn văn (để tô).
    grammar: Vec<GrammarMark>,
}

/// Mục bài này dùng (bài «từ mục đã học») hay mục sếp đã có thẻ ôn.
const MARK_FOCUS: &str = "focus";
const MARK_LEARNED: &str = "learned";

#[derive(Serialize)]
struct SentenceView {
    ja: String,
    vi: String,
    words: Vec<ReadingWordView>,
}

#[derive(Serialize)]
struct ReadingWordView {
    surface: String,
    /// Cách đọc của dạng trong câu (furigana).
    reading: String,
    base: String,
    #[serde(flatten)]
    info: reading_content::WordInfo,
    /// `focus`, `learned` hoặc rỗng.
    mark: &'static str,
}

#[derive(Serialize)]
struct GrammarMark {
    id: i64,
    pattern: String,
    /// Phần lõi để tìm trong câu (bỏ «〜» và ghi chú).
    core: String,
    mark: &'static str,
}

fn mark_of(id: Option<i64>, focus: &[i64], learned: &HashSet<i64>) -> &'static str {
    match id {
        Some(i) if focus.contains(&i) => MARK_FOCUS,
        Some(i) if learned.contains(&i) => MARK_LEARNED,
        _ => "",
    }
}

/// Câu của bài kèm từ đã tra (mỗi dạng từ điển tra một lần) và mẫu ngữ pháp cần tô.
fn studio_parts(
    c: &Connection,
    p: &reading_content::PassageRow,
) -> anyhow::Result<(Option<Vec<SentenceView>>, Vec<GrammarMark>)> {
    let learned = memory::items_with_cards(c)?;
    let mut grammar = Vec::new();
    let mut seen = HashSet::new();
    let ids = p.item_ids.iter().chain(learned.iter());
    for &id in ids {
        if !seen.insert(id) || content::item_kind(c, id)?.as_deref() != Some(content::KIND_GRAMMAR)
        {
            continue;
        }
        let Some(label) = content::item_label(c, id)? else {
            continue;
        };
        let core = content::grammar::core_of(&label.text);
        if core.chars().count() < 2 {
            continue;
        }
        // Mẫu mở đầu bằng て/た cũng gặp dạng biến âm で/だ (読んでいます, 飲んだら).
        let voiced = match core.chars().next() {
            Some('て') => Some(format!("で{}", &core['て'.len_utf8()..])),
            Some('た') => Some(format!("だ{}", &core['た'.len_utf8()..])),
            _ => None,
        };
        let found = std::iter::once(core)
            .chain(voiced)
            .find(|n| p.body.contains(n.as_str()));
        if let Some(core) = found {
            grammar.push(GrammarMark {
                id,
                pattern: label.text,
                core,
                mark: mark_of(Some(id), &p.item_ids, &learned),
            });
        }
    }
    // Mẫu dài trước để giao diện tô mẫu dài trước mẫu ngắn trùng phần đầu.
    grammar.sort_by_key(|g| std::cmp::Reverse(g.core.chars().count()));
    let Some(sentences) = &p.sentences else {
        return Ok((None, grammar));
    };
    let mut cache: HashMap<String, reading_content::WordInfo> = HashMap::new();
    let mut out = Vec::new();
    for s in sentences {
        let mut words = Vec::new();
        for w in &s.words {
            let info = match cache.get(&w.base) {
                Some(i) => i.clone(),
                None => {
                    let i = reading_content::lookup_word(c, &w.base)?;
                    cache.insert(w.base.clone(), i.clone());
                    i
                }
            };
            words.push(ReadingWordView {
                surface: w.surface.clone(),
                reading: w.reading.clone(),
                base: w.base.clone(),
                mark: mark_of(info.item_id, &p.item_ids, &learned),
                info,
            });
        }
        out.push(SentenceView {
            ja: s.ja.clone(),
            vi: s.vi.clone(),
            words,
        });
    }
    Ok((Some(out), grammar))
}

#[derive(Serialize)]
struct NextReading {
    /// `ready` (có bài), `pending` (đang chờ AI soạn), `no_material` (chưa học mục nào, chưa có tài liệu).
    status: &'static str,
    passage: Option<PassageView>,
    ai_enabled: bool,
}

fn passage_view(c: &Connection, id: i64) -> anyhow::Result<Option<PassageView>> {
    let Some(p) = reading_content::passage(c, id)? else {
        return Ok(None);
    };
    let document = match p.document_id {
        Some(d) => document::get(c, d)?.map(|d| DocumentRef {
            id: d.id,
            title: d.title,
        }),
        None => None,
    };
    let questions = reading_content::public_questions(&reading_content::questions(c, id)?);
    let (sentences, grammar) = studio_parts(c, &p)?;
    Ok(Some(PassageView {
        id: p.id,
        source: p.source,
        title: p.title,
        body: p.body,
        document,
        questions,
        sentences,
        grammar,
    }))
}

async fn next_reading(State(s): State<AppState>) -> Result<Json<NextReading>, ApiError> {
    let ai_enabled = s.ai.is_enabled();
    let now = Utc::now();
    let out = with_db(&s, move |c| {
        let prep = plan_doc::ensure_reading_ready(c, now)?;
        let passage = match prep.ready {
            Some(id) => passage_view(c, id)?,
            None => None,
        };
        let status = if passage.is_some() {
            "ready"
        } else if prep.pending {
            "pending"
        } else {
            "no_material"
        };
        Ok(NextReading {
            status,
            passage,
            ai_enabled,
        })
    })
    .await?;
    s.ai.wake();
    Ok(Json(out))
}

#[derive(Deserialize)]
struct AnswerItem {
    question_id: i64,
    choice: String,
    #[serde(default)]
    response_ms: i64,
}

#[derive(Deserialize)]
struct ReadingAnswerBody {
    answers: Vec<AnswerItem>,
    /// Thời gian từ lúc hiện bài tới lúc nộp (ms).
    response_ms: i64,
}

#[derive(Serialize)]
struct ReadingAnswerView {
    #[serde(flatten)]
    result: AttemptResult,
    /// Bản dịch tiếng Việt, hiện sau khi nộp.
    translation_vi: Option<String>,
    /// Câu dẫn chứng của từng câu hỏi (chỉ số câu), chỉ bài khuôn v2; hiện sau khi nộp.
    evidence: Vec<EvidenceView>,
}

#[derive(Serialize)]
struct EvidenceView {
    question_id: i64,
    sentence: i64,
}

async fn answer_reading(
    State(s): State<AppState>,
    Path(id): Path<i64>,
    Json(body): Json<ReadingAnswerBody>,
) -> Result<Json<ReadingAnswerView>, ApiError> {
    let in_range = |ms: i64| (0..=MAX_RESPONSE_MS).contains(&ms);
    if !in_range(body.response_ms) || body.answers.iter().any(|a| !in_range(a.response_ms)) {
        return Err(ApiError::BadRequest(format!(
            "response_ms phải từ 0 tới {MAX_RESPONSE_MS}"
        )));
    }
    let now = Utc::now();
    let day = today();
    let shown_at = now - chrono::Duration::milliseconds(body.response_ms);
    let answers: Vec<Answer> = body
        .answers
        .into_iter()
        .map(|a| Answer {
            question_id: a.question_id,
            choice: a.choice,
            response_ms: a.response_ms,
        })
        .collect();
    let out = with_db(&s, move |c| {
        let tx = c.transaction()?;
        let result = reading_assessment::submit(&tx, id, &answers, shown_at, now, day)?
            .ok_or_else(|| ApiError::NotFound(format!("Không có bài đọc {id}")))?
            .map_err(ApiError::BadRequest)?;
        let translation_vi = reading_content::passage(&tx, id)?.and_then(|p| p.translation_vi);
        let mut evidence: Vec<EvidenceView> = reading_content::evidence_of(&tx, id)?
            .into_iter()
            .map(|(question_id, sentence)| EvidenceView {
                question_id,
                sentence,
            })
            .collect();
        evidence.sort_by_key(|e| e.question_id);
        // Chuẩn bị sẵn bài sau (chỉ xếp việc, không gọi AI).
        plan_doc::ensure_reading_ready(&tx, now)?;
        tx.commit()?;
        super::note_activity(c, now, day);
        Ok(ReadingAnswerView {
            result,
            translation_vi,
            evidence,
        })
    })
    .await?;
    s.ai.wake();
    Ok(Json(out))
}

// ---------------------------------------------------------------------------------------------
// Hồ sơ

async fn profile_skills(State(s): State<AppState>) -> Result<Json<profile::Skills>, ApiError> {
    let now = Utc::now();
    with_db(&s, move |c| Ok(profile::skills(c, now)?))
        .await
        .map(Json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_mismatch_keeps_its_group_even_for_words_in_store() {
        let word = document::CANDIDATE_WORD;
        assert_eq!(
            group_of(word, document::STATUS_READING_MISMATCH, true, true),
            GROUP_READING_MISMATCH
        );
        assert_eq!(
            group_of(word, document::STATUS_READING_MISMATCH, true, false),
            GROUP_READING_MISMATCH
        );
        assert_eq!(
            group_of(word, document::STATUS_MATCH, true, true),
            GROUP_IN_STORE
        );
        assert_eq!(
            group_of(word, document::STATUS_MATCH, true, false),
            GROUP_MATCH
        );
    }
}
