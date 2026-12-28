//! Routines (spec §9.1): what happened since forged last looked, and the
//! bots that starts.
//!
//! forged looks every few seconds, and compares what is with what it wrote
//! down last: the events of its log by their number, a folder's branches
//! by their commits, a schedule by the clock. It never sets a timer for
//! the next time: one stops while the Mac sleeps, and the clock doesn't.
//!
//! What it saw and the runs that starts are written in one transaction, so
//! however forged stops, nothing starts twice and nothing is missed. What
//! happens while a routine is off, or all are paused, starts nothing
//! later. Only the Mac the factory names starts anything at all; another
//! forgets what it saw, so that becoming it starts nothing old.

mod backlog;
mod fire;
mod here;
mod movers;
mod pulls;
mod story;
pub mod watching;

use crate::daemon::Daemon;
use crate::git::branches::{self, Branches};
use crate::host::{FactoryHost, Loaded};
use crate::local::Folder;
use crate::runs;
use crate::workflows::Starting;
use crate::workplaces::Workplaces;
use crate::worktrees;
pub(crate) use fire::Started;
use fire::{Cause, Happened};
use forge_core::board::Who;
use forge_core::redact::Redactor;
use forge_core::routine::{CardEvent, Event, PullEvent, Routine, Trigger, What};
use forge_core::run::RunStatus;
use forge_core::{IdGen, Slug};
use forge_store::events::{self, Event as Logged};
use forge_store::run_moves::Looked;
use forge_store::runs::Run;
use forge_store::{Connection, StoreError, Tx, cards, routines, workflow_runs};
pub use here::Here;
use jiff::Timestamp;
use movers::{Listing, Movers};
use std::path::PathBuf;
use std::sync::Arc;

/// The engine's place in the event log.
const CONSUMER: &str = "routines";

/// The most events taken in one look; the next takes the rest.
const EVENTS: u32 = 1000;

/// How often worktrees left behind are swept.
const SWEEP_EVERY_MS: i64 = 24 * 3600 * 1000;

/// Look in every factory, again and again, until forged stops, and once a
/// day sweep the worktrees left behind there.
pub async fn keep_looking(daemon: Arc<Daemon>) {
    let mut ticks = tokio::time::interval(daemon.cfg.here.looks_every);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut swept_at = None;
    let mut github_at = None;
    let github_every = i64::try_from(daemon.cfg.github.looks_every.as_millis()).unwrap_or(i64::MAX);
    loop {
        ticks.tick().await;
        if daemon.is_draining() {
            return;
        }
        // By the clock, like the looks: the Mac may have slept.
        let now = daemon.now_ms();
        let sweeps = swept_at.is_none_or(|at| now - at >= SWEEP_EVERY_MS);
        let github = if github_at.is_none_or(|at| now - at >= github_every) {
            github_at = Some(now);
            Github::Due
        } else {
            Github::NotYet
        };
        for host in daemon.hosts() {
            if let Err(e) = look(&daemon, &host, github).await {
                tracing::error!(factory = %host.id, error = %e, "routines can't look");
            }
            if sweeps && let Err(e) = worktrees::sweep(&daemon, &host).await {
                tracing::error!(factory = %host.id, error = %e, "worktrees can't be swept");
            }
        }
        if sweeps {
            swept_at = Some(now);
        }
    }
}

/// Whether a look looks at GitHub too: it's due about once a minute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Github {
    Due,
    NotYet,
}

/// See what happened in `host`'s factory since the last look, and start the
/// bots whose routines that's for.
pub async fn look(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    github: Github,
) -> Result<(), StoreError> {
    let Ok(loaded) = host.loaded() else {
        // Nothing is seen either, so nothing is missed.
        return Ok(());
    };
    if !watching::run_here(daemon, &loaded.factory) {
        return forget(daemon, host).await;
    }
    // Capacity can change without a new event, including after a restart.
    if loaded
        .factory
        .routines
        .values()
        .any(|routine| matches!(routine.trigger, Trigger::Backlog { .. }))
        && let Err(e) = backlog::pick(daemon, host, &loaded).await
    {
        tracing::error!(factory = %host.id, error = %e, "can't pick from Backlog");
    }
    // Read before anything it compares with.
    let forgotten = host.store.read(routines::times_forgotten).await?;
    let (seen, branched) = see_branches(daemon, host, &loaded).await?;
    let (pulls, pulled) = match github {
        Github::Due => {
            let (pulls, listing) = pulls::see(daemon, host, &loaded).await?;
            (pulls, Some(listing))
        }
        Github::NotYet => (Vec::new(), None),
    };
    // Read after both: a move they show that no written one explains may
    // be one of these runs' (ADR 13).
    let under_way = daemon.moving.now();
    let moved = seen.iter().any(|s| !s.moved.is_empty()) || !pulls.is_empty();
    let listings = [
        (Looked::Branches, Some(branched)),
        (Looked::PullRequests, pulled),
    ];
    let movers = Movers::read(daemon, host, under_way, moved, listings).await?;
    let mut look = Look::new(daemon, host, loaded, seen);
    look.pulls = pulls;
    look.movers = movers;
    look.forgotten = forgotten;
    let look = Arc::new(look);
    let now = look.now.as_millisecond();
    let (read, last) = (Arc::clone(&look), *host.seq.borrow());
    if host.store.read(move |c| read.is_idle(c, last)).await? {
        return Ok(());
    }
    let secrets = crate::redaction::for_factory(daemon, host).await;
    let started = host.write(now, move |tx| look.take(tx, &secrets)).await?;
    for started in started {
        go(daemon, host, started);
    }
    Ok(())
}

/// Set going what a routine started.
fn go(daemon: &Arc<Daemon>, host: &Arc<FactoryHost>, started: Started) {
    match started {
        Started::Run(run) => runs::spawn(Arc::clone(daemon), Arc::clone(host), run),
        Started::Workflow(_) => daemon.workflows.notify_one(),
    }
}

/// Why you can't start a routine by hand.
#[derive(Debug, thiserror::Error)]
pub enum ByHandError {
    #[error("{0}")]
    HeldBack(String),
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Start what `routine`, one of `loaded`'s, starts, because you said
/// so: a bot's run or a workflow run.
pub async fn by_hand(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    loaded: Arc<Loaded>,
    routine: Routine,
) -> Result<Started, ByHandError> {
    let look = Look::new(daemon, host, loaded, Vec::new());
    let secrets = crate::redaction::for_factory(daemon, host).await;
    let started = host
        .write(daemon.now_ms(), move |tx| {
            look.by_hand(tx, &routine, &secrets)
        })
        .await?;
    let started = started.map_err(ByHandError::HeldBack)?;
    go(daemon, host, started.clone());
    Ok(started)
}

/// This Mac doesn't run the factory's routines: forget what was seen
/// when it did.
async fn forget(daemon: &Daemon, host: &FactoryHost) -> Result<(), StoreError> {
    let looked = host.store.read(|c| events::offset(c, CONSUMER)).await?;
    if looked == 0 {
        return Ok(());
    }
    host.write(daemon.now_ms(), |tx| {
        events::set_offset(tx, CONSUMER, 0)?;
        routines::forget_seen(tx)
    })
    .await
}

/// A folder's branches as they are now, and what's new of them.
#[derive(Debug)]
struct Seen {
    folder: Folder,
    /// The projects that work in it, the oldest first.
    projects: Vec<Slug>,
    /// What was written down of the last look, if there was one.
    before: Option<Branches>,
    /// When they were listed.
    now: Branches,
    moved: Vec<branches::Moved>,
}

impl Seen {
    /// Whether they differ from what was written down.
    fn is_news(&self) -> bool {
        self.before.as_ref() != Some(&self.now)
    }
}

/// The branches of each folder a routine watches for commits: one with a
/// project it's for. One that can't be read now is looked at again next
/// time.
async fn see_branches(
    daemon: &Daemon,
    host: &FactoryHost,
    loaded: &Loaded,
) -> Result<(Vec<Seen>, Listing), StoreError> {
    let watched = |projects: &[Slug]| {
        loaded.factory.routines.values().any(|a| {
            matches!(a.trigger, Trigger::Commit { .. })
                && a.project.as_ref().is_none_or(|p| projects.contains(p))
        })
    };
    let places = host.workplaces();
    let mut all = Vec::new();
    let mut listing = Listing::at(daemon.now_ms());
    for (folder, projects) in places.in_use().filter(|(_, all)| watched(all)) {
        let name = folder.name.to_string();
        let before = host
            .store
            .read(move |c| routines::watched_refs(c, &name))
            .await?;
        let env = worktrees::git_env(daemon, &folder.path).await;
        let seen = async {
            let now = branches::branches(&folder.path, &env).await?;
            let moved = match &before {
                Some(before) if *before != now => {
                    branches::moved(&folder.path, &env, before, &now).await?
                }
                // Seen for the first time, or as it was.
                _ => Vec::new(),
            };
            Ok::<_, String>((now, moved))
        };
        match seen.await {
            Ok((now, moved)) => all.push(Seen {
                folder: folder.clone(),
                projects,
                before,
                now,
                moved,
            }),
            Err(e) => {
                tracing::warn!(folder = %folder.name, error = %e, "its branches can't be read");
                listing.unread.push(folder.name.clone());
            }
        }
    }
    Ok((all, listing))
}

/// One look: all it needs from outside the store, read before the
/// transaction it's written in.
#[derive(Debug)]
struct Look {
    host: Arc<FactoryHost>,
    loaded: Arc<Loaded>,
    /// What starting a workflow run needs.
    starting: Starting,
    places: Workplaces,
    worktrees: PathBuf,
    ids: Arc<dyn IdGen>,
    you: Option<Slug>,
    here: Here,
    seen: Vec<Seen>,
    /// The GitHub repositories looked at, if they were this time.
    pulls: Vec<pulls::Pulls>,
    /// The runs that may have moved what was seen (ADR 13).
    movers: Movers,
    /// How many times something seen had been forgotten when it began.
    forgotten: i64,
    now: Timestamp,
}

impl Look {
    fn new(daemon: &Daemon, host: &Arc<FactoryHost>, loaded: Arc<Loaded>, seen: Vec<Seen>) -> Self {
        Self {
            host: Arc::clone(host),
            starting: Starting::with(daemon, host, Arc::clone(&loaded)),
            loaded,
            places: host.workplaces(),
            worktrees: worktrees::folder(daemon, host),
            ids: Arc::clone(&daemon.ids),
            you: daemon.me.handle(),
            here: daemon.cfg.here.clone(),
            seen,
            pulls: Vec::new(),
            movers: Movers::default(),
            forgotten: 0,
            now: Timestamp::from_millisecond(daemon.now_ms()).unwrap_or(Timestamp::UNIX_EPOCH),
        }
    }

    /// Whether nothing happened; `last` is the newest event.
    fn is_idle(&self, conn: &forge_store::Connection, last: i64) -> Result<bool, StoreError> {
        let news = self.seen.iter().any(Seen::is_news)
            || self.pulls.iter().any(pulls::Pulls::is_news)
            || self.movers.settles();
        if events::offset(conn, CONSUMER)? != last || news {
            return Ok(false);
        }
        for routine in self.scheduled() {
            let state = routines::state(conn, routine.name.as_str(), routine.first_switch())?;
            if state.looked_until_ms.is_none() || self.due(routine, state).is_some() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Write down what was seen, and queue the runs it starts.
    fn take(&self, tx: &mut Tx<'_>, secrets: &Redactor) -> Result<Vec<Started>, StoreError> {
        let happened = self.happened(tx)?;
        let mut started = Vec::new();
        for happened in &happened {
            started.extend(self.fire(tx, happened, secrets)?);
        }
        Ok(started)
    }

    /// What happened since the last look, for each routine it's for.
    ///
    /// Nothing, and nothing is written down, if something seen was forgotten
    /// since this look began: that would bring it back. The next look sees
    /// the rest again, and what was forgotten for the first time.
    fn happened(&self, tx: &mut Tx<'_>) -> Result<Vec<Happened<'_>>, StoreError> {
        if routines::times_forgotten(tx.conn())? != self.forgotten {
            return Ok(Vec::new());
        }
        let mut causes = self.logged(tx)?;
        for seen in self.seen.iter().filter(|s| s.is_news()) {
            let folder = &seen.folder.name;
            // You unlinked it since they were listed, or said it's elsewhere,
            // and it's about to be forgotten: the next look is the first there.
            if !self.host.local.folders().contains(&seen.folder) {
                continue;
            }
            for moved in &seen.moved {
                let by = self.movers.of_commit(tx, folder, moved)?;
                causes.push(commit(seen, moved, by));
            }
            routines::refs_looked_at(tx, folder.as_str(), &seen.now)?;
        }
        for pulls in &self.pulls {
            let folder = pulls.folder();
            for (mut event, cause) in pulls.take(tx)? {
                // A new head is the push's; a review, merge or close isn't.
                let by = match &event.what {
                    What::PullRequest {
                        head,
                        on: PullEvent::Opened | PullEvent::Updated,
                        ..
                    } => self.movers.of_pull(tx, folder, head)?,
                    _ => None,
                };
                event.by = bot(by.as_ref());
                causes.push((event, cause.by(by)));
            }
        }
        self.movers.settle(tx)?;
        let all = &self.loaded.factory.routines;
        let mut happened = Vec::new();
        for (mut event, cause) in causes {
            event.workflow_of = workflow_of(tx.conn(), cause.by_run())?;
            let matched: Vec<(&Routine, String, &Slug)> = all
                .values()
                .filter_map(|a| Some((a, a.key(&event)?, a.starts_in(&event)?)))
                .collect();
            if matched.is_empty() {
                continue;
            }
            // A card's story is read only for a routine it starts.
            let cause = match cause.card_number() {
                Some(number) => cause.with_story(story::of(tx.conn(), number)?),
                None => cause,
            };
            for (routine, key, project) in matched {
                happened.push(Happened {
                    routine,
                    key,
                    project: Some(project.clone()),
                    cause: cause.clone(),
                });
            }
        }
        for routine in self.scheduled() {
            let (name, first) = (routine.name.as_str(), routine.first_switch());
            let state = routines::state(tx.conn(), name, first)?;
            let due = self.due(routine, state);
            if let Some(at) = &due {
                happened.push(Happened {
                    routine,
                    key: format!("schedule:{}", at.timestamp()),
                    project: routine.project.clone(),
                    cause: Cause::due(at),
                });
            }
            if due.is_some() || state.looked_until_ms.is_none() {
                routines::looked(tx, name, self.now.as_millisecond(), first)?;
            }
        }
        Ok(happened)
    }

    /// What the event log says of cards and of runs that ended. The first
    /// look takes none of what's there.
    fn logged(&self, tx: &mut Tx<'_>) -> Result<Vec<(Event, Cause)>, StoreError> {
        let from = events::offset(tx.conn(), CONSUMER)?;
        if from == 0 {
            let last = events::last_seq(tx.conn())?;
            events::set_offset(tx, CONSUMER, last)?;
            return Ok(Vec::new());
        }
        let logged = events::after(tx.conn(), from, EVENTS)?;
        let mut causes = Vec::new();
        for event in &logged {
            if let Some(cause) = of_card(tx, event, &self.places)? {
                causes.push(cause);
            } else if let Some(run) = ended(tx, event)? {
                self.trip(tx, &run)?;
                causes.extend(finished(tx, run)?);
            }
        }
        if let Some(last) = logged.last() {
            events::set_offset(tx, CONSUMER, last.seq)?;
        }
        Ok(causes)
    }

    fn scheduled(&self) -> impl Iterator<Item = &Routine> {
        let all = self.loaded.factory.routines.values();
        all.filter(|a| matches!(a.trigger, Trigger::Schedule(_)))
    }

    /// The newest time `routine` was due since it was last looked at.
    fn due(&self, routine: &Routine, state: routines::State) -> Option<jiff::Zoned> {
        let Trigger::Schedule(schedule) = &routine.trigger else {
            return None;
        };
        let after = Timestamp::from_millisecond(state.looked_until_ms?).ok()?;
        schedule.due(after, self.now, &self.here.zone)
    }
}

/// A new commit on a branch `seen`; `by` is the run that moved it there, if
/// one did.
fn commit(seen: &Seen, moved: &branches::Moved, by: Option<Run>) -> (Event, Cause) {
    let folder = &seen.folder.name;
    let event = Event {
        projects: seen.projects.clone(),
        by: bot(by.as_ref()),
        workflow_of: None,
        what: What::Commit {
            folder: folder.clone(),
            branch: moved.branch.clone(),
            sha: moved.sha.clone(),
        },
    };
    (event, Cause::commit(folder, moved, by))
}

/// The routine that started the workflow run `by` is a step of, or
/// whose step led to it, if one did.
pub fn workflow_of(conn: &Connection, by: Option<&Run>) -> Result<Option<Slug>, StoreError> {
    let Some(id) = by.and_then(|run| run.workflow_run.as_deref()) else {
        return Ok(None);
    };
    let run = workflow_runs::get(conn, id)?;
    Ok(run
        .and_then(|run| run.routine)
        .and_then(|name| Slug::new(&name).ok()))
}

/// The bot of the run that caused an event, if one did.
fn bot(by: Option<&Run>) -> Option<Who> {
    by.and_then(|run| Slug::new(&run.bot).ok()).map(Who::Bot)
}

/// What a logged event did to a card, if a routine can ask for it.
fn of_card(
    tx: &Tx<'_>,
    event: &Logged,
    places: &Workplaces,
) -> Result<Option<(Event, Cause)>, StoreError> {
    let on = match event.kind.as_str() {
        "card.created" => CardEvent::Created,
        "card.moved" => CardEvent::Moved,
        "card.changed" if names(&event.data["changed"], "assignee") => CardEvent::Assigned,
        _ => return Ok(None),
    };
    let Some(number) = event.data["number"].as_i64() else {
        return Ok(None);
    };
    let Some(card) = cards::get(tx.conn(), number)? else {
        return Ok(None);
    };
    let project = Slug::new(&card.project)
        .map_err(|e| StoreError::Corrupt(format!("card #{number}: {e}")))?;
    // Where it came to then; it may have moved on since.
    let place = cards::spot_in(&event.data, "to")
        .or_else(|| cards::spot_in(&event.data, "column"))
        .unwrap_or_else(|| card.spot());
    let shown = places.columns(&card.project).shown(&place);
    let happened = Event {
        projects: vec![project],
        by: event.data["by"].as_str().and_then(Who::parse),
        workflow_of: None,
        what: What::Card {
            number,
            change: event.seq,
            on,
            from: cards::spot_in(&event.data, "from").map(|from| from.acts_as()),
            id: shown.id.clone(),
            acts_as: place.acts_as(),
        },
    };
    let authors = cards::authors(tx.conn(), number)?;
    let made_by = match event.data["run"].as_str() {
        Some(run) => forge_store::runs::get(tx.conn(), run)?,
        None => None,
    };
    let cause = Cause::card(&card, &authors, on, made_by);
    Ok(Some((happened, cause)))
}

fn names(list: &serde_json::Value, name: &str) -> bool {
    list.as_array()
        .is_some_and(|all| all.iter().any(|one| one == name))
}

/// The run a logged event ended.
fn ended(tx: &Tx<'_>, event: &Logged) -> Result<Option<Run>, StoreError> {
    let ended = event
        .kind
        .strip_prefix("run.")
        .and_then(RunStatus::parse)
        .is_some_and(RunStatus::is_terminal);
    match event.data["run"].as_i64() {
        Some(number) if ended => forge_store::runs::by_number(tx.conn(), number),
        _ => Ok(None),
    }
}

/// A run that ended, with what it said last; not one that only answered: a
/// question's asker goes on from it, and a roll call did no work.
fn finished(tx: &Tx<'_>, run: Run) -> Result<Option<(Event, Cause)>, StoreError> {
    let (Ok(bot), Ok(project)) = (Slug::new(&run.bot), Slug::new(&run.project)) else {
        return Ok(None);
    };
    if run.mode.only_answers() {
        return Ok(None);
    }
    let event = Event {
        projects: vec![project],
        by: Some(Who::Bot(bot.clone())),
        workflow_of: None,
        what: What::RunFinished {
            number: run.number,
            bot,
            ended: run.status,
        },
    };
    let said = runs::last_words(tx.conn(), &run.id)?;
    Ok(Some((event, Cause::finished(run, said.as_deref()))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FACTORY, forged};

    const ON_COMMIT: &str = r#"[routine]
name = "review"

[trigger]
on = "commit"

[action]
bot = "developer"
instruction = "Review it."
"#;

    fn refs(sha: &str) -> Branches {
        Branches::from([("main".into(), sha.into())])
    }

    /// A look at the folder `app` in `/a`, where `main` had `before` and has
    /// a new commit now: how many routines that's for.
    async fn look_at_a(daemon: &Daemon, host: &Arc<FactoryHost>, before: Option<&str>) -> usize {
        taken(host, begun_at_a(daemon, host, before).await).await
    }

    /// That look, begun now and not yet written down.
    async fn begun_at_a(daemon: &Daemon, host: &Arc<FactoryHost>, before: Option<&str>) -> Look {
        let seen = Seen {
            folder: Folder {
                name: Slug::new("app").unwrap(),
                path: "/a".into(),
            },
            projects: vec![Slug::new("shop").unwrap()],
            before: before.map(refs),
            now: refs("new"),
            moved: vec![branches::Moved {
                branch: "main".into(),
                sha: "new".into(),
            }],
        };
        let mut look = Look::new(daemon, host, host.loaded().unwrap(), vec![seen]);
        look.forgotten = host.store.read(routines::times_forgotten).await.unwrap();
        look
    }

    /// How many routines what `look` saw is for, once it's written down.
    async fn taken(host: &FactoryHost, look: Look) -> usize {
        let happened = host.write(2, move |tx| Ok(look.happened(tx)?.len()));
        happened.await.unwrap()
    }

    async fn known(host: &FactoryHost) -> Option<Branches> {
        let read = |c: &forge_store::Connection| routines::watched_refs(c, "app");
        host.store.read(read).await.unwrap()
    }

    /// Linked again while a look was under way: what that look saw there
    /// starts nothing, and isn't what the next one compares with.
    #[tokio::test]
    async fn a_look_from_before_a_folder_was_linked_again_is_dropped() {
        let (home, daemon) = forged().await;
        let factory = home.path().join(FACTORY);
        forge_testkit::write_factory(&factory);
        forge_testkit::write(&factory, "routines/review.toml", ON_COMMIT);
        let host = daemon.register(FACTORY, &factory).await.unwrap();
        let link = |to: &str| {
            let app = Slug::new("app").unwrap();
            host.local.link(app, to.into()).unwrap();
        };
        link("/a");
        let old = refs("old");
        let written = host.write(1, move |tx| routines::refs_looked_at(tx, "app", &old));
        written.await.unwrap();
        assert_eq!(look_at_a(&daemon, &host, Some("old")).await, 1);
        assert_eq!(known(&host).await, Some(refs("new")));

        // To the same folder, during a later look and during the first,
        // before which nothing was known, as now.
        for before in [Some("old"), None] {
            let look = begun_at_a(&daemon, &host, before).await;
            let forget = host.write(3, |tx| routines::forget_refs(tx, "app"));
            forget.await.unwrap();
            assert_eq!(taken(&host, look).await, 0, "{before:?}");
            assert_eq!(known(&host).await, None, "{before:?}");
        }
        // To another one, during the first look: nothing was known before
        // it, as now.
        link("/b");
        assert_eq!(look_at_a(&daemon, &host, None).await, 0);
        assert_eq!(known(&host).await, None);
        // To none.
        host.local.unlink(&Slug::new("app").unwrap()).unwrap();
        assert_eq!(look_at_a(&daemon, &host, None).await, 0);
        assert_eq!(known(&host).await, None);
    }
}
