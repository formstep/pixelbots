//! What an ask to move a card into Ready says of the automations that
//! wait there (spec §8.4, §9.1): they start a bot whether or not the card
//! has one, so your yes is to them too.

use crate::automations;
use crate::board_columns::{SENT, into, own_columns};
use crate::harness::{
    Daemon, MAC, all_results, approval, call, eventually, next_ask, permission, post, resolve,
    run_detail, runs,
};
use crate::move_cards::{card, completed, done, mark_tainted, moving, yours};
use forge::client::Client;
use forge_llm::FakeTurn;
use forge_proto::{AskTarget, CardColumn, GrantScope, Keep, MoveAsk, SetsOff, method};
use serde_json::{Value, json};

/// `app` with columns of its own, `host` running its automations: `draft`
/// starts developer on a card that comes into Ready, `mine` starts lead,
/// and `off` is switched off. Card 1 is nobody's, and from outside.
async fn found(host: &str, turns: Vec<FakeTurn>) -> (Daemon, Client, tempfile::TempDir) {
    let (theirs, mine) = (into("developer", "ready"), into("lead", "ready"));
    let files = [
        ("draft", theirs.as_str()),
        ("mine", mine.as_str()),
        ("off", theirs.as_str()),
    ];
    let d = Daemon::start_with(turns, |f| {
        own_columns(SENT, "ready_card = \"ask\"")(f);
        automations::with(host, &files)(f);
    })
    .await;
    // What an automation starts works on a commit.
    let dir = automations::project();
    d.link(dir.path()).await;
    let client = d.client().await;
    let _: Value = call(
        &client,
        method::AUTOMATION_DISABLE,
        json!({ "name": "off" }),
    )
    .await;
    if host == MAC {
        automations::looked(&d).await;
    }
    yours(&client, "Ask Ada", json!({})).await;
    mark_tainted(&d).await;
    (d, client, dir)
}

/// The move that waits for you, by its approval's id.
async fn asked(d: &Daemon, client: &Client) -> (u64, MoveAsk) {
    let (_listening, mut notes) = d.watcher().await;
    let id = next_ask(&mut notes).await;
    let shown = approval(client, id).await;
    let ask = permission(&shown);
    assert!(matches!(ask.keep, Keep::OnlyOnce(_)), "{shown:?}");
    let AskTarget::Move(asked) = &ask.target else {
        panic!("not a move: {shown:?}");
    };
    (id, (**asked).clone())
}

/// You write "draft it" under a find nobody has: the ask names the
/// automation that takes it from there, not lead's own nor one that's off,
/// and your yes starts it.
#[tokio::test(flavor = "multi_thread")]
async fn an_ask_into_ready_names_the_automation_that_starts_and_your_yes_starts_it() {
    let turns = vec![moving(1, "draft-it"), done(), done()];
    let (d, client, _dir) = found(MAC, turns).await;
    let po = post(&client, "all", "@lead draft it\nfrom board · #1")
        .await
        .runs[0]
        .number;
    let (id, ask) = asked(&d, &client).await;
    assert_eq!(ask.to.name, "Draft it");
    assert!(ask.tainted && ask.starts.is_empty(), "{ask:?}");
    let draft = SetsOff {
        automation: "draft".into(),
        starts: "developer".into(),
    };
    assert_eq!(ask.sets_off, [draft]);

    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("the answer is taken");
    completed(&client, po).await;
    let drafting = eventually("the automation starts developer", async || {
        let all = runs(&client).await;
        all.iter().find(|r| r.bot == "developer").map(|r| r.number)
    })
    .await;
    completed(&client, drafting).await;
    assert!(run_detail(&client, drafting).await.run.tainted);
    assert_eq!(
        all_results(&d),
        ["Moved card #1 from Found to Draft it: the automation `draft` starts developer."]
    );
    assert_eq!(runs(&client).await.len(), 2, "and nothing else");
}

/// What starts is part of what you said yes to: an automation switched off
/// meanwhile makes it another move, which isn't made.
#[tokio::test(flavor = "multi_thread")]
async fn a_yes_to_a_move_doesnt_cover_automations_that_changed_since() {
    let (d, client, _dir) = found(MAC, vec![moving(1, "draft-it"), done()]).await;
    let po = post(&client, "all", "@lead draft it\nfrom board · #1")
        .await
        .runs[0]
        .number;
    let (id, _) = asked(&d, &client).await;
    let _: Value = call(
        &client,
        method::AUTOMATION_DISABLE,
        json!({ "name": "draft" }),
    )
    .await;
    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("the answer is taken");
    completed(&client, po).await;
    let told = all_results(&d);
    assert!(
        told[0].starts_with("What moving card #1 starts changed while this waited"),
        "{told:?}"
    );
    assert_eq!(card(&client, 1).await.column, CardColumn::Backlog);
}

/// On a Mac that doesn't run the factory's automations the same move starts
/// nothing, and the ask doesn't say it does.
#[tokio::test(flavor = "multi_thread")]
async fn an_ask_on_a_mac_that_runs_no_automations_names_none() {
    let (d, client, _dir) = found("another-mac", vec![moving(1, "draft-it"), done()]).await;
    post(&client, "all", "@lead draft it\nfrom board · #1").await;
    let (_, ask) = asked(&d, &client).await;
    assert!(ask.starts.is_empty() && ask.sets_off.is_empty(), "{ask:?}");
}
