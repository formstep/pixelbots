//! How much of your Claude subscription's limits is used (ADR 56): it's
//! read from a session that has nothing but Claude Code itself, which ends
//! in time with all it started. What it says besides the limits goes
//! nowhere, and an answer Forge can't read says so in Forge's own words.

use crate::harness::{Daemon, alive, event, eventually, post, run_detail};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{LimitsRead, ProviderLimits, RunStatus, UsageLimits, method};
use serde_json::{Value, json};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

/// Your account, and what a session cost and extra credits, as the fake
/// `claude` says them beside the limits: nothing a time, a pid or a port in
/// the log can hold.
const NOT_OURS: [&str; 5] = [
    "example.com",
    "Acme GmbH",
    "4321.87654321",
    "6789678967896789",
    "8765876587658765",
];

/// A daemon whose Claude Code answers `/usage` by `script`, a line at a
/// time, within `within`; and the script, which can be written again.
async fn answering(script: &str, within: Duration) -> (Daemon, PathBuf) {
    let mut d = Daemon::start([FakeTurn::text("Done.")]).await;
    let path = d.home.path().join("usage.script");
    std::fs::write(&path, script).expect("written");
    let file = path.display().to_string();
    d.session_env.push(("FORGE_FAKE_USAGE".into(), file));
    d.limits_within = within;
    d.restart().await;
    (d, path)
}

const LONG: Duration = Duration::from_secs(30);

/// What forged says of Claude's limits now.
async fn look(client: &Client) -> ProviderLimits {
    let said: UsageLimits = client
        .call(method::USAGE_LIMITS, Value::Null)
        .await
        .expect("answered");
    let [claude] = <[_; 1]>::try_from(said.providers).expect("one provider");
    assert_eq!(claude.name, "Claude");
    claude
}

/// The limits once they're read.
async fn read(client: &Client) -> LimitsRead {
    eventually("the limits are read", async || look(client).await.read).await
}

/// Why they can't be read, once that's known.
async fn unread(client: &Client) -> String {
    eventually("they can't be read", async || look(client).await.unread).await
}

/// Each time the limits were asked for: its process and where it ran.
fn asked(script: &Path) -> Vec<Value> {
    let all = std::fs::read_to_string(script.with_extension("asked")).unwrap_or_default();
    let who = all.lines().map(serde_json::from_str);
    who.collect::<Result<_, _>>().expect("JSON")
}

async fn all_gone(script: &Path) {
    let claude = asked(script)[0]["pid"].to_string();
    let child = std::fs::read_to_string(script.with_extension("child")).expect("its child");
    for pid in [claude, child] {
        eventually("it's gone", async || (!alive(&pid)).then_some(())).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn your_limits_are_read_when_you_look_and_at_most_every_five_minutes() {
    let (d, script) = answering("!init\n!wait 300\n!report\n!result", LONG).await;
    let client = d.client().await;
    assert_eq!(asked(&script).len(), 0, "nobody looked yet");
    let first = look(&client).await;
    assert_eq!((first.read, first.unread), (None, None), "answered at once");
    let first = read(&client).await;
    let said: Vec<_> = first
        .limits
        .iter()
        .map(|l| (l.name.as_str(), l.percent, l.resets_at_ms))
        .collect();
    let (tomorrow, tuesday) = (Some(1_798_243_200_000), Some(1_798_534_800_000));
    assert_eq!(
        said,
        [
            ("session", 47, tomorrow),
            ("week", 49, tuesday),
            ("week, Fable", 41, tuesday),
        ]
    );
    d.clock.sleep(Duration::from_secs(4 * 60));
    assert_eq!(look(&client).await.read, Some(first.clone()));
    assert_eq!(asked(&script).len(), 1);

    // The older ones stand until there are new ones.
    d.clock.sleep(Duration::from_secs(60));
    assert_eq!(look(&client).await.read, Some(first.clone()));
    eventually("they're read again", async || {
        let read = look(&client).await.read?;
        (read.at_ms > first.at_ms).then_some(())
    })
    .await;
    assert_eq!(asked(&script).len(), 2);
}

/// With older numbers, both are said; the next that's read takes the
/// trouble away.
#[tokio::test(flavor = "multi_thread")]
async fn a_read_that_fails_leaves_the_older_numbers() {
    let (d, script) = answering("!init\n!report", LONG).await;
    let client = d.client().await;
    let first = read(&client).await;
    std::fs::write(&script, "!init").expect("written");
    d.clock.sleep(Duration::from_secs(5 * 60));
    let why = unread(&client).await;
    assert_eq!(why, "Claude Code stopped without an answer");
    assert_eq!(look(&client).await.read, Some(first));
    std::fs::write(&script, "!init\n!report").expect("written");
    d.clock.sleep(Duration::from_secs(5 * 60));
    eventually("it's read again", async || {
        look(&client).await.unread.is_none().then_some(())
    })
    .await;
}

/// The first event of a session that has nothing, but for `change`.
fn init(change: &Value) -> String {
    let mut init = json!({ "type": "system", "subtype": "init", "tools": [], "mcp_servers": [],
        "plugins": [], "apiKeySource": "none" });
    for (field, value) in change.as_object().expect("fields") {
        init[field] = value.clone();
    }
    init.to_string()
}

/// Whatever would let it do more than answer, or cost you more than your
/// subscription, ends it: its answer isn't read.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_with_anything_of_its_own_is_stopped() {
    let tools = "Claude Code had tools it wasn't given, so Forge stopped it";
    let servers = "Claude Code had an MCP server it wasn't given, so Forge stopped it";
    let plugins = "Claude Code had plugins that aren't its own, so Forge stopped it";
    let key = "Claude Code would use an API key, not your subscription";
    let unchecked = "Claude Code didn't say what it had loaded, so Forge stopped it";
    let plugin = json!({ "name": "x", "source": "x@market", "path": "/plugins/x" });
    for (first, why) in [
        (init(&json!({ "tools": ["Bash"] })), tools),
        (
            init(&json!({ "tools": ["mcp__forge__run_command"] })),
            tools,
        ),
        (
            init(&json!({ "mcp_servers": [{ "name": "forge", "status": "connected" }] })),
            servers,
        ),
        (init(&json!({ "plugins": [plugin] })), plugins),
        // What it doesn't say, it may have.
        (init(&json!({ "tools": null })), tools),
        (init(&json!({ "mcp_servers": null })), servers),
        (init(&json!({ "plugins": null })), plugins),
        (init(&json!({ "apiKeySource": "ANTHROPIC_API_KEY" })), key),
        (init(&json!({ "apiKeySource": null })), key),
        // It says nothing of what it has, or too late.
        (String::new(), unchecked),
        (r#"{"type":"system","subtype":"status"}"#.into(), unchecked),
        // The second says more than the first.
        (
            format!("!init\n{}", init(&json!({ "tools": ["Bash"] }))),
            tools,
        ),
    ] {
        let (d, script) = answering(&format!("!child\n{first}\n!report\n!hang"), LONG).await;
        let client = d.client().await;
        assert_eq!(unread(&client).await, why, "{first}");
        assert_eq!(look(&client).await.read, None, "{first}");
        all_gone(&script).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_forge_cant_read_says_so_in_forges_own_words() {
    let none = "Claude Code stopped without an answer";
    let odd = "Claude Code gave an answer Forge doesn't know";
    let report = |report: Value| {
        let event = json!({ "type": "assistant", "usage_report": report,
            "message": { "content": [{ "type": "text", "text": "me@example.com" }] } });
        format!("!init\n{event}")
    };
    let limits = |limits: Value| report(json!({ "rate_limits": { "limits": limits } }));
    for (script, why) in [
        (String::new(), none),
        ("!init".into(), none),
        ("!init\nme@example.com isn't logged in\n\u{0}{".into(), none),
        ("!init\n!result\n!hang".into(), none),
        // `/usage` isn't known, and the model has it.
        (report(json!(null)) + "\n!hang", odd),
        (report(json!({ "limits": [] })), odd),
        (limits(json!({ "session": 47 })), odd),
        (limits(json!([{ "kind": "session", "used": 47 }])), odd),
        (
            limits(json!([{ "kind": "session", "percent": "me@example.com" }])),
            odd,
        ),
        (
            "!init\n!fill 2000000\n!hang".into(),
            "Claude Code's answer is too long",
        ),
    ] {
        let (d, _) = answering(&script, LONG).await;
        let client = d.client().await;
        assert_eq!(unread(&client).await, why, "{script}");
        assert_eq!(look(&client).await.read, None, "{script}");
    }
}

/// Its time is up, and all it started ends with it.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_doesnt_answer_is_stopped_with_all_it_started() {
    let short = Duration::from_millis(500);
    for script in ["!child\n!hang", "!child\n!init\n!hang"] {
        let (d, script) = answering(script, short).await;
        let client = d.client().await;
        let why = unread(&client).await;
        assert_eq!(why, "Claude Code didn't answer in time");
        all_gone(&script).await;
    }
}

/// A program it leaves behind goes too when the answer is a good one.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_of_a_session_that_answered_is_left() {
    let (d, script) = answering("!child\n!init\n!report\n!hang", LONG).await;
    let client = d.client().await;
    read(&client).await;
    all_gone(&script).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_forged_that_stops_ends_the_session_under_way() {
    let (mut d, script) = answering("!child\n!init\n!hang", LONG).await;
    look(&d.client().await).await;
    let child = script.with_extension("child");
    eventually("it's under way", async || {
        let written = std::fs::read_to_string(&child).ok()?;
        (!written.is_empty()).then_some(())
    })
    .await;
    d.stop().await;
    all_gone(&script).await;
}

/// Neither the log, nor the database, nor any other file of forged's, nor
/// what it tells its clients has your account or what a session cost. With
/// the real binary, whose log has all there is to log.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_limits_are_kept_of_an_answer() {
    let odd = r#"!init
{"type":"assistant","usage_report":{"account":"me@example.com","rate_limits":{"limits":"Acme GmbH"}}}"#;
    let garbled = "me@example.com has used 4321.87654321";
    for (answer, is_read) in [
        ("!init\n!report\n!result", true),
        (odd, false),
        (garbled, false),
    ] {
        let mut d = Daemon::start([]).await;
        d.stop().await;
        let test = tempfile::tempdir().expect("the test's own folder");
        let (script, log) = (test.path().join("usage"), test.path().join("log"));
        std::fs::write(&script, answer).expect("written");
        let mut forged = tokio::process::Command::new(env!("CARGO_BIN_EXE_forged"))
            .env("FORGE_HOME", d.home.path())
            .env("FORGE_CLAUDE", env!("CARGO_BIN_EXE_forge-fake-claude"))
            .env("FORGE_FAKE_USAGE", &script)
            .env("FORGE_LOG", "trace")
            .stdout(Stdio::null())
            .stderr(File::create(&log).expect("a log"))
            .kill_on_drop(true)
            .spawn()
            .expect("start forged");
        d.answers().await;
        let client = d.client().await;
        let told = eventually("it was tried", async || {
            let said = look(&client).await;
            (said.read.is_some() || said.unread.is_some()).then_some(said)
        })
        .await;
        assert_eq!(told.read.is_some(), is_read, "{told:?}");
        drop(client);
        forged.kill().await.expect("kill forged");
        let log = std::fs::read_to_string(log).expect("the log");
        assert_eq!(log.contains("limits can't be read"), !is_read, "{log}");
        let mut kept = vec![format!("{told:?}"), log, d.stored()];
        files(d.home.path(), &mut kept);
        for text in &kept {
            for not_ours in NOT_OURS {
                assert!(!text.contains(not_ours), "{not_ours}: {text}");
            }
        }
    }
}

/// What every file under `dir` says.
fn files(dir: &Path, says: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).expect("a folder") {
        let entry = entry.expect("listed");
        match entry.file_type().expect("its kind") {
            kind if kind.is_dir() => files(&entry.path(), says),
            kind if kind.is_file() => {
                let bytes = std::fs::read(entry.path()).expect("read");
                says.push(String::from_utf8_lossy(&bytes).into_owned());
            }
            _ => {}
        }
    }
}

/// The fake `claude` starts neither session but with its own flags, so
/// neither has the other's. A bot's run goes its way while the limits are
/// read, with its own folder and Forge's tools.
#[tokio::test(flavor = "multi_thread")]
async fn a_bots_session_starts_as_before_while_the_limits_are_read() {
    let (d, script) = answering("!init\n!hang", LONG).await;
    let (client, mut notes) = d.watcher().await;
    look(&client).await;
    eventually("it's under way", async || {
        (!asked(&script).is_empty()).then_some(())
    })
    .await;
    post(&client, "all", "@developer hi").await;
    event(&mut notes, "run.completed", "run:1").await;
    let run = run_detail(&client, 1).await.run;
    assert_eq!(run.status, RunStatus::Completed);
    let request = d.fake.requests().pop().expect("the model was asked");
    assert!(!request.tools.is_empty(), "it has Forge's tools");
    let limits = asked(&script).remove(0);
    let dir = PathBuf::from(limits["dir"].as_str().expect("its folder"));
    assert_ne!(dir, d.session_dir(&run.id));
    assert_eq!(dir.file_name().expect("a name"), "limits");
    assert!(alive(&limits["pid"].to_string()), "still under way");
}

/// With the real Claude Code on your subscription, so opt-in and never part
/// of the gate (`FORGE_LIVE_CLAUDE=1 cargo test -p forged --test scenarios
/// -- --ignored --nocapture live_claude_code_says`): it takes the flags,
/// loads nothing of its own and says your limits. No model is asked.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "asks your Claude Code; see its doc comment"]
async fn live_claude_code_says_your_limits() {
    if std::env::var_os("FORGE_LIVE_CLAUDE").is_none() {
        eprintln!("skipped: set FORGE_LIVE_CLAUDE=1 to run it with your Claude Code");
        return;
    }
    let mut d = Daemon::start([]).await;
    d.real_claude = true;
    d.restart().await;
    let client = d.client().await;
    let said = eventually("an answer", async || {
        let now = look(&client).await;
        (now.read.is_some() || now.unread.is_some()).then_some(now)
    })
    .await;
    eprintln!("{said:#?}");
    assert_eq!(said.unread, None);
    assert!(said.read.is_some_and(|read| !read.limits.is_empty()));
}
