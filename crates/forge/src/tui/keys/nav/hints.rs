//! What the footer says while the keys are out of the page ("The footer" in
//! docs/design/sidebar-screens.md): how to go to another place and another
//! view, and into the page, by what you do there.

use crate::tui::app::{App, Connection, Screen};
use crate::tui::keys::hint::{self, Goes, Hint};
use crate::tui::screens::{Focus, Part};
use crate::tui::view;

/// The keys out of the page, by the step they're on.
pub(in crate::tui::keys) fn hints(app: &App) -> Vec<Hint> {
    if app.keys_on() == Focus::Places {
        let mut keys = vec![places(app), Hint::new("⏎", "open")];
        // Forge's state gives way to it here.
        keys.extend(waits(app).map(|hint| hint.going(Goes::Next)));
        return keys;
    }
    let beside = view::has_sidebar(app);
    let mut keys = Vec::new();
    if beside {
        keys.push(places(app));
    } else {
        keys.push(hint::way_out(places(app).does).or("back"));
    }
    if app.views_of(&app.place_lit()).len() > 1 {
        keys.push(Hint::new("←/→", "view"));
    }
    keys.extend(into(app).map(|what| Hint::new("⏎", what)));
    if app.has_page_prompt() {
        keys.push(hint::to_prompt(app).going(Goes::First));
    }
    if app.screen == Screen::Work {
        keys.push(Hint::new("v", "details").going(Goes::First));
    } else if beside {
        keys.extend(waits(app));
    }
    keys
}

fn places(app: &App) -> Hint {
    let what = match app.connection {
        Connection::NoFactory => "place",
        _ => "project or bot",
    };
    let what = if view::has_sidebar(app) || app.keys_on() == Focus::Places {
        what
    } else {
        match app.connection {
            Connection::NoFactory => "places",
            _ => "projects and bots",
        }
    };
    Hint::new("↑/↓", what)
}

/// `^o`, while something waits.
fn waits(app: &App) -> Option<Hint> {
    let waits = app.waiting() > 0 && app.screen != Screen::Waiting;
    waits.then(|| Hint::new("^o", "what waits").going(Goes::First))
}

/// What `⏎` goes into; nothing where there's nothing to do in the page.
fn into(app: &App) -> Option<&'static str> {
    if app.connection == Connection::NoFactory && app.screen == Screen::Chat {
        return Some("make a factory");
    }
    if app.nothing_to_show() {
        return None;
    }
    let (what, there_is) = match app.screen {
        Screen::Project => ("cards", !app.board.filled().is_empty()),
        Screen::Card => ("the card", true),
        Screen::Chat => ("write", true),
        Screen::ProjectFiles => ("files", app.lit_file().is_some()),
        Screen::About => ("read", !view::about_reading(app).fits()),
        Screen::Work => ("cards", app.has_work()),
        Screen::Memory => ("memories", true),
        Screen::Waiting => ("answer", app.waiting() > 0),
        Screen::Knowledge => ("documents", app.knowledge.current().is_some()),
        Screen::Settings => ("settings", true),
        Screen::Factory => match app.factory.part {
            Part::Used => (
                "read",
                view::factory_reading(app).is_some_and(|reading| !reading.fits()),
            ),
            part => (part.name(), true),
        },
    };
    there_is.then_some(what)
}
