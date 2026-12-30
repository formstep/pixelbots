//! What the footer calls `↑/↓`: by what they go through where that has a
//! name, else `pick`. In a form they `move`, since some of its lines are
//! buttons, and where they turn a text they say so.

use super::fixtures::FIXTURES;
use crate::tui::keys::{KeyMode, hints};
use std::collections::HashSet;

/// What they go through.
const NAMED: &[&str] = &[
    "ask",
    "bot",
    "card",
    "document",
    "file",
    "line",
    "memory",
    "place",
    "project or bot",
    "run",
    "setting",
];

#[test]
fn the_arrows_are_called_the_same_everywhere() {
    let mut met = HashSet::new();
    for (name, fixture) in FIXTURES {
        let app = fixture();
        let hints = hints::hints(&app);
        let Some(arrows) = hints.iter().find(|hint| hint.key == "↑/↓") else {
            continue;
        };
        let form = matches!(app.key_mode(), KeyMode::Form | KeyMode::ModelSettings);
        let does = arrows.does.to_string();
        let right = match does.as_str() {
            "move" => form,
            "pick" | "read" | "scroll" => !form,
            does => !form && NAMED.contains(&does),
        };
        assert!(right, "{name}: {does}");
        met.insert(does);
    }
    assert!(["move", "pick"].iter().all(|word| met.contains(*word)));
}
