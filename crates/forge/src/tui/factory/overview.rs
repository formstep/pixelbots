//! What the factory page opens with (spec §10.4): what went wrong, what's
//! going on, what starts next and what got done, and then the way to all the
//! factory has. A group with nothing in it isn't listed, and nothing is
//! listed twice. How a line reads is the view's.

use super::Item;
use crate::tui::app::{App, Part};
use crate::tui::roll_call::is_unasked;
use forge::when::date;
use forge_proto::{McpServerInfo, RoutineSwitch, RunStatus, RunSummary, UsageSummary};

/// The lines one question about the factory is answered with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// What went wrong and isn't put right.
    Look,
    /// The runs that haven't ended.
    Now,
    /// The routines that are due.
    Next,
    /// The runs that ended not long ago.
    Lately,
    /// Where all the factory has is listed.
    Setup,
}

impl Group {
    pub fn name(self) -> &'static str {
        match self {
            Self::Look => "needs a look",
            Self::Now => "now",
            Self::Next => "next",
            Self::Lately => "done lately",
            Self::Setup => "factory",
        }
    }
}

/// A group that has something in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grouped {
    pub group: Group,
    pub items: Vec<Item>,
    /// How many it leaves to the page that lists them all.
    pub more: usize,
}

const HOUR: i64 = 3_600_000;
/// How long a failed run is looked at: a long weekend.
const FAILED_FOR: i64 = 72 * HOUR;
/// How long ago what got done lately ended at most.
const LATELY: i64 = 24 * HOUR;
/// The most lines of runs that failed, of those that haven't ended, of what's
/// due next and of what got done.
const FAILED: usize = 8;
const NOW: usize = 12;
const NEXT: usize = 5;
const DONE: usize = 8;

/// Whether the day's work used its budget, so that routines start nothing
/// more today. What was read of a day that's over says nothing of this one.
fn is_spent(usage: &UsageSummary, now_ms: i64) -> bool {
    let of_today = usage
        .week
        .last()
        .is_none_or(|d| date(d.from_ms) == date(now_ms));
    of_today && usage.today.tokens >= usage.daily_tokens
}

/// Whether bots can't use a server until you've looked at it.
fn is_broken(server: &McpServerInfo) -> bool {
    !server.connected || server.last_error.is_some()
}

/// Whether two runs of a bot are tries at the same work: a card's, a
/// routine's, or what's asked for in one chat.
fn same_work(a: &RunSummary, b: &RunSummary) -> bool {
    a.bot == b.bot
        && match (a.card, &a.routine) {
            (Some(card), _) => b.card == Some(card),
            (None, Some(_)) => b.card.is_none() && b.routine == a.routine,
            (None, None) => b.card.is_none() && b.routine.is_none() && a.channel == b.channel,
        }
}

impl App {
    /// The groups with something in them now, in the order they're listed.
    pub fn overview(&self) -> Vec<Grouped> {
        let ended = self.ended();
        let (failed, more_failed) = self.first(ended.failed, FAILED);
        let (going, more_going) = self.first(self.going_on(), NOW);
        let (next, more_due) = self.first(self.next(), NEXT);
        let (lately, more_ended) = self.first(ended.lately, DONE);
        let of = |group, items, more| Grouped { group, items, more };
        let groups = [
            of(Group::Look, self.to_look_at(&failed), more_failed),
            of(Group::Now, going, more_going),
            of(Group::Next, next, more_due),
            of(Group::Lately, lately, more_ended),
            of(Group::Setup, self.setup(), 0),
        ];
        let filled = groups.into_iter().filter(|g| !g.items.is_empty());
        filled.collect()
    }

    /// The first `most` of `items` and those that stay whatever else is, and
    /// how many are left out.
    fn first(&self, mut items: Vec<Item>, most: usize) -> (Vec<Item>, usize) {
        let over = items.split_off(items.len().min(most));
        let (kept, left): (Vec<Item>, Vec<Item>) =
            over.into_iter().partition(|item| self.keeps(item));
        items.extend(kept);
        (items, left.len())
    }

    /// Whether `item` stays listed whatever else is: you're on its line, or
    /// that says what came of your key.
    fn keeps(&self, item: &Item) -> bool {
        let answered = |name| self.routines.said_of(name).is_some();
        self.factory.picked.as_ref() == Some(item)
            || matches!(item, Item::Routine(name) if answered(name))
    }

    /// What went wrong, with the runs that `failed`. What waits for your
    /// answer isn't here: Waiting has it.
    fn to_look_at(&self, failed: &[Item]) -> Vec<Item> {
        let spent = self.budget_spent().then_some(Item::Usage);
        let tripped = self.tripped().map(|name| Item::Routine(name.into()));
        let servers = self.secrets.servers.iter().filter(|s| is_broken(s));
        let servers = servers.map(|s| Item::Connection(s.id.clone()));
        spent
            .into_iter()
            .chain(failed.iter().cloned())
            .chain(tripped)
            .chain(servers)
            .collect()
    }

    /// The runs that haven't ended: those at work in the order they were
    /// made, so that a new one moves none of them, and then those that were
    /// left, the newest first.
    fn going_on(&self) -> Vec<Item> {
        let going = self.runs.iter().filter(|r| !has_ended(r.status));
        let (mut at_work, left): (Vec<_>, Vec<_>) = going.partition(|r| r.status.is_active());
        at_work.reverse();
        let all = at_work.into_iter().chain(left);
        all.map(|r| Item::Run(r.number)).collect()
    }

    /// The runs that ended, the newest end first: those that failed and are
    /// to be looked at, and the others of the last day.
    fn ended(&self) -> Ended {
        let mut runs: Vec<&RunSummary> = self.runs.iter().filter(|r| has_ended(r.status)).collect();
        runs.sort_by_key(|r| std::cmp::Reverse((r.updated_at_ms, r.number)));
        let mut ended = Ended::default();
        for run in runs {
            let ago = self.now_ms - run.updated_at_ms;
            let item = Item::Run(run.number);
            let failed = run.status == RunStatus::Failed;
            // Nobody waits for what nobody asked for.
            let missed = failed && ago < FAILED_FOR && !is_unasked(run);
            if missed && !self.was_tried_again(run) {
                // A routine that switched itself off says so of its runs.
                let mut tripped = self.tripped();
                let told = tripped.any(|name| run.routine.as_deref() == Some(name));
                if !told || self.keeps(&item) {
                    ended.failed.push(item);
                }
            } else if ago < LATELY || self.keeps(&item) {
                ended.lately.push(item);
            }
        }
        ended
    }

    /// Whether the bot took up what `failed` was for again.
    fn was_tried_again(&self, failed: &RunSummary) -> bool {
        let mut newer = self.runs.iter().filter(|r| r.number > failed.number);
        newer.any(|r| !is_unasked(r) && same_work(failed, r))
    }

    /// The routines that switched themselves off after failing, by name.
    fn tripped(&self) -> impl Iterator<Item = &str> {
        let shown = self.routines.shown().into_iter();
        let tripped = shown.filter(|a| a.switch == RoutineSwitch::Tripped);
        tripped.map(|a| a.name.as_str())
    }

    /// The routines that are due, and after them those that have a line for
    /// what came of your key.
    fn next(&self) -> Vec<Item> {
        let mut next = self.due();
        let shown = self.routines.shown().into_iter();
        let others = shown.filter(|a| a.switch != RoutineSwitch::Tripped);
        let others = others.map(|a| Item::Routine(a.name.clone()));
        let kept: Vec<Item> = others
            .filter(|a| self.keeps(a) && !next.contains(a))
            .collect();
        next.extend(kept);
        next
    }

    /// The routines a schedule starts next, the first one first: none that's
    /// off, while all are paused, on a Mac that doesn't run them, or today
    /// once the budget is used.
    fn due(&self) -> Vec<Item> {
        let list = self.routines.list.as_ref();
        let Some(list) = list.filter(|l| l.here && l.paused_at_ms.is_none()) else {
            return Vec::new();
        };
        let not_today = self.budget_spent().then(|| date(self.now_ms)).flatten();
        let on = list
            .routines
            .iter()
            .filter(|a| a.switch == RoutineSwitch::On);
        let mut due: Vec<(i64, &str)> = on
            .filter_map(|a| Some((a.next_ms?, a.name.as_str())))
            .filter(|(at, _)| not_today.is_none() || date(*at) != not_today)
            .collect();
        due.sort_unstable();
        let named = due.into_iter().map(|(_, name)| Item::Routine(name.into()));
        named.collect()
    }

    /// Whether today's work used its budget, as far as that's read.
    pub fn budget_spent(&self) -> bool {
        let used = self.factory.used();
        used.is_some_and(|usage| is_spent(usage, self.now_ms))
    }

    /// Where the rest of the factory is listed: its connections too where
    /// only why they can't be read is known.
    fn setup(&self) -> Vec<Item> {
        let servers = !self.secrets.servers.is_empty() || self.secrets.unlisted.is_some();
        let mut items = vec![Item::Page(Part::Routines)];
        items.extend(servers.then_some(Item::Page(Part::Connections)));
        items.extend([Item::Page(Part::Runs), Item::Page(Part::Log)]);
        items
    }
}

/// The runs that ended, each in one of the two.
#[derive(Default)]
struct Ended {
    failed: Vec<Item>,
    lately: Vec<Item>,
}

/// Whether nothing more comes of a run that stands so.
pub fn has_ended(status: RunStatus) -> bool {
    match status {
        RunStatus::Completed | RunStatus::Failed | RunStatus::Cancelled | RunStatus::Rejected => {
            true
        }
        RunStatus::Proposed
        | RunStatus::Queued
        | RunStatus::Running
        | RunStatus::Waiting
        | RunStatus::Suspended
        | RunStatus::Interrupted => false,
    }
}

#[cfg(test)]
mod tests;
