//! `run_command` (spec §8.2): every command in a line checked, argv run
//! directly in your checkout, and only listed variables passed on.

use crate::harness::{Daemon, bot_toml, command, events, last_results, run_answering};
use forge_llm::FakeTurn;
use forge_proto::{ApprovalKind, GrantScope, Keep, StepKind, StepStatus};
use std::fmt::Write as _;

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

    let results = last_results(&d);
    assert_eq!(results[0], "$ ls src\nlib.rs\n[exit code 0]");

    let mut env: Vec<&str> = results[1].lines().skip(1).collect();
    env.pop();
    env.sort_unstable();
    // Forge's own git settings (spec §8.6) come on top; they're checked in
    // the git scenarios.
    let (git, env): (Vec<&str>, Vec<&str>) = env.into_iter().partition(|v| v.starts_with("GIT_"));
    assert!(git.contains(&"GIT_CONFIG_KEY_1=core.fsmonitor"), "{git:?}");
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

#[tokio::test(flavor = "multi_thread")]
async fn grants_add_up_and_policies_cap_them() {
    let mut d = Daemon::start_with(
        [
            command("echo granted"),
            command("head -n 1 src/lib.rs"),
            command("wc -l src/lib.rs"),
            command("cat src/lib.rs"),
            // The policy's `never` hides the tool; a model may call it anyway.
            FakeTurn::call(
                "",
                "delete_file",
                &serde_json::json!({ "path": "src/lib.rs" }),
            ),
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
    assert_eq!(
        results[4],
        "This bot may never delete files (set in a factory policy)."
    );
    assert!(
        dir.path().join("src/lib.rs").exists(),
        "nothing was deleted"
    );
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

/// A project with `src/lib.rs`, linked; the bot has `echo …` always and
/// these file modes.
async fn echoing(turns: Vec<FakeTurn>, files: &str) -> (Daemon, tempfile::TempDir) {
    let files = files.to_string();
    let d = Daemon::start_with(turns, move |f| {
        bot_toml(
            f,
            "developer",
            &format!("[permissions]\ncommands = [{{ rule = \"echo …\", mode = \"always\" }}]\nfiles = {files}"),
        );
    })
    .await;
    let dir = tempfile::tempdir().expect("a folder");
    forge_testkit::write(dir.path(), "src/lib.rs", "fn mine() {}\n");
    d.link(dir.path()).await;
    (d, dir)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_redirect_writes_only_as_the_file_rules_say() {
    let (d, dir) = echoing(
        vec![command("echo gone > src/lib.rs"), FakeTurn::text("Done.")],
        "{ read = \"always\", write = \"never\" }",
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    run_answering(&client, &mut notes, "@developer go", &[], "completed").await;
    assert_eq!(
        last_results(&d)[0],
        "`> src/lib.rs` writes a file, and this bot may never write files \
         (set in the bot's bot.toml); nothing was run."
    );
    let kept = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert_eq!(kept, "fn mine() {}\n");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_redirect_never_overwrites_a_file_the_bot_hasnt_read() {
    let (d, dir) = echoing(
        vec![
            command("echo gone > src/lib.rs"),
            command("echo gone >> src/lib.rs"),
            command("echo new > notes.txt"),
            FakeTurn::text("Done."),
        ],
        "{ read = \"always\", write = \"always\" }",
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    run_answering(&client, &mut notes, "@developer go", &[], "completed").await;
    let results = last_results(&d);
    for (i, arrow) in [">", ">>"].into_iter().enumerate() {
        assert_eq!(
            results[i],
            format!(
                "`> src/lib.rs`: `src/lib.rs` exists and you haven't read it; read it first. \
                 Nothing was run."
            ),
            "{arrow}"
        );
    }
    let kept = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert_eq!(kept, "fn mine() {}\n");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("notes.txt")).unwrap(),
        "new\n",
        "a new file is written"
    );
}

/// The folder an ask shows is the one its redirect's file is written in.
#[tokio::test(flavor = "multi_thread")]
async fn a_redirect_writes_in_the_folder_its_ask_shows() {
    let (d, dir) = echoing(
        vec![
            FakeTurn::call(
                "",
                "run_command",
                &serde_json::json!({ "command": "echo new > Cargo.toml", "cwd": "src" }),
            ),
            FakeTurn::text("Done."),
        ],
        "{ read = \"always\", write = \"ask\" }",
    )
    .await;
    forge_testkit::write(dir.path(), "Cargo.toml", "yours\n");
    let (client, mut notes) = d.watcher().await;
    crate::harness::post(&client, "all", "@developer go").await;
    let shown = crate::harness::next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    let target = &crate::harness::permission(&shown).target;
    let forge_proto::AskTarget::Command { cwd, .. } = target else {
        panic!("a command ask: {target:?}");
    };
    let folder = std::path::PathBuf::from(cwd);
    assert!(folder.ends_with("src"), "{cwd}");
    crate::harness::resolve(&client, shown.id, GrantScope::Once, None)
        .await
        .expect("allowed once");
    crate::harness::event(&mut notes, "run.completed", "run:1").await;
    let held = |at: &std::path::Path| std::fs::read_to_string(at.join("Cargo.toml"));
    assert_eq!(held(&folder).expect("written"), "new\n");
    assert_eq!(held(dir.path()).expect("yours"), "yours\n");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_redirect_the_file_rules_ask_about_is_allowed_once() {
    let (d, dir) = echoing(
        vec![command("echo new > notes.txt"), FakeTurn::text("Done.")],
        "{ read = \"always\", write = \"ask\" }",
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    crate::harness::post(&client, "all", "@developer go").await;
    let shown = crate::harness::next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    assert_eq!(
        crate::harness::permission(&shown).keep,
        Keep::OnlyOnce(
            "a redirect in it writes a file, which this bot's file rules ask about each time"
                .into()
        )
    );
    crate::harness::resolve(&client, shown.id, GrantScope::Once, None)
        .await
        .unwrap();
    crate::harness::event(&mut notes, "run.completed", "run:1").await;
    assert_eq!(
        std::fs::read_to_string(dir.path().join("notes.txt")).unwrap(),
        "new\n"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_never_covers_its_program_in_every_spelling_the_disk_takes() {
    // APFS takes `ſ` (U+017F) for `s`: `ſh` runs `/bin/sh`.
    let d = Daemon::start_with(
        [
            command("SH -c 'echo a > a.txt'"),
            command("\u{17F}h -c 'echo b > b.txt'"),
            command("/bin/\u{17F}H -c 'echo c > c.txt'"),
            FakeTurn::text("Done."),
        ],
        |f| {
            bot_toml(
                f,
                "developer",
                r#"[permissions]
commands = [{ rule = "sh …", mode = "never" }]"#,
            );
        },
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    // Refused without asking: the run goes to its end by itself.
    crate::harness::run_to_end(&client, &mut notes, "@developer go", "completed").await;
    let results = last_results(&d);
    for (result, file) in results.iter().zip(["a.txt", "b.txt", "c.txt"]) {
        assert!(result.contains("never"), "{result}");
        assert!(!root.join(file).exists(), "{file}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_named_besides_ascii_is_refused_without_asking() {
    // APFS takes `ß` for `ss` and `ﬁ` for `fi`: `ßh` runs `/usr/bin/ssh`.
    let programs = ["\u{DF}h", "/usr/bin/\u{DF}h", "\u{FB01}nd"];
    let d = Daemon::start_with(
        [
            command("\u{DF}h -V"),
            command("/usr/bin/\u{DF}h -V"),
            command("\u{FB01}nd . -name a.txt -delete"),
            FakeTurn::text("Done."),
        ],
        |f| {
            bot_toml(
                f,
                "developer",
                r#"[permissions]
commands = [
  { rule = "ssh …", mode = "never" },
  { rule = "find …", mode = "never" },
  { rule = "ßh …", mode = "always" },
]"#,
            );
        },
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    forge_testkit::write(dir.path(), "a.txt", "kept\n");
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    // Refused without asking: the run goes to its end by itself.
    crate::harness::run_to_end(&client, &mut notes, "@developer go", "completed").await;
    let results = last_results(&d);
    for (result, program) in results.iter().zip(programs) {
        assert_eq!(
            *result,
            format!(
                "`{program}` is refused: Forge never runs a program whose name isn't ASCII, \
                 since a Mac's disk takes some other letters for ASCII ones (`ß` for `ss`); \
                 nothing was run."
            )
        );
    }
    assert!(root.join("a.txt").exists(), "nothing was deleted");
}
