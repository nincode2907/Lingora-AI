//! Soạn trước nội dung tiếng Việt: các mục bộ xếp sắp đề xuất (từ mới hôm nay, mục kế tiếp của lộ
//! trình, chữ Hán và mẫu ngữ pháp được gợi ý) được xếp việc AI ở nền **trước khi** hiện ra, để tới
//! lúc học đã có nghĩa tiếng Việt thay vì chỉ có nghĩa tiếng Anh của dữ liệu gốc.
//!
//! Chỉ xếp việc có sẵn (`word_enrich`, `kanji_enrich`, `grammar_enrich`, và `grammar_gloss` dịch nhanh
//! nghĩa ngắn cho danh sách ngữ pháp), không gọi AI trực tiếp, và
//! không bao giờ ghi đè nội dung: mục đã có `meanings_vi` (từ AI, dữ liệu gốc hay bản sếp sửa tay)
//! thì bỏ qua. Giới hạn:
//!
//! - chỉ xét [`LOOKAHEAD_WORDS`] từ, [`LOOKAHEAD_KANJI`] chữ, [`LOOKAHEAD_GRAMMAR`] mẫu đầu danh sách
//!   đề xuất (người gọi cắt danh sách); không dịch cả từ điển;
//! - việc soạn trước dừng khi hàng đợi đã có [`MAX_OPEN`] việc soạn nội dung đang chờ (codex-server
//!   tắt thì việc nằm chờ, không chất thêm). Mục đang hiện hôm nay ([`enqueue_shown`]) không bị chặn
//!   vì đã tới lượt học;
//! - khoá `(loại, phiên bản khuôn, item:{id})` của `ai_job` chống trùng: gọi lại bao nhiêu lần cũng
//!   chỉ một việc cho mỗi mục, kể cả việc đã xong hay đã dừng ở «lỗi» (sếp bấm «Thử lại» bằng tay).
//!
//! Rẻ để gọi mỗi lần mở màn Hôm nay: hai truy vấn gộp cho cả danh sách, chỉ các mục còn thiếu mới
//! dựng đầu vào.

use std::collections::HashSet;

use anyhow::Result;
use chrono::{DateTime, Utc};
use rusqlite::Connection;

use crate::ai::{self, schema};
use crate::content::{self, KIND_GRAMMAR, KIND_KANJI, KIND_WORD, LANG_JA};
use crate::profile;

/// Số từ đầu danh sách đề xuất được soạn trước.
pub const LOOKAHEAD_WORDS: usize = 24;
/// Số chữ Hán đầu danh sách đề xuất được soạn trước.
pub const LOOKAHEAD_KANJI: usize = 8;
/// Số mẫu ngữ pháp đầu danh sách đề xuất được soạn trước.
pub const LOOKAHEAD_GRAMMAR: usize = 6;
/// Tổng số việc soạn nội dung đang chờ hoặc chạy mà soạn trước không vượt quá.
pub const MAX_OPEN: i64 = 60;
/// Mỗi lần gọi xét tối đa chừng này mục (chặn danh sách quá dài từ người gọi).
const MAX_IDS: usize = LOOKAHEAD_WORDS + LOOKAHEAD_KANJI + LOOKAHEAD_GRAMMAR + 32;

/// Soạn trước các mục sắp đề xuất, theo thứ tự ưu tiên; bị chặn bởi [`MAX_OPEN`]. Trả số việc mới.
pub fn enqueue_lookahead(conn: &Connection, ids: &[i64], now: DateTime<Utc>) -> Result<usize> {
    enqueue_gloss(conn, ids, now);
    let open = ai::open_enrich_jobs(conn)?;
    let room = usize::try_from(MAX_OPEN - open).unwrap_or(0);
    if room == 0 {
        return Ok(0);
    }
    enqueue_missing(conn, ids, now, room)
}

/// Soạn các mục đang hiện hôm nay (đã được chọn học) mà chưa có nghĩa tiếng Việt, không bị chặn bởi
/// [`MAX_OPEN`].
pub fn enqueue_shown(conn: &Connection, ids: &[i64], now: DateTime<Utc>) -> Result<usize> {
    enqueue_gloss(conn, ids, now);
    enqueue_missing(conn, ids, now, usize::MAX)
}

/// Mẫu ngữ pháp sắp đề xuất mà danh sách «Ngữ pháp» còn hiện tiếng Anh (thiếu nghĩa ngắn hay ghi
/// chú trong ngoặc tiếng Việt) được xếp việc dịch nhanh `grammar_gloss` (rẻ, theo lô), để sếp ít khi
/// thấy tiếng Anh. Phần thêm: lỗi chỉ ghi log, không đổi số việc soạn trả về, không bị chặn bởi
/// [`MAX_OPEN`] (có giới hạn riêng, `ai::gloss::MAX_OPEN_JOBS`).
fn enqueue_gloss(conn: &Connection, ids: &[i64], now: DateTime<Utc>) {
    let ids: Vec<i64> = ids.iter().copied().take(MAX_IDS).collect();
    if let Err(e) = ai::gloss::enqueue_ids(conn, &ids, now) {
        tracing::warn!("xếp việc dịch nhanh mẫu ngữ pháp lỗi: {e:#}");
    }
}

/// Số mẫu sắp học được soạn trước bài giảng có cấu trúc mỗi lần gọi.
pub const LESSON_LOOKAHEAD: usize = 3;
/// Số việc soạn bài giảng đang chờ hoặc chạy tối đa (soạn từng ít một, để kiểm chất lượng thật trước khi
/// soạn hàng loạt; nhanxet 12/12 C2).
pub const MAX_OPEN_LESSONS: i64 = 3;

/// C2 (nhanxet 12/12): soạn trước bài giảng có cấu trúc cho mẫu ngữ pháp sắp học (mẫu của bài hôm
/// nay, mẫu kế tiếp của lộ trình), để tới lúc học trang “Kiến thức mới” đã có bài giảng. Chỉ xếp khi
/// mẫu đã có giải thích tiếng Việt (đầu vào của bài giảng đủ, không phải soạn lại sau), chưa có bài
/// giảng (AI hay sếp sửa tay) và chưa có việc nào cho mẫu đó; tối đa [`MAX_OPEN_LESSONS`] việc chờ.
pub fn enqueue_lessons(conn: &Connection, ids: &[i64], now: DateTime<Utc>) -> Result<usize> {
    let open: i64 = conn.query_row(
        "SELECT COUNT(*) FROM ai_job WHERE kind = ?1 AND status IN ('pending', 'running')",
        [schema::KIND_GRAMMAR_LESSON],
        |r| r.get(0),
    )?;
    let mut room = usize::try_from(MAX_OPEN_LESSONS - open).unwrap_or(0);
    let mut n = 0;
    let mut seen = HashSet::new();
    for id in ids.iter().copied().take(MAX_IDS) {
        if !seen.insert(id) {
            continue;
        }
        if room == 0 {
            break;
        }
        if content::item_kind(conn, id)?.as_deref() != Some(KIND_GRAMMAR) {
            continue;
        }
        let fields = content::fields(conn, id)?;
        let explained = fields
            .get(content::FIELD_EXPLANATION_VI)
            .is_some_and(|v| !v.trim().is_empty());
        if !explained || fields.contains_key(content::FIELD_LESSON) {
            continue;
        }
        if ai::job_by_key(conn, schema::KIND_GRAMMAR_LESSON, &ai::item_key(id))?.is_some() {
            continue;
        }
        if ai::enqueue_grammar_lesson(conn, id, now, false)?.is_some() {
            n += 1;
            room -= 1;
        }
        if n >= LESSON_LOOKAHEAD {
            break;
        }
    }
    Ok(n)
}

/// Việc soạn trước chỉ là phần thêm: lỗi ở đây không được làm hỏng màn hình hay lượt chọn bài.
pub fn best_effort(result: Result<usize>) -> usize {
    result.unwrap_or_else(|e| {
        tracing::warn!("soạn trước nội dung tiếng Việt lỗi: {e:#}");
        0
    })
}

/// Danh sách `id` thành chuỗi cho mệnh đề `IN (...)` (số nguyên, không cần tham số).
fn in_list(ids: &[i64]) -> String {
    ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
}

fn enqueue_missing(
    conn: &Connection,
    ids: &[i64],
    now: DateTime<Utc>,
    mut budget: usize,
) -> Result<usize> {
    let mut seen = HashSet::new();
    let ids: Vec<i64> = ids
        .iter()
        .copied()
        .filter(|id| seen.insert(*id))
        .take(MAX_IDS)
        .collect();
    if ids.is_empty() {
        return Ok(0);
    }
    let list = in_list(&ids);
    // Mục đã có nghĩa tiếng Việt (AI, dữ liệu gốc hay sếp sửa tay): bỏ qua.
    let have: HashSet<i64> = {
        let mut stmt = conn.prepare(&format!(
            "SELECT item_id FROM item_field WHERE field = 'meanings_vi' AND item_id IN ({list})"
        ))?;
        let rows = stmt.query_map([], |r| r.get::<_, i64>(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let missing: Vec<i64> = ids.iter().copied().filter(|i| !have.contains(i)).collect();
    if missing.is_empty() {
        return Ok(0);
    }
    let list = in_list(&missing);
    // Loại của từng mục (mục không còn trong dữ liệu gốc thì bỏ).
    let kinds: std::collections::HashMap<i64, String> = {
        let mut stmt = conn.prepare(&format!(
            "SELECT id, kind FROM knowledge_item WHERE id IN ({list}) AND retired_at IS NULL"
        ))?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    // Việc đã có (mọi trạng thái) cho các mục này, đúng phiên bản khuôn hiện hành.
    let queued: HashSet<(String, i64)> = {
        let mut stmt = conn.prepare(&format!(
            "SELECT kind, schema_version, input_key FROM ai_job
             WHERE kind IN ('word_enrich', 'kanji_enrich', 'grammar_enrich')
               AND input_key IN ({})",
            missing
                .iter()
                .map(|i| format!("'{}'", ai::item_key(*i)))
                .collect::<Vec<_>>()
                .join(",")
        ))?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        let mut set = HashSet::new();
        for row in rows {
            let (kind, version, key) = row?;
            if schema::version_of(&kind) != Some(version) {
                continue;
            }
            if let Some(id) = key
                .strip_prefix("item:")
                .and_then(|n| n.parse::<i64>().ok())
            {
                set.insert((kind, id));
            }
        }
        set
    };
    let mut n = 0;
    for id in missing {
        if budget == 0 {
            break;
        }
        let Some(kind) = kinds.get(&id) else { continue };
        let job_kind = match kind.as_str() {
            KIND_WORD => schema::KIND_WORD_ENRICH,
            KIND_KANJI => schema::KIND_KANJI_ENRICH,
            KIND_GRAMMAR => schema::KIND_GRAMMAR_ENRICH,
            _ => continue,
        };
        if queued.contains(&(job_kind.to_string(), id)) {
            continue;
        }
        let queued_id = match kind.as_str() {
            KIND_WORD => ai::enqueue_word(conn, id, now, false)?,
            KIND_KANJI => ai::enqueue_kanji(conn, id, now, false)?,
            _ => ai::enqueue_grammar_enrich(conn, id, now)?,
        };
        if queued_id.is_some() {
            n += 1;
            budget -= 1;
        }
    }
    Ok(n)
}

/// Soạn trước theo bộ xếp hiện tại, dùng khi chưa có lượt chọn nào (ví dụ lúc mở bài dò đầu vào,
/// khi lộ trình chưa chốt): các mục đầu bảng điểm của từng loại; chưa có mục tiêu thì các từ N5
/// thông dụng đầu tiên chưa học (luật cũ). Trả số việc mới.
pub fn for_goal(conn: &Connection, now: DateTime<Utc>) -> Result<usize> {
    let mut ids: Vec<i64> = Vec::new();
    match profile::goal::current_goal(conn)? {
        Some(g) => {
            let ctx = super::score::Context::load(conn, &g)?;
            for (kind, n) in [
                (KIND_WORD, LOOKAHEAD_WORDS),
                (KIND_GRAMMAR, LOOKAHEAD_GRAMMAR),
                (KIND_KANJI, LOOKAHEAD_KANJI),
            ] {
                ids.extend(ctx.candidates(kind).0.iter().take(n).map(|s| s.item.id));
            }
        }
        None => {
            let touched = profile::touched_items(conn)?;
            ids.extend(
                content::word_candidates(conn, LANG_JA, super::START_LEVEL, true)?
                    .into_iter()
                    .filter(|w| !touched.contains(&w.item_id))
                    .take(LOOKAHEAD_WORDS)
                    .map(|w| w.item_id),
            );
        }
    }
    enqueue_lookahead(conn, &ids, now)
}
