//! Optional reports before, at and after the first start, across SIGKILL.
//! Only a temporary home and the fake Claude binary are used. SQL fixture
//! deadlines are made overdue while forged is stopped, never by sleeping.

use super::{Forged, WAIT};
use forge::Client;
use forge_core::Clock;
use forge_core::authz::Authorization;
use forge_core::config::ChatSection;
use forge_core::run::{RunMode, WorkspaceKind};
use forge_llm::{FakeModel, FakeTurn};
use forge_proto::{CardInfo, MessageInfo, RunStatus, RunSummary, method};
use forge_store::cards::By;
use forge_store::runs::{NewRun, StartedBy};
use forge_store::{Store, cards, reports, runs, snapshots};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::timeout;

async fn until<T>(what: &str, look: impl AsyncFn() -> Option<T>) -> T {
    timeout(WAIT, async {
        loop {
            if let Some(found) = look().await {
                return found;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("never: {what}"))
}

async fn list(you: &Client) -> Vec<RunSummary> {
    you.call(method::RUN_LIST, json!({ "limit": 100 }))
        .await
        .expect("runs")
}

async fn history(you: &Client) -> Vec<MessageInfo> {
    you.call(
        method::CHANNEL_HISTORY,
        json!({ "channel": "export", "limit": 100 }),
    )
    .await
    .expect("history")
}

fn store(home: &Path) -> Store {
    Store::open(&home.join("factories/test-factory/forge.db")).expect("temporary store")
}

async fn completion(you: &Client, factory: &Path) {
    let _: Value = you
        .call(method::FACTORY_REGISTER, json!({ "path": factory }))
        .await
        .expect("register");
    let _: Value = you
        .call(method::PROJECT_NEW, json!({ "name": "export" }))
        .await
        .expect("project");
    let card: CardInfo = you
        .call(
            method::CARD_CREATE,
            json!({ "project": "export", "title": "Export", "column": "review" }),
        )
        .await
        .expect("card");
    let _: CardInfo = you
        .call(
            method::CARD_MOVE,
            json!({ "number": card.number, "version": card.version, "column": "done" }),
        )
        .await
        .expect("done");
}

async fn overdue(home: &Path) {
    let now = forge_core::SystemClock.now_ms();
    store(home)
        .write(now, |tx| {
            tx.conn().execute(
                "UPDATE report_batches SET ready_at = ?1 WHERE closed_at IS NULL",
                [tx.now_ms()],
            )?;
            Ok(())
        })
        .await
        .expect("make the stopped fixture's deadline due");
}

async fn speaking(you: &Client, home: &Path, after: u64) -> RunSummary {
    until("a new report speaks", async || {
        let run = list(you)
            .await
            .into_iter()
            .find(|r| r.mode == "roll_call" && r.number > after)?;
        home.join("sessions")
            .join(&run.id)
            .join("fake-claude.held")
            .exists()
            .then_some(run)
    })
    .await
}

async fn new_round(home: &Path) {
    let now = forge_core::SystemClock.now_ms() - reports::BATCH_MS;
    store(home)
        .write(now, |tx| {
            let c = cards::get(tx.conn(), 1)?.expect("the completed card");
            let c = cards::move_to(tx, 1, c.version, forge_core::board::Column::Ready, By::You)?;
            cards::move_to(tx, 1, c.version, forge_core::board::Column::Done, By::You)?;
            Ok(())
        })
        .await
        .expect("a distinct completion while forged is stopped");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_report_survives_a_kill_before_start_but_never_retries_after_it_started_speaking() {
    let home = tempfile::tempdir().unwrap();
    let factory = forge_testkit::temp_factory();
    let fake = Arc::new(FakeModel::scripted(
        [
            FakeTurn::text("The old work is complete and unchecked."),
            FakeTurn::text("The new work is complete and unchecked."),
        ],
        Duration::ZERO,
    ));
    let socket = home.path().join("model.sock");
    let listener = tokio::net::UnixListener::bind(&socket).unwrap();
    // Owned by this test; its runtime cancels the fake socket on return.
    let model = tokio::spawn(forge_llm::serve(Arc::clone(&fake), listener));
    let forged = Forged::start(home.path()).await;
    completion(&forged.client().await, factory.path()).await;
    forged.kill(); // The fixed batch hasn't reached its deadline.
    assert_eq!(
        store(home.path())
            .read(|c| reports::ready(c, i64::MAX))
            .await
            .unwrap()
            .len(),
        1
    );
    overdue(home.path()).await;

    let vars = [
        ("FORGE_FAKE_HOLD", "spoke"),
        ("FORGE_FAKE_MODEL", socket.to_str().unwrap()),
    ];
    let forged = Forged::start_with(home.path(), &vars).await;
    let you = forged.client().await;
    let first = speaking(&you, home.path(), 0).await;
    assert_eq!(fake.requests().len(), 1);
    assert!(
        history(&you).await.iter().all(|m| m.author != "lead"),
        "no streamed report"
    );
    forged.kill(); // A partial reply must not become a later chat update.

    // A distinct completion is the restart's positive control. The old
    // batch stays closed, and a new round gets exactly one new report.
    new_round(home.path()).await;
    let forged = Forged::start_with(home.path(), &vars).await;
    let you = forged.client().await;
    let next = speaking(&you, home.path(), first.number).await;
    std::fs::write(
        home.path()
            .join("sessions")
            .join(&next.id)
            .join("fake-claude.go"),
        "",
    )
    .unwrap();
    until("the distinct report completes", async || {
        list(&you)
            .await
            .into_iter()
            .find(|r| r.number == next.number && r.status == RunStatus::Completed)
    })
    .await;
    let all = list(&you).await;
    assert_eq!(all.len(), 2, "no crash retry");
    assert_eq!(
        all.iter()
            .find(|r| r.number == first.number)
            .unwrap()
            .status,
        RunStatus::Failed
    );
    let text = history(&you).await;
    assert_eq!(
        text.iter()
            .filter(|m| m.author == "lead")
            .map(|m| m.text.as_str())
            .collect::<Vec<_>>(),
        ["The new work is complete and unchecked."]
    );
    assert!(
        text.iter()
            .all(|m| !m.text.contains("interrupted") && !m.text.contains("couldn't answer"))
    );
    let now = forge_core::SystemClock.now_ms();
    assert_eq!(
        store(home.path())
            .read(move |c| reports::started_today(c, now))
            .await
            .unwrap(),
        2
    );
    assert_eq!(fake.requests().len(), 2);
    forged.kill();
    model.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_kill_after_the_first_slot_claim_before_the_conversation_cannot_start_the_model_later() {
    let home = tempfile::tempdir().unwrap();
    let factory = forge_testkit::temp_factory();
    let forged = Forged::start(home.path()).await;
    completion(&forged.client().await, factory.path()).await;
    forged.kill();
    overdue(home.path()).await;
    let now = forge_core::SystemClock.now_ms();
    // Persist exactly the seam at the start boundary: a queued run whose
    // first ordinary slot claim committed, but no journal or model yet.
    store(home.path())
        .write(now, |tx| {
            snapshots::put(tx, "report-snap", "{}")?;
            let batch = reports::ready(tx.conn(), tx.now_ms())?.remove(0);
            reports::queue(tx, batch.id, "claimed-report")?;
            runs::insert(
                tx,
                NewRun {
                    id: "claimed-report",
                    bot: "lead",
                    channel: "export",
                    authorization: Authorization::System,
                    mode: RunMode::RollCall,
                    workspace: WorkspaceKind::None,
                    started_by: StartedBy::Report,
                    config_snapshot: "report-snap",
                    budget_tokens: 1000,
                    budget: None,
                    project: "export",
                    workspace_path: None,
                },
            )?;
            assert!(reports::start(tx, "claimed-report", &ChatSection::default())?.is_some());
            Ok(())
        })
        .await
        .unwrap();
    let forged = Forged::start(home.path()).await;
    let you = forged.client().await;
    until("the consumed queued report is cancelled", async || {
        list(&you)
            .await
            .into_iter()
            .find(|r| r.id == "claimed-report" && r.status == RunStatus::Cancelled)
    })
    .await;
    assert!(
        !home.path().join("sessions/claimed-report").exists(),
        "no model process was started"
    );
    assert!(history(&you).await.iter().all(|m| m.author != "lead"));
    let now = forge_core::SystemClock.now_ms();
    assert_eq!(
        store(home.path())
            .read(move |c| reports::started_today(c, now))
            .await
            .unwrap(),
        1
    );
    forged.kill();
}
