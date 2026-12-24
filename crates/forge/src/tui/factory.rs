//! The factory page (spec §17.2): the factory's bots, its routines, its
//! runs and log, its connections and what the day's work used, in one list,
//! with what's picked in full beside it. `⏎` goes on to its newest run.
//! Nothing here changes the factory: what's yours by key are the stops,
//! a routine's switch and pausing them all.

use super::app::{App, Effect, Focus, Request, Screen};
use super::routines::RoutineCall;
use super::screens::Part;
use super::secrets::SecretCall;
use super::view;
use forge_proto::{McpServerInfo, RunSummary, UsageSummary};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

/// A line of the page's list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// A bot, by its id.
    Bot(String),
    /// A routine, by its name.
    Routine(String),
    /// Every run, and every event, each on a page of its own.
    Runs,
    Log,
    /// An MCP server, by its id.
    Connection(String),
    Usage,
}

/// What the page shows and keeps.
#[derive(Debug, Default)]
pub struct FactoryPage {
    pub part: Part,
    /// What's picked, while it's listed.
    picked: Option<Item>,
    /// Whether what's picked shows in the list's place, in a terminal too
    /// narrow for both.
    pub open: bool,
    /// What the day's work used, or why that can't be read, once forged
    /// has said.
    pub usage: Option<Result<UsageSummary, String>>,
}

impl FactoryPage {
    /// The page as it opens from another screen: its list.
    pub(super) fn opened(&mut self) {
        self.part = Part::Overview;
        self.open = false;
    }

    /// What the day's work used, once it could be read.
    pub fn used(&self) -> Option<&UsageSummary> {
        self.usage.as_ref()?.as_ref().ok()
    }
}

impl App {
    /// The lines of the page's list, from the top.
    pub fn factory_items(&self) -> Vec<Item> {
        let bots = self.bots.iter().map(|b| Item::Bot(b.id.clone()));
        let routines = self.routines.shown().into_iter();
        let servers = self.secrets.servers.iter();
        bots.chain(routines.map(|a| Item::Routine(a.name.clone())))
            .chain([Item::Runs, Item::Log])
            .chain(servers.map(|s| Item::Connection(s.id.clone())))
            .chain([Item::Usage])
            .collect()
    }

    /// The line that's picked: the first until you pick one, or when the
    /// one you picked is gone.
    pub fn factory_item(&self) -> Item {
        let items = self.factory_items();
        let picked = self.factory.picked.as_ref();
        let listed = picked.filter(|item| items.contains(item)).cloned();
        listed
            .or_else(|| items.into_iter().next())
            .unwrap_or(Item::Runs)
    }

    /// The MCP server `id`, as it is now.
    pub fn connection(&self, id: &str) -> Option<&McpServerInfo> {
        self.secrets.servers.iter().find(|s| s.id == id)
    }

    /// The runs of `bot` among the newest, newest first.
    pub fn runs_of<'a>(&'a self, bot: &'a str) -> impl Iterator<Item = &'a RunSummary> {
        self.runs.iter().filter(move |r| r.bot == bot)
    }

    /// Open the page on `part` of it, the keys in it, from wherever you
    /// are.
    pub(super) fn open_part(&mut self, part: Part) -> Vec<Effect> {
        if self.turn_to(Screen::Factory, Focus::Within) != Screen::Factory {
            self.factory.opened();
            // Where esc goes back to: the line that opens it. A run opened
            // on the page itself goes back to its bot or its routine.
            if part == Part::Runs {
                self.factory.picked = Some(Item::Runs);
            }
        }
        if part == Part::Log {
            self.factory.picked = Some(Item::Log);
        }
        self.show_part(part)
    }

    /// Show `part` of the page, and load what it shows; the log only the
    /// first time, as it's kept current from then on.
    pub(super) fn show_part(&mut self, part: Part) -> Vec<Effect> {
        self.factory.part = part;
        match part {
            Part::Overview => {
                self.routines.opened();
                vec![
                    Effect::Request(Request::LoadRuns),
                    Self::load_routines(),
                    Effect::Request(Request::LoadUsage),
                    Effect::Request(Request::Secrets(SecretCall::Load)),
                ]
            }
            Part::Runs => {
                let mut effects = vec![Effect::Request(Request::LoadRuns)];
                effects.extend(self.load_detail());
                effects
            }
            Part::Log if self.log.loaded => Vec::new(),
            Part::Log => vec![Effect::Request(Request::LoadLog(self.log.search.clone()))],
        }
    }

    /// The runs' page, on run `number`, from wherever you are.
    pub(super) fn go_to_run(&mut self, number: u64) -> Vec<Effect> {
        if let Some(at) = self.runs.iter().position(|r| r.number == number) {
            self.run_cursor = at;
        }
        self.open_part(Part::Runs)
    }

    /// Pick `item`, if it's listed.
    pub(super) fn pick_item_of_factory(&mut self, item: Item) -> Vec<Effect> {
        if !self.factory_items().contains(&item) {
            return Vec::new();
        }
        let effects = match &item {
            Item::Routine(name) => self.routines.pick(name),
            _ => Vec::new(),
        };
        self.factory.picked = Some(item);
        effects
    }

    /// Move `by` lines in the list, stopping at its ends.
    pub(super) fn step_factory(&mut self, by: isize) -> Vec<Effect> {
        let items = self.factory_items();
        let to = self.at_in(&items).saturating_add_signed(by);
        match items.get(to.min(items.len().saturating_sub(1))) {
            Some(item) => self.pick_item_of_factory(item.clone()),
            None => Vec::new(),
        }
    }

    fn at_in(&self, items: &[Item]) -> usize {
        let picked = self.factory_item();
        items.iter().position(|i| *i == picked).unwrap_or(0)
    }

    /// `⏎` on what's picked: what it is in full where that doesn't stand
    /// beside the list, then the newest of its runs.
    pub(super) fn open_factory_item(&mut self) -> Vec<Effect> {
        let item = self.factory_item();
        match item {
            Item::Runs => return self.show_part(Part::Runs),
            Item::Log => return self.show_part(Part::Log),
            _ if !view::beside(self) && !self.factory.open => {
                self.factory.open = true;
                return Vec::new();
            }
            _ => {}
        }
        let run = self.newest_run();
        run.map_or_else(Vec::new, |run| self.go_to_run(run))
    }

    /// The newest run of the bot or of the routine that's picked, if the
    /// runs' page lists it.
    pub fn newest_run(&self) -> Option<u64> {
        let run = match self.factory_item() {
            Item::Bot(bot) => self.runs_of(&bot).next().map(|r| r.number),
            Item::Routine(_) => {
                let fires = self.routines.happened()?.ok()?;
                fires.iter().find_map(|fire| fire.run.map(|r| r.number))
            }
            Item::Runs | Item::Log | Item::Connection(_) | Item::Usage => None,
        };
        run.filter(|n| self.runs.iter().any(|r| r.number == *n))
    }

    /// A key in the page's list.
    pub(super) fn overview_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        self.routines.keyed(key.code);
        match key.code {
            KeyCode::Esc if self.factory.open => self.factory.open = false,
            KeyCode::Esc => self.step_out(),
            // Up from the first one is the header again.
            KeyCode::Char('k') | KeyCode::Up if self.at_in(&self.factory_items()) == 0 => {
                self.factory.open = false;
                self.step_out();
            }
            KeyCode::Char('k') | KeyCode::Up => return self.step_factory(-1),
            KeyCode::Char('j') | KeyCode::Down => return self.step_factory(1),
            KeyCode::Enter => return self.open_factory_item(),
            KeyCode::Char('p') if self.can_pause() => {
                return vec![Effect::Request(Request::Routines(RoutineCall::PauseAll))];
            }
            KeyCode::Char(' ' | 'r') => {
                if let Item::Routine(name) = self.factory_item() {
                    return self.routine_key(key.code, &name);
                }
            }
            _ => {}
        }
        Vec::new()
    }

    /// Whether `p` pauses every routine: also while they aren't listed,
    /// and not where there's none or they're paused. It never ends the
    /// pause, which a second press or a held key would.
    pub fn can_pause(&self) -> bool {
        let list = self.routines.list.as_ref();
        list.is_none_or(|l| l.paused_at_ms.is_none() && !l.routines.is_empty())
    }

    /// What the page's list loads again once forged is back: what couldn't
    /// be read while it was away.
    pub(super) fn factory_reconnected(&self) -> Vec<Effect> {
        if self.screen == Screen::Factory && self.factory.part == Part::Overview {
            Self::factory_heard("factory.loaded")
        } else {
            Vec::new()
        }
    }

    /// What the page's list loads again for an event of `kind`.
    pub(super) fn factory_heard(kind: &str) -> Vec<Effect> {
        match kind {
            "factory.loaded" => vec![
                Self::load_routines(),
                Effect::Request(Request::LoadUsage),
                Effect::Request(Request::Secrets(SecretCall::Load)),
            ],
            // A run that ends changes what's said of the routine that
            // started it, and what the day used.
            kind if kind.starts_with("run.") => {
                vec![Self::load_routines(), Effect::Request(Request::LoadUsage)]
            }
            kind if kind.starts_with("routine.") => vec![Self::load_routines()],
            // Not each call to one, which changes nothing here.
            "mcp.connected" | "mcp.disconnected" | "mcp.trusted" => {
                vec![Effect::Request(Request::Secrets(SecretCall::Load))]
            }
            kind if kind.starts_with("approval.") => vec![Effect::Request(Request::LoadUsage)],
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests;
