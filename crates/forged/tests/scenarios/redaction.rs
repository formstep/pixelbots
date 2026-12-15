//! Redaction (spec §16.2): secrets in command output and tool results never
//! reach the model, the chat or the log, and an ask never shows or keeps
//! one.

use crate::harness::{Daemon, bot_toml, events, next_ask, post, resolve, run_to_end};
use forge_llm::{FakeTurn, Role};
use forge_proto::{ApprovalInfo, ApprovalListParams, ApprovalParams, GrantScope, code, method};
use serde_json::json;

const TOKEN: &str = "ghp_abcdefghijklmnopqrstuvwxyz0123456789";
/// The key the harness puts in your login environment.
const LOGIN_KEY: &str = "xai-not-for-commands";
const DOTENV: &str = "database-password-42";

fn command(line: &str) -> FakeTurn {
    FakeTurn::call("", "run_command", &json!({ "command": line }))
}

/// Everything the model was sent last, as one text.
fn sent(d: &Daemon) -> String {
    let last = d.fake.requests().pop().expect("a request");
    last.messages
        .into_iter()
        .filter(|m| m.role == Role::Tool)
        .map(|m| m.content)
        .collect::<Vec<_>>()
        .join("\n---\n")
}

#[tokio::test(flavor = "multi_thread")]
async fn secrets_never_reach_the_model_the_chat_or_the_log() {
    let d = Daemon::start_with(
        [
            command("cat .env"),
            FakeTurn::call("", "read_file", &json!({ "path": "notes.txt" })),
            command("cat notes.txt"),
            FakeTurn::text("Read them."),
        ],
        |f| {
            bot_toml(
                f,
                "developer",
                "[permissions]\ncommands = [{ rule = \"cat …\", mode = \"always\" }]\n\
                 files = { read = \"always\" }",
            );
        },
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    forge_testkit::write(dir.path(), ".env", &format!("DB_PASSWORD={DOTENV}\n"));
    forge_testkit::write(
        dir.path(),
        "notes.txt",
        &format!("token {TOKEN}\nkey {LOGIN_KEY}\npassword {DOTENV}\n"),
    );
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer look", "completed").await;

    let seen = sent(&d);
    assert!(seen.contains("DB_PASSWORD=[redacted]"), "{seen}");
    assert!(seen.contains("token [redacted]"), "{seen}");
    for secret in [TOKEN, LOGIN_KEY, DOTENV] {
        assert!(!seen.contains(secret), "the model saw {secret}:\n{seen}");
    }
    let log = serde_json::to_string(&events(&client).await).unwrap();
    for secret in [TOKEN, LOGIN_KEY, DOTENV] {
        assert!(!log.contains(secret), "the log has {secret}");
    }
    let db = std::fs::read(d.home.path().join("factories/test-factory/forge.db")).unwrap();
    let db = String::from_utf8_lossy(&db);
    for secret in [TOKEN, LOGIN_KEY, DOTENV] {
        assert!(!db.contains(secret), "the database kept {secret}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ask_never_shows_or_keeps_a_secret() {
    let line = format!("curl -H {TOKEN} -u admin:{DOTENV} https://example.com");
    let d = Daemon::start([command(&line), FakeTurn::text("Done.")]).await;
    let dir = tempfile::tempdir().unwrap();
    forge_testkit::write(dir.path(), ".env", &format!("DB_PASSWORD={DOTENV}\n"));
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer fetch").await;
    let asked = next_ask(&mut notes).await;

    let shown: ApprovalInfo = client
        .call(
            method::APPROVAL_GET,
            ApprovalParams {
                factory: None,
                id: asked,
            },
        )
        .await
        .unwrap();
    let listed: Vec<ApprovalInfo> = client
        .call(
            method::APPROVAL_LIST,
            ApprovalListParams {
                factory: None,
                all: true,
                limit: 10,
            },
        )
        .await
        .unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].permission, shown.permission, "listed as shown");
    let ask = shown.permission.unwrap();
    assert_eq!(
        ask.command.as_deref(),
        Some("curl -H [redacted] -u admin:[redacted] https://example.com")
    );
    assert!(ask.rules.is_empty());
    assert!(
        ask.only_once
            .as_deref()
            .is_some_and(|why| why.contains("looks like a secret")),
        "{:?}",
        ask.only_once
    );
    for keep in [GrantScope::Run, GrantScope::Mac, GrantScope::Team] {
        let refused = resolve(&client, asked, keep, None).await.unwrap_err();
        assert_eq!(refused.code, code::CONFLICT);
        for secret in [TOKEN, DOTENV] {
            assert!(!refused.message.contains(secret), "{}", refused.message);
        }
    }
    resolve(&client, asked, GrantScope::Deny, None)
        .await
        .unwrap();
    crate::harness::event(&mut notes, "run.completed", "run:1").await;
    let leaks: Vec<String> = events(&client)
        .await
        .into_iter()
        .filter(|e| {
            [TOKEN, DOTENV]
                .iter()
                .any(|s| e.data.to_string().contains(s))
        })
        .map(|e| format!("{} {}", e.kind, e.data))
        .collect();
    assert!(leaks.is_empty(), "the log has the token: {leaks:#?}");
}
