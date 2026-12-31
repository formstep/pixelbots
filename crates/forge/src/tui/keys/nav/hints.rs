//! What the footer says while the keys are out of the page ("The footer" in
//! docs/design/sidebar-screens.md): how to go to another place and another
//! view, and into the page, by what you do there.

use crate::tui::app::{App, Connection, Screen};
use crate::tui::keys::hint::{self, Goes, Hint};
use crate::tui::screens::Part;
use crate::tui::view;

/// The keys out of the page, by the step they're on.
pub(in crate::tui::keys) fn hints(app: &App) -> Vec<Hint> {
    if !app.page_on_screen() || app.on_new_project() {
        let opens = if app.on_new_project() {
            "new project"
        } else {
            "open"
        };
        let mut keys = vec![places(app), Hint::new("⏎", opens)];
        // Forge's state gives way to it here.
        keys.extend(waits(app).map(|hint| hint.going(Goes::Next)));
        return keys;
    }
    let beside = app.panes.has_sidebar();
    let mut keys = Vec::new();
    // Without a factory you may be in the one place there is.
    if app.has_other_stops() {
        keys.push(if beside {
            places(app)
        } else {
            hint::way_out(places(app).does).or("back")
        });
    }
    if app.views_of(&app.place_lit()).len() > 1 {
        keys.push(Hint::new("←/→", "view"));
    }
    keys.extend(into(app).map(|what| Hint::new("⏎", what)));
    if app.has_page_prompt() {
        keys.push(hint::to_prompt(app).going(Goes::First));
    }
    keys.extend(if beside { waits(app) } else { None });
    keys
}

fn places(app: &App) -> Hint {
    let what = match app.connection {
        Connection::NoFactory => "place",
        _ => "project or bot",
    };
    let what = if app.panes.has_sidebar() || !app.page_on_screen() {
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

/// What `⏎` goes into, which the footer says and the key goes by. Nothing once
/// the page is here and has nothing to do in it. What it has while it loads,
/// or when its list can't be read, isn't known: `⏎` goes in there.
pub(super) fn into(app: &App) -> Option<&'static str> {
    if app.connection == Connection::NoFactory && app.screen == Screen::Chat {
        return Some("make a factory");
    }
    if app.nothing_to_show() {
        return None;
    }
    let (what, nothing) = match app.screen {
        Screen::Project => {
            let empty = app.board.filled().is_empty();
            ("cards", app.board.is_here() && empty)
        }
        Screen::Card => ("the card", false),
        Screen::Chat => ("write", false),
        // They're a view only once the project has some.
        Screen::ProjectFiles => ("files", false),
        Screen::About => {
            let read = app.about_is_here() && view::about_reading(app).fits();
            ("read", read)
        }
        Screen::Work => ("cards", app.board.is_here() && !app.has_work()),
        Screen::Memory => ("memories", app.memory.is_empty()),
        Screen::Waiting => ("answer", app.waiting() == 0),
        Screen::Knowledge => {
            let list = app.knowledge.list.as_ref();
            ("documents", list.is_some_and(Vec::is_empty))
        }
        Screen::Settings => ("settings", false),
        Screen::Factory => match app.factory.part {
            Part::Used => {
                let more = view::factory_reading(app).is_some_and(|reading| !reading.fits());
                ("read", app.factory.use_is_here() && !more)
            }
            part => (part.name(), false),
        },
    };
    (!nothing).then_some(what)
}

#[cfg(test)]
mod tests;
