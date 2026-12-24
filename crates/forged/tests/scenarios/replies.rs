//! A bot's replies as they're written and as they're stored (spec §14.2):
//! a reply's `run.delta` pieces and its message carry its number in its
//! run, 0 for the first and one more for each next, also after a restart.

use crate::harness::{Daemon, WAIT, file_permissions, post, resolve, run_to_end, runs};
use forge_llm::FakeTurn;
use forge_proto::{EventRecord, GrantScope, MessageInfo, Notification, RunDelta, notify};
use serde_json::json;
use std::collections::BTreeMap;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

/// What a client saw of bots' replies.
#[derive(Debug, Default)]
struct Seen {
    /// Each reply's pieces, joined, by its number.
    streamed: BTreeMap<u32, String>,
    /// Each stored reply's number and text, by its message's place.
    stored: BTreeMap<i64, (Option<u32>, String)>,
    /// The permission asks raised.
    asks: Vec<u64>,
    /// What came, in order: `run.*` events by kind, pieces as `piece N`.
    order: Vec<String>,
}

impl Seen {
    fn take(&mut self, n: Notification) {
        if n.method == notify::RUN_DELTA {
            let d: RunDelta = serde_json::from_value(n.params).expect("a run.delta");
            self.streamed.entry(d.reply).or_default().push_str(&d.text);
            self.order.push(format!("piece {}", d.reply));
            return;
        }
        let e: EventRecord = serde_json::from_value(n.params).expect("an event");
        if e.kind.starts_with("run.") {
            self.order.push(e.kind.clone());
        }
        match e.kind.as_str() {
            "message.posted" => {
                let m: MessageInfo = serde_json::from_value(e.data).expect("a message");
                if m.author_kind == "bot" {
                    self.stored.insert(m.seq, (m.reply, m.text));
                }
            }
            "approval.requested" => self.asks.push(e.data["id"].as_u64().expect("an id")),
            _ => {}
        }
    }

    /// `replies` replies are stored, and each streamed whole under its
    /// number.
    fn whole(&self, replies: usize) -> bool {
        self.stored.len() == replies
            && self
                .stored
                .values()
                .all(|(n, text)| n.and_then(|n| self.streamed.get(&n)) == Some(text))
    }

    /// After the run's last wait, a client hears it runs again before it
    /// gets a piece of reply `number`: clients ignore a stopped run's
    /// pieces until then (spec §14.2).
    fn ran_again_before(&self, number: u32) -> bool {
        let piece = format!("piece {number}");
        let Some(waited) = self.order.iter().rposition(|k| k == "run.waiting") else {
            return false;
        };
        let after = &self.order[waited..];
        let first = after.iter().position(|k| *k == piece);
        first.is_some_and(|at| after[..at].iter().any(|k| k == "run.running"))
    }

    fn replies(&self) -> Vec<(Option<u32>, &str)> {
        self.stored
            .values()
            .map(|(n, text)| (*n, text.as_str()))
            .collect()
    }
}

/// Take notifications until `done` says what's seen is enough.
async fn watch(
    notes: &mut UnboundedReceiver<Notification>,
    seen: &mut Seen,
    done: impl Fn(&Seen) -> bool,
) {
    let waited = timeout(WAIT, async {
        while !done(seen) {
            seen.take(notes.recv().await.expect("notification"));
        }
    })
    .await;
    assert!(waited.is_ok(), "not seen in time: {seen:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn each_reply_streams_and_is_stored_under_the_next_number() {
    let d = Daemon::start_with(
        [
            FakeTurn::call("Let me look.", "read_file", &json!({ "path": "notes.txt" })),
            FakeTurn::text("It says hi."),
        ],
        |f| file_permissions(f, "developer", "read = \"always\""),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    forge_testkit::write(dir.path(), "notes.txt", "hi\n");
    d.link(dir.path()).await;
    let (client, mut notes) = d.streams().await;

    post(&client, "all", "@developer read the notes").await;
    let mut seen = Seen::default();
    watch(&mut notes, &mut seen, |s| s.whole(2)).await;

    assert_eq!(
        seen.replies(),
        [(Some(0), "Let me look."), (Some(1), "It says hi.")]
    );
    assert_eq!(
        seen.streamed.keys().copied().collect::<Vec<_>>(),
        [0, 1],
        "no piece under another number"
    );
}

/// The factory page has a line for each run: what it was asked and what
/// came of it, as you and its bot wrote it.
#[tokio::test(flavor = "multi_thread")]
async fn a_listed_run_says_what_was_asked_and_how_its_last_reply_begins() {
    let long = format!("It says hi.{}", " And so on.".repeat(60));
    let d = Daemon::start_with(
        [
            FakeTurn::call("Let me look.", "read_file", &json!({ "path": "notes.txt" })),
            FakeTurn::text(&long),
        ],
        |f| file_permissions(f, "developer", "read = \"always\""),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    forge_testkit::write(dir.path(), "notes.txt", "hi\n");
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;

    let asked = "@developer read the notes";
    let detail = run_to_end(&client, &mut notes, asked, "completed").await;
    assert_eq!(detail.said.as_deref(), Some(long.as_str()), "whole");
    let listed = runs(&client).await.remove(0);
    assert_eq!(listed.asked.as_deref(), Some(asked));
    let said = listed.said.expect("its reply's beginning");
    assert!(said.starts_with("It says hi. And so on."), "{said}");
    assert!(said.len() < long.len(), "not all of a long one");
    assert_eq!(listed.routine, None, "you started it");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_driven_again_after_a_restart_numbers_on_from_its_last_reply() {
    let mut d = Daemon::start([
        FakeTurn::call(
            "Let me check.",
            "run_command",
            &json!({ "command": "echo later", "reason": "to check" }),
        ),
        FakeTurn::text("Done."),
    ])
    .await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.streams().await;
    post(&client, "all", "@developer check").await;
    let mut seen = Seen::default();
    watch(&mut notes, &mut seen, |s| s.whole(1) && !s.asks.is_empty()).await;
    drop((client, notes));

    d.restart().await;
    let (client, mut notes) = d.streams().await;
    resolve(&client, seen.asks[0], GrantScope::Once, None)
        .await
        .expect("the answer is taken");
    watch(&mut notes, &mut seen, |s| s.whole(2)).await;

    assert_eq!(
        seen.replies(),
        [(Some(0), "Let me check."), (Some(1), "Done.")]
    );
    assert!(seen.ran_again_before(1), "{:?}", seen.order);
}

/// A session that holds its call open while you answer goes on in place:
/// forged says the run runs again before it streams its next reply.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_you_answered_runs_again_before_it_streams() {
    let d = Daemon::start([
        FakeTurn::call(
            "Let me check.",
            "run_command",
            &json!({ "command": "echo later", "reason": "to check" }),
        ),
        FakeTurn::text("Done."),
    ])
    .await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.streams().await;
    post(&client, "all", "@developer check").await;
    let mut seen = Seen::default();
    watch(&mut notes, &mut seen, |s| s.whole(1) && !s.asks.is_empty()).await;
    resolve(&client, seen.asks[0], GrantScope::Once, None)
        .await
        .expect("the answer is taken");
    watch(&mut notes, &mut seen, |s| s.whole(2)).await;

    assert_eq!(
        seen.replies(),
        [(Some(0), "Let me check."), (Some(1), "Done.")]
    );
    assert!(seen.ran_again_before(1), "{:?}", seen.order);
}
