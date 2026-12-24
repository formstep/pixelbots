//! The keys of the completion list (spec §6.4, §17.3, mockup `Palette`):
//! while what you type in the composer can be completed, the list shows
//! above it, narrowed as you type. ↑/↓ pick an item and tab fills it
//! in. Enter runs a `/` command, accepts an `@`, and runs a `!` line as
//! typed unless you picked something; esc closes the list. What the list
//! holds is `completion`'s.

use crate::tui::app::{App, Composer, Effect};
use crate::tui::commands::{self, Command};
use crate::tui::completion::{Completion, Item, What};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

impl App {
    /// Pick the item `by` below the picked one, stopping at the ends.
    pub(in crate::tui) fn pick_completion(&mut self, by: isize) {
        let Some(list) = self.completion() else {
            return;
        };
        let end = list.items.len().saturating_sub(1);
        let at = list.selected.saturating_add_signed(by).min(end);
        self.completing.picked = list.items.get(at).map(|item| item.insert.clone());
    }

    /// A key while the list shows; `None` for a key it leaves to the
    /// composer (letters, backspace, an Enter that sends).
    pub(super) fn palette_key(&mut self, key: KeyEvent) -> Option<Vec<Effect>> {
        let list = self.completion()?;
        match key.code {
            KeyCode::Up => self.pick_completion(-1),
            KeyCode::Down => self.pick_completion(1),
            KeyCode::Tab => self.fill_in(&list),
            KeyCode::Esc => self.close(list.what),
            KeyCode::Enter if !self.starts_a_line(key) => return self.enter(&list),
            _ => return None,
        }
        Some(Vec::new())
    }

    /// Esc: a command you started is dropped; a list over a message or a
    /// `!` line closes and what you wrote stays.
    fn close(&mut self, what: What) {
        match what {
            What::Commands | What::Arguments => self.composer.clear(),
            What::Mentions | What::References | What::Shell => {
                self.completing.closed = Some(self.composer.text().to_string());
            }
        }
    }

    /// Enter while the list shows; `None` when it sends or runs what you
    /// typed as it is.
    fn enter(&mut self, list: &Completion) -> Option<Vec<Effect>> {
        let picked = self.completing.picked.is_some();
        list.selected()?;
        match list.what {
            What::Commands => return Some(self.run_selected(list)),
            // A word you chose goes in; else what you typed runs. A word
            // the command can't run without isn't guessed: its form asks.
            What::Arguments | What::Shell if picked => self.fill_in(list),
            What::Arguments if list.word.is_empty() && self.needs_a_word() => {
                return Some(self.run_typed());
            }
            What::Arguments | What::Shell => return None,
            // A name written out in full is sent, not completed again,
            // even when a longer name starts with it.
            What::Mentions | What::References
                if !picked && list.items.iter().any(|i| i.label == list.word) =>
            {
                return None;
            }
            What::Mentions | What::References => self.fill_in(list),
        }
        Some(Vec::new())
    }

    /// Put the selected item in the composer. A command's name keeps what
    /// you typed after it.
    fn fill_in(&mut self, list: &Completion) {
        let Some(item) = list.selected() else {
            return;
        };
        let text = match list.what {
            What::Commands => format!("/{} {}", item.insert, self.typed_args()),
            What::Arguments | What::Mentions | What::References | What::Shell => self.with(item),
        };
        self.composer = Composer::Draft(text.into());
        self.completing.picked = None;
    }

    /// The composer's text with `item` in place of the word it completes.
    fn with(&self, item: &Item) -> String {
        let text = self.composer.text();
        let kept = text.get(..item.from).unwrap_or(text);
        format!("{kept}{}", item.insert)
    }

    /// Enter on a command's name: run the selected command with what you
    /// typed after it; one that needs more opens its form.
    fn run_selected(&mut self, list: &Completion) -> Vec<Effect> {
        let Some(command) = selected_command(list) else {
            return self.run_typed();
        };
        let args: Vec<String> = self
            .typed_args()
            .split_whitespace()
            .map(String::from)
            .collect();
        self.composer.take();
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let mut effects = self.go_to_the_chat();
        effects.extend(command.run(self, &args));
        effects
    }

    /// Run the command in the composer as you typed it, which empties it.
    fn run_typed(&mut self) -> Vec<Effect> {
        let typed = self.composer.take();
        let mut effects = self.go_to_the_chat();
        let command = typed.trim_start().trim_start_matches('/');
        effects.extend(commands::run(self, command));
        effects
    }

    /// Whether the command being written can't run with the words typed
    /// so far: it needs arguments and has none.
    fn needs_a_word(&self) -> bool {
        let typed = self.composer.text().trim_start();
        let name = typed.trim_start_matches('/').split_whitespace().next();
        let command = name.and_then(commands::named);
        command.is_some_and(Command::needs_args) && self.typed_args().is_empty()
    }

    /// What you typed after the command's word.
    fn typed_args(&self) -> &str {
        let typed = self.composer.text().trim_start();
        let typed = typed.strip_prefix('/').unwrap_or(typed).trim_start();
        typed
            .split_once(char::is_whitespace)
            .map_or("", |(_, rest)| rest.trim_start())
    }
}

/// The command the list has selected, while it lists commands.
fn selected_command(list: &Completion) -> Option<&'static Command> {
    commands::named(&list.selected()?.insert)
}

#[cfg(test)]
mod tests {
    use crate::tui::app::{App, Effect, Focus, Msg, Request, Screen};
    use crate::tui::keys::KeyMode;
    use crate::tui::keys::tests::{ctrl, press, run, type_text, with_bots};
    use forge_proto::RunStatus;
    use ratatui::crossterm::event::KeyCode;

    fn names(app: &App) -> Vec<String> {
        let list = app.completion();
        list.map(|l| l.items.into_iter().map(|i| i.insert).collect())
            .unwrap_or_default()
    }

    /// What tab would fill in.
    fn selected(app: &App) -> String {
        let list = app.completion().expect("the list shows");
        list.selected().expect("an item").insert.clone()
    }

    #[test]
    fn slash_opens_the_palette_and_typing_narrows_it() {
        let mut app = with_bots();
        assert!(app.completion().is_none());
        type_text(&mut app, "/");
        assert_eq!(names(&app).len(), crate::tui::commands::COMMANDS.len());
        type_text(&mut app, "res");
        assert_eq!(names(&app), ["resume"]);
        press(&mut app, KeyCode::Backspace);
        press(&mut app, KeyCode::Backspace);
        press(&mut app, KeyCode::Backspace);
        press(&mut app, KeyCode::Backspace);
        assert!(app.completion().is_none(), "gone with the slash");

        app.focus = Focus::Navigating;
        press(&mut app, KeyCode::Char('/'));
        assert_eq!(app.focus, Focus::Typing);
        assert!(app.completion().is_some(), "from browsing too");
        press(&mut app, KeyCode::Esc);
        assert!(
            app.completion().is_none() && app.composer.is_empty(),
            "esc closes"
        );
        assert_eq!(app.focus, Focus::Typing, "and you keep typing");
    }

    #[test]
    fn arrows_pick_and_enter_runs_the_picked_command() {
        let mut app = with_bots();
        type_text(&mut app, "/");
        for _ in 0..5 {
            press(&mut app, KeyCode::Down);
        }
        press(&mut app, KeyCode::Up);
        assert_eq!(selected(&app), "asks");
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [Effect::Request(Request::LoadAsks)]
        );
        assert!(app.composer.is_empty());

        type_text(&mut app, "/ru");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.screen, Screen::Factory, "a word it starts is enough");
    }

    #[test]
    fn a_pick_lasts_only_while_the_palette_shows() {
        let mut app = with_bots();
        type_text(&mut app, "/");
        for _ in 0..crate::tui::commands::COMMANDS.len() {
            press(&mut app, KeyCode::Down);
        }
        assert_eq!(selected(&app), "quit", "down stops at the end");
        ctrl(&mut app, 'u');
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('/'));
        assert_eq!(
            app.completion().unwrap().selected,
            0,
            "opened again at the top"
        );
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.screen, Screen::Board, "the first one runs");

        press(&mut app, KeyCode::Char('/'));
        assert_eq!(
            (app.screen, app.focus),
            (Screen::Chat, Focus::Typing),
            "/ opens the palette from any screen"
        );
        for _ in 0..5 {
            press(&mut app, KeyCode::Down);
        }
        type_text(&mut app, "r");
        assert_eq!(
            selected(&app),
            "resume",
            "a pick still shown stays picked as you type"
        );
    }

    #[test]
    fn enter_asks_for_what_a_command_needs_and_runs_it_with_what_you_typed() {
        let mut app = with_bots();
        app.update(Msg::Runs(vec![run(12, "all", RunStatus::Running)]));
        type_text(&mut app, "/can");
        assert!(press(&mut app, KeyCode::Enter).is_empty());
        assert_eq!((app.key_mode(), app.composer.text()), (KeyMode::Form, ""));
        press(&mut app, KeyCode::Esc);
        type_text(&mut app, "/can");
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.composer.text(), "/cancel ", "tab still fills it in");
        type_text(&mut app, "#12");
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [Effect::Request(Request::Cancel(12))]
        );

        type_text(&mut app, "/new-ch ops-room developer");
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.composer.text(), "/new-channel ops-room developer");
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [Effect::Request(Request::NewChannel {
                name: "ops-room".into(),
                bots: vec!["developer".into()],
                instructions: None,
            })]
        );
    }

    #[test]
    fn a_word_no_command_starts_says_so() {
        let mut app = with_bots();
        type_text(&mut app, "/approve 3");
        assert!(names(&app).is_empty(), "later milestones' aren't offered");
        assert!(press(&mut app, KeyCode::Enter).is_empty());
        assert_eq!(
            app.entries().last().unwrap().text,
            "there's no /approve; type / to see the commands"
        );
        assert!(app.composer.is_empty());
    }

    #[test]
    fn a_bots_words_that_look_like_a_command_are_text() {
        use crate::tui::app::tests::{delta, message, posted};
        let mut app = with_bots();
        let mut effects = app.update(delta("/quit"));
        for (seq, text) in [(1, "/quit"), (2, "/new-channel heist developer")] {
            let said = message(seq, "all", "developer", "bot", text);
            effects.extend(app.update(posted(seq, &said)));
        }
        assert!(effects.is_empty(), "{effects:?}");
        assert!(app.completion().is_none() && app.composer.is_empty());
        assert_eq!(
            app.entries().last().unwrap().text,
            "/new-channel heist developer"
        );
    }

    #[test]
    fn a_command_in_an_asks_edit_is_the_asks_command_not_yours() {
        let mut app = with_bots();
        app.composer = crate::tui::app::Composer::AskEdit {
            id: 4,
            text: "/quit".into(),
        };
        assert!(app.completion().is_none());
        assert!(
            !press(&mut app, KeyCode::Enter).contains(&Effect::Quit),
            "the edit is kept, nothing quits"
        );
    }
}
