//! What the wheel and the reading keys do on Waiting, and that none of it
//! ever makes a key answer another ask, or one you don't see.

use super::*;
use crate::tui::app::{Effect, Msg, Request};
use crate::tui::keys::asks::tests::{ask, settle};
use crate::tui::keys::tests::{press, with_bots};
use crate::tui::mouse::tests::click_on;
use crate::tui::not_done::tests::{but, done_ask};
use crate::tui::settling::CARD_HEIGHT;
use crate::tui::view::tests::screen;
use crate::tui::waiting::Item;
use crate::tui::wheel::Turn;
use forge_proto::{ApprovalInfo, DidntComeIn, DoneChanged, GrantScope, NotInWhy, StaysAsk};
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Position;
use std::time::Instant;

/// Asks to run a test, one for each of `ids`, the first the oldest.
fn asks(ids: impl IntoIterator<Item = u64>) -> Vec<ApprovalInfo> {
    let asked = ids.into_iter().map(|id| ApprovalInfo {
        created_at_ms: i64::try_from(id).expect("few"),
        ..ask(id, "shop", &format!("cargo test {id}"), &["cargo test …"])
    });
    asked.collect()
}

/// Waiting with `asks` at 80×24, the keys on the oldest and settled there.
fn waiting(asks: Vec<ApprovalInfo>) -> App {
    let mut app = with_bots();
    app.update(Msg::Resized {
        width: 80,
        height: 24,
    });
    app.update(Msg::Asks(asks));
    app.open_waiting();
    settle(&mut app);
    app
}

fn turn(app: &mut App, notches: isize) {
    // What's where is known from the last drawing.
    screen(app, app.panes.width, app.panes.height);
    let at = Position::new(app.panes.width / 2, 8);
    assert_eq!(app.wheel(Turn { at, notches }), []);
}

fn answered(id: u64, answer: GrantScope) -> [Effect; 1] {
    [Effect::Request(Request::Resolve {
        id,
        answer,
        command: None,
    })]
}

/// Ask `id` whether a card is done, with more to know and more that a yes
/// does than a low page has room for.
fn tall_ask(id: u64) -> ApprovalInfo {
    with_cards(id, 7)
}

/// The same, with so many cards that stay where they are.
fn with_cards(id: u64, many: u64) -> ApprovalInfo {
    but(done_ask(id), |d| {
        d.tainted = true;
        d.changed = Some(DoneChanged::Starts);
        d.stays = (84..84 + many)
            .map(|card| StaysAsk {
                card,
                why: "it has no bot".into(),
            })
            .collect();
    })
}

/// Waiting with `asks` in so many rows, the keys on the first.
fn low(asks: Vec<ApprovalInfo>, height: u16) -> App {
    let mut app = waiting(asks);
    app.update(Msg::Resized { width: 80, height });
    app
}

fn tall() -> App {
    low(vec![tall_ask(3)], 16)
}

/// `app` read on to the end of the open ask.
fn read_down(app: &mut App) {
    for _ in 0..3 {
        assert_eq!(press(app, KeyCode::PageDown), []);
    }
    assert!(!app.answers_in_view());
}

/// The answers of ask `id` have only just come into view: a key does
/// nothing yet, and once you've had time to see them it answers that ask.
fn settles_anew(app: &mut App, id: u64) {
    assert!(app.answers_in_view());
    assert_eq!(press(app, KeyCode::Char('y')), [], "not drawn yet");
    app.drawn(Instant::now());
    assert_eq!(press(app, KeyCode::Char('y')), [], "just now");
    settle(app);
    let once = answered(id, GrantScope::Once);
    assert_eq!(press(app, KeyCode::Char('y')), once);
}

fn shown(app: &App) -> String {
    screen(app, 80, 16)
}

/// What never goes from the ask may be taller than the page: the reading
/// keys and the wheel go through it, and the footer says so.
#[test]
fn a_finished_card_taller_than_the_page_is_read_on_in() {
    type Goes = (fn(&mut App), fn(&mut App));
    let ways: [Goes; 2] = [
        (
            |app| assert_eq!(press(app, KeyCode::PageDown), []),
            |app| assert_eq!(press(app, KeyCode::PageUp), []),
        ),
        (|app| turn(app, 9), |app| turn(app, -9)),
    ];
    for (on, back) in ways {
        let mut app = tall();
        let top = shown(&app);
        assert!(top.contains("Is it done?") && !top.contains("n  not yet"));
        assert!(
            top.contains("more lines · pgdn") && top.contains("read"),
            "{top}"
        );
        for _ in 0..3 {
            on(&mut app);
        }
        let end = shown(&app);
        assert!(!end.contains("Is it done?"), "{end}");
        assert!(end.contains("n  not yet"), "{end}");
        assert!(end.contains("lines above · pgup"), "{end}");
        for _ in 0..3 {
            back(&mut app);
        }
        assert_eq!(shown(&app), top);
    }
}

/// A key whose answer is out of view only brings the answers back. Pressed
/// once they show it answers.
#[test]
fn a_key_answers_only_where_the_answers_show() {
    let mut app = tall();
    read_down(&mut app);
    let end = shown(&app);
    assert!(!end.contains("y  yes"), "{end}");
    assert!(end.contains("back to the answers"), "{end}");
    assert_eq!(press(&mut app, KeyCode::Char('y')), []);
    let back = shown(&app);
    assert!(back.contains("y  yes"), "{back}");
    settles_anew(&mut app, 3);
}

/// Read back to, the answers have only just come into view too.
#[test]
fn answers_you_read_back_to_settle_anew() {
    let ways: [fn(&mut App); 2] = [
        |app| assert_eq!(press(app, KeyCode::PageUp), []),
        |app| turn(app, -1),
    ];
    for (way, back) in ways.into_iter().enumerate() {
        let mut came = 0;
        // As tall as it takes for a step to end where they show.
        for many in 4..20 {
            let mut app = low(vec![with_cards(3, many)], CARD_HEIGHT);
            for _ in 0..3 {
                press(&mut app, KeyCode::PageDown);
            }
            if app.answers_in_view() {
                continue;
            }
            // Some steps go past where all the answers show.
            for _ in 0..9 {
                back(&mut app);
                if app.answers_in_view() {
                    settles_anew(&mut app, 3);
                    came += 1;
                    break;
                }
            }
        }
        assert!(came > 0, "way {way} never brought them back");
    }
}

/// The open ask goes while you're down in it: the next one opens at its
/// question, not where you were, and takes no key meant for the first.
#[test]
fn the_ask_after_one_you_were_reading_opens_at_its_question() {
    let mut app = low(vec![tall_ask(3), tall_ask(4)], 16);
    read_down(&mut app);
    app.update(Msg::Asks(vec![tall_ask(4)]));
    assert_eq!(app.waiting_selected(), Some(Item::Ask(4)));
    let top = shown(&app);
    for says in ["Is it done?", "! What it starts has changed", "! a bot on"] {
        assert!(top.contains(says), "{says}:\n{top}");
    }
    assert_eq!(press(&mut app, KeyCode::Char('y')), []);
    settles_anew(&mut app, 4);
}

/// The card is asked about anew while you write your "not yet": the new ask
/// opens at its question too, with its warnings in view.
#[test]
fn an_ask_that_replaces_the_one_you_write_for_opens_at_its_question() {
    let mut app = tall();
    read_down(&mut app);
    assert_eq!(press(&mut app, KeyCode::Char('n')), [], "answers back");
    settle(&mut app);
    assert_eq!(press(&mut app, KeyCode::Char('n')), []);
    assert_eq!(app.no_to().map(|to| to.id), Some(3));
    let down = shown(&app);
    assert!(!down.contains("Is it done?"), "{down}");
    app.update(Msg::Asks(vec![tall_ask(4)]));
    assert_eq!(app.no_to().map(|to| to.id), Some(4));
    let top = shown(&app);
    for says in ["Is it done?", "! What it starts has changed"] {
        assert!(top.contains(says), "{says}:\n{top}");
    }
}

/// The open ask says more or less than it did, so its answers stand
/// elsewhere: whether you were reading under them or were about to answer, a
/// key only brings them back.
#[test]
fn an_ask_that_changes_under_your_hand_brings_its_answers_back_first() {
    let more = but(tall_ask(3), |d| {
        d.missed = Some(DidntComeIn {
            onto: "main".into(),
            why: NotInWhy::Conflicts {
                files: vec!["src/orders.rs".into()],
            },
            at_ms: 1,
            again: false,
            to_do: None,
        });
    });
    let less = but(tall_ask(3), |d| d.tainted = false);
    for changed in [more, less] {
        for reading in [true, false] {
            let mut app = tall();
            read_down(&mut app);
            if !reading {
                press(&mut app, KeyCode::Char('y'));
                settle(&mut app);
            }
            app.update(Msg::Asks(vec![changed.clone()]));
            assert!(!app.answers_in_view(), "{}", shown(&app));
            assert_eq!(press(&mut app, KeyCode::Char('y')), []);
            settles_anew(&mut app, 3);
        }
    }
}

/// A click on the ask you're reading leaves it where you are in it.
#[test]
fn a_click_on_the_open_ask_keeps_your_place_in_it() {
    let mut app = tall();
    read_down(&mut app);
    let end = shown(&app);
    click_on(&mut app, "n  not yet");
    assert_eq!(shown(&app), end);
}

/// Whatever turns under your hand, the ask that's open stays open and takes
/// your answer.
#[test]
fn the_wheel_opens_no_other_ask() {
    for notches in [1, 5, -3] {
        let mut app = waiting(asks(1..=9));
        press(&mut app, KeyCode::Down);
        settle(&mut app);
        let before = screen(&app, 80, 24);
        turn(&mut app, notches);
        for key in [KeyCode::PageDown, KeyCode::PageUp] {
            press(&mut app, key);
        }
        assert_eq!(app.waiting_selected(), Some(Item::Ask(2)));
        assert_eq!(screen(&app, 80, 24), before);
        let once = answered(2, GrantScope::Once);
        assert_eq!(press(&mut app, KeyCode::Char('1')), once);
    }
}
