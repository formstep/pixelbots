//! The details switch (spec §17.1 "Overview first", ADR 27): for each
//! screen, whether it shows the machinery under the work (each step, run
//! and step numbers, paths, tokens, the log) or folds it away. Every
//! screen starts with its details off; `v` in a screen's list switches
//! that screen's, `/details` the chat's, where keys type, and the Settings
//! screen any one's. What a screen folds is its view's to decide, not this
//! module's; keeping the switches on this Mac is `settings`'.

use super::app::{App, Effect, Request, RunsTab, Screen};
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
    /// The screens that have details to show, in the header's order: the
    /// ones the Settings screen lists and `tui.toml` keeps. Waiting isn't
    /// one: what waits on you never folds.
    pub const SCREENS: [Screen; 6] = [
        Screen::Chat,
        Screen::Board,
        Screen::Files,
        Screen::Runs,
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

    /// Hide `screen`'s details if they show, else show them.
    fn switch(&mut self, screen: Screen) {
        if !self.shown.remove(&screen) {
            self.shown.insert(screen);
        }
    }
}

/// Whether `v` in `screen`'s list switches its details: the screens whose
/// list takes letters (spec §17.3) and that have details. The chat's
/// composer types `v`, so `/details` does it there; Waiting has none.
pub fn switched_by_v(screen: Screen) -> bool {
    match screen {
        Screen::Board | Screen::Runs | Screen::Settings | Screen::Files | Screen::Memory => true,
        Screen::Chat | Screen::Waiting => false,
    }
}

impl App {
    /// `v`: show or hide the details of the screen on show.
    pub(in crate::tui) fn switch_details(&mut self) -> Vec<Effect> {
        self.switch_details_of(self.screen)
    }

    /// Show or hide `screen`'s details. The log tab goes with the Runs
    /// screen's details, so hiding them leaves it.
    pub(in crate::tui) fn switch_details_of(&mut self, screen: Screen) -> Vec<Effect> {
        self.details.switch(screen);
        if screen == Screen::Runs && !self.runs_tabs().contains(&self.runs_tab) {
            self.runs_tab = RunsTab::Runs;
            return vec![Effect::Request(Request::LoadRuns)];
        }
        Vec::new()
    }

    /// The Runs screen's tabs as they show: the log only with details on
    /// (spec §17.2).
    pub fn runs_tabs(&self) -> Vec<RunsTab> {
        let log = self.details.shows(Screen::Runs);
        RunsTab::ALL
            .into_iter()
            .filter(|tab| *tab != RunsTab::Log || log)
            .collect()
    }
}

/// `/details`: show or hide the chat's details, and say which it is now.
pub fn command(app: &mut App, args: &[&str]) -> Option<Vec<Effect>> {
    if !args.is_empty() {
        return None;
    }
    app.details.switch(Screen::Chat);
    app.note(if app.details.shows(Screen::Chat) {
        "the chat shows its details · /details hides them"
    } else {
        "the chat shows the work without its details · /details shows them"
    });
    Some(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::Details;
    use crate::tui::app::{Effect, Focus, Msg, Request, RunsTab, Screen};
    use crate::tui::keys::tests::{press, run, type_text, with_bots};
    use forge_proto::RunStatus;
    use ratatui::crossterm::event::KeyCode;

    #[test]
    fn v_switches_the_details_of_the_list_it_is_pressed_in_and_no_other() {
        let mut app = with_bots();
        app.update(Msg::Runs(vec![run(1, "all", RunStatus::Completed)]));
        assert!(
            Screen::ALL.iter().all(|s| !app.details.shows(*s)),
            "every screen starts with its details off"
        );
        app.show(Screen::Runs, Focus::Within);
        press(&mut app, KeyCode::Char('v'));
        assert!(app.details.shows(Screen::Runs));
        assert!(!app.details.shows(Screen::Board), "only the runs'");
        assert_eq!(app.runs_tabs(), RunsTab::ALL, "the log tab shows");
        press(&mut app, KeyCode::Char('v'));
        assert!(!app.details.shows(Screen::Runs), "again hides them");

        for screen in [Screen::Board, Screen::Files] {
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
    fn v_is_a_letter_while_typing_and_nothing_while_navigating() {
        let mut app = with_bots();
        type_text(&mut app, "v");
        assert_eq!(app.composer.text(), "v", "typed");
        assert!(!app.details.shows(Screen::Chat));
        app.show(Screen::Runs, Focus::Navigating);
        assert_eq!(press(&mut app, KeyCode::Char('v')), []);
        assert!(!app.details.shows(Screen::Runs), "not from the header");
    }

    #[test]
    fn hiding_the_runs_details_leaves_the_log_tab_and_tab_skips_it() {
        let mut app = with_bots();
        app.show(Screen::Runs, Focus::Within);
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.runs_tab, RunsTab::Automations);
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.runs_tab, RunsTab::Runs, "no log tab with details off");
        press(&mut app, KeyCode::BackTab);
        assert_eq!(app.runs_tab, RunsTab::Automations);

        press(&mut app, KeyCode::Char('v'));
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.runs_tab, RunsTab::Log);
        assert_eq!(
            press(&mut app, KeyCode::Char('v')),
            [Effect::Request(Request::LoadRuns)]
        );
        assert_eq!(app.runs_tab, RunsTab::Runs, "the log tab went with them");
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
