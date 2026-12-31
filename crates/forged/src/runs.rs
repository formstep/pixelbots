//! Runs (spec §7): create one, wait for a slot, set it up, drive it with the
//! agent loop, and end it.
//!
//! Every step is journaled before and after it happens, so a daemon that dies
//! mid-step leaves the step `unknown` and the run `interrupted`. A clean
//! shutdown stops runs at a step boundary as `suspended`.

mod agent;
pub mod budgets;
pub mod claude;
pub mod codex;
mod control;
mod conversation;
mod deferred;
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
use crate::platform::sandbox::{Plants, planted};
use crate::tools::FileMemory;
use crate::workplaces::Workplaces;
use crate::workspace::Workspace;
use crate::{copies, worktrees};
use agent::{Agent, End};
pub use control::{RunControl, StopKind};
use forge_core::approval::{Resolution, Via, YesNo};
use forge_core::authz::Authorization;
use forge_core::budget::RunBudget;
use forge_core::caller::Caller;
use forge_core::config::Factory;
use forge_core::conversation::ChatMessage;
use forge_core::ids::IdGen;
use forge_core::run::{RunMode, RunStatus, StepKind, StepStatus, WaitReason, WorkspaceKind};
use forge_store::runs::{NewRun, Run, StartedBy};
use forge_store::{StoreError, Tx, approvals, file_changes, messages, runs, steps};
pub use session::{asking, said_resets};
use slots::{Line, Slots};
use std::path::Path;
use std::sync::Arc;

/// A request to start a bot where it's asked: in the lead's chat, in a
/// project or on a card, which says which project the run is for
/// ([`Workplaces::asked_in`]). A card's own run starts as [`crate::board`]
/// says instead.
#[derive(Debug, Clone, Copy)]
pub struct Start<'a> {
    pub bot: &'a str,
    /// Interactive, or a roll call (spec §6.2).
    pub mode: RunMode,
    pub channel: &'a str,
    /// The message that asks it.
    pub message: &'a str,
    pub authorization: Authorization,
    /// The run-start approval your answer approves (spec §7.5): answered in
    /// the transaction that makes the run, so two answers start it once.
    pub approved: Option<Approved<'a>>,
}

/// Your yes to the run-start approval `id`, on the phone `via` says or on
/// this Mac.
#[derive(Debug, Clone, Copy)]
pub struct Approved<'a> {
    pub id: i64,
    pub via: Option<&'a Via>,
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

/// Add `message` to the conversation of the run `id`, which isn't driven now.
pub fn tell(tx: &mut Tx<'_>, id: &str, message: &ChatMessage) -> Result<(), StoreError> {
    journal::append(tx, id, message).map(drop)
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
    message: String,
    authorization: Authorization,
    loaded: Arc<Loaded>,
    budget: Option<RunBudget>,
    budget_tokens: i64,
    /// Interactive runs work in the project's folder itself (spec §7.1).
    places: Workplaces,
    /// The approval your yes answers, and the phone it came from.
    approved: Option<(i64, Option<Via>)>,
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
            message: req.message.to_string(),
            authorization: req.authorization,
            loaded,
            budget,
            budget_tokens,
            places: host.workplaces(),
            approved: req.approved.map(|yes| (yes.id, yes.via.cloned())),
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
        if let Some((id, via)) = &self.approved {
            approvals::answer_from(tx, *id, &Resolution::yes_no(YesNo::Yes), via.as_ref())?;
        }
        let project = self.places.asked_in(tx.conn(), channel)?;
        let place = self.places.find(&project).map_err(StoreError::Conflict)?;
        let run = runs::insert(
            tx,
            NewRun {
                id: &self.id,
                bot,
                channel,
                authorization: self.authorization,
                mode: self.mode,
                workspace: place.checkout(),
                started_by: StartedBy::Message(&self.message),
                config_snapshot: &self.loaded.snapshot,
                budget_tokens: self.budget_tokens,
                budget: self.budget.as_ref(),
                project: &project,
                workspace_path: place.path(),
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

/// Drive a queued run on its own task. A panic inside fails the run instead
/// of taking the daemon down (M-PANIC-CONTINUATION, at the task boundary).
pub fn spawn(daemon: Arc<Daemon>, host: Arc<FactoryHost>, run: Run) {
    let control = Arc::new(RunControl::default());
    if !host.track(&run.id, Arc::clone(&control)) {
        return;
    }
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
            Ok(Err(StoreError::Paused)) => deferred::keep(&host, daemon.now_ms(), &id)
                .await
                .err()
                .map(|e| e.to_string()),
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
        // Cleanup stays under this task's ownership, so a resume cannot
        // start a session while the old task removes its resources.
        let _ = run_ended(&daemon, &host, &id).await;
        host.untrack(&id, &control);
        deferred::take_up(&daemon, &host, &id).await;
    });
}

/// Stop a run you cancel where `by` says: a live one is told to stop and
/// ends itself; one that waits, or that nothing drives, is cancelled here,
/// and so are the runs its questions started.
///
/// An error means that it wasn't stopped. What fails once it is, as
/// [`run_ended`] says it, comes with the run.
pub async fn cancel(
    daemon: &Daemon,
    host: &FactoryHost,
    run: &Run,
    by: Caller,
) -> Result<(Run, Result<(), StoreError>), StoreError> {
    let Some(cancelled) = stop(daemon, host, run, by).await? else {
        return Ok((run.clone(), Ok(())));
    };
    Ok((cancelled, run_ended(daemon, host, &run.id).await))
}

/// Tell a live run to stop, or keep one that isn't as cancelled: it's
/// returned as it is then, for [`run_ended`].
async fn stop(
    daemon: &Daemon,
    host: &FactoryHost,
    run: &Run,
    by: Caller,
) -> Result<Option<Run>, StoreError> {
    if run.status != RunStatus::Waiting && host.stop(&run.id, StopKind::Cancel(by)) {
        return Ok(None);
    }
    let (id, ids) = (run.id.clone(), Arc::clone(&daemon.ids));
    let cancelled = host
        .write(daemon.now_ms(), move |tx| {
            roll_calls::cancel(tx, ids.as_ref(), &id, by)
        })
        .await?;
    // A task just handed the run by an answer sees it has ended.
    host.stop(&run.id, StopKind::Cancel(by));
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
        // Forge ends it, wherever you ended the one that asked.
        match stop(daemon, host, &child, Caller::Mac).await {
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
    // The workflow it's a step of goes on, or one that waited for its turn
    // in the copy the run worked in.
    let goes_on = |run: &Run| run.workflow_run.is_some() || run.workspace == WorkspaceKind::Branch;
    if run.as_ref().is_some_and(goes_on) {
        daemon.workflows.notify_one();
    }
    // Last: a run that answered its question worked there too.
    if let Some(run) = &run
        && let Err(e) = copies::left::run_ended(daemon, host, run).await
    {
        tracing::error!(run = run.number, error = %e, "what it left in its card's copy isn't kept");
        failed.get_or_insert(e);
    }
    daemon.quieter.notify_one();
    worktrees::remove(daemon, host, &worktrees::of_run(daemon, host, run_id)).await;
    let (quarantine, id) = (planted::folder(&daemon.cfg.data_dir), run_id.to_string());
    // Should it fail, a small file stays that nothing reads.
    let _ = tokio::task::spawn_blocking(move || Plants::forget_run(&quarantine, &id)).await;
    failed.map_or(Ok(()), Err)
}

async fn drive(
    daemon: Arc<Daemon>,
    host: Arc<FactoryHost>,
    run: Run,
    control: Arc<RunControl>,
) -> Result<(), StoreError> {
    deferred::check(&host, &run.project).await?;
    if run.status == RunStatus::Suspended {
        queue_again(&daemon, &host, &run.id).await?;
    }
    let line = Line::of(&host, &run).await?;
    let is_answered = |why| !matches!(why, WaitReason::Question);
    if run.status == RunStatus::Waiting && run.wait_reason.is_some_and(is_answered) {
        queue_again(&daemon, &host, &run.id).await?;
    }
    let (run, agent) = loop {
        // Before it takes a slot: the run it waits for may need one to go on.
        let its_turn = copies::turns::wait(&daemon, &host, &run, control.stopping()).await?;
        let slots = if its_turn {
            slots::acquire(&daemon, &host, line, &control).await
        } else {
            None
        };
        let Some(slots) = slots else {
            return stop_before_start(&daemon, &host, &run, control.stop_kind()).await;
        };
        // Read again: a run handed over by your answer may have been
        // cancelled since.
        let id = run.id.clone();
        let Some(run) = host.store.read(move |c| runs::get(c, &id)).await? else {
            return Ok(());
        };
        if run.status.is_terminal() {
            return Ok(());
        }
        deferred::check(&host, &run.project).await?;
        match prepare(&daemon, &host, &run, &control, (line, slots)).await? {
            Prepared::Ready(agent) => break (run, agent),
            Prepared::NotItsTurn => {}
            Prepared::Skipped => return crate::unasked::skip(&daemon, &host, &run).await,
            Prepared::Cannot(why) => return fail(&daemon, &host, &run, None, &why).await,
        }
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
            let mode = run.mode;
            host.write(daemon.now_ms(), move |tx| {
                if let Some(n) = step {
                    steps::finish(tx, &run_id, n, StepStatus::Failed, Some("stopped"))?;
                }
                // One that waited when you cancelled it is cancelled already.
                let ended = |run: Run| run.status.is_terminal();
                if runs::get(tx.conn(), &run_id)?.is_some_and(ended) {
                    return Ok(());
                }
                end_stopped(tx, ids.as_ref(), (&run_id, mode), kind).map(drop)
            })
            .await?;
            tracing::info!(run = run.number, ?kind, "run stopped");
            Ok(())
        }
    }
}

/// What came of setting a run up.
enum Prepared {
    Ready(Box<Agent>),
    /// Another run took its turn in the card's copy first.
    NotItsTurn,
    /// It's one of the lead's that nobody asked for, and isn't to start any
    /// more. It's never deferred.
    Skipped,
    /// It can't run, and why.
    Cannot(String),
}

/// Set a queued run up to be driven: its bot, `claude` and workspace, and
/// its conversation, seeded from the chat on its first start and read
/// back from the journal on a resume, or when it was queued with its
/// opening ([`opening::Opening::queue`]).
async fn prepare(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    run: &Run,
    control: &Arc<RunControl>,
    (line, slots): (Line, Slots),
) -> Result<Prepared, StoreError> {
    let loaded = host.loaded();
    let report = match crate::reports::claim(daemon, host, run, loaded.as_ref().ok()).await? {
        crate::reports::Claim::NotReport => None,
        crate::reports::Claim::Ready(batch) => Some(batch),
        crate::reports::Claim::Skipped => return Ok(Prepared::Skipped),
    };
    if !crate::findings::may_start(daemon, host, run, loaded.as_ref().ok()).await? {
        return Ok(Prepared::Skipped);
    }
    let loaded = match loaded {
        Ok(l) => l,
        Err(why) => {
            return Ok(Prepared::Cannot(format!(
                "the factory can't be used: {why}"
            )));
        }
    };
    let Some(bot) = loaded.factory.bots.get(run.bot.as_str()) else {
        return Ok(Prepared::Cannot(format!(
            "the bot `{}` no longer exists in this factory",
            run.bot
        )));
    };
    let choice = crate::models::for_run(daemon, &host.id, &run.bot)
        .await
        .map_err(|e| StoreError::Conflict(e.to_string()))?;
    if choice.is_none()
        && crate::models::codex(crate::context::model(&loaded.factory, bot).as_deref())
    {
        return Ok(Prepared::Cannot(
            "choose Codex explicitly with :model codex gpt-6.1-sol".into(),
        ));
    }
    let model = choice.or_else(|| crate::context::model(&loaded.factory, bot));
    let program = match program(daemon, model.as_deref()).await {
        Ok(program) => program,
        Err(why) => return Ok(Prepared::Cannot(why)),
    };
    let run = &match copies::placed(daemon, host, run, control.stopping()).await {
        Ok(Some(run)) => run,
        Ok(None) => return Ok(Prepared::NotItsTurn),
        Err(why) => return Ok(Prepared::Cannot(why)),
    };
    let workspace = match workspace(daemon, host, run).await {
        Ok(workspace) => workspace,
        Err(why) => return Ok(Prepared::Cannot(why)),
    };

    let conversation = match report {
        Some(batch) => crate::reports::conversation(daemon, host, run, &loaded, batch).await?,
        None => conversation::start(daemon, host, run, &loaded).await?,
    };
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
    Ok(Prepared::Ready(Box::new(Agent {
        daemon: Arc::clone(daemon),
        host: Arc::clone(host),
        run: run.clone(),
        control: Arc::clone(control),
        loaded,
        program,
        selected_model: model,
        start: next_session(daemon, run, going.filter(|s| s != "codex"), started),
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
    })))
}

/// The selected provider's installed program, or its existing login advice.
/// You may have installed Claude Code since Forge last read your `PATH`.
async fn program(daemon: &Daemon, model: Option<&str>) -> Result<std::path::PathBuf, String> {
    if crate::models::codex(model) {
        codex::find(daemon)
            .await
            .ok_or_else(|| "install codex and sign in with ChatGPT".into())
    } else {
        if let Some(program) = claude::find(daemon).await {
            return Ok(program);
        }
        daemon.refresh_login_env().await;
        claude::find(daemon).await.ok_or_else(|| {
            "Claude Code isn't installed: there's no `claude` on your PATH. Install it, run \
             `claude` once in a terminal to log in, then ask again"
                .into()
        })
    }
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

/// The folder `run` works in, if any, or why it can't be used: its
/// project's own, or its snapshot, made now if it isn't there yet. The
/// project may have another folder since the run was queued.
async fn workspace(
    daemon: &Daemon,
    host: &FactoryHost,
    run: &Run,
) -> Result<Option<Workspace>, String> {
    let Some(path) = run.workspace_path.as_deref() else {
        return Ok(None);
    };
    let (at, data) = (Path::new(path), &daemon.cfg.data_dir);
    let place = host.workplaces().find(&run.project)?;
    let moved = format!("the project `{}` has another folder now", run.project);
    let folder = place.folder.ok_or_else(|| moved.clone())?;
    let made = match run.workspace {
        WorkspaceKind::Snapshot => {
            worktrees::snapshot(daemon, host, &folder.path, run.at_commit.as_deref(), at).await?;
            Workspace::worktree(at, &worktrees::folder(daemon, host), &host.path, data)
        }
        // Its card's copy, or its workflow run's own.
        WorkspaceKind::Branch if at.is_dir() => {
            Workspace::worktree(at, &worktrees::folder(daemon, host), &host.path, data)
        }
        WorkspaceKind::Branch => return Err(format!("the folder it works in, `{path}`, is gone")),
        WorkspaceKind::Checkout | WorkspaceKind::None if at != folder.path => return Err(moved),
        WorkspaceKind::Checkout | WorkspaceKind::None => Workspace::new(at, &host.path, data),
    };
    made.map(Some)
        .map_err(|e| format!("the project folder `{path}` can't be used: {e}"))
}

/// What a run said last, if it said anything.
pub fn last_words(
    conn: &forge_store::Connection,
    run_id: &str,
) -> Result<Option<String>, StoreError> {
    agent::last_reply(conn, run_id)
}

/// Fail the run (and its step, if one started), and say so where it writes;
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
    let StopKind::Cancel(by) = kind else {
        // Still queued, or waiting with your answer given: it goes on by
        // itself on the next daemon start.
        return Ok(());
    };
    let (run_id, ids) = (run.id.clone(), Arc::clone(&daemon.ids));
    host.write(daemon.now_ms(), move |tx| {
        // Already ended (a cancel can reach the store first): nothing to do.
        match runs::get(tx.conn(), &run_id)? {
            Some(r) if !r.status.is_terminal() => {
                roll_calls::cancel(tx, ids.as_ref(), &run_id, by).map(drop)
            }
            _ => Ok(()),
        }
    })
    .await?;
    Ok(())
}

/// The run `id` has your answer, and waits only for its turn to go on: it's
/// queued again, unless it's stopped meanwhile or asked you something else.
async fn queue_again(daemon: &Daemon, host: &FactoryHost, id: &str) -> Result<(), StoreError> {
    let id = id.to_string();
    host.write(daemon.now_ms(), move |tx| {
        let waits = runs::get(tx.conn(), &id)?
            .is_some_and(|run| matches!(run.status, RunStatus::Waiting | RunStatus::Suspended));
        if waits && !approvals::has_pending(tx.conn(), &id)? {
            runs::set_status(tx, &id, RunStatus::Queued, None, None)?;
        }
        Ok(())
    })
    .await
}

/// Keep the run `id` of `mode` as it is once stopped. A roll call that
/// forged's end cuts off has failed: it isn't taken up again, as its answer
/// would come too late.
fn end_stopped(
    tx: &mut Tx<'_>,
    ids: &dyn IdGen,
    (id, mode): (&str, RunMode),
    kind: StopKind,
) -> Result<Run, StoreError> {
    let (to, why) = match kind {
        StopKind::Cancel(by) => return roll_calls::cancel(tx, ids, id, by),
        StopKind::Suspend if mode == RunMode::RollCall => (RunStatus::Failed, Some(runs::CUT_OFF)),
        StopKind::Suspend => (RunStatus::Suspended, None),
    };
    roll_calls::end(tx, ids, id, to, why)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{forged_with_factory, new_run};
    use forge_store::questions;

    /// A run ended, with two runs its questions started, the second of which
    /// asked too. The store won't change the first nor the one the second
    /// asked; the second is cancelled all the same. The first failure is
    /// said, and each is logged once.
    #[tokio::test]
    async fn what_fails_as_a_run_ends_doesnt_keep_the_rest_from_happening() {
        let (_home, daemon, host) = forged_with_factory().await;
        let log = crate::log::InMemory::default();
        let to = log.clone();
        let subscriber = crate::log::subscriber(move || to.clone(), daemon.cfg.secrets.clone());
        let _logging = tracing::subscriber::set_default(subscriber);
        let made = host.write(1, move |tx| {
            forge_store::snapshots::put(tx, "snap", "{}")?;
            forge_store::channels::ensure(tx, "all", "factory")?;
            let asker = runs::insert(tx, new_run("asker", "developer", "all"))?;
            let mut answer = |id, by: &Run, call| {
                let new = NewRun {
                    started_by: StartedBy::Question(by),
                    ..new_run(id, "developer", "all")
                };
                let run = runs::insert(tx, new)?;
                questions::link(tx, id, call)?;
                Ok::<Run, StoreError>(run)
            };
            answer("first", &asker, "asker/1/0")?;
            let second = answer("second", &asker, "asker/1/1")?;
            answer("deep", &second, "second/1/0")?;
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
        let (first, second) = host
            .store
            .read(|c| {
                let first = runs::get(c, "first")?.map(|run| run.status);
                let second = runs::get(c, "second")?.map(|run| run.status);
                Ok((first, second))
            })
            .await
            .expect("read");
        assert_eq!(first, Some(RunStatus::Queued), "the store kept it");
        assert_eq!(second, Some(RunStatus::Cancelled));
    }
}
