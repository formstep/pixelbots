//! A bot's Memory tab (spec §5.3, §17.2): the notes the bot saved, and
//! yours, to read, edit, delete and prune. It opens from the bot's chat
//! (`tab` there, or `/memory`) and holds the keys like a list: arrows pick
//! a memory, `e` edits it in your editor, `a` writes a new one, `d`
//! deletes it once you say `y`, `u` lists the least used first, and `tab` or `esc` go
//! back to the chat. A memory marked `!` was saved after its run read
//! untrusted content.
//!
//! The selection is held by memory, so one saved or deleted elsewhere
//! never moves the keys onto another.

use crate::tui::app::{App, Editing, Effect, Focus, Request, Screen};
use forge_proto::{MemoryInfo, MemoryList};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

/// The Memory tab's state.
#[derive(Debug, Clone, Default)]
pub struct MemoryTab {
    /// The bot whose memories these are.
    pub bot: String,
    /// What forged listed, once it has.
    pub list: Option<MemoryList>,
    /// The memory selected, by id.
    pub selected: Option<i64>,
    /// Whether the least used are listed first, to prune.
    pub least_used: bool,
}

/// A call to forged for the Memory tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemoryCall {
    /// Load a bot's memories, the last written or the least used first.
    Load {
        bot: String,
        least_used: bool,
    },
    /// Keep your text for a bot's memory, or a new one.
    Save(MemoryEdit),
    Delete(i64),
}

/// What your editor opens for the Memory tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryEdit {
    pub bot: String,
    /// The memory edited; `None` for a new one.
    pub id: Option<i64>,
    pub text: String,
}

impl MemoryTab {
    pub fn memories(&self) -> &[MemoryInfo] {
        self.list.as_ref().map_or(&[], |l| l.memories.as_slice())
    }

    /// The selected memory: the one picked if it's still listed, else the
    /// first.
    pub fn current(&self) -> Option<&MemoryInfo> {
        let all = self.memories();
        self.selected
            .and_then(|id| all.iter().find(|m| m.id == id))
            .or_else(|| all.first())
    }

    fn at(&self) -> usize {
        let id = self.current().map(|m| m.id);
        self.memories()
            .iter()
            .position(|m| Some(m.id) == id)
            .unwrap_or(0)
    }

    /// Load the memories as they are now.
    pub(crate) fn load(&self) -> Effect {
        Effect::Request(Request::Memory(MemoryCall::Load {
            bot: self.bot.clone(),
            least_used: self.least_used,
        }))
    }
}

impl App {
    /// Open `bot`'s Memory tab; its memories load.
    pub(crate) fn open_memory(&mut self, bot: &str) -> Vec<Effect> {
        if !self.bots.iter().any(|b| b.id == bot) {
            self.note(&format!("there's no bot `{bot}` here"));
            return Vec::new();
        }
        if self.memory.bot != bot {
            self.memory = MemoryTab {
                bot: bot.to_string(),
                ..MemoryTab::default()
            };
        }
        let mut effects = self.show(Screen::Memory, Focus::Within);
        effects.push(self.memory.load());
        effects
    }

    /// The bot whose chat is open, if a bot's chat is.
    pub(crate) fn chat_bot(&self) -> Option<&str> {
        let bot = self.current.strip_prefix('@')?;
        self.bots.iter().any(|b| b.id == bot).then_some(bot)
    }

    /// forged listed `bot`'s memories.
    pub(crate) fn memories_listed(&mut self, bot: &str, list: MemoryList) -> Vec<Effect> {
        if bot == self.memory.bot {
            self.memory.list = Some(list);
        }
        Vec::new()
    }

    /// A key on the Memory tab.
    pub(super) fn memory_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        let current = self.memory.current().cloned();
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.pick_memory(-1),
            KeyCode::Down | KeyCode::Char('j') => self.pick_memory(1),
            // Its other tab, wherever `/memory` was typed.
            KeyCode::Tab | KeyCode::BackTab => {
                let chat = format!("@{}", self.memory.bot);
                return self.go_to_chat(&chat, Focus::Navigating);
            }
            KeyCode::Esc => return self.show(Screen::Chat, Focus::Navigating),
            KeyCode::Char('e') => {
                if let Some(m) = current {
                    return vec![Effect::Edit(Editing::Memory(MemoryEdit {
                        bot: self.memory.bot.clone(),
                        id: Some(m.id),
                        text: m.text,
                    }))];
                }
            }
            KeyCode::Char('a') => {
                return vec![Effect::Edit(Editing::Memory(MemoryEdit {
                    bot: self.memory.bot.clone(),
                    id: None,
                    text: String::new(),
                }))];
            }
            KeyCode::Char('d') => {
                if let Some(m) = current {
                    self.warn_of_memory(&m);
                }
            }
            KeyCode::Char('u') => {
                self.memory.least_used = !self.memory.least_used;
                self.memory.selected = None;
                return vec![self.memory.load()];
            }
            _ => {}
        }
        Vec::new()
    }

    pub(super) fn pick_memory(&mut self, by: isize) {
        let all = self.memory.memories();
        let Some(last) = all.len().checked_sub(1) else {
            return;
        };
        let next = self.memory.at().saturating_add_signed(by).min(last);
        self.memory.selected = Some(all[next].id);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::app::Msg;
    use crate::tui::keys::tests::{press, with_bots};

    pub(crate) fn memory(id: i64, text: &str) -> MemoryInfo {
        MemoryInfo {
            id,
            bot: "developer".into(),
            text: text.into(),
            tags: vec!["db".into()],
            run: Some(12),
            tainted: id == 2,
            by_you: false,
            created_at_ms: 0,
            updated_at_ms: 0,
            last_used_at_ms: None,
            use_count: 3,
        }
    }

    pub(crate) fn listed(memories: Vec<MemoryInfo>) -> Msg {
        Msg::Memories {
            bot: "developer".into(),
            list: MemoryList {
                count: u32::try_from(memories.len()).unwrap(),
                max: 500,
                memories,
            },
        }
    }

    fn loads(least_used: bool) -> Effect {
        Effect::Request(Request::Memory(MemoryCall::Load {
            bot: "developer".into(),
            least_used,
        }))
    }

    #[test]
    fn a_bots_memory_opens_from_its_chat_and_goes_back_to_it() {
        let mut app = with_bots();
        app.current = "@developer".into();
        app.focus = Focus::Navigating;
        assert_eq!(press(&mut app, KeyCode::Tab), [loads(false)]);
        assert_eq!(
            (app.screen, app.memory.bot.as_str()),
            (Screen::Memory, "developer")
        );
        assert_eq!(press(&mut app, KeyCode::Esc), []);
        assert_eq!((app.screen, app.focus), (Screen::Chat, Focus::Navigating));
        // From the lead's chat, which every bot is in, tab does nothing.
        app.current = "all".into();
        assert_eq!(press(&mut app, KeyCode::Tab), []);
        assert_eq!(app.screen, Screen::Chat);
        assert_eq!(app.open_memory("nobody"), []);
    }

    #[test]
    fn tab_goes_from_a_bots_memory_to_its_chat_and_esc_from_there_to_where_you_asked() {
        let mut app = with_bots();
        app.current = "all".into();
        app.open_memory("developer");
        press(&mut app, KeyCode::Tab);
        assert_eq!(
            (app.screen, app.current.as_str()),
            (Screen::Chat, "@developer")
        );
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.screen, Screen::Memory);
        press(&mut app, KeyCode::Tab);
        press(&mut app, KeyCode::Esc);
        assert_eq!((app.screen, app.current.as_str()), (Screen::Chat, "all"));
    }

    #[test]
    fn memories_are_edited_written_deleted_and_pruned_by_key() {
        let mut app = with_bots();
        app.open_memory("developer");
        app.update(listed(vec![
            memory(1, "one"),
            memory(2, "two"),
            memory(3, "three"),
        ]));
        let edit = |id: i64, text: &str| {
            vec![Effect::Edit(Editing::Memory(MemoryEdit {
                bot: "developer".into(),
                id: Some(id),
                text: text.into(),
            }))]
        };
        assert_eq!(press(&mut app, KeyCode::Char('e')), edit(1, "one"));
        press(&mut app, KeyCode::Down);
        assert_eq!(press(&mut app, KeyCode::Char('e')), edit(2, "two"));
        assert_eq!(
            press(&mut app, KeyCode::Char('a')),
            [Effect::Edit(Editing::Memory(MemoryEdit {
                bot: "developer".into(),
                id: None,
                text: String::new(),
            }))]
        );
        // `d` asks; only `y` deletes.
        assert_eq!(press(&mut app, KeyCode::Char('d')), []);
        assert!(app.dialog.is_some());
        assert_eq!(press(&mut app, KeyCode::Char('n')), []);
        assert_eq!(app.dialog, None);
        press(&mut app, KeyCode::Char('d'));
        assert_eq!(
            press(&mut app, KeyCode::Char('y')),
            [Effect::Request(Request::Memory(MemoryCall::Delete(2)))]
        );
        // Held by memory: a list without it moves to the first, not onto
        // its neighbour by place.
        app.update(listed(vec![memory(3, "three"), memory(2, "two")]));
        assert_eq!(app.memory.current().map(|m| m.id), Some(2));
        app.update(listed(vec![memory(1, "one"), memory(3, "three")]));
        assert_eq!(app.memory.current().map(|m| m.id), Some(1));
        assert_eq!(press(&mut app, KeyCode::Char('u')), [loads(true)]);
        assert!(app.memory.least_used);
        // Another bot's list doesn't land here.
        app.update(Msg::Memories {
            bot: "qa".into(),
            list: MemoryList {
                memories: vec![memory(9, "nine")],
                count: 1,
                max: 500,
            },
        });
        assert_eq!(app.memory.current().map(|m| m.id), Some(1));
    }
}
