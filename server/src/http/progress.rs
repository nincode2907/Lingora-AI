//! Route Mốc 5 phần động lực: tiến bộ (ba thẻ, tuần, lịch, chuỗi, thành tựu, hành trình) và bằng
//! chứng tiến bộ hằng tuần. Đoạn văn bằng chứng chỉ được xếp việc để AI soạn ở nền.

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use chrono::Utc;
use serde_json::{json, Value};

use super::{queue_weekly_ai, today, with_db, ApiError, AppState};
use crate::motivation::{achievement, evidence, progress, rhythm};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/progress", get(get_progress))
        .route("/progress/evidence", get(get_evidence))
}

async fn get_progress(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    let now = Utc::now();
    let day = today();
    with_db(&s, move |c| {
        Ok(json!({
            "progress": progress::progress(c, now, day)?,
            "rhythm": rhythm::rhythm(c, day)?,
            "achievements": achievement::list(c)?,
            "journey": achievement::journey(c)?,
        }))
    })
    .await
    .map(Json)
}

async fn get_evidence(State(s): State<AppState>) -> Result<Json<evidence::Evidence>, ApiError> {
    let now = Utc::now();
    let day = today();
    let (out, queued) = with_db(&s, move |c| {
        let queued = queue_weekly_ai(c, now, day);
        Ok((evidence::latest(c, day)?, queued))
    })
    .await?;
    if queued {
        s.ai.wake();
    }
    Ok(Json(out))
}
