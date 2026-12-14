//! `run_command` (spec §8.2): every command in a line checked, argv run
//! directly in your checkout, and only listed variables passed on.

use crate::harness::{Daemon, bot_toml, run_to_end};
use forge_llm::{FakeTurn, Role};
use forge_proto::{StepKind, StepStatus};
use serde_json::json;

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
        "`rm -rf src` is never allowed for this bot (rule `rm …`); nothing was run."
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
