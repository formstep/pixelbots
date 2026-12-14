//! Driving runs (spec §7): wait for a slot, take a model turn, post the reply.
//!
//! Every step is journaled before and after it happens, so a daemon that dies
//! mid-turn leaves a step marked `unknown` and the run `interrupted`. A clean
//! shutdown stops runs at the step boundary as `suspended`.

use crate::context;
use crate::daemon::Daemon;
use crate::host::{FactoryHost, post_notice};
use crate::providers;
use forge_core::authz::Authorization;
use forge_core::run::{RunMode, RunStatus, StepStatus, WorkspaceKind};
use forge_llm::{Completion, LlmError};
use forge_proto::RunDelta;
use forge_store::messages::NewMessage;
use forge_store::runs::{NewRun, Run};
use forge_store::steps::NewStep;
use forge_store::{StoreError, messages, runs, steps};
use std::sync::{Arc, Mutex};
use tokio::sync::{OwnedSemaphorePermit, mpsc};
use tokio_util::sync::CancellationToken;

/// Why a live run was told to stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopKind {
    /// You cancelled it.
    Cancel,
    /// forged is shutting down cleanly; the run resumes on the next start.
    Suspend,
}

/// The handle the host keeps for each live run.
#[derive(Debug, Default)]
pub struct RunControl {
    token: CancellationToken,
    kind: Mutex<Option<StopKind>>,
}

impl RunControl {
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
}

/// A request to start a bot in a channel.
#[derive(Debug, Clone, Copy)]
pub struct Start<'a> {
    pub bot: &'a str,
    pub channel: &'a str,
    pub trigger_message: Option<&'a str>,
    pub authorization: Authorization,
}

/// Create a run from the factory's current config and start driving it.
pub async fn start(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    req: Start<'_>,
) -> Result<Run, StoreError> {
    let loaded = host.loaded().map_err(StoreError::Conflict)?;
    let budget = i64::try_from(loaded.factory.forge.budgets.run_tokens).unwrap_or(i64::MAX);
    let id = daemon.ids.new_uuid().to_string();
    let (bot, channel) = (req.bot.to_string(), req.channel.to_string());
    let trigger = req.trigger_message.map(ToString::to_string);
    let authorization = req.authorization;
    let snapshot = loaded.snapshot.clone();
    // Interactive runs work in your checkout of the default project (spec §7.1).
    let project = host.local.default_project();
    let workspace = if project.is_some() {
        WorkspaceKind::Checkout
    } else {
        WorkspaceKind::None
    };
    let run = host
        .write(daemon.now_ms(), move |tx| {
            runs::insert(
                tx,
                NewRun {
                    id: &id,
                    bot: &bot,
                    channel: &channel,
                    authorization,
                    mode: RunMode::Interactive,
                    workspace,
                    parent: None,
                    trigger_message: trigger.as_deref(),
                    config_snapshot: &snapshot,
                    budget_tokens: budget,
                    project: project.as_ref().map(|p| p.id.as_str()),
                    workspace_path: project.as_ref().and_then(|p| p.path.to_str()),
                },
            )
        })
        .await?;
    spawn(Arc::clone(daemon), Arc::clone(host), run.clone());
    Ok(run)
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
        let driving = tokio::spawn(drive(Arc::clone(&daemon), Arc::clone(&host), run, control));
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
        host.untrack(&id);
    });
}

/// How a model turn ended.
enum Turn {
    Done(Completion),
    Failed(LlmError),
    Stopped(StopKind),
}

async fn drive(
    daemon: Arc<Daemon>,
    host: Arc<FactoryHost>,
    run: Run,
    control: Arc<RunControl>,
) -> Result<(), StoreError> {
    let Some(_permits) = acquire_slots(&daemon, &host, &control).await else {
        return stop_before_start(&daemon, &host, &run, control.stop_kind()).await;
    };

    let loaded = match host.loaded() {
        Ok(l) => l,
        Err(why) => {
            return fail(
                &daemon,
                &host,
                &run,
                None,
                &format!("the factory can't be used: {why}"),
            )
            .await;
        }
    };
    let Some(bot) = loaded.factory.bots.get(run.bot.as_str()) else {
        let why = format!("the bot `{}` no longer exists in this factory", run.bot);
        return fail(&daemon, &host, &run, None, &why).await;
    };

    let channel = run.channel.clone();
    let history = host
        .store
        .read(move |c| messages::history(c, &channel, None, context::HISTORY_LIMIT))
        .await?;
    let request = context::request(&loaded.factory, bot, &history);
    let provider_name = context::provider_name(&loaded.factory, bot).to_string();

    let run_id = run.id.clone();
    let model = request.model.clone();
    let step = host
        .write(daemon.now_ms(), move |tx| {
            runs::set_status(tx, &run_id, RunStatus::Running, None, None)?;
            steps::start(
                tx,
                NewStep {
                    run_id: &run_id,
                    kind: "model_turn",
                    side_effect: false,
                    idempotency_key: None,
                    summary: Some(&model),
                },
            )
        })
        .await?;
    tracing::info!(run = run.number, bot = %run.bot, provider = %provider_name, "run started");

    let provider = match providers::build(&provider_name, &daemon.cfg) {
        Ok(p) => p,
        Err(e) => return fail(&daemon, &host, &run, Some(step), &e.to_string()).await,
    };
    let turn = stream_turn(&host, &run, provider.as_ref(), request, &control).await;

    match turn {
        Turn::Done(completion) => finish(&daemon, &host, &run, step, completion).await,
        Turn::Failed(e) => fail(&daemon, &host, &run, Some(step), &e.to_string()).await,
        Turn::Stopped(kind) => {
            let run_id = run.id.clone();
            host.write(daemon.now_ms(), move |tx| {
                steps::finish(tx, &run_id, step, StepStatus::Failed, Some("stopped"))?;
                runs::set_status(tx, &run_id, stopped_status(kind), None, None)
            })
            .await?;
            tracing::info!(run = run.number, ?kind, "run stopped");
            Ok(())
        }
    }
}

/// Wait for a global and a factory slot, unless the run is stopped first.
async fn acquire_slots(
    daemon: &Daemon,
    host: &FactoryHost,
    control: &RunControl,
) -> Option<(OwnedSemaphorePermit, OwnedSemaphorePermit)> {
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

/// Stream one model turn, forwarding deltas to subscribers as they arrive.
async fn stream_turn(
    host: &FactoryHost,
    run: &Run,
    provider: &dyn forge_llm::Provider,
    request: forge_llm::ChatRequest,
    control: &RunControl,
) -> Turn {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let forward = |text: String| {
        // No subscriber is fine: deltas are ephemeral; the reply is stored.
        let _ = host.deltas.send(RunDelta {
            factory: host.id.clone(),
            run: u64::try_from(run.number).unwrap_or_default(),
            run_id: run.id.clone(),
            bot: run.bot.clone(),
            channel: run.channel.clone(),
            text,
        });
    };
    let turn = provider.stream(request, tx);
    tokio::pin!(turn);
    loop {
        tokio::select! {
            biased;
            () = control.token.cancelled() => return Turn::Stopped(control.stop_kind()),
            Some(delta) = rx.recv() => forward(delta),
            result = &mut turn => {
                while let Ok(delta) = rx.try_recv() {
                    forward(delta);
                }
                return match result {
                    Ok(c) => Turn::Done(c),
                    Err(e) => Turn::Failed(e),
                };
            }
        }
    }
}

/// Post the reply and complete the run, all in one transaction.
async fn finish(
    daemon: &Daemon,
    host: &FactoryHost,
    run: &Run,
    step: i64,
    completion: Completion,
) -> Result<(), StoreError> {
    let (run_id, bot, channel) = (run.id.clone(), run.bot.clone(), run.channel.clone());
    let message_id = daemon.ids.new_uuid().to_string();
    let tokens_in = i64::try_from(completion.usage.input_tokens).unwrap_or(i64::MAX);
    let tokens_out = i64::try_from(completion.usage.output_tokens).unwrap_or(i64::MAX);
    host.write(daemon.now_ms(), move |tx| {
        let summary = format!("{} characters", completion.text.chars().count());
        steps::finish(tx, &run_id, step, StepStatus::Finished, Some(&summary))?;
        messages::insert(
            tx,
            NewMessage {
                id: &message_id,
                channel: &channel,
                author: &bot,
                author_kind: "bot",
                trust: "bot",
                text: completion.text.trim(),
                run_id: Some(&run_id),
            },
        )?;
        runs::add_usage(tx, &run_id, tokens_in, tokens_out)?;
        runs::set_status(tx, &run_id, RunStatus::Completed, None, None)
    })
    .await?;
    tracing::info!(run = run.number, tokens_in, tokens_out, "run completed");
    Ok(())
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
        // Still queued: it starts again by itself on the next daemon start.
        return Ok(());
    }
    let run_id = run.id.clone();
    host.write(daemon.now_ms(), move |tx| {
        runs::set_status(tx, &run_id, RunStatus::Cancelled, None, None)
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
