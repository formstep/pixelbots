//! The keys of a project's pages (spec §17.3): of its rows and columns, of a
//! card and of what the project is about. `⏎` goes one in and `esc` one out,
//! on to all projects. A letter that has no use does nothing: no key moves,
//! adds, assigns or edits a card, as you ask a bot for that in the prompt
//! under the page (ADR 38).

use super::hint::{self, Goes, Hint};
use super::stops::Stops;
use crate::tui::app::{App, Effect, Focus, Request};
use crate::tui::page_prompt::Said;
use crate::tui::project::At;
use crate::tui::view;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

impl App {
    /// A key on a project's page.
    pub(super) fn project_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        let on_cards = self.at() == At::Cards;
        if matches!(
            self.page_said(),
            Some(Said::Gone { .. } | Said::FileRemoved)
        ) {
            self.unsay();
        }
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.step_page(-1),
            KeyCode::Down | KeyCode::Char('j') => self.step_page(1),
            KeyCode::Left | KeyCode::Char('h') if on_cards => self.board.step_column(-1),
            KeyCode::Right | KeyCode::Char('l') if on_cards => self.board.step_column(1),
            KeyCode::Left => return self.step_tab(-1),
            KeyCode::Right => return self.step_tab(1),
            KeyCode::Home => self.go_at(At::Chat),
            KeyCode::End => {
                self.go_at(At::Cards);
                self.board.step_card(isize::MAX);
            }
            KeyCode::Enter => return self.open_at(),
            KeyCode::Esc if self.has_overview() => return self.show_overview(),
            _ => {}
        }
        Vec::new()
    }

    /// A key in the text of a card.
    pub(super) fn card_text_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.scroll_chat(-1),
            KeyCode::Down | KeyCode::Char('j') => self.scroll_chat(1),
            KeyCode::Esc => self.back_to_project(),
            // Pauses the card's workflow run, or lets one you paused go on;
            // never one a step paused, which asks you.
            KeyCode::Char(' ') if !self.board.awaiting => self.hold_card(),
            KeyCode::Char('y') => {
                let run = self.may_go_on_here().into_iter();
                run.map(|run| Effect::Request(Request::GoOn(vec![run])))
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// A key in what a project is about.
    pub(super) fn about_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.read_about(-1),
            KeyCode::Down | KeyCode::Char('j') => self.read_about(1),
            KeyCode::Home => self.read_about(isize::MIN),
            KeyCode::End => self.read_about(isize::MAX),
            KeyCode::Left => return self.step_tab(-1),
            KeyCode::Right => return self.step_tab(1),
            KeyCode::Esc => return self.back_to_project(),
            _ => {}
        }
        Vec::new()
    }

    /// A click on the row `at` of a project's page, with the keys on `was`
    /// before it: the keys are there, and clicked again it's `⏎`.
    pub(in crate::tui) fn click_row(&mut self, at: At, was: Focus) -> Vec<Effect> {
        if was == Focus::Within && self.at() == at {
            return self.open_at();
        }
        self.go_at(at);
        Vec::new()
    }

    /// The same on card `number`.
    pub(in crate::tui) fn click_card(&mut self, number: u64, was: Focus) -> Vec<Effect> {
        if was == Focus::Within && self.card_at() == Some(number) {
            return self.open_at();
        }
        self.board.pick(number);
        self.go_at(At::Cards);
        Vec::new()
    }
}

/// The keys of a project's page, by what they're on.
pub(super) fn page_hints(app: &App) -> Vec<Hint> {
    let on_card = app.card_at().is_some();
    let mut keys = if on_card {
        let column = Hint::new("←/→", "column").going(Goes::Next);
        vec![Hint::new("↑/↓", "card"), column]
    } else {
        vec![Hint::new("↑/↓", "pick")]
    };
    keys.push(Hint::new("⏎", "open"));
    keys.push(hint::ask().going(Goes::Next));
    keys.extend(hint::hides(app));
    if app.has_overview() {
        keys.push(hint::way_out(app, "projects"));
    }
    keys.push(if on_card {
        Hint::new("v", "details").going(Goes::Next)
    } else {
        hint::screens().going(Goes::Next)
    });
    keys
}

/// The keys in a card's text: how to move first, where there's more than the
/// screen shows.
pub(super) fn card_hints(app: &App) -> Vec<Hint> {
    let scrolls = view::chat_scrolls(app).then(|| Hint::new("↑/↓", "scroll"));
    let mut keys: Vec<Hint> = scrolls.into_iter().collect();
    keys.push(hint::write());
    keys.extend(hint::hides(app));
    let stops = app.to_stop();
    let may_go_on = app.may_go_on_here();
    keys.extend(may_go_on.map(|_| Hint::new("y", "go on").going(Goes::NextToLast)));
    let does = |stops: Stops| match stops {
        // The other answer to the same question.
        Stops::Run(run) if may_go_on == Some(run) => "stop it",
        stops => stops.does(),
    };
    keys.extend(stops.map(|stops| hint::stop(app, does(stops))));
    let hold = app.board.hold_hint();
    keys.extend(hold.map(|hold| Hint::new("space", hold.hint()).going(Goes::Next)));
    keys.push(Hint::new("v", "details").going(Goes::Next));
    keys.push(hint::way_out(app, "back"));
    keys
}

/// The keys in what a project is about.
pub(super) fn about_hints(app: &App) -> Vec<Hint> {
    let scrolls = (!view::about_reading(app).fits()).then(|| Hint::new("↑/↓", "scroll"));
    let mut keys: Vec<Hint> = scrolls.into_iter().collect();
    keys.extend(hint::prompt(app));
    keys.push(hint::way_out(app, "back"));
    keys.push(hint::screens().going(Goes::Next));
    // The empty prompt names neither here.
    keys.push(Hint::new("/", "commands").going(Goes::Next));
    keys.push(Hint::new("!", "shell").going(Goes::Next));
    keys
}

impl Stops {
    /// What `^c` does then, on a card.
    fn does(&self) -> &'static str {
        match self {
            Self::Run(_) => "stop",
            Self::RollCall(_) => "stop reading",
            Self::ComingIn(_) => hint::TAKE_BACK,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
