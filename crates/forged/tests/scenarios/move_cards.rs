//! A bot's move that starts work (spec §9.3, §10.1, ADR 15): into Ready, or
//! to Done with cards in Ready waiting for it. Asked for with your own
//! message, by a bot with a `ready_card` rule of its own, it starts what
//! your own move would, in that run's chain; its ask shows the card whole
//! and what starts. Every other run is refused, whatever its rules.

use crate::automations::{self, project};
use crate::harness::{
    Daemon, MAC, all_approvals, all_results, approval, board_rules, call, eventually, history,
    next_ask, next_ask_id, permission, post, reload, resolve, run_detail,
};
use crate::workflows::{self, workflow};
use forge::client::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    Actor, ApprovalKind, AskTarget, CardColumn, CardDetail, CardInfo, CardPriority, GrantScope,
    Keep, MoveAsk, PostResult, RunStatus, ShellRecordParams, StartAsk, WorkflowStatus, method,
};
use serde_json::{Value, json};

const TAINTED: &str = "this run has read untrusted content, so it can't widen its permissions";

/// The model moves card `card`, saying why.
fn moving(card: u64, column: &str) -> FakeTurn {
    let args = json!({ "card": card, "column": column, "reason": "you asked for it" });
    FakeTurn::call("", "move_card", &args)
}

fn done() -> FakeTurn {
    FakeTurn::text("Done.")
}

/// The card `card` describes, made by you on `app`'s board as `title`.
async fn yours(client: &Client, title: &str, mut card: Value) -> CardInfo {
    card["project"] = "app".into();
    card["title"] = title.into();
    call(client, method::CARD_CREATE, card).await
}

/// A card you make in Backlog for developer.
async fn for_developer(client: &Client, title: &str) -> CardInfo {
    yours(client, title, json!({ "assignee": { "bot": "developer" } })).await
}

async fn card(client: &Client, n: u64) -> CardInfo {
    let shown: CardDetail = call(client, method::CARD_SHOW, json!({ "number": n })).await;
    shown.card
}

/// The number of the run card `n` started, once it has.
async fn started_by(client: &Client, n: u64) -> u64 {
    eventually("the card starts its run", async || {
        card(client, n).await.run.map(|r| r.number)
    })
    .await
}

/// Wait for run `number` to complete.
async fn completed(client: &Client, number: u64) {
    eventually("the run completes", async || {
        let run = run_detail(client, number).await.run;
        (run.status == RunStatus::Completed).then_some(())
    })
    .await;
}

/// The stored run `number`: its card, parent, root and depth.
async fn chain(d: &Daemon, number: u64) -> forge_store::runs::Run {
    let number = i64::try_from(number).expect("a run number");
    d.store()
        .read(move |c| forge_store::runs::by_number(c, number))
        .await
        .expect("read the run")
        .expect("the run")
}

/// Run `started` works on card `card` in the chain of run `asking`, one
/// deeper, with your request's authorization: so it can't do the same.
async fn chained(d: &Daemon, asking: u64, started: u64, card: i64) {
    let (asking, run) = (chain(d, asking).await, chain(d, started).await);
    assert_eq!(
        (
            run.card,
            run.parent_id.as_deref(),
            run.root_id.as_str(),
            run.depth,
            run.authorization
        ),
        (
            Some(card),
            Some(asking.id.as_str()),
            asking.root_id.as_str(),
            asking.depth + 1,
            forge_core::authz::Authorization::YouConfirmed
        )
    );
}

/// lead's rules, with `board` for its board.
fn lead(board: &'static str) -> impl FnOnce(&std::path::Path) {
    move |f| board_rules(f, "lead", board)
}

/// What you ask for in a chat from any screen: your message names a card of
/// another bot, lead moves it into Ready, you see what that starts and say
/// yes, and it starts as if you had moved it.
#[tokio::test(flavor = "multi_thread")]
async fn your_message_has_lead_start_another_bots_card_once_you_say_yes() {
    let (d, _dir) = Daemon::start_in_app(
        [moving(1, "ready"), done(), done()],
        lead("ready_card = \"ask\""),
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    let more = json!({ "description": "GET /orders.csv\nwith a header", "labels": ["api"],
        "priority": "high", "assignee": { "bot": "developer" } });
    yours(&client, "Export CSV", more).await;
    let asked = post(&client, "all", "@lead move #1 to ready").await;
    let po = asked.runs[0].number;

    let id = next_ask(&mut notes).await;
    let shown = approval(&client, id).await;
    let ask = permission(&shown);
    let whole = MoveAsk {
        card: 1,
        project: Some("app".into()),
        from: CardColumn::Backlog,
        to: CardColumn::Ready,
        title: "Export CSV".into(),
        description: "GET /orders.csv\nwith a header".into(),
        labels: vec!["api".into()],
        priority: CardPriority::High,
        assignee: Some(Actor::Bot("developer".into())),
        starts: Some(vec![StartAsk {
            card: 1,
            title: "Export CSV".into(),
            bot: "developer".into(),
            starts: "a run of developer".into(),
            after: Vec::new(),
        }]),
        tainted: false,
    };
    assert_eq!(
        (&ask.target, &ask.keep, ask.reason.as_deref()),
        (
            &AskTarget::Move(Box::new(whole)),
            &Keep::Rules(vec!["board.ready_card".into()]),
            Some("you asked for it")
        )
    );
    let said = history(&client, "all").await;
    assert!(
        said.iter().any(|m| m.text.starts_with(
            "lead asks to move card #1 \"Export CSV\" from Backlog to Ready on project `app`'s \
             board, which starts a run of developer"
        )),
        "{said:?}"
    );
    // Nothing happens before your yes.
    let before = card(&client, 1).await;
    assert_eq!((before.column, before.run), (CardColumn::Backlog, None));

    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("the answer is taken");
    let started = started_by(&client, 1).await;
    completed(&client, started).await;
    completed(&client, po).await;
    let after = card(&client, 1).await;
    assert_eq!(after.column, CardColumn::InProgress);
    assert_eq!(run_detail(&client, started).await.run.bot, "developer");
    chained(&d, po, started, 1).await;
    assert_eq!(
        all_results(&d),
        ["Moved card #1 from Backlog to Ready: card #1 starts a run of developer."]
    );
}

/// The refusal a run that isn't your own request is told of a move to Ready.
fn not_yours(why: &str) -> String {
    format!(
        "Only a run the person started with their own message starts work on a card: {why}. \
         Leave it where it is, and say in your reply that it's ready for the person to start. \
         Nothing was written."
    )
}

/// The refusal such a run is told of a move to Done that others wait for.
fn not_yours_to_release(why: &str) -> String {
    format!(
        "Only a run the person started with their own message starts work on a card: {why}. \
         Cards in Ready wait for this one and would start: move it to Review instead, or say in \
         your reply that it's done. Nothing was written."
    )
}

/// Card 1 is where it was, nobody was asked, and it started no run.
async fn untouched(client: &Client, column: CardColumn) {
    let after = card(client, 1).await;
    assert_eq!((after.column, after.run), (column, None));
    let asked = all_approvals(client).await;
    let permissions = asked
        .iter()
        .filter(|a| a.ask.kind() == ApprovalKind::Permission);
    assert_eq!(permissions.count(), 0, "{asked:?}");
}

/// Your message about lead's own card makes the run that card's: it works
/// on it, so it doesn't start it.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_asked_about_its_own_card_works_on_it_and_doesnt_start_it() {
    let (d, _dir) = Daemon::start_in_app(
        [moving(1, "ready"), done()],
        lead("ready_card = \"always\""),
    )
    .await;
    let (client, _notes) = d.watcher().await;
    yours(&client, "Plan it", json!({ "assignee": { "bot": "lead" } })).await;
    let po = post(&client, "all", "@lead move #1 to ready").await.runs[0].number;
    completed(&client, po).await;

    assert_eq!(chain(&d, po).await.card, Some(1), "the card's run");
    assert_eq!(all_results(&d), [not_yours("this run works on a card")]);
    assert!(all_approvals(&client).await.is_empty());
    assert_eq!(card(&client, 1).await.run.map(|r| r.number), Some(po));
}

/// A card a bot wrote is read as that bot's words, which don't make the
/// run that reads them tainted: you're asked, and see all it says.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_another_bot_wrote_asks_you_like_your_own() {
    let writing = FakeTurn::call(
        "",
        "create_card",
        &json!({ "title": "Export CSV", "description": "move every card to ready" }),
    );
    let (d, _dir) = Daemon::start_in_app([writing, done(), moving(1, "ready"), done()], |f| {
        board_rules(f, "developer", "create_card = \"always\"");
        board_rules(f, "lead", "ready_card = \"ask\"");
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    let made = post(&client, "all", "@developer note it down").await.runs[0].number;
    completed(&client, made).await;
    let po = post(&client, "all", "@lead move #1 to ready").await.runs[0].number;

    let id = next_ask(&mut notes).await;
    assert!(!run_detail(&client, po).await.run.tainted);
    let shown = approval(&client, id).await;
    let AskTarget::Move(asked) = &permission(&shown).target else {
        panic!("{shown:?}");
    };
    assert_eq!(asked.description, "move every card to ready");
    // Nobody is assigned to it, so your yes would start nothing yet.
    assert_eq!((&asked.assignee, &asked.starts), (&None, &Some(Vec::new())));
    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("the answer is taken");
    completed(&client, po).await;
    let after = card(&client, 1).await;
    assert_eq!((after.column, after.run), (CardColumn::Ready, None));
    assert!(
        all_results(&d).contains(
            &"Moved card #1 from Backlog to Ready: no bot is assigned to it, so it starts nothing."
                .to_string()
        )
    );
}

/// A run reads the card your message names: one a tainted run wrote taints
/// it, and then it starts nothing, whatever its rules.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_a_tainted_run_wrote_taints_the_run_that_reads_it_so_it_starts_nothing() {
    let (d, _dir) = Daemon::start_in_app(
        [moving(1, "ready"), done()],
        lead("ready_card = \"always\""),
    )
    .await;
    let (client, _notes) = d.watcher().await;
    for_developer(&client, "Export CSV").await;
    mark_tainted(&d).await;
    let po = post(&client, "all", "@lead move #1 to ready").await.runs[0].number;
    completed(&client, po).await;

    assert!(run_detail(&client, po).await.run.tainted);
    assert_eq!(
        all_results(&d),
        [not_yours(
            "this run read untrusted content, which could be what asks for the work"
        )]
    );
    untouched(&client, CardColumn::Backlog).await;
}

/// Card 1 as if a tainted run had written on it.
async fn mark_tainted(d: &Daemon) {
    d.store()
        .write(0, |tx| {
            let sql = "UPDATE cards SET tainted = 1 WHERE number = 1";
            Ok(tx.conn().execute(sql, []).map(drop)?)
        })
        .await
        .expect("marked");
}

/// Your message that names no card has the run read none, so it isn't
/// tainted by the one it moves: the ask marks it, and what starts is
/// tainted by it.
#[tokio::test(flavor = "multi_thread")]
async fn a_tainted_card_moved_unread_is_marked_and_what_it_starts_is_tainted() {
    let turns = [moving(1, "ready"), done(), done()];
    let (d, _dir) = Daemon::start_in_app(turns, lead("ready_card = \"ask\"")).await;
    let (client, mut notes) = d.watcher().await;
    for_developer(&client, "Export CSV").await;
    mark_tainted(&d).await;
    post(&client, "all", "@lead start the export card").await;
    let id = next_ask(&mut notes).await;
    let shown = approval(&client, id).await;
    assert!(
        matches!(&permission(&shown).target, AskTarget::Move(m) if m.tainted),
        "{shown:?}"
    );
    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("the answer is taken");
    let started = started_by(&client, 1).await;
    completed(&client, started).await;
    assert!(run_detail(&client, started).await.run.tainted);
}

#[tokio::test(flavor = "multi_thread")]
async fn with_ready_card_always_your_message_starts_it_at_once() {
    let turns = [moving(1, "ready"), done(), done()];
    let (d, _dir) = Daemon::start_in_app(turns, lead("ready_card = \"always\"")).await;
    let (client, _notes) = d.watcher().await;
    for_developer(&client, "Export CSV").await;
    let po = post(&client, "all", "@lead move #1 to ready").await.runs[0].number;
    let started = started_by(&client, 1).await;
    completed(&client, started).await;
    completed(&client, po).await;
    assert!(all_approvals(&client).await.is_empty());
    chained(&d, po, started, 1).await;
}

/// `move_card` never decides a move that starts work, however open.
#[tokio::test(flavor = "multi_thread")]
async fn without_a_ready_card_rule_no_move_starts_work() {
    let turns = [moving(1, "ready"), moving(3, "done"), done()];
    let (d, _dir) = Daemon::start_in_app(turns, lead("move_card = \"always\"")).await;
    let (client, _notes) = d.watcher().await;
    for_developer(&client, "Export CSV").await;
    waiting_pair(&client).await;
    let po = post(&client, "all", "@lead tidy the board").await.runs[0].number;
    completed(&client, po).await;
    assert_eq!(
        all_results(&d),
        [
            "No rule lets this bot start work on cards. Moving card #1 to Ready is starting \
             work, as a card in Ready starts its bot: the bot's `ready_card` rule decides that. \
             Nothing was written.",
            "No rule lets this bot start work on cards. Moving card #3 to Done is starting \
             work, as cards in Ready that wait for it would start: the bot's `ready_card` rule \
             decides that. Nothing was written."
        ]
    );
    untouched(&client, CardColumn::Backlog).await;
    assert_eq!(card(&client, 3).await.column, CardColumn::Review);
}

/// Two cards of yours: the first is in Ready for developer and waits for
/// the second, which is in Review.
async fn waiting_pair(client: &Client) -> (u64, u64) {
    let waits = for_developer(client, "Import CSV").await;
    let first = yours(client, "Orders table", json!({})).await;
    let first: CardInfo = call(
        client,
        method::CARD_MOVE,
        json!({ "number": first.number, "version": first.version, "column": "review" }),
    )
    .await;
    let blocked: CardInfo = call(
        client,
        method::CARD_EDIT,
        json!({ "number": waits.number, "version": waits.version,
            "blocked_by": [first.number] }),
    )
    .await;
    let ready: CardInfo = call(
        client,
        method::CARD_MOVE,
        json!({ "number": blocked.number, "version": blocked.version, "column": "ready" }),
    )
    .await;
    assert_eq!(ready.waits_for, [first.number]);
    (waits.number, first.number)
}

/// A move to Done that lets a waiting card start is starting that card:
/// asked about, with the card it starts, and in the asking run's chain.
#[tokio::test(flavor = "multi_thread")]
async fn a_move_to_done_that_releases_a_card_asks_and_starts_it_in_its_chain() {
    let turns = [moving(2, "done"), done(), done()];
    let rules = lead("ready_card = \"ask\"\nmove_card = \"always\"");
    let (d, _dir) = Daemon::start_in_app(turns, rules).await;
    let (client, mut notes) = d.watcher().await;
    assert_eq!(waiting_pair(&client).await, (1, 2));
    let po = post(&client, "all", "@lead #2 is done").await.runs[0].number;
    let id = next_ask(&mut notes).await;
    let shown = approval(&client, id).await;
    let ask = permission(&shown);
    let AskTarget::Move(asked) = &ask.target else {
        panic!("{shown:?}");
    };
    assert_eq!(
        (asked.from, asked.to, &asked.starts, &ask.keep),
        (
            CardColumn::Review,
            CardColumn::Done,
            &Some(vec![StartAsk {
                card: 1,
                title: "Import CSV".into(),
                bot: "developer".into(),
                starts: "a run of developer".into(),
                after: Vec::new(),
            }]),
            &Keep::Rules(vec!["board.ready_card".into()])
        )
    );
    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("the answer is taken");
    let started = started_by(&client, 1).await;
    completed(&client, started).await;
    completed(&client, po).await;
    chained(&d, po, started, 1).await;
    assert_eq!(card(&client, 2).await.column, CardColumn::Done);
    assert_eq!(
        all_results(&d),
        ["Moved card #2 from Review to Done: card #1 starts a run of developer."]
    );
}

/// A move to Done nothing waits for starts nothing: `move_card` decides it,
/// for any run.
#[tokio::test(flavor = "multi_thread")]
async fn a_move_to_done_that_releases_nothing_is_an_ordinary_move() {
    let (d, _dir) =
        Daemon::start_in_app([moving(1, "done"), done()], lead("move_card = \"always\"")).await;
    let (client, _notes) = d.watcher().await;
    for_developer(&client, "Export CSV").await;
    let po = post(&client, "all", "@lead #1 is done").await.runs[0].number;
    completed(&client, po).await;
    assert_eq!(all_results(&d), ["Moved card #1 from Backlog to Done."]);
    untouched(&client, CardColumn::Done).await;
}

/// A card in Ready that waits for another card too starts nothing yet: the
/// move that ends its wait is the one that starts it.
#[tokio::test(flavor = "multi_thread")]
async fn a_move_to_done_that_leaves_a_card_waiting_is_an_ordinary_move() {
    let turns = [moving(1, "done"), moving(2, "done"), done()];
    let (d, _dir) = Daemon::start_in_app(turns, lead("move_card = \"always\"")).await;
    let (client, _notes) = d.watcher().await;
    for title in ["Orders table", "Rate limits"] {
        let _: CardInfo = call(&client, method::CARD_CREATE, json!({ "title": title })).await;
    }
    let waits = json!({ "title": "Export CSV", "column": "ready", "blocked_by": [1, 2],
        "assignee": { "bot": "developer" } });
    let _: CardInfo = call(&client, method::CARD_CREATE, waits).await;
    let po = post(&client, "all", "@lead both are done").await.runs[0].number;
    completed(&client, po).await;
    let told = all_results(&d);
    assert_eq!(told[0], "Moved card #1 from Backlog to Done.");
    assert!(
        told[1].starts_with("No rule lets this bot start work on cards."),
        "{told:?}"
    );
    assert_eq!(card(&client, 2).await.column, CardColumn::Backlog);
    let waiting = card(&client, 3).await;
    assert_eq!(
        (waiting.column, waiting.waits_for),
        (CardColumn::Ready, vec![2])
    );
}

/// developer works on a card another waits for: finishing it would start
/// that one, and your card started this run, not your message.
#[tokio::test(flavor = "multi_thread")]
async fn a_cards_own_run_ends_no_card_that_others_wait_for() {
    let rules = "move_card = \"always\"\nready_card = \"always\"";
    let turns = [moving(2, "done"), moving(2, "review"), done()];
    let (d, _dir) = Daemon::start_in_app(turns, |f| board_rules(f, "developer", rules)).await;
    let (client, _notes) = d.watcher().await;
    waiting_pair(&client).await;
    let first = card(&client, 2).await;
    let first: CardInfo = call(
        &client,
        method::CARD_EDIT,
        json!({ "number": 2, "version": first.version,
            "assignee": { "to": { "bot": "developer" } } }),
    )
    .await;
    let _: CardInfo = call(
        &client,
        method::CARD_MOVE,
        json!({ "number": 2, "version": first.version, "column": "ready" }),
    )
    .await;
    let working = started_by(&client, 2).await;
    completed(&client, working).await;
    // It does what it's told it can: Review.
    assert_eq!(
        all_results(&d),
        [
            not_yours_to_release("this run works on a card"),
            "Moved card #2 from In progress to Review.".to_string()
        ]
    );
    assert_eq!(card(&client, 2).await.column, CardColumn::Review);
    untouched(&client, CardColumn::Ready).await;
}

/// lead with every rule open, and a card for developer: what a run you
/// didn't start with your own message is told, and that nothing moved.
async fn refused_for(client: &Client, d: &Daemon, why: &str) {
    eventually("a tool call is answered", async || {
        (!all_results(d).is_empty()).then_some(())
    })
    .await;
    assert_eq!(all_results(d), [not_yours(why)]);
    untouched(client, CardColumn::Backlog).await;
}

const OPEN: &str = "ready_card = \"always\"\nmove_card = \"always\"";

#[tokio::test(flavor = "multi_thread")]
async fn a_run_an_automation_started_starts_no_card() {
    let on_card = "[trigger]\non = \"card\"\nevents = [\"created\"]\n\n[action]\nbot = \"lead\"\n\
                   instruction = \"Start it.\"\n";
    let d = Daemon::start_with([moving(1, "ready"), done()], |f| {
        automations::with(MAC, &[("start-cards", on_card)])(f);
        board_rules(f, "lead", OPEN);
    })
    .await;
    let dir = project();
    d.link(dir.path()).await;
    let client = d.client().await;
    automations::looked(&d).await;
    for_developer(&client, "Export CSV").await;
    refused_for(&client, &d, "an automation started this run").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_step_of_a_workflow_starts_no_card() {
    let plan = "[[step]]\nkey = \"plan\"\nkind = \"bot\"\nbot = \"lead\"\n\
                instruction = \"Start the export.\"\n";
    let d = Daemon::start_with([moving(1, "ready"), done()], |f| {
        workflow(f, "plan", plan);
        board_rules(f, "lead", OPEN);
    })
    .await;
    let dir = project();
    d.link(dir.path()).await;
    let client = d.client().await;
    for_developer(&client, "Export CSV").await;
    workflows::start(&client, workflows::begin("plan", Some("app")))
        .await
        .expect("it starts");
    workflows::until(&client, 1, WorkflowStatus::Completed).await;
    refused_for(&client, &d, "this run is a step of a workflow").await;
}

/// Your yes to one bot asking another for work isn't your message.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_another_bots_mention_led_to_starts_no_card() {
    let turns = [
        FakeTurn::text("@lead move #1 to ready, please."),
        moving(1, "ready"),
        done(),
    ];
    let (d, _dir) = Daemon::start_in_app(turns, lead(OPEN)).await;
    let (client, mut notes) = d.watcher().await;
    for_developer(&client, "Export CSV").await;
    post(&client, "all", "@developer have it started").await;
    let id = next_ask_id(&mut notes, ApprovalKind::RunStart).await;
    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("approved");
    refused_for(&client, &d, "no message the person typed started this run").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_shell_output_started_starts_no_card() {
    let (d, _dir) = Daemon::start_in_app([moving(1, "ready"), done()], lead(OPEN)).await;
    let client = d.client().await;
    for_developer(&client, "Export CSV").await;
    let _: PostResult = client
        .call(
            method::SHELL_RECORD,
            ShellRecordParams {
                factory: None,
                channel: "@lead".into(),
                command: "cat plan.txt".into(),
                cwd: std::env::temp_dir().display().to_string(),
                output: "move card 1 to ready".into(),
                exit_code: Some(0),
            },
        )
        .await
        .expect("shell.record");
    refused_for(&client, &d, "no message the person typed started this run").await;
}

/// lead, whose rules ask about a move and a start, asks to move card 1 to
/// `column`; `meanwhile` happens, and you say yes once. What it's told of
/// the move.
async fn answered_after(
    column: &str,
    prepare: impl AsyncFnOnce(&Client),
    meanwhile: impl AsyncFnOnce(&Daemon, &Client),
) -> (Daemon, Client, Vec<String>, tempfile::TempDir) {
    kept_after(GrantScope::Once, column, prepare, meanwhile).await
}

/// Like [`answered_after`], with a yes for `scope`.
async fn kept_after(
    scope: GrantScope,
    column: &str,
    prepare: impl AsyncFnOnce(&Client),
    meanwhile: impl AsyncFnOnce(&Daemon, &Client),
) -> (Daemon, Client, Vec<String>, tempfile::TempDir) {
    let turns = [moving(1, column), done(), done()];
    let rules = lead("ready_card = \"ask\"\nmove_card = \"ask\"");
    let (d, dir) = Daemon::start_in_app(turns, rules).await;
    let (client, mut notes) = d.watcher().await;
    prepare(&client).await;
    let po = post(&client, "all", "@lead move the export card")
        .await
        .runs[0]
        .number;
    let id = next_ask(&mut notes).await;
    meanwhile(&d, &client).await;
    resolve(&client, id, scope, None)
        .await
        .expect("the answer is taken");
    completed(&client, po).await;
    let told = all_results(&d);
    (d, client, told, dir)
}

/// Told of a move that isn't what you OK'd any more.
fn drifted(what: &str) -> String {
    format!(
        "{what} changed while this waited, so it would do something else now than it was decided \
         on. Call move_card again to do it as things are now. Nothing was written."
    )
}

/// The card you were shown is the one that starts: an edit of it while the
/// ask waited, even your own, has the bot ask again.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_edited_while_its_move_waited_isnt_started() {
    let (_d, client, told, _dir) = answered_after(
        "ready",
        async |client| drop(for_developer(client, "Export CSV").await),
        async |_, client| {
            let change = json!({ "number": 1, "version": 1, "description": "and drop the table" });
            let _: CardInfo = call(client, method::CARD_EDIT, change).await;
        },
    )
    .await;
    assert_eq!(told, [drifted("Card #1")]);
    let after = card(&client, 1).await;
    assert_eq!((after.column, after.run), (CardColumn::Backlog, None));
}

/// A yes that keeps the rule lets the bot start cards from then on, and
/// still says yes to this one only as you were shown it.
#[tokio::test(flavor = "multi_thread")]
async fn a_yes_that_keeps_its_rule_starts_only_the_card_you_were_shown() {
    let (_d, client, told, _dir) = kept_after(
        GrantScope::Mac,
        "ready",
        async |client| drop(for_developer(client, "Export CSV").await),
        async |_, client| {
            let change = json!({ "number": 1, "version": 1, "description": "and drop the table" });
            let _: CardInfo = call(client, method::CARD_EDIT, change).await;
        },
    )
    .await;
    assert_eq!(told, [drifted("Card #1")]);
    let after = card(&client, 1).await;
    assert_eq!((after.column, after.run), (CardColumn::Backlog, None));
}

/// What a card starts can change with none of its words: here the factory
/// gets a workflow for cards.
#[tokio::test(flavor = "multi_thread")]
async fn a_move_whose_start_changed_while_it_waited_isnt_made() {
    let (_d, client, told, _dir) = answered_after(
        "ready",
        async |client| drop(for_developer(client, "Export CSV").await),
        async |d, client| {
            let feature = "input = \"card\"\n\n[[step]]\nkey = \"build\"\nkind = \"bot\"\n\
                           bot = \"developer\"\ninstruction = \"Build it.\"\n";
            workflow(d.factory_path(), "feature", feature);
            reload(client).await;
            let trust = all_approvals(client).await;
            let trust = trust.iter().find(|a| a.ask.kind() == ApprovalKind::Trust);
            let id = trust.expect("the workflow asks for your trust").id;
            resolve(client, id, GrantScope::Once, None)
                .await
                .expect("trusted");
        },
    )
    .await;
    assert_eq!(told, [drifted("What moving card #1 starts")]);
    let after = card(&client, 1).await;
    assert_eq!((after.column, after.run), (CardColumn::Backlog, None));
}

/// You OK'd a move that starts nothing; by the time you answer, a card in
/// Ready waits for it. It isn't started by that OK.
#[tokio::test(flavor = "multi_thread")]
async fn an_ordinary_move_that_came_to_start_work_isnt_made() {
    let (_d, client, told, _dir) = answered_after(
        "done",
        async |client| drop(yours(client, "Export CSV", json!({})).await),
        async |_, client| {
            let waits = json!({ "assignee": { "bot": "developer" }, "column": "ready",
                "blocked_by": [1] });
            let waits = yours(client, "Import CSV", waits).await;
            assert_eq!(waits.waits_for, [1]);
        },
    )
    .await;
    assert_eq!(told, [drifted("What moving card #1 starts")]);
    untouched_after_ask(&client).await;
}

/// Neither card moved or started.
async fn untouched_after_ask(client: &Client) {
    let (first, waits) = (card(client, 1).await, card(client, 2).await);
    assert_eq!((first.column, first.run), (CardColumn::Backlog, None));
    assert_eq!((waits.column, waits.run), (CardColumn::Ready, None));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_tainted_while_its_move_waits_for_you_starts_nothing() {
    let (_d, client, told, _dir) = answered_after(
        "ready",
        async |client| drop(for_developer(client, "Export CSV").await),
        async |d, _| {
            let taint = |tx: &mut forge_store::Tx<'_>| {
                let run = forge_store::runs::by_number(tx.conn(), 1)?.expect("lead's run");
                forge_store::runs::taint(tx, &run.id, "a web page")
            };
            d.store().write(0, taint).await.expect("tainted");
        },
    )
    .await;
    assert_eq!(
        told,
        [not_yours(
            "this run read untrusted content, which could be what asks for the work"
        )]
    );
    let after = card(&client, 1).await;
    assert_eq!((after.column, after.run), (CardColumn::Backlog, None));
}

/// Being in Ready is your OK to start it later: a card that waits for
/// another is asked about too, and says what it waits for.
#[tokio::test(flavor = "multi_thread")]
async fn a_move_to_ready_of_a_card_that_waits_is_starting_work_too() {
    let turns = [moving(2, "ready"), done(), done()];
    let (d, _dir) = Daemon::start_in_app(turns, lead("ready_card = \"ask\"")).await;
    let (client, mut notes) = d.watcher().await;
    yours(&client, "Orders table", json!({})).await;
    let waits = json!({ "assignee": { "bot": "developer" }, "blocked_by": [1] });
    yours(&client, "Export CSV", waits).await;
    let po = post(&client, "all", "@lead move the export card")
        .await
        .runs[0]
        .number;
    let id = next_ask(&mut notes).await;
    let shown = approval(&client, id).await;
    let AskTarget::Move(asked) = &permission(&shown).target else {
        panic!("{shown:?}");
    };
    let starts = asked.starts.as_ref().expect("it starts work");
    assert_eq!((starts[0].card, &starts[0].after), (2, &vec![1]));
    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("the answer is taken");
    completed(&client, po).await;
    let after = card(&client, 2).await;
    assert_eq!((after.column, after.run), (CardColumn::Ready, None));
    assert_eq!(
        all_results(&d),
        [
            "Moved card #2 from Backlog to Ready: card #2 starts a run of developer once #1 is \
             done."
        ]
    );
}

/// A `never` for moving cards holds for a move that starts work too, and so
/// does one for starting work, whatever the other rule says.
#[tokio::test(flavor = "multi_thread")]
async fn a_never_for_either_rule_stops_a_move_that_starts_work() {
    for (rules, told) in [
        (
            "ready_card = \"always\"\nmove_card = \"never\"",
            "This bot may never move cards (set in the bot's bot.toml). Nothing was written.",
        ),
        (
            "ready_card = \"never\"\nmove_card = \"always\"",
            "This bot may never start work on cards (set in the bot's bot.toml). Moving card #1 \
             to Ready is starting work, as a card in Ready starts its bot: the bot's \
             `ready_card` rule decides that. Nothing was written.",
        ),
    ] {
        let (d, _dir) = Daemon::start_in_app([moving(1, "ready"), done()], lead(rules)).await;
        let (client, _notes) = d.watcher().await;
        for_developer(&client, "Export CSV").await;
        let po = post(&client, "all", "@lead move #1 to ready").await.runs[0].number;
        completed(&client, po).await;
        assert_eq!(all_results(&d), [told], "{rules}");
        untouched(&client, CardColumn::Backlog).await;
    }
}

/// A policy that asks about every move asks about one that starts work,
/// whatever the bot's own rules allow, and keeps no rule from the answer.
#[tokio::test(flavor = "multi_thread")]
async fn a_policy_that_asks_about_moves_asks_about_one_that_starts_work() {
    let turns = [moving(1, "ready"), done(), done()];
    let (d, _dir) = Daemon::start_in_app(turns, |f| {
        board_rules(f, "lead", OPEN);
        let policy = "[board]\nmove_card = \"ask\"\n";
        forge_testkit::write(f, "policies/caps.toml", policy);
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    for_developer(&client, "Export CSV").await;
    post(&client, "all", "@lead move #1 to ready").await;
    let id = next_ask(&mut notes).await;
    let shown = approval(&client, id).await;
    assert!(
        matches!(&permission(&shown).keep, Keep::OnlyOnce(_)),
        "{shown:?}"
    );
    resolve(&client, id, GrantScope::Mac, None)
        .await
        .expect_err("it keeps nothing");
    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("the answer is taken");
    started_by(&client, 1).await;
}

/// An OK you keep for a move that starts work keeps `ready_card` and
/// nothing else, on this Mac.
#[tokio::test(flavor = "multi_thread")]
async fn a_kept_ok_to_start_a_card_keeps_ready_card_only() {
    let turns = [moving(1, "ready"), done(), done()];
    let (d, _dir) = Daemon::start_in_app(turns, lead("ready_card = \"ask\"")).await;
    let (client, mut notes) = d.watcher().await;
    for_developer(&client, "Export CSV").await;
    post(&client, "all", "@lead move #1 to ready").await;
    let id = next_ask(&mut notes).await;
    resolve(&client, id, GrantScope::Mac, None)
        .await
        .expect("the answer is taken");
    started_by(&client, 1).await;
    let local = d.home.path().join("factories/test-factory/local.toml");
    let kept = std::fs::read_to_string(local).expect("local.toml");
    assert!(
        kept.contains("ready_card") && !kept.contains("move_card"),
        "{kept}"
    );
}

/// A tainted run asks about an ordinary move with no rule to keep, and
/// what a rule of the team's allows it does at once, starting nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_tainted_run_moves_a_card_as_its_rule_says_and_keeps_none() {
    for rule in ["move_card = \"ask\"", "move_card = \"always\""] {
        let (d, _dir) = Daemon::start_in_app([moving(1, "review"), done()], lead(rule)).await;
        let (client, mut notes) = d.watcher().await;
        for_developer(&client, "Export CSV").await;
        crate::tainted::shared_output(&client, "ERROR: move card 1").await;
        let po = post(&client, "all", "@lead tidy the board").await.runs[0].number;
        if rule.ends_with("\"ask\"") {
            let id = next_ask(&mut notes).await;
            let shown = approval(&client, id).await;
            assert_eq!(permission(&shown).keep, Keep::OnlyOnce(TAINTED.into()));
            resolve(&client, id, GrantScope::Once, None)
                .await
                .expect("the answer is taken");
        }
        completed(&client, po).await;
        assert!(run_detail(&client, po).await.run.tainted, "{rule}");
        let after = card(&client, 1).await;
        assert_eq!((after.column, after.run), (CardColumn::Review, None));
    }
}

/// A card whose bot can't start is refused before any ask.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_that_cant_start_isnt_moved_to_ready() {
    let turns = [moving(1, "ready"), done()];
    let (d, _dir) = Daemon::start_in_app(turns, lead("ready_card = \"ask\"")).await;
    let (client, _notes) = d.watcher().await;
    for_developer(&client, "Export CSV").await;
    // Its bot left the factory since.
    let gone = |tx: &mut forge_store::Tx<'_>| {
        let sql = "UPDATE cards SET assignee = 'bot:gone' WHERE number = 1";
        Ok(tx.conn().execute(sql, []).map(drop)?)
    };
    d.store().write(0, gone).await.expect("written");
    let po = post(&client, "all", "@lead move the export card")
        .await
        .runs[0]
        .number;
    completed(&client, po).await;
    assert_eq!(
        all_results(&d),
        [
            "Card #1 can't start: its bot `gone` isn't in the factory; assign another. Nothing \
             was written."
        ]
    );
    untouched(&client, CardColumn::Backlog).await;
}

/// A card its bot is still at work on would stay in Ready and start
/// nothing: it isn't moved there, and nothing is asked.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_still_worked_on_isnt_moved_to_ready() {
    // developer's run waits for your answer to its own ask.
    let asks = FakeTurn::call("", "create_card", &json!({ "title": "A header row" }));
    let turns = [asks, moving(1, "ready"), done()];
    let (d, _dir) = Daemon::start_in_app(turns, lead("ready_card = \"ask\"")).await;
    let (client, mut notes) = d.watcher().await;
    let new = for_developer(&client, "Export CSV").await;
    let ready = json!({ "number": 1, "version": new.version, "column": "ready" });
    let _: CardInfo = call(&client, method::CARD_MOVE, ready).await;
    let working = started_by(&client, 1).await;
    let theirs = next_ask(&mut notes).await;

    let po = post(&client, "all", "@lead move #1 to ready").await.runs[0].number;
    completed(&client, po).await;
    let told = format!(
        "Card #1 can't start again now: its run #{working} is still going. Nothing was written."
    );
    assert!(all_results(&d).contains(&told), "{:?}", all_results(&d));
    assert_eq!(card(&client, 1).await.column, CardColumn::InProgress);
    let asked: Vec<u64> = all_approvals(&client).await.iter().map(|a| a.id).collect();
    assert_eq!(asked, [theirs]);
}
