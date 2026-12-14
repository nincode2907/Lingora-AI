//! C4 · Luyện có hướng dẫn (Unit Teaching Plan; sếp chốt ngày 12/12/2026, câu 4). Không gọi AI.
//!
//! Sau trang giới thiệu mục mới, buổi học chạy các bước `guided` của kế hoạch dạy (bản đã chốt của
//! ngày). Mỗi bước được code dựng thành một bài thuộc bộ dạng cố định, từ chính dữ liệu của kế hoạch:
//!
//! - có câu ví dụ (anchor): khoét mục trong câu, thành câu điền chỗ trống hay chọn đáp án (phương án
//!   nhiễu là mục khác cùng loại, bỏ phương án cũng đúng như へ ↔ に với động từ di chuyển);
//! - `kana_input`: gõ cách đọc của từ (chữa điểm yếu quên cách đọc);
//! - `matching`: ghép mục với nghĩa;
//! - không có câu mà là từ: chọn nghĩa.
//!
//! Bước không dựng được (chia thể hay sắp xếp mà không có câu ví dụ) thì bỏ qua: buổi học không bị chặn.
//! Trong lúc làm, điểm giảng và nghĩa của câu ví dụ hiện sẵn (có hướng dẫn). Kết quả chỉ ghi vào
//! `guided_practice` kèm phiên bản kế hoạch: tính thời gian học, không tính là bằng chứng tự nhớ, không
//! ghi `review_log`, không đổi lịch FSRS. Câu hỏi thường của thẻ mới sau đó là bước kiểm độc lập.

use std::collections::HashSet;

use anyhow::Result;
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use super::classroom::DayPlans;
use super::unit_plan;
use crate::ai::knowledge_check;
use crate::ai::unit_plan_schema::{self as ups, Anchor, Step, UnitPlan};
use crate::assessment::{self, Response};
use crate::content::exercise::{
    self, ChoicePayload, ClozePayload, ExerciseRow, MatchPair, MatchingPayload, Payload,
    PublicExercise, BLANK, CHOICE_DISTRACTORS, MAX_PAIRS, MIN_PAIRS,
};
use crate::content::{self, KIND_GRAMMAR, KIND_WORD};
use crate::db;
use crate::memory::MAX_COUNTED_MS;

/// Số bài có hướng dẫn tối đa gửi kèm một lần tải hàng đợi.
pub const MAX_GUIDED: usize = 3;
/// Thời gian dự kiến của một bài có hướng dẫn khi chưa đủ số đo (giả định ban đầu, như C1).
pub const DEFAULT_GUIDED_MS: i64 = 20_000;
/// Số lần làm tối thiểu trước khi dùng trung vị thật thay giả định.
pub const GUIDED_MIN_SAMPLES: usize = 5;

/// Chữ của một mục, đủ để dựng bài.
#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    pub id: i64,
    pub kind: String,
    pub text: String,
    pub reading: Option<String>,
    pub meaning: Option<String>,
    /// Từ là động từ (theo nghĩa JMdict “to …”): phương án nhiễu phải cùng loại với đáp án, để không
    /// loại trừ được ngay mà không cần hiểu bài (東, 方 cho chỗ trống cần động từ).
    pub verb: bool,
    /// Mục sếp từng nhầm với mục này (liên kết `personal_confusion`, từ câu sai thật): phương án nhiễu
    /// giá trị nhất (nhanxet 14/12/2026, mục 7).
    pub confused_with: Vec<i64>,
    /// Mục dễ nhầm với mục này theo kho (liên kết `confusable`).
    pub confusable_with: Vec<i64>,
}

fn short_meaning(m: &str) -> String {
    let first = m.split([';', '；']).next().unwrap_or(m).trim();
    first.chars().take(40).collect()
}

/// Mục đích để khoét trong câu ví dụ: ưu tiên mục câu dạy đúng chức năng (`focus`), rồi mẫu ngữ pháp.
fn target<'a>(step: &Step, anchor: &Anchor, labels: &'a [Label]) -> Option<(&'a Label, String)> {
    let mut cands: Vec<&Label> = labels
        .iter()
        .filter(|l| step.item_ids.contains(&l.id) && anchor.uses.contains(&l.id))
        .collect();
    // Mục câu dạy đúng chức năng trước; rồi mẫu ngữ pháp, từ, cuối cùng chữ Hán (khoét chữ 掛 trong
    // 掛ける khó gõ và ít giá trị hơn khoét cả từ).
    let rank = |k: &str| match k {
        KIND_GRAMMAR => 0,
        KIND_WORD => 1,
        _ => 2,
    };
    cands.sort_by_key(|l| (!anchor.focus.contains(&l.id), rank(&l.kind)));
    cands.into_iter().find_map(|l| {
        ups::matched_form(&l.kind, &l.text, l.reading.as_deref(), &anchor.ja).map(|f| (l, f))
    })
}

fn hint() -> String {
    "Dựa vào điểm giảng và nghĩa của câu ở trên.".into()
}

/// Dựng bài cho một bước `guided`. `labels`: chữ của mục trong bước và các mục khác của Unit (để làm
/// phương án nhiễu). `None` khi bước không dựng được bằng dữ liệu đang có.
pub fn build(step: &Step, anchor: Option<&Anchor>, labels: &[Label]) -> Option<Payload> {
    let in_step = |l: &&Label| step.item_ids.contains(&l.id);
    let payload = match (step.form.as_str(), anchor) {
        ("kana_input", _) => {
            let w = labels.iter().filter(in_step).find(|l| {
                l.kind == KIND_WORD && l.reading.as_deref().is_some_and(|r| r != l.text)
            })?;
            Payload::Cloze(ClozePayload {
                assessment_intent: None,
                stem: format!("{}（{BLANK}）", w.text),
                hint_vi: format!("Gõ cách đọc của {} bằng kana.", w.text),
                feedback_vi: w
                    .meaning
                    .as_deref()
                    .map(|m| {
                        format!(
                            "{} đọc là {}: {}.",
                            w.text,
                            w.reading.clone().unwrap_or_default(),
                            short_meaning(m)
                        )
                    })
                    .unwrap_or_default(),
                answers: vec![w.reading.clone()?],
                readings: Vec::new(),
            })
        }
        ("matching", _) => {
            let mut pairs: Vec<MatchPair> = Vec::new();
            for l in labels.iter().filter(in_step) {
                let Some(m) = l.meaning.as_deref().map(short_meaning) else {
                    continue;
                };
                if m.is_empty() || pairs.iter().any(|p| p.right == m || p.left == l.text) {
                    continue;
                }
                pairs.push(MatchPair {
                    left: l.text.clone(),
                    right: m,
                });
                if pairs.len() == MAX_PAIRS {
                    break;
                }
            }
            if pairs.len() < MIN_PAIRS {
                return None;
            }
            Payload::Matching(MatchingPayload {
                hint_vi: "Ghép mỗi mục với nghĩa của nó.".into(),
                feedback_vi: String::new(),
                pairs,
            })
        }
        (form, Some(a)) => {
            let (t, form_text) = target(step, a, labels)?;
            let stem = a.ja.replacen(&form_text, BLANK, 1);
            let feedback_vi = format!("{} · {}", a.ja, a.vi);
            // Gốc động từ (見せ) thì phương án nhiễu cũng là gốc.
            let stem_like = t.kind == KIND_WORD
                && form_text != t.text
                && t.reading.as_deref() != Some(form_text.as_str());
            let mut distractors: Vec<String> = Vec::new();
            // Phương án nhiễu cùng loại (mẫu với mẫu, từ với từ, động từ với động từ), ưu tiên mục kiểm
            // được đúng sự khác biệt vừa giảng: mục khác của chính bước, rồi mục chung chữ Hán với đáp
            // án (出る · 出す · 出かける), rồi mục khác của kế hoạch (nhanxet 14/12/2026, mục 5).
            let shares_kanji = |l: &Label| {
                l.text
                    .chars()
                    .any(|c| content::is_kanji(c) && t.text.contains(c))
            };
            let mut pool: Vec<&Label> = labels
                .iter()
                .filter(|l| l.id != t.id && l.kind == t.kind)
                .filter(|l| t.kind != KIND_WORD || l.verb == t.verb)
                .collect();
            // Thứ tự ưu tiên: lỗi nhầm thật của sếp, mục của bước, mục dễ nhầm theo kho, chung chữ Hán,
            // rồi cùng loại (nhanxet 14/12/2026, mục 7).
            pool.sort_by_key(|l| {
                (
                    !(t.confused_with.contains(&l.id) || l.confused_with.contains(&t.id)),
                    !step.item_ids.contains(&l.id),
                    !(t.confusable_with.contains(&l.id) || l.confusable_with.contains(&t.id)),
                    !shares_kanji(l),
                )
            });
            for l in pool {
                let Some(f) = ups::parallel_form(&l.kind, &l.text, stem_like) else {
                    continue;
                };
                if f == form_text || f.is_empty() || distractors.contains(&f) {
                    continue;
                }
                // Phương án cũng đúng trong câu (へ ↔ に với động từ di chuyển) thì không dùng.
                if knowledge_check::ambiguous_choice(&stem, &form_text, std::slice::from_ref(&f))
                    .is_some()
                {
                    continue;
                }
                distractors.push(f);
                if distractors.len() == CHOICE_DISTRACTORS {
                    break;
                }
            }
            if form == "choice" && distractors.len() == CHOICE_DISTRACTORS {
                // Bước có nhiều mục là bài phân biệt: nói rõ mục tiêu (theo thứ tự của bước, không lộ
                // đáp án).
                let contrast: Vec<String> = step
                    .item_ids
                    .iter()
                    .filter_map(|id| labels.iter().find(|l| l.id == *id && l.kind == t.kind))
                    .filter_map(|l| ups::parallel_form(&l.kind, &l.text, stem_like))
                    .filter(|f| *f == form_text || distractors.contains(f))
                    .collect();
                let hint_vi = if contrast.len() >= 2 {
                    format!(
                        "Bài phân biệt {}. Dựa vào điểm giảng và nghĩa của câu ở trên.",
                        contrast.join(" · ")
                    )
                } else {
                    hint()
                };
                Payload::Choice(ChoicePayload {
                    assessment_intent: None,
                    stem,
                    hint_vi,
                    feedback_vi,
                    correct: form_text,
                    distractors,
                })
            } else {
                let reading_form = if t.kind == KIND_WORD && !stem_like {
                    t.reading.clone().filter(|r| *r != form_text)
                } else {
                    None
                };
                Payload::Cloze(ClozePayload {
                    assessment_intent: None,
                    stem,
                    hint_vi: hint(),
                    feedback_vi,
                    answers: vec![form_text],
                    readings: reading_form.into_iter().collect(),
                })
            }
        }
        ("choice" | "cloze", None) => {
            // Không có câu: chọn nghĩa của từ.
            let w = labels
                .iter()
                .filter(in_step)
                .find(|l| l.kind == KIND_WORD && l.meaning.is_some())?;
            let correct = short_meaning(w.meaning.as_deref()?);
            let mut distractors: Vec<String> = Vec::new();
            for l in labels.iter().filter(|l| l.id != w.id) {
                let Some(m) = l.meaning.as_deref().map(short_meaning) else {
                    continue;
                };
                if !m.is_empty() && m != correct && !distractors.contains(&m) {
                    distractors.push(m);
                }
                if distractors.len() == CHOICE_DISTRACTORS {
                    break;
                }
            }
            if distractors.len() < CHOICE_DISTRACTORS {
                return None;
            }
            Payload::Choice(ChoicePayload {
                assessment_intent: None,
                stem: w.text.clone(),
                hint_vi: "Chọn nghĩa đúng.".into(),
                feedback_vi: String::new(),
                correct,
                distractors,
            })
        }
        _ => return None,
    };
    exercise::validate_payload(&payload).ok()?;
    // Content Quality Gate: bài dựng từ câu của kế hoạch dạy cũng không được có hai đáp án cùng đúng.
    if crate::ai::knowledge_check::ambiguous_exercise(&payload).is_some() {
        return None;
    }
    Some(payload)
}

/// Mục bài dựng từ bước thật sự kiểm (để ghi `guided_practice`): bài khoét câu chỉ kiểm mục bị khoét,
/// không phải mọi mục của bước (bài 出る trong câu うちを出る không là bằng chứng về 出かける).
pub fn tested_items(step: &Step, anchor: Option<&Anchor>, labels: &[Label]) -> Vec<i64> {
    match (step.form.as_str(), anchor) {
        ("kana_input" | "matching", _) | (_, None) => step.item_ids.clone(),
        (_, Some(a)) => target(step, a, labels)
            .map(|(t, _)| vec![t.id])
            .unwrap_or_else(|| step.item_ids.clone()),
    }
}

/// Phần hướng dẫn hiện sẵn khi luyện: điểm giảng có mục của bước (ưu tiên điểm dùng cùng câu ví dụ)
/// và câu ví dụ. Bài khoét chính câu ví dụ thì chỉ hiện nghĩa của câu (hiện cả câu là lộ đáp án); câu
/// đầy đủ hiện trong phản hồi sau khi trả lời.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Help {
    pub title: Option<String>,
    pub text: Option<String>,
    pub anchor_ja: Option<String>,
    pub anchor_vi: Option<String>,
}

/// Bài của bước được dựng bằng cách khoét câu ví dụ (xem nhánh câu trong [`build`]).
fn blanks_anchor(step: &Step) -> bool {
    step.anchor.is_some() && !matches!(step.form.as_str(), "kana_input" | "matching")
}

fn help_of(plan: &UnitPlan, step: &Step) -> Help {
    let point = plan
        .teaching_points
        .iter()
        .filter(|p| p.item_ids.iter().any(|id| step.item_ids.contains(id)))
        .max_by_key(|p| {
            (
                p.anchor.is_some() && p.anchor == step.anchor,
                p.addresses.is_some() && p.addresses == step.addresses,
            )
        });
    let anchor = step
        .anchor
        .as_deref()
        .and_then(|k| plan.anchors.iter().find(|a| a.key == k));
    Help {
        title: point.and_then(|p| p.title.clone()),
        text: point.map(|p| p.text.clone()),
        anchor_ja: anchor
            .filter(|_| !blanks_anchor(step))
            .map(|a| a.ja.clone()),
        anchor_vi: anchor.map(|a| a.vi.clone()),
    }
}

/// Thay khoá mẫu có ghi chú tiếng Anh trong lời đã lưu bằng tên Việt hoá (`〜に（frequency）`).
fn localize_help(conn: &Connection, plan: &UnitPlan, mut h: Help) -> Result<Help> {
    let ids: Vec<i64> = plan
        .teaching_points
        .iter()
        .flat_map(|p| p.item_ids.iter().copied())
        .collect();
    if let Some(t) = &h.title {
        h.title = Some(content::grammar::localize_keys(conn, t, &ids)?);
    }
    if let Some(t) = &h.text {
        h.text = Some(content::grammar::localize_keys(conn, t, &ids)?);
    }
    Ok(h)
}

/// Một bài có hướng dẫn gửi giao diện (không chứa đáp án; máy chủ chấm).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GuidedExercise {
    pub plan_id: i64,
    pub version: i64,
    /// Vị trí của bước trong `practice` của kế hoạch.
    pub step: usize,
    pub item_ids: Vec<i64>,
    /// Mục của Unit trong bước có thẻ mới trong lô này: giao diện chỉ hiện bài khi đã giới thiệu hết.
    pub after_intro_of: Vec<i64>,
    pub form: String,
    /// Bước chữa một điểm yếu đã đo (`addresses` của kế hoạch).
    pub targets_weakness: bool,
    pub help: Help,
    pub data: PublicExercise,
}

fn labels_for(conn: &Connection, ids: impl IntoIterator<Item = i64>) -> Result<Vec<Label>> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let ids: Vec<i64> = ids.into_iter().filter(|id| seen.insert(*id)).collect();
    let links = content::links_touching(
        conn,
        &ids,
        &[content::LINK_PERSONAL_CONFUSION, content::LINK_CONFUSABLE],
    )?;
    let others = |id: i64, kind: &str| -> Vec<i64> {
        links
            .iter()
            .filter(|(_, _, k)| k == kind)
            .filter_map(|(a, b, _)| match (*a == id, *b == id) {
                (true, _) => Some(*b),
                (_, true) => Some(*a),
                _ => None,
            })
            .collect()
    };
    for id in ids {
        if let Some(l) = content::item_label(conn, id)? {
            let verb = l.kind == KIND_WORD && content::is_verb(conn, id)?;
            out.push(Label {
                id,
                kind: l.kind,
                text: l.text,
                reading: l.reading,
                meaning: l.meaning,
                verb,
                confused_with: others(id, content::LINK_PERSONAL_CONFUSION),
                confusable_with: others(id, content::LINK_CONFUSABLE),
            });
        }
    }
    Ok(out)
}

fn row_of(payload: Payload, item_id: i64) -> ExerciseRow {
    ExerciseRow {
        id: 0,
        item_id,
        purpose: "guided".into(),
        contrast_with: None,
        origin: "code".into(),
        payload,
        retired: false,
        extra_answers: Vec::new(),
    }
}

/// Dựng lại bài của bước `step` trong bản `plan_id` (cùng dữ liệu cho cùng bài: để chấm).
fn rebuild(
    conn: &Connection,
    plan_id: i64,
    step: usize,
) -> Result<Option<(UnitPlan, Step, ExerciseRow)>> {
    let Some(stored) = unit_plan::by_id(conn, plan_id)? else {
        return Ok(None);
    };
    let Some(s) = stored.plan.practice.get(step).cloned() else {
        return Ok(None);
    };
    if !s.guided {
        return Ok(None);
    }
    let anchor = s
        .anchor
        .as_deref()
        .and_then(|k| stored.plan.anchors.iter().find(|a| a.key == k))
        .cloned();
    // Mục của bước trước, rồi mục khác của kế hoạch (phương án nhiễu).
    let mut ids: Vec<i64> = s.item_ids.clone();
    for p in &stored.plan.teaching_points {
        ids.extend(p.item_ids.iter().copied());
    }
    if let Some(order) = &stored.plan.intro_order {
        ids.extend(order.iter().copied());
    }
    // Từ sếp đã học có chung chữ Hán với mục của bước (出す cho 出る): phương án nhiễu kiểm đúng sự khác
    // biệt, chỉ từ đã học nên không đưa từ lạ vào bài.
    let mut chars: Vec<char> = Vec::new();
    for id in &s.item_ids {
        if let Some(l) = content::item_label(conn, *id)? {
            chars.extend(l.text.chars().filter(|c| content::is_kanji(*c)));
        }
    }
    ids.extend(learned_words_with(conn, &chars)?);
    // Mục sếp từng nhầm với mục của bước (từ câu sai thật) và đã học: phương án nhiễu cá nhân hoá.
    let learned = learned_items(conn)?;
    for (a, b, _) in
        content::links_touching(conn, &s.item_ids, &[content::LINK_PERSONAL_CONFUSION])?
    {
        for other in [a, b] {
            if !s.item_ids.contains(&other) && learned.contains(&other) {
                ids.push(other);
            }
        }
    }
    let labels = labels_for(conn, ids)?;
    let Some(payload) = build(&s, anchor.as_ref(), &labels) else {
        return Ok(None);
    };
    let tested = tested_items(&s, anchor.as_ref(), &labels);
    let item = tested.first().copied().unwrap_or(0);
    Ok(Some((stored.plan, s, row_of(payload, item))))
}

/// Từ đã có thẻ ôn chứa một trong các chữ Hán `chars` (tối đa vài từ mỗi chữ).
fn learned_words_with(conn: &Connection, chars: &[char]) -> Result<Vec<i64>> {
    let mut out = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT DISTINCT k.id FROM knowledge_item k JOIN review_card c ON c.item_id = k.id
         WHERE k.kind = 'word' AND k.retired_at IS NULL AND instr(k.key, ?1) > 0
         ORDER BY k.id LIMIT 6",
    )?;
    for ch in chars {
        let ids = stmt
            .query_map([ch.to_string()], |r| r.get::<_, i64>(0))?
            .collect::<rusqlite::Result<Vec<i64>>>()?;
        out.extend(ids);
    }
    Ok(out)
}

fn done_steps(conn: &Connection) -> Result<HashSet<(i64, usize)>> {
    let mut stmt = conn.prepare("SELECT DISTINCT plan_id, step FROM guided_practice")?;
    let rows = stmt.query_map([], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)? as usize))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Bài có hướng dẫn cho lô thẻ này: bước `guided` của kế hoạch đã chốt mà mục của Unit trong bước
/// đều đang có thẻ mới trong lô hoặc đã học trước đó, có ít nhất một mục mới trong lô (hoặc bước chỉ
/// gồm mục nền, chữa điểm yếu), và chưa làm lần nào. Tối đa [`MAX_GUIDED`].
pub fn for_queue(
    conn: &Connection,
    plans: &DayPlans,
    new_ids: &[i64],
    learned: &HashSet<i64>,
) -> Result<Vec<GuidedExercise>> {
    let fresh: HashSet<i64> = new_ids.iter().copied().collect();
    let done = done_steps(conn)?;
    let mut out = Vec::new();
    for (u, stored) in plans.units_with(&fresh) {
        let unit: HashSet<i64> = u.item_ids.iter().copied().collect();
        for (i, s) in stored.plan.practice.iter().enumerate() {
            if out.len() >= MAX_GUIDED {
                return Ok(out);
            }
            if !s.guided || done.contains(&(stored.id, i)) {
                continue;
            }
            let unit_items: Vec<i64> = s
                .item_ids
                .iter()
                .copied()
                .filter(|id| unit.contains(id))
                .collect();
            let ready = unit_items
                .iter()
                .all(|id| fresh.contains(id) || learned.contains(id));
            let tied = unit_items.iter().any(|id| fresh.contains(id)) || unit_items.is_empty();
            if !ready || !tied {
                continue;
            }
            let Some((plan, step, row)) = rebuild(conn, stored.id, i)? else {
                continue;
            };
            out.push(GuidedExercise {
                plan_id: stored.id,
                version: stored.version,
                step: i,
                item_ids: step.item_ids.clone(),
                after_intro_of: unit_items
                    .into_iter()
                    .filter(|id| fresh.contains(id))
                    .collect(),
                form: step.form.clone(),
                targets_weakness: step.addresses.is_some(),
                help: localize_help(conn, &plan, help_of(&plan, &step))?,
                data: exercise::public_view(&row, ((stored.id as u64) << 8) | i as u64),
            });
        }
    }
    Ok(out)
}

/// Dạng bài (`choice`, `cloze`, `matching`…) của bước, để đọc câu trả lời. `None` khi không còn bài.
pub fn kind_of(conn: &Connection, plan_id: i64, step: usize) -> Result<Option<String>> {
    Ok(rebuild(conn, plan_id, step)?.map(|(_, _, row)| row.payload.kind().to_string()))
}

/// Kết quả chấm một bài có hướng dẫn.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GuidedResult {
    pub correct: bool,
    pub expected: String,
    pub given: String,
    pub feedback_vi: String,
}

/// Chấm và ghi một lượt luyện có hướng dẫn. Không ghi `review_log`, không đổi lịch ôn, không ghi câu
/// sai. `Ok(None)` khi bước không còn (bản kế hoạch hay bước không có).
pub fn answer(
    conn: &Connection,
    plan_id: i64,
    step: usize,
    response: &Response,
    response_ms: i64,
    now: DateTime<Utc>,
    day: NaiveDate,
) -> Result<Option<std::result::Result<GuidedResult, String>>> {
    let Some((_, s, row)) = rebuild(conn, plan_id, step)? else {
        return Ok(None);
    };
    // Bài khoét câu chỉ là bằng chứng (có hướng dẫn) về mục bị khoét.
    let tested: Vec<i64> = if row.item_id != 0 && blanks_anchor(&s) {
        vec![row.item_id]
    } else {
        s.item_ids.clone()
    };
    let verdict = match assessment::grade_exercise(&row, response) {
        Ok(v) => v,
        Err(e) => return Ok(Some(Err(e))),
    };
    conn.execute(
        "INSERT INTO guided_practice (plan_id, step, item_ids, form, correct, response_ms, given,
                                      answered_at, local_day)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            plan_id,
            step as i64,
            serde_json::to_string(&tested)?,
            s.form,
            verdict.correct,
            response_ms.clamp(0, MAX_COUNTED_MS),
            verdict.given,
            db::ts(now),
            day.to_string()
        ],
    )?;
    Ok(Some(Ok(GuidedResult {
        correct: verdict.correct,
        expected: verdict.expected,
        given: verdict.given,
        feedback_vi: row.payload.feedback_vi().to_string(),
    })))
}

/// Các lượt luyện có hướng dẫn có `start <= lúc làm < end`: (lúc làm, mili giây đã chặn). Là thời gian
/// học (C1: cùng ngân sách), không phải lượt trả lời của thẻ.
pub fn times_between(
    conn: &Connection,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<Vec<(DateTime<Utc>, i64)>> {
    let mut stmt = conn.prepare(
        "SELECT answered_at, response_ms FROM guided_practice
         WHERE answered_at >= ?1 AND answered_at < ?2",
    )?;
    let rows = stmt.query_map(params![db::ts(start), db::ts(end)], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (at, ms) = row?;
        out.push((db::parse_ts(&at)?, ms));
    }
    Ok(out)
}

/// Thời gian dự kiến của một bài có hướng dẫn: trung vị [`GUIDED_MIN_SAMPLES`]–20 lần gần nhất, chưa
/// đủ thì giả định [`DEFAULT_GUIDED_MS`].
pub fn cost_ms(conn: &Connection) -> Result<i64> {
    let mut stmt = conn.prepare(
        "SELECT response_ms FROM guided_practice ORDER BY answered_at DESC, id DESC LIMIT 20",
    )?;
    let mut v: Vec<i64> = stmt
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if v.len() < GUIDED_MIN_SAMPLES {
        return Ok(DEFAULT_GUIDED_MS);
    }
    v.sort_unstable();
    Ok(v[v.len() / 2])
}

/// Số bước `guided` còn chưa làm có mục mới hôm nay chưa được giới thiệu (để cộng vào phút dự kiến;
/// bước sếp đã bỏ qua khi mục đã học thì không tính nữa).
pub fn left_for(plans: &DayPlans, conn: &Connection, new_ids: &HashSet<i64>) -> Result<usize> {
    let done = done_steps(conn)?;
    let learned = learned_items(conn)?;
    let mut n = 0;
    for (_, stored) in plans.units_with(new_ids) {
        n += stored
            .plan
            .practice
            .iter()
            .enumerate()
            .filter(|(i, s)| {
                s.guided
                    && !done.contains(&(stored.id, *i))
                    && s.item_ids
                        .iter()
                        .any(|id| new_ids.contains(id) && !learned.contains(id))
            })
            .count();
    }
    Ok(n)
}

/// Số lượt và số lượt đúng của luyện có hướng dẫn theo phiên bản kế hoạch (để nghiệm thu).
pub fn tally(conn: &Connection, plan_id: i64) -> Result<(i64, i64)> {
    Ok(conn
        .query_row(
            "SELECT COUNT(*), COALESCE(SUM(correct), 0) FROM guided_practice WHERE plan_id = ?1",
            [plan_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .unwrap_or((0, 0)))
}

/// Mục đã có lượt trả lời (đã học trước lô này).
pub fn learned_items(conn: &Connection) -> Result<HashSet<i64>> {
    Ok(crate::memory::first_answer_by_item(conn)?
        .into_keys()
        .collect::<HashSet<i64>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(
        id: i64,
        kind: &str,
        text: &str,
        reading: Option<&str>,
        meaning: Option<&str>,
    ) -> Label {
        Label {
            id,
            kind: kind.into(),
            text: text.into(),
            reading: reading.map(str::to_string),
            meaning: meaning.map(str::to_string),
            // Trong test: từ kết thúc bằng âm hàng う là động từ (thật thì đọc nghĩa JMdict “to …”).
            verb: kind == "word"
                && text.ends_with(['う', 'く', 'ぐ', 'す', 'つ', 'ぬ', 'ぶ', 'む', 'る']),
            confused_with: Vec::new(),
            confusable_with: Vec::new(),
        }
    }

    fn step(ids: &[i64], form: &str, anchor: Option<&str>) -> Step {
        Step {
            item_ids: ids.to_vec(),
            form: form.into(),
            guided: true,
            anchor: anchor.map(str::to_string),
            evidence: "guided".into(),
            addresses: None,
        }
    }

    fn anchor() -> Anchor {
        Anchor {
            key: "a1".into(),
            ja: "友達に本を見せます。".into(),
            kana: "ともだちにほんをみせます。".into(),
            vi: "Tôi cho bạn bè xem sách.".into(),
            uses: vec![21, 12, 10, 11],
            focus: vec![12],
            ai_filled: true,
        }
    }

    fn labels() -> Vec<Label> {
        vec![
            label(10, "word", "本", Some("ほん"), Some("sách; quyển sách")),
            label(11, "word", "見せる", Some("みせる"), Some("cho xem")),
            label(
                12,
                "grammar",
                "〜に（indirect object）",
                None,
                Some("người nhận"),
            ),
            label(13, "grammar", "〜へ（direction）", None, Some("hướng")),
            label(14, "grammar", "〜を", None, Some("tân ngữ")),
            label(20, "word", "見る", Some("みる"), Some("xem; nhìn")),
            label(21, "word", "友達", Some("ともだち"), Some("bạn bè")),
        ]
    }

    #[test]
    fn a_sentence_step_blanks_the_focus_item() {
        let p = build(
            &step(&[11, 12], "choice", Some("a1")),
            Some(&anchor()),
            &labels(),
        )
        .unwrap();
        // Mục câu dạy đúng chức năng (に người nhận) được khoét trước. Kế hoạch chỉ có hai mẫu khác
        // làm phương án nhiễu (cần ba) nên thành câu gõ đáp án, không bịa thêm trợ từ.
        let Payload::Cloze(c) = p else {
            panic!("{p:?}")
        };
        assert_eq!(c.stem, "友達＿＿本を見せます。");
        assert_eq!(c.answers, vec!["に".to_string()]);
        assert!(c.feedback_vi.contains("Tôi cho bạn bè xem sách."));
    }

    #[test]
    fn a_second_right_answer_is_never_a_distractor() {
        let a = Anchor {
            key: "a2".into(),
            ja: "学校へ行きます。".into(),
            kana: "がっこうへいきます。".into(),
            vi: "Tôi đi đến trường.".into(),
            uses: vec![13],
            focus: vec![13],
            ai_filled: true,
        };
        let mut ls = labels();
        ls.push(label(
            15,
            "grammar",
            "〜で（place of action）",
            None,
            Some("nơi"),
        ));
        ls.push(label(16, "grammar", "〜と（with）", None, Some("cùng")));
        let p = build(&step(&[13], "choice", Some("a2")), Some(&a), &ls).unwrap();
        let Payload::Choice(c) = p else {
            panic!("{p:?}")
        };
        assert_eq!(
            (c.stem.as_str(), c.correct.as_str()),
            ("学校＿＿行きます。", "へ")
        );
        // 行きます là động từ di chuyển: に cũng đúng nên bị bỏ khỏi phương án nhiễu.
        assert!(
            !c.distractors.contains(&"に".to_string()),
            "{:?}",
            c.distractors
        );
        assert_eq!(c.distractors.len(), 3);
    }

    #[test]
    fn a_verb_blank_uses_stems_for_every_option() {
        // Phương án nhiễu của động từ chỉ là động từ (không lấy 本, 友達): thêm hai động từ khác.
        let mut ls = labels();
        ls.push(label(22, "word", "出す", Some("だす"), Some("lấy ra")));
        ls.push(label(23, "word", "書く", Some("かく"), Some("viết")));
        let p = build(&step(&[11], "choice", Some("a1")), Some(&anchor()), &ls).unwrap();
        let Payload::Choice(c) = p else { panic!() };
        assert_eq!(c.stem, "友達に本を＿＿ます。");
        assert_eq!(c.correct, "見せ");
        assert_eq!(c.distractors, vec!["見", "出", "書"]);
        // Chỉ có danh từ làm phương án nhiễu thì không thành câu chọn đáp án.
        let p = build(
            &step(&[11], "choice", Some("a1")),
            Some(&anchor()),
            &labels(),
        )
        .unwrap();
        assert!(matches!(p, Payload::Cloze(_)), "{p:?}");
        // Không đủ phương án nhiễu cùng loại thì thành câu điền chỗ trống.
        let only = vec![labels()[1].clone(), labels()[5].clone()];
        let p = build(&step(&[11], "choice", Some("a1")), Some(&anchor()), &only).unwrap();
        assert!(
            matches!(p, Payload::Cloze(ref c) if c.answers == vec!["見せ".to_string()]),
            "{p:?}"
        );
    }

    #[test]
    fn a_word_is_blanked_before_its_kanji() {
        let a = Anchor {
            key: "a3".into(),
            ja: "上に掛ける。".into(),
            kana: "うえにかける。".into(),
            vi: "Treo lên phía trên.".into(),
            uses: vec![30, 31],
            focus: vec![30, 31],
            ai_filled: true,
        };
        let ls = vec![
            label(30, "kanji", "掛", None, Some("treo")),
            label(31, "word", "掛ける", Some("かける"), Some("treo")),
        ];
        let p = build(&step(&[30, 31], "ordering", Some("a3")), Some(&a), &ls).unwrap();
        let Payload::Cloze(c) = p else {
            panic!("{p:?}")
        };
        assert_eq!(c.stem, "上に＿＿。");
        assert_eq!(c.answers, vec!["掛ける".to_string()]);
        assert_eq!(c.readings, vec!["かける".to_string()]);
    }

    #[test]
    fn reading_matching_and_meaning_steps() {
        let p = build(&step(&[21], "kana_input", None), None, &labels()).unwrap();
        let Payload::Cloze(c) = p else { panic!() };
        assert_eq!(
            (c.stem.as_str(), c.answers[0].as_str()),
            ("友達（＿＿）", "ともだち")
        );
        let p = build(&step(&[10, 11, 20], "matching", None), None, &labels()).unwrap();
        let Payload::Matching(m) = p else { panic!() };
        assert_eq!(m.pairs.len(), 3);
        assert_eq!(m.pairs[0].right, "sách");
        let p = build(&step(&[11], "cloze", None), None, &labels()).unwrap();
        let Payload::Choice(c) = p else { panic!() };
        assert_eq!((c.stem.as_str(), c.correct.as_str()), ("見せる", "cho xem"));
        // Chia thể hay sắp xếp mà không có câu: không dựng được, bỏ qua.
        assert!(build(&step(&[11], "ordering", None), None, &labels()).is_none());
        assert!(build(&step(&[12], "kana_input", None), None, &labels()).is_none());
    }

    #[test]
    fn grading_uses_the_same_rebuilt_exercise() {
        let p = build(
            &step(&[11, 12], "cloze", Some("a1")),
            Some(&anchor()),
            &labels(),
        )
        .unwrap();
        let row = row_of(p, 11);
        let ok = assessment::grade_exercise(&row, &Response::Typed("に".into())).unwrap();
        assert!(ok.correct);
        let bad = assessment::grade_exercise(&row, &Response::Typed("を".into())).unwrap();
        assert!(!bad.correct);
    }

    /// Ảnh IMG_1167 (nhanxet 14/12/2026, mục 5): うちを＿＿ với đáp án 出る từng có phương án 東, 方 (danh
    /// từ, loại được ngay). Nay phương án nhiễu cùng là động từ, ưu tiên mục của bước và từ chung chữ 出.
    #[test]
    fn distractors_share_the_word_class_and_prefer_the_same_kanji() {
        let a = Anchor {
            key: "a3".into(),
            ja: "うちを出る。".into(),
            kana: "うちをでる。".into(),
            vi: "Rời khỏi nhà.".into(),
            uses: vec![30],
            focus: vec![30],
            ai_filled: true,
        };
        let ls = vec![
            label(30, "word", "出る", Some("でる"), Some("ra; rời khỏi")),
            label(31, "word", "出かける", Some("でかける"), Some("ra ngoài")),
            label(40, "word", "東", Some("ひがし"), Some("phía đông")),
            label(41, "word", "方", Some("ほう"), Some("phía")),
            label(42, "word", "行く", Some("いく"), Some("đi")),
            label(43, "word", "出す", Some("だす"), Some("lấy ra")),
        ];
        let st = step(&[30, 31], "choice", Some("a3"));
        let p = build(&st, Some(&a), &ls).unwrap();
        let Payload::Choice(c) = p else {
            panic!("{p:?}")
        };
        assert_eq!(c.correct, "出る");
        assert_eq!(c.distractors, vec!["出かける", "出す", "行く"]);
        assert!(c.hint_vi.contains("出る · 出かける"), "{}", c.hint_vi);
        // Bài chỉ kiểm mục bị khoét (出る), không phải bằng chứng về 出かける.
        assert_eq!(tested_items(&st, Some(&a), &ls), vec![30]);
        // Sếp từng nhầm 出る với 行く (câu sai thật): 行く lên đầu, trước cả mục của bước.
        let mut mixed = ls.clone();
        mixed[4].confused_with = vec![30];
        let Payload::Choice(c) = build(&st, Some(&a), &mixed).unwrap() else {
            panic!()
        };
        assert_eq!(c.distractors, vec!["行く", "出かける", "出す"]);
        // Không đủ ba động từ thì thành câu gõ đáp án, không lấy danh từ bù vào.
        let few: Vec<Label> = ls.iter().filter(|l| l.id != 43).cloned().collect();
        let few: Vec<Label> = few.into_iter().filter(|l| l.id != 42).collect();
        assert!(matches!(
            build(&st, Some(&a), &few).unwrap(),
            Payload::Cloze(_)
        ));
    }
}
