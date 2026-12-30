//! What the wheel and the reading keys do on Waiting, and that none of it
//! ever makes a key answer another ask, or one you don't see.

use super::*;
use crate::tui::app::{Effect, Msg, Request};
use crate::tui::keys::asks::tests::{ask, settle};
use crate::tui::keys::tests::{press, with_bots};
use crate::tui::not_done::tests::{but, done_ask};
use crate::tui::view::tests::screen;
use crate::tui::waiting::Item;
use crate::tui::wheel::Turn;
use forge_proto::{ApprovalInfo, DoneChanged, GrantScope, StaysAsk};
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Position;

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

/// Whether a card is done, with more to know and more that a yes does than
/// this height has room for.
fn tall() -> App {
    let done = but(done_ask(3), |d| {
        d.tainted = true;
        d.changed = Some(DoneChanged::Starts);
        d.stays = (84..=90)
            .map(|card| StaysAsk {
                card,
                why: "it has no bot".into(),
            })
            .collect();
    });
    let mut app = waiting(vec![done]);
    app.update(Msg::Resized {
        width: 80,
        height: 16,
    });
    app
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
    for _ in 0..3 {
        press(&mut app, KeyCode::PageDown);
    }
    let end = shown(&app);
    assert!(!end.contains("y  yes"), "{end}");
    assert!(end.contains("back to the answers"), "{end}");
    assert_eq!(press(&mut app, KeyCode::Char('y')), []);
    let back = shown(&app);
    assert!(back.contains("y  yes"), "{back}");
    settle(&mut app);
    let once = answered(3, GrantScope::Once);
    assert_eq!(press(&mut app, KeyCode::Char('y')), once);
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
