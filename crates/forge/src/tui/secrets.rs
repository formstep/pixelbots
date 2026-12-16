//! The Secrets page (spec §16.2, `/secrets`): every secret the factory's
//! bots are granted, by name, with the bots and commands that are given it,
//! whether it's set on this Mac and when a command was last given it.
//!
//! `s` sets or replaces the selected secret's value, typed on one line that
//! shows a dot for each character; `⏎` keeps it and `esc` drops it. `d`
//! then `y` deletes this Mac's value. A value is never shown, and the page
//! never holds one after it's sent: it goes to forged and nowhere else (not
//! to your editor, which would write it to a file).

use crate::tui::app::{App, Effect, Focus, Request, Screen};
use forge_proto::SecretInfo;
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
    /// The secret selected, by name.
    pub selected: Option<String>,
    /// A value being typed for a secret.
    pub entering: Option<Entry>,
    /// The secret `d` asked to delete: `y` deletes it, any other key keeps
    /// it.
    pub deleting: Option<String>,
}

/// A value being typed for the secret `name`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub value: Hidden,
}

/// What forged said for the Secrets page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecretsMsg {
    /// The factory's secrets.
    Listed(Vec<SecretInfo>),
    /// A value kept or removed, as this note says.
    Changed(String),
}

/// A call to forged for the Secrets page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecretCall {
    Load,
    Set { name: String, value: Hidden },
    Delete(String),
}

impl SecretsPage {
    pub fn secrets(&self) -> &[SecretInfo] {
        self.list.as_deref().unwrap_or_default()
    }

    /// The selected secret: the one picked if it's still listed, else the
    /// first.
    pub fn current(&self) -> Option<&SecretInfo> {
        let all = self.secrets();
        self.selected
            .as_ref()
            .and_then(|name| all.iter().find(|s| &s.name == name))
            .or_else(|| all.first())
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
        let all = self.secrets();
        let at = self
            .current()
            .and_then(|c| all.iter().position(|s| s.name == c.name))
            .unwrap_or(0);
        let to = at
            .saturating_add_signed(by)
            .min(all.len().saturating_sub(1));
        self.selected = all.get(to).map(|s| s.name.clone());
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

    /// What forged said: the list, or a value kept or removed, which the
    /// list shows once it's loaded again.
    pub(crate) fn secrets_msg(&mut self, msg: SecretsMsg) -> Vec<Effect> {
        match msg {
            SecretsMsg::Listed(list) => {
                self.secrets.list = Some(list);
                Vec::new()
            }
            SecretsMsg::Changed(note) => {
                self.note(&note);
                vec![load()]
            }
        }
    }

    /// A key on the Secrets page.
    pub(super) fn secrets_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        if let Some(entry) = self.secrets.entering.take() {
            return self.entry_key(entry, key);
        }
        if let Some(name) = self.secrets.deleting.take() {
            if key.code == KeyCode::Char('y') {
                return vec![Effect::Request(Request::Secrets(SecretCall::Delete(name)))];
            }
            return Vec::new();
        }
        let current = self.secrets.current().cloned();
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.secrets.pick(-1),
            KeyCode::Down | KeyCode::Char('j') => self.secrets.pick(1),
            KeyCode::Esc => return self.show(Screen::Chat, Focus::Navigating),
            KeyCode::Char('s') => {
                self.secrets.entering = current.map(|s| Entry {
                    name: s.name,
                    value: Hidden::default(),
                });
            }
            KeyCode::Char('d') => {
                self.secrets.deleting = current.filter(|s| s.set).map(|s| s.name);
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
            KeyCode::Enter => {
                let call = SecretCall::Set {
                    name: entry.name,
                    value: entry.value,
                };
                return vec![Effect::Request(Request::Secrets(call))];
            }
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
        app.update(Msg::Secrets(SecretsMsg::Listed(vec![
            secret("DATABASE_URL", false),
            secret("STRIPE_TEST_KEY", true),
        ])));
        app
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
        assert_eq!(app.secrets.current().unwrap().name, "STRIPE_TEST_KEY");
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
}
