//! Độ phủ âm Hán Việt: bao nhiêu phần trăm kanji trong kho có âm từ một nguồn.
//!
//! Tính trên 3 mẫu số ghi rõ: toàn bộ kanji trong kho, kanji jōyō, kanji có trong từ N5.

use anyhow::Result;
use rusqlite::{params, Connection};
use serde::Serialize;

/// Trường âm Hán Việt lấy từ Unihan (`kVietnamese`): dùng để hiển thị.
pub const FIELD_UNIHAN: &str = "han_viet";
/// Trường âm Hán Việt ghi trong KANJIDIC2 (loại `vietnam`): chỉ để so sánh tham khảo.
pub const FIELD_KANJIDIC2: &str = "han_viet_kanjidic2";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Coverage {
    /// Mã mẫu số: `all`, `joyo`, `n5_words`.
    pub scope: &'static str,
    /// Tên mẫu số để hiển thị.
    pub label: &'static str,
    pub total: i64,
    pub covered: i64,
    /// Phần trăm, làm tròn 1 chữ số thập phân.
    pub percent: f64,
}

/// `covered / total` theo phần trăm, làm tròn 1 chữ số thập phân; mẫu số 0 cho 0.
pub fn percent(covered: i64, total: i64) -> f64 {
    if total <= 0 {
        return 0.0;
    }
    ((covered as f64) * 1000.0 / (total as f64)).round() / 10.0
}

const SCOPES: &[(&str, &str, &str)] = &[
    ("all", "Toàn bộ kanji trong kho", "1 = 1"),
    ("joyo", "Kanji jōyō", "k.is_common = 1"),
    (
        "n5_words",
        "Kanji có trong từ N5",
        "k.id IN (SELECT l.to_id FROM link l JOIN knowledge_item w ON w.id = l.from_id
                  WHERE l.kind = 'kanji_in_word' AND w.jlpt_level = 5
                    AND w.retired_at IS NULL)",
    ),
];

/// Độ phủ của một trường trên 3 mẫu số.
pub fn coverage_for_field(conn: &Connection, field: &str) -> Result<Vec<Coverage>> {
    let mut out = Vec::new();
    for &(scope, label, filter) in SCOPES {
        let sql = format!(
            "SELECT COUNT(*), COUNT(f.item_id)
             FROM knowledge_item k
             LEFT JOIN item_field f ON f.item_id = k.id AND f.field = ?1
             WHERE k.lang = ?2 AND k.kind = 'kanji' AND ({filter})"
        );
        let (total, covered): (i64, i64) =
            conn.query_row(&sql, params![field, super::LANG_JA], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?;
        out.push(Coverage {
            scope,
            label,
            total,
            covered,
            percent: percent(covered, total),
        });
    }
    Ok(out)
}

pub fn unihan_coverage(conn: &Connection) -> Result<Vec<Coverage>> {
    coverage_for_field(conn, FIELD_UNIHAN)
}

pub fn kanjidic2_vietnam_coverage(conn: &Connection) -> Result<Vec<Coverage>> {
    coverage_for_field(conn, FIELD_KANJIDIC2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{set_source_field, upsert_item, ItemSpec, KIND_KANJI, LANG_JA};
    use crate::db;

    const NOW: &str = "2026-12-01T02:00:00.000Z";

    #[test]
    fn percent_rounds_to_one_decimal() {
        assert_eq!(percent(2, 3), 66.7);
        assert_eq!(percent(1, 3), 33.3);
        assert_eq!(percent(3, 3), 100.0);
        assert_eq!(percent(0, 0), 0.0);
    }

    #[test]
    fn two_of_three_kanji_with_reading_is_66_7_percent() {
        let conn = db::open_in_memory().unwrap();
        for (ch, reading) in [("学", None), ("生", Some("sinh")), ("木", Some("mộc"))] {
            let id = upsert_item(
                &conn,
                &ItemSpec {
                    lang: LANG_JA,
                    kind: KIND_KANJI,
                    key: ch,
                    jlpt_level: None,
                    is_common: true,
                    sort_rank: None,
                    source_ref: None,
                },
                NOW,
            )
            .unwrap();
            if let Some(r) = reading {
                let value = serde_json::to_string(&[r]).unwrap();
                set_source_field(&conn, id, FIELD_UNIHAN, &value, "unihan", NOW).unwrap();
            }
        }
        let cov = unihan_coverage(&conn).unwrap();
        let all = cov.iter().find(|c| c.scope == "all").unwrap();
        assert_eq!((all.total, all.covered, all.percent), (3, 2, 66.7));
        let joyo = cov.iter().find(|c| c.scope == "joyo").unwrap();
        assert_eq!((joyo.total, joyo.covered), (3, 2));
        // Chưa có từ N5 nào nên mẫu số thứ ba bằng 0.
        let n5 = cov.iter().find(|c| c.scope == "n5_words").unwrap();
        assert_eq!((n5.total, n5.covered, n5.percent), (0, 0, 0.0));
    }
}
