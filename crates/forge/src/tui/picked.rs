//! What's picked (spec §17.2): the factory or one project. The cards the TUI
//! has loaded are that project's, or every project's where the factory is
//! picked, as any card can be named there. With one project they are the
//! same.

use super::app::{App, Effect, board};
use forge_proto::{ALL, LEAD_CHAT};

impl App {
    /// The board of what's picked.
    pub(super) fn board_of_picked(&self) -> String {
        match self.projects.list.as_slice() {
            [only] => only.name.clone(),
            _ if self.current == LEAD_CHAT => ALL.into(),
            _ => self.current.clone(),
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
    fn the_cards_are_the_open_projects_and_every_ones_in_the_factory() {
        let mut app = with_bots();
        app.board.visit();
        app.update(two());
        assert_eq!((&*app.current, &*app.board.picked), (LEAD_CHAT, ALL));
        let effects = app.go_to_project("shop");
        assert!(effects.contains(&load("shop")), "{effects:?}");
        assert_eq!((&*app.current, &*app.board.picked), ("shop", "shop"));
        // A bot's page shows the cards of all of them.
        app.go_to_bot("developer", crate::tui::places::View::Work);
        assert_eq!((&*app.current, &*app.board.picked), (LEAD_CHAT, ALL));
    }

    /// With one project there's one board, whatever is picked, and a second
    /// one brings `all`.
    #[test]
    fn the_only_projects_board_is_the_one_there_is() {
        let mut app = with_bots();
        app.board.visit();
        app.open(LEAD_CHAT);
        assert_eq!((&*app.current, &*app.board.picked), (LEAD_CHAT, "shop"));
        let effects = app.update(two());
        assert_eq!(app.board.picked, ALL);
        assert!(effects.contains(&load(ALL)), "{effects:?}");
        app.open("web");
        app.update(two());
        assert_eq!((&*app.current, &*app.board.picked), ("web", "web"));
    }
}
