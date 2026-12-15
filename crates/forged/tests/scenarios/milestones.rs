//! The "usable when" scenario of each milestone (spec §19), end to end
//! through the client.

use crate::harness::{Daemon, bot_toml, run_answering, run_to_end};
use forge_llm::{FakeTurn, Role};
use forge_proto::{
    ApprovalInfo, ApprovalListParams, ApprovalParams, EventRecord, FactoryParams, FactorySummary,
    GitRestoreParams, GitSnapshotsParams, GrantScope, RestoreResult, SnapshotInfo, method, notify,
};
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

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

fn command(line: &str) -> FakeTurn {
    FakeTurn::call("", "run_command", &json!({ "command": line }))
}

/// Run git as you, not as a bot.
fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("HOME", dir)
        .output()
        .expect("git runs");
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// The tool results of the model request `n`, in order.
fn results(d: &Daemon, n: usize) -> Vec<String> {
    d.fake.requests()[n]
        .messages
        .iter()
        .filter(|m| m.role == Role::Tool)
        .map(|m| m.content.clone())
        .collect()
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
        .filter_map(|a| a.permission)
        .map(|p| p.asking)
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
    assert_eq!(snaps[0].kind, "reset_hard");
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
    let id = tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            let n = notes.recv().await.expect("notification");
            if n.method == notify::EVENT {
                let e: EventRecord = serde_json::from_value(n.params).expect("an event");
                if e.kind == "approval.requested" && e.data["kind"] == "trust" {
                    return e.data["id"].as_u64().expect("an approval id");
                }
            }
        }
    })
    .await
    .expect("a trust ask");
    let ask: ApprovalInfo = client
        .call(method::APPROVAL_GET, ApprovalParams { factory: None, id })
        .await
        .expect("approval.get");
    assert_eq!(
        ask.trust.map(|t| t.path).as_deref(),
        Some("bots/developer/bot.toml")
    );
    id
}
