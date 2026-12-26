//! One hint of the footer: a key, what it does, and when a footer too narrow
//! for all of them leaves it out. A hint says that itself, where it's made,
//! so its words can change and its place stays. The ones made here are on
//! more than one page; which hints there are now is `hints`'.

use crate::tui::app::{App, Connection};
use std::borrow::Cow;

/// When a footer too narrow for all its hints leaves one out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goes {
    /// Before Forge's state says any less than all of it.
    AtOnce,
    /// Before Forge's state shrinks to a word: what's said elsewhere on the
    /// screen too, and what only saves you some typing.
    First,
    /// Once the state has.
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
    pub goes: Goes,
}

impl Hint {
    /// A hint that goes last, as most do.
    pub fn new(key: impl Into<Cow<'static, str>>, does: impl Into<Cow<'static, str>>) -> Self {
        Self {
            key: key.into(),
            does: does.into(),
            goes: Goes::Last,
        }
    }

    /// The same hint, left out at another time.
    pub fn going(self, goes: Goes) -> Self {
        Self { goes, ..self }
    }
}

/// Hints that all go last.
pub(super) fn fixed(pairs: &[(&'static str, &'static str)]) -> Vec<Hint> {
    let hints = pairs.iter().map(|(key, does)| Hint::new(*key, *does));
    hints.collect()
}

/// Where `esc` leads from a card, its ask or the prompt beside a project's
/// list.
pub(super) const ITS_CARDS: &str = "its cards";
/// What `^c` does while a card's work comes in: it's your yes that goes, and
/// no run stops.
pub(super) const TAKE_BACK: &str = "take back";

/// `esc`, wherever a project's page may be on screen: it outlasts all others
/// there.
pub(super) fn way_out(app: &App, does: impl Into<Cow<'static, str>>) -> Hint {
    let goes = match app.project_page() {
        Some(_) => Goes::Stays,
        None => Goes::Last,
    };
    Hint::new("esc", does).going(goes)
}

/// `^c`, wherever a project's page may be on screen: it outlasts all but
/// `esc` there, unless Forge is off and there's nothing to stop.
pub(super) fn stop(app: &App, does: &'static str) -> Hint {
    let goes = match app.project_page() {
        Some(_) if app.connection == Connection::Lost => Goes::Next,
        Some(_) => Goes::NextToLast,
        None => Goes::Last,
    };
    Hint::new("^c", does).going(goes)
}

/// How the arrows change the screen.
pub(super) fn screens() -> Hint {
    Hint::new("←/→", "screens")
}

/// The project's cards in columns, on pages that have them another way too.
pub(super) fn columns() -> Hint {
    Hint::new("b", "columns").going(Goes::Next)
}

/// What hands the keys to the prompt under a page.
pub(in crate::tui) fn ask() -> Hint {
    Hint::new("tab", "ask")
}

/// The same on a project's page, where what you write stays on the card or
/// in its chat.
pub(super) fn write() -> Hint {
    Hint::new("tab", "write").going(Goes::Next)
}

/// The key that hides the prompt and shows it again, where there's one.
/// Settings has a line that does it too.
pub(super) fn hides(app: &App) -> Option<Hint> {
    // Hidden, nothing on screen says what it would show.
    let does = if app.prompt_shown() {
        "hide"
    } else {
        "show prompt"
    };
    let hint = Hint::new("⇧tab", does).going(Goes::AtOnce);
    app.has_prompt().then_some(hint)
}

/// The keys of the prompt under a page: the one that writes in it, unless
/// the page says that itself, and the one that hides it. They stand before
/// what acts on the page's selected line, so a narrow footer keeps the
/// first.
pub(super) fn prompt(app: &App) -> impl Iterator<Item = Hint> {
    let ask = (!app.board_says_ask()).then(ask);
    ask.into_iter().chain(hides(app))
}
