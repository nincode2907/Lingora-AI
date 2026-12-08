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
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{Local, NaiveDate, Utc};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tower_http::services::{ServeDir, ServeFile};

use crate::content::{self, coverage, import};
use crate::{assessment, db, memory, planner, profile};

/// Số thẻ tối đa mỗi lần lấy hàng đợi.
pub const QUEUE_LIMIT: usize = 50;
/// Thời gian trả lời tối đa nhận vào (1 ngày); lớn hơn coi là dữ liệu sai.
pub const MAX_RESPONSE_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Clone)]
pub struct AppState {
    db: Arc<Mutex<Connection>>,
}

impl AppState {
    pub fn new(conn: Connection) -> Self {
        Self {
            db: Arc::new(Mutex::new(conn)),
        }
    }

    /// Dùng chung một kết nối đã có (test cần đọc CSDL song song với máy chủ).
    pub fn shared(db: Arc<Mutex<Connection>>) -> Self {
        Self { db }
    }
}

/// Router đầy đủ: `/api/...` và (nếu có) giao diện đã build ở `web_dir`.
pub fn router(state: AppState, web_dir: Option<PathBuf>) -> Router {
    let api = Router::new()
        .route("/health", get(health))
        .route("/summary", get(summary))
        .route("/review/queue", get(review_queue))
        .route("/cards/{id}/answer", post(answer))
        .route("/items/{id}/known", post(mark_known))
        .route("/items/{id}/drop", post(mark_dropped))
        .route("/kanji/{ch}", get(kanji))
        .route("/components/{ch}", get(component_map))
        .route("/stats/coverage", get(stats_coverage))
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
    Internal(anyhow::Error),
}

/// Mã lỗi khi trả lời thẻ của mục đã bị «bỏ» hoặc đánh dấu «đã biết» (ví dụ ở thiết bị khác).
pub const CODE_ITEM_HIDDEN: &str = "item_hidden";
/// Mã lỗi khi trả lời thẻ của từ không còn trong dữ liệu gốc (ví dụ do bộ nạp cũ nạp sai).
pub const CODE_ITEM_RETIRED: &str = "item_retired";
const MSG_ITEM_RETIRED: &str =
    "Từ này không còn trong danh sách từ đã đối chiếu; lượt này không được lưu.";

impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        ApiError::Internal(e)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, message, code) = match self {
            ApiError::BadRequest(m) => (StatusCode::BAD_REQUEST, m, None),
            ApiError::NotFound(m) => (StatusCode::NOT_FOUND, m, None),
            ApiError::Conflict { code, message } => (StatusCode::CONFLICT, message, Some(code)),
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

// ---------------------------------------------------------------------------------------------
// Handler

async fn health(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    with_db(&s, |c| {
        Ok(json!({
            "ok": true,
            "words": content::count_items(c, content::KIND_WORD)?,
            "kanji": content::count_items(c, content::KIND_KANJI)?,
            "components": content::count_items(c, content::KIND_COMPONENT)?,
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
    word: content::WordView,
}

#[derive(Serialize)]
struct QueueResponse {
    cards: Vec<QueueCard>,
    next_due: Option<String>,
    new_today: i64,
    new_limit: i64,
}

async fn review_queue(State(s): State<AppState>) -> Result<Json<QueueResponse>, ApiError> {
    let now = Utc::now();
    let day = today();
    with_db(&s, move |c| {
        let q = planner::review_queue(c, now, day, QUEUE_LIMIT)?;
        let mut cards = Vec::with_capacity(q.cards.len());
        for card in q.cards {
            let Some(word) = content::word_view(c, card.item_id)? else {
                continue;
            };
            cards.push(QueueCard {
                card_id: card.id,
                item_id: card.item_id,
                skill: card.skill,
                state: card.state,
                reps: card.reps,
                due: db::ts(card.due),
                word,
            });
        }
        Ok(QueueResponse {
            cards,
            next_due: q.next_due.map(db::ts),
            new_today: q.new_today,
            new_limit: planner::NEW_WORDS_PER_DAY,
        })
    })
    .await
    .map(Json)
}

#[derive(Deserialize)]
struct AnswerBody {
    /// Nút thẻ lật: again, hard, good, easy.
    rating: String,
    response_ms: i64,
    /// Lúc câu hiện lên, RFC 3339.
    shown_at: String,
    #[serde(default)]
    exercise_type: Option<String>,
}

#[derive(Serialize)]
struct AnswerResponse {
    card_id: i64,
    log_id: i64,
    due: String,
    state: String,
    scheduled_days: i64,
}

async fn answer(
    State(s): State<AppState>,
    Path(card_id): Path<i64>,
    Json(body): Json<AnswerBody>,
) -> Result<Json<AnswerResponse>, ApiError> {
    let grade = assessment::grade_flip(&body.rating).ok_or_else(|| {
        ApiError::BadRequest("rating phải là again, hard, good hoặc easy".to_string())
    })?;
    let exercise_type = body
        .exercise_type
        .unwrap_or_else(|| assessment::EXERCISE_FLIP.to_string());
    if !assessment::is_known_exercise(&exercise_type) {
        return Err(ApiError::BadRequest(format!(
            "dạng bài chưa hỗ trợ: {exercise_type}"
        )));
    }
    if !(0..=MAX_RESPONSE_MS).contains(&body.response_ms) {
        return Err(ApiError::BadRequest(
            "response_ms phải từ 0 tới 86400000".to_string(),
        ));
    }
    let shown_at = db::parse_ts(&body.shown_at)
        .map_err(|_| ApiError::BadRequest("shown_at phải theo RFC 3339".to_string()))?;
    let ans = memory::Answer {
        grade,
        shown_at,
        response_ms: body.response_ms,
        exercise_type,
    };
    let now = Utc::now();
    with_db(&s, move |c| {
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
                            "Từ này đã bị bỏ (có thể ở thiết bị khác); lượt này không được lưu."
                        }
                        _ => "Từ này đã được đánh dấu «đã biết»; lượt này không được lưu.",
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
        let out = memory::answer(c, card_id, &ans, now)?
            .ok_or_else(|| ApiError::NotFound(format!("Không có thẻ {card_id}")))?;
        Ok(AnswerResponse {
            card_id: out.card_id,
            log_id: out.log_id,
            due: db::ts(out.due),
            state: out.state,
            scheduled_days: out.scheduled_days,
        })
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

async fn kanji(
    State(s): State<AppState>,
    Path(ch): Path<String>,
) -> Result<Json<content::KanjiView>, ApiError> {
    let ch = single_char(&ch)?;
    with_db(&s, move |c| {
        content::kanji_view(c, &ch)?
            .ok_or_else(|| ApiError::NotFound(format!("Kho chưa có chữ {ch}")))
    })
    .await
    .map(Json)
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
