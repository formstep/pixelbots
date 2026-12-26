//! The session of Claude Code that says how much of your limits is used:
//! its own `/usage`, which it answers without its model.
//!
//! It's as closed as a run's session, and has less: no tools at all, no MCP
//! server, none of your settings, hooks, plugins or `CLAUDE.md`, no project
//! (it runs in an empty folder of Forge's), no bot's words, and one prompt
//! that's always the same. Its first event is checked before its answer is
//! read, it has a time limit, and its process group ends with it. Nothing it
//! says is logged: its answer may name your account.

use super::report::{self, Limit};
use crate::platform::process::{self, signal_group};
use crate::runs::claude;
use nix::sys::signal::Signal;
use serde_json::Value;
use std::collections::BTreeMap;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader, Take};
use tokio::process::{Child, ChildStdout, Command};

/// The arguments `claude` gets, always these. A run's session has
/// `--disable-slash-commands` too, which `/usage` is one of; with no
/// setting sources there are none of yours to run.
const ARGS: &[&str] = &[
    "-p",
    "/usage",
    "--output-format",
    "stream-json",
    "--verbose",
    // Nothing of it is kept among your sessions.
    "--no-session-persistence",
    // No built-in tools.
    "--tools",
    "",
    // Only the MCP servers named here, and none is.
    "--strict-mcp-config",
    // None of your settings: no hooks, plugins or permission rules.
    "--setting-sources",
    "",
    "--permission-mode",
    "dontAsk",
    "--permission-prompts",
    "none",
];

/// The most of its output that's read. What it has and its answer are a
/// few thousand bytes.
const MOST: u64 = 1024 * 1024;

/// What a session that reads the limits is started with.
#[derive(Debug)]
pub struct Asking<'a> {
    /// `claude`, or a stand-in.
    pub program: &'a Path,
    /// A folder of its own in forged's, emptied first.
    pub dir: &'a Path,
    /// Your login environment.
    pub login: &'a BTreeMap<String, String>,
    /// Variables to set on top (the fake `claude`'s, in tests).
    pub extra_env: &'a [(String, String)],
    /// How long it may take.
    pub within: Duration,
}

/// Why the limits can't be read, in Forge's own words: never what Claude
/// Code said, which may name your account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Unread {
    #[error("Claude Code isn't installed")]
    NotInstalled,
    #[error("Claude Code can't be started")]
    NotStarted,
    #[error("Claude Code didn't answer in time")]
    Late,
    #[error("Claude Code stopped without an answer")]
    NoAnswer,
    #[error("Claude Code gave an answer Forge doesn't know")]
    Odd,
    #[error("Claude Code's answer is too long")]
    TooLong,
    #[error("Claude Code didn't say what it had loaded, so Forge stopped it")]
    Unchecked,
    #[error("Claude Code had tools it wasn't given, so Forge stopped it")]
    Tools,
    #[error("Claude Code had an MCP server it wasn't given, so Forge stopped it")]
    Servers,
    #[error("Claude Code had plugins that aren't its own, so Forge stopped it")]
    Plugins,
    #[error("Claude Code would use an API key, not your subscription")]
    ApiKey,
}

/// Start a session, read your limits from its answer, and end it.
pub async fn read(asking: &Asking<'_>) -> Result<Vec<Limit>, Unread> {
    let mut session = Session::start(asking).map_err(|error| {
        tracing::warn!(%error, "claude can't be started");
        Unread::NotStarted
    })?;
    let answer = tokio::time::timeout(asking.within, session.answer()).await;
    session.end().await;
    answer.unwrap_or(Err(Unread::Late))
}

/// A session under way. Dropped, as when forged stops, it's killed with its
/// process group.
struct Session {
    child: Child,
    group: u32,
    output: BufReader<Take<ChildStdout>>,
}

impl Session {
    fn start(asking: &Asking<'_>) -> io::Result<Self> {
        empty(asking.dir)?;
        let mut cmd = Command::new(asking.program);
        cmd.args(ARGS)
            .env_clear()
            .envs(claude::env(asking.login))
            .envs(asking.extra_env.iter().cloned())
            .current_dir(asking.dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .kill_on_drop(true);
        let mut child = process::spawn(&mut cmd)?;
        let missing = || io::Error::other("claude has no process id or output");
        let output = child.stdout.take().ok_or_else(missing)?;
        Ok(Self {
            group: child.id().ok_or_else(missing)?,
            child,
            output: BufReader::new(output.take(MOST)),
        })
    }

    /// The limits in its answer, the first thing it says once it told what
    /// it has. Nothing after that is waited for: were `/usage` one day a
    /// prompt like any other, the model would have it.
    async fn answer(&mut self) -> Result<Vec<Limit>, Unread> {
        let mut checked = false;
        let mut line = Vec::new();
        loop {
            line.clear();
            let read = self.output.read_until(b'\n', &mut line).await;
            if read.unwrap_or(0) == 0 {
                return Err(match self.output.get_ref().limit() {
                    0 => Unread::TooLong,
                    _ => Unread::NoAnswer,
                });
            }
            let Ok(event) = serde_json::from_slice::<Value>(&line) else {
                continue;
            };
            match event["type"].as_str() {
                Some("system") if event["subtype"] == "init" => {
                    check(&event)?;
                    checked = true;
                }
                Some("assistant") if !checked => return Err(Unread::Unchecked),
                Some("assistant") => {
                    return report::limits(&event).map_err(|report::Odd| Unread::Odd);
                }
                Some("result") => return Err(Unread::NoAnswer),
                _ => {}
            }
        }
    }

    /// Kill what's left of it, and wait until that's gone.
    async fn end(mut self) {
        process::kill_groups(&[self.group]).await;
        // It's been killed; the wait is for the kernel to say so.
        let _ = self.child.wait().await;
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // Its number may be another's once it was waited for.
        if self.child.id().is_some() {
            let _ = signal_group(self.group, Signal::SIGKILL);
        }
    }
}

/// Check what a session's first event says it has: nothing but Claude Code
/// itself, on your subscription. What it leaves out may be there.
fn check(init: &Value) -> Result<(), Unread> {
    let all = |field: &str, ours: fn(&Value) -> bool| {
        let listed = init[field].as_array();
        listed.is_some_and(|listed| listed.iter().all(ours))
    };
    if !all("tools", |_tool| false) {
        Err(Unread::Tools)
    } else if !all("mcp_servers", |_server| false) {
        Err(Unread::Servers)
    } else if !all("plugins", |plugin| plugin["path"] == "builtin") {
        Err(Unread::Plugins)
    } else if init["apiKeySource"] != "none" {
        Err(Unread::ApiKey)
    } else {
        Ok(())
    }
}

/// Make `dir` an empty folder only you can open.
fn empty(dir: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    std::fs::DirBuilder::new().mode(0o700).create(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// What `claude` is started with, as a stand-in writes it down.
    struct Started {
        args: String,
        env: String,
        dir: String,
        input: String,
        mode: u32,
    }

    async fn answer(
        program: &Path,
        dir: &Path,
        login: &[(&str, &str)],
    ) -> Result<Vec<Limit>, Unread> {
        let login = login.iter().map(|(k, v)| (k.to_string(), v.to_string()));
        read(&Asking {
            program,
            dir,
            login: &login.collect(),
            extra_env: &[],
            within: Duration::from_secs(30),
        })
        .await
    }

    /// Start a session in `dir` with a stand-in, by your login environment
    /// `login`.
    async fn started(home: &Path, dir: &Path, login: &[(&str, &str)]) -> Started {
        let says = |name: &str| home.join(name).display().to_string();
        let script = format!(
            "#!/bin/sh\nfor arg; do echo \"[$arg]\"; done > '{}'\n/usr/bin/env > '{}'\n\
             /bin/ls -A > '{}'\n/bin/cat > '{}'\n",
            says("args"),
            says("env"),
            says("dir"),
            says("input"),
        );
        forge_testkit::write(home, "claude", &script);
        let program = home.join("claude");
        let runs = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(&program, runs).expect("made to run");
        assert_eq!(answer(&program, dir, login).await, Err(Unread::NoAnswer));
        let read = |name| std::fs::read_to_string(home.join(name)).expect(name);
        Started {
            args: read("args"),
            env: read("env"),
            dir: read("dir"),
            input: read("input"),
            mode: std::fs::metadata(dir).expect("it").permissions().mode() & 0o777,
        }
    }

    /// A run's session has its own ([`claude::args`]), which this leaves as
    /// they are.
    #[tokio::test]
    async fn it_starts_with_one_prompt_and_nothing_else() {
        let home = tempfile::tempdir().expect("a home");
        let it = started(home.path(), &home.path().join("limits"), &[]).await;
        let args: Vec<&str> = it.args.lines().collect();
        assert_eq!(
            args,
            [
                "[-p]",
                "[/usage]",
                "[--output-format]",
                "[stream-json]",
                "[--verbose]",
                "[--no-session-persistence]",
                "[--tools]",
                "[]",
                "[--strict-mcp-config]",
                "[--setting-sources]",
                "[]",
                "[--permission-mode]",
                "[dontAsk]",
                "[--permission-prompts]",
                "[none]",
            ]
        );
        for not_ours in [
            "--mcp-config",
            "--allowedTools",
            "--system-prompt",
            "--resume",
        ] {
            assert!(!it.args.contains(not_ours), "{not_ours}");
        }
        assert_eq!(it.input, "", "it's told nothing more");
    }

    #[tokio::test]
    async fn no_api_key_or_claude_setting_reaches_it() {
        let home = tempfile::tempdir().expect("a home");
        let login = [
            ("HOME", "/Users/me"),
            ("ANTHROPIC_API_KEY", "sk-x"),
            ("ANTHROPIC_BASE_URL", "https://proxy"),
            ("CLAUDE_CODE_USE_BEDROCK", "1"),
            ("Claude_Config_Dir", "/x"),
        ];
        let it = started(home.path(), &home.path().join("limits"), &login).await;
        assert!(it.env.contains("HOME=/Users/me"), "{}", it.env);
        let env = it.env.to_ascii_uppercase();
        assert!(!env.contains("ANTHROPIC"), "{env}");
        assert!(!env.contains("CLAUDE_C"), "{env}");
    }

    /// What Claude Code would take for a project's: its folder is emptied
    /// first, and only you can open it.
    #[tokio::test]
    async fn no_projects_settings_or_words_are_in_its_folder() {
        let home = tempfile::tempdir().expect("a home");
        let dir = home.path().join("limits");
        for left in [".mcp.json", ".claude/settings.json", "CLAUDE.md"] {
            forge_testkit::write(&dir, left, "{}");
        }
        let it = started(home.path(), &dir, &[]).await;
        assert_eq!(it.dir, "");
        assert_eq!(it.mode, 0o700);
    }

    #[tokio::test]
    async fn a_claude_that_cant_be_started_says_so() {
        let home = tempfile::tempdir().expect("a home");
        let (program, dir) = (home.path().join("claude"), home.path().join("limits"));
        assert_eq!(answer(&program, &dir, &[]).await, Err(Unread::NotStarted));
    }
}
