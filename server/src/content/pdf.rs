//! Tách chữ từ PDF có lớp chữ bằng chương trình `pdftotext` (poppler) chạy ngoài tiến trình.
//!
//! App không tự đọc định dạng PDF. Đường dẫn chương trình lấy từ biến `PDFTOTEXT_BIN` (mặc định
//! `pdftotext` trong `PATH`); không có chương trình thì báo «chưa hỗ trợ PDF» và các phần khác vẫn
//! chạy. Ảnh chạy hiện tại chưa cài poppler: cần sếp duyệt thêm `poppler-utils` + `poppler-data` vào
//! `Dockerfile` (xem `docs/architecture.md`, «Việc mốc 4 đã quyết»). PDF không có lớp chữ (sách scan)
//! thì không tách được; OCR để đợt sau.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use super::document::{join_wrapped_lines, normalize};

/// Biến môi trường chứa đường dẫn `pdftotext`.
pub const ENV_BIN: &str = "PDFTOTEXT_BIN";
pub const DEFAULT_BIN: &str = "pdftotext";
/// Dung lượng PDF tối đa nhận vào.
pub const MAX_PDF_BYTES: usize = 20 * 1024 * 1024;
/// Thời gian tối đa cho một lần tách chữ.
pub const TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PdfError {
    /// Máy chủ không có chương trình tách chữ.
    Unsupported(String),
    /// Không phải tệp PDF, hoặc quá dung lượng.
    BadInput(String),
    /// Chương trình chạy lỗi (mã thoát khác 0).
    Failed(String),
    Timeout,
    /// Tách xong nhưng không có chữ: PDF không có lớp chữ (ảnh scan).
    NoText,
}

impl std::fmt::Display for PdfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PdfError::Unsupported(m) => write!(f, "máy chủ chưa hỗ trợ PDF ({m})"),
            PdfError::BadInput(m) => write!(f, "{m}"),
            PdfError::Failed(m) => write!(f, "tách chữ PDF lỗi: {m}"),
            PdfError::Timeout => write!(f, "tách chữ PDF quá {} giây", TIMEOUT.as_secs()),
            PdfError::NoText => write!(f, "PDF không có lớp chữ (có thể là ảnh scan)"),
        }
    }
}

/// Chương trình tách chữ đang dùng.
pub fn configured_bin() -> String {
    std::env::var(ENV_BIN)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_BIN.to_string())
}

fn temp_path() -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("lingora-{}-{nanos}-{n}.pdf", std::process::id()))
}

/// Tách chữ bằng chương trình đã cấu hình.
pub async fn extract_text(bytes: &[u8]) -> Result<String, PdfError> {
    extract_text_with(&configured_bin(), bytes, TIMEOUT).await
}

/// Tách chữ bằng chương trình `bin` (`bin -q -enc UTF-8 <tệp> -`), tối đa `timeout`. Chữ trả về đã
/// chuẩn hoá và đã ghép các dòng bị ngắt giữa câu.
pub async fn extract_text_with(
    bin: &str,
    bytes: &[u8],
    timeout: Duration,
) -> Result<String, PdfError> {
    if bytes.len() > MAX_PDF_BYTES {
        return Err(PdfError::BadInput(format!(
            "PDF lớn quá {} MB",
            MAX_PDF_BYTES / 1024 / 1024
        )));
    }
    if !bytes.starts_with(b"%PDF-") {
        return Err(PdfError::BadInput("tệp không phải PDF".to_string()));
    }
    let path = temp_path();
    tokio::fs::write(&path, bytes)
        .await
        .map_err(|e| PdfError::Failed(format!("không ghi được tệp tạm: {e}")))?;
    let run = tokio::process::Command::new(bin)
        .arg("-q")
        .arg("-enc")
        .arg("UTF-8")
        .arg(&path)
        .arg("-")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output();
    let result = tokio::time::timeout(timeout, run).await;
    let _ = tokio::fs::remove_file(&path).await;
    let output = match result {
        Err(_) => return Err(PdfError::Timeout),
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(PdfError::Unsupported(format!(
                "không tìm thấy chương trình «{bin}»"
            )))
        }
        Ok(Err(e)) => return Err(PdfError::Failed(format!("không chạy được «{bin}»: {e}"))),
        Ok(Ok(o)) => o,
    };
    if !output.status.success() {
        let err: String = String::from_utf8_lossy(&output.stderr)
            .trim()
            .chars()
            .take(300)
            .collect();
        let code = output
            .status
            .code()
            .map(|c| c.to_string())
            .unwrap_or_else(|| "bị dừng".to_string());
        return Err(PdfError::Failed(if err.is_empty() {
            format!("mã thoát {code}")
        } else {
            format!("mã thoát {code}: {err}")
        }));
    }
    let raw = String::from_utf8_lossy(&output.stdout);
    let text = normalize(&join_wrapped_lines(&normalize(&raw)));
    if text.is_empty() {
        return Err(PdfError::NoText);
    }
    Ok(text)
}
