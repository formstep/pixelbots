//! The command palette (spec §6.4, mockup `Palette`): while what you type
//! in a chat starts with `/`, the commands it could be show above the
//! composer, narrowed as you type. ↑/↓ pick one, tab fills it in, Enter
//! runs it, esc closes the palette.

use crate::tui::app::{App, Composer, Effect, Focus, Screen};
use crate::tui::commands::{self, Command};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

/// What the palette shows.
#[derive(Debug, Clone)]
pub struct Palette {
    /// The word typed after `/`.
    pub word: String,
    /// The commands it starts, in the palette's order.
    pub shown: Vec<&'static Command>,
    /// The one Enter runs, an index into `shown`: the one you picked while
    /// it shows, else the first.
    pub selected: usize,
}

impl App {
    /// The palette, while a chat's composer holds a `/` command you're
    /// writing.
    pub fn palette(&self) -> Option<Palette> {
        let typed = self.command_typed()?;
        let word = typed.split_whitespace().next().unwrap_or_default();
        let shown = commands::matching(word);
        let selected = shown
            .iter()
            .position(|c| Some(c.name) == self.picked)
            .unwrap_or(0);
        Some(Palette {
            word: word.to_string(),
            shown,
            selected,
        })
    }

    /// What follows `/` in the composer, while you write a command there.
    fn command_typed(&self) -> Option<&str> {
        if self.screen != Screen::Chat || self.focus != Focus::Typing {
            return None;
        }
        match &self.composer {
            Composer::Draft(text) => text.trim_start().strip_prefix('/'),
            Composer::Confirm { .. } | Composer::AskEdit { .. } => None,
        }
    }

    /// A key while the palette shows; `None` for a key it leaves to the
    /// composer (letters, backspace).
    pub(super) fn palette_key(&mut self, key: KeyEvent) -> Option<Vec<Effect>> {
        let palette = self.palette()?;
        let pick = |at: usize| palette.shown.get(at).map(|c| c.name);
        match key.code {
            KeyCode::Up => self.picked = pick(palette.selected.saturating_sub(1)),
            KeyCode::Down => self.picked = pick(palette.selected + 1).or(self.picked),
            KeyCode::Tab => self.fill_in(&palette),
            KeyCode::Esc => self.composer.clear(),
            KeyCode::Enter => return Some(self.run_selected(&palette)),
            _ => return None,
        }
        Some(Vec::new())
    }

    /// Put the selected command's name in the composer, keeping what you
    /// typed after it.
    fn fill_in(&mut self, palette: &Palette) {
        let Some(command) = palette.shown.get(palette.selected) else {
            return;
        };
        let rest = self.typed_args().to_string();
        self.composer = Composer::Draft(format!("/{} {rest}", command.name));
    }

    /// Enter: run the selected command with what you typed after it; one
    /// that needs arguments you haven't typed is filled in instead.
    fn run_selected(&mut self, palette: &Palette) -> Vec<Effect> {
        let Some(command) = palette.shown.get(palette.selected) else {
            let typed = self.composer.take();
            let typed = typed.trim_start().trim_start_matches('/').to_string();
            return commands::run(self, &typed);
        };
        let args: Vec<String> = self
            .typed_args()
            .split_whitespace()
            .map(String::from)
            .collect();
        if command.needs_args() && args.is_empty() {
            self.fill_in(palette);
            return Vec::new();
        }
        self.composer.take();
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        command.run(self, &args)
    }

    /// What you typed after the command's word.
    fn typed_args(&self) -> &str {
        let typed = self.command_typed().unwrap_or_default().trim_start();
        typed
            .split_once(char::is_whitespace)
            .map_or("", |(_, rest)| rest.trim_start())
    }
}

#[cfg(test)]
mod tests {
    use crate::tui::app::{App, Effect, Focus, Request, Screen};
    use crate::tui::keys::tests::{ctrl, press, type_text, with_bots};
    use ratatui::crossterm::event::KeyCode;

    fn names(app: &App) -> Vec<&'static str> {
        app.palette()
            .map(|p| p.shown.iter().map(|c| c.name).collect())
            .unwrap_or_default()
    }

    #[test]
    fn slash_opens_the_palette_and_typing_narrows_it() {
        let mut app = with_bots();
        assert!(app.palette().is_none());
        type_text(&mut app, "/");
        assert_eq!(names(&app).len(), crate::tui::commands::COMMANDS.len());
        type_text(&mut app, "res");
        assert_eq!(names(&app), ["resume"]);
        press(&mut app, KeyCode::Backspace);
        press(&mut app, KeyCode::Backspace);
        press(&mut app, KeyCode::Backspace);
        press(&mut app, KeyCode::Backspace);
        assert!(app.palette().is_none(), "gone with the slash");

        app.focus = Focus::Navigating;
        press(&mut app, KeyCode::Char('/'));
        assert_eq!(app.focus, Focus::Typing);
        assert!(app.palette().is_some(), "from browsing too");
        press(&mut app, KeyCode::Esc);
        assert!(
            app.palette().is_none() && app.composer.is_empty(),
            "esc closes"
        );
        assert_eq!(app.focus, Focus::Typing, "and you keep typing");
    }

    #[test]
    fn arrows_pick_and_enter_runs_the_picked_command() {
        let mut app = with_bots();
        type_text(&mut app, "/");
        for key in [KeyCode::Down, KeyCode::Down, KeyCode::Down, KeyCode::Up] {
            press(&mut app, key);
        }
        let picked = app.palette().unwrap();
        assert_eq!(picked.shown[picked.selected].name, "asks");
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [Effect::Request(Request::LoadAsks)]
        );
        assert!(app.composer.is_empty());

        type_text(&mut app, "/ru");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.screen, Screen::Runs, "a word it starts is enough");
    }

    #[test]
    fn a_pick_lasts_only_while_the_palette_shows() {
        let mut app = with_bots();
        type_text(&mut app, "/");
        for _ in 0..crate::tui::commands::COMMANDS.len() {
            press(&mut app, KeyCode::Down);
        }
        let last = app.palette().unwrap();
        assert_eq!(
            last.shown[last.selected].name, "quit",
            "down stops at the end"
        );
        ctrl(&mut app, 'u');
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('/'));
        assert_eq!(
            app.palette().unwrap().selected,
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
        for _ in 0..3 {
            press(&mut app, KeyCode::Down);
        }
        type_text(&mut app, "r");
        let narrowed = app.palette().unwrap();
        assert_eq!(
            narrowed.shown[narrowed.selected].name, "resume",
            "a pick still shown stays picked as you type"
        );
    }

    #[test]
    fn enter_fills_in_a_command_that_needs_arguments_then_runs_it() {
        let mut app = with_bots();
        type_text(&mut app, "/can");
        assert!(press(&mut app, KeyCode::Enter).is_empty());
        assert_eq!(app.composer.text(), "/cancel ");
        type_text(&mut app, "#12");
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [Effect::Request(Request::Cancel(12))]
        );

        type_text(&mut app, "/new ops-room developer");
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
        assert!(app.palette().is_none() && app.composer.is_empty());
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
        assert!(app.palette().is_none());
        assert!(
            !press(&mut app, KeyCode::Enter).contains(&Effect::Quit),
            "the edit is kept, nothing quits"
        );
    }
}
