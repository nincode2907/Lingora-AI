//! Route Mốc 5 phần động lực: tiến bộ (ba thẻ, tuần, lịch, chuỗi, thành tựu, hành trình) và bằng
//! chứng tiến bộ hằng tuần. Đoạn văn bằng chứng chỉ được xếp việc để AI soạn ở nền.
//!
//! Màn Tiến bộ kiểu «hành trình» thêm: `skills` (bản đồ năng lực), `hero` (số liệu ba kỳ và đường
//! tích luỹ), `proof` (cặp trước – sau từ nhật ký), `first_steps` (ba bước của người mới), và
//! `GET /progress/day/{date}` (chi tiết một ngày của lịch). Không route nào gọi AI.

use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use serde_json::{json, Value};

use super::{queue_weekly_ai, today, with_db, ApiError, AppState};
use crate::motivation::progress::SolidIndex;
use crate::motivation::{achievement, evidence, growth, progress, rhythm};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/progress", get(get_progress))
        .route("/progress/evidence", get(get_evidence))
        .route("/progress/day/{date}", get(get_day))
}

async fn get_progress(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    let now = Utc::now();
    let day = today();
    with_db(&s, move |c| {
        let idx = SolidIndex::load(c)?;
        let prog = progress::progress(c, now, day)?;
        let proof = growth::proof(c, now, day)?;
        let first_steps = growth::first_steps(c, prog.solid_now, proof.len())?;
        Ok(json!({
            "progress": prog,
            "rhythm": rhythm::rhythm(c, day)?,
            "achievements": achievement::list(c)?,
            "journey": achievement::journey(c)?,
            "skills": growth::skills(c, day)?,
            "hero": growth::hero(c, &idx, now, day)?,
            "proof": proof,
            "first_steps": first_steps,
        }))
    })
    .await
    .map(Json)
}

/// Chi tiết một ngày của lịch: học gì, ôn gì, bao nhiêu phút.
async fn get_day(
    State(s): State<AppState>,
    Path(date): Path<String>,
) -> Result<Json<growth::DayDetail>, ApiError> {
    let day = NaiveDate::parse_from_str(&date, "%Y-%m-%d")
        .map_err(|_| ApiError::BadRequest("ngày phải dạng YYYY-MM-DD".into()))?;
    let now = Utc::now();
    let current = today();
    if day > current {
        return Err(ApiError::BadRequest("chưa tới ngày này".into()));
    }
    with_db(&s, move |c| {
        let idx = SolidIndex::load(c)?;
        Ok(growth::day_detail(c, &idx, now, day, current)?)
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
