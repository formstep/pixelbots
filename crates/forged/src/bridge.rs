//! `forged mcp`: Forge's tools as an MCP server, for a bot's Claude Code
//! session (ADR 0006).
//!
//! Claude Code starts it as a child and talks MCP over its stdio; it passes
//! `tools/list` and `tools/call` on to forged's socket as `tool.list` and
//! `tool.call`, on a connection that said hello with the session's token
//! (`FORGE_SESSION_TOKEN`). forged decides, journals and runs each call; this
//! only carries it. If forged goes away, the session can't do anything, so
//! it ends the session's process group: Claude Code would otherwise wait on
//! its call, or carry on without tools.

use forge_proto::{
    HelloParams, Incoming, PROTOCOL_VERSION, Request, RpcError, ToolCallParams, ToolCallResult,
    ToolList, decode, encode, method,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::net::unix::OwnedWriteHalf;
use tokio::sync::{mpsc, oneshot};

/// The variables Claude Code is given for this server.
pub const SOCKET_VAR: &str = "FORGE_SOCKET";
pub const TOKEN_VAR: &str = "FORGE_SESSION_TOKEN";

/// The MCP protocol version spoken when the client names none.
const MCP_VERSION: &str = "2025-06-18";

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, RpcError>>>>>;

/// A connection to forged as a bot's session.
struct Forged {
    writer: tokio::sync::Mutex<OwnedWriteHalf>,
    pending: Pending,
    next_id: AtomicU64,
}

impl Forged {
    async fn connect(socket: &PathBuf, token: String) -> anyhow::Result<Self> {
        let stream = UnixStream::connect(socket).await?;
        let (read, write) = stream.into_split();
        let pending: Pending = Arc::default();
        tokio::spawn(read_replies(BufReader::new(read), Arc::clone(&pending)));
        let forged = Self {
            writer: tokio::sync::Mutex::new(write),
            pending,
            next_id: AtomicU64::new(1),
        };
        let hello = HelloParams {
            client: concat!("forged-mcp ", env!("CARGO_PKG_VERSION")).into(),
            protocol: PROTOCOL_VERSION,
            session: Some(token),
        };
        forged
            .call(method::HELLO, serde_json::to_value(hello)?)
            .await
            .map_err(|e| anyhow::anyhow!("forged refused this session: {}", e.message))?;
        Ok(forged)
    }

    async fn call(&self, name: &str, params: Value) -> Result<Value, RpcError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.pending
            .lock()
            .map_err(|_poisoned| gone())?
            .insert(id, tx);
        let line = encode(&Request::new(id, name, params));
        if self
            .writer
            .lock()
            .await
            .write_all(line.as_bytes())
            .await
            .is_err()
        {
            return Err(gone());
        }
        rx.await.map_err(|_closed| gone())?
    }
}

fn gone() -> RpcError {
    RpcError::new(forge_proto::code::INTERNAL, "forged is gone")
}

/// Hand each reply to its caller. When forged closes the socket, the
/// session ends.
async fn read_replies(mut read: BufReader<tokio::net::unix::OwnedReadHalf>, pending: Pending) {
    let mut line = String::new();
    loop {
        line.clear();
        match read.read_line(&mut line).await {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let Ok(Incoming::Response(reply)) = decode(&line) else {
            continue;
        };
        let Some(id) = reply.id else { continue };
        let waiting = pending.lock().ok().and_then(|mut p| p.remove(&id));
        if let Some(tx) = waiting {
            let result = match reply.error {
                Some(e) => Err(e),
                None => Ok(reply.result.unwrap_or(Value::Null)),
            };
            let _ = tx.send(result);
        }
    }
    end_session();
}

/// End the session this server belongs to: its process group, if Claude
/// Code leads it (forged starts each session in a group of its own). Run by
/// hand, nothing is killed but this.
fn end_session() {
    use nix::unistd::{getpgrp, getppid};
    let group = getpgrp();
    if group == getppid() {
        let _ = nix::sys::signal::killpg(group, nix::sys::signal::Signal::SIGKILL);
    }
    std::process::exit(1);
}

/// Serve MCP on stdio until Claude Code closes it.
pub async fn serve() -> anyhow::Result<()> {
    let socket: PathBuf = std::env::var_os(SOCKET_VAR)
        .ok_or_else(|| anyhow::anyhow!("{SOCKET_VAR} isn't set"))?
        .into();
    let token =
        std::env::var(TOKEN_VAR).map_err(|_unset| anyhow::anyhow!("{TOKEN_VAR} isn't set"))?;
    let forged = Arc::new(Forged::connect(&socket, token).await?);

    let (out, mut outbox) = mpsc::unbounded_channel::<Value>();
    let writer = tokio::spawn(async move {
        let mut stdout = tokio::io::stdout();
        while let Some(msg) = outbox.recv().await {
            let line = msg.to_string() + "\n";
            if stdout.write_all(line.as_bytes()).await.is_err() || stdout.flush().await.is_err() {
                break;
            }
        }
    });
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    while let Some(line) = lines.next_line().await? {
        let Ok(msg) = serde_json::from_str::<Value>(&line) else {
            let _ = out.send(error(&Value::Null, -32700, "not JSON"));
            continue;
        };
        // Notifications need no answer.
        let Some(id) = msg.get("id").cloned() else {
            continue;
        };
        let (forged, out) = (Arc::clone(&forged), out.clone());
        // Calls run side by side; forged takes them one at a time.
        tokio::spawn(async move {
            let reply = answer(&forged, &msg).await;
            let _ = out.send(match reply {
                Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                Err((code, message)) => error(&id, code, &message),
            });
        });
    }
    drop(out);
    let _ = writer.await;
    Ok(())
}

fn error(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// The answer to one MCP request.
async fn answer(forged: &Forged, msg: &Value) -> Result<Value, (i64, String)> {
    let params = &msg["params"];
    let failed = |e: RpcError| (-32603, e.message);
    match msg["method"].as_str().unwrap_or_default() {
        "initialize" => Ok(json!({
            "protocolVersion": params["protocolVersion"].as_str().unwrap_or(MCP_VERSION),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "forge", "version": env!("CARGO_PKG_VERSION") },
        })),
        "ping" => Ok(json!({})),
        "tools/list" => {
            let listed = forged
                .call(method::TOOL_LIST, Value::Null)
                .await
                .map_err(failed)?;
            let listed: ToolList =
                serde_json::from_value(listed).map_err(|e| (-32603, e.to_string()))?;
            let tools: Vec<Value> = listed
                .tools
                .into_iter()
                .map(|t| {
                    json!({
                        "name": t.name,
                        "description": t.description,
                        "inputSchema": t.input_schema,
                    })
                })
                .collect();
            Ok(json!({ "tools": tools }))
        }
        "tools/call" => {
            let call = ToolCallParams {
                name: params["name"].as_str().unwrap_or_default().to_string(),
                arguments: params.get("arguments").cloned().unwrap_or(Value::Null),
            };
            let params = serde_json::to_value(call).map_err(|e| (-32603, e.to_string()))?;
            let done = forged
                .call(method::TOOL_CALL, params)
                .await
                .map_err(failed)?;
            let done: ToolCallResult =
                serde_json::from_value(done).map_err(|e| (-32603, e.to_string()))?;
            let mut content = vec![json!({ "type": "text", "text": done.text })];
            if let Some(image) = done.image {
                content.push(json!({
                    "type": "image",
                    "data": image.data,
                    "mimeType": image.mime_type,
                }));
            }
            Ok(json!({ "content": content, "isError": done.is_error }))
        }
        other => Err((-32601, format!("there's no method `{other}`"))),
    }
}
