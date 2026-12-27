//! A bot's memory (spec §5.3, §17.2): the notes the bot saved, and yours,
//! to read, edit, delete and prune. It's a view of the bot's page, which
//! `/memory` opens too, and holds the keys like a list: arrows pick a
//! memory, `e` edits it in your editor, `a` writes a new one, `d` deletes
//! it once you say `y`, and `u` lists the least used first. A memory marked
//! `!` was saved after its run read untrusted content.
//!
//! The selection is held by memory, so one saved or deleted elsewhere
//! never moves the keys onto another.

use crate::tui::app::{App, Editing, Effect, Request};
use crate::tui::places::View;
use forge_proto::{MemoryInfo, MemoryList};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

/// What a bot's memory page shows.
#[derive(Debug, Clone, Default)]
pub struct MemoryTab {
    /// The bot whose memories these are.
    pub bot: String,
    /// What forged listed, once it has.
    pub list: Option<MemoryList>,
    /// Why there's no list, if forged couldn't give one.
    pub failed: Option<String>,
    /// The memory selected, by id.
    pub selected: Option<i64>,
    /// Whether the least used are listed first, to prune.
    pub least_used: bool,
}

/// A call to forged for a bot's memory.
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

/// The memory your editor opens.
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

    /// Whether they're still on their way.
    pub fn loads(&self) -> bool {
        self.list.is_none() && self.failed.is_none()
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
    /// Go to `bot`'s memory, which loads.
    pub(crate) fn open_memory(&mut self, bot: &str) -> Vec<Effect> {
        if !self.bots.iter().any(|b| b.id == bot) {
            self.note(&format!("there's no bot `{bot}` here"));
            return Vec::new();
        }
        self.go_to_bot(bot, View::Memory)
    }

    /// forged listed `bot`'s memories, or said why it can't.
    pub(crate) fn memories_listed(
        &mut self,
        bot: &str,
        answer: Result<MemoryList, String>,
    ) -> Vec<Effect> {
        if bot != self.memory.bot {
            return Vec::new();
        }
        match answer {
            Ok(list) => {
                self.memory.list = Some(list);
                self.memory.failed = None;
            }
            // The list you see stays, so why there's no newer one is a note.
            Err(why) if self.memory.list.is_some() => self.note(&why),
            Err(why) if self.is_connected() => self.memory.failed = Some(why),
            // The footer says that Forge is off, and once it's back they're
            // asked for again.
            Err(_) => {}
        }
        Vec::new()
    }

    /// A key in a bot's memory.
    pub(super) fn memory_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        let current = self.memory.current().cloned();
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.pick_memory(-1),
            KeyCode::Down | KeyCode::Char('j') => self.pick_memory(1),
            KeyCode::Home => self.pick_memory(isize::MIN),
            KeyCode::End => self.pick_memory(isize::MAX),
            KeyCode::Esc => self.go_out(),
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
    use crate::tui::app::{Focus, Msg, Screen};
    use crate::tui::keys::tests::{press, with_bots};
    use crate::tui::places::Place;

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
            answer: Ok(MemoryList {
                count: u32::try_from(memories.len()).unwrap(),
                max: 500,
                memories,
            }),
        }
    }

    fn loads(least_used: bool) -> Effect {
        Effect::Request(Request::Memory(MemoryCall::Load {
            bot: "developer".into(),
            least_used,
        }))
    }

    #[test]
    fn a_bots_memory_is_a_view_of_its_page_and_esc_leads_out_of_it() {
        let mut app = with_bots();
        let place = Place::Bot("developer".into());
        app.go_to_view(&place, Some(View::Work), Focus::Navigating);
        assert!(press(&mut app, KeyCode::Right).contains(&loads(false)));
        assert_eq!(
            (app.screen, app.memory.bot.as_str()),
            (Screen::Memory, "developer")
        );
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.focus(), Focus::Within);
        assert_eq!(press(&mut app, KeyCode::Esc), []);
        assert_eq!(
            (app.screen, app.focus()),
            (Screen::Memory, Focus::Navigating)
        );
        press(&mut app, KeyCode::Left);
        assert_eq!(app.screen, Screen::Work);
        assert_eq!(app.open_memory("nobody"), []);
        assert_eq!(app.screen, Screen::Work, "it says so where you are");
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
            answer: Ok(MemoryList {
                memories: vec![memory(9, "nine")],
                count: 1,
                max: 500,
            }),
        });
        assert_eq!(app.memory.current().map(|m| m.id), Some(1));
    }

    #[test]
    fn a_memory_that_cant_be_read_says_why_until_its_there() {
        let unread = || Msg::Memories {
            bot: "developer".into(),
            answer: Err("the database is locked".into()),
        };
        let connected = || Msg::Connected {
            daemon: "0.1.0".into(),
            factory: "acme".into(),
        };
        let mut app = with_bots();
        app.open_memory("developer");
        app.update(unread());
        assert_eq!(app.memory.failed, None, "the footer says Forge is off");
        let asked = app.update(connected());
        assert!(asked.contains(&loads(false)), "asked for again: {asked:?}");
        app.update(unread());
        assert!(app.memory.failed.is_some());
        app.update(listed(vec![memory(1, "one")]));
        assert_eq!(app.memory.failed, None);
        app.update(unread());
        assert!(app.memory.list.is_some() && app.memory.failed.is_none());
    }
}
