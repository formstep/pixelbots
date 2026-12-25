//! What the store has of a factory, read at one moment for its overview, and
//! no more of it than is told.

use super::super::at_work::with_taint;
use super::super::telling::waits_to_be_resumed;
use super::Most;
use forge_core::Slug;
use forge_core::approval::ApprovalStatus;
use forge_core::routine::Switch;
use forge_core::workflow::WorkflowStatus;
use forge_store::approvals::{self, Approval};
use forge_store::cards::{self, Authors, Card, Moved};
use forge_store::messages::{self, Message};
use forge_store::runs::{self, Run};
use forge_store::workflow_runs::{self, WorkflowRun};
use forge_store::{Connection, StoreError, routines};
use std::cmp::Reverse;

const HOUR: i64 = 3_600_000;
/// How long a failed run is looked at (ADR 41).
pub(super) const LOOKED_AT: i64 = 72 * HOUR;
/// How long ago what got done lately ended at most (ADR 41).
pub(super) const LATELY: i64 = 24 * HOUR;

/// The first few of a list, and how many it has.
pub(super) struct Few<T> {
    pub shown: Vec<T>,
    pub all: usize,
}

impl<T> Few<T> {
    fn of(mut items: Vec<T>, most: usize) -> Self {
        let all = items.len();
        items.truncate(most);
        Self { shown: items, all }
    }

    fn try_map<U>(self, to: impl FnMut(T) -> Result<U, StoreError>) -> Result<Few<U>, StoreError> {
        Ok(Few {
            all: self.all,
            shown: self.shown.into_iter().map(to).collect::<Result<_, _>>()?,
        })
    }
}

/// What's read of the store, and for whom.
pub(super) struct Wanted {
    pub most: Most,
    pub now_ms: i64,
    /// When today began here.
    pub today_ms: i64,
    /// The run that reads it, which it isn't told of.
    pub reader: String,
    pub lead: Slug,
    /// Each routine by its name, with how it's switched at first.
    pub routines: Vec<(Slug, Switch)>,
    /// The projects linked on this Mac: another's board isn't shown to you.
    pub linked: Vec<String>,
}

/// What goes on now.
pub(super) enum Going {
    /// A bot's run, and the message that asked for it.
    Run(Box<Run>, Option<Box<Message>>),
    Workflow(Box<WorkflowRun>),
}

/// What waits for the person.
pub(super) enum Waits {
    /// An ask, and whether what it says was written after reading untrusted
    /// content.
    Ask(Box<Approval>, bool),
    /// A run that was cut off.
    CutOff(Box<Run>),
    /// A workflow run that's paused.
    Paused(Box<WorkflowRun>),
}

impl Waits {
    fn since_ms(&self) -> i64 {
        match self {
            Self::Ask(ask, _) => ask.created_at_ms,
            Self::CutOff(run) => run.updated_at_ms,
            Self::Paused(run) => run.updated_at_ms,
        }
    }
}

/// A run that ended, with the last thing its bot wrote in it.
pub(super) type Ended = (Run, Option<String>);

/// What changed since the lead's last run ended.
pub(super) struct Since {
    pub ended_ms: i64,
    pub moved: Few<(Moved, Authors)>,
    pub runs: Few<Ended>,
    pub asks: Few<(Approval, bool)>,
}

pub(super) struct Known {
    /// `None` before the lead's second run.
    pub since: Option<Since>,
    /// The runs that failed and weren't tried again.
    pub failed: Few<Run>,
    pub going: Few<Going>,
    pub waits: Few<Waits>,
    /// The cards that aren't done, on every board you see.
    pub open: Vec<(Card, Authors)>,
    pub done: Few<Ended>,
    /// How each routine is switched now.
    pub switches: Vec<(Slug, Switch)>,
    pub paused_ms: Option<i64>,
    /// The tokens the factory's runs used today.
    pub used_today: u64,
}

impl Known {
    pub fn read(conn: &Connection, wanted: &Wanted) -> Result<Self, StoreError> {
        let Wanted { most, now_ms, .. } = wanted;
        let switch = |(name, first): &(Slug, Switch)| {
            let state = routines::state(conn, name.as_str(), *first)?;
            Ok((name.clone(), state.switch))
        };
        let switches = wanted.routines.iter().map(switch);
        let switches = switches.collect::<Result<Vec<_>, StoreError>>()?;
        let mut failed = runs::failed_since(conn, now_ms - LOOKED_AT)?;
        let mut done = runs::ended_since(conn, now_ms - LATELY)?;
        done.retain(|run| !failed.iter().any(|failed| failed.id == run.id));
        // A routine that switched itself off says so of its runs.
        failed.retain(|run| {
            let by = |(name, switch): &(Slug, Switch)| {
                *switch == Switch::Tripped && run.routine.as_deref() == Some(name.as_str())
            };
            !switches.iter().any(by)
        });
        let going = runs::unfinished(conn)?.into_iter();
        let going = going.filter(|r| r.id != wanted.reader && !r.mode.only_answers());
        let (cut_off, at_work) = going.partition(|run| waits_to_be_resumed(run.status));
        Ok(Self {
            since: Since::read(conn, wanted)?,
            failed: Few::of(failed, most.failed),
            going: at_work_now(conn, at_work, most.going)?,
            waits: waiting(conn, cut_off, most.waits)?,
            open: open(conn, wanted)?,
            done: Few::of(done, most.done).try_map(|run| said(conn, run))?,
            switches,
            paused_ms: routines::paused_at(conn)?,
            used_today: routines::all_tokens_since(conn, wanted.today_ms)?,
        })
    }
}

impl Wanted {
    /// Whether `card` is on a board you see.
    fn shows(&self, card: &Card) -> bool {
        let project = card.project.as_ref();
        project.is_none_or(|id| self.linked.contains(id))
    }
}

impl Since {
    fn read(conn: &Connection, wanted: &Wanted) -> Result<Option<Self>, StoreError> {
        let most = wanted.most.changed;
        if most == 0 {
            return Ok(None);
        }
        let Some(ended_ms) = runs::last_end_of(conn, wanted.lead.as_str())? else {
            return Ok(None);
        };
        let mut moved = cards::moved_since(conn, ended_ms)?;
        moved.retain(|moved| wanted.shows(&moved.card));
        let ended = runs::ended_since(conn, ended_ms)?;
        let mut asks = pending(conn)?;
        asks.retain(|ask| ask.created_at_ms > ended_ms);
        let asks = Few::of(asks, most);
        Ok(Some(Self {
            ended_ms,
            moved: Few::of(moved, most).try_map(|moved| {
                let authors = cards::authors(conn, moved.card.number)?;
                Ok((moved, authors))
            })?,
            runs: Few::of(ended, most).try_map(|run| said(conn, run))?,
            asks: Few {
                all: asks.all,
                shown: with_taint(conn, asks.shown)?,
            },
        }))
    }
}

/// The asks you haven't answered, newest first.
fn pending(conn: &Connection) -> Result<Vec<Approval>, StoreError> {
    let mut asks = approvals::with_status(conn, ApprovalStatus::Pending, u32::MAX)?;
    asks.reverse();
    Ok(asks)
}

/// `run`, with what its bot wrote last in it.
fn said(conn: &Connection, run: Run) -> Result<Ended, StoreError> {
    let said = messages::last_said(conn, &run.id)?;
    Ok((run, said))
}

/// What goes on now, newest first: `runs`, and the workflow runs under way.
fn at_work_now(conn: &Connection, runs: Vec<Run>, most: usize) -> Result<Few<Going>, StoreError> {
    let run = |run| Going::Run(Box::new(run), None);
    let mut going: Vec<Going> = runs.into_iter().map(run).collect();
    let workflows = workflow_runs::with_status(conn, WorkflowStatus::Running)?;
    going.extend(
        workflows
            .into_iter()
            .map(|run| Going::Workflow(Box::new(run))),
    );
    going.sort_by_key(|going| {
        Reverse(match going {
            Going::Run(run, _) => run.created_at_ms,
            Going::Workflow(run) => run.started_at_ms,
        })
    });
    Few::of(going, most).try_map(|going| {
        Ok(match going {
            Going::Run(run, _) => {
                let asked = run.trigger_message.as_deref();
                let asked = asked.map(|id| messages::get(conn, id)).transpose()?;
                Going::Run(run, asked.flatten().map(Box::new))
            }
            workflow @ Going::Workflow(_) => workflow,
        })
    })
}

/// What waits for the person, newest first: the asks, the runs that were
/// `cut_off` and the workflow runs that are paused.
fn waiting(conn: &Connection, cut_off: Vec<Run>, most: usize) -> Result<Few<Waits>, StoreError> {
    let asks = with_taint(conn, pending(conn)?)?.into_iter();
    let mut waits: Vec<Waits> = asks
        .map(|(ask, tainted)| Waits::Ask(Box::new(ask), tainted))
        .collect();
    waits.extend(cut_off.into_iter().map(|run| Waits::CutOff(Box::new(run))));
    let paused = workflow_runs::with_status(conn, WorkflowStatus::Paused)?;
    waits.extend(paused.into_iter().map(|run| Waits::Paused(Box::new(run))));
    waits.sort_by_key(|waits| Reverse(waits.since_ms()));
    Ok(Few::of(waits, most))
}

fn open(conn: &Connection, wanted: &Wanted) -> Result<Vec<(Card, Authors)>, StoreError> {
    let open = cards::open(conn)?.into_iter();
    open.filter(|card| wanted.shows(card))
        .map(|card| {
            let authors = cards::authors(conn, card.number)?;
            Ok((card, authors))
        })
        .collect()
}
