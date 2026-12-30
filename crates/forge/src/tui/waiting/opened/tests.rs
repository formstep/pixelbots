//! What the wheel and the reading keys do on Waiting, and that none of it
//! ever makes a key answer another ask, or one you don't see.

use super::*;
use crate::tui::app::{Effect, Msg, Request};
use crate::tui::keys::asks::tests::{ask, settle};
use crate::tui::keys::tests::{press, with_bots};
use crate::tui::view::tests::screen;
use crate::tui::waiting::Item;
use crate::tui::wheel::Turn;
use forge_proto::{ApprovalInfo, GrantScope};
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
