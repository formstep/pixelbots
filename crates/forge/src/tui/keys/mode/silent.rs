//! The other way around from `every_key_the_footer_names_does_something`: a
//! key that does something is named in the footer, or stands in [`SILENT`]
//! with why it isn't. So a new key gets its hint, or a reason.

use super::fixtures::FIXTURES;
use super::tests::keys;
use crate::tui::app::{App, Focus, Part, Screen};
use crate::tui::keys::{KeyMode, hints};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::HashSet;

/// Keys that act and that no footer names where `at` holds.
struct Silent {
    why: &'static str,
    keys: &'static str,
    at: fn(&App) -> bool,
}

/// The mode a key is taken in: a card or a form that hasn't settled lets it
/// through to what's under it.
fn mode(app: &App) -> KeyMode {
    match app.key_mode() {
        KeyMode::Card { settled: false, .. }
        | KeyMode::Install { settled: false }
        | KeyMode::Launch { settled: false } => app.focus_mode(),
        mode => mode,
    }
}

/// Whether what you type is text there.
fn writes(app: &App) -> bool {
    match mode(app) {
        KeyMode::AskEdit(_)
        | KeyMode::SayingNo(_)
        | KeyMode::Form
        | KeyMode::NewFactory
        | KeyMode::Completing(_)
        | KeyMode::Typing(_)
        | KeyMode::Entering(Screen::Factory) => true,
        KeyMode::Launch { .. } => app.launch_writing(),
        _ => false,
    }
}

fn is_text(key: KeyEvent) -> bool {
    key.modifiers.is_empty() && matches!(key.code, KeyCode::Char(_))
}

const SILENT: &[Silent] = &[
    Silent {
        why: "they work everywhere: ^q is named while you move around, and the header has ^o",
        keys: "^o ^q",
        at: |_| true,
    },
    Silent {
        why: "/help names both",
        keys: "^p ^n",
        at: App::shows_a_place,
    },
    Silent {
        why: "/help names it, and Settings has the switch",
        keys: "⇧tab",
        at: |app| {
            matches!(
                mode(app),
                KeyMode::Typing(_) | KeyMode::Navigating(_) | KeyMode::Within(_)
            )
        },
    },
    Silent {
        why: "the places have the whole screen, and the prompt comes back with the page",
        keys: "tab",
        at: |app| app.focus() == Focus::Places,
    },
    Silent {
        why: "it writes under the page beside + new project, which isn't that row's",
        keys: "tab",
        at: |app| app.on_new_project() && app.page_on_screen(),
    },
    Silent {
        why: "in a chat ⏎ goes to the prompt too, and is named",
        keys: "tab",
        at: |app| mode(app) == KeyMode::Navigating(Screen::Chat),
    },
    Silent {
        why: "they move in what you write, as in any editor",
        keys: "up left home backspace del ^a ^u ^w",
        at: writes,
    },
    Silent {
        why: "↑/↓ do the same",
        keys: "tab ⇧tab",
        at: |app| {
            matches!(
                mode(app),
                KeyMode::Form
                    | KeyMode::Card { .. }
                    | KeyMode::Launch { .. }
                    | KeyMode::Within(Screen::Waiting)
            )
        },
    },
    Silent {
        why: "tab visits the named groups; space selects like Enter except Save, which requires Enter",
        keys: "tab ⇧tab space",
        at: |app| mode(app) == KeyMode::ModelSettings,
    },
    Silent {
        why: "tab does the same",
        keys: "⇧tab down",
        at: |app| {
            matches!(
                mode(app),
                KeyMode::NewFactory | KeyMode::Within(Screen::Memory)
            )
        },
    },
    Silent {
        why: "↑/↓ and ←/→ do the same",
        keys: "h j k l",
        at: |app| {
            matches!(
                mode(app),
                KeyMode::Within(_) | KeyMode::Entering(Screen::Settings)
            )
        },
    },
    Silent {
        why: "the ends of what ↑/↓ go through, or of what's over the prompt",
        keys: "home end",
        at: |app| match mode(app) {
            KeyMode::Typing(_) | KeyMode::Within(_) | KeyMode::Navigating(Screen::Chat) => true,
            // The card's page is read on under an ask.
            KeyMode::Card { .. } => app.screen == Screen::Card,
            _ => false,
        },
    },
    Silent {
        why: "a page of the text on screen, whatever has the keys",
        keys: "pgup pgdn",
        at: App::page_on_screen,
    },
    Silent {
        why: "what's read fits, and stays where it is",
        keys: "up down",
        at: |app| {
            matches!(
                mode(app),
                KeyMode::Within(Screen::Card | Screen::About) | KeyMode::Navigating(Screen::Chat)
            )
        },
    },
    Silent {
        why: "the ask's card names its digits, and an answer it can't take says why",
        keys: "1 2 3 4 y",
        at: |app| {
            matches!(
                mode(app),
                KeyMode::Card { .. } | KeyMode::Within(Screen::Waiting)
            )
        },
    },
    Silent {
        why: "a command starts anywhere but in text: a chat's prompt names it, and /help",
        keys: "/",
        at: |app| {
            matches!(
                mode(app),
                KeyMode::Card { .. }
                    | KeyMode::Install { .. }
                    | KeyMode::Within(_)
                    | KeyMode::Navigating(_)
            )
        },
    },
    Silent {
        why: "a shell line starts there as anywhere: /help names it",
        keys: "!",
        at: |app| matches!(mode(app), KeyMode::Within(_) | KeyMode::Navigating(_)),
    },
    Silent {
        why: "⏎ does the same",
        keys: "o",
        at: |app| mode(app) == KeyMode::Within(Screen::Waiting),
    },
    Silent {
        why: "on a card that nothing goes on with, it says so",
        keys: "space",
        at: |app| mode(app) == KeyMode::Within(Screen::Card),
    },
    Silent {
        why: "they do on a card that asks what they do on any, and the ask's own keys come first",
        keys: "space v",
        at: |app| app.screen == Screen::Card && matches!(mode(app), KeyMode::Card { .. }),
    },
    Silent {
        why: "⏎ does the same",
        keys: "space s",
        at: |app| mode(app) == KeyMode::Within(Screen::Settings),
    },
    Silent {
        why: "the digits reach every number, and these go one up or down",
        keys: "up down",
        at: |app| app.at_once.typed().is_some(),
    },
    Silent {
        why: "esc does the same, and as the end of the value you typed it does nothing else",
        keys: "⏎",
        at: |app| app.secrets.cut_short,
    },
    Silent {
        why: "on a run that isn't interrupted, forged says why not, or a warning asks first",
        keys: "r d",
        at: |app| app.factory.part == Part::Runs && mode(app) == KeyMode::Within(Screen::Factory),
    },
    Silent {
        why: "what you confirm has the footer to itself",
        keys: "^c",
        at: |app| matches!(mode(app), KeyMode::Typing(_)),
    },
];

/// Every key a terminal sends that Forge could take, by the name it has in
/// [`SILENT`].
fn all_keys() -> Vec<(String, KeyEvent)> {
    let special = [
        ("up", KeyCode::Up),
        ("down", KeyCode::Down),
        ("left", KeyCode::Left),
        ("right", KeyCode::Right),
        ("home", KeyCode::Home),
        ("end", KeyCode::End),
        ("pgup", KeyCode::PageUp),
        ("pgdn", KeyCode::PageDown),
        ("tab", KeyCode::Tab),
        ("⇧tab", KeyCode::BackTab),
        ("⏎", KeyCode::Enter),
        ("esc", KeyCode::Esc),
        ("backspace", KeyCode::Backspace),
        ("del", KeyCode::Delete),
        ("space", KeyCode::Char(' ')),
    ];
    let special = special.map(|(name, code)| (name.to_string(), KeyEvent::from(code)));
    let printed = ('!'..='~').map(|c| (c.to_string(), KeyEvent::from(KeyCode::Char(c))));
    let held = ('a'..='z').map(|c| {
        let key = KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
        (format!("^{c}"), key)
    });
    special.into_iter().chain(printed).chain(held).collect()
}

/// Whether `key` does more to the app `fixture` makes than one nothing is
/// bound to, which settles what any key does.
fn acts(fixture: fn() -> App, key: KeyEvent) -> bool {
    let mut app = fixture();
    app.key(KeyEvent::from(KeyCode::F(12)));
    let before = format!("{app:?}");
    let effects = app.key(key);
    !effects.is_empty() || format!("{app:?}") != before
}

#[test]
fn every_key_that_does_something_is_named_or_has_a_reason() {
    let (mut unsaid, mut met) = (Vec::new(), HashSet::new());
    for (name, fixture) in FIXTURES {
        let app = fixture();
        // Any key answers a warning, and it says so.
        if app.key_mode() == KeyMode::Warning {
            continue;
        }
        let hints = hints::hints(&app);
        let named: Vec<KeyEvent> = hints.iter().flat_map(|hint| keys(&hint.key).0).collect();
        for (key, event) in all_keys() {
            let said = named.contains(&event) || (writes(&app) && is_text(event));
            if said || !acts(*fixture, event) {
                continue;
            }
            let entries = SILENT.iter().enumerate().filter(|(_, s)| (s.at)(&app));
            let mut entries = entries.filter(|(_, s)| s.keys.split(' ').any(|k| k == key));
            match entries.next() {
                Some((entry, _)) => {
                    met.insert((entry, key));
                }
                None => unsaid.push(format!("{name}: {key}")),
            }
        }
    }
    assert!(
        unsaid.is_empty(),
        "keys that act and that nothing names:\n{}",
        unsaid.join("\n")
    );
    let listed = SILENT.iter().enumerate();
    let listed = listed.flat_map(|(entry, s)| s.keys.split(' ').map(move |key| (entry, key)));
    let gone = listed.filter(|(entry, key)| !met.contains(&(*entry, (*key).to_string())));
    let gone: Vec<String> = gone
        .map(|(entry, key)| format!("{key}: {}", SILENT[entry].why))
        .collect();
    assert!(
        gone.is_empty(),
        "in SILENT, but named now or doing nothing; take them off:\n{}",
        gone.join("\n")
    );
}
