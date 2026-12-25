//! The keys of a project's page (spec §17.3): of its list, and of the card
//! or the ask at the right of it. `esc` goes one out, from there to the list
//! and on to all projects; `⏎` goes one in. A letter that has no use does
//! nothing: you write with `tab`, or with `⏎` on the project's name.

use super::Hint;
use super::hints::{SCREENS, WRITE, fixed};
use super::stops::Stops;
use crate::tui::app::{App, Effect, Focus};
use crate::tui::project::{Lit, Right};
use crate::tui::view;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

/// The way from a card, its ask or the prompt back to the list.
pub(super) const ITS_CARDS: (&str, &str) = ("esc", "its cards");
/// The way from the list to all projects.
pub(super) const PROJECTS: (&str, &str) = ("esc", "projects");
/// The project's cards in columns.
pub(super) const COLUMNS: (&str, &str) = ("b", "columns");
/// The project after this one, and the one before.
pub(super) const NEXT_PROJECT: (&str, &str) = ("^j/^k", "next project");

impl App {
    /// A key on a project's list.
    pub(super) fn project_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        // That the card you were on is gone has been said.
        self.unsay();
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.step_list(-1),
            KeyCode::Down | KeyCode::Char('j') => self.step_list(1),
            KeyCode::Home => self.step_list(isize::MIN),
            KeyCode::End => self.step_list(isize::MAX),
            KeyCode::Left => return self.step_tab(-1),
            KeyCode::Right => return self.step_tab(1),
            KeyCode::Enter => return self.enter_lit(),
            KeyCode::Esc if self.has_overview() => return self.show_overview(),
            code => return self.card_or_columns(code),
        }
        Vec::new()
    }

    /// A key in the text of the card at the right.
    pub(super) fn card_text_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.scroll_chat(-1),
            KeyCode::Down | KeyCode::Char('j') => self.scroll_chat(1),
            KeyCode::Esc => {
                self.back_to_list();
                Vec::new()
            }
            code => self.card_or_columns(code),
        }
    }

    /// The keys that are the same on the list and in a card's text.
    fn card_or_columns(&mut self, code: KeyCode) -> Vec<Effect> {
        if code == KeyCode::Char('b') {
            return self.columns_here();
        }
        match self.right() {
            Some(Right::Card(_)) => self.key_on_card(code).unwrap_or_default(),
            Some(Right::Chat) | None => Vec::new(),
        }
    }

    /// `⏎` on the list: into the card or the ask in the project's chat; from
    /// the name it writes there, and from what counts the rest of a column
    /// it brings that in.
    pub(in crate::tui) fn enter_lit(&mut self) -> Vec<Effect> {
        match self.lit().clone() {
            Lit::More(column) => {
                self.open_rest(&column);
                Vec::new()
            }
            Lit::Name if self.card().is_none() => {
                self.write_here();
                Vec::new()
            }
            Lit::Name | Lit::Card(_) => {
                self.focus = Focus::Reading;
                self.read_lit()
            }
        }
    }

    /// A click on `lit` in the list, with the keys on `was` before it: it's
    /// lit and has the keys, and clicked again it's `⏎`. The project's name
    /// and what counts a column's rest have nothing to read first.
    pub(in crate::tui) fn click_row(&mut self, lit: Lit, was: Focus) -> Vec<Effect> {
        let again = was == Focus::Within && *self.lit() == lit;
        let at_once = !matches!(lit, Lit::Card(_));
        self.back_to_list();
        self.light(lit);
        if at_once || again {
            self.enter_lit()
        } else {
            Vec::new()
        }
    }

    /// The keys are the list's again. An answer you had picked in an ask is
    /// picked no more, so `⏎` on the way back in never gives it.
    pub(in crate::tui) fn back_to_list(&mut self) {
        self.sought = None;
        self.asks.unpick();
        self.focus = Focus::Within;
    }
}

/// The keys of the list, by what's lit.
pub(super) fn list_hints(app: &App) -> Vec<Hint> {
    let mut keys = Vec::new();
    if app.listing().lit_rows().nth(1).is_some() {
        keys.push(("↑/↓", "card"));
    }
    let asks = app.card().is_some();
    keys.push(match app.lit() {
        _ if asks && !matches!(app.lit(), Lit::More(_)) => ("⏎", "answer"),
        Lit::Name => ("⏎", "write"),
        Lit::Card(_) => ("⏎", "read"),
        Lit::More(_) => ("⏎", "show them"),
    });
    // On the name `⏎` says it already.
    if asks || *app.lit() != Lit::Name {
        keys.push(WRITE);
    }
    keys.extend(on_the_card(app));
    keys.push(COLUMNS);
    if app.has_overview() {
        keys.push(PROJECTS);
    }
    keys.push(SCREENS);
    keys.extend(with_its_run(app));
    fixed(&keys)
}

/// The keys in a card's text: how to move first, where there's more than the
/// screen shows.
pub(super) fn text_hints(app: &App) -> Vec<Hint> {
    let mut keys = Vec::new();
    if view::chat_scrolls(app) {
        keys.push(("↑/↓", "scroll"));
    }
    keys.push(WRITE);
    keys.extend(on_the_card(app));
    keys.extend(with_its_run(app));
    keys.push(ITS_CARDS);
    fixed(&keys)
}

/// What stops here, and what holds the lit card's work.
fn on_the_card(app: &App) -> Vec<(&'static str, &'static str)> {
    let stops = app.to_stop().map(|stops| ("^c", stops.does()));
    let hold = app.card_page().and_then(|_| app.board.hold_hint());
    let hold = hold.map(|hold| ("space", hold.hint()));
    stops.into_iter().chain(hold).collect()
}

/// The keys that show more of a card's run.
fn with_its_run(app: &App) -> Vec<(&'static str, &'static str)> {
    let Some(card) = app.card_page() else {
        return Vec::new();
    };
    // Until a run has started there's nothing `v` opens but labels.
    let shows = if app.has_started(card) {
        Some(("v", "steps"))
    } else {
        view::cuts_labels(app).then_some(("v", "details"))
    };
    let run = app.board.run_of().map(|_| ("o", "open run"));
    shows.into_iter().chain(run).collect()
}

impl Stops {
    /// What `^c` does then, beside a list.
    fn does(&self) -> &'static str {
        match self {
            Self::Run(_) => "stop",
            Self::RollCall(_) => "stop reading",
            Self::ComingIn(_) => super::hints::TAKE_BACK,
        }
    }
}

#[cfg(test)]
mod tests;
