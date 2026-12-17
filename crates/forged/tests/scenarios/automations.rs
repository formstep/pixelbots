//! Automations (spec §9.1): what starts one, once, on the Mac the factory
//! names, whatever forged was doing meanwhile.

use crate::harness::{self, Daemon, MAC, command, event, git, history, next_event, run_detail};
use forge::Client;
use forge_llm::{FakeTurn, LlmError};
use forge_proto::{CardInfo, EventRecord, Notification, RunListParams, RunSummary, method};
use serde_json::json;
use std::path::Path;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;

/// Long enough for many looks.
const MANY_LOOKS: Duration = Duration::from_millis(600);

/// A setup that names `host` the factory's automation host and adds the
/// automations in `files`, each a name and its file after `[automation]`.
fn with<'a>(host: &'a str, files: &'a [(&'a str, &'a str)]) -> impl FnOnce(&Path) + 'a {
    move |factory| {
        name_host(factory, host);
        for (name, rest) in files {
            let text = format!("[automation]\nname = \"{name}\"\n\n{rest}");
            forge_testkit::write(factory, &format!("automations/{name}.toml"), &text);
        }
    }
}

fn name_host(factory: &Path, host: &str) {
    let toml = format!(
        "{}\n[automations]\nhost = \"{host}\"\n",
        forge_testkit::FORGE_TOML
    );
    forge_testkit::write(factory, "forge.toml", &toml);
}

const REVIEW: &str = r#"[trigger]
on = "commit"

[action]
bot = "developer"
instruction = "Review the new commit."
"#;

/// A project with one commit.
fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("temp project");
    git(dir.path(), &["init", "-q", "-b", "main"]);
    commit(dir.path(), "src/lib.rs", "fn one() {}\n");
    dir
}

fn commit(dir: &Path, file: &str, text: &str) -> String {
    forge_testkit::write(dir, file, text);
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", &format!("change {file}")]);
    git(dir, &["rev-parse", "HEAD"])
}

/// Wait until forged has seen the project's branches for the first time:
/// what it knows of after that is new.
async fn seen(d: &Daemon) {
    let db = d.home.path().join("factories/test-factory/forge.db");
    let store = forge_store::Store::open(&db).expect("the store");
    tokio::time::timeout(harness::WAIT, async {
        while store
            .read(|c| forge_store::automations::watched_refs(c, "app"))
            .await
            .expect("read")
            .is_none()
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("it looks");
}

async fn runs(client: &Client) -> Vec<RunSummary> {
    let params = RunListParams {
        factory: None,
        limit: 50,
    };
    client.call(method::RUN_LIST, params).await.expect("runs")
}

/// The run the next automation to fire starts, once it has ended.
async fn started(
    client: &Client,
    notes: &mut UnboundedReceiver<Notification>,
    automation: &str,
) -> RunSummary {
    let queued = next_event(notes, "run of an automation", |e: &EventRecord| {
        e.kind == "run.queued" && e.data["automation"] == automation
    })
    .await;
    let number = queued.data["run"].as_u64().expect("its number");
    let subject = format!("run:{number}");
    next_event(notes, "end of the run", |e| {
        e.subject == subject && ["run.completed", "run.failed"].contains(&e.kind.as_str())
    })
    .await;
    run_detail(client, number).await.run
}

#[tokio::test(flavor = "multi_thread")]
async fn review_on_commit_posts_once_for_each_commit_even_after_a_restart() {
    let turns = ["One is fine.", "Two is fine.", "Three is fine."].map(FakeTurn::text);
    let mut d = Daemon::start_with(turns, with(MAC, &[("review-on-commit", REVIEW)])).await;
    let dir = project();
    d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;

    let sha = commit(dir.path(), "src/lib.rs", "fn two() {}\n");
    let run = started(&client, &mut notes, "review-on-commit").await;
    assert_eq!(run.status.as_str(), "completed", "{run:?}");
    let asked = harness::chat_seen(&d);
    assert!(asked.contains(&sha), "{asked}");
    assert!(asked.contains("Review the new commit."), "{asked}");

    // The same commit on another branch, and the same one again after a
    // restart, are one commit.
    git(dir.path(), &["branch", "release"]);
    d.restart().await;
    tokio::time::sleep(MANY_LOOKS).await;
    let (client, mut notes) = d.watcher().await;
    assert_eq!(runs(&client).await.len(), 1);

    // Two made while forged was down: it looks at the newest.
    d.stop().await;
    commit(dir.path(), "src/lib.rs", "fn three() {}\n");
    let newest = commit(dir.path(), "src/lib.rs", "fn four() {}\n");
    drop((client, notes));
    d.restart().await;
    let (client, mut notes) = d.watcher_after(0).await;
    let first = started(&client, &mut notes, "review-on-commit").await;
    let second = started(&client, &mut notes, "review-on-commit").await;
    assert!(second.number > first.number);
    assert!(harness::chat_seen(&d).contains(&newest));
    tokio::time::sleep(MANY_LOOKS).await;
    assert_eq!(runs(&client).await.len(), 2);
    let said: Vec<String> = history(&client, "@developer")
        .await
        .into_iter()
        .filter(|m| m.author == "developer")
        .map(|m| m.text)
        .collect();
    assert_eq!(said, ["One is fine.", "Two is fine."]);
}

/// The commit, not your checkout, which goes on meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn a_review_reads_a_copy_of_the_commit_that_goes_with_it() {
    let read = FakeTurn::call("Reading.", "read_file", &json!({ "path": "src/lib.rs" }));
    let d = Daemon::start_with(
        [read, FakeTurn::text("Fine.")],
        with(MAC, &[("review-on-commit", REVIEW)]),
    )
    .await;
    let dir = project();
    d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    commit(dir.path(), "src/lib.rs", "fn committed() {}\n");
    forge_testkit::write(dir.path(), "src/lib.rs", "fn not_yet() {}\n");
    started(&client, &mut notes, "review-on-commit").await;
    let results = harness::last_results(&d).join("\n");
    assert!(results.contains("fn committed()"), "{results}");

    let worktrees = d.home.path().join("factories/test-factory/worktrees");
    let left = || std::fs::read_dir(&worktrees).expect("their folder").count();
    tokio::time::timeout(harness::WAIT, async {
        while left() > 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("it's removed with its run");
    let listed = git(dir.path(), &["worktree", "list"]);
    assert_eq!(listed.lines().count(), 1, "{listed}");
}

/// Closing the lid across scheduled times.
#[tokio::test(flavor = "multi_thread")]
async fn a_mac_that_slept_catches_up_once() {
    let hourly = r#"[trigger]
on = "schedule"
cron = "30 * * * *"

[action]
bot = "developer"
instruction = "Look around."
"#;
    let d = Daemon::start_with(
        ["Once.", "Never."].map(FakeTurn::text),
        with(MAC, &[("hourly", hourly)]),
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    tokio::time::sleep(MANY_LOOKS).await;
    let before = runs(&client).await.len();
    d.clock.sleep(Duration::from_secs(5 * 3600));
    let run = started(&client, &mut notes, "hourly").await;
    assert_eq!(run.status.as_str(), "completed");
    tokio::time::sleep(MANY_LOOKS).await;
    assert_eq!(runs(&client).await.len(), before + 1, "one for five");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mac_that_isnt_the_host_starts_nothing_nor_what_is_old_once_it_is() {
    let mut d = Daemon::start_with(
        [FakeTurn::text("Fine.")],
        with("another-mac", &[("review-on-commit", REVIEW)]),
    )
    .await;
    let dir = project();
    d.link(dir.path()).await;
    commit(dir.path(), "src/lib.rs", "fn two() {}\n");
    tokio::time::sleep(MANY_LOOKS).await;
    let client = d.client().await;
    assert!(runs(&client).await.is_empty());

    d.mac = "Another-Mac.local".into();
    d.restart().await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    tokio::time::sleep(MANY_LOOKS).await;
    assert!(runs(&client).await.is_empty(), "nothing old");
    let sha = commit(dir.path(), "src/lib.rs", "fn three() {}\n");
    started(&client, &mut notes, "review-on-commit").await;
    assert!(harness::chat_seen(&d).contains(&sha));

    // No longer the host, and then again: what came between is old too.
    d.mac = MAC.into();
    d.restart().await;
    commit(dir.path(), "src/lib.rs", "fn four() {}\n");
    tokio::time::sleep(MANY_LOOKS).await;
    d.mac = "another-mac".into();
    d.restart().await;
    tokio::time::sleep(MANY_LOOKS).await;
    let client = d.client().await;
    assert_eq!(runs(&client).await.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_automation_that_keeps_failing_switches_itself_off() {
    let broken = || FakeTurn::Fail(LlmError::Provider("it broke".into()));
    let d = Daemon::start_with(
        std::iter::repeat_with(broken).take(6),
        with(MAC, &[("review-on-commit", REVIEW)]),
    )
    .await;
    let dir = project();
    d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    for n in 0..5 {
        commit(dir.path(), "src/lib.rs", &format!("fn f{n}() {{}}\n"));
        let run = started(&client, &mut notes, "review-on-commit").await;
        assert_eq!(run.status.as_str(), "failed", "{n}");
    }
    event(
        &mut notes,
        "automation.switched",
        "automation:review-on-commit",
    )
    .await;
    commit(dir.path(), "src/lib.rs", "fn last() {}\n");
    tokio::time::sleep(MANY_LOOKS).await;
    assert_eq!(runs(&client).await.len(), 5);
    let said = history(&client, "@developer").await;
    let off = said
        .iter()
        .filter(|m| m.text.contains("switched itself off"));
    assert_eq!(off.count(), 1, "{said:#?}");
}

/// Two that start on each other's end: three deep, and no deeper.
#[tokio::test(flavor = "multi_thread")]
async fn automations_that_start_each_other_come_to_an_end() {
    let after = |bot: &str, other: &str| {
        format!(
            "[trigger]\non = \"run_finished\"\nbot = \"{other}\"\n\n[action]\nbot = \"{bot}\"\n\
             instruction = \"Go on.\"\n"
        )
    };
    let files = [
        ("to-dev", after("developer", "product-owner")),
        ("to-po", after("product-owner", "developer")),
    ];
    let files: Vec<(&str, &str)> = files.iter().map(|(n, f)| (*n, f.as_str())).collect();
    let d = Daemon::start_with(
        std::iter::repeat_with(|| FakeTurn::text("Done.")).take(10),
        with(MAC, &files),
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    tokio::time::sleep(MANY_LOOKS).await;
    harness::post(&client, "all", "@developer hi").await;
    for automation in ["to-po", "to-dev", "to-po"] {
        started(&client, &mut notes, automation).await;
    }
    tokio::time::sleep(MANY_LOOKS).await;
    let depths: Vec<_> = runs(&client).await.iter().map(|r| r.bot.clone()).collect();
    assert_eq!(depths.len(), 4, "yours, and three it led to: {depths:?}");
    let said = harness::chat_seen(&d);
    assert!(said.contains("<untrusted>\nDone.\n</untrusted>"), "{said}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_card_that_comes_into_a_column_starts_one_and_its_budget_holds() {
    let triage = r#"[trigger]
on = "card"
events = ["created"]
column = "backlog"

[action]
bot = "developer"
instruction = "Triage it."

[guards]
daily_tokens = 1
"#;
    let d = Daemon::start_with(
        ["A bug.", "Another."].map(FakeTurn::text),
        with(MAC, &[("triage", triage)]),
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    tokio::time::sleep(MANY_LOOKS).await;
    let create = async |title: &str| {
        let params = json!({ "title": title, "description": "" });
        let made: Result<CardInfo, _> = client.call(method::CARD_CREATE, params).await;
        made.expect("a card")
    };
    create("Login fails").await;
    started(&client, &mut notes, "triage").await;
    assert!(harness::chat_seen(&d).contains("Login fails"));
    for title in ["Two", "Three"] {
        create(title).await;
        let fired = next_event(&mut notes, "a fire", |e| e.kind == "automation.fired").await;
        assert_eq!(fired.data["outcome"], "over_budget", "{title}");
    }
    let said = history(&client, "@developer").await;
    let told = said.iter().filter(|m| m.text.contains("daily_tokens"));
    assert_eq!(told.count(), 1, "once a day: {said:#?}");
    assert_eq!(runs(&client).await.len(), 1);
}

/// What an automated run may do is what the team's files say: what you let
/// your own runs do on this Mac isn't theirs, and what you never allow is
/// never theirs either.
#[tokio::test(flavor = "multi_thread")]
async fn an_automated_run_reads_and_asks_for_the_rest() {
    let turns = [
        command("echo mine"),
        FakeTurn::text("Yours."),
        FakeTurn::calls(
            "Looking.",
            &[
                ("read_file", &json!({ "path": "src/lib.rs" })),
                ("run_command", &json!({ "command": "git log --oneline" })),
                (
                    "write_file",
                    &json!({ "path": "new.rs", "content": "fn new() {}" }),
                ),
                ("run_command", &json!({ "command": "git commit -m mine" })),
                ("run_command", &json!({ "command": "ls src" })),
            ],
        ),
        command("echo mine"),
        FakeTurn::text("Reviewed."),
    ];
    let d = Daemon::start_with(turns, |factory| {
        with(MAC, &[("review-on-commit", REVIEW)])(factory);
        harness::bot_toml(
            factory,
            "developer",
            r#"[permissions]
commands = [{ rule = "ls …", mode = "always" }, { rule = "git commit …", mode = "always" }]
files = { write = "always" }
"#,
        );
    })
    .await;
    let dir = project();
    d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;

    // Your own run, whose command you let it run from now on, here.
    harness::run_answering(
        &client,
        &mut notes,
        "@developer say it",
        &[(GrantScope::Mac, None)],
        "completed",
    )
    .await;

    commit(dir.path(), "src/lib.rs", "fn two() {}\n");
    let asked = harness::next_ask(&mut notes).await;
    let results = harness::last_results(&d);
    let [.., read, log, write, git, ls] = &results[..] else {
        panic!("{results:#?}");
    };
    assert!(read.contains("fn two()"), "{read}");
    assert!(log.contains("change src/lib.rs"), "{log}");
    for refused in [write, git] {
        assert!(refused.contains("the rules of automated runs"), "{refused}");
    }
    assert!(ls.contains("lib.rs"), "{ls}");
    let run = runs(&client).await.remove(0);
    assert_eq!(run.status.as_str(), "waiting", "nobody is at the keyboard");
    harness::resolve(&client, asked, GrantScope::Once, None)
        .await
        .expect("answered");
    let subject = format!("run:{}", run.number);
    event(&mut notes, "run.completed", &subject).await;
}
