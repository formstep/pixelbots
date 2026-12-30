//! The factory's projects as the TUI knows them (spec §6.1): which there
//! are, what each is about and which bots are in it. The sidebar lists
//! them, and each one's `about` says where its folder is. forged makes and
//! changes them; the TUI only asks for the list again when one is.

use super::app::{App, Effect, board};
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
        let wrote_for = self.written_for().map(String::from);
        let places = self.places();
        self.note_unlisted(&listed);
        self.projects.take(listed);
        let mut effects = self.leave_place_gone(&places);
        // The lead's chat names the files of the main one.
        if self.written_for() != wrote_for.as_deref() {
            effects.extend(self.load_files_written_here());
        }
        self.board.turn_to(&self.board_of_picked());
        effects.extend(board(self.board.load()));
        effects.extend(self.lead_known());
        effects.extend(self.offer_launch());
        effects.extend(self.go_to_the_made());
        effects
    }

    /// Say in the chat why the projects can't be listed, once for each
    /// reason: they're asked for again with every change of a card.
    fn note_unlisted(&mut self, listed: &Result<Vec<ProjectInfo>, String>) {
        let Err(why) = listed else { return };
        let said = matches!(&self.projects.asked, Some(Err(before)) if before == why);
        // That Forge is off, the footer says.
        if !said && self.is_connected() {
            self.note(&format!("the projects can't be read: {why}"));
        }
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
        let names: Vec<&str> = app.projects.list.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["shop", "new", "old"]);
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

    #[test]
    fn the_chat_says_once_why_the_projects_cant_be_listed() {
        let mut app = with_bots();
        app.update(Msg::Connected {
            daemon: "0.1.0".into(),
            factory: "acme".into(),
        });
        let said = |app: &App| {
            let entries = app.entries().iter();
            let why = "the projects can't be read: the database is busy";
            entries.filter(|entry| entry.text == why).count()
        };
        let busy = || Msg::Projects(Err("the database is busy".into()));
        app.update(busy());
        app.update(busy());
        assert_eq!(said(&app), 1, "with every change they're asked for again");
        app.update(listed(vec![shop(&[])]));
        app.update(busy());
        assert_eq!(said(&app), 2, "it went wrong anew");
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
