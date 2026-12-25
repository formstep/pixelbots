//! The keys of a project's page (spec §17.3): of its list, and of the card
//! or the ask at the right of it. `esc` goes one out, from there to the list
//! and on to all projects; `⏎` goes one in. A letter that has no use does
//! nothing: you write with `tab`, or with `⏎` on the project's name.

use super::hint::{self, Goes, Hint, ITS_CARDS};
use super::stops::Stops;
use crate::tui::app::{App, Effect, Focus};
use crate::tui::project::{Lit, Right};
use crate::tui::view;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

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
        keys.push(Hint::new("↑/↓", "card"));
    }
    let asks = app.card().is_some();
    let enter = match app.lit() {
        Lit::More(_) => "show them",
        Lit::Name | Lit::Card(_) if asks => "answer",
        Lit::Name => "write",
        Lit::Card(_) => "read",
    };
    keys.push(Hint::new("⏎", enter));
    // On the name `⏎` says it already.
    let tab_too = asks || *app.lit() != Lit::Name;
    if tab_too {
        keys.push(hint::write());
        keys.extend(hint::hides(app));
    }
    keys.extend(on_the_card(app));
    keys.push(hint::columns());
    if app.has_overview() {
        keys.push(hint::way_out(app, "projects"));
    }
    keys.push(hint::screens().going(Goes::Next));
    keys.extend(with_its_run(app));
    if !tab_too {
        keys.extend(hint::hides(app));
    }
    keys
}

/// The keys in a card's text: how to move first, where there's more than the
/// screen shows.
pub(super) fn text_hints(app: &App) -> Vec<Hint> {
    let mut keys = Vec::new();
    if view::chat_scrolls(app) {
        keys.push(Hint::new("↑/↓", "scroll"));
    }
    keys.push(hint::write());
    keys.extend(hint::hides(app));
    keys.extend(on_the_card(app));
    keys.extend(with_its_run(app));
    keys.push(hint::way_out(app, ITS_CARDS));
    keys
}

/// What stops here, and what holds the lit card's work.
fn on_the_card(app: &App) -> impl Iterator<Item = Hint> {
    let stops = app.to_stop().map(|stops| hint::stop(app, stops.does()));
    let hold = app.card_page().and_then(|_| app.board.hold_hint());
    let hold = hold.map(|hold| Hint::new("space", hold.hint()).going(Goes::Next));
    stops.into_iter().chain(hold)
}

/// The keys that show more of a card's run.
fn with_its_run(app: &App) -> impl Iterator<Item = Hint> {
    let card = app.card_page();
    // Until a run has started there's nothing `v` opens but labels.
    let shows = card.and_then(|card| {
        if app.has_started(card) {
            Some("steps")
        } else {
            view::cuts_labels(app).then_some("details")
        }
    });
    let shows = shows.map(|what| Hint::new("v", what));
    let run = card.and_then(|_| app.board.run_of());
    let run = run.map(|_| Hint::new("o", "open run"));
    let both = shows.into_iter().chain(run);
    both.map(|hint| hint.going(Goes::Next))
}

impl Stops {
    /// What `^c` does then, beside a list.
    fn does(&self) -> &'static str {
        match self {
            Self::Run(_) => "stop",
            Self::RollCall(_) => "stop reading",
            Self::ComingIn(_) => hint::TAKE_BACK,
        }
    }
}

#[cfg(test)]
mod tests;
