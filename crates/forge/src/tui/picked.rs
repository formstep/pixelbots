//! What's picked (spec §17.2): the lead's chat or one project. The sidebar
//! lists the projects, and the bots it lists are those of what's picked. A bot's own chat is opened over it: what you came from stays
//! picked.
//!
//! The board shows what's picked in the chat: a project's cards, or every
//! project's with the lead's chat picked. `p` steps through the boards
//! there: a project's is picked in the chat too, `all` picks nothing there,
//! as it's a view and no place. With one project there's one board.
//!
//! A project nobody has used for a while is quiet, as forged says: it's
//! listed only while it's picked, and the overview (`overview`) has the
//! others.

use super::app::{App, Effect, board};
use forge_proto::{ALL, LEAD_CHAT, ProjectInfo};

impl App {
    /// The lead's chat, or the picked project's name.
    pub fn picked(&self) -> &str {
        &self.picked
    }

    /// Whether the sidebar lists `project`, and not only the overview.
    pub(super) fn lists(&self, project: &ProjectInfo) -> bool {
        !project.quiet || project.name == self.picked()
    }

    /// The projects the sidebar lists, in its order.
    pub fn listed_projects(&self) -> impl Iterator<Item = &ProjectInfo> {
        let projects = self.projects.list.iter();
        projects.filter(|project| self.lists(project))
    }

    /// The boards there are: every project's cards, then each project's that
    /// the sidebar lists.
    pub fn boards(&self) -> Vec<&str> {
        let projects = self.listed_projects().map(|project| project.name.as_str());
        std::iter::once(ALL).chain(projects).collect()
    }

    /// Where the board shown is among them, from one, and how many there
    /// are; none while the projects aren't loaded.
    pub fn board_among(&self) -> Option<(usize, usize)> {
        let boards = self.boards();
        let at = boards.iter().position(|name| *name == self.board.picked)?;
        Some((at + 1, boards.len()))
    }

    /// Whether there's more than one board: with one project, every
    /// project's cards are its own.
    pub fn has_other_boards(&self) -> bool {
        self.projects.list.len() > 1
    }

    /// The board of what's picked in the chat.
    pub(super) fn board_of_picked(&self) -> String {
        match self.projects.list.as_slice() {
            [only] => only.name.clone(),
            _ if self.picked == LEAD_CHAT => ALL.into(),
            _ => self.picked.clone(),
        }
    }

    /// Show the board of what's picked, if another one is shown.
    pub(super) fn show_board_of_picked(&mut self) -> Vec<Effect> {
        let picked = self.board_of_picked();
        board(self.board.show(&picked))
    }

    /// `p` and `P` on the board: the board `by` further, around the ends.
    pub(super) fn step_board(&mut self, by: isize) -> Vec<Effect> {
        if !self.has_other_boards() {
            return Vec::new();
        }
        let boards = self.boards();
        let at = boards.iter().position(|name| *name == self.board.picked);
        let at = at.unwrap_or(0).cast_signed();
        let to = (at + by).rem_euclid(boards.len().cast_signed());
        let name = boards[to.cast_unsigned()].to_string();
        self.show_board(&name)
    }

    /// Show the board `name`: a project's, which is picked in the chat too,
    /// or every project's.
    pub(super) fn show_board(&mut self, name: &str) -> Vec<Effect> {
        if name == ALL {
            board(self.board.show(ALL))
        } else {
            self.open(name)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::{Msg, Request, Screen};
    use crate::tui::board::BoardCall;
    use crate::tui::keys::board::tests::on_board;
    use crate::tui::keys::tests::{ctrl, press, with_bots};
    use crate::tui::projects::tests::{listed, project, shop};
    use ratatui::crossterm::event::KeyCode;

    /// `shop`, `web` and `docs`, which is `quiet` or not.
    fn three(quiet: bool) -> Msg {
        let docs = ProjectInfo {
            quiet,
            ..project("docs", &[])
        };
        listed(vec![docs, shop(&["developer"]), project("web", &[])])
    }

    fn loads(project: &str) -> [Effect; 2] {
        let history = Request::LoadHistory(project.into());
        [Request::Board(BoardCall::Load(project.into())), history].map(Effect::Request)
    }

    /// A project's board is picked in the chat too, and every project's
    /// leaves the chat where it is.
    #[test]
    fn p_on_the_board_shows_the_next_one_and_a_projects_picks_it_in_the_chat() {
        let mut app = on_board();
        app.update(three(false));
        for (key, shown, picked) in [
            ('p', "web", "web"),
            ('p', "docs", "docs"),
            ('p', "all", "docs"),
            ('p', "shop", "shop"),
            ('P', "all", "shop"),
            ('P', "docs", "docs"),
        ] {
            press(&mut app, KeyCode::Char(key));
            assert_eq!((app.screen, &*app.board.picked), (Screen::Board, shown));
            assert_eq!((app.picked(), app.current.as_str()), (picked, picked));
        }
        let effects = press(&mut app, KeyCode::Char('P'));
        for load in loads("web") {
            // Read before, a chat isn't read again.
            let once = usize::from(!matches!(
                load,
                Effect::Request(Request::LoadHistory(_)) if app.logs.contains_key("web")
            ));
            let times = effects.iter().filter(|e| **e == load).count();
            assert_eq!(times, once, "{load:?} in {effects:?}");
        }
    }

    #[test]
    fn a_project_opened_in_the_chat_is_the_boards_too_and_a_bots_chat_keeps_it() {
        let mut app = with_bots();
        app.board.visit();
        app.update(three(false));
        assert_eq!((app.picked(), &*app.board.picked), (LEAD_CHAT, ALL));
        let effects = ctrl(&mut app, 'j');
        for load in loads("shop") {
            assert!(effects.contains(&load), "{load:?} in {effects:?}");
        }
        assert_eq!(app.picked(), "shop");
        app.open("@developer");
        assert_eq!((app.picked(), app.current.as_str()), ("shop", "@developer"));
        // Back in what was picked all along, its board is there.
        let effects = app.open("shop");
        assert!(
            !effects.contains(&loads("shop")[0]),
            "already here: {effects:?}"
        );
        app.open(LEAD_CHAT);
        assert_eq!((app.picked(), &*app.board.picked), (LEAD_CHAT, ALL));
    }

    /// One that gets quiet while you're in it stays until you leave.
    #[test]
    fn a_quiet_project_is_passed_over_unless_its_picked() {
        let mut app = with_bots();
        app.update(three(true));
        let names = |app: &App| -> Vec<String> {
            let listed = app.listed_projects();
            listed.map(|project| project.name.clone()).collect()
        };
        assert_eq!(names(&app), ["shop", "web"]);
        app.open("docs");
        assert_eq!(names(&app), ["shop", "web", "docs"]);
        assert_eq!(app.board_among(), Some((4, 4)));
        app.open("web");
        assert_eq!(names(&app), ["shop", "web"]);
        app.update(three(false));
        assert_eq!(names(&app), ["shop", "web", "docs"], "it woke");
    }

    /// With one project there's one board, whatever is picked in the chat,
    /// and a second one brings `all`.
    #[test]
    fn the_only_projects_board_is_the_one_there_is() {
        let mut app = with_bots();
        app.board.visit();
        app.open(LEAD_CHAT);
        assert_eq!((app.picked(), &*app.board.picked), (LEAD_CHAT, "shop"));
        assert!(!app.has_other_boards());
        app.screen = Screen::Board;
        assert_eq!(press(&mut app, KeyCode::Char('p')), []);
        app.open("shop");
        assert_eq!(app.board.picked, "shop");

        app.open(LEAD_CHAT);
        let effects = app.update(three(false));
        assert_eq!(app.board.picked, ALL);
        let load = Request::Board(BoardCall::Load(ALL.into()));
        assert!(effects.contains(&Effect::Request(load)), "{effects:?}");
        // Listed again, the board you went to stays.
        app.open("web");
        app.show_board(ALL);
        app.update(three(false));
        assert_eq!((app.picked(), &*app.board.picked), ("web", ALL));
    }
}
