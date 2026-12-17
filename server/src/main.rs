//! Khởi động: mở SQLite và chạy migration → nạp dữ liệu gốc nếu kho trống (hoặc nguồn hay bộ
//! nạp đổi phiên bản) → bổ sung thẻ ôn còn thiếu cho từ đang học → phục vụ API và giao diện.
//!
//! Biến môi trường:
//! - `APP_PORT` (mặc định 16200), `BIND_ADDR` (mặc định 127.0.0.1; trong container là 0.0.0.0)
//! - `DATA_DIR` (mặc định `./data`): chứa `lingora.db`
//! - `SOURCES_DIR` (mặc định `$DATA_DIR/sources`): dữ liệu gốc đã tải
//! - `WEB_DIR` (mặc định `../web/dist`): giao diện đã build
//! - `TZ`: múi giờ tính «ngày học»
//! - `CODEX_SERVER_URL`: địa chỉ codex-server (`http://...`). Để trống thì app vẫn chạy (ôn, học nội
//!   dung đã lưu, buổi 5 phút); việc AI chỉ xếp hàng, chạy khi có địa chỉ.
//! - `CODEX_SERVER_HOST_HEADER`: header `Host` gửi codex-server thay cho tên máy trong URL. Gọi từ
//!   container qua `host.docker.internal` thì đặt `codex-server.localhost` (codex-server chặn host lạ).

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;

use anyhow::{Context, Result};
use std::sync::Arc;

use lingora::ai::{self, client::HttpAiClient};
use lingora::content::import::{self, SourcePaths};
use lingora::{db, http};

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| default.to_string())
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .init();

    let port: u16 = env_or("APP_PORT", "16200")
        .parse()
        .context("APP_PORT phải là số cổng")?;
    let bind: IpAddr = env_or("BIND_ADDR", "127.0.0.1")
        .parse()
        .context("BIND_ADDR phải là địa chỉ IP")?;
    let data_dir = PathBuf::from(env_or("DATA_DIR", "./data"));
    let default_sources = data_dir.join("sources");
    let sources_dir = PathBuf::from(env_or("SOURCES_DIR", &default_sources.to_string_lossy()));
    let web_dir = PathBuf::from(env_or("WEB_DIR", "../web/dist"));

    let db_path = data_dir.join("lingora.db");
    let conn = tokio::task::spawn_blocking(move || -> Result<rusqlite::Connection> {
        let mut conn = db::open(&db_path)?;
        let paths = SourcePaths::new(sources_dir);
        if import::needs_import(&conn, &paths)? {
            tracing::info!("nạp dữ liệu gốc từ {} ...", paths.dir.display());
            match import::import_all(&mut conn, &paths, chrono::Utc::now()) {
                Ok(rep) => tracing::info!(
                    "đã nạp: {} từ ({} từ N5 thông dụng), {} kanji, {} thành phần",
                    rep.words,
                    rep.words_n5_common,
                    rep.kanji,
                    rep.components
                ),
                // Nạp không đủ thì giao dịch đã huỷ: app vẫn chạy với kho cũ (nếu có), lần khởi
                // động sau sẽ thử nạp lại. Lỗi khác (CSDL hỏng…) thì dừng hẳn.
                Err(e) if e.is::<import::ImportFailed>() => {
                    tracing::error!("{e:#}; app chạy với kho hiện có, khởi động lại để thử nạp lại")
                }
                Err(e) => return Err(e),
            }
        } else if !paths.dir.is_dir() {
            tracing::warn!(
                "không thấy thư mục dữ liệu gốc {}; app chạy với kho hiện có",
                paths.dir.display()
            );
        }
        let reset = ai::reset_running(&conn, chrono::Utc::now())?;
        if reset > 0 {
            tracing::info!("đặt lại {reset} việc AI đang chạy dở về hàng chờ");
        }
        // Content Quality Gate: rà lại bài đã lưu theo luật hiện hành (bài soạn trước khi có luật).
        match ai::sweep_exercises(&conn, chrono::Utc::now()) {
            Ok((0, _, 0)) => {}
            Ok((n, refills, voided)) => tracing::info!(
                "cổng kiểm chất lượng gỡ {n} bài mơ hồ, xếp {refills} việc soạn lại bài luyện, loại \
                 {voided} lượt sai ở bài sai đề"
            ),
            Err(e) => tracing::warn!("không rà lại được bài đã lưu: {e:#}"),
        }
        let now = chrono::Utc::now();
        match ai::top_up_all_practice(&conn, now) {
            Ok(0) => {}
            Ok(n) => tracing::info!("xếp {n} việc soạn thêm bài luyện cho mẫu đang học"),
            Err(e) => tracing::warn!("không xếp được việc soạn thêm bài luyện: {e:#}"),
        }
        match ai::close_obsolete(&conn, now, lingora::planner::local_day(now)) {
            Ok(0) => {}
            Ok(n) => tracing::info!("đóng {n} việc AI lỗi không còn dùng tới"),
            Err(e) => tracing::warn!("không đóng được việc AI cũ: {e:#}"),
        }
        match ai::refresh_mistake_causes(&conn, chrono::Utc::now()) {
            Ok(0) => {}
            Ok(n) => tracing::info!("xếp {n} việc viết lại lời phân tích lỗi"),
            Err(e) => tracing::warn!("không xếp được việc viết lại lời phân tích lỗi: {e:#}"),
        }
        Ok(conn)
    })
    .await
    .context("luồng khởi tạo CSDL dừng bất thường")??;

    let web = if web_dir.join("index.html").is_file() {
        Some(web_dir)
    } else {
        tracing::warn!(
            "không thấy giao diện đã build ở {}; chỉ phục vụ /api",
            web_dir.display()
        );
        None
    };

    let mut state = http::AppState::new(conn);
    match std::env::var("CODEX_SERVER_URL")
        .ok()
        .filter(|v| !v.trim().is_empty())
    {
        None => tracing::info!(
            "chưa đặt CODEX_SERVER_URL: việc AI chỉ xếp hàng; ôn và học nội dung đã lưu vẫn chạy"
        ),
        Some(url) => match HttpAiClient::from_url(&url)
            .and_then(|c| c.with_host_header(&env_or("CODEX_SERVER_HOST_HEADER", "")))
        {
            Ok(client) => {
                let client: Arc<dyn ai::client::AiClient> = Arc::new(client);
                let handle = ai::AiHandle::with_client(client.clone());
                ai::spawn_worker(state.db(), client, handle.clone());
                state = state.with_ai(handle);
                tracing::info!("đã bật tác vụ AI nền (đã đặt CODEX_SERVER_URL)");
            }
            Err(e) => tracing::error!("CODEX_SERVER_URL không dùng được: {e:#}; tắt phần AI"),
        },
    }

    let app = http::router(state, web);
    let addr = SocketAddr::new(bind, port);
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("không mở được cổng {addr}"))?;
    tracing::info!("Lingora AI chạy ở http://{addr}");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("đang dừng máy chủ");
}
