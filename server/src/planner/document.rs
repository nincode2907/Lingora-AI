//! Mốc 4: đưa từ và mẫu sếp chọn từ tài liệu vào lịch ôn, và giữ sẵn một bài đọc hiểu.
//!
//! - Chọn từ tài liệu: từ chưa có trong kho được tạo từ JMdict, tạo thẻ «hiểu nghĩa», «đọc được» và
//!   ghi `plan_pick` loại `document`, không tính vào giới hạn từ mới mỗi ngày. Từ đã có trong kho
//!   (kể cả từ JLPT chưa học) chỉ được nối với tài liệu, không đổi lịch ôn hay dữ liệu học. Mẫu ngữ
//!   pháp luôn có sẵn trong kho (danh sách gốc), nên mẫu chưa đụng tới thì được tạo thẻ «dùng trong
//!   câu»; mẫu đã có trạng thái học hay không còn trong dữ liệu gốc chỉ được nối với tài liệu.
//! - Bài đọc: luôn giữ sẵn một bài chưa làm. Nguồn xoay vòng giữa «từ mục đã học» (AI viết đoạn văn
//!   dùng các mục sếp đang học) và «trích tài liệu» (app trích nguyên văn, AI chỉ ra câu hỏi). AI tắt
//!   thì việc nằm chờ; bài đã có vẫn làm được.

use std::collections::HashSet;

use anyhow::Result;
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::Connection;
use serde::Serialize;

use super::{excluded_items, record_pick, top_up_kanji, NEW_WORDS_PER_DAY, WORD_SKILLS};
use crate::ai::{self, schema};
use crate::content::{self, dictionary, document, reading as reading_content};
use crate::memory::{self, Skill};
use crate::{assessment, db, profile};

/// Lần chọn mục từ tài liệu (không tính vào giới hạn từ mới mỗi ngày).
pub const PICK_DOCUMENT: &str = "document";

/// Số mục đã học gửi cho AI viết một bài đọc.
pub const READING_ITEMS: usize = 5;

/// Việc đã làm với một ứng viên sếp chọn.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Accepted {
    pub candidate_id: i64,
    pub item_id: i64,
    /// `created` (vừa tạo từ theo JMdict và đưa vào lịch), `scheduled` (mẫu có sẵn chưa đụng tới,
    /// vừa đưa vào lịch), `linked` (từ đã có trong kho, hoặc mẫu đã có trạng thái học hay không còn
    /// trong dữ liệu gốc: chỉ nối nguồn).
    pub action: &'static str,
    pub new_cards: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct AcceptOutcome {
    pub accepted: Vec<Accepted>,
    pub new_cards: usize,
    pub kanji_cards: usize,
    /// Số việc AI vừa xếp (soạn theo tài liệu và soạn chung).
    pub jobs: usize,
}

/// Nhận các ứng viên sếp chọn trên màn duyệt. Ngoài lỗi cơ sở dữ liệu: `Ok(None)` khi không có tài
/// liệu; `Ok(Some(Err))` khi có ứng viên không thuộc tài liệu hoặc không thêm được (không có trong
/// từ điển, mẫu ngoài danh sách).
pub fn accept_document_candidates(
    conn: &mut Connection,
    document_id: i64,
    candidate_ids: &[i64],
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Option<Result<AcceptOutcome, String>>> {
    let tx = conn.transaction()?;
    let Some(doc) = document::get(&tx, document_id)? else {
        return Ok(None);
    };
    let now_s = db::ts(now);
    let mut rows = Vec::new();
    let mut seen = HashSet::new();
    for id in candidate_ids {
        if !seen.insert(*id) {
            continue;
        }
        let Some(c) = document::candidate(&tx, *id)? else {
            return Ok(Some(Err(format!("không có ứng viên {id}"))));
        };
        if c.document_id != document_id {
            return Ok(Some(Err(format!("ứng viên {id} không thuộc tài liệu này"))));
        }
        if !document::is_addable(&c) {
            return Ok(Some(Err(format!(
                "“{}” không thêm được vào kho",
                c.surface
            ))));
        }
        rows.push(c);
    }
    let hidden = excluded_items(&tx)?;
    let mut out = AcceptOutcome::default();
    let mut done: HashSet<i64> = HashSet::new();
    for c in rows {
        let (item, created) = match document::target_item(&tx, &c)? {
            Some(item) => (item, false),
            None => {
                // Chỉ ứng viên từ mới tới đây (mẫu luôn có id trong kho).
                let (Some(w), Some(r), Some(seq)) = (&c.dict_written, &c.dict_reading, &c.dict_seq)
                else {
                    return Ok(Some(Err(format!(
                        "“{}” không thêm được vào kho",
                        c.surface
                    ))));
                };
                let Some(form) = dictionary::form(&tx, w, r, seq)? else {
                    return Ok(Some(Err(format!(
                        "“{w}” không còn trong bảng tra JMdict (nạp lại dữ liệu gốc?)"
                    ))));
                };
                (document::create_dictionary_word(&tx, &form, &now_s)?, true)
            }
        };
        document::mark_accepted(&tx, c.id, item)?;
        if !done.insert(item) {
            continue;
        }
        document::link_item(&tx, item, document_id, &now_s)?;
        let is_grammar = c.kind == document::CANDIDATE_GRAMMAR;
        // Từ đã có trong kho: chỉ nối nguồn. Mẫu (luôn có sẵn) chưa đụng tới thì vào lịch.
        let untouched = if is_grammar {
            profile::state_of(&tx, item)?.is_none() && !hidden.contains(&item)
        } else {
            created
        };
        let mut new_cards = 0;
        if untouched {
            profile::start_learning(&tx, item, now)?;
            let skills: &[Skill] = if is_grammar {
                &[Skill::Usage]
            } else {
                &WORD_SKILLS
            };
            for skill in skills {
                if memory::create_card_if_missing(&tx, item, *skill, now)? {
                    new_cards += 1;
                }
            }
            if new_cards > 0 {
                let what = if is_grammar { "Mẫu" } else { "Từ" };
                let reason = format!(
                    "{what} sếp chọn từ tài liệu “{}”; không tính vào giới hạn {NEW_WORDS_PER_DAY} từ mới mỗi ngày.",
                    doc.title
                );
                record_pick(&tx, item, &reason, PICK_DOCUMENT, now, today)?;
            }
            if is_grammar {
                out.jobs += ai::enqueue_grammar(&tx, item, now, false)?;
            } else if ai::enqueue_word(&tx, item, now, false)?.is_some() {
                out.jobs += 1;
            }
        }
        if !content::is_retired(&tx, item)?
            && ai::enqueue_doc_item(&tx, item, document_id, now)?.is_some()
        {
            out.jobs += 1;
        }
        out.new_cards += new_cards;
        out.accepted.push(Accepted {
            candidate_id: c.id,
            item_id: item,
            action: if !untouched {
                "linked"
            } else if created {
                "created"
            } else {
                "scheduled"
            },
            new_cards,
        });
    }
    tx.commit()?;
    if out.new_cards > 0 {
        out.kanji_cards = top_up_kanji(conn, now, today)?.len();
    }
    Ok(Some(Ok(out)))
}

// ---------------------------------------------------------------------------------------------
// Bài đọc hiểu

/// Kết quả chuẩn bị bài đọc.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReadingPrep {
    /// Bài chưa làm sẵn có (mới nhất trước).
    pub ready: Option<i64>,
    /// Đang có việc soạn bài chờ AI.
    pub pending: bool,
    /// Không có chất liệu: chưa học mục nào và chưa nhập tài liệu nào đủ dài.
    pub no_material: bool,
}

/// Bài đọc chưa làm lượt nào, cũ nhất trước.
pub fn unattempted_passages(conn: &Connection) -> Result<Vec<i64>> {
    let done = assessment::reading::attempted_passages(conn)?;
    Ok(reading_content::passage_ids(conn)?
        .into_iter()
        .filter(|id| !done.contains(id))
        .collect())
}

/// Giữ sẵn một bài đọc chưa làm: còn bài thì thôi; chưa có thì xếp một việc soạn bài (nếu chưa có
/// việc nào đang chờ). Không gọi AI trực tiếp.
/// Một cách chọn chất liệu cho bài đọc: trả khoá việc AI và đầu vào, hoặc `None` khi hết chất liệu.
type ReadingPick =
    fn(&Connection, &HashSet<String>) -> Result<Option<(String, schema::ReadingInput)>>;

pub fn ensure_reading_ready(conn: &Connection, now: DateTime<Utc>) -> Result<ReadingPrep> {
    let ready = unattempted_passages(conn)?.into_iter().next();
    let pending = ai::open_jobs(conn, schema::KIND_READING_PASSAGE)? > 0;
    if ready.is_some() || pending {
        return Ok(ReadingPrep {
            ready,
            pending,
            no_material: false,
        });
    }
    let keys = ai::job_keys(conn, schema::KIND_READING_PASSAGE)?;
    let prefer_document =
        reading_content::last_source(conn)?.as_deref() == Some(reading_content::SOURCE_LEARNED);
    let order: [ReadingPick; 2] = if prefer_document {
        [next_document_input, next_learned_input]
    } else {
        [next_learned_input, next_document_input]
    };
    for pick in order {
        if let Some((key, input)) = pick(conn, &keys)? {
            ai::enqueue_reading(conn, &key, &input, now)?;
            return Ok(ReadingPrep {
                ready: None,
                pending: true,
                no_material: false,
            });
        }
    }
    Ok(ReadingPrep {
        ready: None,
        pending: false,
        no_material: true,
    })
}

/// Một mục đang học như bài đọc cần (từ hoặc mẫu).
pub(crate) fn reading_item(conn: &Connection, id: i64) -> Result<Option<schema::ReadingItem>> {
    match content::item_kind(conn, id)?.as_deref() {
        Some(content::KIND_WORD) => Ok(content::word_view(conn, id)?.map(|w| {
            let meaning = w
                .display_meanings()
                .iter()
                .take(2)
                .cloned()
                .collect::<Vec<_>>()
                .join("; ");
            schema::ReadingItem {
                id,
                kind: content::KIND_WORD.into(),
                text: w.written.clone(),
                reading: w.reading.clone(),
                meaning,
            }
        })),
        Some(content::KIND_GRAMMAR) => Ok(content::grammar::brief(conn, id)?.map(|g| {
            let meaning = g
                .meanings_vi
                .map(|m| m.value.join("; "))
                .or(g.meaning_en)
                .unwrap_or_default();
            schema::ReadingItem {
                id,
                kind: content::KIND_GRAMMAR.into(),
                text: g.pattern,
                reading: String::new(),
                meaning,
            }
        })),
        _ => Ok(None),
    }
}

/// Đầu vào bài «từ mục đã học»: [`READING_ITEMS`] mục đang học, ưu tiên mục chưa dùng ở bài nào;
/// bộ mục đã từng xếp việc thì trượt sang bộ khác. `None` khi đang học ít hơn
/// [`schema::READING_MIN_ITEMS`] mục.
fn next_learned_input(
    conn: &Connection,
    keys: &HashSet<String>,
) -> Result<Option<(String, schema::ReadingInput)>> {
    let hidden = excluded_items(conn)?;
    let used = reading_content::items_used(conn)?;
    let mut ids: Vec<i64> = profile::learning_items(conn)?
        .into_iter()
        .filter(|id| !hidden.contains(id))
        .collect();
    ids.sort_by_key(|id| (used.contains(id), *id));
    let mut items = Vec::new();
    for id in ids {
        if let Some(it) = reading_item(conn, id)? {
            items.push(it);
        }
    }
    if items.len() < schema::READING_MIN_ITEMS {
        return Ok(None);
    }
    for start in 0..items.len() {
        let window: Vec<schema::ReadingItem> = items
            .iter()
            .cycle()
            .skip(start)
            .take(READING_ITEMS.min(items.len()))
            .cloned()
            .collect();
        let mut sorted: Vec<i64> = window.iter().map(|i| i.id).collect();
        sorted.sort_unstable();
        let key = format!(
            "learned:{}",
            sorted
                .iter()
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
                .join(",")
        );
        if keys.contains(&key) {
            continue;
        }
        let mut level = None;
        for it in &window {
            if let Some(l) = content::jlpt_level_of(conn, it.id)? {
                level = Some(level.map_or(l, |m: i64| m.min(l)));
            }
        }
        return Ok(Some((
            key,
            schema::ReadingInput {
                mode: reading_content::SOURCE_LEARNED.into(),
                level,
                items: window,
                document_id: None,
                excerpt: None,
            },
        )));
    }
    Ok(None)
}

/// Đầu vào bài «trích tài liệu»: đoạn trích nguyên văn đầu tiên chưa từng xếp việc, theo thứ tự
/// tài liệu nhập trước và thứ tự đoạn. `None` khi không còn đoạn trích nào.
fn next_document_input(
    conn: &Connection,
    keys: &HashSet<String>,
) -> Result<Option<(String, schema::ReadingInput)>> {
    for c in document::all_chunks(conn)? {
        for (k, excerpt) in reading_content::document_excerpts(&c.text)
            .into_iter()
            .enumerate()
        {
            let key = format!("doc:{}:chunk:{}:x:{k}", c.document_id, c.id);
            if keys.contains(&key) {
                continue;
            }
            return Ok(Some((
                key,
                schema::ReadingInput {
                    mode: reading_content::SOURCE_DOCUMENT.into(),
                    level: None,
                    items: Vec::new(),
                    document_id: Some(c.document_id),
                    excerpt: Some(excerpt),
                },
            )));
        }
    }
    Ok(None)
}
