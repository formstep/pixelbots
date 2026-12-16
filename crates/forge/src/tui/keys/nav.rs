//! Moving around the TUI (spec §17.3). Esc steps out to navigating, from
//! the composer or from a screen's own list. While navigating, ←/→ change
//! the screen in the header's order and, in the chat, ↑/↓ change the
//! channel or bot; Enter or typing goes back to the composer, and ↓ or
//! Enter steps into the list of a screen that has one. Arrows alone do it
//! all: no letter is needed to move.

use crate::tui::app::{App, Effect, Focus, Request, Screen, board};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

impl App {
    /// Show `screen` with the keys on `focus`, or on the nearest focus that
    /// screen has; what it shows is loaded.
    pub(crate) fn show(&mut self, screen: Screen, focus: Focus) -> Vec<Effect> {
        self.screen = screen;
        self.focus = screen.focus(focus);
        match screen {
            Screen::Board => board(self.board.visit()),
            Screen::Runs => vec![Effect::Request(Request::LoadRuns)],
            Screen::Files => vec![Self::load_files()],
            Screen::Chat | Screen::Git | Screen::Waiting | Screen::Memory => Vec::new(),
        }
    }

    /// A key while navigating.
    pub(super) fn navigating(&mut self, key: KeyEvent) -> Vec<Effect> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Left => return self.step_screen(-1),
            KeyCode::Right => return self.step_screen(1),
            KeyCode::Char('!') if !ctrl => return self.shell_here(),
            KeyCode::Char('/') if !ctrl => return self.start_command(),
            _ => {}
        }
        match (self.screen, key.code) {
            (Screen::Chat, KeyCode::Up) => return self.move_channel(-1),
            (Screen::Chat, KeyCode::Down) => return self.move_channel(1),
            (Screen::Chat, KeyCode::Enter | KeyCode::Backspace) => self.focus = Focus::Typing,
            // A bot's chat is its page's first tab; its memory the next.
            (Screen::Chat, KeyCode::Tab) => {
                if let Some(bot) = self.chat_bot().map(String::from) {
                    return self.open_memory(&bot);
                }
            }
            // Typing writes: no letter is a command here.
            (Screen::Chat, KeyCode::Char(c)) if !ctrl => {
                self.focus = Focus::Typing;
                self.composer.push(c);
            }
            (screen, KeyCode::Down | KeyCode::Enter) if screen.has_list() => {
                self.focus = Focus::Within;
            }
            _ => {}
        }
        Vec::new()
    }

    /// The screen left (`-1`) or right (`1`) of this one in the header;
    /// none past the ends. The keys stay on the header.
    fn step_screen(&mut self, by: isize) -> Vec<Effect> {
        let next = self.screen.index().saturating_add_signed(by);
        match Screen::ALL.get(next) {
            Some(screen) if *screen != self.screen => self.show(*screen, Focus::Navigating),
            _ => Vec::new(),
        }
    }

    /// Esc or ↑ at the top of a screen's own list: back to navigating.
    pub(in crate::tui) fn step_out(&mut self) {
        self.focus = Focus::Navigating;
    }

    /// `/` anywhere but in a draft: the chat's composer with the command
    /// palette open (spec §6.4).
    pub(in crate::tui) fn start_command(&mut self) -> Vec<Effect> {
        let effects = self.show(Screen::Chat, Focus::Typing);
        if self.composer.is_empty() {
            self.composer.push('/');
        } else {
            self.note("the composer holds a draft; ^u clears it");
        }
        effects
    }

    /// The channel or bot above (`-1`) or below (`1`) the open one in the
    /// sidebar, opened; above the first is Waiting, and none past the end.
    fn move_channel(&mut self, by: isize) -> Vec<Effect> {
        let rows = self.sidebar_rows();
        let here = rows.iter().position(|r| *r == self.current).unwrap_or(0);
        if here == 0 && by < 0 {
            return self.open_waiting();
        }
        match rows.get(here.saturating_add_signed(by)) {
            Some(row) if *row != self.current => self.open(row),
            _ => Vec::new(),
        }
    }

    /// `^j`/`^k`: the next or previous channel or bot from any screen,
    /// around the ends.
    pub(super) fn step_channel(&mut self, by: isize) -> Vec<Effect> {
        let rows = self.sidebar_rows();
        let Some(here) = rows.iter().position(|r| *r == self.current) else {
            return Vec::new();
        };
        let len = isize::try_from(rows.len()).unwrap_or(1);
        let here = isize::try_from(here).unwrap_or(0);
        let next = usize::try_from((here + by).rem_euclid(len)).unwrap_or(0);
        self.screen = Screen::Chat;
        self.focus = Screen::Chat.focus(self.focus);
        self.open(&rows[next])
    }
}
