//! Runs (spec §7): create one, wait for a slot, set it up, drive it with the
//! agent loop, and end it.
//!
//! Every step is journaled before and after it happens, so a daemon that dies
//! mid-step leaves the step `unknown` and the run `interrupted`. A clean
//! shutdown stops runs at a step boundary as `suspended`.

mod agent;
pub mod budgets;
pub mod claude;
mod control;
mod conversation;
mod journal;
pub mod opening;
mod replies;
pub mod roll_calls;
mod session;
pub mod slots;
pub mod stops;
pub mod trust;

use crate::daemon::Daemon;
use crate::host::{FactoryHost, Loaded, post_notice};
use crate::local::Project;
use crate::tools::FileMemory;
use crate::workspace::Workspace;
use crate::worktrees;
use agent::{Agent, End};
pub use control::{RunControl, StopKind};
use forge_core::Slug;
use forge_core::approval::{Resolution, YesNo};
use forge_core::authz::Authorization;
use forge_core::budget::RunBudget;
use forge_core::config::Factory;
use forge_core::run::{RunMode, RunStatus, StepKind, StepStatus, WorkspaceKind};
use forge_llm::ChatMessage;
use forge_store::runs::{NewRun, Run};
use forge_store::{StoreError, Tx, approvals, cards, file_changes, messages, runs, steps};
use slots::{Line, Slots};
use std::path::Path;
use std::sync::Arc;

/// A request to start a bot where it's asked: in a channel, in its chat or
/// on a card. A card's own run starts as [`crate::board`] says instead.
#[derive(Debug, Clone, Copy)]
pub struct Start<'a> {
    pub bot: &'a str,
    /// Interactive, or a roll call (spec §6.2).
    pub mode: RunMode,
    pub channel: &'a str,
    pub trigger_message: Option<&'a str>,
    pub authorization: Authorization,
    /// The cards it's about (spec §6.2), in order: the one it's asked on,
    /// then those your message names as `#62`. The run works on their
    /// project, and only reads the cards.
    pub cards: &'a [i64],
    /// The run-start approval your answer approves (spec §7.5): answered in
    /// the transaction that makes the run, so two answers start it once.
    pub approved: Option<i64>,
}

/// The budgets a new run of `bot` starts with, and its token budget; a
/// bot the factory doesn't have gets the factory's.
pub fn budgets_for(factory: &Factory, bot: &str) -> (Option<RunBudget>, i64) {
    let budget = factory
        .bots
        .get(bot)
        .map(|bot| budgets::starting(factory, bot));
    let tokens = budget.map_or(factory.forge.budgets.run_tokens, |b| b.limits.tokens);
    (budget, i64::try_from(tokens).unwrap_or(i64::MAX))
}

/// Create a queued run whose conversation starts from `seed` instead of
/// its channel's, in the caller's transaction: a card's task (spec
/// §10.1), with the card and what was said on it as they were then.
/// [`spawn`] drives it once the transaction is in.
pub fn queue(tx: &mut Tx<'_>, new: NewRun<'_>, seed: &[ChatMessage]) -> Result<Run, StoreError> {
    let run = runs::insert(tx, new)?;
    for m in seed {
        journal::append(tx, &run.id, m)?;
    }
    Ok(run)
}

/// Create a run from the factory's current config and start driving it.
pub async fn start(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    req: Start<'_>,
) -> Result<Run, StoreError> {
    let planned = Planned::new(daemon, host, req)?;
    let run = host
        .write(daemon.now_ms(), move |tx| planned.start_in(tx, None))
        .await?;
    spawn(Arc::clone(daemon), Arc::clone(host), run.clone());
    Ok(run)
}

/// A run to start, with all it needs from outside the store decided first,
/// so it's made in the transaction that makes what starts it (a message, an
/// answer): all of it happens, or none. Drive the run with
/// [`spawn`] once that transaction commits.
pub struct Planned {
    id: String,
    bot: String,
    mode: RunMode,
    channel: String,
    trigger: Option<String>,
    authorization: Authorization,
    loaded: Arc<Loaded>,
    budget: Option<RunBudget>,
    budget_tokens: i64,
    /// Interactive runs work in your checkout of the default project (spec
    /// §7.1), unless the cards it's about are on another.
    default: Option<Project>,
    linked: Vec<Project>,
    named: Vec<i64>,
    approved: Option<i64>,
    notice_id: String,
}

impl Planned {
    /// Takes the factory's config: a factory that can't be loaded starts
    /// nothing.
    pub fn new(daemon: &Daemon, host: &FactoryHost, req: Start<'_>) -> Result<Self, StoreError> {
        let loaded = host.loaded().map_err(StoreError::Conflict)?;
        let (budget, budget_tokens) = budgets_for(&loaded.factory, req.bot);
        Ok(Self {
            id: daemon.ids.new_uuid().to_string(),
            bot: req.bot.to_string(),
            mode: req.mode,
            channel: req.channel.to_string(),
            trigger: req.trigger_message.map(ToString::to_string),
            authorization: req.authorization,
            loaded,
            budget,
            budget_tokens,
            default: host.local.default_project(),
            linked: host.local.projects(),
            named: req.cards.to_vec(),
            approved: req.approved,
            notice_id: daemon.ids.new_uuid().to_string(),
        })
    }

    /// The bot it asks.
    pub fn bot(&self) -> &str {
        &self.bot
    }

    /// Make the run in `tx`. If you asked it of the bot's own card and it
    /// can't be that card's run, `not_as` is the card and why: Forge says so
    /// where it answers.
    pub fn start_in(
        &self,
        tx: &mut Tx<'_>,
        not_as: Option<(i64, &str)>,
    ) -> Result<Run, StoreError> {
        let (bot, channel) = (&self.bot, &self.channel);
        if let Some(id) = self.approved {
            approvals::answer(tx, id, &Resolution::yes_no(YesNo::Yes), "you")?;
        }
        let on = project_named(tx.conn(), &self.named, &self.linked)?;
        let project = on.as_ref().or(self.default.as_ref());
        let workspace = if project.is_some() {
            WorkspaceKind::Checkout
        } else {
            WorkspaceKind::None
        };
        let run = runs::insert(
            tx,
            NewRun {
                id: &self.id,
                bot,
                channel,
                authorization: self.authorization,
                mode: self.mode,
                workspace,
                parent: None,
                trigger_message: self.trigger.as_deref(),
                config_snapshot: &self.loaded.snapshot,
                budget_tokens: self.budget_tokens,
                budget: self.budget.as_ref(),
                project: project.map(|p| p.id.as_str()),
                workspace_path: project.and_then(|p| p.path.to_str()),
                card: None,
                routine: None,
                at_commit: None,
                workflow: None,
            },
        )?;
        if let Some((number, why)) = not_as {
            let text = format!(
                "{bot} answers as run #{} without working on #{number} as its card: {why}.",
                run.number
            );
            post_notice(tx, &self.notice_id, channel, &text, Some(&run.id))?;
        }
        Ok(run)
    }
}

/// The project a run about the cards `named` would work on, for the confirm
/// line, if that isn't the default one.
pub async fn elsewhere(host: &FactoryHost, named: &[i64]) -> Result<Option<Slug>, StoreError> {
    let (named, linked) = (named.to_vec(), host.local.projects());
    let read = move |c: &forge_store::Connection| project_named(c, &named, &linked);
    let on = host.store.read(read).await?.map(|project| project.id);
    let default = host.local.default_project().map(|project| project.id);
    Ok(on.filter(|id| Some(id) != default.as_ref()))
}

/// The project your message is about: the one every card it names is on. A
/// bot changes cards only on its run's board, so "move it" about a card of
/// another board needs the run there. `None` when they're on several boards
/// or on the factory's own, or the project isn't linked on this Mac.
fn project_named(
    conn: &forge_store::Connection,
    named: &[i64],
    linked: &[Project],
) -> Result<Option<Project>, StoreError> {
    let mut on = Vec::new();
    for &number in named {
        on.extend(cards::get(conn, number)?.map(|card| card.project));
    }
    on.dedup();
    let [Some(id)] = on.as_slice() else {
        return Ok(None);
    };
    Ok(linked.iter().find(|p| p.id.as_str() == id).cloned())
}

/// Drive a queued run on its own task. A panic inside fails the run instead
/// of taking the daemon down (M-PANIC-CONTINUATION, at the task boundary).
pub fn spawn(daemon: Arc<Daemon>, host: Arc<FactoryHost>, run: Run) {
    let control = Arc::new(RunControl::default());
    host.track(&run.id, Arc::clone(&control));
    // Owned through `control`: the host can stop it, and it untracks itself.
    tokio::spawn(async move {
        let id = run.id.clone();
        let number = run.number;
        let driving = tokio::spawn(drive(
            Arc::clone(&daemon),
            Arc::clone(&host),
            run,
            Arc::clone(&control),
        ));
        let failure = match driving.await {
            Ok(Ok(())) => None,
            Ok(Err(e)) => Some(e.to_string()),
            Err(e) if e.is_panic() => {
                Some("Forge hit a bug while running this; see the daemon log".into())
            }
            Err(_) => Some("the run's task was cancelled".into()),
        };
        if let Some(why) = failure {
            tracing::error!(run = number, error = %why, "run failed outside a step");
            let (id2, ids) = (id.clone(), Arc::clone(&daemon.ids));
            let failed = host
                .write(daemon.now_ms(), move |tx| {
                    roll_calls::end(tx, ids.as_ref(), &id2, RunStatus::Failed, Some(&why))
                })
                .await;
            match failed {
                // It had ended already: cancelled as it started, say.
                Ok(_) | Err(StoreError::Conflict(_)) => {}
                Err(e) => tracing::error!(run = number, error = %e, "the run isn't kept as failed"),
            }
        }
        host.untrack(&id, &control);
        // What fails in it is logged there.
        let _ = run_ended(&daemon, &host, &id).await;
    });
}

/// Stop a run you cancel: a live one is told to stop and ends itself;
/// one that waits, or that nothing drives, is cancelled here, and so are
/// the runs its questions started.
pub async fn cancel(daemon: &Daemon, host: &FactoryHost, run: &Run) -> Result<Run, StoreError> {
    let Some(cancelled) = stop(daemon, host, run).await? else {
        return Ok(run.clone());
    };
    run_ended(daemon, host, &run.id).await?;
    Ok(cancelled)
}

/// Tell a live run to stop, or keep one that isn't as cancelled: it's
/// returned as it is then, for [`run_ended`].
async fn stop(daemon: &Daemon, host: &FactoryHost, run: &Run) -> Result<Option<Run>, StoreError> {
    if run.status != RunStatus::Waiting && host.stop(&run.id, StopKind::Cancel) {
        return Ok(None);
    }
    let (id, ids) = (run.id.clone(), Arc::clone(&daemon.ids));
    let cancelled = host
        .write(daemon.now_ms(), move |tx| {
            roll_calls::end(tx, ids.as_ref(), &id, RunStatus::Cancelled, None)
        })
        .await?;
    // A task just handed the run by an answer sees it has ended.
    host.stop(&run.id, StopKind::Cancel);
    Ok(Some(cancelled))
}

/// A run that has ended takes its browser, its own MCP servers (spec §11)
/// and the worktree made for it with it, and the runs its questions
/// started (spec §5.5): none goes on answering nobody. A run that only
/// waits for you keeps them all.
///
/// Each of these is done though one before it failed: what failed is
/// logged here, once, and the first failure is the one returned.
pub async fn run_ended(
    daemon: &Daemon,
    host: &FactoryHost,
    run_id: &str,
) -> Result<(), StoreError> {
    let id = run_id.to_string();
    let ended = host
        .store
        .read(move |c| {
            let run = runs::get(c, &id)?;
            if run.as_ref().is_some_and(|r| !r.status.is_terminal()) {
                return Ok(None);
            }
            Ok(Some((run, forge_store::questions::open(c, &id)?)))
        })
        .await
        .inspect_err(|e| {
            tracing::error!(run_id, error = %e, "what a run's ending stops can't be read");
        })?;
    let Some((run, open)) = ended else {
        return Ok(());
    };
    daemon.browsers.close(run_id).await;
    daemon.reader.leave(run_id);
    daemon.mcp.stop_run(run_id).await;
    let mut failed = None;
    for child in open {
        match stop(daemon, host, &child).await {
            Ok(Some(_)) => {
                if let Err(e) = Box::pin(run_ended(daemon, host, &child.id)).await {
                    failed.get_or_insert(e);
                }
            }
            // It ends itself, or ended meanwhile.
            Ok(None) | Err(StoreError::Conflict(_)) => {}
            Err(e) => {
                tracing::error!(run = child.number, error = %e, "a run whose asker ended goes on");
                failed.get_or_insert(e);
            }
        }
    }
    if run.as_ref().is_some_and(|run| run.workflow_run.is_some()) {
        daemon.workflows.notify_one();
    }
    if let Some(run) = &run
        && let Err(e) = crate::setups::run_ended(daemon, host, run).await
    {
        tracing::error!(run = run.number, error = %e, "its setup's chat isn't told it ended");
        failed.get_or_insert(e);
    }
    // Last: a run that answered its question worked there too.
    worktrees::remove(daemon, host, &worktrees::of_run(daemon, host, run_id)).await;
    failed.map_or(Ok(()), Err)
}

async fn drive(
    daemon: Arc<Daemon>,
    host: Arc<FactoryHost>,
    run: Run,
    control: Arc<RunControl>,
) -> Result<(), StoreError> {
    let line = Line::of(&host, &run).await?;
    let Some(slots) = slots::acquire(&daemon, &host, line, &control).await else {
        return stop_before_start(&daemon, &host, &run, control.stop_kind()).await;
    };
    // Read again: a run handed over by your answer may have been cancelled
    // since.
    let id = run.id.clone();
    let Some(run) = host.store.read(move |c| runs::get(c, &id)).await? else {
        return Ok(());
    };
    if run.status.is_terminal() {
        return Ok(());
    }
    let agent = match prepare(&daemon, &host, &run, &control, (line, slots)).await? {
        Ok(agent) => agent,
        Err(why) => return fail(&daemon, &host, &run, None, &why).await,
    };
    tracing::info!(run = run.number, bot = %run.bot, "run started");
    match Box::pin(agent.run()).await? {
        End::Completed => {
            tracing::info!(run = run.number, "run completed");
            Ok(())
        }
        End::Failed { step, why } => fail(&daemon, &host, &run, step, &why).await,
        End::Waiting => {
            tracing::info!(run = run.number, "run waits for your answer");
            Ok(())
        }
        End::Stopped { kind, step } => {
            let (run_id, ids) = (run.id.clone(), Arc::clone(&daemon.ids));
            let (to, why) = stopped_status(kind, run.mode);
            host.write(daemon.now_ms(), move |tx| {
                if let Some(n) = step {
                    steps::finish(tx, &run_id, n, StepStatus::Failed, Some("stopped"))?;
                }
                // One that waited when you cancelled it is cancelled already.
                let ended = |run: Run| run.status.is_terminal();
                if runs::get(tx.conn(), &run_id)?.is_some_and(ended) {
                    return Ok(());
                }
                roll_calls::end(tx, ids.as_ref(), &run_id, to, why).map(drop)
            })
            .await?;
            tracing::info!(run = run.number, ?kind, "run stopped");
            Ok(())
        }
    }
}

/// Set a queued run up to be driven: its bot, `claude` and workspace, and
/// its conversation, seeded from the channel on its first start and read
/// back from the journal on a resume, or when it was queued with its
/// seed ([`queue`]). The inner error says why it can't run.
async fn prepare(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    run: &Run,
    control: &Arc<RunControl>,
    (line, slots): (Line, Slots),
) -> Result<Result<Agent, String>, StoreError> {
    let loaded = match host.loaded() {
        Ok(l) => l,
        Err(why) => return Ok(Err(format!("the factory can't be used: {why}"))),
    };
    let Some(bot) = loaded.factory.bots.get(run.bot.as_str()) else {
        return Ok(Err(format!(
            "the bot `{}` no longer exists in this factory",
            run.bot
        )));
    };
    let claude = match daemon.cfg.claude.clone() {
        Some(path) => path,
        None => match claude::find_claude(&*daemon.login_env().await) {
            Some(path) => path,
            None => {
                return Ok(Err(
                    "Claude Code isn't installed: there's no `claude` on your PATH. Install it, \
                     log in once with `claude`, then resume the run"
                        .into(),
                ));
            }
        },
    };
    let workspace = match workspace(daemon, host, run).await {
        Ok(workspace) => workspace,
        Err(why) => return Ok(Err(why)),
    };

    let conversation = conversation::start(daemon, host, run, &loaded.factory, bot).await?;
    let run_id = run.id.clone();
    let (seen, tool_calls, going, started, last_reply, asked_tokens) = host
        .store
        .read(move |c| {
            Ok((
                file_changes::last_seen(c, &run_id)?,
                steps::count(c, &run_id, StepKind::ToolCall)?,
                runs::session(c, &run_id)?,
                steps::count(c, &run_id, StepKind::ModelCall)?,
                messages::last_reply(c, &run_id)?,
                forge_store::questions::tokens(c, &run_id)?,
            ))
        })
        .await?;
    let budget = budgets::of_run(run, &loaded.factory, bot);
    Ok(Ok(Agent {
        daemon: Arc::clone(daemon),
        host: Arc::clone(host),
        run: run.clone(),
        control: Arc::clone(control),
        loaded,
        claude,
        start: next_session(daemon, run, going, started),
        replies: replies::Numbering::after(last_reply),
        workspace,
        conversation,
        memory: FileMemory::from_seen(seen),
        tool_calls,
        budget,
        tokens_used: u64::try_from(run.tokens_in + run.tokens_out).unwrap_or_default(),
        asked_tokens: u64::try_from(asked_tokens).unwrap_or_default(),
        asking: false,
        line,
        slots: Some(slots),
        held: std::time::Duration::ZERO,
        running_before_ms: run.running_ms,
        drive_started: std::time::Instant::now(),
        plants: std::sync::OnceLock::new(),
    }))
}

/// How `run`'s next session starts: again, if one got `going`, or anew.
///
/// A session Forge heard nothing from did none of the run's work, since
/// its calls are taken only after its first event, so a new one takes its
/// place. Claude Code may have saved it all the same and refuses an id
/// it knows, so once any was `started`, a new one gets an id of its own.
fn next_session(daemon: &Daemon, run: &Run, going: Option<String>, started: u32) -> claude::Start {
    match going {
        Some(session) => claude::Start::Resume(session),
        None if started == 0 => claude::Start::New(run.id.clone()),
        None => claude::Start::New(daemon.ids.new_uuid().to_string()),
    }
}

/// The folder `run` works in, if any, or why it can't be used: your
/// checkout, or its snapshot, made now if it isn't there yet. None once its
/// project is unlinked, which a run queued meanwhile finds here.
async fn workspace(
    daemon: &Daemon,
    host: &FactoryHost,
    run: &Run,
) -> Result<Option<Workspace>, String> {
    let Some(path) = run.workspace_path.as_deref() else {
        return Ok(None);
    };
    let (at, data) = (Path::new(path), &daemon.cfg.data_dir);
    let project = project_of(host, run).ok_or("its project isn't linked on this Mac")?;
    let made = match run.workspace {
        WorkspaceKind::Snapshot => {
            worktrees::snapshot(daemon, host, &project.path, run.at_commit.as_deref(), at).await?;
            Workspace::worktree(at, &worktrees::folder(daemon, host), &host.path, data)
        }
        // Its workflow run made it, and keeps it.
        WorkspaceKind::Branch if at.is_dir() => {
            Workspace::worktree(at, &worktrees::folder(daemon, host), &host.path, data)
        }
        WorkspaceKind::Branch => return Err(format!("its workflow's worktree `{path}` is gone")),
        WorkspaceKind::Checkout | WorkspaceKind::None => Workspace::new(at, &host.path, data),
    };
    made.map(Some)
        .map_err(|e| format!("the project folder `{path}` can't be used: {e}"))
}

/// The linked project a run works in or on a copy of.
pub(crate) fn project_of(host: &FactoryHost, run: &Run) -> Option<Project> {
    linked(host, run.project.as_deref()?)
}

/// The project `id`, if it's linked on this Mac.
pub(crate) fn linked(host: &FactoryHost, id: &str) -> Option<Project> {
    let linked = host.local.projects();
    linked.into_iter().find(|p| p.id.as_str() == id)
}

/// What a run said last, if it said anything.
pub fn last_words(
    conn: &forge_store::Connection,
    run_id: &str,
) -> Result<Option<String>, StoreError> {
    agent::last_reply(conn, run_id)
}

/// Fail the run (and its step, if one started), and say so in its channel;
/// of a roll call's, that's said once for all of them.
async fn fail(
    daemon: &Daemon,
    host: &FactoryHost,
    run: &Run,
    step: Option<i64>,
    why: &str,
) -> Result<(), StoreError> {
    let (run_id, channel, why) = (run.id.clone(), run.channel.clone(), why.to_string());
    let (ids, number) = (Arc::clone(&daemon.ids), run.number);
    host.write(daemon.now_ms(), move |tx| {
        if let Some(n) = step {
            steps::finish(tx, &run_id, n, StepStatus::Failed, Some(&why))?;
        }
        let failed = RunStatus::Failed;
        let run = roll_calls::end(tx, ids.as_ref(), &run_id, failed, Some(&why))?;
        if run.mode == RunMode::RollCall {
            return Ok(());
        }
        let text = format!("run #{number} failed: {why}");
        let notice_id = ids.new_uuid().to_string();
        post_notice(tx, &notice_id, &channel, &text, Some(&run_id))
    })
    .await?;
    tracing::warn!(run = number, "run failed");
    Ok(())
}

/// A run stopped while still queued.
async fn stop_before_start(
    daemon: &Daemon,
    host: &FactoryHost,
    run: &Run,
    kind: StopKind,
) -> Result<(), StoreError> {
    if kind == StopKind::Suspend {
        // Still queued, or waiting with your answer given: it goes on by
        // itself on the next daemon start.
        return Ok(());
    }
    let (run_id, ids) = (run.id.clone(), Arc::clone(&daemon.ids));
    host.write(daemon.now_ms(), move |tx| {
        // Already ended (a cancel can reach the store first): nothing to do.
        match runs::get(tx.conn(), &run_id)? {
            Some(r) if !r.status.is_terminal() => {
                roll_calls::end(tx, ids.as_ref(), &run_id, RunStatus::Cancelled, None).map(drop)
            }
            _ => Ok(()),
        }
    })
    .await?;
    Ok(())
}

/// What a run of `mode` that was stopped is then, and why it failed if it
/// did: a roll call isn't taken up again, as its answer would come too late.
fn stopped_status(kind: StopKind, mode: RunMode) -> (RunStatus, Option<&'static str>) {
    match kind {
        StopKind::Cancel => (RunStatus::Cancelled, None),
        StopKind::Suspend if mode == RunMode::RollCall => (RunStatus::Failed, Some(runs::CUT_OFF)),
        StopKind::Suspend => (RunStatus::Suspended, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{forged_with_factory, new_run};
    use forge_core::chat::bot_chat;
    use forge_store::{questions, setups};

    /// The run of a setup ended, with two runs its questions started, the
    /// second of which asked too. The store won't change the first nor the
    /// one the second asked; the second is cancelled all the same and the
    /// setup's chat is told. The first failure is said, and each is logged
    /// once.
    #[tokio::test]
    async fn what_fails_as_a_run_ends_doesnt_keep_the_rest_from_happening() {
        let (_home, daemon, host) = forged_with_factory().await;
        let log = crate::log::InMemory::default();
        let to = log.clone();
        let subscriber = crate::log::subscriber(move || to.clone(), daemon.cfg.secrets.clone());
        let _logging = tracing::subscriber::set_default(subscriber);
        let chat = bot_chat("developer");
        let made = host.write(1, move |tx| {
            forge_store::snapshots::put(tx, "snap", "{}")?;
            for channel in ["all", &chat] {
                forge_store::channels::ensure(tx, channel, "factory")?;
            }
            let asker = runs::insert(tx, new_run("asker", "developer", &chat))?;
            let mut answer = |id, by: &Run, call| {
                let new = NewRun {
                    parent: Some(by),
                    ..new_run(id, "developer", "all")
                };
                let run = runs::insert(tx, new)?;
                questions::link(tx, id, call)?;
                Ok::<Run, StoreError>(run)
            };
            answer("first", &asker, "asker/1/0")?;
            let second = answer("second", &asker, "asker/1/1")?;
            answer("deep", &second, "second/1/0")?;
            setups::started(tx, "developer", "asker")?;
            runs::set_status(tx, "asker", RunStatus::Cancelled, None, None)?;
            tx.conn().execute_batch(
                "CREATE TRIGGER stuck BEFORE UPDATE ON runs WHEN OLD.id IN ('first', 'deep')
                 BEGIN SELECT RAISE(ABORT, 'stuck'); END",
            )?;
            Ok(())
        });
        made.await.expect("the runs are made");

        let ended = run_ended(&daemon, &host, "asker").await;

        let stuck = ended.expect_err("the failure is said").to_string();
        assert!(stuck.contains("stuck"), "{stuck}");
        let logged = log.text();
        assert_eq!(logged.matches("stuck").count(), 2, "{logged}");
        let (first, second, told) = host
            .store
            .read(|c| {
                let first = runs::get(c, "first")?.map(|run| run.status);
                let second = runs::get(c, "second")?.map(|run| run.status);
                let chat = messages::for_bots(c, &bot_chat("developer"), 10)?;
                Ok((first, second, chat))
            })
            .await
            .expect("read");
        assert_eq!(first, Some(RunStatus::Queued), "the store kept it");
        assert_eq!(second, Some(RunStatus::Cancelled));
        let told: Vec<&str> = told.iter().map(|m| m.text.as_str()).collect();
        assert!(
            told.iter()
                .any(|text| text.contains("Its setup is still open")),
            "{told:?}"
        );
    }
}
