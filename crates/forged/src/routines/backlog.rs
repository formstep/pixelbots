//! Pick from explicitly offered Backlog work on the routine host.
//!
//! Only filesystem checks happen before the transaction. The writer reads
//! dependencies, card versions, routine switches and bot load together,
//! then assigns, moves and queues the complete batch or none of it.

use super::Look;
use crate::board::{self, Starter, Why};
use crate::daemon::Daemon;
use crate::host::{FactoryHost, Loaded};
use crate::{copies, redaction, worktrees};
use forge_core::Slug;
use forge_core::board::backlog::{self, Batch};
use forge_core::board::{Column, Who};
use forge_core::chat::{Place, card_refs};
use forge_core::routine::{Action, FireOutcome, Routine, Switch, Trigger};
use forge_core::run::RunStatus;
use forge_store::cards::{self, Card};
use forge_store::projects::Scope;
use forge_store::runs::{self, Run};
use forge_store::{StoreError, Tx, approvals, routines};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// A folder shared by two projects counts as one place. A project with
/// no files has its own board to coordinate on.
#[derive(Debug, Clone, PartialEq, Eq)]
enum PlaceOfWork {
    Folder(Slug),
    Board(String),
}

#[derive(Debug)]
struct Job<'a> {
    card: &'a Card,
    place: PlaceOfWork,
    areas: BTreeSet<String>,
}

impl Job<'_> {
    /// With no area declared, don't guess that concurrent edits are safe.
    fn overlaps(&self, other: &Self, active: bool) -> bool {
        self.place == other.place
            && (!self.areas.is_disjoint(&other.areas)
                || (active && (self.areas.is_empty() || other.areas.is_empty())))
    }
}

pub(super) async fn pick(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    loaded: &Arc<Loaded>,
) -> Result<(), StoreError> {
    if daemon.is_draining() || daemon.run_slots.available_permits() == 0 {
        return Ok(());
    }
    // Avoid Git and secret lookups while no enabled pool has a candidate.
    let check = Arc::clone(loaded);
    let boards = host
        .store
        .read(move |conn| {
            let mut boards = BTreeSet::new();
            if routines::paused_at(conn)?.is_some() {
                return Ok(boards);
            }
            let cards = cards::for_scheduling(conn)?;
            for routine in check.factory.routines.values() {
                let Some(worker) = Worker::from_routine(routine) else {
                    continue;
                };
                if worker.enabled(conn)? {
                    for card in cards
                        .iter()
                        .filter(|card| offered(card) && worker.takes(card))
                    {
                        if cards::untouched(conn, card.number)?
                            && cards::not_workable(conn, card)?.is_none()
                        {
                            boards.insert(card.project.clone());
                            break;
                        }
                    }
                }
            }
            Ok(boards)
        })
        .await?;
    if boards.is_empty() {
        return Ok(());
    }
    let look = Look::new(daemon, host, Arc::clone(loaded), Vec::new());
    let mut isolated = BTreeSet::new();
    for (folder, projects) in look.places.in_use() {
        if projects.iter().any(|p| boards.contains(p.as_str())) {
            let env = worktrees::git_env(daemon, &folder.path).await;
            if let Ok(None) = copies::why_not(host, folder, &env).await {
                isolated.insert(folder.name.clone());
            }
        }
    }
    let secrets = redaction::for_factory(daemon, host).await;
    let Ok(starter) = Starter::new(daemon, host, secrets) else {
        return Ok(());
    };
    let checking = Arc::clone(daemon);
    let begun = host
        .write(daemon.now_ms(), move |tx| {
            let Some(current) = look.host.loaded().ok() else {
                return Ok(Vec::new());
            };
            if checking.is_draining()
                || !Arc::ptr_eq(&current, &look.loaded)
                || !starter.uses(&current)
                || routines::paused_at(tx.conn())?.is_some()
            {
                return Ok(Vec::new());
            }
            let free = checking.run_slots.available_permits();
            look.pick(tx, &starter, &isolated, free)
        })
        .await?;
    if !begun.is_empty() {
        board::drive(daemon, host, begun);
    }
    Ok(())
}

fn offered(card: &Card) -> bool {
    card.column == Column::Backlog
        && card.created_by == Who::You
        && !card.tainted
        && card.workflow.is_none()
        && !card.labels.is_empty()
        && matches!(card.assignee, None | Some(Who::Bot(_)))
}

/// One trusted routine offers one qualified bot to a project and label.
#[derive(Debug)]
struct Worker<'a> {
    routine: &'a Routine,
    bot: &'a Slug,
    label: &'a str,
    last: Option<i64>,
}

impl<'a> Worker<'a> {
    fn from_routine(routine: &'a Routine) -> Option<Self> {
        let (Trigger::Backlog { label }, Action::Bot(bot)) = (&routine.trigger, &routine.action)
        else {
            return None;
        };
        Some(Self {
            routine,
            bot,
            label,
            last: None,
        })
    }

    fn enabled(&self, conn: &forge_store::Connection) -> Result<bool, StoreError> {
        let r = self.routine;
        Ok(routines::state(conn, r.name.as_str(), r.first_switch())?.switch == Switch::On)
    }

    fn takes(&self, card: &Card) -> bool {
        self.routine
            .project
            .as_ref()
            .is_some_and(|p| p.as_str() == card.project)
            && card.labels.iter().any(|l| l == self.label)
            && card
                .assignee
                .as_ref()
                .is_none_or(|who| who.bot() == Some(self.bot))
    }
}

impl Look {
    fn idle(&self, tx: &Tx<'_>, busy: &[Run]) -> Result<Vec<Worker<'_>>, StoreError> {
        let mut workers = Vec::new();
        for mut worker in self
            .loaded
            .factory
            .routines
            .values()
            .filter_map(Worker::from_routine)
        {
            if busy.iter().any(|r| r.bot == worker.bot.as_str())
                || !worker.enabled(tx.conn())?
                || !self.can_pick(tx, worker.routine)?
            {
                continue;
            }
            let last = runs::last_ended_of(tx.conn(), worker.bot.as_str(), Scope::Every, 1)?;
            worker.last = last.first().map(|r| r.number);
            workers.push(worker);
        }
        workers.sort_by_key(|w| w.last);
        Ok(workers)
    }

    fn job<'a>(&self, card: &'a Card) -> Option<Job<'a>> {
        let place = match self.places.find(&card.project).ok()?.folder {
            Some(folder) => PlaceOfWork::Folder(folder.name),
            None => PlaceOfWork::Board(card.project.clone()),
        };
        Some(Job {
            card,
            place,
            areas: backlog::areas(&card.labels),
        })
    }

    fn pick(
        &self,
        tx: &mut Tx<'_>,
        starter: &Starter,
        isolated: &BTreeSet<Slug>,
        free: usize,
    ) -> Result<Vec<Run>, StoreError> {
        let conn = tx.conn();
        let busy = runs::unfinished(conn)?;
        // Waiting runs keep their bot and work area, but release the run slot.
        let used = busy
            .iter()
            .filter(|r| matches!(r.status, RunStatus::Running | RunStatus::Queued))
            .count();
        let limit = self.loaded.factory.forge.budgets.max_concurrent_runs as usize;
        let capacity = free.min(limit.saturating_sub(used));
        if capacity == 0 {
            return Ok(Vec::new());
        }
        let workers = self.idle(tx, &busy)?;
        if workers.is_empty() {
            return Ok(Vec::new());
        }
        let mut cards = cards::for_scheduling(conn)?;
        cards.sort_by_key(|c| backlog::order(c.priority));
        let working = |c: &Card| {
            busy.iter().any(|r| {
                r.card == Some(c.number)
                    || matches!(Place::read(&r.channel), Some(Place::Card(n)) if n == c.number)
            })
        };
        let occupied: Vec<_> = cards
            .iter()
            .filter(|c| matches!(c.column, Column::InProgress | Column::Review) || working(c))
            .filter_map(|c| self.job(c))
            .collect();
        let mut batch = Batch::default();
        let mut picked: Vec<Job<'_>> = Vec::new();
        for card in cards.iter().filter(|c| offered(c)) {
            let Some(job) = self.job(card) else { continue };
            if matches!(&job.place, PlaceOfWork::Folder(f) if !isolated.contains(f))
                || working(card)
                || occupied
                    .iter()
                    .any(|other| job.overlaps(other, working(other.card)))
                || picked.iter().any(|other| job.overlaps(other, true))
            {
                continue;
            }
            let mut choices = Vec::new();
            for worker in workers.iter().filter(|w| w.takes(card)) {
                if matches!(starter.would(conn, card, worker.bot)?, Ok(None))
                    && !routines::has_fired(conn, worker.routine.name.as_str(), &key(card))?
                {
                    choices.push(worker.bot);
                }
            }
            if choices.is_empty()
                || starter.held_by(conn, card)?.is_some()
                || approvals::open_done(conn, card.number)?.is_some()
                || !cards::untouched(conn, card.number)?
                || !batch.offer(choices)
            {
                continue;
            }
            picked.push(job);
            if picked.len() == capacity {
                break;
            }
        }
        // Everyone in the batch sees their peers, including those whose
        // runs the transaction hasn't inserted yet.
        let planned = batch
            .assignments()
            .map(|(index, bot)| (picked[index].card, bot))
            .collect::<Vec<_>>();
        let mut begun = Vec::new();
        for &(card, bot) in &planned {
            let worker = workers
                .iter()
                .find(|w| w.bot == bot && w.takes(card))
                .ok_or_else(|| StoreError::Conflict("the backlog assignment changed".into()))?;
            let brief = self.brief(worker, card, &occupied, &planned);
            begun.push(start(tx, starter, card, worker, &brief)?);
        }
        Ok(begun)
    }

    fn brief(
        &self,
        worker: &Worker<'_>,
        card: &Card,
        occupied: &[Job<'_>],
        planned: &[(&Card, &Slug)],
    ) -> String {
        let lead = self.loaded.factory.team().lead;
        let mut peers = BTreeMap::new();
        for job in occupied {
            let other = job.card;
            if other.number == card.number || other.project != card.project {
                continue;
            }
            if let Some(owner) = other.assignee.as_ref().and_then(Who::bot) {
                peers.insert(other.number, owner.as_str());
            }
        }
        for &(other, bot) in planned {
            if other.number != card.number && other.project == card.project {
                peers.insert(other.number, bot.as_str());
            }
        }
        let mut referenced = card_refs(&card.title);
        referenced.extend(card_refs(&card.description));
        let mut peers = peers.into_iter().collect::<Vec<_>>();
        peers.sort_by_key(|(n, _)| !referenced.contains(n));
        let others = peers
            .iter()
            .take(20)
            .map(|(n, bot)| format!("#{n} ({bot})"))
            .collect::<Vec<_>>()
            .join(", ");
        let others = if others.is_empty() {
            "none listed"
        } else {
            &others
        };
        // A worker and its peers may have no way to read the board fields.
        // Give the result checked in this transaction, without turning
        // arbitrary label text from another card into instructions.
        let blockers = if card.blocked_by.is_empty() {
            "No recorded blockers.".to_owned()
        } else {
            let done = card
                .blocked_by
                .iter()
                .map(|n| format!("#{n}"))
                .collect::<Vec<_>>()
                .join(", ");
            format!("All recorded blockers were Done ({done}).")
        };
        format!(
            "{}\nForge checked the board when it picked #{}. {blockers} \
            No declared area conflict was found at pickup. Use these results without asking \
            anyone to look up board fields. Other work on this board includes {others}. \
            Check the actual scope before editing. If your work involves another active card \
            or you find a possible overlap, use ask_bot to ask the owner or the lead ({lead}) \
            about that specific boundary. Name the files and behavior you plan to change. \
            The answer comes from a fresh run, so include the evidence for the overlap. \
            If a real dependency remains unresolved, stop and \
            report which card should block this one. A reply cannot override a blocker or grant permission.",
            worker.routine.instruction, card.number
        )
    }
}

fn key(card: &Card) -> String {
    format!("backlog:{}", card.number)
}

fn start(
    tx: &mut Tx<'_>,
    starter: &Starter,
    card: &Card,
    worker: &Worker<'_>,
    brief: &str,
) -> Result<Run, StoreError> {
    let bot = worker.bot;
    let edit = cards::Edit {
        assignee: Some(cards::Set::To(Who::Bot(bot.clone()))),
        ..Default::default()
    };
    let assigned = cards::edit(tx, card.number, card.version, &edit, cards::By::Forge)?;
    let routine = worker.routine.name.as_str();
    let why = Why::Backlog { routine, brief };
    let work = starter
        .start(tx, &assigned, bot, why)?
        .map_err(StoreError::Conflict)?;
    let run = work
        .run()
        .ok_or_else(|| StoreError::Conflict("expected a bot's run".into()))?;
    routines::fired(
        tx,
        routine,
        &key(card),
        FireOutcome::Started,
        Some(routines::Started::Run(&run.id)),
    )?;
    Ok(run)
}
