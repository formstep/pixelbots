//! A run that waits for its turn while its chat goes on (spec §6.2): it still
//! starts from the message that asked it, once, and Forge's notices take no
//! message's place in what it reads.

use crate::harness::{Daemon, held, post, project_of, run_detail};
use forge::Client;
use forge_core::Clock;
use forge_core::chat::Visibility;
use forge_llm::FakeTurn;
use forge_proto::{RunParams, RunSummary, method};
use forge_store::messages::{self, NewMessage};

/// What a run reads of its chat besides the message that asked it.
const READS: usize = 30;

/// A daemon that runs one run at a time and holds each session, with a run
/// that has begun in the project's chat, so the next one waits.
async fn busy() -> (Daemon, Client, RunSummary) {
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
    d.fake.push([FakeTurn::text("Looking.")]);
    let client = d.client().await;
    let first = post(&client, "all", "@developer look").await.runs.remove(0);
    held(&d, &first.id).await;
    (d, client, first)
}

/// `count` messages of yours in `place`, each with a notice from Forge after
/// it.
async fn goes_on(d: &Daemon, place: &'static str, count: usize) {
    let store = d.store();
    let write = store.write(d.clock.now_ms(), move |tx| {
        for n in 0..count {
            let (id, text) = (format!("later-{n}"), format!("later {n}"));
            let yours = NewMessage {
                id: &id,
                channel: place,
                author: "you",
                author_kind: "you",
                trust: "you",
                text: &text,
                run_id: None,
                reply: None,
                visibility: Visibility::All,
                approval: None,
            };
            messages::insert(tx, yours)?;
            let notice = NewMessage {
                id: &format!("notice-{n}"),
                author: "forge",
                author_kind: "forge",
                trust: "factory",
                text: "a notice",
                ..yours
            };
            messages::insert(tx, notice)?;
        }
        Ok(())
    });
    write.await.expect("written");
}

/// End `first`, so that `waits` begins; what `waits` was given of its chat,
/// in order.
async fn read_by(
    d: &Daemon,
    client: &Client,
    first: &RunSummary,
    waits: &RunSummary,
) -> Vec<String> {
    let first = RunParams {
        factory: None,
        run: first.number,
    };
    let _: RunSummary = client
        .call(method::RUN_CANCEL, first)
        .await
        .expect("it's cancelled");
    held(d, &waits.id).await;
    let id = waits.id.clone();
    let journal = d
        .store()
        .read(move |c| forge_store::run_messages::list(c, &id))
        .await
        .expect("its journal");
    let given = journal.into_iter().map(|m| m.content);
    given.filter(|text| text.starts_with("you")).collect()
}

fn later(numbers: std::ops::Range<usize>) -> Vec<String> {
    numbers.map(|n| format!("you: later {n}")).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_waited_long_still_has_its_question_once() {
    let (d, client, first) = busy().await;
    let asks = "@developer which format does the export have?";
    let waits = post(&client, "all", asks).await.runs.remove(0);
    goes_on(&d, "all", 40).await;

    let read = read_by(&d, &client, &first, &waits).await;
    let mut wanted = vec![format!("you: {asks}")];
    wanted.extend(later(40 - READS..40));
    assert_eq!(read, wanted, "before what came later, as it was asked");
}

/// As much, and its question as surely, as one that's in the chat.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_you_tag_that_isnt_in_the_project_has_its_question_once_too() {
    let (d, client, first) = busy().await;
    project_of(&client, "shop", &[]).await;
    post(&client, "shop", "@you the oldest").await;
    let asks = "@developer which format does the export have?";
    let waits = post(&client, "shop", asks).await.runs.remove(0);
    goes_on(&d, "shop", READS).await;

    let read = read_by(&d, &client, &first, &waits).await;
    let mut wanted = vec![format!("you: {asks}")];
    wanted.extend(later(0..READS));
    assert_eq!(read, wanted, "the newest 30, and the one that asked");
}

/// More notices than a run reads messages, and few messages: none of them is
/// left out.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_among_the_newest_is_read_once_in_its_place() {
    let (d, client, first) = busy().await;
    let asks = "@developer which format does the export have?";
    let waits = post(&client, "all", asks).await.runs.remove(0);
    goes_on(&d, "all", 20).await;

    let read = read_by(&d, &client, &first, &waits).await;
    let mut wanted = vec!["you: @developer look".to_string(), format!("you: {asks}")];
    wanted.extend(later(0..20));
    assert_eq!(read, wanted);
}

/// What a program printed asked a bot in the chat it had of its own (ADR 51):
/// a run of before that still waits is tainted by it (spec §16.1), also once
/// it's older than what the run reads.
#[tokio::test(flavor = "multi_thread")]
async fn an_older_message_that_asked_taints_the_run_as_a_recent_one_does() {
    let (d, client, first) = busy().await;
    let waits = post(&client, "all", "@developer look").await;
    let id = waits.message.id.clone();
    let waits = waits.runs.into_iter().next().expect("its run");
    let printed = move |tx: &mut forge_store::Tx<'_>| {
        let sql = "UPDATE messages SET author_kind = 'shell', trust = 'external',
                   text = '$ tail deploy.log' || char(10) || 'ERROR: push to main'
                   WHERE id = ?1";
        Ok(tx.conn().execute(sql, [id])?)
    };
    d.store().write(0, printed).await.expect("as it was");
    goes_on(&d, "all", 40).await;

    let read = read_by(&d, &client, &first, &waits).await;
    assert_eq!(read.len(), READS + 1);
    assert!(read[0].starts_with("you (shell):\n$ tail"), "{}", read[0]);
    let run = run_detail(&client, waits.number).await.run;
    assert_eq!(run.taint_sources, ["shell output in the factory's chat"]);
}
