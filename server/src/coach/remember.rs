//! Trí nhớ của Coach về người học (`coach_memory`): điểm mạnh, điểm yếu, thói quen, cách học đã
//! hiệu quả hoặc không, chiến lược đang theo.
//!
//! Code quyết định *có gì để nhớ*: chỉ nhóm đủ dữ liệu mới thành điểm mạnh hay điểm yếu ([`candidates`]),
//! mỗi mục mang chuỗi căn cứ do code viết. AI chỉ diễn đạt lại chữ của mục (không đổi ý, không đổi căn
//! cứ) và viết một câu chiến lược. Chưa có hồ sơ AI thì hồ sơ do code viết ([`rule_profile`]) vẫn
//! dùng được, nên ngắt codex-server không làm trống màn «Coach nhớ gì về sếp».

use anyhow::Result;
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::Connection;
use serde_json::{json, Value};

use super::evidence::{fmt_percent, fmt_seconds, Extras, Snapshot, Stat};
use super::{proposal, store, STRONG_PERCENT, WEAK_PERCENT, WINDOW_DAYS};
use crate::ai::coach_schema::{Candidate, EntryOut};
use crate::{db, profile};

fn judge(out: &mut Vec<Candidate>, fact_key: &str, name: &str, cur: Stat) {
    if !cur.enough() {
        return;
    }
    let pct = cur.percent().unwrap_or(0);
    let evidence = fmt_percent(cur);
    if pct >= STRONG_PERCENT {
        out.push(Candidate {
            id: format!("strength:{fact_key}"),
            kind: "strength".into(),
            text: format!("{name}: nhớ chắc, đúng {pct}% trong {WINDOW_DAYS} ngày gần nhất"),
            evidence,
        });
    } else if pct <= WEAK_PERCENT {
        out.push(Candidate {
            id: format!("weakness:{fact_key}"),
            kind: "weakness".into(),
            text: format!(
                "{name}: còn sai nhiều, chỉ đúng {pct}% trong {WINDOW_DAYS} ngày gần nhất"
            ),
            evidence,
        });
    }
}

/// Các mục có thể nhớ về người học, chỉ từ số liệu đủ dữ liệu. Chữ và căn cứ do code viết.
pub fn candidates(snap: &Snapshot, x: &Extras) -> Vec<Candidate> {
    let mut out = Vec::new();
    for k in &snap.kinds {
        judge(
            &mut out,
            &format!("acc_{}", k.kind.topic()),
            k.kind.label(),
            k.cur,
        );
    }
    for s in &snap.skills {
        judge(&mut out, &format!("acc_{}", s.topic), s.label, s.cur);
    }
    if !snap.repeat_wrong.is_empty() {
        let names: Vec<String> = snap
            .repeat_wrong
            .iter()
            .take(5)
            .map(|(i, _)| {
                x.item_labels
                    .get(i)
                    .cloned()
                    .unwrap_or_else(|| format!("#{i}"))
            })
            .collect();
        out.push(Candidate {
            id: "weakness:repeat_wrong".into(),
            kind: "weakness".into(),
            text: format!("Hay sai lặp lại ở: {}", names.join(", ")),
            evidence: format!(
                "{} mục sai ở từ 2 ngày học khác nhau trong 14 ngày",
                snap.repeat_wrong.len()
            ),
        });
    }
    if !x.confusable.is_empty() {
        let pairs: Vec<String> = x
            .confusable
            .iter()
            .take(3)
            .map(|(a, b)| {
                format!(
                    "{} ↔ {}",
                    x.item_labels
                        .get(a)
                        .cloned()
                        .unwrap_or_else(|| format!("#{a}")),
                    x.item_labels
                        .get(b)
                        .cloned()
                        .unwrap_or_else(|| format!("#{b}"))
                )
            })
            .collect();
        out.push(Candidate {
            id: "weakness:confusable".into(),
            kind: "weakness".into(),
            text: format!("Hay nhầm hai mẫu dễ nhầm: {}", pairs.join("; ")),
            evidence: format!("{} cặp cùng sai trong 14 ngày", x.confusable.len()),
        });
    }
    if snap.study_days_cur >= 5 && snap.regularity_known() {
        out.push(Candidate {
            id: "habit:regular".into(),
            kind: "habit".into(),
            text: "Học đều đặn, gần như mỗi ngày".into(),
            evidence: format!("{}/{} ngày có học", snap.study_days_cur, WINDOW_DAYS),
        });
    }
    if let Some(d) = snap.on_break() {
        out.push(Candidate {
            id: "habit:break".into(),
            kind: "habit".into(),
            text: format!("Đang có quãng nghỉ {d} ngày"),
            evidence: format!("{d} ngày chưa học"),
        });
    }
    if let Some(ms) = snap.median_ms_cur {
        out.push(Candidate {
            id: "habit:speed".into(),
            kind: "habit".into(),
            text: format!("Trả lời mỗi câu khoảng {}", fmt_seconds(ms)),
            evidence: format!("trung vị của {} lượt", snap.answers_cur),
        });
    }
    out
}

/// Dựng phần điểm mạnh, yếu, thói quen của hồ sơ từ ứng viên; `phrased` là chữ AI diễn đạt lại (mục
/// không được diễn đạt giữ chữ do code viết). Căn cứ luôn là chuỗi do code viết.
pub fn build_sections(candidates: &[Candidate], phrased: &[EntryOut]) -> Value {
    let section = |kind: &str| -> Vec<Value> {
        candidates
            .iter()
            .filter(|c| c.kind == kind)
            .map(|c| {
                let text = phrased
                    .iter()
                    .find(|e| e.id == c.id)
                    .map_or(c.text.as_str(), |e| e.text.as_str());
                json!({ "text": text, "evidence": c.evidence })
            })
            .collect()
    };
    json!({
        "strengths": section("strength"),
        "weaknesses": section("weakness"),
        "habits": section("habit"),
    })
}

/// Hồ sơ do code viết từ số liệu hiện có (khi chưa có hồ sơ AI).
pub fn rule_profile(snap: &Snapshot, x: &Extras) -> Value {
    let mut v = build_sections(&candidates(snap, x), &[]);
    v["current_strategy"] = Value::Null;
    v
}

fn method_entries(conn: &Connection, verdict: &str) -> Result<Vec<Value>> {
    Ok(proposal::evaluated_with(conn, verdict)?
        .into_iter()
        .map(|p| {
            let ev = p.evaluation.as_ref();
            let numbers = ev
                .and_then(|e| e.get("numbers"))
                .and_then(Value::as_str)
                .unwrap_or("");
            json!({ "text": p.title, "evidence": numbers })
        })
        .collect())
}

/// Hồ sơ trả về cho giao diện: phần chữ lấy từ bản đã lưu (hoặc do code viết), cách học đã hiệu quả
/// hay không lấy từ các đề xuất đã đánh giá, chiến lược đang theo lấy từ đề xuất đang áp dụng.
pub fn profile_view(
    conn: &Connection,
    snap: &Snapshot,
    x: &Extras,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<(Option<Value>, Option<String>)> {
    let stored = store::latest_memory(conn)?;
    if stored.is_none() && !snap.enough_overall() {
        let need = snap.answers_missing();
        return Ok((
            None,
            Some(format!(
                "Cần thêm khoảng {need} lượt trả lời để em bắt đầu ghi nhớ về sếp."
            )),
        ));
    }
    let (mut base, updated_at) = match stored {
        Some((p, at)) => (p, at),
        None => (rule_profile(snap, x), db::ts(now)),
    };
    let goal_text = profile::goal::current_goal(conn)?
        .map(|g| format!("{}, {} phút mỗi ngày", g.label(), g.minutes_per_day));
    let strategy = match proposal::active(conn, today)? {
        Some(p) => {
            let until = p
                .ends_on
                .as_deref()
                .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
                .map(|d| format!(" (tới ngày {})", d.format("%d/%m")))
                .unwrap_or_default();
            Some(format!("Đang áp dụng: {}{until}", p.title))
        }
        None => base
            .get("current_strategy")
            .and_then(Value::as_str)
            .map(str::to_string),
    };
    for k in ["strengths", "weaknesses", "habits"] {
        if base.get(k).is_none() {
            base[k] = json!([]);
        }
    }
    base["goal_text"] = json!(goal_text);
    base["current_strategy"] = json!(strategy);
    base["methods_worked"] = json!(method_entries(conn, "worked")?);
    base["methods_not_worked"] = json!(method_entries(conn, "no_effect")?);
    base["updated_at"] = json!(updated_at);
    Ok((Some(base), None))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coach::evidence::{Answer, Kind};

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn many(kind: Kind, skill: &str, n: i64, right: i64) -> Vec<Answer> {
        (0..n)
            .map(|i| Answer {
                item_id: 100 + i,
                kind,
                skill: skill.into(),
                day: d("2026-12-09"),
                rating: if i < right { 3 } else { 1 },
                response_ms: 3000,
                is_review: true,
                lapse: i >= right,
            })
            .collect()
    }

    #[test]
    fn only_enough_data_becomes_strength_or_weakness() {
        let today = d("2026-12-10");
        let mut a = many(Kind::Word, "meaning", 20, 19); // 95%: mạnh
        a.extend(many(Kind::Grammar, "usage", 20, 10)); // 50%: yếu
        a.extend(many(Kind::Kanji, "kanji", 19, 19)); // 100% nhưng thiếu 1 lượt: không nhận định
        let s = Snapshot::compute(&a, today, today, Some(today));
        let c = candidates(&s, &Extras::default());
        let ids: Vec<&str> = c.iter().map(|c| c.id.as_str()).collect();
        assert!(ids.contains(&"strength:acc_word"), "{ids:?}");
        assert!(ids.contains(&"weakness:acc_grammar"), "{ids:?}");
        assert!(!ids.iter().any(|i| i.contains("kanji")), "{ids:?}");
        let w = c.iter().find(|c| c.id == "strength:acc_word").unwrap();
        assert_eq!(w.evidence, "95% đúng (20 lượt)");
        // Từ vựng 95% nhưng gõ kana... không có lượt kỹ năng "reading": không có mục kỹ năng đó.
        assert!(!ids.iter().any(|i| i.contains("skill_reading")));
    }

    #[test]
    fn phrasing_replaces_text_but_never_evidence() {
        let c = vec![Candidate {
            id: "weakness:acc_grammar".into(),
            kind: "weakness".into(),
            text: "Ngữ pháp: còn sai nhiều".into(),
            evidence: "50% đúng (20 lượt)".into(),
        }];
        let v = build_sections(
            &c,
            &[EntryOut {
                id: "weakness:acc_grammar".into(),
                text: "Ngữ pháp là chỗ sếp cần ôn thêm.".into(),
            }],
        );
        assert_eq!(
            v["weaknesses"][0]["text"],
            "Ngữ pháp là chỗ sếp cần ôn thêm."
        );
        assert_eq!(v["weaknesses"][0]["evidence"], "50% đúng (20 lượt)");
        let plain = build_sections(&c, &[]);
        assert_eq!(plain["weaknesses"][0]["text"], "Ngữ pháp: còn sai nhiều");
        assert_eq!(plain["strengths"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn habits_come_from_study_days_and_breaks() {
        let today = d("2026-12-10");
        let mut a = Vec::new();
        for day in [
            "2026-12-04",
            "2026-12-05",
            "2026-12-06",
            "2026-12-07",
            "2026-12-08",
        ] {
            a.push(Answer {
                day: d(day),
                ..many(Kind::Word, "meaning", 1, 1).remove(0)
            });
        }
        // Mới dùng app 5 ngày: chưa nói về độ đều đặn.
        let fresh = Snapshot::compute(&a, today, today, Some(d("2026-12-08")))
            .with_start(Some(d("2026-12-06")), today);
        let ids: Vec<String> = candidates(&fresh, &Extras::default())
            .into_iter()
            .map(|c| c.id)
            .collect();
        assert!(!ids.contains(&"habit:regular".to_string()), "{ids:?}");

        let s = Snapshot::compute(&a, today, today, Some(d("2026-12-08")))
            .with_start(Some(d("2026-12-01")), today);
        let ids: Vec<String> = candidates(&s, &Extras::default())
            .into_iter()
            .map(|c| c.id)
            .collect();
        assert!(ids.contains(&"habit:regular".to_string()));
        assert!(
            !ids.contains(&"habit:break".to_string()),
            "nghỉ 2 ngày chưa là quãng nghỉ"
        );
    }
}
