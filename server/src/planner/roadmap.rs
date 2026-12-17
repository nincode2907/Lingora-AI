//! Lộ trình (Lingora Path, Mốc 5): số thẻ mới mỗi ngày, «học thêm», ngày dự kiến đạt mục tiêu, chặng
//! 2–4 tuần, cột mốc gần nhất 3–7 ngày, các bản lộ trình kèm lý do, cảnh báo bỏ phần thi.
//!
//! Tính hoàn toàn bằng luật từ dữ liệu đã có (trạng thái mục, thẻ ôn, nhật ký, liên kết «cần biết
//! trước», lần chọn) và mục tiêu hiện hành; không gọi AI.
//!
//! Lộ trình «chốt» khi có bản đầu tiên ([`finalize`], sau khảo sát và bài dò). Trước đó (khảo sát còn
//! dở) chưa có màn hình lộ trình và bộ xếp chưa tự chọn bài mới.
//!
//! Bảng: `plan_day` (số thẻ mới của ngày), `plan_extra` («học thêm»), `plan_version` (bản lộ trình).

use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::Result;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

pub mod forecast;
pub mod living;
mod path;

pub use path::{Path, PathChapter, PathNode};

use super::prefetch;
use super::score::{Blocked, Context, Scored};
use super::{
    day_key, day_start_utc, excluded_items, local_day, quick, NEW_KANJI_PER_DAY, NEW_WORDS_PER_DAY,
};
use crate::content::{self, KIND_GRAMMAR, KIND_KANJI, KIND_WORD};
use crate::memory;
use crate::profile;
use crate::profile::goal::{self, Gap, Goal, KindCoverage, LevelCoverage};
use crate::{db, motivation};

/// Hôm nay một thẻ mới tốn khoảng chừng này lượt trả lời (ngày đầu vài lượt, cộng vài lượt ôn sát).
pub const ANSWERS_PER_NEW_CARD: i64 = 4;
/// Cả đời một thẻ (tới ngày thi, chừng một năm) tốn khoảng chừng này lượt trả lời: ~3 lượt những ngày
/// đầu (học, nhắc lại) và ~6 lượt ôn giãn dần (khoảng 1, 3, 7, 16, 35, 80 ngày, mức nhớ 90% của FSRS).
/// Dùng để ước lượng lượt ôn khi học đều, xem [`budget_cards`].
pub const STEADY_ANSWERS_PER_CARD: i64 = 9;
/// Ngày đủ thời gian (từ 15 phút) thì để dành chừng này cho một bài đọc hiểu.
pub const READING_RESERVE_MS: i64 = 180_000;
pub const READING_MIN_MINUTES: i64 = 15;
/// Số thẻ mới tối thiểu mỗi ngày (khi thẻ ôn chưa dồn quá gấp đôi thời gian có).
pub const MIN_NEW_CARDS: i64 = 2;
pub const MAX_NEW_CARDS: i64 = 60;
/// Mỗi lần bấm «học thêm» thêm chừng này mục mới cho ngày đó.
pub const EXTRA_BATCH: i64 = 5;
/// Từ lúc học hết mục mới trong phạm vi tới lúc các mục đó vững (lịch giãn ~1 tuần): ước chừng.
pub const SOLID_LAG_DAYS: i64 = 14;
/// Đủ chừng này ngày từ lúc đặt (hoặc đổi) mục tiêu hiện hành thì nhịp tính theo 7 ngày gần nhất
/// (trước đó: theo kế hoạch của mục tiêu hiện hành).
pub const PACE_WINDOW_DAYS: i64 = 7;
/// Độ dài chặng (ngày).
pub const STAGE_MIN_DAYS: i64 = 14;
pub const STAGE_MAX_DAYS: i64 = 28;
/// Cột mốc gần nhất (ngày).
pub const MILESTONE_MIN_DAYS: i64 = 3;
pub const MILESTONE_MAX_DAYS: i64 = 7;
/// Số bài kế tiếp hiện trên màn hình lộ trình.
pub const NEXT_ITEMS: usize = 10;

/// Loại lần chọn tính là «mục mới» (để đo nhịp học thật).
const INTRO_KINDS: &[&str] = &[
    super::PICK_DAILY,
    super::PICK_DAILY_GRAMMAR,
    super::PICK_LESSON,
    super::PICK_QUICK,
    super::PICK_DOCUMENT,
    super::PICK_KANJI,
];
/// Loại lần chọn tự động theo số thẻ mới của ngày.
const DAILY_KINDS: &[&str] = &[
    super::PICK_DAILY,
    super::PICK_DAILY_GRAMMAR,
    super::PICK_KANJI,
];

// ---------------------------------------------------------------------------------------------
// Số thẻ mới mỗi ngày

/// Số thẻ mới của một ngày.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DailyQuota {
    /// Có mục tiêu (không có: luật cũ, [`NEW_WORDS_PER_DAY`] từ N5 mỗi ngày).
    pub has_goal: bool,
    pub minutes: Option<i64>,
    /// Thời gian mỗi câu (mili giây), theo thời gian trả lời thật.
    pub ms_per_card: i64,
    /// Thẻ ôn (không tính thẻ mới) của ngày lúc tính.
    pub due_reviews: i64,
    pub review_minutes: i64,
    pub reading_minutes: i64,
    /// Tổng thẻ mới dự kiến.
    pub new_cards: i64,
    pub words: i64,
    pub grammar: i64,
    pub kanji: i64,
    /// Mục «học thêm» của ngày (đã cộng vào loại đã nhận suất, xem `extra_by_kind`).
    #[serde(default)]
    pub extra: i64,
    /// «Học thêm» theo loại [từ, mẫu, chữ Hán]: số mục thật sự chọn được của từng loại.
    #[serde(default)]
    pub extra_by_kind: [i64; 3],
    pub note: Option<String>,
    /// Phiên bản công thức tính suất lúc lưu ([`QUOTA_FORMULA`]). Suất đã lưu theo công thức cũ thì
    /// tính lại, không dùng tiếp.
    #[serde(default)]
    pub formula: i64,
    /// Nhịp kế hoạch mỗi ngày học [từ, mẫu, chữ Hán], có thể lẻ (0,5 mẫu là hai ngày một mẫu). `words`,
    /// `grammar`, `kanji` là phần nguyên của riêng hôm nay. Suất lưu trước khi có trường này thì toàn 0.
    #[serde(default)]
    pub rate: [f64; 3],
    /// Phần lẻ chưa giao sau hôm nay, cộng vào suất ngày học sau.
    #[serde(default)]
    pub carry: [f64; 3],
}

/// Phiên bản công thức suất mỗi ngày. Tăng khi đổi cách tính để suất đã lưu của hôm nay được tính lại
/// (2: ngân sách bền vững và chia thẻ theo phần còn lại của từng loại; 3: tính cả thời gian giới thiệu
/// mục mới; 4: thời gian giới thiệu hiệu chỉnh dần, chỉ từ lần xem đầy đủ).
pub const QUOTA_FORMULA: i64 = 5;

impl DailyQuota {
    /// Mục mới (từ + mẫu + chữ Hán) của ngày, gồm «học thêm».
    pub fn new_items(&self) -> i64 {
        self.words + self.grammar + self.kanji
    }

    /// Mục mới mỗi ngày theo kế hoạch, không tính «học thêm».
    pub fn planned_items(&self) -> i64 {
        (self.new_items() - self.extra).max(0)
    }

    /// Suất từ, mẫu, chữ Hán mỗi ngày theo kế hoạch: bỏ «học thêm» khỏi đúng loại đã nhận nó.
    pub fn planned_by_kind(&self) -> [i64; 3] {
        let mut k = [self.words, self.grammar, self.kanji];
        for (v, e) in k.iter_mut().zip(self.extra_by_kind) {
            *v = (*v - e).max(0);
        }
        k
    }

    /// Nhịp kế hoạch mỗi ngày học theo loại, có thể lẻ. Dùng cho mọi phép tính nhiều ngày: suất của riêng
    /// hôm nay có thể là 0 mẫu dù kế hoạch là hai ngày một mẫu.
    pub fn rates(&self) -> [f64; 3] {
        if self.rate.iter().any(|r| *r > 0.0) {
            self.rate
        } else {
            self.planned_by_kind().map(|n| n as f64)
        }
    }
}

fn legacy_quota(ms_per_card: i64) -> DailyQuota {
    DailyQuota {
        has_goal: false,
        minutes: None,
        ms_per_card,
        due_reviews: 0,
        review_minutes: 0,
        reading_minutes: 0,
        new_cards: NEW_WORDS_PER_DAY * 2 + NEW_KANJI_PER_DAY,
        words: NEW_WORDS_PER_DAY,
        grammar: 0,
        kanji: NEW_KANJI_PER_DAY,
        extra: 0,
        extra_by_kind: [0; 3],
        note: None,
        formula: QUOTA_FORMULA,
        rate: [NEW_WORDS_PER_DAY as f64, 0.0, NEW_KANJI_PER_DAY as f64],
        carry: [0.0; 3],
    }
}

fn minutes_of(ms: i64) -> i64 {
    (ms + 59_999) / 60_000
}

/// Thẻ ôn của ngày (không tính thẻ mới và thẻ của mục vừa chọn hôm nay): thẻ đã ôn hôm nay cộng
/// thẻ còn đến hạn tới hết ngày. Ôn bớt thẻ trong ngày không làm con số giảm.
pub fn review_load(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<i64> {
    let start = day_start_utc(today);
    let end = day_start_utc(today + Duration::days(1));
    let hidden = excluded_items(conn)?;
    let picked: HashSet<i64> = super::picks_on(conn, today)?
        .into_iter()
        .map(|p| p.item_id)
        .collect();
    let mut cards: HashSet<i64> = HashSet::new();
    for c in memory::due_cards(conn, end.max(now))? {
        if c.state != "new" && !hidden.contains(&c.item_id) && !picked.contains(&c.item_id) {
            cards.insert(c.id);
        }
    }
    for a in memory::answers_between(conn, start, end)? {
        if a.state_before != "new" && !hidden.contains(&a.item_id) && !picked.contains(&a.item_id) {
            cards.insert(a.card_id);
        }
    }
    Ok(cards.len() as i64)
}

/// Ba loại mục theo thứ tự cố định [từ, mẫu ngữ pháp, chữ Hán] (cùng thứ tự `planned_by_kind`).
const KINDS: [&str; 3] = [KIND_WORD, KIND_GRAMMAR, KIND_KANJI];

/// Tham số tính số thẻ mới của một ngày (một nơi, để ngày thật và bảng «nếu học N phút» dùng chung).
#[derive(Debug, Clone)]
struct QuotaParams {
    /// Thời gian mỗi câu (mili giây).
    spc: i64,
    /// Loại nào có suất: [từ, mẫu, chữ Hán] (không bị tạm bỏ, và kho có mục loại đó).
    on: [bool; 3],
    /// Có để dành thời gian cho bài đọc hiểu (khi đủ phút).
    reading_on: bool,
    /// Tỉ lệ chia thẻ giữa các loại do chỗ khác đặt (xem [`mix_override`]); `None` thì chia mặc định.
    mix: Option<[i64; 3]>,
    /// Thời gian giới thiệu một mục mới theo loại [từ, mẫu, chữ Hán] (đo thật, chưa đủ thì giả định).
    intro: [i64; 3],
}

/// Tỉ lệ từ : mẫu : chữ Hán do chiến lược của Coach đặt (đề xuất sếp đã duyệt, còn hạn). Không có thì
/// `None` (chia mặc định). Có thì cả suất mỗi ngày, ngày dự kiến và bảng «nếu học N phút» đổi theo.
fn mix_override(conn: &Connection, _g: &Goal) -> Result<Option<[i64; 3]>> {
    Ok(super::strategy::active_mix(conn, local_day(Utc::now()))?.map(|m| m.as_array()))
}

/// Tỉ lệ mặc định khi Coach không đặt: chia thẻ theo số thẻ còn phải học của từng loại ở cấp từ vựng
/// đang học và cấp kế tiếp, để mẫu ngữ pháp và chữ Hán đi cùng cấp với từ. Cân trên cả phạm vi (tới N2)
/// thì từ bị tụt lại: danh sách từ N5, N4 dài gấp mười danh sách mẫu N5, N4, mà phần N3, N2 của mẫu và
/// chữ Hán lại kéo tỉ lệ về phía chúng. Không còn gì để học thì `None`.
fn balanced_mix(conn: &Connection, g: &Goal) -> Result<Option<[i64; 3]>> {
    let ctx = Context::load(conn, g)?;
    let left = [KIND_WORD, KIND_GRAMMAR, KIND_KANJI].map(|k| ctx.remaining_by_level(k));
    Ok(level_mix(&left))
}

/// Phần tối thiểu của một loại còn mục trong phạm vi (phần nghìn): loại đã đi trước từ vựng chỉ chậm
/// lại chứ không dừng hẳn.
const MIN_KIND_SHARE: i64 = 40;

/// Trọng số chia thẻ [từ, mẫu, chữ Hán] từ số mục còn lại theo cấp (N5 là 5; `None` là mục tài liệu của
/// sếp, học trước nên luôn tính). Một từ hai thẻ; chữ Hán tính nửa phần, vì chữ học sau từ chứa nó và
/// nhiều chữ chỉ gặp trong từ thường viết bằng kana.
fn level_mix(left: &[HashMap<Option<i64>, i64>; 3]) -> Option<[i64; 3]> {
    let total = |k: usize| left[k].values().sum::<i64>();
    if (0..3).all(|k| total(k) == 0) {
        return None;
    }
    // Cấp dễ nhất còn từ chưa học; hết từ (hoặc tạm bỏ từ vựng) thì cân trên cả phạm vi.
    let floor = left[0]
        .iter()
        .filter(|(_, n)| **n > 0)
        .filter_map(|(l, _)| *l)
        .max()
        .map(|l| l - 1);
    let near = |k: usize| -> i64 {
        left[k]
            .iter()
            .filter(|(l, _)| match (l, floor) {
                (Some(l), Some(f)) => *l >= f,
                _ => true,
            })
            .map(|(_, n)| n)
            .sum()
    };
    let mut w = [near(0) * 4, near(1) * 2, near(2)];
    let sum: i64 = w.iter().sum();
    for (k, v) in w.iter_mut().enumerate() {
        if total(k) > 0 {
            *v = (*v).max(sum * MIN_KIND_SHARE / 1000).max(1);
        }
    }
    Some(w)
}

/// Số lượt trả lời gần nhất dùng để đo thời gian mỗi câu cho suất ngày và dự báo: đủ dài (vài tuần học)
/// để một buổi nhanh hay chậm không kéo ngày dự kiến đi nhiều tháng.
const PLAN_RESPONSE_SAMPLE: i64 = 1000;

/// Số đo lấy tới hết hôm qua: suất và ngày dự kiến của một ngày không đổi theo từng buổi trong ngày.
fn quota_params(conn: &Connection, g: &Goal, today: NaiveDate) -> Result<QuotaParams> {
    let cutoff = super::day_start_utc(today);
    let recent = memory::response_ms_before(conn, cutoff, PLAN_RESPONSE_SAMPLE)?;
    Ok(QuotaParams {
        spc: quick::seconds_per_card_ms(&recent),
        on: [
            !g.skips(goal::SKILL_VOCABULARY),
            // Chữ Hán có suất riêng, không phụ thuộc từ vựng (mục tiêu tập trung chữ Hán vẫn có chữ mới).
            !g.skips(goal::SKILL_GRAMMAR) && content::count_items(conn, KIND_GRAMMAR)? > 0,
            !g.skips(goal::SKILL_KANJI) && content::count_items(conn, KIND_KANJI)? > 0,
        ],
        reading_on: !g.skips(goal::SKILL_READING),
        mix: match mix_override(conn, g)? {
            Some(m) => Some(m),
            None => balanced_mix(conn, g)?,
        },
        intro: memory::intro_cost_before(conn, cutoff)?.ms,
    })
}

/// Số thẻ của một mục mới: từ hai thẻ (nghĩa, cách đọc), mẫu và chữ Hán một thẻ.
pub const CARDS_PER_ITEM: [i64; 3] = [2, 1, 1];

/// Thời gian giới thiệu tính bình quân cho một thẻ mới, theo cách chia thẻ giữa các loại: giới thiệu
/// một lần cho mỗi mục, một từ có hai thẻ nên phần giới thiệu của từ chia đôi.
fn intro_per_card(intro: [i64; 3], on: [bool; 3], mix: Option<[i64; 3]>) -> i64 {
    let items = split_rates(100.0, on, mix);
    let cards: f64 = (0..3).map(|k| items[k] * CARDS_PER_ITEM[k] as f64).sum();
    if cards <= 0.0 {
        return 0;
    }
    ((0..3).map(|k| items[k] * intro[k] as f64).sum::<f64>() / cards) as i64
}

/// Ngân sách thẻ mới của một ngày.
#[derive(Debug, Clone, Copy, PartialEq)]
struct CardBudget {
    /// Số thẻ mới tròn (hiện cho sếp).
    cards: i64,
    /// Số thẻ mới còn phần lẻ, để tính nhịp: làm tròn ở đây thì một giây chênh của thời gian trả lời có thể
    /// đổi ngày dự kiến cả tháng.
    exact: f64,
    review_ms: i64,
    reading_ms: i64,
    /// Thời gian còn lại sau thẻ ôn của hôm nay và bài đọc.
    left_ms: i64,
    backlog: bool,
}

/// Số thẻ mới mỗi ngày, lấy số nhỏ hơn của hai ngân sách:
/// - hôm nay: thời gian còn sau thẻ ôn đang đến hạn và bài đọc, mỗi thẻ mới tốn
///   [`ANSWERS_PER_NEW_CARD`] lượt (ngày đầu và vài lượt ôn sát) cộng phần giới thiệu `intro` (mili
///   giây bình quân mỗi thẻ, xem [`intro_per_card`]);
/// - bền vững: mỗi thẻ mới còn kéo theo các lượt ôn những ngày sau, tổng cả đời thẻ chừng
///   [`STEADY_ANSWERS_PER_CARD`] lượt. Học đều `n` thẻ mới mỗi ngày thì sau vài tuần mỗi ngày có
///   chừng `n × STEADY_ANSWERS_PER_CARD` lượt trả lời, nên phải có
///   `n × STEADY × spc ≤ (phút mỗi ngày − bài đọc)`. Người mới chưa có thẻ ôn nào thì ngân sách
///   «hôm nay» rộng giả tạo; ngân sách bền vững chặn lại để lượt ôn không dồn lên sau này.
///
/// Thẻ ôn đang dồn (quá gấp đôi thời gian có): hôm nay không thêm bài mới.
fn budget_cards(minutes: i64, reading_on: bool, spc: i64, due: i64, intro: i64) -> CardBudget {
    let budget = minutes * 60_000;
    let review_ms = due * spc;
    let reading_ms = if reading_on && minutes >= READING_MIN_MINUTES {
        READING_RESERVE_MS
    } else {
        0
    };
    let left_ms = budget - review_ms - reading_ms;
    let backlog = review_ms > 2 * budget;
    let per = |ms: i64, answers: i64| ms.max(0) as f64 / (spc * answers + intro).max(1) as f64;
    let today = per(left_ms, ANSWERS_PER_NEW_CARD);
    let steady = per(budget - reading_ms, STEADY_ANSWERS_PER_CARD);
    let mut exact = today.min(steady);
    if backlog {
        exact = exact.floor();
    } else {
        exact = exact.max(MIN_NEW_CARDS as f64);
    }
    let exact = exact.min(MAX_NEW_CARDS as f64);
    CardBudget {
        cards: exact.floor() as i64,
        exact,
        review_ms,
        reading_ms,
        left_ms,
        backlog,
    }
}

/// Làm tròn một nhịp về con số dễ nói, chỉ để hiện cho sếp (phép tính giữ phần lẻ): từ 1 trở lên thì tròn
/// nửa mục; dưới 1 thì «N ngày một mục», chậm nhất một tuần một mục.
pub fn round_rate(x: f64) -> f64 {
    if x <= 0.0 {
        0.0
    } else if x < 0.75 {
        1.0 / (1.0 / x).round().clamp(2.0, 7.0)
    } else {
        ((x * 2.0).round() / 2.0).max(1.0)
    }
}

/// Nhịp mỗi ngày học của từng loại [từ, mẫu, chữ Hán] cho `cards` thẻ mới. Có `mix` (từ : mẫu : chữ Hán)
/// thì chia theo tỉ lệ đó và giữ phần lẻ (chậm nhất một tuần một mục): làm tròn lên mỗi ngày thì loại chỉ cần nửa
/// mục (ngữ pháp) thành một mục, lấy chỗ của từ vựng suốt nhiều năm. Không có thì [`split_cards`].
fn split_rates(cards: f64, on: [bool; 3], mix: Option<[i64; 3]>) -> [f64; 3] {
    let w: [i64; 3] =
        std::array::from_fn(|i| mix.map_or(0, |m| if on[i] { m[i].max(0) } else { 0 }));
    let sum: i64 = w.iter().sum();
    if sum <= 0 {
        return split_cards(cards as i64, on).map(|n| n as f64);
    }
    let share = |i: usize| {
        let r = cards * w[i] as f64 / sum as f64;
        if r > 0.0 {
            r.max(1.0 / 7.0)
        } else {
            0.0
        }
    };
    let grammar = share(1);
    let kanji = share(2).min(NEW_KANJI_PER_DAY as f64);
    // Từ nhận phần thẻ còn lại (kể cả phần chữ Hán bị chặn trần), hai thẻ một từ.
    let words = if w[0] > 0 && cards > 0.0 {
        ((cards - grammar - kanji).max(0.0) / 2.0).max(1.0)
    } else {
        0.0
    };
    [words, grammar, kanji]
}

/// Phần nguyên giao hôm nay và phần lẻ để sang ngày học sau, từ nhịp `rate` và phần lẻ còn lại `carry`.
fn deal(rate: [f64; 3], carry: [f64; 3]) -> ([i64; 3], [f64; 3]) {
    let sum: [f64; 3] = std::array::from_fn(|k| rate[k] + carry[k]);
    // 1/3 cộng ba lần có thể ra 0,9999…: bù sai số dấu phẩy động.
    let n = sum.map(|x| (x + 1e-6).floor().max(0.0));
    (
        n.map(|x| x as i64),
        std::array::from_fn(|k| (sum[k] - n[k]).max(0.0)),
    )
}

/// Phần lẻ trước ngày đầu tiên dùng suất: mẫu ngữ pháp và chữ Hán có ngay ngày đầu, và ngày có mẫu lệch với
/// ngày có thêm từ.
const FIRST_CARRY: [f64; 3] = [0.0, 0.99, 0.99];

/// Phần lẻ để lại từ ngày gần nhất có suất trước `today`.
fn carry_before(conn: &Connection, today: NaiveDate) -> Result<[f64; 3]> {
    let last: Option<String> = conn
        .query_row(
            "SELECT quota FROM plan_day WHERE local_day < ?1 ORDER BY local_day DESC LIMIT 1",
            [day_key(today)],
            |r| r.get(0),
        )
        .optional()?;
    Ok(last
        .and_then(|q| serde_json::from_str::<DailyQuota>(&q).ok())
        .map_or(FIRST_CARRY, |q| q.carry))
}

/// «4 từ, 1 chữ Hán và 2 ngày 1 mẫu ngữ pháp»: nhịp mỗi ngày học bằng lời. Bỏ loại có nhịp 0.
pub fn rates_text([w, g, k]: [f64; 3]) -> String {
    let mut daily = Vec::new();
    let mut slow = Vec::new();
    for (r, unit) in [(w, "từ"), (k, "chữ Hán"), (g, "mẫu ngữ pháp")] {
        let r = round_rate(r);
        if r <= 0.0 {
            continue;
        }
        if r >= 1.0 {
            daily.push(format!("{} {unit}", rate_text(r)));
        } else {
            slow.push(format!("{} {unit}", rate_text(r)));
        }
    }
    match (daily.is_empty(), slow.is_empty()) {
        (true, true) => "không có mục mới".to_string(),
        (false, true) => daily.join(", "),
        (true, false) => slow.join(", "),
        (false, false) => format!("{} và {}", daily.join(", "), slow.join(", ")),
    }
}

/// Một nhịp bằng lời, đứng trước tên loại: «4», «3–4» (xen kẽ), «2 ngày 1».
pub fn rate_text(r: f64) -> String {
    let r = round_rate(r);
    if r <= 0.0 {
        "0".to_string()
    } else if r < 1.0 {
        format!("{} ngày 1", (1.0 / r).round() as i64)
    } else if r.fract() < 0.05 {
        format!("{}", r as i64)
    } else {
        format!("{}–{}", r.floor() as i64, r.ceil() as i64)
    }
}

/// Nhịp gửi cho giao diện: con số dễ nói của [`round_rate`].
pub(crate) fn show_rate<S: serde::Serializer>(r: &f64, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_f64(round_rate(*r))
}

/// Như [`show_rate`] cho cả ba loại.
pub(crate) fn show_rates<S: serde::Serializer>(r: &[f64; 3], s: S) -> Result<S::Ok, S::Error> {
    r.map(round_rate).serialize(s)
}

/// Chia `cards` thẻ mới mặc định thành số mục mỗi loại [từ, mẫu, chữ Hán]. Một từ có hai thẻ (nghĩa,
/// cách đọc), mẫu và chữ Hán một thẻ. Chữ Hán và mẫu mỗi loại một phần năm số thẻ (chữ Hán không quá
/// [`NEW_KANJI_PER_DAY`]), còn lại cho từ; loại không có suất thì phần của nó chia cho các loại còn lại.
fn split_cards(cards: i64, on: [bool; 3]) -> [i64; 3] {
    let [vocab, grammar_on, kanji_on] = on;
    let mut kanji = if kanji_on {
        (cards / 5).min(NEW_KANJI_PER_DAY)
    } else {
        0
    };
    let mut grammar = if grammar_on {
        (cards / 5).max(i64::from(cards >= 3))
    } else {
        0
    };
    let word_cards = (cards - kanji - grammar).max(0);
    let words = if vocab {
        (word_cards / 2).max(i64::from(cards > 0))
    } else {
        // Tạm bỏ từ vựng: phần của từ chia cho mẫu ngữ pháp và chữ Hán (mỗi mục một thẻ).
        match (grammar_on, kanji_on) {
            (true, true) => {
                let k = word_cards / 2;
                kanji += k;
                grammar += word_cards - k;
            }
            (true, false) => grammar += word_cards,
            (false, true) => kanji += word_cards,
            (false, false) => {}
        }
        0
    };
    [words, grammar, kanji]
}

fn compute_quota(
    conn: &Connection,
    g: &Goal,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<DailyQuota> {
    let p = quota_params(conn, g, today)?;
    let due = review_load(conn, now, today)?;
    let b = budget_cards(
        g.minutes_per_day,
        p.reading_on,
        p.spc,
        due,
        intro_per_card(p.intro, p.on, p.mix),
    );
    let rate = split_rates(b.exact, p.on, p.mix);
    let ([words, grammar, kanji], carry) = deal(rate, carry_before(conn, today)?);
    let note = if b.backlog {
        Some(format!(
            "Thẻ ôn đang dồn (khoảng {} phút, quá gấp đôi {} phút mỗi ngày): hôm nay không thêm bài mới để kịp ôn.",
            minutes_of(b.review_ms),
            g.minutes_per_day
        ))
    } else if b.left_ms <= 0 {
        Some("Thẻ ôn chiếm gần hết thời gian hôm nay: chỉ thêm ít bài mới.".to_string())
    } else {
        None
    };
    Ok(DailyQuota {
        has_goal: true,
        minutes: Some(g.minutes_per_day),
        ms_per_card: p.spc,
        due_reviews: due,
        review_minutes: minutes_of(b.review_ms),
        reading_minutes: minutes_of(b.reading_ms),
        new_cards: b.cards,
        words,
        grammar,
        kanji,
        extra: 0,
        extra_by_kind: [0; 3],
        note,
        formula: QUOTA_FORMULA,
        rate,
        carry,
    })
}

/// Phần lộ trình đã học trước (mục «học thêm» ngoài suất ngày) quy ra số ngày học theo nhịp hiện tại.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ahead {
    /// Số mục đã học trước.
    pub items: i64,
    /// Số mục mới mỗi ngày học theo kế hoạch (không tính «học thêm»).
    pub per_day: i64,
    /// `items / per_day`.
    pub days: f64,
    /// Câu cho sếp, ví dụ «bằng khoảng nửa ngày học (nhịp 10 mục mỗi ngày)».
    pub line: String,
}

/// Quy `items` mục học trước ra ngày học theo nhịp `per_day` mục mỗi ngày. Chỉ là phép quy đổi: không
/// hứa ngày hoàn thành sớm hơn (mục học trước còn phải ôn; dự báo chính thức cập nhật từ hôm sau).
pub fn ahead_of(items: i64, per_day: i64) -> Option<Ahead> {
    if items <= 0 || per_day <= 0 {
        return None;
    }
    let days = items as f64 / per_day as f64;
    // Làm tròn tới nửa ngày; dưới một phần tư ngày thì nói «chưa tới nửa ngày».
    let half = (days * 2.0).round() / 2.0;
    let amount = if days < 0.25 {
        "chưa tới nửa ngày học".to_string()
    } else if half <= 0.5 {
        "khoảng nửa ngày học".to_string()
    } else if half.fract() == 0.0 {
        format!("khoảng {} ngày học", half as i64)
    } else {
        format!("khoảng {},5 ngày học", half.trunc() as i64)
    };
    Some(Ahead {
        items,
        per_day,
        days,
        line: format!("bằng {amount} (nhịp {per_day} mục mỗi ngày)"),
    })
}

/// Phần đã học trước hôm nay (tổng các lô «học thêm» của ngày), hoặc `None`.
pub fn ahead_today(
    conn: &Connection,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Option<Ahead>> {
    let items = extra_on(conn, today)?;
    if items <= 0 {
        return Ok(None);
    }
    let per_day = daily_quota(conn, now, today)?.planned_items();
    Ok(ahead_of(items, per_day).map(|mut a| {
        a.line = format!(
            "Hôm nay sếp đã học trước {items} mục, {}. Ngày dự kiến tính lại sau khi sếp học các mục này.",
            a.line
        );
        a
    }))
}

/// Số «học thêm» của ngày.
pub fn extra_on(conn: &Connection, today: NaiveDate) -> Result<i64> {
    Ok(extra_by_kind(conn, today)?.iter().sum())
}

/// Số «học thêm» của ngày theo loại [từ, mẫu, chữ Hán].
pub fn extra_by_kind(conn: &Connection, today: NaiveDate) -> Result<[i64; 3]> {
    Ok(conn.query_row(
        "SELECT COALESCE(SUM(words), 0), COALESCE(SUM(grammar), 0), COALESCE(SUM(kanji), 0)
         FROM plan_extra WHERE local_day = ?1",
        [day_key(today)],
        |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?]),
    )?)
}

/// Số thẻ mới của ngày `today`. Có mục tiêu: tính một lần đầu ngày rồi giữ (tính lại khi mục tiêu
/// đổi); không có: luật cũ. Cộng thêm các lần «học thêm» của ngày.
pub fn daily_quota(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<DailyQuota> {
    let extra = extra_by_kind(conn, today)?;
    let mut q = match goal::current_goal(conn)? {
        None => {
            let recent = memory::recent_response_ms(conn, quick::RESPONSE_SAMPLE)?;
            legacy_quota(quick::seconds_per_card_ms(&recent))
        }
        Some(g) => {
            let stored: Option<(i64, String)> = conn
                .query_row(
                    "SELECT goal_id, quota FROM plan_day WHERE local_day = ?1",
                    [day_key(today)],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            match stored
                .filter(|(gid, _)| *gid == g.id)
                .and_then(|(_, q)| serde_json::from_str::<DailyQuota>(&q).ok())
                .filter(|q| q.formula == QUOTA_FORMULA)
            {
                Some(q) => q,
                None => {
                    let q = compute_quota(conn, &g, now, today)?;
                    conn.execute(
                        "INSERT INTO plan_day (local_day, goal_id, quota, created_at) VALUES (?1, ?2, ?3, ?4)
                         ON CONFLICT (local_day) DO UPDATE SET goal_id = excluded.goal_id,
                             quota = excluded.quota, created_at = excluded.created_at",
                        params![day_key(today), g.id, serde_json::to_string(&q)?, db::ts(now)],
                    )?;
                    q
                }
            }
        }
    };
    q.extra = extra.iter().sum();
    q.extra_by_kind = extra;
    q.words += extra[0];
    q.grammar += extra[1];
    q.kanji += extra[2];
    Ok(q)
}

/// Kết quả một lần bấm «Học thêm».
pub const EXTRA_ADDED: &str = "added";
/// Không còn mục mới nào hợp lệ (đã học hết, đã biết hết, hoặc loại còn lại đang tạm bỏ).
pub const EXTRA_NONE: &str = "none";
/// Có mục tiêu mà lộ trình chưa chốt (khảo sát và bài dò còn dở): chưa tự xếp bài mới.
pub const EXTRA_SURVEY_PENDING: &str = "survey_pending";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Extra {
    /// `added`, `none` hoặc `survey_pending`.
    pub status: &'static str,
    /// Id các mục vừa chọn thêm.
    pub added: Vec<i64>,
    /// Số mục chọn thêm theo loại [từ, mẫu, chữ Hán].
    pub by_kind: [i64; 3],
    pub message: String,
}

/// Số ứng viên còn chọn được của từng loại [từ, mẫu, chữ Hán] (cùng luật bộ xếp đang dùng).
fn available_by_kind(conn: &Connection, g: Option<&Goal>) -> Result<[i64; 3]> {
    Ok(match g {
        Some(g) => {
            let ctx = Context::load(conn, g)?;
            let n = |k: &str| ctx.candidates(k).0.len() as i64;
            [n(KIND_WORD), n(KIND_GRAMMAR), n(KIND_KANJI)]
        }
        None => {
            let touched = profile::touched_items(conn)?;
            let words = content::word_candidates(conn, content::LANG_JA, super::START_LEVEL, true)?
                .iter()
                .filter(|w| !touched.contains(&w.item_id))
                .count() as i64;
            [words, 0, 0]
        }
    })
}

/// Chia một lô «học thêm» `batch` mục cho các loại còn ứng viên: loại đang có suất mỗi ngày trước
/// (từ, mẫu, chữ Hán), rồi tới loại khác còn ứng viên; mỗi loại không quá số ứng viên của nó.
pub fn allocate_extra(batch: i64, planned: [i64; 3], available: [i64; 3]) -> [i64; 3] {
    let mut out = [0; 3];
    let mut left = batch.max(0);
    let order = (0..3)
        .filter(|&i| planned[i] > 0)
        .chain((0..3).filter(|&i| planned[i] <= 0));
    for i in order {
        let take = left.min(available[i].max(0));
        out[i] = take;
        left -= take;
    }
    out
}

fn picked_by_kind(conn: &Connection, today: NaiveDate) -> Result<[i64; 3]> {
    let mut out = [0; 3];
    for (v, kind) in out.iter_mut().zip(DAILY_KINDS) {
        *v = super::picked_kind_on(conn, today, kind)?;
    }
    Ok(out)
}

/// Mục của các lô «học thêm» hôm nay: chỗ trống thường luôn được chọn trước ([`add_extra`]), nên đó là
/// các mục chọn sau cùng của từng loại, đúng bằng số đã ghi ở `plan_extra`.
pub fn extra_item_ids(conn: &Connection, today: NaiveDate) -> Result<HashSet<i64>> {
    let extra = extra_by_kind(conn, today)?;
    let mut out = HashSet::new();
    if extra.iter().all(|n| *n <= 0) {
        return Ok(out);
    }
    let picks = super::picks_on(conn, today)?;
    for (n, kind) in extra.into_iter().zip(DAILY_KINDS) {
        out.extend(
            picks
                .iter()
                .rev()
                .filter(|p| p.kind == *kind)
                .take(n.max(0) as usize)
                .map(|p| p.item_id),
        );
    }
    Ok(out)
}

/// «Học thêm»: thêm tối đa [`EXTRA_BATCH`] mục mới cho hôm nay rồi chọn ngay, trong một giao dịch.
/// Lô chia cho các loại còn ứng viên ([`allocate_extra`]); chỉ ghi vào `plan_extra` số mục thật sự
/// chọn được, nên bấm nhiều lần khi đã hết mục không làm số thẻ mới của ngày phình ra. Lộ trình chưa
/// chốt hoặc không còn mục nào: không ghi gì, trả trạng thái rõ ràng.
pub fn add_extra(conn: &mut Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<Extra> {
    let tx = conn.transaction()?;
    let g = goal::current_goal(&tx)?;
    if g.is_some() && !finalized(&tx)? {
        return Ok(Extra {
            status: EXTRA_SURVEY_PENDING,
            added: Vec::new(),
            by_kind: [0; 3],
            message: "Lộ trình chưa chốt: làm xong khảo sát và bài dò trước khi học thêm."
                .to_string(),
        });
    }
    // Chỗ trống thường của hôm nay chọn trước, để lô «học thêm» chỉ tính phần vượt suất.
    let mut added = super::top_up_in(&tx, now, today)?;
    let quota = daily_quota(&tx, now, today)?;
    let alloc = allocate_extra(
        EXTRA_BATCH,
        quota.planned_by_kind(),
        available_by_kind(&tx, g.as_ref())?,
    );
    let total: i64 = alloc.iter().sum();
    let mut used = [0; 3];
    if total > 0 {
        tx.execute(
            "INSERT INTO plan_extra (local_day, amount, words, grammar, kanji, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                day_key(today),
                total,
                alloc[0],
                alloc[1],
                alloc[2],
                db::ts(now)
            ],
        )?;
        let row = tx.last_insert_rowid();
        let before = picked_by_kind(&tx, today)?;
        added.extend(super::top_up_in(&tx, now, today)?);
        let after = picked_by_kind(&tx, today)?;
        for i in 0..3 {
            used[i] = (after[i] - before[i]).clamp(0, alloc[i]);
        }
        let n: i64 = used.iter().sum();
        if n == 0 {
            tx.execute("DELETE FROM plan_extra WHERE id = ?1", [row])?;
        } else if used != alloc {
            tx.execute(
                "UPDATE plan_extra SET amount = ?2, words = ?3, grammar = ?4, kanji = ?5
                 WHERE id = ?1",
                params![row, n, used[0], used[1], used[2]],
            )?;
        }
    }
    tx.commit()?;
    let n: i64 = used.iter().sum();
    let (status, message) = if n > 0 {
        let mut parts = Vec::new();
        for (count, label) in used.iter().zip(["từ", "mẫu ngữ pháp", "chữ Hán"]) {
            if *count > 0 {
                parts.push(format!("{count} {label}"));
            }
        }
        // Mục «học thêm» là các mục kế tiếp của lộ trình, tức học trước phần của những ngày sau.
        let ahead = ahead_of(n, quota.planned_items())
            .map(|a| format!(" Đây là phần kế tiếp của lộ trình, {}.", a.line))
            .unwrap_or_default();
        (
            EXTRA_ADDED,
            format!(
                "Đã thêm {} để học trước hôm nay.{ahead} Ngày dự kiến tính lại sau khi sếp học các mục này.",
                parts.join(", ")
            ),
        )
    } else {
        (
            EXTRA_NONE,
            "Chưa có mục mới phù hợp để học thêm: các mục trong phạm vi đã học hoặc đã biết, hoặc đang tạm bỏ."
                .to_string(),
        )
    };
    Ok(Extra {
        status,
        added,
        by_kind: used,
        message,
    })
}

// ---------------------------------------------------------------------------------------------
// Cảnh báo bỏ phần thi

/// Một phần thi JLPT có điểm sàn và các kỹ năng của app thuộc phần đó.
struct Section {
    name: &'static str,
    skills: &'static [&'static str],
    pass_mark: &'static str,
}

/// Phần thi theo cấp. Nguồn: quy định chấm điểm công khai của JLPT (jlpt.jp, mục «Scoring»): N1–N3
/// có ba phần tính điểm, mỗi phần 0–60 điểm, điểm sàn 19; N4–N5 gộp «Kiến thức ngôn ngữ (chữ, từ
/// vựng, ngữ pháp)・Đọc hiểu» 0–120 điểm, điểm sàn 38, và «Nghe hiểu» 0–60, điểm sàn 19. Không đạt
/// điểm sàn một phần là trượt dù tổng điểm đủ. Ghi cứng ở đây; sếp nên xem lại khi quy định đổi.
fn sections(level: i64) -> Vec<Section> {
    if level >= 4 {
        vec![
            Section {
                name: "Kiến thức ngôn ngữ và Đọc hiểu",
                skills: &[
                    goal::SKILL_VOCABULARY,
                    goal::SKILL_KANJI,
                    goal::SKILL_GRAMMAR,
                    goal::SKILL_READING,
                ],
                pass_mark: "38/120",
            },
            Section {
                name: "Nghe hiểu",
                skills: &[goal::SKILL_LISTENING],
                pass_mark: "19/60",
            },
        ]
    } else {
        vec![
            Section {
                name: "Kiến thức ngôn ngữ (chữ, từ vựng, ngữ pháp)",
                skills: &[
                    goal::SKILL_VOCABULARY,
                    goal::SKILL_KANJI,
                    goal::SKILL_GRAMMAR,
                ],
                pass_mark: "19/60",
            },
            Section {
                name: "Đọc hiểu",
                skills: &[goal::SKILL_READING],
                pass_mark: "19/60",
            },
            Section {
                name: "Nghe hiểu",
                skills: &[goal::SKILL_LISTENING],
                pass_mark: "19/60",
            },
        ]
    }
}

/// Cảnh báo khi mục tiêu là thi JLPT mà sếp bỏ hẳn một phần thi có điểm sàn. Mục tiêu khác: rỗng.
pub fn exam_warnings(g: &Goal) -> Vec<String> {
    if g.kind != goal::GOAL_JLPT {
        return Vec::new();
    }
    let level = g.floor_level();
    sections(level)
        .into_iter()
        .filter(|s| s.skills.iter().all(|k| g.skips(k)))
        .map(|s| {
            format!(
                "Sếp đang bỏ hẳn phần thi “{}” của N{level}. Phần này có điểm sàn {}: không đạt điểm sàn một phần là trượt dù tổng điểm đủ.",
                s.name, s.pass_mark
            )
        })
        .collect()
}

/// Ghi chú về kỹ năng (không phải cảnh báo): bỏ một phần của phần thi, phần app chưa có bài luyện.
pub fn skill_notes(g: &Goal) -> Vec<String> {
    let mut out = Vec::new();
    if g.kind == goal::GOAL_JLPT {
        for s in sections(g.floor_level()) {
            let skipped: Vec<&str> = s
                .skills
                .iter()
                .filter(|k| g.skips(k))
                .filter_map(|k| goal::skill_label(k))
                .collect();
            if !skipped.is_empty() && skipped.len() < s.skills.len() {
                out.push(format!(
                    "Tạm bỏ {} sẽ mất điểm ở phần “{}”.",
                    skipped.join(", "),
                    s.name
                ));
            }
        }
        if !g.skips(goal::SKILL_LISTENING) {
            out.push("App chưa có bài luyện nghe: phần Nghe hiểu cần luyện ngoài app.".to_string());
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Nhịp học và ngày dự kiến

/// Mục từng được chọn làm bài mới (các loại [`INTRO_KINDS`]).
fn introduced_items(conn: &Connection) -> Result<HashSet<i64>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT DISTINCT item_id FROM plan_pick WHERE kind IN ({})",
        INTRO_KINDS
            .iter()
            .map(|k| format!("'{k}'"))
            .collect::<Vec<_>>()
            .join(", ")
    ))?;
    let rows = stmt.query_map([], |r| r.get::<_, i64>(0))?;
    let mut out = HashSet::new();
    for row in rows {
        out.insert(row?);
    }
    Ok(out)
}

/// Số mục mới thật sự học mỗi ngày trong khoảng [from, to]: mục được chọn làm bài mới, tính vào ngày
/// của lượt trả lời đầu tiên. Mục mới chỉ được xếp (mở Hôm nay rồi thoát) mà chưa trả lời thì không
/// tính.
pub fn introduced_by_day(
    conn: &Connection,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<BTreeMap<NaiveDate, i64>> {
    let intro = introduced_items(conn)?;
    let mut out = BTreeMap::new();
    for (id, at) in memory::first_answer_by_item(conn)? {
        let d = local_day(at);
        if d >= from && d <= to && intro.contains(&id) {
            *out.entry(d).or_insert(0) += 1;
        }
    }
    Ok(out)
}

/// Nhịp học: số mục mới mỗi ngày dùng để tính ngày dự kiến.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pace {
    pub per_day: f64,
    /// `planned` (theo kế hoạch của mục tiêu hiện hành, chưa đủ 7 ngày học thật từ lúc đặt hoặc đổi)
    /// hoặc `observed` (7 ngày gần nhất).
    pub basis: String,
    pub planned: i64,
    pub observed: f64,
}

/// Nhịp học. Tính từ ngày đặt mục tiêu hiện hành (`g.created_at`): đổi mục tiêu hoặc số phút thì nhịp
/// theo kế hoạch mới ngay, không giữ nhịp của ngân sách cũ.
pub fn pace(conn: &Connection, g: &Goal, quota: &DailyQuota, today: NaiveDate) -> Result<Pace> {
    let planned = quota.planned_items().max(1);
    let start = db::parse_ts(&g.created_at)
        .map(local_day)
        .unwrap_or(today)
        .min(today);
    let days = (today - start).num_days() + 1;
    if days >= PACE_WINDOW_DAYS {
        let from = today - Duration::days(PACE_WINDOW_DAYS - 1);
        let n: i64 = introduced_by_day(conn, from, today)?.values().sum();
        let observed = n as f64 / PACE_WINDOW_DAYS as f64;
        return Ok(Pace {
            per_day: observed,
            basis: "observed".into(),
            planned,
            observed,
        });
    }
    let n: i64 = introduced_by_day(conn, start, today)?.values().sum();
    let observed = n as f64 / days as f64;
    Ok(Pace {
        per_day: quota.rates().iter().sum::<f64>().max(1.0),
        basis: "planned".into(),
        planned,
        observed,
    })
}

/// Ngày dự kiến đạt mục tiêu.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Eta {
    /// Mục trong phạm vi chưa học (từ, mẫu, chữ Hán).
    pub remaining_words: usize,
    pub remaining_grammar: usize,
    pub remaining_kanji: usize,
    /// Ngày học hết mục mới trong phạm vi: cũng là ngày kết thúc của chặng cuối và của chương cuối
    /// trên lộ trình (cùng một lịch, xem [`Schedule`]).
    pub intro_done: Option<NaiveDate>,
    /// Ngày dự kiến đạt mục tiêu: `intro_done` cộng [`Eta::solid_lag_days`] ngày để các mục vững.
    pub date: Option<NaiveDate>,
    /// Số ngày cộng thêm từ lúc học hết tới lúc vững ([`SOLID_LAG_DAYS`]).
    pub solid_lag_days: i64,
    pub note: String,
    /// Có ngày thi: có kịp không.
    pub fits_exam: Option<bool>,
}

/// Số từ, mẫu, chữ Hán mới hôm nay còn chọn được: suất từng loại trừ số đã chọn của loại đó (cùng
/// cách bộ xếp tính chỗ trống khi chọn bài mới).
fn today_rooms(conn: &Connection, quota: &DailyQuota, today: NaiveDate) -> Result<[i64; 3]> {
    let mut out = [quota.words, quota.grammar, quota.kanji];
    for (room, kind) in out.iter_mut().zip(DAILY_KINDS) {
        *room = (*room - super::picked_kind_on(conn, today, kind)?).max(0);
    }
    Ok(out)
}

/// Mục chưa học trong phạm vi.
#[derive(Debug, Clone)]
struct PoolItem {
    id: i64,
    level: Option<i64>,
    /// Chữ hiển thị (chữ viết của từ, mẫu, chữ Hán).
    text: String,
    gap: bool,
    doc: bool,
}

/// Mục chưa học, theo từng loại [từ, mẫu, chữ Hán], đúng thứ tự bộ xếp sẽ giao. Mẫu đang chờ mẫu cần
/// biết trước xếp sau mẫu đã mở (mở dần khi mẫu kia vững).
struct Pool {
    order: [Vec<PoolItem>; 3],
}

impl Pool {
    fn load(ctx: &Context) -> Self {
        let item = |s: Scored| PoolItem {
            id: s.item.id,
            level: s.item.level,
            gap: ctx.is_gap(s.item.id),
            doc: ctx.is_document(s.item.id),
            text: s.text(),
        };
        let (words, _) = ctx.candidates(KIND_WORD);
        let (grammar, blocked) = ctx.candidates(KIND_GRAMMAR);
        let (kanji, _) = ctx.candidates(KIND_KANJI);
        let mut grammar: Vec<PoolItem> = grammar.into_iter().map(item).collect();
        grammar.extend(blocked.into_iter().map(|b| PoolItem {
            id: b.item_id,
            level: b.level,
            gap: ctx.is_gap(b.item_id),
            doc: ctx.is_document(b.item_id),
            text: b.pattern,
        }));
        Self {
            order: [
                words.into_iter().map(item).collect(),
                grammar,
                kanji.into_iter().map(item).collect(),
            ],
        }
    }

    fn counts(&self) -> [usize; 3] {
        [
            self.order[0].len(),
            self.order[1].len(),
            self.order[2].len(),
        ]
    }
}

/// Lịch học dự kiến: ngày học của từng mục chưa học. Một lịch duy nhất cho ngày dự kiến, chặng và
/// chương trên lộ trình: ngày học hết là ngày của mục cuối cùng, và cũng là ngày kết thúc của chặng
/// cuối. Lịch lấy từ mô phỏng lịch ôn FSRS, cùng bộ tính với dự báo tích lũy (Forecast Engine).
#[derive(Clone)]
struct Schedule {
    /// Theo từng loại, cùng thứ tự với [`Pool::order`]; `None` khi loại không có suất mỗi ngày.
    days: [Vec<Option<i64>>; 3],
}

impl Schedule {
    /// Lịch từ một lần mô phỏng ([`forecast::Basis::plan_run`]): mục thứ `j` của loại `k` học vào ngày
    /// đầu tiên mô phỏng đã học quá `j` mục của loại đó. Mô phỏng không học hết thì mục còn lại không
    /// có ngày.
    fn from_run(counts: [usize; 3], introduced: &[[i64; 3]]) -> Self {
        Self {
            days: std::array::from_fn(|k| {
                let mut out = Vec::with_capacity(counts[k]);
                let mut d = 0usize;
                for j in 0..counts[k] {
                    while d < introduced.len() && introduced[d][k] <= j as i64 {
                        d += 1;
                    }
                    out.push((d < introduced.len()).then_some(d as i64));
                }
                out
            }),
        }
    }

    /// Ngày của mục cuối cùng (muộn nhất); `None` khi không có mục nào.
    fn last(&self) -> Option<i64> {
        self.days.iter().flatten().flatten().copied().max()
    }

    /// Số mục mỗi loại không có ngày (loại không có suất mỗi ngày, hoặc mô phỏng chưa học tới).
    fn unscheduled(&self) -> [usize; 3] {
        std::array::from_fn(|k| self.days[k].iter().filter(|d| d.is_none()).count())
    }
}

fn eta(g: &Goal, plan: &Plan, pace: &Pace, today: NaiveDate) -> Eta {
    let (pool, sched, input) = (&plan.pool, &plan.sched, &plan.input);
    let counts = pool.counts();
    let [rw, rg, rk] = counts;
    let remaining = rw + rg + rk;
    let kind_names = ["từ", "mẫu", "chữ Hán"];
    let no_quota: Vec<String> = counts
        .iter()
        .enumerate()
        .filter(|(k, left)| **left > 0 && input.new_per_day[*k] <= 0.0)
        .map(|(k, left)| format!("{left} {}", kind_names[k]))
        .collect();
    let (intro_done, date, note) = if remaining == 0 {
        (
            Some(today),
            Some(today + Duration::days(SOLID_LAG_DAYS)),
            "Đã bắt đầu học mọi mục trong phạm vi; ước thêm khoảng 2 tuần để các mục vững."
                .to_string(),
        )
    } else if !no_quota.is_empty() {
        (
            None,
            None,
            format!(
                "Chưa ước được: còn {} chưa học trong phạm vi nhưng số phút mỗi ngày chưa đủ chỗ cho loại này (suất mỗi ngày bằng 0). Tăng số phút mỗi ngày hoặc tạm bỏ kỹ năng đó.",
                no_quota.join(", ")
            ),
        )
    } else if sched.last().is_none() || sched.unscheduled().iter().any(|n| *n > 0) {
        (
            None,
            None,
            format!(
                "Chưa ước được: với {} phút mỗi ngày học, mô phỏng {} năm vẫn chưa học hết phạm vi (thẻ ôn chiếm gần hết thời gian). Tăng số phút mỗi ngày hoặc thu hẹp phạm vi.",
                input.minutes,
                forecast::MAX_PLAN_DAYS / 365
            ),
        )
    } else {
        let done = today + Duration::days(sched.last().unwrap_or(0));
        let observed = if pace.basis == "observed" {
            format!(
                " Nhịp thật 7 ngày gần nhất: {:.1} mục mới mỗi ngày.",
                pace.per_day
            )
        } else {
            String::new()
        };
        (
            Some(done),
            Some(done + Duration::days(SOLID_LAG_DAYS)),
            format!(
                "Còn {rw} từ, {rg} mẫu và {rk} chữ Hán chưa học trong phạm vi. Mô phỏng lịch ôn FSRS, cùng bộ tính với dự báo một năm ({} phút mỗi ngày học, {} ngày mỗi tuần, tỉ lệ nhớ {}%, mỗi lượt khoảng {} giây; thẻ đến hạn ôn trước, mục mới học trong thời gian còn lại), cho thấy học hết vào {}, cộng khoảng 2 tuần để vững.{observed} Danh sách JLPT là của cộng đồng nên tổng số mục có thể lệch.",
                input.minutes,
                forecast::days_text(input.days_per_week),
                (input.recall * 100.0).round() as i64,
                (input.ms_per_card as f64 / 1000.0).round() as i64,
                done.format("%d/%m/%Y")
            ),
        )
    };
    let fits_exam = match (g.exam_date, date) {
        (Some(exam), Some(d)) => Some(d <= exam),
        (Some(_), None) => Some(false),
        _ => None,
    };
    Eta {
        remaining_words: rw,
        remaining_grammar: rg,
        remaining_kanji: rk,
        intro_done,
        date,
        solid_lag_days: SOLID_LAG_DAYS,
        note,
        fits_exam,
    }
}

/// Mọi thứ phụ thuộc lịch học, tính một lần từ một bộ xếp: mục chưa học, chỗ hôm nay, lịch (từ mô
/// phỏng) và đầu vào của mô phỏng đó.
struct Plan {
    pool: Pool,
    rooms: [i64; 3],
    sched: Schedule,
    input: forecast::SimInput,
}

impl Plan {
    fn load(
        conn: &Connection,
        ctx: &Context,
        quota: &DailyQuota,
        basis: &forecast::Basis,
        today: NaiveDate,
    ) -> Result<Self> {
        let pool = Pool::load(ctx);
        let rooms = today_rooms(conn, quota, today)?;
        let (input, run) = basis.plan_run(basis.goal.minutes_per_day);
        let sched = Schedule::from_run(pool.counts(), &run.introduced);
        Ok(Self {
            pool,
            rooms,
            sched,
            input,
        })
    }
}

/// Ngày dự kiến đạt mục tiêu hiện hành (cho lần rà hằng tuần); `None` khi chưa có mục tiêu hoặc chưa
/// ước được.
pub fn roadmap_eta(
    conn: &Connection,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Option<NaiveDate>> {
    let Some(g) = goal::current_goal(conn)? else {
        return Ok(None);
    };
    let quota = daily_quota(conn, now, today)?;
    let ctx = Context::load(conn, &g)?;
    let pace = pace(conn, &g, &quota, today)?;
    let basis = forecast::Basis::from_ctx(conn, g.clone(), &ctx, now)?;
    let plan = Plan::load(conn, &ctx, &quota, &basis, today)?;
    Ok(eta(&g, &plan, &pace, today).date)
}

// ---------------------------------------------------------------------------------------------
// Bảng «nếu học N phút mỗi ngày»

/// Mốc phút mỗi ngày của bảng.
pub const SIM_MINUTES: [i64; 5] = [15, 30, 45, 60, 90];

/// Một dòng của bảng «nếu học N phút mỗi ngày».
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SimOption {
    pub minutes: i64,
    /// Số mục mới mỗi ngày theo kế hoạch: từ, mẫu, chữ Hán (có thể lẻ).
    #[serde(serialize_with = "show_rate")]
    pub words: f64,
    #[serde(serialize_with = "show_rate")]
    pub grammar: f64,
    #[serde(serialize_with = "show_rate")]
    pub kanji: f64,
    pub per_day: f64,
    /// Ngày học hết và ngày dự kiến đạt mục tiêu (cộng [`SOLID_LAG_DAYS`]); `None` khi chưa ước được.
    pub intro_done: Option<NaiveDate>,
    pub date: Option<NaiveDate>,
    /// Có ngày thi: số ngày dự kiến đạt mục tiêu sớm hơn ngày thi (âm: muộn hơn).
    pub slack_days: Option<i64>,
    /// Là số phút mục tiêu hiện hành.
    pub current: bool,
}

/// Bảng ước ngày đạt mục tiêu theo số phút mỗi ngày, máy chủ tính bằng cùng bộ mô phỏng lịch ôn của
/// Lộ trình và dự báo ([`forecast::Basis::plan_run`]) để giao diện chỉ hiển thị, không tự tính lại.
/// Không đổi mục tiêu.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Simulator {
    pub options: Vec<SimOption>,
    pub exam_date: Option<NaiveDate>,
}

fn simulator(g: &Goal, basis: &forecast::Basis, plan: &Plan, today: NaiveDate) -> Simulator {
    let counts = plan.pool.counts();
    let remaining: usize = counts.iter().sum();
    let mut minutes: Vec<i64> = SIM_MINUTES.to_vec();
    if !minutes.contains(&g.minutes_per_day) {
        minutes.push(g.minutes_per_day);
        minutes.sort_unstable();
    }
    // Dòng của mục tiêu hiện hành dùng đúng lần mô phỏng của Lộ trình, nên trùng ngày dự kiến; dòng
    // khác chạy cùng bộ mô phỏng với số phút đó, song song (mỗi lần là một mô phỏng nhiều năm).
    let others: HashMap<i64, ([f64; 3], Schedule)> = std::thread::scope(|sc| {
        let handles: Vec<_> = minutes
            .iter()
            .copied()
            .filter(|m| *m != g.minutes_per_day)
            .map(|m| {
                sc.spawn(move || {
                    let (input, run) = basis.plan_run(m);
                    (
                        m,
                        (
                            input.new_per_day,
                            Schedule::from_run(counts, &run.introduced),
                        ),
                    )
                })
            })
            .collect();
        handles.into_iter().filter_map(|h| h.join().ok()).collect()
    });
    let options = minutes
        .into_iter()
        .filter_map(|m| {
            let current = m == g.minutes_per_day;
            let (planned, last) = if current {
                (plan.input.new_per_day, plan.sched.clone())
            } else {
                others.get(&m)?.clone()
            };
            let intro_done = if remaining == 0 {
                Some(today)
            } else if (0..3).any(|k| counts[k] > 0 && planned[k] <= 0.0)
                || last.unscheduled().iter().any(|n| *n > 0)
            {
                None
            } else {
                last.last().map(|d| today + Duration::days(d))
            };
            let date = intro_done.map(|d| d + Duration::days(SOLID_LAG_DAYS));
            Some(SimOption {
                minutes: m,
                words: planned[0],
                grammar: planned[1],
                kanji: planned[2],
                per_day: (planned.iter().sum::<f64>() * 10.0).round() / 10.0,
                intro_done,
                date,
                slack_days: g.exam_date.zip(date).map(|(exam, d)| (exam - d).num_days()),
                current,
            })
        })
        .collect();
    Simulator {
        options,
        exam_date: g.exam_date,
    }
}

// ---------------------------------------------------------------------------------------------
// Chặng và cột mốc

/// Một chặng 2–4 tuần (lưu trong bản lộ trình).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StagePlan {
    pub name: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
    /// Mục của chặng theo thứ tự dự kiến học.
    pub items: Vec<i64>,
}

/// Ghép các loại (danh sách id, số mục mỗi ngày) theo tỉ lệ số mục mới mỗi ngày của từng loại, giữ
/// thứ tự trong từng loại. Loại có tỉ lệ 0 xếp sau cùng.
fn merge_order(lists: &[(Vec<i64>, i64)]) -> Vec<i64> {
    let total: usize = lists.iter().map(|(l, _)| l.len()).sum();
    let mut idx = vec![0usize; lists.len()];
    let mut out = Vec::with_capacity(total);
    while out.len() < total {
        let key = |i: usize| -> (u8, f64) {
            let w = lists[i].1;
            if w > 0 {
                (0, (idx[i] as f64 + 1.0) / w as f64)
            } else {
                (1, idx[i] as f64)
            }
        };
        let pick = (0..lists.len())
            .filter(|&i| idx[i] < lists[i].0.len())
            .min_by(|&a, &b| {
                let (ka, kb) = (key(a), key(b));
                ka.0.cmp(&kb.0).then(ka.1.total_cmp(&kb.1)).then(a.cmp(&b))
            });
        let Some(i) = pick else { break };
        out.push(lists[i].0[idx[i]]);
        idx[i] += 1;
    }
    out
}

/// Cấp chiếm từ 20% số mục của chặng trở lên được nêu trong tên chặng.
const STAGE_LEVEL_SHARE_PCT: usize = 20;

/// Tên chặng đúng với nội dung: một cấp chiếm gần hết thì gọi theo cấp đó; chặng trộn nhiều cấp
/// (các loại mục tiến theo nhịp riêng nên hay xảy ra) thì nêu các cấp đang có, không gọi theo cấp đa số.
fn stage_name(ctx: &Context, pool: &HashMap<i64, &PoolItem>, items: &[i64], floor: i64) -> String {
    if items.is_empty() {
        return "Ôn và củng cố".to_string();
    }
    let n = items.len();
    let gaps = items.iter().filter(|i| ctx.is_gap(**i)).count();
    let docs = items.iter().filter(|i| ctx.is_document(**i)).count();
    let mut levels: BTreeMap<i64, usize> = BTreeMap::new();
    for i in items {
        if let Some(l) = pool
            .get(i)
            .and_then(|p| p.level)
            .or_else(|| ctx.level_of(*i))
        {
            *levels.entry(l).or_default() += 1;
        }
    }
    // Cấp dễ trước (N5 trước N4).
    let shown: Vec<i64> = levels
        .iter()
        .rev()
        .filter(|(_, c)| **c * 100 >= STAGE_LEVEL_SHARE_PCT * n)
        .map(|(l, _)| *l)
        .collect();
    let list = match shown.as_slice() {
        [] => None,
        [a] => Some(format!("N{a}")),
        [init @ .., last] => Some(format!(
            "{} và N{last}",
            init.iter()
                .map(|l| format!("N{l}"))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    };
    if gaps * 2 >= n {
        format!(
            "Lấp lỗ hổng {}",
            list.unwrap_or_else(|| format!("N{floor}"))
        )
    } else if docs * 2 >= n {
        "Từ và mẫu trong tài liệu của sếp".to_string()
    } else {
        match (shown.as_slice(), list) {
            ([5], _) if floor < 5 => "Củng cố nền tảng N5".to_string(),
            ([l], _) if *l == floor => format!("Trọng tâm N{l}"),
            ([l], _) => format!("Mở rộng N{l}"),
            (_, Some(list)) => format!("Học {list}"),
            (_, None) => "Mục ngoài danh sách JLPT".to_string(),
        }
    }
}

/// Dựng chặng cho phần còn lại của lộ trình, từ hôm nay, theo đúng [`Schedule`] mà ngày dự kiến dùng:
/// mỗi chặng 14–28 ngày, mục vào chặng theo ngày học của nó, nên chặng cuối kết thúc đúng ngày học hết.
fn build_stages(plan: &Plan, ctx: &Context, today: NaiveDate) -> Vec<StagePlan> {
    let Some(last) = plan.sched.last() else {
        return Vec::new();
    };
    let total_days = last + 1;
    let n = ((total_days + STAGE_MAX_DAYS - 1) / STAGE_MAX_DAYS).max(1);
    let len = ((total_days + n - 1) / n).max(STAGE_MIN_DAYS);
    let end_cap = today + Duration::days(last);
    let info: HashMap<i64, &PoolItem> = plan
        .pool
        .order
        .iter()
        .flatten()
        .map(|p| (p.id, p))
        .collect();
    // Mục có ngày, theo (ngày, loại, thứ tự trong loại).
    let mut dated: Vec<(i64, usize, usize, i64)> = Vec::new();
    for (k, list) in plan.pool.order.iter().enumerate() {
        for (j, item) in list.iter().enumerate() {
            if let Some(d) = plan.sched.days[k][j] {
                dated.push((d, k, j, item.id));
            }
        }
    }
    dated.sort_unstable();
    let floor = ctx.goal.floor_level();
    let mut stages = Vec::new();
    let mut idx = 0usize;
    let mut s = 0i64;
    while idx < dated.len() {
        let mut items = Vec::new();
        while idx < dated.len() && dated[idx].0 < (s + 1) * len {
            items.push(dated[idx].3);
            idx += 1;
        }
        let start = today + Duration::days(s * len);
        stages.push(StagePlan {
            name: stage_name(ctx, &info, &items, floor),
            start,
            end: (start + Duration::days(len - 1)).min(end_cap),
            items,
        });
        s += 1;
    }
    stages
}

/// Số mục của một chặng theo cấp JLPT.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StageLevel {
    pub level: i64,
    pub words: usize,
    pub grammar: usize,
    pub kanji: usize,
}

/// Một chặng như màn hình cần: tên, ngày, tiến độ (số mục của chặng đã học thật — có lượt trả lời —
/// hoặc đã xác nhận biết, đã thuộc, đã bỏ; mục chỉ mới được xếp thì chưa tính).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StageView {
    pub index: usize,
    pub name: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
    pub words_total: usize,
    pub words_done: usize,
    pub grammar_total: usize,
    pub grammar_done: usize,
    pub kanji_total: usize,
    pub kanji_done: usize,
    /// Số mục theo cấp JLPT (cấp dễ trước): chặng trộn nhiều cấp thì ở đây nói rõ từng cấp.
    pub levels: Vec<StageLevel>,
    pub current: bool,
    pub done: bool,
}

/// Cột mốc gần nhất (3–7 ngày).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Milestone {
    pub title: String,
    pub stage: String,
    pub days: i64,
    pub due: NaiveDate,
    pub words: usize,
    pub grammar: usize,
    pub kanji: usize,
}

/// Mục coi là «đã làm» trong chặng: có lượt trả lời, hoặc trạng thái «đã biết», «đã thuộc», «bỏ».
fn resolved_items(conn: &Connection) -> Result<HashSet<i64>> {
    let mut out: HashSet<i64> = memory::first_answer_by_item(conn)?.into_keys().collect();
    for (id, st) in goal::all_states(conn)? {
        if st != profile::ItemState::Learning {
            out.insert(id);
        }
    }
    Ok(out)
}

/// Chặng của bản lộ trình đã lưu kèm tiến độ hiện tại. Ngày của các chặng còn mục chưa học lấy lại
/// từ lịch hiện hành (cùng lịch với ngày dự kiến), nên chặng cuối kết thúc đúng ngày học hết kể cả khi
/// nhịp học đã đổi từ lúc lưu bản.
fn stage_views(
    conn: &Connection,
    ctx: &Context,
    stages: &[StagePlan],
    plan: &Plan,
    today: NaiveDate,
) -> Result<Vec<StageView>> {
    let touched = resolved_items(conn)?;
    let kinds = content::item_kinds(conn)?;
    let mut day_of_item: HashMap<i64, i64> = HashMap::new();
    for (k, list) in plan.pool.order.iter().enumerate() {
        for (j, item) in list.iter().enumerate() {
            if let Some(d) = plan.sched.days[k][j] {
                day_of_item.insert(item.id, d);
            }
        }
    }
    let intro_done = plan.sched.last();
    let mut views = Vec::new();
    let mut current_set = false;
    for (i, s) in stages.iter().enumerate() {
        let (mut wt, mut wd, mut gt, mut gd, mut kt, mut kd) = (0, 0, 0, 0, 0, 0);
        let mut left = Vec::new();
        let mut levels: BTreeMap<i64, [usize; 3]> = BTreeMap::new();
        for id in &s.items {
            let done = touched.contains(id);
            let slot = match kinds.get(id).map(String::as_str) {
                Some(KIND_WORD) => {
                    wt += 1;
                    wd += usize::from(done);
                    0
                }
                Some(KIND_GRAMMAR) => {
                    gt += 1;
                    gd += usize::from(done);
                    1
                }
                Some(KIND_KANJI) => {
                    kt += 1;
                    kd += usize::from(done);
                    2
                }
                _ => continue,
            };
            if let Some(l) = ctx.level_of(*id) {
                levels.entry(l).or_default()[slot] += 1;
            }
            if !done {
                left.push(*id);
            }
        }
        let done = left.is_empty();
        let current = !done && !current_set;
        current_set |= current;
        let (mut start, mut end) = (s.start, s.end);
        let ahead: Vec<i64> = left
            .iter()
            .filter_map(|id| day_of_item.get(id).copied())
            .collect();
        if let (Some(lo), Some(hi)) = (ahead.iter().min(), ahead.iter().max()) {
            if wd + gd + kd == 0 {
                start = today + Duration::days(*lo);
            }
            end = today + Duration::days(*hi);
        }
        if !done && i + 1 == stages.len() {
            if let Some(d) = intro_done {
                end = end.max(today + Duration::days(d));
            }
        }
        views.push(StageView {
            index: i,
            name: s.name.clone(),
            start,
            end: end.max(start),
            words_total: wt,
            words_done: wd,
            grammar_total: gt,
            grammar_done: gd,
            kanji_total: kt,
            kanji_done: kd,
            levels: levels
                .into_iter()
                .rev()
                .map(|(level, [words, grammar, kanji])| StageLevel {
                    level,
                    words,
                    grammar,
                    kanji,
                })
                .collect(),
            current,
            done,
        });
    }
    Ok(views)
}

/// Cột mốc gần nhất: nút học đang ở trên đường (3–7 ngày).
fn milestone(path: &Path, today: NaiveDate) -> Option<Milestone> {
    let ch = path.chapters.get(path.current_chapter?)?;
    let node = ch
        .nodes
        .iter()
        .find(|n| Some(&n.id) == path.current_node.as_ref())?;
    let due = node.end.unwrap_or(today).max(today);
    let days = ((due - today).num_days() + 1).clamp(MILESTONE_MIN_DAYS, MILESTONE_MAX_DAYS);
    let (words, grammar, kanji) = (node.words, node.grammar, node.kanji);
    let mut parts = Vec::new();
    if words > 0 {
        parts.push(format!("{words} từ"));
    }
    if grammar > 0 {
        parts.push(format!("{grammar} mẫu ngữ pháp"));
    }
    if kanji > 0 {
        parts.push(format!("{kanji} chữ Hán"));
    }
    let what = match parts.len() {
        0 => "0 mục".to_string(),
        1 => parts.remove(0),
        _ => {
            let last = parts.pop().unwrap_or_default();
            format!("{} và {last}", parts.join(", "))
        }
    };
    Some(Milestone {
        title: format!("Học {what} của “{}”", node.label),
        stage: ch.title.clone(),
        days,
        due: today + Duration::days(days),
        words,
        grammar,
        kanji,
    })
}

// ---------------------------------------------------------------------------------------------
// Bản lộ trình

/// Ảnh chụp lưu trong `plan_version.snapshot`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub goal_id: i64,
    pub goal_label: String,
    pub minutes_per_day: i64,
    pub eta: Option<NaiveDate>,
    pub pace_per_day: f64,
    pub words_per_day: i64,
    pub grammar_per_day: i64,
    #[serde(default)]
    pub kanji_per_day: i64,
    pub stages: Vec<StagePlan>,
    /// Bài kế tiếp lúc lập (id).
    pub next_items: Vec<i64>,
    pub warnings: Vec<String>,
}

/// Một bản lộ trình (không kèm danh sách mục của chặng).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VersionView {
    pub id: i64,
    pub created_at: String,
    pub reason: String,
    pub goal_label: String,
    pub minutes_per_day: i64,
    pub eta: Option<NaiveDate>,
    pub pace_per_day: f64,
    pub stages: Vec<String>,
    pub next_items: Vec<String>,
}

fn latest_snapshot(conn: &Connection) -> Result<Option<(i64, Snapshot)>> {
    let row: Option<(i64, String)> = conn
        .query_row(
            "SELECT id, snapshot FROM plan_version ORDER BY id DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    Ok(row.and_then(|(id, s)| serde_json::from_str(&s).ok().map(|s| (id, s))))
}

/// Mọi bản lộ trình, mới trước.
pub fn versions(conn: &Connection) -> Result<Vec<VersionView>> {
    let mut stmt =
        conn.prepare("SELECT id, created_at, reason, snapshot FROM plan_version ORDER BY id DESC")?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, created_at, reason, snap) = row?;
        let Ok(s) = serde_json::from_str::<Snapshot>(&snap) else {
            continue;
        };
        let mut next = Vec::new();
        for i in &s.next_items {
            next.push(item_text(conn, *i)?);
        }
        out.push(VersionView {
            id,
            created_at,
            reason,
            goal_label: s.goal_label,
            minutes_per_day: s.minutes_per_day,
            eta: s.eta,
            pace_per_day: s.pace_per_day,
            stages: s.stages.iter().map(|x| x.name.clone()).collect(),
            next_items: next,
        });
    }
    Ok(out)
}

/// Số bản lộ trình.
pub fn version_count(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row("SELECT COUNT(*) FROM plan_version", [], |r| r.get(0))?)
}

fn item_text(conn: &Connection, id: i64) -> Result<String> {
    let key = content::item_key(conn, id)?.unwrap_or_default();
    Ok(match content::item_kind(conn, id)?.as_deref() {
        Some(KIND_WORD) => content::split_word_key(&key).0,
        Some(content::KIND_GRAMMAR) => content::grammar::display_pattern_of(conn, id, &key)?,
        _ => key,
    })
}

/// Lập (lại) lộ trình theo mục tiêu hiện hành và lưu một bản mới kèm lý do. Bản trước vẫn giữ.
/// Trả id bản mới; `None` khi chưa có mục tiêu.
pub fn save_version(
    conn: &Connection,
    reason: &str,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Option<i64>> {
    let Some(g) = goal::current_goal(conn)? else {
        return Ok(None);
    };
    let quota = daily_quota(conn, now, today)?;
    let ctx = Context::load(conn, &g)?;
    let pace = pace(conn, &g, &quota, today)?;
    let basis = forecast::Basis::from_ctx(conn, g.clone(), &ctx, now)?;
    let plan = Plan::load(conn, &ctx, &quota, &basis, today)?;
    let eta = eta(&g, &plan, &pace, today);
    let stages = build_stages(&plan, &ctx, today);
    let next = next_items(&ctx, &quota, plan.rooms, today);
    let snap = Snapshot {
        goal_id: g.id,
        goal_label: g.label(),
        minutes_per_day: g.minutes_per_day,
        eta: eta.date,
        pace_per_day: (pace.per_day * 10.0).round() / 10.0,
        words_per_day: quota.words,
        grammar_per_day: quota.grammar,
        kanji_per_day: quota.kanji,
        stages,
        next_items: next.iter().map(|(s, _)| s.item.id).collect(),
        warnings: exam_warnings(&g),
    };
    conn.execute(
        "INSERT INTO plan_version (goal_id, reason, snapshot, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![g.id, reason, serde_json::to_string(&snap)?, db::ts(now)],
    )?;
    Ok(Some(conn.last_insert_rowid()))
}

/// Lộ trình đã chốt (đã có ít nhất một bản). Có mục tiêu mà chưa chốt: khảo sát và bài dò còn dở.
pub fn finalized(conn: &Connection) -> Result<bool> {
    Ok(version_count(conn)? > 0)
}

/// Chốt lộ trình sau khảo sát và bài dò: lập bản đầu tiên theo mục tiêu hiện hành và kết quả bài dò
/// (số thẻ mới của hôm nay tính lại từ đầu). Đã chốt rồi thì giữ nguyên. Trả id bản mới nhất; `None`
/// khi chưa có mục tiêu.
pub fn finalize(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<Option<i64>> {
    if goal::current_goal(conn)?.is_none() {
        return Ok(None);
    }
    if finalized(conn)? {
        return Ok(conn.query_row("SELECT MAX(id) FROM plan_version", [], |r| r.get(0))?);
    }
    conn.execute(
        "DELETE FROM plan_day WHERE local_day = ?1",
        [day_key(today)],
    )?;
    save_version(conn, "Chốt lộ trình sau khảo sát và bài dò", now, today)
}

/// Đặt hoặc đổi mục tiêu (hoặc thời gian học): thêm phiên bản mục tiêu và tính lại số thẻ mới của hôm
/// nay. Lộ trình đã chốt thì lưu bản lộ trình mới kèm lý do (trả id bản đó); khảo sát còn dở thì chưa
/// lập bản nào (trả `None`, lộ trình chốt sau bài dò bằng [`finalize`]). Thành tựu và dữ liệu học
/// không bị đụng.
pub fn change_goal(
    conn: &Connection,
    g: &goal::NewGoal,
    reason: &str,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<std::result::Result<Option<i64>, String>> {
    if let Err(e) = goal::add_goal(conn, g, reason, now)? {
        return Ok(Err(e));
    }
    conn.execute(
        "DELETE FROM plan_day WHERE local_day = ?1",
        [day_key(today)],
    )?;
    if !finalized(conn)? {
        return Ok(Ok(None));
    }
    Ok(Ok(save_version(conn, reason, now, today)?))
}

/// Bài kế tiếp: các mục bộ xếp sẽ chọn tới đây, tối đa [`NEXT_ITEMS`], kèm ngày dự kiến. Đứng đầu là
/// các mục hôm nay còn chọn (`rooms`: chỗ còn lại của từ, mẫu, chữ Hán, như bộ xếp lấy mục điểm cao
/// nhất từng loại), sau đó các mục ghép theo số mục mới mỗi ngày của từng loại (cùng cách ghép với
/// chặng). Mục sau hôm nay chọn và hẹn ngày theo suất kế hoạch của chính loại đó (không tính «học
/// thêm» của hôm nay), nên suất trống của loại khác không làm ngày hẹn sớm hơn mức bộ xếp sẽ giao;
/// loại có suất 0 không có mục nào sau hôm nay. Xếp theo ngày rồi mới cắt còn [`NEXT_ITEMS`] mục.
/// Mẫu đang chờ mẫu cần biết trước không có ở đây.
fn next_items(
    ctx: &Context,
    quota: &DailyQuota,
    rooms: [i64; 3],
    today: NaiveDate,
) -> Vec<(Scored, NaiveDate)> {
    let mut by_id: HashMap<i64, (Scored, NaiveDate)> = HashMap::new();
    let mut now_lists = Vec::new();
    let mut later_lists = Vec::new();
    let rates = quota.rates();
    for (k, (kind, room)) in KINDS.into_iter().zip(rooms).enumerate() {
        let (rate, carry) = (rates[k], quota.carry[k]);
        let per = rate.ceil() as i64;
        let (scored, _) = ctx.candidates(kind);
        let n_now = usize::try_from(room).unwrap_or(0).min(NEXT_ITEMS);
        // Không có suất mỗi ngày thì bộ xếp không giao mục loại này sau hôm nay: không hẹn ngày.
        let keep = if per > 0 { NEXT_ITEMS } else { n_now };
        let top: Vec<Scored> = scored.into_iter().take(keep).collect();
        let mut ids: Vec<i64> = top.iter().map(|s| s.item.id).collect();
        let later = ids.split_off(n_now.min(ids.len()));
        now_lists.push((ids, per));
        later_lists.push((later, per));
        by_id.extend(top.into_iter().enumerate().map(|(i, s)| {
            let day = match i.checked_sub(n_now) {
                None => today,
                // Ngày học đầu tiên tổng suất (kể cả phần lẻ để lại) vượt `j` mục.
                Some(j) => {
                    let d = ((j as f64 + 1.0 - carry) / rate - 1e-6).ceil() as i64;
                    today + Duration::days(d.max(1))
                }
            };
            (s.item.id, (s, day))
        }));
    }
    let mut out: Vec<(Scored, NaiveDate)> = merge_order(&now_lists)
        .into_iter()
        .chain(merge_order(&later_lists))
        .filter_map(|id| by_id.remove(&id))
        .collect();
    // Sắp xếp ổn định: cùng ngày giữ thứ tự ghép.
    out.sort_by_key(|(_, day)| *day);
    out.truncate(NEXT_ITEMS);
    out
}

// ---------------------------------------------------------------------------------------------
// Màn hình lộ trình

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NextItem {
    pub item_id: i64,
    pub kind: String,
    pub text: String,
    pub level: Option<i64>,
    pub score: i64,
    pub reason: String,
    /// Ngày dự kiến học bài này: hôm nay nếu còn chỗ, sau đó theo suất mỗi ngày của loại mục này.
    pub day: NaiveDate,
}

/// Độ phủ một cấp: từ, mẫu ngữ pháp (như [`LevelCoverage`]) và chữ Hán. Chữ Hán không có cấp JLPT
/// riêng trong dữ liệu gốc: cấp của chữ là cấp dễ nhất của các từ chứa chữ (`content::kanji_scope`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CoverageView {
    #[serde(flatten)]
    pub base: LevelCoverage,
    pub kanji: KindCoverage,
    pub kanji_percent: i64,
}

/// Độ phủ từng cấp (mọi cấp có dữ liệu), kèm chữ Hán theo cấp.
fn coverage_view(conn: &Connection) -> Result<Vec<CoverageView>> {
    let states = goal::all_states(conn)?;
    let solid = goal::solid_items(conn)?;
    let mut kanji: HashMap<i64, KindCoverage> = HashMap::new();
    for it in content::kanji_scope(conn, content::LANG_JA)? {
        let Some(level) = it.level else { continue };
        let cov = kanji.entry(level).or_default();
        cov.total += 1;
        match states.get(&it.id) {
            Some(profile::ItemState::KnownBefore) => cov.known += 1,
            Some(profile::ItemState::Mastered) => cov.solid += 1,
            Some(profile::ItemState::Learning) if solid.contains(&it.id) => cov.solid += 1,
            Some(profile::ItemState::Learning) => cov.learning += 1,
            _ => {}
        }
    }
    Ok(goal::coverage(conn)?
        .into_iter()
        .map(|base| {
            let kanji = kanji.remove(&base.level).unwrap_or_default();
            CoverageView {
                kanji_percent: kanji.percent(),
                kanji,
                base,
            }
        })
        .collect())
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Roadmap {
    pub goal: Goal,
    pub goal_label: String,
    pub skipped_labels: Vec<String>,
    pub warnings: Vec<String>,
    pub notes: Vec<String>,
    pub quota: DailyQuota,
    pub pace: Pace,
    pub eta: Eta,
    /// Độ tin cậy của dự báo (theo lượng dữ liệu), cho thẻ chiến lược ở đầu màn.
    pub confidence: forecast::Confidence,
    pub coverage: Vec<CoverageView>,
    pub kanji_solid: usize,
    pub gaps: Vec<Gap>,
    pub stages: Vec<StageView>,
    pub milestone: Option<Milestone>,
    /// Đường đi: chương theo cấp, nút nhỏ trong chương (xem [`path`]).
    pub path: Path,
    /// Bảng «nếu học N phút mỗi ngày».
    pub simulator: Simulator,
    pub next_items: Vec<NextItem>,
    pub blocked: Vec<Blocked>,
    pub versions: Vec<VersionView>,
    pub grammar_available: bool,
    /// Living Roadmap: ngày dự kiến đổi đáng kể so với ảnh chụp cùng giả định trước hôm nay.
    pub forecast_change: Option<living::ForecastChange>,
}

/// Màn hình lộ trình; `None` khi chưa có mục tiêu hoặc lộ trình chưa chốt (khảo sát còn dở).
pub fn roadmap(conn: &Connection, now: DateTime<Utc>, today: NaiveDate) -> Result<Option<Roadmap>> {
    let Some(g) = goal::current_goal(conn)? else {
        return Ok(None);
    };
    if !finalized(conn)? {
        return Ok(None);
    }
    let snap = match latest_snapshot(conn)? {
        Some((_, s)) if s.goal_id == g.id => s,
        _ => {
            save_version(conn, "Lập lộ trình theo mục tiêu hiện hành", now, today)?;
            latest_snapshot(conn)?
                .map(|(_, s)| s)
                .unwrap_or_else(|| Snapshot {
                    goal_id: g.id,
                    goal_label: g.label(),
                    minutes_per_day: g.minutes_per_day,
                    eta: None,
                    pace_per_day: 0.0,
                    words_per_day: 0,
                    grammar_per_day: 0,
                    kanji_per_day: 0,
                    stages: Vec::new(),
                    next_items: Vec::new(),
                    warnings: Vec::new(),
                })
        }
    };
    let quota = daily_quota(conn, now, today)?;
    let ctx = Context::load(conn, &g)?;
    let pace = pace(conn, &g, &quota, today)?;
    let basis = forecast::Basis::from_ctx(conn, g.clone(), &ctx, now)?;
    let plan = Plan::load(conn, &ctx, &quota, &basis, today)?;
    let eta = eta(&g, &plan, &pace, today);
    // Living Roadmap: ảnh chụp dự báo của ngày (không mô phỏng lại, dùng kết quả vừa tính).
    if let Err(e) = living::record_from(
        conn,
        &g,
        &plan,
        &basis,
        eta.date,
        quota.planned_items(),
        now,
        today,
    ) {
        tracing::warn!("không ghi được ảnh chụp dự báo: {e:#}");
    }
    let forecast_change = living::change(conn, today)?;
    let views = stage_views(conn, &ctx, &snap.stages, &plan, today)?;
    for v in views
        .iter()
        .filter(|v| v.done && v.words_total + v.grammar_total + v.kanji_total > 0)
    {
        motivation::achievement::award(
            conn,
            &format!("stage:{}:{}:{}", snap.goal_id, v.index, v.name),
            &format!("Xong chặng “{}”", v.name),
            &format!(
                "Đã học hoặc đã biết mọi mục của chặng: {} từ, {} mẫu ngữ pháp, {} chữ Hán.",
                v.words_total, v.grammar_total, v.kanji_total
            ),
            now,
            today,
        )?;
    }
    let path = path::build(conn, &ctx, &plan, pace.per_day, today, now)?;
    let ms = milestone(&path, today);
    let simulator = simulator(&g, &basis, &plan, today);
    // Ngày dự kiến học từng bài: mục còn chỗ hôm nay của đúng loại đó, rồi theo suất mỗi ngày của loại.
    let next: Vec<NextItem> = next_items(&ctx, &quota, plan.rooms, today)
        .into_iter()
        .map(|(s, day)| NextItem {
            item_id: s.item.id,
            kind: s.item.kind.clone(),
            text: s.text(),
            level: s.item.level,
            score: s.detail.total,
            reason: s.detail.reason(),
            day,
        })
        .collect();
    // Mục kế tiếp của lộ trình: soạn nghĩa tiếng Việt ở nền trước khi tới lượt (chỉ xếp việc).
    let upcoming: Vec<i64> = next.iter().map(|n| n.item_id).collect();
    prefetch::best_effort(prefetch::enqueue_lookahead(conn, &upcoming, now));
    let (_, blocked) = ctx.candidates(KIND_GRAMMAR);
    let grammar_available = content::count_items(conn, KIND_GRAMMAR)? > 0;
    let mut notes = skill_notes(&g);
    if !grammar_available {
        notes.push(
            "Kho chưa có mẫu ngữ pháp (chưa nạp danh sách mẫu): độ phủ và câu dò ngữ pháp để trống."
                .to_string(),
        );
    }
    if let (Some(false), Some(exam)) = (eta.fits_exam, g.exam_date) {
        notes.push(format!(
            "Theo nhịp hiện tại không kịp học hết phạm vi trước ngày thi {}: lộ trình ưu tiên cấp dễ hơn và từ thông dụng (phần dễ lấy điểm), mục ít gặp để sau.",
            exam.format("%d/%m/%Y")
        ));
    }
    if let Some(n) = &quota.note {
        notes.push(n.clone());
    }
    let kanji_solid = {
        let solid = goal::solid_items(conn)?;
        let kinds = content::item_kinds(conn)?;
        solid
            .iter()
            .filter(|i| kinds.get(i).map(String::as_str) == Some(content::KIND_KANJI))
            .count()
    };
    Ok(Some(Roadmap {
        goal_label: g.label(),
        skipped_labels: g
            .skipped_skills
            .iter()
            .filter_map(|s| goal::skill_label(s).map(str::to_string))
            .collect(),
        warnings: exam_warnings(&g),
        notes,
        quota,
        pace,
        eta,
        confidence: forecast::current_confidence(conn, now)?,
        coverage: coverage_view(conn)?,
        kanji_solid,
        gaps: goal::gaps(conn)?,
        stages: views,
        milestone: ms,
        path,
        simulator,
        next_items: next,
        blocked,
        versions: versions(conn)?,
        grammar_available,
        forecast_change,
        goal: g,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPC: i64 = 12_000;

    fn items(cards: i64) -> i64 {
        split_cards(cards, [true; 3]).iter().sum()
    }

    /// Người mới (chưa có thẻ ôn nào): ngân sách «hôm nay» cho 33 thẻ, nhưng lượt ôn những ngày sau
    /// sẽ dồn lên nên ngân sách bền vững chặn ở 15 thẻ, tức 10 mục mới mỗi ngày với 30 phút.
    #[test]
    fn a_new_learner_at_30_minutes_gets_a_sustainable_number_of_new_items() {
        let b = budget_cards(30, true, SPC, 0, 0);
        // Công thức cũ (chỉ nhìn thẻ ôn hôm nay): (30 phút − 3 phút đọc) / (12 giây × 4 lượt).
        assert_eq!(b.left_ms / (SPC * ANSWERS_PER_NEW_CARD), 33);
        assert_eq!(b.cards, 15);
        assert_eq!(split_cards(b.cards, [true; 3]), [4, 3, 3]);
        let n = items(b.cards);
        assert!((8..=12).contains(&n), "{n} mục mới mỗi ngày");
        assert!(!b.backlog);
    }

    /// Thời gian giới thiệu mục mới (C1) làm bớt số thẻ mới: cùng 30 phút, có phần giảng thì ít mục hơn,
    /// và phần giới thiệu của từ chia cho hai thẻ của nó.
    #[test]
    fn intro_time_is_part_of_the_new_item_budget() {
        let intro = intro_per_card(memory::DEFAULT_INTRO_MS, [true; 3], None);
        // 4 từ (8 thẻ) · 15 s, 3 mẫu · 60 s, 3 chữ Hán · 25 s trên 14 thẻ.
        let items = split_cards(100, [true; 3]);
        let cards: i64 = (0..3).map(|k| items[k] * CARDS_PER_ITEM[k]).sum();
        let want: i64 = (0..3)
            .map(|k| items[k] * memory::DEFAULT_INTRO_MS[k])
            .sum::<i64>()
            / cards;
        assert_eq!(intro, want);
        assert!(intro > 0);
        let with = budget_cards(30, true, SPC, 0, intro).cards;
        let without = budget_cards(30, true, SPC, 0, 0).cards;
        assert!(with < without, "{with} < {without}");
        assert_eq!(
            intro_per_card(memory::DEFAULT_INTRO_MS, [false; 3], None),
            0
        );
    }

    /// Học đều số thẻ đó mỗi ngày thì mỗi ngày có chừng `cards × 9` lượt trả lời: vẫn nằm trong ngân sách.
    #[test]
    fn steady_state_load_fits_the_daily_budget() {
        for minutes in [15, 20, 30, 45, 60, 90] {
            let b = budget_cards(minutes, true, SPC, 0, 0);
            let steady_ms = b.cards * STEADY_ANSWERS_PER_CARD * SPC;
            let room = minutes * 60_000 - b.reading_ms;
            assert!(
                steady_ms <= room || b.cards == MIN_NEW_CARDS,
                "{minutes} phút: {steady_ms} > {room}"
            );
        }
    }

    #[test]
    fn more_minutes_never_means_fewer_new_cards() {
        let mut prev = 0;
        for minutes in [5, 10, 15, 30, 45, 60, 90, 120] {
            let c = budget_cards(minutes, true, SPC, 0, 0).cards;
            assert!(c >= prev, "{minutes} phút: {c} < {prev}");
            prev = c;
        }
    }

    /// Thẻ ôn hôm nay nhiều thì ngân sách «hôm nay» nhỏ hơn mức bền vững và quyết định; dồn quá gấp
    /// đôi thời gian có thì không thêm bài mới (giữ như trước).
    #[test]
    fn todays_reviews_and_backlog_still_limit_new_cards() {
        // 100 thẻ ôn × 12 giây = 20 phút: còn 30 − 20 − 3 = 7 phút, 7 × 60 / (12 × 4) = 8 thẻ.
        let b = budget_cards(30, true, SPC, 100, 0);
        assert_eq!(b.cards, 8);
        assert!(!b.backlog);
        let b = budget_cards(30, true, SPC, 400, 0);
        assert!(b.backlog);
        assert_eq!(b.cards, 0);
        // Chỉ còn vài phút: tối thiểu vẫn có vài thẻ.
        assert_eq!(budget_cards(30, true, SPC, 135, 0).cards, MIN_NEW_CARDS);
    }

    #[test]
    fn reading_time_is_reserved_only_from_15_minutes_and_when_not_skipped() {
        assert_eq!(budget_cards(10, true, SPC, 0, 0).reading_ms, 0);
        assert_eq!(
            budget_cards(15, true, SPC, 0, 0).reading_ms,
            READING_RESERVE_MS
        );
        assert_eq!(budget_cards(30, false, SPC, 0, 0).reading_ms, 0);
    }

    #[test]
    fn card_split_follows_kinds_that_are_on() {
        // Mặc định: chữ Hán và mẫu mỗi loại một phần năm số thẻ, còn lại cho từ (hai thẻ một từ).
        assert_eq!(split_cards(30, [true; 3]), [9, 6, 5]);
        // Chữ Hán không quá NEW_KANJI_PER_DAY mỗi ngày.
        assert_eq!(split_cards(60, [true; 3])[2], NEW_KANJI_PER_DAY);
        // Tạm bỏ từ vựng: phần của từ chia cho mẫu và chữ Hán.
        let [w, g, k] = split_cards(15, [false, true, true]);
        assert_eq!(w, 0);
        assert_eq!(g + k, 15);
        // Không có loại nào ngoài từ.
        assert_eq!(split_cards(15, [true, false, false]), [7, 0, 0]);
        // Có tối thiểu một từ khi có thẻ.
        assert_eq!(split_cards(2, [true; 3])[0], 1);
    }

    /// Điểm cắm cho chiến lược của Coach: tỉ lệ từ : mẫu : chữ Hán đặt thì chia theo tỉ lệ đó, bỏ qua loại
    /// đang tắt.
    #[test]
    fn a_mix_override_splits_cards_by_the_given_shares() {
        assert_eq!(
            split_rates(20.0, [true; 3], Some([2, 1, 1])),
            [5.0, 5.0, 5.0]
        );
        assert_eq!(
            split_rates(20.0, [true, true, false], Some([1, 1, 5])),
            [5.0, 10.0, 0.0]
        );
        // Tỉ lệ toàn 0: chia mặc định.
        assert_eq!(
            split_rates(30.0, [true; 3], Some([0, 0, 0])),
            [9.0, 6.0, 5.0]
        );
    }

    /// Kho thật ngày 16/12/2026: từ N5, N4 nhiều gấp mười mẫu N5, N4. Suất 20 phút là 3–4 từ, 1 chữ Hán mỗi
    /// ngày và hai ngày một mẫu; cân trên cả phạm vi N2 thì trước đây ra 3 từ, 1 mẫu, 2 chữ Hán.
    #[test]
    fn grammar_and_kanji_keep_pace_with_the_words_of_the_same_level() {
        let by = |v: [(i64, i64); 4]| v.into_iter().map(|(l, n)| (Some(l), n)).collect();
        let left: [HashMap<Option<i64>, i64>; 3] = [
            by([(5, 636), (4, 636), (3, 1729), (2, 1810)]),
            by([(5, 74), (4, 98), (3, 101), (2, 123)]),
            by([(5, 422), (4, 324), (3, 563), (2, 324)]),
        ];
        let mix = level_mix(&left);
        let rate = split_rates(9.0, [true; 3], mix);
        // Nhịp dùng để tính giữ phần lẻ (đổi một câu trả lời không làm nhịp nhảy nửa mục); làm tròn chỉ
        // để hiện.
        assert_eq!(rate.map(round_rate), [3.5, 0.5, 1.0], "{rate:?}");
        assert_eq!(
            rates_text(rate),
            "3–4 từ, 1 chữ Hán và 2 ngày 1 mẫu ngữ pháp"
        );
        // Mẫu đã đi hết hai cấp này: chậm lại, không dừng.
        let mut ahead = left.clone();
        ahead[1] = by([(5, 0), (4, 0), (3, 101), (2, 123)]);
        let r = split_rates(10.0, [true; 3], level_mix(&ahead));
        assert!(r[1] > 0.0 && r[1] < 0.5, "{r:?}");
        // Hết từ: cân trên phần còn lại của cả phạm vi; hết sạch thì không có tỉ lệ.
        ahead[0] = HashMap::new();
        assert_eq!(level_mix(&ahead).unwrap()[0], 0);
        assert_eq!(level_mix(&std::array::from_fn(|_| HashMap::new())), None);
    }

    #[test]
    fn fractions_are_dealt_over_the_following_study_days() {
        let mut carry = FIRST_CARRY;
        let mut days = Vec::new();
        for _ in 0..6 {
            let (n, rest) = deal([3.5, 0.5, 1.0 / 3.0], carry);
            carry = rest;
            days.push(n);
        }
        let sum = |k: usize| days.iter().map(|d| d[k]).sum::<i64>();
        assert_eq!([sum(0), sum(1), sum(2)], [21, 3, 2]);
        // 1/3 chữ Hán mỗi ngày: ngày đầu, rồi ba ngày một chữ.
        assert_eq!(
            days.iter().map(|d| d[2]).collect::<Vec<_>>(),
            [1, 0, 0, 1, 0, 0]
        );
        // Mẫu có ngay ngày đầu, rồi cách ngày.
        assert_eq!(
            days.iter().map(|d| d[1]).collect::<Vec<_>>(),
            [1, 0, 1, 0, 1, 0]
        );
        assert_eq!(round_rate(0.44), 0.5);
        assert_eq!(round_rate(0.01), 1.0 / 7.0);
        assert_eq!(round_rate(0.8), 1.0);
        assert_eq!(rate_text(3.5), "3–4");
    }

    /// Lịch lấy từ dãy «đã học tích lũy» của mô phỏng: mục thứ j của loại học vào ngày đầu tiên dãy
    /// vượt j.
    #[test]
    fn a_schedule_follows_the_simulated_introductions() {
        let introduced = [[2, 1, 0], [2, 1, 0], [4, 2, 1], [5, 3, 1]];
        let s = Schedule::from_run([5, 3, 1], &introduced);
        assert_eq!(s.days[0], [0, 0, 2, 2, 3].map(Some).to_vec());
        assert_eq!(s.days[1], [0, 2, 3].map(Some).to_vec());
        assert_eq!(s.days[2], vec![Some(2)]);
        assert_eq!(s.last(), Some(3));
        assert_eq!(s.unscheduled(), [0, 0, 0]);
        // Mô phỏng chưa học tới thì mục không có ngày.
        let short = Schedule::from_run([6, 3, 1], &introduced);
        assert_eq!(short.unscheduled(), [1, 0, 0]);
    }

    #[test]
    fn nothing_to_learn_has_no_last_day() {
        let s = Schedule::from_run([0, 0, 0], &[[0, 0, 0]]);
        assert_eq!(s.last(), None);
    }
}
