//! What a subscription hands over, with the test in the place of the phone's
//! channel. Every home and factory is made for its test.

use super::*;
use crate::daemon::Daemon;
use crate::phone::pieces::tests::piece;
use crate::testing::forged_with_factory;
use forge_proto::{EventRecord, RunDelta};
use serde_json::{Value, json};
use std::time::Duration;
use tempfile::TempDir;
use tokio::time::{pause, timeout};

/// For what comes at once: a test that waits longer hangs.
const SOON: Duration = Duration::from_secs(20);

struct Near {
    daemon: Arc<Daemon>,
    host: Arc<FactoryHost>,
    follows: Follows,
    _home: TempDir,
}

impl Near {
    async fn new() -> Self {
        let (home, daemon, host) = forged_with_factory().await;
        Self {
            daemon,
            host,
            follows: Follows::none(),
            _home: home,
        }
    }

    async fn begins(&mut self, params: Value) {
        let begun = Subscription::begin(&self.daemon, params).await.unwrap();
        self.follows.begin(begun);
    }

    async fn happens(&self, kinds: &'static [&'static str], data: Value) {
        let write = move |tx: &mut forge_store::Tx<'_>| {
            for kind in kinds {
                tx.event(kind, "test", data.clone())?;
            }
            Ok(())
        };
        self.host.write(1, write).await.unwrap();
    }

    async fn last(&self) -> i64 {
        self.host.store.read(events::last_seq).await.unwrap()
    }

    async fn next(&mut self) -> Notification {
        let line = timeout(SOON, self.follows.next()).await;
        serde_json::from_str(&line.expect("a line").unwrap()).unwrap()
    }

    async fn event(&mut self) -> EventRecord {
        let note = self.next().await;
        assert_eq!(note.method, notify::EVENT);
        serde_json::from_value(note.params).unwrap()
    }

    async fn delta(&mut self) -> RunDelta {
        let note = self.next().await;
        assert_eq!(note.method, notify::RUN_DELTA);
        serde_json::from_value(note.params).unwrap()
    }

    fn writes(&self, text: &str) {
        self.host.deltas.send(piece("r1", 0, text)).unwrap();
    }

    /// The events in the log that a phone is sent, by number and kind.
    async fn sent(&self) -> Vec<(i64, String)> {
        let all = self.host.store.read(|c| events::after(c, 0, 100_000));
        let all = all.await.unwrap().into_iter();
        let sent = all.filter(|event| calls::event(&event.kind));
        sent.map(|event| (event.seq, event.kind)).collect()
    }
}

/// One of every group there is, those a phone isn't sent in between.
const KINDS: &[&str] = &[
    "memory.saved",
    "message.posted",
    "git.snapshot",
    "run.queued",
    "mcp.called",
    "approval.requested",
    "project.made",
    "project.linked",
    "card.moved",
    "note.sent",
    "channel.created",
    "setup.started",
    "routine.fired",
    "workflow.running",
    "artifact.pinned",
    "factory.trusted",
    "factory.loaded",
    "permission.decided",
    "tool.called",
    "later.kind",
];

/// Some happened before, some while the missed ones are sent, and some
/// after: each of its groups comes once, in order, and no other at all.
#[tokio::test]
async fn whats_missed_and_what_comes_is_whole_and_only_of_its_groups() {
    let mut near = Near::new().await;
    near.happens(KINDS, json!({})).await;
    near.begins(json!({ "since_seq": 0 })).await;
    let mut seen = Vec::new();
    for _ in 0..3 {
        let event = near.event().await;
        seen.push((event.seq, event.kind));
        near.happens(KINDS, json!({})).await;
    }
    while seen.len() < near.sent().await.len() {
        let event = near.event().await;
        assert_eq!(event.factory, near.host.id);
        seen.push((event.seq, event.kind));
    }
    // It waits for the next now.
    near.happens(KINDS, json!({})).await;
    for _ in 0..9 {
        let event = near.event().await;
        seen.push((event.seq, event.kind));
    }
    assert_eq!(seen, near.sent().await);
    assert!(seen.iter().any(|(_, kind)| kind == "project.made"));
}

#[tokio::test]
async fn without_a_number_only_what_comes_is_sent() {
    let mut near = Near::new().await;
    near.happens(KINDS, json!({})).await;
    let last = near.last().await;
    near.begins(json!({})).await;
    near.happens(&["card.moved"], json!({})).await;
    assert_eq!(near.event().await.seq, last + 1);
}

/// The phone says anew what it has seen: were the one before to go on, it
/// would get events twice.
#[tokio::test]
async fn a_factory_is_followed_once_the_newer_time() {
    let mut near = Near::new().await;
    near.begins(json!({})).await;
    near.happens(&["card.moved", "card.held"], json!({})).await;
    let last = near.last().await;
    // The first waits to be taken.
    let has_one = async {
        while near.follows.notes.is_empty() {
            tokio::task::yield_now().await;
        }
    };
    timeout(SOON, has_one).await.unwrap();
    near.begins(json!({ "since_seq": last - 1, "factory": near.host.id }))
        .await;
    near.happens(&["card.created"], json!({})).await;
    assert_eq!(near.event().await.kind, "card.held");
    assert_eq!(near.event().await.kind, "card.created");
    assert_eq!(near.follows.by.len(), 1);
}

/// A phone that doesn't read has few of them wait in memory.
#[tokio::test]
async fn only_so_much_is_read_ahead() {
    let near = Near::new().await;
    let from = near.last().await;
    let long = json!({ "text": "x".repeat(AHEAD / 4) });
    near.happens(&["card.moved"; 10], long).await;
    let whose = Arc::clone(&near.host);
    let read = move |c: &Connection| Batch::after(c, &whose, from);
    let batch = near.host.store.read(read).await.unwrap();
    assert_eq!((batch.lines.len(), batch.to), (4, from + 4));
    assert!(!batch.is_last);
    // Those it isn't sent are looked through a part at a time too.
    let from = near.last().await;
    near.happens(&["tool.called"; LOOKS + 1], json!({})).await;
    let whose = Arc::clone(&near.host);
    let read = move |c: &Connection| Batch::after(c, &whose, from);
    let batch = near.host.store.read(read).await.unwrap();
    assert_eq!(batch.to, from + i64::try_from(LOOKS).unwrap());
    assert!(!batch.is_last && batch.lines.is_empty());
}

/// The phone is closed for it each time it comes back, so the log has to say
/// which one it is. What the event holds isn't said.
#[tokio::test]
async fn the_log_names_an_event_thats_too_long_for_a_phone() {
    let mut near = Near::new().await;
    let log = crate::log::InMemory::default();
    let to = log.clone();
    let secrets = near.daemon.cfg.secrets.clone();
    let subscriber = crate::log::subscriber(move || to.clone(), secrets);
    let _logging = tracing::subscriber::set_default(subscriber);
    near.begins(json!({})).await;
    near.happens(&["card.moved"], json!({ "text": "x".repeat(LINE / 2) }))
        .await;
    near.event().await;
    assert!(!log.text().contains("too long"), "{}", log.text());
    near.happens(&["message.posted"], json!({ "text": "x".repeat(LINE) }))
        .await;
    near.event().await;
    let said = log.text();
    let (factory, seq) = (&near.host.id, near.last().await);
    let names = [
        format!("factory={factory} seq={seq} "),
        "message.posted".into(),
    ];
    for name in names {
        assert!(said.contains(&name), "{name}: {said}");
    }
    assert!(!said.contains("xxx"), "it holds what was written");
}

/// It isn't left to wait for events that never come.
#[tokio::test]
async fn a_log_that_cant_be_read_is_said() {
    let mut near = Near::new().await;
    near.begins(json!({})).await;
    let breaks = |tx: &mut forge_store::Tx<'_>| {
        tx.event("card.moved", "test", json!({}))?;
        tx.conn().execute("ALTER TABLE events RENAME TO gone", [])?;
        Ok(())
    };
    near.host.write(1, breaks).await.unwrap();
    let said = timeout(SOON, near.follows.next()).await;
    said.expect("it's said").unwrap_err();
}

#[tokio::test]
async fn what_bots_write_comes_only_if_its_asked_for() {
    let mut near = Near::new().await;
    near.begins(json!({ "deltas": false })).await;
    // Nobody listens to them at all.
    let piece = piece("r1", 0, "a");
    near.host.deltas.send(piece).unwrap_err();
    near.begins(json!({ "deltas": true })).await;
    near.writes("b");
    assert_eq!(near.delta().await.text, "b");
}

/// Also when the phone took none for a while, and then all at once.
#[tokio::test]
async fn what_a_run_writes_comes_four_times_a_second() {
    let mut near = Near::new().await;
    near.begins(json!({ "deltas": true })).await;
    near.writes("first ");
    let mut texts = vec![near.delta().await.text];
    // It has read the log by now, which a clock that stands doesn't wait for.
    pause();
    let mut times = vec![Instant::now()];
    let mut wrote = String::from("first ");
    for n in 0..9 {
        for part in 0..3 {
            let word = format!("{n}.{part} ");
            near.writes(&word);
            wrote.push_str(&word);
        }
        if n == 4 {
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
        texts.push(near.delta().await.text);
        times.push(Instant::now());
    }
    for five in times.windows(5) {
        let took = five[4] - five[0];
        assert!(took >= Duration::from_secs(1), "{took:?}");
    }
    while texts.concat() != wrote {
        texts.push(near.delta().await.text);
    }
}
