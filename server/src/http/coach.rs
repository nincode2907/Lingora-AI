//! Route của Lingora Coach (mục #40): hàng đợi việc AI, «Thử lại», cài đặt model và effort, trạng
//! thái kết nối codex-server. Không route nào ở đây gọi AI; `/ai/health` chỉ hỏi `GET /health`.

use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};

use super::{with_db, ApiError, AppState};
use crate::ai::{self, schema, settings};

/// Số việc gần nhất trả về mặc định và tối đa.
const JOBS_DEFAULT: i64 = 30;
const JOBS_MAX: i64 = 100;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/ai/jobs", get(ai_jobs))
        .route("/ai/jobs/{id}/retry", post(retry_job))
        .route("/ai/settings", get(get_settings).put(put_settings))
        .route("/ai/health", get(health))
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
        Ok(json!({
            "enabled": enabled,
            "counts": ai::status_counts(c)?,
            "recent": ai::recent_jobs_with(c, status.as_deref(), limit)?,
        }))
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
