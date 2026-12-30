//! The Settings screen's secrets and MCP servers (spec §16.2, §17.2,
//! `/secrets`): every secret the factory's bots are granted, by name, with
//! the bots and commands that are given it, whether it's set on this Mac
//! and when a command was last given it; then the factory's MCP servers
//! (spec §11, ADR 9), and whether each that `/connect` gives something is
//! connected here. Which line is selected is the Settings screen's.
//!
//! `⏎` (or `s`) sets or replaces the selected secret's value, typed on one
//! line that shows a dot for each character; `⏎` keeps it and `esc` drops
//! it. On a server, `⏎` connects it: you sign in, in your browser, or type
//! its token or each of its keys the same way. `d` deletes this Mac's value,
//! or disconnects the server, once you say `y`. A value is never shown, and
//! the page never holds one after it's sent: it goes to forged and nowhere
//! else (not to your editor, which would write it to a file). What becomes
//! of one that isn't kept is `not_kept`'s.

mod not_kept;

use crate::tui::app::{App, Effect, Focus, Request, Screen};
use crate::tui::keys::KeyMode;
use crate::tui::places::Place;
use crate::tui::settings::lines::Line;
use forge_proto::{McpConnect, McpServerInfo, SecretInfo};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// A secret's value while you type it: never printed, even by `{:?}`.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Hidden(String);

impl Hidden {
    /// How many characters were typed, for the dots.
    pub fn len(&self) -> usize {
        self.0.chars().count()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The value itself, to send to forged.
    pub fn reveal(self) -> String {
        self.0
    }
}

impl std::fmt::Debug for Hidden {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Hidden(…)")
    }
}

/// The secrets' and servers' state.
#[derive(Debug, Clone, Default)]
pub struct SecretsPage {
    /// What forged listed, once it has.
    pub list: Option<Vec<SecretInfo>>,
    /// Why they and the servers couldn't be listed the last time, if they
    /// couldn't; what was listed before stays.
    pub unlisted: Option<String>,
    /// The factory's MCP servers, listed with the secrets.
    pub servers: Vec<McpServerInfo>,
    /// A value being typed for a secret or a server.
    pub entering: Option<Entry>,
    /// Whether the value you were typing went without a key of yours. The
    /// keys until `⏎` or `esc` are the rest of it, and nobody gets them: a
    /// list would act on them, and the shell or a chat would keep them.
    pub cut_short: bool,
    /// The server `/connect` named, to connect once the page is listed.
    pub connecting: Option<String>,
    /// Why what you last asked for a line wasn't done, until the next `⏎` on
    /// it, until it is done or until the page opens again: a secret's or a
    /// server's, or `bots at once`.
    failed: Vec<(Line, String)>,
}

/// A secret or a server, as listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item<'a> {
    Secret(&'a SecretInfo),
    Server(&'a McpServerInfo),
}

/// A value being typed: for the secret `name`, or, with `server`, the
/// server's token or one of its keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub value: Hidden,
    pub server: Option<Connecting>,
}

impl Entry {
    /// The line it's typed on.
    fn line(&self) -> Line {
        match &self.server {
            Some(server) => Line::Server(server.id.clone()),
            None => Line::Secret(self.name.clone()),
        }
    }
}

/// A server being connected: the values typed so far, and the names still
/// to type after this one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connecting {
    pub id: String,
    pub given: Vec<(String, Hidden)>,
    pub after: Vec<String>,
}

/// What forged said for the Secrets page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecretsMsg {
    /// The factory's secrets, and the servers `/connect` gives something.
    Listed(Vec<SecretInfo>, Vec<McpServerInfo>),
    /// Why neither could be listed.
    Unlisted(String),
    /// A value kept or removed, or a server connected, as this note says.
    Changed { line: Line, note: String },
    /// Why what was asked for a line wasn't done.
    Failed { line: Line, why: String },
    /// A sign-in started: its page, to open in your browser.
    SignIn { server: String, page: String },
}

impl SecretsMsg {
    /// A call wasn't done, as `why` says: one about `line`, or the one that
    /// lists them all.
    pub fn refused(line: Option<Line>, why: String) -> Self {
        match line {
            Some(line) => Self::Failed { line, why },
            None => Self::Unlisted(why),
        }
    }
}

/// A call to forged for the Secrets page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecretCall {
    Load,
    Set {
        name: String,
        value: Hidden,
    },
    Delete(String),
    /// Keep a server's token or keys on this Mac.
    Connect {
        server: String,
        values: Vec<(String, Hidden)>,
    },
    /// Start signing in to a server.
    SignIn(String),
    /// Wait for that sign-in to finish.
    SignedIn(String),
    Disconnect(String),
}

impl SecretCall {
    /// The line it's about; none if it lists them all.
    pub fn line(&self) -> Option<Line> {
        match self {
            Self::Load => None,
            Self::Set { name, .. } | Self::Delete(name) => Some(Line::Secret(name.clone())),
            Self::Connect { server, .. }
            | Self::SignIn(server)
            | Self::SignedIn(server)
            | Self::Disconnect(server) => Some(Line::Server(server.clone())),
        }
    }
}

impl SecretsPage {
    pub fn secrets(&self) -> &[SecretInfo] {
        self.list.as_deref().unwrap_or_default()
    }

    /// The servers that need connecting on this Mac: those `/connect` gives
    /// something.
    pub fn to_connect(&self) -> impl Iterator<Item = &McpServerInfo> {
        let servers = self.servers.iter();
        servers.filter(|s| s.connect != McpConnect::Nothing)
    }

    /// The secret or the server to connect that `line` names, if it's listed.
    pub fn find(&self, line: &Line) -> Option<Item<'_>> {
        match line {
            Line::Secret(name) => self
                .secrets()
                .iter()
                .find(|s| s.name == *name)
                .map(Item::Secret),
            Line::Server(id) => self.to_connect().find(|s| s.id == *id).map(Item::Server),
            _ => None,
        }
    }

    /// Whether every key is a value's: of one being typed, or the rest of one
    /// that was cut short.
    pub fn takes_every_key(&self) -> bool {
        self.entering.is_some() || self.cut_short
    }

    /// Text pasted while a value is typed: all of it is the value's,
    /// newlines too (a key file's lines).
    pub(crate) fn pasted(&mut self, text: &str) {
        if let Some(entry) = &mut self.entering {
            entry.value.0.push_str(text);
        }
    }
}

fn load() -> Effect {
    Effect::Request(Request::Secrets(SecretCall::Load))
}

impl App {
    /// `/secrets`: the Settings screen, on its secrets once they're listed;
    /// what it shows loads.
    pub(crate) fn open_secrets(&mut self) -> Vec<Effect> {
        self.go_to_secrets(None)
    }

    /// `/connect <server>`: open the secrets, and connect the server once
    /// it's listed, if you're still in them then.
    pub(crate) fn connect_server(&mut self, server: &str) -> Vec<Effect> {
        self.go_to_secrets(Some(server.to_string()))
    }

    fn go_to_secrets(&mut self, connecting: Option<String>) -> Vec<Effect> {
        let effects = self.go_to_place(&Place::Settings, Focus::Within);
        // Going there ended what the page waited for before.
        self.secrets.connecting = connecting;
        self.settings.to_secrets = true;
        self.land_on_secrets();
        effects
    }

    /// What forged said: the list, or a value kept or removed, which the
    /// list shows once it's loaded again.
    pub(crate) fn secrets_msg(&mut self, msg: SecretsMsg) -> Vec<Effect> {
        match msg {
            SecretsMsg::Listed(list, servers) => {
                self.keep_line_shown(|app| {
                    app.secrets.list = Some(list);
                    app.secrets.servers = servers;
                    app.secrets.unlisted = None;
                });
                self.drop_value_without_line();
                self.land_on_secrets();
                // With the keys elsewhere you'd type its token there.
                let in_them = self.key_mode() == KeyMode::Within(Screen::Settings);
                let asked = self.secrets.connecting.take().filter(|_| in_them);
                let Some(id) = asked else {
                    return self.relisted();
                };
                let found = self.secrets.to_connect().find(|s| s.id == id);
                let Some(server) = found.cloned() else {
                    self.note(&format!(
                        "no server `{id}` in mcp/servers.toml needs connecting"
                    ));
                    return Vec::new();
                };
                self.settings.selected = Line::Server(id);
                self.settings.read = None;
                self.connect(&server)
            }
            SecretsMsg::Unlisted(why) => {
                self.unsay_secrets();
                self.settings.to_secrets = false;
                self.secrets.connecting = None;
                self.keep_line_shown(|app| app.secrets.unlisted = Some(why));
                Vec::new()
            }
            SecretsMsg::Changed { line, note } => {
                self.note(&note);
                self.keep_line_shown(|app| app.secrets.forget_failed(&line));
                vec![load()]
            }
            SecretsMsg::Failed { line, why } => {
                self.say_failed(&line, &why);
                Vec::new()
            }
            SecretsMsg::SignIn { server, page } => {
                self.note(&format!("Sign in to {server} in your browser: {page}"));
                vec![
                    Effect::OpenPage(page),
                    Effect::Request(Request::Secrets(SecretCall::SignedIn(server))),
                ]
            }
        }
    }

    /// Connect `server`: start its sign-in, or type its token or first key.
    fn connect(&mut self, server: &McpServerInfo) -> Vec<Effect> {
        let names = match &server.connect {
            McpConnect::Nothing => return Vec::new(),
            McpConnect::SignIn => {
                let call = SecretCall::SignIn(server.id.clone());
                return vec![Effect::Request(Request::Secrets(call))];
            }
            McpConnect::Token => vec!["token".to_string()],
            McpConnect::Values(names) => names.clone(),
        };
        let mut names = names.into_iter();
        self.secrets.entering = names.next().map(|name| Entry {
            name,
            value: Hidden::default(),
            server: Some(Connecting {
                id: server.id.clone(),
                given: Vec::new(),
                after: names.collect(),
            }),
        });
        Vec::new()
    }

    /// A key while a value is typed, which takes it whatever it is, or while
    /// the rest of one that was cut short is, which nobody gets; `None` while
    /// neither is.
    pub(in crate::tui) fn secrets_entering_key(&mut self, key: KeyEvent) -> Option<Vec<Effect>> {
        if self.secrets.cut_short {
            self.secrets.cut_short = !matches!(key.code, KeyCode::Enter | KeyCode::Esc);
            return Some(Vec::new());
        }
        let entry = self.secrets.entering.take()?;
        Some(self.entry_key(entry, key))
    }

    /// `⏎` or `s` on the secret or server `line` names: type a secret's
    /// value, or connect a server.
    pub(in crate::tui) fn set_secret(&mut self, line: &Line) -> Vec<Effect> {
        // Where a click left the page, the row you type in may not show.
        self.settings.read = None;
        // It stays the lit one, whatever is listed meanwhile.
        self.settings.selected = line.clone();
        self.secrets.forget_failed(line);
        match self.secrets.find(line) {
            Some(Item::Secret(s)) => {
                self.secrets.entering = Some(Entry {
                    name: s.name.clone(),
                    value: Hidden::default(),
                    server: None,
                });
                Vec::new()
            }
            Some(Item::Server(s)) => {
                let server = s.clone();
                self.connect(&server)
            }
            None => Vec::new(),
        }
    }

    /// `d` on the secret or server `line` names: ask to delete a value set
    /// here, or to disconnect a server connected here.
    pub(in crate::tui) fn ask_to_delete(&mut self, line: &Line) {
        match self.secrets.find(line) {
            Some(Item::Secret(s)) if s.set => {
                let name = s.name.clone();
                self.warn_of_secret(&name);
            }
            Some(Item::Server(s)) if s.connected => {
                let server = s.clone();
                self.warn_of_server(&server);
            }
            _ => {}
        }
    }

    /// A key while a value is typed: every character is part of it, `⏎`
    /// sends it and `esc` drops it.
    fn entry_key(&mut self, mut entry: Entry, key: KeyEvent) -> Vec<Effect> {
        match key.code {
            KeyCode::Esc => return Vec::new(),
            KeyCode::Enter if entry.value.is_empty() => {}
            KeyCode::Enter => return self.entered(entry),
            KeyCode::Backspace => {
                entry.value.0.pop();
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                entry.value.0.push(c);
            }
            _ => {}
        }
        self.secrets.entering = Some(entry);
        Vec::new()
    }

    /// A value typed: a secret's is sent; a server's is sent with the
    /// others once the last is typed.
    fn entered(&mut self, entry: Entry) -> Vec<Effect> {
        let call = match entry.server {
            None => SecretCall::Set {
                name: entry.name,
                value: entry.value,
            },
            Some(mut connecting) => {
                connecting.given.push((entry.name, entry.value));
                if !connecting.after.is_empty() {
                    let name = connecting.after.remove(0);
                    self.secrets.entering = Some(Entry {
                        name,
                        value: Hidden::default(),
                        server: Some(connecting),
                    });
                    return Vec::new();
                }
                SecretCall::Connect {
                    server: connecting.id,
                    values: connecting.given,
                }
            }
        };
        vec![Effect::Request(Request::Secrets(call))]
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::app::Msg;
    use crate::tui::keys::tests::{press, type_text, with_bots};
    use crate::tui::view::tests::{flat, screen};
    use forge_proto::SecretUse;

    pub(crate) fn secret(name: &str, set: bool) -> SecretInfo {
        SecretInfo {
            name: name.into(),
            set,
            store: "file".into(),
            used_by: vec![SecretUse {
                bot: "developer".into(),
                commands: vec!["npm test".into()],
            }],
            last_used_ms: None,
        }
    }

    /// An app on the Settings screen's secrets, with two secrets and two
    /// servers listed.
    pub(crate) fn on_secrets() -> App {
        let mut app = with_bots();
        app.open_secrets();
        app.update(Msg::Secrets(SecretsMsg::Listed(
            vec![
                secret("DATABASE_URL", false),
                secret("STRIPE_TEST_KEY", true),
            ],
            vec![
                server(
                    "db",
                    McpConnect::Values(vec!["DB_USER".into(), "DB_KEY".into()]),
                ),
                server("docs", McpConnect::SignIn),
            ],
        )));
        app
    }

    pub(crate) fn server(id: &str, connect: McpConnect) -> McpServerInfo {
        McpServerInfo {
            id: id.into(),
            reach: format!("https://{id}.example/mcp"),
            instances: "shared".into(),
            running: false,
            tools: None,
            last_error: None,
            connect,
            connected: id == "docs",
        }
    }

    pub(crate) fn typed(app: &mut App, text: &str) {
        for c in text.chars() {
            assert!(press(app, KeyCode::Char(c)).is_empty(), "{c} sends nothing");
        }
    }

    /// Settings' own keys (`s`, `d`, `space`, `j`, `k`) and the ones that
    /// start a command or the shell are a value's characters like any other.
    #[test]
    fn every_character_of_a_value_is_kept_and_acts_on_nothing_else() {
        let mut app = on_secrets();
        let line = app.settings_line();
        press(&mut app, KeyCode::Char('s'));
        for c in "v jk/sd!vY@#".chars() {
            assert_eq!(press(&mut app, KeyCode::Char(c)), [], "{c:?}");
        }
        assert!(!app.details.shown(), "v switched nothing");
        assert_eq!(app.settings_line(), line);
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [Effect::Request(Request::Secrets(SecretCall::Set {
                name: "DATABASE_URL".into(),
                value: Hidden("v jk/sd!vY@#".into()),
            }))]
        );
    }

    #[test]
    fn a_value_is_typed_hidden_and_sent_only_on_enter() {
        let mut app = on_secrets();
        assert_eq!(app.settings_line(), Line::Secret("DATABASE_URL".into()));
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char('s'));
        typed(&mut app, "sk_test_1yd");
        press(&mut app, KeyCode::Backspace);
        let entry = app.secrets.entering.as_ref().unwrap();
        assert_eq!(entry.name, "STRIPE_TEST_KEY");
        assert_eq!(entry.value.len(), 10);
        assert!(
            !format!("{:?}", app.secrets).contains("sk_test"),
            "never printed"
        );
        let sent = press(&mut app, KeyCode::Enter);
        assert_eq!(
            sent,
            vec![Effect::Request(Request::Secrets(SecretCall::Set {
                name: "STRIPE_TEST_KEY".into(),
                value: Hidden("sk_test_1y".into()),
            }))]
        );
        assert!(
            app.secrets.entering.is_none(),
            "nothing kept after it's sent"
        );
        assert!(!format!("{sent:?}").contains("sk_test"));
    }

    #[test]
    fn the_page_shows_where_each_secret_goes_and_a_typed_value_only_as_dots() {
        let mut app = on_secrets();
        press(&mut app, KeyCode::Down);
        let shown = screen(&app, 120, 30);
        assert!(shown.contains("DATABASE_URL"), "{shown}");
        assert!(shown.contains("not set here · for developer"), "{shown}");
        assert!(
            shown.contains("set · for developer · not given yet"),
            "{shown}"
        );
        let gets_it = "Only developer's npm test gets it.";
        assert!(shown.contains(gets_it), "{shown}");
        assert!(!shown.contains("never shown"), "until it matters: {shown}");
        press(&mut app, KeyCode::Char('s'));
        typed(&mut app, "sk_test_1yd");
        let shown = screen(&app, 120, 30);
        let kept = "Kept in Forge home (files only you can read) and never shown.";
        for said in [kept, gets_it, "STRIPE_TEST_KEY: •••••••••••"] {
            assert!(shown.contains(said), "{said}: {shown}");
        }
        assert!(!shown.contains("sk_test"), "{shown}");
    }

    /// Whoever gets a secret is named, each command whole, and a rule for
    /// several commands never reads as one that was cut.
    #[test]
    fn every_command_that_gets_a_secret_is_named() {
        let used = |bot: &str, commands: &[&str]| SecretUse {
            bot: bot.into(),
            commands: commands.iter().map(ToString::to_string).collect(),
        };
        for (used_by, says) in [
            (
                vec![used("qa", &["npm test"])],
                "Only qa's npm test gets it.",
            ),
            (
                vec![used("qa", &["npm run …"])],
                "Only these get it: qa · npm run …",
            ),
            (
                vec![used("qa", &["npm test", "make e2e"]), used("lead", &["ls"])],
                "Only these get it: qa · npm test qa · make e2e lead · ls",
            ),
        ] {
            let mut app = on_secrets();
            let secret = SecretInfo {
                store: "keychain".into(),
                used_by,
                ..secret("DATABASE_URL", false)
            };
            app.update(Msg::Secrets(SecretsMsg::Listed(vec![secret], Vec::new())));
            for size in [(60, 20), (80, 24), (164, 44)] {
                let shown = screen(&app, size.0, size.1);
                assert!(flat(&shown).contains(says), "{says}: {shown}");
            }
            press(&mut app, KeyCode::Enter);
            let shown = flat(&screen(&app, 80, 24));
            let whole = format!("Kept in this Mac's Keychain and never shown. {says}");
            assert!(shown.contains(&whole), "{whole}: {shown}");
        }
    }

    /// Why they can't be read stands on the page until they can, over what
    /// was read before.
    #[test]
    fn secrets_that_cant_be_read_say_why_and_stay() {
        let mut app = with_bots();
        app.open_secrets();
        let refused = || Msg::Secrets(SecretsMsg::Unlisted("forged: refused".into()));
        let noted = app.entries().len();
        app.update(refused());
        app.update(refused());
        assert_eq!(app.entries().len(), noted, "the page says it");
        let why = "Secrets and servers × can't be read: forged: refused";
        let shown = screen(&app, 80, 24);
        assert!(flat(&shown).contains(why), "{shown}");
        assert!(!shown.contains("loading the secrets"), "{shown}");

        let mut app = on_secrets();
        app.update(refused());
        let shown = screen(&app, 80, 40);
        for said in [why, "› DATABASE_URL", "docs"] {
            assert!(
                flat(&shown).contains(said) || shown.contains(said),
                "{said}: {shown}"
            );
        }
        let (secrets, servers) = (app.secrets.secrets().to_vec(), app.secrets.servers.clone());
        app.update(Msg::Secrets(SecretsMsg::Listed(secrets, servers)));
        let shown = screen(&app, 80, 40);
        assert!(!shown.contains("can't be read"), "{shown}");
    }

    #[test]
    fn a_pasted_value_is_kept_whole_and_elsewhere_a_paste_is_never_keys() {
        let mut app = on_secrets();
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char('s'));
        let key = "-----BEGIN KEY-----\nsdyk\n-----END KEY-----\n";
        assert!(app.paste(key).is_empty(), "nothing sent, nothing deleted");
        assert!(app.dialog.is_none());
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            vec![Effect::Request(Request::Secrets(SecretCall::Set {
                name: "STRIPE_TEST_KEY".into(),
                value: Hidden(key.into()),
            }))]
        );
        // Not typing a value: as keys, `d` then `y` would delete, and `!`
        // then ⏎ would run what follows in your shell. A paste isn't keys.
        press(&mut app, KeyCode::Char('s'));
        press(&mut app, KeyCode::Esc);
        assert!(app.paste("dy!ls\n").is_empty());
        assert!(app.dialog.is_none() && app.secrets.entering.is_none());
        assert_eq!(app.screen, Screen::Settings);
        assert!(app.composer.is_empty());
        // In the composer it's text, sent only on ⏎.
        let mut app = with_bots();
        assert!(app.paste("hi\nthere\u{1b}[2J").is_empty());
        assert_eq!(app.composer.text(), "hi\nthere");
        assert!(!press(&mut app, KeyCode::Enter).is_empty());
    }

    #[test]
    fn esc_drops_a_typed_value_and_enter_sends_no_empty_one() {
        let mut app = on_secrets();
        press(&mut app, KeyCode::Char('s'));
        assert!(press(&mut app, KeyCode::Enter).is_empty(), "nothing typed");
        typed(&mut app, "abc");
        assert!(press(&mut app, KeyCode::Esc).is_empty());
        assert!(app.secrets.entering.is_none());
        assert_eq!(
            (app.screen, app.focus()),
            (Screen::Settings, Focus::Within),
            "esc left the value, not the secrets"
        );
    }

    #[test]
    fn only_a_value_set_here_can_be_deleted_and_only_after_y() {
        let mut app = on_secrets();
        press(&mut app, KeyCode::Char('d'));
        assert!(app.dialog.is_none(), "DATABASE_URL isn't set here");
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char('d'));
        assert!(press(&mut app, KeyCode::Char('x')).is_empty(), "kept");
        press(&mut app, KeyCode::Char('d'));
        assert_eq!(
            press(&mut app, KeyCode::Char('y')),
            vec![Effect::Request(Request::Secrets(SecretCall::Delete(
                "STRIPE_TEST_KEY".into()
            )))]
        );
    }

    #[test]
    fn a_servers_keys_are_typed_hidden_one_by_one_and_sent_together() {
        let mut app = on_secrets();
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Down);
        assert_eq!(app.settings_line(), Line::Server("db".into()));
        assert!(
            matches!(app.secrets.find(&app.settings_line()), Some(Item::Server(s)) if s.id == "db"),
            "a server isn't a secret"
        );
        press(&mut app, KeyCode::Char('s'));
        typed(&mut app, "alice");
        assert!(
            press(&mut app, KeyCode::Enter).is_empty(),
            "one more to type"
        );
        assert_eq!(app.secrets.entering.as_ref().unwrap().name, "DB_KEY");
        typed(&mut app, "k_db_1");
        let shown = screen(&app, 120, 30);
        assert!(shown.contains("db DB_KEY: ••••••"), "{shown}");
        assert!(
            !shown.contains("k_db_1") && !shown.contains("alice"),
            "{shown}"
        );
        let sent = press(&mut app, KeyCode::Enter);
        assert_eq!(
            sent,
            vec![Effect::Request(Request::Secrets(SecretCall::Connect {
                server: "db".into(),
                values: vec![
                    ("DB_USER".into(), Hidden("alice".into())),
                    ("DB_KEY".into(), Hidden("k_db_1".into())),
                ],
            }))]
        );
        assert!(!format!("{sent:?}").contains("k_db_1"));
        assert!(app.secrets.entering.is_none());
    }

    #[test]
    fn a_servers_address_stands_above_its_token_with_details_off() {
        let mut app = crate::tui::settings::lines::tests::on_factory();
        assert!(!app.details.shown());
        crate::tui::settings::lines::tests::select(&mut app, &Line::Server("github".into()));
        let shown = screen(&app, 80, 24);
        assert!(shown.contains("https://github.example/mcp"), "{shown}");
        press(&mut app, KeyCode::Char('s'));
        assert!(app.secrets.entering.is_some(), "s takes its token");
        typed(&mut app, "ghp_1");
        let shown = screen(&app, 80, 24);
        let address = shown.find("https://github.example/mcp");
        let prompt = shown.find("•••••");
        assert!(
            address.is_some_and(|a| prompt.is_some_and(|p| a < p)),
            "the address stands above the token being typed: {shown}"
        );
        assert!(!shown.contains("ghp_1"), "{shown}");
    }

    #[test]
    fn connect_signs_in_in_your_browser_and_waits() {
        let mut app = with_bots();
        let effects = app.connect_server("docs");
        assert!(effects.contains(&load()), "{effects:?}");
        let listed = SecretsMsg::Listed(Vec::new(), vec![server("docs", McpConnect::SignIn)]);
        assert_eq!(
            app.update(Msg::Secrets(listed)),
            vec![Effect::Request(Request::Secrets(SecretCall::SignIn(
                "docs".into()
            )))]
        );
        let page = "https://auth.example/authorize?client_id=c".to_string();
        let started = SecretsMsg::SignIn {
            server: "docs".into(),
            page: page.clone(),
        };
        assert_eq!(
            app.update(Msg::Secrets(started)),
            vec![
                Effect::OpenPage(page),
                Effect::Request(Request::Secrets(SecretCall::SignedIn("docs".into()))),
            ]
        );
        let shown = screen(&app, 120, 30);
        assert!(shown.contains("docs"), "{shown}");
        assert!(shown.contains("connected"), "{shown}");
        assert!(!shown.contains("needs connecting"), "{shown}");
    }

    #[test]
    fn connect_names_a_server_that_needs_nothing_or_isnt_there() {
        let mut app = with_bots();
        app.connect_server("jira");
        let listed = SecretsMsg::Listed(Vec::new(), vec![server("docs", McpConnect::SignIn)]);
        assert!(app.update(Msg::Secrets(listed)).is_empty());
        assert!(app.secrets.entering.is_none());
        let noted = &app.logs[&app.current].entries.last().unwrap().text;
        assert_eq!(
            noted,
            "no server `jira` in mcp/servers.toml needs connecting"
        );

        // One that needs nothing isn't in Settings.
        app.connect_server("files");
        let listed = SecretsMsg::Listed(Vec::new(), vec![server("files", McpConnect::Nothing)]);
        assert!(app.update(Msg::Secrets(listed)).is_empty());
        assert!(app.secrets.entering.is_none());
        let noted = &app.logs[&app.current].entries.last().unwrap().text;
        assert_eq!(
            noted,
            "no server `files` in mcp/servers.toml needs connecting"
        );
        // Nor can it be selected, for keys to connect or disconnect it.
        assert!(
            !app.settings_lines().contains(&Line::Server("files".into())),
            "{:?}",
            app.settings_lines()
        );
        // And ⏎ or s on it, were it reached, connects nothing.
        assert_eq!(app.set_secret(&Line::Server("files".into())), []);
        assert!(app.secrets.entering.is_none());
    }

    #[test]
    fn slash_secrets_opens_settings_on_the_secrets() {
        let mut app = with_bots();
        type_text(&mut app, "/secrets");
        let effects = press(&mut app, KeyCode::Enter);
        assert_eq!((app.screen, app.focus()), (Screen::Settings, Focus::Within));
        assert!(effects.contains(&load()), "{effects:?}");
        assert_eq!(
            app.settings_line(),
            Line::default(),
            "nothing listed yet: the first line"
        );
        let shown = screen(&app, 80, 24);
        assert!(shown.contains("loading the secrets…"), "{shown}");
        app.update(Msg::Secrets(SecretsMsg::Listed(
            vec![secret("DATABASE_URL", false)],
            Vec::new(),
        )));
        assert_eq!(
            app.settings_line(),
            Line::Secret("DATABASE_URL".into()),
            "on the secrets once they're listed"
        );
        let shown = screen(&app, 80, 24);
        assert!(shown.contains("› DATABASE_URL"), "{shown}");
        assert!(shown.contains("not set here"), "{shown}");
        assert!(!shown.contains("loading the secrets"), "{shown}");

        // Listed already, it lands at once.
        type_text(&mut app, "/secrets");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.settings_line(), Line::Secret("DATABASE_URL".into()));
    }

    /// The page has no part for secrets nobody is granted: the prompt's
    /// rule says so where you asked for them, until your next key.
    #[test]
    fn slash_secrets_says_that_there_are_none() {
        let none = "No bot is granted a secret: a bot.toml grants one, under [permissions]";
        let docs = || server("docs", McpConnect::SignIn);
        for (servers, line) in [
            (Vec::new(), Line::default()),
            (vec![docs()], Line::Server("docs".into())),
        ] {
            let mut app = with_bots();
            type_text(&mut app, "/secrets");
            press(&mut app, KeyCode::Enter);
            app.update(Msg::Secrets(SecretsMsg::Listed(Vec::new(), servers)));
            assert_eq!(app.settings_line(), line);
            let shown = screen(&app, 80, 24);
            assert!(shown.contains(none), "{shown}");
            press(&mut app, KeyCode::Down);
            let shown = screen(&app, 80, 24);
            assert!(!shown.contains("No bot is granted"), "{shown}");
        }
        // `/connect` comes for a server, and `/settings` for no secret.
        for ask in ["/connect docs", "/settings"] {
            let mut app = with_bots();
            type_text(&mut app, ask);
            press(&mut app, KeyCode::Enter);
            let shown = screen(&app, 80, 24);
            assert!(!shown.contains("loading the secrets"), "{ask}: {shown}");
            app.update(Msg::Secrets(SecretsMsg::Listed(Vec::new(), vec![docs()])));
            let shown = screen(&app, 80, 24);
            assert!(!shown.contains("No bot is granted"), "{ask}: {shown}");
        }
    }

    /// What `/secrets` waits to say is said there or not at all.
    #[test]
    fn a_page_you_left_before_the_list_came_says_nothing_elsewhere() {
        for gone_to in [Screen::Knowledge, Screen::Factory] {
            let mut app = with_bots();
            app.open_secrets();
            app.show(gone_to, Focus::Within);
            app.update(Msg::Secrets(SecretsMsg::Listed(Vec::new(), Vec::new())));
            assert_eq!(app.page_said(), None, "{gone_to:?}");
        }
    }

    /// `/connect` takes a token or signs in only where you see it: once you
    /// left, by any way, no list starts it, also not once you're back.
    #[test]
    fn leaving_before_the_list_came_ends_connect() {
        type Way = (&'static str, fn(&mut App));
        let ways: [Way; 3] = [
            ("another page", |app| {
                app.show(Screen::Knowledge, Focus::Within);
            }),
            ("another page and back", |app| {
                app.show(Screen::Knowledge, Focus::Within);
                app.show(Screen::Settings, Focus::Within);
            }),
            ("the places over the page", |app| {
                press(app, KeyCode::Esc);
                assert!(!app.page_on_screen());
            }),
        ];
        for (how, leave) in ways {
            for connect in [McpConnect::Token, McpConnect::SignIn] {
                let mut app = with_bots();
                app.connect_server("docs");
                leave(&mut app);
                let noted = app.entries().len();
                let listed = || {
                    let docs = server("docs", connect.clone());
                    Msg::Secrets(SecretsMsg::Listed(Vec::new(), vec![docs]))
                };
                assert_eq!(app.update(listed()), [], "{how}: nothing starts");
                assert_eq!(app.secrets.entering, None, "{how}");
                app.show(Screen::Settings, Focus::Within);
                assert_eq!(app.update(listed()), [], "{how}: nor later");
                assert_eq!(app.secrets.entering, None, "{how}: nor later");
                app.update(Msg::Disconnected);
                assert_eq!(app.entries().len(), noted, "{how}: nothing to say");
                assert!(!screen(&app, 80, 24).contains("not kept"), "{how}");
            }
        }
    }

    #[test]
    fn a_move_before_the_secrets_are_listed_keeps_its_line() {
        let mut app = with_bots();
        app.open_secrets();
        press(&mut app, KeyCode::Down);
        app.update(Msg::Secrets(SecretsMsg::Listed(
            vec![secret("DATABASE_URL", false)],
            Vec::new(),
        )));
        assert_eq!(
            app.settings_line(),
            Line::Mac(crate::tui::settings::Setting::Mouse)
        );
    }

    #[test]
    fn a_server_is_disconnected_only_after_y() {
        let mut app = on_secrets();
        for _ in 0..3 {
            press(&mut app, KeyCode::Down);
        }
        press(&mut app, KeyCode::Char('d'));
        assert!(press(&mut app, KeyCode::Char('n')).is_empty(), "kept");
        assert!(app.dialog.is_none());
        press(&mut app, KeyCode::Char('d'));
        assert_eq!(
            press(&mut app, KeyCode::Char('y')),
            vec![Effect::Request(Request::Secrets(SecretCall::Disconnect(
                "docs".into()
            )))]
        );
        press(&mut app, KeyCode::Up);
        press(&mut app, KeyCode::Char('d'));
        assert!(app.dialog.is_none(), "db isn't connected");
    }
}
