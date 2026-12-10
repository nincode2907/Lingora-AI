//! Phần gọi codex-server. Chỉ module `ai` dùng tệp này.
//!
//! Giao thức (đã đối chiếu với codex-server, xem `docs/architecture.md`): app gửi
//! `POST <CODEX_SERVER_URL>` (thường là `/chat`) thân JSON
//! `{"prompt": "...", "model": "...", "reasoning": "..."}` và nhận lại `{"ok": true, "output": "..."}`.
//! `/chat` từ chối trường lạ (400), nên loại việc và phiên bản khuôn không gửi đi; model và effort
//! lấy từ cài đặt trong app (`ai::settings`). `GET /health` cùng máy và cổng cho biết codex-server
//! còn sống (không phải lời gọi AI). Thân trả về là JSON có một trong các trường chuỗi `output`, `text`, `result`,
//! `content`, `response` thì lấy trường đó; nếu không thì lấy nguyên thân.
//! Phần kiểm khuôn ở `schema.rs` quyết định kết quả có được lưu hay không.
//!
//! HTTP/1.1 thuần qua `tokio::net::TcpStream` (chỉ `http://`, không TLS) để không thêm phụ thuộc:
//! codex-server chạy trong mạng máy (host.docker.internal hoặc mạng Docker).
//!
//! codex-server chỉ nhận header `Host` là `localhost`, `127.0.0.1` hoặc `codex-server.localhost`
//! (chống DNS rebinding). Gọi từ container qua `host.docker.internal` thì đặt
//! `CODEX_SERVER_HOST_HEADER=codex-server.localhost`, như soul-core.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Một lời gọi AI.
#[derive(Debug, Clone, PartialEq)]
pub struct AiRequest {
    pub kind: String,
    pub schema_version: i64,
    pub prompt: String,
    /// Model gửi codex-server (rỗng thì không gửi, codex-server dùng model mặc định của nó).
    pub model: String,
    /// Mức effort gửi codex-server (rỗng thì không gửi).
    pub reasoning: String,
}

pub type AiFuture<'a> = Pin<Box<dyn Future<Output = Result<String>> + Send + 'a>>;

/// Nơi trả lời lời gọi AI: codex-server thật ([`HttpAiClient`]) hoặc bản giả trong test
/// ([`ScriptedAi`]).
pub trait AiClient: Send + Sync {
    fn complete<'a>(&'a self, req: &'a AiRequest) -> AiFuture<'a>;

    /// Hỏi codex-server còn sống không (`GET /health`); trả thân JSON. Không phải lời gọi AI.
    fn health(&self) -> AiFuture<'_> {
        Box::pin(async { Err(anyhow!("bản này không kiểm được kết nối")) })
    }
}

/// Thời gian chờ tối đa cho một lời gọi.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(180);
/// Thời gian chờ tối đa khi hỏi `/health`.
pub const HEALTH_TIMEOUT: Duration = Duration::from_secs(5);
/// Cỡ thân trả về tối đa nhận.
const MAX_BODY: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpAiClient {
    host: String,
    port: u16,
    path: String,
    timeout: Duration,
    /// Header `Host` gửi đi thay cho tên máy trong URL (`CODEX_SERVER_HOST_HEADER`).
    host_header: Option<String>,
}

impl HttpAiClient {
    /// Đọc `CODEX_SERVER_URL` dạng `http://host[:port][/path]`. `https://` chưa hỗ trợ.
    pub fn from_url(url: &str) -> Result<Self> {
        let url = url.trim();
        let rest = url.strip_prefix("http://").ok_or_else(|| {
            anyhow!("CODEX_SERVER_URL phải bắt đầu bằng http:// (chưa hỗ trợ https)")
        })?;
        let (authority, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, "/"),
        };
        if authority.is_empty() {
            bail!("CODEX_SERVER_URL thiếu tên máy");
        }
        let port_part = if authority.ends_with(']') {
            None
        } else {
            authority.rsplit_once(':')
        };
        let (host, port) = match port_part {
            Some((h, p)) => {
                if h.is_empty() {
                    bail!("CODEX_SERVER_URL thiếu tên máy");
                }
                // Không đưa phần nào của URL vào thông báo (có thể có thông tin xác thực).
                let port: u16 = p
                    .parse()
                    .context("cổng trong CODEX_SERVER_URL không phải số hợp lệ")?;
                (h.to_string(), port)
            }
            _ => (authority.to_string(), 80),
        };
        Ok(Self {
            host,
            port,
            path: path.to_string(),
            timeout: CALL_TIMEOUT,
            host_header: None,
        })
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Gửi header `Host` này thay cho tên máy trong URL. Chuỗi rỗng là không đổi.
    pub fn with_host_header(mut self, host: &str) -> Result<Self> {
        let host = host.trim();
        if host.contains(['\r', '\n', ' ', '/']) {
            bail!("CODEX_SERVER_HOST_HEADER không hợp lệ");
        }
        self.host_header = (!host.is_empty()).then(|| host.to_string());
        Ok(self)
    }

    /// Phần đầu của request POST tới đường dẫn đã đặt (để kiểm trong test).
    #[cfg(test)]
    fn request_head(&self, body_len: usize) -> String {
        self.head_for("POST", &self.path, body_len)
    }

    /// Đường `/health`: cùng thư mục với đường `/chat` đã cấu hình (`/x/chat` → `/x/health`).
    fn health_path(&self) -> String {
        let dir = &self.path[..self.path.rfind('/').map_or(0, |i| i + 1)];
        format!("{}/health", dir.trim_end_matches('/'))
    }

    fn head_for(&self, method: &str, path: &str, body_len: usize) -> String {
        let host_header = match &self.host_header {
            Some(h) => h.clone(),
            None if self.port == 80 => self.host.clone(),
            None => format!("{}:{}", self.host, self.port),
        };
        format!(
            "{method} {path} HTTP/1.1\r\nHost: {host_header}\r\nContent-Type: application/json\r\n\
             Accept: application/json\r\nContent-Length: {body_len}\r\nConnection: close\r\n\r\n"
        )
    }

    async fn post(&self, body: &str) -> Result<String> {
        let body = self.send("POST", &self.path, body).await?;
        Ok(extract_text(&body))
    }

    /// Gửi một request, trả thân khi mã 2xx.
    async fn send(&self, method: &str, path: &str, body: &str) -> Result<String> {
        let addr = format!("{}:{}", self.host.trim_matches(['[', ']']), self.port);
        let mut stream = tokio::net::TcpStream::connect(&addr)
            .await
            .context("không kết nối được codex-server")?;
        let head = self.head_for(method, path, body.len());
        stream.write_all(head.as_bytes()).await?;
        stream.write_all(body.as_bytes()).await?;
        stream.flush().await?;
        let mut buf = Vec::new();
        let mut chunk = [0u8; 16 * 1024];
        loop {
            let n = stream.read(&mut chunk).await?;
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&chunk[..n]);
            if buf.len() > MAX_BODY {
                bail!("codex-server trả về quá {MAX_BODY} byte");
            }
        }
        let (status, body) = parse_response(&buf)?;
        if !(200..300).contains(&status) {
            // Chỉ ghi mã HTTP: thân lỗi có thể chứa thông tin không nên vào nhật ký.
            bail!("codex-server trả mã {status}");
        }
        Ok(body)
    }
}

impl AiClient for HttpAiClient {
    fn complete<'a>(&'a self, req: &'a AiRequest) -> AiFuture<'a> {
        Box::pin(async move {
            let body = request_body(req);
            tokio::time::timeout(self.timeout, self.post(&body))
                .await
                .map_err(|_| anyhow!("codex-server không trả lời sau {:?}", self.timeout))?
        })
    }

    fn health(&self) -> AiFuture<'_> {
        Box::pin(async move {
            tokio::time::timeout(HEALTH_TIMEOUT, self.send("GET", &self.health_path(), ""))
                .await
                .map_err(|_| anyhow!("codex-server không trả lời /health sau {HEALTH_TIMEOUT:?}"))?
        })
    }
}

/// Thân gửi codex-server: `prompt`, cùng `model` và `reasoning` khi có (`/chat` trả 400 khi có
/// trường lạ hoặc giá trị effort lạ).
fn request_body(req: &AiRequest) -> String {
    let mut body = json!({ "prompt": req.prompt });
    if !req.model.is_empty() {
        body["model"] = json!(req.model);
    }
    if !req.reasoning.is_empty() {
        body["reasoning"] = json!(req.reasoning);
    }
    body.to_string()
}

/// Tách mã trạng thái và thân (xử lý `Transfer-Encoding: chunked`).
fn parse_response(raw: &[u8]) -> Result<(u16, String)> {
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| anyhow!("trả lời HTTP thiếu phần đầu"))?;
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let body = &raw[split + 4..];
    let mut lines = head.split("\r\n");
    let status: u16 = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| anyhow!("dòng trạng thái HTTP không hợp lệ"))?;
    let chunked = lines.any(|l| {
        let l = l.to_ascii_lowercase();
        l.starts_with("transfer-encoding:") && l.contains("chunked")
    });
    let body = if chunked {
        dechunk(body)?
    } else {
        body.to_vec()
    };
    let text = String::from_utf8(body).context("thân trả lời không phải UTF-8")?;
    Ok((status, text))
}

fn dechunk(mut body: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let line_end = body
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or_else(|| anyhow!("khối chunked hỏng"))?;
        let size_str = String::from_utf8_lossy(&body[..line_end]).to_string();
        let size_str = size_str.split(';').next().unwrap_or("").trim().to_string();
        let size = usize::from_str_radix(&size_str, 16)
            .map_err(|_| anyhow!("cỡ khối chunked không phải số hex"))?;
        body = &body[line_end + 2..];
        if size == 0 {
            break;
        }
        if body.len() < size {
            bail!("khối chunked thiếu dữ liệu");
        }
        out.extend_from_slice(&body[..size]);
        body = &body[size..];
        body = body.strip_prefix(b"\r\n").unwrap_or(body);
    }
    Ok(out)
}

/// Lấy chữ trả lời từ thân: trường chuỗi quen thuộc nếu thân là JSON, không thì nguyên thân.
pub fn extract_text(body: &str) -> String {
    if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(body) {
        for key in ["output", "text", "result", "content", "response"] {
            if let Some(Value::String(s)) = map.get(key) {
                return s.clone();
            }
        }
    }
    body.to_string()
}

/// Hàm trả lời của bản giả.
type ReplyFn = Box<dyn Fn(&AiRequest) -> Result<String> + Send + Sync>;

/// Bản giả cho test: trả lời bằng một hàm, đếm số lần gọi và giữ lại các lời gọi.
pub struct ScriptedAi {
    reply: ReplyFn,
    calls: AtomicUsize,
    seen: Mutex<Vec<AiRequest>>,
}

impl ScriptedAi {
    pub fn new(reply: impl Fn(&AiRequest) -> Result<String> + Send + Sync + 'static) -> Self {
        Self {
            reply: Box::new(reply),
            calls: AtomicUsize::new(0),
            seen: Mutex::new(Vec::new()),
        }
    }

    /// Luôn lỗi (giả codex-server bị ngắt).
    pub fn failing() -> Self {
        Self::new(|_| Err(anyhow!("codex-server bị ngắt (giả)")))
    }

    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    pub fn requests(&self) -> Vec<AiRequest> {
        self.seen.lock().map(|v| v.clone()).unwrap_or_default()
    }
}

impl AiClient for ScriptedAi {
    fn complete<'a>(&'a self, req: &'a AiRequest) -> AiFuture<'a> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut seen) = self.seen.lock() {
            seen.push(req.clone());
        }
        let out = (self.reply)(req);
        Box::pin(async move { out })
    }

    fn health(&self) -> AiFuture<'_> {
        Box::pin(async { Ok(r#"{"ok":true,"active_requests":0,"queued_requests":0}"#.to_string()) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_url_forms() {
        let c = HttpAiClient::from_url("http://host.docker.internal:16300/v1/run").unwrap();
        assert_eq!(c.host, "host.docker.internal");
        assert_eq!(c.port, 16300);
        assert_eq!(c.path, "/v1/run");
        let c = HttpAiClient::from_url("http://codex").unwrap();
        assert_eq!((c.port, c.path.as_str()), (80, "/"));
        assert_eq!(c.health_path(), "/health");
        let c = HttpAiClient::from_url("http://codex:1/x/chat").unwrap();
        assert_eq!(c.health_path(), "/x/health");
        assert!(HttpAiClient::from_url("https://codex").is_err());
        assert!(HttpAiClient::from_url("http://:80").is_err());
    }

    /// Lần gọi thật đầu tiên (10/12/2026): `/chat` trả 400 vì `task`, `schema_version`, và 403
    /// `invalid_host` khi gọi từ container với `Host: host.docker.internal:15600`. Mục #40: `curl`
    /// thật với `model: gpt-6-luna`, `reasoning: low|medium|high` trả 200, `reasoning: foo` trả 400.
    #[test]
    fn sends_prompt_model_and_reasoning_with_the_configured_host_header() {
        let mut req = AiRequest {
            kind: "word_enrich".into(),
            schema_version: 1,
            prompt: "p".into(),
            model: "gpt-6-luna".into(),
            reasoning: "low".into(),
        };
        let body: Value = serde_json::from_str(&request_body(&req)).unwrap();
        assert_eq!(
            body,
            json!({"prompt": "p", "model": "gpt-6-luna", "reasoning": "low"})
        );
        req.model.clear();
        req.reasoning.clear();
        assert_eq!(request_body(&req), r#"{"prompt":"p"}"#);
        let c = HttpAiClient::from_url("http://host.docker.internal:15600/chat").unwrap();
        assert!(c
            .request_head(5)
            .starts_with("POST /chat HTTP/1.1\r\nHost: host.docker.internal:15600\r\n"));
        let c = c.with_host_header(" codex-server.localhost ").unwrap();
        assert!(c
            .request_head(5)
            .starts_with("POST /chat HTTP/1.1\r\nHost: codex-server.localhost\r\n"));
        assert!(c
            .head_for("GET", "/health", 0)
            .starts_with("GET /health HTTP/1.1\r\nHost: codex-server.localhost\r\n"));
        assert!(c.clone().with_host_header("a\r\nX: y").is_err());
        assert!(c.with_host_header("").unwrap().host_header.is_none());
    }

    #[test]
    fn reads_plain_and_chunked_bodies() {
        let raw = b"HTTP/1.1 200 OK\r\nContent-Length: 13\r\n\r\n{\"output\":\"x\"}";
        let (status, body) = parse_response(raw).unwrap();
        assert_eq!(status, 200);
        assert_eq!(extract_text(&body), "x");
        let raw = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nabcd\r\n3\r\nefg\r\n0\r\n\r\n";
        let (_, body) = parse_response(raw).unwrap();
        assert_eq!(body, "abcdefg");
        assert_eq!(extract_text("{\"meanings_vi\":[]}"), "{\"meanings_vi\":[]}");
    }
}
