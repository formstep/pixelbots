//! The board over the socket (spec §10.1): cards you make, move, change and
//! comment on, each change named by the version it was made from, and the
//! card's activity read back; cards found by their words on any board, and
//! every board listed with its counts.

use crate::harness::Daemon;
use forge::client::{Client, ClientError};
use forge_core::board::{Column, Priority, Who};
use forge_proto::{
    Actor, BoardInfo, BoardSummary, CardColumn, CardDetail, CardInfo, CommentResult, ProjectInfo,
    Trust, code, method,
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tempfile::TempDir;

async fn call<R: DeserializeOwned>(client: &Client, method: &str, params: Value) -> R {
    client
        .call(method, params.clone())
        .await
        .unwrap_or_else(|e| panic!("{method} {params}: {e}"))
}

async fn refused(client: &Client, method: &str, params: Value) -> (i64, String) {
    match client.call::<_, Value>(method, params.clone()).await {
        Err(ClientError::Rpc(e)) => (e.code, e.message),
        other => panic!("{method} {params} wasn't refused: {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn you_make_move_change_and_comment_on_cards() {
    let d = Daemon::start([]).await;
    let client = d.client().await;

    let first: CardInfo = call(
        &client,
        method::CARD_CREATE,
        json!({
            "title": "Export endpoint GET /orders.csv",
            "description": "CSV export for orders",
            "assignee": { "bot": "developer" },
            "labels": ["export", "export", "api"],
            "due": "2026-12-24",
        }),
    )
    .await;
    assert_eq!(
        (first.number, first.column, first.version),
        (1, CardColumn::Backlog, 1)
    );
    assert_eq!(first.assignee, Some(Actor::Bot("developer".into())));
    assert_eq!(first.labels, ["export", "api"]);
    assert_eq!(first.created_by, Actor::You);
    let second: CardInfo = call(
        &client,
        method::CARD_CREATE,
        json!({ "title": "Document the CSV columns", "blocked_by": [1], "priority": "high" }),
    )
    .await;

    let moved: CardInfo = call(
        &client,
        method::CARD_MOVE,
        json!({ "number": 1, "version": 1, "column": "review" }),
    )
    .await;
    assert_eq!((moved.column, moved.version), (CardColumn::Review, 2));
    // Made from version 1, which is gone.
    let (code, why) = refused(
        &client,
        method::CARD_EDIT,
        json!({ "number": 1, "version": 1, "title": "Something else" }),
    )
    .await;
    assert_eq!(code, code::CONFLICT, "{why}");
    let edited: CardInfo = call(
        &client,
        method::CARD_EDIT,
        json!({ "number": 1, "version": 2, "assignee": "clear", "due": "clear" }),
    )
    .await;
    assert_eq!((edited.assignee, edited.due), (None, None));

    let done: CommentResult = call(
        &client,
        method::CARD_COMMENT,
        json!({ "number": 1, "text": "  Needs a header row.  " }),
    )
    .await;
    assert!(done.runs.is_empty(), "no mention, no run");
    let comment = done.comment;
    assert_eq!(
        (comment.author, comment.text.as_str(), comment.trust),
        (Actor::You, "Needs a header row.", Trust::You)
    );

    let board: BoardInfo = call(&client, method::BOARD_SHOW, json!({})).await;
    let shown: Vec<(u64, CardColumn)> = board.cards.iter().map(|c| (c.number, c.column)).collect();
    assert_eq!(
        shown,
        [
            (second.number, CardColumn::Backlog),
            (1, CardColumn::Review)
        ]
    );
    let detail: CardDetail = call(&client, method::CARD_SHOW, json!({ "number": 1 })).await;
    let activity: Vec<&str> = detail.activity.iter().map(|e| e.kind.as_str()).collect();
    assert_eq!(
        activity,
        [
            "card.created",
            "card.moved",
            "card.changed",
            "card.commented"
        ]
    );
    assert_eq!(detail.comments.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_card_is_yours_or_a_known_bots_and_nobody_writes_as_someone_else() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let refusals = [
        (
            json!({ "title": "x", "assignee": { "bot": "ghost" } }),
            code::NOT_FOUND,
        ),
        (
            json!({ "title": "x", "assignee": "forge" }),
            code::INVALID_PARAMS,
        ),
        (
            json!({ "title": "x", "created_by": { "bot": "qa" } }),
            code::INVALID_PARAMS,
        ),
        (json!({ "title": "x", "by": "forge" }), code::INVALID_PARAMS),
        (json!({ "title": "  " }), code::INVALID_PARAMS),
        (json!({ "title": "two\nlines" }), code::INVALID_PARAMS),
        (
            json!({ "title": "x", "due": "next week" }),
            code::INVALID_PARAMS,
        ),
        (json!({ "title": "x", "blocked_by": [7] }), code::NOT_FOUND),
        (
            json!({ "title": "x", "project": "elsewhere" }),
            code::NOT_FOUND,
        ),
    ];
    for (params, expected) in refusals {
        let (code, why) = refused(&client, method::CARD_CREATE, params.clone()).await;
        assert_eq!(code, expected, "{params}: {why}");
    }
    let _: CardInfo = call(&client, method::CARD_CREATE, json!({ "title": "x" })).await;
    for params in [
        json!({ "number": 1, "text": "hi", "author": { "bot": "qa" } }),
        json!({ "number": 1, "text": "hi", "trust": "you" }),
        json!({ "number": 1, "text": " " }),
    ] {
        let (code, why) = refused(&client, method::CARD_COMMENT, params.clone()).await;
        assert_eq!(code, code::INVALID_PARAMS, "{params}: {why}");
    }
    let board: BoardInfo = call(&client, method::BOARD_SHOW, json!({})).await;
    assert_eq!(board.cards.len(), 1, "nothing refused was kept");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_names_a_column_a_known_bot_and_no_loop() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    for title in ["Export endpoint", "Export button"] {
        let _: CardInfo = call(&client, method::CARD_CREATE, json!({ "title": title })).await;
    }
    let _: CardInfo = call(
        &client,
        method::CARD_EDIT,
        json!({ "number": 2, "version": 1, "blocked_by": [1] }),
    )
    .await;
    let refusals = [
        (
            method::CARD_MOVE,
            json!({ "number": 1, "version": 1, "column": "doing" }),
            code::INVALID_PARAMS,
        ),
        (
            method::CARD_MOVE,
            json!({ "number": 1, "version": 1, "column": "Done" }),
            code::INVALID_PARAMS,
        ),
        (
            method::CARD_MOVE,
            json!({ "number": 1, "column": "done" }),
            code::INVALID_PARAMS,
        ),
        (
            method::CARD_MOVE,
            json!({ "number": 9, "version": 1, "column": "done" }),
            code::NOT_FOUND,
        ),
        (
            method::CARD_EDIT,
            json!({ "number": 1, "version": 1, "assignee": { "to": { "bot": "ghost" } } }),
            code::NOT_FOUND,
        ),
        (
            method::CARD_EDIT,
            json!({ "number": 1, "version": 1, "assignee": { "to": "forge" } }),
            code::INVALID_PARAMS,
        ),
        // #2 waits for #1: #1 waiting for #2 would go round.
        (
            method::CARD_EDIT,
            json!({ "number": 1, "version": 1, "blocked_by": [2] }),
            code::CONFLICT,
        ),
        (
            method::CARD_EDIT,
            json!({ "number": 1, "version": 1, "blocked_by": [1] }),
            code::CONFLICT,
        ),
        (
            method::CARD_EDIT,
            json!({ "number": 1, "version": 1, "due": { "to": "2026-02-30" } }),
            code::INVALID_PARAMS,
        ),
        (
            method::CARD_EDIT,
            json!({ "number": 1, "version": 7, "title": "Later" }),
            code::CONFLICT,
        ),
        (
            method::CARD_COMMENT,
            json!({ "number": 9, "text": "hi" }),
            code::NOT_FOUND,
        ),
    ];
    for (name, params, expected) in refusals {
        let (code, why) = refused(&client, name, params.clone()).await;
        assert_eq!(code, expected, "{name} {params}: {why}");
    }
    let board: BoardInfo = call(&client, method::BOARD_SHOW, json!({})).await;
    let kept: Vec<(u64, u64, Vec<u64>)> = board
        .cards
        .iter()
        .map(|c| (c.number, c.version, c.blocked_by.clone()))
        .collect();
    assert_eq!(
        kept,
        [(1, 1, vec![]), (2, 2, vec![1])],
        "nothing refused changed"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_card_belongs_to_its_factory() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let other = tempfile::tempdir().expect("another factory");
    forge_testkit::write_factory(other.path());
    let toml = forge_testkit::FORGE_TOML.replace("test-factory", "other-factory");
    forge_testkit::write(other.path(), "forge.toml", &toml);
    let _: Value = call(
        &client,
        method::FACTORY_REGISTER,
        json!({ "path": other.path().display().to_string() }),
    )
    .await;
    let here: CardInfo = call(
        &client,
        method::CARD_CREATE,
        json!({ "factory": "test-factory", "title": "Export endpoint" }),
    )
    .await;
    let there = json!("other-factory");
    let refusals = [
        (
            method::CARD_SHOW,
            json!({ "factory": there, "number": here.number }),
        ),
        (
            method::CARD_MOVE,
            json!({ "factory": there, "number": here.number, "version": 1, "column": "done" }),
        ),
        (
            method::CARD_EDIT,
            json!({ "factory": there, "number": here.number, "version": 1, "title": "x" }),
        ),
        (
            method::CARD_COMMENT,
            json!({ "factory": there, "number": here.number, "text": "hi" }),
        ),
        (
            method::CARD_CREATE,
            json!({ "factory": there, "title": "x", "blocked_by": [here.number] }),
        ),
        (
            method::CARD_SHOW,
            json!({ "factory": "nowhere", "number": here.number }),
        ),
    ];
    for (name, params) in refusals {
        let (code, why) = refused(&client, name, params.clone()).await;
        assert_eq!(code, code::NOT_FOUND, "{name} {params}: {why}");
    }
    let board: BoardInfo = call(&client, method::BOARD_SHOW, json!({ "factory": there })).await;
    assert!(board.cards.is_empty(), "{board:?}");
}

/// A daemon with cards on three boards: #1 on `legacy`, a project not
/// linked here any more (made while forged is stopped); #2 on the
/// factory's own board, in Review; #3, #4 (waiting for #3) and #5 on
/// `app`, linked and the default. `web` is linked and has no cards. The folders stay while the
/// test holds them.
async fn three_boards() -> (Daemon, Client, [TempDir; 2]) {
    let mut d = Daemon::start([]).await;
    d.stop().await;
    d.store()
        .write(0, |tx| {
            let new = forge_store::cards::NewCard {
                project: Some("legacy"),
                column: Column::Done,
                title: "Old CSV export",
                description: "",
                priority: Priority::Normal,
                labels: &[],
                assignee: None,
                due: None,
                blocked_by: &[],
                run: None,
            };
            forge_store::cards::create(tx, &new, &Who::You)
        })
        .await
        .expect("a card from when legacy was linked");
    d.restart().await;
    let client = d.client().await;
    let ours = json!({ "title": "Export orders as CSV", "column": "review" });
    let _: CardInfo = call(&client, method::CARD_CREATE, ours).await;
    let app = tempfile::tempdir().expect("app's folder");
    let web = tempfile::tempdir().expect("web's folder");
    d.link(app.path()).await;
    for card in [
        json!({ "title": "Orders page", "labels": ["CSV"] }),
        json!({ "title": "Rotate keys", "blocked_by": [3] }),
        json!({ "title": "Unrelated", "description": "Nothing to see" }),
    ] {
        let _: CardInfo = call(&client, method::CARD_CREATE, card).await;
    }
    let note = json!({ "number": 4, "text": "The csv signing keys too" });
    let _: CommentResult = call(&client, method::CARD_COMMENT, note).await;
    let link = json!({ "project": "web", "path": web.path().display().to_string() });
    let _: ProjectInfo = call(&client, method::PROJECT_LINK, link).await;
    (d, client, [app, web])
}

fn numbers(cards: &[CardInfo]) -> Vec<u64> {
    cards.iter().map(|c| c.number).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn you_find_cards_by_their_words_on_every_board_or_one() {
    let (_d, client, _folders) = three_boards().await;
    let every: Vec<CardInfo> = call(&client, method::CARD_SEARCH, json!({ "text": " csv " })).await;
    assert_eq!(numbers(&every), [4, 3, 2, 1], "newest first");
    let boards: Vec<Option<&str>> = every.iter().map(|c| c.project.as_deref()).collect();
    assert_eq!(boards, [Some("app"), Some("app"), None, Some("legacy")]);
    assert_eq!(every[0].waits_for, [3], "shown as board.show shows it");
    for (project, expected) in [("app", vec![4, 3]), ("legacy", vec![1]), ("web", vec![])] {
        let params = json!({ "text": "CSV", "project": project });
        let found: Vec<CardInfo> = call(&client, method::CARD_SEARCH, params).await;
        assert_eq!(numbers(&found), expected, "{project}");
    }
    let refusals = [
        (json!({ "text": "" }), code::INVALID_PARAMS),
        (json!({ "text": " \n " }), code::INVALID_PARAMS),
        (json!({}), code::INVALID_PARAMS),
        (json!({ "text": "csv", "limit": 5 }), code::INVALID_PARAMS),
        (json!({ "text": "x".repeat(201) }), code::INVALID_PARAMS),
        (
            json!({ "text": "csv", "project": "nowhere" }),
            code::NOT_FOUND,
        ),
        (
            json!({ "text": "csv", "factory": "nowhere" }),
            code::NOT_FOUND,
        ),
    ];
    for (params, expected) in refusals {
        let (code, why) = refused(&client, method::CARD_SEARCH, params.clone()).await;
        assert_eq!(code, expected, "{params}: {why}");
    }
    let longest = json!({ "text": "x".repeat(200) });
    let none: Vec<CardInfo> = call(&client, method::CARD_SEARCH, longest).await;
    assert!(none.is_empty(), "200 characters are a search");
    for i in 0..50 {
        let card = json!({ "title": format!("CSV batch {i}") });
        let _: CardInfo = call(&client, method::CARD_CREATE, card).await;
    }
    let found: Vec<CardInfo> = call(&client, method::CARD_SEARCH, json!({ "text": "csv" })).await;
    assert_eq!(
        numbers(&found),
        (6..=55).rev().collect::<Vec<u64>>(),
        "the newest 50"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn every_board_is_listed_with_its_counts_linked_or_not() {
    let (_d, client, _folders) = three_boards().await;
    let boards: Vec<BoardSummary> = call(&client, method::BOARD_LIST, json!({})).await;
    let shown: Vec<(Option<&str>, bool, Vec<u64>)> = boards
        .iter()
        .map(|b| {
            let counts = CardColumn::ALL.iter().map(|c| b.cards.get(*c)).collect();
            (b.project.as_deref(), b.linked, counts)
        })
        .collect();
    assert_eq!(
        shown,
        [
            (None, true, vec![0, 0, 0, 1, 0]),
            (Some("app"), true, vec![3, 0, 0, 0, 0]),
            (Some("legacy"), false, vec![0, 0, 0, 0, 1]),
            (Some("web"), true, vec![0, 0, 0, 0, 0]),
        ]
    );
    let (code, why) = refused(&client, method::BOARD_LIST, json!({ "factory": "nowhere" })).await;
    assert_eq!(code, code::NOT_FOUND, "{why}");
}

/// What `board.show` does with each board `board.list` lists. Pinned as it
/// is: once a project is linked, no project means the default project's
/// board, so the factory's own can't be opened (its cards are found by
/// `card.search` and `card.show`); a project not linked here is refused
/// with how to link it.
#[tokio::test(flavor = "multi_thread")]
async fn each_listed_board_opens_or_says_why_not() {
    let (_d, client, _folders) = three_boards().await;
    let boards: Vec<BoardSummary> = call(&client, method::BOARD_LIST, json!({})).await;
    let mut opened = Vec::new();
    for b in &boards {
        let params = json!({ "project": b.project });
        match client
            .call::<_, BoardInfo>(method::BOARD_SHOW, params)
            .await
        {
            Ok(shown) => opened.push((b.project.clone(), Ok(shown.project))),
            Err(forge::ClientError::Rpc(e)) => {
                opened.push((b.project.clone(), Err((e.code, e.message))));
            }
            Err(e) => panic!("board.show: {e}"),
        }
    }
    assert_eq!(
        opened,
        [
            (None, Ok(Some("app".to_string()))),
            (Some("app".into()), Ok(Some("app".into()))),
            (
                Some("legacy".into()),
                Err((
                    code::NOT_FOUND,
                    "there's no project `legacy`; link it with `forge project link`".into()
                ))
            ),
            (Some("web".into()), Ok(Some("web".into()))),
        ]
    );
}
