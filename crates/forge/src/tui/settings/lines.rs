//! The Settings screen's list (spec §17.2): the lines the keys can be on,
//! in the order they stand: this Mac's display, the models, the secrets and
//! the servers that need connecting. A row Settings can't change is drawn
//! but isn't a line, such as colors while `NO_COLOR` is set. Moving in it,
//! what it loads and listens for, and `/secrets` landing on its secrets
//! are here. What a line's own keys do is its part's module's (`settings`
//! for This Mac, `models`, `secrets`); drawing it is `view::settings`'.

use super::Setting;
use super::models::Status;
use crate::tui::app::{App, Connection, Effect, Focus, Request};
use crate::tui::page_prompt::Said;
use crate::tui::places::{Place, View};
use crate::tui::secrets::SecretCall;

/// A part of the Settings screen that has lines, in the order they stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// This Mac's display.
    Mac,
    Models,
    Secrets,
    /// The MCP servers that need connecting on this Mac.
    Servers,
}

/// A line of the Settings screen: what the keys can be on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Mac(Setting),
    Models,
    Secret(String),
    Server(String),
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
        let mac = self.mac_settings().filter(|s| self.changeable(*s));
        let secrets = self.secrets.secrets().iter();
        let servers = self.secrets.to_connect();
        mac.map(Line::Mac)
            .chain(self.has_models().then_some(Line::Models))
            .chain(secrets.map(|s| Line::Secret(s.name.clone())))
            .chain(servers.map(|s| Line::Server(s.id.clone())))
            .collect()
    }

    /// This Mac's settings there are: how many bots work at once is a
    /// factory's.
    pub fn mac_settings(&self) -> impl Iterator<Item = Setting> {
        let factory = self.has_factory();
        let all = Setting::ALL.into_iter();
        all.filter(move |s| factory || *s != Setting::AtOnce)
    }

    fn has_factory(&self) -> bool {
        self.connection != Connection::NoFactory
    }

    /// Whether there's a factory whose models can be changed here.
    fn has_models(&self) -> bool {
        self.has_factory() && !matches!(self.settings.models.status, Status::Unsupported(_))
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

    /// Another page shows, or Settings opens anew: it starts on its selected
    /// line, with nothing half typed and nothing said of a line, and neither
    /// `/secrets` nor `/connect` waits for a list any more.
    pub(in crate::tui) fn left_settings(&mut self) {
        self.settings.read = None;
        self.settings.to_secrets = false;
        self.settings.failed.clear();
        self.at_once.drop_typed();
        self.secrets.left();
    }

    /// `/settings`: that view of the factory, with the keys in it.
    pub(in crate::tui) fn go_to_settings(&mut self) -> Vec<Effect> {
        self.go_to_view(&Place::Factory, Some(View::Settings), Focus::Within)
    }

    /// What the Settings screen shows, asked for again.
    pub(in crate::tui) fn load_settings(&mut self) -> Vec<Effect> {
        vec![
            self.load_models(),
            Effect::Request(Request::LoadMacSettings),
            Effect::Request(Request::LoadBotsAtOnce),
            Effect::Request(Request::Secrets(SecretCall::Load)),
        ]
    }

    /// What the Settings screen loads again for an event of `kind`: a
    /// factory load may change the secrets bots are granted and the servers,
    /// and how many bots work at once until you've set that.
    pub(in crate::tui) fn settings_heard(kind: &str) -> Vec<Effect> {
        if kind != "factory.loaded" {
            return Vec::new();
        }
        let secrets = Request::Secrets(SecretCall::Load);
        [secrets, Request::LoadBotsAtOnce]
            .map(Effect::Request)
            .into()
    }

    /// Select the first of the secrets, else of the servers, else the
    /// page's first line, once they're listed and if `/secrets` asked. The
    /// page has no part for secrets nobody is granted, so the prompt's rule
    /// says that there are none, and until then that they load.
    pub(in crate::tui) fn land_on_secrets(&mut self) {
        if !self.settings.to_secrets {
            return;
        }
        // `/connect` comes for a server, and says itself if there's none.
        let for_secrets = self.secrets.connecting.is_none();
        let Some(list) = &self.secrets.list else {
            if for_secrets {
                self.say_on_page(Said::SecretsLoad);
            }
            return;
        };
        let none = list.is_empty();
        self.settings.to_secrets = false;
        self.unsay_secrets();
        let lines = self.settings_lines();
        let first = lines.iter().find(|l| l.part() >= Part::Secrets);
        self.settings.selected = first.or(lines.first()).cloned().unwrap_or_default();
        self.settings.read = None;
        if none && for_secrets {
            self.say_on_page(Said::NoSecrets);
        }
    }

    /// Say no more what became of `/secrets`.
    pub(in crate::tui) fn unsay_secrets(&mut self) {
        if matches!(self.page_said(), Some(Said::SecretsLoad | Said::NoSecrets)) {
            self.unsay();
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::app::{Msg, Screen};
    use crate::tui::keys::tests::{press, type_text, with_bots};
    use crate::tui::secrets::SecretsMsg;
    use crate::tui::secrets::tests::{secret, server};
    use forge_proto::{EventRecord, McpConnect};
    use ratatui::crossterm::event::KeyCode;

    /// The Settings screen with every part of the factory's listed: a
    /// secret, a server that failed and one that needs nothing.
    pub(crate) fn on_factory() -> App {
        let mut app = with_bots();
        type_text(&mut app, "/settings");
        press(&mut app, KeyCode::Enter);
        app.update(crate::tui::after_limit::tests::goes_on());
        app.update(crate::tui::at_once::tests::told(4));
        app.settings.models.status =
            super::super::models::Status::Ready(super::super::models::Choice::Defaults);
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
        walk_to(app, line, KeyCode::Down);
    }

    /// Back up to the page's first line.
    pub(crate) fn to_first_line(app: &mut App) {
        walk_to(app, &Line::default(), KeyCode::Up);
    }

    /// Fails where `key` never comes to `line`, as in another view.
    fn walk_to(app: &mut App, line: &Line, key: KeyCode) {
        assert_eq!(app.screen, Screen::Settings, "on the way to {line:?}");
        for _ in 0..200 {
            if app.settings_line() == *line {
                return;
            }
            press(app, key);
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
                Line::Models,
                Line::Secret("STRIPE_TEST_KEY".into()),
                Line::Server("github".into()),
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
                Effect::Request(Request::LoadBotsAtOnce),
                Effect::Request(Request::Secrets(SecretCall::Load)),
            ]
        );
        assert!(app.secrets.entering.is_none());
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
            "none is left after it: the last of all"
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
        let secrets = Effect::Request(Request::Secrets(SecretCall::Load));
        let effects = heard(&mut app, "factory.loaded");
        assert!(effects.contains(&secrets), "{effects:?}");
        assert_eq!(heard(&mut app, "routine.disabled"), []);
        app.show(Screen::Knowledge, Focus::Navigating);
        let effects = heard(&mut app, "factory.loaded");
        assert!(!effects.contains(&secrets), "{effects:?}");
    }
}
