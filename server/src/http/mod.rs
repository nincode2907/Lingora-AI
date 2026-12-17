//! Route Axum và phục vụ giao diện đã build.
//!
//! Lớp này chỉ ghép các hàm công khai của module nghiệp vụ; mọi truy cập CSDL chạy trong
//! `spawn_blocking` với một kết nối dùng chung (app một người dùng).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use anyhow::anyhow;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::{Local, NaiveDate, Utc};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tower_http::services::{ServeDir, ServeFile};

use crate::assessment::mistake::{self, WrongAnswer};
use crate::content::{self, coverage, exercise, import, lesson, topic};
use crate::{ai, assessment, db, memory, motivation, planner, profile};

mod coach;
mod documents;
mod grammar;
mod plan;
mod progress;

/// Số thẻ tối đa mỗi lần lấy hàng đợi.
pub const QUEUE_LIMIT: usize = 50;
/// Thời gian trả lời tối đa nhận vào (1 ngày); lớn hơn coi là dữ liệu sai.
pub const MAX_RESPONSE_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Clone)]
pub struct AppState {
    db: Arc<Mutex<Connection>>,
    ai: ai::AiHandle,
}

impl AppState {
    pub fn new(conn: Connection) -> Self {
        Self {
            db: Arc::new(Mutex::new(conn)),
            ai: ai::AiHandle::disabled(),
        }
    }

    /// Dùng chung một kết nối đã có (test cần đọc CSDL song song với máy chủ).
    pub fn shared(db: Arc<Mutex<Connection>>) -> Self {
        Self {
            db,
            ai: ai::AiHandle::disabled(),
        }
    }

    /// Gắn tay cầm của tác vụ AI nền (khi đã nối codex-server).
    pub fn with_ai(mut self, handle: ai::AiHandle) -> Self {
        self.ai = handle;
        self
    }

    /// Kết nối dùng chung (để tác vụ AI nền dùng cùng kết nối).
    pub fn db(&self) -> Arc<Mutex<Connection>> {
        self.db.clone()
    }
}

/// Router đầy đủ: `/api/...` và (nếu có) giao diện đã build ở `web_dir`.
pub fn router(state: AppState, web_dir: Option<PathBuf>) -> Router {
    let api = Router::new()
        .route("/health", get(health))
        .route("/summary", get(summary))
        .route("/review/queue", get(review_queue))
        .route("/guided/answer", post(guided_answer))
        .route("/cards/{id}/answer", post(answer))
        .route("/cards/{id}/hint", get(card_hint))
        .route("/items/{id}/known", post(mark_known))
        .route("/items/{id}/intro", post(record_intro))
        .route("/items/{id}/drop", post(mark_dropped))
        .route("/items/{id}/fields/{field}", put(edit_field))
        .route("/items/{id}/regenerate", post(regenerate_item))
        .route("/lessons", get(list_lessons).post(create_lesson))
        .route("/lessons/{id}", get(get_lesson))
        .route("/lessons/{id}/schedule", post(schedule_lesson))
        .route("/lessons/{id}/regenerate", post(regenerate_lesson))
        .route("/topics", get(list_topics))
        .route("/topics/tag", post(tag_topics))
        .route("/kanji/suggestions", get(kanji_suggestions))
        .route("/kanji/{ch}/practice", post(practice_kanji))
        .route("/quick/start", post(quick_start))
        .route("/quick/{id}", get(quick_summary))
        .route("/quick/{id}/finish", post(quick_finish))
        .route("/weak", get(weak_since))
        .route("/kanji/{ch}", get(kanji))
        .route("/components/{ch}", get(component_map))
        .route("/stats/coverage", get(stats_coverage))
        .merge(coach::routes())
        .merge(grammar::routes())
        .merge(documents::routes())
        .merge(plan::routes())
        .merge(progress::routes())
        .fallback(api_not_found)
        .with_state(state);
    let app = Router::new().nest("/api", api);
    match web_dir {
        Some(dir) => {
            let index = ServeFile::new(dir.join("index.html"));
            app.fallback_service(ServeDir::new(dir).fallback(index))
        }
        None => app,
    }
}

// ---------------------------------------------------------------------------------------------
// Lỗi

#[derive(Debug)]
pub enum ApiError {
    BadRequest(String),
    NotFound(String),
    /// Yêu cầu hợp lệ nhưng trái với trạng thái hiện tại; `code` để giao diện xử lý riêng.
    Conflict {
        code: &'static str,
        message: String,
    },
    /// Lỗi kèm mã riêng và mã trạng thái HTTP tuỳ chọn (ví dụ 413, 422, 501).
    Coded {
        status: StatusCode,
        code: &'static str,
        message: String,
    },
    Internal(anyhow::Error),
}

/// Mã lỗi khi trả lời thẻ của mục đã bị «bỏ» hoặc đánh dấu «đã biết» (ví dụ ở thiết bị khác).
pub const CODE_ITEM_HIDDEN: &str = "item_hidden";
/// Mã lỗi khi trả lời thẻ của từ không còn trong dữ liệu gốc (ví dụ do bộ nạp cũ nạp sai).
pub const CODE_ITEM_RETIRED: &str = "item_retired";
const MSG_ITEM_RETIRED: &str =
    "Từ này không còn trong danh sách từ đã đối chiếu; lượt này không được lưu.";
/// Mã lỗi khi trả lời thẻ mới của mục đang tạm gác (`planner::held_new_items`: mẫu cần biết trước
/// chưa vững, hoặc mục ngoài mục tiêu hiện hành) mà lượt ôn đã tải từ trước.
pub const CODE_ITEM_HELD: &str = "item_held";
/// Mã khi «điền từ vào câu» đúng từ mà chưa đúng dạng: lượt chưa được ghi, giao diện cho gõ lại.
pub const CODE_WRONG_FORM: &str = "wrong_form";

impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        ApiError::Internal(e)
    }
}

impl From<rusqlite::Error> for ApiError {
    fn from(e: rusqlite::Error) -> Self {
        ApiError::Internal(e.into())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, message, code) = match self {
            ApiError::BadRequest(m) => (StatusCode::BAD_REQUEST, m, None),
            ApiError::NotFound(m) => (StatusCode::NOT_FOUND, m, None),
            ApiError::Conflict { code, message } => (StatusCode::CONFLICT, message, Some(code)),
            ApiError::Coded {
                status,
                code,
                message,
            } => (status, message, Some(code)),
            ApiError::Internal(e) => {
                tracing::error!("lỗi máy chủ: {e:#}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Lỗi máy chủ, xem log của container".to_string(),
                    None,
                )
            }
        };
        let body = match code {
            Some(code) => json!({ "error": message, "code": code }),
            None => json!({ "error": message }),
        };
        (status, Json(body)).into_response()
    }
}

async fn api_not_found() -> ApiError {
    ApiError::NotFound("Không có API này".to_string())
}

/// Chạy một việc CSDL trong luồng chặn riêng.
async fn with_db<T, F>(state: &AppState, f: F) -> Result<T, ApiError>
where
    T: Send + 'static,
    F: FnOnce(&mut Connection) -> Result<T, ApiError> + Send + 'static,
{
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        let mut guard = db
            .lock()
            .map_err(|_| ApiError::Internal(anyhow!("khoá CSDL bị hỏng")))?;
        f(&mut guard)
    })
    .await
    .map_err(|e| ApiError::Internal(anyhow!("tác vụ CSDL dừng bất thường: {e}")))?
}

fn today() -> NaiveDate {
    Local::now().date_naive()
}

/// Ghi mức của ngày và xét thành tựu sau một lượt học. Lỗi chỉ ghi log: lượt học đã lưu xong, phần
/// động lực không được làm hỏng nó.
fn note_activity(c: &Connection, now: chrono::DateTime<Utc>, day: NaiveDate) {
    if let Err(e) = motivation::after_activity(c, now, day) {
        tracing::warn!("không ghi được mức của ngày: {e:#}");
    }
}

/// Việc AI hằng tuần (rà lộ trình, bằng chứng tiến bộ của tuần vừa xong): xếp vào hàng đợi nền từ
/// luồng học (Hôm nay, Ôn tập, 5 phút) và từ màn Lộ trình, Tiến bộ; mỗi tuần một lần. Không gọi AI ở
/// đây. Lỗi chỉ ghi log để không chặn việc học. Trả `true` khi vừa xếp việc (người gọi đánh thức
/// hàng đợi AI).
fn queue_weekly_ai(c: &Connection, now: chrono::DateTime<Utc>, day: NaiveDate) -> bool {
    let mut queued = false;
    match planner::review::maybe_enqueue(c, now, day) {
        Ok(q) => queued |= q,
        Err(e) => tracing::warn!("không xếp được việc rà lộ trình: {e:#}"),
    }
    match motivation::evidence::maybe_enqueue(c, now, day) {
        Ok(q) => queued |= q,
        Err(e) => tracing::warn!("không xếp được việc bằng chứng tiến bộ: {e:#}"),
    }
    // Lingora Coach: tổng kết tuần mới và việc đổi mục tiêu (chỉ xếp việc, có cổng dữ liệu).
    queued |= crate::coach::trigger::lazy(c, now, day);
    queued
}

// ---------------------------------------------------------------------------------------------
// Handler

async fn health(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    with_db(&s, |c| {
        Ok(json!({
            "ok": true,
            "words": content::count_items(c, content::KIND_WORD)?,
            "kanji": content::count_items(c, content::KIND_KANJI)?,
            "components": content::count_items(c, content::KIND_COMPONENT)?,
            "grammar": content::count_items(c, content::KIND_GRAMMAR)?,
        }))
    })
    .await
    .map(Json)
}

async fn summary(State(s): State<AppState>) -> Result<Json<planner::Summary>, ApiError> {
    let now = Utc::now();
    let day = today();
    with_db(&s, move |c| {
        planner::summary(c, now, day).map_err(ApiError::from)
    })
    .await
    .map(Json)
}

#[derive(Serialize)]
struct QueueCard {
    card_id: i64,
    item_id: i64,
    skill: String,
    state: String,
    reps: i64,
    due: String,
    /// Xem trước khoảng chờ tới lần ôn kế (giây) cho từng nút chấm; chỉ hiển thị, không đổi lịch.
    next_intervals: memory::NextIntervals,
    /// Dạng bài máy chủ chọn cho lượt này.
    exercise: planner::Exercise,
    /// Từ (thẻ «hiểu nghĩa», «đọc được», «nhìn nghĩa nhớ từ»).
    #[serde(skip_serializing_if = "Option::is_none")]
    word: Option<content::WordView>,
    /// Kanji (thẻ kanji).
    #[serde(skip_serializing_if = "Option::is_none")]
    kanji: Option<content::KanjiBrief>,
    /// Mẫu ngữ pháp (thẻ «dùng trong câu»).
    #[serde(skip_serializing_if = "Option::is_none")]
    grammar: Option<content::grammar::GrammarBrief>,
    /// Bước đối chiếu cặp dễ nhầm: mẫu kia (giao diện hiện «Phân biệt với …» và gửi lại `item_id`
    /// làm `contrast_with` khi trả lời). Ghi chú đối chiếu chỉ có trong kết quả trả lời, không có ở đây.
    #[serde(skip_serializing_if = "Option::is_none")]
    contrast_with: Option<ContrastWith>,
    /// Chế độ của câu: `new` (học mới, có hướng dẫn), `review` (ôn ngắn), `intervene` (Coach can
    /// thiệp: mục gặp khó ở từ 2 ngày học khác nhau mà lỗ hổng chưa khắc phục; giao diện giảng lại và
    /// đối chiếu sau khi trả lời).
    mode: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    intervene: Option<Intervene>,
    /// Bài giảng có cấu trúc đã lưu của mẫu ngữ pháp, chỉ kèm thẻ mới (`mode = new`): giao diện giới
    /// thiệu kiến thức trước khi hỏi (Daily Classroom). Chưa có bài giảng thì dùng giải thích đã lưu.
    #[serde(skip_serializing_if = "Option::is_none")]
    lesson: Option<crate::ai::lesson_schema::Lesson>,
    /// C3 · Kết nối kiến thức: điểm giảng của kế hoạch dạy nối mục mới với mục khác, kèm câu ví dụ.
    /// Chỉ kèm thẻ mới (`mode = new`), lấy từ bản kế hoạch đã chốt của ngày.
    #[serde(skip_serializing_if = "Option::is_none")]
    bridge: Option<planner::classroom::Bridge>,
}

#[derive(Serialize)]
struct Intervene {
    days: i64,
    skill: String,
    /// Vòng can thiệp (1 = lần đầu) và cách giảng (`restate`, `alternate`): xem `coach::intervention`.
    round: i64,
    method: &'static str,
    note: String,
    /// Cách «tách chữ Hán» cho từ: các chữ trong từ kèm âm Hán Việt đã xác thực và nghĩa.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    parts: Vec<KanjiPart>,
}

#[derive(Serialize)]
struct KanjiPart {
    literal: String,
    /// Âm Hán Việt chính, chỉ khi đã xác thực (âm AI đoán không dùng để dạy).
    han_viet: Option<String>,
    meaning: Option<String>,
}

/// Các chữ Hán của một từ cho cách giảng «tách chữ Hán».
fn kanji_parts(c: &Connection, literals: &[String]) -> anyhow::Result<Vec<KanjiPart>> {
    let mut out = Vec::new();
    for ch in literals {
        let Some(id) = content::item_id(c, content::LANG_JA, content::KIND_KANJI, ch)? else {
            continue;
        };
        let Some(k) = content::kanji_brief(c, id)? else {
            continue;
        };
        let meaning = match &k.meanings_vi {
            Some(v) if !v.value.is_empty() => Some(v.value.join("; ")),
            _ => (!k.meanings.is_empty()).then(|| k.meanings[..k.meanings.len().min(3)].join("; ")),
        };
        out.push(KanjiPart {
            literal: k.literal,
            han_viet: k
                .han_viet_verified
                .then(|| k.han_viet.first().cloned())
                .flatten(),
            meaning,
        });
    }
    Ok(out)
}

/// Mục gặp khó lặp lại (để đánh dấu câu «Coach can thiệp»), tính một lần cho mỗi lượt tải câu.
fn troubles_now(
    c: &Connection,
) -> anyhow::Result<std::collections::HashMap<i64, assessment::weak::Trouble>> {
    let now = Utc::now();
    let from = now - chrono::Duration::days(crate::coach::GAP_LOOKBACK_DAYS);
    let rows = memory::answers_between(c, from, now + chrono::Duration::seconds(1))?;
    Ok(assessment::weak::repeat_troubles(
        &rows,
        planner::local_day,
        crate::coach::REPEAT_WRONG_DAYS as usize,
    ))
}

fn skill_words(skill: &str) -> &'static str {
    match skill {
        "meaning" => "nghĩa của mục này",
        "reading" => "cách đọc của mục này",
        "recall" => "cách viết của mục này",
        "kanji" => "chữ Hán này",
        "usage" => "cách dùng mẫu này",
        _ => "mục này",
    }
}

#[derive(Serialize)]
struct ContrastWith {
    item_id: i64,
    text: String,
}

/// Dựng một câu từ thẻ: dạng bài và nội dung đã lưu (không gọi AI). `step` là bước đối chiếu cặp dễ
/// nhầm của thẻ này (nếu có).
fn present_card(
    c: &Connection,
    card: memory::CardRow,
    step: Option<&planner::contrast::Step>,
    troubles: &std::collections::HashMap<i64, assessment::weak::Trouble>,
    plans: &planner::classroom::DayPlans,
    scope: &planner::scope::Scope,
) -> anyhow::Result<Option<QueueCard>> {
    let is_kanji = card.skill == memory::Skill::Kanji.as_str();
    let is_usage = card.skill == memory::Skill::Usage.as_str();
    let (mut word, mut kanji, mut grammar) = (None, None, None);
    if is_usage {
        match content::grammar::brief(c, card.item_id)? {
            Some(g) => grammar = Some(g),
            None => return Ok(None),
        }
    } else if is_kanji {
        match content::kanji_brief(c, card.item_id)? {
            Some(mut k) => {
                let learning = profile::learning_items(c)?;
                k.words = content::kanji_card_words(
                    c,
                    k.id,
                    &k.literal,
                    &learning,
                    content::CARD_WORDS_PER_KANJI,
                )?;
                kanji = Some(k);
            }
            None => return Ok(None),
        }
    } else {
        match content::word_view(c, card.item_id)? {
            Some(mut w) => {
                // Câu ví dụ: chú thích từ sếp chưa học, câu ít từ lạ lên trước (Knowledge-aware Content).
                planner::scope::annotate_word(c, scope, &mut w)?;
                word = Some(w);
            }
            None => return Ok(None),
        }
    }
    let mut exercise = match step {
        Some(s) => planner::Exercise::contrast(s),
        None => planner::exercise_for_on(c, &card, today())?,
    };
    // Đề bài ngữ pháp: từ ngoài mục tiêu không được thành rào cản trả lời, nên chú thích từ sếp chưa
    // học, theo kỹ năng đang kiểm (không lộ chính thứ đang kiểm).
    if let Some(id) = exercise.sentence_id {
        exercise.support = word
            .iter()
            .flat_map(|w| &w.examples)
            .find(|e| e.id == id)
            .map(|e| e.support.clone())
            .unwrap_or_default();
    } else if let Some(data) = exercise.data.as_ref() {
        exercise.support = planner::scope::exercise_support(c, scope, data, &[card.item_id])?;
    }
    // Từ hỗ trợ còn chỉ có nghĩa tiếng Anh: xếp việc dịch nhanh ở nền (rẻ, mỗi từ một lần).
    let mut english: Vec<i64> = planner::scope::english_only(&exercise.support);
    if let Some(w) = &word {
        for ex in &w.examples {
            english.extend(planner::scope::english_only(&ex.support));
        }
    }
    ai::word_gloss::enqueue_best_effort(c, &english, Utc::now());
    if exercise.kind != assessment::EXERCISE_FLIP {
        exercise.hint_steps =
            planner::hint::cues(c, &card, exercise.exercise_id, step.map(|s| s.partner_id))?.len();
    }
    let next_intervals = memory::next_intervals(&card, Utc::now())?;
    // Coach chỉ can thiệp ở đúng thẻ của kỹ năng đang gặp khó: yếu cách đọc thì thẻ “đọc được” mới là
    // câu can thiệp; thẻ “hiểu nghĩa” của cùng mục vẫn là câu ôn thường, không mang lời “gặp khó”.
    let trouble = assessment::weak::trouble_on(troubles, card.item_id, &card.skill);
    let lesson = if is_usage && card.state == "new" && trouble.is_none() {
        crate::ai::stored_lesson(c, card.item_id, content::FIELD_LESSON)?.map(|(l, _)| l)
    } else {
        None
    };
    // «Mới» tính theo cả mục: thẻ kỹ năng vừa mở của từ đã học (thẻ «nhớ ra từ» của 人 sau khi đã ôn
    // nghĩa, cách đọc) là câu ôn của mục quen, không giới thiệu lại như kiến thức mới.
    let mode = if trouble.is_some() {
        "intervene"
    } else if card.state == "new" && !memory::item_reviewed(c, card.item_id)? {
        "new"
    } else {
        "review"
    };
    let bridge = if mode == "new" {
        plans.bridge(c, card.item_id)?
    } else {
        None
    };
    let intervene = match trouble {
        Some(t) => {
            let (round, method) = crate::coach::intervention(t.days);
            let alternate = method == crate::coach::TeachMethod::Alternate;
            let parts = match &word {
                Some(w) if alternate => kanji_parts(c, &w.kanji)?,
                _ => Vec::new(),
            };
            let then = if alternate {
                "Lần trước em giảng lại mà chưa vững, nên lần này em đổi cách giảng."
            } else {
                "Trả lời xong, em giảng lại và đối chiếu."
            };
            Some(Intervene {
                days: t.days,
                skill: t.skill.clone(),
                round,
                method: method.as_str(),
                note: format!(
                    "Sếp đã gặp khó với {} ở {} ngày học khác nhau. {then}",
                    skill_words(&t.skill),
                    t.days
                ),
                parts,
            })
        }
        None => None,
    };
    Ok(Some(QueueCard {
        card_id: card.id,
        item_id: card.item_id,
        skill: card.skill,
        state: card.state,
        reps: card.reps,
        due: db::ts(card.due),
        next_intervals,
        exercise,
        word,
        kanji,
        grammar,
        contrast_with: step.map(|s| ContrastWith {
            item_id: s.partner_id,
            text: s.partner_text.clone(),
        }),
        mode,
        intervene,
        lesson,
        bridge,
    }))
}

/// Kế hoạch dạy của ngày cho các thẻ mới trong lô (chốt phiên bản khi Unit được dùng lần đầu trong ngày).
fn day_plans(
    c: &Connection,
    cards: &[memory::CardRow],
) -> anyhow::Result<planner::classroom::DayPlans> {
    let ids: Vec<i64> = cards
        .iter()
        .filter(|c| c.state == "new")
        .map(|c| c.item_id)
        .collect();
    planner::classroom::DayPlans::load(c, &ids, today(), Utc::now())
}

#[derive(Serialize)]
struct QueueResponse {
    cards: Vec<QueueCard>,
    next_due: Option<String>,
    new_today: i64,
    new_limit: i64,
    /// Câu dò cho mục «đã biết» (Mốc 5): giao diện xen vào lượt ôn, trả lời qua `/probes/{id}/answer`.
    probes: Vec<planner::probe::ProbeCard>,
    /// C4: bài luyện có hướng dẫn của kế hoạch dạy, chạy sau trang giới thiệu các mục mới.
    guided: Vec<planner::guided::GuidedExercise>,
}

/// Bài luyện có hướng dẫn cho các thẻ mới của lô.
fn guided_for(
    c: &Connection,
    plans: &planner::classroom::DayPlans,
    cards: &[QueueCard],
) -> anyhow::Result<Vec<planner::guided::GuidedExercise>> {
    let new_ids: Vec<i64> = cards
        .iter()
        .filter(|q| q.state == "new")
        .map(|q| q.item_id)
        .collect();
    if new_ids.is_empty() {
        return Ok(Vec::new());
    }
    let learned = planner::guided::learned_items(c)?;
    planner::guided::for_queue(c, plans, &new_ids, &learned)
}

async fn review_queue(State(s): State<AppState>) -> Result<Json<QueueResponse>, ApiError> {
    let now = Utc::now();
    let day = today();
    let (out, queued) = with_db(&s, move |c| {
        let q = planner::review_queue(c, now, day, QUEUE_LIMIT)?;
        let troubles = troubles_now(c)?;
        let plans = day_plans(c, &q.cards)?;
        let scope = planner::scope::Scope::load(c)?;
        let mut cards = Vec::with_capacity(q.cards.len());
        for card in q.cards {
            let step = q.contrast.get(&card.id);
            if let Some(qc) = present_card(c, card, step, &troubles, &plans, &scope)? {
                cards.push(qc);
            }
        }
        let guided = guided_for(c, &plans, &cards)?;
        let queued = queue_weekly_ai(c, now, day);
        Ok((
            QueueResponse {
                cards,
                next_due: q.next_due.map(db::ts),
                new_today: q.new_today,
                new_limit: q.new_limit,
                probes: q.probes,
                guided,
            },
            queued,
        ))
    })
    .await?;
    if queued {
        s.ai.wake();
    }
    Ok(Json(out))
}

#[derive(Deserialize)]
struct AnswerBody {
    /// Thẻ lật: nút again, hard, good, easy.
    #[serde(default)]
    rating: Option<String>,
    response_ms: i64,
    /// Lúc câu hiện lên, RFC 3339.
    shown_at: String,
    /// flip (mặc định), choice, kana_input, cloze, matching, ordering.
    #[serde(default)]
    exercise_type: Option<String>,
    /// «Chọn nghĩa»: phương án đã chọn.
    #[serde(default)]
    choice: Option<String>,
    /// «Gõ cách đọc»: chữ đã gõ.
    #[serde(default)]
    typed: Option<String>,
    /// Buổi 5 phút chứa lượt này.
    #[serde(default)]
    session_id: Option<i64>,
    /// Bài ngữ pháp đã lưu mà sếp đang trả lời (thẻ «dùng trong câu»).
    #[serde(default)]
    exercise_id: Option<i64>,
    /// Câu kiểm tra lại hẹn từ lần nhầm hai mẫu (giao diện lấy từ hàng ôn).
    #[serde(default)]
    recheck_id: Option<i64>,
    /// «Sắp xếp câu»: chỉ số các mảnh theo thứ tự sếp xếp.
    #[serde(default)]
    order: Option<Vec<usize>>,
    /// «Ghép cặp»: các cặp [vế trái, vế phải] sếp ghép.
    #[serde(default)]
    pairs: Option<Vec<(String, String)>>,
    /// «Sửa câu sai»: chỉ số mảnh sếp chọn là sai (chữ sửa nằm ở `typed`).
    #[serde(default)]
    piece: Option<usize>,
    /// Số gợi ý đã mở trước khi trả lời (0–2). Đúng sau gợi ý thì chỉ được «Khó».
    #[serde(default)]
    hints_used: i64,
    /// Đã bấm «Xem đáp án»: tính là «Quên»; không cần gửi câu trả lời.
    #[serde(default)]
    gave_up: bool,
    /// Bước đối chiếu cặp dễ nhầm: id mẫu kia (thẻ «dùng trong câu», dạng `choice`).
    #[serde(default)]
    contrast_with: Option<i64>,
}

/// Câu ghi vào dòng lỗi khi sếp xem đáp án thay vì trả lời.
const GAVE_UP_GIVEN: &str = "(xem đáp án)";

/// Gợi ý theo bước: `GET /cards/{id}/hint?step=1[&exercise_id=][&contrast_with=]`. Chỉ đọc dữ liệu
/// đã lưu và do code tính; việc ghi nhận «đã dùng gợi ý» là của lượt trả lời (`hints_used`).
#[derive(Deserialize)]
struct HintQuery {
    step: usize,
    #[serde(default)]
    exercise_id: Option<i64>,
    #[serde(default)]
    contrast_with: Option<i64>,
}

async fn card_hint(
    State(s): State<AppState>,
    Path(card_id): Path<i64>,
    Query(q): Query<HintQuery>,
) -> Result<Json<planner::hint::Hint>, ApiError> {
    with_db(&s, move |c| {
        let card = memory::get_card(c, card_id)?
            .ok_or_else(|| ApiError::NotFound(format!("Không có thẻ {card_id}")))?;
        planner::hint::hint(c, &card, q.exercise_id, q.contrast_with, q.step)?
            .ok_or_else(|| ApiError::NotFound("Không còn gợi ý nào ở bước này".to_string()))
    })
    .await
    .map(Json)
}

#[derive(Serialize)]
struct AnswerResponse {
    card_id: i64,
    log_id: i64,
    due: String,
    state: String,
    scheduled_days: i64,
    /// Mức đã ghi: again, hard, good, easy.
    rating: &'static str,
    /// Câu chấm tự động: đúng hay sai.
    #[serde(skip_serializing_if = "Option::is_none")]
    correct: Option<bool>,
    /// Câu chấm tự động: đáp án đúng để hiện lại.
    #[serde(skip_serializing_if = "Option::is_none")]
    expected: Option<String>,
    /// «Chọn nghĩa»: danh sách nghĩa được tính là đúng. Một nghĩa có thể chứa «; » (như «mắc lỗi;
    /// làm sai») nên giao diện so từng phương án với danh sách này, không tách chuỗi `expected`.
    #[serde(skip_serializing_if = "Option::is_none")]
    expected_list: Option<Vec<String>>,
    /// Câu sai đã ghi (AI phân tích nhóm lỗi ở nền). Có thể sửa bằng «tính là đúng» qua `log_id`.
    #[serde(skip_serializing_if = "Option::is_none")]
    mistake_id: Option<i64>,
    /// Bài ngữ pháp: gợi ý tiếng Việt đã lưu (không đi kèm bài lúc hỏi, hiện lại sau khi trả lời).
    #[serde(skip_serializing_if = "Option::is_none")]
    hint_vi: Option<String>,
    /// Phản hồi ngắn của bài ngữ pháp vừa làm (vì sao đáp án đúng), nếu bài có.
    #[serde(skip_serializing_if = "Option::is_none")]
    feedback_vi: Option<String>,
    /// Bài sửa câu sai: vì sao câu gốc sai (AI ghi khi soạn), nếu bài có.
    #[serde(skip_serializing_if = "Option::is_none")]
    error_reason_vi: Option<String>,
    /// Bước đối chiếu: ghi chú đối chiếu đã lưu của hai mẫu, nếu có.
    #[serde(skip_serializing_if = "Option::is_none")]
    contrast_note: Option<String>,
    /// Xem đáp án (không phải câu sai oan nên không có «tính là đúng»).
    gave_up: bool,
    /// Câu đúng nhưng không dùng mẫu đang luyện: giao diện nói rõ và hẹn kiểm lại bằng câu khác.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    off_target: bool,
    /// Câu đúng nhưng đã mở gợi ý lộ một phần đáp án: chấm «Quên» (chưa tính là tự nhớ).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    hint_revealed: bool,
}

fn rating_name(g: memory::Grade) -> &'static str {
    match g {
        memory::Grade::Again => "again",
        memory::Grade::Hard => "hard",
        memory::Grade::Good => "good",
        memory::Grade::Easy => "easy",
    }
}

/// Kết quả chấm một lượt.
struct Graded {
    grade: memory::Grade,
    /// Câu chấm tự động: đúng hay sai (`None` với thẻ lật).
    correct: Option<bool>,
    expected: Option<String>,
    /// «Chọn nghĩa»: các nghĩa được tính là đúng (xem `AnswerResponse::expected_list`).
    expected_list: Option<Vec<String>>,
    /// Câu sếp trả lời (để ghi kèm dòng lỗi).
    given: Option<String>,
    /// Bài ngữ pháp đã chấm.
    exercise_id: Option<i64>,
    /// Câu đúng nhưng không dùng mẫu đang luyện (xem `assessment::Verdict::on_target`).
    off_target: bool,
}

impl Graded {
    fn auto(correct: bool, expected: String, given: String) -> Self {
        Self {
            grade: assessment::grade_for(correct),
            correct: Some(correct),
            expected: Some(expected),
            expected_list: None,
            given: Some(given),
            exercise_id: None,
            off_target: false,
        }
    }

    /// «Chọn nghĩa»: kèm danh sách nghĩa đúng.
    fn with_list(mut self, list: Vec<String>) -> Self {
        self.expected_list = Some(list);
        self
    }
}

/// Chấm ở máy chủ: thẻ lật theo nút; «chọn nghĩa», «gõ cách đọc» và bài ngữ pháp theo nội dung đã
/// lưu (không gọi AI). Trả kết quả chấm hoặc lỗi 400.
fn grade_answer(
    c: &Connection,
    card: &memory::CardRow,
    body: &AnswerBody,
    exercise_type: &str,
) -> Result<Graded, ApiError> {
    let is_usage = card.skill == memory::Skill::Usage.as_str();
    if body.gave_up {
        return gave_up_graded(c, card, body, exercise_type);
    }
    if is_usage {
        if let Some(partner) = body.contrast_with {
            if exercise_type != assessment::EXERCISE_CHOICE {
                return Err(ApiError::BadRequest(
                    "bước đối chiếu chỉ dùng dạng “chọn đáp án”".to_string(),
                ));
            }
            let chosen = body
                .choice
                .as_deref()
                .ok_or_else(|| ApiError::BadRequest("thiếu choice".to_string()))?;
            let (ok, expected) = planner::contrast::check(c, card.item_id, partner, chosen)?
                .ok_or_else(|| ApiError::NotFound("Không dựng được câu đối chiếu".to_string()))?;
            return Ok(Graded::auto(ok, expected, chosen.to_string()));
        }
    }
    match exercise_type {
        assessment::EXERCISE_FLIP => {
            let rating = body.rating.as_deref().unwrap_or("");
            let grade = assessment::grade_flip(rating).ok_or_else(|| {
                ApiError::BadRequest("rating phải là again, hard, good hoặc easy".to_string())
            })?;
            Ok(Graded {
                grade,
                correct: None,
                expected: None,
                expected_list: None,
                given: None,
                exercise_id: None,
                off_target: false,
            })
        }
        assessment::EXERCISE_CHOICE if !is_usage => {
            let chosen = body
                .choice
                .as_deref()
                .ok_or_else(|| ApiError::BadRequest("thiếu choice".to_string()))?;
            let meanings = choice_meanings(c, card)?;
            let correct = assessment::check_choice(chosen, &meanings);
            Ok(Graded::auto(correct, meanings.join("; "), chosen.to_string()).with_list(meanings))
        }
        assessment::EXERCISE_KANA_INPUT => {
            if card.skill != memory::Skill::Reading.as_str() {
                return Err(ApiError::BadRequest(
                    "“gõ cách đọc” chỉ dùng cho thẻ đọc được".to_string(),
                ));
            }
            let typed = body
                .typed
                .as_deref()
                .ok_or_else(|| ApiError::BadRequest("thiếu typed".to_string()))?;
            let word = content::word_view(c, card.item_id)?
                .ok_or_else(|| ApiError::NotFound(format!("Không có từ {}", card.item_id)))?;
            // Cách đọc khác của cùng một từ (行く: いく, ゆく) cũng là đúng.
            let correct = std::iter::once(&word.reading)
                .chain(&word.also_read)
                .any(|r| assessment::check_kana(typed, r));
            Ok(Graded::auto(correct, word.reading, typed.to_string()))
        }
        assessment::EXERCISE_CLOZE if card.skill == memory::Skill::Recall.as_str() => {
            let typed = body
                .typed
                .as_deref()
                .ok_or_else(|| ApiError::BadRequest("thiếu typed".to_string()))?;
            let (cloze, word) = word_cloze_of(c, card)?;
            let verdict = planner::word_cloze::check(cloze.as_ref(), &word, typed);
            if verdict == planner::word_cloze::Verdict::WrongForm {
                return Err(ApiError::Coded {
                    status: StatusCode::UNPROCESSABLE_ENTITY,
                    code: CODE_WRONG_FORM,
                    message: planner::word_cloze::MSG_WRONG_FORM.to_string(),
                });
            }
            Ok(Graded::auto(
                verdict == planner::word_cloze::Verdict::Right,
                planner::word_cloze::expected(cloze.as_ref(), &word),
                typed.trim().to_string(),
            ))
        }
        assessment::EXERCISE_CHOICE
        | assessment::EXERCISE_CLOZE
        | assessment::EXERCISE_MATCHING
        | assessment::EXERCISE_ORDERING
        | assessment::EXERCISE_CORRECTION
        | assessment::EXERCISE_CONJUGATION
        | assessment::EXERCISE_SITUATION => grade_grammar(c, card, body, exercise_type),
        other => Err(ApiError::BadRequest(format!(
            "dạng bài chưa hỗ trợ: {other}"
        ))),
    }
}

/// Câu «điền từ vào câu» của lượt này (dựng lại như lúc tải hàng đợi) và từ của thẻ.
fn word_cloze_of(
    c: &Connection,
    card: &memory::CardRow,
) -> Result<(Option<planner::word_cloze::WordCloze>, content::WordView), ApiError> {
    let word = content::word_view(c, card.item_id)?
        .ok_or_else(|| ApiError::NotFound(format!("Không có từ {}", card.item_id)))?;
    Ok((planner::word_cloze::for_card(c, card)?, word))
}

/// Nghĩa đúng của câu «chọn nghĩa»: thẻ hiểu nghĩa của từ, hoặc thẻ kanji (nghĩa tiếng Việt của chữ).
fn choice_meanings(c: &Connection, card: &memory::CardRow) -> Result<Vec<String>, ApiError> {
    if card.skill == memory::Skill::Kanji.as_str() {
        return content::kanji_meanings_vi(c, card.item_id)?.ok_or_else(|| {
            ApiError::NotFound(format!("Chữ {} chưa có nghĩa tiếng Việt", card.item_id))
        });
    }
    if card.skill != memory::Skill::Meaning.as_str() {
        return Err(ApiError::BadRequest(
            "“chọn nghĩa” chỉ dùng cho thẻ hiểu nghĩa hoặc thẻ kanji".to_string(),
        ));
    }
    let word = content::word_view(c, card.item_id)?
        .ok_or_else(|| ApiError::NotFound(format!("Không có từ {}", card.item_id)))?;
    Ok(word.display_meanings())
}

/// «Xem đáp án»: câu bị chấm sai, đáp án đúng lấy từ dữ liệu đã lưu như lúc chấm thường.
fn gave_up_graded(
    c: &Connection,
    card: &memory::CardRow,
    body: &AnswerBody,
    exercise_type: &str,
) -> Result<Graded, ApiError> {
    if exercise_type == assessment::EXERCISE_FLIP {
        return Err(ApiError::BadRequest(
            "thẻ lật không có thang gợi ý".to_string(),
        ));
    }
    let mut expected_list = None;
    let (expected, exercise_id) = if card.skill == memory::Skill::Usage.as_str() {
        if let Some(partner) = body.contrast_with {
            let q = planner::contrast::question(c, card.item_id, partner)?
                .ok_or_else(|| ApiError::NotFound("Không dựng được câu đối chiếu".to_string()))?;
            (q.correct, None)
        } else {
            let ex_id = body
                .exercise_id
                .ok_or_else(|| ApiError::BadRequest("thiếu exercise_id".to_string()))?;
            let row = exercise::exercise(c, ex_id)?
                .ok_or_else(|| ApiError::NotFound(format!("Không có bài {ex_id}")))?;
            if row.item_id != card.item_id || row.payload.kind() != exercise_type {
                return Err(ApiError::BadRequest(
                    "bài này không khớp thẻ hoặc dạng bài".to_string(),
                ));
            }
            (exercise::expected_text(&row), Some(ex_id))
        }
    } else {
        match exercise_type {
            assessment::EXERCISE_CHOICE => {
                let meanings = choice_meanings(c, card)?;
                let joined = meanings.join("; ");
                expected_list = Some(meanings);
                (joined, None)
            }
            assessment::EXERCISE_KANA_INPUT => {
                let word = content::word_view(c, card.item_id)?
                    .ok_or_else(|| ApiError::NotFound(format!("Không có từ {}", card.item_id)))?;
                (word.reading, None)
            }
            assessment::EXERCISE_CLOZE if card.skill == memory::Skill::Recall.as_str() => {
                let (cloze, word) = word_cloze_of(c, card)?;
                (planner::word_cloze::expected(cloze.as_ref(), &word), None)
            }
            other => {
                return Err(ApiError::BadRequest(format!(
                    "dạng bài chưa hỗ trợ: {other}"
                )))
            }
        }
    };
    Ok(Graded {
        grade: assessment::grade_for(false),
        correct: Some(false),
        expected: Some(expected),
        expected_list,
        given: Some(GAVE_UP_GIVEN.to_string()),
        exercise_id,
        off_target: false,
    })
}

/// Các trường câu trả lời của một bài ngữ pháp (dùng chung cho lượt ôn và lượt làm thử).
#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct ResponseFields {
    #[serde(default)]
    pub choice: Option<String>,
    #[serde(default)]
    pub typed: Option<String>,
    #[serde(default)]
    pub order: Option<Vec<usize>>,
    #[serde(default)]
    pub pairs: Option<Vec<(String, String)>>,
    #[serde(default)]
    pub piece: Option<usize>,
}

/// Câu trả lời cho một bài ngữ pháp, theo dạng bài.
pub(crate) fn exercise_response(
    f: &ResponseFields,
    exercise_type: &str,
) -> Result<assessment::Response, ApiError> {
    let missing = |what: &str| ApiError::BadRequest(format!("thiếu {what}"));
    Ok(match exercise_type {
        assessment::EXERCISE_CHOICE | assessment::EXERCISE_SITUATION => {
            assessment::Response::Choice(f.choice.clone().ok_or_else(|| missing("choice"))?)
        }
        assessment::EXERCISE_CLOZE | assessment::EXERCISE_CONJUGATION => {
            assessment::Response::Typed(f.typed.clone().ok_or_else(|| missing("typed"))?)
        }
        assessment::EXERCISE_ORDERING => {
            assessment::Response::Order(f.order.clone().ok_or_else(|| missing("order"))?)
        }
        assessment::EXERCISE_CORRECTION => assessment::Response::Correction {
            index: f.piece.ok_or_else(|| missing("piece"))?,
            typed: f.typed.clone().ok_or_else(|| missing("typed"))?,
        },
        _ => assessment::Response::Pairs(f.pairs.clone().ok_or_else(|| missing("pairs"))?),
    })
}

fn grammar_response(
    body: &AnswerBody,
    exercise_type: &str,
) -> Result<assessment::Response, ApiError> {
    exercise_response(
        &ResponseFields {
            choice: body.choice.clone(),
            typed: body.typed.clone(),
            order: body.order.clone(),
            pairs: body.pairs.clone(),
            piece: body.piece,
        },
        exercise_type,
    )
}

/// Chấm bài ngữ pháp của thẻ «dùng trong câu»: đáp án lấy từ bài đã lưu.
fn grade_grammar(
    c: &Connection,
    card: &memory::CardRow,
    body: &AnswerBody,
    exercise_type: &str,
) -> Result<Graded, ApiError> {
    if card.skill != memory::Skill::Usage.as_str() {
        return Err(ApiError::BadRequest(format!(
            "dạng bài “{exercise_type}” chỉ dùng cho thẻ mẫu ngữ pháp"
        )));
    }
    let ex_id = body
        .exercise_id
        .ok_or_else(|| ApiError::BadRequest("thiếu exercise_id".to_string()))?;
    let row = exercise::exercise(c, ex_id)?
        .ok_or_else(|| ApiError::NotFound(format!("Không có bài {ex_id}")))?;
    if row.item_id != card.item_id {
        return Err(ApiError::BadRequest(
            "bài này không thuộc mẫu của thẻ".to_string(),
        ));
    }
    if row.payload.kind() != exercise_type {
        return Err(ApiError::BadRequest(format!(
            "bài {ex_id} là dạng “{}”, không phải “{exercise_type}”",
            row.payload.kind()
        )));
    }
    let response = grammar_response(body, exercise_type)?;
    let verdict = assessment::grade_exercise(&row, &response).map_err(ApiError::BadRequest)?;
    Ok(Graded {
        grade: assessment::grade_for(verdict.correct),
        correct: Some(verdict.correct),
        expected: Some(verdict.expected),
        expected_list: None,
        given: Some(verdict.given),
        exercise_id: Some(ex_id),
        off_target: !verdict.on_target,
    })
}

async fn answer(
    State(s): State<AppState>,
    Path(card_id): Path<i64>,
    Json(body): Json<AnswerBody>,
) -> Result<Json<AnswerResponse>, ApiError> {
    let exercise_type = body
        .exercise_type
        .clone()
        .unwrap_or_else(|| assessment::EXERCISE_FLIP.to_string());
    if !assessment::is_known_exercise(&exercise_type) {
        return Err(ApiError::BadRequest(format!(
            "dạng bài chưa hỗ trợ: {exercise_type}"
        )));
    }
    if exercise_type == assessment::EXERCISE_FLIP
        && assessment::grade_flip(body.rating.as_deref().unwrap_or("")).is_none()
    {
        return Err(ApiError::BadRequest(
            "rating phải là again, hard, good hoặc easy".to_string(),
        ));
    }
    if !(0..=memory::MAX_HINT_STEPS).contains(&body.hints_used) {
        return Err(ApiError::BadRequest(format!(
            "hints_used phải từ 0 tới {}",
            memory::MAX_HINT_STEPS
        )));
    }
    if exercise_type == assessment::EXERCISE_FLIP && (body.hints_used > 0 || body.gave_up) {
        return Err(ApiError::BadRequest(
            "thẻ lật không có thang gợi ý".to_string(),
        ));
    }
    if !(0..=MAX_RESPONSE_MS).contains(&body.response_ms) {
        return Err(ApiError::BadRequest(
            "response_ms phải từ 0 tới 86400000".to_string(),
        ));
    }
    let shown_at = db::parse_ts(&body.shown_at)
        .map_err(|_| ApiError::BadRequest("shown_at phải theo RFC 3339".to_string()))?;
    let now = Utc::now();
    let coach_queued = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let coach_flag = coach_queued.clone();
    let resp = with_db(&s, move |c| {
        let coach_queued = coach_flag;
        // Kiểm trạng thái của mục ngay trước khi ghi, trong cùng khoá CSDL: thẻ lấy từ danh sách
        // cũ (ví dụ máy tính còn giữ thẻ của từ vừa bị bỏ trên điện thoại) không được đổi lịch
        // và không được ghi nhật ký.
        let card = memory::get_card(c, card_id)?
            .ok_or_else(|| ApiError::NotFound(format!("Không có thẻ {card_id}")))?;
        if let Some(state) = profile::state_of(c, card.item_id)? {
            if state.hides_from_review() {
                return Err(ApiError::Conflict {
                    code: CODE_ITEM_HIDDEN,
                    message: match state {
                        profile::ItemState::Dropped => {
                            "Mục này đã bị bỏ (có thể ở thiết bị khác); lượt này không được lưu."
                        }
                        _ => "Mục này đã được đánh dấu “đã biết”; lượt này không được lưu.",
                    }
                    .to_string(),
                });
            }
        }
        if content::is_retired(c, card.item_id)? {
            return Err(ApiError::Conflict {
                code: CODE_ITEM_RETIRED,
                message: MSG_ITEM_RETIRED.to_string(),
            });
        }
        // Cùng điều kiện gác như lúc tải hàng đợi: mẫu cần biết trước có thể vừa được AI thêm sau
        // khi lượt ôn đã tải thẻ.
        if planner::held_new_items(c)?.contains(&card.item_id) {
            return Err(ApiError::Conflict {
                code: CODE_ITEM_HELD,
                message: "Mục này tạm chưa học (cần vững mẫu nền trước, hoặc ngoài mục tiêu hiện tại); lượt này không được lưu.".to_string(),
            });
        }
        if let Some(sid) = body.session_id {
            if !motivation::session_exists(c, sid)? {
                return Err(ApiError::BadRequest(format!("Không có buổi học {sid}")));
            }
        }
        let graded = grade_answer(c, &card, &body, &exercise_type)?;
        // Đã dùng gợi ý thì đúng chỉ được «Khó»; gợi ý lộ một phần đáp án hay xem đáp án là «Quên».
        let revealed = body.hints_used > 0
            && planner::hint::revealed(
                &planner::hint::cues(c, &card, body.exercise_id, body.contrast_with)?,
                body.hints_used as usize,
            );
        let hints = memory::HintUse {
            steps: body.hints_used,
            gave_up: body.gave_up,
            revealed,
        };
        let grade = match graded.correct {
            Some(ok) => assessment::grade_with_hints(ok, &hints),
            None => graded.grade,
        };
        // Câu đúng nhưng không dùng mẫu đang luyện: chưa chứng minh sếp nhớ mẫu, nên tối đa «Khó»
        // (lịch ôn hẹn sớm hơn, bộ tính lỗ hổng không coi là đã nhớ lâu) và không ghi câu sai.
        let grade = if graded.off_target && matches!(grade, memory::Grade::Good | memory::Grade::Easy) {
            memory::Grade::Hard
        } else {
            grade
        };
        let ans = memory::Answer {
            grade,
            shown_at,
            response_ms: body.response_ms,
            exercise_type: exercise_type.clone(),
            session_id: body.session_id,
        };
        // Lượt trả lời, dòng «câu sai» và việc phân tích lỗi cùng một giao dịch.
        let tx = c.transaction()?;
        let out = memory::answer_hinted_in(&tx, card_id, &ans, hints, now)?
            .ok_or_else(|| ApiError::NotFound(format!("Không có thẻ {card_id}")))?;
        // Bằng chứng theo đúng phiên bản kế hoạch dạy đã chốt của ngày (C3).
        planner::classroom::record_evidence(&tx, out.log_id, card.item_id, today())?;
        let mut mistake_id = None;
        if graded.correct == Some(false) {
            mistake_id = Some(mistake::record_wrong(
                &tx,
                &WrongAnswer {
                    log_id: out.log_id,
                    card_id,
                    item_id: card.item_id,
                    exercise_id: graded.exercise_id,
                    exercise_type: &exercise_type,
                    given: graded.given.as_deref().unwrap_or(""),
                    expected: graded.expected.as_deref().unwrap_or(""),
                },
                now,
            )?);
        }
        if let Some(rid) = body.recheck_id {
            planner::recheck::mark_done(&tx, rid, card.item_id, now)?;
        }
        // Sai một mẫu có mẫu dễ nhầm đã học: lượt ôn kế có bước đối chiếu. Câu sai ngay trong
        // bước đối chiếu hay câu kiểm tra lại thì không xếp thêm.
        if let Some(mid) = mistake_id {
            if card.skill == memory::Skill::Usage.as_str()
                && body.recheck_id.is_none()
                && body.contrast_with.is_none()
            {
                planner::contrast::schedule_after_wrong(
                    &tx,
                    card.item_id,
                    mid,
                    now,
                    planner::local_day(now),
                )?;
            }
        }
        // Chỉ hiện lại sau khi đã trả lời.
        let row = match graded.exercise_id {
            Some(id) => exercise::exercise(&tx, id)?,
            None => None,
        };
        let text_of = |f: &dyn Fn(&exercise::Payload) -> &str| {
            row.as_ref()
                .map(|r| f(&r.payload).trim().to_string())
                .filter(|t| !t.is_empty())
        };
        let hint_vi = text_of(&|p| p.hint_vi());
        let feedback_vi = text_of(&|p| p.feedback_vi());
        let error_reason_vi = text_of(&|p| p.error_reason_vi());
        let contrast_note = match body.contrast_with {
            Some(p) => planner::contrast::note(&tx, card.item_id, p)?,
            None => None,
        };
        tx.commit()?;
        let day = planner::local_day(now);
        note_activity(c, now, day);
        // Lingora Coach: đủ lượt mới thì xếp việc xem lại (chỉ xếp việc, không gọi AI).
        match crate::coach::trigger::on_answers(c, now, day) {
            Ok(q) => coach_queued.store(q, std::sync::atomic::Ordering::Relaxed),
            Err(e) => tracing::warn!("không xếp được việc xem lại của Coach: {e:#}"),
        }
        Ok(AnswerResponse {
            card_id: out.card_id,
            log_id: out.log_id,
            due: db::ts(out.due),
            state: out.state,
            scheduled_days: out.scheduled_days,
            rating: rating_name(grade),
            correct: graded.correct,
            expected: graded.expected,
            expected_list: graded.expected_list,
            mistake_id,
            hint_vi,
            feedback_vi,
            error_reason_vi,
            contrast_note,
            gave_up: body.gave_up,
            off_target: graded.off_target,
            hint_revealed: revealed && graded.correct == Some(true) && !body.gave_up,
        })
    })
    .await?;
    if resp.mistake_id.is_some() || coach_queued.load(std::sync::atomic::Ordering::Relaxed) {
        s.ai.wake();
    }
    Ok(Json(resp))
}

#[derive(Deserialize)]
struct IntroBody {
    /// Thời gian trang “Kiến thức mới” của mục ở trên màn hình khi app đang mở (mili giây; giao diện
    /// không tính lúc chuyển tab hay tắt màn hình).
    ms: i64,
    /// Sếp bấm “Sếp biết rồi? Kiểm tra luôn” ở trang này.
    #[serde(default)]
    skipped: bool,
}

/// Ghi thời gian xem trang giới thiệu một mục mới (nhật ký thời gian, không phải lượt trả lời, không
/// đụng lịch ôn). Dùng để dự kiến thời gian học mới tính cả phần giảng.
async fn record_intro(
    State(s): State<AppState>,
    Path(item_id): Path<i64>,
    Json(body): Json<IntroBody>,
) -> Result<Json<Value>, ApiError> {
    if body.ms < 0 {
        return Err(ApiError::BadRequest("ms phải ≥ 0".into()));
    }
    let now = Utc::now();
    with_db(&s, move |c| {
        let Some(kind) = content::item_kind(c, item_id)? else {
            return Err(ApiError::NotFound(format!("Không có mục {item_id}")));
        };
        let level = content::jlpt_level_of(c, item_id)?;
        let quality = memory::record_intro(c, item_id, &kind, level, body.ms, body.skipped, now)?;
        Ok(json!({ "item_id": item_id, "recorded": true, "quality": quality }))
    })
    .await
    .map(Json)
}

async fn mark_known(
    State(s): State<AppState>,
    Path(item_id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    set_item_state(s, item_id, profile::ItemState::KnownBefore).await
}

async fn mark_dropped(
    State(s): State<AppState>,
    Path(item_id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    set_item_state(s, item_id, profile::ItemState::Dropped).await
}

async fn set_item_state(
    s: AppState,
    item_id: i64,
    state: profile::ItemState,
) -> Result<Json<Value>, ApiError> {
    let now = Utc::now();
    with_db(&s, move |c| {
        if !content::item_exists(c, item_id)? {
            return Err(ApiError::NotFound(format!("Không có mục {item_id}")));
        }
        profile::set_state(c, item_id, state, now)?;
        Ok(json!({ "item_id": item_id, "state": state.as_str() }))
    })
    .await
    .map(Json)
}

fn single_char(s: &str) -> Result<String, ApiError> {
    let mut chars = s.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => Ok(c.to_string()),
        _ => Err(ApiError::BadRequest("Cần đúng một chữ".to_string())),
    }
}

#[derive(Serialize)]
struct CardBrief {
    card_id: i64,
    state: String,
    reps: i64,
    due: String,
}

impl From<memory::CardRow> for CardBrief {
    fn from(c: memory::CardRow) -> Self {
        Self {
            card_id: c.id,
            state: c.state,
            reps: c.reps,
            due: db::ts(c.due),
        }
    }
}

#[derive(Serialize)]
struct KanjiPage {
    #[serde(flatten)]
    view: content::KanjiView,
    /// Thẻ ôn kanji của chữ này (nếu đã vào lịch).
    card: Option<CardBrief>,
    /// Việc AI soạn chữ này (nếu có).
    job: Option<ai::JobBrief>,
    ai_enabled: bool,
}

async fn kanji(
    State(s): State<AppState>,
    Path(ch): Path<String>,
) -> Result<Json<KanjiPage>, ApiError> {
    let ch = single_char(&ch)?;
    let ai_enabled = s.ai.is_enabled();
    let (page, queued) = with_db(&s, move |c| {
        let view = content::kanji_view(c, &ch)?
            .ok_or_else(|| ApiError::NotFound(format!("Kho chưa có chữ {ch}")))?;
        let card = memory::card_of(c, view.id, memory::Skill::Kanji)?.map(CardBrief::from);
        let job = ai::job_for_item(c, ai::schema::KIND_KANJI_ENRICH, view.id)?;
        // Từ đang hiện mà còn chỉ có nghĩa tiếng Anh: xếp việc dịch nhanh ở nền (rẻ, không trùng).
        let word_ids: Vec<i64> = view.words.iter().map(|w| w.id).collect();
        let queued = ai::word_gloss::enqueue_best_effort(c, &word_ids, Utc::now());
        Ok((
            KanjiPage {
                view,
                card,
                job,
                ai_enabled,
            },
            queued,
        ))
    })
    .await?;
    if queued > 0 {
        s.ai.wake();
    }
    Ok(Json(page))
}

#[derive(Deserialize)]
struct MapQuery {
    #[serde(default)]
    all: Option<String>,
}

async fn component_map(
    State(s): State<AppState>,
    Path(ch): Path<String>,
    Query(q): Query<MapQuery>,
) -> Result<Json<content::ComponentMap>, ApiError> {
    let ch = single_char(&ch)?;
    let all = matches!(q.all.as_deref(), Some("1") | Some("true"));
    with_db(&s, move |c| {
        content::component_map(c, &ch, all)?
            .ok_or_else(|| ApiError::NotFound(format!("Kho chưa có thành phần {ch}")))
    })
    .await
    .map(Json)
}

async fn stats_coverage(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    with_db(&s, |c| {
        let report: Option<Value> =
            content::get_meta(c, import::META_REPORT)?.and_then(|r| serde_json::from_str(&r).ok());
        let failure: Option<Value> = content::get_meta(c, import::META_LAST_FAILURE)?
            .and_then(|r| serde_json::from_str(&r).ok());
        Ok(json!({
            "unihan": coverage::unihan_coverage(c)?,
            "kanjidic2_vietnam_reference": coverage::kanjidic2_vietnam_coverage(c)?,
            "counts": {
                "words": content::count_items(c, content::KIND_WORD)?,
                "words_n5": content::count_words(c, 5, false)?,
                "words_n5_common": content::count_words(c, 5, true)?,
                "kanji": content::count_items(c, content::KIND_KANJI)?,
                "components": content::count_items(c, content::KIND_COMPONENT)?,
            },
            "import": report,
            "import_failure": failure,
        }))
    })
    .await
    .map(Json)
}

// ---------------------------------------------------------------------------------------------
// Sửa tay, soạn lại

#[derive(Deserialize)]
struct EditBody {
    value: Value,
}

async fn edit_field(
    State(s): State<AppState>,
    Path((item_id, field)): Path<(i64, String)>,
    Json(body): Json<EditBody>,
) -> Result<Json<Value>, ApiError> {
    let now = db::ts(Utc::now());
    with_db(&s, move |c| {
        match content::edit_field(c, item_id, &field, &body.value, &now)? {
            Ok(stored) => Ok(json!({
                "item_id": item_id,
                "field": field,
                "value": stored,
                "origin": content::ORIGIN_MANUAL,
            })),
            Err(content::EditError::NoItem) => {
                Err(ApiError::NotFound(format!("Không có mục {item_id}")))
            }
            Err(content::EditError::NotEditable) => Err(ApiError::BadRequest(format!(
                "Trường “{field}” không sửa tay được ở mục này"
            ))),
            Err(content::EditError::BadValue(m)) => Err(ApiError::BadRequest(m)),
        }
    })
    .await
    .map(Json)
}

/// «Soạn lại» một từ hoặc một kanji: xếp lại việc AI (chạy ở nền); bản sếp sửa tay vẫn giữ.
async fn regenerate_item(
    State(s): State<AppState>,
    Path(item_id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let now = Utc::now();
    let out = with_db(&s, move |c| {
        let job = match content::item_kind(c, item_id)?.as_deref() {
            Some(content::KIND_WORD) => ai::enqueue_word(c, item_id, now, true)?,
            Some(content::KIND_KANJI) => ai::enqueue_kanji(c, item_id, now, true)?,
            Some(content::KIND_GRAMMAR) => {
                ai::enqueue_grammar(c, item_id, now, true)?;
                ai::job_for_item(c, ai::schema::KIND_GRAMMAR_ENRICH, item_id)?.map(|j| j.id)
            }
            Some(_) => {
                return Err(ApiError::BadRequest(
                    "Chỉ soạn lại được từ, kanji hoặc mẫu ngữ pháp".to_string(),
                ))
            }
            None => return Err(ApiError::NotFound(format!("Không có mục {item_id}"))),
        };
        Ok(json!({ "item_id": item_id, "job_id": job }))
    })
    .await?;
    s.ai.wake();
    Ok(Json(out))
}

// ---------------------------------------------------------------------------------------------
// Bài học

async fn list_lessons(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    let ai_enabled = s.ai.is_enabled();
    with_db(&s, move |c| {
        Ok(json!({
            "lessons": lesson::list_lessons(c)?,
            "ai_enabled": ai_enabled,
            "words_per_lesson": planner::WORDS_PER_LESSON,
        }))
    })
    .await
    .map(Json)
}

#[derive(Serialize)]
struct LessonPage {
    #[serde(flatten)]
    view: lesson::LessonView,
    /// Việc AI theo id mục (từ và kanji của bài).
    jobs: std::collections::HashMap<i64, ai::JobBrief>,
    ai_enabled: bool,
}

fn lesson_page(c: &Connection, id: i64, ai_enabled: bool) -> Result<LessonPage, ApiError> {
    let view = lesson::lesson_view(c, id)?
        .ok_or_else(|| ApiError::NotFound(format!("Không có bài {id}")))?;
    let mut ids: Vec<i64> = view.words.iter().map(|w| w.id).collect();
    ids.extend(view.kanji.iter().map(|k| k.id));
    ids.extend(view.grammar.iter().map(|g| g.id));
    let jobs = ai::jobs_for_items(c, &ids)?;
    Ok(LessonPage {
        view,
        jobs,
        ai_enabled,
    })
}

#[derive(Deserialize)]
struct NewLessonBody {
    #[serde(default)]
    level: Option<i64>,
    #[serde(default)]
    topic: Option<String>,
    /// Bài ngữ pháp theo cấp JLPT (1–5), không kèm `level` hay `topic`.
    #[serde(default)]
    grammar_level: Option<i64>,
}

async fn create_lesson(
    State(s): State<AppState>,
    Json(body): Json<NewLessonBody>,
) -> Result<Json<LessonPage>, ApiError> {
    if let Some(level) = body.grammar_level {
        if body.level.is_some() || body.topic.is_some() || !(1..=5).contains(&level) {
            return Err(ApiError::BadRequest(
                "grammar_level (1–5) không đi kèm level hoặc topic".to_string(),
            ));
        }
        let now = Utc::now();
        let ai_enabled = s.ai.is_enabled();
        let page = with_db(&s, move |c| {
            let id = planner::create_grammar_lesson(c, level, now)?.ok_or_else(|| {
                ApiError::Conflict {
                    code: "no_grammar",
                    message:
                        "Không còn mẫu ngữ pháp chưa học cho cấp này (hoặc chưa nạp danh sách mẫu)."
                            .to_string(),
                }
            })?;
            lesson_page(c, id, ai_enabled)
        })
        .await?;
        s.ai.wake();
        return Ok(Json(page));
    }
    let basis = match (body.level, body.topic) {
        (Some(level), None) if (1..=5).contains(&level) => planner::LessonBasis::Level(level),
        (None, Some(t)) if topic::is_topic(&t) => planner::LessonBasis::Topic(t),
        _ => return Err(ApiError::BadRequest(
            "Chọn đúng một: level (1–5), topic (mã chủ đề có trong danh sách) hoặc grammar_level"
                .to_string(),
        )),
    };
    let now = Utc::now();
    let ai_enabled = s.ai.is_enabled();
    let page = with_db(&s, move |c| {
        let id = planner::create_lesson(c, &basis, now)?.ok_or_else(|| ApiError::Conflict {
            code: "no_words",
            message: "Không còn từ chưa học cho lựa chọn này.".to_string(),
        })?;
        lesson_page(c, id, ai_enabled)
    })
    .await?;
    s.ai.wake();
    Ok(Json(page))
}

async fn get_lesson(
    State(s): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<LessonPage>, ApiError> {
    let ai_enabled = s.ai.is_enabled();
    with_db(&s, move |c| lesson_page(c, id, ai_enabled))
        .await
        .map(Json)
}

async fn schedule_lesson(
    State(s): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<planner::ScheduleOutcome>, ApiError> {
    let now = Utc::now();
    let day = today();
    let out = with_db(&s, move |c| {
        planner::schedule_lesson(c, id, now, day)?
            .ok_or_else(|| ApiError::NotFound(format!("Không có bài {id}")))
    })
    .await?;
    s.ai.wake();
    Ok(Json(out))
}

async fn regenerate_lesson(
    State(s): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let now = Utc::now();
    let n = with_db(&s, move |c| {
        planner::regenerate_lesson(c, id, now)?
            .ok_or_else(|| ApiError::NotFound(format!("Không có bài {id}")))
    })
    .await?;
    s.ai.wake();
    Ok(Json(json!({ "lesson_id": id, "queued": n })))
}

// ---------------------------------------------------------------------------------------------
// Chủ đề và việc AI

async fn list_topics(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    let ai_enabled = s.ai.is_enabled();
    with_db(&s, move |c| {
        Ok(json!({ "topics": topic::topics(c)?, "ai_enabled": ai_enabled }))
    })
    .await
    .map(Json)
}

#[derive(Deserialize)]
struct TagBody {
    level: i64,
}

async fn tag_topics(
    State(s): State<AppState>,
    Json(body): Json<TagBody>,
) -> Result<Json<Value>, ApiError> {
    if !(1..=5).contains(&body.level) {
        return Err(ApiError::BadRequest("level phải từ 1 tới 5".to_string()));
    }
    let now = Utc::now();
    let n = with_db(&s, move |c| {
        ai::enqueue_topic_tags(c, body.level, now).map_err(ApiError::from)
    })
    .await?;
    s.ai.wake();
    Ok(Json(json!({ "level": body.level, "queued": n })))
}

// ---------------------------------------------------------------------------------------------
// Kanji: luyện tập, gợi ý

async fn practice_kanji(
    State(s): State<AppState>,
    Path(ch): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let ch = single_char(&ch)?;
    let now = Utc::now();
    let day = today();
    let out = with_db(&s, move |c| {
        let id = content::item_id(c, content::LANG_JA, content::KIND_KANJI, &ch)?
            .ok_or_else(|| ApiError::NotFound(format!("Kho chưa có chữ {ch}")))?;
        let created = planner::practice_kanji(c, id, now, day)?;
        let card = memory::card_of(c, id, memory::Skill::Kanji)?.map(CardBrief::from);
        Ok(json!({ "kanji": ch, "created": created, "card": card }))
    })
    .await?;
    s.ai.wake();
    Ok(Json(out))
}

async fn kanji_suggestions(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    with_db(&s, |c| {
        let list = planner::kanji_suggestions(c, planner::KANJI_SUGGESTIONS)?;
        // Chữ đang hiện mà còn nghĩa tiếng Anh: xếp việc soạn tiếng Việt ở nền (rẻ, không trùng việc).
        let en: Vec<i64> = list
            .iter()
            .filter(|k| k.meaning_en)
            .map(|k| k.item_id)
            .collect();
        planner::prefetch::best_effort(planner::prefetch::enqueue_shown(c, &en, Utc::now()));
        Ok(json!({ "suggestions": list }))
    })
    .await
    .map(Json)
}

// ---------------------------------------------------------------------------------------------
// C4 · Luyện có hướng dẫn

#[derive(Deserialize)]
struct GuidedAnswerBody {
    plan_id: i64,
    step: usize,
    response_ms: i64,
    #[serde(flatten)]
    fields: ResponseFields,
}

/// Chấm một bài luyện có hướng dẫn: không đổi lịch ôn, không ghi lượt trả lời của thẻ, không ghi câu
/// sai; chỉ ghi kết quả kèm phiên bản kế hoạch và thời gian học.
async fn guided_answer(
    State(s): State<AppState>,
    Json(body): Json<GuidedAnswerBody>,
) -> Result<Json<planner::guided::GuidedResult>, ApiError> {
    if !(0..=MAX_RESPONSE_MS).contains(&body.response_ms) {
        return Err(ApiError::BadRequest(
            "response_ms phải từ 0 tới 86400000".to_string(),
        ));
    }
    let now = Utc::now();
    let day = today();
    with_db(&s, move |c| {
        let kind = planner::guided::kind_of(c, body.plan_id, body.step)?.ok_or_else(|| {
            ApiError::NotFound(format!(
                "Không có bài luyện bước {} của kế hoạch {}",
                body.step, body.plan_id
            ))
        })?;
        let response = exercise_response(&body.fields, &kind)?;
        let out = planner::guided::answer(
            c,
            body.plan_id,
            body.step,
            &response,
            body.response_ms,
            now,
            day,
        )?
        .ok_or_else(|| ApiError::NotFound("Bài luyện không còn".to_string()))?;
        out.map(Json).map_err(ApiError::BadRequest)
    })
    .await
}

// ---------------------------------------------------------------------------------------------
// Buổi 5 phút (Lingora Quick)

#[derive(Serialize)]
struct QuickStart {
    session_id: i64,
    /// Cỡ gói ước cho 5 phút.
    target: usize,
    /// Thời gian mỗi câu dùng để ước (mili giây).
    ms_per_card: i64,
    new_item: Option<i64>,
    /// Mọi mục mới của gói.
    new_items: Vec<i64>,
    /// Id các thẻ «ôn sớm» (chưa đến hạn), giao diện gắn nhãn trên thẻ.
    early: Vec<i64>,
    /// Mục đích của các thẻ lấp chỗ trống theo id thẻ: weak, contrast, apply, early.
    fill: std::collections::HashMap<i64, planner::quick::Fill>,
    /// Cả gói chỉ là củng cố và ôn sớm: câu nói rõ buổi này không làm lộ trình ngắn lại.
    #[serde(skip_serializing_if = "Option::is_none")]
    fill_note: Option<String>,
    /// Gói ngắn hơn cỡ ước: lý do (hết nội dung để học lúc này).
    #[serde(skip_serializing_if = "Option::is_none")]
    short_reason: Option<String>,
    cards: Vec<QueueCard>,
    /// Một câu dò cho mục «đã biết» (Mốc 5), nếu có.
    #[serde(skip_serializing_if = "Option::is_none")]
    probe: Option<planner::probe::ProbeCard>,
    /// C4: bài luyện có hướng dẫn (như hàng đợi ôn).
    guided: Vec<planner::guided::GuidedExercise>,
}

/// «Bắt đầu 5 phút»: dựng gói từ nội dung đã lưu (không gọi AI) và mở buổi.
async fn quick_start(State(s): State<AppState>) -> Result<Json<QuickStart>, ApiError> {
    let now = Utc::now();
    let day = today();
    let (out, queued) = with_db(&s, move |c| {
        let pack = planner::quick::build_pack(c, now, day)?;
        let troubles = troubles_now(c)?;
        let plans = day_plans(c, &pack.cards)?;
        let scope = planner::scope::Scope::load(c)?;
        let mut cards = Vec::with_capacity(pack.cards.len());
        for card in pack.cards {
            let step = pack.contrast.get(&card.id);
            if let Some(qc) = present_card(c, card, step, &troubles, &plans, &scope)? {
                cards.push(qc);
            }
        }
        let guided = guided_for(c, &plans, &cards)?;
        let plan: Vec<i64> = cards.iter().map(|q| q.card_id).collect();
        let session_id = motivation::start_session(c, pack.target, &plan, now, day)?;
        let queued = queue_weekly_ai(c, now, day);
        Ok((
            QuickStart {
                session_id,
                target: pack.target,
                ms_per_card: pack.ms_per_card,
                new_item: pack.new_item,
                new_items: pack.new_items,
                early: pack.early,
                fill: pack.fill,
                fill_note: pack.fill_note,
                short_reason: pack.short_reason,
                cards,
                probe: pack.probe,
                guided,
            },
            queued,
        ))
    })
    .await?;
    if queued {
        s.ai.wake();
    }
    Ok(Json(out))
}

/// Tổng kết của buổi đang mở (màn kết thúc hiện trước khi sếp chọn «Xong» hay «Học thêm»).
#[derive(Serialize)]
struct SummaryView {
    #[serde(flatten)]
    summary: motivation::SessionSummary,
    /// Mục cần củng cố của buổi (sai, xem đáp án, đúng nhờ gợi ý), nặng trước.
    weak: Vec<assessment::weak::WeakItem>,
    /// Hôm nay đã đạt mục tiêu ngày chưa (mức ngày được ghi sau mỗi lượt trả lời).
    goal_reached: bool,
    /// Buổi «học thêm 5 phút» kế tiếp sẽ gồm gì (nói trước khi bấm).
    next: planner::quick::NextPreview,
    /// Phần lộ trình đã học trước hôm nay, quy ra ngày học (nếu có).
    #[serde(skip_serializing_if = "Option::is_none")]
    ahead: Option<planner::roadmap::Ahead>,
}

async fn quick_summary(
    State(s): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<SummaryView>, ApiError> {
    let now = Utc::now();
    with_db(&s, move |c| {
        let summary = motivation::summary(c, id)?
            .ok_or_else(|| ApiError::NotFound(format!("Không có buổi học {id}")))?;
        let weak =
            assessment::weak::weak_items(c, &memory::answers_of_session(c, id)?, END_WEAK_MAX)?;
        let day = planner::local_day(now);
        let goal_reached = motivation::rhythm::mark_of(c, day)?.goal;
        let next = planner::quick::preview(c, now, day)?;
        let ahead = planner::roadmap::ahead_today(c, now, day)?;
        Ok(SummaryView {
            summary,
            weak,
            goal_reached,
            next,
            ahead,
        })
    })
    .await
    .map(Json)
}

#[derive(Deserialize)]
struct FinishBody {
    /// more («học thêm 5 phút») hoặc done («xong hôm nay»).
    outcome: String,
}

/// Tổng kết buổi khi kết thúc, kèm so với hôm qua (Mốc 5) và thành tựu vừa đạt.
#[derive(Serialize)]
struct FinishView {
    #[serde(flatten)]
    summary: motivation::SessionSummary,
    vs_yesterday: Option<motivation::progress::VsYesterday>,
    achievements: Vec<motivation::achievement::Achievement>,
    /// Mục cần củng cố của buổi (sai, xem đáp án, đúng nhờ gợi ý), nặng trước.
    weak: Vec<assessment::weak::WeakItem>,
    /// Hôm nay đã đạt mục tiêu ngày (xong các khối bắt buộc) chưa, sau buổi này.
    goal_reached: bool,
    /// Đã xếp việc Lingora Coach xem lại buổi này (giao diện chờ nhận xét).
    coach_queued: bool,
}

/// Số mục cần củng cố tối đa hiện ở màn kết thúc.
const END_WEAK_MAX: usize = 8;

#[derive(Deserialize)]
struct WeakQuery {
    /// Thời điểm bắt đầu (RFC 3339): lấy các lượt trả lời từ lúc này.
    since: String,
}

/// Mục cần củng cố của các lượt từ `since` tới giờ (màn kết thúc của Ôn tập, không có buổi).
async fn weak_since(
    State(s): State<AppState>,
    Query(q): Query<WeakQuery>,
) -> Result<Json<Value>, ApiError> {
    let since = db::parse_ts(&q.since)
        .map_err(|_| ApiError::BadRequest("since phải là thời điểm RFC 3339".to_string()))?;
    let now = Utc::now();
    with_db(&s, move |c| {
        let rows = memory::answers_between(c, since, now + chrono::Duration::seconds(1))?;
        let items = assessment::weak::weak_items(c, &rows, END_WEAK_MAX)?;
        Ok(json!({ "items": items }))
    })
    .await
    .map(Json)
}

async fn quick_finish(
    State(s): State<AppState>,
    Path(id): Path<i64>,
    Json(body): Json<FinishBody>,
) -> Result<Json<FinishView>, ApiError> {
    let outcome = motivation::Outcome::parse(&body.outcome)
        .ok_or_else(|| ApiError::BadRequest("outcome phải là more hoặc done".to_string()))?;
    let now = Utc::now();
    let coach_queued = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let coach_flag = coach_queued.clone();
    let units_queued = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let units_flag = units_queued.clone();
    let view = with_db(&s, move |c| {
        let summary = motivation::finish_session(c, id, outcome, now)?
            .ok_or_else(|| ApiError::NotFound(format!("Không có buổi học {id}")))?;
        let day = planner::local_day(now);
        // Lingora Coach: xong buổi 5 phút thì xếp việc xem lại (chỉ xếp việc, không gọi AI).
        match crate::coach::trigger::on_quick_finished(c, now, day) {
            Ok(q) => coach_flag.store(q, std::sync::atomic::Ordering::Relaxed),
            Err(e) => tracing::warn!("không xếp được việc xem lại của Coach: {e:#}"),
        }
        // Xong buổi học mà Unit đã nhóm sắp hết: chuẩn bị Unit kế tiếp (sếp chỉ dùng tab Hôm nay vẫn
        // có Unit). Trong hàm đã có ngưỡng và chống xếp lặp.
        match planner::units::maybe_enqueue(c, now, day) {
            Ok(q) => units_flag.store(q, std::sync::atomic::Ordering::Relaxed),
            Err(e) => tracing::warn!("không xếp được việc nhóm Unit của Coach: {e:#}"),
        }
        match planner::unit_plan::maybe_enqueue(c, now) {
            Ok(true) => units_flag.store(true, std::sync::atomic::Ordering::Relaxed),
            Ok(false) => {}
            Err(e) => tracing::warn!("không xếp được việc soạn kế hoạch dạy Unit: {e:#}"),
        }
        let achievements = motivation::after_activity(c, now, day).unwrap_or_else(|e| {
            tracing::warn!("không ghi được mức của ngày: {e:#}");
            Vec::new()
        });
        let vs_yesterday = motivation::progress::vs_yesterday(c, day)
            .map_err(|e| tracing::warn!("không tính được so với hôm qua: {e:#}"))
            .ok();
        let weak =
            assessment::weak::weak_items(c, &memory::answers_of_session(c, id)?, END_WEAK_MAX)?;
        let goal_reached = motivation::rhythm::mark_of(c, day)?.goal;
        Ok(FinishView {
            summary,
            vs_yesterday,
            achievements,
            weak,
            goal_reached,
            coach_queued: coach_flag.load(std::sync::atomic::Ordering::Relaxed),
        })
    })
    .await?;
    if coach_queued.load(std::sync::atomic::Ordering::Relaxed)
        || units_queued.load(std::sync::atomic::Ordering::Relaxed)
    {
        s.ai.wake();
    }
    Ok(Json(view))
}
