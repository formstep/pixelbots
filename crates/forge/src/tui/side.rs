//! The sidebar's rows and how you go through them (spec §17.2): the
//! projects, then the bots of the one that's picked but the lead, whose chat
//! is a tab of its own. They're two lists, and the wheel turns each by
//! itself. Where there's no room for a sidebar the arrows go through the
//! same rows.

use super::app::{App, Effect, Focus, Screen};
use forge_proto::BotInfo;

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
    /// The bots of what's picked but the lead: a project's own, or with the
    /// lead's chat every one.
    pub fn listed_bots(&self) -> Vec<&BotInfo> {
        let members = self.members_of(self.picked());
        let is_in = |bot: &&BotInfo| members.as_ref().is_none_or(|ids| ids.contains(&bot.id));
        let leads = |bot: &&BotInfo| self.lead() == Some(bot.id.as_str());
        let bots = self.bots.iter();
        bots.filter(|bot| is_in(bot) && !leads(bot)).collect()
    }

    /// The chats the sidebar lists, in its order.
    pub fn sidebar_rows(&self) -> Vec<String> {
        let projects = self.listed_projects().map(|project| project.name.clone());
        let bots = self.listed_bots();
        let bots = bots.iter().map(|bot| format!("@{}", bot.id));
        projects.chain(bots).collect()
    }

    /// `↑` and `↓` while you navigate: open the row `by` further, and none
    /// past the ends. What's picked stands in for a bot that isn't listed.
    pub(super) fn step_side(&mut self, by: isize) -> Vec<Effect> {
        let rows = self.sidebar_rows();
        let at = |name: &str| rows.iter().position(|row| row == name);
        let from = at(&self.current).or_else(|| at(self.picked()));
        let to = from.map_or(0, |from| from.saturating_add_signed(by));
        match rows.get(to) {
            Some(name) if *name != self.current => self.go_to_chat(name, Focus::Navigating),
            _ => Vec::new(),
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::keys::tests::{press, with_bots};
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

    #[test]
    fn the_arrows_stop_at_every_row_and_no_further() {
        let mut app = app();
        app.open("shop");
        app.focus = Focus::Navigating;
        press(&mut app, KeyCode::Up);
        assert_eq!(app.current, "shop", "the first");
        for row in ["web", "web"] {
            press(&mut app, KeyCode::Down);
            assert_eq!(app.current, row, "the lead alone is in web");
        }
        press(&mut app, KeyCode::Up);
        assert_eq!((&*app.current, app.focus), ("shop", Focus::Navigating));
        assert_eq!(app.sidebar_rows(), ["shop", "web", "@developer"]);
        app.open("@developer");
        press(&mut app, KeyCode::Down);
        assert_eq!((&*app.current, app.picked()), ("@developer", "shop"));
    }

    /// The bots are those of what's picked without the lead, which has a tab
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
        assert_eq!(app.current, "shop");
    }
}
