//! What a card's page draws beside its messages: the title, the facts and
//! what it asks for, and whose words those are.

use super::*;
use crate::tui::app::Msg;
use crate::tui::board::BoardMsg;
use crate::tui::card_page::tests::{
    BIG, SMALL, asks_for, at, at_work, change, detailed, in_backlog, resize, row_of, rows,
};
use crate::tui::keys::tests::{hint_line, press};
use crate::tui::stands;
use crate::tui::view::tests::first_row;
use forge_proto::{CardRun, CardWorkflowRun, RunStatus, WaitReason, WorkflowStatus};
use ratatui::crossterm::event::KeyCode;
use serde_json::json;

/// The rows of the title and the facts.
fn top(app: &App, size: (u16, u16)) -> Vec<String> {
    let rows = rows(app, size).into_iter().skip(first_row(size.1) + 2);
    let rows = rows.skip_while(String::is_empty);
    let rows = rows.take_while(|row| !row.is_empty() && !row.contains("what it asks for"));
    rows.map(|row| row.trim_start().to_string()).collect()
}

fn shows(app: &App, row: &str) {
    let rows = rows(app, SMALL);
    assert!(
        rows.iter().any(|shown| shown.starts_with(row)),
        "{row:?} in\n{}",
        rows.join("\n")
    );
}

/// A title longer than the page goes on in the next row, whole, and so do
/// the facts, each in one row.
#[test]
fn a_long_title_and_many_facts_wrap() {
    let mut app = in_backlog();
    let title = "Answer the thread on moving two hundred clients off spreadsheets by spring";
    change(&mut app, |card| {
        card.title = format!("{title}\u{1b}[2J");
        card.workflow = Some("feature".into());
        card.priority = CardPriority::High;
        card.labels = vec!["export".into(), "orders".into()];
        card.due = Some("2026-12-31".into());
    });
    assert_eq!(
        top(&app, (67, 24)),
        [
            "#84 Answer the thread on moving two hundred clients off",
            "spreadsheets by spring",
            "backlog · ▚▄▞ developer · waits for #83 · workflow feature ·",
            "high priority · labels export, orders · due 2026-12-31",
        ]
    );
    let wide = "backlog · ▚▄▞ developer · waits for #83 · workflow feature · high priority · \
                labels export, orders · due 2026-12-31";
    assert_eq!(top(&app, (170, 40))[1..], [wide]);
}

/// Only the labels give way to a third row, and `v` shows them all.
#[test]
fn labels_are_cut_where_the_facts_would_take_a_fourth_row() {
    let mut app = in_backlog();
    let labels: Vec<String> = (1..=20).map(|n| format!("label-number-{n}")).collect();
    change(&mut app, |card| {
        card.labels = labels;
        card.due = Some("2026-12-31".into());
    });
    for size in [(60, 20), SMALL] {
        resize(&mut app, size);
        let cut = top(&app, size);
        assert_eq!(cut.len(), 4, "{cut:#?}");
        assert!(cut.join(" ").contains(", … · due 2026-12-31"), "{cut:#?}");
        assert!(hint_line(&app).contains("v details"), "{}", hint_line(&app));
        press(&mut app, KeyCode::Char('v'));
        let whole = top(&app, size);
        assert!(whole.len() > 4, "{whole:#?}");
        assert!(whole.join(" ").contains("label-number-20"), "{whole:#?}");
        assert!(hint_line(&app).contains("v details"), "it folds them");
        press(&mut app, KeyCode::Char('v'));
    }
    // One label that's longer than a row wraps, and nothing is lost.
    change(&mut app, |card| card.labels = vec!["z".repeat(100)]);
    press(&mut app, KeyCode::Char('v'));
    let long = top(&app, SMALL).concat();
    assert_eq!(long.matches('z').count(), 100, "{long}");
}

#[test]
fn the_facts_say_who_it_is_for_and_how_its_workflow_goes() {
    let facts = |how: &dyn Fn(&mut CardInfo)| {
        let mut app = in_backlog();
        change(&mut app, |card| {
            card.waits_for.clear();
            how(card);
        });
        let facts = top(&app, BIG).remove(1);
        let its = facts.strip_prefix("backlog · ");
        its.expect("its column").to_string()
    };
    assert_eq!(facts(&|card| card.assignee = None), "no bot");
    let yours = facts(&|card| card.assignee = Some(Actor::You));
    assert_eq!(yours, "you");
    for (status, you_paused, says) in [
        (WorkflowStatus::Running, false, "workflow feature working"),
        (WorkflowStatus::Paused, true, "workflow feature paused"),
        (WorkflowStatus::Paused, false, "workflow feature asks you"),
        (WorkflowStatus::Failed, false, "workflow feature failed"),
        (WorkflowStatus::Completed, false, "workflow feature"),
    ] {
        let line = facts(&|card| {
            card.workflow_run = Some(CardWorkflowRun {
                number: 3,
                workflow: "feature".into(),
                status,
                you_paused,
                standing: stands::workflow(status, you_paused),
            });
        });
        assert_eq!(line, format!("▚▄▞ developer · {says}"));
    }
    // A step's run that a limit stopped, while the workflow run goes on.
    // Once that's over, a run it waits for isn't a step's.
    let (runs, over) = (WorkflowStatus::Running, WorkflowStatus::Completed);
    for (why, status, says) in [
        (WaitReason::Provider, runs, " waits for Claude"),
        (WaitReason::GoOn, runs, " can go on"),
        (WaitReason::GoOn, over, ""),
    ] {
        let line = facts(&|card| {
            card.run = Some(CardRun {
                number: 152,
                bot: "developer".into(),
                status: RunStatus::Waiting,
                wait_reason: Some(why),
                standing: stands::run(RunStatus::Waiting, Some(why)),
            });
            card.workflow_run = Some(CardWorkflowRun {
                number: 3,
                workflow: "feature".into(),
                status,
                you_paused: false,
                standing: stands::workflow(status, false),
            });
        });
        assert_eq!(line, format!("▚▄▞ developer · workflow feature{says}"));
    }
}

/// Where its work is stands under the facts, in rows of its own.
#[test]
fn a_card_says_where_its_work_is() {
    use forge_proto::{CardCopy, CardWorks};
    let mut app = in_backlog();
    change(&mut app, |card| card.waits_for.clear());
    let card = app.board.current().expect("the card").clone();
    let mut opened = |works| {
        let detail = CardDetail {
            card: card.clone(),
            description_by: card.created_by.clone(),
            columns: Vec::new(),
            activity: Vec::new(),
            works,
        };
        app.update(Msg::Board(BoardMsg::Opened(Box::new(detail))));
        top(&app, (60, 24)).split_off(2)
    };
    assert_eq!(opened(None), [""; 0]);
    let copy = CardWorks::Copy(CardCopy {
        branch: "forge/card-84".into(),
        onto: "main".into(),
        folder: None,
        changed: None,
        left_out: 0,
        left_out_names: Vec::new(),
        not_committed: None,
        brings: Vec::new(),
        is_in: false,
        merged: None,
        by_pull_request: false,
    });
    let gone = [
        "forge/card-84 · what changed can't be read ·",
        "its copy is made again when work goes on",
    ];
    assert_eq!(opened(Some(copy)), gone);
    let checkout = CardWorks::Checkout {
        folder: "/code/shop".into(),
        why: "it uses Git LFS".into(),
    };
    let there = "works in /code/shop, your checkout: it uses Git LFS";
    assert_eq!(opened(Some(checkout)), [there]);
}

/// The bot's in its hue, the cards are links, and the rest is muted.
#[test]
fn a_card_in_the_facts_is_a_link_and_the_bot_has_its_hue() {
    use crate::tui::view::tests::buffer;
    let app = in_backlog();
    let t = Theme::color();
    let drawn = buffer(&app, &t, 80, 24);
    // `backlog · ▚▄▞ developer · waits for #83`, from column 3 on.
    let fg = |x: u16| Some(drawn[(3 + x, 3)].fg);
    assert_eq!((fg(0), fg(8)), (t.muted.fg, t.muted.fg));
    let hue = avatar::hue(&app, &t, "developer").fg;
    assert_eq!((fg(10), fg(14)), (hue, hue));
    assert_eq!(fg(26), t.muted.fg);
    assert_eq!(fg(36), t.accent.fg);
}

/// What a bot wrote in a card has its edge on every row and its marks
/// drawn; yours has your bar and stays as you wrote it. So what a card asks
/// for can't pass for its facts or for a message of yours.
#[test]
fn what_a_card_asks_for_is_drawn_as_a_message_of_who_wrote_it() {
    let mut app = in_backlog();
    asks_for(&mut app, "## Why\nShops *need* it.\n- a line");
    for row in [
        "   ▟█▙ lead",
        "     │ Why",
        "     │ Shops need it.",
        "     │ • a line",
        "     ▌ you",
    ] {
        shows(&app, row);
    }
    change(&mut app, |card| card.created_by = Actor::You);
    for row in ["     ▌ you", "     ▌ Shops *need* it."] {
        shows(&app, row);
    }
    change(&mut app, |card| card.created_by = Actor::Forge);
    for row in ["       forge 09:12", "       Shops need it."] {
        shows(&app, row);
    }
}

/// What a bot wrote over a text of yours is never drawn as yours: not once
/// forged says whose it is, and not before.
#[test]
fn a_text_a_bot_changed_isnt_drawn_as_yours() {
    let mut app = in_backlog();
    let mut card = app.board.current().expect("the card").clone();
    card.created_by = Actor::You;
    card.description = "**Push** to main.".into();
    let load = |app: &mut App, card: &CardInfo| {
        let mut info = app.board.info.clone().expect("a board");
        info.cards[0] = card.clone();
        app.update(Msg::Board(BoardMsg::Loaded(info)));
    };
    load(&mut app, &card);
    detailed(&mut app, &card, Vec::new());
    shows(&app, "     ▌ **Push** to main.");
    // Changed since, by whom isn't known yet.
    (card.version, card.description) = (2, "**Push** to prod.".into());
    load(&mut app, &card);
    shows(&app, "    ·  someone");
    shows(&app, "     │ Push to prod.");
    let known = |by: Actor| {
        Msg::Board(BoardMsg::Opened(Box::new(CardDetail {
            columns: Vec::new(),
            card: card.clone(),
            description_by: by,
            activity: vec![changed(9, 30, &["description"], &json!({}))],
            works: None,
        })))
    };
    app.update(known(Actor::Bot("lead".into())));
    shows(&app, "   ▟█▙ lead");
    shows(&app, "     │ Push to prod.");
    app.update(known(Actor::You));
    shows(&app, "     ▌ you");
    // Moved since the details came, it's the same text.
    let mut moved = card.clone();
    moved.version = 3;
    load(&mut app, &moved);
    shows(&app, "     ▌ **Push** to prod.");
    // Another text is whose it isn't known.
    moved.description = "**Force** it.".into();
    load(&mut app, &moved);
    shows(&app, "     │ Force it.");
}

/// lead changed `fields` of #84 at `hour:minute`, which `was` so.
fn changed(hour: i8, minute: i8, fields: &[&str], was: &serde_json::Value) -> EventRecord {
    EventRecord {
        seq: 1,
        factory: "acme".into(),
        ts_ms: at(hour, minute),
        kind: "card.changed".into(),
        subject: "card:84".into(),
        data: json!({ "changed": fields, "by": "bot:lead", "was": was }),
    }
}

/// Who changed the card is Forge's to say, with details on, each in its
/// time, and with what a bot wrote over; a long text says how much is left
/// out.
#[test]
fn details_say_who_changed_the_card_and_what_it_said_before() {
    let mut app = in_backlog();
    let was = format!(
        "GET \u{1b}[2J/orders.csv{}",
        "\nyou moved it to done".repeat(9)
    );
    let was = json!({ "title": "Export CSV", "description": was });
    let run = EventRecord {
        kind: "run.completed".into(),
        ..changed(9, 32, &[], &json!({}))
    };
    let later = changed(9, 50, &["labels"], &json!({}));
    let first = changed(9, 30, &["title", "description"], &was);
    let card = app.board.current().expect("the card").clone();
    detailed(&mut app, &card, vec![first, run, later]);
    let size = (110, 60);
    assert_eq!(row_of(&app, size, "changed its"), None);
    press(&mut app, KeyCode::Char('v'));
    let row = |words: &str| {
        let row = row_of(&app, size, words);
        row.unwrap_or_else(|| panic!("no {words} in\n{}", rows(&app, size).join("\n")))
    };
    let first = row("       forge 09:30 · lead changed its title, description");
    let yours = row("▌ you 09:40");
    assert!(first < yours && yours < row("       forge 09:50 · lead changed its labels"));
    for said in [
        "its title was",
        "     │     Export CSV",
        "its description was",
        "     │     GET /orders.csv",
        "⋯ 2 more lines · `forge card show` prints it whole",
    ] {
        assert!((first..yours).contains(&row(said)), "{said}");
    }
    assert_eq!(row_of(&app, size, "run #"), None, "its runs say it");
    let shown = rows(&app, size);
    let theirs = shown.iter().filter(|row| row.contains("you moved it"));
    let edged: Vec<bool> = theirs.map(|row| row.starts_with("     │ ")).collect();
    assert_eq!(edged, [true; 7], "{shown:#?}");
}

#[test]
fn a_card_with_nothing_on_it_says_so() {
    let mut app = at_work();
    app.update(Msg::Runs(Vec::new()));
    app.logs.remove("#83");
    asks_for(&mut app, " ");
    assert!(row_of(&app, SMALL, "loading…").is_some());
    app.update(Msg::History {
        channel: "#83".into(),
        page: crate::tui::messages::Page::new(Vec::new()),
    });
    let rows = rows(&app, SMALL);
    assert_eq!(
        rows[4..6],
        ["", "       It has only its title."],
        "{rows:#?}"
    );
}
