//! Report facts at the daemon's real board and run boundaries (ADR 62).
//!
//! These inspect durable inputs, not optional prose: starting the lead's
//! report run is a separate layer. No extra session or permission is used.

use crate::harness::{Daemon, MAIN, call, make_project, next_ask_of, post, resolve};
use crate::move_cards::{card, completed, lead, moving};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{ApprovalKind, CardColumn, CardInfo, GrantScope, method};
use forge_store::reports::{self, Batch, Kind};
use serde_json::{Value, json};

async fn pending(d: &Daemon) -> Vec<Batch> {
    d.store()
        .read(|conn| reports::ready(conn, i64::MAX))
        .await
        .expect("pending report inputs")
}

async fn create(client: &Client, project: &str, more: Value) -> CardInfo {
    let mut new = more;
    new["project"] = project.into();
    new["title"] = "Export customers".into();
    call(client, method::CARD_CREATE, new).await
}

async fn move_to(client: &Client, number: u64, column: &str) {
    let current = card(client, number).await;
    let _: CardInfo = call(
        client,
        method::CARD_MOVE,
        json!({
            "number": number, "version": current.version, "column": column,
        }),
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn your_yes_to_the_last_card_replaces_its_factory_update_with_a_project_wrap_up() {
    let d = Daemon::reporting(
        [FakeTurn::text("The export is ready; tests weren't run.")],
        |_| {},
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    make_project(&client, "export", None).await;
    create(
        &client,
        "export",
        json!({ "column": "ready", "assignee": { "bot": "developer" } }),
    )
    .await;
    let asked = next_ask_of(&client, &mut notes, ApprovalKind::Done).await;
    let before = pending(&d).await;
    assert_eq!(before.len(), 1);
    assert_eq!(before[0].place, "all");
    assert_eq!(before[0].items[0].kind, Kind::Finished);

    resolve(&client, asked.id, GrantScope::Once, None)
        .await
        .unwrap();

    assert_eq!(card(&client, 1).await.column, CardColumn::Done);
    let after = pending(&d).await;
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].place, "export");
    assert_eq!(after[0].items[0].kind, Kind::ProjectDone);
    assert!(after[0].items[0].include_card);
}

#[tokio::test(flavor = "multi_thread")]
async fn your_board_move_records_only_the_last_open_card_and_ignores_backlog_ideas() {
    let d = Daemon::reporting([], |_| {}).await;
    let client = d.client().await;
    make_project(&client, "export", None).await;
    create(&client, "export", json!({ "column": "review" })).await;
    create(&client, "export", json!({ "column": "review" })).await;
    create(&client, "export", json!({ "column": "backlog" })).await;
    move_to(&client, 1, "done").await;
    assert!(
        pending(&d).await.is_empty(),
        "the other review card is still open"
    );

    move_to(&client, 2, "done").await;

    let after = pending(&d).await;
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].place, "export");
    assert_eq!(after[0].items[0].card, Some(2));
    assert_eq!(after[0].items[0].kind, Kind::ProjectDone);
    // A same-column move cannot invent another completion.
    move_to(&client, 2, "done").await;
    assert_eq!(pending(&d).await, after);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_leads_done_move_for_your_message_records_the_same_project_completion() {
    let d = Daemon::reporting(
        [moving(1, "done"), FakeTurn::text("The export is done.")],
        lead("move_card = \"always\"\nready_card = \"always\""),
    )
    .await;
    let client = d.client().await;
    make_project(&client, "export", None).await;
    create(&client, "export", json!({ "column": "review" })).await;
    let posted = post(&client, "export", "@lead mark the export as done").await;
    completed(&client, posted.runs[0].number).await;

    assert_eq!(card(&client, 1).await.column, CardColumn::Done);
    let after = pending(&d).await;
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].place, "export");
    assert_eq!(after[0].items[0].kind, Kind::ProjectDone);
}

#[tokio::test(flavor = "multi_thread")]
async fn close_finished_main_project_cards_share_a_factory_batch_and_never_a_wrap_up() {
    let d = Daemon::reporting(
        [FakeTurn::text("First."), FakeTurn::text("Second.")],
        |_| {},
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    for _ in 0..2 {
        create(
            &client,
            MAIN,
            json!({ "column": "ready", "assignee": { "bot": "developer" } }),
        )
        .await;
        next_ask_of(&client, &mut notes, ApprovalKind::Done).await;
    }
    let before = pending(&d).await;
    assert_eq!(before.len(), 1);
    assert_eq!(before[0].place, "all");
    assert_eq!(before[0].ready_at - before[0].opened_at, 30_000);
    assert_eq!(before[0].items.len(), 2);
    assert!(before[0].items.iter().all(|i| i.kind == Kind::Finished));
    let too_early = before[0].ready_at - 1;
    assert!(
        d.store()
            .read(move |c| reports::ready(c, too_early))
            .await
            .unwrap()
            .is_empty()
    );

    move_to(&client, 1, "done").await;
    move_to(&client, 2, "done").await;

    assert_eq!(pending(&d).await, before, "the main project never wraps up");
}
