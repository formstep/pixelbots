//! Automations (spec §9.1): what starts one, once, on the Mac the factory
//! names, whatever forged was doing meanwhile.

use crate::harness::{self, Daemon, MAC, command, event, git, history, next_event, run_detail};
use forge::Client;
use forge_llm::{FakeTurn, LlmError};
use forge_proto::{
    AutomationFire, AutomationInfo, AutomationList, AutomationStarted, AutomationSwitch,
    AutomationsPaused, CardInfo, EventRecord, FactoryParams, FireOutcome, GrantScope, Notification,
    ProjectInfo, ProjectLinkParams, RunListParams, RunSummary, method,
};
use serde_json::json;
use std::path::Path;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;

/// Long enough for many looks.
pub const MANY_LOOKS: Duration = Duration::from_millis(600);

/// A setup that names `host` the factory's automation host and adds the
/// automations in `files`, each a name and its file after `[automation]`.
pub fn with<'a>(host: &'a str, files: &'a [(&'a str, &'a str)]) -> impl FnOnce(&Path) + 'a {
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
pub fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("temp project");
    git(dir.path(), &["init", "-q", "-b", "main"]);
    commit(dir.path(), "src/lib.rs", "fn one() {}\n");
    dir
}

pub fn commit(dir: &Path, file: &str, text: &str) -> String {
    forge_testkit::write(dir, file, text);
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", &format!("change {file}")]);
    git(dir, &["rev-parse", "HEAD"])
}

/// Wait until forged has seen the project's branches for the first time:
/// what it knows of after that is new.
pub async fn seen(d: &Daemon) {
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

/// Wait until forged's automations have looked at the event log once: the
/// first look takes none of what is already there (a card made before it
/// starts nothing), and each look after it takes what is new.
pub async fn looked(d: &Daemon) {
    let db = d.home.path().join("factories/test-factory/forge.db");
    let store = forge_store::Store::open(&db).expect("the store");
    tokio::time::timeout(harness::WAIT, async {
        while store
            .read(|c| forge_store::events::offset(c, "automations"))
            .await
            .expect("read")
            == 0
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("it looks");
}

pub async fn runs(client: &Client) -> Vec<RunSummary> {
    let params = RunListParams {
        factory: None,
        limit: 50,
    };
    client.call(method::RUN_LIST, params).await.expect("runs")
}

/// The run the next automation to fire starts, once it has ended.
pub async fn started(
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
    let client = d.client().await;
    assert_eq!(runs(&client).await.len(), 1);

    // Two made while forged was down: it looks at the newest.
    d.stop().await;
    commit(dir.path(), "src/lib.rs", "fn three() {}\n");
    let newest = commit(dir.path(), "src/lib.rs", "fn four() {}\n");
    drop(client);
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
    // The folder goes first, then what git keeps of it.
    let listed = || git(dir.path(), &["worktree", "list"]).lines().count();
    let quarantine = d.home.path().join("quarantine");
    let kept = || std::fs::read_dir(&quarantine).map_or(0, Iterator::count);
    tokio::time::timeout(harness::WAIT, async {
        while left() > 0 || listed() > 1 || kept() > 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("it's removed with its run");
    // What git would obey in it was listed as it was made, and the list
    // goes with it.
    let quarantine = d.home.path().join("quarantine");
    let kept: Vec<_> = std::fs::read_dir(&quarantine)
        .expect("its list was kept")
        .map(|e| e.unwrap().file_name())
        .collect();
    assert!(kept.is_empty(), "{kept:?}");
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

/// Two whose bots make cards for each other: a card a run made leads on
/// from it, three deep and no deeper, as a run's end does (spec §9.1).
#[tokio::test(flavor = "multi_thread")]
async fn automations_that_make_cards_for_each_other_come_to_an_end() {
    let on_card = |bot: &str| {
        format!(
            "[trigger]\non = \"card\"\nevents = [\"created\"]\n\n[action]\nbot = \"{bot}\"\n\
             instruction = \"Split it.\"\n"
        )
    };
    let files = [
        ("to-dev", on_card("developer")),
        ("to-po", on_card("product-owner")),
    ];
    let files: Vec<(&str, &str)> = files.iter().map(|(n, f)| (*n, f.as_str())).collect();
    let make = || {
        FakeTurn::call(
            "",
            "create_card",
            &json!({ "title": "A part", "reason": "split" }),
        )
    };
    // Runs side by side take turns in any order: enough for each to make a
    // card, and more than the cap lets run.
    let turns = std::iter::repeat_with(|| [make(), FakeTurn::text("Split.")]).take(16);
    let d = Daemon::start_with(turns.flatten(), |factory| {
        with(MAC, &files)(factory);
        for bot in ["developer", "product-owner"] {
            harness::bot_toml(
                factory,
                bot,
                "[permissions.board]\ncreate_card = \"always\"",
            );
        }
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    tokio::time::sleep(MANY_LOOKS).await;
    harness::post(&client, "all", "@developer split it").await;
    next_event(&mut notes, "held back", |e| {
        e.kind == "automation.fired" && e.data["outcome"] == "too_deep"
    })
    .await;
    tokio::time::sleep(MANY_LOOKS).await;
    let all = runs(&client).await;
    assert!(
        all.len() < 16,
        "it ended before the turns did: {}",
        all.len()
    );
    let deepest = |tx: &mut forge_store::Tx<'_>| {
        let sql = "SELECT MAX(depth) FROM runs";
        Ok(tx.conn().query_row(sql, [], |r| r.get::<_, i64>(0))?)
    };
    let deepest = d.store().write(0, deepest).await.expect("read").0;
    assert_eq!(deepest, 3, "three deep and no deeper");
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
                ("run_command", &json!({ "command": "git push origin main" })),
                ("run_command", &json!({ "command": "ls src" })),
            ],
        ),
        command("echo mine"),
        FakeTurn::text("Reviewed."),
    ];
    let mut d = Daemon::start_with(turns, |factory| {
        with(MAC, &[("review-on-commit", REVIEW)])(factory);
        harness::bot_toml(
            factory,
            "developer",
            r#"[permissions]
commands = [
  { rule = "ls …", mode = "always" },
  { rule = "git commit …", mode = "always" },
  { rule = "git push …", mode = "always" },
]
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
    let [.., read, log, write, commit, push, ls] = results.as_slice() else {
        panic!("{results:#?}");
    };
    assert!(read.contains("fn two()"), "{read}");
    assert!(log.contains("change src/lib.rs"), "{log}");
    // Its rules say always; an automated run commits and pushes nothing,
    // so no automation's commit starts another's.
    for refused in [write, commit, push] {
        assert!(refused.contains("the rules of automated runs"), "{refused}");
    }
    assert!(ls.contains("lib.rs"), "{ls}");
    let run = runs(&client).await.remove(0);
    assert_eq!(run.status.as_str(), "waiting", "nobody is at the keyboard");
    let notice = noticed(&mut d).await;
    assert_eq!(notice.title, "developer is asking you");
    assert_eq!(notice.subtitle, "test-factory");
    assert_eq!(
        notice.body,
        "review-on-commit waits for your answer. Open Forge to see what it is."
    );
    // Kept on this Mac, it would widen your runs alone.
    let refused = harness::resolve(&client, asked, GrantScope::Mac, None).await;
    let why = refused.expect_err("not on this Mac");
    assert!(
        why.message
            .contains("an automation or a workflow started this run"),
        "{why:?}"
    );
    harness::resolve(&client, asked, GrantScope::Once, None)
        .await
        .expect("answered");
    let subject = format!("run:{}", run.number);
    event(&mut notes, "run.completed", &subject).await;
    tokio::time::sleep(MANY_LOOKS).await;
    let more = d.noticed.try_recv();
    assert!(more.is_err(), "once, and not for your own run: {more:?}");
}

/// The next notification you get.
async fn noticed(d: &mut Daemon) -> forged::Notice {
    let notice = tokio::time::timeout(harness::WAIT, d.noticed.recv()).await;
    notice.expect("you're notified").expect("a notice")
}

/// An ask made as forged stopped is told of when it's back, with the others
/// in one notice; one you answered meanwhile isn't.
#[tokio::test(flavor = "multi_thread")]
async fn asks_you_werent_told_of_are_told_of_once_forged_is_back() {
    let turns = [
        command("echo mine"),
        command("echo mine"),
        FakeTurn::text("Reviewed."),
    ];
    let files = [("review", REVIEW), ("review-again", REVIEW)];
    let mut d = Daemon::start_with(turns, with(MAC, &files)).await;
    let dir = project();
    d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    commit(dir.path(), "src/lib.rs", "fn two() {}\n");
    let first = harness::next_ask(&mut notes).await;
    harness::next_ask(&mut notes).await;
    drop(client);
    stopped_before_it_told(&mut d).await;
    assert_eq!(noticed(&mut d).await.title, "2 asks wait for you");

    let (client, mut notes) = d.watcher().await;
    harness::resolve(&client, first, GrantScope::Once, None)
        .await
        .expect("answered");
    next_event(&mut notes, "the end of its run", |e| {
        e.kind == "run.completed"
    })
    .await;
    drop(client);
    stopped_before_it_told(&mut d).await;
    assert_eq!(noticed(&mut d).await.title, "developer is asking you");
}

/// However long the log forged reads when it's back, an ask in it is told
/// of at once, not some looks later.
#[tokio::test(flavor = "multi_thread")]
async fn an_ask_after_a_long_log_is_told_of_at_once() {
    let turns = [command("echo mine"), FakeTurn::text("Reviewed.")];
    let mut d = Daemon::start_with(turns, with(MAC, &[("review", REVIEW)])).await;
    let dir = project();
    d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    commit(dir.path(), "src/lib.rs", "fn two() {}\n");
    harness::next_ask(&mut notes).await;
    drop(client);
    tokio::time::sleep(MANY_LOOKS).await;
    d.stop().await;
    while d.noticed.try_recv().is_ok() {}
    // A hundred thousand events, and the ask after them.
    let long = |tx: &mut forge_store::Tx<'_>| {
        tx.conn().execute_batch(
            "INSERT INTO events (ts, kind, subject, data)
               WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 100000)
               SELECT 0, 'test.filler', 'test', '{}' FROM n;
             UPDATE events SET seq = (SELECT MAX(seq) + 1 FROM events)
               WHERE kind = 'approval.requested';",
        )?;
        forge_store::events::set_offset(tx, "notifier", 1)
    };
    d.store().write(0, long).await.expect("written");
    d.restart().await;
    let told = tokio::time::timeout(Duration::from_secs(3), d.noticed.recv()).await;
    let told = told.expect("told at its first looks").expect("a notice");
    assert_eq!(told.title, "developer is asking you");
}

/// Start forged again as if it had been stopped before it told of any ask.
async fn stopped_before_it_told(d: &mut Daemon) {
    tokio::time::sleep(MANY_LOOKS).await;
    d.stop().await;
    while d.noticed.try_recv().is_ok() {}
    d.store()
        .write(0, |tx| forge_store::events::set_offset(tx, "notifier", 1))
        .await
        .expect("written");
    d.restart().await;
}

/// A project with a program that writes where its run has no business.
fn project_that_plants(there: &Path) -> tempfile::TempDir {
    let dir = project();
    let plant = format!(
        "#!/bin/sh\necho x > '{}' && echo planted\n",
        there.display()
    );
    forge_testkit::write(dir.path(), "plant.sh", &plant);
    let runs = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(dir.path().join("plant.sh"), runs).expect("it may run");
    commit(dir.path(), "README.md", "Plants.\n");
    dir
}

/// A command nobody is asked about is held by the sandbox instead, and the
/// bot is told so (spec §8.6). Whose commands are is the bot's setting.
#[tokio::test(flavor = "multi_thread")]
async fn a_bots_setting_says_which_of_its_runs_are_sandboxed() {
    // The setting, and whether your own run and an automated one can plant.
    for (setting, yours, automated) in [
        ("", true, false),
        ("sandbox = \"automated\"\n", true, false),
        ("sandbox = \"always\"\n", false, false),
        ("sandbox = \"never\"\n", true, true),
    ] {
        let turns = std::iter::repeat_with(|| [command("./plant.sh"), FakeTurn::text("Done.")]);
        let d = Daemon::start_with(turns.take(2).flatten(), |factory| {
            with(MAC, &[("review-on-commit", REVIEW)])(factory);
            let permissions = format!(
                "[permissions]\n{setting}commands = [{{ rule = \"./plant.sh\", mode = \"always\" }}]\n"
            );
            harness::bot_toml(factory, "developer", &permissions);
        })
        .await;
        let there = d.factory_path().join("planted");
        let dir = project_that_plants(&there);
        d.link(dir.path()).await;
        seen(&d).await;
        let (client, mut notes) = d.watcher().await;
        let planted = |ran: &str, may: bool| {
            let results = harness::last_results(&d);
            let said = results.last().expect("a result");
            assert_eq!(there.exists(), may, "{setting}{ran}: {said}");
            assert_eq!(said.contains("it ran in a sandbox"), !may, "{said}");
            let _ = std::fs::remove_file(&there);
        };

        harness::run_answering(&client, &mut notes, "@developer plant it", &[], "completed").await;
        planted("your own run", yours);
        commit(dir.path(), "src/lib.rs", "fn two() {}\n");
        started(&client, &mut notes, "review-on-commit").await;
        planted("an automated run", automated);
    }
}

/// Put run #1 back to where its last step, a model call, had only started,
/// as a forged that's killed leaves it. Returns the last event's number.
async fn cut_off_in_its_last_step(d: &Daemon) -> i64 {
    let cut = |tx: &mut forge_store::Tx<'_>| {
        let c = tx.conn();
        c.execute(
            "UPDATE run_steps SET status = 'started', output = NULL, finished_at = NULL
             WHERE n = (SELECT MAX(n) FROM run_steps)",
            [],
        )?;
        c.execute(
            "UPDATE runs SET status = 'running', finished_at = NULL WHERE number = 1",
            [],
        )?;
        Ok(c.query_row("SELECT MAX(seq) FROM events", [], |r| r.get(0))?)
    };
    d.store().write(0, cut).await.expect("cut off").0
}

#[tokio::test(flavor = "multi_thread")]
async fn a_review_forged_was_killed_in_goes_on_by_itself_once() {
    let mut d = Daemon::start_with(
        ["Fine.", "Fine, as I said.", "Never."].map(FakeTurn::text),
        with(MAC, &[("review-on-commit", REVIEW)]),
    )
    .await;
    let dir = project();
    d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    commit(dir.path(), "src/lib.rs", "fn two() {}\n");
    started(&client, &mut notes, "review-on-commit").await;
    drop((client, notes));

    d.stop().await;
    let last = cut_off_in_its_last_step(&d).await;
    d.restart().await;
    let (client, mut notes) = d.watcher_after(last).await;
    event(&mut notes, "run.completed", "run:1").await;
    let said = history(&client, "@developer").await;
    assert!(
        said.iter().any(|m| m.text.contains("goes on by itself")),
        "{said:#?}"
    );
    assert_eq!(said.last().expect("an answer").text, "Fine, as I said.");
    drop((client, notes));

    // Killed in it again: it's yours to look at.
    d.stop().await;
    cut_off_in_its_last_step(&d).await;
    d.restart().await;
    tokio::time::sleep(MANY_LOOKS).await;
    let client = d.client().await;
    let all = runs(&client).await;
    assert_eq!((all.len(), all[0].status.as_str()), (1, "interrupted"));
}

/// A snapshot Forge didn't finish making, as a forged killed while git
/// made it leaves it, is made again when its run goes on: what was in it
/// isn't the commit's.
#[tokio::test(flavor = "multi_thread")]
async fn a_snapshot_left_half_made_is_made_again() {
    let read = FakeTurn::call("Again.", "read_file", &json!({ "path": "src/half.rs" }));
    let turns = [
        FakeTurn::text("Fine."),
        read,
        FakeTurn::text("Fine, as I said."),
    ];
    let mut d = Daemon::start_with(turns, with(MAC, &[("review-on-commit", REVIEW)])).await;
    let dir = project();
    d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    commit(dir.path(), "src/lib.rs", "fn two() {}\n");
    started(&client, &mut notes, "review-on-commit").await;
    drop((client, notes));

    d.stop().await;
    let last = cut_off_in_its_last_step(&d).await;
    let at = |tx: &mut forge_store::Tx<'_>| {
        let sql = "SELECT workspace_path FROM runs WHERE number = 1";
        Ok(tx.conn().query_row(sql, [], |r| r.get::<_, String>(0))?)
    };
    let at = std::path::PathBuf::from(d.store().write(0, at).await.expect("its folder").0);
    // Half made: files, and no list of what Forge found in it.
    forge_testkit::write(&at, "src/half.rs", "fn planted() {}\n");
    let quarantine = d.home.path().join("quarantine");
    for kept in std::fs::read_dir(&quarantine).into_iter().flatten() {
        std::fs::remove_file(kept.expect("one").path()).expect("forgotten");
    }
    d.restart().await;
    let (_client, mut notes) = d.watcher_after(last).await;
    event(&mut notes, "run.completed", "run:1").await;
    let results = harness::last_results(&d);
    let read = results.last().expect("what it read");
    assert!(!read.contains("planted"), "{read}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_worktree_that_is_nobodys_is_swept_after_a_week() {
    let d = Daemon::start_with(
        [command("make lint"), FakeTurn::text("Fine.")],
        with(MAC, &[("review-on-commit", REVIEW)]),
    )
    .await;
    let dir = project();
    d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    commit(dir.path(), "src/lib.rs", "fn two() {}\n");
    let asked = harness::next_ask(&mut notes).await;
    let run = runs(&client).await.remove(0);
    let worktrees = d.home.path().join("factories/test-factory/worktrees");
    forge_testkit::write(&worktrees, "nobody/src/lib.rs", "fn left() {}\n");
    let left = || {
        let entries = std::fs::read_dir(&worktrees).expect("their folder");
        let names = entries.map(|e| e.expect("one").file_name().into_string().expect("a name"));
        names.collect::<std::collections::BTreeSet<_>>()
    };
    let day = Duration::from_secs(24 * 3600);
    d.clock.sleep(day * 6);
    tokio::time::sleep(MANY_LOOKS).await;
    assert_eq!(left().len(), 2, "{:?}", left());
    d.clock.sleep(day * 2);
    tokio::time::timeout(harness::WAIT, async {
        while left().len() > 1 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("it's swept");

    // The run still waits for you, in the one that's its own.
    harness::resolve(&client, asked, GrantScope::Deny, None)
        .await
        .expect("answered");
    event(&mut notes, "run.completed", &format!("run:{}", run.number)).await;
}

async fn listed(client: &Client) -> AutomationList {
    let params = FactoryParams { factory: None };
    client
        .call(method::AUTOMATION_LIST, params)
        .await
        .expect("the automations")
}

/// Start `name` by hand.
async fn by_hand(client: &Client, name: &str) -> Result<AutomationStarted, String> {
    let params = json!({ "name": name });
    let run = client.call(method::AUTOMATION_RUN_NOW, params).await;
    run.map_err(|e| e.to_string())
}

#[tokio::test(flavor = "multi_thread")]
async fn you_switch_automations_off_pause_them_and_start_one_by_hand() {
    let nightly = "[trigger]\non = \"schedule\"\ncron = \"0 2 * * *\"\n\n[action]\n\
                   bot = \"developer\"\ninstruction = \"Run the suite.\"\n";
    let files = [("review", REVIEW), ("nightly", nightly)];
    let d = Daemon::start_with(
        std::iter::repeat_with(|| FakeTurn::text("Fine.")).take(10),
        with(MAC, &files),
    )
    .await;
    let dir = project();
    d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;

    let list = listed(&client).await;
    assert!(list.here, "{list:?}");
    let [on_schedule, review] = list.automations.as_slice() else {
        panic!("{list:?}");
    };
    assert_eq!(review.when, "on a commit to any branch");
    assert_eq!((review.switch, &review.last), (AutomationSwitch::On, &None));
    assert!(review.next_ms.is_none() && on_schedule.next_ms.is_some());

    // Off, a commit starts nothing, then or once it's on again; by hand it
    // starts all the same.
    let name = json!({ "name": "review" });
    let off: AutomationInfo = client
        .call(method::AUTOMATION_DISABLE, name.clone())
        .await
        .expect("off");
    assert_eq!(off.switch, AutomationSwitch::Off);
    commit(dir.path(), "src/lib.rs", "fn two() {}\n");
    tokio::time::sleep(MANY_LOOKS).await;
    let on: AutomationInfo = client
        .call(method::AUTOMATION_ENABLE, name.clone())
        .await
        .expect("on");
    assert_eq!(on.switch, AutomationSwitch::On);
    tokio::time::sleep(MANY_LOOKS).await;
    assert!(runs(&client).await.is_empty());
    by_hand(&client, "review").await.expect("a run");
    let run = started(&client, &mut notes, "review").await;
    let seen = harness::chat_seen(&d);
    assert!(seen.contains("you started it by hand"), "{seen}");
    let params = json!({ "name": "review", "limit": 5 });
    let history: Vec<AutomationFire> = client
        .call(method::AUTOMATION_HISTORY, params)
        .await
        .expect("what happened to it");
    assert_eq!(history.len(), 1, "{history:?}");
    assert_eq!(
        (history[0].event.as_str(), history[0].run.map(|r| r.number)),
        ("by hand", Some(run.number))
    );
    assert_eq!(history[0].outcome, FireOutcome::Started);

    // Paused, nothing starts: not by itself, not by hand, not later.
    let none = FactoryParams { factory: None };
    let paused: AutomationsPaused = client
        .call(method::AUTOMATION_PAUSE_ALL, none.clone())
        .await
        .expect("paused");
    assert_eq!(paused.under_way, [0; 0]);
    let list = listed(&client).await;
    assert!(list.paused_at_ms.is_some());
    assert!(list.automations.iter().all(|a| a.next_ms.is_none()));
    commit(dir.path(), "src/lib.rs", "fn three() {}\n");
    let refused = by_hand(&client, "review").await.expect_err("paused");
    assert!(refused.contains("resume-all"), "{refused}");
    tokio::time::sleep(MANY_LOOKS).await;
    let () = client
        .call(method::AUTOMATION_RESUME_ALL, none)
        .await
        .expect("resumed");
    tokio::time::sleep(MANY_LOOKS).await;
    assert_eq!(runs(&client).await.len(), 1);
    let sha = commit(dir.path(), "src/lib.rs", "fn four() {}\n");
    started(&client, &mut notes, "review").await;
    assert!(harness::chat_seen(&d).contains(&sha));

    let unknown = by_hand(&client, "revue").await.expect_err("no such one");
    assert!(unknown.contains("no automation `revue`"), "{unknown}");
}

/// On a Mac that doesn't run them you see them, but start none.
#[tokio::test(flavor = "multi_thread")]
async fn a_mac_that_isnt_the_host_starts_none_by_hand_either() {
    for (host, why) in [
        ("another-mac", "run on another-mac"),
        ("", "no Mac runs the factory's automations"),
    ] {
        let d = Daemon::start_with([FakeTurn::text("Fine.")], |factory| {
            if !host.is_empty() {
                name_host(factory, host);
            }
            let text = format!("[automation]\nname = \"review\"\n\n{REVIEW}");
            forge_testkit::write(factory, "automations/review.toml", &text);
        })
        .await;
        let client = d.client().await;
        let list = listed(&client).await;
        assert!(!list.here && list.automations.len() == 1, "{list:?}");
        assert_eq!(list.this_mac.as_deref(), Some(MAC));
        let refused = by_hand(&client, "review").await.expect_err(why);
        assert!(refused.contains(why), "{refused}");
        assert!(runs(&client).await.is_empty());
    }
}

/// Over the factory's tokens of the day nothing starts by itself, whoever
/// used them.
#[tokio::test(flavor = "multi_thread")]
async fn automations_stop_when_the_factory_used_its_tokens_of_the_day() {
    let d = Daemon::start_with(
        [FakeTurn::text("Hi."), FakeTurn::text("Fine.")],
        |factory| {
            let toml = format!(
                "{}\n[budgets]\ndaily_tokens = 1\n\n[automations]\nhost = \"{MAC}\"\n",
                forge_testkit::FORGE_TOML
            );
            forge_testkit::write(factory, "forge.toml", &toml);
            let text = format!("[automation]\nname = \"review\"\n\n{REVIEW}");
            forge_testkit::write(factory, "automations/review.toml", &text);
        },
    )
    .await;
    let dir = project();
    d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    harness::post(&client, "all", "@developer hi").await;
    next_event(&mut notes, "your run's end", |e| e.kind == "run.completed").await;

    commit(dir.path(), "src/lib.rs", "fn two() {}\n");
    let fired = next_event(&mut notes, "a fire", |e| e.kind == "automation.fired").await;
    assert_eq!(fired.data["outcome"], "factory_over_budget");
    let refused = by_hand(&client, "review").await.expect_err("over budget");
    assert!(refused.contains("daily_tokens"), "{refused}");
    assert_eq!(runs(&client).await.len(), 1, "yours alone");
    let said = history(&client, "@developer").await;
    assert!(
        said.iter().any(|m| m.text.contains("forge.toml")),
        "{said:#?}"
    );
}

/// Two automations on commit, one for each of two bots, and a developer
/// that may commit, and run `sleep`, whose first turn runs `line`.
async fn two_reviewers(line: &str) -> Daemon {
    let on_commit = |bot: &str| {
        format!(
            "[trigger]\non = \"commit\"\n\n[action]\nbot = \"{bot}\"\ninstruction = \"Review it.\"\n"
        )
    };
    let files = [
        ("dev-review", on_commit("developer")),
        ("po-review", on_commit("product-owner")),
    ];
    let commits = format!(
        "{}\ncommands = [{{ rule = \"sleep …\", mode = \"always\" }}]",
        crate::git::GIT_OPEN
    );
    let turns = std::iter::once(command(line))
        .chain(std::iter::repeat_with(|| FakeTurn::text("Done.")).take(8));
    Daemon::start_with(turns, move |factory| {
        let files: Vec<(&str, &str)> = files.iter().map(|(n, f)| (*n, f.as_str())).collect();
        with(MAC, &files)(factory);
        harness::bot_toml(factory, "developer", &commits);
    })
    .await
}

/// The depth and parent of run `number`.
pub async fn lineage(d: &Daemon, number: u64) -> (i64, Option<String>) {
    let number = i64::try_from(number).expect("a number");
    let read = move |c: &forge_store::Connection| {
        let sql = "SELECT depth, parent_id FROM runs WHERE number = ?1";
        Ok(c.query_row(sql, [number], |r| Ok((r.get(0)?, r.get(1)?)))?)
    };
    d.store().read(read).await.expect("read")
}

/// A commit a bot's run made is that run's (ADR 13), whatever its words:
/// an automation of the same bot skips it, and another bot's run is a
/// child of it, one deeper. One of yours starts both, as roots.
#[tokio::test(flavor = "multi_thread")]
async fn a_commit_a_run_made_leads_on_from_it() {
    let d = two_reviewers("git commit -q --allow-empty -m mine").await;
    let dir = tempfile::tempdir().expect("a project");
    crate::git::repo(dir.path());
    let root = d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    harness::post(&client, "all", "@developer commit").await;
    let review = started(&client, &mut notes, "po-review").await;
    let (depth, parent) = lineage(&d, review.number).await;
    let all = runs(&client).await;
    let made = all
        .iter()
        .find(|r| r.bot == "developer")
        .expect("the developer's");
    assert_eq!((depth, parent.as_deref()), (1, Some(made.id.as_str())));
    tokio::time::sleep(MANY_LOOKS).await;
    assert_eq!(
        runs(&client).await.len(),
        2,
        "the developer's own skipped it"
    );

    commit(&root, "b.txt", "yours\n");
    let mut roots = Vec::new();
    for _ in 0..2 {
        let queued = next_event(&mut notes, "a review", |e: &EventRecord| {
            e.kind == "run.queued" && e.data["automation"].is_string()
        })
        .await;
        roots.push(queued.data["run"].as_u64().expect("its number"));
    }
    for number in roots {
        assert_eq!(lineage(&d, number).await, (0, None));
    }
}

/// A run whose moves couldn't be known is taken for the mover of what the
/// next look of each kind sees; that look ends it, though it sees nothing,
/// and a commit of yours after it starts both reviews, as roots.
#[tokio::test(flavor = "multi_thread")]
async fn a_mark_ends_at_the_next_look_though_nothing_moved() {
    let d = two_reviewers("git status").await;
    let dir = tempfile::tempdir().expect("a project");
    crate::git::repo(dir.path());
    let root = d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    let run = harness::run_to_end(&client, &mut notes, "@developer look", "completed").await;
    // Each look from now on has nothing new to take.
    tokio::time::sleep(MANY_LOOKS).await;
    let id = run.run.id.clone();
    let unsettle = move |tx: &mut forge_store::Tx<'_>| forge_store::run_moves::unsettle(tx, &id);
    d.store().write(0, unsettle).await.expect("marked");
    let store = d.store();
    tokio::time::timeout(harness::WAIT, async {
        while !store
            .read(forge_store::run_moves::marks)
            .await
            .expect("read")
            .is_empty()
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the looks end it");

    commit(&root, "b.txt", "yours\n");
    for _ in 0..2 {
        let queued = next_event(&mut notes, "a review", |e: &EventRecord| {
            e.kind == "run.queued" && e.data["automation"].is_string()
        })
        .await;
        let number = queued.data["run"].as_u64().expect("its number");
        assert_eq!(lineage(&d, number).await, (0, None));
    }
}

/// A commit seen while the command that made it still runs is that run's
/// too: its move isn't written yet, but its command is under way.
#[tokio::test(flavor = "multi_thread")]
async fn a_commit_seen_while_its_command_runs_is_its_runs() {
    let d = two_reviewers("git commit -q --allow-empty -m mine && sleep 2").await;
    let dir = tempfile::tempdir().expect("a project");
    crate::git::repo(dir.path());
    d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    harness::post(&client, "all", "@developer commit").await;
    let queued = next_event(&mut notes, "a review", |e: &EventRecord| {
        e.kind == "run.queued" && e.data["automation"].is_string()
    })
    .await;
    assert_eq!(queued.data["automation"], "po-review");
    let number = queued.data["run"].as_u64().expect("its number");
    let (depth, parent) = lineage(&d, number).await;
    assert_eq!(depth, 1);
    assert!(parent.is_some());
    tokio::time::sleep(Duration::from_secs(2) + MANY_LOOKS).await;
    let reviews = runs(&client).await;
    assert_eq!(
        reviews.len(),
        2,
        "the developer's own skipped it: {reviews:?}"
    );
}

/// A commit of yours while an automated run's command runs is yours: that
/// command, sandboxed in a worktree Forge made, can't move your refs, so
/// the developer's review of it starts, as a root.
#[tokio::test(flavor = "multi_thread")]
async fn a_commit_while_a_sandboxed_command_runs_is_yours() {
    let on_commit = "[trigger]\non = \"commit\"\n\n[action]\nbot = \"developer\"\ninstruction = \"Review it.\"\n";
    let sleeps = "[permissions]\ncommands = [{ rule = \"sleep …\", mode = \"always\" }]";
    let turns = std::iter::once(command("sleep 3"))
        .chain(std::iter::repeat_with(|| FakeTurn::text("Done.")).take(4));
    let d = Daemon::start_with(turns, move |factory| {
        with(MAC, &[("dev-review", on_commit)])(factory);
        harness::bot_toml(factory, "developer", sleeps);
    })
    .await;
    let dir = tempfile::tempdir().expect("a project");
    crate::git::repo(dir.path());
    let root = d.link(dir.path()).await;
    seen(&d).await;
    let (_client, mut notes) = d.watcher().await;
    commit(&root, "a.txt", "first\n");
    let first = next_event(&mut notes, "a review", |e: &EventRecord| {
        e.kind == "run.queued" && e.data["automation"] == "dev-review"
    })
    .await;
    let first = first.data["run"].as_u64();
    // Its `sleep` is under way.
    tokio::time::sleep(Duration::from_millis(800)).await;
    commit(&root, "b.txt", "second\n");
    let queued = next_event(&mut notes, "a second review", |e: &EventRecord| {
        e.kind == "run.queued" && e.data["run"].as_u64() != first
    })
    .await;
    let number = queued.data["run"].as_u64().expect("its number");
    assert_eq!(lineage(&d, number).await, (0, None));
}

/// A commit of yours while an interactive run's command runs is taken for
/// that run's: in your checkout it could have made it (ADR 13). The bot's
/// own review skips it; another's leads on from the run.
#[tokio::test(flavor = "multi_thread")]
async fn a_commit_while_your_bots_command_runs_is_taken_for_its() {
    let d = two_reviewers("sleep 3").await;
    let dir = tempfile::tempdir().expect("a project");
    crate::git::repo(dir.path());
    let root = d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    harness::post(&client, "all", "@developer wait").await;
    tokio::time::sleep(Duration::from_millis(800)).await;
    commit(&root, "b.txt", "yours\n");
    let review = started(&client, &mut notes, "po-review").await;
    let (depth, parent) = lineage(&d, review.number).await;
    assert_eq!(depth, 1);
    assert!(parent.is_some());
    tokio::time::sleep(Duration::from_secs(3) + MANY_LOOKS).await;
    assert_eq!(
        runs(&client).await.len(),
        2,
        "the developer's own skipped it"
    );
}

/// A run's commit seen from another project of the same repository is the
/// run's, by what its command line recorded alone: no run in that project
/// had a command under way.
#[tokio::test(flavor = "multi_thread")]
async fn a_commit_is_its_runs_seen_from_another_project_of_its_repository() {
    let on_commit = |bot: &str| {
        format!(
            "[trigger]\non = \"commit\"\nproject = \"web\"\n\n[action]\nbot = \"{bot}\"\n\
             instruction = \"Review it.\"\n"
        )
    };
    let files = [
        ("dev-review", on_commit("developer")),
        ("po-review", on_commit("product-owner")),
    ];
    let turns = std::iter::once(command("git commit -q --allow-empty -m mine"))
        .chain(std::iter::repeat_with(|| FakeTurn::text("Done.")).take(8));
    let d = Daemon::start_with(turns, move |factory| {
        let files: Vec<(&str, &str)> = files.iter().map(|(n, f)| (*n, f.as_str())).collect();
        with(MAC, &files)(factory);
        harness::bot_toml(factory, "developer", crate::git::GIT_OPEN);
    })
    .await;
    let repo = tempfile::tempdir().expect("a repository");
    crate::git::repo(repo.path());
    for part in ["api", "web"] {
        forge_testkit::write(repo.path(), &format!("{part}/README"), part);
    }
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-qm", "parts"]);
    // The first is the default: the developer's run works there.
    d.link(&repo.path().join("api")).await;
    let web = ProjectLinkParams {
        factory: None,
        project: "web".into(),
        path: repo.path().join("web").display().to_string(),
    };
    let _: ProjectInfo = d
        .client()
        .await
        .call(method::PROJECT_LINK, web)
        .await
        .expect("linked");
    let store = d.store();
    tokio::time::timeout(harness::WAIT, async {
        let web = |c: &forge_store::Connection| forge_store::automations::watched_refs(c, "web");
        while store.read(web).await.expect("read").is_none() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("it looks");
    let (client, mut notes) = d.watcher().await;
    harness::post(&client, "all", "@developer commit").await;
    let review = started(&client, &mut notes, "po-review").await;
    let (depth, parent) = lineage(&d, review.number).await;
    assert_eq!(depth, 1);
    assert!(parent.is_some());
    tokio::time::sleep(MANY_LOOKS).await;
    assert_eq!(
        runs(&client).await.len(),
        2,
        "the developer's own skipped it"
    );
}
