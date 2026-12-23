//! The Settings screen's projects (spec §17.2): `⏎` on one that isn't the
//! default makes it the default on this Mac. forged does it and says so;
//! until it has, `⏎` asks nothing more. The keys then go to the project
//! that was the default, so another `⏎` puts it back. The lines are
//! `lines`', and how they're drawn is `view::settings`'.

use super::lines::Line;
use crate::tui::app::{App, Effect, Request};
use crate::tui::automations::Said;
use forge_proto::ProjectInfo;

/// Which project is the default, as it's changed here.
#[derive(Debug, Clone, Default)]
pub struct DefaultProject {
    /// The project forged was asked for, until it answers.
    asked: Option<String>,
    /// The project whose row shows what forged last said, and that: until
    /// your next `⏎` on a project, or until Settings opens again.
    pub said: Option<(String, Said)>,
}

impl App {
    /// The projects `⏎` can make the default: each listed but the default.
    pub fn projects_to_pick(&self) -> impl Iterator<Item = &ProjectInfo> {
        let listed = self.settings.projects.iter().flatten().flatten();
        listed.filter(|p| !p.default)
    }

    /// `⏎` on project `id`: ask forged to make it the default.
    pub(super) fn ask_for_default(&mut self, id: &str) -> Vec<Effect> {
        let default = &mut self.settings.default_project;
        if default.asked.is_some() {
            return Vec::new();
        }
        *default = DefaultProject {
            asked: Some(id.to_string()),
            said: None,
        };
        vec![Effect::Request(Request::MakeDefault(id.to_string()))]
    }

    /// forged's answer: the default project now, or why it didn't change.
    pub(in crate::tui) fn default_answered(
        &mut self,
        answer: Result<ProjectInfo, String>,
    ) -> Vec<Effect> {
        self.keep_line_shown(|app| {
            let asked = app.settings.default_project.asked.take();
            let said = match answer {
                Ok(now) => Some(app.default_changed(now.id)),
                Err(why) => {
                    app.note(&why);
                    asked.map(|id| (id, Said::Failed(why)))
                }
            };
            app.settings.default_project.said = said;
        });
        Vec::new()
    }

    /// `now` is the default: the list says so, and the keys go where that
    /// takes them. What to say, and the project whose row says it: the one
    /// the keys are on, or `now` if they're on none.
    fn default_changed(&mut self, now: String) -> (String, Said) {
        let note = format!("{now} is the default on this Mac now.");
        self.note(&note);
        if let Some(Ok(mut listed)) = self.settings.projects.clone() {
            for p in &mut listed {
                p.default = p.id == now;
            }
            self.projects_listed(Ok(listed));
        }
        let on = match self.settings_line() {
            Line::Project(on) => on,
            _ => now,
        };
        (on, Said::Did(note))
    }

    /// The projects as they are now. If the one the keys are on became the
    /// default, they go to the one that was it: the list may say so before
    /// forged's answer does.
    pub(in crate::tui) fn projects_listed(
        &mut self,
        listed: Result<Vec<ProjectInfo>, String>,
    ) -> Vec<Effect> {
        let on = self.settings_line();
        let default = |of: &Option<Result<Vec<ProjectInfo>, String>>| {
            let mut all = of.iter().flatten().flatten();
            all.find(|p| p.default).map(|p| Line::Project(p.id.clone()))
        };
        let was = default(&self.settings.projects);
        self.keep_line_shown(|app| {
            app.settings.projects = Some(listed);
            if let Some(was) = was
                && default(&app.settings.projects) == Some(on)
            {
                app.settings.selected = was;
            }
        });
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::{Focus, Msg, Screen};
    use crate::tui::keys::tests::{hint_line, press};
    use crate::tui::settings::lines::tests::{on_factory, projects, select};
    use ratatui::crossterm::event::KeyCode;

    fn project(id: &str) -> Line {
        Line::Project(id.into())
    }

    fn asked(id: &str) -> [Effect; 1] {
        [Effect::Request(Request::MakeDefault(id.into()))]
    }

    /// `docs` as forged answers once it's the default.
    fn docs() -> ProjectInfo {
        ProjectInfo {
            default: true,
            ..projects().remove(1)
        }
    }

    /// On `docs`, with forged asked to make it the default.
    fn asking() -> App {
        let mut app = on_factory();
        select(&mut app, &project("docs"));
        assert_eq!(press(&mut app, KeyCode::Enter), asked("docs"));
        app
    }

    fn default_of(app: &App) -> Vec<&str> {
        let listed = app.settings.projects.iter().flatten().flatten();
        let default = listed.filter(|p| p.default);
        default.map(|p| p.id.as_str()).collect()
    }

    #[test]
    fn a_second_enter_puts_the_default_back_and_none_asks_twice() {
        let mut app = asking();
        assert_eq!(press(&mut app, KeyCode::Enter), [], "not answered yet");
        assert_eq!(app.settings_line(), project("docs"), "nor moved");
        assert_eq!(default_of(&app), ["shop"]);

        app.update(Msg::DefaultProject(Ok(docs())));
        assert_eq!(default_of(&app), ["docs"]);
        assert_eq!(app.settings_line(), project("shop"), "the one it was");
        let done = "docs is the default on this Mac now.";
        let said = &app.settings.default_project.said;
        assert_eq!(*said, Some(("shop".into(), Said::Did(done.into()))));
        let noted = &app.logs["all"].entries.last().expect("a note").text;
        assert_eq!(noted, done, "in the chat too");

        assert_eq!(press(&mut app, KeyCode::Enter), asked("shop"));
        assert_eq!(app.settings.default_project.said, None, "until the next ⏎");
    }

    #[test]
    fn a_list_that_comes_before_the_answer_moves_the_keys_the_same_way() {
        let mut app = asking();
        let mut listed = projects();
        listed[0].default = false;
        listed[1].default = true;
        app.update(Msg::Projects(Ok(listed)));
        assert_eq!(app.settings_line(), project("shop"));
        app.update(Msg::DefaultProject(Ok(docs())));
        assert_eq!(app.settings_line(), project("shop"));
        assert_eq!(default_of(&app), ["docs"]);
    }

    #[test]
    fn keys_you_moved_meanwhile_stay_where_you_put_them() {
        let mut app = asking();
        press(&mut app, KeyCode::Up);
        let on = app.settings_line();
        app.update(Msg::DefaultProject(Ok(docs())));
        assert_eq!(app.settings_line(), on);
    }

    #[test]
    fn a_refusal_is_said_and_enter_tries_again() {
        let mut app = asking();
        app.update(Msg::DefaultProject(Err("no project `docs`".into())));
        let failed = ("docs".into(), Said::Failed("no project `docs`".into()));
        assert_eq!(app.settings.default_project.said, Some(failed.clone()));
        assert_eq!(app.settings_line(), project("docs"));
        assert_eq!(default_of(&app), ["shop"]);
        press(&mut app, KeyCode::Up);
        assert_eq!(app.settings.default_project.said, Some(failed), "stays");
        press(&mut app, KeyCode::Down);
        assert_eq!(press(&mut app, KeyCode::Enter), asked("docs"));

        // Opening Settings again forgets what was said, not what's asked.
        app.show(Screen::Settings, Focus::Within);
        assert_eq!(press(&mut app, KeyCode::Enter), [], "still asked");
        app.update(Msg::DefaultProject(Err("no".into())));
        app.show(Screen::Settings, Focus::Within);
        assert_eq!(app.settings.default_project.said, None);
    }

    #[test]
    fn the_default_and_an_only_project_cant_be_picked() {
        let mut app = on_factory();
        assert!(!app.settings_lines().contains(&project("shop")));
        select(&mut app, &project("docs"));
        assert!(
            hint_line(&app).starts_with(
                "↑/↓ setting · tab write · ⇧tab hide · ⏎ make it the default · esc screens"
            ),
            "{}",
            hint_line(&app)
        );
        app.update(Msg::Projects(Ok(projects()[..1].to_vec())));
        let lines = app.settings_lines();
        assert!(
            !lines.iter().any(|l| matches!(l, Line::Project(_))),
            "{lines:?}"
        );
    }
}
