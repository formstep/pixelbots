//! The factory's projects as the TUI knows them (spec §6.1): which there
//! are, what each is about and which bots are in it. The overview and the
//! sidebar list them, the header names the main one, and Settings says
//! where their folders are. forged makes and changes them; the TUI only
//! asks for the list again when one is.

use super::app::{App, Effect, Focus, Screen, board};
use forge_proto::ProjectInfo;

/// The projects, and how the last time they were asked for went.
#[derive(Debug, Clone, Default)]
pub struct Projects {
    /// The main one first, then the newest first. They stay when forged
    /// can't list them again.
    pub list: Vec<ProjectInfo>,
    /// Whether forged listed them, or why it couldn't; `None` until it
    /// answered.
    pub asked: Option<Result<(), String>>,
}

impl Projects {
    /// The one work is for that names none.
    pub fn main(&self) -> Option<&ProjectInfo> {
        self.list.iter().find(|project| project.main)
    }

    pub fn named(&self, name: &str) -> Option<&ProjectInfo> {
        self.list.iter().find(|project| project.name == name)
    }

    /// Take what forged `listed`, which it does the oldest first.
    fn take(&mut self, listed: Result<Vec<ProjectInfo>, String>) {
        self.asked = Some(listed.map(|mut list| {
            list.reverse();
            list.sort_by_key(|project| !project.main);
            self.list = list;
        }));
    }
}

impl App {
    pub(super) fn projects_listed(
        &mut self,
        listed: Result<Vec<ProjectInfo>, String>,
    ) -> Vec<Effect> {
        let had_one = self.projects.list.len() == 1;
        self.keep_overview(|app| app.keep_line_shown(|app| app.projects.take(listed)));
        let mut effects = Vec::new();
        // There's nothing to choose between.
        if self.screen == Screen::Projects && !self.has_overview() {
            effects.extend(self.all_projects(match self.focus {
                Focus::Typing => Focus::Typing,
                Focus::Navigating | Focus::Within => Focus::Navigating,
            }));
        }
        if had_one || !self.has_other_boards() {
            effects.extend(board(self.board.turn_to(&self.board_of_picked())));
        }
        effects.extend(self.lead_known());
        effects.extend(self.offer_launch());
        effects
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::app::{Msg, Request};
    use crate::tui::keys::tests::with_bots;
    use forge_proto::EventRecord;

    /// The project `name` with `bots` in it, where the lead answers. It
    /// works in a folder of its name.
    pub(crate) fn project(name: &str, bots: &[&str]) -> ProjectInfo {
        ProjectInfo {
            name: name.into(),
            about: String::new(),
            bots: bots.iter().map(ToString::to_string).collect(),
            answers: Some("lead".into()),
            open: 0,
            waits: false,
            last_at_ms: 0,
            quiet: false,
            folder: Some(name.into()),
            path: Some(format!("/code/{name}")),
            columns: None,
            main: false,
        }
    }

    /// The main project, `shop`, with `bots` in it.
    pub(crate) fn shop(bots: &[&str]) -> ProjectInfo {
        ProjectInfo {
            main: true,
            ..project("shop", bots)
        }
    }

    /// forged lists `projects`.
    pub(crate) fn listed(projects: Vec<ProjectInfo>) -> Msg {
        Msg::Projects(Ok(projects))
    }

    #[test]
    fn the_main_project_is_listed_first_then_the_newest() {
        let mut app = with_bots();
        let old = project("old", &[]);
        app.update(listed(vec![old, shop(&[]), project("new", &[])]));
        assert_eq!(app.sidebar_rows(), ["shop", "new", "old", "@developer"]);
        assert_eq!(app.projects.main().map(|p| p.name.as_str()), Some("shop"));
    }

    #[test]
    fn the_projects_stay_when_they_cant_be_listed_again() {
        let mut app = with_bots();
        app.update(listed(vec![shop(&["developer"])]));
        app.update(Msg::Projects(Err("no factory `acme`".into())));
        assert!(app.projects.named("shop").is_some());
        assert!(matches!(&app.projects.asked, Some(Err(why)) if why.contains("acme")));
    }

    fn asked_for(effects: &[Effect]) -> usize {
        let load = Effect::Request(Request::LoadProjects);
        effects.iter().filter(|effect| **effect == load).count()
    }

    /// Who's in a project, what it's about, how many of its cards are left
    /// and whether it asks you show as they are now, and each change asks
    /// for the list once.
    #[test]
    fn whatever_changes_what_a_project_says_brings_the_list_once() {
        for kind in [
            "project.made",
            "project.changed",
            "factory.loaded",
            "card.moved",
            "approval.requested",
            "approval.allowed",
        ] {
            let mut app = with_bots();
            let effects = app.update(Msg::Event(EventRecord {
                seq: 1,
                factory: "acme".into(),
                ts_ms: 1,
                kind: kind.into(),
                subject: "project:shop".into(),
                data: serde_json::json!({}),
            }));
            assert_eq!(asked_for(&effects), 1, "{kind}: {effects:?}");
        }
    }

    #[test]
    fn a_message_wakes_a_quiet_project_and_asks_for_nothing_in_the_others() {
        use crate::tui::app::tests::{message, posted};
        let mut app = with_bots();
        let old = ProjectInfo {
            quiet: true,
            ..project("old", &[])
        };
        app.update(listed(vec![old, shop(&[])]));
        for (channel, asked) in [("old", 1), ("shop", 0), ("all", 0)] {
            let effects = app.update(posted(1, &message(1, channel, "you", "you", "hi")));
            assert_eq!(asked_for(&effects), asked, "{channel}");
        }
    }
}
