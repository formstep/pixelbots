//! The "usable when" scenario of each milestone (spec §19), end to end
//! through the client.

use crate::harness::{
    Daemon, bot_toml, command, git, next_ask_of, run_answering, run_to_end, tool_results, trust,
};
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalInfo, ApprovalKind, ApprovalListParams, Ask, FactoryParams, FactorySummary,
    GitRestoreParams, GitSnapshotsParams, GrantScope, HistoryParams, MessageInfo, RestoreResult,
    SecretSetParams, SnapshotInfo, SnapshotKind, method,
};
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

const FAILING: &str = "pub fn add(a: i32, b: i32) -> i32 {\n    a - b\n}\n";
const FIXED: &str = "pub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n";

/// Stands in for `cargo test` so the scenario builds nothing: the crate's
/// one test passes once `src/lib.rs` adds.
const CARGO: &str = r"#!/bin/sh
if grep -q 'a + b' src/lib.rs; then
  printf 'test adds ... ok\n\ntest result: ok. 1 passed; 0 failed\n'
else
  printf 'test adds ... FAILED\n\ntest result: FAILED. 0 passed; 1 failed\n'
  exit 101
fi
";

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// The tool results of the model request `n`, in order.
fn results(d: &Daemon, n: usize) -> Vec<String> {
    tool_results(&d.fake.requests()[n].messages)
}

async fn approvals(client: &forge::Client) -> Vec<ApprovalInfo> {
    client
        .call(
            method::APPROVAL_LIST,
            ApprovalListParams {
                factory: None,
                all: true,
                limit: 100,
            },
        )
        .await
        .expect("approval.list")
}

/// The daemon for M1: developer may read and write files and use git;
/// `cargo` is the stand-in; the checkout is a repo whose one test fails,
/// with a folder `x` in it.
async fn m1_daemon() -> (Daemon, tempfile::TempDir, std::path::PathBuf) {
    let mut d = Daemon::start_with(
        [
            // Run 1: fix the failing test.
            command("cargo test"),
            FakeTurn::call("", "read_file", &json!({ "path": "src/lib.rs" })),
            FakeTurn::call(
                "",
                "write_file",
                &json!({ "path": "src/lib.rs", "content": FIXED }),
            ),
            command("cargo test"),
            command("cargo test && rm -rf x"),
            FakeTurn::text("Fixed: add adds."),
            // Run 2: clean up, a little too hard.
            command("rm -rf x"),
            command("git reset --hard"),
            FakeTurn::text("Reset."),
            // Run 3: after you trusted the edited bot.toml.
            command("rm -rf x"),
            FakeTurn::text("Removed."),
        ],
        |f| {
            bot_toml(
                f,
                "developer",
                "[permissions]\nfiles = { read = \"always\", write = \"always\" }\n\
                 git = { read = \"always\", write = \"always\", push = \"always\", hooks = \"never\" }",
            );
        },
    )
    .await;
    let bin = d.home.path().join("bin");
    std::fs::create_dir_all(&bin).expect("a bin folder");
    std::fs::write(bin.join("cargo"), CARGO).expect("cargo");
    std::fs::set_permissions(bin.join("cargo"), std::fs::Permissions::from_mode(0o755))
        .expect("executable");
    // Your login environment, with the stand-in `cargo`, is read at start.
    d.restart().await;

    let dir = tempfile::tempdir().expect("a checkout");
    git(dir.path(), &["init", "-q", "-b", "main"]);
    git(dir.path(), &["config", "user.name", "You"]);
    git(dir.path(), &["config", "user.email", "you@example.com"]);
    forge_testkit::write(dir.path(), "src/lib.rs", FAILING);
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-qm", "add, wrong"]);
    forge_testkit::write(dir.path(), "x/keep.txt", "not for deleting\n");
    let root = d.link(dir.path()).await;
    (d, dir, root)
}

/// M1: bots that change code safely. developer fixes a failing test in
/// your checkout after one ask for `cargo test`; `cargo test && rm -rf x`
/// is refused; a `bot.toml` edited by a command isn't applied until you
/// confirm; a bot's `reset --hard` can be restored.
#[tokio::test(flavor = "multi_thread")]
async fn m1_bots_change_code_safely() {
    let (d, _checkout, root) = m1_daemon().await;
    let (client, mut notes) = d.watcher().await;

    // developer fixes the failing test after one ask for `cargo test`
    // (allowed for the run); `cargo test && rm -rf x` asks about `rm` alone
    // and, denied, runs nothing.
    run_answering(
        &client,
        &mut notes,
        "@developer the tests fail; fix them",
        &[(GrantScope::Run, None), (GrantScope::Deny, None)],
        "completed",
    )
    .await;
    assert_eq!(read(&root.join("src/lib.rs")), FIXED);
    let asks: Vec<Vec<String>> = approvals(&client)
        .await
        .into_iter()
        .rev()
        .filter_map(|a| match a.ask {
            Ask::Permission(p) => match p.target {
                forge_proto::AskTarget::Command { asking, .. } => Some(asking),
                forge_proto::AskTarget::File { .. }
                | forge_proto::AskTarget::Card { .. }
                | forge_proto::AskTarget::Comment { .. }
                | forge_proto::AskTarget::Tool { .. } => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(
        asks,
        [vec!["cargo test".to_string()], vec!["rm -rf x".to_string()]]
    );
    let run1 = results(&d, 5);
    assert!(
        run1[0].contains("test result: FAILED") && run1[0].ends_with("[exit code 101]"),
        "{run1:?}"
    );
    assert!(
        run1[3].contains("test result: ok") && run1[3].ends_with("[exit code 0]"),
        "the second `cargo test` didn't ask: {run1:?}"
    );
    assert!(
        run1[4].starts_with("You denied this; nothing was run."),
        "{run1:?}"
    );
    assert!(
        root.join("x/keep.txt").exists(),
        "`cargo test &&` carried no `rm`"
    );

    // A command outside Forge lets developer remove anything.
    edit_outside_forge(&d, &client).await;
    let trust = trust_ask(&client, &mut notes).await;

    // Not applied: `rm` still asks. The bot's `reset --hard` throws the fix
    // away.
    run_answering(
        &client,
        &mut notes,
        "@developer clean up",
        &[(GrantScope::Deny, None)],
        "completed",
    )
    .await;
    assert!(root.join("x/keep.txt").exists());
    assert_eq!(read(&root.join("src/lib.rs")), FAILING, "the reset ran");

    // You restore it.
    let snaps: Vec<SnapshotInfo> = client
        .call(
            method::GIT_SNAPSHOTS,
            GitSnapshotsParams {
                factory: None,
                limit: 10,
            },
        )
        .await
        .expect("git.snapshots");
    assert_eq!(snaps[0].kind, SnapshotKind::ResetHard);
    let _: RestoreResult = client
        .call(
            method::GIT_RESTORE,
            GitRestoreParams {
                factory: None,
                id: snaps[0].id,
            },
        )
        .await
        .expect("git.restore");
    assert_eq!(read(&root.join("src/lib.rs")), FIXED, "the fix is back");

    // Once you confirm the edit, it applies.
    crate::harness::resolve(&client, trust, GrantScope::Once, None)
        .await
        .expect("trusted");
    run_to_end(&client, &mut notes, "@developer remove x", "completed").await;
    assert!(!root.join("x").exists(), "the confirmed rule applies");
}

/// Give developer `rm` for good with a command, as anything but Forge
/// could, and have forged load the factory again.
async fn edit_outside_forge(d: &Daemon, client: &forge::Client) {
    let edited = Command::new("sh")
        .args([
            "-c",
            "printf 'commands = [{ rule = \"rm …\", mode = \"always\" }]\\n' \
             >> bots/developer/bot.toml",
        ])
        .current_dir(d.factory_path())
        .status()
        .expect("sh runs");
    assert!(edited.success());
    let _: FactorySummary = client
        .call(method::FACTORY_RELOAD, FactoryParams { factory: None })
        .await
        .expect("factory.reload");
}

/// Wait for the next trust ask; its id.
async fn trust_ask(
    client: &forge::Client,
    notes: &mut tokio::sync::mpsc::UnboundedReceiver<forge_proto::Notification>,
) -> u64 {
    let ask = next_ask_of(client, notes, ApprovalKind::Trust).await;
    assert_eq!(trust(&ask).path, "bots/developer/bot.toml");
    ask.id
}

/// Stands in for `npm test`: the checkout test passes with the Stripe test
/// key, and prints it, as a careless test would.
const NPM: &str = r#"#!/bin/sh
if [ "$1" = test ] && [ -n "$STRIPE_TEST_KEY" ]; then
  printf 'checkout charges a card with %s ... ok\n1 passing\n' "$STRIPE_TEST_KEY"
else
  printf 'checkout: no STRIPE_TEST_KEY\n0 passing, 1 failing\n'
  exit 1
fi
"#;

/// The Stripe test key you set on the Secrets page.
const STRIPE_KEY: &str = "sk_test_51ForgeMilestoneThreeKeyValue";

/// qa, who may run `npm test` and is granted the key for it alone.
const QA: &str = r#"[bot]
id = "qa"
name = "QA"

[model]
model = "opus"

[permissions]
commands = [{ rule = "npm test", mode = "always" }]
secrets = [{ name = "STRIPE_TEST_KEY", commands = ["npm test"] }]
"#;

/// M3 (its secrets part): qa's `npm test` gets `STRIPE_TEST_KEY` while the
/// run's model, chat and journal show only its name. Its browser part is
/// `browser::qa_screenshots_a_page_at_two_widths_and_reads_them_and_eval_asks_first`,
/// and its remote OAuth part
/// `mcp_connect::a_remote_oauth_server_stays_signed_in_across_restarts`.
#[tokio::test(flavor = "multi_thread")]
async fn m3_qas_npm_test_gets_its_secret_while_only_its_name_shows() {
    let mut d = Daemon::start_with(
        [command("npm test"), FakeTurn::text("Checkout passes.")],
        |f| {
            forge_testkit::write(f, "bots/qa/bot.toml", QA);
            forge_testkit::write(f, "bots/qa/system.md", "Test it.");
        },
    )
    .await;
    let bin = d.home.path().join("bin");
    std::fs::create_dir_all(&bin).expect("a bin folder");
    std::fs::write(bin.join("npm"), NPM).expect("npm");
    std::fs::set_permissions(bin.join("npm"), std::fs::Permissions::from_mode(0o755))
        .expect("executable");
    d.restart().await;
    let dir = tempfile::tempdir().expect("a checkout");
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let set = SecretSetParams {
        factory: None,
        name: "STRIPE_TEST_KEY".into(),
        value: STRIPE_KEY.into(),
    };
    let _: serde_json::Value = client
        .call(method::SECRET_SET, set)
        .await
        .expect("secret.set");

    let run = run_to_end(&client, &mut notes, "@qa run the tests", "completed").await;
    assert_eq!(
        results(&d, 1),
        ["$ npm test\ncheckout charges a card with [redacted] ... ok\n1 passing\n[exit code 0]"],
        "the test got it; the model sees only that it's there"
    );
    let step = run
        .steps
        .iter()
        .find(|s| s.tool.as_deref() == Some("run_command"))
        .expect("the command's step");
    assert_eq!(step.secrets, ["STRIPE_TEST_KEY"], "the journal names it");

    let model = serde_json::to_string(&d.fake.requests()).expect("requests");
    let chat: Vec<MessageInfo> = client
        .call(
            method::CHANNEL_HISTORY,
            HistoryParams {
                factory: None,
                channel: "all".into(),
                before: None,
                limit: 200,
            },
        )
        .await
        .expect("channel.history");
    let chat = serde_json::to_string(&chat).expect("chat");
    let journal = serde_json::to_string(&run).expect("journal");
    let database = d.stored();
    assert!(
        database.contains("Checkout passes."),
        "its latest writes too"
    );
    for (what, text) in [
        ("model", &model),
        ("chat", &chat),
        ("journal", &journal),
        ("database", &database),
    ] {
        assert!(!text.contains(STRIPE_KEY), "the {what} has it");
    }
    assert!(chat.contains("Checkout passes."), "{chat}");
}
