//! One hint of the footer: a key, what it does, and when a footer too narrow
//! for all of them leaves it out. A hint says that itself, where it's made,
//! so its words can change and its place stays. The ones made here are on
//! more than one page; which hints there are now is `hints`'.

use crate::tui::app::{App, Connection, Screen};
use std::borrow::Cow;

/// When a footer too narrow for all its hints leaves one out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goes {
    /// Before Forge's state shrinks to a word: what's said elsewhere on the
    /// screen too, and what only saves you some typing.
    First,
    /// Once the state has, and the hints that can have [shorter
    /// words](Hint::or) say those.
    Next,
    /// After those, all of these at once: an ask's card says each of its
    /// answers by its key, and some of them alone would read as all.
    OnTheCard,
    /// After those, from the footer's end.
    Last,
    /// After all of those: a key you need fast.
    NextToLast,
    /// Never while another is there: the way out.
    Stays,
}

/// A key and what it does, as the footer shows them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hint {
    pub key: Cow<'static, str>,
    pub does: Cow<'static, str>,
    /// Fewer words for the same, where they save a key.
    pub short: Option<&'static str>,
    pub goes: Goes,
}

impl Hint {
    /// A hint that goes last, as most do.
    pub fn new(key: impl Into<Cow<'static, str>>, does: impl Into<Cow<'static, str>>) -> Self {
        Self {
            key: key.into(),
            does: does.into(),
            short: None,
            goes: Goes::Last,
        }
    }

    /// The same hint, left out at another time.
    pub fn going(self, goes: Goes) -> Self {
        Self { goes, ..self }
    }

    /// The same hint, `short` where the footer has no room for its words.
    pub fn or(self, short: &'static str) -> Self {
        Self {
            short: Some(short),
            ..self
        }
    }
}

/// Hints that all go last.
pub(super) fn fixed(pairs: &[(&'static str, &'static str)]) -> Vec<Hint> {
    let hints = pairs.iter().map(|(key, does)| Hint::new(*key, *does));
    hints.collect()
}

/// What `^c` does while a card's work comes in: it's your yes that goes, and
/// no run stops.
pub(super) const TAKE_BACK: &str = "take back";

/// `esc`, wherever it leads out: it outlasts all others.
pub(super) fn way_out(does: impl Into<Cow<'static, str>>) -> Hint {
    Hint::new("esc", does).going(Goes::Stays)
}

/// `esc` in a page, out to its place.
pub(super) fn out(app: &App) -> Hint {
    if app.panes.has_sidebar() && app.has_other_stops() {
        way_out("projects and bots").or("back")
    } else {
        way_out("back")
    }
}

/// `^c`, wherever you may be in a project: it outlasts all but `esc` there,
/// unless Forge is off and there's nothing to stop.
pub(super) fn stop(app: &App, does: &'static str) -> Hint {
    let goes = match app.in_project() {
        Some(_) if app.connection == Connection::Lost => Goes::Next,
        Some(_) => Goes::NextToLast,
        None => Goes::Last,
    };
    Hint::new("^c", does).going(goes)
}

/// What hands the keys to the prompt under a page: you ask from it, and write
/// about an ask or on a card.
pub(in crate::tui) fn to_prompt(app: &App) -> Hint {
    match app.screen {
        // The text of a card is long, and what reads it stays longer.
        Screen::Card => Hint::new("tab", "write").going(Goes::Next),
        Screen::Waiting => Hint::new("tab", "write"),
        _ => Hint::new("tab", "ask"),
    }
}
