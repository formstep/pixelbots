//! The sidebar's rows and how you go through them (spec §17.2): the lead,
//! what waits on you, the projects, the page of the quiet ones, then the
//! other bots of what's picked. It has two lists, the projects and the bots,
//! and the wheel turns each by itself. Where there's no room for a sidebar
//! the arrows go through the same rows.

use super::app::{App, Effect, Focus, Screen};
use forge_proto::{BotInfo, LEAD_CHAT};

/// A row the arrows stop at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Waiting,
    /// The lead's chat, a project by its name, or `@bot` for another bot's.
    Chat(String),
    /// The page of the quiet projects.
    Quiet,
}

/// One of its two lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Projects,
    Bots,
}

/// The first row of each list in view, once you turned the wheel over it;
/// until then it follows the open chat.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Turned {
    projects: Option<usize>,
    bots: Option<usize>,
}

impl Turned {
    pub fn of(self, side: Side) -> Option<usize> {
        match side {
            Side::Projects => self.projects,
            Side::Bots => self.bots,
        }
    }

    pub fn to(&mut self, side: Side, from: usize) {
        match side {
            Side::Projects => self.projects = Some(from),
            Side::Bots => self.bots = Some(from),
        }
    }
}

impl App {
    /// The bots of what's picked but the lead, which has the first row: a
    /// project's own, or with the lead's chat every one.
    pub fn listed_bots(&self) -> Vec<&BotInfo> {
        let members = self.members_of(self.picked());
        let is_in = |bot: &&BotInfo| members.as_ref().is_none_or(|ids| ids.contains(&bot.id));
        let leads = |bot: &&BotInfo| self.lead() == Some(bot.id.as_str());
        let bots = self.bots.iter();
        bots.filter(|bot| is_in(bot) && !leads(bot)).collect()
    }

    /// The chats the sidebar lists, in its order.
    pub fn sidebar_rows(&self) -> Vec<String> {
        let places = self.places().into_iter().map(String::from);
        let bots = self.listed_bots();
        let bots = bots.iter().map(|bot| format!("@{}", bot.id));
        places.chain(bots).collect()
    }

    /// Every row the arrows stop at, from the top.
    fn side_rows(&self) -> Vec<Row> {
        let mut rows: Vec<Row> = self.sidebar_rows().into_iter().map(Row::Chat).collect();
        rows.insert(1, Row::Waiting);
        if self.quiet_projects().next().is_some() {
            rows.insert(1 + self.places().len(), Row::Quiet);
        }
        rows
    }

    /// The row that's open: the open chat's, unless Waiting or the page of
    /// the quiet projects is over it.
    pub fn side_row(&self) -> Row {
        match self.screen {
            Screen::Waiting => Row::Waiting,
            Screen::Quiet => Row::Quiet,
            _ => Row::Chat(self.current.clone()),
        }
    }

    /// Where the open row is among `rows`; what's picked stands in for a
    /// bot that isn't listed.
    fn side_at(&self, rows: &[Row]) -> usize {
        let at = |row: &Row| rows.iter().position(|r| r == row);
        let picked = || at(&Row::Chat(self.picked().into()));
        at(&self.side_row()).or_else(picked).unwrap_or(0)
    }

    /// `↑` and `↓` while you navigate: open the row `by` further, and none
    /// past the ends.
    pub(super) fn step_side(&mut self, by: isize) -> Vec<Effect> {
        let rows = self.side_rows();
        let to = self.side_at(&rows).saturating_add_signed(by);
        match rows.get(to) {
            Some(row) if *row != self.side_row() => self.go_to_row(row, Focus::Navigating),
            _ => Vec::new(),
        }
    }

    /// `^j`/`^k` from any screen: the next or previous chat, around the
    /// ends. From Waiting and the quiet projects' page, which aren't chats,
    /// it's the nearest one that way.
    pub(super) fn step_chat(&mut self, by: isize) -> Vec<Effect> {
        let rows = self.side_rows();
        let len = rows.len().cast_signed();
        let from = self.side_at(&rows).cast_signed();
        let over_a_chat = matches!(self.side_row(), Row::Chat(_));
        let mut ahead = (1..len).map(|n| from + by * n);
        let to = ahead.find_map(|at| {
            let at = if over_a_chat { at.rem_euclid(len) } else { at };
            let row = rows.get(usize::try_from(at).ok()?);
            row.filter(|row| matches!(row, Row::Chat(_)))
        });
        match to {
            Some(row) => self.go_to_row(row, self.focus),
            None => Vec::new(),
        }
    }

    /// Open `row`, with the keys on `focus`.
    fn go_to_row(&mut self, row: &Row, focus: Focus) -> Vec<Effect> {
        match row {
            Row::Waiting => self.go_to_waiting(),
            Row::Quiet => self.go_to_quiet(),
            Row::Chat(name) => self.go_to_chat(name, focus),
        }
    }

    /// Show the chat `name`, and open it if it isn't.
    pub(super) fn go_to_chat(&mut self, name: &str, focus: Focus) -> Vec<Effect> {
        let mut effects = self.show(Screen::Chat, focus);
        if name != self.current {
            effects.extend(self.open(name));
        }
        effects
    }

    /// The chat you came from to a page that has nothing to show any more:
    /// the lead's if it's gone.
    pub(super) fn back_to_chat(&mut self) -> Vec<Effect> {
        let gone = !self.current.starts_with('@') && !self.places().contains(&&*self.current);
        let chat = if gone {
            LEAD_CHAT.to_string()
        } else {
            self.current.clone()
        };
        self.go_to_chat(&chat, Focus::Navigating)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::keys::tests::{ctrl, press, with_bots};
    use crate::tui::projects::tests::{listed, project, shop};
    use forge_proto::ProjectInfo;
    use ratatui::crossterm::event::KeyCode;

    /// `shop` with developer, `web` with the lead alone, and `old`, which
    /// is quiet.
    fn app() -> App {
        let mut app = with_bots();
        let old = ProjectInfo {
            quiet: true,
            ..project("old", &[])
        };
        app.update(listed(vec![old, shop(&["developer"]), project("web", &[])]));
        app.focus = Focus::Navigating;
        app
    }

    fn at(app: &App) -> String {
        match app.side_row() {
            Row::Waiting => "waiting".into(),
            Row::Quiet => "quiet".into(),
            Row::Chat(name) => name,
        }
    }

    #[test]
    fn the_arrows_stop_at_every_row_and_no_further() {
        let mut app = app();
        press(&mut app, KeyCode::Up);
        assert_eq!(at(&app), "all", "the lead's is the first");
        for row in ["waiting", "shop", "web", "quiet", "quiet"] {
            press(&mut app, KeyCode::Down);
            assert_eq!(at(&app), row, "the lead alone is in web");
        }
        for row in ["web", "shop", "waiting", "all"] {
            press(&mut app, KeyCode::Up);
            assert_eq!((at(&app), app.focus), (row.into(), Focus::Navigating));
        }
        app.open("shop");
        // It stays picked under its bots.
        for row in ["quiet", "@developer", "@developer"] {
            if row == "quiet" {
                app.go_to_quiet();
            } else {
                press(&mut app, KeyCode::Down);
            }
            assert_eq!((at(&app), app.picked()), (row.into(), "shop"));
        }
    }

    #[test]
    fn ctrl_j_and_k_step_through_the_chats_around_the_ends() {
        let mut app = app();
        for (key, row) in [('j', "shop"), ('j', "web"), ('j', "all")] {
            ctrl(&mut app, key);
            assert_eq!(at(&app), row);
        }
        ctrl(&mut app, 'k');
        assert_eq!(
            at(&app),
            "@developer",
            "with the lead's picked every other bot is listed"
        );
        for (key, row) in [('j', "@developer"), ('k', "web")] {
            app.open("all");
            app.go_to_quiet();
            ctrl(&mut app, key);
            assert_eq!(at(&app), row, "the nearest from the quiet projects");
        }
        for (key, row) in [('k', "all"), ('j', "shop")] {
            app.open("web");
            app.go_to_waiting();
            ctrl(&mut app, key);
            assert_eq!(at(&app), row, "the nearest from what waits");
        }
    }

    /// The bots are those of what's picked without the lead, which has a row
    /// of its own; from the chat of one that isn't among them you go on from
    /// what's picked.
    #[test]
    fn the_bots_listed_are_those_of_whats_picked() {
        let mut app = app();
        let bots = |app: &App| -> Vec<String> {
            app.listed_bots().iter().map(|bot| bot.id.clone()).collect()
        };
        assert_eq!(bots(&app), ["developer"]);
        app.open("shop");
        assert_eq!(bots(&app), ["developer"]);
        app.open("web");
        assert_eq!(bots(&app), [""; 0]);
        app.open("@developer");
        assert_eq!(bots(&app), [""; 0]);
        press(&mut app, KeyCode::Up);
        assert_eq!(at(&app), "shop");
    }
}
