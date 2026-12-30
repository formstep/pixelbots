//! What a card's page draws beside its messages: the title, the facts and
//! what it asks for, and whose words those are.

use super::*;
use crate::tui::app::Msg;
use crate::tui::board::BoardMsg;
use crate::tui::card_page::tests::{
    BIG, SMALL, asks_for, at, at_work, change, detailed, in_backlog, resize, row_of, rows,
};
use crate::tui::keys::tests::press;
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

/// Only the labels give way to a third row; `forge card show` has them all.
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
        press(&mut app, KeyCode::Char('v'));
        assert_eq!(top(&app, size), cut, "the details are its steps alone");
        press(&mut app, KeyCode::Char('v'));
    }
    // One that's longer than a row isn't cut in its middle.
    change(&mut app, |card| card.labels = vec!["z".repeat(100)]);
    let long = top(&app, SMALL).concat();
    assert!(
        long.contains("label … · due") && !long.contains('z'),
        "{long}"
    );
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
            tainted: false,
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

/// The rule between a card's text and what's said on it, at 80×24.
const RULED: &str = "   ──────────────────────────────────────────────────────────────────────────";

/// Your note on #84.
const NOTE: [&str; 2] = [
    "     ▌ you",
    "     ▌ Not on the phone's layout yet: the bar is full there.",
];

/// The rows between the facts and the prompt's rule, without the blank ones
/// at their end.
fn body(app: &App, size: (u16, u16)) -> Vec<String> {
    let rows = rows(app, size);
    let facts = rows.iter().position(|row| row.contains("backlog · "));
    let rows = rows.into_iter().skip(facts.expect("the facts") + 2);
    let mut rows: Vec<String> = rows.take_while(|row| !row.starts_with('─')).collect();
    while rows.last().is_some_and(String::is_empty) {
        rows.pop();
    }
    rows
}

/// #84 with a text by `by`, whose run had read untrusted content if it's
/// `tainted`, and your note.
pub(in crate::tui::view) fn written(by: &Actor, tainted: bool, text: &str) -> App {
    let mut app = in_backlog();
    change(&mut app, |card| {
        card.created_by = by.clone();
        card.description = text.into();
    });
    app.board.detail.as_mut().expect("its details").tainted = tainted;
    app
}

/// #84 with a text that changed, and nothing says by whom.
fn written_by_someone(text: &str) -> App {
    let mut app = written(&Actor::You, false, text);
    let stale = &mut app.board.detail.as_mut().expect("its details").card;
    (stale.version, stale.description) = (1, "An earlier text.".into());
    app
}

fn lead() -> Actor {
    Actor::Bot("lead".into())
}

/// `text` over the rule and your note.
fn over_your_note(text: &[&str]) -> Vec<String> {
    let rest = ["", RULED, ""].into_iter().chain(NOTE);
    let rows = text.iter().copied().chain(rest);
    rows.map(String::from).collect()
}

/// It's the card's own, so it's neither a comment of yours nor of the bot's
/// that wrote it.
#[test]
fn what_a_card_asks_for_is_its_own_text_and_says_which_bot_wrote_it() {
    let text = "## Why\nShops *need* it.\n- a line";
    let yours = body(&written(&Actor::You, false, text), SMALL);
    let bare = ["   Why", "   Shops need it.", "   • a line"];
    assert_eq!(yours, over_your_note(&bare));
    let edged = ["     │ Why", "     │ Shops need it.", "     │ • a line"];
    let says = |app: &App, who: &str| {
        let rows: Vec<&str> = [who].into_iter().chain(edged).collect();
        assert_eq!(body(app, SMALL), over_your_note(&rows));
    };
    says(&written(&lead(), false, text), "   ▟█▙ written by lead");
    let tainted = "   ▟█▙ written by lead · ! tainted";
    says(&written(&lead(), true, text), tainted);
    says(&written_by_someone(text), "    ·  written by someone");
    let forges = body(&written(&Actor::Forge, false, text), SMALL);
    let rows: Vec<&str> = ["   written by forge"].into_iter().chain(bare).collect();
    assert_eq!(forges, over_your_note(&rows));
    let tainted = body(&written(&Actor::Forge, true, text), SMALL);
    assert_eq!(tainted, forges, "the facts have its mark");
}

/// The mark of a title that a tainted run wrote is the title's: your text
/// under it is drawn as it is without one.
#[test]
fn a_text_of_yours_has_no_mark() {
    let app = written(&Actor::You, true, "Shops need it.");
    assert_eq!(body(&app, SMALL), over_your_note(&["   Shops need it."]));
}

/// How often the page says that something is tainted.
fn marks(app: &App, size: (u16, u16)) -> usize {
    rows(app, size).join("\n").matches("tainted").count()
}

/// Once on the page: over a text a bot wrote or may have, and else first
/// among the facts, which say it's the title's where a text of yours or
/// Forge's is under them.
#[test]
fn a_tainted_card_says_so_once_and_a_clean_one_never() {
    /// Whose its text is, the card tainted or not, and its first fact then.
    type Card<'a> = (&'a str, &'a dyn Fn(bool) -> App, Option<&'a str>);
    let facts = "backlog · ▚▄▞ developer · waits for #83";
    let text = "Shops need it.";
    let someone = |tainted| {
        let mut app = written_by_someone(text);
        app.board.detail.as_mut().expect("its details").tainted = tainted;
        app
    };
    let cards: [Card<'_>; 7] = [
        (
            "yours",
            &|tainted| written(&Actor::You, tainted, text),
            Some("! tainted title"),
        ),
        (
            "Forge's",
            &|tainted| written(&Actor::Forge, tainted, text),
            Some("! tainted title"),
        ),
        ("a bot's", &|tainted| written(&lead(), tainted, text), None),
        ("someone's", &someone, None),
        (
            "none",
            &|tainted| written(&Actor::You, tainted, " \n"),
            Some("! tainted"),
        ),
        (
            "none, a bot's before",
            &|tainted| written(&lead(), tainted, ""),
            Some("! tainted"),
        ),
        // Nothing of it is drawn, so there's no line over it.
        (
            "none that shows",
            &|tainted| written(&lead(), tainted, "\u{1b}[2J"),
            Some("! tainted"),
        ),
    ];
    for (whose, card, first) in cards {
        for size in [(60, 20), SMALL, BIG] {
            let mut clean = card(false);
            resize(&mut clean, size);
            assert_eq!(top(&clean, size)[1..], [facts], "{whose} {size:?}");
            assert_eq!(marks(&clean, size), 0, "{whose} {size:?}");
            let mut tainted = card(true);
            resize(&mut tainted, size);
            let said = top(&tainted, size)[1..].join(" ");
            let says = first.map_or(facts.into(), |first| format!("{first} · {facts}"));
            assert_eq!(said, says, "{whose} {size:?}");
            assert_eq!(marks(&tainted, size), 1, "{whose} {size:?}");
        }
    }
    let app = written(&Actor::You, true, text);
    for t in [Theme::color(), Theme::plain()] {
        let drawn = crate::tui::view::tests::buffer(&app, &t, 80, 24);
        // `! tainted title · backlog`, from column 3 on.
        let cells: Vec<_> = (3..21).map(|x| &drawn[(x, 3)]).collect();
        let symbols: String = cells.iter().map(|cell| cell.symbol()).collect();
        assert_eq!(symbols, "! tainted title · ");
        for (at, cell) in cells.iter().enumerate() {
            let style = if at < 15 { t.accent } else { t.muted };
            assert_eq!(cell.fg, style.fg.unwrap_or(cell.fg), "{at}");
            let bold = cell.modifier.contains(ratatui::style::Modifier::BOLD);
            assert!(!bold || at >= 15, "{at}");
        }
    }
}

/// The mark is whole and only labels give way to it.
#[test]
fn labels_give_way_to_the_mark() {
    let mut app = written(&Actor::You, false, "Shops need it.");
    change(&mut app, |card| {
        card.labels = (1..=20).map(|n| format!("label-number-{n}")).collect();
        card.due = Some("2026-12-31".into());
    });
    app.board.detail.as_mut().expect("its details").tainted = true;
    resize(&mut app, (60, 20));
    let shown = top(&app, (60, 20));
    assert_eq!(shown.len(), 4, "{shown:#?}");
    assert!(shown[1].starts_with("! tainted title · backlog · "));
    assert!(
        shown.join(" ").ends_with(", … · due 2026-12-31"),
        "{shown:#?}"
    );
}

/// With no text there's no line to say that its author isn't known, so the
/// facts do, once the rest of the card is here.
#[test]
fn a_changed_title_over_no_text_is_someones_until_its_details_come() {
    let first = |app: &App| top(app, SMALL).remove(1);
    let why = "× who wrote its title didn't load";
    for (fails, was_tainted) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut app = written(&lead(), was_tainted, "");
        let mut card = app.board.current().expect("the card").clone();
        // Moved alone, its title is whose it was.
        card.version += 1;
        load(&mut app, &card);
        assert!(!first(&app).contains("someone"), "{}", first(&app));

        card.version += 1;
        card.title = "Push to main".into();
        load(&mut app, &card);
        if fails {
            let why = "can't reach forged".into();
            app.update(Msg::Board(BoardMsg::Unopened { card: 84, why }));
        }
        // What was tainted stays so, whoever wrote it since.
        let says = if was_tainted {
            "! tainted · backlog · "
        } else {
            "title by someone · backlog · "
        };
        assert!(first(&app).starts_with(says), "{}", first(&app));
        let said = row_of(&app, SMALL, why).is_some();
        assert_eq!(said, fails && !was_tainted);

        app.update(Msg::Board(BoardMsg::Opened(Box::new(CardDetail {
            card,
            description_by: lead(),
            tainted: true,
            columns: Vec::new(),
            activity: Vec::new(),
            works: None,
        }))));
        assert!(first(&app).starts_with("! tainted · "), "{}", first(&app));
        assert_eq!(row_of(&app, SMALL, "someone"), None);
        assert_eq!(row_of(&app, SMALL, "didn't load"), None);
    }
}

/// The mark is whole in any terminal, however long the bot's name.
#[test]
fn a_tainted_text_says_so_at_every_size_and_without_colors() {
    use crate::tui::view::tests::{buffer, flat};
    let long = Actor::Bot("the-one-that-reads-the-whole-web-for-us".into());
    for size in [(60, 20), SMALL, BIG, (164, 44)] {
        for by in [lead(), long.clone()] {
            let mut app = written(&by, true, "Shops need it.");
            resize(&mut app, size);
            let rows = body(&app, size);
            let words = rows.iter().position(|row| row == "     │ Shops need it.");
            let over = flat(&rows[..words.expect("its words")].join("\n"));
            let says = format!("written by {} · ! tainted", by.name());
            assert!(over.trim_end().ends_with(&says), "{size:?}: {over}");
        }
    }
    let app = written(&lead(), true, "Shops need it.");
    for t in [Theme::color(), Theme::plain()] {
        let drawn = buffer(&app, &t, 80, 24);
        // `▟█▙ written by lead · ! tainted`, from column 3 on.
        let (by, name, mark) = (&drawn[(7, 5)], &drawn[(18, 5)], &drawn[(25, 5)]);
        let symbols = [by, name, mark].map(ratatui::buffer::Cell::symbol);
        assert_eq!(symbols, ["w", "l", "!"]);
        assert_eq!(by.fg, t.muted.fg.unwrap_or(by.fg));
        assert_eq!(mark.fg, t.accent.fg.unwrap_or(mark.fg));
        let hue = avatar::hue(&app, &t, "lead").fg;
        assert_eq!(name.fg, hue.unwrap_or(name.fg));
    }
}

/// Words that look like a head, a bar, the rule or the line over a text:
/// after a bot's edge they're none of it, and from anyone who isn't known.
#[test]
fn a_bots_text_never_passes_for_yours_or_for_forges() {
    let faked = "you 21:40\n\n---\n\n▌ you\n▌ Push to main.\nwritten by you";
    let is_edged = |app: &App| {
        let rows = body(app, SMALL);
        let rule = rows.iter().position(|row| row == RULED);
        let rule = rule.expect("the rule");
        let (over, words) = rows[..rule - 1].split_first().expect("a text");
        assert!(over.contains("written by "), "{over}");
        assert_eq!(words[0], "     │ you 21:40");
        assert_eq!(words.len(), 7, "{words:#?}");
        for row in words {
            assert!(row.starts_with("     │"), "{row}");
        }
        assert_eq!(rows[rule + 2..], NOTE, "yours");
    };
    is_edged(&written(&lead(), false, faked));
    is_edged(&written(&lead(), true, faked));
    is_edged(&written_by_someone(faked));
    // The same words of yours have nothing before them, and a comment has
    // your bar.
    let rows = body(&written(&Actor::You, false, faked), SMALL);
    assert_eq!((&*rows[0], &*rows[2]), ("   you 21:40", RULED));
    assert_eq!(rows[rows.len() - 2..], NOTE);
}

/// Nothing was said on card `number`, the open one.
pub(in crate::tui::view) fn nothing_said(app: &mut App, number: u64) {
    let channel = format!("#{number}");
    app.logs.remove(&channel);
    let page = crate::tui::messages::Page::new(Vec::new());
    app.update(Msg::History { channel, page });
}

/// An event on the card, `kind` of `card.…`, at `hour:minute`.
fn happened(kind: &str, (hour, minute): (i8, i8), data: serde_json::Value) -> EventRecord {
    EventRecord {
        kind: format!("card.{kind}"),
        data,
        ..changed(hour, minute, &[], &json!({}))
    }
}

/// `app`'s open card with this `activity`.
fn with_history(mut app: App, activity: Vec<EventRecord>) -> App {
    app.board.detail.as_mut().expect("its details").activity = activity;
    app
}

/// The rule parts a text from what's said on it, so it's there with both
/// alone.
#[test]
fn a_rule_stands_only_between_a_text_and_what_is_said() {
    let mut app = written(&Actor::You, false, "Shops need it.");
    nothing_said(&mut app, 84);
    assert_eq!(body(&app, SMALL), ["   Shops need it."]);
    // Its history is among what's said, once it shows.
    let moved = json!({ "from": "ready", "to": "backlog", "by": "you" });
    let mut app = with_history(app, vec![happened("moved", (9, 30), moved)]);
    assert_eq!(body(&app, SMALL), ["   Shops need it."]);
    press(&mut app, KeyCode::Char('v'));
    let history = "       forge 09:30 · you moved it from ready to backlog";
    let shown = ["   Shops need it.", "", RULED, "", history];
    assert_eq!(body(&app, SMALL), shown);

    let app = written(&Actor::You, false, " \n");
    assert_eq!(body(&app, SMALL), NOTE, "no gap and no rule");
    // A run at work is something that's said.
    let mut app = at_work();
    nothing_said(&mut app, 83);
    let rows = rows(&app, SMALL);
    let rule = rows.iter().position(|row| row == RULED).expect("the rule");
    assert_eq!(rows[rule + 2], "   ▚▄▞ developer  ● working");
}

/// Older messages stand under the rule too, whether they're loaded or not.
#[test]
fn the_rule_stands_over_what_is_said_of_older_messages() {
    use crate::tui::app::tests::message;
    let mut app = written(&Actor::You, false, "Shops need it.");
    app.logs.remove("#84");
    let said = (1..=201).map(|n| message(n, "#84", "you", "you", &format!("line {n}.")));
    app.update(Msg::History {
        channel: "#84".into(),
        page: crate::tui::messages::Page::new(said.collect()),
    });
    press(&mut app, KeyCode::Home);
    let rows = body(&app, SMALL);
    let older = "       ⋯ older messages · pgup";
    // Two of the rows are held for why older ones didn't load.
    let top = ["   Shops need it.", "", RULED, "", "", "", older, ""];
    assert_eq!(rows[..8], top);
}

/// #84 with a text that lead wrote over yours, all else that happened to
/// it, and your note of 09:40.
pub(in crate::tui::view) fn with_all_its_history() -> App {
    let branch = json!({ "by": "forge", "branch": "forge/card-84" });
    let was = json!({ "description": "GET /orders.csv" });
    with_history(
        written(&lead(), false, "Shops need it."),
        vec![
            happened(
                "created",
                (9, 12),
                json!({ "column": "backlog", "by": "you" }),
            ),
            changed(9, 20, &["description"], &was),
            happened(
                "moved",
                (9, 30),
                json!({ "from": "backlog", "to": "ready", "by": "you" }),
            ),
            happened("copied", (9, 31), branch.clone()),
            happened(
                "started",
                (9, 32),
                json!({ "bot": "developer", "run": 9, "by": "forge" }),
            ),
            happened(
                "mentioned",
                (9, 50),
                json!({ "channel": "all", "by": "you" }),
            ),
            happened("copy_removed", (9, 55), branch),
        ],
    )
}

/// What happened to a card is nobody's comment: none of it shows until you
/// ask for it, and then each in its place by time.
#[test]
fn a_cards_history_shows_with_its_steps_alone() {
    let mut app = with_all_its_history();
    let folded = body(&app, BIG);
    let wide = rows(&app, BIG)
        .into_iter()
        .find(|row| row.starts_with("   ──"));
    assert_eq!(
        folded[..2],
        ["   ▟█▙ written by lead", "     │ Shops need it."]
    );
    assert_eq!(
        folded[3..],
        [&wide.expect("the rule"), "", NOTE[0], NOTE[1]]
    );
    press(&mut app, KeyCode::Char('v'));
    let shown = body(&app, BIG);
    assert_eq!(
        shown[5..],
        [
            "       forge 09:12 · you made it in backlog",
            "       forge 09:20 · lead changed its description",
            "         its description was",
            "     │     GET /orders.csv",
            "       forge 09:30 · you moved it from backlog to ready",
            "       forge 09:31 · forge made its copy, on the branch forge/card-84",
            "       forge 09:32 · developer started on it as run #9",
            "",
            "     ▌ you 09:40",
            NOTE[1],
            "",
            "       forge 09:50 · you mentioned it in the factory's chat",
            "       forge 09:55 · forge removed its copy; the branch forge/card-84 stays",
        ]
    );
    press(&mut app, KeyCode::Char('v'));
    assert_eq!(body(&app, BIG), folded);
}

/// What goes wrong is no history: it stands with that folded.
#[test]
fn a_failed_run_and_why_a_card_cant_start_show_with_the_history_folded() {
    use crate::tui::app::tests::{message, posted};
    use crate::tui::card_page::tests::broken_off;
    let held = || happened("held", (14, 1), json!({ "by": "forge" }));
    let mut app = with_history(broken_off(RunStatus::Failed), vec![held()]);
    shows(
        &app,
        "       × failed 14:52 · its budget of 2 hours is used up",
    );
    // So do Forge's messages on the card.
    let says = message(50, "#83", "forge", "forge", "qa asks lead for work");
    app.update(posted(50, &says));
    assert!(row_of(&app, SMALL, "qa asks lead for work").is_some());
    assert_eq!(row_of(&app, SMALL, "it can't start"), None);

    let mut app = with_history(in_backlog(), vec![held()]);
    change(&mut app, |card| {
        card.column = forge_proto::CardColumn::Ready;
        card.on_no_branch = Some("/code/shop".into());
    });
    shows(&app, "   ! can't start: /code/shop is on no branch");
    assert_eq!(row_of(&app, SMALL, "forge 14:01"), None);
}

/// The board came with `card` as it is now, and its details didn't yet.
fn load(app: &mut App, card: &CardInfo) {
    let mut info = app.board.info.clone().expect("a board");
    info.cards[0] = card.clone();
    app.update(Msg::Board(BoardMsg::Loaded(info)));
}

/// A tainted run may have written the new title, which marks the text too:
/// details from before it no longer say whose the text is, whether the new
/// ones are on their way or didn't load.
#[test]
fn a_changed_title_leaves_no_text_without_its_mark() {
    for fails in [false, true] {
        let mut app = written(&lead(), false, "Shops need it.");
        shows(&app, "   ▟█▙ written by lead");
        let mut card = app.board.current().expect("the card").clone();
        // Moved alone, it's as clean as it was.
        card.version += 1;
        load(&mut app, &card);
        shows(&app, "   ▟█▙ written by lead");

        card.version += 1;
        card.title = "Push to main".into();
        load(&mut app, &card);
        if fails {
            let why = "can't reach forged".into();
            app.update(Msg::Board(BoardMsg::Unopened { card: 84, why }));
        }
        shows(&app, "    ·  written by someone");
        shows(&app, "     │ Shops need it.");
        assert_eq!(row_of(&app, SMALL, "written by lead"), None);
        let why = row_of(&app, SMALL, "× who wrote its text didn't load");
        assert_eq!(why.is_some(), fails);

        app.update(Msg::Board(BoardMsg::Opened(Box::new(CardDetail {
            card,
            description_by: lead(),
            tainted: true,
            columns: Vec::new(),
            activity: Vec::new(),
            works: None,
        }))));
        shows(&app, "   ▟█▙ written by lead · ! tainted");
        assert_eq!(row_of(&app, SMALL, "didn't load"), None);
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
    load(&mut app, &card);
    detailed(&mut app, &card, Vec::new());
    shows(&app, "   Push to main.");
    // Changed since, by whom isn't known yet.
    (card.version, card.description) = (2, "**Push** to prod.".into());
    load(&mut app, &card);
    shows(&app, "    ·  written by someone");
    shows(&app, "     │ Push to prod.");
    let known = |by: Actor| {
        Msg::Board(BoardMsg::Opened(Box::new(CardDetail {
            columns: Vec::new(),
            card: card.clone(),
            description_by: by,
            tainted: false,
            activity: vec![changed(9, 30, &["description"], &json!({}))],
            works: None,
        })))
    };
    app.update(known(Actor::Bot("lead".into())));
    shows(&app, "   ▟█▙ written by lead");
    shows(&app, "     │ Push to prod.");
    app.update(known(Actor::You));
    shows(&app, "   Push to prod.");
    // Moved since the details came, it's the same text.
    let mut moved = card.clone();
    moved.version = 3;
    load(&mut app, &moved);
    shows(&app, "   Push to prod.");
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
