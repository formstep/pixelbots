//! Runs (spec §7): create one, wait for a slot, set it up, drive it with the
//! agent loop, and end it.
//!
//! Every step is journaled before and after it happens, so a daemon that dies
//! mid-step leaves the step `unknown` and the run `interrupted`. A clean
//! shutdown stops runs at a step boundary as `suspended`.

mod agent;
pub mod budgets;
pub mod claude;
mod journal;
pub mod opening;
mod replies;
mod session;
pub mod trust;

use crate::context::{self, Place};
use crate::daemon::Daemon;
use crate::host::{FactoryHost, post_notice};
use crate::local::Project;
use crate::redaction;
use crate::tools::FileMemory;
use crate::workspace::Workspace;
use crate::worktrees;
use agent::{Agent, End};
use forge_core::approval::{Resolution, YesNo};
use forge_core::authz::Authorization;
use forge_core::board::Who;
use forge_core::budget::RunBudget;
use forge_core::chat::Visibility;
use forge_core::config::{Bot, Factory};
use forge_core::run::{RunMode, RunStatus, StepKind, StepStatus, WorkspaceKind};
use forge_llm::ChatMessage;
use forge_store::runs::{NewRun, Run};
use forge_store::{
    StoreError, Tx, approvals, cards, file_changes, messages, run_messages, runs, steps,
};
use opening::Opening;
use std::path::Path;
use std::sync::{Arc, Mutex};
use tokio::sync::OwnedSemaphorePermit;
use tokio_util::sync::CancellationToken;

/// Why a live run was told to stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopKind {
    /// You cancelled it.
    Cancel,
    /// forged is shutting down cleanly; the run resumes on the next start.
    Suspend,
}

/// Whether a live run takes your answers itself: while its session makes
/// a call, an ask or a budget holds the call open, and your answer goes to
/// the run instead of starting it again.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Answers {
    /// The run isn't taking a call: an answer starts it again.
    #[default]
    Off,
    /// The run is taking a call and takes the answer to any ask it makes.
    Taken,
    /// An answer was handed over and not yet picked up.
    Given,
}

/// The handle the host keeps for each live run.
#[derive(Debug, Default)]
pub struct RunControl {
    token: CancellationToken,
    kind: Mutex<Option<StopKind>>,
    answers: Mutex<Answers>,
    answered: tokio::sync::Notify,
}

impl RunControl {
    /// From now on, until [`RunControl::close`], your answers go to the
    /// run. Set before an ask can exist, so no answer misses the run.
    fn take_answers(&self) {
        *self.answers() = Answers::Taken;
    }

    /// Answers start the run again from now on; true if one was handed
    /// over and not picked up, which the run must then act on itself.
    fn close(&self) -> bool {
        std::mem::take(&mut *self.answers()) == Answers::Given
    }

    /// Hand your answer to the run if it takes answers itself; false if it
    /// doesn't, so a new task must take the run on.
    pub fn deliver(&self) -> bool {
        let mut answers = self.answers();
        if *answers == Answers::Taken {
            *answers = Answers::Given;
            self.answered.notify_one();
            return true;
        }
        false
    }

    /// Wait for an answer and pick it up; the run still takes the next.
    async fn answer(&self) {
        loop {
            let given = self.answered.notified();
            {
                let mut answers = self.answers();
                if *answers == Answers::Given {
                    *answers = Answers::Taken;
                    return;
                }
            }
            given.await;
        }
    }

    fn answers(&self) -> std::sync::MutexGuard<'_, Answers> {
        self.answers.lock().expect("run control lock poisoned")
    }

    /// Ask the run to stop; the first reason given wins.
    pub fn stop(&self, kind: StopKind) {
        self.kind
            .lock()
            .expect("run control lock poisoned")
            .get_or_insert(kind);
        self.token.cancel();
    }

    fn stop_kind(&self) -> StopKind {
        self.kind
            .lock()
            .expect("run control lock poisoned")
            .unwrap_or(StopKind::Cancel)
    }

    fn is_stopped(&self) -> bool {
        self.token.is_cancelled()
    }

    async fn cancelled(&self) {
        self.token.cancelled().await;
    }
}

/// A request to start a bot in a channel.
#[derive(Debug, Clone, Copy)]
pub struct Start<'a> {
    pub bot: &'a str,
    pub channel: &'a str,
    pub trigger_message: Option<&'a str>,
    pub authorization: Authorization,
    /// The cards your message names as `#62` (spec §6.2), in order: the
    /// first whose bot this is becomes the run's card if it can.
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
/// §10.1), fixed as the card was when it started. [`spawn`] drives it once
/// the transaction is in.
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
        .write(daemon.now_ms(), move |tx| planned.start_in(tx))
        .await?;
    spawn(Arc::clone(daemon), Arc::clone(host), run.clone());
    Ok(run)
}

/// A run to start, with all it needs from outside the store decided first,
/// so it's made in the transaction that makes what starts it (a message, a
/// comment, an answer): all of it happens, or none. Drive the run with
/// [`spawn`] once that transaction commits.
pub struct Planned {
    id: String,
    bot: String,
    channel: String,
    trigger: Option<String>,
    authorization: Authorization,
    snapshot: String,
    budget: Option<RunBudget>,
    budget_tokens: i64,
    /// Interactive runs work in your checkout of the default project (spec
    /// §7.1); one that works a card, in the card's project.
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
            channel: req.channel.to_string(),
            trigger: req.trigger_message.map(ToString::to_string),
            authorization: req.authorization,
            snapshot: loaded.snapshot.clone(),
            budget,
            budget_tokens,
            default: host.local.default_project(),
            linked: host.local.projects(),
            named: req.cards.to_vec(),
            approved: req.approved,
            notice_id: daemon.ids.new_uuid().to_string(),
        })
    }

    /// Make the run in `tx`.
    pub fn start_in(&self, tx: &mut Tx<'_>) -> Result<Run, StoreError> {
        let (bot, channel) = (&self.bot, &self.channel);
        if let Some(id) = self.approved {
            approvals::answer(tx, id, &Resolution::yes_no(YesNo::Yes), "you")?;
        }
        // Decided with the run, so two messages naming the card at once
        // give it one run.
        let work = card_to_work(tx.conn(), &self.named, bot, &self.linked)?;
        let (project, card) = match &work {
            Some(CardWork::Works(card, project)) => (project.clone(), Some(card.number)),
            Some(CardWork::Cannot(..)) | None => (self.default.clone(), None),
        };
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
                mode: RunMode::Interactive,
                workspace,
                parent: None,
                trigger_message: self.trigger.as_deref(),
                config_snapshot: &self.snapshot,
                budget_tokens: self.budget_tokens,
                budget: self.budget.as_ref(),
                project: project.as_ref().map(|p| p.id.as_str()),
                workspace_path: project.as_ref().and_then(|p| p.path.to_str()),
                card,
                automation: None,
                at_commit: None,
                workflow: None,
            },
        )?;
        match work {
            Some(CardWork::Works(card, _)) => {
                let slug = forge_core::Slug::new(bot.as_str())
                    .map_err(|e| StoreError::Corrupt(format!("bot `{bot}`: {e}")))?;
                let what = cards::Started::Run {
                    number: run.number,
                    bot: &slug,
                };
                cards::started(tx, &card, what)?;
            }
            Some(CardWork::Cannot(number, why)) => {
                let text = format!(
                    "{bot} answers as run #{} without working on #{number} as its card: {why}.",
                    run.number
                );
                post_notice(tx, &self.notice_id, channel, &text, Some(&run.id))?;
            }
            None => {}
        }
        Ok(run)
    }
}

/// What a run does about the cards your message names (spec §6.2).
enum CardWork {
    /// It's the card's own run, in the card's linked project (`None` for
    /// the factory's own board).
    Works(Box<cards::Card>, Option<Project>),
    /// The card is the bot's but the run can't be its own: which, and why.
    Cannot(i64, String),
}

/// The card a run of `bot` would work if your message naming `named`
/// started it now, for the confirm line; starting decides it again.
pub async fn would_work(
    host: &FactoryHost,
    bot: &str,
    named: &[i64],
) -> Result<Option<u64>, StoreError> {
    if named.is_empty() {
        return Ok(None);
    }
    let (named, bot, linked) = (named.to_vec(), bot.to_string(), host.local.projects());
    let work = host
        .store
        .read(move |c| card_to_work(c, &named, &bot, &linked))
        .await?;
    Ok(match work {
        Some(CardWork::Works(card, _)) => u64::try_from(card.number).ok(),
        Some(CardWork::Cannot(..)) | None => None,
    })
}

/// The card a run of `bot` works, from the cards your message names: the
/// first whose bot is `bot`. `None` when no card named is `bot`'s: then
/// the cards are only what the run reads.
fn card_to_work(
    conn: &forge_store::Connection,
    named: &[i64],
    bot: &str,
    linked: &[Project],
) -> Result<Option<CardWork>, StoreError> {
    for &number in named {
        let Some(card) = cards::get(conn, number)? else {
            continue;
        };
        let theirs = matches!(&card.assignee, Some(Who::Bot(b)) if b.as_str() == bot);
        if !theirs {
            continue;
        }
        if let Some(why) = cards::not_workable(conn, &card)? {
            return Ok(Some(CardWork::Cannot(number, why)));
        }
        let Some(id) = card.project.clone() else {
            return Ok(Some(CardWork::Works(Box::new(card), None)));
        };
        return Ok(Some(match linked.iter().find(|p| p.id.as_str() == id) {
            Some(project) => CardWork::Works(Box::new(card), Some(project.clone())),
            None => CardWork::Cannot(
                number,
                format!("it's on `{id}`, which isn't linked on this Mac"),
            ),
        }));
    }
    Ok(None)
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
            let id2 = id.clone();
            let _ = host
                .write(daemon.now_ms(), move |tx| {
                    runs::set_status(tx, &id2, RunStatus::Failed, None, Some(&why))
                })
                .await;
        }
        host.untrack(&id, &control);
        if let Err(e) = run_ended(&daemon, &host, &id).await {
            tracing::error!(run = number, error = %e, "the runs its questions started go on");
        }
    });
}

/// Stop a run you cancel: a live one is told to stop and ends itself;
/// one that waits, or that nothing drives, is cancelled here, and so are
/// the runs its questions started.
pub async fn cancel(daemon: &Daemon, host: &FactoryHost, run: &Run) -> Result<Run, StoreError> {
    if run.status != RunStatus::Waiting && host.stop(&run.id, StopKind::Cancel) {
        return Ok(run.clone());
    }
    let id = run.id.clone();
    let cancelled = host
        .write(daemon.now_ms(), move |tx| {
            runs::set_status(tx, &id, RunStatus::Cancelled, None, None)
        })
        .await?;
    // A task just handed the run by an answer sees it has ended.
    host.stop(&run.id, StopKind::Cancel);
    run_ended(daemon, host, &run.id).await?;
    Ok(cancelled)
}

/// A run that has ended takes its browser, its own MCP servers (spec §11)
/// and the worktree made for it with it, and the runs its questions started (spec §5.5): none goes on
/// answering nobody. A run that only waits for you keeps them all.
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
        .await?;
    let Some((run, open)) = ended else {
        return Ok(());
    };
    daemon.browsers.close(run_id).await;
    daemon.mcp.stop_run(run_id).await;
    for child in open {
        match Box::pin(cancel(daemon, host, &child)).await {
            // It ended meanwhile.
            Ok(_) | Err(StoreError::Conflict(_)) => {}
            Err(e) => return Err(e),
        }
    }
    if run.as_ref().is_some_and(|run| run.workflow_run.is_some()) {
        daemon.workflows.notify_one();
    }
    if let Some(run) = &run {
        crate::setups::run_ended(daemon, host, run).await?;
    }
    // Last: a run that answered its question worked there too.
    if let Some(project) = run.and_then(|run| project_of(host, &run)) {
        let at = worktrees::of_run(daemon, host, run_id);
        worktrees::remove(daemon, &project.path, &at).await;
    }
    Ok(())
}

async fn drive(
    daemon: Arc<Daemon>,
    host: Arc<FactoryHost>,
    run: Run,
    control: Arc<RunControl>,
) -> Result<(), StoreError> {
    let Some(slots) = acquire_slots(&daemon, &host, &control).await else {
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
    let agent = match prepare(&daemon, &host, &run, &control, slots).await? {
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
            let run_id = run.id.clone();
            host.write(daemon.now_ms(), move |tx| {
                if let Some(n) = step {
                    steps::finish(tx, &run_id, n, StepStatus::Failed, Some("stopped"))?;
                }
                // One that waited when you cancelled it is cancelled already.
                let ended = |run: Run| run.status.is_terminal();
                if runs::get(tx.conn(), &run_id)?.is_some_and(ended) {
                    return Ok(());
                }
                runs::set_status(tx, &run_id, stopped_status(kind), None, None).map(drop)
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
    slots: Slots,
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

    let conversation = conversation(daemon, host, run, &loaded.factory, bot).await?;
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
/// checkout, or its snapshot, made now if it isn't there yet.
async fn workspace(
    daemon: &Daemon,
    host: &FactoryHost,
    run: &Run,
) -> Result<Option<Workspace>, String> {
    let Some(path) = run.workspace_path.as_deref() else {
        return Ok(None);
    };
    let (at, data) = (Path::new(path), &daemon.cfg.data_dir);
    let made = match run.workspace {
        WorkspaceKind::Snapshot => {
            let project = project_of(host, run).ok_or("its project isn't linked on this Mac")?;
            worktrees::snapshot(daemon, &project.path, run.at_commit.as_deref(), at).await?;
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

/// The run's conversation, as the run starts running: seeded from its
/// channel on its first start, read back from its journal after.
async fn conversation(
    daemon: &Daemon,
    host: &FactoryHost,
    run: &Run,
    factory: &Factory,
    bot: &Bot,
) -> Result<Vec<ChatMessage>, StoreError> {
    let run_id = run.id.clone();
    let stored = host
        .store
        .read(move |c| run_messages::list(c, &run_id))
        .await?;
    if stored.is_empty() {
        // What the bot reads of its channel (spec §6.2): in it, the recent
        // messages; asked there without being in it, only the one that
        // asked it. Your shell output stays out until you share it (§6.5).
        let (channel, trigger) = (run.channel.clone(), run.trigger_message.clone());
        let mut history = if factory.is_member(&run.bot, &run.channel) {
            host.store
                .read(move |c| messages::for_bots(c, &channel, context::HISTORY_LIMIT))
                .await?
        } else {
            host.store
                .read(move |c| asking(c, &channel, trigger.as_deref()))
                .await?
        };
        // A bot's request you approved is given fenced (below), and only
        // so: in the history too, it would read as the bot's plain words.
        if run.authorization == Authorization::YouApproved {
            history.retain(|m| Some(&m.id) != run.trigger_message.as_ref());
        }
        let you = daemon.me.handle();
        let seed = context::seed(
            factory,
            bot,
            Some(&run.channel),
            &history,
            Place::of(run.workspace, run.project.as_deref()),
            you.as_ref().map(forge_core::Slug::as_str),
        );
        // After what it reads: the cards your message names, as they are
        // now, journaled with the rest, so a resumed run reads what it
        // started from.
        let mut after = Vec::new();
        let trigger = run.trigger_message.clone();
        let named = host
            .store
            .read(move |c| named_cards(c, trigger.as_deref()))
            .await?;
        if let Some(text) = context::cards_named(&named, run.card) {
            after.push(ChatMessage::user(text));
        }
        // What it reads that taints it (spec §16.1), marked as it's given.
        let mut sources = trust::of_messages(&history);
        sources.extend(trust::of_cards(named.iter().map(|(card, _)| card)));
        // A bot's request you approved (spec §5.5): what it asks, fenced as
        // a bot's words.
        if run.authorization == Authorization::YouApproved {
            let trigger = run.trigger_message.clone();
            let asked = host
                .store
                .read(move |c| trigger.map(|id| messages::get(c, &id)).transpose())
                .await?
                .flatten();
            if let Some(m) = asked.filter(|m| m.author_kind == "bot") {
                after.push(ChatMessage::user(context::requested(&m.author, &m.text)));
                sources.extend(trust::of_messages([&m]));
            }
        }
        // Your answer in a bot's chat while its setup is open goes on with
        // the setup, told again (ADR 23).
        let setup = if run.authorization == Authorization::YouConfirmed {
            let r = run.clone();
            let open = host
                .store
                .read(move |c| crate::setups::open_for(c, &r))
                .await?;
            bot.config.setup.as_ref().filter(|_| open)
        } else {
            None
        };
        if let Some(setup) = setup {
            after.push(ChatMessage::user(context::setup_again(&setup.skill)));
        }
        let told = setup.is_some();
        // Its memories are found for the message that asked it.
        let secrets = redaction::for_factory(daemon, host).await;
        let (run_id, number, bot_id) = (run.id.clone(), run.number, run.bot.clone());
        let (trigger, mode) = (run.trigger_message.clone(), run.mode);
        let opening = host
            .write(daemon.now_ms(), move |tx| {
                let request = request(tx.conn(), trigger.as_deref())?;
                let mut opening = Opening::new(tx.conn(), seed, &bot_id, &request, mode, &secrets)?;
                for m in after {
                    opening.push(m);
                }
                opening.read(sources);
                for m in opening.messages() {
                    journal::append(tx, &run_id, m)?;
                }
                opening.opened(tx, &run_id, number)?;
                if told {
                    forge_store::setups::told(tx, &bot_id, &run_id)?;
                }
                runs::set_status(tx, &run_id, RunStatus::Running, None, None)?;
                Ok(opening)
            })
            .await?;
        return Ok(opening.into_messages());
    }
    let run_id = run.id.clone();
    host.write(daemon.now_ms(), move |tx| {
        runs::set_status(tx, &run_id, RunStatus::Running, None, None)
    })
    .await?;
    stored.iter().map(journal::to_chat).collect()
}

/// What a run said last, if it said anything.
pub fn last_words(
    conn: &forge_store::Connection,
    run_id: &str,
) -> Result<Option<String>, StoreError> {
    agent::last_reply(conn, run_id)
}

/// The text of the message that started a run, if one did: what its
/// memories are searched by.
fn request(conn: &forge_store::Connection, trigger: Option<&str>) -> Result<String, StoreError> {
    Ok(trigger
        .map(|id| messages::get(conn, id))
        .transpose()?
        .flatten()
        .map(|m| m.text)
        .unwrap_or_default())
}

/// The cards the message that started a run names as `#62`, each with
/// who wrote its title and description: only a message you typed for bots
/// to read names cards (spec §6.2), not shell output or a bot's words.
fn named_cards(
    conn: &forge_store::Connection,
    trigger: Option<&str>,
) -> Result<Vec<(cards::Card, cards::Authors)>, StoreError> {
    let Some(message) = trigger
        .map(|id| messages::get(conn, id))
        .transpose()?
        .flatten()
    else {
        return Ok(Vec::new());
    };
    if message.author_kind != "you" || message.visibility != Visibility::All {
        return Ok(Vec::new());
    }
    let mut named = Vec::new();
    for number in forge_core::chat::card_refs(&message.text) {
        if let Some(card) = cards::get(conn, number)? {
            named.push((card, cards::authors(conn, number)?));
        }
    }
    Ok(named)
}

/// The message that asked a bot in a channel it isn't in, if it was posted
/// there for bots to read.
fn asking(
    conn: &forge_store::Connection,
    channel: &str,
    trigger: Option<&str>,
) -> Result<Vec<messages::Message>, StoreError> {
    let Some(id) = trigger else {
        return Ok(Vec::new());
    };
    Ok(messages::get(conn, id)?
        .filter(|m| m.channel == channel && m.visibility == Visibility::All)
        .into_iter()
        .collect())
}

/// A run's place among those running at once: in all of forged, and in
/// its factory.
pub type Slots = (OwnedSemaphorePermit, OwnedSemaphorePermit);

/// Wait for a global and a factory slot, unless the run is stopped first.
async fn acquire_slots(daemon: &Daemon, host: &FactoryHost, control: &RunControl) -> Option<Slots> {
    let both = async {
        let global = Arc::clone(&daemon.run_slots).acquire_owned().await.ok()?;
        let local = Arc::clone(&host.slots).acquire_owned().await.ok()?;
        Some((global, local))
    };
    tokio::select! {
        () = control.token.cancelled() => None,
        permits = both => permits,
    }
}

/// Fail the run (and its step, if one started), and say so in its channel.
async fn fail(
    daemon: &Daemon,
    host: &FactoryHost,
    run: &Run,
    step: Option<i64>,
    why: &str,
) -> Result<(), StoreError> {
    let (run_id, channel, why) = (run.id.clone(), run.channel.clone(), why.to_string());
    let notice_id = daemon.ids.new_uuid().to_string();
    let number = run.number;
    host.write(daemon.now_ms(), move |tx| {
        if let Some(n) = step {
            steps::finish(tx, &run_id, n, StepStatus::Failed, Some(&why))?;
        }
        runs::set_status(tx, &run_id, RunStatus::Failed, None, Some(&why))?;
        let text = format!("run #{number} failed: {why}");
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
    let run_id = run.id.clone();
    host.write(daemon.now_ms(), move |tx| {
        // Already ended (a cancel can reach the store first): nothing to do.
        match runs::get(tx.conn(), &run_id)? {
            Some(r) if !r.status.is_terminal() => {
                runs::set_status(tx, &run_id, RunStatus::Cancelled, None, None).map(drop)
            }
            _ => Ok(()),
        }
    })
    .await?;
    Ok(())
}

fn stopped_status(kind: StopKind) -> RunStatus {
    match kind {
        StopKind::Cancel => RunStatus::Cancelled,
        StopKind::Suspend => RunStatus::Suspended,
    }
}
