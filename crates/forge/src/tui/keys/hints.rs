//! The keys valid right now, as the footer shows them (spec §17.3):
//! exactly the keys `keys` handles for the focus you're in, arrows first.

use super::board;
use crate::tui::app::{App, ComposerMode, Focus, RunsTab, Screen};
use forge_proto::{Ask, AskTarget};
use std::borrow::Cow;

/// Keys the composer's placeholder names too: the first hints a narrow
/// footer leaves out, so the keys said nowhere else stay.
pub const SAID_BY_COMPOSER: [&str; 3] = ["@", "/", "!"];

/// A key and what it does, as the footer shows them.
pub type Hint = (Cow<'static, str>, Cow<'static, str>);

fn fixed(pairs: &[(&'static str, &'static str)]) -> Vec<Hint> {
    pairs
        .iter()
        .map(|(k, l)| ((*k).into(), (*l).into()))
        .collect()
}

/// The keys valid right now, for the footer.
pub fn hints(app: &App) -> Vec<Hint> {
    let mode = app.composer_mode();
    if let ComposerMode::AskEdit(_) = mode {
        return fixed(&[("⏎", "keep edit"), ("esc", "drop edit")]);
    }
    if let Some(card) = app.card() {
        if let Some((yes, no)) = forge::asks::yes_no(&card.ask) {
            return fixed(&[("y", yes), ("n", no), ("esc", "later")]);
        }
        return permission(&card.ask);
    }
    if app.palette().is_some() {
        return fixed(&[
            ("↑/↓", "select"),
            ("tab", "fill in"),
            ("⏎", "run"),
            ("esc", "close"),
        ]);
    }
    match (app.screen.focus(app.focus), app.screen) {
        (Focus::Typing, _) => typing(mode),
        (Focus::Navigating, screen) => navigating(screen),
        (Focus::Within, Screen::Board) => board::hints(app),
        (Focus::Within, _) => runs(app),
    }
}

/// Writing in the composer.
fn typing(mode: ComposerMode) -> Vec<Hint> {
    fixed(match mode {
        ComposerMode::Shell => &[
            ("⏎", "run in your shell"),
            ("esc", "screens, channels"),
            ("^u", "clear"),
        ],
        ComposerMode::Confirm => &[("⏎", "start"), ("esc", "edit")],
        // How to move comes second: a narrow footer keeps it.
        _ => &[
            ("⏎", "send"),
            ("esc", "screens, channels"),
            ("@", "ask a bot"),
            ("/", "commands"),
            ("!", "shell"),
            ("^c", "stop run"),
        ],
    })
}

/// Moving around: the arrows first, then how to get back to work.
fn navigating(screen: Screen) -> Vec<Hint> {
    let mut keys: Vec<(&str, &str)> = vec![("←/→", "screens")];
    match screen {
        Screen::Chat => keys.extend([("↑/↓", "channels and bots"), ("⏎", "or type to write")]),
        Screen::Board => keys.push(("↓", "cards")),
        Screen::Runs => keys.push(("↓", "runs")),
        Screen::Files | Screen::Git => {}
    }
    keys.extend([("/", "commands"), ("!", "shell"), ("^q", "quit")]);
    fixed(&keys)
}

/// In the Runs screen's list or log.
fn runs(app: &App) -> Vec<Hint> {
    fixed(match app.runs_tab {
        RunsTab::Log if app.log.typing.is_some() => &[("⏎", "search"), ("esc", "cancel")],
        RunsTab::Log if app.log.search.is_empty() => &[
            ("↑/↓", "move"),
            ("f", "find"),
            ("tab", "runs"),
            ("!", "shell"),
            ("esc", "screens"),
        ],
        RunsTab::Log => &[
            ("↑/↓", "move"),
            ("f", "find"),
            ("esc", "clear search"),
            ("tab", "runs"),
        ],
        RunsTab::Runs => &[
            ("↑/↓", "run"),
            ("r", "resume"),
            ("d", "discard"),
            ("^c", "stop"),
            ("tab", "log"),
            ("!", "shell"),
            ("esc", "screens"),
        ],
    })
}

/// The keys of a permission ask's card: the answers that keep a rule only
/// if a rule can be kept, editing only for a command.
fn permission(ask: &Ask) -> Vec<Hint> {
    let Ask::Permission(p) = ask else {
        return Vec::new();
    };
    let mut keys: Vec<(&str, &str)> = if p.keepable() {
        vec![("1–4", "allow"), ("y", "allow for this run")]
    } else {
        vec![("1", "allow once")]
    };
    keys.push(("n", "deny"));
    if matches!(p.target, AskTarget::Command { .. }) {
        keys.push(("e", "edit command"));
    }
    keys.push(("esc", "later"));
    fixed(&keys)
}
