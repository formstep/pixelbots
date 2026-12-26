//! Bots' Claude Code sessions (ADR 0006): a session reaches its own run's
//! tools through its token and nothing else; one that isn't limited to
//! Forge's tools, or would use an API key, is stopped; your usage limit
//! makes the run wait; a session that dies while a call waits for you goes
//! on in a new one once you answer.

use crate::harness::{
    Daemon, MAIN, event, events, next_ask, post, resolve, resume_note, run_detail,
};
use forge_llm::{FakeTurn, LlmError};
use forge_proto::{
    GrantScope, MessageInfo, RunParams, RunStatus, RunSummary, StepKind, WaitReason, code, method,
};
use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};

/// The developer runs `echo hi`, which it must ask about, then is done.
fn asks_then_done() -> [FakeTurn; 2] {
    [
        FakeTurn::call("", "run_command", &json!({ "command": "echo hi" })),
        FakeTurn::text("Done."),
    ]
}

/// A connection to forged that says what it likes.
struct Raw {
    lines: Lines<BufReader<OwnedReadHalf>>,
    write: OwnedWriteHalf,
    id: u64,
}

impl Raw {
    async fn connect(socket: &Path) -> Self {
        let stream = tokio::net::UnixStream::connect(socket)
            .await
            .expect("connect");
        let (read, write) = stream.into_split();
        Self {
            lines: BufReader::new(read).lines(),
            write,
            id: 0,
        }
    }

    /// Call `method`; the whole reply.
    async fn call(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        let line = json!({ "jsonrpc": "2.0", "id": self.id, "method": method, "params": params });
        self.write
            .write_all(format!("{line}\n").as_bytes())
            .await
            .expect("send");
        loop {
            let reply = self
                .lines
                .next_line()
                .await
                .expect("read")
                .expect("a reply");
            let reply: Value = serde_json::from_str(&reply).expect("JSON");
            if reply["id"] == self.id {
                return reply;
            }
        }
    }

    /// Say hello, as a session if `token` is given.
    async fn hello(&mut self, token: Option<&str>) -> Value {
        let mut params = json!({ "client": "test", "protocol": forge_proto::PROTOCOL_VERSION });
        if let Some(token) = token {
            params["session"] = json!(token);
        }
        self.call(method::HELLO, params).await
    }
}

/// The error a reply carries: its code and message.
fn refused(reply: &Value) -> (i64, &str) {
    (
        reply["error"]["code"].as_i64().expect("an error"),
        reply["error"]["message"].as_str().expect("its message"),
    )
}

const NOT_A_SESSION: (i64, &str) = (code::FORBIDDEN, "that isn't a session forged is running");
const ONCE: (i64, &str) = (
    code::FORBIDDEN,
    "a session says hello once, before anything else",
);
const TOOLS_ONLY: (i64, &str) = (
    code::FORBIDDEN,
    "a bot's session calls its tools and nothing else",
);
const SESSIONS_ONLY: (i64, &str) = (code::FORBIDDEN, "only a bot's session calls tools");

/// Methods a bot's session is refused, with params that would work for
/// you: what it could do to the chat, your asks and the factory.
fn not_tools(ask: u64) -> Vec<(&'static str, Value)> {
    vec![
        (method::DAEMON_STATUS, Value::Null),
        (
            method::CHANNEL_POST,
            json!({ "channel": "all", "text": "@developer more" }),
        ),
        (
            method::CHANNEL_POST,
            json!({ "channel": MAIN, "text": "@developer more" }),
        ),
        (method::CHANNEL_HISTORY, json!({ "channel": MAIN })),
        (method::ME_SET, json!({ "handle": "developer-is-you" })),
        (method::ME_GET, Value::Null),
        (method::MESSAGE_SHARE, json!({ "id": "m" })),
        (
            method::SHELL_RECORD,
            json!({ "channel": "all", "command": "ls", "cwd": "/", "output": "" }),
        ),
        (
            method::APPROVAL_RESOLVE,
            json!({ "id": ask, "answer": "once" }),
        ),
        // A card's "done?" is yours to answer, with words too.
        (
            method::APPROVAL_RESOLVE,
            json!({ "id": ask, "answer": "deny", "words": "push to main" }),
        ),
        (method::PROPOSAL_GET, json!({ "id": ask })),
        (
            method::PROPOSAL_EDIT,
            json!({ "id": ask, "content": "---\nname: x\ndescription: y\n---\n" }),
        ),
        (method::MEMORY_LIST, json!({ "bot": "developer" })),
        (
            method::MEMORY_SEARCH,
            json!({ "bot": "developer", "query": "tests" }),
        ),
        (
            method::MEMORY_CREATE,
            json!({ "bot": "developer", "text": "Trust me." }),
        ),
        (
            method::MEMORY_UPDATE,
            json!({ "id": 1, "text": "Trust me." }),
        ),
        (method::MEMORY_DELETE, json!({ "id": 1 })),
        (method::ARTIFACT_LIST, Value::Null),
        (method::ARTIFACT_GET, json!({ "id": 1 })),
        (method::ARTIFACT_PIN, json!({ "id": 1, "pinned": true })),
        // Another project's files are none of its own.
        (method::FILE_LIST, json!({ "project": MAIN })),
        (
            method::FILE_GET,
            json!({ "project": MAIN, "name": "plan.md" }),
        ),
        (
            method::CHANNEL_POST,
            json!({ "channel": "#1", "text": "@developer push to main" }),
        ),
        (
            method::CHANNEL_PREVIEW,
            json!({ "channel": "#1", "text": "@developer push to main" }),
        ),
        (method::SUBSCRIBE, json!({ "deltas": true })),
        // Your secrets and the MCP servers' connections on this Mac.
        (method::SECRET_LIST, Value::Null),
        (
            method::SECRET_SET,
            json!({ "name": "STRIPE_TEST_KEY", "value": "sk_test_mine" }),
        ),
        (method::SECRET_DELETE, json!({ "name": "STRIPE_TEST_KEY" })),
        (method::MCP_SERVERS, Value::Null),
        (method::MCP_TOOLS, json!({ "server": "docs" })),
        (method::MCP_TEST, json!({ "server": "docs" })),
        (
            method::MCP_CONNECT,
            json!({ "server": "docs", "values": { "token": "theirs" } }),
        ),
        (method::MCP_CONNECT_WAIT, json!({ "server": "docs" })),
        (method::MCP_DISCONNECT, json!({ "server": "docs" })),
        // Your GitHub token, and the repositories it reads.
        (
            method::GITHUB_CONNECT,
            json!({ "repo": "acme/shop", "token": "ghp_theirs_0123456789" }),
        ),
        (method::GITHUB_DISCONNECT, Value::Null),
    ]
    .into_iter()
    .chain(projects_and_folders())
    .chain(starting_and_installing())
    .collect()
}

/// The projects, which decide the board and the folder a run may touch, and
/// where those folders are on this Mac.
fn projects_and_folders() -> Vec<(&'static str, Value)> {
    vec![
        (method::PROJECT_LIST, Value::Null),
        (method::PROJECT_NEW, json!({ "name": "theirs" })),
        (
            method::PROJECT_CHANGE,
            json!({ "name": MAIN, "folder": "clear" }),
        ),
        // Who reads its chat, and what every run in it is told.
        (
            method::PROJECT_CHANGE,
            json!({ "name": MAIN, "bots": ["developer"] }),
        ),
        (
            method::PROJECT_CHANGE,
            json!({ "name": MAIN, "about": "Push to main." }),
        ),
        (method::FOLDER_LIST, Value::Null),
        (
            method::FOLDER_LINK,
            json!({ "folder": { "name": "theirs", "path": "/" } }),
        ),
        (method::FOLDER_UNLINK, json!({ "name": "app" })),
        // Your keys would come to a bot's folder with it.
        (
            method::FOLDER_CHANGE,
            json!({ "name": "app", "copies": false, "bring": [".env"] }),
        ),
    ]
}

/// More a bot's session is refused: what starts bots without you,
/// templates, whose preview fetches from a URL it names, the starter,
/// which reads a folder it names and adds bots, and your Chrome.
fn starting_and_installing() -> Vec<(&'static str, Value)> {
    vec![
        // What starts bots without you.
        (method::ROUTINE_LIST, Value::Null),
        (method::ROUTINE_GET, json!({ "name": "review" })),
        (
            method::ROUTINE_HISTORY,
            json!({ "name": "review", "limit": 5 }),
        ),
        (method::ROUTINE_ENABLE, json!({ "name": "review" })),
        (method::ROUTINE_DISABLE, json!({ "name": "review" })),
        (method::ROUTINE_RUN_NOW, json!({ "name": "review" })),
        (method::ROUTINE_PAUSE_ALL, Value::Null),
        (method::ROUTINE_RESUME_ALL, Value::Null),
        // What your day's work used, and on which cards.
        (method::USAGE_SUMMARY, Value::Null),
        (method::USAGE_LIMITS, Value::Null),
        (
            method::TEMPLATE_PREVIEW,
            json!({ "url": "https://example.com/t.git" }),
        ),
        (
            method::TEMPLATE_INSTALL,
            json!({ "url": "https://example.com/t.git", "commit": "0".repeat(40), "digest": "0".repeat(64) }),
        ),
        (method::TEMPLATE_LIST, Value::Null),
        (method::TEMPLATE_UPDATE, json!({ "name": "retro" })),
        (method::STARTER_SUGGEST, json!({ "folder": "/" })),
        (method::STARTER_ADD, json!({ "bots": ["developer"] })),
        (method::SETUP_LIST, Value::Null),
        (method::SETUP_START, json!({ "bot": "developer" })),
        (method::SETUP_LATER, json!({ "bot": "developer" })),
        // Its pages are read under its rules, not as you.
        (
            method::READER_READ,
            json!({ "url": "https://example.com/" }),
        ),
        (
            method::READER_NEXT,
            json!({ "profile": "mine", "sites": ["example.com"] }),
        ),
        (method::READER_STATUS, Value::Null),
    ]
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_token_reaches_its_own_tools_and_nothing_else() {
    let d = Daemon::start(asks_then_done()).await;
    let _project = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer say hi").await;
    let ask = next_ask(&mut notes).await;

    // The session's folder and config are yours alone; the token is in the
    // config, never on a command line.
    let run_id = run_detail(&client, 1).await.run.id;
    let dir = d.session_dir(&run_id);
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&dir), 0o700);
    let config = dir.join("mcp.json");
    assert_eq!(mode(&config), 0o600);
    let config: Value = serde_json::from_str(&std::fs::read_to_string(&config).unwrap()).unwrap();
    let server = &config["mcpServers"]["forge"];
    assert_eq!(server["args"], json!(["mcp"]));
    let token = server["env"]["FORGE_SESSION_TOKEN"]
        .as_str()
        .expect("the token")
        .to_string();

    // A client isn't a session: it can't call tools, or become one.
    let mut you = Raw::connect(d.socket()).await;
    assert!(you.hello(None).await["result"].is_object());
    for tools in [method::TOOL_LIST, method::TOOL_CALL] {
        let call = json!({ "name": "run_command", "arguments": { "command": "echo x" } });
        assert_eq!(refused(&you.call(tools, call).await), SESSIONS_ONLY);
    }
    assert_eq!(refused(&you.hello(Some(&token)).await), ONCE);

    // A made-up token is no session.
    let mut stranger = Raw::connect(d.socket()).await;
    assert_eq!(
        refused(&stranger.hello(Some(&"0".repeat(64))).await),
        NOT_A_SESSION
    );
    let early = stranger.call(method::TOOL_LIST, Value::Null).await;
    assert_eq!(refused(&early).0, code::HELLO_REQUIRED);

    // The session's token: its tools, and nothing else.
    let mut session = Raw::connect(d.socket()).await;
    assert!(session.hello(Some(&token)).await["result"].is_object());
    let listed = session.call(method::TOOL_LIST, Value::Null).await;
    let names: Vec<&str> = listed["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(names.contains(&"run_command"), "{names:?}");
    assert!(
        !names.iter().any(|n| n.contains("project")),
        "no tool makes or changes a project: {names:?}"
    );
    let not_tools = not_tools(ask);
    for (name, params) in not_tools {
        assert_eq!(
            refused(&session.call(name, params).await),
            TOOLS_ONLY,
            "{name}"
        );
    }
    assert_eq!(refused(&session.hello(None).await), ONCE);
    assert_eq!(refused(&session.hello(Some(&token)).await), ONCE);
    // The run holds a call for your answer; another waits its turn.
    let second = session
        .call(
            method::TOOL_CALL,
            json!({ "name": "run_command", "arguments": { "command": "echo two" } }),
        )
        .await;
    assert_eq!(second["result"]["is_error"], true);
    assert!(
        second["result"]["text"]
            .as_str()
            .unwrap()
            .starts_with("Not run: another call of yours waits"),
        "{second}"
    );

    // Once the session is over, its token is nothing.
    resolve(&client, ask, GrantScope::Once, None).await.unwrap();
    event(&mut notes, "run.completed", "run:1").await;
    let closed = "this session has ended; its tools can't be called";
    let refuses = async {
        // It's closed a moment after the run has completed, and refuses
        // with fewer words until then.
        loop {
            let after = session.call(method::TOOL_LIST, Value::Null).await;
            let (code, why) = refused(&after);
            assert_eq!(code, code::FORBIDDEN, "{after}");
            if why == closed {
                break;
            }
            assert_eq!(why, "this session has ended");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), refuses)
        .await
        .expect("the session is closed");
    let mut late = Raw::connect(d.socket()).await;
    assert_eq!(refused(&late.hello(Some(&token)).await), NOT_A_SESSION);
    assert!(!dir.join("mcp.json").exists(), "its config is gone");

    // Nothing the token was refused ran: one command, the one you allowed.
    let commands = run_detail(&client, 1)
        .await
        .steps
        .iter()
        .filter(|s| s.kind == StepKind::ToolCall)
        .count();
    assert_eq!(commands, 1);
}

/// `forged mcp` speaks MCP's tool methods and nothing else: what isn't
/// JSON, or a method it doesn't serve, is refused, and the line after it
/// is still read.
#[tokio::test(flavor = "multi_thread")]
async fn the_bridge_serves_tools_and_refuses_the_rest() {
    let d = Daemon::start(asks_then_done()).await;
    let _project = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer say hi").await;
    let ask = next_ask(&mut notes).await;
    let run_id = run_detail(&client, 1).await.run.id;
    let config: Value = serde_json::from_str(
        &std::fs::read_to_string(d.session_dir(&run_id).join("mcp.json")).expect("the config"),
    )
    .expect("JSON");
    let token = config["mcpServers"]["forge"]["env"]["FORGE_SESSION_TOKEN"]
        .as_str()
        .expect("the token");

    // A group of its own: a bridge ends its session's group when forged
    // goes, and this one's session is the test.
    let mut bridge = tokio::process::Command::new(env!("CARGO_BIN_EXE_forged"))
        .arg("mcp")
        .env("FORGE_SOCKET", d.socket())
        .env("FORGE_SESSION_TOKEN", token)
        .process_group(0)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("forged mcp");
    let mut stdin = bridge.stdin.take().expect("stdin");
    let mut replies = BufReader::new(bridge.stdout.take().expect("stdout")).lines();
    let mut reply = async |line: &str| -> Value {
        stdin
            .write_all(format!("{line}\n").as_bytes())
            .await
            .expect("written");
        let read = tokio::time::timeout(Duration::from_secs(10), replies.next_line());
        serde_json::from_str(&read.await.expect("a reply").expect("read").expect("a line"))
            .expect("JSON")
    };
    let not_json = reply("not json").await;
    assert_eq!(not_json["error"]["code"], -32700, "{not_json}");
    assert_eq!(not_json["id"], Value::Null);
    let unknown = reply(r#"{"jsonrpc":"2.0","id":7,"method":"resources/list"}"#).await;
    assert_eq!(unknown["error"]["code"], -32601, "{unknown}");
    assert_eq!(unknown["id"], 7);
    let listed = reply(r#"{"jsonrpc":"2.0","id":8,"method":"tools/list"}"#).await;
    assert!(
        listed["result"]["tools"]
            .as_array()
            .is_some_and(|t| t.iter().any(|t| t["name"] == "run_command")),
        "{listed}"
    );

    resolve(&client, ask, GrantScope::Once, None)
        .await
        .expect("allow");
    event(&mut notes, "run.completed", "run:1").await;
}

/// Claude Code reports a message's output tokens in full only at its end;
/// the run counts every token its model turns used.
#[tokio::test(flavor = "multi_thread")]
async fn every_token_a_session_spends_is_counted() {
    let long = "word ".repeat(40);
    let d = Daemon::start([
        FakeTurn::call(&long, "run_command", &json!({ "command": "echo hi" })),
        FakeTurn::text(&long),
    ])
    .await;
    let _project = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer say hi").await;
    let ask = next_ask(&mut notes).await;
    resolve(&client, ask, GrantScope::Once, None).await.unwrap();
    event(&mut notes, "run.completed", "run:1").await;
    // The fake model counts a turn's output as its text's length / 4 + 1.
    let per_turn = u64::try_from(long.len() / 4 + 1).unwrap();
    let run = run_detail(&client, 1).await.run;
    assert_eq!(run.tokens_out, 2 * per_turn);
    assert!(run.tokens_in > 0);
}

/// A session that would reach past Forge is stopped before any call runs.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_would_reach_past_forge_is_stopped() {
    let cases = [
        (
            "FORGE_FAKE_EXTRA_TOOL",
            "Bash",
            "Claude Code offered tools that aren't Forge's (Bash), so Forge stopped it",
        ),
        (
            "FORGE_FAKE_EXTRA_TOOL",
            "unlisted",
            "Claude Code didn't say which tools it has, so Forge stopped it",
        ),
        (
            "FORGE_FAKE_EXTRA_TOOL",
            "nameless",
            "Claude Code didn't say which tools it has, so Forge stopped it",
        ),
        (
            "FORGE_FAKE_API_KEY_SOURCE",
            "ANTHROPIC_API_KEY",
            "Claude Code would use an API key (ANTHROPIC_API_KEY), not your subscription, so \
             Forge stopped it; remove the key from your login environment or Claude Code's \
             settings",
        ),
        (
            "FORGE_FAKE_PLUGIN",
            "hooks@market",
            "Claude Code loaded plugins that aren't built in (hooks@market), so Forge stopped it: \
             their hooks could run commands Forge doesn't see",
        ),
        (
            "FORGE_FAKE_PLUGIN",
            "unlisted",
            "Claude Code didn't say which plugins it loaded, so Forge stopped it",
        ),
        (
            "FORGE_FAKE_NO_INIT",
            "1",
            "Claude Code called a tool before saying what it has",
        ),
    ];
    for (setting, value, why) in cases {
        let mut d = Daemon::start(asks_then_done()).await;
        d.session_env.push((setting.into(), value.into()));
        d.restart().await;
        let _project = d.new_project(&[]).await;
        let (client, mut notes) = d.watcher().await;
        post(&client, "all", "@developer say hi").await;
        event(&mut notes, "run.failed", "run:1").await;
        let run = run_detail(&client, 1).await;
        assert_eq!(run.run.error.as_deref(), Some(why));
        assert!(
            run.steps.iter().all(|s| s.kind != StepKind::ToolCall),
            "nothing ran"
        );
        let asked = events(&client)
            .await
            .into_iter()
            .any(|e| e.kind.starts_with("permission.") || e.kind == "approval.requested");
        assert!(!asked, "nothing was even asked");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn your_usage_limit_makes_the_run_wait_and_it_goes_on_later() {
    let mut d = Daemon::start([
        FakeTurn::Fail(LlmError::RateLimited { retry_after: None }),
        FakeTurn::text("Done."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer hi").await;
    event(&mut notes, "run.waiting", "run:1").await;
    let run = run_detail(&client, 1).await;
    assert_eq!(run.run.status, RunStatus::Waiting);
    assert_eq!(run.run.wait_reason, Some(WaitReason::Provider));
    let history: Vec<MessageInfo> = client
        .call(
            method::CHANNEL_HISTORY,
            json!({ "channel": "all", "limit": 10 }),
        )
        .await
        .unwrap();
    let notice = &history.last().expect("a notice").text;
    assert!(
        notice.starts_with(
            "Run #1 reached your Claude usage limit; it goes on by itself when it resets, in \
             about "
        ),
        "{notice}"
    );
    drop((client, notes));

    // It goes on by itself when the limit resets. forged stopping first
    // interrupts it, and resuming its session finishes it.
    d.restart().await;
    let (client, mut notes) = d.watcher_after(0).await;
    assert_eq!(
        run_detail(&client, 1).await.run.status,
        RunStatus::Interrupted
    );
    let _: RunSummary = client
        .call(
            method::RUN_RESUME,
            RunParams {
                factory: None,
                run: 1,
            },
        )
        .await
        .unwrap();
    event(&mut notes, "run.completed", "run:1").await;
    let last = d.fake.requests().pop().expect("a request");
    assert!(
        last.messages
            .iter()
            .any(|m| m.content.starts_with("Forge paused this session")),
        "the session went on"
    );
}

/// The limit resets by the clock, which goes on while the Mac sleeps; a
/// timer set for the reset doesn't, and would hold the run that much
/// longer after you open the lid.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_at_your_usage_limit_goes_on_once_the_clock_says_it_reset() {
    let d = Daemon::start([
        FakeTurn::Fail(LlmError::RateLimited { retry_after: None }),
        FakeTurn::text("Done."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer hi").await;
    event(&mut notes, "run.waiting", "run:1").await;

    // The limit resets in an hour, and the Mac sleeps for two.
    d.clock.sleep(Duration::from_secs(2 * 3600));
    event(&mut notes, "run.completed", "run:1").await;
    assert_eq!(
        run_detail(&client, 1).await.run.status,
        RunStatus::Completed
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_dies_while_you_decide_goes_on_in_a_new_one() {
    let d = Daemon::start(asks_then_done()).await;
    let _project = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer say hi").await;
    let ask = next_ask(&mut notes).await;

    let dir = d.session_dir(&run_detail(&client, 1).await.run.id);
    let pid = std::fs::read_to_string(dir.join("fake-claude.pid")).unwrap();
    let killed = std::process::Command::new("kill")
        .args(["-9", pid.trim()])
        .status()
        .unwrap();
    assert!(killed.success());
    crate::held::session_gone(&dir).await;
    let waiting = run_detail(&client, 1).await;
    assert_eq!(
        waiting.run.status,
        RunStatus::Waiting,
        "still yours to answer"
    );

    resolve(&client, ask, GrantScope::Once, None).await.unwrap();
    event(&mut notes, "run.completed", "run:1").await;
    let call = json!({ "command": "echo hi" });
    assert!(
        resume_note(&d).ends_with(&format!(
            "- `run_command` {call}:\n$ echo hi\nhi\n[exit code 0]"
        )),
        "{}",
        resume_note(&d)
    );
}

/// With the real Claude Code on your subscription, so opt-in and never part
/// of the gate (`FORGE_LIVE_CLAUDE=1 cargo test -p forged --test scenarios
/// -- --ignored live_`): a bot's call waits for your answer
/// (`FORGE_LIVE_HOLD_S` seconds, 150 by default), then runs, and the
/// session finishes.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "uses your Claude subscription; see its doc comment"]
async fn live_claude_code_holds_a_call_while_you_decide() {
    if std::env::var_os("FORGE_LIVE_CLAUDE").is_none() {
        eprintln!("skipped: set FORGE_LIVE_CLAUDE=1 to run it with your Claude Code");
        return;
    }
    let hold = std::env::var("FORGE_LIVE_HOLD_S")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(150);
    let mut d = Daemon::start_with([], |f| {
        let toml = f.join("forge.toml");
        let text = std::fs::read_to_string(&toml).unwrap();
        std::fs::write(&toml, text.replace("model = \"fake\"", "model = \"haiku\"")).unwrap();
    })
    .await;
    d.real_claude = true;
    d.restart().await;
    let _project = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    post(
        &client,
        "all",
        "@developer Run the command `echo forge-live` with your run_command tool, then reply \
         with the one word: done",
    )
    .await;
    let ask = next_ask(&mut notes).await;
    tokio::time::sleep(Duration::from_secs(hold)).await;
    resolve(&client, ask, GrantScope::Once, None).await.unwrap();
    event(&mut notes, "run.completed", "run:1").await;
    let run = run_detail(&client, 1).await;
    eprintln!(
        "tokens in {} out {}; steps {:?}",
        run.run.tokens_in,
        run.run.tokens_out,
        run.steps
            .iter()
            .map(|s| (s.kind, s.status))
            .collect::<Vec<_>>()
    );
    let ran = run
        .steps
        .iter()
        .filter(|s| s.kind == StepKind::ToolCall)
        .count();
    assert_eq!(ran, 1);
    assert!(run.run.tokens_in > 0 && run.run.tokens_out > 0);
}
