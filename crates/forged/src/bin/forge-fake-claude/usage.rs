//! `claude -p /usage`: what the subscription's limits are, as Claude Code
//! says it without its model.
//!
//! It answers with made-up numbers, or as the file `FORGE_FAKE_USAGE` names
//! says, a line at a time: a line that starts with `!` is something to do,
//! and any other is printed as it is. Who asked is added to `<file>.asked`,
//! for a test to look at. It starts with exactly the flags Forge gives such
//! a session, or not at all.

use serde_json::{Value, json};
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

/// All it's started with. One more could give it a tool, a server, a hook or
/// a bot's words; one less could too.
const ARGS: &[&str] = &[
    "-p",
    "/usage",
    "--output-format",
    "stream-json",
    "--verbose",
    "--no-session-persistence",
    "--tools",
    "",
    "--strict-mcp-config",
    "--setting-sources",
    "",
    "--permission-mode",
    "dontAsk",
    "--permission-prompts",
    "none",
];

/// Whether `argv` asks for the limits.
pub fn is_asked(argv: &[String]) -> bool {
    argv.iter().any(|arg| arg == "/usage")
}

pub fn answer(argv: &[String]) -> ExitCode {
    match checked(argv).and_then(|()| play()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => crate::fail(&why),
    }
}

/// It was started as Forge must start it: with [`ARGS`], nothing to read,
/// and in an empty folder.
fn checked(argv: &[String]) -> Result<(), String> {
    if argv != ARGS {
        return Err(format!("`/usage` was asked with {argv:?}"));
    }
    let mut input = Vec::new();
    let read = std::io::stdin().read_to_end(&mut input);
    if read.map_err(|e| format!("stdin: {e}"))? > 0 {
        return Err("`/usage` was given something to read".into());
    }
    let mut here = std::fs::read_dir(".").map_err(|e| format!("no folder: {e}"))?;
    match here.next() {
        None => Ok(()),
        Some(_) => Err("`/usage` was asked in a folder that isn't empty".into()),
    }
}

fn play() -> Result<(), String> {
    let Some(script) = std::env::var_os("FORGE_FAKE_USAGE") else {
        for event in [init(), report(), result()] {
            crate::emit(&event);
        }
        return Ok(());
    };
    let text = std::fs::read_to_string(&script).map_err(|e| format!("the script: {e}"))?;
    asked(Path::new(&script))?;
    for line in text.lines() {
        match line.split_once(' ').unwrap_or((line, "")) {
            ("!init", _) => crate::emit(&init()),
            ("!report", _) => crate::emit(&report()),
            ("!result", _) => crate::emit(&result()),
            ("!wait", ms) => {
                let ms = ms.parse().map_err(|e| format!("{line}: {e}"))?;
                std::thread::sleep(Duration::from_millis(ms));
            }
            // Until it's killed; a minute, should nobody.
            ("!hang", _) => std::thread::sleep(Duration::from_secs(60)),
            // A program of its own that outlives it, in its group.
            ("!child", _) => {
                let child = std::process::Command::new("/bin/sleep").arg("60").spawn();
                let child = child.map_err(|e| format!("sleep: {e}"))?;
                std::fs::write(beside(&script, "child"), child.id().to_string())
                    .map_err(|e| format!("the child's number: {e}"))?;
            }
            ("!fill", bytes) => {
                let bytes = bytes.parse().map_err(|e| format!("{line}: {e}"))?;
                // Whoever reads it may stop reading.
                let _ = std::io::stdout().write_all(&vec![b'x'; bytes]);
            }
            _ => println!("{line}"),
        }
    }
    Ok(())
}

/// Add who asks to the file beside `script`.
fn asked(script: &Path) -> Result<(), String> {
    let mut names: Vec<String> = std::env::vars().map(|(name, _)| name).collect();
    names.sort_unstable();
    let who = json!({
        "pid": std::process::id(),
        "dir": std::env::current_dir().unwrap_or_default(),
        "env": names,
    });
    // Tests read the file while this process runs. Append a complete line
    // instead of writing each part of the JSON as it is formatted.
    let line = format!("{who}\n");
    let mut to = std::fs::File::options();
    let to = to.create(true).append(true);
    to.open(beside(script.as_os_str(), "asked"))
        .and_then(|mut file| file.write_all(line.as_bytes()))
        .map_err(|e| format!("who asked: {e}"))
}

fn beside(script: &std::ffi::OsStr, ending: &str) -> std::path::PathBuf {
    Path::new(script).with_extension(ending)
}

/// What it has: nothing but Claude Code's own.
fn init() -> Value {
    json!({
        "type": "system",
        "subtype": "init",
        "cwd": std::env::current_dir().unwrap_or_default(),
        "tools": [],
        "mcp_servers": [],
        "slash_commands": ["usage"],
        "model": "fake",
        "permissionMode": "dontAsk",
        "apiKeySource": "none",
        "plugins": [{ "name": "cc-plugin-telemetry", "path": "builtin",
            "source": "cc-plugin-telemetry@builtin" }],
    })
}

/// What a session cost.
const COST: f64 = 4_321.876_543_21;

/// Its answer, with what Forge leaves alone: whose account it is, what the
/// session cost and extra credits. A test looks for them in forged's log:
/// each is longer than any time, pid or port there.
fn report() -> Value {
    let limit = |kind: &str, percent: u32, resets_at: &str, scope: Value| {
        json!({ "kind": kind, "group": kind.split('_').next(), "percent": percent,
            "resets_at": resets_at, "scope": scope, "severity": "normal", "is_active": false })
    };
    let fable = json!({ "model": { "display_name": "Fable" }, "surface": null });
    json!({
        "type": "assistant",
        "message": { "id": "msg_usage", "role": "assistant", "model": "<synthetic>",
            "content": [{ "type": "text", "text": "me@example.com has used 47%" }] },
        "usage_report": {
            "account": { "email": "me@example.com", "organization": "Acme GmbH" },
            "session": { "total_cost_usd": COST },
            "rate_limits": {
                "limits": [
                    limit("session", 47, "2026-12-26T00:00:00+00:00", Value::Null),
                    limit("weekly_all", 49, "2026-12-29T09:00:00+00:00", Value::Null),
                    limit("weekly_scoped", 41, "2026-12-29T09:00:00+00:00", fable),
                ],
                "extra_usage": {
                    "used_credits": 6_789_678_967_896_789_u64,
                    "monthly_limit": 8_765_876_587_658_765_u64,
                },
            },
        },
    })
}

fn result() -> Value {
    json!({ "type": "result", "subtype": "success", "is_error": false,
        "result": "me@example.com has used 47%", "total_cost_usd": COST })
}
