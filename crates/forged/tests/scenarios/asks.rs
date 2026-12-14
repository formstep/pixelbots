//! Permission asks (spec §8.4): a call the rules don't allow waits for your
//! answer, and the answer reaches exactly as far as you said.

use crate::harness::{
    Daemon, bot_toml, event, events, next_ask, post, resolve, run_answering, run_detail,
};
use forge_llm::{FakeTurn, Role};
use forge_proto::{
    ApprovalInfo, ApprovalKind, ApprovalListParams, ApprovalParams, ApprovalStatus, GrantScope,
    RunParams, RunStatus, RunSummary, code, method,
};
use serde_json::json;

fn command(line: &str) -> FakeTurn {
    FakeTurn::call(
        "",
        "run_command",
        &json!({ "command": line, "reason": "to check" }),
    )
}

/// The tool results the model was sent last, in order.
fn last_results(d: &Daemon) -> Vec<String> {
    let last = d.fake.requests().pop().expect("a request");
    last.messages
        .into_iter()
        .filter(|m| m.role == Role::Tool)
        .map(|m| m.content)
        .collect()
}

const DENIED: &str =
    "You denied this; nothing was run. Don't try it another way; ask in the chat if you need it.";

#[tokio::test(flavor = "multi_thread")]
async fn once_covers_one_call_and_an_edit_runs_instead() {
    let d = Daemon::start_with(
        [
            command("echo one"),
            command("echo one"),
            command("echo two"),
            FakeTurn::text("Done."),
        ],
        |f| {
            bot_toml(
                f,
                "developer",
                "[permissions]
commands = [{ rule = \"rm …\", mode = \"never\" }]",
            );
        },
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    forge_testkit::write(dir.path(), "src/lib.rs", "fn a() {}\n");
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let posted = post(&client, "all", "@developer look").await;
    let run = posted.runs[0].number;

    // The ask shows the parsed command, the bot's reason and the rule
    // `always` would keep.
    let first = next_ask(&mut notes).await;
    let asked: ApprovalInfo = client
        .call(
            method::APPROVAL_GET,
            ApprovalParams {
                factory: None,
                id: first,
            },
        )
        .await
        .unwrap();
    let permission = asked.permission.expect("a permission ask");
    assert_eq!(asked.kind, ApprovalKind::Permission);
    assert_eq!(asked.run, Some(run));
    assert_eq!(permission.command.as_deref(), Some("echo one"));
    assert_eq!(permission.asking, ["echo one"]);
    assert_eq!(permission.reason.as_deref(), Some("to check"));
    assert_eq!(permission.rules, ["echo one"]);
    let waiting = run_detail(&client, run).await;
    assert_eq!(waiting.run.status, RunStatus::Waiting);

    // Answer once, with the command edited.
    let answered = resolve(&client, first, GrantScope::Once, Some("echo edited"))
        .await
        .unwrap();
    assert_eq!(answered.status, ApprovalStatus::Approved);
    let again = resolve(&client, first, GrantScope::Deny, None)
        .await
        .unwrap_err();
    assert_eq!(again.code, code::CONFLICT, "an ask is answered once");

    // The same command again asks again: `once` was for that call only.
    let second = next_ask(&mut notes).await;
    assert_ne!(second, first);
    resolve(&client, second, GrantScope::Deny, None)
        .await
        .unwrap();

    // Edits that can't run or that hold a `never` are refused; the ask stays.
    let third = next_ask(&mut notes).await;
    let bad = resolve(&client, third, GrantScope::Once, Some("echo $HOME"))
        .await
        .unwrap_err();
    assert_eq!(bad.code, code::INVALID_PARAMS);
    let never = resolve(
        &client,
        third,
        GrantScope::Mac,
        Some("echo two && rm -rf src"),
    )
    .await
    .unwrap_err();
    assert_eq!(never.code, code::CONFLICT);
    assert!(never.message.contains("never allowed"), "{}", never.message);
    resolve(&client, third, GrantScope::Once, None)
        .await
        .unwrap();

    event(&mut notes, "run.completed", &format!("run:{run}")).await;
    let results = last_results(&d);
    assert_eq!(
        results,
        [
            "You changed the command before allowing it.\n$ echo edited\nedited\n[exit code 0]",
            DENIED,
            "$ echo two\ntwo\n[exit code 0]",
        ]
    );
    assert!(dir.path().join("src/lib.rs").exists());
    assert_eq!(
        decisions(&client).await,
        [
            "ask null",
            "allow \"you\"",
            "ask null",
            "deny \"you\"",
            "ask null",
            "allow \"you\""
        ]
    );
}

/// Every permission decision so far: its outcome and who decided.
async fn decisions(client: &forge::Client) -> Vec<String> {
    events(client)
        .await
        .into_iter()
        .filter(|e| e.kind == "permission.decided")
        .map(|e| {
            format!(
                "{} {}",
                e.data["outcome"].as_str().unwrap_or("?"),
                e.data["source"]
            )
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn grants_reach_only_where_they_were_given() {
    let d = Daemon::start([
        // Run 1, developer: `cat …` allowed for the run, so `cat b.txt`
        // doesn't ask.
        command("cat a.txt"),
        command("cat b.txt"),
        FakeTurn::text("1"),
        // Run 2, developer: the run grant is gone; allowed on this Mac.
        command("cat c.txt"),
        FakeTurn::text("2"),
        // Run 3, developer: your grant on this Mac applies.
        command("cat d.txt"),
        FakeTurn::text("3"),
        // Run 4, product-owner: your grant was for developer only.
        command("cat e.txt"),
        FakeTurn::text("4"),
        // Run 5, product-owner: shared with the team, as a proposal.
        command("ls"),
        FakeTurn::text("5"),
    ])
    .await;
    let dir = tempfile::tempdir().unwrap();
    for x in ["a", "b", "c", "d", "e"] {
        forge_testkit::write(dir.path(), &format!("{x}.txt"), &format!("{x}\n"));
    }
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let run = GrantScope::Run;

    run_answering(
        &client,
        &mut notes,
        "@developer a",
        &[(run, None)],
        "completed",
    )
    .await;
    assert_eq!(
        last_results(&d),
        [
            "$ cat a.txt\na\n[exit code 0]",
            "$ cat b.txt\nb\n[exit code 0]"
        ]
    );
    run_answering(
        &client,
        &mut notes,
        "@developer c",
        &[(GrantScope::Mac, None)],
        "completed",
    )
    .await;
    run_answering(&client, &mut notes, "@developer d", &[], "completed").await;
    assert_eq!(last_results(&d), ["$ cat d.txt\nd\n[exit code 0]"]);
    let local = d.home.path().join("factories/test-factory/local.toml");
    let text = std::fs::read_to_string(local).unwrap();
    assert!(
        text.contains("[[grants.developer]]") && text.contains("cat …"),
        "{text}"
    );

    run_answering(
        &client,
        &mut notes,
        "@product-owner e",
        &[(GrantScope::Deny, None)],
        "completed",
    )
    .await;
    assert_eq!(last_results(&d), [DENIED]);

    run_answering(
        &client,
        &mut notes,
        "@product-owner ls",
        &[(GrantScope::Team, None)],
        "completed",
    )
    .await;
    assert!(last_results(&d)[0].starts_with("$ ls\n"));
    let open: Vec<ApprovalInfo> = client
        .call(
            method::APPROVAL_LIST,
            ApprovalListParams {
                factory: None,
                all: false,
                limit: 50,
            },
        )
        .await
        .unwrap();
    assert_eq!(open.len(), 1, "{open:?}");
    assert_eq!(open[0].kind, ApprovalKind::Proposal);
    assert_eq!(open[0].requested_by, "product-owner");
    let text =
        std::fs::read_to_string(d.home.path().join("factories/test-factory/local.toml")).unwrap();
    assert!(
        !text.contains("product-owner"),
        "a team answer isn't a Mac grant: {text}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_policy_cap_asks_again_after_a_grant() {
    let d = Daemon::start_with(
        [
            command("head -n 1 a.txt"),
            command("head -n 1 a.txt"),
            FakeTurn::text("Done."),
        ],
        |f| {
            bot_toml(
                f,
                "developer",
                "[permissions]\ncommands = [{ rule = \"head …\", mode = \"always\" }]",
            );
            forge_testkit::write(
                f,
                "policies/caps.toml",
                "commands = [{ rule = \"head …\", mode = \"ask\" }]\n",
            );
        },
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    forge_testkit::write(dir.path(), "a.txt", "first\nsecond\n");
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;

    run_answering(
        &client,
        &mut notes,
        "@developer look",
        &[(GrantScope::Run, None), (GrantScope::Deny, None)],
        "completed",
    )
    .await;
    assert_eq!(
        last_results(&d),
        ["$ head -n 1 a.txt\nfirst\n[exit code 0]", DENIED]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ask_outlives_a_restart_and_a_cancel_closes_it() {
    let mut d = Daemon::start([
        command("echo later"),
        FakeTurn::text("Done."),
        command("echo never"),
    ])
    .await;
    let dir = tempfile::tempdir().unwrap();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer one").await;
    let first = next_ask(&mut notes).await;
    drop((client, notes));

    d.restart().await;
    let (client, mut notes) = d.watcher().await;
    let waiting = run_detail(&client, 1).await;
    assert_eq!(
        waiting.run.status,
        RunStatus::Waiting,
        "not interrupted by the restart"
    );
    resolve(&client, first, GrantScope::Once, None)
        .await
        .unwrap();
    event(&mut notes, "run.completed", "run:1").await;
    assert_eq!(last_results(&d), ["$ echo later\nlater\n[exit code 0]"]);

    post(&client, "all", "@developer two").await;
    let second = next_ask(&mut notes).await;
    let _: RunSummary = client
        .call(
            method::RUN_CANCEL,
            RunParams {
                factory: None,
                run: 2,
            },
        )
        .await
        .unwrap();
    let late = resolve(&client, second, GrantScope::Once, None)
        .await
        .unwrap_err();
    assert_eq!(late.code, code::CONFLICT);
    let closed: ApprovalInfo = client
        .call(
            method::APPROVAL_GET,
            ApprovalParams {
                factory: None,
                id: second,
            },
        )
        .await
        .unwrap();
    assert_eq!(closed.status, ApprovalStatus::Expired);
    assert_eq!(
        run_detail(&client, 2).await.run.status,
        RunStatus::Cancelled
    );
}
