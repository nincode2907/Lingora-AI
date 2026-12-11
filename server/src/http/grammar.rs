//! Route của Mốc 3: mẫu ngữ pháp, bài tập, nút «tính là đúng» và các câu sai.
//!
//! Chấm bài và trả lời thẻ «dùng trong câu» đi qua `POST /api/cards/{id}/answer` (xem `mod.rs`);
//! ở đây là phần xem, sửa liên kết, thêm vào lịch ôn và sửa lượt chấm oan. Bài làm ngay ở trang mẫu
//! cũng đi qua `answer` (mẫu đã trong lịch ôn), nên lượt làm, phân tích lỗi và «tính là đúng» chung một luồng.
//! Không route nào gọi AI: chỉ xếp việc (chạy ở nền).

use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{today, with_db, ApiError, AppState, CardBrief};
use crate::assessment;
use crate::assessment::mistake::{self, CountOutcome};
use crate::content::exercise::{self, PublicExercise};
use crate::content::grammar::{self, GrammarBrief, GrammarRow, LinkError};
use crate::content::{self, ORIGIN_MANUAL};
use crate::memory::{self, OverrideResult, Skill};
use crate::{ai, db, planner, profile};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/grammar", get(list_grammar))
        .route("/grammar/translate", get(translate_status).post(translate))
        .route("/grammar/{id}", get(get_grammar))
        .route("/grammar/{id}/schedule", post(schedule_grammar))
        .route("/grammar/{id}/regenerate", post(regenerate_grammar))
        .route("/grammar/{id}/links", post(add_link))
        .route("/grammar/{id}/links/remove", post(remove_link))
        .route("/logs/{id}/override", post(override_log))
        .route("/mistakes", get(list_mistakes))
}

// ---------------------------------------------------------------------------------------------
// Danh sách và trang một mẫu

#[derive(Deserialize)]
struct LevelQuery {
    #[serde(default)]
    level: Option<i64>,
}

#[derive(Serialize)]
struct GrammarListItem {
    #[serde(flatten)]
    row: GrammarRow,
    /// Đã vào lịch ôn (có thẻ «dùng trong câu»).
    scheduled: bool,
}

async fn list_grammar(
    State(s): State<AppState>,
    Query(q): Query<LevelQuery>,
) -> Result<Json<Value>, ApiError> {
    if let Some(l) = q.level {
        if !(1..=5).contains(&l) {
            return Err(ApiError::BadRequest("level phải từ 1 tới 5".to_string()));
        }
    }
    let ai_enabled = s.ai.is_enabled();
    with_db(&s, move |c| {
        let mut items = Vec::new();
        for row in grammar::list(c, q.level)? {
            let scheduled = memory::card_of(c, row.id, Skill::Usage)?.is_some();
            items.push(GrammarListItem { row, scheduled });
        }
        let levels: Vec<Value> = grammar::count_by_level(c)?
            .into_iter()
            .map(|(level, count)| json!({ "level": level, "count": count }))
            .collect();
        Ok(json!({
            "levels": levels,
            "items": items,
            "level": q.level,
            "ai_enabled": ai_enabled,
            "translation": ai::gloss::progress(c)?,
        }))
    })
    .await
    .map(Json)
}

// ---------------------------------------------------------------------------------------------
// Dịch nhanh nghĩa ngắn và ghi chú của danh sách (việc `grammar_gloss`)

/// Tiến độ dịch theo cấp (không gọi AI): giao diện hỏi nhẹ tay khi đang có việc dịch chạy nền.
async fn translate_status(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    let ai_enabled = s.ai.is_enabled();
    with_db(&s, move |c| {
        let mut v = ai::gloss::progress(c)?;
        v["ai_enabled"] = json!(ai_enabled);
        Ok(v)
    })
    .await
    .map(Json)
}

#[derive(Deserialize)]
struct TranslateBody {
    /// Cấp 1–5; `null` hoặc không có là «Tất cả».
    #[serde(default)]
    level: Option<i64>,
}

/// Xếp việc dịch cho mẫu của một cấp (hoặc tất cả) còn thiếu tiếng Việt. Chỉ xếp việc: AI chạy ở
/// nền khi Lingora Coach kết nối, không có lời gọi AI trong yêu cầu này.
async fn translate(
    State(s): State<AppState>,
    Json(body): Json<TranslateBody>,
) -> Result<Json<Value>, ApiError> {
    if let Some(l) = body.level {
        if !(1..=5).contains(&l) {
            return Err(ApiError::BadRequest("level phải từ 1 tới 5".to_string()));
        }
    }
    let now = Utc::now();
    let ai_enabled = s.ai.is_enabled();
    let (report, progress) = with_db(&s, move |c| {
        let report = ai::gloss::enqueue_level(c, body.level, now)?;
        Ok((report, ai::gloss::progress(c)?))
    })
    .await?;
    if report.queued > 0 {
        s.ai.wake();
    }
    Ok(Json(json!({
        "level": body.level,
        "queued": report.queued,
        "already": report.already,
        "total": report.total,
        "remaining": report.remaining,
        "ai_enabled": ai_enabled,
        "translation": progress,
    })))
}

/// Mẫu «cần biết trước» kèm mức đã thuộc: `none` (chưa vào lịch), `learning` (đang học), `solid`
/// (đã vững). Chưa vững chỉ hiện cảnh báo, chưa chặn.
#[derive(Serialize)]
struct PrerequisiteView {
    id: i64,
    pattern: String,
    level: Option<i64>,
    origin: String,
    status: &'static str,
}

#[derive(Serialize)]
struct ConfusableView {
    id: i64,
    pattern: String,
    level: Option<i64>,
    origin: String,
    /// Giải thích so sánh hai mẫu (AI soạn ở nền; chưa có thì `null`).
    explanation_vi: Option<String>,
    /// Bài đối chiếu luyện mẫu đang xem trong thế đối chiếu với mẫu này.
    exercises: Vec<PublicExercise>,
}

#[derive(Serialize)]
struct ErrorCount {
    category: String,
    label: &'static str,
    count: i64,
}

#[derive(Serialize)]
struct GrammarPage {
    #[serde(flatten)]
    brief: GrammarBrief,
    prerequisites: Vec<PrerequisiteView>,
    /// Số mẫu cần biết trước mà sếp chưa thuộc vững (để hiện cảnh báo).
    prerequisites_not_solid: usize,
    confusables: Vec<ConfusableView>,
    exercises: Vec<PublicExercise>,
    card: Option<CardBrief>,
    enrich_job: Option<ai::JobBrief>,
    exercises_job: Option<ai::JobBrief>,
    errors: Vec<ErrorCount>,
    mistakes: Vec<mistake::MistakeRow>,
    /// Câu ví dụ đã lưu (Mốc 4: câu soạn theo tài liệu sếp nhập).
    examples: Vec<content::sentence::SentenceView>,
    /// Tài liệu nguồn mà sếp chọn mẫu này từ đó.
    source_documents: Vec<content::document::DocumentRef>,
    doc_jobs: Vec<ai::JobBrief>,
    ai_enabled: bool,
}

fn prerequisite_status(c: &Connection, id: i64) -> anyhow::Result<&'static str> {
    Ok(match memory::card_of(c, id, Skill::Usage)? {
        None => "none",
        Some(card) if card.is_solid() => "solid",
        Some(_) => "learning",
    })
}

fn grammar_page(c: &Connection, id: i64, ai_enabled: bool) -> Result<GrammarPage, ApiError> {
    let brief = grammar::brief(c, id)?
        .ok_or_else(|| ApiError::NotFound(format!("Không có mẫu ngữ pháp {id}")))?;
    let mut prerequisites = Vec::new();
    for p in grammar::linked(c, id, content::LINK_PREREQUISITE)? {
        let status = prerequisite_status(c, p.id)?;
        prerequisites.push(PrerequisiteView {
            id: p.id,
            pattern: p.pattern,
            level: p.level,
            origin: p.origin,
            status,
        });
    }
    let prerequisites_not_solid = prerequisites.iter().filter(|p| p.status != "solid").count();
    let mut confusables = Vec::new();
    for other in grammar::linked(c, id, content::LINK_CONFUSABLE)? {
        let exercises = exercise::contrast_exercises(c, id, other.id)?
            .iter()
            .map(|r| exercise::public_view(r, 0))
            .collect();
        confusables.push(ConfusableView {
            id: other.id,
            pattern: other.pattern,
            level: other.level,
            origin: other.origin,
            explanation_vi: grammar::contrast_note(c, id, other.id)?,
            exercises,
        });
    }
    let exercises = exercise::practice_exercises(c, id)?
        .iter()
        .map(|r| exercise::public_view(r, 0))
        .collect();
    let source_documents = content::document::documents_of_item(c, id)?;
    let errors = profile::errors_of(c, id)?
        .into_iter()
        .map(|(category, count)| ErrorCount {
            label: assessment::category_label(&category).unwrap_or("Khác"),
            category,
            count,
        })
        .collect();
    Ok(GrammarPage {
        brief,
        prerequisites,
        prerequisites_not_solid,
        confusables,
        exercises,
        card: memory::card_of(c, id, Skill::Usage)?.map(CardBrief::from),
        enrich_job: ai::job_for_item(c, ai::schema::KIND_GRAMMAR_ENRICH, id)?,
        exercises_job: ai::job_for_item(c, ai::schema::KIND_GRAMMAR_EXERCISES, id)?,
        errors,
        mistakes: mistake::of_item(c, id, 5)?,
        examples: content::sentence::examples_of(c, id)?,
        doc_jobs: source_documents
            .iter()
            .map(|d| {
                ai::job_by_key(
                    c,
                    ai::schema::KIND_DOC_ITEM_ENRICH,
                    &ai::doc_item_key(id, d.id),
                )
            })
            .collect::<anyhow::Result<Vec<_>>>()?
            .into_iter()
            .flatten()
            .collect(),
        source_documents,
        ai_enabled,
    })
}

async fn get_grammar(
    State(s): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<GrammarPage>, ApiError> {
    let ai_enabled = s.ai.is_enabled();
    with_db(&s, move |c| grammar_page(c, id, ai_enabled))
        .await
        .map(Json)
}

// ---------------------------------------------------------------------------------------------
// Thêm vào lịch ôn, soạn lại, liên kết

async fn schedule_grammar(
    State(s): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let now = Utc::now();
    let day = today();
    let out = with_db(&s, move |c| {
        if content::item_kind(c, id)?.as_deref() != Some(content::KIND_GRAMMAR) {
            return Err(ApiError::NotFound(format!("Không có mẫu ngữ pháp {id}")));
        }
        if planner::excluded_items(c)?.contains(&id) {
            return Err(ApiError::Conflict {
                code: super::CODE_ITEM_HIDDEN,
                message: "Mẫu này đã bị bỏ, đã đánh dấu “đã biết” hoặc không còn trong danh sách."
                    .to_string(),
            });
        }
        let tx = c.transaction()?;
        let created = planner::schedule_grammar_item(
            &tx,
            id,
            "Sếp thêm mẫu ngữ pháp này vào lịch ôn; không tính vào giới hạn từ mới mỗi ngày.",
            now,
            day,
        )?;
        // Bảo đảm việc soạn giải thích và bài tập đã xếp hàng (đã có kết quả thì không gọi lại).
        ai::enqueue_grammar(&tx, id, now, false)?;
        tx.commit()?;
        let card = memory::card_of(c, id, Skill::Usage)?.map(CardBrief::from);
        // Sếp tự thêm: vẫn thêm, kèm cảnh báo mẫu cần biết trước chưa vững.
        let missing = planner::missing_prerequisite_patterns(c, id)?;
        Ok(json!({
            "item_id": id,
            "created": created,
            "card": card,
            "missing_prerequisites": missing
        }))
    })
    .await?;
    s.ai.wake();
    Ok(Json(out))
}

async fn regenerate_grammar(
    State(s): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let now = Utc::now();
    let n = with_db(&s, move |c| {
        if content::item_kind(c, id)?.as_deref() != Some(content::KIND_GRAMMAR) {
            return Err(ApiError::NotFound(format!("Không có mẫu ngữ pháp {id}")));
        }
        Ok(ai::enqueue_grammar(c, id, now, true)?)
    })
    .await?;
    s.ai.wake();
    Ok(Json(json!({ "item_id": id, "queued": n })))
}

#[derive(Deserialize)]
struct LinkBody {
    /// `prerequisite` (cần biết trước) hoặc `confusable` (dễ nhầm).
    kind: String,
    target_id: i64,
}

async fn add_link(
    State(s): State<AppState>,
    Path(id): Path<i64>,
    Json(body): Json<LinkBody>,
) -> Result<Json<GrammarPage>, ApiError> {
    let now = db::ts(Utc::now());
    let ai_enabled = s.ai.is_enabled();
    with_db(&s, move |c| {
        match grammar::add_manual_link(c, id, body.target_id, &body.kind, &now)? {
            Ok(()) => {}
            Err(LinkError::NotGrammar) => {
                return Err(ApiError::NotFound(
                    "Cả hai mục phải là mẫu ngữ pháp có trong kho".to_string(),
                ))
            }
            Err(LinkError::SelfLink) => {
                return Err(ApiError::BadRequest(
                    "Không nối một mẫu với chính nó".to_string(),
                ))
            }
            Err(LinkError::BadKind) => {
                return Err(ApiError::BadRequest(
                    "kind phải là prerequisite hoặc confusable".to_string(),
                ))
            }
            Err(LinkError::Cycle) => {
                return Err(ApiError::Conflict {
                    code: "prerequisite_cycle",
                    message: "Thêm mẫu này làm điều kiện sẽ tạo vòng “cần biết trước”.".to_string(),
                })
            }
            Err(LinkError::TooMany) => {
                return Err(ApiError::Conflict {
                    code: "too_many_prerequisites",
                    message: format!(
                        "Một mẫu chỉ có tối đa {} mẫu cần biết trước.",
                        grammar::MAX_PREREQUISITES
                    ),
                })
            }
        }
        grammar_page(c, id, ai_enabled)
    })
    .await
    .map(Json)
}

async fn remove_link(
    State(s): State<AppState>,
    Path(id): Path<i64>,
    Json(body): Json<LinkBody>,
) -> Result<Json<GrammarPage>, ApiError> {
    let now = db::ts(Utc::now());
    let ai_enabled = s.ai.is_enabled();
    with_db(&s, move |c| {
        if body.kind != content::LINK_PREREQUISITE && body.kind != content::LINK_CONFUSABLE {
            return Err(ApiError::BadRequest(
                "kind phải là prerequisite hoặc confusable".to_string(),
            ));
        }
        if !grammar::remove_link(c, id, body.target_id, &body.kind, &now)? {
            return Err(ApiError::NotFound("Không có liên kết này".to_string()));
        }
        grammar_page(c, id, ai_enabled)
    })
    .await
    .map(Json)
}

// ---------------------------------------------------------------------------------------------
// «Tính là đúng»

#[derive(Deserialize)]
struct OverrideBody {
    /// Lưu câu trả lời thành đáp án hợp lệ của bài (chỉ điền chỗ trống và sắp xếp câu).
    #[serde(default)]
    save_answer: bool,
}

fn rejection(r: OverrideResult, log_id: i64) -> ApiError {
    match r {
        OverrideResult::NoLog => ApiError::NotFound(format!("Không có lượt trả lời {log_id}")),
        OverrideResult::NotLatest => ApiError::Conflict {
            code: "not_latest",
            message: "Thẻ này đã được trả lời tiếp sau lượt đó nên không sửa được nữa.".to_string(),
        },
        OverrideResult::AlreadyOverridden => ApiError::Conflict {
            code: "already_overridden",
            message: "Lượt này đã được tính là đúng rồi.".to_string(),
        },
        OverrideResult::NotWrong => ApiError::Conflict {
            code: "not_wrong",
            message: "Lượt này không bị chấm sai.".to_string(),
        },
        OverrideResult::NoSnapshot => ApiError::Conflict {
            code: "no_snapshot",
            message:
                "Lượt này ghi trước khi có tính năng “tính là đúng” nên không dựng lại lịch được."
                    .to_string(),
        },
        OverrideResult::Done(_) => {
            ApiError::Internal(anyhow::anyhow!("kết quả “Done” không phải lý do từ chối"))
        }
    }
}

/// «Tính là đúng»: sửa một lượt bị chấm sai oan. Ghi thêm một bản sửa (lượt gốc giữ nguyên), xếp lại
/// lịch như thể đã trả lời «Được», rút lỗi khỏi hồ sơ; `save_answer` thì lưu câu trả lời thành đáp
/// án hợp lệ (đánh dấu `manual`).
async fn override_log(
    State(s): State<AppState>,
    Path(log_id): Path<i64>,
    Json(body): Json<OverrideBody>,
) -> Result<Json<Value>, ApiError> {
    let save_answer = body.save_answer;
    let now = Utc::now();
    with_db(&s, move |c| {
        let tx = c.transaction()?;
        match mistake::count_as_correct(&tx, log_id, save_answer, now)? {
            CountOutcome::Done {
                outcome,
                saved_answer,
            } => {
                tx.commit()?;
                Ok(json!({
                    "log_id": log_id,
                    "card_id": outcome.card_id,
                    "due": db::ts(outcome.due),
                    "state": outcome.state,
                    "scheduled_days": outcome.scheduled_days,
                    "rating": "good",
                    "saved_answer": saved_answer,
                    "origin": ORIGIN_MANUAL,
                }))
            }
            CountOutcome::Rejected(r) => Err(rejection(r, log_id)),
        }
    })
    .await
    .map(Json)
}

// ---------------------------------------------------------------------------------------------
// Các câu sai

async fn list_mistakes(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    with_db(&s, |c| {
        let totals: Vec<Value> = profile::error_totals(c)?
            .into_iter()
            .map(|(category, count)| {
                json!({
                    "category": category,
                    "label": assessment::category_label(&category).unwrap_or("Khác"),
                    "count": count,
                })
            })
            .collect();
        Ok(json!({
            "pending": mistake::count_by_status(c, "pending")?,
            "rechecks_open": planner::recheck::open_count(c)?,
            "totals": totals,
            "recent": mistake::recent(c, 30)?,
        }))
    })
    .await
    .map(Json)
}
