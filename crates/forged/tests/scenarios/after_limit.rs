//! Your Claude limit, reached in the middle of a run (spec §7.2): the run
//! waits for the reset, across a restart too, and then goes on by itself or
//! asks you first, as you switched; once, whatever comes together.

use crate::harness::{
    Daemon, assert_refused, call, event, events, history, post, rpc, run_detail, runs,
};
use crate::routines::noticed;
use forge::Client;
use forge_core::conversation::ChatMessage;
use forge_llm::{FakeTurn, LlmError};
use forge_proto::{
    MacSettings, MessageInfo, Notification, RpcError, RunParams, RunStatus, RunSummary, Standing,
    WaitReason, code, method,
};
use serde_json::Value;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;

/// Longer than the hour until the fake limit resets.
const PAST_THE_RESET: Duration = Duration::from_secs(2 * 3600);

/// A turn that ends at your limit, which resets in an hour.
fn at_the_limit() -> FakeTurn {
    FakeTurn::Fail(LlmError::RateLimited { retry_after: None })
}

async fn switch(client: &Client, on: bool) {
    let settings = MacSettings {
        go_on_after_limit: on,
    };
    let kept: Result<MacSettings, _> = client.call(method::SETTINGS_SET, settings).await;
    assert_eq!(kept.expect("settings.set"), settings);
}

async fn switched(client: &Client) -> bool {
    let settings: MacSettings = call(client, method::SETTINGS_GET, Value::Null).await;
    settings.go_on_after_limit
}

async fn resume(client: &Client, run: u64) -> Result<RunSummary, RpcError> {
    let params = RunParams { factory: None, run };
    client.call(method::RUN_RESUME, params).await.map_err(rpc)
}

async fn cancel(client: &Client, run: u64) {
    let params = RunParams { factory: None, run };
    let cancelled: Result<RunSummary, _> = client.call(method::RUN_CANCEL, params).await;
    cancelled.expect("run.cancel");
}

/// How a run stands, of its status and why if it waits.
type Stands = (RunStatus, Option<WaitReason>, Standing);

async fn stands(client: &Client, run: u64) -> Stands {
    let run = run_detail(client, run).await.run;
    (run.status, run.wait_reason, run.standing)
}

const WAITS: Stands = (
    RunStatus::Waiting,
    Some(WaitReason::Provider),
    Standing::WaitsForClaude,
);
const ASKS: Stands = (
    RunStatus::Waiting,
    Some(WaitReason::GoOn),
    Standing::CanGoOn,
);

/// Start `runs` runs that each reach the limit.
async fn reach_it(client: &Client, notes: &mut UnboundedReceiver<Notification>, runs: u64) {
    for run in 1..=runs {
        post(client, "all", "@developer hi").await;
        event(notes, "run.waiting", &format!("run:{run}")).await;
        assert_eq!(stands(client, run).await, WAITS);
    }
}

/// How often run 1 was queued.
async fn queued(client: &Client) -> usize {
    let log = events(client).await;
    log.iter()
        .filter(|e| e.kind == "run.queued" && e.subject == "run:1")
        .count()
}

/// What Forge says is the fact alone, and when it resets beside it: what
/// comes then is your switch's to say, whenever you read it.
#[tokio::test(flavor = "multi_thread")]
async fn your_limit_makes_the_run_wait_and_forge_says_when_it_resets() {
    let d = Daemon::start([at_the_limit()]).await;
    let (client, mut notes) = d.watcher().await;
    reach_it(&client, &mut notes, 1).await;

    let said = history(&client, "all").await.pop().expect("a notice");
    assert_eq!(said.text, "developer reached your Claude limit");
    assert_eq!(
        (said.author.as_str(), said.run_id.is_some()),
        ("forge", true)
    );
    let in_ms = said.limit_resets_at_ms.expect("a time") - said.ts_ms;
    assert!((3_500_000..=3_600_000).contains(&in_ms), "{in_ms}");
    let listed = async || runs(&client).await.remove(0).limit_resets_at_ms;
    assert_eq!(
        listed().await,
        said.limit_resets_at_ms,
        "not a minute later"
    );
    let mut log = events(&client).await.into_iter();
    let posted = log.rfind(|e| e.kind == "message.posted").expect("told");
    let posted: MessageInfo = serde_json::from_value(posted.data).expect("a message");
    assert_eq!(posted, said, "history and the event say the same");
    cancel(&client, 1).await;
    assert_eq!(listed().await, None, "it waits for no reset anymore");
}

/// The limit resets by the clock, which goes on while the Mac sleeps; a
/// timer set for the reset doesn't, and would hold the run that much
/// longer after you open the lid.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_at_your_limit_goes_on_once_the_clock_says_it_reset() {
    let mut d = Daemon::start([at_the_limit(), FakeTurn::text("Done.")]).await;
    let (client, mut notes) = d.watcher().await;
    assert!(switched(&client).await, "on until you switch it off");
    reach_it(&client, &mut notes, 1).await;
    d.clock.sleep(PAST_THE_RESET);
    event(&mut notes, "run.completed", "run:1").await;
    let ended = (RunStatus::Completed, None, Standing::Finished);
    assert_eq!(stands(&client, 1).await, ended);
    assert!(d.noticed.try_recv().is_err(), "nothing asked you");
}

/// forged stops before the reset, and is there again before it or after it.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_at_your_limit_goes_on_once_though_forged_restarted() {
    for slept_while_stopped in [false, true] {
        let mut d = Daemon::start([at_the_limit(), FakeTurn::text("Done.")]).await;
        let (client, mut notes) = d.watcher().await;
        reach_it(&client, &mut notes, 1).await;
        drop((client, notes));

        d.stop().await;
        if slept_while_stopped {
            d.clock.sleep(PAST_THE_RESET);
        }
        d.boot().await;
        let (mut client, mut notes) = d.watcher().await;
        if !slept_while_stopped {
            assert_eq!(stands(&client, 1).await, WAITS);
            d.restart().await;
            (client, notes) = d.watcher().await;
            assert_eq!(stands(&client, 1).await, WAITS);
            d.clock.sleep(PAST_THE_RESET);
        }
        event(&mut notes, "run.completed", "run:1").await;
        assert_eq!(queued(&client).await, 2, "as it was asked, and once more");
        let requests = d.fake.requests();
        assert_eq!(requests.len(), 2, "{slept_while_stopped}");
        let went_on = requests[1].messages.iter();
        let told = |m: &ChatMessage| m.content.starts_with("Forge paused this session");
        assert!(went_on.clone().any(told), "the session went on");
        let said: Vec<String> = history(&client, "all")
            .await
            .into_iter()
            .map(|m| m.text)
            .collect();
        assert_eq!(
            said,
            [
                "@developer hi",
                "developer reached your Claude limit",
                "Done."
            ],
            "it was never interrupted"
        );
    }
}

/// Switched off while the run waits: it asks once the limit resets, still
/// does after a restart, and goes on by your word, once.
#[tokio::test(flavor = "multi_thread")]
async fn switched_off_a_run_asks_you_once_the_limit_resets() {
    let mut d = Daemon::start([at_the_limit(), FakeTurn::text("Done.")]).await;
    let (client, mut notes) = d.watcher().await;
    reach_it(&client, &mut notes, 1).await;
    switch(&client, false).await;
    d.clock.sleep(PAST_THE_RESET);
    event(&mut notes, "run.waiting", "run:1").await;
    assert_eq!(stands(&client, 1).await, ASKS);
    let notice = noticed(&mut d).await;
    assert_eq!(notice.title, "Claude's limit has reset");
    assert_eq!(notice.subtitle, "test-factory");
    assert_eq!(
        notice.body,
        "May developer go on? Open Pixelbots to answer."
    );
    drop((client, notes));

    d.restart().await;
    let (client, mut notes) = d.watcher().await;
    assert!(!switched(&client).await, "it stays off");
    assert_eq!(stands(&client, 1).await, ASKS);
    assert_eq!(d.fake.requests().len(), 1, "nothing went on");

    let resumed = resume(&client, 1).await.expect("your word");
    assert_eq!(resumed.status, RunStatus::Queued);
    let again = resume(&client, 1).await.expect_err("it goes on already");
    assert_refused(&again, code::CONFLICT, "run #1 is ");
    event(&mut notes, "run.completed", "run:1").await;
    assert_eq!(queued(&client).await, 2);
    assert!(d.noticed.try_recv().is_err(), "you were told before");
}

/// Forged was stopped as the limit reset, with the switch off.
#[tokio::test(flavor = "multi_thread")]
async fn switched_off_a_run_asks_you_though_the_mac_slept_through_the_reset() {
    let mut d = Daemon::start([at_the_limit()]).await;
    let (client, mut notes) = d.watcher().await;
    switch(&client, false).await;
    reach_it(&client, &mut notes, 1).await;
    drop((client, notes));
    d.stop().await;
    d.clock.sleep(PAST_THE_RESET);
    d.boot().await;
    let (client, mut notes) = d.watcher().await;
    for _ in 0..2 {
        event(&mut notes, "run.waiting", "run:1").await;
    }
    assert_eq!(stands(&client, 1).await, ASKS);
    assert_eq!(d.fake.requests().len(), 1);
}

/// One notification tells of them all. They take the places there are, here
/// one, and each goes on once.
#[tokio::test(flavor = "multi_thread")]
async fn switched_on_again_what_asks_goes_on_one_place_after_another() {
    let turns = std::iter::repeat_with(at_the_limit).take(3);
    let mut d = Daemon::start_with(turns, |factory| {
        let one = "\n[budgets]\nmax_concurrent_runs = 1\n";
        let toml = format!("{}{one}", forge_testkit::FORGE_TOML);
        forge_testkit::write(factory, "forge.toml", &toml);
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    switch(&client, false).await;
    reach_it(&client, &mut notes, 3).await;
    d.clock.sleep(PAST_THE_RESET);
    for _ in 0..3 {
        crate::harness::next_event(&mut notes, "run that asks", |e| {
            e.kind == "run.waiting" && e.data["wait_reason"] == "go_on"
        })
        .await;
    }
    let notice = noticed(&mut d).await;
    assert_eq!(notice.body, "May 3 runs go on? Open Pixelbots to answer.");
    d.fake.push(["One.", "Two.", "Three."].map(FakeTurn::text));
    switch(&client, true).await;
    let mut going = 0;
    let mut ended = 0;
    while ended < 3 {
        let e = crate::harness::next_event(&mut notes, "run that goes on", |e| {
            matches!(e.kind.as_str(), "run.running" | "run.completed")
        })
        .await;
        if e.kind == "run.running" {
            going += 1;
        } else {
            ended += 1;
        }
        assert!(going - ended <= 1, "one place, one run");
    }
    assert_eq!(d.fake.requests().len(), 6, "each once");
    assert!(d.noticed.try_recv().is_err(), "one for the reset");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_you_stopped_as_it_waited_never_goes_on() {
    let mut d = Daemon::start([at_the_limit(), at_the_limit()]).await;
    let (client, mut notes) = d.watcher().await;
    switch(&client, false).await;
    reach_it(&client, &mut notes, 2).await;
    cancel(&client, 1).await;
    d.clock.sleep(PAST_THE_RESET);
    event(&mut notes, "run.waiting", "run:2").await;
    assert_eq!(stands(&client, 2).await, ASKS);
    let notice = noticed(&mut d).await;
    let one = "May developer go on? Open Pixelbots to answer.";
    assert_eq!(notice.body, one, "the stopped one isn't counted");
    cancel(&client, 2).await;
    switch(&client, true).await;
    let statuses = runs(&client).await.into_iter().map(|run| run.status);
    assert!(statuses.into_iter().all(|s| s == RunStatus::Cancelled));
    assert_eq!(d.fake.requests().len(), 2, "nothing went on");
}

/// How often Forge said in the factory's chat that the limit is reached.
async fn told(client: &Client) -> usize {
    let said = history(client, "all").await;
    said.iter()
        .filter(|m| m.limit_resets_at_ms.is_some())
        .count()
}

/// Claude Code has another account now, say: the run goes on at once, and
/// the reset it waited for starts it no second time.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_you_resume_before_the_reset_goes_on_at_once_and_only_once() {
    let d = Daemon::start([at_the_limit(), FakeTurn::text("Done.")]).await;
    let (client, mut notes) = d.watcher().await;
    reach_it(&client, &mut notes, 1).await;
    let resumed = resume(&client, 1).await.expect("your word");
    assert_eq!(resumed.status, RunStatus::Queued);
    event(&mut notes, "run.completed", "run:1").await;

    // Another run's reset, after the first's: that has been looked at too.
    d.fake.push([at_the_limit(), FakeTurn::text("Done too.")]);
    post(&client, "all", "@developer hi").await;
    event(&mut notes, "run.waiting", "run:2").await;
    d.clock.sleep(PAST_THE_RESET);
    event(&mut notes, "run.completed", "run:2").await;
    let ended = (RunStatus::Completed, None, Standing::Finished);
    assert_eq!(stands(&client, 1).await, ended);
    assert_eq!(queued(&client).await, 2, "as it was asked, and once more");
    assert_eq!(d.fake.requests().len(), 4);
}

/// The other account is at its limit too.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_you_resume_early_that_meets_the_limit_again_waits_again() {
    let d = Daemon::start([at_the_limit(), at_the_limit(), FakeTurn::text("Done.")]).await;
    let (client, mut notes) = d.watcher().await;
    reach_it(&client, &mut notes, 1).await;
    resume(&client, 1).await.expect("your word");
    event(&mut notes, "run.waiting", "run:1").await;
    assert_eq!(stands(&client, 1).await, WAITS);
    assert_eq!(told(&client).await, 2, "a notice of its own");
    d.clock.sleep(PAST_THE_RESET);
    event(&mut notes, "run.completed", "run:1").await;
    assert_eq!(queued(&client).await, 3, "once for both resets");
    assert_eq!(d.fake.requests().len(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_reaches_the_limit_again_waits_again() {
    let d = Daemon::start([at_the_limit(), at_the_limit(), FakeTurn::text("Done.")]).await;
    let (client, mut notes) = d.watcher().await;
    reach_it(&client, &mut notes, 1).await;
    d.clock.sleep(PAST_THE_RESET);
    event(&mut notes, "run.waiting", "run:1").await;
    assert_eq!(stands(&client, 1).await, WAITS);
    d.clock.sleep(PAST_THE_RESET);
    event(&mut notes, "run.completed", "run:1").await;
    assert_eq!(d.fake.requests().len(), 3);
}
