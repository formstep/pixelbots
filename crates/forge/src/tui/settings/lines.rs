//! The Settings screen's list (spec §17.2): the lines the keys can be on,
//! in the order they stand, This Mac's display first and then the
//! factory's settings that can be changed here. A row Settings can't
//! change is drawn but isn't a line: the projects, the factory's
//! files, a server that needs nothing and colors while `NO_COLOR` is set.
//! Moving in it,
//! what it loads and listens for, and `/secrets` landing on its secrets
//! are here. What a line's own keys do is its part's module's (`settings`
//! for This Mac, `routines`, `secrets`); drawing it is `view::settings`'.

use super::Setting;
use crate::tui::app::{App, Effect, Request};
use crate::tui::secrets::{SecretCall, connectable};

/// A part of the Settings screen that has lines, in the order they stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// This Mac's display.
    Mac,
    /// The factory's routines, as they're switched on this Mac.
    Routines,
    Secrets,
    /// The MCP servers that need connecting on this Mac.
    Servers,
    Models,
}

/// A line of the Settings screen: what the keys can be on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Mac(Setting),
    Routine(String),
    Secret(String),
    Server(String),
    Models,
}

impl Default for Line {
    /// The first line of all.
    fn default() -> Self {
        Self::Mac(Setting::ALL[0])
    }
}

impl Line {
    pub fn part(&self) -> Part {
        match self {
            Self::Mac(_) => Part::Mac,
            Self::Routine(_) => Part::Routines,
            Self::Secret(_) => Part::Secrets,
            Self::Server(_) => Part::Servers,
            Self::Models => Part::Models,
        }
    }

    /// Where it stands among lines that may not all be listed: its part,
    /// and in This Mac's, its setting's place.
    fn rank(&self) -> (Part, usize) {
        let at = match self {
            Self::Mac(setting) => Setting::ALL.iter().position(|s| s == setting),
            _ => None,
        };
        (self.part(), at.unwrap_or(0))
    }
}

impl App {
    /// Every line of the Settings screen, in order: a part forged hasn't
    /// listed yet has none.
    pub fn settings_lines(&self) -> Vec<Line> {
        let mac = Setting::ALL.into_iter().filter(|s| self.changeable(*s));
        let routines = self.routines.shown().into_iter();
        let secrets = self.secrets.secrets().iter();
        let servers = self.secrets.servers.iter().filter(|s| connectable(s));
        mac.map(Line::Mac)
            .chain(routines.map(|a| Line::Routine(a.name.clone())))
            .chain(secrets.map(|s| Line::Secret(s.name.clone())))
            .chain(servers.map(|s| Line::Server(s.id.clone())))
            .chain(
                (!matches!(
                    self.settings.models.status,
                    super::models::Status::Unsupported(_)
                ))
                .then_some(Line::Models),
            )
            .collect()
    }

    /// Whether Settings can change `setting` now: colors not while
    /// `NO_COLOR` is set.
    pub fn changeable(&self, setting: Setting) -> bool {
        setting != Setting::Colors || !self.settings.no_color
    }

    /// The line the keys are on: the one selected while it's listed, else
    /// the first after where it stood, or the last of all, so a secret
    /// deleted elsewhere hands the keys to its neighbour.
    pub fn settings_line(&self) -> Line {
        let lines = self.settings_lines();
        let selected = &self.settings.selected;
        if lines.contains(selected) {
            return selected.clone();
        }
        let rank = selected.rank();
        let after = lines.iter().find(|line| line.rank() >= rank);
        after.or(lines.last()).cloned().unwrap_or_default()
    }

    /// Select the line `by` lines from this one, stopping at the ends.
    pub(in crate::tui) fn settings_step(&mut self, by: isize) {
        let mut lines = self.settings_lines();
        let here = self.settings_line();
        let at = lines.iter().position(|l| *l == here).unwrap_or(0);
        let last = lines.len().saturating_sub(1);
        self.settings.selected = lines.swap_remove(at.saturating_add_signed(by).min(last));
    }

    /// What the Settings screen shows, asked for again. A value half
    /// typed is dropped: you left it. What came of `⏎` on a routine goes
    /// too.
    pub(in crate::tui) fn load_settings(&mut self) -> Vec<Effect> {
        self.secrets.entering = None;
        self.routines.switched = None;
        vec![
            self.load_models(),
            Effect::Request(Request::LoadMacSettings),
            Effect::Request(Request::LoadProjects),
            Self::load_routines(),
            Effect::Request(Request::Secrets(SecretCall::Load)),
        ]
    }

    /// What the Settings screen loads again for an event of `kind`: a
    /// factory load may change the routines, the secrets bots are
    /// granted and the servers. The projects come whatever screen shows.
    pub(in crate::tui) fn settings_heard(kind: &str) -> Vec<Effect> {
        match kind {
            "factory.loaded" => vec![
                Self::load_routines(),
                Effect::Request(Request::Secrets(SecretCall::Load)),
            ],
            kind if kind.starts_with("routine.") => vec![Self::load_routines()],
            _ => Vec::new(),
        }
    }

    /// Select the first line of the secrets, or the first after them, or
    /// the last of all if none follows, once they're listed and if
    /// `/secrets` asked.
    pub(in crate::tui) fn land_on_secrets(&mut self) {
        if !self.settings.to_secrets || self.secrets.list.is_none() {
            return;
        }
        self.settings.to_secrets = false;
        let lines = self.settings_lines();
        let first = lines.iter().find(|l| l.part() >= Part::Secrets);
        if let Some(line) = first.or(lines.last()) {
            self.settings.selected = line.clone();
            self.settings.read = None;
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::app::{Focus, Msg, Screen};
    use crate::tui::keys::tests::{press, type_text, with_bots};
    use crate::tui::routines::{RoutineCall, RoutinesMsg};
    use crate::tui::secrets::SecretsMsg;
    use crate::tui::secrets::tests::{secret, server};
    use forge_proto::{
        EventRecord, McpConnect, ProjectInfo, RoutineAction, RoutineInfo, RoutineList,
        RoutineSwitch, TriggerKind,
    };
    use ratatui::crossterm::event::KeyCode;

    pub(crate) fn routine(name: &str, switch: RoutineSwitch) -> RoutineInfo {
        RoutineInfo {
            name: name.into(),
            on: TriggerKind::Commit,
            when: "on a commit to main".into(),
            project: Some("shop".into()),
            action: RoutineAction::Bot {
                bot: "reviewer".into(),
            },
            instruction: "Review the diff.".into(),
            guards: Vec::new(),
            switch,
            last: None,
            next_ms: None,
        }
    }

    /// A project that works in a folder of its name.
    pub(crate) fn project(name: &str, main: bool) -> ProjectInfo {
        ProjectInfo {
            main,
            ..crate::tui::projects::tests::project(name, &[])
        }
    }

    pub(crate) fn projects() -> Vec<ProjectInfo> {
        vec![project("docs", false), project("shop", true)]
    }

    /// The Settings screen with every part of the factory's listed: two
    /// projects, a routine on and one switched off after failing, a
    /// secret, a server that failed and one that needs nothing.
    pub(crate) fn on_factory() -> App {
        let mut app = with_bots();
        type_text(&mut app, "/settings");
        press(&mut app, KeyCode::Enter);
        app.update(crate::tui::after_limit::tests::goes_on());
        app.settings.models.status =
            super::super::models::Status::Ready(super::super::models::Choice::Defaults);
        app.update(Msg::Projects(Ok(projects())));
        app.update(Msg::Routines(RoutinesMsg::Listed(RoutineList {
            host: Some("erik-mbp".into()),
            here: true,
            this_mac: Some("erik-mbp".into()),
            paused_at_ms: None,
            routines: vec![
                routine("review-on-commit", RoutineSwitch::On),
                routine("heal-incident", RoutineSwitch::Tripped),
            ],
        })));
        let mut failed = server("github", McpConnect::Token);
        failed.last_error = Some("401 Unauthorized".into());
        app.update(Msg::Secrets(SecretsMsg::Listed(
            vec![secret("STRIPE_TEST_KEY", true)],
            vec![failed, server("files", McpConnect::Nothing)],
        )));
        app
    }

    /// Down to `line`, reading on where rows no line stands on come first.
    pub(crate) fn select(app: &mut App, line: &Line) {
        for _ in 0..200 {
            if app.settings_line() == *line {
                return;
            }
            press(app, KeyCode::Down);
        }
        panic!("no line {line:?} in {:?}", app.settings_lines());
    }

    #[test]
    fn the_lines_run_from_this_mac_through_what_the_factory_lets_this_mac_change() {
        let app = on_factory();
        let lines = app.settings_lines();
        let parts: Vec<Part> = lines.iter().map(Line::part).collect();
        assert!(parts.is_sorted(), "{lines:?}");
        assert_eq!(
            lines[Setting::ALL.len()..],
            [
                Line::Routine("review-on-commit".into()),
                Line::Routine("heal-incident".into()),
                Line::Secret("STRIPE_TEST_KEY".into()),
                Line::Server("github".into()),
                Line::Models,
            ],
            "no project, no server that needs nothing, no file"
        );
    }

    #[test]
    fn colors_under_no_color_are_no_line() {
        let mut app = on_factory();
        assert!(app.settings_lines().contains(&Line::Mac(Setting::Colors)));
        app.settings.no_color = true;
        let lines = app.settings_lines();
        assert!(!lines.contains(&Line::Mac(Setting::Colors)), "{lines:?}");
    }

    #[test]
    fn opening_settings_loads_every_part_and_drops_a_half_typed_value() {
        let mut app = on_factory();
        select(&mut app, &Line::Secret("STRIPE_TEST_KEY".into()));
        press(&mut app, KeyCode::Char('s'));
        type_text(&mut app, "sk");
        assert!(app.secrets.entering.is_some());
        app.show(Screen::Knowledge, Focus::Within);
        let effects = app.show(Screen::Settings, Focus::Navigating);
        assert_eq!(
            effects,
            [
                Effect::Request(Request::Models(super::super::models::Call {
                    generation: 2,
                    action: super::super::models::Action::Read,
                })),
                Effect::Request(Request::LoadMacSettings),
                Effect::Request(Request::LoadProjects),
                App::load_routines(),
                Effect::Request(Request::Secrets(SecretCall::Load)),
            ]
        );
        assert!(app.secrets.entering.is_none());
    }

    #[test]
    fn enter_and_space_switch_the_selected_routine_on_this_mac() {
        for key in [KeyCode::Enter, KeyCode::Char(' ')] {
            let switched = |name: &str| {
                let mut app = on_factory();
                select(&mut app, &Line::Routine(name.into()));
                press(&mut app, key)
            };
            assert_eq!(
                switched("review-on-commit"),
                [Effect::Request(Request::Routines(RoutineCall::SwitchOff(
                    "review-on-commit".into()
                )))]
            );
            assert_eq!(
                switched("heal-incident"),
                [Effect::Request(Request::Routines(RoutineCall::SwitchOn(
                    "heal-incident".into()
                )))],
                "one off after failing switches on again"
            );
        }
    }

    #[test]
    fn a_line_that_goes_hands_the_keys_to_its_neighbour() {
        let mut app = on_factory();
        select(&mut app, &Line::Secret("STRIPE_TEST_KEY".into()));
        app.update(Msg::Secrets(SecretsMsg::Listed(
            Vec::new(),
            vec![
                server("github", McpConnect::Token),
                server("files", McpConnect::Nothing),
            ],
        )));
        assert_eq!(app.settings_line(), Line::Server("github".into()));
        app.update(Msg::Secrets(SecretsMsg::Listed(Vec::new(), Vec::new())));
        assert_eq!(
            app.settings_line(),
            Line::Models,
            "the model controls follow the removed secrets and servers"
        );
    }

    #[test]
    fn settings_listens_for_what_changes_its_parts() {
        let mut app = on_factory();
        let heard = |app: &mut App, kind: &str| {
            app.update(Msg::Event(EventRecord {
                seq: 1,
                factory: "acme".into(),
                ts_ms: 0,
                kind: kind.into(),
                subject: String::new(),
                data: serde_json::json!({}),
            }))
        };
        let effects = heard(&mut app, "factory.loaded");
        assert!(effects.contains(&App::load_routines()), "{effects:?}");
        assert!(
            effects.contains(&Effect::Request(Request::Secrets(SecretCall::Load))),
            "{effects:?}"
        );
        let effects = heard(&mut app, "routine.disabled");
        assert!(effects.contains(&App::load_routines()), "{effects:?}");
        for kind in [
            "project.made",
            "project.changed",
            "folder.linked",
            "folder.unlinked",
            "folder.changed",
        ] {
            let effects = heard(&mut app, kind);
            // The list here, and the folder `!` runs in.
            for load in [Request::LoadProjects, Request::LoadShellFolder] {
                assert!(effects.contains(&Effect::Request(load)), "{effects:?}");
            }
        }
        app.show(Screen::Knowledge, Focus::Navigating);
        let effects = heard(&mut app, "routine.disabled");
        assert!(!effects.contains(&App::load_routines()), "{effects:?}");
    }
}
