//! The full-screen TUI's runtime: the terminal, the keyboard, the connection
//! to forged (kept alive across daemon restarts), and the effects the app
//! asks for. What the TUI shows and how keys behave live in `app`, `keys` and
//! `view`, which don't touch the terminal or the socket.

mod app;
mod keys;
mod log;
mod shell;
mod theme;
mod view;

use crate::launch;
use app::{App, Effect, Msg};
use forge::Client;
use forge_proto::{
    ApprovalInfo, ApprovalListParams, ApprovalResolveParams, Check, EventQueryParams, EventRecord,
    FactoryParams, GitRestoreParams, GitSnapshotsParams, HistoryParams, MessageInfo,
    MessageShareParams, PostParams, PostPreview, PostResult, ProjectInfo, RestoreResult,
    RunListParams, RunParams, RunSummary, ShellRecordParams, SnapshotInfo, SubscribeParams,
    SubscribeResult, method, notify,
};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyEvent, KeyEventKind};
use ratatui::crossterm::terminal::{Clear, ClearType, EnterAlternateScreen, enable_raw_mode};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::mpsc;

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
    loop {
        terminal.draw(|frame| view::draw(frame, &app))?;
        let Some(first_input) = rx.recv().await else {
            return Ok(());
        };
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
                    Effect::Quit => return Ok(()),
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
                        tokio::spawn(record(shot, Arc::clone(&session), tx.clone()));
                    }
                    // One short call each; the answer comes back through `tx`.
                    // Calls still running when the TUI quits are dropped with it.
                    effect => {
                        tokio::spawn(perform(effect, Arc::clone(&session), tx.clone()));
                    }
                }
            }
        }
    }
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
        return note("forged isn't connected; the command wasn't recorded".into());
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
                Err(e) => {
                    if !send(Msg::Note(format!("can't subscribe: {e}"))) {
                        return;
                    }
                }
            }
        }
        *session.client.lock().expect("session lock poisoned") = None;
        if !send(Msg::Disconnected) {
            return;
        }
        tokio::time::sleep(RETRY).await;
    }
}

/// Do what the app asked and report back as a message.
async fn perform(effect: Effect, session: Arc<Session>, tx: mpsc::UnboundedSender<Input>) {
    let Some(client) = session.client() else {
        let _ = tx.send(Input::App(Msg::Note("forged isn't connected yet".into())));
        return;
    };
    let factory = session.factory();
    let reply = match call(&client, factory, effect).await {
        Ok(Some(msg)) => msg,
        Ok(None) => return,
        Err(e) => Msg::Note(format!("forge: {e}")),
    };
    // The TUI may have quit meanwhile; then nobody needs the answer.
    let _ = tx.send(Input::App(reply));
}

async fn call(
    client: &Client,
    factory: Option<String>,
    effect: Effect,
) -> Result<Option<Msg>, forge::ClientError> {
    let run = |run| RunParams {
        factory: factory.clone(),
        run,
    };
    Ok(Some(match effect {
        Effect::Post { channel, text } => {
            let posted: PostResult = client
                .call(
                    method::CHANNEL_POST,
                    PostParams {
                        factory,
                        channel,
                        text,
                    },
                )
                .await?;
            if posted.unknown_mentions.is_empty() {
                return Ok(None);
            }
            let names: Vec<String> = posted
                .unknown_mentions
                .iter()
                .map(|m| format!("@{m}"))
                .collect();
            Msg::Note(format!("no bot called {}", names.join(", ")))
        }
        Effect::Preview { channel, text } => {
            let preview: PostPreview = client
                .call(
                    method::CHANNEL_PREVIEW,
                    PostParams {
                        factory,
                        channel,
                        text: text.clone(),
                    },
                )
                .await?;
            Msg::Preview { text, preview }
        }
        Effect::LoadHistory(channel) => {
            let messages: Vec<MessageInfo> = client
                .call(
                    method::CHANNEL_HISTORY,
                    HistoryParams {
                        factory,
                        channel: channel.clone(),
                        before: None,
                        limit: 200,
                    },
                )
                .await?;
            Msg::History { channel, messages }
        }
        Effect::LoadChannels => Msg::Channels(
            client
                .call(method::CHANNEL_LIST, FactoryParams { factory })
                .await?,
        ),
        Effect::LoadBots => Msg::Bots(
            client
                .call(method::BOT_LIST, FactoryParams { factory })
                .await?,
        ),
        Effect::LoadRuns => Msg::Runs(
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
        e @ (Effect::LoadAsks | Effect::Resolve { .. }) => asks(client, factory, e).await?,
        e @ (Effect::GitSnapshots | Effect::GitRestore(_)) => git(client, factory, e).await?,
        Effect::Resume(n) => changed(&client.call(method::RUN_RESUME, run(n)).await?),
        Effect::Cancel(n) => changed(&client.call(method::RUN_CANCEL, run(n)).await?),
        Effect::Discard(n) => changed(&client.call(method::RUN_DISCARD, run(n)).await?),
        Effect::Doctor => {
            let checks: Vec<Check> = client.call(method::DAEMON_DOCTOR, ()).await?;
            Msg::Doctor(checks)
        }
        Effect::LoadLog(search) => log_page(client, factory, search).await?,
        Effect::Share(id) => {
            let _: MessageInfo = client
                .call(method::MESSAGE_SHARE, MessageShareParams { factory, id })
                .await?;
            Msg::Note("shared with the channel's bots".into())
        }
        // The event loop runs these itself.
        Effect::Quit | Effect::Shell { .. } => return Ok(None),
    }))
}

/// The newest page of the log matching `search` (spec §10.4).
async fn log_page(
    client: &Client,
    factory: Option<String>,
    search: String,
) -> Result<Msg, forge::ClientError> {
    let events: Vec<EventRecord> = client
        .call(
            method::EVENT_QUERY,
            EventQueryParams {
                factory,
                after_seq: None,
                before_seq: None,
                text: Some(search.clone()).filter(|s| !s.trim().is_empty()),
                limit: 500,
            },
        )
        .await?;
    Ok(Msg::Log { search, events })
}

/// The effects about permission asks.
async fn asks(
    client: &Client,
    factory: Option<String>,
    effect: Effect,
) -> Result<Msg, forge::ClientError> {
    Ok(match effect {
        Effect::LoadAsks => Msg::Asks(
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
        ),
        Effect::Resolve {
            id,
            answer,
            command,
        } => {
            let answered: ApprovalInfo = client
                .call(
                    method::APPROVAL_RESOLVE,
                    ApprovalResolveParams {
                        factory,
                        id,
                        answer,
                        command,
                    },
                )
                .await?;
            Msg::Note(format!("ask {} is {}", answered.id, answered.status))
        }
        other => Msg::Note(format!("forge: {other:?} isn't about asks")),
    })
}

/// The effects about git snapshots.
async fn git(
    client: &Client,
    factory: Option<String>,
    effect: Effect,
) -> Result<Msg, forge::ClientError> {
    Ok(match effect {
        Effect::GitSnapshots => {
            let found: Vec<SnapshotInfo> = client
                .call(
                    method::GIT_SNAPSHOTS,
                    GitSnapshotsParams { factory, limit: 5 },
                )
                .await?;
            Msg::Note(if found.is_empty() {
                "no snapshots yet".into()
            } else {
                found
                    .iter()
                    .map(|s| crate::cmd::git::line(s).trim().to_string())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
        }
        Effect::GitRestore(id) => {
            let done: RestoreResult = client
                .call(method::GIT_RESTORE, GitRestoreParams { factory, id })
                .await?;
            Msg::Note(crate::cmd::git::restored(&done))
        }
        other => Msg::Note(format!("forge: {other:?} isn't about git")),
    })
}

fn changed(run: &RunSummary) -> Msg {
    Msg::Note(format!("run #{} is {}", run.number, run.status))
}
