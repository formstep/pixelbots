//! What the factory page opens with (spec §10.4): what went wrong, what's
//! going on, what starts next and what got done, and then the way to all the
//! factory has. A group with nothing in it isn't listed, and nothing is
//! listed twice. How a line reads is the view's.

use super::Item;
use crate::tui::app::App;
use crate::tui::view::day;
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
/// The most lines of what's due next, and of what got done.
const NEXT: usize = 5;
const DONE: usize = 8;

/// Whether the day's work used its budget, so that routines start nothing
/// more today.
pub fn is_spent(usage: &UsageSummary) -> bool {
    usage.daily_tokens > 0 && usage.today.tokens >= usage.daily_tokens
}

/// Whether bots can't use a server until you've looked at it.
fn is_broken(server: &McpServerInfo) -> bool {
    !server.connected || server.last_error.is_some()
}

/// Whether two runs of a bot are tries at the same work: a card's, a
/// routine's, or what's asked for in one channel.
fn same_work(a: &RunSummary, b: &RunSummary) -> bool {
    a.bot == b.bot
        && match (a.card, &a.routine) {
            (Some(card), _) => b.card == Some(card),
            (None, Some(_)) => b.card.is_none() && b.routine == a.routine,
            (None, None) => b.card.is_none() && b.routine.is_none() && a.channel == b.channel,
        }
}

impl App {
    /// The groups with something in them at `now_ms`, in the order they're
    /// listed.
    pub fn overview(&self, now_ms: i64) -> Vec<Grouped> {
        let whole = |group, items| Grouped {
            group,
            items,
            more: 0,
        };
        let cut = |group, mut items: Vec<Item>, most: usize| {
            let more = items.len().saturating_sub(most);
            items.truncate(most);
            Grouped { group, items, more }
        };
        let ended = self.ended(now_ms);
        let groups = [
            whole(Group::Look, self.to_look_at(&ended.failed)),
            whole(Group::Now, self.going_on()),
            cut(Group::Next, self.due(now_ms), NEXT),
            cut(Group::Lately, ended.lately, DONE),
            whole(Group::Setup, self.setup()),
        ];
        let filled = groups.into_iter().filter(|g| !g.items.is_empty());
        filled.collect()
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

    /// The runs that haven't ended, in the order they were made, so that a
    /// new one moves none of them.
    fn going_on(&self) -> Vec<Item> {
        let going = self.runs.iter().rev().filter(|r| !has_ended(r.status));
        going.map(|r| Item::Run(r.number)).collect()
    }

    /// The runs that ended, the newest end first: those that failed and are
    /// to be looked at, and the others of the last day.
    fn ended(&self, now_ms: i64) -> Ended {
        let mut runs: Vec<&RunSummary> = self.runs.iter().filter(|r| has_ended(r.status)).collect();
        runs.sort_by_key(|r| std::cmp::Reverse((r.updated_at_ms, r.number)));
        let mut ended = Ended::default();
        for run in runs {
            let ago = now_ms - run.updated_at_ms;
            let item = Item::Run(run.number);
            let failed = run.status == RunStatus::Failed;
            if failed && ago < FAILED_FOR && !self.was_tried_again(run) {
                // A routine that switched itself off says so of its runs.
                if !self
                    .tripped()
                    .any(|name| run.routine.as_deref() == Some(name))
                {
                    ended.failed.push(item);
                }
            } else if ago < LATELY {
                ended.lately.push(item);
            }
        }
        ended
    }

    /// Whether the bot took up what `failed` was for again.
    fn was_tried_again(&self, failed: &RunSummary) -> bool {
        let newer = self.runs.iter().filter(|r| r.number > failed.number);
        newer.into_iter().any(|r| same_work(failed, r))
    }

    /// The routines that switched themselves off after failing, by name.
    fn tripped(&self) -> impl Iterator<Item = &str> {
        let shown = self.routines.shown().into_iter();
        let tripped = shown.filter(|a| a.switch == RoutineSwitch::Tripped);
        tripped.map(|a| a.name.as_str())
    }

    /// The routines a schedule starts next, the first one first: none that
    /// won't start, because it's off, all are paused, another Mac runs them
    /// or the day's budget is used.
    fn due(&self, now_ms: i64) -> Vec<Item> {
        let list = self.routines.list.as_ref();
        let Some(list) = list.filter(|l| l.here && l.paused_at_ms.is_none()) else {
            return Vec::new();
        };
        let not_today = self.budget_spent().then(|| day(now_ms)).flatten();
        let on = list
            .routines
            .iter()
            .filter(|a| a.switch == RoutineSwitch::On);
        let mut due: Vec<(i64, &str)> = on
            .filter_map(|a| Some((a.next_ms?, a.name.as_str())))
            .filter(|(at, _)| not_today.is_none() || day(*at) != not_today)
            .collect();
        due.sort_unstable();
        let named = due.into_iter().map(|(_, name)| Item::Routine(name.into()));
        named.collect()
    }

    fn budget_spent(&self) -> bool {
        self.factory.used().is_some_and(is_spent)
    }

    /// Where the rest of the factory is listed.
    fn setup(&self) -> Vec<Item> {
        let servers = !self.secrets.servers.is_empty();
        let mut items = vec![Item::Bots, Item::Routines];
        items.extend(servers.then_some(Item::Connections));
        // It's what to look at once the budget is used.
        items.extend((!self.budget_spent()).then_some(Item::Usage));
        items.extend([Item::Runs, Item::Log]);
        items
    }
}

/// The runs that ended, each in one of the two.
#[derive(Default)]
struct Ended {
    failed: Vec<Item>,
    lately: Vec<Item>,
}

fn has_ended(status: RunStatus) -> bool {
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
