//! The header's tabs (spec §17.2, ADR 54): the lead's chat first, then all
//! projects, the board, the files, the factory and the settings. Here is
//! which tab a screen stands under and what a tab opens; what's drawn of
//! them is `view::chrome`'s.
//!
//! `projects` opens on the overview (`overview`) the first time and then
//! where you left it: the overview, or the page of a project or the chat of a
//! bot that you had open there. With one project there's nothing to choose
//! between, and it opens on that one's page.

use super::app::{App, Effect, Focus, Screen};
use super::project::Lit;
use super::roll_call;
use forge_proto::{BotInfo, BotStatus, LEAD_CHAT, RunStatus};

/// A tab of the header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    /// The lead's chat, by the lead's own name.
    Lead,
    Projects,
    Board,
    Files,
    Factory,
    Settings,
}

impl Tab {
    /// Every tab, as the header lists them and ←/→ walk them. Git's shows
    /// once Git is built (spec §17.2).
    pub const ALL: [Self; 6] = [
        Self::Lead,
        Self::Projects,
        Self::Board,
        Self::Files,
        Self::Factory,
        Self::Settings,
    ];
}

/// What the `projects` tab opens on when you come back to it.
#[derive(Debug, Clone, Default)]
pub struct LeftProjects {
    shows: Shows,
    /// The chat last open that isn't the lead's.
    chat: Option<OpenChat>,
}

/// What the `projects` tab last showed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Shows {
    #[default]
    Overview,
    Chat,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct OpenChat {
    /// What was picked: a project, or the lead's chat with a bot's over it.
    picked: String,
    /// The chat itself: the project's, or `@bot`.
    chat: String,
}

impl App {
    /// The tab the screen stands under: Waiting is a part of the lead's, and
    /// a bot's chat one of the projects'.
    pub fn tab(&self) -> Tab {
        match self.screen {
            Screen::Chat | Screen::Memory if self.current == LEAD_CHAT => Tab::Lead,
            Screen::Waiting => Tab::Lead,
            Screen::Chat | Screen::Memory | Screen::Projects => Tab::Projects,
            Screen::Board => Tab::Board,
            Screen::Files => Tab::Files,
            Screen::Factory => Tab::Factory,
            Screen::Settings => Tab::Settings,
        }
    }

    /// Whether the lead works, so that the spark on its tab turns: not for a
    /// roll call.
    pub fn lead_at_work(&self) -> bool {
        let Some(lead) = self.lead() else {
            return false;
        };
        let status = |bot: &BotInfo| bot.id == lead && bot.status == BotStatus::Running;
        let mut own = self.runs.iter().filter(|run| run.bot == lead);
        self.bots.iter().any(status)
            || own.any(|run| run.status == RunStatus::Running && !roll_call::is_of_one(run))
    }

    /// Whether there's another project than the one you're in, quiet ones
    /// too: only then there's a list of all of them to go to.
    pub fn has_overview(&self) -> bool {
        self.projects.list.len() != 1
    }

    /// Go to `tab`, with the keys on `focus` or the nearest it has.
    pub(super) fn go_to_tab(&mut self, tab: Tab, focus: Focus) -> Vec<Effect> {
        match tab {
            Tab::Lead => self.go_to_chat(LEAD_CHAT, focus),
            Tab::Projects => self.go_to_projects(focus),
            Tab::Board => self.show(Screen::Board, focus),
            Tab::Files => self.show(Screen::Files, focus),
            Tab::Factory => self.show(Screen::Factory, focus),
            Tab::Settings => self.show(Screen::Settings, focus),
        }
    }

    /// The tab left (`-1`) or right (`1`) of this one; none past the ends.
    /// The keys stay on what moves between them.
    pub(super) fn step_tab(&mut self, by: isize) -> Vec<Effect> {
        let here = self.tab();
        let at = Tab::ALL.iter().position(|tab| *tab == here).unwrap_or(0);
        match Tab::ALL.get(at.saturating_add_signed(by)) {
            Some(tab) if *tab != here => self.go_to_tab(*tab, Focus::Navigating),
            _ => Vec::new(),
        }
    }

    /// The `projects` tab as you left it.
    fn go_to_projects(&mut self, focus: Focus) -> Vec<Effect> {
        let chat = self.left_projects.chat.clone();
        let chat = chat.filter(|_| self.left_projects.shows == Shows::Chat || !self.has_overview());
        match chat.filter(|open| self.is_still_there(open)) {
            Some(open) if self.picked() == open.picked => self.go_to_chat(&open.chat, focus),
            Some(open) => {
                let mut effects = self.go_to_chat(&open.picked, focus);
                if open.chat != open.picked {
                    effects.extend(self.open(&open.chat));
                    self.focus = self.nearest(focus);
                }
                effects
            }
            None => self.all_projects(focus),
        }
    }

    /// Whether what was open can be opened again: the project it was in is
    /// listed, and the bot too if it was a bot's.
    fn is_still_there(&self, open: &OpenChat) -> bool {
        let project = open.picked == LEAD_CHAT || self.projects.named(&open.picked).is_some();
        let bot = open.chat.strip_prefix('@');
        project && bot.is_none_or(|bot| self.bots.iter().any(|b| b.id == bot))
    }

    /// All projects, or the chat of the only one there is.
    pub(super) fn all_projects(&mut self, focus: Focus) -> Vec<Effect> {
        match self.projects.list.as_slice() {
            [only] => {
                let only = only.name.clone();
                self.go_to_chat(&only, focus)
            }
            _ => self.show_overview(),
        }
    }

    /// Another screen is about to show: keep what the `projects` tab has.
    pub(super) fn leaving_projects(&mut self) {
        if self.tab() == Tab::Projects {
            self.left_projects.shows = match self.screen {
                Screen::Projects => Shows::Overview,
                _ => Shows::Chat,
            };
        }
    }

    /// The open chat is another now: the `projects` tab goes back to it,
    /// unless it's the lead's, which has a tab of its own.
    pub(super) fn keep_open_chat(&mut self) {
        if self.current != LEAD_CHAT {
            self.left_projects.chat = Some(OpenChat {
                picked: self.picked().to_string(),
                chat: self.current.clone(),
            });
        }
    }

    /// `^j`/`^k` from any screen: the project after or before the one you're
    /// in or on, in the overview's order, around the ends and past the quiet
    /// ones. From another tab it's the project you were in. As you write
    /// you land in its prompt, and a draft for the lead goes along; else on
    /// its list, as you left it.
    pub(super) fn step_project(&mut self, by: isize) -> Vec<Effect> {
        let here = match self.tab() {
            Tab::Projects if self.screen == Screen::Projects => self.overview_lit_project(),
            Tab::Projects => Some(self.picked().to_string()),
            _ => None,
        };
        let names: Vec<&str> = (self.projects.list.iter())
            .filter(|project| !project.quiet || here.as_ref() == Some(&project.name))
            .map(|project| project.name.as_str())
            .collect();
        let to = if self.tab() == Tab::Projects {
            let at = |name: &String| names.iter().position(|n| n == name);
            let len = names.len().cast_signed();
            let next = match here.as_ref().and_then(at) {
                Some(at) => at.cast_signed() + by,
                // From none of them it's the first that way.
                None if by > 0 => 0,
                None => -1,
            };
            let next = (len > 0).then(|| next.rem_euclid(len).cast_unsigned());
            next.and_then(|next| names.get(next)).copied()
        } else {
            let left = self.left_projects.chat.as_ref();
            let left = left.map(|open| open.picked.as_str());
            let left = left.filter(|name| self.projects.named(name).is_some());
            left.or(names.first().copied())
        };
        let Some(to) = to.map(String::from) else {
            return Vec::new();
        };
        if self.screen == Screen::Chat && self.current == to {
            return Vec::new();
        }
        if self.focus != Focus::Typing {
            return self.go_to_chat(&to, Focus::Within);
        }
        let draft = self.draft_to_carry();
        let effects = self.write_in_project(&to);
        if let Some(from) = draft {
            self.carry_draft(&from);
        }
        effects
    }

    /// Show project `name`'s chat, with the keys in its prompt.
    pub(super) fn write_in_project(&mut self, name: &str) -> Vec<Effect> {
        self.will_light(name, Lit::Name);
        self.go_to_chat(name, Focus::Typing)
    }
}

#[cfg(test)]
pub(crate) mod tests;
