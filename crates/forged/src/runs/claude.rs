//! Claude Code, as Forge runs it (ADR 0006): where `claude` is, how each
//! session of it starts, what one says it has, and how a run's ends. What's
//! special to it stands here and in [`events`]; a run's driver knows none
//! of it.
//!
//! There are two sessions: a bot's run ([`Session`]) and the one that reads
//! your limits ([`ask_usage`], ADR 0056). Both start in [`spawn`], in an
//! empty folder of their own, never the workspace, with none of your
//! settings, plugins, hooks or `CLAUDE.md`, and without API keys in their
//! environment, so your subscription is used. A run's only tools are
//! Forge's, served by `forged mcp`; the other has none. The first event says
//! what a session [`Has`], and it's checked for anything else.

mod events;
mod stderr;

pub use events::{Event, Usage};

use crate::bridge;
use crate::daemon::Daemon;
use crate::platform::process::{self, started};
use events::Events;
use forge_core::config::Effort;
use nix::sys::signal::Signal;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use stderr::Stderr;
use tokio::io::AsyncWriteExt;
use tokio::process::{Child, ChildStdout, Command};

/// The name Forge's MCP server has in a session.
const SERVER: &str = "forge";

/// What stands before the name of each of its tools in Claude Code.
const OURS: &str = "mcp__forge__";

/// Whether a tool of Forge's can be called `name` in Claude Code, which
/// takes 64 characters with what it puts before it, and only these.
pub fn takes(name: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    OURS.len() + name.len() <= 64 && name.chars().all(plain)
}

/// The name Claude Code has for Forge's tool `name`.
pub fn tool(name: &str) -> String {
    format!("{OURS}{name}")
}

/// How a session starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    /// A new session with this id.
    New(String),
    /// The session with this id, again.
    Resume(String),
}

/// What any session is started with.
#[derive(Debug)]
pub struct Surroundings<'a> {
    /// `claude`, or a stand-in ([`find`]).
    pub program: &'a Path,
    /// The session's own empty folder.
    pub dir: &'a Path,
    /// Your login environment.
    pub login: &'a BTreeMap<String, String>,
    /// Variables to set on top (the fake `claude`'s, in tests).
    pub extra_env: &'a [(String, String)],
}

/// Everything a run's session is started with.
#[derive(Debug)]
pub struct Launch<'a> {
    pub surroundings: Surroundings<'a>,
    /// `forged`, which serves Forge's tools as `forged mcp`.
    pub bridge: &'a Path,
    pub socket: &'a Path,
    pub token: &'a str,
    pub start: Start,
    pub system_prompt: &'a str,
    pub model: Option<&'a str>,
    pub effort: Option<Effort>,
    /// The session's first message.
    pub message: &'a str,
}

/// How every session says what it does.
const SAYS: &[&str] = &["--output-format", "stream-json", "--verbose"];

/// What keeps every session to what Forge gives it. The fake `claude`
/// doesn't start if one of these is missing.
const CLOSED: &[&str] = &[
    // No built-in tools: no Bash, no Edit, no web.
    "--tools",
    "",
    // Only the MCP servers Forge names: no `.mcp.json`, none of yours.
    "--strict-mcp-config",
    // None of your settings: no hooks, plugins or permission rules.
    "--setting-sources",
    "",
    // Nothing asks: Forge does the asking.
    "--permission-mode",
    "dontAsk",
    "--permission-prompts",
    "none",
];

/// The arguments of a session: its `prompt`, unless it's told it on its
/// stdin, and its `own`, among those every session has.
fn args(prompt: Option<&str>, own: Vec<String>) -> Vec<String> {
    let given = |args: &[&str]| args.iter().copied().map(String::from).collect::<Vec<_>>();
    let mut args = vec!["-p".to_string()];
    args.extend(prompt.map(String::from));
    args.extend(given(SAYS));
    args.extend(own);
    args.extend(given(CLOSED));
    args
}

/// The arguments of a run's session, whose MCP config is at `config`.
fn run_args(launch: &Launch<'_>, config: &Path) -> Vec<String> {
    let mut own: Vec<String> = [
        "--input-format",
        "stream-json",
        "--include-partial-messages",
        "--disable-slash-commands",
        "--mcp-config",
    ]
    .map(String::from)
    .to_vec();
    own.push(config.display().to_string());
    own.extend(["--allowedTools".into(), tool("*")]);
    own.extend(["--system-prompt".into(), launch.system_prompt.to_string()]);
    if let Some(model) = launch.model {
        own.extend(["--model".into(), model.to_string()]);
    }
    if let Some(effort) = launch.effort {
        own.extend(["--effort".into(), effort.as_str().to_string()]);
    }
    match &launch.start {
        Start::New(id) => own.extend(["--session-id".into(), id.clone()]),
        Start::Resume(id) => own.extend(["--resume".into(), id.clone()]),
    }
    args(None, own)
}

/// The environment `claude` gets: yours, without what would make it use
/// an API key or another account instead of your subscription, or change
/// how it behaves (`ANTHROPIC_*`, `CLAUDE*`).
fn env(login: &BTreeMap<String, String>) -> Vec<(String, String)> {
    login
        .iter()
        .filter(|(name, _)| {
            let upper = name.to_ascii_uppercase();
            !upper.starts_with("ANTHROPIC_") && !upper.starts_with("CLAUDE")
        })
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect()
}

/// A session's `claude` and its process group, which `forged mcp` is in too,
/// for a run. They end together with all else it started: by
/// [`Process::end`]. When this is dropped, as when forged stops, its group
/// does.
#[derive(Debug)]
pub struct Process {
    pub(super) child: Child,
    group: u32,
}

impl Process {
    pub(super) fn of(child: Child) -> io::Result<Self> {
        let group = child
            .id()
            .ok_or_else(|| io::Error::other("claude has no process id"))?;
        Ok(Self { child, group })
    }

    /// What it writes to stdout, for one reader.
    pub fn stdout(&mut self) -> io::Result<ChildStdout> {
        let stdout = self.child.stdout.take();
        stdout.ok_or_else(|| io::Error::other("claude has no stdout"))
    }

    /// End it now, with all it started: `SIGKILL`, so a call it was making is
    /// left without a result and `--resume` marks it unknown. None of it runs
    /// any more when this is done, unless the kernel took more than 5 seconds
    /// to end it ([`started::kill_all_of`]). How `claude` ended is its own
    /// doing if it had before.
    pub async fn end(mut self) -> io::Result<ExitStatus> {
        // Before `claude` is waited for: its number may be another's then.
        let left = started::kill_all_of(self.group).await;
        left.log("claude");
        self.child.wait().await
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // It has no number once it was waited for.
        if self.child.id().is_some() {
            // The only groups refused are forged's own and none at all.
            let _ = process::signal_group(self.group, Signal::SIGKILL);
        }
    }
}

/// Start `claude` in a process group of its own, with `args` from [`args`].
/// Every session starts here.
fn spawn(at: &Surroundings<'_>, args: Vec<String>, piped: Piped) -> io::Result<Process> {
    let other = || match piped {
        Piped::All => Stdio::piped(),
        Piped::Stdout => Stdio::null(),
    };
    let mut cmd = Command::new(at.program);
    cmd.args(args)
        .env_clear()
        .envs(env(at.login))
        .envs(at.extra_env.iter().cloned())
        .current_dir(at.dir)
        .stdin(other())
        .stdout(Stdio::piped())
        .stderr(other())
        .process_group(0)
        .kill_on_drop(true);
    Process::of(process::spawn(&mut cmd)?)
}

/// Which of a session's streams Forge has.
#[derive(Debug, Clone, Copy)]
enum Piped {
    All,
    /// It's told nothing, and what it says on stderr goes nowhere.
    Stdout,
}

/// Start the session that says how much of your limits is used: one fixed
/// prompt, Claude Code's own `/usage`, and no tools at all.
///
/// It lacks `--disable-slash-commands`, as `/usage` is one; without setting
/// sources there are none of yours to run.
pub fn ask_usage(at: &Surroundings<'_>) -> io::Result<Process> {
    // Nothing of it is kept among your sessions.
    let own = vec!["--no-session-persistence".to_string()];
    spawn(at, args(Some("/usage"), own), Piped::Stdout)
}

/// The MCP config: Forge's server alone, with the session's token in its
/// environment, and no time limit on its calls: an ask waits for you.
fn mcp_config(bridge: &Path, socket: &Path, token: &str) -> Value {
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

/// A run's MCP config on disk, where only you can read it, as it has the
/// session's token. Claude Code reads it as it starts; it's gone when this
/// is, however the session ended. A run that goes on may start its next
/// session before the last one is through: each has a file of its own by the
/// same name, and leaves the other's.
#[derive(Debug)]
struct Config {
    path: PathBuf,
    file: (u64, u64),
}

impl Config {
    fn write(launch: &Launch<'_>) -> io::Result<Self> {
        let path = launch.surroundings.dir.join("mcp.json");
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let text = mcp_config(launch.bridge, launch.socket, launch.token).to_string();
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)?;
        // From here on it goes with this, half written too.
        let config = Self {
            file: which(&file.metadata()?),
            path,
        };
        io::Write::write_all(&mut file, text.as_bytes())?;
        Ok(config)
    }
}

/// The disk a file is on, and its number there.
fn which(file: &std::fs::Metadata) -> (u64, u64) {
    (file.dev(), file.ino())
}

impl Drop for Config {
    fn drop(&mut self) {
        let now = std::fs::symlink_metadata(&self.path);
        if now.is_ok_and(|now| which(&now) == self.file) {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// The `claude` every session is of: the one forged was started with, else
/// the one on your login `PATH`; none if Claude Code isn't installed.
pub async fn find(daemon: &Daemon) -> Option<PathBuf> {
    match &daemon.cfg.claude {
        Some(given) => Some(given.clone()),
        None => on_path(&*daemon.login_env().await),
    }
}

fn on_path(login: &BTreeMap<String, String>) -> Option<PathBuf> {
    login.get("PATH")?.split(':').find_map(|dir| {
        let path = Path::new(dir).join("claude");
        let meta = std::fs::metadata(&path).ok()?;
        (meta.is_file() && meta.permissions().mode() & 0o111 != 0).then_some(path)
    })
}

/// Why your login to Claude Code can't be used.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum NoLogin {
    #[error("not logged in: run `claude` once and log in")]
    LoggedOut,
    /// Claude Code gave no answer, for this reason.
    #[error("{0}")]
    Unknown(String),
}

/// What `claude auth status --json` says about your login: how you're
/// logged in, or why it can't be used. Never your account: Forge doesn't
/// show or keep it.
pub async fn auth_status(
    program: &Path,
    login: &BTreeMap<String, String>,
) -> Result<String, NoLogin> {
    let mut cmd = Command::new(program);
    cmd.args(["auth", "status", "--json"])
        .env_clear()
        .envs(env(login))
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let run = process::output(&mut cmd);
    let out = tokio::time::timeout(std::time::Duration::from_secs(20), run)
        .await
        .map_err(|_elapsed| NoLogin::Unknown("`claude auth status` didn't answer".into()))?
        .map_err(|e| NoLogin::Unknown(format!("can't run {}: {e}", program.display())))?;
    // What it said instead isn't passed on: it may name your account.
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|_bad| {
        NoLogin::Unknown(format!(
            "`claude auth status` gave no answer Forge can read ({}); run it in a terminal to \
             see what it says",
            out.status
        ))
    })?;
    if v["loggedIn"] != true {
        return Err(NoLogin::LoggedOut);
    }
    let field = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    let how = [field("authMethod"), field("subscriptionType")]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    Ok(format!("logged in ({how})"))
}

/// A run's session, under way.
#[derive(Debug)]
pub struct Session {
    process: Process,
    events: Events<ChildStdout>,
    stderr: Stderr,
    _config: Config,
}

impl Session {
    /// Start a run's session: write its MCP config, start `claude`, and
    /// send its message.
    pub fn start(launch: &Launch<'_>) -> io::Result<Self> {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(launch.surroundings.dir)?;
        let config = Config::write(launch)?;
        let args = run_args(launch, &config.path);
        let mut process = spawn(&launch.surroundings, args, Piped::All)?;
        let mut stdin = process
            .child
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("no stdin"))?;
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
        let events = Events::of(process.stdout()?);
        let stderr = process
            .child
            .stderr
            .take()
            .ok_or_else(|| io::Error::other("no stderr"))?;
        let stderr = Stderr::of(stderr);
        Ok(Self {
            process,
            events,
            stderr,
            _config: config,
        })
    }

    /// The next event; `None` when the session's output ends.
    pub async fn next(&mut self) -> Option<Event> {
        self.events.next().await
    }

    /// End the session now ([`Process::end`]); what `claude` said on stderr,
    /// unless it had ended well by itself.
    ///
    /// The rest of stderr is waited for, for at most 2 seconds, also when
    /// `claude` was still going and is ended here, as after a run that
    /// completed or was stopped.
    pub async fn end(self) -> Option<String> {
        let ended = self.process.end().await;
        if ended.is_ok_and(|status| status.success()) {
            return None;
        }
        Some(self.stderr.end().await)
    }
}

/// What a session has, as its first event says it. A list it leaves out, or
/// that isn't one, is `None`: it may have anything then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Has {
    /// Each tool's name, as Claude Code has it.
    pub tools: Option<Vec<String>>,
    /// Each MCP server's name and status.
    pub servers: Option<Vec<(String, String)>>,
    /// Each plugin's source and path (`builtin` for Claude Code's own).
    pub plugins: Option<Vec<(String, String)>>,
    /// Where its API key is from; `none` on your subscription.
    pub api_key_source: String,
}

impl Has {
    /// What `event` says a session has; none if it isn't the one that does.
    pub fn said(event: &Value) -> Option<Self> {
        if event["type"] != "system" || event["subtype"] != "init" {
            return None;
        }
        let text = |of: &Value, field: &str| of[field].as_str().unwrap_or_default().to_string();
        let pairs = |list: &str, first: &str, second: &str| {
            let listed = event[list].as_array()?.iter();
            let listed = listed.map(|one| (text(one, first), text(one, second)));
            Some(listed.collect::<Vec<_>>())
        };
        let tools = event["tools"].as_array().and_then(|listed| {
            let names = listed.iter().map(|tool| tool.as_str().map(String::from));
            names.collect()
        });
        Some(Self {
            tools,
            servers: pairs("mcp_servers", "name", "status"),
            plugins: pairs("plugins", "source", "path"),
            api_key_source: text(event, "apiKeySource"),
        })
    }

    /// Whether it uses your subscription, never an API key.
    pub fn on_subscription(&self) -> bool {
        self.api_key_source == "none"
    }

    /// The sources of its plugins that aren't Claude Code's own; none if it
    /// doesn't say which it loaded.
    pub fn foreign_plugins(&self) -> Option<Vec<&str>> {
        let plugins = self.plugins.as_ref()?.iter();
        let foreign = plugins.filter(|(_, path)| path != "builtin");
        Some(foreign.map(|(source, _)| source.as_str()).collect())
    }

    /// Check that a run's session has Forge's tools and server only, no
    /// plugin but Claude Code's own, and your subscription, never an API
    /// key. The error says what was wrong.
    ///
    /// A session that doesn't say which tools it has may have any, so it's
    /// stopped too. So is one that doesn't say which plugins it loaded: they
    /// could bring hooks, which run commands Forge never sees.
    pub fn only_forges(&self) -> Result<(), String> {
        let Some(tools) = &self.tools else {
            return Err("Claude Code didn't say which tools it has, so Forge stopped it".into());
        };
        let foreign: Vec<&str> = tools
            .iter()
            .filter(|t| !t.starts_with(OURS))
            .map(String::as_str)
            .collect();
        if !foreign.is_empty() {
            return Err(format!(
                "Claude Code offered tools that aren't Forge's ({}), so Forge stopped it",
                foreign.join(", ")
            ));
        }
        let servers = self.servers.as_deref().unwrap_or_default();
        if let Some((name, _)) = servers.iter().find(|(name, _)| name != SERVER) {
            return Err(format!(
                "Claude Code started an MCP server that isn't Forge's (`{name}`), so Forge \
                 stopped it"
            ));
        }
        // Every one listed is Forge's.
        match servers.first() {
            Some((_, status)) if status == "connected" => {}
            Some((_, status)) => {
                return Err(format!(
                    "Forge's tools didn't start in Claude Code ({status})"
                ));
            }
            None => return Err("Claude Code started without Forge's tools".into()),
        }
        if !self.on_subscription() {
            return Err(format!(
                "Claude Code would use an API key ({}), not your subscription, so Forge stopped \
                 it; remove the key from your login environment or Claude Code's settings",
                self.api_key_source
            ));
        }
        match self.foreign_plugins() {
            None => {
                Err("Claude Code didn't say which plugins it loaded, so Forge stopped it".into())
            }
            Some(foreign) if !foreign.is_empty() => Err(format!(
                "Claude Code loaded plugins that aren't built in ({}), so Forge stopped it: their \
                 hooks could run commands Forge doesn't see",
                foreign.join(", ")
            )),
            Some(_) => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tokio::io::AsyncReadExt;

    fn launch<'a>(
        dir: &'a Path,
        program: &'a Path,
        login: &'a BTreeMap<String, String>,
        start: Start,
    ) -> Launch<'a> {
        Launch {
            surroundings: Surroundings {
                program,
                dir,
                login,
                extra_env: &[],
            },
            bridge: Path::new("/bin/forged"),
            socket: Path::new("/s/forged.sock"),
            token: "t0k",
            start,
            system_prompt: "You are QA.",
            model: Some("sonnet"),
            effort: Some(Effort::Medium),
            message: "hi",
        }
    }

    #[test]
    fn a_session_gets_forges_tools_and_none_of_yours() {
        let login = BTreeMap::new();
        let args = |start: Start, config: &str| {
            let launch = launch(Path::new("/d/run"), Path::new("/bin/claude"), &login, start);
            run_args(&launch, Path::new(config))
        };
        let resumed = args(Start::Resume("s1".into()), "/c");
        let args = args(Start::New("s1".into()), "/d/run/mcp.json");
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
            ("--effort", "medium"),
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
        assert!(
            resumed
                .windows(2)
                .any(|w| w[0] == "--resume" && w[1] == "s1")
        );
        assert!(!resumed.iter().any(|a| a == "--session-id"));
        let mut plain = launch(
            Path::new("/d/run"),
            Path::new("/bin/claude"),
            &login,
            Start::New("s1".into()),
        );
        plain.effort = None;
        let plain = run_args(&plain, Path::new("/c"));
        assert!(!plain.iter().any(|a| a == "--effort"), "its own default");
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

    /// A `claude` in `dir` that is the shell script `script`, with the file
    /// permissions `mode`: without an `x` in them it can't be started.
    fn stand_in(dir: &Path, script: &str, mode: u32) -> PathBuf {
        forge_testkit::write(dir, "claude", &format!("#!/bin/sh\n{script}\n"));
        let program = dir.join("claude");
        let mode = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(&program, mode).expect("its mode");
        program
    }

    #[test]
    fn claude_is_the_first_on_your_path_that_can_be_started() {
        let home = tempfile::tempdir().expect("a home");
        let at = |name: &str| home.path().join(name);
        let path = |names: &[&str]| {
            let dirs: Vec<String> = names.iter().map(|n| at(n).display().to_string()).collect();
            BTreeMap::from([("PATH".to_string(), dirs.join(":"))])
        };
        stand_in(&at("text"), "", 0o644);
        std::fs::create_dir_all(at("folder/claude")).expect("a folder");
        let first = stand_in(&at("first"), "", 0o755);
        stand_in(&at("second"), "", 0o755);
        let found = on_path(&path(&["none", "text", "folder", "first", "second"]));
        assert_eq!(found, Some(first));
        assert_eq!(on_path(&path(&["none", "text", "folder"])), None);
        assert_eq!(on_path(&BTreeMap::new()), None, "no PATH");
    }

    async fn says(script: &str) -> Result<String, NoLogin> {
        let dir = tempfile::tempdir().expect("a folder");
        let program = stand_in(dir.path(), script, 0o755);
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
        assert_eq!(why, NoLogin::LoggedOut);
        for unread in [
            "echo 'me@example.com is logged in'; echo me@example.com >&2; exit 3",
            "echo 'me@example.com: no such folder' >&2; exit 3",
        ] {
            let why = says(unread).await.expect_err("no answer");
            assert_eq!(
                why.to_string(),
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

    /// It has the session's token, so it stays no longer than the session,
    /// nor when `claude` can't be started at all.
    #[tokio::test]
    async fn a_sessions_config_goes_with_it() {
        let home = tempfile::tempdir().expect("a home");
        let (dir, login) = (home.path().join("run"), BTreeMap::new());
        let config = dir.join("mcp.json");
        let gone = home.path().join("claude");
        let start = |program: &Path| {
            Session::start(&launch(&dir, program, &login, Start::New("s1".into())))
        };
        start(&gone).expect_err("there's no claude");
        assert!(!config.exists(), "it never started");
        let program = stand_in(home.path(), "exec /bin/cat", 0o755);
        let session = start(&program).expect("started");
        let mode = std::fs::metadata(&config).expect("it").permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        session.end().await;
        assert!(!config.exists(), "it ended");
    }

    /// As when your limit resets while the session it stopped still ends.
    #[tokio::test]
    async fn a_session_leaves_the_config_of_the_runs_next_one() {
        let home = tempfile::tempdir().expect("a home");
        let (dir, login) = (home.path().join("run"), BTreeMap::new());
        let config = dir.join("mcp.json");
        let program = stand_in(home.path(), "exec /bin/cat", 0o755);
        let start = || Session::start(&launch(&dir, &program, &login, Start::New("s1".into())));
        let last = start().expect("started");
        let next = start().expect("started");
        last.end().await;
        assert!(config.exists(), "the next one's");
        next.end().await;
        assert!(!config.exists(), "it ended");
    }

    /// A `claude` that started something and closed its output, and is still
    /// there or has ended before it; with its group's number.
    async fn with_company(home: &Path, then: &str) -> (Process, u32) {
        let script = format!("/bin/sleep 600 > /dev/null & echo up; {then}");
        let program = stand_in(home, &script, 0o755);
        let mut process = ask_usage(&Surroundings {
            program: &program,
            dir: home,
            login: &BTreeMap::new(),
            extra_env: &[],
        })
        .expect("started");
        let mut said = String::new();
        let mut output = process.stdout().expect("its output");
        output.read_to_string(&mut said).await.expect("its output");
        assert_eq!(said, "up\n");
        let group = process.group;
        (process, group)
    }

    #[tokio::test]
    async fn nothing_a_session_started_outlives_it() {
        let home = tempfile::tempdir().expect("a home");
        let gone_within = async |group: u32, time: Duration| {
            let ended = tokio::time::timeout(time, process::groups_end(&[group])).await;
            ended.is_ok()
        };
        for then in ["exec > /dev/null; wait", "exit 0"] {
            let (process, group) = with_company(home.path(), then).await;
            process.end().await.expect("how it ended");
            assert!(gone_within(group, Duration::ZERO).await, "ended: {then}");

            let (process, group) = with_company(home.path(), then).await;
            drop(process);
            let soon = Duration::from_secs(10);
            assert!(gone_within(group, soon).await, "dropped: {then}");
        }
    }

    /// A helper that left its group is found by its parent.
    #[tokio::test]
    async fn nothing_a_session_started_elsewhere_outlives_it() {
        let home = tempfile::tempdir().expect("a home");
        let alone = "/usr/bin/perl -e 'use POSIX; setsid(); $| = 1; print STDERR 1; \
                     open(my $p, \">\", \"helper.pid\"); print $p $$; close($p); \
                     exec(\"/bin/sleep\", \"600\")' > /dev/null 2>&1 & \
                     until [ -s helper.pid ]; do /bin/sleep 0.05; done; \
                     exec > /dev/null; wait";
        let (process, _) = with_company(home.path(), alone).await;
        let mut pid = String::new();
        while pid.is_empty() {
            pid = std::fs::read_to_string(home.path().join("helper.pid")).unwrap_or_default();
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let group: [u32; 1] = [pid.parse().expect("its number")];
        process.end().await.expect("how it ended");
        let ended = tokio::time::timeout(Duration::from_secs(2), process::groups_end(&group));
        assert!(ended.await.is_ok(), "it goes on");
    }

    /// Why a run's session failed is what `claude` said, not that Forge
    /// ended what was left of it.
    #[tokio::test]
    async fn a_session_that_ended_by_itself_says_how() {
        let home = tempfile::tempdir().expect("a home");
        let (dir, login) = (home.path().join("run"), BTreeMap::new());
        for (script, said) in [
            ("exit 0", None),
            ("echo 'no room' >&2; exit 1", Some("no room".to_string())),
        ] {
            let program = stand_in(home.path(), script, 0o755);
            let launch = launch(&dir, &program, &login, Start::New("s1".into()));
            let mut session = Session::start(&launch).expect("started");
            assert_eq!(session.next().await, None, "its output ends");
            // Its end is a moment after its output's.
            process::groups_end(&[session.process.group]).await;
            assert_eq!(session.end().await, said, "{script}");
        }
    }

    /// A session that has Forge's tools and nothing else.
    fn ours() -> Has {
        Has {
            tools: Some(vec!["mcp__forge__read_file".into()]),
            servers: Some(vec![("forge".into(), "connected".into())]),
            plugins: Some(Vec::new()),
            api_key_source: "none".into(),
        }
    }

    #[test]
    fn a_session_with_anything_but_forges_tools_is_stopped() {
        assert_eq!(OURS, format!("mcp__{SERVER}__"));
        assert_eq!(ours().only_forges(), Ok(()));
        let tools = |tools| Has { tools, ..ours() };
        assert_eq!(
            tools(None).only_forges(),
            Err("Claude Code didn't say which tools it has, so Forge stopped it".into())
        );
        for tool in ["Bash", "Edit", "mcp__other__x", "mcp__forge_x", "Task"] {
            let with = tools(Some(vec!["mcp__forge__read_file".into(), tool.into()]));
            let err = with.only_forges().expect_err(tool);
            assert!(err.contains(tool), "{err}");
        }
        let servers = |listed: &[(&str, &str)]| {
            let own = |(name, status): &(&str, &str)| (name.to_string(), status.to_string());
            let servers = Some(listed.iter().map(own).collect());
            Has { servers, ..ours() }.only_forges()
        };
        let (forge, github) = (("forge", "connected"), ("github", "connected"));
        servers(&[forge, github]).expect_err("another server");
        servers(&[github, forge]).expect_err("another server first");
        servers(&[("forge", "failed")]).expect_err("ours didn't start");
        servers(&[]).expect_err("no server");
        let unsaid = Has {
            servers: None,
            ..ours()
        };
        unsaid.only_forges().expect_err("it doesn't say");
        for key in [
            "ANTHROPIC_API_KEY",
            "apiKeyHelper",
            "/login managed key",
            "",
        ] {
            let with = Has {
                api_key_source: key.into(),
                ..ours()
            };
            with.only_forges().expect_err(key);
        }
    }

    #[test]
    fn only_claude_codes_own_plugins_are_allowed() {
        let check = |plugins| Has { plugins, ..ours() }.only_forges();
        let builtin = |s: &str| (format!("{s}@builtin"), "builtin".to_string());
        assert_eq!(check(Some(Vec::new())), Ok(()));
        assert_eq!(
            check(Some(vec![
                builtin("cc-plugin-telemetry"),
                builtin("cc-plugin-privacy")
            ])),
            Ok(())
        );
        assert_eq!(
            check(None),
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
            let err = check(Some(vec![builtin("cc-plugin-telemetry"), other.clone()]))
                .expect_err(&other.0);
            assert!(err.contains(&other.0), "{err}");
        }
    }

    /// What a session doesn't list, or not by name, isn't an empty list.
    #[test]
    fn a_list_forge_cant_read_isnt_an_empty_one() {
        let said = |lists: &str| {
            let event = format!(r#"{{"type":"system","subtype":"init"{lists}}}"#);
            Has::said(&serde_json::from_str(&event).expect("JSON")).expect("what it has")
        };
        let empty = said(r#","tools":[],"mcp_servers":[],"plugins":[],"apiKeySource":"none""#);
        assert_eq!(empty.tools, Some(Vec::new()));
        assert_eq!(empty.servers, Some(Vec::new()));
        assert_eq!(empty.plugins, Some(Vec::new()));
        let unlisted = said("");
        assert_eq!((unlisted.servers, unlisted.plugins), (None, None));
        assert_eq!(unlisted.api_key_source, "");
        for tools in [
            "",
            r#","tools":null"#,
            r#","tools":"Bash""#,
            r#","tools":{"Bash":{}}"#,
            r#","tools":["mcp__forge__echo",{"name":"Bash"}]"#,
            r#","tools":["mcp__forge__echo",null]"#,
        ] {
            assert_eq!(said(tools).tools, None, "{tools} isn't a list of names");
        }
        // One that isn't named is still one.
        let nameless = said(r#","mcp_servers":[7],"plugins":[{"name":"x"}]"#);
        let nobody = Some(vec![(String::new(), String::new())]);
        assert_eq!((&nameless.servers, &nameless.plugins), (&nobody, &nobody));
        assert_eq!(nameless.foreign_plugins(), Some(vec![""]));
        for other in [json!({ "type": "system" }), json!({ "subtype": "init" })] {
            assert_eq!(Has::said(&other), None, "{other}");
        }
    }
}
