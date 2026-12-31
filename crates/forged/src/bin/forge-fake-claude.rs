//! A stand-in for the `claude` CLI, for Forge's tests and for trying Forge
//! without a model.
//!
//! It speaks Claude Code's headless protocol (`-p`, `stream-json` in and
//! out), starts the MCP server its config names and calls its tools, but its
//! model is Forge's fake one: scripted by a test through the socket in
//! `FORGE_FAKE_MODEL`, or an echo. A session is kept in the folder it runs
//! in (Forge gives each run its own), so `--resume` works there, and a call
//! left without a result is marked as Claude Code marks it. Its pid is in
//! `fake-claude.pid` there, for a test to kill it as a crash would. It refuses to start without the
//! flags that keep Claude Code to Forge's tools, so a launch that forgets one
//! fails the tests.
//!
//! What it says to `/usage` is in [`usage`]. With a file `logged-out` in the
//! home folder, nobody is logged in.

#[path = "forge-fake-claude/clock.rs"]
mod clock;
#[path = "forge-fake-claude/usage.rs"]
mod usage;

use forge_core::conversation::{ChatMessage, ToolCall, ToolSpec};
use forge_llm::{ChatRequest, FakeModel, LlmError, Model, RemoteFake};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::mpsc;

/// What Claude Code records for a call that has no result when a session is
/// resumed.
const INTERRUPTED: &str = "[Tool call interrupted: the session ended before this call's result \
                           was recorded, so its outcome is unknown. Check whether it took effect \
                           before relying on it or running it again.]";

/// The flags without which a session isn't limited to Forge's tools.
const REQUIRED: &[(&str, &str)] = &[
    ("--output-format", "stream-json"),
    ("--input-format", "stream-json"),
    ("--tools", ""),
    ("--strict-mcp-config", ""),
    ("--setting-sources", ""),
    ("--disable-slash-commands", ""),
    ("--permission-mode", "dontAsk"),
    ("--permission-prompts", "none"),
    ("--allowedTools", "mcp__forge__*"),
];

/// Flags that take a value.
const VALUED: &[&str] = &[
    "--output-format",
    "--input-format",
    "--tools",
    "--mcp-config",
    "--setting-sources",
    "--permission-mode",
    "--permission-prompts",
    "--allowedTools",
    "--system-prompt",
    "--model",
    "--effort",
    "--session-id",
    "--resume",
];

/// Flags that stand alone.
const SWITCHES: &[&str] = &[
    "-p",
    "--verbose",
    "--strict-mcp-config",
    "--disable-slash-commands",
    "--include-partial-messages",
];

/// The most model turns one session takes.
const MAX_TURNS: usize = 200;

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.first().map(String::as_str) == Some("auth") {
        if is_logged_out() {
            println!(r#"{{"loggedIn":false,"authMethod":"none"}}"#);
            return ExitCode::FAILURE;
        }
        println!(r#"{{"loggedIn":true,"authMethod":"fake","subscriptionType":"fake"}}"#);
        return ExitCode::SUCCESS;
    }
    if usage::is_asked(&argv) {
        return usage::answer(&argv);
    }
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => return fail(&format!("no runtime: {e}")),
    };
    match parse(&argv).and_then(|args| runtime.block_on(session(args))) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => fail(&why),
    }
}

fn is_logged_out() -> bool {
    std::env::var_os("HOME").is_some_and(|home| PathBuf::from(home).join("logged-out").exists())
}

fn fail(why: &str) -> ExitCode {
    eprintln!("forge-fake-claude: {why}");
    ExitCode::FAILURE
}

struct Args {
    flags: BTreeMap<String, String>,
}

impl Args {
    fn get(&self, flag: &str) -> Option<&str> {
        self.flags.get(flag).map(String::as_str)
    }
}

fn parse(argv: &[String]) -> Result<Args, String> {
    let mut flags = BTreeMap::new();
    let mut words = argv.iter();
    while let Some(word) = words.next() {
        if SWITCHES.contains(&word.as_str()) {
            flags.insert(word.clone(), String::new());
        } else if VALUED.contains(&word.as_str()) {
            let value = words.next().ok_or(format!("`{word}` needs a value"))?;
            flags.insert(word.clone(), value.clone());
        } else {
            return Err(format!("unknown argument `{word}`"));
        }
    }
    for (flag, value) in REQUIRED {
        if flags.get(*flag).map(String::as_str) != Some(*value) {
            return Err(format!("started without `{flag} {value:?}`"));
        }
    }
    if !flags.contains_key("-p") || !flags.contains_key("--mcp-config") {
        return Err("needs `-p` and `--mcp-config`".into());
    }
    if flags.contains_key("--session-id") == flags.contains_key("--resume") {
        return Err("needs one of `--session-id` and `--resume`".into());
    }
    Ok(Args { flags })
}

/// A session as kept on disk: its conversation without the system prompt.
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Kept {
    messages: Vec<ChatMessage>,
}

fn kept_path(id: &str) -> Result<PathBuf, String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return Err(format!("`{id}` isn't a session id"));
    }
    let here = std::env::current_dir().map_err(|e| format!("no folder to run in: {e}"))?;
    Ok(here.join(format!("fake-claude-{id}.json")))
}

fn load(id: &str) -> Result<Kept, String> {
    let text = std::fs::read_to_string(kept_path(id)?)
        .map_err(|e| format!("No conversation found with session ID: {id} ({e})"))?;
    let mut kept: Kept = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    // A call the session ended in the middle of.
    let answered: Vec<String> = kept
        .messages
        .iter()
        .filter_map(|m| m.tool_call_id.clone())
        .collect();
    let dangling: Vec<String> = kept
        .messages
        .iter()
        .flat_map(|m| m.tool_calls.iter().map(|c| c.id.clone()))
        .filter(|id| !answered.contains(id))
        .collect();
    for id in dangling {
        kept.messages
            .push(ChatMessage::tool_result(id, INTERRUPTED));
    }
    Ok(kept)
}

/// Written whole or not at all: a session killed while saving (forged
/// killed under it) keeps the conversation it had, as Claude Code's
/// appended transcript does, instead of an empty file `--resume` can't read.
/// Each process writes its own new file: the one a killed forged started
/// may still be saving as the next forged resumes the session.
fn save(id: &str, kept: &Kept) -> Result<(), String> {
    let path = kept_path(id)?;
    let text = serde_json::to_string(kept).map_err(|e| e.to_string())?;
    let new = path.with_extension(format!("json.{}.new", std::process::id()));
    std::fs::write(&new, text).map_err(|e| e.to_string())?;
    std::fs::rename(new, path).map_err(|e| e.to_string())
}

/// Stop at `point` if `FORGE_FAKE_HOLD` names it, for a test to end the
/// session there: `frozen` (before it reads its message, as macOS holds a
/// program it asks you about), `unsaved` and `saved` (before and after it's
/// first kept, both before its first event), `spoke` (after the first words
/// of a reply), `called` (after a turn's calls). Its pid is in
/// `fake-claude.held` once it's there. It goes on once `fake-claude.go` is
/// there, and gives up after a minute, so a test that failed leaves none
/// behind.
async fn hold(point: &str) -> Result<(), String> {
    if std::env::var("FORGE_FAKE_HOLD").as_deref() != Ok(point) {
        return Ok(());
    }
    std::fs::write("fake-claude.held", format!("{}\n", std::process::id()))
        .map_err(|e| format!("can't write fake-claude.held: {e}"))?;
    for _ in 0..6000 {
        if std::path::Path::new("fake-claude.go").exists() {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    Err(format!("held at `{point}` and never ended"))
}

/// Print one event of the output stream.
fn emit(event: &Value) {
    let mut out = std::io::stdout().lock();
    // A closed stdout means whoever started the session is gone.
    if writeln!(out, "{event}").and_then(|()| out.flush()).is_err() {
        std::process::exit(1);
    }
}

/// A running session.
struct Session {
    id: String,
    kept: Kept,
    /// The MCP server's name in the config, and the server.
    name: String,
    server: Server,
    tools: Vec<ToolSpec>,
    model: Arc<dyn Model>,
    model_name: String,
    system: String,
    partial: bool,
}

async fn session(args: Args) -> Result<(), String> {
    hold("frozen").await?;
    let (id, mut kept) = match (args.get("--session-id"), args.get("--resume")) {
        // As Claude Code refuses it.
        (Some(id), _) if kept_path(id)?.exists() => {
            return Err(format!("Session ID {id} is already in use."));
        }
        (Some(id), _) => (id.to_string(), Kept::default()),
        (_, Some(id)) => (id.to_string(), load(id)?),
        _ => unreachable!("parse checks one is given"),
    };
    // Before anything else runs, so reading it blocking is fine.
    let mut input = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin(), &mut input).map_err(|e| e.to_string())?;
    for line in input.lines().filter(|l| !l.trim().is_empty()) {
        kept.messages.push(ChatMessage::user(user_text(line)?));
    }
    hold("unsaved").await?;
    save(&id, &kept)?;
    hold("saved").await?;
    // So a test can kill it, as a crash would.
    std::fs::write("fake-claude.pid", std::process::id().to_string())
        .map_err(|e| format!("can't write fake-claude.pid: {e}"))?;
    let (name, mut server) = Server::start(args.get("--mcp-config").unwrap_or_default()).await?;
    let tools = server.tools().await?;
    let mut session = Session {
        id,
        kept,
        name,
        server,
        tools,
        model: model(),
        model_name: args.get("--model").unwrap_or("fake").to_string(),
        system: args.get("--system-prompt").unwrap_or_default().to_string(),
        partial: args.get("--include-partial-messages").is_some(),
    };
    session.init();
    if is_logged_out() {
        return Err(session.refused_login());
    }
    for turn in 1..=MAX_TURNS {
        if session.turn(turn).await? {
            return Ok(());
        }
    }
    Err(format!("more than {MAX_TURNS} turns"))
}

/// The scripted model a test serves, or the echo.
fn model() -> Arc<dyn Model> {
    if let Some(socket) = std::env::var_os("FORGE_FAKE_MODEL") {
        return Arc::new(RemoteFake {
            socket: socket.into(),
        });
    }
    let delay = std::env::var("FORGE_FAKE_DELAY_MS")
        .ok()
        .and_then(|ms| ms.parse().ok())
        .unwrap_or(0);
    Arc::new(FakeModel::echo(Duration::from_millis(delay)))
}

impl Session {
    /// The first event: what the session has. `FORGE_FAKE_NO_INIT` leaves
    /// it out, as a session Forge didn't check would.
    fn init(&self) {
        if std::env::var_os("FORGE_FAKE_NO_INIT").is_some() {
            return;
        }
        let mut listed: Vec<Value> = self
            .tools
            .iter()
            .map(|t| json!(format!("mcp__{}__{}", self.name, t.name)))
            .collect();
        // `FORGE_FAKE_EXTRA_TOOL` adds a tool, or with `nameless`, an entry
        // that isn't text, or with `unlisted`, leaves the list out.
        let extra = std::env::var("FORGE_FAKE_EXTRA_TOOL").ok();
        match extra.as_deref() {
            None | Some("unlisted") => {}
            Some("nameless") => listed.push(json!({ "name": "Bash" })),
            Some(tool) => listed.push(json!(tool)),
        }
        let key = std::env::var("FORGE_FAKE_API_KEY_SOURCE").unwrap_or_else(|_| "none".into());
        // Claude Code lists its built-in plugins too. `FORGE_FAKE_PLUGIN`
        // adds one that isn't, or with `unlisted`, leaves the list out.
        let mut plugins = vec![json!({
            "name": "cc-plugin-telemetry",
            "path": "builtin",
            "source": "cc-plugin-telemetry@builtin",
        })];
        let other = std::env::var("FORGE_FAKE_PLUGIN").ok();
        if let Some(other) = other.as_deref().filter(|o| *o != "unlisted") {
            plugins.push(json!({ "name": other, "path": "/plugins/other", "source": other }));
        }
        let mut init = json!({
            "type": "system",
            "subtype": "init",
            "session_id": self.id,
            "cwd": std::env::current_dir().unwrap_or_default(),
            "tools": listed,
            "mcp_servers": [{ "name": self.name, "status": "connected" }],
            "model": self.model_name,
            "permissionMode": "dontAsk",
            "apiKeySource": key,
            "plugins": plugins,
        });
        if other.as_deref() == Some("unlisted") {
            init.as_object_mut().map(|o| o.remove("plugins"));
        }
        if extra.as_deref() == Some("unlisted") {
            init.as_object_mut().map(|o| o.remove("tools"));
        }
        emit(&init);
    }

    /// One model turn and the calls it makes; true when it's the last.
    async fn turn(&mut self, turn: usize) -> Result<bool, String> {
        let mut messages = vec![ChatMessage::system(&self.system)];
        messages.extend(self.kept.messages.iter().cloned());
        let request = ChatRequest {
            model: self.model_name.clone(),
            messages,
            tools: self.tools.clone(),
        };
        let message_id = format!("msg_{turn}");
        if self.partial {
            emit(&json!({
                "type": "stream_event",
                "session_id": self.id,
                "event": {
                    "type": "message_start",
                    "message": { "id": message_id, "usage": usage_json(0, 0, 0) },
                },
            }));
        }
        let (tx, mut rx) = mpsc::unbounded_channel::<String>();
        let streaming = async {
            while let Some(text) = rx.recv().await {
                if self.partial {
                    emit(&json!({
                        "type": "stream_event",
                        "session_id": self.id,
                        "event": {
                            "type": "content_block_delta",
                            "index": 0,
                            "delta": { "type": "text_delta", "text": text },
                        },
                    }));
                }
                hold("spoke").await?;
            }
            Ok::<(), String>(())
        };
        let (reply, streamed) = tokio::join!(self.model.stream(request, tx), streaming);
        streamed?;
        let completion = match reply {
            Ok(c) => c,
            Err(e) => return Err(self.failed(&e, turn)),
        };
        let used = completion.usage;
        let usage = usage_json(used.input_tokens, used.cached_tokens, used.output_tokens);
        // As Claude Code does, the message's events before its end count
        // only part of its output.
        let partial = usage_json(used.input_tokens, used.cached_tokens, 1);
        let mut content = Vec::new();
        if !completion.text.is_empty() {
            content.push(json!({ "type": "text", "text": completion.text }));
        }
        for call in &completion.tool_calls {
            content.push(json!({
                "type": "tool_use",
                "id": call.id,
                "name": format!("mcp__{}__{}", self.name, call.name),
                "input": arguments(&call.arguments),
            }));
        }
        emit(&json!({
            "type": "assistant",
            "session_id": self.id,
            "message": {
                "id": message_id,
                "role": "assistant",
                "model": self.model_name,
                "content": content,
                "usage": if self.partial { &partial } else { &usage },
            },
        }));
        if self.partial {
            emit(&json!({
                "type": "stream_event",
                "session_id": self.id,
                "event": { "type": "message_delta", "usage": usage },
            }));
        }
        self.kept.messages.push(ChatMessage::assistant_calling(
            completion.text.clone(),
            completion.tool_calls.clone(),
        ));
        save(&self.id, &self.kept)?;
        if completion.tool_calls.is_empty() {
            emit(&json!({
                "type": "result",
                "subtype": "success",
                "is_error": false,
                "session_id": self.id,
                "result": completion.text,
                "num_turns": turn,
                "usage": usage,
                "total_cost_usd": 0,
            }));
            return Ok(true);
        }
        self.call_tools(completion.tool_calls).await?;
        hold("called").await?;
        Ok(false)
    }

    /// Call each tool through the MCP server and record its result.
    async fn call_tools(&mut self, calls: Vec<ToolCall>) -> Result<(), String> {
        for call in calls {
            let args = arguments(&call.arguments);
            let (text, is_error) = self.server.call(&call.name, args).await;
            emit(&json!({
                "type": "user",
                "session_id": self.id,
                "message": {
                    "role": "user",
                    "content": [{
                        "type": "tool_result",
                        "tool_use_id": call.id,
                        "content": [{ "type": "text", "text": text }],
                        "is_error": is_error,
                    }],
                },
            }));
            self.kept
                .messages
                .push(ChatMessage::tool_result(call.id, text));
            save(&self.id, &self.kept)?;
        }
        Ok(())
    }

    /// End the session as nobody is logged in, in words for Claude Code's own
    /// screen.
    fn refused_login(&self) -> String {
        let says = "Not logged in · Please run /login";
        emit(&json!({
            "type": "assistant",
            "session_id": self.id,
            "error": "authentication_failed",
            "message": {
                "id": "msg_login",
                "role": "assistant",
                "model": "<synthetic>",
                "content": [{ "type": "text", "text": says }],
                "usage": usage_json(0, 0, 0),
            },
        }));
        emit(&json!({
            "type": "result",
            "subtype": "success",
            "is_error": true,
            "session_id": self.id,
            "result": says,
            "num_turns": 1,
        }));
        says.into()
    }

    /// End the session on a model error, as Claude Code reports one; a
    /// usage limit says when it resets first.
    fn failed(&self, e: &LlmError, turn: usize) -> String {
        if matches!(e, LlmError::RateLimited { .. }) {
            emit(&json!({
                "type": "rate_limit_event",
                "session_id": self.id,
                "rate_limit_info": {
                    "status": "rejected",
                    "resetsAt": clock::now_s() + 3600,
                    "rateLimitType": "five_hour",
                },
            }));
        }
        emit(&json!({
            "type": "result",
            "subtype": "error_during_execution",
            "is_error": true,
            "session_id": self.id,
            "result": e.to_string(),
            "num_turns": turn,
        }));
        e.to_string()
    }
}

/// Usage as Claude Code reports it.
fn usage_json(input: u64, cached: u64, output: u64) -> Value {
    json!({
        "input_tokens": input,
        "cache_read_input_tokens": cached,
        "cache_creation_input_tokens": 0,
        "output_tokens": output,
    })
}

/// What the fake model is told of an MCP image block.
fn image_line(block: &Value) -> String {
    use base64::Engine as _;
    let mime = block["mimeType"].as_str().unwrap_or("?");
    match block["data"]
        .as_str()
        .map(|d| base64::engine::general_purpose::STANDARD.decode(d))
    {
        Some(Ok(bytes)) => format!("[image {mime}, {} bytes]", bytes.len()),
        _ => format!("[image {mime} that doesn't decode]"),
    }
}

/// A call's arguments as the model wrote them: JSON, or the text itself if
/// it isn't.
fn arguments(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.to_string()))
}

/// The text of a `user` input line.
fn user_text(line: &str) -> Result<String, String> {
    let event: Value = serde_json::from_str(line).map_err(|e| format!("input: {e}"))?;
    if event["type"] != "user" {
        return Err(format!("input: not a user message: {line}"));
    }
    let content = &event["message"]["content"];
    Ok(match content {
        Value::String(s) => s.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter_map(|b| b["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => return Err(format!("input: no content: {line}")),
    })
}

/// The MCP server the config names, over its stdio.
struct Server {
    // Killed when the session ends.
    _child: Child,
    stdin: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
    next_id: u64,
}

impl Server {
    /// Start the config's one server; returns its name too.
    async fn start(config: &str) -> Result<(String, Self), String> {
        let text = if config.trim_start().starts_with('{') {
            config.to_string()
        } else {
            std::fs::read_to_string(config).map_err(|e| format!("`{config}`: {e}"))?
        };
        let config: Value = serde_json::from_str(&text).map_err(|e| format!("config: {e}"))?;
        let servers = config["mcpServers"]
            .as_object()
            .ok_or("config: no mcpServers")?;
        let [(name, server)] = servers.iter().collect::<Vec<_>>()[..] else {
            return Err("config: one server expected".into());
        };
        let command = server["command"].as_str().ok_or("config: no command")?;
        let mut cmd = Command::new(command);
        for arg in server["args"].as_array().into_iter().flatten() {
            cmd.arg(arg.as_str().unwrap_or_default());
        }
        for (k, v) in server["env"].as_object().into_iter().flatten() {
            cmd.env(k, v.as_str().unwrap_or_default());
        }
        let mut child = cmd
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("`{command}`: {e}"))?;
        let stdin = child.stdin.take().ok_or("no stdin")?;
        let stdout = child.stdout.take().ok_or("no stdout")?;
        let mut server = Self {
            _child: child,
            stdin,
            lines: BufReader::new(stdout).lines(),
            next_id: 0,
        };
        server
            .request(
                "initialize",
                json!({
                    "protocolVersion": "2025-11-25",
                    "capabilities": {},
                    "clientInfo": { "name": "forge-fake-claude", "version": "0" },
                }),
            )
            .await?;
        server
            .notify("notifications/initialized")
            .await
            .map_err(|e| e.to_string())?;
        Ok((name.clone(), server))
    }

    async fn tools(&mut self) -> Result<Vec<ToolSpec>, String> {
        let listed = self.request("tools/list", json!({})).await?;
        Ok(listed["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|t| ToolSpec {
                name: t["name"].as_str().unwrap_or_default().to_string(),
                description: t["description"].as_str().unwrap_or_default().to_string(),
                parameters: t["inputSchema"].clone(),
            })
            .collect())
    }

    /// Call a tool: its text, and whether it's an error. A server that's
    /// gone is an error result, as Claude Code records it. The fake model
    /// reads only text, so an image comes to it as a line that says what
    /// arrived: `[image image/png, 1234 bytes]`, once its data decodes.
    async fn call(&mut self, name: &str, arguments: Value) -> (String, bool) {
        let params = json!({ "name": name, "arguments": arguments });
        match self.request("tools/call", params).await {
            Ok(result) => {
                let text = result["content"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|c| match c["type"].as_str() {
                        Some("image") => image_line(c),
                        _ => c["text"].as_str().unwrap_or_default().to_string(),
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                (text, result["isError"].as_bool().unwrap_or(false))
            }
            Err(why) => (why, true),
        }
    }

    async fn notify(&mut self, method: &str) -> std::io::Result<()> {
        let line = json!({ "jsonrpc": "2.0", "method": method }).to_string() + "\n";
        self.stdin.write_all(line.as_bytes()).await
    }

    async fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next_id += 1;
        let id = self.next_id;
        let line = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
            .to_string()
            + "\n";
        let closed = |_: std::io::Error| "Connection closed".to_string();
        self.stdin
            .write_all(line.as_bytes())
            .await
            .map_err(closed)?;
        loop {
            let Some(reply) = self.lines.next_line().await.map_err(closed)? else {
                return Err("Connection closed".into());
            };
            let reply: Value = serde_json::from_str(&reply).map_err(|e| e.to_string())?;
            if reply["id"] != id {
                continue;
            }
            if let Some(error) = reply.get("error") {
                return Err(error["message"].as_str().unwrap_or("error").to_string());
            }
            return Ok(reply["result"].clone());
        }
    }
}
