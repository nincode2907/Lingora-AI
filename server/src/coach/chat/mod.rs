//! Chat với Coach (đợt 4): sếp hỏi, Coach trả lời bằng số liệu lấy qua bộ công cụ cố định.
//!
//! Luồng một câu hỏi (mỗi câu sếp gửi được gọi AI, ngoại lệ đã duyệt của luật “không gọi AI theo lần
//! bấm”):
//! 1. [`ask`] lưu lượt hỏi (`coach_chat_turn`, trạng thái `pending`) và xếp việc `coach_chat_plan`.
//! 2. AI chọn công cụ và nói lại điều nó hiểu ([`on_plan`]): code chạy công cụ ([`tools::run`], chỉ
//!    đọc), lưu số liệu rồi xếp việc `coach_chat_answer`.
//! 3. AI viết lời đáp bằng mã số liệu ([`on_answer`]): hoặc xin thêm công cụ một lần (tối đa hai vòng),
//!    hoặc lời đáp qua phần kiểm; code điền số, gắn khối hiển thị, căn cứ, phương pháp, đề xuất chờ
//!    duyệt, nhận định, rồi lưu.
//!
//! Không có AI (tắt, lỗi, quá lâu) thì [`code_answer`] soạn lời bằng chính các công cụ đó: các câu gợi
//! ý dựng sẵn ([`SUGGESTIONS`]) luôn có lời đáp bằng số thật, ghi rõ là lời do app soạn.
//!
//! Coach không sửa dữ liệu học: việc duy nhất chat ghi ngoài bảng của mình là một nhận định
//! (`coach_insight`) và một đề xuất chờ duyệt (`coach_proposal`). Đổi nhịp học chỉ là một thẻ đề xuất;
//! sếp bấm áp dụng mới gọi `POST /roadmap/pace`.

pub mod tools;

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};

use crate::ai::chat_schema::{
    AnswerInput, AnswerResult, BlockRef, ItemCtx, MethodIn, Offer, PastTurn, PlanInput, PlanResult,
    ScreenCtx, ToolArgs, ToolCall, CHAT_ANSWER_VERSION,
};
use crate::ai::coach_schema::{fill_facts, PaceFact};
use crate::ai::schema::{KIND_COACH_CHAT_ANSWER, KIND_COACH_CHAT_PLAN};
use crate::coach::{methods, proposal, store, EvidenceItem};
use crate::planner::roadmap::forecast;
use crate::{ai, content, db};
use tools::{Block, Ctx, ToolOut};

/// Độ dài câu hỏi (ký tự).
pub const MAX_QUESTION_CHARS: usize = 400;
/// Số lượt trước gửi kèm để AI hiểu câu hỏi nối tiếp.
pub const HISTORY_TURNS: usize = 3;
/// Lượt chờ quá lâu (AI treo, tiến trình nền dừng) thì code trả lời thay.
pub const STALE_AFTER_SECS: i64 = 8 * 60;
/// Số lượt hiện lại khi mở tấm trò chuyện.
pub const THREAD_LIMIT: i64 = 30;
/// Đề xuất đổi cách học từ chat chạy thử bấy nhiêu ngày.
pub const METHOD_TRIAL_DAYS: i64 = 7;

// ---------------------------------------------------------------------------------------------
// Câu gợi ý dựng sẵn

/// Một câu gợi ý: mã, câu hỏi, có cần mục đang xem không.
pub struct Suggestion {
    pub id: &'static str,
    pub text: &'static str,
    pub needs_item: bool,
}

pub const SUGGESTIONS: [Suggestion; 15] = [
    Suggestion {
        id: "today_done",
        text: "Hôm nay mình đã học được gì?",
        needs_item: false,
    },
    Suggestion {
        id: "why_few_new",
        text: "Tại sao hôm nay học ít mục mới?",
        needs_item: false,
    },
    Suggestion {
        id: "enough_for_goal",
        text: "Nhịp học hiện tại có đủ để đạt mục tiêu không?",
        needs_item: false,
    },
    Suggestion {
        id: "more_minutes",
        text: "Thêm 5 phút mỗi ngày thì được gì?",
        needs_item: false,
    },
    Suggestion {
        id: "exam_minutes",
        text: "Cần học bao nhiêu phút mỗi ngày để kịp ngày thi?",
        needs_item: false,
    },
    Suggestion {
        id: "why_date_moved",
        text: "Vì sao ngày dự kiến thay đổi?",
        needs_item: false,
    },
    Suggestion {
        id: "busy_5min",
        text: "Hôm nay tôi bận, chỉ có 5 phút.",
        needs_item: false,
    },
    Suggestion {
        id: "weak_where",
        text: "Tôi đang yếu ở phần nào?",
        needs_item: false,
    },
    Suggestion {
        id: "progress_week",
        text: "Tuần này tôi tiến bộ thế nào?",
        needs_item: false,
    },
    Suggestion {
        id: "current_unit",
        text: "Unit đang học giúp tôi làm được gì?",
        needs_item: false,
    },
    Suggestion {
        id: "next_milestone",
        text: "Cột mốc kế tiếp của tôi là gì?",
        needs_item: false,
    },
    Suggestion {
        id: "which_method",
        text: "App đang dùng phương pháp học nào cho tôi?",
        needs_item: false,
    },
    Suggestion {
        id: "radar",
        text: "Tôi có tiến bộ nào ngoài lộ trình không?",
        needs_item: false,
    },
    Suggestion {
        id: "explain_item",
        text: "Giải thích mục này giúp tôi.",
        needs_item: true,
    },
    Suggestion {
        id: "related_items",
        text: "Mục này dễ nhầm với gì?",
        needs_item: true,
    },
];

/// Màn mà chat nhận làm ngữ cảnh, kèm tên hiển thị.
pub const SCREENS: [(&str, &str); 10] = [
    ("home", "Hôm nay"),
    ("review", "Ôn tập"),
    ("quick", "Buổi 5 phút"),
    ("roadmap", "Lộ trình"),
    ("progress", "Tiến bộ"),
    ("grammar", "Ngữ pháp"),
    ("kanji", "Chữ Hán"),
    ("lesson", "Bài học"),
    ("documents", "Tài liệu"),
    ("other", "Màn khác"),
];

fn screen_label(screen: &str) -> &'static str {
    SCREENS
        .iter()
        .find(|s| s.0 == screen)
        .map_or("Màn khác", |s| s.1)
}

/// Ba hoặc bốn câu gợi ý cho một màn.
pub fn suggestions_for(screen: &str, has_item: bool) -> Vec<&'static Suggestion> {
    let ids: &[&str] = if has_item {
        &["explain_item", "related_items", "weak_where"]
    } else {
        match screen {
            "home" => &["today_done", "why_few_new", "busy_5min", "weak_where"],
            "roadmap" => &[
                "enough_for_goal",
                "more_minutes",
                "why_date_moved",
                "exam_minutes",
            ],
            "review" | "quick" => &["weak_where", "why_few_new", "which_method"],
            "progress" => &["progress_week", "radar", "weak_where", "which_method"],
            _ => &[
                "weak_where",
                "enough_for_goal",
                "more_minutes",
                "which_method",
            ],
        }
    };
    ids.iter()
        .filter_map(|id| SUGGESTIONS.iter().find(|s| s.id == *id))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Lưu và đọc lượt hỏi đáp

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TurnView {
    pub id: i64,
    pub thread_id: i64,
    pub question: String,
    pub screen: Option<String>,
    /// `pending`, `done`, `failed`.
    pub status: String,
    /// `ai` hoặc `code` (lời do app soạn).
    pub source: Option<String>,
    pub intent: Option<String>,
    pub answer: Option<Value>,
    pub created_at: String,
    pub answered_at: Option<String>,
    /// Thời gian gọi AI của từng bước (mili giây, lần chạy gần nhất của mỗi việc): `plan_ms` và
    /// `answer_ms` theo vòng. Dùng để đo độ trễ thật trước khi tính tối ưu; không có khi code trả lời.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timing: Option<Value>,
    /// Công cụ code đã chạy cho lượt này, theo vòng (`{name, round}`).
    pub tools: Vec<Value>,
}

struct Turn {
    id: i64,
    thread_id: i64,
    question: String,
    screen: Option<String>,
    item_id: Option<i64>,
    suggestion: Option<String>,
    status: String,
    intent: Option<String>,
    tools: Vec<ToolOut>,
    answer: Option<Value>,
    created_at: String,
}

const TURN_COLS: &str =
    "id, thread_id, question, screen, item_id, suggestion, status, topic, intent,
    tools, offers, answer, created_at, source, answered_at";

fn json_col<T: serde::de::DeserializeOwned + Default>(s: Option<String>) -> T {
    s.and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn read_turn(r: &rusqlite::Row<'_>) -> rusqlite::Result<(Turn, Option<String>, Option<String>)> {
    Ok((
        Turn {
            id: r.get(0)?,
            thread_id: r.get(1)?,
            question: r.get(2)?,
            screen: r.get(3)?,
            item_id: r.get(4)?,
            suggestion: r.get(5)?,
            status: r.get(6)?,
            intent: r.get(8)?,
            tools: json_col(r.get(9)?),
            answer: r
                .get::<_, Option<String>>(11)?
                .and_then(|s| serde_json::from_str(&s).ok()),
            created_at: r.get(12)?,
        },
        r.get(13)?,
        r.get(14)?,
    ))
}

fn view(t: Turn, source: Option<String>, answered_at: Option<String>) -> TurnView {
    TurnView {
        id: t.id,
        thread_id: t.thread_id,
        question: t.question,
        screen: t.screen,
        status: t.status,
        source,
        intent: t.intent,
        answer: t.answer,
        created_at: t.created_at,
        answered_at,
        timing: None,
        tools: t
            .tools
            .iter()
            .map(|o| json!({ "name": o.name, "round": o.round }))
            .collect(),
    }
}

fn load_turn(conn: &Connection, id: i64) -> Result<Option<Turn>> {
    Ok(conn
        .query_row(
            &format!("SELECT {TURN_COLS} FROM coach_chat_turn WHERE id = ?1"),
            [id],
            read_turn,
        )
        .optional()?
        .map(|t| t.0))
}

pub fn turn_view(conn: &Connection, id: i64) -> Result<Option<TurnView>> {
    conn.query_row(
        &format!("SELECT {TURN_COLS} FROM coach_chat_turn WHERE id = ?1"),
        [id],
        read_turn,
    )
    .optional()?
    .map(|(t, s, a)| enrich(conn, view(t, s, a)))
    .transpose()
}

/// Trạng thái hiện tại của thẻ đề xuất trong lời đáp, đọc lại mỗi lần xem để tải lại trang vẫn đúng:
/// đề xuất phương pháp theo `coach_proposal` (chờ, đã nhận, đã bỏ, đã hết hạn…); đề xuất nhịp là
/// `applied` khi mục tiêu hiện hành đã đúng số phút đó, còn lại `open`.
fn enrich(conn: &Connection, v: TurnView) -> Result<TurnView> {
    let mut v = with_decision(conn, v)?;
    v.timing = timing(conn, v.id)?;
    Ok(v)
}

fn timing(conn: &Connection, turn_id: i64) -> Result<Option<Value>> {
    let mut stmt = conn.prepare(
        "SELECT input_key, duration_ms, model, reasoning FROM ai_job
         WHERE (input_key = ?1 OR input_key LIKE ?2) AND duration_ms IS NOT NULL ORDER BY input_key",
    )?;
    let rows = stmt
        .query_map(
            params![plan_key(turn_id), format!("{}:%", plan_key(turn_id))],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, Option<String>>(3)?,
                ))
            },
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if rows.is_empty() {
        return Ok(None);
    }
    let mut plan = Value::Null;
    let mut answers = Vec::new();
    for (key, ms, model, reasoning) in rows {
        let step = json!({ "ms": ms, "model": model, "reasoning": reasoning });
        if key == plan_key(turn_id) {
            plan = step;
        } else {
            answers.push(step);
        }
    }
    Ok(Some(json!({ "plan": plan, "answer": answers })))
}

fn with_decision(conn: &Connection, mut v: TurnView) -> Result<TurnView> {
    let Some(p) = v
        .answer
        .as_mut()
        .and_then(|a| a.get_mut("proposal"))
        .and_then(Value::as_object_mut)
    else {
        return Ok(v);
    };
    let status = match p.get("type").and_then(Value::as_str) {
        Some("method") => match p.get("id").and_then(Value::as_i64) {
            Some(id) => proposal::get(conn, id)?.map(|x| x.status),
            None => None,
        },
        Some("pace") => {
            let minutes = p.get("minutes").and_then(Value::as_i64);
            let current = crate::profile::goal::current_goal(conn)?.map(|g| g.minutes_per_day);
            Some(
                if minutes.is_some() && minutes == current {
                    "applied"
                } else {
                    "open"
                }
                .to_string(),
            )
        }
        _ => None,
    };
    if let Some(s) = status {
        p.insert("status".into(), Value::String(s));
    }
    Ok(v)
}

fn latest_thread(conn: &Connection) -> Result<Option<i64>> {
    Ok(
        conn.query_row("SELECT MAX(thread_id) FROM coach_chat_turn", [], |r| {
            r.get::<_, Option<i64>>(0)
        })?,
    )
}

/// Các lượt của một cuộc trò chuyện (mặc định: cuộc gần nhất), cũ trước. Lượt chờ quá lâu được code
/// trả lời thay trước khi đọc.
pub fn thread(
    conn: &Connection,
    thread_id: Option<i64>,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Vec<TurnView>> {
    settle_stale(conn, now, today)?;
    let Some(thread_id) = thread_id.or(latest_thread(conn)?) else {
        return Ok(Vec::new());
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT {TURN_COLS} FROM coach_chat_turn WHERE thread_id = ?1 ORDER BY id DESC LIMIT ?2"
    ))?;
    let mut out = stmt
        .query_map(params![thread_id, THREAD_LIMIT], read_turn)?
        .map(|r| r.map(|(t, s, a)| view(t, s, a)))
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .map(|v| enrich(conn, v))
        .collect::<Result<Vec<_>>>()?;
    out.reverse();
    Ok(out)
}

fn pending_turn(conn: &Connection) -> Result<Option<i64>> {
    Ok(conn
        .query_row(
            "SELECT id FROM coach_chat_turn WHERE status = 'pending' ORDER BY id LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()?)
}

/// Lượt chờ quá [`STALE_AFTER_SECS`]: code trả lời thay để sếp không bị kẹt “một câu đang chờ”.
pub fn settle_stale(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<usize> {
    let cutoff = db::ts(now - Duration::seconds(STALE_AFTER_SECS));
    let mut stmt = conn.prepare(
        "SELECT id FROM coach_chat_turn WHERE status = 'pending' AND created_at < ?1 ORDER BY id",
    )?;
    let ids = stmt
        .query_map([cutoff], |r| r.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for id in &ids {
        answer_by_code(
            conn,
            *id,
            Some("AI chưa trả lời trong thời gian chờ"),
            now,
            today,
        )?;
    }
    Ok(ids.len())
}

// ---------------------------------------------------------------------------------------------
// Nhận câu hỏi

#[derive(Debug, Clone, Default)]
pub struct Ask {
    pub question: String,
    pub screen: Option<String>,
    pub item_id: Option<i64>,
    pub suggestion: Option<String>,
    /// Cuộc trò chuyện đang mở; `None` thì mở cuộc mới.
    pub thread_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AskError {
    Empty,
    TooLong,
    /// Còn một câu đang chờ lời đáp.
    Busy(i64),
}

/// Kết quả nhận câu hỏi: lượt đã lưu và có việc AI vừa xếp hay không (để đánh thức tác vụ nền).
pub struct Asked {
    pub turn: TurnView,
    pub queued: bool,
}

fn screen_ctx(
    conn: &Connection,
    screen: Option<&str>,
    item_id: Option<i64>,
) -> Result<Option<ScreenCtx>> {
    let Some(screen) = screen else {
        return Ok(None);
    };
    let item = match item_id {
        Some(id) => content::item_label(conn, id)?.map(|l| ItemCtx {
            id: l.item_id,
            kind: l.kind,
            text: l.text,
            meaning: l.meaning,
        }),
        None => None,
    };
    Ok(Some(ScreenCtx {
        screen: screen.to_string(),
        label: screen_label(screen).to_string(),
        item,
    }))
}

fn history(conn: &Connection, thread_id: i64, before: i64) -> Result<Vec<PastTurn>> {
    let mut stmt = conn.prepare(
        "SELECT question, intent, answer, offers FROM coach_chat_turn
         WHERE thread_id = ?1 AND id < ?2 AND status = 'done' ORDER BY id DESC LIMIT ?3",
    )?;
    let mut out = stmt
        .query_map(params![thread_id, before, HISTORY_TURNS as i64], |r| {
            let answer: Option<Value> = r
                .get::<_, Option<String>>(2)?
                .and_then(|s| serde_json::from_str(&s).ok());
            Ok(PastTurn {
                question: r.get(0)?,
                intent: r.get(1)?,
                answer: answer
                    .as_ref()
                    .and_then(|a| a.get("text"))
                    .and_then(Value::as_str)
                    .map(|t| t.chars().take(500).collect()),
                offers: json_col(r.get(3)?),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    out.reverse();
    Ok(out)
}

fn last_topic(conn: &Connection, thread_id: i64, before: i64) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT topic FROM coach_chat_turn
             WHERE thread_id = ?1 AND id < ?2 AND topic IS NOT NULL ORDER BY id DESC LIMIT 1",
            params![thread_id, before],
            |r| r.get(0),
        )
        .optional()?)
}

/// Nhận một câu hỏi. AI bật thì xếp việc chọn công cụ; AI tắt thì code trả lời ngay.
pub fn ask(
    conn: &Connection,
    req: &Ask,
    ai_enabled: bool,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Result<Asked, AskError>> {
    let question = req
        .question
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if question.chars().count() < 2 {
        return Ok(Err(AskError::Empty));
    }
    if question.chars().count() > MAX_QUESTION_CHARS {
        return Ok(Err(AskError::TooLong));
    }
    settle_stale(conn, now, today)?;
    if let Some(id) = pending_turn(conn)? {
        return Ok(Err(AskError::Busy(id)));
    }
    let screen = req.screen.as_deref().map(|s| {
        if SCREENS.iter().any(|x| x.0 == s) {
            s
        } else {
            "other"
        }
    });
    let item_id = match req.item_id {
        Some(id) if content::item_exists(conn, id)? => Some(id),
        _ => None,
    };
    let suggestion = req
        .suggestion
        .as_deref()
        // Màn mở từ trước bản này còn gửi mã cũ.
        .map(|s| if s == "plus_one" { "more_minutes" } else { s })
        .filter(|s| SUGGESTIONS.iter().any(|x| x.id == *s));
    let known_thread = match req.thread_id {
        Some(t) => conn
            .query_row(
                "SELECT 1 FROM coach_chat_turn WHERE thread_id = ?1 LIMIT 1",
                [t],
                |_| Ok(()),
            )
            .optional()?
            .map(|()| t),
        None => None,
    };
    let thread_id = match known_thread {
        Some(t) => t,
        None => latest_thread(conn)?.unwrap_or(0) + 1,
    };
    conn.execute(
        "INSERT INTO coach_chat_turn (thread_id, question, screen, item_id, suggestion, status, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 'pending', ?6)",
        params![thread_id, question, screen, item_id, suggestion, db::ts(now)],
    )?;
    let id = conn.last_insert_rowid();
    let queued = if ai_enabled {
        let input = PlanInput {
            turn_id: id,
            question,
            topic: last_topic(conn, thread_id, id)?,
            history: history(conn, thread_id, id)?,
            screen: screen_ctx(conn, screen, item_id)?,
            has_goal: crate::profile::goal::current_goal(conn)?.is_some(),
        };
        ai::enqueue(
            conn,
            KIND_COACH_CHAT_PLAN,
            &plan_key(id),
            &serde_json::to_value(&input)?,
            now,
            false,
        )?;
        true
    } else {
        answer_by_code(conn, id, None, now, today)?;
        false
    };
    let turn = turn_view(conn, id)?.ok_or_else(|| anyhow::anyhow!("mất lượt hỏi vừa lưu"))?;
    Ok(Ok(Asked { turn, queued }))
}

pub fn plan_key(turn_id: i64) -> String {
    format!("chat:{turn_id}")
}

pub fn answer_key(turn_id: i64, round: i64) -> String {
    format!("chat:{turn_id}:{round}")
}

/// Id lượt hỏi từ khoá việc AI (`chat:12` hoặc `chat:12:1`).
pub fn turn_of_key(key: &str) -> Option<i64> {
    key.strip_prefix("chat:")?.split(':').next()?.parse().ok()
}

// ---------------------------------------------------------------------------------------------
// Gộp kết quả công cụ

/// Mọi thứ các công cụ đã trả về cho một lượt, sau khi gộp và đặt mã khối.
#[derive(Debug, Clone, Default)]
struct Merged {
    facts: Vec<PaceFact>,
    notes: Vec<String>,
    blocks: Vec<Block>,
    offers: Vec<Offer>,
    signal: Option<String>,
    current_minutes: Option<i64>,
    /// Phương pháp đã áp dụng với sếp mà công cụ trả về (`get_learning_methods`).
    methods: Vec<MethodIn>,
}

/// Đặt mã `b1`, `b2`… cho các khối chưa có mã (mã không đổi giữa hai vòng công cụ).
fn number_blocks(outs: &mut [ToolOut]) {
    let mut n = outs
        .iter()
        .flat_map(|o| &o.blocks)
        .filter(|b| !b.id.is_empty())
        .count();
    for o in outs {
        for b in &mut o.blocks {
            if b.id.is_empty() {
                n += 1;
                b.id = format!("b{n}");
            }
        }
    }
}

fn merge(outs: &[ToolOut]) -> Merged {
    let mut m = Merged::default();
    for o in outs {
        for f in &o.facts {
            if !m.facts.iter().any(|x| x.key == f.key) {
                m.facts.push(f.clone());
            }
        }
        for n in &o.notes {
            if !m.notes.contains(n) {
                m.notes.push(n.clone());
            }
        }
        m.blocks.extend(o.blocks.iter().cloned());
        for of in &o.offers {
            if !m.offers.iter().any(|x| x.id == of.id) {
                m.offers.push(of.clone());
            }
        }
        if o.signal.is_some() {
            m.signal.clone_from(&o.signal);
        }
        if o.current_minutes.is_some() {
            m.current_minutes = o.current_minutes;
        }
        for x in &o.methods {
            if !m.methods.iter().any(|y| y.id == x.id) {
                m.methods.push(x.clone());
            }
        }
    }
    m
}

/// Phương pháp lời đáp được gắn: chỉ những phương pháp đã áp dụng với sếp (có dấu vết trong dữ liệu
/// học), không phải cả kho.
fn applied_methods(conn: &Connection) -> Result<Vec<MethodIn>> {
    Ok(methods::applied(conn)?
        .into_iter()
        .map(|a| MethodIn {
            id: a.method.id.clone(),
            name: a.method.name.clone(),
            evidence: methods::evidence_label(a.method).to_string(),
            rule: a.method.rules.clone(),
        })
        .collect())
}

fn save_tools(conn: &Connection, turn_id: i64, outs: &[ToolOut], m: &Merged) -> Result<()> {
    conn.execute(
        "UPDATE coach_chat_turn SET tools = ?2, facts = ?3, offers = ?4 WHERE id = ?1",
        params![
            turn_id,
            serde_json::to_string(outs)?,
            serde_json::to_string(&m.facts)?,
            serde_json::to_string(&m.offers)?
        ],
    )?;
    Ok(())
}

fn answer_input(
    conn: &Connection,
    turn: &Turn,
    intent: &str,
    kind: &str,
    round: i64,
    m: &Merged,
) -> Result<AnswerInput> {
    // Phương án các lượt trước vẫn nhắc lại được (“áp dụng phương án đó”).
    let past = history(conn, turn.thread_id, turn.id)?;
    let mut offers = m.offers.clone();
    for o in past.iter().flat_map(|p| &p.offers) {
        if !offers.iter().any(|x| x.id == o.id) {
            offers.push(o.clone());
        }
    }
    let current_minutes = match m.current_minutes {
        Some(c) => Some(c),
        None => crate::profile::goal::current_goal(conn)?.map(|g| g.minutes_per_day),
    };
    Ok(AnswerInput {
        turn_id: turn.id,
        question: turn.question.clone(),
        intent: intent.to_string(),
        kind: kind.to_string(),
        round,
        screen: screen_ctx(conn, turn.screen.as_deref(), turn.item_id)?,
        history: past,
        facts: m.facts.clone(),
        notes: m.notes.clone(),
        blocks: m
            .blocks
            .iter()
            .map(|b| BlockRef {
                id: b.id.clone(),
                kind: b.kind.clone(),
                title: b.title.clone(),
            })
            .collect(),
        offers,
        methods: applied_methods(conn)?,
        can_propose_method: !proposal::has_pending(conn)?,
        signal: m.signal.clone(),
        current_minutes,
    })
}

// ---------------------------------------------------------------------------------------------
// Bước một xong: chạy công cụ, xếp việc viết lời đáp

/// Kết quả `coach_chat_plan` đã kiểm. Lượt không còn chờ (đã được code trả lời thay) thì bỏ qua.
pub fn on_plan(
    conn: &Connection,
    input: &PlanInput,
    plan: &PlanResult,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<()> {
    let Some(turn) = load_turn(conn, input.turn_id)? else {
        return Ok(());
    };
    if turn.status != "pending" {
        return Ok(());
    }
    let mut outs = tools::run(conn, &plan.tools, 1, Ctx { now, today })?;
    number_blocks(&mut outs);
    let m = merge(&outs);
    save_tools(conn, turn.id, &outs, &m)?;
    conn.execute(
        "UPDATE coach_chat_turn SET topic = ?2, intent = ?3 WHERE id = ?1",
        params![turn.id, plan.topic, plan.intent],
    )?;
    let next = answer_input(conn, &turn, &plan.intent, &plan.kind, 1, &m)?;
    ai::enqueue(
        conn,
        KIND_COACH_CHAT_ANSWER,
        &answer_key(turn.id, 1),
        &serde_json::to_value(&next)?,
        now,
        false,
    )?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Bước hai xong: lưu lời đáp

fn evidence_of(facts: &[PaceFact], keys: &[String]) -> Vec<Value> {
    keys.iter()
        .filter_map(|k| facts.iter().find(|f| &f.key == k))
        .map(|f| json!({ "key": f.key, "label": f.label, "value": f.value }))
        .collect()
}

fn method_views(ids: &[String]) -> Vec<Value> {
    ids.iter()
        .filter_map(|id| methods::by_id(id))
        .map(|m| json!({ "id": m.id, "name": m.name, "evidence": methods::evidence_label(m) }))
        .collect()
}

fn pace_card(offer: &Offer, m: &Merged) -> Value {
    let minutes = offer.minutes.unwrap_or(0);
    // Tín hiệu của app không cho tăng mà sếp vẫn muốn thử: thẻ ghi rõ để sếp tự quyết.
    let warning = match (m.signal.as_deref(), m.current_minutes) {
        (Some(s), Some(cur)) if s != "increase" && minutes > cur => m
            .notes
            .iter()
            .find(|n| n.starts_with("Tín hiệu nhịp học của app"))
            .cloned(),
        _ => None,
    };
    json!({
        "type": "pace",
        "minutes": minutes,
        "label": offer.label,
        "current_minutes": m.current_minutes,
        "warning": warning,
    })
}

/// Kết quả `coach_chat_answer` đã kiểm: xin thêm công cụ (vòng 1) hoặc lời đáp cuối.
pub fn on_answer(
    conn: &Connection,
    input: &AnswerInput,
    res: AnswerResult,
    job_id: i64,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<()> {
    let Some(turn) = load_turn(conn, input.turn_id)? else {
        return Ok(());
    };
    if turn.status != "pending" {
        return Ok(());
    }
    let mut outs = turn.tools.clone();
    if !res.more_tools.is_empty() {
        outs.extend(tools::run(conn, &res.more_tools, 2, Ctx { now, today })?);
        number_blocks(&mut outs);
        let m = merge(&outs);
        save_tools(conn, turn.id, &outs, &m)?;
        let next = answer_input(conn, &turn, &input.intent, &input.kind, 2, &m)?;
        ai::enqueue(
            conn,
            KIND_COACH_CHAT_ANSWER,
            &answer_key(turn.id, 2),
            &serde_json::to_value(&next)?,
            now,
            false,
        )?;
        return Ok(());
    }
    let m = merge(&outs);
    let now_s = db::ts(now);
    let fill = |t: &str| fill_facts(t, &input.facts).map_err(|e| anyhow::anyhow!(e));
    let blocks: Vec<&Block> = res
        .blocks
        .iter()
        .filter_map(|id| m.blocks.iter().find(|b| &b.id == id))
        .collect();
    let evidence = evidence_of(&input.facts, &res.evidence_keys);
    let items: Vec<EvidenceItem> = res
        .evidence_keys
        .iter()
        .filter_map(|k| input.facts.iter().find(|f| &f.key == k))
        .map(|f| EvidenceItem {
            label: f.label.clone(),
            value: f.value.clone(),
        })
        .collect();

    let proposal_view = match &res.proposal {
        Some(p) if p.kind == "pace" => input
            .offers
            .iter()
            .find(|o| Some(&o.id) == p.offer.as_ref())
            .map(|o| pace_card(o, &m)),
        Some(p) if p.kind == "method" && !proposal::has_pending(conn)? => {
            let text = p.text.clone().unwrap_or_default();
            let id = proposal::insert(
                conn,
                &proposal::NewProposal {
                    kind: proposal::KIND_METHOD,
                    title: "Thử một cách học mới",
                    rationale: &fill(&res.text)?,
                    evidence: &items,
                    change: &proposal::method_change(&text),
                    duration_days: METHOD_TRIAL_DAYS,
                    week_start: None,
                    job_id: Some(job_id),
                },
                &now_s,
            )?;
            Some(json!({ "type": "method", "id": id, "text": text, "days": METHOD_TRIAL_DAYS }))
        }
        _ => None,
    };

    let mut insight_saved = false;
    if let Some(i) = &res.insight {
        let recent = store::recent_insight_texts(conn, 20)?;
        if !recent.iter().any(|t| t.eq_ignore_ascii_case(&i.text)) {
            let ev: Vec<EvidenceItem> = i
                .evidence_keys
                .iter()
                .filter_map(|k| input.facts.iter().find(|f| &f.key == k))
                .map(|f| EvidenceItem {
                    label: f.label.clone(),
                    value: f.value.clone(),
                })
                .collect();
            store::insert_insight(
                conn,
                &store::NewInsight {
                    kind: &i.kind,
                    text: &i.text,
                    evidence: &ev,
                    evidence_keys: &i.evidence_keys,
                    evidence_ids: &[],
                    event: "chat",
                },
                &store::Provenance {
                    job_id: Some(job_id),
                    prompt_version: Some(CHAT_ANSWER_VERSION),
                    ..store::Provenance::default()
                },
                &now_s,
            )?;
            insight_saved = true;
        }
    }

    // Sếp kể đã học ngoài app: ghi lời kể chưa kiểm chứng (Knowledge Radar ưu tiên thăm dò các mục này).
    let mut external_saved = 0usize;
    if let Some(e) = &res.external {
        for id in &e.item_ids {
            if crate::planner::radar::add_claim(conn, *id, &e.note, now)? {
                external_saved += 1;
            }
        }
    }

    let answer = json!({
        "kind": input.kind,
        "text": fill(&res.text)?,
        "blocks": blocks,
        "evidence": evidence,
        "methods": method_views(&res.methods),
        "next": match &res.next { Some(n) => Some(fill(n)?), None => None },
        "proposal": proposal_view,
        "insight_saved": insight_saved,
        "external_saved": external_saved,
    });
    let (model, reasoning): (Option<String>, Option<String>) = conn
        .query_row(
            "SELECT model, reasoning FROM ai_job WHERE id = ?1",
            [job_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .unwrap_or((None, None));
    conn.execute(
        "UPDATE coach_chat_turn SET status = 'done', source = 'ai', answer = ?2, answered_at = ?3,
             model = ?4, reasoning = ?5, prompt_version = ?6, error = NULL
         WHERE id = ?1",
        params![
            turn.id,
            answer.to_string(),
            now_s,
            model,
            reasoning,
            CHAT_ANSWER_VERSION
        ],
    )?;
    Ok(())
}

/// Việc AI của chat hỏng hẳn (không thử lại nữa): code trả lời thay.
pub fn on_failure(
    conn: &Connection,
    input_key: &str,
    error: &str,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<()> {
    if let Some(id) = turn_of_key(input_key) {
        answer_by_code(conn, id, Some(error), now, today)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Lời đáp do code soạn

fn call(name: &str) -> ToolCall {
    ToolCall {
        name: name.to_string(),
        args: ToolArgs::default(),
    }
}

fn item_call(name: &str, id: i64) -> ToolCall {
    ToolCall {
        name: name.to_string(),
        args: ToolArgs {
            item_id: Some(id),
            ..ToolArgs::default()
        },
    }
}

/// Số nguyên đứng đầu giá trị của một số liệu (“12 phút” → 12).
fn lead_int(facts: &[PaceFact], key: &str) -> Option<i64> {
    facts
        .iter()
        .find(|f| f.key == key)?
        .value
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

/// Ghép lời từ các câu mẫu: câu nào thiếu mã số liệu thì bỏ câu đó.
fn compose(facts: &[PaceFact], sentences: &[&str]) -> (String, Vec<String>) {
    let mut text = Vec::new();
    let mut keys: Vec<String> = Vec::new();
    for s in sentences {
        if let Ok(filled) = fill_facts(s, facts) {
            text.push(filled);
            for k in crate::ai::chat_schema::keys_in(s) {
                if !keys.contains(&k) {
                    keys.push(k);
                }
            }
        }
    }
    (text.join(" "), keys)
}

fn block_ids(m: &Merged, kinds: &[&str], max: usize) -> Vec<String> {
    let mut out = Vec::new();
    for k in kinds {
        if let Some(b) = m
            .blocks
            .iter()
            .find(|b| b.kind == *k && !out.contains(&b.id))
        {
            out.push(b.id.clone());
        }
    }
    out.truncate(max);
    out
}

fn notes_with(m: &Merged, prefix: &str) -> Vec<String> {
    m.notes
        .iter()
        .filter(|n| n.starts_with(prefix))
        .cloned()
        .collect()
}

struct CodeAnswer {
    kind: &'static str,
    text: String,
    keys: Vec<String>,
    blocks: Vec<String>,
    methods: Vec<String>,
    next: Option<String>,
}

fn suggestion_calls(id: &str, item_id: Option<i64>) -> Vec<ToolCall> {
    match (id, item_id) {
        ("why_few_new", _) => vec![call("get_today_plan"), call("get_review_forecast")],
        ("enough_for_goal", _) => vec![
            call("get_goal_requirements"),
            call("estimate_goal_completion"),
            call("simulate_learning_pace"),
        ],
        ("more_minutes" | "exam_minutes", _) => vec![call("simulate_learning_pace")],
        ("why_date_moved", _) => vec![call("get_forecast_history"), call("get_knowledge_radar")],
        ("busy_5min", _) => vec![call("get_today_plan")],
        ("today_done", _) => vec![call("get_today_log"), call("get_today_plan")],
        ("weak_where", _) => vec![call("get_knowledge_gaps"), call("get_error_patterns")],
        ("progress_week", _) => vec![call("get_progress_evidence")],
        ("current_unit", _) => vec![call("get_current_unit")],
        ("next_milestone", _) => vec![call("get_next_milestone")],
        ("which_method", _) => vec![call("get_learning_methods")],
        ("radar", _) => vec![call("get_knowledge_radar")],
        ("explain_item", Some(i)) => vec![item_call("get_item_details", i)],
        ("related_items", Some(i)) => vec![item_call("get_related_items", i)],
        _ => Vec::new(),
    }
}

fn suggestion_answer(id: &str, m: &Merged) -> Option<CodeAnswer> {
    let f = &m.facts;
    let missing = || m.notes.first().cloned().unwrap_or_default();
    let a = match id {
        "why_few_new" => {
            // Thẻ ôn có thật sự ép mục mới xuống không: so phần phút dành cho ôn với số phút đã đặt.
            let review = lead_int(f, "plan_review_minutes").unwrap_or(0);
            let budget = lead_int(f, "plan_minutes").unwrap_or(0);
            let squeezed = budget > 0 && review * 3 >= budget;
            let (text, keys) = if squeezed {
                compose(
                    f,
                    &[
                        "Hôm nay sếp còn {plan_due} đến hạn và {plan_gaps} lỗ hổng cần lấp.",
                        "App xếp thẻ ôn và lỗ hổng đi trước; trong {plan_minutes} đã đặt, phần dành cho thẻ ôn là {plan_review_minutes}, phần còn lại mới dành cho mục mới.",
                        "Vì vậy hôm nay app xếp {plan_new_quota} mới.",
                        "Trong 30 ngày tới, mỗi ngày học cần trung bình {fc_avg} trên ngân sách {fc_budget}; khi lượng thẻ ôn giảm thì mục mới tăng lại.",
                    ],
                )
            } else {
                compose(
                    f,
                    &[
                        "Hôm nay sếp còn {plan_due} đến hạn và {plan_gaps} lỗ hổng cần lấp.",
                        "Thẻ ôn hôm nay chỉ chiếm {plan_review_minutes} trong {plan_minutes} đã đặt, nên mục mới không bị thẻ ôn ép xuống: app xếp {plan_new_quota} mới theo nhịp của mục tiêu.",
                        "Mỗi mục mới hôm nay sẽ quay lại thành lượt ôn những ngày sau; trong 30 ngày tới mỗi ngày học cần trung bình {fc_avg} trên ngân sách {fc_budget}, nên app không xếp mục mới kín hết thời gian.",
                    ],
                )
            };
            CodeAnswer {
                kind: "advice",
                text,
                keys,
                blocks: block_ids(m, &["metrics", "chart"], 2),
                methods: vec!["spaced-repetition".to_string()],
                next: Some(if squeezed {
                    "Ôn hết thẻ đến hạn hôm nay để ngày mai có thêm chỗ cho mục mới.".to_string()
                } else {
                    "Muốn biết học thêm mục mới thì tải ôn đổi thế nào, sếp mở bộ mô phỏng ở Lộ trình.".to_string()
                }),
            }
        }
        "enough_for_goal" => {
            let (text, keys) = compose(
                f,
                &[
                    "Trong phạm vi mục tiêu {goal_label}, sếp còn {goal_left_total} chưa học.",
                    "Với nhịp thật hiện nay, app dự kiến sếp học xong lượt đầu vào {eta_intro} và hoàn thành cả phần củng cố vào {eta_date}.",
                    "Ngày thi sếp đặt là {goal_exam}, còn {goal_exam_days}.",
                ],
            );
            // Kịp hay chưa kịp ngày thi là kết luận của bộ ước tính, không phải của lời văn.
            let fits = notes_with(m, "So với ngày thi").into_iter().next();
            let exam = notes_with(m, "Tính ngược từ ngày thi: ")
                .into_iter()
                .next()
                .map(|l| l.trim_start_matches("Tính ngược từ ngày thi: ").to_string());
            let text = [
                Some(text),
                fits,
                exam,
                Some("Bảng dưới so sánh các phương án số phút; đây là ngày học hết phạm vi kiến thức, không phải lời hứa về kết quả thi.".to_string()),
            ]
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
            let mut blocks = block_ids(m, &["metrics"], 1);
            if let Some(b) = m
                .blocks
                .iter()
                .find(|b| b.title.starts_with("Các phương án"))
            {
                blocks.push(b.id.clone());
            }
            CodeAnswer {
                kind: "compare",
                text,
                keys,
                blocks,
                methods: Vec::new(),
                next: None,
            }
        }
        "more_minutes" => {
            let (text, keys) = compose(
                f,
                &[
                    "Thêm 5 phút mỗi ngày (thành {sim_more5_minutes}) thì sau một năm sếp tiếp cận thêm {sim_more5_items}, đổi lại {sim_more5_hours} học trong năm.",
                    "Phạm vi học xong sớm hơn {sim_more5_earlier}.",
                    "Thêm 15 phút thì được thêm {sim_more15_items} và sớm hơn {sim_more15_earlier}.",
                    "Con số ở đây là lượng tiếp cận, chưa phải lượng đã thuộc.",
                ],
            );
            CodeAnswer {
                kind: "compare",
                text,
                keys,
                blocks: block_ids(m, &["table", "simulator"], 2),
                methods: Vec::new(),
                next: Some("Muốn đổi số phút thì chọn phương án ở màn Lộ trình.".to_string()),
            }
        }
        "exam_minutes" => {
            const LEAD: &str = "Tính ngược từ ngày thi: ";
            let Some(line) = notes_with(m, LEAD).into_iter().next() else {
                let (text, keys) = compose(
                    f,
                    &[
                        "Sếp đang đặt {sim_minutes} mỗi ngày.",
                        "Mục tiêu chưa có ngày thi, hoặc ngày thi đã quá gần, nên em chưa tính ngược được số phút cần.",
                        "Đặt ngày thi ở phần mục tiêu thì em tính được ngay.",
                    ],
                );
                return Some(CodeAnswer {
                    kind: "quick",
                    text,
                    keys,
                    blocks: Vec::new(),
                    methods: Vec::new(),
                    next: None,
                });
            };
            let (rest, mut keys) = compose(
                f,
                &[
                    "Còn {sim_exam_days} tới ngày thi.",
                    "Giữ {sim_minutes} mỗi ngày thì tới hôm đó học thêm được {sim_exam_words}.",
                    "Ngữ pháp được {sim_exam_grammar}.",
                    "Chữ Hán được {sim_exam_kanji}.",
                ],
            );
            for k in ["exam_minutes_needed", "exam_minutes_without_kanji"] {
                if f.iter().any(|x| x.key == k) {
                    keys.push(k.to_string());
                }
            }
            CodeAnswer {
                kind: "compare",
                text: format!(
                    "{} {rest} Học hết phạm vi không đồng nghĩa với đỗ kỳ thi.",
                    line.trim_start_matches(LEAD)
                ),
                keys,
                blocks: block_ids(m, &["table", "simulator"], 2),
                methods: Vec::new(),
                next: None,
            }
        }
        "why_date_moved" => {
            let (text, keys) = compose(
                f,
                &[
                    "Ngày dự kiến hiện nay là {hist_now}, gồm cả phần củng cố.",
                    "Ở ảnh chụp liền trước, ngày {hist_prev_day}, là {hist_prev}.",
                    "So với lần so được gần nhất thì {hist_shift}.",
                    "Cùng lúc đó, phần còn phải học từ {hist_left_before} thành {hist_left_after}, tỉ lệ nhớ từ {hist_recall_before} thành {hist_recall_after}.",
                    "Trong 30 ngày qua Radar đã xác nhận {hist_radar} sếp biết từ trước nên bỏ khỏi phần phải học.",
                ],
            );
            if keys.is_empty() {
                return None;
            }
            let extra = notes_with(m, "Giữa hai ảnh chụp này").into_iter().next();
            CodeAnswer {
                kind: "compare",
                text: [Some(text), extra]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" "),
                keys,
                blocks: block_ids(m, &["table"], 1),
                methods: Vec::new(),
                next: None,
            }
        }
        "today_done" => {
            if !f
                .iter()
                .any(|x| x.key == "log_new" || x.key == "log_reading")
            {
                return Some(CodeAnswer {
                    kind: "quick",
                    text: "Hôm nay sếp chưa học lượt nào. Mở buổi 5 phút là bắt đầu được ngay."
                        .to_string(),
                    keys: vec!["log_minutes".to_string()],
                    blocks: Vec::new(),
                    methods: Vec::new(),
                    next: Some("Mở buổi 5 phút.".to_string()),
                });
            }
            let left = ["plan_due", "plan_gaps"]
                .iter()
                .any(|k| lead_int(f, k).unwrap_or(0) > 0);
            let (text, keys) = compose(
                f,
                &[
                    "Hôm nay sếp đã học {log_minutes}: {log_new} mới, ôn {log_reviewed}.",
                    "Sếp đã luyện {log_gaps} lấp lỗ hổng.",
                    "Câu có chấm đúng {log_correct}.",
                    "Sếp cũng đã làm {log_reading}.",
                    if left {
                        "Phần bắt buộc còn {plan_due} đến hạn và {plan_gaps} lỗ hổng."
                    } else {
                        "Phần ôn bắt buộc hôm nay đã xong."
                    },
                ],
            );
            CodeAnswer {
                kind: "quick",
                text,
                keys,
                blocks: block_ids(m, &["items"], 1),
                methods: Vec::new(),
                next: Some(if left {
                    "Ôn nốt thẻ còn đến hạn để xong phần bắt buộc.".to_string()
                } else {
                    "Còn thời gian thì làm một bài đọc ngắn, chưa cần thêm từ mới.".to_string()
                }),
            }
        }
        "busy_5min" => {
            let (text, keys) = compose(
                f,
                &[
                    "Hôm nay bận thì một buổi 5 phút là đủ giữ nhịp, sếp không cần học bù.",
                    "Sếp còn {plan_due} đến hạn và {plan_gaps} lỗ hổng; buổi ngắn lấy các thẻ đó trước, mục mới để ngày mai.",
                    "Thẻ chưa kịp ôn không mất: lịch ôn tự dời sang lần học tới.",
                ],
            );
            CodeAnswer {
                kind: "advice",
                text,
                keys,
                blocks: Vec::new(),
                methods: vec!["five-minute-rule".to_string()],
                next: Some("Mở buổi 5 phút và làm hết một gói.".to_string()),
            }
        }
        "weak_where" => {
            let (mut text, mut keys) = compose(
                f,
                &[
                    "Trong hai tuần gần đây app ghi nhận {gaps_weak} yếu, trong đó {gaps_repeat} gặp khó ở nhiều ngày học.",
                    "Từ bài dò đầu vào còn {gaps_placement} lỗ hổng phải lấp.",
                ],
            );
            // Nhóm lỗi: chỉ nêu khi đủ lỗi đã phân tích; chưa đủ thì nói rõ còn thiếu.
            let total: i64 = f
                .iter()
                .find(|x| x.key == "err_total")
                .and_then(|x| x.value.split_whitespace().next()?.parse().ok())
                .unwrap_or(0);
            let top = f
                .iter()
                .filter(|x| x.key.starts_with("err_") && x.key != "err_total")
                .max_by_key(|x| {
                    x.value
                        .split_whitespace()
                        .next()
                        .and_then(|n| n.parse::<i64>().ok())
                        .unwrap_or(0)
                });
            match top {
                Some(t) if total >= 5 => {
                    text.push_str(&format!(
                        " Về nguyên nhân, nhiều nhất là {}: {}.",
                        t.label.to_lowercase(),
                        t.value
                    ));
                    keys.push(t.key.clone());
                }
                _ => text.push_str(&format!(
                    " Về nhóm lỗi, mới có {total} lỗi được phân tích nên em chưa kết luận điểm yếu theo nhóm; cần ít nhất 5 lỗi."
                )),
            }
            CodeAnswer {
                kind: "advice",
                text,
                keys,
                blocks: block_ids(m, &["items", "table"], 2),
                methods: Vec::new(),
                next: None,
            }
        }
        "progress_week" => {
            let (text, keys) = compose(
                f,
                &[
                    "Hiện sếp có {prog_solid_now} ở mức ghi nhớ ổn định, sau tổng cộng {prog_total_minutes} học.",
                    "Bảng dưới là số ngày học, mục mới và mục thành ổn định theo từng giai đoạn.",
                ],
            );
            CodeAnswer {
                kind: "quick",
                text,
                keys,
                blocks: block_ids(m, &["table"], 1),
                methods: vec!["progress-tracking".to_string()],
                next: None,
            }
        }
        "current_unit" => {
            let can_do = notes_with(m, "Unit đang học").into_iter().next();
            let why = notes_with(m, "Lý do Coach nhóm").into_iter().next();
            let (stats, keys) = compose(
                f,
                &["Trong Unit này sếp đã học {unit_learned} trên {unit_total}, {unit_solid} đã vững và {unit_applied} đã dùng được trong câu."],
            );
            let text = match can_do {
                Some(c) => [Some(c), why, Some(stats)]
                    .into_iter()
                    .flatten()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" "),
                None => missing(),
            };
            let unit_methods = if keys.is_empty() {
                Vec::new()
            } else {
                vec!["goal-chunking".to_string()]
            };
            CodeAnswer {
                kind: "quick",
                text,
                keys,
                blocks: block_ids(m, &["metrics", "items"], 2),
                methods: unit_methods,
                next: None,
            }
        }
        "radar" => {
            let mut sentences = vec![
                "Trong hai tuần qua em hỏi thử {radar_explored} về phần mình chưa học cùng nhau, sếp đúng {radar_explored_correct}.",
                "Em đã xác nhận {radar_confirmed} sếp biết từ trước, mỗi mục đúng nhiều lần cách nhau ít nhất 8 giờ và có câu thăm dò ngoài bài học.",
                "Còn {radar_pending} đã đúng nhưng em cần hỏi thêm, và {radar_claims} sếp kể đã học mà em chưa kiểm chứng.",
            ];
            if f.iter().any(|x| x.key == "radar_reopened") {
                sentences
                    .push("Có {radar_reopened} sai lại sau khi xác nhận, em đã đưa về lịch học.");
            }
            if f.iter().any(|x| x.key == "radar_days_saved") {
                sentences.push(
                    "Bộ tính lộ trình cho ngày dự kiến đạt mục tiêu sớm hơn {radar_days_saved}, nay là {radar_eta_after}.",
                );
            }
            let (mut text, keys) = compose(f, &sentences);
            if let Some(n) = notes_with(m, "Tín hiệu:").into_iter().next() {
                text.push(' ');
                text.push_str(n.trim_start_matches("Tín hiệu: "));
            }
            CodeAnswer {
                kind: "quick",
                text: if keys.is_empty() { missing() } else { text },
                keys,
                blocks: block_ids(m, &["items"], 1),
                methods: Vec::new(),
                next: Some(
                    "Sếp học thêm ở đâu thì kể với em, em sẽ ưu tiên hỏi thử phần đó.".to_string(),
                ),
            }
        }
        "next_milestone" => {
            let (text, keys) = compose(
                f,
                &["Cột mốc kế tiếp của sếp là {ms_title}, dự kiến tới vào {ms_due} (còn {ms_days}). Để tới đó sếp còn {ms_left}."],
            );
            CodeAnswer {
                kind: "quick",
                text: if text.is_empty() { missing() } else { text },
                keys,
                blocks: block_ids(m, &["metrics"], 1),
                methods: vec!["goal-chunking".to_string()],
                next: None,
            }
        }
        "which_method" => {
            // Chỉ kể phương pháp đã áp dụng với sếp (do công cụ lọc theo dấu vết trong dữ liệu học).
            let ids: Vec<String> = m.methods.iter().map(|x| x.id.clone()).collect();
            let text = if ids.is_empty() {
                "Sếp chưa có lượt học nào nên app chưa áp dụng phương pháp nào với sếp. Khi sếp bắt đầu ôn, các phương pháp đang dùng sẽ hiện ở đây kèm mức bằng chứng.".to_string()
            } else {
                let unused = methods::all().len().saturating_sub(ids.len());
                let rest = if unused > 0 {
                    format!(" Còn {unused} phương pháp khác có trong app nhưng sếp chưa gặp; xem đủ ở màn Khoa học.")
                } else {
                    String::new()
                };
                format!(
                    "Với sếp, app đã áp dụng {} phương pháp học dưới đây; mỗi phương pháp ghi rõ mức bằng chứng, bấm vào để xem nguồn nghiên cứu và giới hạn.{rest} Các nghiên cứu nói về nguyên tắc học nói chung, chưa có nghiên cứu nào kiểm chứng riêng Lingora.",
                    ids.len()
                )
            };
            CodeAnswer {
                kind: "quick",
                text,
                keys: f.iter().map(|x| x.key.clone()).take(2).collect(),
                blocks: Vec::new(),
                methods: ids,
                next: None,
            }
        }
        "explain_item" | "related_items" => {
            // Lời là chính các dòng đã lưu trong kho (bỏ mã số trong ngoặc vuông ở đầu dòng).
            let lines: Vec<String> = m
                .notes
                .iter()
                .take(7)
                .map(|n| match (n.find('['), n.find("] ")) {
                    (Some(0), Some(close)) => n[close + 2..].to_string(),
                    _ => n.clone(),
                })
                .collect();
            CodeAnswer {
                kind: "teach",
                text: lines.join("\n"),
                keys: f.iter().map(|x| x.key.clone()).take(2).collect(),
                blocks: block_ids(m, &["items"], 1),
                methods: Vec::new(),
                next: None,
            }
        }
        _ => return None,
    };
    Some(a)
}

/// Soạn lời đáp bằng code cho một lượt còn chờ rồi lưu. `error`: vì sao AI không trả lời (nếu có).
pub fn answer_by_code(
    conn: &Connection,
    turn_id: i64,
    error: Option<&str>,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<()> {
    let Some(turn) = load_turn(conn, turn_id)? else {
        return Ok(());
    };
    if turn.status != "pending" {
        return Ok(());
    }
    let ctx = Ctx { now, today };
    let mut outs = turn.tools.clone();
    let suggested = turn.suggestion.as_deref().and_then(|s| {
        let calls = suggestion_calls(s, turn.item_id);
        (!calls.is_empty()).then_some((s, calls))
    });
    let answer = match suggested {
        Some((id, calls)) => {
            outs = tools::run(conn, &calls, 1, ctx)?;
            number_blocks(&mut outs);
            let m = merge(&outs);
            suggestion_answer(id, &m)
                .filter(|a| !a.text.trim().is_empty())
                .map(|a| (a, m))
        }
        None => None,
    };
    let (a, m) = match answer {
        Some(x) => x,
        None => {
            let m = merge(&outs);
            let a = if m.facts.is_empty() && m.blocks.is_empty() {
                CodeAnswer {
                    kind: "quick",
                    text: "Em chưa kết nối được AI nên chưa phân tích được câu hỏi tự do này. Các câu gợi ý bên dưới em trả lời được ngay bằng số liệu của app.".to_string(),
                    keys: Vec::new(),
                    blocks: Vec::new(),
                    methods: Vec::new(),
                    next: None,
                }
            } else {
                // AI đã chọn công cụ nhưng chưa viết được lời: đưa nguyên số liệu app tính.
                CodeAnswer {
                    kind: "quick",
                    text: "Em chưa viết được lời phân tích cho câu này. Đây là số liệu app tính được cho câu hỏi của sếp.".to_string(),
                    keys: m.facts.iter().map(|x| x.key.clone()).take(6).collect(),
                    blocks: m.blocks.iter().map(|b| b.id.clone()).take(3).collect(),
                    methods: Vec::new(),
                    next: None,
                }
            };
            (a, m)
        }
    };
    let blocks: Vec<&Block> = a
        .blocks
        .iter()
        .filter_map(|id| m.blocks.iter().find(|b| &b.id == id))
        .collect();
    let mut keys = a.keys.clone();
    keys.truncate(crate::ai::chat_schema::MAX_EVIDENCE);
    let answer = json!({
        "kind": a.kind,
        "text": a.text,
        "blocks": blocks,
        "evidence": evidence_of(&m.facts, &keys),
        "methods": method_views(&a.methods),
        "next": a.next,
        "proposal": Value::Null,
        "insight_saved": false,
    });
    save_tools(conn, turn.id, &outs, &m)?;
    conn.execute(
        "UPDATE coach_chat_turn SET status = 'done', source = 'code', answer = ?2, answered_at = ?3,
             error = ?4
         WHERE id = ?1",
        params![turn.id, answer.to_string(), db::ts(now), error],
    )?;
    Ok(())
}

/// Số phút mỗi ngày hiện tại (để câu gợi ý và thẻ đề xuất hiển thị), `None` khi chưa có mục tiêu.
pub fn current_minutes(conn: &Connection, now: DateTime<Utc>) -> Result<Option<i64>> {
    Ok(forecast::Basis::load(conn, now)?.map(|b| b.goal.minutes_per_day))
}
