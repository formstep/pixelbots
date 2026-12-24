//! Automations (spec §9.1): what happened since forged last looked, and the
//! bots that starts.
//!
//! forged looks every few seconds, and compares what is with what it wrote
//! down last: the events of its log by their number, a project's branches
//! by their commits, a schedule by the clock. It never sets a timer for
//! the next time: one stops while the Mac sleeps, and the clock doesn't.
//!
//! What it saw and the runs that starts are written in one transaction, so
//! however forged stops, nothing starts twice and nothing is missed. What
//! happens while an automation is off, or all are paused, starts nothing
//! later. Only the Mac the factory names starts anything at all; another
//! forgets what it saw, so that becoming it starts nothing old.

mod fire;
mod here;
mod movers;
mod pulls;
mod story;

use crate::daemon::Daemon;
use crate::git::branches::{self, Branches};
use crate::host::{FactoryHost, Loaded};
use crate::local::Project;
use crate::runs;
use crate::workflows::Starting;
use crate::worktrees;
pub(crate) use fire::Started;
use fire::{Cause, Happened};
use forge_core::automation::{Automation, CardEvent, Event, PullEvent, Trigger, What};
use forge_core::board::Who;
use forge_core::config::Factory;
use forge_core::redact::Redactor;
use forge_core::run::{RunMode, RunStatus};
use forge_core::{IdGen, Slug};
use forge_store::events::{self, Event as Logged};
use forge_store::run_moves::Looked;
use forge_store::runs::Run;
use forge_store::{StoreError, Tx, automations, cards, workflow_runs};
pub use here::Here;
use jiff::Timestamp;
use movers::{Listing, Movers};
use std::path::PathBuf;
use std::sync::Arc;

/// The engine's place in the event log.
const CONSUMER: &str = "automations";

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
                tracing::error!(factory = %host.id, error = %e, "automations can't look");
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
/// bots whose automations that's for.
pub async fn look(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    github: Github,
) -> Result<(), StoreError> {
    let Ok(loaded) = host.loaded() else {
        // Nothing is seen either, so nothing is missed.
        return Ok(());
    };
    let named = loaded.factory.forge.automations.host.as_deref();
    if !daemon.cfg.here.is(named) {
        return forget(daemon, host).await;
    }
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

/// Set going what an automation started.
fn go(daemon: &Arc<Daemon>, host: &Arc<FactoryHost>, started: Started) {
    match started {
        Started::Run(run) => runs::spawn(Arc::clone(daemon), Arc::clone(host), run),
        Started::Workflow(_) => daemon.workflows.notify_one(),
    }
}

/// Why you can't start an automation by hand.
#[derive(Debug, thiserror::Error)]
pub enum ByHandError {
    #[error("{0}")]
    HeldBack(String),
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Start what `automation`, one of `loaded`'s, starts, because you said
/// so: a bot's run or a workflow run.
pub async fn by_hand(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    loaded: Arc<Loaded>,
    automation: Automation,
) -> Result<Started, ByHandError> {
    let look = Look::new(daemon, host, loaded, Vec::new());
    let secrets = crate::redaction::for_factory(daemon, host).await;
    let started = host
        .write(daemon.now_ms(), move |tx| {
            look.by_hand(tx, &automation, &secrets)
        })
        .await?;
    let started = started.map_err(ByHandError::HeldBack)?;
    go(daemon, host, started.clone());
    Ok(started)
}

/// This Mac doesn't run the factory's automations: forget what was seen
/// when it did.
async fn forget(daemon: &Daemon, host: &FactoryHost) -> Result<(), StoreError> {
    let looked = host.store.read(|c| events::offset(c, CONSUMER)).await?;
    if looked == 0 {
        return Ok(());
    }
    host.write(daemon.now_ms(), |tx| {
        events::set_offset(tx, CONSUMER, 0)?;
        automations::forget_seen(tx)
    })
    .await
}

/// A project's branches as they are now, and what's new of them.
#[derive(Debug)]
struct Seen {
    project: Project,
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

/// The branches of each linked project an automation watches for commits.
/// One that can't be read now is looked at again next time.
async fn see_branches(
    daemon: &Daemon,
    host: &FactoryHost,
    loaded: &Loaded,
) -> Result<(Vec<Seen>, Listing), StoreError> {
    let watched = |project: &Project| {
        loaded.factory.automations.values().any(|a| {
            matches!(a.trigger, Trigger::Commit { .. })
                && a.project.as_ref().is_none_or(|p| *p == project.id)
        })
    };
    let mut all = Vec::new();
    let mut listing = Listing::at(daemon.now_ms());
    for project in host.local.projects().into_iter().filter(watched) {
        let id = project.id.to_string();
        let before = host
            .store
            .read(move |c| automations::watched_refs(c, &id))
            .await?;
        let env = worktrees::git_env(daemon, &project.path).await;
        let seen = async {
            let now = branches::branches(&project.path, &env).await?;
            let moved = match &before {
                Some(before) if *before != now => {
                    branches::moved(&project.path, &env, before, &now).await?
                }
                // Seen for the first time, or as it was.
                _ => Vec::new(),
            };
            Ok::<_, String>((now, moved))
        };
        match seen.await {
            Ok((now, moved)) => all.push(Seen {
                project,
                before,
                now,
                moved,
            }),
            Err(e) => {
                tracing::warn!(project = %project.id, error = %e, "its branches can't be read");
                listing.unread.push(project.id);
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
    /// The project a schedule's run works in when its file names none.
    default: Option<Project>,
    projects: Vec<Project>,
    worktrees: PathBuf,
    ids: Arc<dyn IdGen>,
    you: Option<Slug>,
    here: Here,
    seen: Vec<Seen>,
    /// The GitHub repositories looked at, if they were this time.
    pulls: Vec<pulls::Pulls>,
    /// The runs that may have moved what was seen (ADR 13).
    movers: Movers,
    now: Timestamp,
}

impl Look {
    fn new(daemon: &Daemon, host: &Arc<FactoryHost>, loaded: Arc<Loaded>, seen: Vec<Seen>) -> Self {
        Self {
            host: Arc::clone(host),
            starting: Starting::with(daemon, host, Arc::clone(&loaded)),
            loaded,
            default: host.local.default_project(),
            projects: host.local.projects(),
            worktrees: worktrees::folder(daemon, host),
            ids: Arc::clone(&daemon.ids),
            you: daemon.me.handle(),
            here: daemon.cfg.here.clone(),
            seen,
            pulls: Vec::new(),
            movers: Movers::default(),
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
        for automation in self.scheduled() {
            let state =
                automations::state(conn, automation.name.as_str(), automation.first_switch())?;
            if state.looked_until_ms.is_none() || self.due(automation, state).is_some() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Write down what was seen, and queue the runs it starts.
    fn take(&self, tx: &mut Tx<'_>, secrets: &Redactor) -> Result<Vec<Started>, StoreError> {
        let happened = self.happened(tx)?;
        let mut started = Vec::new();
        for (automation, key, cause) in happened {
            started.extend(self.fire(tx, automation, &key, &cause, secrets)?);
        }
        Ok(started)
    }

    /// What happened since the last look, for each automation it's for.
    fn happened(&self, tx: &mut Tx<'_>) -> Result<Vec<Happened<'_>>, StoreError> {
        let mut causes = self.logged(tx)?;
        for seen in self.seen.iter().filter(|s| s.is_news()) {
            let project = &seen.project.id;
            // You unlinked it since they were listed, or linked it again, to
            // another folder maybe: the next look is the first there.
            if !self.host.local.projects().contains(&seen.project)
                || automations::watched_refs(tx.conn(), project.as_str())? != seen.before
            {
                continue;
            }
            for moved in &seen.moved {
                let by = self.movers.of_commit(tx, project, moved)?;
                causes.push(commit(project, moved, by));
            }
            automations::refs_looked_at(tx, project.as_str(), &seen.now)?;
        }
        for pulls in &self.pulls {
            let project = pulls.project();
            for (mut event, cause) in pulls.take(tx)? {
                // A new head is the push's; a review, merge or close isn't.
                let by = match &event.what {
                    What::PullRequest {
                        head,
                        on: PullEvent::Opened | PullEvent::Updated,
                        ..
                    } => self.movers.of_pull(tx, project, head)?,
                    _ => None,
                };
                event.by = bot(by.as_ref());
                causes.push((event, cause.by(by)));
            }
        }
        self.movers.settle(tx)?;
        let all = &self.loaded.factory.automations;
        let mut happened = Vec::new();
        for (mut event, cause) in causes {
            event.workflow_of = workflow_of(tx, cause.by_run())?;
            let matched: Vec<(&Automation, String)> = all
                .values()
                .filter_map(|a| Some((a, a.key(&event)?)))
                .collect();
            if matched.is_empty() {
                continue;
            }
            // A card's story is read only for an automation it starts.
            let cause = match cause.card_number() {
                Some(number) => cause.with_story(story::of(tx.conn(), number)?),
                None => cause,
            };
            for (automation, key) in matched {
                happened.push((automation, key, cause.clone()));
            }
        }
        for automation in self.scheduled() {
            let (name, first) = (automation.name.as_str(), automation.first_switch());
            let state = automations::state(tx.conn(), name, first)?;
            let due = self.due(automation, state);
            if let Some(at) = &due {
                let key = format!("schedule:{}", at.timestamp());
                happened.push((automation, key, Cause::due(self.project(automation), at)));
            }
            if due.is_some() || state.looked_until_ms.is_none() {
                automations::looked(tx, name, self.now.as_millisecond(), first)?;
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
            if let Some(cause) = of_card(tx, event, &self.loaded.factory)? {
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

    fn scheduled(&self) -> impl Iterator<Item = &Automation> {
        let all = self.loaded.factory.automations.values();
        all.filter(|a| matches!(a.trigger, Trigger::Schedule(_)))
    }

    /// The newest time `automation` was due since it was last looked at.
    fn due(&self, automation: &Automation, state: automations::State) -> Option<jiff::Zoned> {
        let Trigger::Schedule(schedule) = &automation.trigger else {
            return None;
        };
        let after = Timestamp::from_millisecond(state.looked_until_ms?).ok()?;
        schedule.due(after, self.now, &self.here.zone)
    }

    /// The project a schedule's run works in: the one its file names, else
    /// your default one.
    fn project(&self, automation: &Automation) -> Option<Slug> {
        let default = || self.default.as_ref().map(|p| p.id.clone());
        automation.project.clone().or_else(default)
    }
}

/// A branch's new commit; `by` is the run that moved it there, if one did.
fn commit(project: &Slug, moved: &branches::Moved, by: Option<Run>) -> (Event, Cause) {
    let event = Event {
        project: Some(project.clone()),
        by: bot(by.as_ref()),
        workflow_of: None,
        what: What::Commit {
            branch: moved.branch.clone(),
            sha: moved.sha.clone(),
        },
    };
    (event, Cause::commit(project, moved, by))
}

/// The automation that started the workflow run `by` is a step of, or
/// whose step led to it, if one did.
fn workflow_of(tx: &Tx<'_>, by: Option<&Run>) -> Result<Option<Slug>, StoreError> {
    let Some(id) = by.and_then(|run| run.workflow_run.as_deref()) else {
        return Ok(None);
    };
    let run = workflow_runs::get(tx.conn(), id)?;
    Ok(run
        .and_then(|run| run.automation)
        .and_then(|name| Slug::new(&name).ok()))
}

/// The bot of the run that caused an event, if one did.
fn bot(by: Option<&Run>) -> Option<Who> {
    by.and_then(|run| Slug::new(&run.bot).ok()).map(Who::Bot)
}

/// What a logged event did to a card, if an automation can ask for it.
fn of_card(
    tx: &Tx<'_>,
    event: &Logged,
    factory: &Factory,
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
    let project = match card.project.as_deref().map(Slug::new).transpose() {
        Ok(project) => project,
        Err(e) => return Err(StoreError::Corrupt(format!("card #{number}: {e}"))),
    };
    // Where it came to then; it may have moved on since.
    let place = cards::place_in(&event.data, "to")
        .or_else(|| cards::place_in(&event.data, "column"))
        .unwrap_or_else(|| card.place());
    let shown = factory.columns(card.project.as_deref()).shown(&place);
    let happened = Event {
        project: project.clone(),
        by: event.data["by"].as_str().and_then(Who::parse),
        workflow_of: None,
        what: What::Card {
            number,
            change: event.seq,
            on,
            from: cards::place_in(&event.data, "from").map(|from| from.acts_as()),
            id: shown.id.clone(),
            acts_as: place.acts_as(),
        },
    };
    let authors = cards::authors(tx.conn(), number)?;
    let made_by = match event.data["run"].as_str() {
        Some(run) => forge_store::runs::get(tx.conn(), run)?,
        None => None,
    };
    let cause = Cause::card(project, &card, &authors, on, made_by);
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

/// A run that ended, with what it said last; not one that only answered a
/// bot's question, which the asking run goes on from.
fn finished(tx: &Tx<'_>, run: Run) -> Result<Option<(Event, Cause)>, StoreError> {
    let Ok(bot) = Slug::new(&run.bot) else {
        return Ok(None);
    };
    if run.mode == RunMode::Question {
        return Ok(None);
    }
    let event = Event {
        project: run.project.as_deref().and_then(|p| Slug::new(p).ok()),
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

    const ON_COMMIT: &str = r#"[automation]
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

    /// A look at the project `app` in `/a`, where `main` had `before` and has
    /// a new commit now: how many automations that's for.
    async fn look_at_a(daemon: &Daemon, host: &Arc<FactoryHost>, before: Option<&str>) -> usize {
        let seen = Seen {
            project: Project {
                id: Slug::new("app").unwrap(),
                path: "/a".into(),
            },
            before: before.map(refs),
            now: refs("new"),
            moved: vec![branches::Moved {
                branch: "main".into(),
                sha: "new".into(),
            }],
        };
        let look = Look::new(daemon, host, host.loaded().unwrap(), vec![seen]);
        let happened = host.write(2, move |tx| Ok(look.happened(tx)?.len()));
        happened.await.unwrap()
    }

    async fn known(host: &FactoryHost) -> Option<Branches> {
        let read = |c: &forge_store::Connection| automations::watched_refs(c, "app");
        host.store.read(read).await.unwrap()
    }

    /// Linked again while a look was under way: what that look saw there
    /// starts nothing, and isn't what the next one compares with.
    #[tokio::test]
    async fn a_look_from_before_a_project_was_linked_again_is_dropped() {
        let (home, daemon) = forged().await;
        let factory = home.path().join(FACTORY);
        forge_testkit::write_factory(&factory);
        forge_testkit::write(&factory, "automations/review.toml", ON_COMMIT);
        let host = daemon.register(FACTORY, &factory).await.unwrap();
        let link = |to: &str| {
            let app = Slug::new("app").unwrap();
            host.local.link(app, to.into()).unwrap();
        };
        link("/a");
        let old = refs("old");
        let written = host.write(1, move |tx| automations::refs_looked_at(tx, "app", &old));
        written.await.unwrap();
        assert_eq!(look_at_a(&daemon, &host, Some("old")).await, 1);
        assert_eq!(known(&host).await, Some(refs("new")));

        // To the same folder.
        let forget = || host.write(3, |tx| automations::forget_refs(tx, "app"));
        forget().await.unwrap();
        assert_eq!(look_at_a(&daemon, &host, Some("old")).await, 0);
        assert_eq!(known(&host).await, None);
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
