//! The Secrets page (spec §16.2, `/secrets`): every secret the factory's
//! bots are granted, by name, with the bots and commands that are given it,
//! whether it's set on this Mac and when a command was last given it; then
//! the MCP servers that `/connect` gives something (spec §11, ADR 9), and
//! whether each is connected here.
//!
//! `s` sets or replaces the selected secret's value, typed on one line that
//! shows a dot for each character; `⏎` keeps it and `esc` drops it. On a
//! server, `s` connects it: you sign in, in your browser, or type its token
//! or each of its keys the same way. `d` then `y` deletes this Mac's value,
//! or disconnects the server. A value is never shown, and the page never
//! holds one after it's sent: it goes to forged and nowhere else (not to
//! your editor, which would write it to a file).

use crate::tui::app::{App, Effect, Focus, Request, Screen};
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

/// The Secrets page's state.
#[derive(Debug, Clone, Default)]
pub struct SecretsPage {
    /// What forged listed, once it has.
    pub list: Option<Vec<SecretInfo>>,
    /// The servers `/connect` gives something.
    pub servers: Vec<McpServerInfo>,
    /// The line selected: a secret's name or a server's id (a secret's
    /// name is in capitals, a server's id isn't, so they never meet).
    pub selected: Option<String>,
    /// A value being typed for a secret or a server.
    pub entering: Option<Entry>,
    /// What `d` asked: deleting a secret's value or disconnecting a
    /// server, sent on `y`; any other key keeps it.
    pub deleting: Option<SecretCall>,
    /// The server `/connect` named, to connect once the page is listed.
    pub connecting: Option<String>,
}

/// A line of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item<'a> {
    Secret(&'a SecretInfo),
    Server(&'a McpServerInfo),
}

impl<'a> Item<'a> {
    fn key(self) -> &'a str {
        match self {
            Self::Secret(s) => &s.name,
            Self::Server(s) => &s.id,
        }
    }
}

/// A value being typed: for the secret `name`, or, with `server`, the
/// server's token or one of its keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub value: Hidden,
    pub server: Option<Connecting>,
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
    /// A value kept or removed, or a server connected, as this note says.
    Changed(String),
    /// A sign-in started: its page, to open in your browser.
    SignIn { server: String, page: String },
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

impl SecretsPage {
    pub fn secrets(&self) -> &[SecretInfo] {
        self.list.as_deref().unwrap_or_default()
    }

    /// Every line: the secrets, then the servers.
    pub fn items(&self) -> Vec<Item<'_>> {
        let secrets = self.secrets().iter().map(Item::Secret);
        secrets
            .chain(self.servers.iter().map(Item::Server))
            .collect()
    }

    /// The selected line: the one picked if it's still listed, else the
    /// first.
    pub fn picked(&self) -> Option<Item<'_>> {
        let all = self.items();
        self.selected
            .as_ref()
            .and_then(|key| all.iter().copied().find(|i| i.key() == key))
            .or_else(|| all.first().copied())
    }

    /// The selected secret, if a secret is selected.
    pub fn current(&self) -> Option<&SecretInfo> {
        match self.picked()? {
            Item::Secret(s) => Some(s),
            Item::Server(_) => None,
        }
    }

    /// Whether a value is being typed or a delete waits for `y`.
    pub fn entering(&self) -> bool {
        self.entering.is_some() || self.deleting.is_some()
    }

    /// Text pasted while a value is typed: all of it is the value's,
    /// newlines too (a key file's lines).
    pub(crate) fn pasted(&mut self, text: &str) {
        if let Some(entry) = &mut self.entering {
            entry.value.0.push_str(text);
        }
    }

    fn pick(&mut self, by: isize) {
        let all = self.items();
        let at = self
            .picked()
            .and_then(|c| all.iter().position(|i| i.key() == c.key()))
            .unwrap_or(0);
        let to = at
            .saturating_add_signed(by)
            .min(all.len().saturating_sub(1));
        self.selected = all.get(to).map(|i| i.key().to_string());
    }
}

fn load() -> Effect {
    Effect::Request(Request::Secrets(SecretCall::Load))
}

impl App {
    /// Open the Secrets page; its list loads.
    pub(crate) fn open_secrets(&mut self) -> Vec<Effect> {
        self.secrets.entering = None;
        self.secrets.deleting = None;
        let mut effects = self.show(Screen::Secrets, Focus::Within);
        effects.push(load());
        effects
    }

    /// `/connect <server>`: open the Secrets page, and connect the server
    /// once it's listed.
    pub(crate) fn connect_server(&mut self, server: &str) -> Vec<Effect> {
        let effects = self.open_secrets();
        self.secrets.connecting = Some(server.to_string());
        effects
    }

    /// What forged said: the list, or a value kept or removed, which the
    /// list shows once it's loaded again.
    pub(crate) fn secrets_msg(&mut self, msg: SecretsMsg) -> Vec<Effect> {
        match msg {
            SecretsMsg::Listed(list, servers) => {
                self.secrets.list = Some(list);
                self.secrets.servers = servers;
                let Some(id) = self.secrets.connecting.take() else {
                    return Vec::new();
                };
                let Some(server) = self.secrets.servers.iter().find(|s| s.id == id).cloned() else {
                    self.note(&format!(
                        "no server `{id}` in mcp/servers.toml needs connecting"
                    ));
                    return Vec::new();
                };
                self.secrets.selected = Some(id);
                self.connect(&server)
            }
            SecretsMsg::Changed(note) => {
                self.note(&note);
                vec![load()]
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

    /// A key on the Secrets page.
    pub(super) fn secrets_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        if let Some(entry) = self.secrets.entering.take() {
            return self.entry_key(entry, key);
        }
        if let Some(call) = self.secrets.deleting.take() {
            if key.code == KeyCode::Char('y') {
                return vec![Effect::Request(Request::Secrets(call))];
            }
            return Vec::new();
        }
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.secrets.pick(-1),
            KeyCode::Down | KeyCode::Char('j') => self.secrets.pick(1),
            KeyCode::Esc => return self.show(Screen::Chat, Focus::Navigating),
            KeyCode::Char('s') => match self.secrets.picked() {
                Some(Item::Secret(s)) => {
                    self.secrets.entering = Some(Entry {
                        name: s.name.clone(),
                        value: Hidden::default(),
                        server: None,
                    });
                }
                Some(Item::Server(s)) => {
                    let server = s.clone();
                    return self.connect(&server);
                }
                None => {}
            },
            KeyCode::Char('d') => {
                self.secrets.deleting = match self.secrets.picked() {
                    Some(Item::Secret(s)) if s.set => Some(SecretCall::Delete(s.name.clone())),
                    Some(Item::Server(s)) if s.connected => {
                        Some(SecretCall::Disconnect(s.id.clone()))
                    }
                    _ => None,
                };
            }
            _ => {}
        }
        Vec::new()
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
    use crate::tui::keys::tests::{press, with_bots};
    use crate::tui::view::tests::screen;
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

    /// An app on the Secrets page, with two secrets listed.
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

    fn server(id: &str, connect: McpConnect) -> McpServerInfo {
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

    fn typed(app: &mut App, text: &str) {
        for c in text.chars() {
            assert!(press(app, KeyCode::Char(c)).is_empty(), "{c} sends nothing");
        }
    }

    #[test]
    fn a_value_is_typed_hidden_and_sent_only_on_enter() {
        let mut app = on_secrets();
        assert_eq!(app.secrets.current().unwrap().name, "DATABASE_URL");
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
        assert!(shown.contains("not set here"), "{shown}");
        assert!(shown.contains("set · not given yet"), "{shown}");
        assert!(shown.contains("developer · given to npm test"), "{shown}");
        press(&mut app, KeyCode::Char('s'));
        typed(&mut app, "sk_test_1yd");
        let shown = screen(&app, 120, 30);
        assert!(shown.contains("STRIPE_TEST_KEY: •••••••••••"), "{shown}");
        assert!(!shown.contains("sk_test"), "{shown}");
    }

    #[test]
    fn a_pasted_value_is_kept_whole_and_elsewhere_a_paste_is_its_keys() {
        let mut app = on_secrets();
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char('s'));
        let key = "-----BEGIN KEY-----\nsdyk\n-----END KEY-----\n";
        assert!(app.paste(key).is_empty(), "nothing sent, nothing deleted");
        assert!(app.secrets.deleting.is_none());
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            vec![Effect::Request(Request::Secrets(SecretCall::Set {
                name: "STRIPE_TEST_KEY".into(),
                value: Hidden(key.into()),
            }))]
        );
        // Not typing a value: the paste is keys, so `d` then `y` would
        // delete, as typing them does.
        press(&mut app, KeyCode::Char('s'));
        press(&mut app, KeyCode::Esc);
        assert!(app.paste("j").is_empty());
        assert!(
            matches!(app.secrets.picked(), Some(Item::Server(s)) if s.id == "db"),
            "j went down, past the last secret"
        );
        let (mut pasted, mut typed_in) = (with_bots(), with_bots());
        let sent = pasted.paste("hi\n");
        typed(&mut typed_in, "hi");
        assert_eq!(
            sent,
            press(&mut typed_in, KeyCode::Enter),
            "as typing it would"
        );
        assert_eq!(pasted.composer.text(), typed_in.composer.text());
        assert!(!sent.is_empty());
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
            app.screen,
            Screen::Secrets,
            "esc left the value, not the page"
        );
    }

    #[test]
    fn only_a_value_set_here_can_be_deleted_and_only_after_y() {
        let mut app = on_secrets();
        press(&mut app, KeyCode::Char('d'));
        assert!(
            app.secrets.deleting.is_none(),
            "DATABASE_URL isn't set here"
        );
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
        assert!(matches!(app.secrets.picked(), Some(Item::Server(s)) if s.id == "db"));
        assert!(app.secrets.current().is_none(), "a server isn't a secret");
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
        assert!(shown.contains("signs in · connected"), "{shown}");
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
    }

    #[test]
    fn a_server_is_disconnected_only_after_y() {
        let mut app = on_secrets();
        for _ in 0..3 {
            press(&mut app, KeyCode::Down);
        }
        press(&mut app, KeyCode::Char('d'));
        assert!(press(&mut app, KeyCode::Char('n')).is_empty(), "kept");
        assert!(app.secrets.deleting.is_none());
        press(&mut app, KeyCode::Char('d'));
        assert_eq!(
            press(&mut app, KeyCode::Char('y')),
            vec![Effect::Request(Request::Secrets(SecretCall::Disconnect(
                "docs".into()
            )))]
        );
        press(&mut app, KeyCode::Up);
        press(&mut app, KeyCode::Char('d'));
        assert!(app.secrets.deleting.is_none(), "db isn't connected");
    }
}
