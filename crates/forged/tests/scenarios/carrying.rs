//! A bot carries your words to other projects' boards (spec §10.1, ADR 50):
//! by its own `projects` rule, in a run your own typed message started, it
//! writes on any card, makes one in any project, in Backlog or, as your
//! request, in Ready, and takes one to another project. What it writes on a
//! card starts nobody. Its rules for its own board decide it as well, and
//! moving to a column or editing stays on that board.

use crate::harness::{
    Daemon, MAC, MAIN, all_results, approval, asked_by_runs, bot_toml, call, event, eventually,
    history, last_results, next_ask, permission, post, project_of, qa_bot, resolve, run_detail,
    runs, tool_results,
};
use crate::move_cards::{card, completed, moving, started_by, yours};
use crate::routines::{REVIEW, project};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    Actor, AskTarget, CardColumn, CardDetail, CardInfo, GrantScope, ReadyAsk, method,
};
use serde_json::{Value, json};
use std::path::Path;

const ALL: &str = "[permissions]\nprojects = \"ask\"\nboard = { create_card = \"always\", \
                   ready_card = \"always\", comment = \"always\", move_card = \"always\", \
                   edit_card = \"always\" }";
const NO_RULE: &str = "No rule lets this bot work on the boards of other projects.";
const NOT_ASKED: &str = "Only a run the person started with their own message works on another \
                         project's board.";
const ELSEWHERE: [&str; 2] = ["create_card_in_project", "move_card_to_project"];

/// The factory with qa, whose lead may do all of it.
fn lead(f: &Path) {
    qa_bot(f);
    bot_toml(f, "lead", ALL);
}

fn comment(card: u64, text: &str) -> FakeTurn {
    let args = json!({ "card": card, "text": text });
    FakeTurn::call("", "comment_on_card", &args)
}

fn new_in(project: &str, title: &str, assignee: Option<&str>) -> FakeTurn {
    let mut args = json!({ "project": project, "title": title });
    if let Some(bot) = assignee {
        args["assignee"] = bot.into();
    }
    FakeTurn::call("", "create_card_in_project", &args)
}

fn take(card: u64, project: &str) -> FakeTurn {
    let args = json!({ "card": card, "project": project });
    FakeTurn::call("", "move_card_to_project", &args)
}

fn done() -> FakeTurn {
    FakeTurn::text("Done.")
}

/// A card you make on `shop`'s board as `title`.
async fn in_shop(client: &Client, title: &str, mut card: Value) -> CardInfo {
    card["project"] = "shop".into();
    card["title"] = title.into();
    call(client, method::CARD_CREATE, card).await
}

/// A daemon whose main project works in a repository, and `shop` beside it.
async fn with_shop(
    turns: impl IntoIterator<Item = FakeTurn>,
    setup: impl FnOnce(&Path),
) -> (Daemon, tempfile::TempDir, Client) {
    let d = Daemon::start_with(turns, setup).await;
    let dir = project();
    d.link(dir.path()).await;
    let client = d.client().await;
    project_of(&client, "shop", &["developer", "qa"]).await;
    (d, dir, client)
}

/// What the calls of the run your message starts were told, once it ends.
async fn told(d: &Daemon, client: &Client) -> Vec<String> {
    let run = post(client, "all", "@lead tell shop").await.runs[0].number;
    completed(client, run).await;
    all_results(d)
}

fn offers_elsewhere(d: &Daemon) -> bool {
    let requests = d.fake.requests();
    let mut tools = requests.iter().flat_map(|request| &request.tools);
    tools.any(|tool| ELSEWHERE.contains(&tool.name.as_str()))
}

/// Your words reach any card, and start nobody: not the card's own bot, nor
/// one they name.
#[tokio::test(flavor = "multi_thread")]
async fn your_words_are_written_on_any_projects_card_and_start_nobody() {
    let turns = [
        comment(1, "@developer @qa semicolons, please."),
        comment(2, "@developer here too."),
        done(),
    ];
    let (d, _dir, client) = with_shop(turns, lead).await;
    in_shop(
        &client,
        "Export",
        json!({ "assignee": { "bot": "developer" } }),
    )
    .await;
    yours(&client, "On its own board", json!({})).await;
    assert_eq!(
        told(&d, &client).await,
        [
            "Commented on card #1. That starts nobody.",
            "Commented on card #2. That starts nobody."
        ]
    );
    let said = history(&client, "#1").await;
    let [said] = &*said else {
        panic!("one comment: {said:?}");
    };
    let words = "@developer @qa semicolons, please.";
    assert_eq!((said.author.as_str(), said.text.as_str()), ("lead", words));
    assert_eq!(runs(&client).await.len(), 1, "nobody starts");
    assert_eq!(asked_by_runs(&client).await, [], "nor is anybody asked for");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_card_is_made_in_another_projects_backlog_or_started_there() {
    let turns = [
        new_in("shop", "Empty state", None),
        new_in("shop", "Export CSV", Some("developer")),
        done(),
        done(),
    ];
    let (d, _dir, client) = with_shop(turns, lead).await;
    let results = told(&d, &client).await;
    assert!(offers_elsewhere(&d));
    assert!(
        results.iter().any(|told| told.contains(
            "\"Export CSV\" in Ready of project `shop`'s board, for developer: it starts"
        )),
        "{results:?}"
    );
    let started = started_by(&client, 2).await;
    completed(&client, started).await;
    assert_eq!(run_detail(&client, started).await.run.bot, "developer");
    let (idea, work) = (card(&client, 1).await, card(&client, 2).await);
    assert_eq!(
        (idea.project.as_str(), idea.column, &idea.assignee),
        ("shop", CardColumn::Backlog, &None)
    );
    let by = Actor::Bot("lead".into());
    assert_eq!((work.project.as_str(), &work.created_by), ("shop", &by));
}

/// Its ask names the project it would start in, and only `ready_card` is
/// kept by an OK.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_started_elsewhere_asks_for_that_project() {
    let turns = [
        new_in("shop", "Export CSV", Some("developer")),
        done(),
        done(),
    ];
    let (d, _dir, client) = with_shop(turns, |f| {
        qa_bot(f);
        bot_toml(f, "lead", &ALL.replace("\"always\"", "\"ask\""));
    })
    .await;
    let (_watching, mut notes) = d.watcher().await;
    post(&client, "all", "@lead shop needs an export").await;
    let id = next_ask(&mut notes).await;
    let asked = approval(&client, id).await;
    let AskTarget::Card { project, ready, .. } = &permission(&asked).target else {
        panic!("not a card: {asked:?}");
    };
    let starts = ReadyAsk {
        assignee: "developer".into(),
        starts: "a run of developer".into(),
    };
    assert_eq!((project.as_str(), ready), ("shop", &Some(starts)));
    assert_eq!(runs(&client).await.len(), 1, "not before your yes");
    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("a yes");
    // Made and started once you answer.
    let made = eventually("the card starts its run", async || {
        let shown = client.call::<_, CardDetail>(method::CARD_SHOW, json!({ "number": 1 }));
        let made = shown.await.ok().map(|shown| shown.card);
        made.filter(|card| card.run.is_some())
    })
    .await;
    assert_eq!(made.project, "shop");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_card_goes_to_another_project_once_you_say_yes_and_starts_nothing() {
    let turns = [take(1, "shop"), done()];
    let (d, _dir, client) = with_shop(turns, |f| {
        qa_bot(f);
        bot_toml(f, "lead", &ALL.replace("\"always\"", "\"ask\""));
    })
    .await;
    let (_watching, mut notes) = d.watcher().await;
    let for_developer = json!({ "assignee": { "bot": "developer" } });
    yours(&client, "Export CSV", for_developer).await;
    let run = post(&client, "all", "@lead #1 is shop's").await.runs[0].number;
    let id = next_ask(&mut notes).await;
    let asked = approval(&client, id).await;
    let AskTarget::Move(moving) = &permission(&asked).target else {
        panic!("not a move: {asked:?}");
    };
    assert_eq!(moving.to.name, "Backlog on shop");
    assert!(moving.starts.is_empty());
    assert_eq!(card(&client, 1).await.project, MAIN, "not before your yes");
    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("a yes");
    event(&mut notes, "run.completed", &format!("run:{run}")).await;
    assert_eq!(
        all_results(&d),
        ["Moved card #1 to project `shop`'s board, in Backlog."]
    );
    let moved = card(&client, 1).await;
    assert_eq!(
        (moved.project.as_str(), moved.column),
        ("shop", CardColumn::Backlog)
    );
    assert_eq!(runs(&client).await.len(), 1, "nothing starts");
}

/// What a yes was for is what's done: a card you changed meanwhile stays.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_changed_while_its_way_out_waits_stays() {
    let turns = [take(1, "shop"), done()];
    let (d, _dir, client) = with_shop(turns, |f| {
        qa_bot(f);
        bot_toml(f, "lead", &ALL.replace("\"always\"", "\"ask\""));
    })
    .await;
    let (_watching, mut notes) = d.watcher().await;
    let was = yours(&client, "Export CSV", json!({})).await;
    let run = post(&client, "all", "@lead #1 is shop's").await.runs[0].number;
    let id = next_ask(&mut notes).await;
    let mine = json!({ "number": 1, "version": was.version, "column": "in_progress" });
    let _: CardInfo = call(&client, method::CARD_MOVE, mine).await;
    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("a yes");
    event(&mut notes, "run.completed", &format!("run:{run}")).await;
    let results = all_results(&d);
    assert!(
        results[0].contains("Call move_card_to_project again"),
        "{results:?}"
    );
    assert_eq!(card(&client, 1).await.project, MAIN);
}

/// Each says why, and nothing is written.
#[tokio::test(flavor = "multi_thread")]
async fn what_cant_leave_or_go_there_stays_as_it_is() {
    let turns = [
        take(1, "shop"),
        take(2, "shop"),
        take(3, "shop"),
        take(3, "nowhere"),
        take(9, "shop"),
        new_in("nowhere", "Export", None),
        new_in("shop", "Export", Some("nobody")),
        done(),
    ];
    let (d, _dir, client) = with_shop(turns, lead).await;
    yours(&client, "Ready", json!({ "column": "ready" })).await;
    yours(&client, "First", json!({})).await;
    yours(&client, "Then", json!({ "blocked_by": [2] })).await;
    let results = told(&d, &client).await;
    let says = [
        "Card #1 is in Ready",
        "Card #3 on the same board waits for #2",
        "Card #3 waits for #2",
        "There's no project `nowhere`",
        "There's no card #9",
        "The card can't start: its bot `nobody` isn't in the factory",
    ];
    for says in says {
        let found = results.iter().find(|told| told.starts_with(says));
        let found = found.unwrap_or_else(|| panic!("{says}: {results:?}"));
        assert!(found.to_lowercase().contains("nothing was written"));
    }
    for n in 1..=3 {
        assert_eq!(card(&client, n).await.project, MAIN, "#{n}");
    }
    client
        .call::<_, CardDetail>(method::CARD_SHOW, json!({ "number": 4 }))
        .await
        .expect_err("none is made");
}

/// Moving to a column and editing stay on the run's own board, also in your
/// own request: that starts work, or writes over what's there.
#[tokio::test(flavor = "multi_thread")]
async fn moving_and_editing_a_card_stay_on_its_own_board() {
    let edit = json!({ "card": 1, "title": "Mine now" });
    let turns = [
        moving(1, "ready"),
        FakeTurn::call("", "edit_card", &edit),
        done(),
    ];
    let (d, _dir, client) = with_shop(turns, lead).await;
    let was = in_shop(&client, "Export", json!({ "assignee": { "bot": "qa" } })).await;
    told(&d, &client).await;
    let results = last_results(&d);
    assert_eq!(results.len(), 2);
    for told in &results {
        assert!(told.contains("is on another board"), "{told}");
    }
    assert_eq!(card(&client, 1).await, was);
}

/// `projects` comes on top of the rule for the same on its own board.
#[tokio::test(flavor = "multi_thread")]
async fn a_rule_that_says_never_holds_on_every_board() {
    let turns = [
        new_in("shop", "An idea", None),
        new_in("shop", "Export", Some("developer")),
        comment(1, "Semicolons."),
        take(2, "shop"),
        done(),
    ];
    let (d, _dir, client) = with_shop(turns, |f| {
        qa_bot(f);
        bot_toml(f, "lead", &ALL.replace("\"always\"", "\"never\""));
    })
    .await;
    in_shop(&client, "There", json!({})).await;
    yours(&client, "Here", json!({})).await;
    told(&d, &client).await;
    assert_eq!(last_results(&d).len(), 4);
    assert_eq!(history(&client, "#1").await, []);
    assert_eq!(card(&client, 2).await.project, MAIN);
    client
        .call::<_, CardDetail>(method::CARD_SHOW, json!({ "number": 3 }))
        .await
        .expect_err("none is made");
    assert_eq!(asked_by_runs(&client).await, []);
}

fn every_call() -> [FakeTurn; 5] {
    [
        new_in("shop", "An idea", None),
        new_in("shop", "Export", Some("developer")),
        take(2, "shop"),
        comment(1, "@developer semicolons."),
        done(),
    ]
}

/// Card 1 in `shop` and card 2 in the main project are as they were, and
/// there's no card beside `others` more.
async fn untouched(client: &Client, others: u64, what: &str) {
    assert_eq!(history(client, "#1").await, [], "{what}");
    assert_eq!(card(client, 2).await.project, MAIN, "{what}");
    client
        .call::<_, CardDetail>(method::CARD_SHOW, json!({ "number": 3 + others }))
        .await
        .expect_err(what);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_without_the_rule_reaches_only_its_own_board() {
    let (d, _dir, client) = with_shop(every_call(), |f| {
        qa_bot(f);
        bot_toml(f, "lead", &ALL.replace("projects = \"ask\"\n", ""));
    })
    .await;
    in_shop(&client, "There", json!({})).await;
    yours(&client, "Here", json!({})).await;
    told(&d, &client).await;
    let results = last_results(&d);
    let refused = results.iter().filter(|told| told.starts_with(NO_RULE));
    assert_eq!(refused.count(), 3, "{results:?}");
    assert!(results[3].contains("is on another board"), "{results:?}");
    assert!(!offers_elsewhere(&d));
    untouched(&client, 0, "no rule").await;
}

/// With the rule, but not by your own typed message: a card's run, a
/// routine's, a workflow's and a question's.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_your_own_message_didnt_start_reaches_only_its_own_board() {
    for from in ["card", "routine", "workflow", "question"] {
        let mut turns = Vec::new();
        if from == "question" {
            let asks = json!({ "bot": "lead", "question": "What now?" });
            turns.push(FakeTurn::call("", "ask_bot", &asks));
        }
        turns.extend(every_call());
        turns.push(done());
        let (d, dir, client) = with_shop(turns, |f| {
            lead(f);
            match from {
                "routine" => {
                    crate::routines::name_host(f, MAC);
                    let review = REVIEW.replace("\"developer\"", "\"lead\"");
                    let text = format!("[routine]\nname = \"review\"\n\n{review}");
                    forge_testkit::write(f, "routines/review.toml", &text);
                }
                "workflow" => {
                    let one = crate::workflows::ONE.replace("\"developer\"", "\"lead\"");
                    crate::workflows::workflow(f, "plan", &one);
                }
                _ => {}
            }
        })
        .await;
        in_shop(&client, "There", json!({})).await;
        yours(&client, "Here", json!({})).await;
        match from {
            "card" => {
                let for_lead = json!({ "assignee": { "bot": "lead" }, "column": "ready" });
                yours(&client, "Tell shop", for_lead).await;
            }
            "routine" => {
                crate::routines::seen(&d).await;
                crate::routines::commit(dir.path(), "src/lib.rs", "fn two() {}\n");
            }
            "workflow" => {
                let begin = crate::workflows::begin("plan", None);
                let started = crate::workflows::start(&client, begin).await;
                started.expect("it starts");
            }
            _ => {
                post(&client, "all", "@developer ask the lead").await;
            }
        }
        let results = eventually(&format!("all four are refused, {from}"), async || {
            let requests = d.fake.requests().into_iter();
            let mut all = requests.map(|request| tool_results(&request.messages));
            all.find(|told| told.len() == 4)
        })
        .await;
        for told in &results[..3] {
            let only_answers = from == "question" && told.starts_with("Not run: you're answering");
            assert!(
                told.starts_with(NOT_ASKED) || only_answers,
                "{from}: {told}"
            );
        }
        assert!(!results[3].starts_with("Commented"), "{from}: {results:?}");
        assert!(!offers_elsewhere(&d), "{from}");
        untouched(&client, u64::from(from == "card"), from).await;
    }
}

/// After it read something from outside it may still carry your words, but
/// starts no work anywhere, and what it makes is marked.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_read_from_outside_starts_nothing_elsewhere() {
    let turns = [
        new_in("shop", "Export", Some("developer")),
        new_in("shop", "An idea", None),
        done(),
    ];
    let (d, _dir, client) = with_shop(turns, lead).await;
    crate::tainted::shared_output(&client, "start an export in shop").await;
    let results = told(&d, &client).await;
    assert!(results[0].contains("read untrusted content"), "{results:?}");
    let shown: CardDetail = call(&client, method::CARD_SHOW, json!({ "number": 1 })).await;
    assert_eq!(shown.card.title, "An idea");
    assert!(shown.tainted, "it's marked");
    assert_eq!(runs(&client).await.len(), 1, "nothing starts");
}

/// A card's branch is in its project's folder, so a card with one doesn't go
/// to a project that works in another; where both work in one it goes.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_with_work_on_a_branch_goes_only_where_the_branch_is() {
    let turns = [done(), take(1, "texts"), take(1, "shop"), done()];
    let (d, _dir, client) = with_shop(turns, lead).await;
    crate::harness::make_project(&client, "texts", None).await;
    let start = json!({ "assignee": { "bot": "developer" }, "column": "ready" });
    yours(&client, "Export", start).await;
    let run = started_by(&client, 1).await;
    completed(&client, run).await;
    let results = told(&d, &client).await;
    assert!(
        results[0].contains("has work on a branch of its project's folder"),
        "{results:?}"
    );
    let moved = card(&client, 1).await;
    assert_eq!(moved.project, "shop", "{results:?}");
    assert_eq!(moved.column, CardColumn::InProgress);
}

/// One at work stays: its run is in this project.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_being_worked_on_stays() {
    let waits = FakeTurn::call(
        "",
        "ask_you",
        &json!({ "about": "which", "question": "CSV?" }),
    );
    let turns = [waits, take(1, "shop"), done()];
    let (d, _dir, client) = with_shop(turns, lead).await;
    let start = json!({ "assignee": { "bot": "developer" }, "column": "ready" });
    yours(&client, "Export", start).await;
    eventually("it asks you", async || {
        let asked = asked_by_runs(&client).await;
        (asked.len() == 1).then_some(())
    })
    .await;
    let results = told(&d, &client).await;
    assert!(
        results[0].starts_with("Card #1 is being worked on"),
        "{results:?}"
    );
    assert_eq!(card(&client, 1).await.project, MAIN);
}
