//! How many bots work at once on this Mac (spec §14.1): you set it, it holds
//! at once and stays, and `forge.toml` says it until you do.

use crate::harness::{Daemon, call, event, events, held, post, refusal, reload, run_detail};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{BotsAtOnce, RunParams, RunStatus, RunSummary, code, method};
use serde_json::json;
use std::path::Path;

fn says(runs: u32) -> impl FnOnce(&Path) {
    move |factory| write(factory, runs)
}

fn write(factory: &Path, runs: u32) {
    let toml = forge_testkit::FORGE_TOML;
    let toml = format!("{toml}\n[budgets]\nmax_concurrent_runs = {runs}\n");
    forge_testkit::write(factory, "forge.toml", &toml);
}

async fn at_once(client: &Client) -> u32 {
    let now: BotsAtOnce = call(client, method::BOTS_AT_ONCE_GET, json!({})).await;
    assert_eq!((now.most, now.problem), (6, None));
    now.runs
}

async fn set(client: &Client, runs: u32) {
    let set = json!({ "runs": runs });
    let now: BotsAtOnce = call(client, method::BOTS_AT_ONCE_SET, set).await;
    assert_eq!(now.runs, runs);
}

#[tokio::test(flavor = "multi_thread")]
async fn yours_holds_over_forge_tomls_after_a_reload_and_a_restart() {
    let mut d = Daemon::start_with([], says(3)).await;
    let client = d.client().await;
    assert_eq!(at_once(&client).await, 3, "as forge.toml says");
    set(&client, 2).await;
    reload(&client).await;
    assert_eq!(at_once(&client).await, 2);
    drop(client);
    d.restart().await;
    let client = d.client().await;
    assert_eq!(at_once(&client).await, 2);
    reload(&client).await;
    assert_eq!(at_once(&client).await, 2);
    let forge_toml = std::fs::read_to_string(d.factory_path().join("forge.toml"));
    assert!(forge_toml.unwrap().contains("max_concurrent_runs = 3"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_number_there_cant_be_is_refused_and_changes_nothing() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    set(&client, 2).await;
    for runs in [0, 7, u32::MAX] {
        let refused = refusal(&client, method::BOTS_AT_ONCE_SET, json!({ "runs": runs })).await;
        let why = format!("{runs} bots at once: it has to be 1 to 6");
        assert_eq!(refused, (code::INVALID_PARAMS, why));
    }
    assert_eq!(at_once(&client).await, 2);
    let local = std::fs::read_to_string(d.factory_data().join("local.toml")).unwrap();
    assert!(local.contains("bots_at_once = 2\n"), "{local}");
}

/// Two of three have to end before the fourth starts; a higher number lets
/// the fifth start at once.
#[tokio::test(flavor = "multi_thread")]
async fn a_lower_number_stops_nobody_and_lets_nobody_start_until_enough_ended() {
    let mut d = Daemon::start_with([], says(3)).await;
    d.session_env = vec![("FORGE_FAKE_HOLD".into(), "unsaved".into())];
    d.restart().await;
    d.fake.push((0..5).map(|_| FakeTurn::text("Looking.")));
    let (client, mut notes) = d.watcher().await;
    let mut started = Vec::new();
    for _ in 0..3 {
        let run = post(&client, "all", "@developer look").await.runs.remove(0);
        held(&d, &run.id).await;
        started.push(run);
    }

    set(&client, 2).await;
    let mut waits = Vec::new();
    for _ in 0..2 {
        waits.push(post(&client, "all", "@developer look").await.runs.remove(0));
    }
    for run in &started {
        let now = run_detail(&client, run.number).await.run.status;
        assert_eq!(now, RunStatus::Running, "it goes on");
    }
    for run in &started[..2] {
        let run = RunParams {
            factory: None,
            run: run.number,
        };
        let _: RunSummary = client.call(method::RUN_CANCEL, run).await.expect("stopped");
    }
    held(&d, &waits[0].id).await;
    let log = events(&client).await;
    let seq = |kind: &str, run: &RunSummary| {
        let subject = format!("run:{}", run.number);
        let found = log.iter().find(|e| e.kind == kind && e.subject == subject);
        found.map(|e| e.seq)
    };
    let begun = seq("run.running", &waits[0]).expect("it began");
    for ended in &started[..2] {
        assert!(seq("run.cancelled", ended).expect("it ended") < begun);
    }
    assert_eq!(seq("run.running", &waits[1]), None, "two work");

    set(&client, 3).await;
    let fifth = format!("run:{}", waits[1].number);
    event(&mut notes, "run.running", &fifth).await;
}
