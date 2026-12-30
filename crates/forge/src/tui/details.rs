//! The details switch (spec §17.1 "Overview first", ADR 27): whether every
//! screen shows the machinery under the work (each step, run and step
//! numbers, ids, paths, tokens) or folds it away. There's one for all of
//! them, off at first: `v` in any list, `/details` in a chat, where keys
//! type, and a line in Settings change the same one. The factory page is
//! where you go for the machinery, so it always shows it and `v` does nothing
//! there, and what an ask must show never depends on it. What a screen folds
//! is its view's to decide, not this module's; keeping the switch on this Mac
//! is `settings`'.

use super::app::{App, Screen};
use super::commands::{Ran, Refusal};
use super::keys::KeyMode;

/// How much a screen shows: the work in words, or its machinery too.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    #[default]
    Overview,
    Details,
}

impl Level {
    /// Whether the details show.
    pub fn shown(self) -> bool {
        self == Self::Details
    }

    fn other(self) -> Self {
        match self {
            Self::Overview => Self::Details,
            Self::Details => Self::Overview,
        }
    }
}

/// Whether `v` switches details in `mode`: on every page and from the
/// places beside it (spec §17.3), but on a chat, whose letters are for
/// writing, and on the factory's, which always shows them.
pub fn switched_by_v(mode: KeyMode) -> bool {
    match mode {
        KeyMode::Within(screen) | KeyMode::Navigating(screen) => !matches!(
            screen,
            Screen::Factory | Screen::Chat | Screen::ProjectFiles
        ),
        _ => false,
    }
}

impl App {
    /// Show or hide the details, on every screen.
    pub(in crate::tui) fn switch_details(&mut self) {
        self.details = self.details.other();
    }
}

/// `/details`: show or hide the details, and say which it is now.
pub fn command(app: &mut App, args: &[&str]) -> Ran {
    if !args.is_empty() {
        return Err(Refusal::Words);
    }
    app.switch_details();
    app.note(match app.details {
        Level::Details => "details show on every screen · /details hides them",
        Level::Overview => "details are hidden · /details shows them",
    });
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::Level;
    use crate::tui::app::{Focus, Msg, Part, Screen};
    use crate::tui::keys::tests::{press, run, type_text, with_bots};
    use forge_proto::RunStatus;
    use ratatui::crossterm::event::KeyCode;

    #[test]
    fn v_in_any_list_switches_the_details_of_every_screen() {
        for screen in [
            Screen::Project,
            Screen::Work,
            Screen::Knowledge,
            Screen::Settings,
            Screen::Waiting,
            Screen::Memory,
        ] {
            let mut app = with_bots();
            assert_eq!(app.details, Level::Overview, "off at first");
            app.show(screen, Focus::Within);
            press(&mut app, KeyCode::Char('v'));
            assert!(app.details.shown(), "{screen:?}");
            app.show(Screen::Chat, Focus::Typing);
            assert!(app.details.shown(), "{screen:?}: the chat's too");
            app.show(screen, Focus::Within);
            press(&mut app, KeyCode::Char('v'));
            assert!(!app.details.shown(), "{screen:?}: again hides them");
        }
    }

    #[test]
    fn v_switches_them_on_a_projects_page_and_on_its_cards() {
        let mut app = crate::tui::keys::project::tests::on_board();
        press(&mut app, KeyCode::Char('v'));
        assert!(app.details.shown());
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.screen, Screen::Card);
        press(&mut app, KeyCode::Char('v'));
        assert!(!app.details.shown());
    }

    #[test]
    fn v_changes_nothing_on_the_factory_page_which_always_shows_them() {
        let mut app = with_bots();
        app.update(Msg::Runs(vec![run(1, "all", RunStatus::Completed)]));
        app.open_part(Part::Runs);
        for part in [Part::Overview, Part::Runs, Part::Log] {
            app.factory.part = part;
            let before = (app.details, app.factory.part, app.run_cursor);
            assert_eq!(press(&mut app, KeyCode::Char('v')), [], "{part:?}");
            assert_eq!(
                (app.details, app.factory.part, app.run_cursor),
                before,
                "{part:?}"
            );
        }
    }

    #[test]
    fn v_is_a_letter_in_a_prompt_and_nothing_beside_the_page() {
        let mut app = with_bots();
        type_text(&mut app, "v");
        assert_eq!(app.composer.text(), "v", "typed");
        assert!(!app.details.shown());
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('v'));
        assert_eq!(app.composer.text(), "v");
        assert!(!app.details.shown());
    }

    #[test]
    fn slash_details_switches_them_from_a_chat_and_says_so() {
        let mut app = with_bots();
        for (shown, says) in [
            (true, "details show on every screen · /details hides them"),
            (false, "details are hidden · /details shows them"),
        ] {
            type_text(&mut app, "/details");
            press(&mut app, KeyCode::Enter);
            assert_eq!(app.details.shown(), shown);
            assert_eq!(app.entries().last().unwrap().text, says);
        }
    }
}
