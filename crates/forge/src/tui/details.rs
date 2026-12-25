//! The details switch (spec §17.1 "Overview first", ADR 27): for each
//! screen that has one, whether it shows the machinery under the work
//! (each step, run and step numbers, paths, tokens) or folds it away.
//! Every such screen starts with its details off; `v` in a screen's list
//! switches that screen's, `/details` those of the chat you're in, where keys
//! type, and the Settings screen any one's. The factory page has no switch: it
//! is where you go for the machinery, so it always shows it, and Waiting never
//! folds what waits on you. What a screen folds is its view's to decide,
//! not this module's; keeping the switches on this Mac is `settings`'.

use super::app::{App, Screen};
use super::commands::{Ran, Refusal};
use super::keys::KeyMode;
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
    /// the Settings screen lists and `tui.toml` keeps. The factory isn't one:
    /// it always shows its details; nor is Waiting: what waits on you never
    /// folds.
    /// The projects' is for a project's page and for cards in columns.
    pub const SCREENS: [Screen; 5] = [
        Screen::Chat,
        Screen::Projects,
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

/// Whether `v` switches details in `mode`: in the lists that take letters
/// (spec §17.3) of the screens that have a switch, and in a card's text. The
/// composer types `v`, so `/details` does it there; the overview, the factory
/// and Waiting have none.
pub fn switched_by_v(mode: KeyMode) -> bool {
    match mode {
        KeyMode::Reading | KeyMode::Within(Screen::Board) => true,
        KeyMode::Within(Screen::Projects) => false,
        KeyMode::Within(screen) => Details::SCREENS.contains(&screen),
        _ => false,
    }
}

impl App {
    /// The switch for what's on show: a project's page and cards in columns
    /// have the projects'.
    pub(super) fn details_here(&self) -> Screen {
        match self.screen {
            Screen::Board => Screen::Projects,
            Screen::Chat if self.project_page().is_some() => Screen::Projects,
            screen => screen,
        }
    }

    /// `v`: show or hide the details of what's on show.
    pub(in crate::tui) fn switch_details(&mut self) {
        self.switch_details_of(self.details_here());
    }

    /// Show or hide `screen`'s details.
    pub(in crate::tui) fn switch_details_of(&mut self, screen: Screen) {
        self.details.switch(screen);
        if matches!(screen, Screen::Chat | Screen::Projects) {
            self.folds.details_switched();
        }
    }
}

/// `/details`: show or hide the details of the chat you're in, and say which
/// it is now.
pub fn command(app: &mut App, args: &[&str]) -> Ran {
    if !args.is_empty() {
        return Err(Refusal::Words);
    }
    app.switch_details();
    app.note(if app.details.shows(app.details_here()) {
        "the chat shows its details · /details hides them"
    } else {
        "the chat shows the work without its details · /details shows them"
    });
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::Details;
    use crate::tui::app::{Focus, Msg, Part, Screen};
    use crate::tui::keys::KeyMode;
    use crate::tui::keys::tests::{press, run, type_text, with_bots};
    use forge_proto::RunStatus;
    use ratatui::crossterm::event::KeyCode;

    #[test]
    fn v_switches_the_details_of_the_list_it_is_pressed_in_and_no_other() {
        let mut app = with_bots();
        assert!(
            (Details::SCREENS.iter()).all(|s| !app.details.shows(*s)),
            "every screen starts with its details off"
        );
        app.show(Screen::Files, Focus::Within);
        press(&mut app, KeyCode::Char('v'));
        assert!(app.details.shows(Screen::Files));
        assert!(!app.details.shows(Screen::Memory), "only the files'");
        press(&mut app, KeyCode::Char('v'));
        assert!(!app.details.shows(Screen::Files), "again hides them");

        for screen in [Screen::Files, Screen::Memory] {
            app.show(screen, Focus::Within);
            press(&mut app, KeyCode::Char('v'));
            assert!(app.details.shows(screen), "{screen:?}");
        }
    }

    /// A project's cards are one thing to look at, in its list or in
    /// columns: what you see of them is the same.
    #[test]
    fn a_projects_page_and_its_columns_have_one_switch() {
        let mut app = with_bots();
        app.open("shop");
        app.show(Screen::Chat, Focus::Within);
        press(&mut app, KeyCode::Char('v'));
        assert!(app.details.shows(Screen::Projects));
        assert!(!app.details.shows(Screen::Chat), "the lead's has its own");
        app.show(Screen::Board, Focus::Within);
        press(&mut app, KeyCode::Char('v'));
        assert!(!app.details.shows(Screen::Projects));
    }

    #[test]
    fn only_the_screens_with_details_have_a_switch() {
        assert!(
            !Details::SCREENS.contains(&Screen::Waiting),
            "what waits on you never folds"
        );
        assert!(
            !Details::SCREENS.contains(&Screen::Factory),
            "the runs always show theirs"
        );
        let mut app = with_bots();
        app.show(Screen::Waiting, Focus::Within);
        press(&mut app, KeyCode::Char('v'));
        assert!(!app.details.shows(Screen::Waiting), "v does nothing there");
        for screen in [
            Screen::Chat,
            Screen::Files,
            Screen::Factory,
            Screen::Settings,
            Screen::Waiting,
            Screen::Memory,
        ] {
            assert_eq!(
                super::switched_by_v(KeyMode::Within(screen)),
                Details::SCREENS.contains(&screen),
                "v switches the details a list has, {screen:?}"
            );
        }
        // The overview shows none, though a project's page does.
        assert!(!super::switched_by_v(KeyMode::Within(Screen::Projects)));
        assert!(super::switched_by_v(KeyMode::Within(Screen::Board)));
        assert!(super::switched_by_v(KeyMode::Reading), "a card's text too");
    }

    #[test]
    fn v_changes_nothing_on_the_factory_page_which_always_shows_them() {
        let mut app = with_bots();
        app.update(Msg::Runs(vec![run(1, "all", RunStatus::Completed)]));
        app.open_part(Part::Runs);
        for part in [Part::Overview, Part::Runs, Part::Log] {
            app.factory.part = part;
            let before = (app.details.clone(), app.factory.part, app.run_cursor);
            assert_eq!(press(&mut app, KeyCode::Char('v')), [], "{part:?}");
            assert_eq!(
                (app.details.clone(), app.factory.part, app.run_cursor),
                before,
                "{part:?}"
            );
        }
    }

    #[test]
    fn v_is_a_letter_while_typing_and_nothing_while_navigating() {
        let mut app = with_bots();
        type_text(&mut app, "v");
        assert_eq!(app.composer.text(), "v", "typed");
        assert!(!app.details.shows(Screen::Chat));
        app.show(Screen::Board, Focus::Navigating);
        assert_eq!(press(&mut app, KeyCode::Char('v')), []);
        assert!(!app.details.shows(Screen::Projects), "not from the header");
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
