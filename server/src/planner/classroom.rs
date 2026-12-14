//! C3 · Kết nối kiến thức: kế hoạch dạy của Unit đi vào buổi học (nhanxet 12/12/2026 vòng sau, mục
//! 7–9). Không gọi AI; chỉ đọc kế hoạch đã lưu.
//!
//! - **Chốt phiên bản theo ngày học.** Lần đầu trong ngày một Unit được dùng (giới thiệu mục mới, mục
//!   tiêu hôm nay) thì chốt bản đang dùng cho cả ngày (`unit_plan_use`). AI soạn xong bản mới giữa ngày
//!   không làm đổi bài đang học: sếp không gặp cảnh vừa học ví dụ A, bài luyện đã chuyển sang ví dụ B.
//!   Ngày sau dùng bản mới. Bản sếp tự sửa tay thì dùng ngay, vì chính sếp chủ động đổi.
//! - **Thẻ kết nối** khi giới thiệu mục mới: điểm giảng của kế hoạch có mục đó và ít nhất một mục khác,
//!   kèm câu ví dụ (anchor) nếu có (ví dụ “Từ xem đến cho xem”: 見る → 見せる, 友達に本を見せます。).
//! - **Mục tiêu hôm nay** lấy từ điểm giảng có các mục mới được chọn hôm nay, không lấy nguyên mục
//!   tiêu của cả Unit (Unit kéo dài nhiều ngày).
//! - **Bằng chứng theo phiên bản**: lượt trả lời về mục của Unit ghi kèm bản kế hoạch đã chốt của ngày.

use std::collections::HashSet;

use anyhow::Result;
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use super::unit_plan::{self, StoredPlan};
use super::units::{self, Unit};
use crate::ai::unit_plan_schema::Point;
use crate::content;
use crate::db;
use crate::profile::goal;

/// Số mục tối đa hiện trên thẻ kết nối.
pub const BRIDGE_MAX_ITEMS: usize = 3;
/// Số điểm giảng tối đa làm mục tiêu hôm nay.
pub const FOCUS_MAX: usize = 2;

/// Bản kế hoạch dùng cho Unit `key` trong ngày `day`: bản đã chốt của ngày; chưa chốt thì chốt bản
/// đang dùng. Bản đang dùng mới hơn bản đã chốt mà do sếp sửa tay thì chuyển sang bản đó ngay.
pub fn plan_for_day(
    conn: &Connection,
    key: &str,
    day: NaiveDate,
    now: DateTime<Utc>,
) -> Result<Option<StoredPlan>> {
    let day_s = day.to_string();
    let locked: Option<i64> = conn
        .query_row(
            "SELECT plan_id FROM unit_plan_use WHERE local_day = ?1 AND unit_key = ?2",
            params![day_s, key],
            |r| r.get(0),
        )
        .optional()?;
    let active = unit_plan::active(conn, key)?;
    if let Some(id) = locked {
        match &active {
            Some(a) if a.id != id && a.origin == "manual" => {
                conn.execute(
                    "UPDATE unit_plan_use SET plan_id = ?3, locked_at = ?4
                     WHERE local_day = ?1 AND unit_key = ?2",
                    params![day_s, key, a.id, db::ts(now)],
                )?;
                return Ok(active);
            }
            _ => return unit_plan::by_id(conn, id),
        }
    }
    if let Some(a) = &active {
        conn.execute(
            "INSERT OR IGNORE INTO unit_plan_use (local_day, unit_key, plan_id, locked_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![day_s, key, a.id, db::ts(now)],
        )?;
    }
    Ok(active)
}

/// Các Unit của mục tiêu hiện tại có chứa một trong các mục `ids`, kèm bản kế hoạch của ngày (chỉ Unit
/// đã có kế hoạch). Chỉ chốt phiên bản của Unit thật sự được dùng.
pub struct DayPlans {
    plans: Vec<(Unit, StoredPlan)>,
}

impl DayPlans {
    pub fn load(
        conn: &Connection,
        ids: &[i64],
        day: NaiveDate,
        now: DateTime<Utc>,
    ) -> Result<Self> {
        let mut plans = Vec::new();
        if ids.is_empty() {
            return Ok(Self { plans });
        }
        let Some(g) = goal::current_goal(conn)? else {
            return Ok(Self { plans });
        };
        let wanted: HashSet<i64> = ids.iter().copied().collect();
        for u in units::stored(conn, g.id)? {
            if !u.item_ids.iter().any(|id| wanted.contains(id)) {
                continue;
            }
            let key = unit_plan::unit_key(g.id, &u.item_ids);
            if let Some(p) = plan_for_day(conn, &key, day, now)? {
                plans.push((u, p));
            }
        }
        Ok(Self { plans })
    }

    /// Các Unit (kèm bản kế hoạch của ngày) chứa ít nhất một mục trong `ids`.
    pub fn units_with<'a>(
        &'a self,
        ids: &'a HashSet<i64>,
    ) -> impl Iterator<Item = (&'a Unit, &'a StoredPlan)> + 'a {
        self.plans
            .iter()
            .filter(move |(u, _)| u.item_ids.iter().any(|id| ids.contains(id)))
            .map(|(u, p)| (u, p))
    }

    /// Bản kế hoạch của Unit chứa mục `item_id` (nếu có).
    pub fn plan_of(&self, item_id: i64) -> Option<&StoredPlan> {
        self.plans
            .iter()
            .find(|(u, _)| u.item_ids.contains(&item_id))
            .map(|(_, p)| p)
    }

    /// Thẻ kết nối cho mục mới `item_id`.
    pub fn bridge(&self, conn: &Connection, item_id: i64) -> Result<Option<Bridge>> {
        let Some(stored) = self.plan_of(item_id) else {
            return Ok(None);
        };
        let Some(point) = best_point(&stored.plan.teaching_points, item_id, |key| {
            stored
                .plan
                .anchors
                .iter()
                .find(|a| a.key == key)
                .is_some_and(|a| a.uses.contains(&item_id))
        }) else {
            return Ok(None);
        };
        // Mục khác đứng trước, mục đang học đứng cuối (“từ xem đến cho xem”). Điểm giảng có thể nối tới
        // sáu mục: chọn mục gần nhất với mục đang học (có quan hệ trong kế hoạch, rồi cùng câu ví dụ).
        let anchor_uses: Vec<i64> = point
            .anchor
            .as_deref()
            .and_then(|k| stored.plan.anchors.iter().find(|a| a.key == k))
            .map(|a| a.uses.clone())
            .unwrap_or_default();
        let Some(current) = bridge_item(conn, item_id, true)? else {
            return Ok(None);
        };
        // Chữ Hán chỉ nối với từ chứa chính chữ đó (以 → 以上), không nối theo một chuỗi nghĩa gượng ép
        // như 長 → 長い → 以 (nhanxet 14/12/2026, mục 3.4). Không còn từ nào thì không có thẻ kết nối:
        // trang giới thiệu đã có khối “ghi nhớ qua từ vựng” với từ sếp đang học.
        let kanji_char = (current.kind == content::KIND_KANJI)
            .then(|| current.text.chars().next())
            .flatten();
        let mut others: Vec<i64> = Vec::new();
        for id in point.item_ids.iter().copied().filter(|id| *id != item_id) {
            if let Some(ch) = kanji_char {
                let Some(l) = content::item_label(conn, id)? else {
                    continue;
                };
                if l.kind != content::KIND_WORD || !l.text.contains(ch) {
                    continue;
                }
            }
            others.push(id);
        }
        // Chữ Hán 本 và từ 本 cùng chữ: chỉ hiện một lần.
        let mut items: Vec<BridgeItem> = Vec::new();
        for id in closest(&others, item_id, &stored.plan.relations, &anchor_uses) {
            if items.len() + 1 >= BRIDGE_MAX_ITEMS {
                break;
            }
            if let Some(it) = bridge_item(conn, id, false)? {
                if it.text != current.text && items.iter().all(|x| x.text != it.text) {
                    items.push(it);
                }
            }
        }
        if items.is_empty() {
            return Ok(None);
        }
        items.push(current);
        let layout = layout_of(&items, item_id, &stored.plan.relations);
        // Câu ví dụ phải có chính mục đang học (nhanxet 14/12/2026, mục 3.2: thẻ あまり đưa câu không có
        // あまり). Câu của điểm giảng không chứa mục thì tìm câu khác của kế hoạch có mục; không có thì
        // không hiện câu (giao diện dùng câu ví dụ đã lưu của mục).
        let anchor = point
            .anchor
            .as_deref()
            .and_then(|k| stored.plan.anchors.iter().find(|a| a.key == k))
            .filter(|a| a.uses.contains(&item_id))
            .or_else(|| {
                stored
                    .plan
                    .anchors
                    .iter()
                    .find(|a| a.focus.contains(&item_id))
            })
            .or_else(|| {
                stored
                    .plan
                    .anchors
                    .iter()
                    .find(|a| a.uses.contains(&item_id))
            });
        // Từ hỗ trợ sếp chưa học trong câu (Knowledge-aware Content): code chú thích ngay cách đọc và
        // nghĩa từ kho; mục của câu (`uses`) và mục đang học không tính.
        let anchor = match anchor {
            Some(a) => {
                let mut targets = a.uses.clone();
                targets.push(item_id);
                let scope = super::scope::Scope::load(conn)?;
                Some(BridgeAnchor {
                    ja: a.ja.clone(),
                    kana: a.kana.clone(),
                    vi: a.vi.clone(),
                    ai_filled: a.ai_filled,
                    support: super::scope::in_text(conn, &scope, &a.ja, &targets)?,
                })
            }
            None => None,
        };
        Ok(Some(Bridge {
            plan_id: stored.id,
            version: stored.version,
            title: point
                .title
                .as_deref()
                .map(|t| content::grammar::localize_keys(conn, t, &point.item_ids))
                .transpose()?,
            text: content::grammar::localize_keys(conn, &point.text, &point.item_ids)?,
            layout: layout.0,
            shared: layout.1,
            items,
            anchor,
        }))
    }

    /// Mục tiêu hôm nay: điểm giảng có nhiều mục mới của hôm nay nhất (tối đa [`FOCUS_MAX`]), theo
    /// thứ tự của kế hoạch khi bằng nhau.
    pub fn focus(&self, conn: &Connection, new_ids: &HashSet<i64>) -> Result<Vec<TodayFocus>> {
        let mut scored: Vec<(usize, usize, TodayFocus)> = Vec::new();
        for (u, p) in &self.plans {
            for point in &p.plan.teaching_points {
                let n = point
                    .item_ids
                    .iter()
                    .filter(|id| new_ids.contains(id))
                    .count();
                if n == 0 {
                    continue;
                }
                let order = scored.len();
                scored.push((
                    n,
                    order,
                    TodayFocus {
                        plan_id: p.id,
                        unit_title: u.title.clone(),
                        title: point
                            .title
                            .as_deref()
                            .map(|t| content::grammar::localize_keys(conn, t, &point.item_ids))
                            .transpose()?,
                        text: content::grammar::localize_keys(conn, &point.text, &point.item_ids)?,
                    },
                ));
            }
        }
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        Ok(scored
            .into_iter()
            .take(FOCUS_MAX)
            .map(|(_, _, f)| f)
            .collect())
    }
}

/// Điểm giảng hợp nhất để giới thiệu `item_id`: có mục đó và ít nhất một mục khác; ưu tiên điểm có câu
/// ví dụ chứa mục, rồi điểm có câu ví dụ, rồi theo thứ tự của kế hoạch.
fn best_point(
    points: &[Point],
    item_id: i64,
    anchor_has_item: impl Fn(&str) -> bool,
) -> Option<&Point> {
    points
        .iter()
        .enumerate()
        .filter(|(_, p)| p.item_ids.contains(&item_id) && p.item_ids.len() >= 2)
        .max_by_key(|(i, p)| {
            let rank = match p.anchor.as_deref() {
                Some(k) if anchor_has_item(k) => 2,
                Some(_) => 1,
                None => 0,
            };
            (rank, std::cmp::Reverse(*i))
        })
        .map(|(_, p)| p)
}

/// Xếp các mục `others` theo độ gần với `item_id`: có quan hệ trong kế hoạch trước, rồi có mặt trong
/// cùng câu ví dụ, rồi theo thứ tự của điểm giảng.
fn closest(
    others: &[i64],
    item_id: i64,
    relations: &[crate::ai::unit_plan_schema::Relation],
    anchor_uses: &[i64],
) -> Vec<i64> {
    let mut ranked: Vec<(usize, i64)> = others
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let related = relations
                .iter()
                .any(|r| (r.from == item_id && r.to == *id) || (r.to == item_id && r.from == *id));
            let rank = match (related, anchor_uses.contains(id)) {
                (true, _) => 0,
                (false, true) => 1,
                _ => 2,
            };
            (rank * 100 + i, *id)
        })
        .collect();
    ranked.sort_by_key(|(r, _)| *r);
    ranked.into_iter().map(|(_, id)| id).collect()
}

/// Cách hiển thị thẻ kết nối theo bản chất quan hệ (nhanxet 14/12/2026, mục 4), do code chọn:
/// - `same_kanji`: mọi mục có chung một chữ Hán (出る · 出す · 出かける), kèm chữ đó;
/// - `contrast`: đối chiếu (quan hệ đối lập, dễ nhầm, gần nghĩa, đối nghĩa với mục đang học);
/// - `grammar`: một từ đi với một mẫu ngữ pháp;
/// - `context`: chỉ cùng xuất hiện trong một tình huống (không vẽ mũi tên như quan hệ tuần tự).
fn layout_of(
    items: &[BridgeItem],
    item_id: i64,
    relations: &[crate::ai::unit_plan_schema::Relation],
) -> (String, Option<String>) {
    let kanji_of = |t: &str| -> Vec<char> { t.chars().filter(|c| content::is_kanji(*c)).collect() };
    if let Some(first) = items.first() {
        let shared = kanji_of(&first.text)
            .into_iter()
            .find(|c| items.iter().all(|it| it.text.contains(*c)));
        if let Some(c) = shared.filter(|_| items.len() >= 2) {
            return ("same_kanji".into(), Some(c.to_string()));
        }
    }
    let kinds: Vec<&str> = relations
        .iter()
        .filter(|r| {
            (r.from == item_id && items.iter().any(|it| it.id == r.to))
                || (r.to == item_id && items.iter().any(|it| it.id == r.from))
        })
        .map(|r| r.kind.as_str())
        .collect();
    let has = |k: &[&str]| kinds.iter().any(|x| k.contains(x));
    let layout = if has(&[
        "contrastive_usage",
        "confusable",
        "similar_meaning",
        "opposite_meaning",
    ]) {
        "contrast"
    } else if has(&["grammatical_usage"]) || items.iter().any(|it| it.kind == content::KIND_GRAMMAR)
    {
        "grammar"
    } else {
        "context"
    };
    (layout.into(), None)
}

fn bridge_item(conn: &Connection, id: i64, current: bool) -> Result<Option<BridgeItem>> {
    // `item_label` đã dùng tên mẫu ngữ pháp Việt hoá.
    let Some(l) = content::item_label(conn, id)? else {
        return Ok(None);
    };
    Ok(Some(BridgeItem {
        id,
        kind: l.kind,
        text: l.text,
        reading: l.reading,
        meaning: l.meaning,
        current,
    }))
}

/// Ghi bằng chứng theo phiên bản: lượt `log_id` về mục `item_id` thuộc Unit đã chốt kế hoạch trong
/// ngày `day` thì ghi kèm bản đó. Mục ngoài Unit có kế hoạch thì không ghi. Trả `true` khi đã ghi.
pub fn record_evidence(
    conn: &Connection,
    log_id: i64,
    item_id: i64,
    day: NaiveDate,
) -> Result<bool> {
    let Some(g) = goal::current_goal(conn)? else {
        return Ok(false);
    };
    let mut stmt =
        conn.prepare("SELECT unit_key, plan_id FROM unit_plan_use WHERE local_day = ?1")?;
    let locks: Vec<(String, i64)> = stmt
        .query_map([day.to_string()], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    if locks.is_empty() {
        return Ok(false);
    }
    for u in units::stored(conn, g.id)? {
        if !u.item_ids.contains(&item_id) {
            continue;
        }
        let key = unit_plan::unit_key(g.id, &u.item_ids);
        if let Some((_, plan_id)) = locks.iter().find(|(k, _)| *k == key) {
            conn.execute(
                "INSERT OR IGNORE INTO unit_plan_evidence (log_id, plan_id, item_id)
                 VALUES (?1, ?2, ?3)",
                params![log_id, plan_id, item_id],
            )?;
            return Ok(true);
        }
    }
    Ok(false)
}

/// Số lượt trả lời đã ghi theo từng phiên bản kế hoạch (để nghiệm thu: bằng chứng có đúng bản không).
pub fn evidence_count(conn: &Connection, plan_id: i64) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM unit_plan_evidence WHERE plan_id = ?1",
        [plan_id],
        |r| r.get(0),
    )?)
}

/// Thẻ kết nối hiện ở trang giới thiệu mục mới.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Bridge {
    pub plan_id: i64,
    pub version: i64,
    /// Tên ngắn của điểm giảng (bản kế hoạch cũ không có thì giao diện dùng nhãn chung).
    pub title: Option<String>,
    pub text: String,
    /// Cách hiển thị theo bản chất quan hệ: `same_kanji`, `contrast`, `grammar`, `context`.
    pub layout: String,
    /// Chữ Hán chung khi `layout = same_kanji`.
    pub shared: Option<String>,
    /// Mục khác trước, mục đang giới thiệu cuối.
    pub items: Vec<BridgeItem>,
    pub anchor: Option<BridgeAnchor>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BridgeItem {
    pub id: i64,
    pub kind: String,
    pub text: String,
    pub reading: Option<String>,
    pub meaning: Option<String>,
    /// Mục đang được giới thiệu.
    pub current: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BridgeAnchor {
    pub ja: String,
    pub kana: String,
    pub vi: String,
    /// Câu do AI viết (giao diện ghi nguồn).
    pub ai_filled: bool,
    /// Từ hỗ trợ sếp chưa học trong câu, kèm cách đọc và nghĩa từ kho.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub support: Vec<crate::content::sentence::SupportWord>,
}

/// Một dòng mục tiêu hôm nay.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TodayFocus {
    pub plan_id: i64,
    pub unit_title: String,
    pub title: Option<String>,
    pub text: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(ids: &[i64], anchor: Option<&str>) -> Point {
        Point {
            title: None,
            text: format!("điểm {ids:?}"),
            item_ids: ids.to_vec(),
            anchor: anchor.map(str::to_string),
            addresses: None,
        }
    }

    #[test]
    fn the_bridge_shows_the_closest_items() {
        use crate::ai::unit_plan_schema::Relation;
        let rel = Relation {
            from: 30,
            to: 11,
            kind: "contrastive_usage".into(),
            note: "đối chiếu hai động từ".into(),
        };
        // 30 có quan hệ với 11, 40 cùng câu ví dụ, 20 chỉ đứng đầu điểm giảng.
        assert_eq!(
            closest(&[20, 40, 30], 11, &[rel], &[40, 11]),
            vec![30, 40, 20]
        );
        assert_eq!(closest(&[20, 40], 11, &[], &[]), vec![20, 40]);
    }

    #[test]
    fn the_bridge_prefers_a_point_whose_sentence_uses_the_item() {
        let points = vec![
            point(&[11], Some("a1")),     // chỉ một mục: không phải kết nối
            point(&[11, 20], None),       // kết nối, không có câu
            point(&[11, 12], Some("a2")), // câu không chứa 11
            point(&[20, 11], Some("a1")), // câu chứa 11
        ];
        let has = |k: &str| k == "a1";
        let p = best_point(&points, 11, has).unwrap();
        assert_eq!(p.item_ids, vec![20, 11]);
        // Không có câu nào chứa mục: điểm có câu đứng trước điểm không câu.
        let p = best_point(&points[..3], 11, |_| false).unwrap();
        assert_eq!(p.item_ids, vec![11, 12]);
        assert!(best_point(&points[..1], 11, has).is_none());
        assert!(best_point(&points, 99, has).is_none());
    }

    fn bitem(id: i64, kind: &str, text: &str) -> BridgeItem {
        BridgeItem {
            id,
            kind: kind.into(),
            text: text.into(),
            reading: None,
            meaning: None,
            current: false,
        }
    }

    /// Nhanxet 14/12/2026, mục 4: mỗi loại quan hệ một cách hiển thị, không dùng mũi tên cho mọi loại.
    #[test]
    fn the_bridge_layout_follows_the_relation() {
        use crate::ai::unit_plan_schema::Relation;
        let rel = |from, to, kind: &str| Relation {
            from,
            to,
            kind: kind.into(),
            note: "ghi chú đủ dài".into(),
        };
        let same = [
            bitem(1, "word", "出る"),
            bitem(2, "word", "出す"),
            bitem(3, "word", "出かける"),
        ];
        assert_eq!(
            layout_of(&same, 3, &[]),
            ("same_kanji".to_string(), Some("出".to_string()))
        );
        let pair = [bitem(1, "word", "時々"), bitem(2, "word", "あまり")];
        assert_eq!(
            layout_of(&pair, 2, &[rel(1, 2, "contrastive_usage")]).0,
            "contrast"
        );
        let gram = [bitem(1, "word", "友達"), bitem(2, "grammar", "〜と")];
        assert_eq!(layout_of(&gram, 2, &[]).0, "grammar");
        let ctx = [bitem(1, "word", "アパート"), bitem(2, "word", "いす")];
        assert_eq!(
            layout_of(&ctx, 2, &[rel(1, 2, "same_context")]).0,
            "context"
        );
    }
}
