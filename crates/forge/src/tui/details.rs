//! The details switch (spec §17.1 "Overview first", ADR 27): for each
//! screen that has one, whether it shows the machinery under the work
//! (each step, run and step numbers, paths, tokens) or folds it away.
//! Every such screen starts with its details off; `v` in a screen's list
//! switches that screen's, `/details` the chat's, where keys type, and the
//! Settings screen any one's. The Runs screen has no switch: it is where
//! you go for the machinery, so it always shows it, and Waiting never
//! folds what waits on you. What a screen folds is its view's to decide,
//! not this module's; keeping the switches on this Mac is `settings`'.

use super::app::{App, Screen};
use super::commands::{Ran, Refusal};
use super::view;
use std::collections::HashSet;

/// Which screens show their details now.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Details {
    shown: HashSet<Screen>,
}

impl FromIterator<Screen> for Details {
    fn from_iter<I: IntoIterator<Item = Screen>>(iter: I) -> Self {
        Self {
            shown: iter.into_iter().collect(),
        }
    }
}

/// How much a screen shows: the work in words, or its machinery too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Overview,
    Details,
}

impl Details {
    /// The screens whose details switch, in the header's order: the ones
    /// the Settings screen lists and `tui.toml` keeps. Runs isn't one: it
    /// always shows its details; nor is Waiting: what waits on you never
    /// folds.
    pub const SCREENS: [Screen; 5] = [
        Screen::Chat,
        Screen::Board,
        Screen::Files,
        Screen::Settings,
        Screen::Memory,
    ];

    pub fn shows(&self, screen: Screen) -> bool {
        self.shown.contains(&screen)
    }

    /// [`Details::shows`] as a [`Level`], for views that pass it down.
    pub fn level(&self, screen: Screen) -> Level {
        if self.shows(screen) {
            Level::Details
        } else {
            Level::Overview
        }
    }

    /// Hide `screen`'s details if they show, else show them; a screen
    /// without a switch stays as it is.
    fn switch(&mut self, screen: Screen) {
        if Self::SCREENS.contains(&screen) && !self.shown.remove(&screen) {
            self.shown.insert(screen);
        }
    }
}

/// Whether `v` in `screen`'s list switches its details: the screens whose
/// list takes letters (spec §17.3) and that have a switch. The chat's
/// composer types `v`, so `/details` does it there; Runs and Waiting have
/// none.
pub fn switched_by_v(screen: Screen) -> bool {
    match screen {
        Screen::Board | Screen::Settings | Screen::Files | Screen::Memory => true,
        Screen::Chat | Screen::Runs | Screen::Waiting => false,
    }
}

impl App {
    /// `v`: show or hide the details of the screen on show.
    pub(in crate::tui) fn switch_details(&mut self) {
        self.switch_details_of(self.screen);
    }

    /// Show the steps of run `run` under the line that counts them in the
    /// chat, or fold them away again: the details of that run alone. The
    /// line stays where it is on screen.
    pub(in crate::tui) fn open_steps(&mut self, run: String) {
        self.place = view::held_place(self);
        if !self.opened.remove(&run) {
            self.opened.insert(run);
        }
        self.place = view::scroll_chat(self, 0).place;
    }

    /// Show or hide `screen`'s details.
    pub(in crate::tui) fn switch_details_of(&mut self, screen: Screen) {
        self.details.switch(screen);
    }
}

/// `/details`: show or hide the chat's details, and say which it is now.
pub fn command(app: &mut App, args: &[&str]) -> Ran {
    if !args.is_empty() {
        return Err(Refusal::Words);
    }
    app.details.switch(Screen::Chat);
    app.note(if app.details.shows(Screen::Chat) {
        "the chat shows its details · /details hides them"
    } else {
        "the chat shows the work without its details · /details shows them"
    });
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::Details;
    use crate::tui::app::{Focus, Msg, RunsTab, Screen};
    use crate::tui::keys::tests::{press, run, type_text, with_bots};
    use forge_proto::RunStatus;
    use ratatui::crossterm::event::KeyCode;

    #[test]
    fn v_switches_the_details_of_the_list_it_is_pressed_in_and_no_other() {
        let mut app = with_bots();
        assert!(
            Screen::ALL.iter().all(|s| !app.details.shows(*s)),
            "every screen starts with its details off"
        );
        app.show(Screen::Board, Focus::Within);
        press(&mut app, KeyCode::Char('v'));
        assert!(app.details.shows(Screen::Board));
        assert!(!app.details.shows(Screen::Files), "only the board's");
        press(&mut app, KeyCode::Char('v'));
        assert!(!app.details.shows(Screen::Board), "again hides them");

        for screen in [Screen::Board, Screen::Files, Screen::Memory] {
            app.show(screen, Focus::Within);
            press(&mut app, KeyCode::Char('v'));
            assert!(app.details.shows(screen), "{screen:?}");
        }
    }

    #[test]
    fn only_the_screens_with_details_have_a_switch() {
        assert!(
            !Details::SCREENS.contains(&Screen::Waiting),
            "what waits on you never folds"
        );
        assert!(
            !Details::SCREENS.contains(&Screen::Runs),
            "the runs always show theirs"
        );
        let mut app = with_bots();
        app.show(Screen::Waiting, Focus::Within);
        press(&mut app, KeyCode::Char('v'));
        assert!(!app.details.shows(Screen::Waiting), "v does nothing there");
        for screen in Screen::ALL
            .into_iter()
            .chain([Screen::Waiting, Screen::Memory])
        {
            assert_eq!(
                super::switched_by_v(screen),
                screen != Screen::Chat && Details::SCREENS.contains(&screen),
                "v switches the details a list has, {screen:?}"
            );
        }
    }

    #[test]
    fn v_changes_nothing_on_the_runs_screen_whose_tabs_all_show() {
        let mut app = with_bots();
        app.update(Msg::Runs(vec![run(1, "all", RunStatus::Completed)]));
        app.show(Screen::Runs, Focus::Within);
        for tab in RunsTab::ALL {
            app.runs_tab = tab;
            let before = (app.details.clone(), app.runs_tab, app.run_cursor);
            assert_eq!(press(&mut app, KeyCode::Char('v')), [], "{tab:?}");
            assert_eq!(
                (app.details.clone(), app.runs_tab, app.run_cursor),
                before,
                "{tab:?}"
            );
        }
        app.runs_tab = RunsTab::Runs;
        press(&mut app, KeyCode::Right);
        assert_eq!(app.runs_tab, RunsTab::Automations);
        press(&mut app, KeyCode::Right);
        assert_eq!(app.runs_tab, RunsTab::Log, "with no details to switch on");
        press(&mut app, KeyCode::Right);
        assert_eq!(app.runs_tab, RunsTab::Log, "none past the end");
        press(&mut app, KeyCode::Left);
        assert_eq!(app.runs_tab, RunsTab::Automations);
    }

    #[test]
    fn v_is_a_letter_while_typing_and_nothing_while_navigating() {
        let mut app = with_bots();
        type_text(&mut app, "v");
        assert_eq!(app.composer.text(), "v", "typed");
        assert!(!app.details.shows(Screen::Chat));
        app.show(Screen::Board, Focus::Navigating);
        assert_eq!(press(&mut app, KeyCode::Char('v')), []);
        assert!(!app.details.shows(Screen::Board), "not from the header");
    }

    #[test]
    fn slash_details_switches_the_chats_and_says_so() {
        let mut app = with_bots();
        type_text(&mut app, "/details");
        press(&mut app, KeyCode::Enter);
        assert!(app.details.shows(Screen::Chat));
        assert_eq!(
            app.entries().last().unwrap().text,
            "the chat shows its details · /details hides them"
        );
        type_text(&mut app, "/details");
        press(&mut app, KeyCode::Enter);
        assert!(!app.details.shows(Screen::Chat));
    }
}
