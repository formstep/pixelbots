//! Driving a run through its Claude Code session (ADR 0006).
//!
//! The session runs the model; each tool call it makes reaches the run here,
//! through `forged mcp` and the session's token, and takes the same path a
//! call always takes: journaled, decided, asked about, run, redacted. When
//! it must wait for you (an ask, a budget), the call is held open and the
//! run gives its slot back until you answer. If the session ends first
//! (forged stops), the next drive settles what it left (the answered call,
//! or one Forge stopped in the middle of) and resumes the session with a
//! note saying what happened.

mod limit;
mod resume;
mod starting;

use super::agent::{Agent, End, Settled};
use super::claude::{self, Event, Launch, Start, Surroundings};
use super::{StopKind, roll_calls};
use crate::board::{Ended as CardWork, Starter};
use crate::copies;
use crate::redaction;
use crate::requests;
use crate::sessions::{Link, SessionCall};
use crate::tools::Tool;
use crate::tools::questions::you::ALREADY_ASKED;
use forge_core::budget::Next;
use forge_core::chat::{Asked, Writer, asked};
use forge_core::conversation::{ChatMessage, ToolCall};
use forge_core::run::{RunMode, RunStatus, StepKind, StepStatus};
use forge_proto::{RunDelta, ToolCallResult, ToolInfo};
use forge_store::messages::{self, NewMessage};
use forge_store::runs::Run;
use forge_store::steps::{self, NewStep};
use forge_store::{StoreError, runs};
use limit::Limit;
pub use limit::{asking, said_resets};
use resume::resume_note;
use serde_json::Value;
use starting::Starting;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

/// How long a call waits for the model message that makes it: Claude Code
/// writes the message before it calls, but its output and its call come
/// by different ways.
const ANNOUNCED: Duration = Duration::from_secs(10);

/// A session and what it told so far, while one of its calls is taken.
struct Held<'a> {
    session: &'a mut super::codex::Session,
    calls: &'a mut Calls,
    seen: &'a mut Seen,
}

/// What a session told so far, kept while it runs.
#[derive(Default)]
struct Seen {
    /// Each model message's usage as last reported.
    usage: HashMap<String, claude::Usage>,
    /// The subscription's limit was reached, and when it resets.
    limit: Option<Limit>,
    /// It has said nothing yet.
    starting: Option<Starting>,
    /// The first event came and was checked.
    checked: bool,
    /// Calls the model made that the session hasn't made yet.
    announced: Vec<Announced>,
    /// The model turn's step, while it's open.
    turn: Option<i64>,
    /// The model message the turn is for.
    message: Option<String>,
    /// What that message says, if it makes no call: the run's last words,
    /// should the session end with it.
    last_words: String,
}

/// A call the model made, as its message said.
struct Announced {
    /// The model message that made it.
    message: String,
    /// The tool's name as Claude Code has it ([`claude::tool`]).
    name: String,
    input: Value,
}

/// What reading up to a call's model message came to.
enum Found {
    /// The message that made the call, if it came in time.
    Made(Option<String>),
    /// The session ended meanwhile, or the run must stop.
    Ended(End),
}

/// How a session ended.
enum Ended {
    /// So the run ends.
    Run(End),
    /// It ended while a call waited for your answer, and the answer came:
    /// drive the run again, which takes it to a new session.
    Again,
}

/// Where a session's tool calls arrive.
type Calls = mpsc::UnboundedReceiver<SessionCall>;

impl Agent {
    /// Drive the run: settle the calls a stopped session left, then run its
    /// session until it ends or the run must wait.
    pub(super) async fn drive(&mut self) -> Result<End, StoreError> {
        loop {
            while let Some((key, call)) = self.next_unanswered() {
                if self.control.is_stopped() {
                    return Ok(self.stopped(None));
                }
                if let Some(end) = self.check_budget(Next::ToolCall).await? {
                    return Ok(end);
                }
                match self.settle(key, call).await? {
                    Settled::Answered { .. } => {}
                    // Your answer starts the run again.
                    Settled::Asked => return Ok(End::Waiting),
                    Settled::Asking(child) => {
                        if let Some(end) = self.await_answer(&child).await? {
                            return Ok(end);
                        }
                    }
                }
            }
            if self.control.is_stopped() {
                return Ok(self.stopped(None));
            }
            if let Some(end) = self.check_budget(Next::ModelTurn).await? {
                return Ok(end);
            }
            match Box::pin(self.session()).await? {
                Ended::Run(end) => return Ok(end),
                Ended::Again => {}
            }
        }
    }

    fn stopped(&self, step: Option<i64>) -> End {
        End::Stopped {
            kind: self.control.stop_kind(),
            step,
        }
    }

    /// What the session is told first. Codex starts over on a resume, so
    /// it's told the task again.
    async fn opening(&mut self, start: &Start) -> Result<String, StoreError> {
        let codex = crate::models::codex(self.selected_model.as_deref());
        Ok(match start {
            Start::New(_) => self.seed_message(),
            Start::Resume(_) if codex => format!(
                "{}\n{}",
                self.seed_message(),
                resume_note(&self.unseen_results())
            ),
            Start::Resume(_) => {
                let note = resume_note(&self.unseen_results());
                self.journal(ChatMessage::user(note.clone())).await?;
                note
            }
        })
    }

    /// Start or resume the run's session and follow it to its end.
    async fn session(&mut self) -> Result<Ended, StoreError> {
        let start = self.start.clone();
        let model = self.model();
        let codex = crate::models::codex(model.as_deref());
        let message = self.opening(&start).await?;
        let mut seen = Seen {
            turn: Some(self.start_turn().await?),
            ..Seen::default()
        };

        let (sender, mut calls) = mpsc::unbounded_channel();
        let open = self
            .daemon
            .sessions
            .open(Link {
                run_id: self.run.id.clone(),
                calls: sender.clone(),
            })
            .map_err(|e| StoreError::Conflict(format!("a session can't be opened: {e}")))?;
        let dir = self.session_dir();
        let system = self.system_prompt() + &self.without_tools().await?;
        let login = self.daemon.login_env().await;
        let launch = Launch {
            surroundings: Surroundings {
                program: &self.program,
                dir: &dir,
                login: &login,
                extra_env: &self.daemon.cfg.session_env,
            },
            bridge: &self.daemon.cfg.bridge,
            socket: &self.daemon.cfg.socket,
            token: &open.token,
            start,
            system_prompt: &system,
            model: model.as_deref(),
            effort: self.loaded.factory.forge.defaults.effort,
            message: &message,
        };
        seen.starting = Some(Starting::now());
        let tools = if codex {
            self.tool_infos().await?
        } else {
            Vec::new()
        };
        let mut session = match super::codex::Session::start(&launch, sender, tools) {
            Ok(s) => s,
            Err(e) => {
                return Ok(Ended::Run(End::Failed {
                    step: seen.turn,
                    why: format!(
                        "{} can't be started ({}): {e}",
                        if codex { "Codex" } else { "Claude Code" },
                        self.program.display()
                    ),
                }));
            }
        };
        // Your answers to what this session asks go to it, from before it
        // can ask until it's gone.
        self.control.take_answers();
        let end = Box::pin(self.follow(&mut session, &mut calls, &mut seen)).await;
        if let Some(starting) = &seen.starting {
            self.never_ran(starting);
        }
        self.replies.session_ended();
        let stderr = session.end().await;
        drop(open);
        let given = self.control.close();
        let end = match end? {
            Some(end) => end,
            None => End::Failed {
                step: seen.turn,
                why: match stderr.filter(|s| !s.is_empty()) {
                    Some(said) => format!("Claude Code stopped without finishing: {said}"),
                    None => "Claude Code stopped without finishing".into(),
                },
            },
        };
        // The session ended while a call waited for a question's answer:
        // the run waits on for it without the session.
        if std::mem::take(&mut self.asking)
            && matches!(end, End::Waiting)
            && !self.control.is_stopped()
        {
            return Ok(Ended::Again);
        }
        // The session ended while a call waited for you, and your answer
        // was handed to it: nobody else will take the run on.
        if given && matches!(end, End::Waiting) && !self.control.is_stopped() {
            return Ok(match self.go_on().await? {
                Some(stopped) => Ended::Run(stopped),
                None => Ended::Again,
            });
        }
        Ok(Ended::Run(end))
    }

    /// Follow a session: its events and its tool calls. `None` when its
    /// output ended without a result.
    async fn follow(
        &mut self,
        session: &mut super::codex::Session,
        calls: &mut Calls,
        seen: &mut Seen,
    ) -> Result<Option<End>, StoreError> {
        loop {
            tokio::select! {
                biased;
                () = self.control.cancelled() => return Ok(Some(self.stopped(seen.turn))),
                event = session.next() => {
                    let Some(event) = event else { return Ok(None) };
                    if let Some(end) = self.on_event(event, seen).await? {
                        return Ok(Some(end));
                    }
                }
                Some(call) = calls.recv() => {
                    let mut held = Held { session, calls, seen };
                    if let Some(end) = Box::pin(self.session_call(call, &mut held)).await? {
                        return Ok(Some(end));
                    }
                }
                () = self.late(seen.starting.as_ref()) => {
                    // A roll call neither waits nor has you told of it.
                    if self.run.mode == RunMode::RollCall {
                        let why = "Claude Code was started and has said nothing".into();
                        return Ok(Some(End::Failed { step: seen.turn, why }));
                    }
                    self.not_starting(seen.starting.as_mut()).await?;
                }
            }
        }
    }

    async fn session_call(
        &mut self,
        call: SessionCall,
        held: &mut Held<'_>,
    ) -> Result<Option<End>, StoreError> {
        match call {
            SessionCall::List { reply } => {
                let _ = reply.send(self.tool_infos().await?);
                Ok(None)
            }
            SessionCall::Call {
                name,
                arguments,
                reply,
            } => {
                let message = match self.announced(held, &name, &arguments).await? {
                    Found::Made(message) => message,
                    Found::Ended(end) => return Ok(Some(end)),
                };
                // Claude Code says what it has before its first message; a
                // call before that isn't from a session Forge checked.
                if !held.seen.checked {
                    return Ok(Some(End::Failed {
                        step: held.seen.turn,
                        why: "Claude Code called a tool before saying what it has".into(),
                    }));
                }
                self.end_turn(held.seen).await?;
                self.take_call(held, name, arguments, message, reply).await
            }
        }
    }

    /// Read the session's output until the message that makes this call,
    /// so what the model said and spent is counted before the call is, and
    /// the call is known by its message.
    async fn announced(
        &mut self,
        held: &mut Held<'_>,
        name: &str,
        arguments: &Value,
    ) -> Result<Found, StoreError> {
        let full = claude::tool(name);
        let deadline = tokio::time::Instant::now() + ANNOUNCED;
        loop {
            if let Some(at) = held
                .seen
                .announced
                .iter()
                .position(|a| a.name == full && a.input == *arguments)
            {
                return Ok(Found::Made(Some(held.seen.announced.remove(at).message)));
            }
            tokio::select! {
                biased;
                () = self.control.cancelled() => {
                    return Ok(Found::Ended(self.stopped(held.seen.turn)));
                }
                event = tokio::time::timeout_at(deadline, held.session.next()) => match event {
                    // Taken as the latest message's; the session's end
                    // shows next.
                    Err(_) | Ok(None) => return Ok(Found::Made(held.seen.message.clone())),
                    Ok(Some(event)) => {
                        if let Some(end) = self.on_event(event, held.seen).await? {
                            return Ok(Found::Ended(end));
                        }
                    }
                },
            }
        }
    }

    /// A tool call from the session: journaled as the model's, then settled
    /// like any call. The tool-call budget is checked before it, and tokens
    /// and time before its result goes back, which starts the next model
    /// turn; at a budget or an ask, the call is held for your answer.
    async fn take_call(
        &mut self,
        held: &mut Held<'_>,
        name: String,
        arguments: Value,
        message: Option<String>,
        reply: oneshot::Sender<ToolCallResult>,
    ) -> Result<Option<End>, StoreError> {
        if let Some(end) = self.within_budget(held, Next::ToolCall).await? {
            return Ok(Some(end));
        }
        let id = format!("call_{}", self.conversation.len() + 1);
        let call = ToolCall {
            id: id.clone(),
            name,
            arguments: match arguments {
                Value::Null => "{}".into(),
                // Not JSON as the model wrote it; the tool refuses it.
                Value::String(raw) => raw,
                v => v.to_string(),
            },
            message,
        };
        self.journal(ChatMessage::assistant_calling("", vec![call]))
            .await?;
        // Every earlier call was settled before the session made this one.
        let Some((key, call)) = self.next_unanswered().filter(|(_, c)| c.id == id) else {
            return Err(StoreError::Corrupt(format!(
                "the call just journaled ({id}) isn't the first without a result"
            )));
        };
        let (text, ok, image) = loop {
            match self.settle(key.clone(), call.clone()).await? {
                Settled::Answered { text, ok, image } => break (text, ok, image),
                Settled::Asked => {
                    if let Some(end) = self.hold(held, None).await? {
                        return Ok(Some(end));
                    }
                }
                Settled::Asking(child) => {
                    if let Some(end) = self.hold(held, Some(&child)).await? {
                        return Ok(Some(end));
                    }
                }
            }
        };
        // The tokens the turn that made the call spent, all of them.
        if let Some(end) = self.read_ready(held).await? {
            return Ok(Some(end));
        }
        if let Some(end) = self.within_budget(held, Next::ModelTurn).await? {
            return Ok(Some(end));
        }
        // A session that's gone doesn't need it.
        let _ = reply.send(ToolCallResult {
            text,
            is_error: !ok,
            image,
        });
        Ok(None)
    }

    /// Check the budgets `next` needs; at one that ran out, hold the call
    /// until you answer, and check again with what you allowed.
    async fn within_budget(
        &mut self,
        held: &mut Held<'_>,
        next: Next,
    ) -> Result<Option<End>, StoreError> {
        loop {
            match self.check_budget(next).await? {
                None => return Ok(None),
                Some(End::Waiting) => {
                    if let Some(end) = self.hold(held, None).await? {
                        return Ok(Some(end));
                    }
                    self.reload_budget().await?;
                }
                Some(end) => return Ok(Some(end)),
            }
        }
    }

    /// Hold the session's call open until you answer, or until the run
    /// `question` started has ended, without a slot. The run waits on as
    /// before if forged stops or the session ends first, and your answer
    /// then takes it to a new session; for a question, it waits on for the
    /// answer without one.
    async fn hold(
        &mut self,
        held: &mut Held<'_>,
        question: Option<&str>,
    ) -> Result<Option<End>, StoreError> {
        let since = std::time::Instant::now();
        self.slots = None;
        self.asking = question.is_some();
        let ended = loop {
            tokio::select! {
                biased;
                () = self.control.cancelled() => {
                    break Some(match self.control.stop_kind() {
                        StopKind::Suspend => End::Waiting,
                        StopKind::Cancel => self.stopped(None),
                    });
                }
                answered = self.answer_for(question) => {
                    answered?;
                    break None;
                }
                event = held.session.next() => match event {
                    // It can't finish while its call is open: it's gone.
                    None | Some(Event::Done { .. }) => break Some(End::Waiting),
                    Some(event) => {
                        if let Some(end) = self.on_event(event, held.seen).await? {
                            break Some(end);
                        }
                    }
                },
                Some(other) = held.calls.recv() => self.while_held(other).await?,
            }
        };
        self.held += since.elapsed();
        if let Some(end) = ended {
            return Ok(Some(end));
        }
        self.asking = false;
        self.go_on().await
    }

    /// Your answer to the run's ask, or the end of the run its question
    /// started.
    async fn answer_for(&self, question: Option<&str>) -> Result<(), StoreError> {
        match question {
            None => {
                self.control.answer().await;
                Ok(())
            }
            Some(child) => self.answer_of(child).await,
        }
    }

    /// Wait, without a slot, for the run a question started to end; then
    /// take a slot again and go on.
    async fn await_answer(&mut self, child: &str) -> Result<Option<End>, StoreError> {
        let since = std::time::Instant::now();
        self.slots = None;
        let stopped = tokio::select! {
            biased;
            () = self.control.cancelled() => true,
            answered = self.answer_of(child) => {
                answered?;
                false
            }
        };
        self.held += since.elapsed();
        if stopped {
            return Ok(Some(match self.control.stop_kind() {
                StopKind::Suspend => End::Waiting,
                StopKind::Cancel => self.stopped(None),
            }));
        }
        self.go_on().await
    }

    /// Go on after your answer: take a slot again, and run.
    async fn go_on(&mut self) -> Result<Option<End>, StoreError> {
        let (daemon, host) = (&self.daemon, &self.host);
        let Some(slots) = super::slots::acquire(daemon, host, self.line, &self.control).await
        else {
            return Ok(Some(self.stopped(None)));
        };
        self.slots = Some(slots);
        let run_id = self.run.id.clone();
        self.host
            .write(self.daemon.now_ms(), move |tx| {
                runs::set_status(tx, &run_id, RunStatus::Running, None, None).map(drop)
            })
            .await?;
        Ok(None)
    }

    /// A request that comes while a call is held: the tools are listed,
    /// another call isn't run.
    async fn while_held(&self, call: SessionCall) -> Result<(), StoreError> {
        match call {
            SessionCall::List { reply } => {
                let _ = reply.send(self.tool_infos().await?);
            }
            SessionCall::Call { name, reply, .. } => {
                let asks = Tool::from_name(&name) == Some(Tool::AskYou);
                let text = if asks && self.waits_for_you().await? {
                    ALREADY_ASKED
                } else {
                    "Not run: another call of yours waits for an answer; make this one after it."
                };
                let _ = reply.send(ToolCallResult {
                    text: text.into(),
                    is_error: true,
                    image: None,
                });
            }
        }
        Ok(())
    }

    /// The budgets as stored: your answer at a budget extends them.
    async fn reload_budget(&mut self) -> Result<(), StoreError> {
        let id = self.run.id.clone();
        if let Some(budget) = self
            .host
            .store
            .read(move |c| runs::get(c, &id))
            .await?
            .and_then(|run| run.budget)
        {
            self.budget = budget;
        }
        Ok(())
    }

    /// The session told something: from now on the run goes on with it and
    /// never starts another. Journaled before what it told is acted on, so
    /// no words or calls of a session are known without it.
    async fn got_going(&mut self) -> Result<(), StoreError> {
        let marker = Start::New("codex".into());
        let start = if crate::models::codex(self.selected_model.as_deref())
            && self.start != Start::Resume("codex".into())
        {
            &marker
        } else {
            &self.start
        };
        let Start::New(session) = start else {
            return Ok(());
        };
        let (run_id, session) = (self.run.id.clone(), session.clone());
        self.start = Start::Resume(session.clone());
        self.host
            .write(self.daemon.now_ms(), move |tx| {
                runs::session_got_going(tx, &run_id, &session)
            })
            .await
    }

    async fn on_event(&mut self, event: Event, seen: &mut Seen) -> Result<Option<End>, StoreError> {
        self.got_going().await?;
        if let Some(starting) = seen.starting.take() {
            self.has_started(starting).await?;
        }
        match event {
            Event::Isolated => seen.checked = true,
            Event::Init(has) => {
                if let Err(why) = has.only_forges() {
                    return Ok(Some(End::Failed {
                        step: seen.turn,
                        why,
                    }));
                }
                seen.checked = true;
            }
            Event::Delta(text) => self.forward(text),
            Event::Spent { id, usage } => {
                if let Some(id) = id.or_else(|| seen.message.clone()) {
                    if !crate::models::codex(self.selected_model.as_deref()) {
                        self.next_message(seen, &id).await?;
                    }
                    self.spent(seen, id, usage).await?;
                }
            }
            Event::Message {
                id,
                text,
                usage,
                calls,
            } => {
                self.next_message(seen, &id).await?;
                self.spent(seen, id.clone(), usage).await?;
                // A message may come in parts: its words, then its calls.
                seen.last_words.push_str(&text);
                if !calls.is_empty() {
                    seen.last_words.clear();
                }
                // A whitespace-only reply takes its number, but isn't stored.
                if let Some(reply) = self.replies.message(&text)
                    && !text.trim().is_empty()
                {
                    self.said(text.trim(), reply).await?;
                }
                seen.announced
                    .extend(calls.into_iter().map(|(name, input)| Announced {
                        message: id.clone(),
                        name,
                        input,
                    }));
            }
            Event::Limit {
                rejected: true,
                resets_at,
            } => seen.limit = Some(Limit { resets_at }),
            Event::Limit { .. } => {}
            Event::Done { ok: true, .. } => {
                self.end_turn(seen).await?;
                self.complete(&seen.last_words).await?;
                return Ok(Some(End::Completed));
            }
            Event::Done { ok: false, text } => {
                if let Some(limit) = seen.limit {
                    // A roll call answers now or not at all.
                    if self.run.mode == RunMode::RollCall {
                        let why = "your Claude usage limit is reached".into();
                        return Ok(Some(End::Failed {
                            step: seen.turn,
                            why,
                        }));
                    }
                    self.end_turn(seen).await?;
                    self.wait_for_limit(limit).await?;
                    return Ok(Some(End::Waiting));
                }
                let why = if crate::models::codex(self.selected_model.as_deref()) {
                    text
                } else if text.is_empty() {
                    "Claude Code reported an error".into()
                } else {
                    format!("Claude Code: {text}")
                };
                return Ok(Some(End::Failed {
                    step: seen.turn,
                    why,
                }));
            }
        }
        Ok(None)
    }

    /// Count what a model message used, as far as it was reported.
    async fn spent(
        &mut self,
        seen: &mut Seen,
        id: String,
        usage: claude::Usage,
    ) -> Result<(), StoreError> {
        let before = seen.usage.get(&id).copied().unwrap_or_default();
        let now = before.most(usage);
        seen.usage.insert(id, now);
        self.add_usage(before, now).await
    }

    /// Read what the session already wrote, without waiting for more.
    async fn read_ready(&mut self, held: &mut Held<'_>) -> Result<Option<End>, StoreError> {
        while let Ok(Some(event)) = tokio::time::timeout(Duration::ZERO, held.session.next()).await
        {
            if let Some(end) = self.on_event(event, held.seen).await? {
                return Ok(Some(end));
            }
        }
        Ok(None)
    }

    /// A model message came: a new one is a new model turn.
    async fn next_message(&mut self, seen: &mut Seen, id: &str) -> Result<(), StoreError> {
        if seen.message.as_deref() == Some(id) {
            return Ok(());
        }
        if seen.message.is_some() {
            self.end_turn(seen).await?;
        }
        if seen.turn.is_none() {
            seen.turn = Some(self.start_turn().await?);
        }
        seen.message = Some(id.to_string());
        seen.last_words.clear();
        Ok(())
    }

    /// A model turn's step: the session runs the model.
    async fn start_turn(&self) -> Result<i64, StoreError> {
        let summary = format!(
            "{} ({})",
            if crate::models::codex(self.selected_model.as_deref()) {
                "Codex"
            } else {
                "Claude Code"
            },
            self.model().as_deref().unwrap_or("its default model")
        );
        let run_id = self.run.id.clone();
        self.host
            .write(self.daemon.now_ms(), move |tx| {
                steps::start(
                    tx,
                    NewStep {
                        run_id: &run_id,
                        kind: StepKind::ModelCall,
                        tool: None,
                        args: None,
                        side_effect: false,
                        idempotency_key: None,
                        summary: Some(&summary),
                    },
                )
            })
            .await
    }

    /// The model turn is over: it made its calls, or ended the session.
    async fn end_turn(&self, seen: &mut Seen) -> Result<(), StoreError> {
        let Some(step) = seen.turn.take() else {
            return Ok(());
        };
        let run_id = self.run.id.clone();
        self.host
            .write(self.daemon.now_ms(), move |tx| {
                steps::finish(tx, &run_id, step, StepStatus::Finished, None)
            })
            .await
    }

    /// Text the model is streaming, to whoever watches the run.
    fn forward(&mut self, text: String) {
        // A run that answers a question says nothing in a chat, and a
        // roll call perhaps nothing: that's known when it ends.
        if self.run.mode.only_answers() {
            return;
        }
        let reply = self.replies.piece();
        // No subscriber is fine: deltas are ephemeral; the reply is stored.
        let _ = self.host.deltas.send(RunDelta {
            factory: self.host.id.clone(),
            run: u64::try_from(self.run.number).unwrap_or_default(),
            run_id: self.run.id.clone(),
            reply,
            bot: self.run.bot.clone(),
            channel: self.run.channel.clone(),
            text,
        });
    }

    /// Count what a message used since it was last reported.
    async fn add_usage(
        &mut self,
        before: claude::Usage,
        now: claude::Usage,
    ) -> Result<(), StoreError> {
        let more = |a: u64, b: u64| a.saturating_sub(b);
        let usage = runs::Usage {
            tokens_in: count(more(now.input, before.input)),
            tokens_cached: count(more(now.cached, before.cached)),
            tokens_out: count(more(now.output, before.output)),
        };
        self.tokens_used = self
            .tokens_used
            .saturating_add(more(now.input, before.input))
            .saturating_add(more(now.output, before.output));
        let run_id = self.run.id.clone();
        self.host
            .write(self.daemon.now_ms(), move |tx| {
                runs::add_usage(tx, &run_id, usage)
            })
            .await
    }

    /// What the bot said, its reply number `reply`: where it writes and in
    /// the run's journal.
    async fn said(&mut self, text: &str, reply: u32) -> Result<(), StoreError> {
        let message = ChatMessage::assistant(text);
        // A run that answers a question answers the bot that asked (spec
        // §5.5): only its journal keeps what it says, and its mentions ask
        // nobody, since it can't start work. What a roll call says is posted
        // as it ends, if it's its last word (`complete`).
        if self.run.mode.only_answers() {
            return self.journal(message).await;
        }
        let message_id = self.daemon.ids.new_uuid().to_string();
        let asks = self.asks(text);
        let (ids, run, said) = (
            Arc::clone(&self.daemon.ids),
            self.run.clone(),
            text.to_string(),
        );
        let stored = message.clone();
        self.host
            .write(self.daemon.now_ms(), move |tx| {
                super::journal::append(tx, &run.id, &stored)?;
                let said = messages::insert(tx, reply_of(&run, &message_id, &said, reply))?;
                requests::ask(tx, ids.as_ref(), &run, &asks, &said)
            })
            .await?;
        self.conversation.push(message);
        Ok(())
    }

    /// What the run's words `text` ask (spec §5.5, §6.2): the bots of the
    /// factory as the run started with it that they mention but its own,
    /// and you (`@you`, or your handle unless a bot has that id).
    pub(super) fn asks(&self, text: &str) -> Asked {
        let by = Writer::Bot(&self.run.bot);
        asked(&self.loaded.factory, text, by, |m| {
            self.daemon.me.is(m, |_| false)
        })
    }

    /// Add a message to the run's journal.
    async fn journal(&mut self, message: ChatMessage) -> Result<(), StoreError> {
        let (run_id, stored) = (self.run.id.clone(), message.clone());
        self.host
            .write(self.daemon.now_ms(), move |tx| {
                super::journal::append(tx, &run_id, &stored).map(drop)
            })
            .await?;
        self.conversation.push(message);
        Ok(())
    }

    /// The run is done, with `last_words`. A roll call posts them now,
    /// unless they say that it has nothing to say; whoever they mention is
    /// asked nothing.
    async fn complete(&self, last_words: &str) -> Result<(), StoreError> {
        let answer = match self.run.mode {
            RunMode::RollCall => roll_calls::reply(last_words),
            _ => None,
        };
        let (run, ids) = (self.run.clone(), Arc::clone(&self.daemon.ids));
        let current = self.host.loaded().ok();
        let starter = self.goes_on_with_its_card().await;
        let left = copies::left::completing(&self.daemon, &self.host, &run).await?;
        let (follows, left) = self
            .host
            .write(self.daemon.now_ms(), move |tx| {
                if let Some(text) = &answer
                    && crate::reports::may_post(tx, &run, current.as_deref(), text)?
                    && crate::findings::may_post(&run, current.as_deref(), text)
                {
                    let id = ids.new_uuid().to_string();
                    messages::insert(tx, reply_of(&run, &id, text, 0))?;
                }
                let run = roll_calls::end(tx, ids.as_ref(), &run.id, RunStatus::Completed, None)?;
                // Before you're asked whether it's done, as that says how
                // its copy is.
                if let Some(left) = &left {
                    left.record(tx)?;
                }
                let follows = match (starter, run.card) {
                    (Some(starter), Some(card)) => {
                        starter.after_work(tx, card, CardWork::Run(&run))?
                    }
                    _ => None,
                };
                Ok((follows, left))
            })
            .await?;
        if let Some(left) = left {
            left.land(&self.daemon, &self.host).await;
        }
        if let Some(work) = follows {
            let run = work.run().into_iter().collect();
            crate::board::drive(&self.daemon, &self.host, run);
        }
        Ok(())
    }

    /// What starts the run that follows this one, or asks whether its card
    /// is done, if it's a card's own: a workflow's step isn't, as its
    /// workflow run ends when it does.
    async fn goes_on_with_its_card(&self) -> Option<Starter> {
        if self.run.card.is_none() || self.run.workflow_run.is_some() {
            return None;
        }
        let secrets = redaction::for_factory(&self.daemon, &self.host).await;
        match Starter::new(&self.daemon, &self.host, secrets) {
            Ok(starter) => Some(starter),
            Err(why) => {
                tracing::error!(run = self.run.number, %why, "nothing can follow a card's run");
                None
            }
        }
    }

    /// The tools the session is offered.
    async fn tool_infos(&self) -> Result<Vec<ToolInfo>, StoreError> {
        Ok(self
            .tool_specs()
            .await?
            .into_iter()
            .map(|t| ToolInfo {
                name: t.name,
                description: t.description,
                input_schema: t.parameters,
            })
            .collect())
    }
}

/// `run`'s reply number `reply`, saying `text` where it writes, as the
/// message `id`.
fn reply_of<'a>(run: &'a Run, id: &'a str, text: &'a str, reply: u32) -> NewMessage<'a> {
    NewMessage {
        id,
        channel: &run.channel,
        author: &run.bot,
        author_kind: "bot",
        trust: "bot",
        text,
        run_id: Some(&run.id),
        reply: Some(reply),
        visibility: forge_core::chat::Visibility::All,
        approval: None,
    }
}

fn count(tokens: u64) -> i64 {
    i64::try_from(tokens).unwrap_or(i64::MAX)
}
