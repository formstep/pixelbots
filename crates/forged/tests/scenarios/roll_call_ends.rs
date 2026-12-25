//! What Forge says as a roll call ends (spec §6.2): one line when nobody
//! wrote or some couldn't answer, once, however its runs end and whatever
//! forged was doing meanwhile.

use crate::harness::{Daemon, eventually, post, run_detail, runs};
use crate::roll_calls::{SILENT, all_end, bot, said};
use forge::Client;
use forge_llm::{FakeTurn, LlmError};
use forge_proto::{PostResult, RunParams, RunStatus, method};

const ASKED: &str = "@all how is it going?";
const QUIET: &str = "forge: Nobody had anything to add.";
/// What ends a run that isn't asked about: Claude is out of reach.
const FAILS: FakeTurn = FakeTurn::Fail(LlmError::RateLimited { retry_after: None });

/// The number of `bot`'s run in `posted`.
fn run_of(posted: &PostResult, bot: &str) -> u64 {
    let run = posted.runs.iter().find(|run| run.bot == bot);
    run.expect("its run").number
}

/// One line for eight bots that end at about the same time.
#[tokio::test(flavor = "multi_thread")]
async fn when_nobody_writes_forge_says_so_in_one_line() {
    let d = Daemon::start_with([], |f| {
        for n in 0..6 {
            bot(f, &format!("bot{n}"));
        }
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    d.fake.push(std::iter::repeat_n(FakeTurn::text(SILENT), 8));
    let posted = post(&client, "all", ASKED).await;
    assert_eq!(posted.runs.len(), 8);
    all_end(&mut notes, &posted).await;
    assert_eq!(said(&client).await, [QUIET]);

    // Each roll call has its own.
    d.fake.push(std::iter::repeat_n(FakeTurn::text(SILENT), 8));
    let posted = post(&client, "all", ASKED).await;
    all_end(&mut notes, &posted).await;
    assert_eq!(said(&client).await, [QUIET, QUIET]);
}

/// The line names those that couldn't answer, in place of a notice for
/// each, and says of the rest only what isn't there to read.
#[tokio::test(flavor = "multi_thread")]
async fn those_that_couldnt_answer_are_named_in_one_line() {
    let says = || FakeTurn::text("The export is on main.");
    let silent = || FakeTurn::text(SILENT);
    for (lead, developer, qa, line) in [
        (
            FAILS,
            silent(),
            says(),
            "lead couldn't answer: run #{lead} says why.",
        ),
        (
            FAILS,
            silent(),
            silent(),
            "lead couldn't answer: run #{lead} says why. Nobody else had anything to add.",
        ),
        (
            FAILS,
            FAILS,
            silent(),
            "developer and lead couldn't answer: run #{first} says why. Nobody else had \
             anything to add.",
        ),
        (
            FAILS,
            FAILS,
            FAILS,
            "developer, lead and qa couldn't answer: run #{first} says why.",
        ),
    ] {
        let d = Daemon::start_with([], |f| bot(f, "qa")).await;
        for (name, turn) in [("Lead", lead), ("Developer", developer), ("qa", qa)] {
            d.fake.push_for(name, [turn]);
        }
        let (client, mut notes) = d.watcher().await;
        let posted = post(&client, "all", ASKED).await;
        all_end(&mut notes, &posted).await;
        let forge: Vec<String> = said(&client).await;
        let forge: Vec<&String> = forge.iter().filter(|m| m.starts_with("forge:")).collect();
        let first = posted.runs.iter().map(|run| run.number).min();
        let line = line
            .replace("{lead}", &run_of(&posted, "lead").to_string())
            .replace("{first}", &first.expect("a run").to_string());
        assert_eq!(forge, [&format!("forge: {line}")]);
    }
}

/// The roll call's lines after forged was stopped with developer's and
/// lead's runs at `point`: both cut off, neither waits for you, and
/// nothing is said again by the next start.
async fn cut_off_once(d: &mut Daemon, posted: &PostResult) {
    d.session_env.clear();
    d.boot().await;
    let (client, mut notes) = d.watcher().await;
    all_end(&mut notes, posted).await;
    let first = posted.runs.iter().map(|run| run.number).min();
    let line = format!(
        "forge: developer and lead couldn't answer: run #{} says why.",
        first.expect("a run")
    );
    assert_eq!(said(&client).await, [line.as_str()]);
    for run in &posted.runs {
        let run = run_detail(&client, run.number).await.run;
        assert_eq!(run.status, RunStatus::Failed, "{run:?}");
        let why = run.error.unwrap_or_default();
        assert!(why.contains("forged stopped before it answered"), "{why}");
        let resume = RunParams {
            factory: None,
            run: run.number,
        };
        let resumed: Result<serde_json::Value, _> = client.call(method::RUN_RESUME, resume).await;
        resumed.expect_err("it ended");
    }
    drop((client, notes));
    d.restart().await;
    let client = d.client().await;
    assert_eq!(said(&client).await, [line]);
    assert_eq!(runs(&client).await.len(), 2);
}

/// Wait until each of `posted`'s sessions is held; their pids.
pub async fn held(d: &Daemon, posted: &PostResult) -> Vec<String> {
    let mut pids = Vec::new();
    for run in &posted.runs {
        let path = d.session_dir(&run.id).join("fake-claude.held");
        let pid = eventually("the session is held", async || {
            let pid = std::fs::read_to_string(&path).ok()?;
            pid.ends_with('\n').then(|| pid.trim().to_string())
        });
        pids.push(pid.await);
    }
    pids
}

async fn called(client: &Client) -> PostResult {
    let posted = post(client, "all", ASKED).await;
    assert_eq!(posted.runs.len(), 2);
    posted
}

#[tokio::test(flavor = "multi_thread")]
async fn a_roll_call_forged_was_stopped_in_ends_and_isnt_resumed() {
    for point in ["unsaved", "spoke"] {
        let mut d = Daemon::start([]).await;
        d.fake.push(std::iter::repeat_n(
            FakeTurn::text("The export is on main."),
            2,
        ));
        d.session_env = vec![("FORGE_FAKE_HOLD".into(), point.into())];
        d.restart().await;
        let client = d.client().await;
        let posted = called(&client).await;
        held(&d, &posted).await;
        drop(client);
        d.stop().await;
        cut_off_once(&mut d, &posted).await;
    }
}

/// With the real binary, so `kill -9` is one.
#[tokio::test(flavor = "multi_thread")]
async fn a_roll_call_forged_was_killed_in_ends_as_forged_starts_again() {
    let mut d = Daemon::start([]).await;
    d.stop().await;
    let mut forged = tokio::process::Command::new(env!("CARGO_BIN_EXE_forged"))
        .env("FORGE_HOME", d.home.path())
        .env("FORGE_CLAUDE", env!("CARGO_BIN_EXE_forge-fake-claude"))
        .env("FORGE_FAKE_MODEL", d.home.path().join("model.sock"))
        .env("FORGE_FAKE_HOLD", "unsaved")
        .env("FORGE_LOG", "warn")
        .stdout(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .expect("start forged");
    d.answers().await;
    let client = d.client().await;
    let posted = called(&client).await;
    let sessions = held(&d, &posted).await;
    drop(client);
    forged.kill().await.expect("kill forged");
    let killed = std::process::Command::new("kill")
        .arg("-9")
        .args(&sessions)
        .status()
        .expect("kill");
    assert!(killed.success(), "the sessions were there");
    cut_off_once(&mut d, &posted).await;
}

/// What you stopped had no chance to say anything, so Forge doesn't say that
/// it had nothing to.
#[tokio::test(flavor = "multi_thread")]
async fn a_roll_call_you_stop_ends_without_a_line() {
    let mut d = Daemon::start([]).await;
    d.fake
        .push([FakeTurn::text(SILENT), FakeTurn::text(SILENT)]);
    d.session_env = vec![("FORGE_FAKE_HOLD".into(), "unsaved".into())];
    d.restart().await;
    let (client, mut notes) = d.watcher().await;
    let posted = called(&client).await;
    held(&d, &posted).await;
    for run in &posted.runs {
        cancel(&client, run.number).await;
    }
    all_end(&mut notes, &posted).await;
    assert_eq!(said(&client).await, [] as [&str; 0]);
    for run in &posted.runs {
        let run = run_detail(&client, run.number).await.run;
        assert_eq!(run.status, RunStatus::Cancelled, "{run:?}");
    }
}

async fn cancel(client: &Client, run: u64) {
    let run = RunParams { factory: None, run };
    let stopped: Result<serde_json::Value, _> = client.call(method::RUN_CANCEL, run).await;
    stopped.expect("it's going on");
}

/// A daemon that runs one run at a time and holds each session, with the
/// roll call you called there: its run that has begun, and the one that waits
/// for its turn.
async fn one_begun() -> (Daemon, PostResult, [forge_proto::RunSummary; 2]) {
    let mut d = Daemon::start_with([], |f| {
        let toml = format!(
            "{}\n[budgets]\nmax_concurrent_runs = 1\n",
            forge_testkit::FORGE_TOML
        );
        forge_testkit::write(f, "forge.toml", &toml);
    })
    .await;
    d.session_env = vec![("FORGE_FAKE_HOLD".into(), "unsaved".into())];
    d.restart().await;
    let client = d.client().await;
    let posted = called(&client).await;
    let begun = eventually("one is held", async || {
        let held = |run: &&forge_proto::RunSummary| {
            let at = d.session_dir(&run.id).join("fake-claude.held");
            at.exists()
        };
        posted.runs.iter().find(held).cloned()
    })
    .await;
    let waits = posted.runs.iter().find(|run| run.id != begun.id).cloned();
    (d, posted, [begun, waits.expect("the other")])
}

/// `^c` in the chat stops those that wait for their turn first, so none
/// begins in the place of one that's stopped.
#[tokio::test(flavor = "multi_thread")]
async fn a_roll_call_you_stop_from_its_queued_end_begins_no_other_run() {
    let (d, posted, [begun, waits]) = one_begun().await;
    let (client, mut notes) = d.watcher().await;
    for run in [&waits, &begun] {
        cancel(&client, run.number).await;
    }
    for run in &posted.runs {
        eventually("it's cancelled", async || {
            let now = run_detail(&client, run.number).await.run.status;
            (now == RunStatus::Cancelled).then_some(())
        })
        .await;
    }
    assert_eq!(run_detail(&client, waits.number).await.steps, []);
    assert_eq!(said(&client).await, [] as [&str; 0]);

    // It's over: what's asked next has its turn, and its own line.
    let next = called(&client).await;
    for run in &next.runs {
        cancel(&client, run.number).await;
    }
    all_end(&mut notes, &next).await;
    assert_eq!(said(&client).await, [] as [&str; 0]);
}

/// With one run at a time, one is cut off and the other hasn't begun: it
/// answers once forged is back, and the line comes then.
#[tokio::test(flavor = "multi_thread")]
async fn one_that_hadnt_begun_answers_once_forged_is_back() {
    let (mut d, posted, [begun, _]) = one_begun().await;
    d.stop().await;
    d.session_env.clear();
    d.fake.push([FakeTurn::text(SILENT)]);
    d.boot().await;
    let (client, mut notes) = d.watcher().await;
    all_end(&mut notes, &posted).await;
    let line = format!(
        "forge: {} couldn't answer: run #{} says why. Nobody else had anything to add.",
        begun.bot, begun.number
    );
    assert_eq!(said(&client).await, [line]);
}
