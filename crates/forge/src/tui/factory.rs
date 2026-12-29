//! The factory page (spec §10.4, §17.2): what goes on in the factory, in one
//! list with what's picked in full beside it, the lists that opens, of the
//! routines and the connections, and what was used. The runs and the log, which it
//! opens too, have keys of their own. Which lines the first list has is
//! `overview`'s. Nothing here changes the factory: what's yours by key are
//! the stops, a routine's switch and pausing them all.

mod overview;

pub use overview::{Group, Grouped, has_ended};

use super::app::{App, Effect, Focus, Request, Screen};
use super::places::{Place, View};
use super::routines::RoutineCall;
use super::screens::Part;
use super::secrets::SecretCall;
use super::view::{self, Reading};
use forge_proto::{Ask, McpServerInfo, ProviderLimits, RunSummary, UsageLimits, UsageSummary};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

/// A line of one of the page's lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// A run, by its number.
    Run(u64),
    /// A routine, by its name.
    Routine(String),
    /// An MCP server, by its id.
    Connection(String),
    Usage,
    /// What opens another of the page's lists, or the runs or the log.
    Page(Part),
}

impl Item {
    /// The page that lists it with all the others of its kind.
    fn listed_on(&self) -> Option<Part> {
        match self {
            Self::Run(_) => Some(Part::Runs),
            Self::Routine(_) => Some(Part::Routines),
            Self::Connection(_) => Some(Part::Connections),
            Self::Usage | Self::Page(_) => None,
        }
    }
}

/// What the page shows and keeps.
#[derive(Debug, Default)]
pub struct FactoryPage {
    pub part: Part,
    /// What's picked in the page's first list, while it's listed.
    picked: Option<Item>,
    /// What's picked in the list of routines or connections that's open.
    within: Option<Item>,
    /// The list the runs were opened from, which esc goes back to.
    pub back: Part,
    /// Whether what's picked shows in the list's place, in a terminal too
    /// narrow for both.
    pub open: bool,
    /// What's picked and the first of its rows that shows, once you've read
    /// on in it.
    read: Option<(Item, usize)>,
    /// What the day's work used, or why that can't be read, once forged
    /// has said.
    pub usage: Option<Result<UsageSummary, String>>,
    /// How much of your subscriptions' limits is used, the whole Mac's, or
    /// why forged can't say, once it has answered.
    pub limits: Option<Result<UsageLimits, String>>,
}

impl FactoryPage {
    /// What forged says of your limits. One that doesn't answer leaves what
    /// it said before, which gets old.
    pub(super) fn limits_told(&mut self, told: Result<UsageLimits, String>) {
        if told.is_ok() || !matches!(self.limits, Some(Ok(_))) {
            self.limits = Some(told);
        }
    }

    /// Whose limits are known, or being read.
    pub fn limits(&self) -> &[ProviderLimits] {
        match &self.limits {
            Some(Ok(limits)) => &limits.providers,
            _ => &[],
        }
    }

    /// Whether forged said what was used and how much of your limits is, or
    /// why it can't.
    pub fn use_is_here(&self) -> bool {
        let loads = |its: &ProviderLimits| its.read.is_none() && its.unread.is_none();
        self.usage.is_some() && self.limits.is_some() && !self.limits().iter().any(loads)
    }

    /// What the day's work used, once it could be read.
    pub fn used(&self) -> Option<&UsageSummary> {
        self.usage.as_ref()?.as_ref().ok()
    }
}

impl App {
    /// The lines of the list the page shows, from the top.
    pub fn factory_items(&self) -> Vec<Item> {
        self.items_of(self.factory.part)
    }

    /// The lines of the list that `part` is; none of the runs and the log,
    /// whose lines aren't the page's.
    pub fn items_of(&self, part: Part) -> Vec<Item> {
        match part {
            Part::Overview => {
                let groups = self.overview().into_iter();
                groups.flat_map(|group| group.items).collect()
            }
            Part::Used => vec![Item::Usage],
            Part::Routines => {
                let routines = self.routines.shown().into_iter();
                routines.map(|a| Item::Routine(a.name.clone())).collect()
            }
            Part::Connections => {
                let servers = self.secrets.servers.iter();
                servers.map(|s| Item::Connection(s.id.clone())).collect()
            }
            Part::Runs | Part::Log => Vec::new(),
        }
    }

    /// The line that's picked: the first until you pick one. Where what you
    /// picked is gone from the page's first list, it's the way to the others
    /// of its kind, on which no key meant for it does anything. None in a
    /// list without lines.
    pub fn factory_item(&self) -> Option<Item> {
        let items = self.factory_items();
        let (picked, instead) = match self.factory.part {
            Part::Overview => {
                let picked = self.factory.picked.clone();
                let page = picked.as_ref().and_then(Item::listed_on);
                (picked, page.map(Item::Page))
            }
            Part::Routines | Part::Connections => (self.factory.within.clone(), None),
            Part::Used | Part::Runs | Part::Log => (None, None),
        };
        let mut wanted = [picked, instead].into_iter().flatten();
        let listed = wanted.find(|item| items.contains(item));
        listed.or_else(|| items.into_iter().next())
    }

    /// The page's first list, as it opens: on the line that was picked, if
    /// that has a reason to be there besides.
    pub(super) fn factory_opened(&mut self) {
        self.factory.part = Part::Overview;
        self.factory.back = Part::Overview;
        self.factory.open = false;
        self.routines.opened();
        let picked = self.factory.picked.take();
        self.factory.picked = picked.filter(|item| self.factory_items().contains(item));
    }

    /// Back to the page's first list from wherever it is, by a click on its
    /// name.
    pub(super) fn back_to_overview(&mut self) -> Vec<Effect> {
        self.factory_opened();
        let mut effects = self.show_part(Part::Overview);
        effects.extend(self.load_picked());
        effects
    }

    /// The MCP server `id`, as it is now.
    pub fn connection(&self, id: &str) -> Option<&McpServerInfo> {
        self.secrets.servers.iter().find(|s| s.id == id)
    }

    /// Whether no bot can use `server` until you allow it, which Waiting asks
    /// you.
    pub fn waits_for_ok(&self, server: &McpServerInfo) -> bool {
        let mut asks = self.asks.iter();
        asks.any(|a| matches!(&a.ask, Ask::McpTools(m) if m.server == server.id && !m.known))
    }

    /// The run `number`, if it's one of the newest.
    pub fn run_numbered(&self, number: u64) -> Option<&RunSummary> {
        self.runs.iter().find(|r| r.number == number)
    }

    /// Open the page on `part` of it, the keys in it, from wherever you
    /// are.
    pub(super) fn open_part(&mut self, part: Part) -> Vec<Effect> {
        let mut effects = Vec::new();
        if self.screen != Screen::Factory {
            self.turn_to_view(&Place::Factory, Some(View::Activity), Focus::Within);
            effects = self.load_chat();
            // Where esc goes back to: the line that opens it.
            if part == Part::Runs {
                self.factory.picked = Some(Item::Page(Part::Runs));
            }
        } else if part == Part::Runs && self.factory.part.is_list() {
            // A run opened on the page itself goes back to its line.
            self.factory.back = self.factory.part;
        }
        self.put_keys(Focus::Within);
        effects.extend(match part {
            Part::Routines | Part::Connections => self.open_list(part, None),
            Part::Log => {
                self.factory.picked = Some(Item::Page(Part::Log));
                self.show_part(part)
            }
            Part::Overview | Part::Used | Part::Runs => self.show_part(part),
        });
        effects
    }

    /// Show `part` of the page, and load what it shows; the log only the
    /// first time, as it's kept current from then on.
    pub(super) fn show_part(&mut self, part: Part) -> Vec<Effect> {
        self.factory.part = part;
        match part {
            Part::Overview | Part::Used | Part::Routines | Part::Connections => {
                self.routines.opened();
                let mut effects = vec![
                    Effect::Request(Request::LoadRuns),
                    Self::load_routines(),
                    Effect::Request(Request::LoadUsage),
                    Effect::Request(Request::Secrets(SecretCall::Load)),
                ];
                let limits = self.shows_limits();
                effects.extend(limits.then_some(Effect::Request(Request::LoadLimits)));
                effects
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

    /// Whether what was used is on screen, or the list that says when too
    /// much was. forged reads your limits only for whoever asks, so nobody
    /// asks from elsewhere.
    pub(super) fn shows_limits(&self) -> bool {
        self.screen == Screen::Factory && matches!(self.factory.part, Part::Overview | Part::Used)
    }

    /// Open the list `part` with `item` picked in it, or its first line.
    fn open_list(&mut self, part: Part, item: Option<Item>) -> Vec<Effect> {
        self.factory.open = false;
        self.factory.within = item;
        let mut effects = self.show_part(part);
        effects.extend(self.load_picked());
        effects
    }

    /// Back from a page to the one that opened it.
    pub(super) fn leave_part(&mut self) -> Vec<Effect> {
        let back = match self.factory.part {
            Part::Runs => std::mem::take(&mut self.factory.back),
            _ => Part::Overview,
        };
        let mut effects = self.show_part(back);
        effects.extend(self.load_picked());
        effects
    }

    /// The runs' page, on run `number`, from wherever you are.
    pub(super) fn go_to_run(&mut self, number: u64) -> Vec<Effect> {
        if let Some(at) = self.runs.iter().position(|r| r.number == number) {
            self.run_cursor = at;
        }
        self.open_part(Part::Runs)
    }

    /// Pick `item`, in the list that's open if it's in it, or else in the
    /// one that lists all of its kind, which opens.
    pub(super) fn pick_item_of_factory(&mut self, item: Item) -> Vec<Effect> {
        if !self.factory_items().contains(&item) {
            return match (item.listed_on(), &item) {
                (_, Item::Run(run)) => self.go_to_run(*run),
                (Some(part), _) => self.open_list(part, Some(item)),
                (None, _) => Vec::new(),
            };
        }
        let picked = match self.factory.part {
            Part::Overview => &mut self.factory.picked,
            _ => &mut self.factory.within,
        };
        if picked.as_ref() != Some(&item) {
            self.factory.read = None;
        }
        *picked = Some(item);
        self.load_picked()
    }

    /// Load what the picked line's detail shows of it.
    fn load_picked(&mut self) -> Vec<Effect> {
        match self.factory_item() {
            Some(Item::Run(_)) => self.load_detail(),
            Some(Item::Routine(name)) => self.routines.pick(&name),
            _ => Vec::new(),
        }
    }

    /// The routines were loaded again: something happened to one of them,
    /// which may be the one that's picked.
    pub(super) fn routines_listed(&mut self) -> Vec<Effect> {
        let picked = self.factory_item();
        if self.screen == Screen::Factory && matches!(picked, Some(Item::Routine(_))) {
            return self.load_picked();
        }
        self.relisted()
    }

    /// The lists were loaded again, which may have changed what's picked:
    /// what its detail shows is loaded, but for a run's or a routine's that's
    /// there.
    pub(super) fn relisted(&mut self) -> Vec<Effect> {
        if self.screen != Screen::Factory {
            return Vec::new();
        }
        self.keep_to_run();
        let there = match self.factory_item() {
            Some(Item::Run(run)) => self.detail.as_ref().is_some_and(|d| d.run.number == run),
            Some(Item::Routine(name)) => self.routines.happened(&name).is_some(),
            _ => true,
        };
        if there {
            return Vec::new();
        }
        self.load_picked()
    }

    /// A run at work that's picked as the first line is picked for good: a
    /// key stops it, and once it has ended that key must not find the pick
    /// on the next run.
    pub(super) fn keep_to_run(&mut self) {
        if self.screen != Screen::Factory {
            return;
        }
        let picked = self.selected_run().filter(|run| run.status.is_active());
        if let Some(number) = picked.map(|run| run.number)
            && self.factory.part == Part::Overview
        {
            self.factory.picked = Some(Item::Run(number));
        }
    }

    /// The first row that shows of what's picked.
    pub fn read_from(&self) -> usize {
        let read = self.factory.read.as_ref();
        let read = read.filter(|(item, _)| Some(item) == self.factory_item().as_ref());
        read.map_or(0, |(_, from)| *from)
    }

    /// Read what's picked from the row that `to` says, if it shows.
    pub(super) fn read_picked(&mut self, to: impl FnOnce(Reading) -> usize) {
        let from = view::factory_reading(self).map(to);
        self.factory.read = self.factory_item().zip(from);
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
        let at = items.iter().position(|i| Some(i) == picked.as_ref());
        at.unwrap_or(0)
    }

    /// `⏎` on what's picked: the page it opens, or what it is in full where
    /// that doesn't stand beside the list, and then its run, or the newest
    /// of its runs.
    pub(super) fn open_factory_item(&mut self) -> Vec<Effect> {
        let Some(item) = self.factory_item() else {
            return Vec::new();
        };
        match item {
            Item::Page(part) if part.is_list() => return self.open_list(part, None),
            Item::Page(part) => return self.show_part(part),
            // It has a view of its own.
            Item::Usage => return self.show_part(Part::Used),
            _ if !view::beside(self) && !self.factory.open => {
                self.factory.open = true;
                return Vec::new();
            }
            _ => {}
        }
        let run = self.run_of_item();
        run.map_or_else(Vec::new, |run| self.go_to_run(run))
    }

    /// The run that's picked, or the newest of the picked routine, if the
    /// runs' page lists it.
    pub fn run_of_item(&self) -> Option<u64> {
        let run = match self.factory_item()? {
            Item::Run(run) => Some(run),
            Item::Routine(name) => {
                let fires = self.routines.happened(&name)?.ok()?;
                fires.iter().find_map(|fire| fire.run.map(|r| r.number))
            }
            Item::Connection(_) | Item::Usage | Item::Page(_) => None,
        };
        run.filter(|n| self.run_numbered(*n).is_some())
    }

    /// A key in one of the page's lists.
    pub(super) fn list_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        self.routines.keyed(key.code);
        let part = self.factory.part;
        match key.code {
            KeyCode::Esc if self.factory.open => self.factory.open = false,
            KeyCode::Esc if matches!(part, Part::Overview | Part::Used) => self.go_out(),
            KeyCode::Esc => return self.leave_part(),
            // It's text to read and no list.
            KeyCode::Char('k') | KeyCode::Up if part == Part::Used => {
                self.read_picked(|reading| reading.moved(-1));
            }
            KeyCode::Char('j') | KeyCode::Down if part == Part::Used => {
                self.read_picked(|reading| reading.moved(1));
            }
            KeyCode::Home if part == Part::Used => {
                self.read_picked(|reading| reading.moved(isize::MIN));
            }
            KeyCode::End if part == Part::Used => {
                self.read_picked(|reading| reading.moved(isize::MAX));
            }
            KeyCode::Enter if part == Part::Used => {}
            KeyCode::Char('k') | KeyCode::Up => return self.step_factory(-1),
            KeyCode::Char('j') | KeyCode::Down => return self.step_factory(1),
            KeyCode::Home => return self.step_factory(isize::MIN),
            KeyCode::End => return self.step_factory(isize::MAX),
            KeyCode::Enter => return self.open_factory_item(),
            KeyCode::Char('p') if self.can_pause() => {
                return vec![Effect::Request(Request::Routines(RoutineCall::PauseAll))];
            }
            KeyCode::Char(' ' | 'r') => {
                if let Some(item @ Item::Routine(_)) = self.factory_item() {
                    return self.key_on_routine(key.code, item);
                }
            }
            _ => {}
        }
        Vec::new()
    }

    /// `space` or `r` on the routine `item`, which stays picked: what the key
    /// does may leave it no other reason to be listed.
    fn key_on_routine(&mut self, key: KeyCode, item: Item) -> Vec<Effect> {
        if self.factory.part == Part::Overview {
            self.factory.picked = Some(item.clone());
        }
        match item {
            Item::Routine(name) => self.routine_key(key, &name),
            _ => Vec::new(),
        }
    }

    /// Whether `p` pauses every routine: also while they aren't listed,
    /// and not where there's none or they're paused. It never ends the
    /// pause, which a second press or a held key would.
    pub fn can_pause(&self) -> bool {
        let list = self.routines.list.as_ref();
        list.is_none_or(|l| l.paused_at_ms.is_none() && !l.routines.is_empty())
    }

    /// What the page's lists load again once forged is back: what couldn't
    /// be read while it was away.
    pub(super) fn factory_reconnected(&self) -> Vec<Effect> {
        if self.screen == Screen::Factory && self.factory.part.is_list() {
            Self::factory_heard("factory.loaded")
        } else {
            Vec::new()
        }
    }

    /// What the page's lists load again for an event of `kind`.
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
