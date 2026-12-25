//! What's picked (spec §17.2): `#all` or one project, and it's the same one
//! in the chat and on the board. The sidebar lists what there is to pick,
//! `p` steps through it on the board, and the bots the sidebar lists are
//! those of what's picked. A bot's own chat is opened over it: what you came
//! from stays picked.
//!
//! A project nobody has used for a while is quiet, as forged says: it's
//! listed only while it's picked, and the page of the quiet ones
//! (`quiet`) has the others.

use super::app::{App, Effect};
use forge_proto::{ALL, ProjectInfo};

impl App {
    /// `all`, or the picked project's name.
    pub fn picked(&self) -> &str {
        &self.board.picked
    }

    /// Whether the sidebar lists `project`, and not only the page of the
    /// quiet ones.
    pub(super) fn lists(&self, project: &ProjectInfo) -> bool {
        !project.quiet || project.name == self.picked()
    }

    /// The projects the sidebar lists, in its order.
    pub fn listed_projects(&self) -> impl Iterator<Item = &ProjectInfo> {
        let projects = self.projects.list.iter();
        projects.filter(|project| self.lists(project))
    }

    /// Everything there is to pick, in the sidebar's order: `all`, then the
    /// projects it lists.
    pub fn places(&self) -> Vec<&str> {
        let projects = self.listed_projects().map(|project| project.name.as_str());
        std::iter::once(ALL).chain(projects).collect()
    }

    /// Where what's picked is among them, from one, and how many there are;
    /// none while the projects aren't loaded.
    pub fn picked_place(&self) -> Option<(usize, usize)> {
        let places = self.places();
        let at = places.iter().position(|place| *place == self.picked())?;
        Some((at + 1, places.len()))
    }

    /// Whether there's something else to pick.
    pub fn has_other_places(&self) -> bool {
        self.places().iter().any(|place| *place != self.picked())
    }

    /// `p` and `P` on the board: pick what's `by` further, around the ends,
    /// in the chat too.
    pub(super) fn step_place(&mut self, by: isize) -> Vec<Effect> {
        if !self.has_other_places() {
            return Vec::new();
        }
        let places = self.places();
        let at = places.iter().position(|place| *place == self.picked());
        let at = at.unwrap_or(0).cast_signed();
        let to = (at + by).rem_euclid(places.len().cast_signed());
        let place = places[to.cast_unsigned()].to_string();
        self.open(&place)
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

    #[test]
    fn p_on_the_board_picks_the_next_project_and_the_chat_shows_it() {
        let mut app = on_board();
        app.update(three(false));
        for (key, picked) in [('p', "web"), ('p', "docs"), ('p', "all"), ('P', "docs")] {
            press(&mut app, KeyCode::Char(key));
            assert_eq!(app.screen, Screen::Board);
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
        assert_eq!(app.picked(), "all");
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
    }

    /// One that gets quiet while you're in it stays until you leave.
    #[test]
    fn a_quiet_project_is_passed_over_unless_its_picked() {
        let mut app = with_bots();
        app.update(three(true));
        assert_eq!(app.places(), ["all", "shop", "web"]);
        app.open("docs");
        assert_eq!(app.places(), ["all", "shop", "web", "docs"]);
        assert_eq!(app.picked_place(), Some((4, 4)));
        app.open("web");
        assert_eq!(app.places(), ["all", "shop", "web"]);
        app.update(three(false));
        assert_eq!(app.places(), ["all", "shop", "web", "docs"], "it woke");
    }

    #[test]
    fn with_no_project_there_is_nothing_else_to_pick() {
        let mut app = on_board();
        app.open("all");
        app.update(listed(Vec::new()));
        assert!(!app.has_other_places());
        assert_eq!(press(&mut app, KeyCode::Char('p')), []);
    }
}
