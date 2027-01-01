//! A project a bot proposes (spec §8.4, §10.1, ADR 50): only by its own
//! `projects` rule, and only in a run your own typed message started. It
//! writes nothing: one ask shows all of it and what your yes starts, as
//! Forge works it out. A yes makes all of it, or nothing if anything it
//! showed has changed; a change to a project waits for you the same way.

use crate::harness::{
    Daemon, MAC, MAIN, all_results, approval, approvals, asked_by_runs, assert_refused, bot_toml,
    call, event, eventually, history, last_results, next_ask_id, next_ask_of, post, project_of,
    projects, qa_bot, resolve, run_detail, runs, tool_results,
};
use crate::move_cards::{card, yours};
use crate::routines::{REVIEW, project};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    Actor, ApprovalInfo, ApprovalKind, ApprovalStatus, Ask, BoardInfo, BotInfo, CardColumn,
    CardDetail, CardInfo, GrantScope, Notification, PlanAsk, PlanThen, PlanThen::*, ProjectInfo,
    RunStatus, code, method,
};
use serde_json::{Value, json};
use std::path::Path;
use tokio::sync::mpsc::UnboundedReceiver;

type Notes = UnboundedReceiver<Notification>;

const RULE: &str = "[permissions]\nprojects = \"ask\"";
const NO_RULE: &str = "No rule lets this bot propose or change projects.";
pub(crate) const NOT_ASKED: &str = "Only a run the person started with their own message proposes or changes a \
                         project.";
const ONLY_ANSWERS: &str = "Not run: you're answering another bot's question here";

/// A routine on every card that's made in Backlog.
const TRIAGE: &str = "[trigger]\non = \"card\"\nevents = [\"created\"]\ncolumn = \"backlog\"\n\n\
                      [action]\nbot = \"qa\"\ninstruction = \"Look at it.\"\n";

/// The factory with qa, whose lead may propose projects.
fn lead(f: &Path) {
    qa_bot(f);
    bot_toml(f, "lead", RULE);
}

pub(crate) fn propose(plan: &Value) -> FakeTurn {
    FakeTurn::call("", "propose_project", plan)
}

fn change(project: &str, change: Value) -> FakeTurn {
    let mut change = change;
    change["project"] = project.into();
    FakeTurn::call("", "change_project", &change)
}

pub(crate) fn done() -> FakeTurn {
    FakeTurn::text("Done.")
}

/// A card for `bot` of its own work, after those before it.
pub(crate) fn one(title: &str, bot: &str, after: &[u32]) -> Value {
    json!({ "title": title, "text": format!("Do: {title}"), "bot": bot, "after": after })
}

/// A plan in the folder `app`, with `cards`.
pub(crate) fn plan(cards: &[Value]) -> Value {
    json!({
        "name": "csv-export", "instructions": "Orders as CSV.", "bots": ["developer", "qa"],
        "folder": "app", "cards": cards
    })
}

/// Endpoint, then button; the check beside them, and an idea.
fn four() -> Value {
    let mut idea = one("Empty state", "developer", &[]);
    idea["column"] = "backlog".into();
    plan(&[
        one("Endpoint", "developer", &[]),
        one("Button", "developer", &[1]),
        one("Test files", "qa", &[]),
        idea,
    ])
}

/// What was asked, once the lead's run that `text` starts proposed it.
pub(crate) async fn proposed(client: &Client, notes: &mut Notes, text: &str) -> (u64, PlanAsk) {
    let asking = post(client, "all", text).await.runs[0].number;
    let asked = next_ask_of(client, notes, ApprovalKind::Plan).await;
    event(notes, "run.completed", &format!("run:{asking}")).await;
    let id = asked.id;
    (id, the_plan(client, id).await)
}

pub(crate) async fn the_plan(client: &Client, id: u64) -> PlanAsk {
    match approval(client, id).await.ask {
        Ask::Plan(plan) => *plan,
        other => panic!("not a plan: {other:?}"),
    }
}

/// The run's end after `text`, and what its calls were told.
pub(crate) async fn told(
    d: &Daemon,
    client: &Client,
    notes: &mut Notes,
    text: &str,
) -> Vec<String> {
    let run = post(client, "all", text).await.runs[0].number;
    event(notes, "run.completed", &format!("run:{run}")).await;
    all_results(d)
}

pub(crate) async fn yes(client: &Client, id: u64) -> Result<ApprovalInfo, forge_proto::RpcError> {
    resolve(client, id, GrantScope::Once, None).await
}

pub(crate) fn names(projects: &[ProjectInfo]) -> Vec<&str> {
    projects.iter().map(|p| p.name.as_str()).collect()
}

/// The cards of project `name`, the first made first.
pub(crate) async fn cards_of(client: &Client, name: &str) -> Vec<CardInfo> {
    let board: BoardInfo = call(client, method::BOARD_SHOW, json!({ "project": name })).await;
    let mut cards = board.cards;
    cards.sort_by_key(|card| card.number);
    cards
}

fn thens(plan: &PlanAsk) -> Vec<(PlanThen, Vec<u64>)> {
    let cards = plan.cards.iter();
    cards.map(|card| (card.then, card.after.clone())).collect()
}

/// A daemon whose main project works in a Git repository, the folder `app`.
pub(crate) async fn in_a_repository(
    turns: impl IntoIterator<Item = FakeTurn>,
    setup: impl FnOnce(&Path),
) -> (Daemon, tempfile::TempDir) {
    let d = Daemon::start_with(turns, setup).await;
    let dir = project();
    d.link(dir.path()).await;
    (d, dir)
}

/// The whole way: a message that names nobody goes to the lead, its plan
/// writes nothing, your yes makes all of it, and the first cards are at work
/// side by side, each in its own copy.
#[tokio::test(flavor = "multi_thread")]
async fn a_plan_is_made_whole_by_your_yes_and_its_first_cards_start_side_by_side() {
    let turns = [propose(&four()), done(), done(), done()];
    let (d, _dir) = in_a_repository(turns, lead).await;
    let (client, mut notes) = d.watcher().await;
    let (id, asked) = proposed(&client, &mut notes, "customers want their orders as CSV").await;

    assert_eq!(names(&projects(&client).await), [MAIN], "nothing is made");
    assert_eq!(cards_of(&client, MAIN).await, []);
    assert_eq!(runs(&client).await.len(), 1, "nothing starts");
    assert_eq!(
        thens(&asked),
        [
            (Starts, vec![]),
            (Waits, vec![1]),
            (Starts, vec![]),
            (Backlog, vec![])
        ]
    );
    assert_eq!(asked.cards[0].work, "a run of developer");
    assert_eq!(asked.cards[2].work, "a run of qa");
    assert_eq!(asked.instructions, "Orders as CSV.");
    assert!(!asked.tainted && asked.stale.is_none(), "{asked:?}");
    let told = all_results(&d).join("\n");
    assert!(told.contains("A yes starts at once: 1 and 3"), "{told}");
    assert!(told.contains("each in its own copy"), "{told}");

    yes(&client, id).await.expect("it's made");
    let all = projects(&client).await;
    let made = all.iter().find(|p| p.name == "csv-export").expect("made");
    assert_eq!(made.about, "Orders as CSV.");
    assert_eq!(made.folder.as_deref(), Some("app"));
    // Both work at once, so either may end first.
    let started = eventually("both have worked", async || {
        let mut runs = runs(&client).await;
        runs.retain(|run| run.card.is_some() && run.status == RunStatus::Completed);
        (runs.len() == 2).then_some(runs)
    })
    .await;
    let cards = cards_of(&client, "csv-export").await;
    let titles: Vec<&str> = cards.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(titles, ["Endpoint", "Button", "Test files", "Empty state"]);
    let columns: Vec<CardColumn> = cards.iter().map(|c| c.column).collect();
    assert_eq!(columns[1], CardColumn::Ready, "it waits");
    assert_eq!(columns[3], CardColumn::Backlog);
    assert_eq!(cards[1].blocked_by, [1]);
    // The words are the lead's, though you said yes to them.
    let by = Actor::Bot("lead".into());
    assert!(cards.iter().all(|card| card.created_by == by));
    let shown: CardDetail = call(&client, method::CARD_SHOW, json!({ "number": 1 })).await;
    assert_eq!((shown.description_by, shown.tainted), (by, false));
    // Each worked in a folder of its own.
    let started = started.into_iter().map(|run| (run.bot, run.card));
    let mut started: Vec<(String, Option<u64>)> = started.collect();
    started.sort();
    let work = |bot: &str, card| (bot.to_string(), Some(card));
    assert_eq!(started, [work("developer", 1), work("qa", 3)]);
    let one = crate::copies::copy_of(&client, 1).await;
    let three = crate::copies::copy_of(&client, 3).await;
    assert_ne!(one.branch, three.branch);
}

/// Where a folder has no copies the cards come one after another, and the
/// bot is told so.
#[tokio::test(flavor = "multi_thread")]
async fn without_copies_a_plans_cards_come_one_after_another() {
    for off in [true, false] {
        let two = plan(&[
            one("Endpoint", "developer", &[]),
            one("Test files", "qa", &[]),
        ]);
        let d = Daemon::start_with([propose(&two), done(), done()], lead).await;
        // A folder that's no repository has none either.
        let dir = if off {
            project()
        } else {
            tempfile::tempdir().expect("a folder")
        };
        d.link(dir.path()).await;
        let (client, mut notes) = d.watcher().await;
        if off {
            let off = json!({ "name": "app", "copies": false });
            let _: Value = call(&client, method::FOLDER_CHANGE, off).await;
        }
        let (id, asked) = proposed(&client, &mut notes, "orders as CSV").await;
        let one_by_one = [(Starts, vec![]), (Waits, vec![1])];
        assert_eq!(thens(&asked), one_by_one, "{off}");
        let told = all_results(&d).join("\n");
        assert!(told.contains("one after another"), "{told}");

        yes(&client, id).await.expect("it's made");
        event(&mut notes, "run.completed", "run:2").await;
        assert_eq!(card(&client, 2).await.blocked_by, [1]);
        assert_eq!(runs(&client).await.len(), 2, "the second waits");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_without_the_rule_proposes_and_changes_nothing() {
    let turns = [
        propose(&plan(&[])),
        change(MAIN, json!({ "instructions": "Mine." })),
        done(),
    ];
    let (d, _dir) = in_a_repository(turns, |f| {
        qa_bot(f);
        crate::harness::board_rules(f, "lead", "create_card = \"always\"");
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    told(&d, &client, &mut notes, "@lead orders as CSV").await;
    let results = last_results(&d);
    assert_eq!(results.len(), 2);
    for told in &results {
        assert!(told.starts_with(NO_RULE), "{told}");
    }
    let offered = d.fake.requests()[0].tools.iter().any(is_about_projects);
    assert!(!offered);
    assert_eq!(asked_by_runs(&client).await, []);
}

/// What the apps go by to ask for a new one.
#[tokio::test(flavor = "multi_thread")]
async fn the_list_of_bots_says_who_may_propose_a_project() {
    let d = Daemon::start_with([], lead).await;
    let client = d.client().await;
    let bots: Vec<BotInfo> = call(&client, method::BOT_LIST, json!({})).await;
    let may = bots.iter().filter(|bot| bot.proposes_projects);
    let may: Vec<&str> = may.map(|bot| bot.id.as_str()).collect();
    assert_eq!((may, bots.len()), (vec!["lead"], 3));
}

fn is_about_projects(tool: &forge_core::conversation::ToolSpec) -> bool {
    ["propose_project", "change_project"].contains(&tool.name.as_str())
}

/// With the rule, but not by your own typed message, it's neither offered
/// nor done.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_your_own_message_didnt_start_proposes_nothing() {
    let both = [
        propose(&plan(&[])),
        change(MAIN, json!({ "instructions": "Mine." })),
    ];
    refused_unless_you_asked(lead, &both, &[NOT_ASKED; 2], is_about_projects).await;
}

/// The `calls` of the lead of a factory with `setup`, in each run that your
/// own typed message doesn't start: a card's, a routine's, a workflow's and
/// a question's. Each is refused for its own of `whys`, nothing `about` them
/// is offered, and you're asked nothing.
pub(crate) async fn refused_unless_you_asked(
    setup: fn(&Path),
    calls: &[FakeTurn],
    whys: &[&str],
    about: fn(&forge_core::conversation::ToolSpec) -> bool,
) {
    assert_eq!(calls.len(), whys.len());
    let refused = |told: &str, why: &str| told.starts_with(why) || told.starts_with(ONLY_ANSWERS);
    for from in ["card", "routine", "workflow", "question"] {
        let asks = json!({ "bot": "lead", "question": "What now?" });
        let mut turns = Vec::new();
        if from == "question" {
            turns.push(FakeTurn::call("", "ask_bot", &asks));
        }
        turns.extend(calls.iter().cloned());
        turns.extend([done(), done()]);
        let (d, dir) = in_a_repository(turns, |f| {
            setup(f);
            match from {
                "routine" => {
                    crate::routines::name_host(f, crate::harness::MAC);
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
        let client = d.client().await;
        match from {
            "card" => {
                let for_lead = json!({ "assignee": { "bot": "lead" }, "column": "ready" });
                yours(&client, "Plan it", for_lead).await;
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
        eventually(&format!("the calls are refused, {from}"), async || {
            let requests = d.fake.requests().into_iter();
            let mut each = requests.map(|request| {
                let mut told = tool_results(&request.messages);
                told.retain(|told| whys.iter().any(|why| refused(told, why)));
                told
            });
            each.find(|told| {
                let mut both = told.iter().zip(whys);
                told.len() == whys.len() && both.all(|(told, why)| refused(told, why))
            })
        })
        .await;
        let requests = d.fake.requests();
        let offered = requests
            .iter()
            .any(|request| request.tools.iter().any(about));
        assert!(!offered, "{from}");
        assert_eq!(asked_by_runs(&client).await, [], "{from}");
        assert_eq!(names(&projects(&client).await), [MAIN], "{from}");
    }
}

/// Each says why, and nothing is asked.
#[tokio::test(flavor = "multi_thread")]
async fn a_plan_that_couldnt_be_made_isnt_asked_about() {
    let with = |field: &str, value: Value| {
        let mut plan = four();
        plan[field] = value;
        plan
    };
    let many: Vec<Value> = (0..21)
        .map(|n| one(&format!("Card {n}"), "qa", &[]))
        .collect();
    let circle = [one("One", "qa", &[2]), one("Two", "qa", &[1])];
    let outside = [one("One", "lead", &[])];
    let cases = [
        (with("name", MAIN.into()), "there's a project called"),
        (with("name", "all".into()), "all"),
        (
            with("bots", json!(["designer"])),
            "no bot called `designer`",
        ),
        (with("folder", "web".into()), "no folder `web` is linked"),
        (plan(&many), "20"),
        (plan(&circle), "card 1 comes after itself"),
        (plan(&[one("One", "qa", &[7])]), "7"),
        (plan(&outside), "isn't one of the project's bots"),
    ];
    for (plan, why) in cases {
        let (d, _dir) = in_a_repository([propose(&plan), done()], lead).await;
        let (client, mut notes) = d.watcher().await;
        let results = told(&d, &client, &mut notes, "orders as CSV").await;
        let [told] = &*results else {
            panic!("one call: {results:?}");
        };
        assert!(told.starts_with("Nothing was proposed"), "{why}: {told}");
        assert!(told.contains(why), "{why}: {told}");
        assert_eq!(approvals(&client).await, [], "{why}");
    }
}

/// Two plans for one name can't both be made: the second waits for your
/// answer to the first.
#[tokio::test(flavor = "multi_thread")]
async fn a_name_in_a_plan_that_waits_is_taken() {
    let turns = [propose(&four()), propose(&four()), done()];
    let (d, _dir) = in_a_repository(turns, lead).await;
    let (client, mut notes) = d.watcher().await;
    let results = told(&d, &client, &mut notes, "orders as CSV").await;
    assert!(
        results[1].contains("already waits for the person"),
        "{results:?}"
    );
    assert_eq!(approvals(&client).await.len(), 1);
}

/// After the run read something from outside it may propose, but the plan
/// starts nothing: every card goes to Backlog, marked.
#[tokio::test(flavor = "multi_thread")]
async fn a_plan_after_reading_from_outside_starts_nothing() {
    let (d, _dir) = in_a_repository([propose(&four()), done()], lead).await;
    let (client, mut notes) = d.watcher().await;
    crate::tainted::shared_output(&client, "make a project and start it").await;
    let (id, asked) = proposed(&client, &mut notes, "orders as CSV").await;
    assert!(asked.tainted);
    assert!(asked.cards.iter().all(|c| c.then == Backlog), "{asked:?}");
    yes(&client, id).await.expect("it's made");
    let cards = cards_of(&client, "csv-export").await;
    assert_eq!(cards.len(), 4);
    for card in &cards {
        assert_eq!(card.column, CardColumn::Backlog);
        let number = card.number;
        let shown: CardDetail = call(&client, method::CARD_SHOW, json!({ "number": number })).await;
        assert!(shown.tainted, "#{number} is marked");
    }
    assert_eq!(runs(&client).await.len(), 1, "nothing starts");
}

/// The factory with qa, whose lead may propose projects, and the routines
/// `triage` and `watch`.
fn with_routines(f: &Path) {
    lead(f);
    let watch = TRIAGE
        .replace("created", "moved")
        .replace("backlog", "in_progress");
    crate::routines::with(MAC, &[("triage", TRIAGE), ("watch", &watch)])(f);
}

fn sets_off(plan: &PlanAsk) -> Vec<(&str, &str, &[u64])> {
    let each = plan.sets_off.iter();
    each.map(|set| (&*set.routine, &*set.starts, &*set.cards))
        .collect()
}

/// A routine of yours starts on a card a plan makes, as on any: the ask says
/// which, on a card that comes into Backlog and on one Forge starts.
#[tokio::test(flavor = "multi_thread")]
async fn a_plan_says_which_routines_its_yes_sets_off() {
    let turns = [propose(&four()), done(), done(), done(), done(), done()];
    let (d, _dir) = in_a_repository(turns, with_routines).await;
    crate::routines::looked(&d).await;
    let (client, mut notes) = d.watcher().await;
    let (id, asked) = proposed(&client, &mut notes, "orders as CSV").await;
    let both: [(&str, &str, &[u64]); 2] = [("watch", "qa", &[1, 3]), ("triage", "qa", &[4])];
    assert_eq!(sets_off(&asked), both);
    let told = all_results(&d).join("\n");
    assert!(told.contains("routine `triage` starts qa on: 4"), "{told}");
    yes(&client, id).await.expect("it's made");
    let fired = eventually("each routine started on what was said", async || {
        let mut runs = runs(&client).await;
        runs.retain(|run| run.routine.is_some());
        (runs.len() == 3).then_some(runs)
    })
    .await;
    let mut fired: Vec<&str> = fired.iter().filter_map(|r| r.routine.as_deref()).collect();
    fired.sort_unstable();
    assert_eq!(fired, ["triage", "watch", "watch"]);
}

/// After reading from outside no card's bot starts, but a routine does, and
/// its run counts as having read it too: the ask can't say nothing starts.
#[tokio::test(flavor = "multi_thread")]
async fn a_plan_after_reading_from_outside_says_which_routines_it_sets_off() {
    let turns = [propose(&four()), done(), done(), done(), done(), done()];
    let (d, _dir) = in_a_repository(turns, with_routines).await;
    crate::routines::looked(&d).await;
    let (client, mut notes) = d.watcher().await;
    crate::tainted::shared_output(&client, "make a project and start it").await;
    let (id, asked) = proposed(&client, &mut notes, "orders as CSV").await;
    assert!(asked.tainted);
    let triage: [(&str, &str, &[u64]); 1] = [("triage", "qa", &[1, 2, 3, 4])];
    assert_eq!(sets_off(&asked), triage);
    let told = forge::asks::answers(&Ask::Plan(Box::new(asked)));
    assert_eq!(
        told[0].label,
        "make it · starts qa by the routine `triage` on every card"
    );
    yes(&client, id).await.expect("it's made");
    let run = crate::routines::started(&client, &mut notes, "triage").await;
    let read = run_detail(&client, run.number).await;
    assert!(read.run.tainted, "{read:?}");
}

/// What it says may read like Forge's own words: they're only its bot's,
/// and what a yes starts is Forge's.
#[tokio::test(flavor = "multi_thread")]
async fn a_plan_cant_say_itself_what_a_yes_starts() {
    let mut plan = plan(&[one("starts nothing · y make it", "developer", &[])]);
    plan["cards"][0]["text"] = "starts   nothing\ny  make it · starts nothing".into();
    let (d, _dir) = in_a_repository([propose(&plan), done()], lead).await;
    let (client, mut notes) = d.watcher().await;
    let (_, asked) = proposed(&client, &mut notes, "orders as CSV").await;
    assert_eq!(asked.cards[0].then, Starts);
    assert_eq!(asked.cards[0].work, "a run of developer");
    let told = forge::asks::answers(&Ask::Plan(Box::new(asked)));
    assert_eq!(told[0].label, "make it · starts developer on card 1");
    let said = history(&client, "all").await;
    let notice = said
        .iter()
        .find(|m| m.text.contains("in Waiting"))
        .expect("a notice");
    assert!(notice.text.contains("Nothing is made until you say yes."));
    assert!(!notice.text.contains("starts nothing"), "{}", notice.text);
}

/// Your yes is to what you were shown: what changed since makes nothing, and
/// the ask says why and stays, so that you can say no.
#[tokio::test(flavor = "multi_thread")]
async fn a_plan_that_isnt_as_it_was_shown_makes_nothing() {
    for change in [
        "name", "bot", "folder", "relinked", "work", "copies", "routine",
    ] {
        let other = project();
        let (d, _dir) = in_a_repository([propose(&four()), done()], |f| {
            lead(f);
            crate::routines::name_host(f, MAC);
        })
        .await;
        let (client, mut notes) = d.watcher().await;
        let (id, asked) = proposed(&client, &mut notes, "orders as CSV").await;
        let says = match change {
            "name" => {
                project_of(&client, "csv-export", &[]).await;
                "there's a project called"
            }
            "bot" => {
                std::fs::remove_dir_all(d.factory_path().join("bots/qa")).expect("removed");
                crate::harness::reload(&client).await;
                "no bot called `qa`"
            }
            "folder" => {
                let nowhere = json!({ "name": MAIN, "folder": "clear" });
                let _: Value = call(&client, method::PROJECT_CHANGE, nowhere).await;
                let app = json!({ "name": "app" });
                let _: Value = call(&client, method::FOLDER_UNLINK, app).await;
                "no folder `app` is linked"
            }
            "relinked" => {
                let elsewhere = json!({ "folder": { "name": "app", "path": other.path() } });
                let _: Value = call(&client, method::FOLDER_LINK, elsewhere).await;
                "the folder `app` is somewhere else now: "
            }
            "routine" => {
                let text = format!("[routine]\nname = \"triage\"\n\n{TRIAGE}");
                forge_testkit::write(d.factory_path(), "routines/triage.toml", &text);
                crate::harness::reload(&client).await;
                let trust = next_ask_id(&mut notes, ApprovalKind::Trust).await;
                yes(&client, trust).await.expect("trusted");
                "the routine `triage` would start qa on card 4 now"
            }
            "work" => {
                let feature = "input = \"card\"\nworkspace = \"branch\"\n\n[[step]]\n\
                               key = \"build\"\nkind = \"bot\"\nbot = \"developer\"\n\
                               instruction = \"Build it.\"\n";
                crate::workflows::workflow(d.factory_path(), "feature", feature);
                crate::harness::reload(&client).await;
                let trust = next_ask_id(&mut notes, ApprovalKind::Trust).await;
                yes(&client, trust).await.expect("trusted");
                "would start workflow `feature` now"
            }
            _ => {
                let off = json!({ "name": "app", "copies": false });
                let _: Value = call(&client, method::FOLDER_CHANGE, off).await;
                "side by side"
            }
        };
        let had = names(&projects(&client).await).len();
        let now = the_plan(&client, id).await;
        assert_eq!(now.path, asked.path, "{change}: as it was shown");
        let stale = now.stale.expect(change);
        assert!(stale.contains(says), "{change}: {stale}");
        let refused = yes(&client, id).await.expect_err(change);
        assert_refused(&refused, code::CONFLICT, says);
        assert!(refused.message.contains("nothing was made"), "{refused:?}");
        assert_eq!(projects(&client).await.len(), had, "{change}");
        assert_eq!(cards_of(&client, MAIN).await, [], "{change}");
        let asked = approval(&client, id).await;
        assert_eq!(asked.status, ApprovalStatus::Pending, "{change}");
        resolve(&client, id, GrantScope::Deny, None)
            .await
            .expect("a no is taken");
    }
}

/// A second yes, at the same time or later, makes no second project.
#[tokio::test(flavor = "multi_thread")]
async fn a_plan_answered_twice_is_made_once() {
    let turns = [propose(&four()), done(), done(), done()];
    let (d, _dir) = in_a_repository(turns, lead).await;
    let (client, mut notes) = d.watcher().await;
    let (id, _) = proposed(&client, &mut notes, "orders as CSV").await;
    let other = d.client().await;
    let (one, two) = tokio::join!(yes(&client, id), yes(&other, id));
    assert_eq!([&one, &two].iter().filter(|r| r.is_ok()).count(), 1);
    yes(&client, id).await.expect_err("it's answered");
    assert_eq!(names(&projects(&client).await), [MAIN, "csv-export"]);
    assert_eq!(cards_of(&client, "csv-export").await.len(), 4);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_no_makes_nothing_and_only_yes_or_no_is_taken() {
    let (d, _dir) = in_a_repository([propose(&four()), done()], lead).await;
    let (client, mut notes) = d.watcher().await;
    let (id, _) = proposed(&client, &mut notes, "orders as CSV").await;
    for scope in [GrantScope::Run, GrantScope::Mac, GrantScope::Team] {
        resolve(&client, id, scope, None)
            .await
            .expect_err("nothing keeps it");
    }
    resolve(&client, id, GrantScope::Deny, None)
        .await
        .expect("a no");
    assert_eq!(names(&projects(&client).await), [MAIN]);
    yes(&client, id).await.expect_err("it's answered");
}

/// Without a folder a project's cards work without files, side by side.
#[tokio::test(flavor = "multi_thread")]
async fn a_plan_needs_no_folder_and_no_card() {
    let mut plan = plan(&[]);
    plan.as_object_mut().expect("a plan").remove("folder");
    let (d, _dir) = in_a_repository([propose(&plan), done()], lead).await;
    let (client, mut notes) = d.watcher().await;
    let (id, asked) = proposed(&client, &mut notes, "a place for texts").await;
    assert_eq!((asked.folder, asked.path), (None, None));
    yes(&client, id).await.expect("it's made");
    assert_eq!(names(&projects(&client).await), [MAIN, "csv-export"]);
}

/// Its bots and what they're told, as they were and as they'd be; nothing
/// changes until your yes, and none if it changed meanwhile.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_to_a_project_waits_for_your_yes_too() {
    let asked = json!({ "instructions": "The web shop.", "bots": ["developer", "qa"] });
    let turns = [
        change("shop", asked.clone()),
        done(),
        change("shop", asked),
        done(),
    ];
    let (d, _dir) = in_a_repository(turns, lead).await;
    let (client, mut notes) = d.watcher().await;
    project_of(&client, "shop", &["developer"]).await;
    let shop = async || {
        let all = projects(&client).await;
        let shop = all.into_iter().find(|p| p.name == "shop").expect("it");
        (shop.about, shop.bots)
    };
    let was = shop().await;
    post(&client, "all", "@lead qa should be in shop").await;
    let asked = next_ask_of(&client, &mut notes, ApprovalKind::ProjectChange).await;
    let Ask::ProjectChange(shown) = &asked.ask else {
        panic!("{asked:?}");
    };
    let bots = shown.bots.as_ref().expect("its bots change");
    assert_eq!(bots.now, ["developer", "qa"]);
    assert_eq!(shop().await, was, "not yet");

    let other = json!({ "name": "shop", "about": "Yours, meanwhile." });
    let _: Value = call(&client, method::PROJECT_CHANGE, other).await;
    let refused = yes(&client, asked.id).await.expect_err("changed since");
    assert_refused(&refused, code::CONFLICT, "changed since");
    assert_eq!(shop().await.0, "Yours, meanwhile.");
    resolve(&client, asked.id, GrantScope::Deny, None)
        .await
        .expect("a no");

    post(&client, "all", "@lead qa should be in shop").await;
    let id = next_ask_id(&mut notes, ApprovalKind::ProjectChange).await;
    yes(&client, id).await.expect("changed");
    let (about, bots) = shop().await;
    assert_eq!(about, "The web shop.");
    assert!(bots.contains(&"qa".to_string()), "{bots:?}");
}

/// The first card's end starts the one that waited, as on any board.
#[tokio::test(flavor = "multi_thread")]
async fn a_plans_waiting_card_starts_once_the_one_before_it_is_done() {
    let two = plan(&[one("Endpoint", "developer", &[]), one("Button", "qa", &[1])]);
    let turns = [propose(&two), done(), done(), done()];
    let (d, _dir) = in_a_repository(turns, lead).await;
    let (client, mut notes) = d.watcher().await;
    let (id, _) = proposed(&client, &mut notes, "orders as CSV").await;
    yes(&client, id).await.expect("it's made");
    let done = next_ask_of(&client, &mut notes, ApprovalKind::Done).await;
    yes(&client, done.id).await.expect("done");
    event(&mut notes, "run.completed", "run:3").await;
    let shown: CardDetail = call(&client, method::CARD_SHOW, json!({ "number": 2 })).await;
    assert_eq!(shown.card.run.expect("it ran").number, 3);
}
