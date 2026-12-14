//! Kết nối SQLite, bộ chạy migration và quy ước lưu thời điểm.
//!
//! Migration nằm ở `server/migrations/NNNN_*.sql`, được nhúng vào mã lúc build. Chỉ thêm
//! migration mới, không sửa migration đã chạy.

use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::types::Type;
use rusqlite::{params, Connection, Row};

const MIGRATIONS: &[(i64, &str, &str)] = &[
    (
        1,
        "0001_init",
        include_str!("../../migrations/0001_init.sql"),
    ),
    (
        2,
        "0002_item_retired",
        include_str!("../../migrations/0002_item_retired.sql"),
    ),
    (
        3,
        "0003_item_kinds",
        include_str!("../../migrations/0003_item_kinds.sql"),
    ),
    (
        4,
        "0004_ai_job",
        include_str!("../../migrations/0004_ai_job.sql"),
    ),
    (
        5,
        "0005_lesson",
        include_str!("../../migrations/0005_lesson.sql"),
    ),
    (
        6,
        "0006_study_session",
        include_str!("../../migrations/0006_study_session.sql"),
    ),
    (
        7,
        "0007_grammar",
        include_str!("../../migrations/0007_grammar.sql"),
    ),
    (
        8,
        "0008_documents",
        include_str!("../../migrations/0008_documents.sql"),
    ),
    (
        9,
        "0009_goal_roadmap",
        include_str!("../../migrations/0009_goal_roadmap.sql"),
    ),
    (
        10,
        "0010_ai_setting",
        include_str!("../../migrations/0010_ai_setting.sql"),
    ),
    (
        11,
        "0011_coach",
        include_str!("../../migrations/0011_coach.sql"),
    ),
    (
        12,
        "0012_hint_contrast",
        include_str!("../../migrations/0012_hint_contrast.sql"),
    ),
    (
        13,
        "0013_coach_layers",
        include_str!("../../migrations/0013_coach_layers.sql"),
    ),
    (
        14,
        "0014_coach_chat",
        include_str!("../../migrations/0014_coach_chat.sql"),
    ),
    (
        15,
        "0015_grammar_studio",
        include_str!("../../migrations/0015_grammar_studio.sql"),
    ),
    (
        16,
        "0016_lesson_model",
        include_str!("../../migrations/0016_lesson_model.sql"),
    ),
    (
        17,
        "0017_reading_studio",
        include_str!("../../migrations/0017_reading_studio.sql"),
    ),
    (
        18,
        "0018_knowledge_radar",
        include_str!("../../migrations/0018_knowledge_radar.sql"),
    ),
    (
        19,
        "0019_practice_off_target",
        include_str!("../../migrations/0019_practice_off_target.sql"),
    ),
    (
        20,
        "0020_intro_view",
        include_str!("../../migrations/0020_intro_view.sql"),
    ),
    (
        21,
        "0021_intro_quality",
        include_str!("../../migrations/0021_intro_quality.sql"),
    ),
    (
        22,
        "0022_unit_plan",
        include_str!("../../migrations/0022_unit_plan.sql"),
    ),
    (
        23,
        "0023_unit_plan_use",
        include_str!("../../migrations/0023_unit_plan_use.sql"),
    ),
    (
        24,
        "0024_guided_practice",
        include_str!("../../migrations/0024_guided_practice.sql"),
    ),
    (
        25,
        "0025_rating_policy",
        include_str!("../../migrations/0025_rating_policy.sql"),
    ),
    (
        26,
        "0026_content_quality",
        include_str!("../../migrations/0026_content_quality.sql"),
    ),
    (
        27,
        "0027_coach_invalidation",
        include_str!("../../migrations/0027_coach_invalidation.sql"),
    ),
];

/// Dòng đầu của migration cần tắt khoá ngoại (dựng lại bảng theo cách 12 bước của SQLite).
const FOREIGN_KEYS_OFF: &str = "-- lingora:foreign_keys_off";

/// Mở (hoặc tạo) tệp SQLite rồi chạy các migration còn thiếu.
pub fn open(path: &Path) -> Result<Connection> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .with_context(|| format!("không tạo được thư mục {}", dir.display()))?;
    }
    let mut conn =
        Connection::open(path).with_context(|| format!("không mở được CSDL {}", path.display()))?;
    configure(&conn)?;
    migrate(&mut conn)?;
    Ok(conn)
}

/// CSDL trong bộ nhớ, đã chạy migration. Dùng cho test.
pub fn open_in_memory() -> Result<Connection> {
    let mut conn = Connection::open_in_memory()?;
    configure(&conn)?;
    migrate(&mut conn)?;
    Ok(conn)
}

fn configure(conn: &Connection) -> Result<()> {
    conn.busy_timeout(Duration::from_secs(5))?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;",
    )?;
    Ok(())
}

/// Chạy các migration chưa chạy, mỗi bản trong một giao dịch.
pub fn migrate(conn: &mut Connection) -> Result<()> {
    migrate_to(conn, i64::MAX)
}

/// Chạy các migration chưa chạy có số bản không quá `last`. Dùng trực tiếp trong test để dựng kho
/// ở một bản cũ (ví dụ kho Mốc 1) rồi nâng cấp.
///
/// Migration có dòng đầu `-- lingora:foreign_keys_off` (dựng lại bảng) chạy khi khoá ngoại tắt:
/// tắt trước giao dịch (SQLite không đổi được trong giao dịch), kiểm `PRAGMA foreign_key_check`
/// trước khi commit (có dòng lỗi thì huỷ cả migration), rồi bật lại.
pub fn migrate_to(conn: &mut Connection, last: i64) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migration (
             version    INTEGER PRIMARY KEY,
             name       TEXT NOT NULL,
             applied_at TEXT NOT NULL
         );",
    )?;
    for (version, name, sql) in MIGRATIONS {
        if *version > last {
            break;
        }
        let done: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM schema_migration WHERE version = ?1)",
            [version],
            |r| r.get(0),
        )?;
        if done {
            continue;
        }
        let fk_off = sql.starts_with(FOREIGN_KEYS_OFF);
        if fk_off {
            conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
        }
        let res = run_one(conn, *version, name, sql, fk_off);
        if fk_off {
            conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        }
        res?;
        tracing::info!("đã chạy migration {name}");
    }
    Ok(())
}

fn run_one(
    conn: &mut Connection,
    version: i64,
    name: &str,
    sql: &str,
    fk_check: bool,
) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(sql)
        .with_context(|| format!("migration {name} lỗi"))?;
    if fk_check {
        let broken = {
            let mut stmt = tx.prepare("PRAGMA foreign_key_check")?;
            let mut rows = stmt.query([])?;
            let mut n = 0usize;
            while rows.next()?.is_some() {
                n += 1;
            }
            n
        };
        if broken > 0 {
            anyhow::bail!("migration {name}: {broken} dòng sai khoá ngoại, đã huỷ");
        }
    }
    tx.execute(
        "INSERT INTO schema_migration (version, name, applied_at) VALUES (?1, ?2, ?3)",
        params![version, name, ts(Utc::now())],
    )?;
    tx.commit()?;
    Ok(())
}

/// Mở CSDL trong bộ nhớ, cấu hình như bản thật nhưng chưa chạy migration nào. Dùng cho test nâng
/// cấp kho cũ (gọi [`migrate_to`] sau đó).
pub fn open_in_memory_unmigrated() -> Result<Connection> {
    let conn = Connection::open_in_memory()?;
    configure(&conn)?;
    Ok(conn)
}

/// Thời điểm UTC dạng `2026-12-01T02:00:00.000Z`: cùng độ dài nên so sánh chuỗi được.
pub fn ts(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// Đọc thời điểm RFC 3339 (có múi giờ) rồi đổi sang UTC.
pub fn parse_ts(s: &str) -> Result<DateTime<Utc>> {
    let t = DateTime::parse_from_rfc3339(s)
        .with_context(|| format!("thời điểm sai định dạng RFC 3339: {s}"))?;
    Ok(t.with_timezone(&Utc))
}

/// Đọc cột thời điểm (TEXT) trong một dòng kết quả.
pub fn ts_col(r: &Row<'_>, idx: usize) -> rusqlite::Result<DateTime<Utc>> {
    let s: String = r.get(idx)?;
    DateTime::parse_from_rfc3339(&s)
        .map(|t| t.with_timezone(&Utc))
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(idx, Type::Text, Box::new(e)))
}

/// Như [`ts_col`] nhưng cho cột có thể NULL.
pub fn ts_col_opt(r: &Row<'_>, idx: usize) -> rusqlite::Result<Option<DateTime<Utc>>> {
    let s: Option<String> = r.get(idx)?;
    match s {
        None => Ok(None),
        Some(s) => DateTime::parse_from_rfc3339(&s)
            .map(|t| Some(t.with_timezone(&Utc)))
            .map_err(|e| rusqlite::Error::FromSqlConversionFailure(idx, Type::Text, Box::new(e))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn migrations_run_once() {
        let mut conn = open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM schema_migration", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, MIGRATIONS.len() as i64);
    }

    #[test]
    fn timestamps_round_trip_and_sort_as_text() {
        let a = Utc.with_ymd_and_hms(2026, 12, 1, 2, 0, 0).unwrap();
        let b = Utc.with_ymd_and_hms(2026, 12, 1, 10, 0, 0).unwrap();
        assert_eq!(ts(a), "2026-12-01T02:00:00.000Z");
        assert_eq!(parse_ts(&ts(a)).unwrap(), a);
        assert!(ts(a) < ts(b));
        // 09:00 giờ Việt Nam là 02:00 UTC.
        assert_eq!(parse_ts("2026-12-01T09:00:00+07:00").unwrap(), a);
    }
}
