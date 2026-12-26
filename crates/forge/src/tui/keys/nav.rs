//! Moving around the TUI (spec §17.3). ←/→ change the tab in the header's
//! order (`tabs`) from every list, but on a card in the columns, where they
//! change the column. In a prompt they move the cursor, and on an ask that has
//! the keys they do nothing. In the lead's chat and a bot's esc leaves the
//! prompt: ↑/↓ scroll then, and ←/→ are the tabs'; tab opens what waits in
//! the lead's, and in a bot's another esc goes back to where you opened it. A
//! project's pages have no such place: esc leads from its chat to its page
//! (`project`). Enter or typing goes back to the composer. On a tab's first
//! list esc does nothing. Arrows alone do it all: no letter is needed to move.
//! From a page's list tab writes in the prompt under it (`page_prompt`), and
//! esc there goes back to the list.

use super::KeyMode;
use crate::tui::app::{App, Effect, Focus, Screen};
use crate::tui::project::At;
use crate::tui::tabs::Tab;
use crate::tui::view::Reading;
use forge_proto::LEAD_CHAT;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

impl App {
    /// Show `screen` with the keys on `focus`, or on the nearest focus that
    /// screen has; what it shows is loaded.
    pub(crate) fn show(&mut self, screen: Screen, focus: Focus) -> Vec<Effect> {
        let from = self.turn_to(screen, focus);
        self.settle_project();
        match screen {
            Screen::Factory => {
                if from != Screen::Factory {
                    self.factory_opened();
                }
                self.show_part(self.factory.part)
            }
            Screen::Knowledge => vec![Self::load_knowledge()],
            Screen::ProjectFiles => self.load_files_page(),
            Screen::Settings => self.load_settings(),
            Screen::About => self.load_about(),
            Screen::Chat
            | Screen::Projects
            | Screen::Project
            | Screen::Card
            | Screen::Waiting
            | Screen::Memory => Vec::new(),
        }
    }

    /// Turn to `screen`, with nothing loaded yet; the screen you were on.
    pub(in crate::tui) fn turn_to(&mut self, screen: Screen, focus: Focus) -> Screen {
        // Settings shows its selected line again when you come back.
        self.settings.read = None;
        // A chat you left isn't moved behind your back.
        self.search = None;
        self.leaving_projects();
        if self.screen != screen {
            self.left_page();
            self.folds.left();
        }
        if screen != Screen::Card {
            self.leave_card();
        }
        self.focus = screen.focus(focus);
        std::mem::replace(&mut self.screen, screen)
    }

    /// ←/→ in `mode`, if they change the tab there.
    pub(super) fn arrow_to_tab(&mut self, mode: KeyMode, key: KeyEvent) -> Option<Vec<Effect>> {
        let by = match key.code {
            KeyCode::Left => -1,
            KeyCode::Right => 1,
            _ => return None,
        };
        let changes = match mode {
            KeyMode::Within(Screen::Project) => self.at() != At::Cards,
            KeyMode::Within(Screen::Card) => false,
            KeyMode::Within(Screen::Waiting) => self.waiting_ask().is_none(),
            KeyMode::Within(_) | KeyMode::Navigating(_) => true,
            _ => false,
        };
        changes.then(|| self.step_tab(by))
    }

    /// A key out of a chat's prompt.
    pub(super) fn navigating(&mut self, key: KeyEvent) -> Vec<Effect> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let leads = self.tab() == Tab::Lead;
        match (self.screen, key.code) {
            (Screen::Chat, KeyCode::Up) => return self.scroll_chat(-1),
            (Screen::Chat, KeyCode::Down) => return self.scroll_chat(1),
            (Screen::Chat, KeyCode::Tab) if leads && self.waiting() > 0 => {
                return self.open_waiting();
            }
            (Screen::Chat, KeyCode::Esc) if self.in_project().is_some() => {
                return self.back_to_project();
            }
            (Screen::Chat, KeyCode::Esc) if !leads => return self.leave_bot_chat(),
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
            _ => {}
        }
        Vec::new()
    }

    /// `pgup`/`pgdn` from anywhere: the text the screen shows, `by` lines
    /// on (down) or back (up): a page of the document on the Knowledge
    /// screen, of all projects, or of a project's file; what a project is
    /// about; on the factory page a page of what's picked, or of the selected
    /// run's steps; else what was said on the open card or in the chat.
    pub(super) fn page(&mut self, by: isize) -> Vec<Effect> {
        if self.install_settled() {
            self.page_install(by.signum());
            return Vec::new();
        }
        let page = if by > 0 {
            Reading::next_page
        } else {
            Reading::page_back
        };
        match self.screen {
            Screen::Knowledge => self.read_on(page),
            Screen::Projects => self.page_overview(by),
            Screen::Project => {}
            Screen::ProjectFiles => self.read_file_on(page),
            Screen::About => self.read_about(by),
            Screen::Factory if self.factory.part.is_list() => self.read_picked(page),
            Screen::Factory if crate::tui::view::steps_scroll(self) => {
                self.steps_from = crate::tui::view::steps_paged(self, by > 0);
            }
            _ => return self.scroll_chat(by),
        }
        Vec::new()
    }

    /// The chat a command is written in, where what comes of it is said: from
    /// a project's pages that project's, from a bot's chat its own, and from
    /// anywhere else the lead's.
    pub(super) fn go_to_commands(&mut self) -> Vec<Effect> {
        let of_a_chat = matches!(self.screen, Screen::Chat | Screen::Memory);
        let chat = if of_a_chat || self.in_project().is_some() {
            self.current.clone()
        } else {
            LEAD_CHAT.to_string()
        };
        self.go_to_chat(&chat, Focus::Typing)
    }

    /// `/` anywhere but in a draft: a chat's composer with the command
    /// palette open (spec §6.4).
    pub(in crate::tui) fn start_command(&mut self) -> Vec<Effect> {
        let effects = self.go_to_commands();
        if self.composer.is_empty() {
            self.composer.push('/');
        } else {
            self.note("the composer holds a draft; ^u clears it");
        }
        effects
    }
}

#[cfg(test)]
mod tests {
    use crate::tui::app::{Focus, Msg, Part, Screen};
    use crate::tui::keys::asks::tests::{ask, settle, show};
    use crate::tui::keys::tests::{hint_line, press, run, with_bots};
    use crate::tui::knowledge::KnowledgeMsg;
    use crate::tui::knowledge::tests::knowledge;
    use crate::tui::messages::{Place, tests::opened};
    use crate::tui::tabs::Tab;
    use forge_proto::RunStatus;
    use ratatui::crossterm::event::KeyCode;

    #[test]
    fn the_arrows_change_the_tab_in_every_list() {
        for (screen, right, left) in [
            (Screen::Waiting, Tab::Projects, Tab::Lead),
            (Screen::Projects, Tab::Knowledge, Tab::Lead),
            (Screen::ProjectFiles, Tab::Knowledge, Tab::Lead),
            (Screen::About, Tab::Knowledge, Tab::Lead),
            (Screen::Knowledge, Tab::Factory, Tab::Projects),
            (Screen::Factory, Tab::Settings, Tab::Knowledge),
            (Screen::Settings, Tab::Settings, Tab::Factory),
        ] {
            for (key, tab) in [(KeyCode::Right, right), (KeyCode::Left, left)] {
                let mut app = with_bots();
                app.show(screen, Focus::Within);
                press(&mut app, key);
                assert_eq!(app.tab(), tab, "{key} from {screen:?}");
            }
        }
        for part in [Part::Bots, Part::Runs, Part::Log] {
            let mut app = with_bots();
            app.open_part(part);
            press(&mut app, KeyCode::Right);
            assert_eq!(app.screen, Screen::Settings, "{part:?}");
        }
        let mut app = with_bots();
        app.open("@developer");
        app.open_memory("developer");
        press(&mut app, KeyCode::Right);
        assert_eq!(app.screen, Screen::Knowledge, "from a bot's memory");
    }

    /// In the columns they change the column, and there and in the card
    /// opened from them they never leave the project.
    #[test]
    fn the_arrows_stay_on_a_card_and_on_an_ask_that_has_the_keys() {
        let mut app = crate::tui::keys::project::tests::on_board();
        for _ in 0..9 {
            press(&mut app, KeyCode::Right);
            assert_eq!(app.screen, Screen::Project);
        }
        press(&mut app, KeyCode::Enter);
        for key in [KeyCode::Right, KeyCode::Left] {
            press(&mut app, key);
            assert_eq!(app.screen, Screen::Card);
        }

        let mut app = with_bots();
        show(&mut app, vec![ask(7, "all", "cargo test", &["cargo test"])]);
        app.open_waiting();
        settle(&mut app);
        press(&mut app, KeyCode::Right);
        assert_eq!(app.screen, Screen::Waiting);
        assert!(!hint_line(&app).contains("←/→"), "{}", hint_line(&app));
        app.update(Msg::Runs(vec![run(7, "all", RunStatus::Interrupted)]));
        press(&mut app, KeyCode::Down);
        assert!(hint_line(&app).contains("←/→ screens"));
        press(&mut app, KeyCode::Right);
        assert_eq!(app.tab(), Tab::Projects, "from what's no ask");
    }

    /// Its chat isn't in view there.
    #[test]
    fn page_keys_do_nothing_on_a_projects_page() {
        let mut app = crate::tui::project::tests::forty();
        app.update(Msg::History {
            channel: "shop".into(),
            page: crate::tui::messages::tests::page("shop", 100, None),
        });
        assert_eq!(press(&mut app, KeyCode::PageUp), []);
        assert_eq!(app.place, Place::Newest);
    }

    #[test]
    fn page_keys_read_the_document_on_its_screen_and_the_chat_anywhere_else() {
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

        app.show(Screen::Settings, Focus::Within);
        press(&mut app, KeyCode::PageUp);
        assert_eq!(
            app.place, up,
            "a screen with no text of its own pages the chat"
        );

        app.show(Screen::Knowledge, Focus::Within);
        app.update(Msg::Knowledge(KnowledgeMsg::Listed(knowledge())));
        app.update(Msg::Knowledge(KnowledgeMsg::Shown {
            id: 1,
            text: Ok("a line\n".repeat(60)),
        }));
        press(&mut app, KeyCode::PageDown);
        let on = app.knowledge.scroll;
        press(&mut app, KeyCode::PageDown);
        assert!(app.knowledge.scroll > on && on > 0, "{on}");
        press(&mut app, KeyCode::PageUp);
        assert_eq!((app.knowledge.scroll, &app.place), (on, &up));
        for _ in 0..20 {
            press(&mut app, KeyCode::PageDown);
        }
        let end = app.knowledge.scroll;
        assert!(end < 60, "never past its end, so pgup moves at once: {end}");
        press(&mut app, KeyCode::PageUp);
        assert!(app.knowledge.scroll < end);
    }
}
