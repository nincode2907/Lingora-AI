//! Route Mốc 5 phần mục tiêu và lộ trình: khảo sát mục tiêu, bài dò đầu vào, đánh dấu hàng loạt «đã
//! biết», chốt lộ trình, lộ trình, màn hình hôm nay, «học thêm», câu dò, đề xuất rà lộ trình hằng tuần.
//! Không route nào gọi AI trực tiếp: việc AI chỉ được xếp để chạy ở nền.
//!
//! Luồng khảo sát: `POST /goal` (mục tiêu, chưa lập lộ trình) → bài dò → `POST /roadmap/finalize`
//! (chốt lộ trình từ mục tiêu và kết quả bài dò). Chưa chốt thì `GET /goal` trả `survey_pending` để
//! giao diện mở lại đúng bước khi tải lại trang.

use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};

use super::{note_activity, queue_weekly_ai, today, with_db, ApiError, AppState, MAX_RESPONSE_MS};
use crate::assessment::placement;
use crate::content;
use crate::planner::{self, probe, review, roadmap};
use crate::profile::goal;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/goal", get(get_goal).post(set_goal))
        .route("/placement/start", post(placement_start))
        .route("/placement/{id}/submit", post(placement_submit))
        .route("/profile/known-bulk", post(known_bulk))
        .route("/roadmap", get(get_roadmap))
        .route("/roadmap/finalize", post(finalize_roadmap))
        .route("/roadmap/forecast", get(get_forecast))
        .route("/roadmap/forecast-history", get(get_forecast_history))
        .route("/roadmap/simulate", get(get_simulation))
        .route("/roadmap/pace", post(apply_pace))
        .route("/today", get(get_today))
        .route("/plan/extra", post(plan_extra))
        .route("/probes/{id}/answer", post(probe_answer))
        .route("/units/{seq}/plan", get(get_unit_plan).put(put_unit_plan))
        .route("/radar", get(get_radar))
        .route("/radar/notice/dismiss", post(dismiss_radar_notice))
        .route("/plan/reviews", get(list_reviews))
        .route("/plan/reviews/{id}/approve", post(approve_review))
        .route("/plan/reviews/{id}/reject", post(reject_review))
}

async fn get_goal(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    with_db(&s, |c| {
        let skills: Vec<Value> = goal::SKILLS
            .iter()
            .map(|(code, label)| json!({ "code": code, "label": label }))
            .collect();
        let current = goal::current_goal(c)?;
        let survey_pending = current.is_some() && !roadmap::finalized(c)?;
        Ok(json!({
            "goal": current,
            "history": goal::goal_history(c)?,
            "skills": skills,
            "survey_pending": survey_pending,
            "placement_done": placement::any_finished(c)?,
            "min_minutes": goal::MIN_MINUTES,
            "max_minutes": goal::MAX_MINUTES,
        }))
    })
    .await
    .map(Json)
}

#[derive(Deserialize)]
struct GoalBody {
    #[serde(flatten)]
    goal: goal::NewGoal,
    /// Lý do đổi (lần đầu có thể để trống).
    #[serde(default)]
    reason: Option<String>,
}

/// Đặt hoặc đổi mục tiêu: thêm phiên bản mục tiêu, tính lại số thẻ mới của hôm nay. Lộ trình đã chốt
/// thì lưu bản lộ trình mới kèm lý do (bắt buộc); khảo sát còn dở thì chưa lập lộ trình (chốt sau bài
/// dò). Dữ liệu học và thành tựu giữ nguyên.
async fn set_goal(
    State(s): State<AppState>,
    Json(body): Json<GoalBody>,
) -> Result<Json<Value>, ApiError> {
    let now = Utc::now();
    let day = today();
    let coach_queued = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let coach_flag = coach_queued.clone();
    let out = with_db(&s, move |c| {
        // Khảo sát lần đầu (kể cả làm lại khi khảo sát còn dở): lý do không bắt buộc.
        let first = goal::current_goal(c)?.is_none() || !roadmap::finalized(c)?;
        let reason = match body.reason.as_deref().map(str::trim) {
            Some(r) if !r.is_empty() => r.to_string(),
            _ if first => "Khảo sát đầu tiên".to_string(),
            _ => {
                return Err(ApiError::BadRequest(
                    "Đổi mục tiêu cần ghi lý do (để xem lại trong lịch sử lộ trình).".into(),
                ))
            }
        };
        let tx = c.transaction()?;
        let version = roadmap::change_goal(&tx, &body.goal, &reason, now, day)?
            .map_err(ApiError::BadRequest)?;
        tx.commit()?;
        // Lingora Coach: đổi mục tiêu thì xếp việc cập nhật trí nhớ và chiến lược (chỉ xếp việc).
        match crate::coach::trigger::on_goal_changed(c, now, day) {
            Ok(q) => coach_flag.store(q, std::sync::atomic::Ordering::Relaxed),
            Err(e) => tracing::warn!("không xếp được việc đổi mục tiêu của Coach: {e:#}"),
        }
        Ok(json!({ "goal": goal::current_goal(c)?, "version_id": version }))
    })
    .await?;
    if coach_queued.load(std::sync::atomic::Ordering::Relaxed) {
        s.ai.wake();
    }
    Ok(Json(out))
}

#[derive(Deserialize)]
struct PlacementStartBody {
    #[serde(default)]
    self_level: Option<i64>,
}

async fn placement_start(
    State(s): State<AppState>,
    Json(body): Json<PlacementStartBody>,
) -> Result<Json<placement::Started>, ApiError> {
    if body.self_level.is_some_and(|l| !(1..=5).contains(&l)) {
        return Err(ApiError::BadRequest(
            "cấp tự đánh giá phải từ 1 tới 5".into(),
        ));
    }
    let now = Utc::now();
    with_db(&s, move |c| {
        let goal_id = goal::current_goal(c)?.map(|g| g.id);
        // Mở bài dò: soạn trước nghĩa tiếng Việt cho các mục bộ xếp sẽ đề xuất đầu tiên (chỉ xếp
        // việc ở nền; lỗi không làm hỏng bài dò).
        planner::prefetch::best_effort(planner::prefetch::for_goal(c, now));
        Ok(placement::start(c, goal_id, body.self_level, now)?)
    })
    .await
    .map(Json)
}

#[derive(Deserialize)]
struct PlacementSubmitBody {
    answers: Vec<placement::Answer>,
}

async fn placement_submit(
    State(s): State<AppState>,
    Path(id): Path<i64>,
    Json(body): Json<PlacementSubmitBody>,
) -> Result<Json<placement::Outcome>, ApiError> {
    if body
        .answers
        .iter()
        .any(|a| !(0..=MAX_RESPONSE_MS).contains(&a.response_ms))
    {
        return Err(ApiError::BadRequest(format!(
            "response_ms phải từ 0 tới {MAX_RESPONSE_MS}"
        )));
    }
    let now = Utc::now();
    with_db(&s, move |c| {
        let tx = c.transaction()?;
        let out = match placement::submit(&tx, id, &body.answers, now)? {
            Ok(o) => o,
            Err(placement::SubmitError::NotFound) => {
                return Err(ApiError::NotFound(format!("Không có bài dò {id}")))
            }
            Err(placement::SubmitError::AlreadyFinished) => {
                return Err(ApiError::Conflict {
                    code: "placement_finished",
                    message: "Bài dò này đã nộp rồi.".into(),
                })
            }
            Err(placement::SubmitError::Bad(m)) => return Err(ApiError::BadRequest(m)),
        };
        tx.commit()?;
        note_activity(c, now, planner::local_day(now));
        Ok(out)
    })
    .await
    .map(Json)
}

#[derive(Deserialize)]
struct KnownBulkBody {
    level: i64,
    /// `word`, `grammar`; trống là cả hai.
    #[serde(default)]
    kinds: Vec<String>,
}

/// Đánh dấu «đã biết» mọi mục chưa học của một cấp (sau bài dò, khi cấp đó gần như đúng hết). Mục
/// đã có trạng thái giữ nguyên; mục «đã biết» vẫn được hỏi lại bằng câu dò.
async fn known_bulk(
    State(s): State<AppState>,
    Json(body): Json<KnownBulkBody>,
) -> Result<Json<goal::BulkKnown>, ApiError> {
    if !(1..=5).contains(&body.level) {
        return Err(ApiError::BadRequest("cấp JLPT phải từ 1 tới 5".into()));
    }
    let kinds = if body.kinds.is_empty() {
        vec![
            content::KIND_WORD.to_string(),
            content::KIND_GRAMMAR.to_string(),
        ]
    } else {
        body.kinds
    };
    if kinds
        .iter()
        .any(|k| k != content::KIND_WORD && k != content::KIND_GRAMMAR)
    {
        return Err(ApiError::BadRequest("kinds chỉ gồm word, grammar".into()));
    }
    let now = Utc::now();
    with_db(&s, move |c| {
        let ids: Vec<i64> = content::leveled_items(c, content::LANG_JA)?
            .into_iter()
            .filter(|i| i.level == Some(body.level) && kinds.contains(&i.kind))
            .map(|i| i.id)
            .collect();
        let tx = c.transaction()?;
        let out = goal::mark_known_bulk(&tx, &ids, now)?;
        tx.commit()?;
        Ok(out)
    })
    .await
    .map(Json)
}

/// Chốt lộ trình sau khảo sát và bài dò (bài dò có thể bỏ trống khi kho chưa đủ câu). Gọi lại khi đã
/// chốt thì giữ nguyên.
async fn finalize_roadmap(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    let now = Utc::now();
    let day = today();
    with_db(&s, move |c| {
        let tx = c.transaction()?;
        let Some(version) = roadmap::finalize(&tx, now, day)? else {
            return Err(ApiError::Conflict {
                code: "no_goal",
                message: "Chưa có mục tiêu: làm khảo sát trước.".into(),
            });
        };
        tx.commit()?;
        Ok(json!({ "version_id": version }))
    })
    .await
    .map(Json)
}

async fn get_roadmap(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    let now = Utc::now();
    let day = today();
    let (out, queued) = with_db(&s, move |c| {
        let tx = c.transaction()?;
        let r = roadmap::roadmap(&tx, now, day)?;
        let survey_pending = goal::current_goal(&tx)?.is_some() && !roadmap::finalized(&tx)?;
        let reviews = review::list(&tx)?;
        tx.commit()?;
        // Lần rà hằng tuần: chỉ xếp việc để chạy ở nền, kết quả chờ sếp duyệt.
        let mut queued = queue_weekly_ai(c, now, day);
        // Sự kiện “Unit sắp hết” (hoặc chưa có Unit): Coach nhóm cửa sổ vài ngày học tới.
        queued |= planner::units::maybe_enqueue(c, now, day).unwrap_or_else(|e| {
            tracing::warn!("không xếp được việc nhóm Unit của Coach: {e:#}");
            false
        });
        // Kế hoạch dạy cho Unit đang học rồi Unit kế tiếp (mỗi lần một việc).
        queued |= planner::unit_plan::maybe_enqueue(c, now).unwrap_or_else(|e| {
            tracing::warn!("không xếp được việc soạn kế hoạch dạy Unit: {e:#}");
            false
        });
        Ok((
            json!({ "roadmap": r, "reviews": reviews, "survey_pending": survey_pending }),
            queued,
        ))
    })
    .await?;
    if queued {
        s.ai.wake();
    }
    Ok(Json(out))
}

async fn get_today(State(s): State<AppState>) -> Result<Json<planner::today::Today>, ApiError> {
    let now = Utc::now();
    let ai_on = s.ai.is_enabled();
    let day = today();
    let (out, queued) = with_db(&s, move |c| {
        let t = planner::today::today(c, now, day)?;
        let mut queued = queue_weekly_ai(c, now, day);
        // Lần mở đầu tiên trong ngày: Coach chuẩn bị lời chào (sau khi bài mới của ngày đã được chọn).
        if ai_on {
            match planner::today::plan_counts(c, now, day)
                .and_then(|p| crate::coach::trigger::on_new_day(c, now, day, p))
            {
                Ok(q) => queued |= q,
                Err(e) => tracing::warn!("không xếp được lời chào đầu ngày của Coach: {e:#}"),
            }
        }
        Ok((t, queued))
    })
    .await?;
    if queued {
        s.ai.wake();
    }
    Ok(Json(out))
}

/// «Học thêm»: thêm một lô thẻ mới cho hôm nay (sau khi đã đạt mục tiêu ngày, hoặc bất cứ lúc nào).
/// Không còn mục phù hợp hay lộ trình chưa chốt thì không ghi gì: `added` là 0, `status` và
/// `message` nói rõ vì sao.
async fn plan_extra(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    let now = Utc::now();
    let day = today();
    with_db(&s, move |c| {
        let out = roadmap::add_extra(c, now, day)?;
        let quota = roadmap::daily_quota(c, now, day)?;
        Ok(json!({
            "added": out.added.len(),
            "item_ids": out.added,
            "by_kind": out.by_kind,
            "status": out.status,
            "message": out.message,
            "quota": quota
        }))
    })
    .await
    .map(Json)
}

#[derive(Deserialize)]
struct ProbeAnswerBody {
    /// Phương án đã chọn; bỏ trống là «Không biết».
    #[serde(default)]
    choice: Option<String>,
    response_ms: i64,
    #[serde(default)]
    session_id: Option<i64>,
}

async fn probe_answer(
    State(s): State<AppState>,
    Path(id): Path<i64>,
    Json(body): Json<ProbeAnswerBody>,
) -> Result<Json<probe::ProbeOutcome>, ApiError> {
    if !(0..=MAX_RESPONSE_MS).contains(&body.response_ms) {
        return Err(ApiError::BadRequest(format!(
            "response_ms phải từ 0 tới {MAX_RESPONSE_MS}"
        )));
    }
    let now = Utc::now();
    let day = today();
    with_db(&s, move |c| {
        if let Some(sid) = body.session_id {
            if !crate::motivation::session_exists(c, sid)? {
                return Err(ApiError::BadRequest(format!("Không có buổi học {sid}")));
            }
        }
        let tx = c.transaction()?;
        let mut out = match probe::answer(
            &tx,
            id,
            body.choice.as_deref(),
            body.response_ms,
            body.session_id,
            now,
            day,
        )? {
            Ok(o) => o,
            Err(probe::ProbeError::NotFound) => {
                return Err(ApiError::NotFound(format!("Không có câu dò {id}")))
            }
            Err(probe::ProbeError::AlreadyAnswered) => {
                return Err(ApiError::Conflict {
                    code: "probe_answered",
                    message: "Câu dò này đã trả lời rồi.".into(),
                })
            }
        };
        // Câu thăm dò: bằng chứng cho Knowledge Radar (đủ số lần đúng cách nhau thật thì mục thành “biết từ trước”).
        if out.purpose == probe::PURPOSE_EXPLORE {
            out.radar_confirmed =
                crate::planner::radar::after_evidence(&tx, out.item_id, now, day)?.is_some();
        }
        tx.commit()?;
        note_activity(c, now, day);
        Ok(out)
    })
    .await
    .map(Json)
}

/// Knowledge Radar: câu thăm dò, mục sếp kể đã học, mục đang chờ đủ bằng chứng, mục đã xác nhận và
/// thông báo của Coach (nếu đủ căn cứ).
async fn get_radar(
    State(s): State<AppState>,
) -> Result<Json<crate::planner::radar::Summary>, ApiError> {
    let now = Utc::now();
    with_db(&s, move |c| Ok(crate::planner::radar::summary(c, now)?))
        .await
        .map(Json)
}

async fn dismiss_radar_notice(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    let now = Utc::now();
    with_db(&s, move |c| {
        crate::planner::radar::dismiss_notice(c, now)?;
        Ok(json!({ "ok": true }))
    })
    .await
    .map(Json)
}

async fn list_reviews(
    State(s): State<AppState>,
) -> Result<Json<Vec<review::ReviewView>>, ApiError> {
    with_db(&s, |c| Ok(review::list(c)?)).await.map(Json)
}

async fn decide(s: AppState, id: i64, approve: bool) -> Result<Json<Value>, ApiError> {
    let now = Utc::now();
    let day = today();
    with_db(&s, move |c| {
        let tx = c.transaction()?;
        let version = match review::decide(&tx, id, approve, now, day)? {
            Ok(v) => v,
            Err(review::DecideError::NotFound) => {
                return Err(ApiError::NotFound(format!("Không có đề xuất {id}")))
            }
            Err(review::DecideError::AlreadyDecided) => {
                return Err(ApiError::Conflict {
                    code: "review_decided",
                    message: "Đề xuất này đã được duyệt hoặc từ chối rồi.".into(),
                })
            }
            Err(review::DecideError::NoGoal) => {
                return Err(ApiError::Conflict {
                    code: "no_goal",
                    message: "Chưa có mục tiêu để áp dụng đề xuất.".into(),
                })
            }
            Err(review::DecideError::Outdated) => {
                // Giữ trạng thái «cũ» vừa ghi rồi mới báo lỗi.
                tx.commit()?;
                return Err(ApiError::Conflict {
                    code: "review_outdated",
                    message: "Đề xuất này đã cũ vì mục tiêu đã đổi.".into(),
                });
            }
        };
        tx.commit()?;
        Ok(json!({ "version_id": version, "reviews": review::list(c)? }))
    })
    .await
    .map(Json)
}

async fn approve_review(
    State(s): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    decide(s, id, true).await
}

async fn reject_review(
    State(s): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    decide(s, id, false).await
}

// ---------------------------------------------------------------------------------------------
// Dự báo lịch ôn, mô phỏng tích lũy, ba phương án (đợt 3)

/// Dự báo lịch ôn 30 ngày (lịch đã biết và ba kịch bản mô phỏng), ba phương án nhịp học kèm lời so
/// sánh của Coach (hoặc lời do app soạn), bốn chỉ số tách nhau và mô phỏng tích lũy theo nhịp hiện
/// tại. Lời Coach chỉ được xếp việc ở nền (tối đa một việc mỗi mục tiêu mỗi tuần).
/// Lịch sử dự báo (Living Roadmap) cho biểu đồ ở màn Tiến bộ: chụp lại hôm nay nếu cần rồi đọc.
async fn get_forecast_history(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    let now = Utc::now();
    let day = today();
    let out = with_db(&s, move |c| {
        if let Err(e) = roadmap::living::refresh(c, now, day) {
            tracing::warn!("không chụp được dự báo hôm nay: {e:#}");
        }
        Ok(json!({ "history": roadmap::living::history(c, day)? }))
    })
    .await?;
    Ok(Json(out))
}

async fn get_forecast(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    use roadmap::forecast;
    let now = Utc::now();
    let day = today();
    let (out, queued) = with_db(&s, move |c| {
        let Some(b) = forecast::Basis::load(c, now)? else {
            return Ok((json!({ "forecast": null }), false));
        };
        let fc = forecast::forecast(&b);
        let signal = crate::coach::pace::signal(&fc);
        let options = forecast::pace_options(&b);
        let input = crate::coach::pace::input(&b, &fc, &options, day);
        let queued =
            crate::coach::pace::maybe_enqueue(c, &b, &input, now, day).unwrap_or_else(|e| {
                tracing::warn!("không xếp được việc so phương án của Coach: {e:#}");
                false
            });
        let advice = crate::coach::pace::advice(c, &input)?;
        let metrics = forecast::metrics(c, &b, now)?;
        let simulation = forecast::simulation(&b, forecast::SimParams::default());
        // Suất đã chia cho hôm nay (không tính «học thêm»), để nói rõ khi khác nhịp dùng cho dự báo.
        let q = roadmap::daily_quota(c, now, day)?;
        let today_plan = json!({
            "words": q.words - q.extra_by_kind[0],
            "grammar": q.grammar - q.extra_by_kind[1],
            "kanji": q.kanji - q.extra_by_kind[2],
        });
        Ok((
            json!({
                "forecast": fc,
                "options": options,
                "signal": signal,
                "advice": advice,
                "metrics": metrics,
                "simulation": simulation,
                "today_plan": today_plan,
            }),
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
struct SimQuery {
    minutes: Option<i64>,
    words: Option<i64>,
    days: Option<i64>,
}

/// Mô phỏng tích lũy với tham số sếp chỉnh (phút, từ mới mỗi ngày học, ngày học mỗi tuần). Chỉ tính,
/// không đổi mục tiêu.
async fn get_simulation(
    State(s): State<AppState>,
    Query(q): Query<SimQuery>,
) -> Result<Json<Value>, ApiError> {
    use roadmap::forecast;
    let now = Utc::now();
    with_db(&s, move |c| {
        let Some(b) = forecast::Basis::load(c, now)? else {
            return Err(ApiError::NotFound("Chưa có mục tiêu".into()));
        };
        let sim = forecast::simulation(
            &b,
            forecast::SimParams {
                minutes: q.minutes,
                words: q.words,
                days_per_week: q.days,
            },
        );
        Ok(json!({ "simulation": sim }))
    })
    .await
    .map(Json)
}

#[derive(Deserialize)]
struct PaceBody {
    minutes: i64,
    /// `coach_chat` khi sếp bấm áp dụng trên thẻ đề xuất trong chat; để trống là chọn ở Lộ trình.
    #[serde(default)]
    from: Option<String>,
}

/// Sếp chọn một phương án: đổi số phút mỗi ngày của mục tiêu hiện hành (bản lộ trình mới, có lý do,
/// Coach cập nhật chiến lược ở nền). Đây là bước sếp duyệt; Coach không tự đổi nhịp.
async fn apply_pace(
    State(s): State<AppState>,
    Json(body): Json<PaceBody>,
) -> Result<Json<Value>, ApiError> {
    if !(5..=roadmap::forecast::MAX_SIM_MINUTES).contains(&body.minutes) {
        return Err(ApiError::BadRequest(format!(
            "Số phút mỗi ngày phải từ 5 tới {}.",
            roadmap::forecast::MAX_SIM_MINUTES
        )));
    }
    let now = Utc::now();
    let day = today();
    let (out, queued) = with_db(&s, move |c| {
        let Some(g) = goal::current_goal(c)? else {
            return Err(ApiError::NotFound("Chưa có mục tiêu".into()));
        };
        if g.minutes_per_day == body.minutes {
            return Ok((
                json!({ "goal": g, "version_id": null, "changed": false }),
                false,
            ));
        }
        let new_goal = goal::NewGoal {
            kind: g.kind.clone(),
            target_level: g.target_level,
            self_level: g.self_level,
            exam_date: g.exam_date.map(|d| d.to_string()),
            minutes_per_day: body.minutes,
            skipped_skills: g.skipped_skills.clone(),
        };
        let place = if body.from.as_deref() == Some("coach_chat") {
            "sếp đồng ý đề xuất của Coach trong chat"
        } else {
            "chọn từ bảng so sánh phương án"
        };
        let reason = format!(
            "Đổi nhịp học: {} → {} phút mỗi ngày ({place})",
            g.minutes_per_day, body.minutes
        );
        let tx = c.transaction()?;
        let version = roadmap::change_goal(&tx, &new_goal, &reason, now, day)?
            .map_err(ApiError::BadRequest)?;
        tx.commit()?;
        let queued = crate::coach::trigger::on_goal_changed(c, now, day).unwrap_or_else(|e| {
            tracing::warn!("không xếp được việc đổi mục tiêu của Coach: {e:#}");
            false
        });
        Ok((
            json!({ "goal": goal::current_goal(c)?, "version_id": version, "changed": true }),
            queued,
        ))
    })
    .await?;
    if queued {
        s.ai.wake();
    }
    Ok(Json(out))
}

/// Kế hoạch dạy của Unit thứ `seq` cho tấm sửa tay (chế độ nâng cao trong chi tiết Unit).
async fn get_unit_plan(
    State(s): State<AppState>,
    axum::extract::Path(seq): axum::extract::Path<usize>,
) -> Result<Json<Value>, ApiError> {
    with_db(&s, move |c| {
        match crate::planner::unit_plan::edit_view(c, seq)? {
            Some(v) => Ok(json!(v)),
            None => Err(ApiError::NotFound(format!("Không có Unit {seq}"))),
        }
    })
    .await
    .map(Json)
}

/// Sếp sửa tay: đổi mục tiêu, thay câu ví dụ, gỡ quan hệ. Kiểm bằng cùng luật với bản AI; ghi phiên
/// bản mới `manual` (dùng ngay trong ngày, AI soạn lại vẫn giữ phần sửa tay).
async fn put_unit_plan(
    State(s): State<AppState>,
    axum::extract::Path(seq): axum::extract::Path<usize>,
    Json(body): Json<crate::planner::unit_plan::PlanEdit>,
) -> Result<Json<Value>, ApiError> {
    let now = Utc::now();
    with_db(&s, move |c| {
        match crate::planner::unit_plan::edit_unit(c, seq, &body, now)? {
            None => Err(ApiError::NotFound(format!("Không có Unit {seq}"))),
            Some(Err(why)) => Err(ApiError::BadRequest(why)),
            Some(Ok(p)) => Ok(json!({ "plan": p })),
        }
    })
    .await
    .map(Json)
}
