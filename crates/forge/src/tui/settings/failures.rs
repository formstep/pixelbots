//! Why what you last asked for a line of the Settings screen wasn't done
//! (spec §17.2, settings): said on that line, or in the chat if you can't
//! see all of it there. What a line can be asked for is its part's.

use super::Settings;
use super::lines::Line;
use crate::tui::app::{App, Screen};
use crate::tui::view;

impl Settings {
    /// Why what you last asked for `line` wasn't done, while that's said.
    pub fn failed(&self, line: &Line) -> Option<&str> {
        let (_, why) = self.failed.iter().find(|(of, _)| of == line)?;
        Some(why)
    }

    pub(in crate::tui) fn forget_failed(&mut self, line: &Line) {
        self.failed.retain(|(of, _)| of != line);
    }
}

impl App {
    /// Say why what you asked for `line` wasn't done: on it if all of it is
    /// in view with that, else in the chat, so that it's said once and never
    /// where you don't see it.
    pub(in crate::tui) fn say_failed(&mut self, line: &Line, why: &str) {
        // Wherever this one is said, an older try's is over.
        if self.settings.failed(line).is_some() {
            self.keep_line_shown(|app| app.settings.forget_failed(line));
        }
        if !self.settings_in_view() {
            self.note(why);
            return;
        }
        let read = self.settings.read;
        let said = (line.clone(), why.to_string());
        self.keep_line_shown(|app| app.settings.failed.push(said));
        if !view::settings_whole(self, line) {
            self.settings.forget_failed(line);
            self.settings.read = read;
            self.note(why);
        }
    }

    /// Whether the Settings page is on screen with nothing over its lines.
    fn settings_in_view(&self) -> bool {
        self.screen == Screen::Settings
            && self.page_on_screen()
            && self.settings.models.form.is_none()
            && self.dialog.is_none()
            && self.completion().is_none()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::app::{Focus, Msg};
    use crate::tui::keys::tests::press;
    use crate::tui::secrets::SecretsMsg;
    use crate::tui::secrets::tests::{on_secrets, secret, server, typed};
    use crate::tui::settings::lines::Part;
    use crate::tui::settings::lines::tests::select;
    use crate::tui::settings::models::{Choice, Status};
    use crate::tui::view::tests::{flat, screen};
    use forge_proto::McpConnect;
    use ratatui::crossterm::event::KeyCode;

    const SHORT: &str = "a secret's value is at least 8 characters";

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
    pub(crate) fn says(app: &App, why: &str) -> (usize, usize) {
        let page = flat(&screen(app, 120, 40)).matches(why).count();
        let noted = app.entries().iter().filter(|e| e.text.contains(why));
        (page, noted.count())
    }

    #[test]
    fn a_refused_value_says_why_on_its_line_until_the_next_enter_there() {
        let mut app = on_secrets();
        press(&mut app, KeyCode::Enter);
        typed(&mut app, "sk_half");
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
        // Both lines are in view.
        let (width, height) = (120, 40);
        app.update(Msg::Resized { width, height });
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
        type Way = (&'static str, fn(&mut App));
        let ways: [Way; 6] = [
            ("another page", |app| {
                app.show(Screen::Knowledge, Focus::Within);
            }),
            ("the places over the page", |app| {
                let (width, height) = (80, 24);
                app.update(Msg::Resized { width, height });
                press(app, KeyCode::Esc);
                press(app, KeyCode::Esc);
                assert!(!app.page_on_screen());
            }),
            ("its line is gone", |app| {
                app.update(Msg::Secrets(SecretsMsg::Listed(Vec::new(), Vec::new())));
            }),
            ("a question over the page", |app| {
                press(app, KeyCode::Down);
                press(app, KeyCode::Char('d'));
                assert!(app.dialog.is_some());
            }),
            ("a list of names over the page", |app| {
                press(app, KeyCode::Tab);
                typed(app, "@");
                assert!(app.completion().is_some());
            }),
            ("the models' form in its place", |app| {
                app.settings.models.status = Status::Ready(Choice::Defaults);
                app.open_models();
                assert!(app.settings.models.form.is_some());
            }),
        ];
        for (how, leave) in ways {
            let mut app = on_secrets();
            leave(&mut app);
            failed(&mut app, database(), SHORT);
            let noted = app.entries().iter().filter(|e| e.text == SHORT);
            assert_eq!(noted.count(), 1, "{how}");
            assert_eq!(app.settings.failed(&database()), None, "{how}");
        }
    }

    /// More lines than a small screen holds, with `lit` the one the keys are
    /// on, in a terminal `size` big.
    fn many(lit: &Line, (width, height): (u16, u16)) -> App {
        let mut app = on_secrets();
        let named = (1..=12).map(|n| secret(&format!("SECRET_{n:02}"), true));
        let servers = app.secrets.servers.clone();
        app.update(Msg::Secrets(SecretsMsg::Listed(named.collect(), servers)));
        app.update(Msg::Resized { width, height });
        app.settings.selected = lit.clone();
        app
    }

    /// A line out of view can't say it: you signed in for the last server
    /// and went up, or for a secret and went down.
    #[test]
    fn what_fails_on_a_line_scrolled_out_of_view_is_noted_and_only_there() {
        let first = Line::Secret("SECRET_01".into());
        for (lit, line, where_) in [(Line::default(), docs(), "below"), (docs(), first, "above")] {
            let mut app = many(&lit, (60, 20));
            let was = screen(&app, 60, 20);
            failed(&mut app, line.clone(), SHORT);
            assert_eq!(app.settings.failed(&line), None, "{where_}");
            assert_eq!(app.entries().last().unwrap().text, SHORT, "{where_}");
            assert_eq!(screen(&app, 60, 20), was, "{where_}: the page stays");
        }
    }

    /// Whatever line is lit, wherever the page stands and however long the
    /// reason is: the page shows it whole, or the chat has it.
    #[test]
    fn a_failure_is_whole_on_the_page_or_in_the_chat() {
        let long = format!("{SHORT}: {}", "one more word ".repeat(12).trim_end());
        let mut seen = (0, 0);
        for size in [(60, 20), (80, 24)] {
            let lines = many(&Line::default(), size).settings_lines();
            let failing = lines.iter().filter(|l| l.part() >= Part::Secrets);
            for (lit, line) in lines
                .iter()
                .flat_map(|l| failing.clone().map(move |f| (l, f)))
            {
                for (why, read) in [(SHORT, None), (&*long, None), (&*long, Some(6))] {
                    let mut app = many(lit, size);
                    app.settings.read = read;
                    failed(&mut app, line.clone(), why);
                    let page = flat(&screen(&app, size.0, size.1)).matches(why).count();
                    let noted = app.entries().iter().filter(|e| e.text == why).count();
                    let at = format!("{size:?}, {lit:?} lit, {line:?}, {read:?}: {why}");
                    assert_eq!(page + noted, 1, "{at}");
                    if noted == 1 {
                        assert_eq!(app.settings.read, read, "{at}: the page stays");
                    }
                    seen = (seen.0 + page, seen.1 + noted);
                }
            }
        }
        assert!(seen.0 > 0 && seen.1 > 0, "{seen:?}");
    }

    /// Why an older try failed goes, also where the newer one is noted.
    #[test]
    fn a_failure_noted_in_the_chat_leaves_no_older_one_on_its_line() {
        let mut app = many(&docs(), (60, 20));
        failed(&mut app, docs(), "you closed the sign-in");
        assert!(app.settings.failed(&docs()).is_some());
        press(&mut app, KeyCode::Home);
        failed(&mut app, docs(), SHORT);
        assert_eq!(app.settings.failed(&docs()), None);
    }
}
