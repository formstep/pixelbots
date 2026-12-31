//! A bot's memory (spec §5.3, §17.2): what it saved, by project, and what
//! went lately. It's a view of the bot's page, which `/memory` opens too, and
//! holds the keys like a list: arrows pick a memory and `⏎` opens the card it
//! was learned on. Nothing here changes one: you tell the bot (ADR 67).
//!
//! The selection is held by memory, so one that's saved or goes meanwhile
//! never moves the keys onto another.

use crate::tui::app::{App, Effect, Request};
use crate::tui::places::View;
use forge::text::card_of;
use forge_proto::{MemoryGone, MemoryInfo, MemoryList, MemoryWhose};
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
}

/// Memories that stand under one heading, the newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group<'a> {
    pub of: Of<'a>,
    pub memories: Vec<Entry<'a>>,
}

/// A memory on the page, and how it went if it did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry<'a> {
    pub memory: &'a MemoryInfo,
    pub gone: Option<&'a MemoryGone>,
}

/// What the memories of a group have in common.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Of<'a> {
    Kept(&'a MemoryWhose),
    /// Those that went in the last 30 days, whosever they were.
    Gone,
}

impl MemoryTab {
    /// Whether the bot has none, and none that went lately. Not known until
    /// forged has listed them.
    pub fn is_empty(&self) -> bool {
        let list = self.list.as_ref();
        list.is_some_and(|list| list.memories.is_empty() && list.gone.is_empty())
    }

    /// Load the memories as they are now.
    pub(crate) fn load(&self) -> Effect {
        Effect::Request(Request::LoadMemories(self.bot.clone()))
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

    /// The groups the page has, from its top: those for every project, each
    /// project's as the sidebar lists them, those of a project that isn't
    /// listed any more, those whose project isn't known, and those that went.
    /// Only what holds something.
    pub fn memory_groups(&self) -> Vec<Group<'_>> {
        let Some(list) = &self.memory.list else {
            return Vec::new();
        };
        let projects = self.projects_in_order();
        let place = |whose: &MemoryWhose| match whose {
            MemoryWhose::EveryProject => (0, 0),
            MemoryWhose::Project(name) => {
                let listed = projects.iter().position(|project| project.name == *name);
                listed.map_or((2, 0), |at| (1, at))
            }
            MemoryWhose::NotKnown => (3, 0),
        };
        let mut groups: Vec<Group<'_>> = Vec::new();
        for memory in &list.memories {
            let of = Of::Kept(&memory.whose);
            let entry = Entry { memory, gone: None };
            match groups.iter_mut().find(|group| group.of == of) {
                Some(group) => group.memories.push(entry),
                None => groups.push(Group {
                    of,
                    memories: vec![entry],
                }),
            }
        }
        // Projects that aren't listed stay in the order they were met in.
        groups.sort_by_key(|group| match group.of {
            Of::Kept(whose) => place(whose),
            Of::Gone => (4, 0),
        });
        if !list.gone.is_empty() {
            let gone = list.gone.iter().map(|went| Entry {
                memory: &went.memory,
                gone: Some(&went.gone),
            });
            groups.push(Group {
                of: Of::Gone,
                memories: gone.collect(),
            });
        }
        groups
    }

    /// Every memory on the page, from its top.
    fn memories_in_order(&self) -> Vec<Entry<'_>> {
        let groups = self.memory_groups().into_iter();
        groups.flat_map(|group| group.memories).collect()
    }

    /// The selected memory: the one picked if it's still listed, else the
    /// first.
    pub fn memory_lit(&self) -> Option<Entry<'_>> {
        let all = self.memories_in_order();
        let is_picked = |entry: &&Entry<'_>| Some(entry.memory.id) == self.memory.selected;
        let picked = all.iter().find(is_picked);
        picked.or(all.first()).copied()
    }

    /// The card the selected memory was learned on, if there's one to open.
    pub fn memory_card(&self) -> Option<u64> {
        let card = card_of(self.memory_lit()?.memory.place.as_deref()?)?;
        self.board.project_of(card).map(|_| card)
    }

    /// A key in a bot's memory.
    pub(super) fn memory_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.pick_memory(-1),
            KeyCode::Down | KeyCode::Char('j') => self.pick_memory(1),
            KeyCode::Home => self.pick_memory(isize::MIN),
            KeyCode::End => self.pick_memory(isize::MAX),
            KeyCode::Esc => self.go_out(),
            KeyCode::Enter => {
                if let Some(card) = self.memory_card() {
                    return self.open_card(card);
                }
            }
            _ => {}
        }
        Vec::new()
    }

    pub(super) fn pick_memory(&mut self, by: isize) {
        let lit = self.memory_lit();
        let all = self.memories_in_order();
        let Some(last) = all.len().checked_sub(1) else {
            return;
        };
        let at = all.iter().position(|m| Some(*m) == lit).unwrap_or(0);
        let next = all[at.saturating_add_signed(by).min(last)].memory.id;
        self.memory.selected = Some(next);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::app::{Focus, Msg, Screen};
    use crate::tui::keys::project::tests::on_board;
    use crate::tui::keys::tests::{press, with_bots};
    use crate::tui::places::Place;
    use crate::tui::projects::tests::{listed as projects_listed, project, shop};
    use forge_proto::{GoneMemory, MemoryWent};

    /// One of developer's for every project, the second marked.
    pub(crate) fn memory(id: i64, text: &str) -> MemoryInfo {
        MemoryInfo {
            id,
            bot: "developer".into(),
            text: text.into(),
            tags: vec!["db".into()],
            whose: MemoryWhose::EveryProject,
            why: Some("the suite failed".into()),
            place: Some("all".into()),
            tainted: id == 2,
            by_you: false,
            updated_at_ms: 0,
            last_used_at_ms: None,
            score: Some(50),
        }
    }

    pub(crate) fn of_project(name: &str, id: i64, text: &str) -> MemoryInfo {
        MemoryInfo {
            whose: MemoryWhose::Project(name.into()),
            ..memory(id, text)
        }
    }

    /// `memory` once its bot dropped it.
    pub(crate) fn dropped(memory: MemoryInfo) -> GoneMemory {
        GoneMemory {
            memory,
            gone: MemoryGone {
                at_ms: 0,
                how: MemoryWent::Dropped,
                why: Some("it's wrong".into()),
                place: Some("shop".into()),
                now: None,
            },
        }
    }

    pub(crate) fn listed(memories: Vec<MemoryInfo>) -> Msg {
        listed_with(memories, Vec::new())
    }

    /// developer's memories, and those that went.
    pub(crate) fn listed_with(memories: Vec<MemoryInfo>, gone: Vec<GoneMemory>) -> Msg {
        Msg::Memories {
            bot: "developer".into(),
            answer: Ok(MemoryList {
                count: u32::try_from(memories.len()).unwrap(),
                max: 500,
                memories,
                gone,
            }),
        }
    }

    fn loads() -> Effect {
        Effect::Request(Request::LoadMemories("developer".into()))
    }

    #[test]
    fn a_bots_memory_is_a_view_of_its_page_and_esc_leads_out_of_it() {
        let mut app = with_bots();
        let place = Place::Bot("developer".into());
        app.go_to_view(&place, Some(View::Work), Focus::Navigating);
        assert!(press(&mut app, KeyCode::Right).contains(&loads()));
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
    fn memories_stand_by_project_as_in_the_sidebar_and_those_that_went_last() {
        let mut app = with_bots();
        app.update(projects_listed(vec![
            project("checkout", &[]),
            shop(&[]),
            project("web", &[]),
        ]));
        app.open_memory("developer");
        let not_known = MemoryInfo {
            whose: MemoryWhose::NotKnown,
            ..memory(3, "?")
        };
        app.update(listed_with(
            vec![
                not_known,
                of_project("removed", 4, "r"),
                of_project("checkout", 5, "c"),
                of_project("shop", 6, "s, the newer"),
                memory(7, "all"),
                of_project("shop", 8, "s"),
            ],
            vec![dropped(memory(9, "gone"))],
        ));
        let groups = app.memory_groups();
        let ids: Vec<Vec<i64>> = groups
            .iter()
            .map(|group| group.memories.iter().map(|m| m.memory.id).collect())
            .collect();
        // Nothing of web's, so no heading for it.
        assert_eq!(
            ids,
            [vec![7], vec![6, 8], vec![5], vec![4], vec![3], vec![9]]
        );
        assert_eq!(groups.last().map(|group| group.of), Some(Of::Gone));
    }

    #[test]
    fn the_arrows_go_through_every_group_and_hold_the_memory_theyre_on() {
        let mut app = with_bots();
        app.open_memory("developer");
        let all = || {
            listed_with(
                vec![of_project("shop", 1, "one"), memory(3, "three")],
                vec![dropped(memory(5, "five"))],
            )
        };
        let lit = |app: &App| app.memory_lit().map(|m| m.memory.id);
        app.update(all());
        assert_eq!(lit(&app), Some(3));
        for id in [1, 5, 5] {
            press(&mut app, KeyCode::Down);
            assert_eq!(lit(&app), Some(id));
        }
        press(&mut app, KeyCode::Up);
        // It went meanwhile, and stands with the others that did.
        app.update(listed_with(
            vec![memory(3, "three")],
            vec![dropped(memory(1, "one")), dropped(memory(5, "five"))],
        ));
        assert_eq!(lit(&app), Some(1));
        app.update(listed(vec![memory(3, "three")]));
        assert_eq!(lit(&app), Some(3), "it isn't there any more");
        // Another bot's list doesn't land here.
        app.update(Msg::Memories {
            bot: "qa".into(),
            answer: Ok(MemoryList {
                memories: vec![memory(9, "nine")],
                gone: Vec::new(),
                count: 1,
                max: 500,
            }),
        });
        assert_eq!(lit(&app), Some(3));
    }

    /// You tell the bot (ADR 67): what once wrote, edited, deleted and sorted
    /// does nothing.
    #[test]
    fn no_key_changes_a_memory() {
        let mut app = with_bots();
        app.open_memory("developer");
        app.update(listed(vec![memory(1, "one"), memory(3, "three")]));
        let before = format!("{:?}", app.memory);
        for key in ['a', 'e', 'd', 'u'] {
            assert_eq!(press(&mut app, KeyCode::Char(key)), [], "{key}");
            assert_eq!((&app.dialog, app.screen), (&None, Screen::Memory), "{key}");
            assert_eq!(format!("{:?}", app.memory), before, "{key}");
        }
    }

    #[test]
    fn enter_opens_the_card_a_memory_was_learned_on_if_there_is_one() {
        for (place, card) in [
            (Some("#64"), Some(64)),
            (Some("#777"), None),
            (Some("shop"), None),
            (None, None),
        ] {
            let mut app = on_board();
            app.open_memory("developer");
            app.update(listed(vec![MemoryInfo {
                place: place.map(String::from),
                ..memory(1, "one")
            }]));
            assert_eq!(app.memory_card(), card, "{place:?}");
            press(&mut app, KeyCode::Enter);
            let screen = card.map_or(Screen::Memory, |_| Screen::Card);
            assert_eq!(app.screen, screen, "{place:?}");
        }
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
        assert!(asked.contains(&loads()), "asked for again: {asked:?}");
        app.update(unread());
        assert!(app.memory.failed.is_some());
        app.update(listed(vec![memory(1, "one")]));
        assert_eq!(app.memory.failed, None);
        app.update(unread());
        assert!(app.memory.list.is_some() && app.memory.failed.is_none());
    }
}
