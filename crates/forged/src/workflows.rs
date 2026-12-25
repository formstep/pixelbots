//! Workflow runs (spec §9.2): forged starts each step in turn, in the
//! worktree the run works in, and decides what comes next from the run's
//! attempts ([`Workflow::next`]), never from a bot's word. A step that
//! fails its attempts pauses the run and asks you in its channel.
//!
//! Nothing here keeps state of its own: a run's attempts in the store are
//! where it is, so a forged that stopped goes on where they say. Each look
//! ends the attempt whose run has ended and starts the next in one
//! transaction, so no step starts twice.

mod check;
mod control;
pub mod gate;
mod work;

pub use control::{Control, YOU_PAUSED, control};

use crate::board::{self, Starter};
use crate::context::{self, Failed, Place, said};
use crate::daemon::Daemon;
use crate::host::{FactoryHost, Loaded, post_notice};
use crate::runs::{self, opening::Opening};
use crate::{git, worktrees};
use forge_core::Slug;
use forge_core::authz::Authorization;
use forge_core::chat;
use forge_core::config::{Bot, Factory};
use forge_core::redact::Redactor;
use forge_core::run::{RunMode, RunStatus, WorkspaceKind};
use forge_core::workflow::{
    AttemptStatus, Check, Does, Input, Next, Step, System, Workflow, WorkflowStatus, Workspace,
};
use forge_llm::ChatMessage;
use forge_store::runs::{NewRun, Run};
use forge_store::workflow_runs::{self, Attempt, Ended, NewWorkflowRun, WorkflowRun, Worktree};
use forge_store::{StoreError, Tx, cards, snapshots};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

/// Go on with every factory's workflow runs, again and again, until forged
/// stops: when a step's run ends or a workflow run starts, and every look
/// besides, which takes up where a forged that stopped left off.
pub async fn keep_going(daemon: Arc<Daemon>) {
    let mut ticks = tokio::time::interval(daemon.cfg.here.looks_every);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    while !daemon.is_draining() {
        tokio::select! {
            _ = ticks.tick() => {}
            () = daemon.workflows.notified() => {}
        }
        for host in daemon.hosts() {
            if let Err(e) = go_on(&daemon, &host).await {
                tracing::error!(factory = %host.id, error = %e, "workflow runs can't go on");
            }
        }
    }
}

/// What starts a workflow run.
#[derive(Debug, Clone)]
pub struct Begin {
    pub workflow: Slug,
    /// The linked project it works on.
    pub project: Option<Slug>,
    /// The commit its branch starts from; the project's newest if none.
    pub commit: Option<String>,
    /// Where it tells and asks you, if it's about no card: on that then.
    pub channel: String,
    pub card: Option<i64>,
    /// The pull request it starts from, for a workflow that starts from
    /// one: only a routine on one gives it.
    pub pull_request: Option<u64>,
    pub authorization: Authorization,
    /// The chain it's in, as its root's id and its depth: a run's, whose
    /// bot's card started it (ADR 15), or that did what started a
    /// routine; its own when `None`.
    pub chain: Option<(String, i64)>,
    /// What a routine that starts it was told happened.
    pub told: Option<Told>,
}

/// What happened, as the routine that starts a workflow run was told
/// it, and each of its steps is told too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Told {
    pub routine: String,
    /// In Forge's words.
    pub what: String,
    /// What others wrote of it, fenced as theirs.
    pub given: Option<String>,
    /// Why reading that taints each step's run.
    pub sources: Vec<String>,
}

/// Why a workflow run didn't start.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("{0}")]
    Refused(String),
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Start a run of `begin.workflow`, as the factory says it now, from the
/// commit `begin.commit` names, found now.
pub async fn start(
    daemon: &Daemon,
    host: &FactoryHost,
    mut begin: Begin,
) -> Result<WorkflowRun, StartError> {
    let starting = Starting::of(daemon, host).map_err(StartError::Refused)?;
    let project = begin
        .project
        .as_ref()
        .and_then(|p| runs::linked(host, p.as_str()));
    if let (Some(commit), Some(project)) = (begin.commit.as_deref(), project) {
        let env = worktrees::git_env(daemon, &project.path).await;
        let sha = git::worktree::commit_of(&project.path, &env, commit).await;
        begin.commit = Some(sha.map_err(StartError::Refused)?);
    }
    let started = host
        .write(daemon.now_ms(), move |tx| Ok(starting.begin(tx, &begin)))
        .await??;
    daemon.workflows.notify_one();
    Ok(started)
}

/// What starting a workflow run reads first, so that a transaction (a
/// card's, a routine's) can start one.
#[derive(Debug)]
pub struct Starting {
    loaded: Arc<Loaded>,
    /// The ids of the projects linked on this Mac.
    linked: Vec<String>,
    /// Where workflow runs' worktrees go.
    worktrees: PathBuf,
    ids: Arc<dyn forge_core::IdGen>,
}

impl Starting {
    /// As `host` is now; why not, if its factory can't be read.
    pub fn of(daemon: &Daemon, host: &FactoryHost) -> Result<Self, String> {
        Ok(Self::with(daemon, host, host.loaded()?))
    }

    /// As `host` is now, its factory as `loaded` says.
    pub fn with(daemon: &Daemon, host: &FactoryHost, loaded: Arc<Loaded>) -> Self {
        let linked = host.local.projects().into_iter();
        Self {
            loaded,
            linked: linked.map(|p| p.id.as_str().to_owned()).collect(),
            worktrees: worktrees::folder(daemon, host),
            ids: Arc::clone(&daemon.ids),
        }
    }

    /// Start a run of `begin.workflow` in `tx`, or say why not, writing
    /// nothing. Its worktree, if it works in a branch, is made at the
    /// first look ([`work::prepare`]), from `begin.commit` or the
    /// project's newest commit then.
    pub fn begin(&self, tx: &mut Tx<'_>, begin: &Begin) -> Result<WorkflowRun, StartError> {
        let factory = &self.loaded.factory;
        let id = begin.workflow.as_str();
        let refused = |why: String| Err(StartError::Refused(why));
        let Some(workflow) = factory.workflows.get(&begin.workflow) else {
            return refused(format!("there's no workflow `{id}` in workflows/"));
        };
        // A card's work talks on the card, whoever starts it.
        let channel = match begin.card {
            Some(card) => chat::Place::Card(card).to_string(),
            None if factory.channel(&begin.channel).is_none() => {
                return refused(format!("there's no channel #{}", begin.channel));
            }
            None => begin.channel.clone(),
        };
        if let Some(why) = input_refused(tx.conn(), workflow, begin)? {
            return refused(why);
        }
        let in_branch = match (&begin.project, workflow.workspace) {
            (Some(p), _) if !self.linked.iter().any(|l| l == p.as_str()) => {
                return refused(format!("`{p}` isn't linked on this Mac"));
            }
            (None, Workspace::Branch) => {
                return refused(format!(
                    "`{id}` works in a branch of a project: name the project"
                ));
            }
            (Some(_), workspace) => workspace == Workspace::Branch,
            (None, Workspace::Nothing) => false,
        };
        let run_id = self.ids.new_uuid().to_string();
        let number = workflow_runs::number(tx)?;
        let path = self.worktrees.join(&run_id).to_string_lossy().into_owned();
        let branch = format!("forge/{id}-{number}");
        let budget = workflow
            .budget_tokens
            .unwrap_or_else(|| default_budget(factory, workflow));
        let inputs = json!({
            "commit": begin.commit,
            "card": begin.card,
            "pull_request": begin.pull_request,
            "told": begin.told,
        });
        let new = NewWorkflowRun {
            id: &run_id,
            number,
            workflow: id,
            version: workflow.version,
            config_snapshot: &self.loaded.snapshot,
            inputs: &inputs,
            channel: &channel,
            project: begin.project.as_ref().map(Slug::as_str),
            card: begin.card,
            worktree: in_branch.then_some(Worktree {
                path: &path,
                branch: &branch,
            }),
            authorization: begin.authorization,
            chain: begin
                .chain
                .as_ref()
                .map(|(root, depth)| (root.as_str(), *depth)),
            budget_tokens: i64::try_from(budget).unwrap_or(i64::MAX),
            routine: begin.told.as_ref().map(|t| t.routine.as_str()),
        };
        Ok(workflow_runs::insert(tx, new)?)
    }
}

/// Why `begin` can't start `workflow` from what it gives: a pull request
/// for one that starts from one, and only then; never an incident, as
/// Forge opens none yet; and a card as [`card_refused`] says.
fn input_refused(
    conn: &forge_store::Connection,
    workflow: &Workflow,
    begin: &Begin,
) -> Result<Option<String>, StoreError> {
    let id = workflow.id.as_str();
    let takes_pull = workflow.input == Input::PullRequest;
    let why = match (takes_pull, begin.pull_request) {
        (true, None) => {
            format!("`{id}` starts from a pull request, which only a routine on one gives")
        }
        (false, Some(_)) => format!("`{id}` doesn't start from a pull request"),
        _ if workflow.input == Input::Incident => {
            format!("`{id}` starts from an incident, and Forge opens none yet")
        }
        _ => return card_refused(conn, workflow, begin),
    };
    Ok(Some(why))
}

/// Why `begin` can't start `workflow` with the card it names, or without
/// one: a workflow for cards starts from one card, on the board of the
/// project it works on, that can be worked now; any other starts from
/// none.
fn card_refused(
    conn: &forge_store::Connection,
    workflow: &Workflow,
    begin: &Begin,
) -> Result<Option<String>, StoreError> {
    let id = workflow.id.as_str();
    let number = match (workflow.input == Input::Card, begin.card) {
        (true, Some(number)) => number,
        (false, None) => return Ok(None),
        (true, None) => return Ok(Some(format!("`{id}` starts from a card: name one"))),
        (false, Some(_)) => return Ok(Some(format!("`{id}` doesn't start from a card"))),
    };
    let Some(card) = cards::get(conn, number)? else {
        return Ok(Some(format!("there's no card #{number}")));
    };
    let board = |project: Option<&str>| {
        project.map_or_else(
            || "the factory's own board".into(),
            |p| format!("`{p}`'s board"),
        )
    };
    let on = begin.project.as_ref().map(Slug::as_str);
    if card.project.as_deref() != on {
        let (is, not) = (board(card.project.as_deref()), board(on));
        return Ok(Some(format!("card #{number} is on {is}, not {not}")));
    }
    let why = cards::not_workable(conn, &card)?;
    Ok(why.map(|why| format!("card #{number} can't be worked now: {why}")))
}

/// A workflow's budget when its file gives none: a run's for each step.
fn default_budget(factory: &Factory, workflow: &Workflow) -> u64 {
    let steps = u64::try_from(workflow.steps.len()).unwrap_or(u64::MAX);
    factory.forge.budgets.run_tokens.saturating_mul(steps)
}

/// Go on with `host`'s running workflow runs: end each attempt whose run
/// has ended, and start what comes next.
pub async fn go_on(daemon: &Arc<Daemon>, host: &Arc<FactoryHost>) -> Result<(), StoreError> {
    let running = host
        .store
        .read(|c| workflow_runs::with_status(c, WorkflowStatus::Running))
        .await?;
    if running.is_empty() {
        return Ok(());
    }
    // A factory that can't be read now starts no step; its runs wait.
    let Ok(loaded) = host.loaded() else {
        return Ok(());
    };
    let prepared = work::prepare(daemon, host, &running).await?;
    // A commit this look records lands at the next, which comes at once.
    let again = !prepared.written.is_empty();
    let secrets = crate::redaction::for_factory(daemon, host).await;
    let engine = Engine {
        loaded,
        follows: Starter::new(daemon, host, secrets.clone()).ok(),
        secrets,
        you: daemon.me.handle(),
        ids: Arc::clone(&daemon.ids),
        prepared,
        checking: check::under_way(daemon).keys().cloned().collect(),
    };
    let begun = host
        .write(daemon.now_ms(), move |tx| {
            let mut begun = Vec::new();
            for run in workflow_runs::with_status(tx.conn(), WorkflowStatus::Running)? {
                begun.extend(engine.step(tx, &run)?);
            }
            Ok(begun)
        })
        .await?;
    if again {
        daemon.workflows.notify_one();
    }
    for begun in begun {
        match begun {
            Begun::Run(run) => runs::spawn(Arc::clone(daemon), Arc::clone(host), run),
            Begun::Check(job) => check::spawn(daemon, host, job),
            Begun::Follows(work) => board::drive(daemon, host, work.run().into_iter().collect()),
        }
    }
    Ok(())
}

/// What a look starts in a workflow run.
enum Begun {
    /// A bot step's run.
    Run(Run),
    Check(check::Job),
    /// What follows on its card, now that it has gone through.
    Follows(board::Work),
}

/// What a look at the workflow runs works from.
struct Engine {
    loaded: Arc<Loaded>,
    secrets: Redactor,
    you: Option<Slug>,
    ids: Arc<dyn forge_core::IdGen>,
    /// What was done in the runs' worktrees before the look.
    prepared: work::Prepared,
    /// What starts what follows on a card.
    follows: Option<Starter>,
    /// The workflow runs with a check under way.
    checking: HashSet<String>,
}

impl Engine {
    /// Take `run` a step on, if it can go one: what it starts, if it starts
    /// something.
    fn step(&self, tx: &mut Tx<'_>, run: &WorkflowRun) -> Result<Option<Begun>, StoreError> {
        let workflow = match definition(tx.conn(), run)? {
            Ok(workflow) => workflow,
            Err(why) => return self.pause(tx, run, &why).map(|()| None),
        };
        if let Some(why) = self.prepared.unlanded.get(&run.id) {
            return self.pause(tx, run, why).map(|()| None);
        }
        // No step starts before its worktree is made.
        if run.worktree_path.is_some() && run.base_sha.is_none() {
            return match self.prepared.unmade.get(&run.id) {
                Some(why) => self.pause(tx, run, why).map(|()| None),
                None => Ok(None),
            };
        }
        let mut attempts = workflow_runs::attempts(tx.conn(), &run.id)?;
        let settled = match attempts.last() {
            Some(last) => self.settle(tx, run, last)?,
            None => Settled::Open,
        };
        match settled {
            Settled::Open => {}
            Settled::Ended => attempts = workflow_runs::attempts(tx.conn(), &run.id)?,
            // Its branch takes the commit before the run goes on: at the
            // next look, the same way as after a stopped forged.
            Settled::Committed => return Ok(None),
            Settled::Unwritten(why) => return self.pause(tx, run, &why).map(|()| None),
            // A check a stopped forged cut off runs again, as the same
            // attempt.
            Settled::CutOff { key, attempt } => {
                let Some(step) = workflow.step(&key) else {
                    let why = format!("the workflow has no step `{key}` now");
                    return self.pause(tx, run, &why).map(|()| None);
                };
                let job = self.check_job(tx, run, step, attempt)?;
                return Ok(job.map(Begun::Check));
            }
        }
        let tried: Vec<_> = attempts.iter().map(Attempt::tried).collect();
        match workflow.next(&tried, run.round) {
            Next::Wait => Ok(None),
            Next::Pause(why) => self.pause(tx, run, &why).map(|()| None),
            Next::Done => {
                workflow_runs::set_status(tx, &run.id, WorkflowStatus::Completed, None)?;
                let text = format!("workflow `{}` #{} is done.", run.workflow, run.number);
                self.say(tx, run, &text)?;
                let (Some(starter), Some(card)) = (&self.follows, run.card) else {
                    return Ok(None);
                };
                let follows = starter.after_work(tx, card, board::Ended::Workflow(run))?;
                Ok(follows.map(Begun::Follows))
            }
            Next::Start { step, attempt } => {
                self.begin(tx, run, &workflow, step, attempt, &attempts)
            }
        }
    }

    /// Begin attempt `attempt` at `step`; `attempts` are the run's so far.
    fn begin(
        &self,
        tx: &mut Tx<'_>,
        run: &WorkflowRun,
        workflow: &Workflow,
        step: &Step,
        attempt: u32,
        attempts: &[Attempt],
    ) -> Result<Option<Begun>, StoreError> {
        match &step.does {
            Does::Bot { .. } => {
                let run = self.begin_bot(tx, run, workflow, step, attempt, attempts)?;
                Ok(run.map(Begun::Run))
            }
            Does::Check { .. } => {
                let job = self.check_job(tx, run, step, attempt)?;
                if job.is_some() {
                    workflow_runs::start_attempt(tx, run, step.key.as_str(), attempt, None)?;
                }
                Ok(job.map(Begun::Check))
            }
            Does::System(System::Approve) => {
                gate::ask(tx, &*self.ids, run, step.key.as_str(), attempt, attempts)?;
                Ok(None)
            }
            Does::System(_) => {
                let key = &step.key;
                let why = format!("forged can't do step `{key}` yet: system steps aren't built");
                self.pause(tx, run, &why).map(|()| None)
            }
        }
    }

    /// The job that checks attempt `attempt` at the check step `step`. If
    /// forged can't run the check, the run is paused and there's none.
    fn check_job(
        &self,
        tx: &mut Tx<'_>,
        run: &WorkflowRun,
        step: &Step,
        attempt: u32,
    ) -> Result<Option<check::Job>, StoreError> {
        let key = step.key.as_str();
        let Does::Check {
            check:
                check @ (Check::Tests { .. } | Check::GlossaryLint | Check::RegressionProof { .. }),
            ..
        } = &step.does
        else {
            let why = format!(
                "forged can't run step `{key}`'s check yet: only `tests`, `glossary_lint` and \
                 `regression_proof` are built"
            );
            return self.pause(tx, run, &why).map(|()| None);
        };
        if run.worktree_path.is_none() {
            let why = format!("step `{key}` checks the run's branch, and the run has none");
            return self.pause(tx, run, &why).map(|()| None);
        }
        Ok(Some(check::Job {
            run: run.clone(),
            key: key.to_string(),
            attempt,
            check: check.clone(),
            needs: step.needs.iter().map(ToString::to_string).collect(),
        }))
    }

    /// Begin attempt `attempt` at the bot step `step`.
    fn begin_bot(
        &self,
        tx: &mut Tx<'_>,
        run: &WorkflowRun,
        workflow: &Workflow,
        step: &Step,
        attempt: u32,
        attempts: &[Attempt],
    ) -> Result<Option<Run>, StoreError> {
        let ready = match self.ready(tx, run, workflow, step)? {
            Ok(ready) => ready,
            Err(why) => return self.pause(tx, run, &why).map(|()| None),
        };
        let factory = &self.loaded.factory;
        let (mut budget, tokens) = runs::budgets_for(factory, ready.bot.as_str());
        let tokens = tokens.min(ready.left);
        if let Some(budget) = &mut budget {
            let most = u64::try_from(tokens).unwrap_or_default();
            budget.limits.tokens = budget.limits.tokens.min(most);
            budget.allotment.tokens = budget.allotment.tokens.min(most);
        }
        let opening = self.opening(tx, run, step, attempt, attempts, &ready)?;
        let run_id = self.ids.new_uuid().to_string();
        let new = NewRun {
            id: &run_id,
            bot: ready.bot.as_str(),
            channel: &run.channel,
            authorization: Authorization::Workflow,
            mode: RunMode::WorkflowStep,
            workspace: ready.workspace,
            parent: None,
            trigger_message: None,
            config_snapshot: &self.loaded.snapshot,
            budget_tokens: tokens,
            budget: budget.as_ref(),
            project: run.project.as_deref(),
            workspace_path: run.worktree_path.as_deref(),
            card: run.card,
            routine: None,
            at_commit: None,
            workflow: Some(run),
        };
        let started = runs::queue(tx, new, opening.messages())?;
        opening.opened(tx, &started.id, started.number)?;
        workflow_runs::start_attempt(tx, run, step.key.as_str(), attempt, Some(&started.id))?;
        Ok(Some(started))
    }

    /// What a run of `step` starts from, or why it can't start.
    fn ready<'w>(
        &'w self,
        tx: &Tx<'_>,
        run: &WorkflowRun,
        workflow: &Workflow,
        step: &'w Step,
    ) -> Result<Result<Ready<'w>, String>, StoreError> {
        let key = &step.key;
        let Does::Bot {
            bot, instruction, ..
        } = &step.does
        else {
            return Ok(Err(format!("step `{key}` isn't a bot step")));
        };
        let Some(config) = self.loaded.factory.bots.get(bot) else {
            return Ok(Err(format!(
                "step `{key}` names `{bot}`, which isn't a bot now"
            )));
        };
        // Forged commits a step's work on the branch, and the sandbox is
        // what keeps a bot's commands from your repository (ADR 14).
        let sandboxed = config
            .config
            .permissions
            .sandbox
            .holds(RunMode::WorkflowStep);
        if workflow.workspace == Workspace::Branch && !sandboxed {
            return Ok(Err(format!(
                "`{bot}` runs its commands unsandboxed (sandbox = \"never\"), and a workflow's \
                 branch is only for sandboxed bots"
            )));
        }
        let used = workflow_runs::tokens_used(tx.conn(), &run.id)?;
        let left = run.budget_tokens - used;
        if left <= 0 {
            let most = run.budget_tokens;
            return Ok(Err(format!(
                "its steps used {used} tokens, all of its {most} (`budget_tokens`)"
            )));
        }
        let workspace = match workflow.workspace {
            Workspace::Branch if run.worktree_path.is_some() => WorkspaceKind::Branch,
            _ => WorkspaceKind::None,
        };
        let told = match told(&run.inputs) {
            Ok(told) => told,
            Err(why) => return Ok(Err(why)),
        };
        Ok(Ok(Ready {
            bot,
            instruction,
            config,
            left,
            workspace,
            told,
        }))
    }

    /// The messages attempt `attempt` at `step` starts from.
    fn opening(
        &self,
        tx: &Tx<'_>,
        run: &WorkflowRun,
        step: &Step,
        attempt: u32,
        attempts: &[Attempt],
        ready: &Ready<'_>,
    ) -> Result<Opening, StoreError> {
        let place = Place::of(ready.workspace, run.project.as_deref());
        let you = self.you.as_ref().map(Slug::as_str);
        let seed = context::seed(&self.loaded.factory, ready.config, None, &[], place, you);
        let (bot, mode) = (ready.bot.as_str(), RunMode::WorkflowStep);
        let mut opening =
            Opening::new(tx.conn(), seed, bot, ready.instruction, mode, &self.secrets)?;
        let before = said_before(tx, step, attempts)?;
        let failed = attempts
            .last()
            .filter(|a| a.status == AttemptStatus::Failed)
            .and_then(|a| {
                let why = a.error.as_deref()?;
                Some(if a.step == step.key.as_str() {
                    Failed::Here(why)
                } else {
                    Failed::Check {
                        key: &a.step,
                        said: why,
                    }
                })
            });
        if let Some(Failed::Check { key, .. }) = failed {
            let read =
                format!("what the check `{key}`'s commands said, which the bots' code wrote");
            opening.read(vec![read]);
        }
        // The card as it is now, each field fenced by who wrote it, and what
        // was said on it but by this run's own steps.
        let card = run
            .card
            .map(|n| cards::get(tx.conn(), n))
            .transpose()?
            .flatten();
        let given = match &card {
            Some(card) => {
                opening.read(runs::trust::of_cards([card]));
                let authors = cards::authors(tx.conn(), card.number)?;
                let mut given = context::card_given(card, &authors);
                let said = said::on_card(tx.conn(), card.number, Some(&run.id), None)?;
                if !said.text.is_empty() {
                    given.push_str("\n\n");
                    given.push_str(&said.text);
                }
                opening.read(said.sources);
                Some((card.number, given))
            }
            None => None,
        };
        // What the routine that started it was told, as it was told.
        if let Some(started) = &ready.told {
            opening.read(started.sources.clone());
        }
        let told = context::Step {
            workflow: &run.workflow,
            number: run.number,
            key: step.key.as_str(),
            attempt,
            channel: &run.channel,
            started: ready.told.as_ref(),
            card: given.as_ref().map(|(n, text)| (*n, text.as_str())),
            before: &before.said,
            failed,
            instruction: ready.instruction,
        };
        opening.push(ChatMessage::user(told.text()));
        opening.read(before.tainted);
        Ok(opening)
    }

    fn pause(&self, tx: &mut Tx<'_>, run: &WorkflowRun, why: &str) -> Result<(), StoreError> {
        pause(tx, &*self.ids, run, why)
    }

    fn say(&self, tx: &mut Tx<'_>, run: &WorkflowRun, text: &str) -> Result<(), StoreError> {
        say(tx, &*self.ids, run, text)
    }
}

/// A step's bot, ready to start.
struct Ready<'w> {
    bot: &'w Slug,
    instruction: &'w str,
    config: &'w Bot,
    /// The tokens the workflow run has left.
    left: i64,
    workspace: WorkspaceKind,
    /// What the routine that started the run was told.
    told: Option<Told>,
}

/// What the routine that started a run with `inputs` was told, if one
/// did; why not, if what it was told can't be read, rather than tell a
/// step less, and taint it less, than it was.
fn told(inputs: &Value) -> Result<Option<Told>, String> {
    let Some(told) = inputs.get("told").filter(|t| !t.is_null()) else {
        return Ok(None);
    };
    serde_json::from_value(told.clone())
        .map(Some)
        .map_err(|e| format!("what the routine that started it was told can't be read: {e}"))
}

impl Engine {
    /// End `last`, if it's under way and its run has ended. A step that
    /// works on a branch passes once its work is committed.
    fn settle(
        &self,
        tx: &mut Tx<'_>,
        run: &WorkflowRun,
        last: &Attempt,
    ) -> Result<Settled, StoreError> {
        if last.status != AttemptStatus::Running {
            return Ok(Settled::Open);
        }
        // A check's attempt has no run: it's under way, or was cut off.
        let Some(step_run) = last.run_id.as_deref() else {
            if self.checking.contains(&run.id) {
                return Ok(Settled::Open);
            }
            let (key, attempt) = (last.step.clone(), last.attempt);
            return Ok(Settled::CutOff { key, attempt });
        };
        let ended = forge_store::runs::get(tx.conn(), step_run)?;
        let Some(ended) = ended.filter(|r| r.status.is_terminal()) else {
            return Ok(Settled::Open);
        };
        let n = ended.number;
        let (outputs, why);
        let mut settled = Settled::Ended;
        let written = self.prepared.written.get(&run.id);
        let how = match (ended.status, written, &run.worktree_path) {
            // It completed after the commits were written: the next look's.
            (RunStatus::Completed, None, Some(_)) => return Ok(Settled::Open),
            (RunStatus::Completed, Some(Err(e)), _) => {
                why = format!("forged couldn't commit step `{}`'s work: {e}", last.step);
                settled = Settled::Unwritten(why.clone());
                Ended::Failed(&why)
            }
            (RunStatus::Completed, written, _) => {
                let said = runs::last_words(tx.conn(), &ended.id)?;
                let work = written
                    .and_then(|w| w.as_ref().ok())
                    .and_then(Option::as_ref);
                let recorded = work::record(tx, &ended, work)?;
                if work.is_some() {
                    settled = Settled::Committed;
                }
                outputs = json!({ "summary": said, "run": n, "work": recorded });
                Ended::Passed(&outputs)
            }
            (RunStatus::Cancelled, ..) => {
                why = format!("run #{n} was stopped");
                Ended::Stopped(&why)
            }
            _ => {
                why = ended.error.unwrap_or_else(|| format!("run #{n} failed"));
                Ended::Failed(&why)
            }
        };
        workflow_runs::end_attempt(tx, run, &last.step, last.attempt, how)?;
        Ok(settled)
    }
}

/// What became of a step's attempt at a look.
enum Settled {
    /// It's under way, or its work isn't committed yet.
    Open,
    Ended,
    /// It passed, and its commit, written in its worktree, goes on its
    /// branch.
    Committed,
    /// It failed: its work couldn't be committed, which is no attempt's
    /// to mend, so the run waits for you.
    Unwritten(String),
    /// A check that was under way when forged stopped.
    CutOff {
        key: String,
        attempt: u32,
    },
}

/// Pause `run`, and say why in its channel.
fn pause(
    tx: &mut Tx<'_>,
    ids: &dyn forge_core::IdGen,
    run: &WorkflowRun,
    why: &str,
) -> Result<(), StoreError> {
    workflow_runs::set_status(tx, &run.id, WorkflowStatus::Paused, Some(why))?;
    let text = format!(
        "workflow `{}` #{} is paused and waits for you: {why}.",
        run.workflow, run.number
    );
    say(tx, ids, run, &text)
}

fn say(
    tx: &mut Tx<'_>,
    ids: &dyn forge_core::IdGen,
    run: &WorkflowRun,
    text: &str,
) -> Result<(), StoreError> {
    let id = ids.new_uuid().to_string();
    post_notice(tx, &id, &run.channel, text, None)
}

/// What the steps a step needs said when they last passed.
struct Before {
    /// By key.
    said: Vec<(String, String)>,
    /// What taints a run that reads it.
    tainted: Vec<String>,
}

/// What the steps `step` needs said when they last passed, by key, and
/// what taints a run that reads it: a step whose run read untrusted
/// content passes on what it read.
fn said_before(tx: &Tx<'_>, step: &Step, attempts: &[Attempt]) -> Result<Before, StoreError> {
    let (mut said, mut tainted) = (Vec::new(), Vec::new());
    for need in &step.needs {
        let passed = attempts
            .iter()
            .rev()
            .find(|a| a.step == need.as_str() && a.status == AttemptStatus::Passed);
        let Some(passed) = passed else { continue };
        let summary = passed
            .outputs
            .as_ref()
            .and_then(|o| o["summary"].as_str())
            .unwrap_or("(it said nothing)");
        said.push((need.to_string(), summary.to_string()));
        let run = passed.run_id.as_deref();
        if let Some(run) = run
            .map(|id| forge_store::runs::get(tx.conn(), id))
            .transpose()?
            .flatten()
            && run.tainted
        {
            tainted.push(format!(
                "what step `{need}` said, after its run read untrusted content"
            ));
        }
    }
    Ok(Before { said, tainted })
}

/// The workflow `run` runs, as it was when the run started: from the
/// factory it was started from, whatever its file says now; why not, if
/// that can't be read.
fn definition(
    conn: &forge_store::Connection,
    run: &WorkflowRun,
) -> Result<Result<Workflow, String>, StoreError> {
    let Some(body) = snapshots::get(conn, &run.config_snapshot)? else {
        return Ok(Err("the factory it started from isn't kept".into()));
    };
    let read = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|factory| factory.get("workflows")?.get(&run.workflow).cloned())
        .and_then(|workflow| serde_json::from_value::<Workflow>(workflow).ok());
    Ok(read.ok_or_else(|| {
        format!(
            "the workflow `{}` it started from can't be read",
            run.workflow
        )
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A run no routine started has nothing to tell; one whose telling
    /// can't be read can't go on as if it had none.
    #[test]
    fn what_a_routine_was_told_is_read_whole_or_not_at_all() {
        let none = json!({ "commit": null, "card": null });
        assert_eq!(told(&none), Ok(None));
        assert_eq!(told(&json!({ "told": null })), Ok(None));
        let whole = json!({ "told": { "routine": "heal", "what": "card #3 was made",
            "given": null, "sources": ["card #3, written after reading untrusted content"] } });
        let read = told(&whole).expect("read").expect("told");
        assert_eq!(
            read.sources,
            ["card #3, written after reading untrusted content"]
        );
        for bad in [
            json!({ "told": { "routine": "heal", "what": "card #3 was made" } }),
            json!({ "told": "card #3 was made" }),
        ] {
            let why = told(&bad).expect_err("unreadable");
            assert!(why.contains("can't be read"), "{why}");
        }
    }
}
