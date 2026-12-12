//! Route của Lingora Coach (mục #40): hàng đợi việc AI, «Thử lại», cài đặt model và effort, trạng
//! thái kết nối codex-server. Không route nào ở đây gọi AI; `/ai/health` chỉ hỏi `GET /health`.
//!
//! Lingora Coach (`/coach/...`): thẻ «Hôm nay», nhận định, tổng kết tuần, đề xuất, trí nhớ. Các GET
//! chỉ đọc kết quả đã lưu và số liệu code đã tính; việc duy nhất họ có thể làm thêm là xếp (không
//! chạy) việc tổng kết tuần lần đầu trong một tuần mới (`coach::trigger::lazy`). Duyệt, từ chối đề
//! xuất và «đã xem» không gọi AI.

use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};

use super::{today, with_db, ApiError, AppState};
use crate::ai::{self, schema, settings};
use crate::coach::{self, evidence, proposal, remember, store, weekly};

/// Số việc gần nhất trả về mặc định và tối đa.
const JOBS_DEFAULT: i64 = 30;
const JOBS_MAX: i64 = 100;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/ai/jobs", get(ai_jobs))
        .route("/ai/jobs/{id}/retry", post(retry_job))
        .route("/ai/stats", get(ai_stats))
        .route("/ai/unit-plans", get(unit_plans))
        .route("/ai/settings", get(get_settings).put(put_settings))
        .route("/ai/health", get(health))
        .route("/coach/brief", get(coach_brief))
        .route("/coach/insights", get(coach_insights))
        .route("/coach/insights/seen", post(coach_insights_seen))
        .route("/coach/weekly", get(coach_weekly))
        .route("/coach/proposals", get(coach_proposals))
        .route("/coach/proposals/{id}/accept", post(coach_accept))
        .route("/coach/proposals/{id}/reject", post(coach_reject))
        .route("/coach/memory", get(coach_memory))
        .route("/coach/chat", get(chat_thread).post(chat_ask))
        .route("/coach/chat/turns/{id}", get(chat_turn))
}

#[derive(Deserialize)]
struct JobsQuery {
    status: Option<String>,
    limit: Option<i64>,
}

async fn ai_jobs(
    State(s): State<AppState>,
    Query(q): Query<JobsQuery>,
) -> Result<Json<Value>, ApiError> {
    let status = q.status.filter(|v| !v.is_empty());
    if let Some(st) = &status {
        if !ai::JOB_STATUSES.contains(&st.as_str()) {
            return Err(ApiError::BadRequest(format!(
                "status phải là một trong: {}",
                ai::JOB_STATUSES.join(", ")
            )));
        }
    }
    let limit = q.limit.unwrap_or(JOBS_DEFAULT).clamp(1, JOBS_MAX);
    let enabled = s.ai.is_enabled();
    with_db(&s, move |c| {
        let mut recent = ai::recent_jobs_with(c, status.as_deref(), limit)?;
        ai::with_subjects(c, &mut recent)?;
        Ok(json!({
            "enabled": enabled,
            "counts": ai::status_counts(c)?,
            // Số mục đang soạn nghĩa tiếng Việt trước khi được đề xuất («đang chuẩn bị trước»).
            "prefetching": ai::open_enrich_jobs(c)?,
            "recent": recent,
        }))
    })
    .await
    .map(Json)
}

/// Màn Quản trị AI: số liệu theo loại việc (soạn lại, thử lại, thời gian trung vị). Chỉ đọc.
async fn ai_stats(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    with_db(&s, move |c| Ok(json!({ "kinds": ai::stats::by_kind(c)? })))
        .await
        .map(Json)
}

/// Kế hoạch dạy của các Unit thuộc mục tiêu hiện tại (chỉ đọc; để xem bằng mắt ở màn quản trị AI).
async fn unit_plans(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    with_db(&s, move |c| {
        Ok(json!({ "units": crate::planner::unit_plan::overview(c)? }))
    })
    .await
    .map(Json)
}

async fn retry_job(
    State(s): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let now = Utc::now();
    let ok = with_db(&s, move |c| ai::retry(c, id, now).map_err(ApiError::from)).await?;
    if !ok {
        return Err(ApiError::Conflict {
            code: "job_not_retryable",
            message: "Việc này không có, đã xong hoặc đang chạy.".to_string(),
        });
    }
    s.ai.wake();
    Ok(Json(json!({ "job_id": id, "status": "pending" })))
}

fn settings_view(current: settings::AiSettings) -> Value {
    json!({
        "settings": current,
        "models": settings::MODELS,
        "reasoning_levels": settings::REASONING_LEVELS,
        "kinds": schema::ALL_KINDS,
        "default": settings::ModelChoice::default(),
    })
}

async fn get_settings(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    with_db(&s, |c| Ok(settings_view(settings::load(c)?)))
        .await
        .map(Json)
}

/// Thay toàn bộ cài đặt. Có hiệu lực với việc nhận sau đó; việc đã xong không chạy lại.
async fn put_settings(
    State(s): State<AppState>,
    Json(body): Json<settings::AiSettings>,
) -> Result<Json<Value>, ApiError> {
    settings::validate(&body).map_err(ApiError::BadRequest)?;
    let now = Utc::now();
    with_db(&s, move |c| {
        settings::save(c, &body, now)?;
        Ok(settings_view(settings::load(c)?))
    })
    .await
    .map(Json)
}

/// Trạng thái kết nối codex-server. Lỗi chỉ ghi chung chung (không lộ địa chỉ hay thân trả lời).
async fn health(State(s): State<AppState>) -> Json<Value> {
    let Some(result) = s.ai.health().await else {
        return Json(json!({ "configured": false, "ok": false }));
    };
    match result {
        Ok(body) => {
            let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            Json(json!({
                "configured": true,
                "ok": v.get("ok").and_then(Value::as_bool).unwrap_or(false),
                "active_requests": v.get("active_requests").and_then(Value::as_i64),
                "queued_requests": v.get("queued_requests").and_then(Value::as_i64),
            }))
        }
        Err(e) => {
            tracing::warn!("không hỏi được /health của codex-server: {e:#}");
            Json(json!({
                "configured": true,
                "ok": false,
                "error": "Không kết nối được codex-server",
            }))
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Lingora Coach

/// Số nhận định trả về mặc định và tối đa.
const INSIGHTS_DEFAULT: i64 = 20;
const INSIGHTS_MAX: i64 = 100;

/// Chạy `f` sau khi dọn hạn và xếp việc «lười» (tổng kết tuần mới, đổi mục tiêu). Đánh thức hàng đợi AI
/// nếu vừa xếp việc. Không gọi AI.
async fn with_coach<T, F>(s: &AppState, f: F) -> Result<T, ApiError>
where
    T: Send + 'static,
    F: FnOnce(
            &rusqlite::Connection,
            chrono::DateTime<Utc>,
            chrono::NaiveDate,
        ) -> Result<T, ApiError>
        + Send
        + 'static,
{
    let now = Utc::now();
    let day = today();
    let (out, queued) = with_db(s, move |c| {
        let queued = coach::trigger::lazy(c, now, day);
        Ok((f(c, now, day)?, queued))
    })
    .await?;
    if queued {
        s.ai.wake();
    }
    Ok(out)
}

async fn coach_brief(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    let enabled = s.ai.is_enabled();
    with_coach(&s, move |c, now, day| {
        coach::brief::brief(c, now, day, enabled).map_err(ApiError::from)
    })
    .await
    .map(Json)
}

#[derive(Deserialize)]
struct InsightsQuery {
    limit: Option<i64>,
}

async fn coach_insights(
    State(s): State<AppState>,
    Query(q): Query<InsightsQuery>,
) -> Result<Json<Value>, ApiError> {
    let limit = q.limit.unwrap_or(INSIGHTS_DEFAULT).clamp(1, INSIGHTS_MAX);
    with_coach(&s, move |c, _, _| {
        Ok(json!({ "items": store::list_insights(c, limit)? }))
    })
    .await
    .map(Json)
}

/// Đánh dấu mọi nhận định là đã xem. Không gọi AI.
async fn coach_insights_seen(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    let now = Utc::now();
    with_db(&s, move |c| {
        Ok(json!({ "updated": store::mark_all_seen(c, now)? }))
    })
    .await
    .map(Json)
}

async fn coach_weekly(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    with_coach(&s, move |c, now, day| {
        let report = store::latest_report(c)?;
        // Chưa có báo cáo nào: nói còn thiếu gì ở tuần vừa qua (tuần được tổng kết).
        let needs = if report.is_some() {
            None
        } else {
            let week = weekly::target_week(day);
            let g = evidence::gather_for(c, now, day, weekly::week_end(week), false)?;
            (!weekly::gate_passes(&g.snap)).then(|| weekly::needs_text(&g.snap))
        };
        Ok(json!({ "report": report, "needs": needs }))
    })
    .await
    .map(Json)
}

async fn coach_proposals(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    with_coach(&s, move |c, _, _| {
        let (pending, history) = proposal::lists(c)?;
        Ok(json!({ "pending": pending, "history": history }))
    })
    .await
    .map(Json)
}

fn decide_error(e: proposal::DecideError, id: i64) -> ApiError {
    match e {
        proposal::DecideError::NotFound => ApiError::NotFound(format!("Không có đề xuất {id}")),
        proposal::DecideError::NotPending(status) => ApiError::Conflict {
            code: "proposal_not_pending",
            message: format!("Đề xuất này không còn chờ duyệt (trạng thái: {status})."),
        },
    }
}

/// Sếp duyệt đề xuất: áp dụng từ hôm nay trong `duration_days` ngày. Không gọi AI.
async fn coach_accept(
    State(s): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let (now, day) = (Utc::now(), today());
    with_db(&s, move |c| {
        let tx = c.transaction()?;
        let view = proposal::accept(&tx, id, now, day)?.map_err(|e| decide_error(e, id))?;
        tx.commit()?;
        Ok(serde_json::to_value(view).map_err(anyhow::Error::from)?)
    })
    .await
    .map(Json)
}

/// Sếp từ chối đề xuất. Không gọi AI.
async fn coach_reject(
    State(s): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let (now, day) = (Utc::now(), today());
    with_db(&s, move |c| {
        let view = proposal::reject(c, id, now, day)?.map_err(|e| decide_error(e, id))?;
        Ok(serde_json::to_value(view).map_err(anyhow::Error::from)?)
    })
    .await
    .map(Json)
}

async fn coach_memory(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    with_coach(&s, move |c, now, day| {
        let g = evidence::gather(c, now, day, false)?;
        let (profile, needs) = remember::profile_view(c, &g.snap, &g.extras, now, day)?;
        Ok(json!({ "profile": profile, "needs": needs }))
    })
    .await
    .map(Json)
}

// ---------------------------------------------------------------------------------------------
// Chat với Coach

#[derive(Deserialize)]
struct ChatQuery {
    thread: Option<i64>,
    screen: Option<String>,
    item_id: Option<i64>,
    /// Chữ Hán đang xem (màn chữ Hán mở theo chữ, không theo mã mục).
    kanji: Option<String>,
}

/// Mục đang xem: mã mục, hoặc chữ Hán đổi ra mã mục.
fn item_in_view(
    c: &rusqlite::Connection,
    item_id: Option<i64>,
    kanji: Option<&str>,
) -> Result<Option<i64>, ApiError> {
    if let Some(id) = item_id {
        return Ok(crate::content::item_exists(c, id)?.then_some(id));
    }
    match kanji {
        Some(ch) => Ok(crate::content::item_id(
            c,
            crate::content::LANG_JA,
            crate::content::KIND_KANJI,
            ch,
        )?),
        None => Ok(None),
    }
}

/// Cuộc trò chuyện gần nhất (hoặc `thread`), kèm câu gợi ý cho màn đang mở.
async fn chat_thread(
    State(s): State<AppState>,
    Query(q): Query<ChatQuery>,
) -> Result<Json<Value>, ApiError> {
    let now = Utc::now();
    let day = today();
    let ai_enabled = s.ai.is_enabled();
    with_db(&s, move |c| {
        let turns = coach::chat::thread(c, q.thread, now, day)?;
        let has_item = item_in_view(c, q.item_id, q.kanji.as_deref())?.is_some();
        let suggestions: Vec<Value> =
            coach::chat::suggestions_for(q.screen.as_deref().unwrap_or("other"), has_item)
                .into_iter()
                .map(|x| json!({ "id": x.id, "text": x.text }))
                .collect();
        Ok(json!({
            "thread_id": turns.last().map(|t| t.thread_id),
            "turns": turns,
            "suggestions": suggestions,
            "ai_enabled": ai_enabled,
            "max_question_chars": coach::chat::MAX_QUESTION_CHARS,
        }))
    })
    .await
    .map(Json)
}

#[derive(Deserialize)]
struct ChatAskBody {
    question: String,
    screen: Option<String>,
    item_id: Option<i64>,
    kanji: Option<String>,
    suggestion: Option<String>,
    thread_id: Option<i64>,
}

/// Sếp gửi một câu hỏi. AI bật thì lượt ở trạng thái `pending` (giao diện hỏi lại
/// `/coach/chat/turns/{id}`); AI tắt thì code trả lời ngay.
async fn chat_ask(
    State(s): State<AppState>,
    Json(b): Json<ChatAskBody>,
) -> Result<Json<Value>, ApiError> {
    let now = Utc::now();
    let day = today();
    let ai_enabled = s.ai.is_enabled();
    let asked = with_db(&s, move |c| {
        let req = coach::chat::Ask {
            question: b.question,
            screen: b.screen,
            item_id: item_in_view(c, b.item_id, b.kanji.as_deref())?,
            suggestion: b.suggestion,
            thread_id: b.thread_id,
        };
        match coach::chat::ask(c, &req, ai_enabled, now, day)? {
            Ok(a) => Ok(a),
            Err(coach::chat::AskError::Empty) => {
                Err(ApiError::BadRequest("câu hỏi còn trống".to_string()))
            }
            Err(coach::chat::AskError::TooLong) => Err(ApiError::BadRequest(format!(
                "câu hỏi dài quá {} ký tự",
                coach::chat::MAX_QUESTION_CHARS
            ))),
            Err(coach::chat::AskError::Busy(_)) => Err(ApiError::Conflict {
                code: "chat_busy",
                message: "Coach đang trả lời câu trước, sếp chờ một chút rồi gửi tiếp".to_string(),
            }),
        }
    })
    .await?;
    if asked.queued {
        s.ai.wake();
    }
    Ok(Json(json!({ "turn": asked.turn })))
}

async fn chat_turn(
    State(s): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let now = Utc::now();
    let day = today();
    with_db(&s, move |c| {
        coach::chat::settle_stale(c, now, day)?;
        match coach::chat::turn_view(c, id)? {
            Some(t) => Ok(json!({ "turn": t })),
            None => Err(ApiError::NotFound(format!("không có lượt hỏi {id}"))),
        }
    })
    .await
    .map(Json)
}
