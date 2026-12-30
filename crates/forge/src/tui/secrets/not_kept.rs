//! What isn't kept of what you set for a secret or a server (spec §17.2,
//! settings). What forged refused or couldn't do says why on its line, or in
//! the chat if you can't see that. A value half typed is dropped when you
//! leave the page, when the connection is lost and when its line goes; if
//! that's no key of yours, your fingers may go on, and nobody gets the rest.

use super::{Entry, SecretsPage};
use crate::tui::app::{App, Screen};
use crate::tui::settings::lines::Line;

impl SecretsPage {
    /// Why what you last asked for `line` wasn't done, while that's said.
    pub fn failed(&self, line: &Line) -> Option<&str> {
        let (_, why) = self.failed.iter().find(|(of, _)| of == line)?;
        Some(why)
    }

    pub(super) fn forget_failed(&mut self, line: &Line) {
        self.failed.retain(|(of, _)| of != line);
    }

    /// Settings closes or opens anew: a value half typed goes, and so does
    /// what was said on a line.
    pub(in crate::tui) fn left(&mut self) {
        self.entering = None;
        self.cut_short = false;
        self.failed.clear();
    }

    /// Drop the value being typed, if one is, by no key of yours; the line it
    /// was for.
    fn cut_off(&mut self) -> Option<Line> {
        let entry = self.entering.take()?;
        self.cut_short = true;
        Some(entry.line())
    }
}

impl App {
    /// Say why what you asked for `line` wasn't done: on it if it's there to
    /// be read, else in the chat, so that it's said once and never nowhere.
    pub(super) fn say_failed(&mut self, line: Line, why: String) {
        let there = self.screen == Screen::Settings
            && self.page_on_screen()
            && self.settings_lines().contains(&line);
        if !there {
            self.note(&why);
            return;
        }
        self.keep_line_shown(|app| {
            app.secrets.forget_failed(&line);
            app.secrets.failed.push((line, why));
        });
    }

    /// The connection is lost: a value half typed can't be kept, and isn't
    /// held until it can.
    pub(in crate::tui) fn drop_value_unconnected(&mut self) {
        if let Some(line) = self.secrets.cut_off() {
            let why = "not kept: the connection to Forge was lost";
            self.say_failed(line, why.into());
        }
    }

    /// Drop a value half typed whose line the list no longer has.
    pub(super) fn drop_value_without_line(&mut self) {
        let Some(line) = self.secrets.entering.as_ref().map(Entry::line) else {
            return;
        };
        if self.settings_lines().contains(&line) {
            return;
        }
        self.secrets.cut_off();
        if let Line::Secret(name) | Line::Server(name) = line {
            self.note(&format!(
                "{name} isn't in Settings any more; what you typed for it wasn't kept"
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::{Effect, Focus, Msg, Request};
    use crate::tui::keys::tests::{ctrl, hint_line, press, run, with_bots};
    use crate::tui::secrets::tests::{on_secrets, secret, server, typed};
    use crate::tui::secrets::{SecretCall, SecretsMsg};
    use crate::tui::settings::lines::tests::select;
    use crate::tui::view::tests::{flat, screen};
    use forge_proto::{McpConnect, RunStatus};
    use ratatui::crossterm::event::KeyCode;

    const SHORT: &str = "a secret's value is at least 8 characters";

    /// What happens to an app, by name.
    type Way = (&'static str, fn(&mut App));

    fn database() -> Line {
        Line::Secret("DATABASE_URL".into())
    }

    fn docs() -> Line {
        Line::Server("docs".into())
    }

    fn failed(app: &mut App, line: Line, why: &str) {
        let why = why.into();
        assert_eq!(
            app.update(Msg::Secrets(SecretsMsg::Failed { line, why })),
            []
        );
    }

    /// How often `app` says `why`: on its page, and in the chat it's in.
    fn says(app: &App, why: &str) -> (usize, usize) {
        let page = flat(&screen(app, 120, 40)).matches(why).count();
        let noted = app.entries().iter().filter(|e| e.text.contains(why));
        (page, noted.count())
    }

    /// `DATABASE_URL`'s value, half typed.
    fn half_typed() -> App {
        let mut app = on_secrets();
        press(&mut app, KeyCode::Enter);
        typed(&mut app, "sk_half");
        app
    }

    #[test]
    fn a_refused_value_says_why_on_its_line_until_the_next_enter_there() {
        let mut app = half_typed();
        assert_eq!(press(&mut app, KeyCode::Enter).len(), 1, "it's sent");
        failed(&mut app, database(), SHORT);
        assert_eq!(says(&app, SHORT), (1, 0));
        // Neither moving, nor a list, nor another line's `⏎` ends it.
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Esc);
        let (secrets, servers) = (app.secrets.secrets().to_vec(), app.secrets.servers.clone());
        app.update(Msg::Secrets(SecretsMsg::Listed(secrets, servers)));
        assert_eq!(says(&app, SHORT), (1, 0));
        press(&mut app, KeyCode::Up);
        press(&mut app, KeyCode::Enter);
        assert_eq!(says(&app, SHORT), (0, 0));
    }

    /// Two may fail one after the other, each on its line; the one that
    /// worked at last says so no more.
    #[test]
    fn each_line_says_its_own_until_it_worked_or_settings_opens_again() {
        let mut app = on_secrets();
        failed(&mut app, database(), SHORT);
        failed(&mut app, docs(), "you closed the sign-in");
        assert_eq!(says(&app, SHORT), (1, 0));
        assert_eq!(says(&app, "you closed the sign-in"), (1, 0));
        app.update(Msg::Secrets(SecretsMsg::Changed {
            line: docs(),
            note: "docs is connected".into(),
        }));
        assert_eq!(says(&app, "you closed the sign-in"), (0, 0));
        assert_eq!(says(&app, SHORT), (1, 0));

        app.show(Screen::Knowledge, Focus::Within);
        app.show(Screen::Settings, Focus::Within);
        assert_eq!(says(&app, SHORT), (0, 0));
    }

    /// Why a server failed before is of an older try: only the newest says
    /// why.
    #[test]
    fn a_connection_that_failed_says_why_once() {
        let mut app = on_secrets();
        let mut failing = server("docs", McpConnect::SignIn);
        failing.last_error = Some("401 Unauthorized".into());
        app.update(Msg::Secrets(SecretsMsg::Listed(Vec::new(), vec![failing])));
        select(&mut app, &docs());
        assert_eq!(says(&app, "× failed: 401 Unauthorized"), (1, 0));
        for why in ["you closed the sign-in", "401 Unauthorized"] {
            failed(&mut app, docs(), why);
            assert_eq!(says(&app, why), (1, 0), "{why}");
            assert_eq!(says(&app, "failed"), (0, 0), "{why}");
        }
    }

    /// Where nobody would read it on its line, it's said in the chat.
    #[test]
    fn what_fails_once_you_left_or_without_its_line_is_noted_and_only_there() {
        let ways: [Way; 3] = [
            ("another page", |app| {
                app.show(Screen::Knowledge, Focus::Within);
            }),
            ("the places over the page", |app| {
                let (width, height) = (80, 24);
                app.update(Msg::Resized { width, height });
                press(app, KeyCode::Esc);
                assert!(!app.page_on_screen());
            }),
            ("its line is gone", |app| {
                app.update(Msg::Secrets(SecretsMsg::Listed(Vec::new(), Vec::new())));
            }),
        ];
        for (how, leave) in ways {
            let mut app = on_secrets();
            leave(&mut app);
            failed(&mut app, database(), SHORT);
            let noted = app.entries().iter().filter(|e| e.text == SHORT);
            assert_eq!(noted.count(), 1, "{how}");
            assert_eq!(app.secrets.failed(&database()), None, "{how}");
        }
    }

    fn sends_a_value(effects: &[Effect]) -> bool {
        let sends = |e: &Effect| match e {
            Effect::Request(Request::Secrets(call)) => *call != SecretCall::Load,
            _ => false,
        };
        effects.iter().any(sends)
    }

    #[test]
    fn a_half_typed_value_goes_when_you_leave_the_page_in_any_way() {
        let ways: [Way; 3] = [
            ("^o", |app| {
                ctrl(app, 'o');
            }),
            ("a place", |app| {
                app.show(Screen::Knowledge, Focus::Within);
            }),
            ("a chat", |app| {
                app.go_to_chat("all", Focus::Typing);
            }),
        ];
        for (how, leave) in ways {
            let mut app = half_typed();
            app.update(Msg::Runs(vec![run(7, "all", RunStatus::Interrupted)]));
            leave(&mut app);
            assert_ne!(app.screen, Screen::Settings, "{how}");
            assert_eq!(app.secrets.entering, None, "{how}: at once");
            assert!(!sends_a_value(&press(&mut app, KeyCode::Enter)), "{how}");

            app.show(Screen::Settings, Focus::Within);
            for _ in 0..2 {
                let sent = press(&mut app, KeyCode::Enter);
                assert!(!sends_a_value(&sent), "{how}, back again");
            }
        }
    }

    /// The rest of what you type, whatever is in it: as keys, `d` and `y`
    /// would delete a value, `/` would open a chat and `!` the shell.
    fn nobody_gets_the_rest(app: &mut App, at: &str) {
        assert_eq!(app.secrets.entering, None, "{at}");
        assert_eq!(hint_line(app), "esc go on", "{at}");
        typed(app, "dy s/ls!ls");
        assert!(app.paste("dy").is_empty(), "{at}");
        assert_eq!((app.screen, &app.dialog), (Screen::Settings, &None), "{at}");
        assert!(app.composer.is_empty(), "{at}");
        assert_eq!(press(app, KeyCode::Enter), [], "{at}");
        assert_eq!(app.secrets.entering, None, "{at}: `⏎` only ended it");
        assert!(hint_line(app).contains("↑/↓ setting"), "{at}");
    }

    #[test]
    fn a_half_typed_value_goes_with_the_connection() {
        let connected = || Msg::Connected {
            daemon: "1".into(),
            factory: "acme".into(),
        };
        for back in [false, true] {
            let mut app = half_typed();
            app.update(Msg::Disconnected);
            assert_eq!(app.secrets.entering, None);
            if back {
                app.update(connected());
            }
            let why = "× not kept: the connection to Forge was lost";
            assert_eq!(says(&app, why), (1, 0));
            nobody_gets_the_rest(&mut app, &format!("back: {back}"));
            assert_eq!(says(&app, why), (1, 0), "until the next one there");
            press(&mut app, KeyCode::Enter);
            assert_eq!(says(&app, why), (0, 0));
            assert_eq!(press(&mut app, KeyCode::Enter), [], "nothing typed");
        }
    }

    #[test]
    fn a_half_typed_value_goes_with_its_line() {
        // The lit line is then one `⏎` or `d` would do something on.
        let mut app = half_typed();
        let left = || vec![secret("STRIPE_TEST_KEY", true)];
        app.update(Msg::Secrets(SecretsMsg::Listed(left(), Vec::new())));
        assert_eq!(
            says(&app, "DATABASE_URL isn't in Settings any more").1,
            1,
            "why it went"
        );
        nobody_gets_the_rest(&mut app, "a secret");

        let mut app = on_secrets();
        select(&mut app, &Line::Server("db".into()));
        press(&mut app, KeyCode::Enter);
        typed(&mut app, "alice");
        let open = server("db", McpConnect::Nothing);
        let docs = server("docs", McpConnect::SignIn);
        app.update(Msg::Secrets(SecretsMsg::Listed(left(), vec![open, docs])));
        nobody_gets_the_rest(&mut app, "a server that needs nothing now");
    }

    /// Listed again with it still there, you type on.
    #[test]
    fn a_list_that_has_its_line_leaves_a_half_typed_value() {
        let mut app = half_typed();
        let only = vec![secret("DATABASE_URL", false)];
        app.update(Msg::Secrets(SecretsMsg::Listed(only, Vec::new())));
        typed(&mut app, "_on");
        let entry = app.secrets.entering.clone().expect("still typed");
        assert_eq!(entry.value.len(), "sk_half_on".len());
    }

    /// The line you type on stays the lit one, also when one you were on
    /// before comes back.
    #[test]
    fn the_line_a_value_is_typed_on_stays_lit() {
        let mut app = with_bots();
        app.open_secrets();
        let listed = |names: &[&str]| {
            let secrets = names.iter().map(|name| secret(name, false)).collect();
            Msg::Secrets(SecretsMsg::Listed(secrets, Vec::new()))
        };
        app.update(listed(&["AAA", "BBB"]));
        app.update(listed(&["BBB"]));
        press(&mut app, KeyCode::Enter);
        app.update(listed(&["AAA", "BBB"]));
        assert_eq!(app.settings_line(), Line::Secret("BBB".into()));
        assert!(screen(&app, 80, 24).contains("BBB: ▏"));
    }
}
