//! Moving around the TUI (spec §17.3). Esc steps out to navigating, from
//! the composer or from a screen's own list. While navigating, ←/→ change
//! the screen in the header's order and, in the chat, ↑/↓ change the
//! channel or bot, Waiting above them; Enter or typing goes back to the
//! composer, and ↓ or Enter steps into the list of a screen that has one. Arrows alone do it
//! all: no letter is needed to move. From a page's list or its header, tab
//! writes in the prompt under it (`page_prompt`), and esc there goes back
//! to the list.

use crate::tui::app::{App, Effect, Focus, Screen, board};
use crate::tui::view::Reading;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

impl App {
    /// Show `screen` with the keys on `focus`, or on the nearest focus that
    /// screen has; what it shows is loaded.
    pub(crate) fn show(&mut self, screen: Screen, focus: Focus) -> Vec<Effect> {
        let from = self.turn_to(screen, focus);
        match screen {
            Screen::Board => board(self.board.visit()),
            Screen::Factory => {
                if from != Screen::Factory {
                    self.factory_opened();
                }
                self.show_part(self.factory.part)
            }
            Screen::Files => vec![Self::load_files()],
            Screen::Settings => self.load_settings(),
            Screen::Chat | Screen::Waiting | Screen::Memory => Vec::new(),
        }
    }

    /// Turn to `screen`, with nothing loaded yet; the screen you were on.
    pub(in crate::tui) fn turn_to(&mut self, screen: Screen, focus: Focus) -> Screen {
        // A sidebar width not kept with ⏎ is put back when you leave, and
        // Settings shows its selected line again when you come back.
        self.settings.resizing = None;
        self.settings.read = None;
        // A chat you left isn't moved behind your back.
        self.sought = None;
        if self.screen != screen {
            self.left_page();
            self.folds.left();
            self.board.back_to = None;
        }
        self.focus = screen.focus(focus);
        std::mem::replace(&mut self.screen, screen)
    }

    /// A key while navigating.
    pub(super) fn navigating(&mut self, key: KeyEvent) -> Vec<Effect> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Left => return self.step_screen(-1),
            KeyCode::Right => return self.step_screen(1),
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
            (Screen::Waiting, _) => return self.waiting_passed(key),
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

    /// `pgup`/`pgdn` from anywhere: the text the screen shows, `by` lines
    /// on (down) or back (up): the file on the Files screen; on the factory
    /// page a page of what's picked, or of the selected run's steps; the card
    /// open on the board, else the chat.
    pub(super) fn page(&mut self, by: isize) -> Vec<Effect> {
        if self.install_settled() {
            self.page_install(by.signum());
            return Vec::new();
        }
        match self.screen {
            Screen::Files => self.read_on(by),
            Screen::Board if self.board.open.is_some() => self.scroll_card(by),
            Screen::Factory if self.factory.part.is_list() => {
                let page = if by > 0 {
                    Reading::next_page
                } else {
                    Reading::page_back
                };
                self.read_picked(page);
            }
            Screen::Factory if crate::tui::view::steps_scroll(self) => {
                self.steps_from = crate::tui::view::steps_paged(self, by > 0);
            }
            _ => return self.scroll_chat(by),
        }
        Vec::new()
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
            return self.go_to_waiting();
        }
        match rows.get(here.saturating_add_signed(by)) {
            Some(row) if *row != self.current => self.open(row),
            _ => Vec::new(),
        }
    }

    /// `↓` from Waiting: the sidebar's next row is its first channel.
    pub(in crate::tui) fn go_to_the_first_channel(&mut self) -> Vec<Effect> {
        let mut effects = self.show(Screen::Chat, Focus::Navigating);
        if let Some(first) = self.sidebar_rows().first()
            && *first != self.current
        {
            effects.extend(self.open(first));
        }
        effects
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
        let mut effects = self.show(Screen::Chat, self.focus);
        effects.extend(self.open(&rows[next]));
        effects
    }
}

#[cfg(test)]
mod tests {
    use crate::tui::app::{Focus, Msg, Screen};
    use crate::tui::files::FilesMsg;
    use crate::tui::files::tests::knowledge;
    use crate::tui::keys::tests::press;
    use crate::tui::messages::{Place, tests::opened};
    use ratatui::crossterm::event::KeyCode;

    #[test]
    fn page_keys_move_the_files_file_on_its_screen_and_the_chat_anywhere_else() {
        let mut app = opened(100, (80, 24));
        press(&mut app, KeyCode::PageUp);
        let up = app.place.clone();
        assert_ne!(up, Place::Newest, "up, back in the chat");
        press(&mut app, KeyCode::PageUp);
        assert_ne!(app.place, up);
        press(&mut app, KeyCode::PageDown);
        assert_eq!(app.place, up);
        press(&mut app, KeyCode::PageDown);
        press(&mut app, KeyCode::PageDown);
        assert_eq!(app.place, Place::Newest, "never past the newest message");

        app.show(Screen::Board, Focus::Within);
        press(&mut app, KeyCode::PageUp);
        assert_eq!(
            app.place, up,
            "a screen with no text of its own pages the chat"
        );

        app.show(Screen::Files, Focus::Within);
        app.update(Msg::Files(FilesMsg::Listed(knowledge())));
        app.update(Msg::Files(FilesMsg::Shown {
            id: 1,
            text: Ok("a line\n".repeat(60)),
        }));
        press(&mut app, KeyCode::PageDown);
        press(&mut app, KeyCode::PageDown);
        press(&mut app, KeyCode::PageUp);
        assert_eq!((app.files.scroll, &app.place), (10, &up));
        for _ in 0..20 {
            press(&mut app, KeyCode::PageDown);
        }
        let end = app.files.scroll;
        assert!(end < 60, "never past its end, so pgup moves at once: {end}");
        press(&mut app, KeyCode::PageUp);
        assert_eq!(app.files.scroll, end - 10);
    }
}
