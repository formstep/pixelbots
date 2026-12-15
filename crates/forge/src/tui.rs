//! The full-screen TUI's runtime: the terminal, the keyboard, the connection
//! to forged (kept alive across daemon restarts), and the effects the app
//! asks for. What the TUI shows and how keys behave live in `app`, `keys` and
//! `view`, which don't touch the terminal or the socket.

mod activity;
mod app;
mod board;
mod channels;
mod commands;
mod composer;
mod keys;
mod log;
mod notices;
mod screens;
mod shell;
mod theme;
mod view;

use crate::launch;
use app::{App, Effect, Msg, Request};
use board::{BoardCall, BoardMsg};
use forge::Client;
use forge_proto::{
    ApprovalInfo, ApprovalListParams, ApprovalResolveParams, BoardParams, CardCommentParams,
    CardCreateParams, CardEditParams, CardInfo, CardMoveParams, CardParams, CardPriority,
    ChannelChange, ChannelCreateParams, ChannelUpdateParams, CommentInfo, DaemonStatus,
    EventQueryParams, EventRecord, FactoryParams, GitRestoreParams, GitSnapshotsParams,
    HistoryParams, MessageInfo, MessageShareParams, PostParams, PostPreview, PostResult,
    ProjectInfo, RestoreResult, RunListParams, RunParams, RunSummary, ShellRecordParams,
    SnapshotInfo, SubscribeParams, SubscribeResult, method, notify,
};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyEvent, KeyEventKind};
use ratatui::crossterm::terminal::{Clear, ClearType, EnterAlternateScreen, enable_raw_mode};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tokio::task::JoinSet;

/// How long a frame of what moves on screen lasts.
const FRAME: Duration = Duration::from_millis(220);

/// How long to wait before trying to reach forged again.
const RETRY: Duration = Duration::from_secs(1);

enum Input {
    Key(KeyEvent),
    Redraw,
    App(Msg),
}

/// Lets your `!` shell take the keyboard from the TUI while it runs.
#[derive(Default)]
struct KeyGate {
    paused: AtomicBool,
    /// Held by the key reader while it waits for a key.
    reading: Mutex<()>,
}

impl KeyGate {
    /// Stop reading keys until the guard is dropped and `resume` is called.
    fn pause(&self) -> MutexGuard<'_, ()> {
        self.paused.store(true, Ordering::SeqCst);
        self.reading.lock().expect("key gate poisoned")
    }

    fn resume(&self) {
        self.paused.store(false, Ordering::SeqCst);
    }
}

/// The live connection, shared by the connection task and effects.
#[derive(Default)]
struct Session {
    client: Mutex<Option<Arc<Client>>>,
    /// The factory the subscription resolved to; every call names it.
    factory: Mutex<Option<String>>,
    /// The newest event the app has seen; a reconnect replays after it.
    last_seq: AtomicI64,
}

impl Session {
    fn client(&self) -> Option<Arc<Client>> {
        self.client.lock().expect("session lock poisoned").clone()
    }

    fn factory(&self) -> Option<String> {
        self.factory.lock().expect("session lock poisoned").clone()
    }
}

/// Open the TUI. The first connection happens before the screen switches, so
/// a daemon that can't start is reported plainly.
pub async fn run(factory: Option<String>) -> anyhow::Result<()> {
    let first = launch::connect().await?;
    let mut terminal = ratatui::init();
    let result = event_loop(&mut terminal, first, factory).await;
    ratatui::restore();
    result
}

async fn event_loop(
    terminal: &mut DefaultTerminal,
    first: Client,
    factory: Option<String>,
) -> anyhow::Result<()> {
    // Raw mode keeps ^c from reaching the TUI as a signal, except while your
    // `!` shell has the terminal; then it's for your command, not for forge.
    let _sigint = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())?;
    let (tx, mut rx) = mpsc::unbounded_channel::<Input>();
    let session = Arc::new(Session::default());
    *session.factory.lock().expect("session lock poisoned") = factory;

    // Waits on the keyboard; it ends with the process, after the TUI quits.
    let (keys, gate) = (tx.clone(), Arc::new(KeyGate::default()));
    let reader_gate = Arc::clone(&gate);
    std::thread::spawn(move || read_keys(&keys, &reader_gate));
    // Owned by the loop below: it stops when `tx`'s receiver is dropped.
    tokio::spawn(stay_connected(
        Some(first),
        Arc::clone(&session),
        tx.clone(),
    ));

    let mut app = App::default();
    // Calls to forged: dropped (cancelled) with the TUI; nobody needs
    // their answers then.
    let mut calls = JoinSet::new();
    // Your shell commands being recorded: waited for when you quit.
    let mut records = JoinSet::new();
    // Frames for what moves on screen; it's only waited on while something
    // does, so a still screen is never drawn again for nothing.
    let mut frames = tokio::time::interval(FRAME);
    frames.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        terminal.draw(|frame| view::draw(frame, &app))?;
        app.drawn(Instant::now());
        let next = tokio::select! {
            input = rx.recv() => input,
            _ = frames.tick(), if app.animating() => Some(Input::App(Msg::Tick)),
        };
        let Some(first_input) = next else {
            return Ok(());
        };
        // Reap what finished, so the sets don't grow.
        while calls.try_join_next().is_some() {}
        while records.try_join_next().is_some() {}
        // Take everything already waiting before drawing again, so a fast
        // stream of deltas doesn't redraw once per word.
        let mut inputs = vec![first_input];
        while let Ok(more) = rx.try_recv() {
            inputs.push(more);
        }
        for input in inputs {
            let effects = match input {
                Input::Key(key) => app.key(key),
                Input::Redraw => Vec::new(),
                Input::App(msg) => app.update(msg),
            };
            session.last_seq.store(app.last_seq, Ordering::Relaxed);
            for effect in effects {
                match effect {
                    Effect::Quit => return finish_recording(&mut records).await,
                    Effect::Shell { channel, command } => {
                        let folder = shell_folder(&session).await;
                        let ran = set_aside(terminal, &gate, || {
                            shell::on_your_terminal(&command, &folder)
                        })?;
                        let shot = Shot {
                            channel,
                            command,
                            folder,
                            ran,
                        };
                        records.spawn(record(shot, Arc::clone(&session), tx.clone()));
                    }
                    // One short call each; the answer comes back through `tx`.
                    Effect::Request(request) => {
                        calls.spawn(perform(request, Arc::clone(&session), tx.clone()));
                    }
                }
            }
        }
    }
}

/// The longest quitting waits for your shell commands to be recorded.
const RECORDING_GRACE: Duration = Duration::from_secs(5);

/// Let the shell commands you ran reach forged before the TUI goes: what
/// you ran is part of the channel's record (spec §6.5). Said once the
/// screen is back, if one couldn't.
async fn finish_recording(records: &mut JoinSet<()>) -> anyhow::Result<()> {
    let all = async { while records.join_next().await.is_some() {} };
    tokio::time::timeout(RECORDING_GRACE, all)
        .await
        .map_err(|_elapsed| anyhow::anyhow!("a shell command you ran wasn't recorded in time"))
}

fn read_keys(tx: &mpsc::UnboundedSender<Input>, gate: &KeyGate) {
    loop {
        if gate.paused.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(10));
            continue;
        }
        let event = {
            let _reading = gate.reading.lock().expect("key gate poisoned");
            if gate.paused.load(Ordering::SeqCst) {
                continue;
            }
            // Never wait long holding the gate: the shell may want it.
            match event::poll(Duration::from_millis(50)) {
                Ok(false) => continue,
                Ok(true) => event::read(),
                Err(e) => Err(e),
            }
        };
        let input = match event {
            Ok(Event::Key(key)) if key.kind == KeyEventKind::Press => Input::Key(key),
            Ok(Event::Resize(..)) => Input::Redraw,
            Ok(_) => continue,
            Err(_) => return,
        };
        if tx.send(input).is_err() {
            return;
        }
    }
}

/// Give the terminal to `job`, with no key read and nothing drawn, then
/// take it back.
fn set_aside<T>(
    terminal: &mut DefaultTerminal,
    gate: &KeyGate,
    job: impl FnOnce() -> T,
) -> anyhow::Result<T> {
    let held = gate.pause();
    ratatui::restore();
    // It blocks this thread until you're back; the connection runs on others.
    let out = tokio::task::block_in_place(job);
    enable_raw_mode()?;
    ratatui::crossterm::execute!(
        std::io::stdout(),
        EnterAlternateScreen,
        Clear(ClearType::All)
    )?;
    // A new terminal draws everything again, without asking the terminal
    // where its cursor is (some never answer).
    *terminal = ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(std::io::stdout()))?;
    drop(held);
    gate.resume();
    Ok(out)
}

/// Where your `!` commands run: the project you started the TUI in, else
/// the factory's default project, else where you started it.
async fn shell_folder(session: &Session) -> PathBuf {
    let here = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let Some(client) = session.client() else {
        return here;
    };
    let factory = session.factory();
    let projects: Vec<ProjectInfo> = client
        .call(method::PROJECT_LIST, FactoryParams { factory })
        .await
        .unwrap_or_default();
    let path = |p: &ProjectInfo| PathBuf::from(&p.path);
    projects
        .iter()
        .find(|p| here.starts_with(Path::new(&p.path)))
        .or_else(|| projects.iter().find(|p| p.default))
        .map_or(here, path)
}

/// A command you ran with `!` and what came of it.
struct Shot {
    channel: String,
    command: String,
    folder: PathBuf,
    ran: std::io::Result<shell::Ran>,
}

/// Put a `!` command and its output in the channel (spec §6.5).
async fn record(shot: Shot, session: Arc<Session>, tx: mpsc::UnboundedSender<Input>) {
    let note = |text: String| {
        let _ = tx.send(Input::App(Msg::Note(text)));
    };
    let ran = match shot.ran {
        Ok(ran) => ran,
        Err(e) => return note(format!("`{}` couldn't run: {e}", shot.command)),
    };
    let Some(client) = session.client() else {
        return note(
            "Forge's background service isn't connected; the command wasn't recorded".into(),
        );
    };
    let params = ShellRecordParams {
        factory: session.factory(),
        channel: shot.channel,
        command: shot.command,
        cwd: shot.folder.display().to_string(),
        output: ran.output,
        exit_code: ran.exit_code,
    };
    let recorded: Result<PostResult, _> = client.call(method::SHELL_RECORD, params).await;
    if let Err(e) = recorded {
        note(format!("forge: {e}"));
    }
}

/// Subscribe, forward events, and reconnect whenever forged goes away (a
/// restart, a crash, launchd bringing it back).
async fn stay_connected(
    mut client: Option<Client>,
    session: Arc<Session>,
    tx: mpsc::UnboundedSender<Input>,
) {
    let send = |msg: Msg| tx.send(Input::App(msg)).is_ok();
    loop {
        let connected = match client.take() {
            Some(c) => Ok(c),
            None => launch::connect().await,
        };
        // Whether forged is down, rather than up but serving no factory here.
        let mut down = true;
        if let Ok(mut c) = connected {
            let mut notes = c.notifications();
            let since = session.last_seq.load(Ordering::Relaxed);
            let subscribed: Result<SubscribeResult, _> = c
                .call(
                    method::SUBSCRIBE,
                    SubscribeParams {
                        factory: session.factory(),
                        since_seq: (since > 0).then_some(since),
                        deltas: true,
                    },
                )
                .await;
            match subscribed {
                Ok(sub) => {
                    let daemon = c.daemon.daemon_version.clone();
                    *session.factory.lock().expect("session lock poisoned") =
                        Some(sub.factory.clone());
                    *session.client.lock().expect("session lock poisoned") = Some(Arc::new(c));
                    if !send(Msg::Connected {
                        daemon,
                        factory: sub.factory,
                    }) {
                        return;
                    }
                    while let Some(n) = notes.recv().await {
                        let msg = match n.method.as_str() {
                            notify::EVENT => serde_json::from_value(n.params).ok().map(Msg::Event),
                            notify::RUN_DELTA => {
                                serde_json::from_value(n.params).ok().map(Msg::Delta)
                            }
                            _ => None,
                        };
                        if let Some(msg) = msg
                            && !send(msg)
                        {
                            return;
                        }
                    }
                }
                Err(forge::ClientError::Rpc(refused)) => {
                    down = false;
                    let status = c.call(method::DAEMON_STATUS, ()).await.ok();
                    if !send(unserved(refused.message, status.as_ref())) {
                        return;
                    }
                }
                Err(e) => {
                    if !send(Msg::Note(format!("can't subscribe: {e}"))) {
                        return;
                    }
                }
            }
        }
        *session.client.lock().expect("session lock poisoned") = None;
        if down && !send(Msg::Disconnected) {
            return;
        }
        tokio::time::sleep(RETRY).await;
    }
}

/// forged refused to serve a factory here, saying `why`: none is
/// registered yet (its status lists none), or it can't tell which.
fn unserved(why: String, status: Option<&DaemonStatus>) -> Msg {
    match status {
        Some(s) if s.factories.is_empty() => Msg::NoFactory,
        _ => Msg::Refused(why),
    }
}

/// Do what the app asked and report back as a message.
async fn perform(request: Request, session: Arc<Session>, tx: mpsc::UnboundedSender<Input>) {
    let Some(client) = session.client() else {
        let _ = tx.send(Input::App(unsent(&request)));
        return;
    };
    let factory = session.factory();
    let reply = match call(&client, factory, request).await {
        Ok(Some(msg)) => msg,
        Ok(None) => return,
        Err(e) => Msg::Note(format!("forge: {e}")),
    };
    // The TUI may have quit meanwhile; then nobody needs the answer.
    let _ = tx.send(Input::App(reply));
}

/// What the app hears about a request that never reached forged: an
/// answer's card comes back to be answered again.
fn unsent(request: &Request) -> Msg {
    let why = "Forge's background service isn't connected yet".to_string();
    match request {
        Request::Resolve { id, .. } => Msg::Answered {
            id: *id,
            reply: Err(why),
        },
        Request::Board(call) => Msg::Board(board_refused(call, why)),
        _ => Msg::Note(why),
    }
}

/// A board call forged didn't take, said where the board shows it; a
/// prompt you sent stays open.
fn board_refused(call: &BoardCall, why: String) -> BoardMsg {
    match call {
        BoardCall::Load | BoardCall::Open(_) => BoardMsg::Failed(why),
        BoardCall::Comment { .. } => BoardMsg::Commented(Err(why)),
        BoardCall::Create { .. } | BoardCall::Edit(_) | BoardCall::Move { .. } => {
            BoardMsg::Changed(Err(why))
        }
    }
}

/// Make a board call; whatever forged says comes back as a [`BoardMsg`].
async fn board(client: &Client, factory: Option<String>, call: BoardCall) -> BoardMsg {
    let reply = match call.clone() {
        BoardCall::Load => client
            .call(
                method::BOARD_SHOW,
                BoardParams {
                    factory,
                    project: None,
                },
            )
            .await
            .map(BoardMsg::Loaded),
        BoardCall::Open(number) => client
            .call(method::CARD_SHOW, CardParams { factory, number })
            .await
            .map(|d| BoardMsg::Opened(Box::new(d))),
        BoardCall::Create { column, title } => {
            let params = CardCreateParams {
                factory,
                project: None,
                column,
                title,
                description: String::new(),
                priority: CardPriority::Normal,
                labels: Vec::new(),
                assignee: None,
                due: None,
                blocked_by: Vec::new(),
            };
            changed_card(client.call(method::CARD_CREATE, params).await)
        }
        BoardCall::Edit(params) => changed_card(
            client
                .call(method::CARD_EDIT, CardEditParams { factory, ..params })
                .await,
        ),
        BoardCall::Move {
            number,
            version,
            column,
        } => {
            let params = CardMoveParams {
                factory,
                number,
                version,
                column,
            };
            changed_card(client.call(method::CARD_MOVE, params).await)
        }
        BoardCall::Comment { number, text } => {
            let params = CardCommentParams {
                factory,
                number,
                text,
            };
            client
                .call::<_, CommentInfo>(method::CARD_COMMENT, params)
                .await
                .map(|_| BoardMsg::Commented(Ok(number)))
        }
    };
    reply.unwrap_or_else(|e| board_refused(&call, e.to_string()))
}

fn changed_card(
    reply: Result<CardInfo, forge::ClientError>,
) -> Result<BoardMsg, forge::ClientError> {
    reply.map(|c| BoardMsg::Changed(Ok(Box::new(c))))
}

async fn call(
    client: &Client,
    factory: Option<String>,
    request: Request,
) -> Result<Option<Msg>, forge::ClientError> {
    let run = |run| RunParams {
        factory: factory.clone(),
        run,
    };
    Ok(Some(match request {
        Request::Post { channel, text } => {
            let params = PostParams {
                factory,
                channel,
                text,
            };
            return post(client, params).await;
        }
        Request::Preview { channel, text } => preview(client, factory, channel, text).await?,
        Request::LoadHistory(channel) => history(client, factory, channel).await?,
        Request::LoadChannels => Msg::Channels(
            client
                .call(method::CHANNEL_LIST, FactoryParams { factory })
                .await?,
        ),
        Request::LoadBots => Msg::Bots(
            client
                .call(method::BOT_LIST, FactoryParams { factory })
                .await?,
        ),
        Request::LoadRuns => Msg::Runs(
            client
                .call(
                    method::RUN_LIST,
                    RunListParams {
                        factory,
                        limit: 200,
                    },
                )
                .await?,
        ),
        Request::LoadRun(n) => Msg::Run(Box::new(client.call(method::RUN_GET, run(n)).await?)),
        Request::LoadProject => project(client, factory).await?,
        Request::LoadActivity => Msg::Activity(
            client
                .call(method::EVENT_QUERY, activity::query(factory))
                .await?,
        ),
        Request::LoadAsks => return load_asks(client, factory).await.map(Some),
        Request::Resolve {
            id,
            answer,
            command,
        } => {
            let params = ApprovalResolveParams {
                factory,
                id,
                answer,
                command,
            };
            return Ok(Some(resolve(client, params).await));
        }
        Request::GitSnapshots => return snapshots(client, factory).await.map(Some),
        Request::GitRestore(id) => {
            let done: RestoreResult = client
                .call(method::GIT_RESTORE, GitRestoreParams { factory, id })
                .await?;
            Msg::Note(crate::cmd::git::restored(&done))
        }
        Request::Resume(n) => changed(&client.call(method::RUN_RESUME, run(n)).await?),
        Request::Cancel(n) => changed(&client.call(method::RUN_CANCEL, run(n)).await?),
        Request::Discard(n) => changed(&client.call(method::RUN_DISCARD, run(n)).await?),
        Request::Doctor => Msg::Doctor(client.call(method::DAEMON_DOCTOR, ()).await?),
        Request::LoadLog(search) => {
            let events = log_page(client, factory, &search).await?;
            Msg::Log { search, events }
        }
        Request::Board(call) => Msg::Board(board(client, factory, call).await),
        Request::NewChannel {
            name,
            bots,
            instructions,
        } => {
            let params = ChannelCreateParams {
                factory,
                name,
                bots,
                instructions,
            };
            Msg::ChannelMade(client.call(method::CHANNEL_CREATE, params).await?)
        }
        Request::ChangeChannel { name, change } => {
            change_channel(client, factory, name, change).await?
        }
        Request::Share(id) => {
            let _: MessageInfo = client
                .call(method::MESSAGE_SHARE, MessageShareParams { factory, id })
                .await?;
            Msg::Note("shared with the channel's bots".into())
        }
    }))
}

/// Which runs a message would start, before it's sent.
async fn preview(
    client: &Client,
    factory: Option<String>,
    channel: String,
    text: String,
) -> Result<Msg, forge::ClientError> {
    let params = PostParams {
        factory,
        channel,
        text: text.clone(),
    };
    let preview: PostPreview = client.call(method::CHANNEL_PREVIEW, params).await?;
    Ok(Msg::Preview { text, preview })
}

/// Change what a channel is for, or its bots (`/instructions`, `/add-bot`,
/// `/remove-bot`).
async fn change_channel(
    client: &Client,
    factory: Option<String>,
    name: String,
    change: ChannelChange,
) -> Result<Msg, forge::ClientError> {
    let params = ChannelUpdateParams {
        factory,
        name,
        change: change.clone(),
    };
    let now = client.call(method::CHANNEL_UPDATE, params).await?;
    Ok(Msg::ChannelChanged { now, change })
}

/// The newest messages of a channel.
async fn history(
    client: &Client,
    factory: Option<String>,
    channel: String,
) -> Result<Msg, forge::ClientError> {
    let params = HistoryParams {
        factory,
        channel: channel.clone(),
        before: None,
        limit: 200,
    };
    let messages: Vec<MessageInfo> = client.call(method::CHANNEL_HISTORY, params).await?;
    Ok(Msg::History { channel, messages })
}

/// The project interactive runs work on, if the factory has one.
async fn project(client: &Client, factory: Option<String>) -> Result<Msg, forge::ClientError> {
    let projects: Vec<ProjectInfo> = client
        .call(method::PROJECT_LIST, FactoryParams { factory })
        .await?;
    let default = projects.into_iter().find(|p| p.default);
    Ok(Msg::Project(default.map(|p| p.id)))
}

/// The newest page of the log matching `search` (spec §10.4).
async fn log_page(
    client: &Client,
    factory: Option<String>,
    search: &str,
) -> Result<Vec<EventRecord>, forge::ClientError> {
    client
        .call(
            method::EVENT_QUERY,
            EventQueryParams {
                factory,
                after_seq: None,
                before_seq: None,
                kind: None,
                text: Some(search.to_string()).filter(|s| !s.trim().is_empty()),
                limit: 500,
            },
        )
        .await
}

/// Post a message; a note only if it @mentions no bot by that name.
async fn post(client: &Client, params: PostParams) -> Result<Option<Msg>, forge::ClientError> {
    let posted: PostResult = client.call(method::CHANNEL_POST, params).await?;
    if posted.unknown_mentions.is_empty() {
        return Ok(None);
    }
    let names: Vec<String> = posted
        .unknown_mentions
        .iter()
        .map(|m| format!("@{m}"))
        .collect();
    Ok(Some(Msg::Note(format!(
        "no bot called {}",
        names.join(", ")
    ))))
}

/// The permission asks waiting on you.
async fn load_asks(client: &Client, factory: Option<String>) -> Result<Msg, forge::ClientError> {
    Ok(Msg::Asks(
        client
            .call(
                method::APPROVAL_LIST,
                ApprovalListParams {
                    factory,
                    all: false,
                    limit: 100,
                },
            )
            .await?,
    ))
}

/// Answer an ask; a refusal gives its card back.
async fn resolve(client: &Client, params: ApprovalResolveParams) -> Msg {
    let id = params.id;
    let answered: Result<ApprovalInfo, _> = client.call(method::APPROVAL_RESOLVE, params).await;
    Msg::Answered {
        id,
        reply: answered.map(|_taken| ()).map_err(|e| e.to_string()),
    }
}

/// The newest git snapshots, as a note.
async fn snapshots(client: &Client, factory: Option<String>) -> Result<Msg, forge::ClientError> {
    let found: Vec<SnapshotInfo> = client
        .call(
            method::GIT_SNAPSHOTS,
            GitSnapshotsParams { factory, limit: 5 },
        )
        .await?;
    Ok(Msg::Note(if found.is_empty() {
        "no snapshots yet".into()
    } else {
        found
            .iter()
            .map(|s| crate::cmd::git::line(s).trim().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    }))
}

fn changed(run: &RunSummary) -> Msg {
    Msg::Note(format!("run #{} is {}", run.number, run.status))
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_proto::GrantScope;

    /// forged refusing to subscribe is no factory yet only when its status
    /// lists none; else its reason is shown.
    #[test]
    fn a_refusal_with_no_factory_registered_is_a_first_launch() {
        let status = |factories: serde_json::Value| -> DaemonStatus {
            serde_json::from_value(serde_json::json!({ "version": "1", "protocol": 1,
                "pid": 1, "started_at_ms": 0, "data_dir": "/d", "socket": "/s",
                "factories": factories, "active_runs": 0 }))
            .expect("a status")
        };
        let none = status(serde_json::json!([]));
        assert!(matches!(
            unserved("why".into(), Some(&none)),
            Msg::NoFactory
        ));
        let one = status(
            serde_json::json!([{ "id": "acme", "name": "acme", "path": "/f",
            "state": "ok", "bots": 4, "channels": 1 }]),
        );
        for given in [Some(&one), None] {
            assert!(matches!(unserved("why".into(), given), Msg::Refused(w) if w == "why"));
        }
    }

    #[test]
    fn an_answer_that_never_left_gives_its_card_back() {
        let answer = Request::Resolve {
            id: 7,
            answer: GrantScope::Run,
            command: None,
        };
        assert!(matches!(
            unsent(&answer),
            Msg::Answered {
                id: 7,
                reply: Err(_)
            }
        ));
        assert!(matches!(unsent(&Request::LoadAsks), Msg::Note(_)));
    }
}
