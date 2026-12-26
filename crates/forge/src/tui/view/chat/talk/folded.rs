//! A run that has ended as its last message and one line (spec §17.4): what
//! the line counts, when the run stands whole all the same, and where the
//! line stays as it's clicked.

use super::tests::{drawn, says};
use crate::tui::activity::tests::{call, called, event};
use crate::tui::app::tests::{message, posted};
use crate::tui::app::{App, Focus, Msg, Screen};
use crate::tui::keys::tests::{press, run};
use crate::tui::messages::Place;
use crate::tui::mouse::tests::click_on;
use crate::tui::roll_call::tests::reads;
use crate::tui::view::tests::{in_shop, screen};
use forge_proto::{RunStatus, RunSummary, StepStatus};
use ratatui::crossterm::event::KeyCode;

/// developer's run #1 in the lead's chat, which is `status` now: three
/// messages, one of yours before the last, and a step or two after each.
fn worked(status: RunStatus) -> App {
    let mut app = in_shop();
    app.update(Msg::Resized {
        width: 120,
        height: 32,
    });
    app.update(Msg::Runs(vec![run(1, "shop", status)]));
    says(&mut app, 10, "r1", 10, "I'll look.");
    says(&mut app, 20, "r1", 20, "It's the clock.");
    app.update(posted(30, &message(30, "shop", "you", "you", "And qa?")));
    says(&mut app, 40, "r1", 40, "Fixed.");
    let mut failed = call("r1", "run_command", "cargo test");
    failed.status = StepStatus::Failed;
    app.update(Msg::Activity(vec![
        called(1, 5, "r1", "read_file", "src/lib.rs"),
        event(2, 25, &failed),
        called(3, 45, "r1", "edit_file", "src/lib.rs"),
    ]));
    app
}

const FOLDED: [&str; 7] = [
    "   ▌ you 01:00",
    "   ▌ And qa?",
    "",
    "   ✢ developer 01:00",
    "   │ Fixed.",
    "     · 2 earlier messages · 1 edit · 1 command · 1 read · 1 failed",
    "",
];

fn rows(app: &App) -> Vec<String> {
    let mut rows = drawn(app);
    rows.push(String::new());
    rows
}

fn row_of(app: &App, words: &str) -> usize {
    let text = screen(app, 120, 32);
    let row = text.lines().position(|row| row.contains(words));
    row.unwrap_or_else(|| panic!("no {words}:\n{text}"))
}

#[test]
fn a_run_that_has_ended_is_its_last_message_and_a_line_that_counts_the_rest() {
    assert_eq!(rows(&worked(RunStatus::Completed)), FOLDED);

    // Its number counts the messages that aren't loaded.
    let mut app = in_shop();
    app.update(Msg::Runs(vec![run(1, "shop", RunStatus::Completed)]));
    let mut last = message(9, "shop", "developer", "bot", "Done.");
    (last.run_id, last.reply) = (Some("r1".into()), Some(6));
    app.update(posted(9, &last));
    let counted = drawn(&app);
    assert_eq!(counted.last().unwrap(), "     · 6 earlier messages");
}

/// forged lists no run from long ago: it has ended for all that.
#[test]
fn a_run_that_isnt_listed_anymore_has_ended() {
    let mut app = in_shop();
    app.update(Msg::Runs(vec![run(7, "ops", RunStatus::Running)]));
    for (seq, number) in [(1, 0), (2, 1)] {
        let mut said = message(
            seq,
            "shop",
            "developer",
            "bot",
            &format!("Message {number}."),
        );
        (said.run_id, said.reply) = (Some("r1".into()), Some(number));
        app.update(posted(seq, &said));
    }
    assert_eq!(
        drawn(&app),
        [
            "   ✢ developer 01:00",
            "   │ Message 1.",
            "     · 1 earlier message"
        ]
    );
}

/// What you're reading doesn't go as its run ends. Once you've left, the
/// run is its last message.
#[test]
fn a_run_that_ends_as_you_look_stands_as_it_stood_until_you_leave() {
    let leave: [fn(&mut App); 2] = [
        |app| {
            app.open("@qa");
            app.open("shop");
        },
        |app| {
            app.show(Screen::Knowledge, Focus::Within);
            app.show(Screen::Chat, Focus::Typing);
        },
    ];
    for leave in leave {
        let mut app = worked(RunStatus::Waiting);
        let before = rows(&app);
        assert!(before.contains(&"   │ I'll look.".into()), "{before:#?}");
        app.update(Msg::Runs(vec![run(1, "shop", RunStatus::Completed)]));
        assert_eq!(rows(&app), before);
        // Listed again, it has still ended as you looked.
        app.update(Msg::Runs(vec![run(1, "shop", RunStatus::Completed)]));
        assert_eq!(rows(&app), before);
        leave(&mut app);
        assert_eq!(rows(&app), FOLDED);
    }
}

/// The lines of a run that ended as you looked fold into one, which takes
/// the row you clicked.
#[test]
fn a_followed_run_opens_its_steps_then_folds_then_opens_whole() {
    let mut app = worked(RunStatus::Waiting);
    app.update(Msg::Runs(vec![run(1, "shop", RunStatus::Completed)]));
    let first = "· 1 command · 1 read · 1 failed";
    let at = row_of(&app, first);
    click_on(&mut app, first);
    assert_eq!(row_of(&app, first), at);
    assert_eq!(row_of(&app, "run      cargo test · failed"), at - 1);
    assert!(
        row_of(&app, "It's the clock.") < at - 1,
        "under its message"
    );
    assert!(row_of(&app, "edit     src/lib.rs") > at, "all its steps");

    click_on(&mut app, first);
    let one = "· 2 earlier messages";
    assert_eq!(row_of(&app, one), at, "the one that's left");
    assert!(!screen(&app, 120, 32).contains("I'll look."));

    click_on(&mut app, one);
    assert_eq!(row_of(&app, one), at);
    assert!(screen(&app, 120, 32).contains("edit     src/lib.rs"));
    app.scroll_chat(-20);
    assert!(screen(&app, 120, 32).contains("I'll look."), "all of it");
}

/// In a chat with rows to spare there's nothing under the line to hold it,
/// and it stays all the same, until the wheel or another size of terminal.
#[test]
fn an_opened_runs_line_stays_where_the_chat_has_rows_to_spare() {
    let mut app = worked(RunStatus::Completed);
    let line = "· 2 earlier messages";
    let at = row_of(&app, line);
    click_on(&mut app, line);
    assert_eq!(row_of(&app, line), at);
    assert_ne!(app.place, Place::Newest);
    let mut wheeled = worked(RunStatus::Completed);
    click_on(&mut wheeled, line);
    wheeled.scroll_chat(-1);
    app.update(Msg::Resized {
        width: 120,
        height: 33,
    });
    for app in [app, wheeled] {
        assert_eq!(app.place, Place::Newest);
        assert!(screen(&app, 120, 32).contains("I'll look."));
    }
}

/// The message you were at is folded away as you leave the screen: the chat
/// stays where it stood.
#[test]
fn a_place_at_a_folded_message_holds() {
    let mut app = worked(RunStatus::Waiting);
    for seq in 50..90 {
        let yours = message(seq, "shop", "you", "you", &format!("line {seq}"));
        app.update(posted(seq, &yours));
    }
    let clock = app.logs["shop"].spot_of("m20").expect("the message");
    app.place = crate::tui::view::place_of(&app, &clock);
    app.update(Msg::Runs(vec![run(1, "shop", RunStatus::Completed)]));
    app.show(Screen::Knowledge, Focus::Within);
    app.show(Screen::Chat, Focus::Typing);
    let text = screen(&app, 120, 32);
    assert!(!text.contains("It's the clock."), "{text}");
    assert!(
        text.contains("And qa?") && text.contains("Fixed."),
        "{text}"
    );
}

fn failed(number: u64, why: &str) -> RunSummary {
    RunSummary {
        error: Some(why.into()),
        ..run(number, "shop", RunStatus::Failed)
    }
}

/// How a run broke off is said once, right under it; Forge's notice of it
/// goes.
#[test]
fn how_a_run_broke_off_or_was_stopped_stands_under_it() {
    let mut app = worked(RunStatus::Completed);
    app.update(Msg::Runs(vec![failed(1, "its budget\u{1b}[2J is used up")]));
    let mut notice = message(50, "shop", "forge", "forge", "run #1 failed: its budget");
    notice.run_id = Some("r1".into());
    app.update(posted(50, &notice));
    let line = "     · 2 earlier messages · 1 edit · 1 command · 1 read · 1 failed";
    let ends = |app: &App| drawn(app).into_iter().rev().take(2).collect::<Vec<_>>();
    assert_eq!(
        ends(&app),
        ["     × failed 01:00 · its budget is used up", line]
    );
    app.switch_details();
    let last = ends(&app);
    assert_eq!(
        last[0], "     × failed 01:00 · its budget is used up",
        "with details too"
    );
    app.switch_details();

    let why = "the page it reads doesn't answer ".repeat(6);
    app.update(Msg::Runs(vec![failed(1, why.trim())]));
    let rows = drawn(&app);
    let at = rows.iter().position(|row| row.contains("× failed"));
    let after = &rows[at.expect("how it ended") + 1];
    assert!(after.starts_with("       "), "set in: {after:?}");

    app.update(Msg::Runs(vec![run(1, "shop", RunStatus::Cancelled)]));
    assert_eq!(ends(&app), ["     ■ stopped 01:00", line]);
}

/// A run that ended before it wrote anything has a head and how it ended, in
/// its time; one that only read for your `@all` hasn't.
#[test]
fn a_run_that_ended_without_a_word_says_so_where_it_began() {
    let mut app = in_shop();
    app.update(posted(10, &message(10, "shop", "you", "you", "Fix it.")));
    app.update(posted(30, &message(30, "shop", "you", "you", "Well?")));
    let began = |run: RunSummary| RunSummary {
        created_at_ms: 10,
        ..run
    };
    app.update(Msg::Runs(vec![
        began(reads(3, "qa", "shop", RunStatus::Failed)),
        began(run(2, "shop", RunStatus::Cancelled)),
        began(failed(1, "Claude Code didn't start")),
        began(run(4, "ops", RunStatus::Cancelled)),
    ]));
    let read = called(1, 12, "r2", "read_file", "src/lib.rs");
    app.update(Msg::Activity(vec![read]));
    let mut notice = message(40, "shop", "forge", "forge", "run #1 failed: Claude Code");
    notice.run_id = Some("r1".into());
    app.update(posted(40, &notice));
    assert_eq!(
        drawn(&app),
        [
            "   ▌ you 01:00",
            "   ▌ Fix it.",
            "",
            "   ✢ developer 01:00",
            "     × failed 01:00 · Claude Code didn't start",
            "",
            "   ✢ developer 01:00",
            "     · 1 read",
            "     ■ stopped 01:00",
            "",
            "   ▌ you 01:00",
            "   ▌ Well?",
        ]
    );
}

/// What a run of another place wrote here is a message by itself: it's no
/// part of what a run did here, and says nothing of its own steps.
#[test]
fn a_message_from_a_run_elsewhere_stands_by_itself() {
    let mut app = worked(RunStatus::Completed);
    app.update(Msg::Runs(vec![
        run(2, "#61", RunStatus::Running),
        run(1, "shop", RunStatus::Completed),
    ]));
    says(&mut app, 50, "r2", 50, "See #61.");
    says(&mut app, 60, "r2", 60, "And #62.");
    let read = called(9, 55, "r2", "read_file", "src/lib.rs");
    app.update(Msg::Activity(vec![read]));
    let rows = drawn(&app);
    assert_eq!(
        rows[rows.len() - 6..],
        [
            "",
            "   ✢ developer 01:00",
            "   │ See #61.",
            "",
            "   ✢ developer 01:00",
            "   │ And #62."
        ]
    );
    assert_eq!(rows[..6], FOLDED[..6]);
}

/// Older messages that load leave a folded run's rows alone.
#[test]
fn older_messages_of_a_folded_run_move_nothing() {
    let mut app = worked(RunStatus::Completed);
    press(&mut app, KeyCode::PageUp);
    let before = rows(&app);
    let mut first = message(2, "shop", "developer", "bot", "First of all.");
    first.run_id = Some("r1".into());
    // Two were before those loaded, by the last one's number.
    app.logs.get_mut("shop").unwrap().entries[3].reply = Some(4);
    let counted = rows(&app);
    app.update(posted(2, &first));
    let now = rows(&app);
    assert_eq!(now, counted);
    assert_eq!(now.len(), before.len());
}
