//! What a card's run left the lead (ADR 52), across SIGKILL: before the
//! lead's run is there, it's made after the restart, once; in the middle of
//! it, it isn't tried again, and the note waits for the lead's next run.

use super::{Forged, WAIT};
use forge::Client;
use forge_core::run::RunStatus;
use forge_llm::{FakeModel, FakeTurn};
use forge_proto::{CardInfo, RunStatus as Status, RunSummary, method};
use forge_store::notes::{self, NewNote, findings};
use forge_store::{Store, runs};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::timeout;

fn store(home: &Path) -> Store {
    Store::open(&home.join("factories/test-factory/forge.db")).expect("the store")
}

/// The lead's run that passes findings on, once `ready` takes it.
async fn passes_on(you: &Client, ready: impl Fn(&RunSummary) -> bool) -> RunSummary {
    timeout(WAIT, async {
        loop {
            let all: Vec<RunSummary> = you
                .call(method::RUN_LIST, json!({ "limit": 100 }))
                .await
                .expect("runs");
            let mut found = all.into_iter().filter(|r| r.mode == "roll_call");
            if let Some(run) = found.next().filter(&ready) {
                assert!(found.next().is_none(), "one run of the lead's");
                return run;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the lead's run")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_finding_is_passed_on_once_after_a_kill_and_never_tried_twice() {
    let home = tempfile::tempdir().unwrap();
    let factory = forge_testkit::temp_factory();
    let fake = Arc::new(FakeModel::scripted(
        [FakeTurn::text("It should know.")],
        Duration::ZERO,
    ));
    let socket = home.path().join("model.sock");
    let listener = tokio::net::UnixListener::bind(&socket).unwrap();
    // Owned by this test; its runtime cancels the fake socket on return.
    let model = tokio::spawn(forge_llm::serve(Arc::clone(&fake), listener));
    let forged = Forged::start(home.path()).await;
    let you = forged.client().await;
    let _: Value = you
        .call(
            method::FACTORY_REGISTER,
            json!({ "path": factory.path().to_str() }),
        )
        .await
        .expect("register");
    let card = json!({ "title": "Export", "column": "ready", "assignee": { "bot": "developer" } });
    let _: CardInfo = you.call(method::CARD_CREATE, card).await.expect("a card");
    forged.kill();

    // The seam a kill leaves: the card's run has ended and its finding is
    // stored, but the lead's run isn't there yet.
    let left = store(home.path())
        .write(1, |tx| {
            let run = runs::of_card(tx.conn(), 1)?.remove(0);
            let new = NewNote {
                from_bot: "developer",
                to_bot: "lead",
                body: "Use semicolons.",
                run_id: &run.id,
            };
            let note = notes::send(tx, new)?.expect("room");
            findings::set_aside(tx, note.id)?;
            let ended = "UPDATE runs SET status = ?1";
            tx.conn().execute(ended, [RunStatus::Completed.as_str()])?;
            Ok(note.id)
        })
        .await
        .expect("the seam")
        .0;

    let vars = [
        ("FORGE_FAKE_HOLD", "spoke"),
        ("FORGE_FAKE_MODEL", socket.to_str().unwrap()),
    ];
    let forged = Forged::start_with(home.path(), &vars).await;
    let you = forged.client().await;
    let held = |run: &RunSummary| {
        let session = home.path().join("sessions").join(&run.id);
        session.join("fake-claude.held").exists()
    };
    let first = passes_on(&you, held).await;
    let opened = &fake.requests()[0].messages;
    assert!(
        opened.iter().any(|m| m.content.contains("Use semicolons.")),
        "{opened:?}"
    );
    forged.kill(); // In the middle of the lead's run.

    let forged = Forged::start_with(home.path(), &vars).await;
    let you = forged.client().await;
    let ended = passes_on(&you, |run| run.status == Status::Failed).await;
    assert_eq!(ended.number, first.number);
    let (ready, next) = store(home.path())
        .read(|c| Ok((findings::ready(c)?, notes::for_run(c, "lead")?)))
        .await
        .expect("the store reads");
    assert!(ready.is_empty(), "it isn't tried again");
    assert_eq!(next.iter().map(|n| n.id).collect::<Vec<_>>(), [left]);
    assert_eq!(fake.requests().len(), 1);
    forged.kill();
    model.abort();
}
