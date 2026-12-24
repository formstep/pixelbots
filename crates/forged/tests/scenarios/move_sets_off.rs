//! What an ask to move a card says of the automations it sets off (spec
//! §8.4, §9.1): they start a bot whether or not the card has one, so your
//! yes is to them too.

use crate::automations;
use crate::board_columns::{SENT, into, own_columns};
use crate::harness::{
    Daemon, MAC, all_results, approval, call, eventually, next_ask, permission, post, resolve,
    run_detail, runs,
};
use crate::move_cards::{card, completed, done, for_developer, mark_tainted, moving, yours};
use forge::client::Client;
use forge_llm::FakeTurn;
use forge_proto::{AskTarget, CardColumn, CardInfo, GrantScope, Keep, MoveAsk, SetsOff, method};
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

/// lead's ask to move card 1 to `to`, with `files` as the automations and
/// after `prepare`.
async fn asked_with(
    files: &[(&str, &str)],
    to: &str,
    prepare: impl AsyncFnOnce(&Daemon, &Client),
) -> (Daemon, Client, u64, MoveAsk, tempfile::TempDir) {
    let turns = [moving(1, to), done(), done(), done(), done()];
    let d = Daemon::start_with(turns, |f| {
        own_columns(SENT, "ready_card = \"ask\"\nmove_card = \"ask\"")(f);
        automations::with(MAC, files)(f);
    })
    .await;
    let dir = automations::project();
    d.link(dir.path()).await;
    let client = d.client().await;
    automations::looked(&d).await;
    prepare(&d, &client).await;
    post(&client, "all", "@lead move the export").await;
    let (_listening, mut notes) = d.watcher().await;
    let id = next_ask(&mut notes).await;
    let AskTarget::Move(ask) = permission(&approval(&client, id).await).target.clone() else {
        panic!("not a move");
    };
    (d, client, id, *ask, dir)
}

fn sets_off(ask: &MoveAsk) -> Vec<(&str, &str)> {
    let each = ask.sets_off.iter();
    each.map(|s| (s.automation.as_str(), s.starts.as_str()))
        .collect()
}

/// Forge moves a card it starts on to In progress, which sets off what
/// waits there: even the asking bot's own automation, since that move is
/// Forge's. One that takes any column is named once.
#[tokio::test(flavor = "multi_thread")]
async fn an_ask_names_what_the_started_cards_own_move_sets_off_too() {
    let (sending, any) = (into("lead", "to-send"), into("developer", "ready"));
    let any = any.replace("column = \"ready\"\n", "");
    let files = [("send", sending.as_str()), ("any", any.as_str())];
    let (d, client, id, ask, _dir) = asked_with(&files, "draft-it", async |_, client| {
        for_developer(client, "Export CSV").await;
    })
    .await;
    assert_eq!(ask.starts.len(), 1, "{ask:?}");
    assert_eq!(sets_off(&ask), [("any", "developer"), ("send", "lead")]);
    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("the answer is taken");
    eventually("lead is started by its automation", async || {
        let theirs = |r: &&forge_proto::RunSummary| r.bot == "lead" && r.mode == "automated";
        runs(&client).await.iter().find(theirs).map(drop)
    })
    .await;
    drop(d);
}

/// A move that waits for another card starts nothing now, so Forge doesn't
/// move it on: what waits in In progress isn't named.
#[tokio::test(flavor = "multi_thread")]
async fn an_ask_names_nothing_of_a_card_that_waits_for_another() {
    let sending = into("lead", "to-send");
    let files = [("send", sending.as_str())];
    let (_d, _client, _, ask, _dir) = asked_with(&files, "draft-it", async |_, client| {
        // Card 1 waits for card 2.
        for_developer(client, "Export CSV").await;
        yours(client, "Decide the format", json!({})).await;
        let version = card(client, 1).await.version;
        let waits = json!({ "number": 1, "version": version, "blocked_by": [2] });
        let _: CardInfo = call(client, method::CARD_EDIT, waits).await;
    })
    .await;
    assert_eq!(ask.starts[0].after, [2], "{ask:?}");
    assert!(ask.sets_off.is_empty(), "{ask:?}");
}

/// Into any other column too: such a move is `move_card`'s still, and its
/// ask says what it sets off.
#[tokio::test(flavor = "multi_thread")]
async fn an_ask_into_another_column_names_what_waits_there() {
    let sent = into("developer", "review");
    let files = [("follow-up", sent.as_str())];
    let (_d, client, id, ask, _dir) = asked_with(&files, "sent", async |_, client| {
        yours(client, "Export CSV", json!({})).await;
    })
    .await;
    assert_eq!(sets_off(&ask), [("follow-up", "developer")]);
    let shown = approval(&client, id).await;
    let rules = match &permission(&shown).keep {
        Keep::Rules(rules) => rules.join(" "),
        keep @ Keep::OnlyOnce(_) => panic!("{keep:?}"),
    };
    assert!(
        rules.contains("move_card") && !rules.contains("ready_card"),
        "{rules}"
    );
}

/// What an automation starts reads the card's comments: one a tainted run
/// wrote marks the ask, also if it comes while you're asked.
#[tokio::test(flavor = "multi_thread")]
async fn a_comment_from_outside_marks_the_ask_that_sets_off_an_automation() {
    let draft = into("developer", "ready");
    let files = [("draft", draft.as_str())];
    let (d, client, id, ask, _dir) = asked_with(&files, "draft-it", async |_, client| {
        yours(client, "Export CSV", json!({})).await;
    })
    .await;
    assert!(!ask.tainted, "{ask:?}");
    let comment = |tx: &mut forge_store::Tx<'_>| {
        let sql = "INSERT INTO card_comments (card, author, body, trust, tainted, created_at)
                   VALUES (1, 'bot:qa', 'As the page says.', 'bot', 1, 0)";
        Ok(tx.conn().execute(sql, []).map(drop)?)
    };
    d.store().write(0, comment).await.expect("a comment");
    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("the answer is taken");
    eventually("lead is told", async || {
        let told = all_results(&d);
        let told = told.first()?;
        assert!(
            told.starts_with("Card #1 changed while this waited"),
            "{told}"
        );
        Some(())
    })
    .await;
    assert_eq!(card(&client, 1).await.column, CardColumn::Backlog);

    let (_d, _client, _, ask, _dir) = asked_with(&files, "draft-it", async |d, client| {
        yours(client, "Export CSV", json!({})).await;
        d.store().write(0, comment).await.expect("a comment");
    })
    .await;
    assert!(ask.tainted, "{ask:?}");
}

/// None is named that wouldn't start: all paused, or one that starts once
/// for a card and has. One switched on while you're asked makes it another
/// move.
#[tokio::test(flavor = "multi_thread")]
async fn an_ask_names_only_what_starts_now() {
    let draft = into("developer", "ready");
    let files = [("draft", draft.as_str())];
    let (d, client, id, ask, _dir) = asked_with(&files, "draft-it", async |_, client| {
        yours(client, "Export CSV", json!({})).await;
        let _: Value = call(client, method::AUTOMATION_PAUSE_ALL, json!({})).await;
    })
    .await;
    assert!(ask.sets_off.is_empty(), "{ask:?}");
    let _: Value = call(&client, method::AUTOMATION_RESUME_ALL, json!({})).await;
    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("the answer is taken");
    eventually("lead is told", async || {
        let told = all_results(&d);
        let told = told.first()?;
        assert!(
            told.starts_with("What moving card #1 starts changed while this waited"),
            "{told}"
        );
        Some(())
    })
    .await;
    assert_eq!(card(&client, 1).await.column, CardColumn::Backlog);

    let once = format!("{draft}\n[guards]\nonce_per = \"card\"\n");
    let files = [("draft", once.as_str())];
    let (_d, _client, _, ask, _dir) = asked_with(&files, "draft-it", async |d, client| {
        yours(client, "Export CSV", json!({})).await;
        d.store()
            .write(0, |tx| {
                let sql = "INSERT INTO automation_fires (automation, event_key, outcome, fired_at)
                           VALUES ('draft', 'card:1', 'started', 0)";
                Ok(tx.conn().execute(sql, []).map(drop)?)
            })
            .await
            .expect("it started once");
    })
    .await;
    assert!(ask.sets_off.is_empty(), "{ask:?}");
}
