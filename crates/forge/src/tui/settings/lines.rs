//! The Settings screen's list (spec §17.2): its parts in the order they
//! stand, This Mac's display first and then the factory's settings that
//! forged reports, read only, and the line the keys are on. Moving in it,
//! what it loads and listens for, and `/secrets` landing on its secrets
//! are here. What a line's own keys do is its part's module's (`settings`
//! for This Mac, `automations`, `secrets`); drawing it is
//! `view::settings`'.

use super::Setting;
use crate::tui::app::{App, Effect, Request};
use crate::tui::secrets::SecretCall;
use std::iter::once;

/// A part of the Settings screen, in the order they stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// This Mac's display.
    Mac,
    Projects,
    /// The factory's automations, as they're switched on this Mac.
    Automations,
    Secrets,
    /// The MCP servers, and whether each is connected on this Mac.
    Servers,
    /// What Settings doesn't show, and the file that says it.
    Files,
}

/// A line of the Settings screen: what the keys can be on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Mac(Setting),
    Project(String),
    Automation(String),
    Secret(String),
    Server(String),
    /// The default model and budgets, in `forge.toml`.
    Defaults,
    /// A bot's model and permissions, in its `bot.toml`.
    Bot(String),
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
            Self::Project(_) => Part::Projects,
            Self::Automation(_) => Part::Automations,
            Self::Secret(_) => Part::Secrets,
            Self::Server(_) => Part::Servers,
            Self::Defaults | Self::Bot(_) => Part::Files,
        }
    }
}

impl App {
    /// Every line of the Settings screen, in order: a part forged hasn't
    /// listed yet has none.
    pub fn settings_lines(&self) -> Vec<Line> {
        let projects = self.settings.listed_projects().iter();
        let automations = self.automations.shown().into_iter();
        let secrets = self.secrets.secrets().iter();
        Setting::ALL
            .into_iter()
            .map(Line::Mac)
            .chain(projects.map(|p| Line::Project(p.id.clone())))
            .chain(automations.map(|a| Line::Automation(a.name.clone())))
            .chain(secrets.map(|s| Line::Secret(s.name.clone())))
            .chain(
                self.secrets
                    .servers
                    .iter()
                    .map(|s| Line::Server(s.id.clone())),
            )
            .chain(once(Line::Defaults))
            .chain(self.bots.iter().map(|b| Line::Bot(b.id.clone())))
            .collect()
    }

    /// The line the keys are on: the one selected while it's listed, else
    /// the first at or after its part, so a secret deleted elsewhere hands
    /// the keys to its neighbour.
    pub fn settings_line(&self) -> Line {
        let lines = self.settings_lines();
        let selected = &self.settings.selected;
        if lines.contains(selected) {
            return selected.clone();
        }
        let part = selected.part();
        lines
            .into_iter()
            .find(|line| line.part() >= part)
            .unwrap_or(Line::Defaults)
    }

    /// Select the line `by` lines from this one; whether there is one.
    pub(in crate::tui) fn settings_step(&mut self, by: isize) -> bool {
        let lines = self.settings_lines();
        let here = self.settings_line();
        let at = lines.iter().position(|l| *l == here).unwrap_or(0);
        match at.checked_add_signed(by).and_then(|to| lines.get(to)) {
            Some(line) => {
                self.settings.selected = line.clone();
                true
            }
            None => false,
        }
    }

    /// What the Settings screen shows, asked for again. A value half typed
    /// or a delete not yet confirmed is dropped: you left it.
    pub(in crate::tui) fn load_settings(&mut self) -> Vec<Effect> {
        self.secrets.entering = None;
        self.secrets.deleting = None;
        vec![
            Effect::Request(Request::LoadProjects),
            Self::load_automations(),
            Effect::Request(Request::Secrets(SecretCall::Load)),
        ]
    }

    /// What the Settings screen loads again for an event of `kind`: a
    /// factory load may change the automations, the secrets bots are
    /// granted and the servers; a link, the projects.
    pub(in crate::tui) fn settings_heard(kind: &str) -> Vec<Effect> {
        match kind {
            "factory.loaded" => vec![
                Self::load_automations(),
                Effect::Request(Request::Secrets(SecretCall::Load)),
            ],
            "project.linked" => vec![Effect::Request(Request::LoadProjects)],
            kind if kind.starts_with("automation.") => vec![Self::load_automations()],
            _ => Vec::new(),
        }
    }

    /// Select the first line of the secrets, or the first after them if
    /// there are none, once they're listed and if `/secrets` asked.
    pub(in crate::tui) fn land_on_secrets(&mut self) {
        if !self.settings.to_secrets || self.secrets.list.is_none() {
            return;
        }
        self.settings.to_secrets = false;
        let lines = self.settings_lines();
        if let Some(first) = lines.into_iter().find(|l| l.part() >= Part::Secrets) {
            self.settings.selected = first;
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::app::{Focus, Msg, Screen};
    use crate::tui::automations::{AutomationCall, AutomationsMsg};
    use crate::tui::keys::tests::{press, type_text, with_bots};
    use crate::tui::secrets::SecretsMsg;
    use crate::tui::secrets::tests::{secret, server};
    use forge_proto::{
        AutomationAction, AutomationInfo, AutomationList, AutomationSwitch, EventRecord,
        McpConnect, ProjectInfo, TriggerKind,
    };
    use ratatui::crossterm::event::KeyCode;

    pub(crate) fn automation(name: &str, switch: AutomationSwitch) -> AutomationInfo {
        AutomationInfo {
            name: name.into(),
            on: TriggerKind::Commit,
            when: "on a commit to main".into(),
            project: Some("shop".into()),
            action: AutomationAction::Bot {
                bot: "reviewer".into(),
            },
            channel: None,
            instruction: "Review the diff.".into(),
            guards: Vec::new(),
            switch,
            last: None,
            next_ms: None,
        }
    }

    /// The Settings screen with every part of the factory's listed: two
    /// projects, an automation on and one switched off after failing, a
    /// secret, a server that failed and one that needs nothing.
    pub(crate) fn on_factory() -> App {
        let mut app = with_bots();
        type_text(&mut app, "/settings");
        press(&mut app, KeyCode::Enter);
        app.update(Msg::Projects(Ok(vec![
            ProjectInfo {
                id: "shop".into(),
                path: "/code/shop".into(),
                default: true,
            },
            ProjectInfo {
                id: "docs".into(),
                path: "/code/docs".into(),
                default: false,
            },
        ])));
        app.update(Msg::Automations(AutomationsMsg::Listed(AutomationList {
            host: Some("erik-mbp".into()),
            here: true,
            this_mac: Some("erik-mbp".into()),
            paused_at_ms: None,
            automations: vec![
                automation("review-on-commit", AutomationSwitch::On),
                automation("heal-incident", AutomationSwitch::Tripped),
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

    /// Down to `line`.
    pub(crate) fn select(app: &mut App, line: &Line) {
        for _ in 0..app.settings_lines().len() {
            if app.settings_line() == *line {
                return;
            }
            press(app, KeyCode::Down);
        }
        panic!("no line {line:?} in {:?}", app.settings_lines());
    }

    #[test]
    fn the_lines_run_from_this_mac_through_each_part_of_the_factorys() {
        let app = on_factory();
        let lines = app.settings_lines();
        let parts: Vec<Part> = lines.iter().map(Line::part).collect();
        assert!(parts.is_sorted(), "{lines:?}");
        assert_eq!(
            lines[Setting::ALL.len()..],
            [
                Line::Project("shop".into()),
                Line::Project("docs".into()),
                Line::Automation("review-on-commit".into()),
                Line::Automation("heal-incident".into()),
                Line::Secret("STRIPE_TEST_KEY".into()),
                Line::Server("github".into()),
                Line::Server("files".into()),
                Line::Defaults,
                Line::Bot("product-owner".into()),
                Line::Bot("developer".into()),
            ]
        );
    }

    #[test]
    fn opening_settings_loads_every_part_and_drops_a_half_typed_value() {
        let mut app = on_factory();
        select(&mut app, &Line::Secret("STRIPE_TEST_KEY".into()));
        press(&mut app, KeyCode::Char('s'));
        type_text(&mut app, "sk");
        assert!(app.secrets.entering());
        // ^j leaves for the next chat whatever the keys are on.
        crate::tui::keys::tests::ctrl(&mut app, 'j');
        assert_eq!(app.screen, Screen::Chat);
        let effects = app.show(Screen::Settings, Focus::Navigating);
        assert_eq!(
            effects,
            [
                Effect::Request(Request::LoadProjects),
                App::load_automations(),
                Effect::Request(Request::Secrets(SecretCall::Load)),
            ]
        );
        assert!(!app.secrets.entering());
    }

    #[test]
    fn space_switches_the_selected_automation_on_this_mac() {
        let mut app = on_factory();
        let switched = |app: &mut App, name: &str| {
            select(app, &Line::Automation(name.into()));
            press(app, KeyCode::Char(' '))
        };
        assert_eq!(
            switched(&mut app, "review-on-commit"),
            [Effect::Request(Request::Automations(
                AutomationCall::SwitchOff("review-on-commit".into())
            ))]
        );
        assert_eq!(
            switched(&mut app, "heal-incident"),
            [Effect::Request(Request::Automations(
                AutomationCall::SwitchOn("heal-incident".into())
            ))],
            "one off after failing switches on again"
        );
        // Every other line of the factory's is read only.
        for line in [
            Line::Project("shop".into()),
            Line::Server("files".into()),
            Line::Defaults,
            Line::Bot("developer".into()),
        ] {
            while app.settings_line() != Line::default() {
                press(&mut app, KeyCode::Up);
            }
            select(&mut app, &line);
            for key in [' ', 's', 'd', 'r'] {
                assert_eq!(press(&mut app, KeyCode::Char(key)), [], "{line:?} {key}");
            }
            assert!(!app.secrets.entering(), "{line:?}");
        }
    }

    #[test]
    fn a_line_that_goes_hands_the_keys_to_its_neighbour() {
        let mut app = on_factory();
        select(&mut app, &Line::Secret("STRIPE_TEST_KEY".into()));
        app.update(Msg::Secrets(SecretsMsg::Listed(
            Vec::new(),
            vec![server("files", McpConnect::Nothing)],
        )));
        assert_eq!(app.settings_line(), Line::Server("files".into()));
        app.update(Msg::Secrets(SecretsMsg::Listed(Vec::new(), Vec::new())));
        assert_eq!(app.settings_line(), Line::Defaults);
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
        assert!(effects.contains(&App::load_automations()), "{effects:?}");
        assert!(
            effects.contains(&Effect::Request(Request::Secrets(SecretCall::Load))),
            "{effects:?}"
        );
        let effects = heard(&mut app, "automation.disabled");
        assert!(effects.contains(&App::load_automations()), "{effects:?}");
        let effects = heard(&mut app, "project.linked");
        assert!(
            effects.contains(&Effect::Request(Request::LoadProjects)),
            "{effects:?}"
        );
        app.show(Screen::Board, Focus::Navigating);
        let effects = heard(&mut app, "automation.disabled");
        assert!(!effects.contains(&App::load_automations()), "{effects:?}");
    }
}
