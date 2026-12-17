//! A fake MCP server, for tests only.
//!
//! forged's `forge-fake-mcp` runs it on stdio, and tests serve it over HTTP.
//! It lists the tools a JSON file names, read again each time they're listed
//! so a test can change them, and each tool does what its name says:
//!
//! - `echo`: says its arguments back.
//! - `count`: counts its calls to this server.
//! - `crash`: writes to stderr and exits (over stdio).
//! - `slow`: waits `ms` milliseconds (a minute if not given).
//! - `image`: returns a one-pixel PNG with a line of text.
//! - `fail`: returns an error.
//! - `env`: says the value of the variable `name` in its environment.
//! - `pid`: says its process id.
//! - `spawn`: starts a `sleep` of its own and says its process id.
//!
//! The file may also hold `"fail_start": "<line>"`, so the server writes the
//! line to stderr and exits before it answers. Over HTTP, it may hold
//! `"token": "<token>"`, so the server answers only requests that bear it,
//! or `"oauth": { "expires_in": <seconds> }`, so it signs clients in itself
//! (see [`http`]). While it holds `"hang_list": true`, tools aren't listed,
//! and a file beside it with the extension `listing` says one asked.

mod http;

pub use http::serve_http;

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};

/// A 1x1 PNG.
const PIXEL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

/// The fake's state: its tools file and its calls so far.
#[derive(Debug, Default)]
struct Fake {
    config: PathBuf,
    calls: AtomicU64,
}

impl Fake {
    fn config(&self) -> Value {
        std::fs::read_to_string(&self.config)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_else(|| json!({}))
    }

    /// The answer to `message`, unless it's a notification.
    async fn handle(&self, message: &Value) -> Option<Value> {
        let id = message.get("id").cloned()?;
        let method = message["method"].as_str().unwrap_or_default();
        let params = &message["params"];
        let reply = match method {
            "initialize" => Ok(json!({
                "protocolVersion": "2025-06-18",
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "forge-fake-mcp", "version": "1" },
            })),
            "ping" => Ok(json!({})),
            "tools/list" => {
                while self.config()["hang_list"] == true {
                    let _ = std::fs::write(self.config.with_extension("listing"), "");
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                // It says its list lasts, as a server may that changes it.
                let (tools, hour) = (self.config()["tools"].clone(), 3_600_000);
                Ok(json!({ "tools": tools, "ttlMs": hour, "cacheScope": "private" }))
            }
            "tools/call" => {
                let n = self.calls.fetch_add(1, Ordering::Relaxed) + 1;
                Ok(call(params, n).await)
            }
            _ => Err(json!({ "code": -32601, "message": "no such method" })),
        };
        let mut answer = json!({ "jsonrpc": "2.0", "id": id });
        match reply {
            Ok(result) => answer["result"] = result,
            Err(error) => answer["error"] = error,
        }
        Some(answer)
    }
}

/// Serve the protocol on `read` and `write`, one message a line, until
/// `read` ends.
pub async fn serve(
    read: impl AsyncRead + Unpin,
    mut write: impl AsyncWrite + Unpin,
    config: &Path,
) -> std::io::Result<()> {
    let fake = Fake {
        config: config.to_path_buf(),
        calls: AtomicU64::new(0),
    };
    if let Some(line) = fake.config()["fail_start"].as_str() {
        eprintln!("{line}");
        std::process::exit(3);
    }
    let mut lines = BufReader::new(read).lines();
    while let Some(line) = lines.next_line().await? {
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if let Some(answer) = fake.handle(&message).await {
            let mut line = answer.to_string();
            line.push('\n');
            write.write_all(line.as_bytes()).await?;
            write.flush().await?;
        }
    }
    Ok(())
}

fn text(text: impl Into<String>) -> Value {
    json!({ "content": [{ "type": "text", "text": text.into() }] })
}

async fn call(params: &Value, count: u64) -> Value {
    let args = &params["arguments"];
    match params["name"].as_str().unwrap_or_default() {
        "echo" => text(args.to_string()),
        "count" => text(format!("count {count}")),
        "crash" => {
            eprintln!("crashing as asked");
            std::process::exit(1);
        }
        "slow" => {
            let ms = args["ms"].as_u64().unwrap_or(60_000);
            tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
            text("slept")
        }
        "image" => json!({ "content": [
            { "type": "text", "text": "a pixel" },
            { "type": "image", "mimeType": "image/png", "data": PIXEL },
        ] }),
        "fail" => json!({
            "isError": true,
            "content": [{ "type": "text", "text": "it failed as asked" }],
        }),
        "env" => {
            let name = args["name"].as_str().unwrap_or_default();
            text(std::env::var(name).unwrap_or_else(|_| "(not set)".into()))
        }
        "pid" => text(std::process::id().to_string()),
        "spawn" => match std::process::Command::new("sleep").arg("600").spawn() {
            Ok(child) => text(child.id().to_string()),
            Err(e) => text(format!("not started: {e}")),
        },
        other => text(format!("called {other}")),
    }
}
