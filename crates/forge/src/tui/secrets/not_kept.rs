//! A value half typed for a secret or a server that isn't kept (spec §17.2,
//! settings). It's dropped when you leave the page, when the connection is
//! lost and when its line goes; if that's no key of yours, your fingers may
//! go on, and nobody gets the rest. Where Settings says why something wasn't
//! done is `settings::failures`'.

use super::{Entry, SecretsPage};
use crate::tui::app::App;
use crate::tui::settings::lines::Line;

impl SecretsPage {
    /// Settings closes or opens anew: a value half typed goes, and so does
    /// the server `/connect` waits to connect.
    pub(in crate::tui) fn left(&mut self) {
        self.connecting = None;
        self.entering = None;
        self.cut_short = false;
    }

    /// Drop the value being typed, if one is, by no key of yours: what there
    /// was of it.
    fn cut_off(&mut self) -> Option<Entry> {
        let entry = self.entering.take()?;
        self.cut_short = true;
        Some(entry)
    }
}

impl Entry {
    /// Whether you typed any of it yet, or of a server's keys before it.
    fn begun(&self) -> bool {
        let before = self.server.as_ref().is_some_and(|s| !s.given.is_empty());
        before || !self.value.is_empty()
    }
}

impl App {
    /// The connection is lost: a value half typed can't be kept, and isn't
    /// held until it can.
    pub(in crate::tui) fn drop_value_unconnected(&mut self) {
        if let Some(entry) = self.secrets.cut_off() {
            let lost = "the connection to Forge was lost";
            let why = if entry.begun() {
                format!("not kept: {lost}")
            } else {
                lost.into()
            };
            self.say_failed(&entry.line(), &why);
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
        let begun = self.secrets.cut_off().is_some_and(|entry| entry.begun());
        if let Line::Secret(name) | Line::Server(name) = line {
            let gone = format!("{name} isn't in Settings any more");
            self.note(&if begun {
                format!("{gone}; what you typed for it wasn't kept")
            } else {
                gone
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::{Effect, Focus, Msg, Request, Screen};
    use crate::tui::keys::tests::{ctrl, hint_line, press, run, with_bots};
    use crate::tui::secrets::tests::{on_secrets, secret, server, typed};
    use crate::tui::secrets::{SecretCall, SecretsMsg};
    use crate::tui::settings::failures::tests::says;
    use crate::tui::settings::lines::tests::select;
    use crate::tui::view::tests::screen;
    use forge_proto::{McpConnect, RunStatus};
    use ratatui::crossterm::event::KeyCode;

    /// What happens to an app, by name.
    type Way = (&'static str, fn(&mut App));

    /// `DATABASE_URL`'s value, half typed.
    fn half_typed() -> App {
        let mut app = on_secrets();
        press(&mut app, KeyCode::Enter);
        typed(&mut app, "sk_half");
        app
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

    /// It says why the row you'd type in went, and nothing of a value there
    /// never was.
    #[test]
    fn a_value_you_hadnt_begun_is_never_said_to_be_lost() {
        let ways: [(Way, &str); 2] = [
            (
                ("the connection is lost", |app| {
                    app.update(Msg::Disconnected);
                }),
                "the connection to Forge was lost",
            ),
            (
                ("its line goes", |app| {
                    app.update(Msg::Secrets(SecretsMsg::Listed(Vec::new(), Vec::new())));
                }),
                "DATABASE_URL isn't in Settings any more",
            ),
        ];
        for ((how, end), why) in ways {
            for (begun, value) in [(false, ""), (true, "sk")] {
                let mut app = on_secrets();
                press(&mut app, KeyCode::Enter);
                typed(&mut app, value);
                end(&mut app);
                let (page, noted) = says(&app, why);
                assert_eq!(page + noted, 1, "{how}: {begun}");
                let lost = ["not kept", "wasn't kept"].map(|word| says(&app, word));
                let lost = lost.iter().any(|(page, noted)| page + noted > 0);
                assert_eq!(lost, begun, "{how}");
            }
        }
        // The first of a server's keys is a value too.
        let mut app = on_secrets();
        select(&mut app, &Line::Server("db".into()));
        press(&mut app, KeyCode::Enter);
        typed(&mut app, "alice");
        press(&mut app, KeyCode::Enter);
        app.update(Msg::Disconnected);
        assert_eq!(says(&app, "× not kept"), (1, 0));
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
