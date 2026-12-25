//! Your message that's only a stop (spec §6.2) ends the runs it's about,
//! starts none, and gets one line from Forge. Only you can stop runs this
//! way, and only with such a message.

use crate::harness::{
    Daemon, MAIN, all_approvals, approvals, call, command, event, file_permissions, history,
    next_ask, post, run_detail, runs,
};
use crate::roll_call_ends::held;
use crate::roll_calls::{SILENT, bot};
use crate::routines::{MANY_LOOKS, project};
use crate::workflows::{TWO, begin, get, start, workflow};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalStatus, CardInfo, PostPreview, PostResult, RunStatus, WorkflowStatus, method,
};
use serde_json::json;

/// What forge said in `place`, oldest first, but for its notices of asks.
async fn forge_said(client: &Client, place: &str) -> Vec<String> {
    let written = history(client, place).await.into_iter();
    let notices = written.filter(|m| m.author == "forge" && m.approval.is_none());
    notices.map(|m| m.text).collect()
}

async fn status(client: &Client, run: u64) -> RunStatus {
    run_detail(client, run).await.run.status
}

/// The number of the one run `posted` started.
fn number(posted: &PostResult) -> u64 {
    assert_eq!(posted.runs.len(), 1, "{posted:?}");
    posted.runs[0].number
}

/// Nothing goes on, and what did was stopped.
async fn all_stopped(client: &Client, count: usize) {
    let all = runs(client).await;
    assert_eq!(all.len(), count, "nothing new started: {all:?}");
    let stopped = |run: &forge_proto::RunSummary| run.status == RunStatus::Cancelled;
    assert!(all.iter().all(stopped), "{all:?}");
}

/// A daemon where developer and lead ask before their first command, and qa
/// does what its script says.
async fn asking() -> (Daemon, tempfile::TempDir) {
    let d = Daemon::start_with([], |f| bot(f, "qa")).await;
    let project = d.new_project(&[]).await;
    for name in ["Developer", "Lead"] {
        d.fake.push_for(name, std::iter::repeat_n(command("ls"), 4));
    }
    (d, project)
}

/// The evening this is about (card #97): "Stop guys" did nothing, and
/// "@all stop" started nine runs more while those that were meant went on.
#[tokio::test(flavor = "multi_thread")]
async fn stop_guys_ends_every_run_in_the_chat_and_starts_none() {
    let mut d = Daemon::start_with([], |f| bot(f, "qa")).await;
    d.session_env = vec![("FORGE_FAKE_HOLD".into(), "unsaved".into())];
    d.restart().await;
    let client = d.client().await;
    let called = post(&client, "all", "@all @developer how is it going?").await;
    assert_eq!(called.runs.len(), 3);
    held(&d, &called).await;

    let stop = post(&client, "all", "Stop guys").await;
    assert_eq!(stop.runs, []);
    assert_eq!(stop.message.text, "Stop guys", "it's kept as you wrote it");
    all_stopped(&client, 3).await;
    // The newest first.
    let mut stopped: Vec<_> = called.runs.iter().collect();
    stopped.sort_by_key(|run| std::cmp::Reverse(run.number));
    let each = stopped
        .iter()
        .map(|run| format!("{} #{}", run.bot, run.number));
    let line = format!("Stopped 3 runs: {}.", each.collect::<Vec<_>>().join(", "));
    assert_eq!(forge_said(&client, "all").await, [line.as_str()]);

    let again = post(&client, "all", "@all stop").await;
    assert_eq!(again.runs, []);
    all_stopped(&client, 3).await;
    assert_eq!(
        forge_said(&client, "all").await,
        [line.as_str(), "Nothing is running here."]
    );
    assert_eq!(d.fake.requests().len(), 0, "no model read any of it");
}

/// Nothing to confirm: it's sent as you press Enter. What only begins with
/// a stop is an ordinary message.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_is_sent_at_once_and_a_request_that_begins_with_it_isnt_one() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let preview = async |channel: &str, text: &str| -> PostPreview {
        let params = json!({ "channel": channel, "text": text });
        call(&client, method::CHANNEL_PREVIEW, params).await
    };
    for (channel, text) in [
        ("all", "@all stop"),
        ("all", "@developer stop"),
        ("@developer", "stop"),
        ("all", "@all stop\nfrom board · #61"),
    ] {
        let stop = preview(channel, text).await;
        assert!(!stop.mentioned && stop.runs.is_empty(), "{text}: {stop:?}");
        assert_eq!(post(&client, channel, text).await.runs, [], "{text}");
    }
    let asks = "@developer stop using unwrap";
    assert_eq!(preview("all", asks).await.runs.len(), 1);
    assert_eq!(post(&client, "all", asks).await.runs.len(), 1);
    let chat = "stop the login form from flashing";
    assert_eq!(post(&client, "@developer", chat).await.runs.len(), 1);
}

/// Each stop ends the runs it names, where it's written, and what they
/// asked you goes with them.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_ends_the_named_bots_runs_there_and_no_others() {
    let (d, _project) = asking().await;
    let (client, mut notes) = d.watcher().await;
    let made = json!({ "title": "Export", "assignee": { "bot": "developer" } });
    let card: CardInfo = call(&client, method::CARD_CREATE, made).await;
    let lead = number(&post(&client, "all", "@lead look").await);
    let here = number(&post(&client, "all", "@developer look").await);
    let take = format!("take #{}", card.number);
    let of_card = number(&post(&client, "@developer", &take).await);
    let at_work = "developer is still at work on #1.";
    for _ in 0..3 {
        next_ask(&mut notes).await;
    }
    assert_eq!(
        run_detail(&client, of_card).await.run.card,
        Some(card.number),
        "it's the card's own run"
    );

    post(&client, "all", "@developer stop").await;
    let now = [lead, here, of_card].map(|run| status(&client, run));
    let [lead_now, here_now, card_now] = now;
    assert_eq!(lead_now.await, RunStatus::Waiting);
    assert_eq!(here_now.await, RunStatus::Cancelled);
    assert_eq!(card_now.await, RunStatus::Waiting);
    let mut open: Vec<_> = approvals(&client).await.iter().map(|a| a.run).collect();
    open.sort_unstable();
    assert_eq!(open, [Some(lead), Some(of_card)], "its ask is withdrawn");
    let withdrawn = all_approvals(&client).await;
    let withdrawn = withdrawn.iter().find(|a| a.run == Some(here));
    assert_eq!(withdrawn.expect("its ask").status, ApprovalStatus::Expired);

    post(&client, "all", "@developer stop").await;
    post(&client, "all", "stop, everyone").await;
    post(&client, "@developer", "Stop").await;
    assert_eq!(status(&client, lead).await, RunStatus::Cancelled);
    assert_eq!(status(&client, of_card).await, RunStatus::Waiting);
    assert_eq!(
        forge_said(&client, "all").await,
        [
            format!("Stopped 1 run: developer #{here}. {at_work}"),
            format!("Nothing is running here. {at_work}"),
            format!("Stopped 1 run: lead #{lead}. {at_work}"),
        ]
    );
    assert_eq!(
        forge_said(&client, "@developer").await,
        [format!("Nothing is running here. {at_work}")]
    );

    post(&client, "#1", "Stop").await;
    all_stopped(&client, 3).await;
    let line = format!("Stopped 1 run: developer #{of_card}.");
    assert_eq!(forge_said(&client, "#1").await.last(), Some(&line));
    assert_eq!(approvals(&client).await, []);
}

/// With one run at a time the second waits for its turn: the stop comes
/// before it, and it never starts.
#[tokio::test(flavor = "multi_thread")]
async fn a_queued_run_never_starts_after_a_stop() {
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
    let first = post(&client, "all", "@developer look").await;
    held(&d, &first).await;
    // Not the lead's, which has a place of its own (`leads_place.rs`).
    let second = number(&post(&client, "all", "@developer look here too").await);
    assert_eq!(status(&client, second).await, RunStatus::Queued);

    post(&client, "all", "stop").await;
    all_stopped(&client, 2).await;
    // The place is free again, and the stopped run doesn't take it.
    let third = post(&client, "all", "@developer look again").await;
    held(&d, &third).await;
    assert_eq!(status(&client, second).await, RunStatus::Cancelled);
    assert_eq!(run_detail(&client, second).await.steps, []);
}

/// The run its question started ends with the one you stop.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_runs_question_stops_with_it() {
    let ask = json!({ "bot": "lead", "question": "What's an account?" });
    let read = json!({ "path": "notes.md" });
    let script = [
        FakeTurn::call("", "ask_bot", &ask),
        FakeTurn::call("", "read_file", &read),
    ];
    let d = Daemon::start_with(script, |f| {
        file_permissions(f, "lead", "read = \"ask\"");
    })
    .await;
    let _project = d
        .new_project(&[("notes.md", "An account holds money.")])
        .await;
    let (client, mut notes) = d.watcher().await;
    let asker = number(&post(&client, "all", "@developer look").await);
    next_ask(&mut notes).await;
    post(&client, "all", "@developer stop").await;
    let question = format!("run:{}", asker + 1);
    event(&mut notes, "run.cancelled", &question).await;
    all_stopped(&client, 2).await;
    assert_eq!(
        approvals(&client).await,
        [],
        "what it asked you is withdrawn"
    );
    let line = format!("Stopped 1 run: developer #{asker}.");
    assert_eq!(forge_said(&client, "all").await, [line]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_workflows_step_goes_on_and_the_line_says_how_to_stop_it() {
    let d = Daemon::start_with([command("ls")], |f| workflow(f, "two", TWO)).await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let started = start(&client, begin("two", Some(MAIN))).await;
    let n = started.expect("it starts").number;
    next_ask(&mut notes).await;
    let before = forge_said(&client, MAIN).await.len();

    for text in ["stop", "@lead stop", "@developer stop"] {
        post(&client, MAIN, text).await;
    }
    assert_eq!(status(&client, 1).await, RunStatus::Waiting);
    assert_eq!(get(&client, n).await.status, WorkflowStatus::Running);
    assert_eq!(approvals(&client).await.len(), 1, "it still asks");
    let line = format!(
        "The workflow `two` goes on, with lead's #1: `forge workflow cancel {n}` stops it."
    );
    assert_eq!(
        forge_said(&client, MAIN).await[before..],
        [line.clone(), line, "Nothing is running here.".into()]
    );
}

/// On a card it ends the runs that talk there, and no other.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_on_a_card_ends_the_runs_there() {
    let (d, _project) = asking().await;
    let (client, mut notes) = d.watcher().await;
    let _: CardInfo = call(&client, method::CARD_CREATE, json!({ "title": "Export" })).await;
    let elsewhere = number(&post(&client, "all", "@developer look at #1").await);
    let there = number(&post(&client, "#1", "@lead look").await);
    for _ in 0..2 {
        next_ask(&mut notes).await;
    }

    let stop = json!({ "channel": "#1", "text": "stop" });
    let would: PostPreview = call(&client, method::CHANNEL_PREVIEW, stop).await;
    assert!(!would.mentioned && would.runs.is_empty(), "{would:?}");
    assert_eq!(post(&client, "#1", "stop").await.runs, []);
    assert_eq!(status(&client, there).await, RunStatus::Cancelled);
    assert_eq!(status(&client, elsewhere).await, RunStatus::Waiting);
    post(&client, "all", "@lead stop").await;
    let line = format!("Stopped 1 run: lead #{there}.");
    assert_eq!(forge_said(&client, "#1").await, [line]);
    assert_eq!(
        forge_said(&client, "all").await,
        ["Nothing is running here."]
    );
}

/// A bot's words and what `!` printed stop nothing.
#[tokio::test(flavor = "multi_thread")]
async fn only_your_message_stops_runs() {
    let (d, _project) = asking().await;
    let (client, mut notes) = d.watcher().await;
    let going = number(&post(&client, "all", "@developer look").await);
    next_ask(&mut notes).await;

    // A bot writes it.
    d.fake.push_for("qa", [FakeTurn::text("@all stop")]);
    let writes = number(&post(&client, "all", "@qa what do you say?").await);
    event(&mut notes, "run.completed", &format!("run:{writes}")).await;

    // `!` prints it: in the lead's chat for you alone, in another bot's
    // for it.
    d.fake.push_for("qa", [FakeTurn::text(SILENT)]);
    for channel in ["all", "@qa"] {
        let ran = json!({ "channel": channel, "command": "stop", "cwd": "/", "output": "stop",
            "exit_code": 0 });
        let recorded: PostResult = call(&client, method::SHELL_RECORD, ran).await;
        assert_eq!(recorded.runs.len(), usize::from(channel == "@qa"));
    }

    tokio::time::sleep(MANY_LOOKS).await;
    assert_eq!(status(&client, going).await, RunStatus::Waiting);
    for channel in ["all", "@qa"] {
        let said = forge_said(&client, channel).await;
        assert_eq!(said, [] as [String; 0], "{channel}");
    }
    let cancelled = |run: &forge_proto::RunSummary| run.status == RunStatus::Cancelled;
    assert!(!runs(&client).await.iter().any(cancelled));
}
