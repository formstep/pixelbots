//! Routines (spec §9.1): what starts one, once, on the Mac the factory
//! names, whatever forged was doing meanwhile.

use crate::harness::{
    self, Daemon, MAC, MAIN, command, event, eventually, git, history, next_event, run_detail, runs,
};
use forge::Client;
use forge_core::Clock;
use forge_llm::{FakeTurn, LlmError};
use forge_proto::{CardInfo, EventRecord, GrantScope, Notification, RunSummary, method};
use serde_json::json;
use std::path::Path;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;

/// Long enough for many looks.
pub const MANY_LOOKS: Duration = Duration::from_millis(600);

/// A setup that names `host` the factory's routine host and adds the
/// routines in `files`, each a name and its file after `[routine]`.
pub fn with<'a>(host: &'a str, files: &'a [(&'a str, &'a str)]) -> impl FnOnce(&Path) + 'a {
    move |factory| {
        name_host(factory, host);
        for (name, rest) in files {
            let text = format!("[routine]\nname = \"{name}\"\n\n{rest}");
            forge_testkit::write(factory, &format!("routines/{name}.toml"), &text);
        }
    }
}

pub fn name_host(factory: &Path, host: &str) {
    let toml = format!(
        "{}\n[routines]\nhost = \"{host}\"\n",
        forge_testkit::FORGE_TOML
    );
    forge_testkit::write(factory, "forge.toml", &toml);
}

pub const REVIEW: &str = r#"[trigger]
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
    seen_in(d, "app").await;
}

/// [`seen`] for the project `project`.
pub async fn seen_in(d: &Daemon, project: &'static str) {
    let store = d.store();
    let refs = move |c: &forge_store::Connection| forge_store::routines::watched_refs(c, project);
    eventually("it looks at the branches", async || {
        store.read(refs).await.expect("read")
    })
    .await;
}

/// Wait until a look has written down commit `sha` on a branch of the
/// linked project, and with it which routines it started.
pub async fn seen_commit(d: &Daemon, sha: &str) {
    let store = d.store();
    let refs = |c: &forge_store::Connection| forge_store::routines::watched_refs(c, "app");
    eventually("it sees the commit", async || {
        let refs = store.read(refs).await.expect("read")?;
        refs.values().any(|at| at == sha).then_some(())
    })
    .await;
}

/// Wait until forged, on a Mac that isn't the host, has forgotten the
/// branches it saw when it was.
async fn forgotten(d: &Daemon) {
    let store = d.store();
    let refs = |c: &forge_store::Connection| forge_store::routines::watched_refs(c, "app");
    eventually("it forgets the branches", async || {
        let refs = store.read(refs).await.expect("read");
        refs.is_none().then_some(())
    })
    .await;
}

/// Wait until forged's routines have looked at the event log once: the
/// first look takes none of what is already there (a card made before it
/// starts nothing), and each look after it takes what is new.
pub async fn looked(d: &Daemon) {
    let store = d.store();
    let offset = |c: &forge_store::Connection| forge_store::events::offset(c, "routines");
    eventually("it looks at the log", async || {
        (store.read(offset).await.expect("read") > 0).then_some(())
    })
    .await;
}

/// The run the next routine to fire starts, once it has ended.
pub async fn started(
    client: &Client,
    notes: &mut UnboundedReceiver<Notification>,
    routine: &str,
) -> RunSummary {
    let queued = next_event(notes, "run of a routine", |e: &EventRecord| {
        e.kind == "run.queued" && e.data["routine"] == routine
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
    let listed = runs(&client).await;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].routine.as_deref(), Some("review-on-commit"));
    assert_eq!(listed[0].said.as_deref(), Some("One is fine."));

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
    let said: Vec<String> = history(&client, MAIN)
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
    eventually("it's removed with its run", async || {
        (left() == 0 && listed() <= 1 && kept() == 0).then_some(())
    })
    .await;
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
    looked(&d).await;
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
    forgotten(&d).await;
    d.mac = "another-mac".into();
    d.restart().await;
    tokio::time::sleep(MANY_LOOKS).await;
    let client = d.client().await;
    assert_eq!(runs(&client).await.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_routine_that_keeps_failing_switches_itself_off() {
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
    event(&mut notes, "routine.switched", "routine:review-on-commit").await;
    commit(dir.path(), "src/lib.rs", "fn last() {}\n");
    tokio::time::sleep(MANY_LOOKS).await;
    assert_eq!(runs(&client).await.len(), 5);
    let said = history(&client, MAIN).await;
    let off = said
        .iter()
        .filter(|m| m.text.contains("switched itself off"));
    assert_eq!(off.count(), 1, "{said:#?}");
}

/// Two that start on each other's end: three deep, and no deeper.
#[tokio::test(flavor = "multi_thread")]
async fn routines_that_start_each_other_come_to_an_end() {
    let after = |bot: &str, other: &str| {
        format!(
            "[trigger]\non = \"run_finished\"\nbot = \"{other}\"\n\n[action]\nbot = \"{bot}\"\n\
             instruction = \"Go on.\"\n"
        )
    };
    let files = [
        ("to-dev", after("developer", "lead")),
        ("to-po", after("lead", "developer")),
    ];
    let files: Vec<(&str, &str)> = files.iter().map(|(n, f)| (*n, f.as_str())).collect();
    let d = Daemon::start_with(
        std::iter::repeat_with(|| FakeTurn::text("Done.")).take(10),
        with(MAC, &files),
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    looked(&d).await;
    harness::post(&client, "all", "@developer hi").await;
    for routine in ["to-po", "to-dev", "to-po"] {
        started(&client, &mut notes, routine).await;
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
async fn routines_that_make_cards_for_each_other_come_to_an_end() {
    let on_card = |bot: &str| {
        format!(
            "[trigger]\non = \"card\"\nevents = [\"created\"]\n\n[action]\nbot = \"{bot}\"\n\
             instruction = \"Split it.\"\n"
        )
    };
    let files = [("to-dev", on_card("developer")), ("to-po", on_card("lead"))];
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
        for bot in ["developer", "lead"] {
            harness::bot_toml(
                factory,
                bot,
                "[permissions.board]\ncreate_card = \"always\"",
            );
        }
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    looked(&d).await;
    harness::post(&client, "all", "@developer split it").await;
    next_event(&mut notes, "held back", |e| {
        e.kind == "routine.fired" && e.data["outcome"] == "too_deep"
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
    looked(&d).await;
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
        let fired = next_event(&mut notes, "a fire", |e| e.kind == "routine.fired").await;
        assert_eq!(fired.data["outcome"], "over_budget", "{title}");
    }
    // On the card it would have started for first.
    let mut said = history(&client, "#2").await;
    said.extend(history(&client, "#3").await);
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
    // so no routine's commit starts another's.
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
        "review-on-commit waits for your answer. Open Pixelbots to see what it is."
    );
    // Kept on this Mac, it would widen your runs alone.
    let refused = harness::resolve(&client, asked, GrantScope::Mac, None).await;
    let why = refused.expect_err("not on this Mac");
    assert!(
        why.message
            .contains("a routine or a workflow started this run"),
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
pub async fn noticed(d: &mut Daemon) -> forged::Notice {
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
    let said = history(&client, MAIN).await;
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
    // Untracked worktrees are aged by their filesystem mtime. Put that
    // fixture on the test Mac's clock, not the host's.
    let made = u64::try_from(d.clock.now_ms()).expect("a date after the epoch");
    std::fs::File::open(worktrees.join("nobody"))
        .expect("the untracked worktree")
        .set_modified(std::time::UNIX_EPOCH + Duration::from_millis(made))
        .expect("its creation time");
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
    eventually("it's swept", async || (left().len() <= 1).then_some(())).await;

    // The run still waits for you, in the one that's its own.
    harness::resolve(&client, asked, GrantScope::Deny, None)
        .await
        .expect("answered");
    event(&mut notes, "run.completed", &format!("run:{}", run.number)).await;
}
