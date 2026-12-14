//! The full-screen TUI's runtime: the terminal, the keyboard, the connection
//! to forged (kept alive across daemon restarts), and the effects the app
//! asks for. What the TUI shows and how keys behave live in `app`, `keys` and
//! `view`, which don't touch the terminal or the socket.

mod app;
mod keys;
mod theme;
mod view;

use crate::launch;
use app::{App, Effect, Msg};
use forge::Client;
use forge_proto::{
    ApprovalInfo, ApprovalListParams, ApprovalResolveParams, Check, FactoryParams,
    GitRestoreParams, GitSnapshotsParams, HistoryParams, MessageInfo, PostParams, PostPreview,
    PostResult, RestoreResult, RunListParams, RunParams, RunSummary, SnapshotInfo, SubscribeParams,
    SubscribeResult, method, notify,
};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyEvent, KeyEventKind};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;

/// How long to wait before trying to reach forged again.
const RETRY: Duration = Duration::from_secs(1);

enum Input {
    Key(KeyEvent),
    Redraw,
    App(Msg),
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
    let (tx, mut rx) = mpsc::unbounded_channel::<Input>();
    let session = Arc::new(Session::default());
    *session.factory.lock().expect("session lock poisoned") = factory;

    // Blocks on the keyboard; it ends with the process, after the TUI quits.
    let keys = tx.clone();
    std::thread::spawn(move || read_keys(&keys));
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
                if effect == Effect::Quit {
                    return Ok(());
                }
                // One short call each; the answer comes back through `tx`.
                // Calls still running when the TUI quits are dropped with it.
                tokio::spawn(perform(effect, Arc::clone(&session), tx.clone()));
            }
        }
    }
}

fn read_keys(tx: &mpsc::UnboundedSender<Input>) {
    loop {
        let input = match event::read() {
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
        Effect::Quit => return Ok(None),
    }))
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
