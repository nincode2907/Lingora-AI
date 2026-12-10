//! Chiến lược do sếp duyệt (Lingora Coach): tỉ lệ thẻ mới từ : mẫu : chữ Hán đang có hiệu lực.
//!
//! Coach chỉ đề xuất (bảng `coach_proposal`, thuộc module `coach`). Khi sếp duyệt một đề xuất «tỉ lệ»,
//! `coach` gọi [`activate`]; bộ xếp lộ trình hỏi [`active_mix`] để biết có tỉ lệ nào đang áp dụng
//! không. Hết hạn thì [`active_mix`] tự trả `None` (không cần ai dọn), bộ xếp quay về chia mặc định.
//!
//! Bảng: `coach_strategy`. Giới hạn của một đề xuất (tổng 100, mỗi phần 10–70, đổi tối đa 20 điểm mỗi
//! loại, 7–14 ngày) kiểm ở [`Mix::check_proposed`] và [`check_duration`]; cùng một phần kiểm dùng khi
//! kiểm kết quả AI và khi duyệt.

use anyhow::Result;
use chrono::{Duration, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use super::day_key;
use crate::db;

/// Mỗi phần của tỉ lệ nằm trong khoảng này (đơn vị: phần trăm số thẻ mới).
pub const MIN_SHARE: i64 = 10;
pub const MAX_SHARE: i64 = 70;
/// Mỗi loại đổi tối đa chừng này điểm so với tỉ lệ đang có.
pub const MAX_STEP: i64 = 20;
/// Thời gian áp dụng của một đề xuất (ngày).
pub const MIN_DAYS: i64 = 7;
pub const MAX_DAYS: i64 = 14;

/// Tỉ lệ thẻ mới theo loại, số nguyên, tổng 100.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mix {
    pub words: i64,
    pub kanji: i64,
    pub grammar: i64,
}

impl Mix {
    /// Tỉ lệ mặc định khi chưa có số liệu nào để lấy làm «hiện tại».
    pub const DEFAULT: Mix = Mix {
        words: 60,
        kanji: 20,
        grammar: 20,
    };

    /// Theo thứ tự `[từ, mẫu, chữ Hán]` mà bộ xếp lộ trình dùng.
    pub fn as_array(self) -> [i64; 3] {
        [self.words, self.grammar, self.kanji]
    }

    /// Từ số thẻ mới dự kiến theo loại `[từ, mẫu, chữ Hán]` (đơn vị: thẻ; một từ có hai thẻ): làm
    /// tròn thành phần trăm, đưa vào khoảng cho phép, tổng 100. Không có số nào thì [`Mix::DEFAULT`].
    pub fn from_cards(cards: [i64; 3]) -> Mix {
        let sum: i64 = cards.iter().sum();
        if sum <= 0 {
            return Mix::DEFAULT;
        }
        let mut share: [i64; 3] = std::array::from_fn(|i| (cards[i] * 100 + sum / 2) / sum)
            .map(|v| v.clamp(MIN_SHARE, MAX_SHARE));
        // Chỉnh phần lớn nhất cho tổng đúng 100.
        let diff = 100 - share.iter().sum::<i64>();
        let big = (0..3).max_by_key(|i| share[*i]).unwrap_or(0);
        share[big] = (share[big] + diff).clamp(MIN_SHARE, MAX_SHARE);
        let mut m = Mix {
            words: share[0],
            grammar: share[1],
            kanji: share[2],
        };
        if m.total() != 100 {
            m = Mix::DEFAULT;
        }
        m
    }

    pub fn total(self) -> i64 {
        self.words + self.kanji + self.grammar
    }

    /// Kiểm một tỉ lệ đề xuất so với `current`: nguyên, tổng 100, mỗi phần 10–70, mỗi loại đổi không
    /// quá [`MAX_STEP`] điểm.
    pub fn check_proposed(self, current: Mix) -> Result<(), String> {
        if self.total() != 100 {
            return Err(format!("tỉ lệ phải có tổng 100, đang là {}", self.total()));
        }
        for (name, now, was) in [
            ("từ vựng", self.words, current.words),
            ("chữ Hán", self.kanji, current.kanji),
            ("ngữ pháp", self.grammar, current.grammar),
        ] {
            if !(MIN_SHARE..=MAX_SHARE).contains(&now) {
                return Err(format!(
                    "phần {name} ({now}) phải từ {MIN_SHARE} tới {MAX_SHARE}"
                ));
            }
            if (now - was).abs() > MAX_STEP {
                return Err(format!(
                    "phần {name} đổi từ {was} sang {now}: quá {MAX_STEP} điểm"
                ));
            }
        }
        Ok(())
    }
}

/// Số ngày áp dụng hợp lệ: 7–14.
pub fn check_duration(days: i64) -> Result<(), String> {
    if (MIN_DAYS..=MAX_DAYS).contains(&days) {
        Ok(())
    } else {
        Err(format!("duration_days phải từ {MIN_DAYS} tới {MAX_DAYS}"))
    }
}

/// Bắt đầu áp dụng một tỉ lệ từ `today` trong `days` ngày. Tỉ lệ đang áp dụng khác (nếu có) kết thúc
/// hôm nay. Trả id dòng chiến lược.
pub fn activate(
    conn: &Connection,
    proposal_id: i64,
    mix: Mix,
    today: NaiveDate,
    days: i64,
) -> Result<i64> {
    let ends = today + Duration::days(days);
    conn.execute(
        "UPDATE coach_strategy SET ended_on = ?1
         WHERE starts_on <= ?1 AND COALESCE(ended_on, ends_on) > ?1",
        [day_key(today)],
    )?;
    conn.execute(
        "INSERT INTO coach_strategy (proposal_id, words, grammar, kanji, starts_on, ends_on, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            proposal_id,
            mix.words,
            mix.grammar,
            mix.kanji,
            day_key(today),
            day_key(ends),
            db::ts(Utc::now())
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Tỉ lệ đang có hiệu lực vào ngày `today` (giờ địa phương); `None` khi không có hoặc đã hết hạn.
///
/// Nối vào `compute_quota` của `roadmap` bằng `mix_override` (xem `docs/architecture.md`).
pub fn active_mix(conn: &Connection, today: NaiveDate) -> Result<Option<Mix>> {
    Ok(conn
        .query_row(
            "SELECT words, kanji, grammar FROM coach_strategy
             WHERE starts_on <= ?1 AND COALESCE(ended_on, ends_on) > ?1
             ORDER BY id DESC LIMIT 1",
            [day_key(today)],
            |r| {
                Ok(Mix {
                    words: r.get(0)?,
                    kanji: r.get(1)?,
                    grammar: r.get(2)?,
                })
            },
        )
        .optional()?)
}

/// Ngày kết thúc (không tính) của tỉ lệ đang áp dụng, để màn hình ghi «tới ngày …».
pub fn active_until(conn: &Connection, today: NaiveDate) -> Result<Option<NaiveDate>> {
    let s: Option<String> = conn
        .query_row(
            "SELECT COALESCE(ended_on, ends_on) FROM coach_strategy
             WHERE starts_on <= ?1 AND COALESCE(ended_on, ends_on) > ?1
             ORDER BY id DESC LIMIT 1",
            [day_key(today)],
            |r| r.get(0),
        )
        .optional()?;
    Ok(s.and_then(|s| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn proposed_mix_obeys_bounds() {
        let cur = Mix::DEFAULT;
        let ok = Mix {
            words: 40,
            kanji: 20,
            grammar: 40,
        };
        assert!(ok.check_proposed(cur).is_ok());
        // Tổng khác 100.
        let bad_sum = Mix {
            words: 40,
            kanji: 20,
            grammar: 30,
        };
        assert!(bad_sum
            .check_proposed(cur)
            .unwrap_err()
            .contains("tổng 100"));
        // Phần ngoài 10–70.
        let low = Mix {
            words: 75,
            kanji: 5,
            grammar: 20,
        };
        assert!(low
            .check_proposed(Mix {
                words: 70,
                kanji: 10,
                grammar: 20
            })
            .is_err());
        let high = Mix {
            words: 20,
            kanji: 5,
            grammar: 75,
        };
        assert!(high
            .check_proposed(Mix {
                words: 20,
                kanji: 10,
                grammar: 70
            })
            .is_err());
        // Đổi quá 20 điểm một loại.
        let far = Mix {
            words: 30,
            kanji: 20,
            grammar: 50,
        };
        assert!(far.check_proposed(cur).unwrap_err().contains("quá 20"));
        let edge = Mix {
            words: 40,
            kanji: 10,
            grammar: 50,
        };
        assert!(edge
            .check_proposed(Mix {
                words: 60,
                kanji: 20,
                grammar: 20
            })
            .is_err());
    }

    #[test]
    fn duration_is_seven_to_fourteen() {
        assert!(check_duration(6).is_err());
        assert!(check_duration(7).is_ok());
        assert!(check_duration(14).is_ok());
        assert!(check_duration(15).is_err());
    }

    #[test]
    fn mix_from_cards_sums_to_100_and_stays_in_bounds() {
        assert_eq!(Mix::from_cards([0, 0, 0]), Mix::DEFAULT);
        let m = Mix::from_cards([12, 3, 3]);
        assert_eq!(m.total(), 100);
        assert!(m.words <= MAX_SHARE && m.kanji >= MIN_SHARE && m.grammar >= MIN_SHARE);
        let m = Mix::from_cards([10, 0, 0]);
        assert_eq!(m.total(), 100);
        assert!((MIN_SHARE..=MAX_SHARE).contains(&m.grammar));
    }

    #[test]
    fn active_mix_covers_start_to_before_end_and_new_one_replaces_old() {
        let conn = db::open_in_memory().unwrap();
        let t = day("2026-12-10");
        assert_eq!(active_mix(&conn, t).unwrap(), None);
        let a = Mix {
            words: 40,
            kanji: 20,
            grammar: 40,
        };
        activate(&conn, 1, a, t, 7).unwrap();
        assert_eq!(active_mix(&conn, day("2026-12-09")).unwrap(), None);
        assert_eq!(active_mix(&conn, t).unwrap(), Some(a));
        assert_eq!(active_mix(&conn, day("2026-12-16")).unwrap(), Some(a));
        assert_eq!(
            active_mix(&conn, day("2026-12-17")).unwrap(),
            None,
            "hết hạn"
        );
        assert_eq!(active_until(&conn, t).unwrap(), Some(day("2026-12-17")));
        // Đề xuất mới thay cái cũ từ hôm đó.
        let b = Mix {
            words: 50,
            kanji: 20,
            grammar: 30,
        };
        activate(&conn, 2, b, day("2026-12-12"), 7).unwrap();
        assert_eq!(active_mix(&conn, day("2026-12-11")).unwrap(), Some(a));
        assert_eq!(active_mix(&conn, day("2026-12-12")).unwrap(), Some(b));
    }
}
