//! A run's Claude Code session (ADR 0006): `claude` started headless with
//! Forge's tools and nothing else, its event stream read, and ended by its
//! process group.
//!
//! The session runs in an empty folder of the run's own, never the
//! workspace, with none of your settings, plugins, hooks or `CLAUDE.md`, and
//! without API keys in its environment, so your subscription is used. Its
//! only tools are Forge's, served by `forged mcp`; the first event is
//! checked for anything else.

use crate::bridge;
use crate::platform::process;
use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdout, Command};

/// The name Forge's MCP server has in a session; its tools are
/// `mcp__forge__<tool>`.
pub const SERVER: &str = "forge";

/// The most of `claude`'s stderr kept to say why a session failed.
const STDERR_TAIL: usize = 4000;

/// How a session starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    /// A new session with this id.
    New(String),
    /// The session with this id, again.
    Resume(String),
}

/// Everything a session is started with.
#[derive(Debug)]
pub struct Launch<'a> {
    /// `claude`, or a stand-in.
    pub program: &'a Path,
    /// `forged`, which serves Forge's tools as `forged mcp`.
    pub bridge: &'a Path,
    pub socket: &'a Path,
    pub token: &'a str,
    /// The run's own empty folder.
    pub dir: &'a Path,
    pub start: Start,
    pub system_prompt: &'a str,
    pub model: Option<&'a str>,
    /// Your login environment.
    pub login: &'a BTreeMap<String, String>,
    /// Variables to set on top (the fake `claude`'s, in tests).
    pub extra_env: &'a [(String, String)],
    /// The session's first message.
    pub message: &'a str,
}

/// The arguments `claude` gets. Every flag that keeps the session to
/// Forge's tools is here, and the fake `claude` refuses to start without
/// them.
pub fn args(launch: &Launch<'_>, config: &Path) -> Vec<String> {
    let mut args: Vec<String> = [
        "-p",
        "--output-format",
        "stream-json",
        "--input-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        // No built-in tools: no Bash, no Edit, no web.
        "--tools",
        "",
        // Only the MCP servers named here: no `.mcp.json`, none of yours.
        "--strict-mcp-config",
        "--mcp-config",
    ]
    .map(String::from)
    .to_vec();
    args.push(config.display().to_string());
    args.extend(
        [
            // None of your settings: no hooks, plugins or permission rules.
            "--setting-sources",
            "",
            "--disable-slash-commands",
            // Nothing asks: Forge does the asking.
            "--permission-mode",
            "dontAsk",
            "--permission-prompts",
            "none",
            "--allowedTools",
            "mcp__forge__*",
            "--system-prompt",
        ]
        .map(String::from),
    );
    args.push(launch.system_prompt.to_string());
    if let Some(model) = launch.model {
        args.extend(["--model".into(), model.to_string()]);
    }
    match &launch.start {
        Start::New(id) => args.extend(["--session-id".into(), id.clone()]),
        Start::Resume(id) => args.extend(["--resume".into(), id.clone()]),
    }
    args
}

/// The environment `claude` gets: yours, without what would make it use
/// an API key or another account instead of your subscription, or change
/// how it behaves (`ANTHROPIC_*`, `CLAUDE*`).
pub fn env(login: &BTreeMap<String, String>) -> Vec<(String, String)> {
    login
        .iter()
        .filter(|(name, _)| {
            let upper = name.to_ascii_uppercase();
            !upper.starts_with("ANTHROPIC_") && !upper.starts_with("CLAUDE")
        })
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect()
}

/// The MCP config: Forge's server alone, with the session's token in its
/// environment, and no time limit on its calls: an ask waits for you.
pub fn mcp_config(bridge: &Path, socket: &Path, token: &str) -> Value {
    json!({
        "mcpServers": {
            SERVER: {
                "type": "stdio",
                "command": bridge,
                "args": ["mcp"],
                "env": {
                    bridge::SOCKET_VAR: socket,
                    bridge::TOKEN_VAR: token,
                },
                // Claude Code's longest; it lifts both its call and its
                // idle time limits for the server.
                "timeout": HELD_FOR,
            }
        }
    })
}

/// How long Claude Code waits for a Forge tool call, in milliseconds: as
/// long as it can.
const HELD_FOR: u64 = 2_147_483_647;

/// `claude` on your `PATH`, from your login environment.
pub fn find_claude(login: &BTreeMap<String, String>) -> Option<PathBuf> {
    login.get("PATH")?.split(':').find_map(|dir| {
        let path = Path::new(dir).join("claude");
        let meta = std::fs::metadata(&path).ok()?;
        (meta.is_file() && meta.permissions().mode() & 0o111 != 0).then_some(path)
    })
}

/// What `claude auth status --json` says about your login: how you're
/// logged in, or why it can't be used. Never your account: Forge doesn't
/// show or keep it.
pub async fn auth_status(
    program: &Path,
    login: &BTreeMap<String, String>,
) -> Result<String, String> {
    let mut cmd = Command::new(program);
    cmd.args(["auth", "status", "--json"])
        .env_clear()
        .envs(env(login))
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let run = process::output(&mut cmd);
    let out = tokio::time::timeout(std::time::Duration::from_secs(20), run)
        .await
        .map_err(|_elapsed| "`claude auth status` didn't answer".to_string())?
        .map_err(|e| format!("can't run {}: {e}", program.display()))?;
    // What it said instead isn't passed on: it may name your account.
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|_bad| {
        format!(
            "`claude auth status` gave no answer Forge can read ({}); run it in a terminal to \
             see what it says",
            out.status
        )
    })?;
    if v["loggedIn"] != true {
        return Err("not logged in: run `claude` once and log in".into());
    }
    let field = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    let how = [field("authMethod"), field("subscriptionType")]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    Ok(format!("logged in ({how})"))
}

/// A running session.
#[derive(Debug)]
pub struct Session {
    child: Child,
    /// Its process group, which `forged mcp` is in too.
    pub group: i32,
    events: Events<ChildStdout>,
    stderr: Arc<Mutex<String>>,
}

impl Session {
    /// Start a session: write its MCP config where only you can read it,
    /// start `claude` in a process group of its own, and send its message.
    pub fn start(launch: &Launch<'_>) -> std::io::Result<Self> {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(launch.dir)?;
        let config = launch.dir.join("mcp.json");
        let text = mcp_config(launch.bridge, launch.socket, launch.token).to_string();
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&config)?;
        std::io::Write::write_all(&mut file, text.as_bytes())?;
        drop(file);

        let mut cmd = Command::new(launch.program);
        cmd.args(args(launch, &config))
            .env_clear()
            .envs(env(launch.login))
            .envs(launch.extra_env.iter().cloned())
            .current_dir(launch.dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .kill_on_drop(true);
        let mut child = process::spawn(&mut cmd)?;
        let group = child
            .id()
            .and_then(|id| i32::try_from(id).ok())
            .ok_or_else(|| std::io::Error::other("claude has no process id"))?;
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| std::io::Error::other("no stdin"))?;
        let line = json!({
            "type": "user",
            "message": { "role": "user", "content": launch.message },
        })
        .to_string()
            + "\n";
        // One message per session: closing stdin lets it end after it. It
        // also keeps a held call in the foreground: Claude Code moves a long
        // MCP call to the background only while its input is open (or with
        // `CLAUDE_AUTO_BACKGROUND_TASKS`, which `env` removes), and a call
        // in the background would let the model go on without its result.
        //
        // On its own, since a long message waits for `claude` to read it,
        // and one that's held at its start doesn't. It ends with `claude`;
        // what goes wrong shows in how the session ends.
        tokio::spawn(async move {
            let _ = stdin.write_all(line.as_bytes()).await;
        });
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| std::io::Error::other("no stdout"))?;
        let stderr = Arc::new(Mutex::new(String::new()));
        if let Some(mut err) = child.stderr.take() {
            let tail = Arc::clone(&stderr);
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                while let Ok(n) = err.read(&mut buf).await {
                    if n == 0 {
                        break;
                    }
                    if let Ok(mut t) = tail.lock() {
                        t.push_str(&String::from_utf8_lossy(&buf[..n]));
                        if t.len() > STDERR_TAIL {
                            let cut = t.len() - STDERR_TAIL;
                            let cut = (cut..t.len()).find(|i| t.is_char_boundary(*i)).unwrap_or(0);
                            t.drain(..cut);
                        }
                    }
                }
            });
        }
        Ok(Self {
            child,
            group,
            events: Events::of(stdout),
            stderr,
        })
    }

    /// The next event; `None` when the session's output ends.
    pub async fn next(&mut self) -> Option<Event> {
        self.events.next().await
    }

    /// End the session now: `SIGKILL` to its group, so a call it was
    /// making is left without a result and `--resume` marks it unknown.
    pub fn kill(&self) {
        kill_group(self.group);
    }

    /// Wait for `claude` to exit; what it said on stderr, if it failed.
    pub async fn finish(mut self) -> Option<String> {
        let status = self.child.wait().await.ok();
        // `forged mcp` and anything else left in the group.
        kill_group(self.group);
        let failed = status.is_none_or(|s| !s.success());
        let tail = self.stderr.lock().map(|t| t.trim().to_string()).ok();
        failed.then(|| tail.unwrap_or_default())
    }
}

/// The events in a session's output, a line each.
#[derive(Debug)]
struct Events<R> {
    output: BufReader<R>,
    /// The line being read. Kept here, so a wait for the next event that's
    /// given up in the middle of a line loses none of it.
    line: Vec<u8>,
}

impl<R: AsyncRead + Unpin> Events<R> {
    fn of(output: R) -> Self {
        Self {
            output: BufReader::new(output),
            line: Vec::new(),
        }
    }

    /// The next event; `None` when the output ends. Lines Forge doesn't
    /// use are passed over, one that isn't UTF-8 among them: its bytes
    /// that aren't are replaced, and it's read like any other.
    async fn next(&mut self) -> Option<Event> {
        loop {
            let read = self.output.read_until(b'\n', &mut self.line).await.ok()?;
            if read == 0 && self.line.is_empty() {
                return None;
            }
            let event = parse(&String::from_utf8_lossy(&self.line));
            self.line.clear();
            if event.is_some() {
                return event;
            }
        }
    }
}

/// Kill a session's process group.
pub fn kill_group(group: i32) {
    if group > 1 {
        // Already gone is fine.
        let _ = killpg(Pid::from_raw(group), Signal::SIGKILL);
    }
}

/// Tokens a model turn used, as Claude Code reports them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    /// Input the model read afresh, what it then kept in its cache too: what
    /// a budget counts, with the output.
    pub input: u64,
    /// Input it read back from its cache: most of a long run, as each turn
    /// reads all before it again, and not in `input`.
    pub cached: u64,
    pub output: u64,
}

impl Usage {
    /// Each count at its highest of the two: a message's usage only grows
    /// as Claude Code reports more of it.
    pub fn most(self, other: Self) -> Self {
        Self {
            input: self.input.max(other.input),
            cached: self.cached.max(other.cached),
            output: self.output.max(other.output),
        }
    }
}

fn usage(v: &Value) -> Usage {
    let n = |key: &str| v[key].as_u64().unwrap_or(0);
    Usage {
        input: n("input_tokens") + n("cache_creation_input_tokens"),
        cached: n("cache_read_input_tokens"),
        output: n("output_tokens"),
    }
}

/// What a session reports, as far as Forge needs it.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The session's first event: what it has.
    Init {
        /// `None` if the event didn't list them, each by its name.
        tools: Option<Vec<String>>,
        /// Each MCP server's name and status.
        servers: Vec<(String, String)>,
        /// Each plugin's source and path (`builtin` for Claude Code's own);
        /// `None` if the event didn't list them.
        plugins: Option<Vec<(String, String)>>,
        api_key_source: String,
    },
    /// Streamed text.
    Delta(String),
    /// A model message's usage so far: when it starts (with its id) and
    /// when it ends (the message then streaming). Its other events report
    /// only part of its output tokens.
    Spent { id: Option<String>, usage: Usage },
    /// A model message, or part of one (`id` is the message's): its text,
    /// its usage so far, and the calls it makes (each tool's name and
    /// input).
    Message {
        id: String,
        text: String,
        usage: Usage,
        calls: Vec<(String, Value)>,
    },
    /// The subscription's limit: `rejected` when it's reached, with when
    /// it resets (seconds since the epoch).
    Limit {
        rejected: bool,
        resets_at: Option<i64>,
    },
    /// The session's end: whether it succeeded, and its last words.
    Done { ok: bool, text: String },
}

/// Read one line of the event stream; lines Forge doesn't use are `None`.
pub fn parse(line: &str) -> Option<Event> {
    let v: Value = serde_json::from_str(line).ok()?;
    match v["type"].as_str()? {
        "system" if v["subtype"] == "init" => Some(Event::Init {
            tools: v["tools"].as_array().and_then(|listed| {
                listed
                    .iter()
                    .map(|tool| tool.as_str().map(String::from))
                    .collect()
            }),
            servers: v["mcp_servers"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|s| {
                    let field = |k: &str| s[k].as_str().unwrap_or_default().to_string();
                    (field("name"), field("status"))
                })
                .collect(),
            plugins: v["plugins"].as_array().map(|listed| {
                listed
                    .iter()
                    .map(|p| {
                        let field = |k: &str| p[k].as_str().unwrap_or_default().to_string();
                        (field("source"), field("path"))
                    })
                    .collect()
            }),
            api_key_source: v["apiKeySource"].as_str().unwrap_or_default().to_string(),
        }),
        "stream_event" => {
            let event = &v["event"];
            match event["type"].as_str()? {
                "content_block_delta" if event["delta"]["type"] == "text_delta" => {
                    let text = event["delta"]["text"].as_str().unwrap_or_default();
                    Some(Event::Delta(text.to_string()))
                }
                "message_start" => Some(Event::Spent {
                    id: event["message"]["id"].as_str().map(String::from),
                    usage: usage(&event["message"]["usage"]),
                }),
                "message_delta" => Some(Event::Spent {
                    id: None,
                    usage: usage(&event["usage"]),
                }),
                _ => None,
            }
        }
        "assistant" => {
            let message = &v["message"];
            let text = message["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|b| b["type"] == "text")
                .filter_map(|b| b["text"].as_str())
                .collect::<Vec<_>>()
                .join("");
            let calls = message["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|b| b["type"] == "tool_use")
                .map(|b| {
                    let name = b["name"].as_str().unwrap_or_default().to_string();
                    (name, b["input"].clone())
                })
                .collect();
            Some(Event::Message {
                id: message["id"].as_str().unwrap_or_default().to_string(),
                text,
                usage: usage(&message["usage"]),
                calls,
            })
        }
        "rate_limit_event" => {
            let info = &v["rate_limit_info"];
            Some(Event::Limit {
                rejected: info["status"] == "rejected",
                resets_at: info["resetsAt"].as_i64(),
            })
        }
        "result" => Some(Event::Done {
            ok: v["is_error"] == false && v["subtype"] == "success",
            text: v["result"].as_str().unwrap_or_default().to_string(),
        }),
        _ => None,
    }
}

/// Check a session's first event: Forge's tools and server only, and your
/// subscription, never an API key. A session that doesn't say which tools
/// it has may have any, so it's stopped too. The error says what was wrong.
pub fn check_init(
    tools: Option<&[String]>,
    servers: &[(String, String)],
    key: &str,
) -> Result<(), String> {
    let Some(tools) = tools else {
        return Err("Claude Code didn't say which tools it has, so Forge stopped it".into());
    };
    let prefix = format!("mcp__{SERVER}__");
    let foreign: Vec<&str> = tools
        .iter()
        .filter(|t| !t.starts_with(&prefix))
        .map(String::as_str)
        .collect();
    if !foreign.is_empty() {
        return Err(format!(
            "Claude Code offered tools that aren't Forge's ({}), so Forge stopped it",
            foreign.join(", ")
        ));
    }
    if let Some((name, _)) = servers.iter().find(|(name, _)| name != SERVER) {
        return Err(format!(
            "Claude Code started an MCP server that isn't Forge's (`{name}`), so Forge stopped it"
        ));
    }
    match servers.iter().find(|(name, _)| name == SERVER) {
        Some((_, status)) if status == "connected" => {}
        Some((_, status)) => {
            return Err(format!(
                "Forge's tools didn't start in Claude Code ({status})"
            ));
        }
        None => return Err("Claude Code started without Forge's tools".into()),
    }
    if key != "none" {
        return Err(format!(
            "Claude Code would use an API key ({key}), not your subscription, so Forge stopped it; \
             remove the key from your login environment or Claude Code's settings"
        ));
    }
    Ok(())
}

/// Check the plugins a session loaded: Claude Code's built-in ones only.
/// Any other could bring hooks, which run commands Forge never sees, so a
/// session that doesn't say which it loaded is stopped too.
pub fn check_plugins(plugins: Option<&[(String, String)]>) -> Result<(), String> {
    let Some(plugins) = plugins else {
        return Err("Claude Code didn't say which plugins it loaded, so Forge stopped it".into());
    };
    let foreign: Vec<&str> = plugins
        .iter()
        .filter(|(_, path)| path != "builtin")
        .map(|(source, _)| source.as_str())
        .collect();
    if foreign.is_empty() {
        return Ok(());
    }
    Err(format!(
        "Claude Code loaded plugins that aren't built in ({}), so Forge stopped it: their hooks \
         could run commands Forge doesn't see",
        foreign.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launch(login: &BTreeMap<String, String>, start: Start) -> Launch<'_> {
        Launch {
            program: Path::new("/bin/claude"),
            bridge: Path::new("/bin/forged"),
            socket: Path::new("/s/forged.sock"),
            token: "t0k",
            dir: Path::new("/d/run"),
            start,
            system_prompt: "You are QA.",
            model: Some("sonnet"),
            login,
            extra_env: &[],
            message: "hi",
        }
    }

    #[test]
    fn a_session_gets_forges_tools_and_none_of_yours() {
        let login = BTreeMap::new();
        let args = args(
            &launch(&login, Start::New("s1".into())),
            Path::new("/d/run/mcp.json"),
        );
        let pairs: Vec<(&str, &str)> = args
            .windows(2)
            .map(|w| (w[0].as_str(), w[1].as_str()))
            .collect();
        for pair in [
            ("--tools", ""),
            ("--mcp-config", "/d/run/mcp.json"),
            ("--setting-sources", ""),
            ("--permission-mode", "dontAsk"),
            ("--permission-prompts", "none"),
            ("--allowedTools", "mcp__forge__*"),
            ("--system-prompt", "You are QA."),
            ("--model", "sonnet"),
            ("--session-id", "s1"),
        ] {
            assert!(pairs.contains(&pair), "{pair:?} in {args:?}");
        }
        for flag in ["-p", "--strict-mcp-config", "--disable-slash-commands"] {
            assert!(args.iter().any(|a| a == flag), "{flag}");
        }
        assert!(
            !args.iter().any(|a| a.contains("t0k")),
            "no token on the command line"
        );
        let resumed = super::args(&launch(&login, Start::Resume("s1".into())), Path::new("/c"));
        assert!(
            resumed
                .windows(2)
                .any(|w| w[0] == "--resume" && w[1] == "s1")
        );
        assert!(!resumed.iter().any(|a| a == "--session-id"));
    }

    #[test]
    fn no_api_key_or_claude_setting_reaches_a_session() {
        let login: BTreeMap<String, String> = [
            ("PATH", "/usr/bin"),
            ("HOME", "/Users/me"),
            ("ANTHROPIC_API_KEY", "sk-x"),
            ("ANTHROPIC_AUTH_TOKEN", "t"),
            ("ANTHROPIC_BASE_URL", "https://proxy"),
            ("anthropic_api_key", "sk-y"),
            ("CLAUDE_CODE_USE_BEDROCK", "1"),
            ("CLAUDECODE", "1"),
            ("Claude_Config_Dir", "/x"),
            // It would move a held call to the background.
            ("CLAUDE_AUTO_BACKGROUND_TASKS", "1"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let names: Vec<String> = env(&login).into_iter().map(|(k, _)| k).collect();
        assert_eq!(names, ["HOME", "PATH"]);
    }

    /// A stand-in for `claude` that runs `script`.
    async fn says(script: &str) -> Result<String, String> {
        let dir = tempfile::tempdir().expect("a folder");
        forge_testkit::write(dir.path(), "claude", &format!("#!/bin/sh\n{script}\n"));
        let program = dir.path().join("claude");
        let runs = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(&program, runs).expect("made to run");
        auth_status(&program, &BTreeMap::new()).await
    }

    #[tokio::test]
    async fn your_login_is_told_by_how_and_never_by_whose() {
        let account = r#""email":"me@example.com","orgName":"Acme""#;
        let max = format!(
            r#"echo '{{"loggedIn":true,"authMethod":"claude.ai","subscriptionType":"max",{account}}}'"#
        );
        assert_eq!(says(&max).await, Ok("logged in (claude.ai, max)".into()));
        let out = format!(r#"echo '{{"loggedIn":false,{account}}}'; exit 1"#);
        let why = says(&out).await.expect_err("not logged in");
        assert_eq!(why, "not logged in: run `claude` once and log in");
        for unread in [
            "echo 'me@example.com is logged in'; echo me@example.com >&2; exit 3",
            "echo 'me@example.com: no such folder' >&2; exit 3",
        ] {
            let why = says(unread).await.expect_err("no answer");
            assert_eq!(
                why,
                "`claude auth status` gave no answer Forge can read (exit status: 3); run it in \
                 a terminal to see what it says"
            );
        }
    }

    #[test]
    fn the_token_is_in_the_servers_environment() {
        let config = mcp_config(Path::new("/bin/forged"), Path::new("/s.sock"), "t0k");
        let servers = config["mcpServers"].as_object().expect("servers");
        assert_eq!(servers.len(), 1);
        let forge = &servers["forge"];
        assert_eq!(forge["command"], "/bin/forged");
        assert_eq!(forge["args"], json!(["mcp"]));
        assert_eq!(forge["env"]["FORGE_SESSION_TOKEN"], "t0k");
        assert_eq!(forge["env"]["FORGE_SOCKET"], "/s.sock");
        // A held call isn't timed out while you decide.
        assert_eq!(forge["timeout"], json!(2_147_483_647_u64));
    }

    #[test]
    fn a_session_with_anything_but_forges_tools_is_stopped() {
        let forge = vec![("forge".to_string(), "connected".to_string())];
        let ours = vec!["mcp__forge__read_file".to_string()];
        assert_eq!(check_init(Some(&ours), &forge, "none"), Ok(()));
        assert_eq!(
            check_init(None, &forge, "none"),
            Err("Claude Code didn't say which tools it has, so Forge stopped it".into())
        );
        let with = |tool: &str| {
            let mut tools = ours.clone();
            tools.push(tool.into());
            tools
        };
        for tool in ["Bash", "Edit", "mcp__other__x", "mcp__forge_x", "Task"] {
            let err = check_init(Some(&with(tool)), &forge, "none").expect_err(tool);
            assert!(err.contains(tool), "{err}");
        }
        let mut two = forge.clone();
        two.push(("github".into(), "connected".into()));
        assert!(
            check_init(Some(&ours), &two, "none").is_err(),
            "another server"
        );
        let failed = vec![("forge".to_string(), "failed".to_string())];
        assert!(
            check_init(Some(&ours), &failed, "none").is_err(),
            "ours didn't start"
        );
        assert!(check_init(Some(&ours), &[], "none").is_err(), "no server");
        for key in [
            "ANTHROPIC_API_KEY",
            "apiKeyHelper",
            "/login managed key",
            "",
        ] {
            assert!(check_init(Some(&ours), &forge, key).is_err(), "{key:?}");
        }
    }

    #[test]
    fn only_claude_codes_own_plugins_are_allowed() {
        let builtin = |s: &str| (format!("{s}@builtin"), "builtin".to_string());
        assert_eq!(check_plugins(Some(&[])), Ok(()));
        assert_eq!(
            check_plugins(Some(&[
                builtin("cc-plugin-telemetry"),
                builtin("cc-plugin-privacy")
            ])),
            Ok(())
        );
        assert_eq!(
            check_plugins(None),
            Err("Claude Code didn't say which plugins it loaded, so Forge stopped it".into())
        );
        for other in [
            (
                "hooks@market".to_string(),
                "/Users/x/.claude/plugins/hooks".to_string(),
            ),
            ("hooks@builtin".to_string(), String::new()),
            ("hooks".to_string(), "Builtin".to_string()),
        ] {
            let err = check_plugins(Some(&[builtin("cc-plugin-telemetry"), other.clone()]))
                .expect_err(&other.0);
            assert!(err.contains(&other.0), "{err}");
        }
    }

    #[test]
    fn reads_what_claude_code_reports() {
        let init = r#"{"type":"system","subtype":"init","tools":["mcp__forge__echo"],
            "mcp_servers":[{"name":"forge","status":"connected"}],"apiKeySource":"none",
            "plugins":[{"name":"t","path":"builtin","source":"t@builtin"}]}"#;
        assert_eq!(
            parse(&init.replace('\n', "")),
            Some(Event::Init {
                tools: Some(vec!["mcp__forge__echo".into()]),
                servers: vec![("forge".into(), "connected".into())],
                plugins: Some(vec![("t@builtin".into(), "builtin".into())]),
                api_key_source: "none".into(),
            })
        );
        let unlisted = r#"{"type":"system","subtype":"init","tools":[],"mcp_servers":[],"apiKeySource":"none"}"#;
        assert!(
            matches!(parse(unlisted), Some(Event::Init { plugins: None, .. })),
            "no list isn't an empty one"
        );
        for tools in [
            "",
            r#""tools":null,"#,
            r#""tools":"Bash","#,
            r#""tools":{"Bash":{}},"#,
            r#""tools":["mcp__forge__echo",{"name":"Bash"}],"#,
            r#""tools":["mcp__forge__echo",null],"#,
        ] {
            let init = format!(r#"{{"type":"system",{tools}"subtype":"init"}}"#);
            assert!(
                matches!(parse(&init), Some(Event::Init { tools: None, .. })),
                "{tools} isn't a list of names"
            );
        }
        let message = r#"{"type":"assistant","message":{"id":"m1","content":[
            {"type":"text","text":"Hi"},{"type":"tool_use","id":"t","name":"x","input":{}}],
            "usage":{"input_tokens":2,"cache_creation_input_tokens":10,
            "cache_read_input_tokens":100,"output_tokens":5}}}"#;
        assert_eq!(
            parse(&message.replace('\n', "")),
            Some(Event::Message {
                id: "m1".into(),
                text: "Hi".into(),
                usage: Usage {
                    input: 12,
                    cached: 100,
                    output: 5
                },
                calls: vec![("x".into(), serde_json::json!({}))],
            })
        );
        // As Claude Code 2.1.326 reports a message: in full only at its end.
        let start = r#"{"type":"stream_event","event":{"type":"message_start","message":{"id":"m1","usage":{"input_tokens":2,"cache_creation_input_tokens":2946,"cache_read_input_tokens":649,"output_tokens":8}}}}"#;
        let end = r#"{"type":"stream_event","event":{"type":"message_delta","usage":{"input_tokens":2,"cache_creation_input_tokens":2946,"cache_read_input_tokens":649,"output_tokens":95}}}"#;
        let spent = |id: Option<&str>, output| Event::Spent {
            id: id.map(String::from),
            usage: Usage {
                input: 2948,
                cached: 649,
                output,
            },
        };
        assert_eq!(parse(start), Some(spent(Some("m1"), 8)));
        assert_eq!(parse(end), Some(spent(None, 95)));
        let limit = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":1797350400}}"#;
        assert_eq!(
            parse(limit),
            Some(Event::Limit {
                rejected: true,
                resets_at: Some(1_797_350_400)
            })
        );
        let done = r#"{"type":"result","subtype":"success","is_error":false,"result":"ok"}"#;
        assert_eq!(
            parse(done),
            Some(Event::Done {
                ok: true,
                text: "ok".into()
            })
        );
        let failed =
            r#"{"type":"result","subtype":"error_during_execution","is_error":true,"result":"x"}"#;
        assert!(matches!(parse(failed), Some(Event::Done { ok: false, .. })));
        assert_eq!(parse(r#"{"type":"user"}"#), None);
        assert_eq!(parse("not json"), None);
    }

    const DONE: &[u8] = br#"{"type":"result","subtype":"success","is_error":false,"result":"ok"}"#;

    fn done() -> Event {
        Event::Done {
            ok: true,
            text: "ok".into(),
        }
    }

    /// A line that isn't UTF-8 is a line Forge doesn't use, like any other
    /// it can't read: the session's output goes on after it. Taken as the
    /// output's end, the run would fail with its session still working.
    #[tokio::test]
    async fn a_line_that_isnt_utf8_doesnt_end_the_sessions_output() {
        let output = [b"\xff\xfe not text\n", DONE, b"\n"].concat();
        let mut events = Events::of(output.as_slice());
        assert_eq!(events.next().await, Some(done()));
        assert_eq!(events.next().await, None);
    }

    /// A byte that isn't UTF-8 inside an event doesn't lose the event: the
    /// byte is replaced, and the rest is read.
    #[tokio::test]
    async fn an_event_with_a_byte_that_isnt_utf8_is_still_read() {
        let output = [
            &br#"{"type":"result","subtype":"success","is_error":false,"result":"o"#[..],
            b"\xffk\"}\n",
        ]
        .concat();
        let mut events = Events::of(output.as_slice());
        let read = events.next().await;
        let Some(Event::Done { ok: true, text }) = read else {
            panic!("{read:?}");
        };
        assert_eq!(text, "o\u{fffd}k");
    }

    /// The run stops waiting for the next event in the middle of a line
    /// (a call it holds comes first) and waits again: no part of the line
    /// is lost.
    #[tokio::test]
    async fn a_line_read_in_two_waits_is_read_whole() {
        use std::pin::pin;
        use std::task::{Context, Poll, Waker};
        let (mut session, output) = tokio::io::duplex(1024);
        let mut events = Events::of(output);
        let (first, rest) = DONE.split_at(20);
        session.write_all(first).await.expect("written");
        let waited = pin!(events.next()).poll(&mut Context::from_waker(Waker::noop()));
        assert_eq!(waited, Poll::Pending, "the line isn't whole yet");
        session.write_all(rest).await.expect("written");
        session.write_all(b"\n").await.expect("written");
        drop(session);
        assert_eq!(events.next().await, Some(done()));
    }

    /// Output that ends without a newline still gives its last event.
    #[tokio::test]
    async fn the_last_line_needs_no_newline() {
        let mut events = Events::of(DONE);
        assert_eq!(events.next().await, Some(done()));
        assert_eq!(events.next().await, None);
    }
}
