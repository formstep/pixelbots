//! Your `!` shell (spec §6.5): what you run is recorded in the channel. In a
//! bot's chat the bot sees it and reacts; anywhere else it's hidden from
//! bots until you share it. Secrets are removed from it first (spec §16.2).

use crate::harness::{Daemon, chat_seen, event, events, post};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    MessageInfo, MessageShareParams, PostResult, RpcError, ShellRecordParams, code, method,
};

const TOKEN: &str = "ghp_abcdefghijklmnopqrstuvwxyz0123456789";

async fn record(
    client: &Client,
    channel: &str,
    command: &str,
    output: &str,
    exit_code: Option<i32>,
) -> Result<PostResult, RpcError> {
    client
        .call(
            method::SHELL_RECORD,
            ShellRecordParams {
                factory: None,
                channel: channel.into(),
                command: command.into(),
                cwd: std::env::temp_dir().display().to_string(),
                output: output.into(),
                exit_code,
            },
        )
        .await
        .map_err(rpc)
}

async fn share(client: &Client, id: &str) -> Result<MessageInfo, RpcError> {
    client
        .call(
            method::MESSAGE_SHARE,
            MessageShareParams {
                factory: None,
                id: id.into(),
            },
        )
        .await
        .map_err(rpc)
}

fn rpc(e: forge::ClientError) -> RpcError {
    match e {
        forge::ClientError::Rpc(rpc) => rpc,
        other => panic!("forged went away: {other}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn shell_output_is_hidden_from_bots_until_you_share_it() {
    let d = Daemon::start([FakeTurn::text("Nothing yet."), FakeTurn::text("I see it.")]).await;
    let (client, mut notes) = d.watcher().await;

    let shot = record(&client, "all", "ls", "secret-plans.txt\n", Some(0))
        .await
        .expect("recorded");
    assert!(
        shot.runs.is_empty(),
        "outside a bot's chat it starts nothing"
    );
    let m = &shot.message;
    assert!(m.hidden());
    assert_eq!(m.author_kind, "shell");
    assert_eq!(m.text, "$ ls\nsecret-plans.txt\n[exit code 0]");

    let asked = post(&client, "all", "@developer what's in the folder?").await;
    let number = asked.runs[0].number;
    event(&mut notes, "run.completed", &format!("run:{number}")).await;
    let seen = chat_seen(&d);
    assert!(
        !seen.contains("secret-plans"),
        "the bot saw hidden output:\n{seen}"
    );

    let shared = share(&client, &m.id).await.expect("shared");
    assert!(!shared.hidden());
    let again = share(&client, &m.id).await.expect_err("only once");
    assert_eq!(again.code, code::CONFLICT, "{}", again.message);
    let asked = post(&client, "all", "@developer and now?").await;
    let number = asked.runs[0].number;
    event(&mut notes, "run.completed", &format!("run:{number}")).await;
    let seen = chat_seen(&d);
    assert!(
        seen.contains("you (shell):\n$ ls\nsecret-plans.txt"),
        "{seen}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn in_a_bot_chat_the_bot_sees_what_you_ran_and_reacts() {
    let d = Daemon::start([FakeTurn::text("The test fails on line 3.")]).await;
    let (client, mut notes) = d.watcher().await;
    let output = format!("running 1 test\nauth with {TOKEN}\ntest failed\n");
    let shot = record(&client, "@developer", "cargo test", &output, Some(101))
        .await
        .expect("recorded");
    assert!(!shot.message.hidden(), "the bot is meant to see it");
    assert_eq!(shot.runs.len(), 1, "the bot reacts");
    assert!(!shot.message.text.contains(TOKEN), "{}", shot.message.text);
    event(
        &mut notes,
        "run.completed",
        &format!("run:{}", shot.runs[0].number),
    )
    .await;

    let seen = chat_seen(&d);
    assert!(
        seen.contains("$ cargo test\nrunning 1 test\nauth with [redacted]"),
        "{seen}"
    );
    assert!(seen.contains("[exit code 101]"), "{seen}");
    assert!(!seen.contains(TOKEN));
    let log = serde_json::to_string(&events(&client).await).unwrap();
    assert!(!log.contains(TOKEN), "the log has the token");
    // What a program printed is a log, whoever ran it (spec §16.1).
    let run: forge_proto::RunDetail = client
        .call(
            method::RUN_GET,
            forge_proto::RunParams {
                factory: None,
                run: shot.runs[0].number,
            },
        )
        .await
        .expect("run.get");
    assert_eq!(run.run.taint_sources, ["shell output in developer chat"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn shell_records_are_checked() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let empty = record(&client, "all", "  ", "", Some(0))
        .await
        .expect_err("empty");
    assert_eq!(empty.code, code::INVALID_PARAMS, "{}", empty.message);
    record(&client, "nowhere", "ls", "", Some(0))
        .await
        .expect_err("no such channel");
    let killed = record(&client, "all", "sleep 100", "", None)
        .await
        .expect("recorded");
    assert_eq!(killed.message.text, "$ sleep 100\n[killed]");
    let missing = share(&client, "no-such-message")
        .await
        .expect_err("no message");
    assert_eq!(missing.code, code::NOT_FOUND, "{}", missing.message);
}
