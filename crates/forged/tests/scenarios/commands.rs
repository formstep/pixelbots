//! `run_command` (spec §8.2): every command in a line checked, argv run
//! directly in your checkout, and only listed variables passed on.

use crate::harness::{Daemon, bot_toml, event, run_to_end};
use forge_llm::{FakeTurn, Role};
use forge_proto::{RunParams, StepKind, StepStatus, method};
use serde_json::json;
use std::fmt::Write as _;

fn command(line: &str) -> FakeTurn {
    FakeTurn::call("", "run_command", &json!({ "command": line }))
}

#[tokio::test(flavor = "multi_thread")]
async fn commands_run_in_your_checkout_and_every_part_is_checked() {
    let d = Daemon::start_with(
        [
            command("ls src"),
            command("env"),
            command("ls && rm -rf src"),
            command("cat src/lib.rs > copy.rs"),
            FakeTurn::text("Done."),
        ],
        |f| {
            bot_toml(
                f,
                "developer",
                r#"[permissions]
env = ["EXTRA"]
commands = [
  { rule = "ls …", mode = "always" },
  { rule = "env", mode = "always" },
  { rule = "rm …", mode = "never" },
]"#,
            );
        },
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    forge_testkit::write(dir.path(), "src/lib.rs", "fn a() {}\n");
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;

    let run = run_to_end(&client, &mut notes, "@developer look", "completed").await;

    let last = d.fake.requests().pop().unwrap();
    let results: Vec<&str> = last
        .messages
        .iter()
        .filter(|m| m.role == Role::Tool)
        .map(|m| m.content.as_str())
        .collect();
    assert_eq!(results[0], "$ ls src\nlib.rs\n[exit code 0]");

    let mut env: Vec<&str> = results[1].lines().skip(1).collect();
    env.pop();
    env.sort_unstable();
    let home = format!("HOME={}", d.home.path().display());
    assert_eq!(
        env,
        ["CI=1", "EXTRA=listed", home.as_str(), "PATH=/usr/bin:/bin"],
        "the key in your environment never reaches a command"
    );

    assert_eq!(
        results[2],
        "`rm -rf src` is never allowed for this bot (rule `rm …` in the bot's bot.toml); \
         nothing was run."
    );
    assert_eq!(
        results[3],
        "This bot isn't allowed to run `cat src/lib.rs` without permission; nothing was run."
    );
    assert!(dir.path().join("src/lib.rs").exists());
    assert!(!dir.path().join("copy.rs").exists());

    let commands: Vec<StepStatus> = run
        .steps
        .iter()
        .filter(|s| s.kind == StepKind::ToolCall)
        .map(|s| s.status)
        .collect();
    assert_eq!(
        commands,
        [
            StepStatus::Finished,
            StepStatus::Finished,
            StepStatus::Failed,
            StepStatus::Failed
        ]
    );
    assert_eq!(run.steps[1].summary.as_deref(), Some("run_command ls src"));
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

#[tokio::test(flavor = "multi_thread")]
async fn grants_add_up_and_policies_cap_them() {
    let mut d = Daemon::start_with(
        [
            command("echo granted"),
            command("head -n 1 src/lib.rs"),
            command("wc -l src/lib.rs"),
            command("cat src/lib.rs"),
            FakeTurn::text("Done."),
            FakeTurn::text("Done again."),
        ],
        |f| {
            bot_toml(
                f,
                "developer",
                r#"[permissions]
commands = [{ rule = "head …", mode = "always" }]
files = { read = "always", write = "always", delete = "always" }"#,
            );
            forge_testkit::write(
                f,
                "policies/caps.toml",
                r#"commands = [
  { rule = "head …", mode = "ask" },
  { rule = "wc …", mode = "never" },
]
files = { delete = "never" }
"#,
            );
        },
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    forge_testkit::write(dir.path(), "src/lib.rs", "fn a() {}\n");
    d.link(dir.path()).await;

    // Personal grants live in local.toml on this Mac.
    d.stop().await;
    let local = d.home.path().join("factories/test-factory/local.toml");
    let mut text = std::fs::read_to_string(&local).unwrap();
    for rule in ["echo …", "wc …"] {
        writeln!(
            text,
            "\n[[grants.developer]]\nkind = \"command\"\nrule = \"{rule}\"\nmode = \"always\""
        )
        .unwrap();
    }
    std::fs::write(&local, text).unwrap();
    d.restart().await;

    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer look", "completed").await;
    let tools: Vec<String> = d.fake.requests()[0]
        .tools
        .iter()
        .map(|t| t.name.clone())
        .collect();
    assert!(
        !tools.contains(&"delete_file".to_string()),
        "a policy's `never` hides the tool: {tools:?}"
    );
    let results = last_results(&d);
    assert_eq!(results[0], "$ echo granted\ngranted\n[exit code 0]");
    assert_eq!(
        results[1],
        "This bot isn't allowed to run `head -n 1 src/lib.rs` without permission; nothing was run.",
        "the policy caps the team rule at asking"
    );
    assert_eq!(
        results[2],
        "`wc -l src/lib.rs` is never allowed for this bot (rule `wc …` in a factory policy); \
         nothing was run.",
        "the policy's `never` beats your grant"
    );
    assert!(results[3].starts_with("This bot isn't allowed to run `cat src/lib.rs`"));
    drop((client, notes));

    // A run grant: rewind the run to its `cat` call, allow `cat` for this
    // run, and let it resume.
    d.stop().await;
    let after = allow_for_the_run(&d.store(), "cat …").await;
    d.restart().await;
    let (client, mut notes) = d.watcher_after(after).await;
    let _: serde_json::Value = client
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
    let results = last_results(&d);
    assert_eq!(results[3], "$ cat src/lib.rs\nfn a() {}\n[exit code 0]");
}

/// Take back run 1's last call and its answer, as if forged stopped before
/// running it, and give the run a grant. Returns the last event's seq.
async fn allow_for_the_run(store: &forge_store::Store, rule: &str) -> i64 {
    let grant = json!({ "kind": "command", "rule": rule, "mode": "always" }).to_string();
    store
        .write(0, move |tx| {
            let c = tx.conn();
            let run_id: String =
                c.query_row("SELECT id FROM runs WHERE number = 1", [], |r| r.get(0))?;
            let calls_at: i64 = c.query_row(
                "SELECT MAX(seq) FROM run_messages WHERE run_id = ?1 AND tool_calls IS NOT NULL",
                [&run_id],
                |r| r.get(0),
            )?;
            let last_call: i64 = c.query_row(
                "SELECT MAX(n) FROM run_steps WHERE run_id = ?1 AND kind = 'tool_call'",
                [&run_id],
                |r| r.get(0),
            )?;
            c.execute(
                "DELETE FROM run_messages WHERE run_id = ?1 AND seq > ?2",
                (run_id.as_str(), calls_at),
            )?;
            c.execute(
                "DELETE FROM run_steps WHERE run_id = ?1 AND n >= ?2",
                (run_id.as_str(), last_call),
            )?;
            c.execute(
                "UPDATE runs SET status = 'running', finished_at = NULL WHERE id = ?1",
                [&run_id],
            )?;
            forge_store::run_grants::add(tx, &run_id, "run:1", &grant)?;
            let last: i64 = tx
                .conn()
                .query_row("SELECT MAX(seq) FROM events", [], |r| r.get(0))?;
            Ok(last)
        })
        .await
        .expect("rewind the run")
        .0
}
