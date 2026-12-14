//! `run_command` (spec §8.2): every command in a line checked, argv run
//! directly in your checkout, and only listed variables passed on.

use crate::harness::{Daemon, bot_toml, events, run_answering};
use forge_llm::{FakeTurn, Role};
use forge_proto::{GrantScope, StepKind, StepStatus};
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

    // `cat` asks; you deny it.
    let run = run_answering(
        &client,
        &mut notes,
        "@developer look",
        &[(GrantScope::Deny, None)],
        "completed",
    )
    .await;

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
    // Forge's own git settings (spec §8.6) come on top; they're checked in
    // the git scenarios.
    let (git, env): (Vec<&str>, Vec<&str>) = env.into_iter().partition(|v| v.starts_with("GIT_"));
    assert!(git.contains(&"GIT_CONFIG_KEY_0=core.fsmonitor"), "{git:?}");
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
        "You denied this; nothing was run. Don't try it another way; ask in the chat if you \
         need it."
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
    // `head` asks even though the team allows it (a policy caps it): you
    // deny it. `cat` asks: you allow it for this run.
    run_answering(
        &client,
        &mut notes,
        "@developer look",
        &[(GrantScope::Deny, None), (GrantScope::Run, None)],
        "completed",
    )
    .await;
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
    assert!(
        results[1].starts_with("You denied this; nothing was run."),
        "the policy caps the team rule at asking: {results:?}"
    );
    assert_eq!(
        results[2],
        "`wc -l src/lib.rs` is never allowed for this bot (rule `wc …` in a factory policy); \
         nothing was run.",
        "the policy's `never` beats your grant"
    );
    assert_eq!(results[3], "$ cat src/lib.rs\nfn a() {}\n[exit code 0]");
    let granted: Vec<String> = events(&client)
        .await
        .into_iter()
        .filter(|e| e.kind == "run.granted")
        .map(|e| e.data["grant"].as_str().unwrap_or_default().to_string())
        .collect();
    assert_eq!(
        granted,
        [r#"{"kind":"command","rule":"cat src/lib.rs","mode":"always"}"#],
        "allow for this run keeps a run grant"
    );
}
