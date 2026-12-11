//! Thống kê việc AI theo loại (màn Quản trị AI): số việc theo trạng thái, số lần soạn lại, số lần
//! thử lại và thời gian xử lý trung vị. Code tính từ bảng `ai_job`, không gọi AI.

use std::collections::BTreeMap;

use anyhow::Result;
use rusqlite::Connection;
use serde::Serialize;

use super::schema;

/// Số liệu một loại việc.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KindStats {
    pub kind: String,
    pub total: i64,
    pub done: i64,
    pub failed: i64,
    /// Đang chờ hoặc đang chạy.
    pub open: i64,
    /// Số lần sếp bấm «Soạn lại» một việc đã xong.
    pub regenerations: i64,
    /// Lần gọi AI thêm do lỗi (tự thử lại hoặc sếp bấm «Thử lại»): tổng lần gọi trừ lần chạy đầu và
    /// lần soạn lại.
    pub retries: i64,
    /// Tổng số lần gọi AI.
    pub calls: i64,
    /// Thời gian xử lý trung vị (ms) của lần gọi cuối các việc đã xong; `None` khi chưa có.
    pub median_ms: Option<i64>,
}

/// Trung vị của dãy đã sắp tăng dần; dãy chẵn lấy trung bình hai số giữa (làm tròn xuống).
pub fn median(sorted: &[i64]) -> Option<i64> {
    let n = sorted.len();
    match n {
        0 => None,
        _ if n % 2 == 1 => Some(sorted[n / 2]),
        _ => Some((sorted[n / 2 - 1] + sorted[n / 2]) / 2),
    }
}

/// Số liệu theo từng loại việc có trong hàng đợi, theo thứ tự loại việc của app.
pub fn by_kind(conn: &Connection) -> Result<Vec<KindStats>> {
    let mut stmt = conn.prepare(
        "SELECT kind, COUNT(*),
                SUM(status = 'done'), SUM(status = 'failed'), SUM(status IN ('pending', 'running')),
                SUM(regenerations), SUM(total_attempts), SUM(total_attempts > 0)
         FROM ai_job GROUP BY kind",
    )?;
    let rows = stmt.query_map([], |r| {
        let started: i64 = r.get(7)?;
        let regenerations: i64 = r.get(5)?;
        let calls: i64 = r.get(6)?;
        Ok(KindStats {
            kind: r.get(0)?,
            total: r.get(1)?,
            done: r.get(2)?,
            failed: r.get(3)?,
            open: r.get(4)?,
            regenerations,
            retries: (calls - started - regenerations).max(0),
            calls,
            median_ms: None,
        })
    })?;
    let mut by: BTreeMap<String, KindStats> = BTreeMap::new();
    for row in rows {
        let k = row?;
        by.insert(k.kind.clone(), k);
    }
    let mut stmt = conn.prepare(
        "SELECT kind, duration_ms FROM ai_job
         WHERE status = 'done' AND duration_ms IS NOT NULL ORDER BY kind, duration_ms",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    let mut durations: BTreeMap<String, Vec<i64>> = BTreeMap::new();
    for row in rows {
        let (kind, ms) = row?;
        durations.entry(kind).or_default().push(ms);
    }
    for (kind, ms) in durations {
        if let Some(k) = by.get_mut(&kind) {
            k.median_ms = median(&ms);
        }
    }
    let mut out: Vec<KindStats> = by.into_values().collect();
    out.sort_by_key(|k| {
        schema::ALL_KINDS
            .iter()
            .position(|x| *x == k.kind)
            .unwrap_or(usize::MAX)
    });
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::{claim_next, enqueue, retry};
    use crate::db;
    use chrono::{Duration, Utc};
    use serde_json::json;

    fn finish(conn: &Connection, id: i64, status: &str, ms: i64) {
        conn.execute(
            "UPDATE ai_job SET status = ?2, duration_ms = ?3 WHERE id = ?1",
            rusqlite::params![id, status, ms],
        )
        .unwrap();
    }

    #[test]
    fn median_of_odd_even_and_empty() {
        assert_eq!(median(&[]), None);
        assert_eq!(median(&[5]), Some(5));
        assert_eq!(median(&[1, 3, 10]), Some(3));
        assert_eq!(median(&[1, 3, 10, 20]), Some(6));
    }

    #[test]
    fn counts_regenerations_retries_and_median_per_kind() {
        let conn = db::open_in_memory().unwrap();
        let now = Utc::now();
        let kind = schema::KIND_WORD_ENRICH;
        // Việc 1: chạy một lần, xong (1000 ms); sếp bấm «Soạn lại»; chạy lại, xong (3000 ms).
        let a = enqueue(&conn, kind, "item:1", &json!({}), now, false).unwrap();
        claim_next(&conn, now).unwrap().unwrap();
        finish(&conn, a, "done", 1000);
        enqueue(&conn, kind, "item:1", &json!({}), now, true).unwrap();
        claim_next(&conn, now).unwrap().unwrap();
        finish(&conn, a, "done", 3000);
        // Việc 2: lỗi, sếp bấm «Thử lại», lỗi tiếp rồi xong (2000 ms): 2 lần thử lại.
        let b = enqueue(&conn, kind, "item:2", &json!({}), now, false).unwrap();
        claim_next(&conn, now).unwrap().unwrap();
        finish(&conn, b, "failed", 10);
        assert!(retry(&conn, b, now).unwrap());
        claim_next(&conn, now).unwrap().unwrap();
        finish(&conn, b, "pending", 10);
        claim_next(&conn, now).unwrap().unwrap();
        finish(&conn, b, "done", 2000);
        // Việc 3: còn chờ, chưa gọi lần nào (không tính là thử lại).
        enqueue(
            &conn,
            kind,
            "item:3",
            &json!({}),
            now + Duration::hours(1),
            false,
        )
        .unwrap();

        let stats = by_kind(&conn).unwrap();
        assert_eq!(stats.len(), 1);
        let s = &stats[0];
        assert_eq!((s.total, s.done, s.failed, s.open), (3, 2, 0, 1));
        assert_eq!(s.calls, 5);
        assert_eq!(s.regenerations, 1);
        assert_eq!(s.retries, 2);
        assert_eq!(s.median_ms, Some(2500), "trung vị của 3000 và 2000");
    }
}
