//! What's picked (spec §17.2): the lead's chat or one project. A bot's own
//! chat is opened over it: what you came from stays picked.
//!
//! The cards the TUI has loaded are the picked project's, or every project's
//! with the lead's chat picked, where any card can be named. With one project
//! they are the same.

use super::app::{App, Effect, board};
use forge_proto::{ALL, LEAD_CHAT};

impl App {
    /// The lead's chat, or the picked project's name.
    pub fn picked(&self) -> &str {
        &self.picked
    }

    /// The board of what's picked.
    pub(super) fn board_of_picked(&self) -> String {
        match self.projects.list.as_slice() {
            [only] => only.name.clone(),
            _ if self.picked == LEAD_CHAT => ALL.into(),
            _ => self.picked.clone(),
        }
    }

    /// Load the board of what's picked, if another one is loaded; the card
    /// that was open keeps its place.
    pub(super) fn show_board_of_picked(&mut self) -> Vec<Effect> {
        let picked = self.board_of_picked();
        if self.board.picked != picked {
            self.leave_card();
        }
        board(self.board.show(&picked))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::{Msg, Request};
    use crate::tui::board::BoardCall;
    use crate::tui::keys::tests::with_bots;
    use crate::tui::projects::tests::{listed, project, shop};

    fn two() -> Msg {
        listed(vec![shop(&["developer"]), project("web", &[])])
    }

    fn load(project: &str) -> Effect {
        Effect::Request(Request::Board(BoardCall::Load(project.into())))
    }

    #[test]
    fn the_cards_are_the_open_projects_and_a_bots_chat_keeps_them() {
        let mut app = with_bots();
        app.board.visit();
        app.update(two());
        assert_eq!((app.picked(), &*app.board.picked), (LEAD_CHAT, ALL));
        let effects = app.go_to_project("shop");
        assert!(effects.contains(&load("shop")), "{effects:?}");
        assert_eq!(app.picked(), "shop");
        app.open("@developer");
        assert_eq!((app.picked(), app.current.as_str()), ("shop", "@developer"));
        // Back in what was picked all along, its cards are there.
        let effects = app.open("shop");
        assert!(!effects.contains(&load("shop")), "{effects:?}");
        app.open(LEAD_CHAT);
        assert_eq!((app.picked(), &*app.board.picked), (LEAD_CHAT, ALL));
    }

    /// With one project there's one board, whatever is picked, and a second
    /// one brings `all`.
    #[test]
    fn the_only_projects_board_is_the_one_there_is() {
        let mut app = with_bots();
        app.board.visit();
        app.open(LEAD_CHAT);
        assert_eq!((app.picked(), &*app.board.picked), (LEAD_CHAT, "shop"));
        let effects = app.update(two());
        assert_eq!(app.board.picked, ALL);
        assert!(effects.contains(&load(ALL)), "{effects:?}");
        app.open("web");
        app.update(two());
        assert_eq!((app.picked(), &*app.board.picked), ("web", "web"));
    }
}
