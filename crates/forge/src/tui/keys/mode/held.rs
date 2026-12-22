//! A key held with ctrl or alt is another key than the plain one: in a
//! list, none acts as the letter, the space or the `⏎` it's held with.

use super::tests::{FIXTURES, acts};
use crate::tui::keys::KeyMode;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// The ones that act on every screen, and those that start a command or a
/// shell line as they do anywhere.
fn everywhere(key: KeyEvent) -> bool {
    match key.modifiers {
        KeyModifiers::CONTROL => matches!(key.code, KeyCode::Char('c' | 'q' | 'j' | 'k')),
        _ => matches!(key.code, KeyCode::Char('/' | '!')),
    }
}

#[test]
fn no_held_key_acts_in_a_list() {
    let mut lists = 0;
    for (name, fixture) in FIXTURES {
        if !matches!(fixture().key_mode(), KeyMode::Within(_)) {
            continue;
        }
        lists += 1;
        let letters = (' '..='~').map(KeyCode::Char).chain([KeyCode::Enter]);
        for code in letters {
            for held in [KeyModifiers::CONTROL, KeyModifiers::ALT] {
                let key = KeyEvent::new(code, held);
                assert!(everywhere(key) || !acts(*fixture, key), "{name}: {key:?}");
            }
        }
    }
    assert!(lists >= 6, "every screen with a list: {lists}");
}
