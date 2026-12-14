//! Route của Mốc 3: mẫu ngữ pháp, bài tập, nút «tính là đúng» và các câu sai.
//!
//! Chấm bài và trả lời thẻ «dùng trong câu» đi qua `POST /api/cards/{id}/answer` (xem `mod.rs`);
//! ở đây là phần xem, sửa liên kết, thêm vào lịch ôn và sửa lượt chấm oan. Bài làm ngay ở trang mẫu
//! («Học ngay», đợt 5) đi qua `POST /grammar/{id}/practice`: chấm như lượt ôn nhưng không cần thẻ,
//! không đổi lịch FSRS (bảng `practice_attempt`).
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
        .route("/grammar/groups", get(groups_status).post(tag_groups))
        .route("/grammar/{id}", get(get_grammar))
        .route("/grammar/{id}/schedule", post(schedule_grammar))
        .route("/grammar/{id}/learn", post(learn_grammar))
        .route("/grammar/{id}/practice", post(practice_grammar))
        .route("/grammar/{id}/regenerate", post(regenerate_grammar))
        .route("/grammar/{id}/links", post(add_link))
        .route("/grammar/{id}/links/remove", post(remove_link))
        .route("/logs/{id}/override", post(override_log))
        .route("/logs/{id}/guessed", post(guessed_log))
        .route("/logs/{id}/report", post(report_log))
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
            "groups": grammar::GROUPS
                .iter()
                .map(|(id, label)| json!({ "id": id, "label": label }))
                .collect::<Vec<_>>(),
            "grouping": ai::group_tag::progress(c)?,
        }))
    })
    .await
    .map(Json)
}

// ---------------------------------------------------------------------------------------------
// Dịch nhanh nghĩa ngắn và ghi chú của danh sách (việc `grammar_gloss`)

/// Tiến độ gắn nhóm chức năng (không gọi AI).
async fn groups_status(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    let ai_enabled = s.ai.is_enabled();
    with_db(&s, move |c| {
        let mut v = ai::group_tag::progress(c)?;
        v["ai_enabled"] = json!(ai_enabled);
        Ok(v)
    })
    .await
    .map(Json)
}

/// «Gắn nhóm chức năng» ở màn quản lý AI: xếp việc `grammar_group` cho mẫu chưa có nhóm.
async fn tag_groups(State(s): State<AppState>) -> Result<Json<Value>, ApiError> {
    let now = Utc::now();
    let out = with_db(&s, move |c| {
        let report = ai::group_tag::enqueue_missing(c, now)?;
        Ok(json!({ "report": report, "grouping": ai::group_tag::progress(c)? }))
    })
    .await?;
    s.ai.wake();
    Ok(Json(out))
}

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

/// Mẫu «cần biết trước» hoặc «nên học trước» kèm mức đã thuộc: `none` (chưa vào lịch), `learning`
/// (đang học), `solid` (đã vững). Ở trang mẫu chỉ là cảnh báo; bộ xếp lộ trình chỉ chặn theo
/// «cần biết trước».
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
    /// Sếp thật sự từng nhầm hai mẫu này (suy từ lỗi sai đã phân tích).
    personal: bool,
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
    /// «Cần biết trước»: sếp thêm hoặc xác nhận; chặn bộ xếp lộ trình.
    prerequisites: Vec<PrerequisiteView>,
    /// Số mẫu cần biết trước mà sếp chưa thuộc vững (để hiện cảnh báo).
    prerequisites_not_solid: usize,
    /// «Nên học trước»: AI đề xuất hoặc sếp thêm; chỉ cảnh báo.
    recommended: Vec<PrerequisiteView>,
    /// Mẫu cùng nhóm kiến thức và kiến thức mở rộng.
    related: Vec<grammar::LinkedPattern>,
    extension: Vec<grammar::LinkedPattern>,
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
    /// Lượt làm thử ở trang mẫu (không vào lịch ôn).
    practice: assessment::practice::Summary,
    /// Bài giảng có cấu trúc (Grammar Studio); `None` thì giao diện dùng giải thích chữ cũ.
    lesson: Option<LessonView>,
    /// Cách giảng khác Coach soạn khi cách trước không hiệu quả (cách dạy khác).
    lesson_alt: Option<LessonView>,
    lesson_job: Option<ai::JobBrief>,
    lesson_alt_job: Option<ai::JobBrief>,
    /// Nhóm chức năng (mã và nhãn) và nguồn (`ai`/`manual`).
    groups: Vec<GroupView>,
    groups_origin: Option<String>,
    ai_enabled: bool,
}

#[derive(Serialize)]
struct LessonView {
    #[serde(flatten)]
    lesson: ai::lesson_schema::Lesson,
    origin: String,
    /// Phương pháp khoa học bài này thật sự áp dụng, code suy từ khối có trong bài.
    methods: Vec<String>,
    /// Phiên bản bài (lần ghi trường gần nhất), để giao diện ghi nhật ký vòng đời và biết bản nào đang hiện.
    revision: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct GroupView {
    pub id: String,
    pub label: &'static str,
}

fn lesson_view(c: &Connection, id: i64, field: &str) -> anyhow::Result<Option<LessonView>> {
    Ok(match ai::stored_lesson(c, id, field)? {
        Some((lesson, origin)) => Some(LessonView {
            methods: ai::lesson_schema::applied_method_ids(&lesson),
            lesson,
            origin,
            revision: content::field_updated_at(c, id, field)?,
        }),
        None => None,
    })
}

/// Nhóm chức năng đã gắn cho một mẫu (bỏ mã không còn trong danh sách cố định).
pub(crate) fn groups_of(
    c: &Connection,
    id: i64,
) -> anyhow::Result<(Vec<GroupView>, Option<String>)> {
    let Some((raw, origin)) = content::field_with_origin(c, id, content::FIELD_GROUPS)? else {
        return Ok((Vec::new(), None));
    };
    let ids: Vec<String> = serde_json::from_str(&raw).unwrap_or_default();
    Ok((
        ids.into_iter()
            .filter_map(|g| grammar::group_label(&g).map(|label| GroupView { id: g, label }))
            .collect(),
        Some(origin),
    ))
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
    let with_status = |kind: &str| -> anyhow::Result<Vec<PrerequisiteView>> {
        let mut out = Vec::new();
        for p in grammar::linked(c, id, kind)? {
            let status = prerequisite_status(c, p.id)?;
            out.push(PrerequisiteView {
                id: p.id,
                pattern: p.pattern,
                level: p.level,
                origin: p.origin,
                status,
            });
        }
        Ok(out)
    };
    let prerequisites = with_status(content::LINK_PREREQUISITE)?;
    let recommended = with_status(content::LINK_RECOMMENDED_BEFORE)?;
    let prerequisites_not_solid = prerequisites.iter().filter(|p| p.status != "solid").count();
    let personal: Vec<i64> = content::links_from(c, id, content::LINK_PERSONAL_CONFUSION)?;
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
            personal: personal.contains(&other.id),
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
    let (groups, groups_origin) = groups_of(c, id)?;
    Ok(GrammarPage {
        brief,
        prerequisites,
        prerequisites_not_solid,
        recommended,
        related: grammar::linked(c, id, content::LINK_RELATED)?,
        extension: grammar::linked(c, id, content::LINK_EXTENSION)?,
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
        practice: assessment::practice::summary(c, id)?,
        lesson: lesson_view(c, id, content::FIELD_LESSON)?,
        lesson_alt: lesson_view(c, id, content::FIELD_LESSON_ALT)?,
        lesson_job: ai::job_for_item(c, ai::schema::KIND_GRAMMAR_LESSON, id)?,
        lesson_alt_job: ai::job_by_key(
            c,
            ai::schema::KIND_GRAMMAR_LESSON,
            &ai::lesson_alt_key(id),
        )?,
        groups,
        groups_origin,
        ai_enabled,
    })
}

async fn get_grammar(
    State(s): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<GrammarPage>, ApiError> {
    let ai_enabled = s.ai.is_enabled();
    let now = Utc::now();
    // Mẫu chưa có bài giảng thì soạn nền ngay khi mở (một lần, dùng chung); trang tự cập nhật khi xong.
    let (page, queued) = with_db(&s, move |c| {
        let queued = ai_enabled
            && content::item_kind(c, id)?.as_deref() == Some(content::KIND_GRAMMAR)
            && ai::ensure_grammar_content(c, id, now)?;
        Ok((grammar_page(c, id, ai_enabled)?, queued))
    })
    .await?;
    if queued {
        s.ai.wake();
    }
    Ok(Json(page))
}

// ---------------------------------------------------------------------------------------------
// Học ngay: soạn nội dung và làm thử, không cần thẻ

fn ensure_grammar(c: &Connection, id: i64) -> Result<(), ApiError> {
    if content::item_kind(c, id)?.as_deref() != Some(content::KIND_GRAMMAR) {
        return Err(ApiError::NotFound(format!("Không có mẫu ngữ pháp {id}")));
    }
    Ok(())
}

/// «Bắt đầu học»: xếp việc soạn giải thích, bài giảng và bài tập nếu chưa có (đã có thì không gọi
/// lại), không tạo thẻ, không đổi lịch ôn. Trả trang mẫu.
async fn learn_grammar(
    State(s): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<GrammarPage>, ApiError> {
    let now = Utc::now();
    let ai_enabled = s.ai.is_enabled();
    let (page, queued) = with_db(&s, move |c| {
        ensure_grammar(c, id)?;
        assessment::practice::record_lesson_open(c, id, now)?;
        let queued = ai::enqueue_grammar_learning(c, id, now)?;
        Ok((grammar_page(c, id, ai_enabled)?, queued))
    })
    .await?;
    if queued {
        s.ai.wake();
    }
    Ok(Json(page))
}

#[derive(Deserialize)]
struct PracticeBody {
    exercise_id: i64,
    #[serde(default)]
    response_ms: i64,
    #[serde(flatten)]
    answer: super::ResponseFields,
}

/// Làm thử một bài ở trang mẫu: chấm bằng đáp án đã lưu, ghi lượt làm thử. Không thẻ, không lịch ôn,
/// không phân tích lỗi bằng AI.
async fn practice_grammar(
    State(s): State<AppState>,
    Path(id): Path<i64>,
    Json(body): Json<PracticeBody>,
) -> Result<Json<Value>, ApiError> {
    let now = Utc::now();
    let day = today();
    with_db(&s, move |c| {
        ensure_grammar(c, id)?;
        let row = exercise::exercise(c, body.exercise_id)?
            .filter(|r| !r.retired)
            .ok_or_else(|| ApiError::NotFound(format!("Không có bài {}", body.exercise_id)))?;
        if row.item_id != id {
            return Err(ApiError::BadRequest(
                "bài này không thuộc mẫu đang mở".to_string(),
            ));
        }
        let response = super::exercise_response(&body.answer, row.payload.kind())?;
        let verdict = assessment::grade_exercise(&row, &response).map_err(ApiError::BadRequest)?;
        let tx = c.transaction()?;
        assessment::practice::record(
            &tx,
            id,
            row.id,
            verdict.correct,
            !verdict.on_target,
            &verdict.given,
            body.response_ms,
            now,
        )?;
        // Làm thử không đổi lịch ôn nhưng là bằng chứng năng lực cho Knowledge Radar (nhanxet 3.2).
        // Sai ở mục Radar đã xác nhận thì mục về lịch học.
        let reopened = !verdict.correct && planner::radar::after_error(&tx, id, now, day)?;
        let radar = planner::radar::after_evidence(&tx, id, now, day)?;
        tx.commit()?;
        let contrast_note = match row.contrast_with {
            Some(other) => grammar::contrast_note(c, id, other)?,
            None => None,
        };
        Ok(json!({
            "correct": verdict.correct,
            "expected": verdict.expected,
            "given": verdict.given,
            "hint_vi": row.payload.hint_vi(),
            "feedback_vi": row.payload.feedback_vi(),
            "error_reason_vi": row.payload.error_reason_vi(),
            "contrast_note": contrast_note,
            "practice": assessment::practice::summary(c, id)?,
            "in_review": memory::card_of(c, id, Skill::Usage)?.is_some(),
            "radar_confirmed": radar.is_some(),
            "radar_reopened": reopened,
            "off_target": !verdict.on_target,
        }))
    })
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
        let n = ai::enqueue_grammar(c, id, now, true)?;
        Ok(n + usize::from(ai::enqueue_grammar_lesson(c, id, now, true)?.is_some()))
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
                return Err(ApiError::BadRequest(format!(
                    "kind phải là một trong {}",
                    grammar::MANUAL_LINK_KINDS.join(", ")
                )))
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
        if !grammar::MANUAL_LINK_KINDS.contains(&body.kind.as_str())
            && body.kind != content::LINK_PERSONAL_CONFUSION
        {
            return Err(ApiError::BadRequest(format!(
                "kind phải là một trong {}, personal_confusion",
                grammar::MANUAL_LINK_KINDS.join(", ")
            )));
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
            message: "Lượt này đã được sửa rồi.".to_string(),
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
        OverrideResult::NotRemembered => ApiError::Conflict {
            code: "not_remembered",
            message: "Lượt này chưa được tính là nhớ nên không cần sửa.".to_string(),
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

/// «Em đoán thôi»: câu máy chấm đúng nhưng sếp tự nhận là đoán. Ghi bản sửa «Quên» (lượt gốc giữ
/// nguyên), xếp lại lịch như lượt «Quên» nên thẻ quay lại sớm. Không ghi câu sai (không có câu trả
/// lời sai để phân tích).
async fn guessed_log(
    State(s): State<AppState>,
    Path(log_id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let now = Utc::now();
    with_db(&s, move |c| {
        let tx = c.transaction()?;
        match memory::mark_guessed(&tx, log_id, now)? {
            OverrideResult::Done(outcome) => {
                tx.commit()?;
                Ok(json!({
                    "log_id": log_id,
                    "card_id": outcome.card_id,
                    "due": db::ts(outcome.due),
                    "state": outcome.state,
                    "scheduled_days": outcome.scheduled_days,
                    "rating": "again",
                }))
            }
            r => Err(rejection(r, log_id)),
        }
    })
    .await
    .map(Json)
}

#[derive(Deserialize)]
struct ReportBody {
    exercise_id: i64,
    #[serde(default)]
    reason: String,
}

/// Độ dài tối đa của lý do sếp ghi khi báo bài.
const MAX_REPORT_REASON_CHARS: usize = 300;

/// «Bài này có vấn đề?»: gỡ bài, loại lượt trả lời khỏi đánh giá (dòng gốc giữ, lịch ôn dựng lại từ
/// các lượt hợp lệ), rút câu sai khỏi hồ sơ lỗi; mẫu còn ít bài thì xếp việc soạn lại.
async fn report_log(
    State(s): State<AppState>,
    Path(log_id): Path<i64>,
    Json(body): Json<ReportBody>,
) -> Result<Json<Value>, ApiError> {
    if body.reason.chars().count() > MAX_REPORT_REASON_CHARS {
        return Err(ApiError::BadRequest(format!(
            "lý do dài quá {MAX_REPORT_REASON_CHARS} ký tự"
        )));
    }
    let now = Utc::now();
    let out = with_db(&s, move |c| {
        let tx = c.transaction()?;
        match mistake::report_exercise(&tx, log_id, body.exercise_id, &body.reason, now)? {
            Ok(out) => {
                tx.commit()?;
                Ok(out)
            }
            Err(mistake::ReportRejected::NoLog) => Err(ApiError::NotFound(format!(
                "Không có lượt trả lời {log_id}"
            ))),
            Err(mistake::ReportRejected::NoExercise) => Err(ApiError::NotFound(format!(
                "Không có bài {}",
                body.exercise_id
            ))),
            Err(mistake::ReportRejected::Mismatch) => Err(ApiError::BadRequest(
                "bài này không thuộc mục của lượt trả lời".to_string(),
            )),
        }
    })
    .await?;
    if out.refill_queued {
        s.ai.wake();
    }
    Ok(Json(
        serde_json::to_value(&out).map_err(anyhow::Error::from)?,
    ))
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
