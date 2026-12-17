//! Chấm điểm chọn bài mới theo mục tiêu (Mốc 5). Luật trong app, không gọi AI; mỗi thành phần điểm
//! được lưu làm lý do (`plan_pick.score_detail`).
//!
//! Ứng viên: từ, mẫu ngữ pháp và chữ Hán chưa học (chưa có trạng thái), còn trong dữ liệu gốc, thuộc
//! phạm vi mục tiêu, hoặc có trong tài liệu của sếp, hoặc là lỗ hổng. Mục «đã biết» không bao giờ là
//! ứng viên. Chữ Hán không có cấp JLPT riêng trong dữ liệu gốc: cấp của chữ là cấp dễ nhất của các từ
//! chứa chữ (`content::kanji_scope`); chữ đã có thẻ, và chữ là thành phần của chữ đã có thẻ (biết 休
//! thì 木), không tự mở.
//!
//! Điểm (cộng dồn):
//! - thuộc phạm vi mục tiêu: [`P_SCOPE`];
//! - cấp dễ hơn trong phạm vi được học trước: [`P_PER_EASIER_LEVEL`] mỗi bậc;
//! - từ thông dụng (cờ JMdict), chữ hay gặp (có hạng tần suất KANJIDIC2): [`P_COMMON`];
//! - chữ có trong từ sếp đang học: [`P_IN_LEARNING_WORD`];
//! - đứng sớm trong thứ tự học của cấp: tới [`P_ORDER`];
//! - có trong tài liệu của sếp: [`P_DOCUMENT`] (mục tiêu «đọc tài liệu»: [`P_DOCUMENT_GOAL`]);
//! - mở đường cho mẫu khác (là mẫu cần biết trước của chúng): [`P_PER_UNLOCK`] mỗi mẫu, tối đa
//!   [`P_UNLOCK_MAX`];
//! - lấp lỗ hổng (sai ở bài dò hoặc câu dò): [`P_GAP`].
//!
//! Chặn cứng: mẫu có mẫu cần biết trước mà sếp chưa vững (và cũng không «đã biết», «đã thuộc») thì
//! không được chọn, dù điểm cao.
//!
//! Unit (đợt 3b, `planner::units`): khi Lingora Coach đã nhóm cửa sổ vài ngày tới thành Unit, mục chưa
//! học của các Unit đi trước theo thứ tự Unit và thứ tự trong Unit (lý do lưu kèm “thuộc Unit …”); mục
//! khác theo điểm như trên. Cửa sổ là đúng các mục đứng đầu theo điểm, nên đây chỉ là đổi chỗ trong phần
//! đầu hàng chờ.

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::content::{self, LeveledItem, KIND_GRAMMAR, KIND_KANJI, KIND_WORD, LANG_JA};
use crate::memory::{self, Skill};
use crate::profile::goal::{self, Goal, GOAL_DOCUMENTS};
use crate::profile::{self, ItemState};

pub const P_SCOPE: i64 = 40;
pub const P_PER_EASIER_LEVEL: i64 = 8;
pub const P_COMMON: i64 = 15;
pub const P_ORDER: i64 = 10;
pub const P_DOCUMENT: i64 = 25;
pub const P_DOCUMENT_GOAL: i64 = 45;
pub const P_PER_UNLOCK: i64 = 5;
pub const P_UNLOCK_MAX: i64 = 20;
pub const P_GAP: i64 = 35;
pub const P_IN_LEARNING_WORD: i64 = 20;

/// Một thành phần điểm.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScorePart {
    /// `scope`, `easier_level`, `common`, `order`, `document`, `unlocks`, `gap`, `learning_word`.
    pub code: String,
    pub label: String,
    pub points: i64,
}

/// Điểm của một mục kèm các thành phần (lưu làm lý do).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScoreDetail {
    pub total: i64,
    pub parts: Vec<ScorePart>,
}

impl ScoreDetail {
    pub fn has(&self, code: &str) -> bool {
        self.parts.iter().any(|p| p.code == code)
    }

    /// Lý do đọc được cho sếp: «Thuộc phạm vi mục tiêu (N5), từ thông dụng, đứng sớm trong thứ tự học.»
    /// Điểm từng phần vẫn lưu trong `score_detail`, không đưa vào câu.
    pub fn reason(&self) -> String {
        let parts: Vec<&str> = self.parts.iter().map(|p| p.label.as_str()).collect();
        let mut s = parts.join(", ");
        if let Some(first) = s.chars().next() {
            s.replace_range(..first.len_utf8(), &first.to_uppercase().to_string());
        }
        if s.is_empty() {
            s = "Theo thứ tự học".into();
        }
        format!("{s}.")
    }
}

/// Hạng tần suất (KANJIDIC2) coi là «rất hay gặp» khi giải thích cho sếp.
pub const COMMON_KANJI_RANK: i64 = 500;

/// Một ứng viên đã chấm.
#[derive(Debug, Clone, PartialEq)]
pub struct Scored {
    pub item: LeveledItem,
    pub detail: ScoreDetail,
}

impl Scored {
    /// Chữ hiển thị: chữ viết của từ, chữ mẫu.
    pub fn text(&self) -> String {
        if self.item.kind == KIND_WORD {
            content::split_word_key(&self.item.key).0
        } else {
            self.item.key.clone()
        }
    }
}

/// Mẫu bị chặn vì mẫu cần biết trước chưa vững.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Blocked {
    pub item_id: i64,
    pub pattern: String,
    pub level: Option<i64>,
    /// Mẫu cần biết trước còn thiếu.
    pub missing: Vec<String>,
}

/// Mục coi như đã nắm (đủ làm mẫu cần biết trước): vững, «đã biết», «đã thuộc».
pub fn ready_items(conn: &Connection) -> Result<HashSet<i64>> {
    let mut ready = goal::solid_items(conn)?;
    for (id, s) in goal::all_states(conn)? {
        if matches!(s, ItemState::KnownBefore | ItemState::Mastered) {
            ready.insert(id);
        }
    }
    Ok(ready)
}

/// Dữ liệu dùng chung khi chấm (đọc một lần).
pub struct Context {
    pub goal: Goal,
    touched: HashSet<i64>,
    gaps: HashSet<i64>,
    docs: HashMap<i64, LeveledItem>,
    prereq: HashMap<i64, Vec<i64>>,
    unlocks: HashMap<i64, i64>,
    /// Mục coi như đã nắm: vững, «đã biết», «đã thuộc».
    ready: HashSet<i64>,
    items: Vec<LeveledItem>,
    keys: HashMap<i64, String>,
    levels: HashMap<i64, Option<i64>>,
    /// Chữ Hán đã có thẻ, và thành phần của các chữ đó (không tự mở).
    kanji_carded: HashSet<i64>,
    kanji_parts: HashSet<String>,
    /// Chữ Hán có trong từ đang học → chữ viết của từ đầu tiên chứa chữ.
    learning_kanji: HashMap<i64, String>,
    /// Unit đã nhóm của mục tiêu và vị trí (Unit, thứ tự trong Unit) của từng mục.
    units: Vec<super::units::Unit>,
    unit_pos: HashMap<i64, (usize, usize)>,
}

impl Context {
    pub fn load(conn: &Connection, goal: &Goal) -> Result<Self> {
        let touched = profile::touched_items(conn)?;
        let gaps = goal::gap_ids(conn)?;
        let docs: HashMap<i64, LeveledItem> = content::document_items(conn)?
            .into_iter()
            .map(|i| (i.id, i))
            .collect();
        let prereq = content::grammar::prerequisite_map(conn)?;
        let mut unlocks: HashMap<i64, i64> = HashMap::new();
        for reqs in prereq.values() {
            for r in reqs {
                *unlocks.entry(*r).or_default() += 1;
            }
        }
        let ready = ready_items(conn)?;
        let mut items = content::leveled_items(conn, LANG_JA)?;
        items.extend(content::kanji_scope(conn, LANG_JA)?);
        let keys = items.iter().map(|i| (i.id, i.key.clone())).collect();
        let levels = items.iter().map(|i| (i.id, i.level)).collect();
        let kanji_carded = memory::items_with_skill(conn, Skill::Kanji)?;
        let kanji_parts = super::known_parts(conn, &kanji_carded)?;
        let mut learning_kanji = HashMap::new();
        for w in super::learning_words(conn)? {
            let text = content::item_key(conn, w)?
                .map(|k| content::split_word_key(&k).0)
                .unwrap_or_default();
            for k in content::links_from(conn, w, content::LINK_KANJI_IN_WORD)? {
                learning_kanji.entry(k).or_insert_with(|| text.clone());
            }
        }
        let units = super::units::stored(conn, goal.id)?;
        let unit_pos = super::units::positions(&units);
        Ok(Self {
            units,
            unit_pos,
            goal: goal.clone(),
            touched,
            gaps,
            docs,
            prereq,
            unlocks,
            ready,
            items,
            keys,
            levels,
            kanji_carded,
            kanji_parts,
            learning_kanji,
        })
    }

    /// Unit đã nhóm của mục tiêu, theo thứ tự học.
    pub fn units(&self) -> &[super::units::Unit] {
        &self.units
    }

    /// Unit (chỉ số trong [`Context::units`]) và thứ tự trong Unit của một mục.
    pub fn unit_of(&self, id: i64) -> Option<(usize, usize)> {
        self.unit_pos.get(&id).copied()
    }

    /// Cấp JLPT của mục (chữ Hán: cấp dễ nhất của các từ chứa chữ); `None` khi ngoài danh sách.
    pub fn level_of(&self, id: i64) -> Option<i64> {
        self.levels.get(&id).copied().flatten()
    }

    /// Mẫu cần biết trước còn thiếu (chưa vững, chưa «đã biết», chưa «đã thuộc»).
    pub fn missing_prereqs(&self, id: i64) -> Vec<i64> {
        self.prereq
            .get(&id)
            .map(|v| {
                v.iter()
                    .copied()
                    .filter(|p| !self.ready.contains(p))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn kind_active(&self, kind: &str) -> bool {
        match kind {
            KIND_WORD => !self.goal.skips(goal::SKILL_VOCABULARY),
            KIND_GRAMMAR => !self.goal.skips(goal::SKILL_GRAMMAR),
            KIND_KANJI => !self.goal.skips(goal::SKILL_KANJI),
            _ => false,
        }
    }

    fn score(&self, it: &LeveledItem, rank_in_level: usize, level_len: usize) -> ScoreDetail {
        let mut parts = Vec::new();
        let mut push = |code: &str, label: String, points: i64| {
            if points > 0 {
                parts.push(ScorePart {
                    code: code.into(),
                    label,
                    points,
                });
            }
        };
        let floor = self.goal.floor_level();
        if self.goal.in_scope(it.level) {
            let level = it.level.unwrap_or(floor);
            push(
                "scope",
                format!("thuộc phạm vi mục tiêu (N{level})"),
                P_SCOPE,
            );
            push(
                "easier_level",
                format!("cấp dễ hơn N{floor}, học trước"),
                P_PER_EASIER_LEVEL * (level - floor),
            );
        }
        if it.kind == KIND_WORD && it.is_common {
            push("common", "từ thông dụng".into(), P_COMMON);
        }
        if it.kind == KIND_KANJI && it.is_common {
            let rank = it.sort_rank.unwrap_or(0);
            push(
                "common",
                if rank > 0 && rank <= COMMON_KANJI_RANK {
                    "chữ Hán rất hay gặp".to_string()
                } else {
                    "chữ Hán hay gặp".to_string()
                },
                P_COMMON,
            );
        }
        if let Some(word) = self
            .learning_kanji
            .get(&it.id)
            .filter(|_| it.kind == KIND_KANJI)
        {
            push(
                "learning_word",
                format!("có trong từ đang học “{word}”"),
                P_IN_LEARNING_WORD,
            );
        }
        if it.level.is_some() && level_len > 0 {
            let p = P_ORDER - (rank_in_level as i64 * P_ORDER / level_len as i64);
            push("order", "đứng sớm trong thứ tự học".into(), p);
        }
        if self.docs.contains_key(&it.id) {
            let p = if self.goal.kind == GOAL_DOCUMENTS {
                P_DOCUMENT_GOAL
            } else {
                P_DOCUMENT
            };
            push("document", "có trong tài liệu của sếp".into(), p);
        }
        if let Some(n) = self.unlocks.get(&it.id) {
            push(
                "unlocks",
                format!("mở đường cho {n} mẫu khác"),
                (P_PER_UNLOCK * n).min(P_UNLOCK_MAX),
            );
        }
        if self.gaps.contains(&it.id) {
            push(
                "gap",
                "lấp lỗ hổng (sai ở bài dò hoặc câu dò)".into(),
                P_GAP,
            );
        }
        let total = parts.iter().map(|p| p.points).sum();
        if let Some((u, _)) = self.unit_of(it.id) {
            // Thứ tự theo Unit, không cộng điểm: chỉ đổi chỗ trong phần đầu hàng chờ.
            parts.push(ScorePart {
                code: "unit".into(),
                label: format!("thuộc Unit “{}”", self.units[u].title),
                points: 0,
            });
        }
        ScoreDetail { total, parts }
    }

    /// Ứng viên một loại (`word`, `grammar` hoặc `kanji`) đã chấm, điểm cao trước; kèm mẫu bị chặn.
    pub fn candidates(&self, kind: &str) -> (Vec<Scored>, Vec<Blocked>) {
        if !self.kind_active(kind) {
            return (Vec::new(), Vec::new());
        }
        // Thứ tự trong cấp (cho điểm «đứng sớm»): danh sách đã xếp theo cấp và thứ tự học.
        let mut rank: HashMap<i64, (usize, usize)> = HashMap::new();
        let mut per_level: HashMap<Option<i64>, Vec<i64>> = HashMap::new();
        for it in self.items.iter().filter(|i| i.kind == kind) {
            per_level.entry(it.level).or_default().push(it.id);
        }
        for ids in per_level.values() {
            for (i, id) in ids.iter().enumerate() {
                rank.insert(*id, (i, ids.len()));
            }
        }
        let mut pool: Vec<&LeveledItem> = self
            .items
            .iter()
            .filter(|i| {
                i.kind == kind
                    && (self.goal.in_scope(i.level)
                        || self.docs.contains_key(&i.id)
                        || self.gaps.contains(&i.id))
            })
            .collect();
        let in_pool: HashSet<i64> = pool.iter().map(|i| i.id).collect();
        // Mục của tài liệu không có cấp JLPT (từ ngoài danh sách) cũng là ứng viên.
        pool.extend(
            self.docs
                .values()
                .filter(|d| d.kind == kind && !in_pool.contains(&d.id)),
        );
        let mut out = Vec::new();
        let mut blocked = Vec::new();
        for it in pool {
            if self.touched.contains(&it.id) {
                continue;
            }
            if kind == KIND_KANJI
                && (self.kanji_carded.contains(&it.id) || self.kanji_parts.contains(&it.key))
            {
                continue;
            }
            if kind == KIND_GRAMMAR {
                let missing = self.missing_prereqs(it.id);
                if !missing.is_empty() {
                    blocked.push(Blocked {
                        item_id: it.id,
                        pattern: it.key.clone(),
                        level: it.level,
                        missing: missing
                            .iter()
                            .map(|m| self.keys.get(m).cloned().unwrap_or_else(|| format!("#{m}")))
                            .collect(),
                    });
                    continue;
                }
            }
            let (r, n) = rank.get(&it.id).copied().unwrap_or((0, 0));
            out.push(Scored {
                item: it.clone(),
                detail: self.score(it, r, n),
            });
        }
        out.sort_by(|a, b| {
            let by_score = || {
                b.detail
                    .total
                    .cmp(&a.detail.total)
                    .then(b.item.level.unwrap_or(0).cmp(&a.item.level.unwrap_or(0)))
                    .then(a.item.sort_rank.is_none().cmp(&b.item.sort_rank.is_none()))
                    .then(a.item.sort_rank.cmp(&b.item.sort_rank))
                    .then(a.item.id.cmp(&b.item.id))
            };
            // Mục của Unit đi trước, theo Unit rồi thứ tự trong Unit; còn lại theo điểm.
            match (self.unit_of(a.item.id), self.unit_of(b.item.id)) {
                (Some(x), Some(y)) => x.cmp(&y).then_with(by_score),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => by_score(),
            }
        });
        blocked.sort_by_key(|b| (std::cmp::Reverse(b.level), b.item_id));
        (out, blocked)
    }

    /// Mục trong phạm vi chưa học (cả mẫu đang bị chặn): để tính ngày dự kiến.
    pub fn remaining(&self, kind: &str) -> usize {
        if !self.kind_active(kind) {
            return 0;
        }
        let (c, b) = self.candidates(kind);
        c.len() + b.len()
    }

    /// Như [`Context::remaining`], tách theo cấp JLPT (`None`: mục ngoài danh sách, từ tài liệu).
    pub fn remaining_by_level(&self, kind: &str) -> HashMap<Option<i64>, i64> {
        let mut out = HashMap::new();
        if self.kind_active(kind) {
            let (c, b) = self.candidates(kind);
            for l in c
                .iter()
                .map(|s| s.item.level)
                .chain(b.iter().map(|b| b.level))
            {
                *out.entry(l).or_insert(0) += 1;
            }
        }
        out
    }

    pub fn is_gap(&self, id: i64) -> bool {
        self.gaps.contains(&id)
    }

    pub fn is_document(&self, id: i64) -> bool {
        self.docs.contains_key(&id)
    }
}
