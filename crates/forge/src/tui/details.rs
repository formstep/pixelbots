//! The details switch (spec §17.1 "Overview first", ADR 27 and 63): whether
//! chats and open cards show what a run did step by step or fold it away.
//! There's one for all of them, off at first: `v` on an open card and
//! `/details` anywhere change the same one. Every other page shows what's
//! useful, always, and what an ask must show never depends on the switch.
//! What's folded is the view's to decide, not this module's; keeping the
//! switch on this Mac is `settings`'.

use super::app::App;
use super::commands::{Ran, Refusal};

/// How much a chat or a card shows: the work in words, or each step too.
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

impl App {
    /// Show or hide the details, in every chat and on every open card.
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
        Level::Details => "details show in every chat and on every open card · /details hides them",
        Level::Overview => "details are hidden · /details shows them",
    });
    Ok(app.fill_page())
}

#[cfg(test)]
mod tests {
    use super::Level;
    use crate::tui::app::{Focus, Msg, Part, Screen};
    use crate::tui::keys::KeyMode;
    use crate::tui::keys::mode::fixtures::FIXTURES;
    use crate::tui::keys::tests::{hint_line, press, run, type_text, with_bots};
    use crate::tui::view::tests::screen;
    use forge_proto::RunStatus;
    use ratatui::crossterm::event::KeyCode;
    use std::collections::HashSet;

    #[test]
    fn v_on_an_open_card_switches_them_there_and_in_the_chats() {
        let mut app = crate::tui::keys::project::tests::on_board();
        assert_eq!(app.details, Level::Overview, "off at first");
        press(&mut app, KeyCode::Enter);
        assert_eq!((app.screen, app.focus()), (Screen::Card, Focus::Within));
        press(&mut app, KeyCode::Char('v'));
        assert!(app.details.shown());
        app.show(Screen::Chat, Focus::Typing);
        assert!(app.details.shown(), "the chat's too");
        app.show(Screen::Card, Focus::Within);
        press(&mut app, KeyCode::Char('v'));
        assert!(!app.details.shown(), "again hides them");
    }

    /// `/install`'s own `v` shows its files in full.
    #[test]
    fn v_switches_nothing_and_no_footer_names_it_but_on_an_open_card() {
        let mut met = HashSet::new();
        for (name, fixture) in FIXTURES {
            let mut app = fixture();
            let within = app.focus_mode() == KeyMode::Within(Screen::Card);
            let asks = matches!(app.key_mode(), KeyMode::Card { .. });
            let on_card = within && (asks || app.key_mode() == app.focus_mode());
            if app.key_mode() == app.focus_mode() {
                met.insert(app.screen);
                let named = hint_line(&app).contains("v details");
                assert_eq!(named, on_card, "{name}: {}", hint_line(&app));
            }
            press(&mut app, KeyCode::Char('v'));
            assert_eq!(app.details.shown(), on_card, "{name}");
        }
        for screen in [
            Screen::Project,
            Screen::ProjectFiles,
            Screen::About,
            Screen::Knowledge,
            Screen::Factory,
            Screen::Settings,
            Screen::Waiting,
            Screen::Work,
            Screen::Memory,
        ] {
            assert!(met.contains(&screen), "no fixture shows {screen:?}");
        }
    }

    /// A fact can't go behind the switch again unnoticed.
    #[test]
    fn a_page_without_steps_is_the_same_with_the_details_switched() {
        let pages = FIXTURES.iter().map(|(name, fixture)| (name, fixture()));
        let without_steps =
            pages.filter(|(_, app)| !matches!(app.screen, Screen::Chat | Screen::Card));
        for (name, mut app) in without_steps {
            // With the text under its list, and beside it.
            for (width, height) in [(80, 24), (164, 50)] {
                app.update(Msg::Resized { width, height });
                let shown = screen(&app, width, height);
                app.switch_details();
                let switched = screen(&app, width, height);
                assert_eq!(switched, shown, "{name}, {width}×{height}");
            }
        }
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
            (
                true,
                "details show in every chat and on every open card · /details hides them",
            ),
            (false, "details are hidden · /details shows them"),
        ] {
            type_text(&mut app, "/details");
            press(&mut app, KeyCode::Enter);
            assert_eq!(app.details.shown(), shown);
            assert_eq!(app.entries().last().unwrap().text, says);
        }
    }
}
