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

use super::StopKind;
use super::agent::{Agent, End, Settled};
use super::claude::{self, Event, Launch, Start};
use crate::host::post_notice;
use crate::sessions::{Link, SessionCall};
use forge_core::approval::{MentionAsk, RunStartAsk};
use forge_core::budget::Next;
use forge_core::chat::mentions;
use forge_core::run::{RunMode, RunStatus, StepKind, StepStatus, WaitReason};
use forge_llm::{ChatMessage, Role, ToolCall};
use forge_proto::{RunDelta, ToolCallResult, ToolInfo};
use forge_store::messages::{self, NewMessage};
use forge_store::steps::{self, NewStep};
use forge_store::{StoreError, runs};
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

/// The subscription's limit, reached.
#[derive(Debug, Clone, Copy)]
struct Limit {
    /// When it resets (seconds since the epoch), if Claude Code said.
    resets_at: Option<i64>,
}

/// How long a call waits for the model message that makes it: Claude Code
/// writes the message before it calls, but its output and its call come
/// by different ways.
const ANNOUNCED: Duration = Duration::from_secs(10);

/// A session and what it told so far, while one of its calls is taken.
struct Held<'a> {
    session: &'a mut claude::Session,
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
    /// The first event came and was checked.
    checked: bool,
    /// Calls the model made that the session hasn't made yet.
    announced: Vec<Announced>,
    /// The model turn's step, while it's open.
    turn: Option<i64>,
    /// The model message the turn is for.
    message: Option<String>,
}

/// A call the model made, as its message said.
struct Announced {
    /// The model message that made it.
    message: String,
    /// The tool's name as Claude Code knows it (`mcp__forge__read_file`).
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
            match self.session().await? {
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

    /// Start or resume the run's session and follow it to its end.
    async fn session(&mut self) -> Result<Ended, StoreError> {
        let (start, message) = if self.resumes {
            let note = resume_note(&self.unseen_results());
            self.journal(ChatMessage::user(note.clone())).await?;
            (Start::Resume(self.run.id.clone()), note)
        } else {
            (Start::New(self.run.id.clone()), self.seed_message())
        };
        let model = self.model();
        let mut seen = Seen {
            turn: Some(self.start_turn().await?),
            ..Seen::default()
        };
        self.resumes = true;

        let (sender, mut calls) = mpsc::unbounded_channel();
        let open = self
            .daemon
            .sessions
            .open(Link {
                run_id: self.run.id.clone(),
                calls: sender,
            })
            .map_err(|e| StoreError::Conflict(format!("a session can't be opened: {e}")))?;
        let dir = self.session_dir();
        let system = self.system_prompt();
        let login = self.daemon.login_env().await;
        let launch = Launch {
            program: &self.claude,
            bridge: &self.daemon.cfg.bridge,
            socket: &self.daemon.cfg.socket,
            token: &open.token,
            dir: &dir,
            start,
            system_prompt: &system,
            model: model.as_deref(),
            login: &login,
            extra_env: &self.daemon.cfg.session_env,
            message: &message,
        };
        let mut session = match claude::Session::start(&launch).await {
            Ok(s) => s,
            Err(e) => {
                return Ok(Ended::Run(End::Failed {
                    step: seen.turn,
                    why: format!(
                        "Claude Code can't be started ({}): {e}",
                        self.claude.display()
                    ),
                }));
            }
        };
        // Your answers to what this session asks go to it, from before it
        // can ask until it's gone.
        self.control.take_answers();
        let end = self.follow(&mut session, &mut calls, &mut seen).await;
        self.replies.session_ended();
        session.kill();
        let stderr = session.finish().await;
        drop(open);
        let given = self.control.close();
        // Claude Code read its config when it started.
        let _ = std::fs::remove_file(dir.join("mcp.json"));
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
        session: &mut claude::Session,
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
                    if let Some(end) = self.session_call(call, &mut held).await? {
                        return Ok(Some(end));
                    }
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
        let full = format!("mcp__{}__{name}", claude::SERVER);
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
        let (text, ok) = loop {
            match self.settle(key.clone(), call.clone()).await? {
                Settled::Answered { text, ok } => break (text, ok),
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
        let Some(slots) = super::acquire_slots(&self.daemon, &self.host, &self.control).await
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
            SessionCall::Call { reply, .. } => {
                let _ = reply.send(ToolCallResult {
                    text: "Not run: another call of yours waits for an answer; make this one \
                           after it."
                        .into(),
                    is_error: true,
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

    async fn on_event(&mut self, event: Event, seen: &mut Seen) -> Result<Option<End>, StoreError> {
        match event {
            Event::Init {
                tools,
                servers,
                plugins,
                api_key_source,
            } => {
                if let Err(why) = claude::check_init(&tools, &servers, &api_key_source)
                    .and_then(|()| claude::check_plugins(plugins.as_deref()))
                {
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
                    self.next_message(seen, &id).await?;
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
                self.complete().await?;
                return Ok(Some(End::Completed));
            }
            Event::Done { ok: false, text } => {
                if let Some(limit) = seen.limit {
                    self.end_turn(seen).await?;
                    self.wait_for_limit(limit.resets_at).await?;
                    return Ok(Some(End::Waiting));
                }
                let why = if text.is_empty() {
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
        Ok(())
    }

    /// A model turn's step: the session runs the model.
    async fn start_turn(&self) -> Result<i64, StoreError> {
        let summary = format!(
            "Claude Code ({})",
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
        // A run that answers a question says nothing in its channel.
        if self.run.mode == RunMode::Question {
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

    /// What the bot said, its reply number `reply`: in its channel and in
    /// the run's journal.
    async fn said(&mut self, text: &str, reply: u32) -> Result<(), StoreError> {
        let message = ChatMessage::assistant(text);
        // A run that answers a question answers the bot that asked (spec
        // §5.5): only its journal keeps what it says, and its mentions ask
        // nobody, since it can't start work.
        if self.run.mode == RunMode::Question {
            return self.journal(message).await;
        }
        let message_id = self.daemon.ids.new_uuid().to_string();
        let mention = self.mentions_you(text).then(|| {
            let ask = MentionAsk::new(&self.run.bot, &self.run.channel, self.run.number, text);
            (ask, self.daemon.ids.new_uuid().to_string())
        });
        let (by, number) = (&self.run.bot, self.run.number);
        let requests: Vec<(RunStartAsk, String)> = self
            .bots_asked(text)
            .iter()
            .map(|bot| {
                let ask = RunStartAsk::new(bot, by, &self.run.channel, number, &message_id, text);
                (ask, self.daemon.ids.new_uuid().to_string())
            })
            .collect();
        let (run_id, bot, channel, said) = (
            self.run.id.clone(),
            self.run.bot.clone(),
            self.run.channel.clone(),
            text.to_string(),
        );
        let stored = message.clone();
        self.host
            .write(self.daemon.now_ms(), move |tx| {
                super::journal::append(tx, &run_id, &stored)?;
                messages::insert(
                    tx,
                    NewMessage {
                        id: &message_id,
                        channel: &channel,
                        author: &bot,
                        author_kind: "bot",
                        trust: "bot",
                        text: &said,
                        run_id: Some(&run_id),
                        reply: Some(reply),
                        visibility: forge_core::chat::Visibility::All,
                        approval: None,
                    },
                )?;
                if let Some((ask, notice_id)) = mention {
                    crate::me::mentioned(tx, ask, &run_id, &notice_id)?;
                }
                for (ask, notice_id) in requests {
                    crate::requests::requested(tx, ask, &run_id, &notice_id)?;
                }
                Ok(())
            })
            .await?;
        self.conversation.push(message);
        Ok(())
    }

    /// Does `text` mention you (spec §6.2)? `@you` does; so does your
    /// handle, unless a bot of the factory has that id.
    fn mentions_you(&self, text: &str) -> bool {
        let loaded = self.host.loaded().ok();
        let is_bot = |name: &str| {
            loaded
                .as_ref()
                .is_some_and(|l| l.factory.bots.contains_key(name))
        };
        mentions(text).iter().any(|m| self.daemon.me.is(m, is_bot))
    }

    /// The bots `text` asks for work (spec §5.5): every bot of the factory
    /// it mentions but this run's own. `@all` isn't one: written by a bot,
    /// it asks nobody.
    fn bots_asked(&self, text: &str) -> Vec<String> {
        let Ok(loaded) = self.host.loaded() else {
            return Vec::new();
        };
        mentions(text)
            .into_iter()
            .filter(|m| *m != self.run.bot && loaded.factory.bots.contains_key(m.as_str()))
            .collect()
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

    async fn complete(&self) -> Result<(), StoreError> {
        let run_id = self.run.id.clone();
        self.host
            .write(self.daemon.now_ms(), move |tx| {
                runs::set_status(tx, &run_id, RunStatus::Completed, None, None).map(drop)
            })
            .await
    }

    /// The subscription's limit is reached: the run waits until it resets,
    /// then goes on by itself. If forged stops first, the run is
    /// interrupted, for you to resume.
    async fn wait_for_limit(&self, resets_at: Option<i64>) -> Result<(), StoreError> {
        let (run_id, channel, number) = (
            self.run.id.clone(),
            self.run.channel.clone(),
            self.run.number,
        );
        let notice_id = self.daemon.ids.new_uuid().to_string();
        let now_s = self.daemon.now_ms() / 1000;
        let when = resets_at.map_or_else(
            || "when it resets".to_string(),
            |at| {
                format!(
                    "when it resets, in about {} minutes",
                    (at - now_s).max(0) / 60 + 1
                )
            },
        );
        self.host
            .write(self.daemon.now_ms(), move |tx| {
                runs::set_status(
                    tx,
                    &run_id,
                    RunStatus::Waiting,
                    Some(WaitReason::Provider),
                    None,
                )?;
                let text = format!(
                    "Run #{number} reached your Claude usage limit; it goes on by itself {when}."
                );
                post_notice(tx, &notice_id, &channel, &text, Some(&run_id))
            })
            .await?;
        // An hour if Claude Code didn't say; a minute past the reset if it did.
        let wait = resets_at.map_or(3600, |at| (at - now_s).max(0) + 60);
        let (daemon, host, run) = (
            Arc::clone(&self.daemon),
            Arc::clone(&self.host),
            self.run.clone(),
        );
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(u64::try_from(wait).unwrap_or(3600))).await;
            let id = run.id.clone();
            let still = host.store.read(move |c| runs::get(c, &id)).await;
            if let Ok(Some(r)) = still
                && r.status == RunStatus::Waiting
                && r.wait_reason == Some(WaitReason::Provider)
            {
                super::spawn(daemon, host, r);
            }
        });
        Ok(())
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

    /// The run's own folder for its session: empty but for the session's
    /// config, and the same each time, as `--resume` needs.
    fn session_dir(&self) -> PathBuf {
        self.daemon.cfg.data_dir.join("sessions").join(&self.run.id)
    }

    /// The system prompt the run started with: the first message of its
    /// journal.
    fn system_prompt(&self) -> String {
        self.conversation
            .iter()
            .find(|m| m.role == Role::System)
            .map(|m| m.content.clone())
            .unwrap_or_default()
    }

    /// The results a stopped session may not have kept, as lines of a
    /// resume note, in order: those of the calls of the last model message
    /// that made calls, and any results after them. Claude Code keeps a
    /// result once the model goes on to a new message; before that, a
    /// stopped session may have lost it (it then says only that the call
    /// was cut off). What the model says meanwhile doesn't count: it may
    /// speak while a call waits for you. Repeating a result is harmless.
    fn unseen_results(&self) -> Vec<String> {
        let calls = |m: &ChatMessage| m.role == Role::Assistant && !m.tool_calls.is_empty();
        let Some(last) = self.conversation.iter().rposition(calls) else {
            return Vec::new();
        };
        let message = self.conversation[last]
            .tool_calls
            .last()
            .and_then(|c| c.message.clone());
        let from = match message {
            Some(message) => self
                .conversation
                .iter()
                .position(|m| {
                    calls(m)
                        && m.tool_calls
                            .iter()
                            .any(|c| c.message.as_ref() == Some(&message))
                })
                .unwrap_or(last),
            None => last,
        };
        let made = &self.conversation[from..];
        made.iter()
            .filter(|m| m.role == Role::Tool)
            .filter_map(|result| {
                let call = made
                    .iter()
                    .flat_map(|m| &m.tool_calls)
                    .find(|c| Some(&c.id) == result.tool_call_id.as_ref())?;
                Some(missed_line(call, &result.content))
            })
            .collect()
    }

    /// A new session's message: the channel's recent conversation the run
    /// was seeded with, as a transcript.
    fn seed_message(&self) -> String {
        self.conversation
            .iter()
            .filter(|m| m.role != Role::System)
            .map(|m| match m.role {
                Role::Assistant => format!("{} (you, earlier): {}", self.run.bot, m.content),
                _ => m.content.clone(),
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

/// What a resumed session is told first.
fn resume_note(missed: &[String]) -> String {
    let mut note = String::from(
        "Forge paused this session (to ask a question, at a budget, or because it was \
         stopped) and now goes on with it.",
    );
    if !missed.is_empty() {
        note.push_str(" Here is what came of your last calls, in case the session lost it:\n");
        note.push_str(&missed.join("\n"));
    }
    note
}

/// One call's line in a resume note.
fn missed_line(call: &ToolCall, result: &str) -> String {
    let args: String = call.arguments.chars().take(300).collect();
    format!("- `{}` {args}:\n{result}", call.name)
}

fn count(tokens: u64) -> i64 {
    i64::try_from(tokens).unwrap_or(i64::MAX)
}
