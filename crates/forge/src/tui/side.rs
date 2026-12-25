//! The sidebar's rows and how you go through them (spec §17.2): what waits
//! on you, `# all` and the projects, the page of the quiet ones, then the
//! bots of what's picked. It has two lists, the projects and the bots, and
//! the wheel turns each by itself. Where there's no room for a sidebar the
//! arrows go through the same rows.

use super::app::{App, Effect, Focus, Screen};
use forge_proto::{ALL, BotInfo};

/// A row the arrows stop at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Waiting,
    /// `all`, a project by its name, or `@bot` for a bot's.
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
    /// The bots of what's picked: a project's own, or with `#all` every
    /// one; the lead first.
    pub fn listed_bots(&self) -> Vec<&BotInfo> {
        let members = self.members_of(self.picked());
        let is_in = |bot: &&BotInfo| members.as_ref().is_none_or(|ids| ids.contains(&bot.id));
        let mut bots: Vec<&BotInfo> = self.bots.iter().filter(is_in).collect();
        bots.sort_by_key(|bot| self.lead() != Some(bot.id.as_str()));
        bots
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
        let mut rows = vec![Row::Waiting];
        rows.extend(self.sidebar_rows().into_iter().map(Row::Chat));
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
        at(&self.side_row()).or_else(picked).unwrap_or(1)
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
    /// `#all` if it's gone.
    pub(super) fn back_to_chat(&mut self) -> Vec<Effect> {
        let gone = !self.current.starts_with('@') && !self.places().contains(&&*self.current);
        let chat = if gone {
            ALL.to_string()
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
        assert_eq!(at(&app), "waiting");
        press(&mut app, KeyCode::Up);
        assert_eq!(at(&app), "waiting");
        for row in ["all", "shop", "web", "quiet", "@lead"] {
            press(&mut app, KeyCode::Down);
            assert_eq!(at(&app), row);
        }
        // Only the lead is in web, which stays picked under its bots.
        press(&mut app, KeyCode::Down);
        assert_eq!((at(&app), app.picked()), ("@lead".into(), "web"));
        for row in ["quiet", "web", "shop"] {
            press(&mut app, KeyCode::Up);
            assert_eq!((at(&app), app.focus), (row.into(), Focus::Navigating));
        }
        for row in ["web", "quiet"] {
            press(&mut app, KeyCode::Down);
            assert_eq!(at(&app), row);
        }
    }

    #[test]
    fn ctrl_j_and_k_step_through_the_chats_around_the_ends() {
        let mut app = app();
        for (key, row) in [('j', "shop"), ('j', "web"), ('j', "@lead"), ('j', "all")] {
            ctrl(&mut app, key);
            assert_eq!(at(&app), row);
        }
        ctrl(&mut app, 'k');
        assert_eq!(
            at(&app),
            "@developer",
            "with all picked every bot is listed"
        );
        for (key, row) in [('j', "@lead"), ('k', "web")] {
            app.open("all");
            app.go_to_quiet();
            ctrl(&mut app, key);
            assert_eq!(at(&app), row, "the nearest from the quiet projects");
        }
        app.open("all");
        app.go_to_waiting();
        ctrl(&mut app, 'k');
        assert_eq!(at(&app), "waiting", "there's none above it");
        ctrl(&mut app, 'j');
        assert_eq!(at(&app), "all");
    }

    /// The bots are those of what's picked, the lead first; from the chat
    /// of one that isn't among them you go on from what's picked.
    #[test]
    fn the_bots_listed_are_those_of_whats_picked() {
        let mut app = app();
        let bots = |app: &App| -> Vec<String> {
            app.listed_bots().iter().map(|bot| bot.id.clone()).collect()
        };
        assert_eq!(bots(&app), ["lead", "developer"]);
        app.bots.reverse();
        assert_eq!(bots(&app), ["lead", "developer"]);
        app.open("web");
        assert_eq!(bots(&app), ["lead"]);
        app.open("@developer");
        assert_eq!(bots(&app), ["lead"]);
        press(&mut app, KeyCode::Up);
        assert_eq!(at(&app), "shop");
    }
}
