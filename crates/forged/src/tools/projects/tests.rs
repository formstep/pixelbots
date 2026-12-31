use super::*;
use forge_store::projects::{self, NewProject};

fn secrets() -> Redactor {
    Redactor::new(["sk-hidden-value".to_string()])
}

fn args(value: Value) -> PlanArgs {
    serde_json::from_value(value).expect("a call's arguments")
}

fn a_plan() -> Value {
    json!({
        "name": "csv-export", "instructions": "Orders as CSV.", "bots": ["developer"],
        "cards": [{ "title": "Endpoint", "text": "GET /orders.csv", "bot": "developer" }]
    })
}

fn refused(change: impl FnOnce(&mut Value)) -> String {
    let mut asked = a_plan();
    change(&mut asked);
    plan(&args(asked), "lead", false, &secrets()).expect_err("refused")
}

/// Whatever the bot says, only Forge says what a card starts: a call can't
/// name it.
#[test]
fn a_plan_never_says_itself_what_it_starts() {
    plan(&args(a_plan()), "lead", false, &secrets()).expect("a plan");
    for field in ["then", "work", "starts"] {
        let mut asked = a_plan();
        asked["cards"][0][field] = json!("starts");
        serde_json::from_value::<PlanArgs>(asked).expect_err(field);
    }
    for field in ["columns", "tainted", "permissions", "sets_off"] {
        let mut asked = a_plan();
        asked[field] = json!(true);
        serde_json::from_value::<PlanArgs>(asked).expect_err(field);
    }
}

#[test]
fn a_plan_hides_nothing_and_holds_no_secret() {
    let zero_width = "a\u{200b}b";
    let refusals = [
        refused(|p| p["cards"][0]["text"] = json!(zero_width)),
        refused(|p| p["cards"][0]["title"] = json!(zero_width)),
        refused(|p| p["instructions"] = json!(zero_width)),
        refused(|p| p["cards"][0]["text"] = json!("use sk-hidden-value")),
        refused(|p| p["cards"][0]["title"] = json!("use sk-hidden-value")),
        refused(|p| p["instructions"] = json!("use sk-hidden-value")),
    ];
    for why in refusals {
        assert!(why.starts_with("Nothing was proposed: "), "{why}");
        assert!(!why.contains("sk-hidden-value"), "{why}");
    }
}

#[test]
fn a_plans_name_is_one_a_project_can_have() {
    for name in ["all", "CSV export", "", "#12", "../x"] {
        let why = refused(|p| p["name"] = json!(name));
        assert!(why.starts_with("Nothing was proposed: "), "{name}: {why}");
    }
    refused(|p| p["instructions"] = json!("  "));
    refused(|p| p["cards"][0]["text"] = json!("x".repeat(MAX_CARD_TEXT + 1)));
    refused(|p| p["bots"] = json!(["no such bot!"]));
    refused(|p| p["folder"] = json!("/Users/you/code"));
}

/// The factory's own project, and `shop`, whose bots are told `about`.
async fn shop(about: &'static str) -> Projects {
    let slug = |s| Slug::new(s).expect("a slug");
    let dir = tempfile::tempdir().expect("a folder");
    let store = forge_store::Store::open(&dir.path().join("forge.db")).expect("a store");
    let read = store.write(0, move |tx| {
        projects::settle(tx, &slug("acme"), None, &projects::Before::default())?;
        projects::all(tx.conn())
    });
    let (projects, _) = read.await.expect("the projects");
    projects.with(&NewProject {
        name: slug("shop"),
        about: about.into(),
        folder: None,
        columns: None,
        bots: vec![slug("developer")],
    })
}

#[tokio::test]
async fn a_change_has_only_what_it_changes_as_it_was_and_would_be() {
    let was = shop("The shop.").await;
    let changing = |value: Value| {
        let args: ChangeArgs = serde_json::from_value(value).expect("arguments");
        change(&args, &was, "lead", false, &secrets())
    };
    let asked =
        json!({ "project": "shop", "instructions": "The web shop.", "bots": ["developer"] });
    let change = changing(asked).expect("a change");
    let told = change.instructions.expect("what they're told");
    assert_eq!((&*told.was, &*told.now), ("The shop.", "The web shop."));
    assert_eq!(change.bots, None, "they stay");

    changing(json!({ "project": "shop" })).expect_err("nothing");
    let same = json!({ "project": "shop", "instructions": "The shop." });
    changing(same).expect_err("the same");
    changing(json!({ "project": "web", "instructions": "x" })).expect_err("no such one");
    for field in ["folder", "columns", "name", "archived"] {
        let asked = json!({ "project": "shop", field: "x" });
        serde_json::from_value::<ChangeArgs>(asked).expect_err(field);
    }
}

/// As it's written the run is read again: one that isn't your own request
/// now, or that read something from outside meanwhile, proposes no bot, by
/// itself or in a plan, and no new instructions. This is behind the gate,
/// which refuses the call first.
#[tokio::test]
async fn a_bot_is_put_in_waiting_only_for_your_request_as_it_is_now() {
    let docs = BotArgs {
        id: "docs".into(),
        name: "Docs".into(),
        job: "Writes the documentation".into(),
        instructions: "Step by step.".into(),
        like: "qa".into(),
    };
    let docs = super::super::bots::new(&docs, &secrets()).expect("a bot");
    let slug = |id: &str| Slug::new(id).expect("an id");
    let by = || "lead".to_string();
    let plan = |tainted| {
        Asking::Plan(PlanAsk {
            by: by(),
            project: slug("handbook"),
            instructions: "The handbook.".into(),
            new_bots: vec![docs.clone()],
            bots: vec![slug("docs")],
            folder: None,
            cards: Vec::new(),
            pace: Pace::SideBySide,
            sets_off: Vec::new(),
            tainted,
        })
    };
    let asks = [
        Asking::NewBot(NewBotAsk {
            by: by(),
            bot: docs.clone(),
        }),
        Asking::BotChange(BotChangeAsk {
            by: by(),
            bot: slug("qa"),
            file: "bots/qa/system.md".into(),
            instructions: Was {
                was: "Test.\n".into(),
                now: "Test it all.\n".into(),
            },
            again: false,
        }),
        plan(false),
        // As the gate would have worked it out after that.
        plan(true),
    ];
    let changes = [
        ("UPDATE runs SET tainted = 1 WHERE id = 'r'", TAINTED),
        (
            "UPDATE runs SET trigger_message = 's' WHERE id = 'r'",
            NOT_ASKED,
        ),
    ];
    for what in asks {
        for (change, told) in changes {
            let (_dir, store) = super::super::board::tests::store().await;
            let w = ToAsk {
                what: what.clone(),
                by: Proposer {
                    bot: by(),
                    run_id: "r".into(),
                    channel: "all".into(),
                    notice_id: "n".into(),
                },
            };
            let written = store.write(1, move |tx| {
                tx.conn().execute_batch(change)?;
                put(tx, &w)
            });
            let (written, _) = written.await.expect("told");
            assert_eq!(written, (told.to_string(), false), "{what:?}");
        }
    }
}

/// An ask shows so many lines of a change: one with more would be approved
/// in part unseen.
#[tokio::test]
async fn a_change_that_cant_be_shown_whole_isnt_proposed() {
    let was = shop("x").await;
    let long = "a\nb\n".repeat(200);
    let asked = |told: &str| {
        let args = json!({ "project": "shop", "instructions": told });
        let args: ChangeArgs = serde_json::from_value(args).expect("arguments");
        change(&args, &was, "lead", false, &secrets())
    };
    let why = asked(&long).expect_err("400 new lines");
    assert!(why.contains("more lines than"), "{why}");
    asked(&"a\nb\n".repeat(100)).expect("200 are shown");
}
