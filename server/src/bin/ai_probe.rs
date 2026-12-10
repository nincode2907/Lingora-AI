//! `ai_probe`: gọi model thật cho cả 13 loại việc AI với bộ đầu vào mẫu cố định
//! (`server/tests/fixtures/ai_probe/<loại việc>.json`), đo tỉ lệ qua kiểm khuôn và thời gian gọi.
//!
//! Dùng lại đúng lời nhắc (`ai::prompt_for`) và phần kiểm khuôn (`ai::check_shape`) của hàng đợi.
//! Không mở CSDL nào, không ghi gì vào dữ liệu học; chỉ in bảng kết quả và (tuỳ chọn) ghi câu trả
//! thô ra tệp JSON Lines để đọc và nhận xét chất lượng.
//!
//! ```text
//! cargo run --bin ai_probe -- --url http://127.0.0.1:15600/chat \
//!     --host-header codex-server.localhost --reasoning low [--model gpt-6-luna] \
//!     [--kinds word_enrich,kanji_enrich] [--parallel 2] [--out /tmp/probe-low.jsonl]
//! ```

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use anyhow::{bail, Context, Result};
use lingora::ai::client::{AiClient, AiRequest, HttpAiClient};
use lingora::ai::{self, schema, settings};
use serde_json::{json, Value};
use tokio::sync::Semaphore;

struct Args {
    url: String,
    host_header: String,
    model: String,
    reasoning: String,
    kinds: Vec<String>,
    fixtures: PathBuf,
    parallel: usize,
    out: Option<PathBuf>,
}

fn usage() -> &'static str {
    "cách dùng: ai_probe --url http://127.0.0.1:15600/chat [--host-header codex-server.localhost] \
     [--model gpt-6-luna] [--reasoning low] [--kinds a,b] [--fixtures DIR] [--parallel N] [--out FILE]"
}

fn parse_args() -> Result<Args> {
    let mut a = Args {
        url: String::new(),
        host_header: String::new(),
        model: settings::DEFAULT_MODEL.to_string(),
        reasoning: settings::DEFAULT_REASONING.to_string(),
        kinds: schema::ALL_KINDS.iter().map(|k| k.to_string()).collect(),
        fixtures: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ai_probe"),
        parallel: 1,
        out: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut value = || it.next().with_context(|| format!("{flag} thiếu giá trị"));
        match flag.as_str() {
            "--url" => a.url = value()?,
            "--host-header" => a.host_header = value()?,
            "--model" => a.model = value()?,
            "--reasoning" => a.reasoning = value()?,
            "--kinds" => {
                a.kinds = value()?
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect()
            }
            "--fixtures" => a.fixtures = PathBuf::from(value()?),
            "--parallel" => a.parallel = value()?.parse().context("--parallel phải là số")?,
            "--out" => a.out = Some(PathBuf::from(value()?)),
            "-h" | "--help" => {
                println!("{}", usage());
                std::process::exit(0);
            }
            other => bail!("cờ lạ: {other}\n{}", usage()),
        }
    }
    if a.url.is_empty() {
        bail!("thiếu --url\n{}", usage());
    }
    // Cùng phần kiểm như khi lưu cài đặt trong app.
    settings::validate(&settings::AiSettings {
        model: a.model.clone(),
        reasoning: a.reasoning.clone(),
        overrides: vec![],
    })
    .map_err(anyhow::Error::msg)?;
    for k in &a.kinds {
        if schema::version_of(k).is_none() {
            bail!("loại việc lạ: {k}");
        }
    }
    a.parallel = a.parallel.clamp(1, 4);
    Ok(a)
}

/// Kết quả một mẫu.
struct Outcome {
    kind: String,
    sample: usize,
    ms: u128,
    error: Option<String>,
    raw: Option<String>,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = parse_args()?;
    let client = Arc::new(HttpAiClient::from_url(&args.url)?.with_host_header(&args.host_header)?);
    let mut samples = Vec::new();
    for kind in &args.kinds {
        let path = args.fixtures.join(format!("{kind}.json"));
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("không đọc được {}", path.display()))?;
        let inputs: Vec<Value> =
            serde_json::from_str(&text).with_context(|| format!("{} hỏng", path.display()))?;
        for (i, input) in inputs.into_iter().enumerate() {
            samples.push((kind.clone(), i + 1, input.to_string()));
        }
    }
    eprintln!(
        "ai_probe: {} mẫu, model {}, effort {}, song song {}",
        samples.len(),
        args.model,
        args.reasoning,
        args.parallel
    );

    let gate = Arc::new(Semaphore::new(args.parallel));
    let mut tasks = Vec::new();
    for (kind, sample, input) in samples {
        let client = client.clone();
        let gate = gate.clone();
        let (model, reasoning) = (args.model.clone(), args.reasoning.clone());
        tasks.push(tokio::spawn(async move {
            let _permit = gate.acquire_owned().await;
            let prompt = match ai::prompt_for(&kind, &input) {
                Ok(p) => p,
                Err(e) => {
                    return Outcome {
                        kind,
                        sample,
                        ms: 0,
                        error: Some(format!("đầu vào mẫu hỏng: {e}")),
                        raw: None,
                    }
                }
            };
            let req = AiRequest {
                kind: kind.clone(),
                schema_version: schema::version_of(&kind).unwrap_or(0),
                prompt,
                model,
                reasoning,
            };
            let started = Instant::now();
            let reply = client.complete(&req).await;
            let ms = started.elapsed().as_millis();
            let (error, raw) = match reply {
                Ok(text) => (
                    ai::check_shape(&kind, &input, &text)
                        .err()
                        .map(|e| format!("sai khuôn: {e}")),
                    Some(text),
                ),
                Err(e) => (Some(format!("{e:#}")), None),
            };
            eprintln!(
                "  {kind} #{sample}: {} ({ms} ms)",
                if error.is_none() { "qua" } else { "trượt" }
            );
            Outcome {
                kind,
                sample,
                ms,
                error,
                raw,
            }
        }));
    }
    let mut outcomes = Vec::new();
    for t in tasks {
        outcomes.push(t.await?);
    }

    if let Some(path) = &args.out {
        let mut lines = String::new();
        for o in &outcomes {
            lines.push_str(
                &json!({
                    "kind": o.kind,
                    "sample": o.sample,
                    "model": args.model,
                    "reasoning": args.reasoning,
                    "ms": o.ms,
                    "ok": o.error.is_none(),
                    "error": o.error,
                    "raw": o.raw,
                })
                .to_string(),
            );
            lines.push('\n');
        }
        std::fs::write(path, lines)
            .with_context(|| format!("không ghi được {}", path.display()))?;
    }

    println!(
        "| Loại việc | Qua khuôn | Thời gian (ms) trung bình / lớn nhất | Lỗi đầu tiên |\n|---|---|---|---|"
    );
    let (mut total, mut passed) = (0, 0);
    for kind in &args.kinds {
        let rows: Vec<&Outcome> = outcomes.iter().filter(|o| &o.kind == kind).collect();
        let ok = rows.iter().filter(|o| o.error.is_none()).count();
        total += rows.len();
        passed += ok;
        let times: Vec<u128> = rows.iter().map(|o| o.ms).collect();
        let avg = if times.is_empty() {
            0
        } else {
            times.iter().sum::<u128>() / times.len() as u128
        };
        let max = times.iter().max().copied().unwrap_or(0);
        let first_err = rows
            .iter()
            .find_map(|o| o.error.as_ref().map(|e| format!("#{}: {e}", o.sample)))
            .map(|e| e.chars().take(160).collect::<String>().replace('|', "/"))
            .unwrap_or_default();
        println!(
            "| {kind} | {ok}/{} | {avg} / {max} | {first_err} |",
            rows.len()
        );
    }
    println!(
        "\nTổng: {passed}/{total} mẫu qua kiểm khuôn (model {}, effort {}).",
        args.model, args.reasoning
    );
    Ok(())
}
