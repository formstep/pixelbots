//! Whose face looks around while a page loads (spec §17.4): the bot whose own
//! page it is, or the lead's in the factory's chat. What loads elsewhere is no
//! one bot's, and has the word alone.

use super::app::{App, Screen};
use super::messages::ChatLog;
use forge_proto::LEAD_CHAT;

impl App {
    /// The bot whose own things load on the page you see, while it says so.
    pub(super) fn bot_that_loads(&self) -> Option<&str> {
        if !self.page_on_screen() {
            return None;
        }
        match self.screen {
            Screen::Work => self.cards_load().then_some(self.work.bot.as_str()),
            Screen::Memory => self.memory.loads().then_some(self.memory.bot.as_str()),
            Screen::Chat if self.current == LEAD_CHAT => {
                self.lead().filter(|_| self.chat_says_it_loads())
            }
            _ => None,
        }
    }

    fn cards_load(&self) -> bool {
        self.board.info.is_none() && self.board.failed.is_none()
    }

    /// Whether the open chat has nothing yet but the word that it loads. A
    /// form stands in the word's place.
    fn chat_says_it_loads(&self) -> bool {
        let form = self.launch_form().is_some() || self.install_form().is_some();
        let loaded = self.log_here().is_some_and(ChatLog::is_loaded);
        let empty = self.entries().is_empty() && self.streams_here().next().is_none();
        !form && !loaded && empty
    }
}

#[cfg(test)]
pub(super) mod tests {
    use crate::tui::app::{App, Focus, Msg};
    use crate::tui::board::BoardMsg;
    use crate::tui::keys::tests::with_bots;
    use crate::tui::memory::tests::listed;
    use crate::tui::messages::tests::none_said;
    use crate::tui::places::View;
    use crate::tui::projects::tests::{listed as projects, shop};
    use forge_proto::{BoardInfo, LEAD_CHAT, ProjectInfo};

    /// Forge is reached, lead leads and nobody works.
    pub fn app() -> App {
        let mut app = with_bots();
        app.update(Msg::Connected {
            daemon: "0.1.0".into(),
            factory: "acme".into(),
        });
        app.update(projects(vec![ProjectInfo {
            answers: Some("lead".into()),
            ..shop(&["developer"])
        }]));
        app
    }

    /// The bot whose face looks around for what loads.
    fn looks(app: &App) -> Option<&str> {
        let bot = app.bot_that_loads();
        assert_eq!(app.animating(), bot.is_some());
        bot
    }

    #[test]
    fn a_bots_work_loads_until_the_cards_are_there_or_cant_be_read() {
        let mut app = app();
        app.go_to_bot("developer", View::Work);
        app.board.info = None;
        assert_eq!(looks(&app), Some("developer"));
        app.board.failed = Some("no".into());
        assert_eq!(looks(&app), None);
        app.board.failed = None;
        no_cards(&mut app);
        assert_eq!(looks(&app), None);
    }

    /// The cards are read, and there are none.
    pub fn no_cards(app: &mut App) {
        app.update(Msg::Board(BoardMsg::Loaded(BoardInfo {
            project: app.board.picked.clone(),
            columns: Vec::new(),
            cards: Vec::new(),
        })));
    }

    #[test]
    fn a_bots_memory_loads_until_its_there_or_cant_be_read() {
        for answer in [listed(Vec::new()), unread()] {
            let mut app = app();
            app.go_to_bot("developer", View::Memory);
            assert_eq!(looks(&app), Some("developer"));
            app.update(answer);
            assert_eq!(looks(&app), None);
        }
    }

    fn unread() -> Msg {
        Msg::Memories {
            bot: "developer".into(),
            answer: Err("no".into()),
        }
    }

    #[test]
    fn the_factorys_chat_loads_with_the_leads_face_and_a_projects_with_none() {
        let mut app = app();
        app.go_to_chat("shop", Focus::Navigating);
        assert_eq!(looks(&app), None, "it's no one bot's");
        app.go_to_chat(LEAD_CHAT, Focus::Navigating);
        assert_eq!(looks(&app), Some("lead"));
        none_said(&mut app, LEAD_CHAT);
        assert_eq!(looks(&app), None);
    }

    #[test]
    fn no_screen_is_drawn_again_for_a_face_you_dont_see_or_that_stands_still() {
        let mut app = app();
        app.go_to_bot("developer", View::Memory);
        app.update(Msg::Resized {
            width: 80,
            height: 24,
        });
        app.put_keys(Focus::Places);
        assert_eq!(looks(&app), None, "the places stand over it");
        app.put_keys(Focus::Navigating);
        assert!(app.animating());
        app.update(Msg::Disconnected);
        assert!(!app.animating(), "nobody knows what goes on");
    }
}
