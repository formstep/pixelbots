//! The full-screen TUI's runtime: the terminal, the keyboard, the connection
//! to forged (kept alive across daemon restarts), and the effects the app
//! asks for. What the TUI shows and how keys behave live in `app`, `keys` and
//! `view`, which don't touch the terminal or the socket.

mod about;
mod activity;
mod after_limit;
mod app;
mod asks;
mod at_once;
mod board;
mod calls;
mod card_page;
mod cards;
mod clipboard;
mod commands;
mod completion;
mod composer;
mod details;
mod dialog;
mod drafts;
mod editor;
mod factory;
mod first_launch;
mod focus;
mod folds;
mod install;
mod keys;
mod knowledge;
mod log;
mod looking;
mod memory;
mod mentions;
mod messages;
mod mouse;
mod new_factory;
mod new_project;
mod not_done;
mod notices;
mod opening;
mod out_of_date;
mod page_prompt;
mod panes;
mod picked;
mod places;
mod plan;
mod project;
mod project_files;
mod projects;
mod roll_call;
mod routines;
mod saying_no;
mod screens;
mod secrets;
mod selection;
mod settings;
mod settling;
mod shell;
mod spots;
#[cfg(test)]
pub(crate) mod stands;
mod syntax;
mod team;
mod theme;
mod to_card;
mod view;
mod waiting;
mod wheel;
mod work;
mod yours;

use crate::launch;
use app::{App, Editing, Effect, Msg, Request};
use forge::Client;
use forge::folders::Here;
use forge::when::now_ms;
use forge_proto::{
    DaemonStatus, FactoryParams, PostResult, ProjectInfo, ShellRecordParams, SubscribeParams,
    SubscribeResult, method, notify,
};
use memory::{MemoryCall, MemoryEdit};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, KeyEvent, KeyEventKind, MouseEvent, MouseEventKind,
};
use ratatui::crossterm::terminal::{Clear, ClearType, EnterAlternateScreen, enable_raw_mode};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime};
use tokio::sync::mpsc;
use tokio::task::JoinSet;
use wheel::Turn;

/// How long a frame of what moves on screen lasts.
const FRAME: Duration = Duration::from_millis(220);

/// How old what no event tells of gets on screen before it's read again.
const READ_AGAIN: Duration = Duration::from_secs(5);

/// Put `text` on the clipboard, and say why if it can't be.
async fn copy(text: String, tx: mpsc::UnboundedSender<Input>) {
    let copied = tokio::task::spawn_blocking(move || clipboard::copy(&text)).await;
    if let Ok(Err(why)) = copied {
        let _ = tx.send(Input::App(Msg::Note(format!("couldn't copy that: {why}"))));
    }
}

/// How long to wait before trying to reach forged again.
const RETRY: Duration = Duration::from_secs(1);

enum Input {
    Key(KeyEvent),
    /// Text pasted in one go, newlines and all.
    Paste(String),
    Mouse(MouseEvent),
    Wheel(Turn),
    App(Msg),
}

/// `first` and everything already waiting after it, all of it taken before
/// the screen is drawn again: a fast stream of deltas doesn't redraw once
/// per word.
fn with_waiting(first: Input, rx: &mut mpsc::UnboundedReceiver<Input>) -> Vec<Input> {
    let mut inputs = vec![first];
    while let Ok(more) = rx.try_recv() {
        queue(&mut inputs, more);
    }
    inputs
}

/// `input` after those waiting. Turns of the wheel in a row are one: what
/// they pass on the way isn't drawn, so nothing is asked for it.
fn queue(waiting: &mut Vec<Input>, input: Input) {
    match (waiting.last_mut(), input) {
        (Some(Input::Wheel(turn)), Input::Wheel(next)) => *turn = turn.and(next),
        (_, input) => waiting.push(input),
    }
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
    let (data, now) = (forge_proto::paths::data_dir(), SystemTime::now());
    tokio::task::block_in_place(|| opening::copies::remove_old(&data, now));
    let mut terminal = ratatui::init();
    take_pastes();
    release_mouse_on_panic();
    let result = event_loop(&mut terminal, first, factory).await;
    release_mouse();
    release_pastes();
    ratatui::restore();
    result
}

/// Have a paste come as one piece of text rather than as keys, so a
/// newline in it is text, not `⏎`. Best effort: a terminal that can't
/// sends the keys.
fn take_pastes() {
    let _ = ratatui::crossterm::execute!(std::io::stdout(), EnableBracketedPaste);
}

/// Let the terminal send pastes as keys again.
fn release_pastes() {
    let _ = ratatui::crossterm::execute!(std::io::stdout(), DisableBracketedPaste);
}

/// Take the mouse from the terminal. Best effort: a terminal without a
/// mouse just doesn't report one.
fn capture_mouse() {
    let _ = ratatui::crossterm::execute!(std::io::stdout(), EnableMouseCapture);
}

/// Give the mouse back to the terminal. Best effort, as taking it is.
fn release_mouse() {
    let _ = ratatui::crossterm::execute!(std::io::stdout(), DisableMouseCapture);
}

/// ratatui puts the screen back when the TUI panics, but not the mouse:
/// give that back first, or the shell after it gets mouse reports as text.
fn release_mouse_on_panic() {
    let restore = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        release_mouse();
        release_pastes();
        restore(info);
    }));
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

    // What `!` lines complete from, read once: now, so it's there by the
    // time you type one. Nobody waits for it; a completion asked for
    // before it's done reads it itself.
    let sources = Arc::new(OnceLock::new());
    let warmed = Arc::clone(&sources);
    tokio::task::spawn_blocking(move || {
        warmed.get_or_init(shell::complete::Sources::load);
    });

    let (mut app, mut kept) = opened(terminal)?;
    // Calls to forged: dropped (cancelled) with the TUI; nobody needs
    // their answers then.
    let mut calls = JoinSet::new();
    // Your shell commands being recorded: waited for when you quit.
    let mut records = JoinSet::new();
    // Frames for what moves on screen; it's only waited on while something
    // does, so a still screen is never drawn again for nothing.
    let mut frames = every(FRAME);
    let mut again = every(READ_AGAIN);
    loop {
        app.now_ms = now_ms();
        let shown = terminal.draw(|frame| view::draw(frame, &app))?;
        app.drawn(Instant::now());
        if let Some(text) = app.selected_text(shown.buffer) {
            calls.spawn(copy(text, tx.clone()));
        }
        let next = tokio::select! {
            input = rx.recv() => input,
            _ = frames.tick(), if app.animating() => Some(Input::App(Msg::Tick)),
            _ = again.tick(), if !app.out_of_date().is_empty() => Some(Input::App(Msg::ReadAgain)),
        };
        let Some(first_input) = next else {
            return Ok(());
        };
        // Reap what finished, so the sets don't grow.
        while calls.try_join_next().is_some() {}
        while records.try_join_next().is_some() {}
        for input in with_waiting(first_input, &mut rx) {
            let effects = take(&mut app, input);
            session.last_seq.store(app.last_seq, Ordering::Relaxed);
            for effect in effects {
                match effect {
                    Effect::Quit => {
                        keep_display(&mut app, &mut kept);
                        return finish_recording(&mut records).await;
                    }
                    Effect::Shell { channel, command } => {
                        let folder = shell_folder(&session).await;
                        // Your command gets the terminal as it was: no mouse
                        // reports typed into it.
                        release_mouse();
                        let ran = set_aside(terminal, &gate, || {
                            shell::on_your_terminal(&command, &folder)
                        })?;
                        if app.mouse_captured {
                            capture_mouse();
                        }
                        // The window may have been resized meanwhile, with
                        // nobody reading the terminal's events.
                        let size = terminal.size()?;
                        app.update(Msg::Resized {
                            width: size.width,
                            height: size.height,
                        });
                        let shot = Shot {
                            channel,
                            command,
                            folder,
                            ran,
                        };
                        records.spawn(record(shot, Arc::clone(&session), tx.clone()));
                    }
                    Effect::Edit(what) => {
                        let edit = editing(terminal, &gate, &session, &mut app, what).await?;
                        if let Some(request) = edit {
                            let session = Arc::clone(&session);
                            calls.spawn(calls::perform(request, session, tx.clone()));
                        }
                    }
                    Effect::CaptureMouse => capture_mouse(),
                    Effect::ReleaseMouse => release_mouse(),
                    Effect::OpenPage(page) => forge::web::open(&page),
                    Effect::Open(what) => {
                        let session = Arc::clone(&session);
                        calls.spawn(calls::opening::perform(what, session, tx.clone()));
                    }
                    Effect::Complete { line, folder } => {
                        calls.spawn(complete(line, folder, Arc::clone(&sources), tx.clone()));
                    }
                    // One short call each; the answer comes back through `tx`.
                    Effect::Request(request) => {
                        calls.spawn(calls::perform(request, Arc::clone(&session), tx.clone()));
                    }
                }
            }
        }
        keep_display(&mut app, &mut kept);
    }
}

/// Hand the app its next input, and the time: the screen may have stood
/// still for long.
fn take(app: &mut App, input: Input) -> Vec<Effect> {
    app.now_ms = now_ms();
    match input {
        Input::Key(key) => app.key(key),
        Input::Paste(text) => app.paste(&text),
        Input::Mouse(mouse) => app.mouse(mouse),
        Input::Wheel(turn) => app.wheel(turn),
        Input::App(msg) => app.update(msg),
    }
}

/// A tick `every` so often; those missed meanwhile are never made up for.
fn every(period: Duration) -> tokio::time::Interval {
    let mut ticks = tokio::time::interval(period);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    ticks
}

/// The app as it opens: this Mac's display, read once (and written again
/// whenever it changes), at the terminal's size, with the mouse if the
/// display takes it.
fn opened(terminal: &DefaultTerminal) -> anyhow::Result<(App, settings::Kept)> {
    let (kept, display) = settings::Kept::read(forge_proto::paths::data_dir().join(settings::FILE));
    let mut app = App::with_display(display, settings::no_color_set());
    app.settings.characters = settings::characters_here();
    let size = terminal.size()?;
    app.update(Msg::Resized {
        width: size.width,
        height: size.height,
    });
    if app.mouse_captured {
        capture_mouse();
    }
    Ok((app, kept))
}

/// Write the app's display to `tui.toml` if it changed: at once, so a
/// crash keeps it; what went wrong is a note.
fn keep_display(app: &mut App, kept: &mut settings::Kept) {
    let now = app.display();
    if !kept.differs(now) {
        return;
    }
    // A small file, but a write all the same: off the async threads.
    if let Err(e) = tokio::task::block_in_place(|| kept.keep(now)) {
        app.note(&format!("the display settings weren't saved: {e:#}"));
    }
}

/// The longest quitting waits for your shell commands to be recorded.
const RECORDING_GRACE: Duration = Duration::from_secs(5);

/// Let the shell commands you ran reach forged before the TUI goes: what
/// you ran is part of the chat's record (spec §6.5). Said once the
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
            Ok(Event::Paste(text)) => Input::Paste(text),
            // The pointer just moving does nothing here, nor does a turn
            // sideways; passing them on would draw a still screen again at
            // every one.
            Ok(Event::Mouse(mouse)) => match (mouse.kind, Turn::of(mouse)) {
                (_, Some(turn)) => Input::Wheel(turn),
                (
                    MouseEventKind::Moved
                    | MouseEventKind::ScrollLeft
                    | MouseEventKind::ScrollRight,
                    None,
                ) => continue,
                (_, None) => Input::Mouse(mouse),
            },
            Ok(Event::Resize(width, height)) => Input::App(Msg::Resized { width, height }),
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
    release_pastes();
    ratatui::restore();
    // It blocks this thread until you're back; the connection runs on others.
    let out = tokio::task::block_in_place(job);
    enable_raw_mode()?;
    ratatui::crossterm::execute!(
        std::io::stdout(),
        EnterAlternateScreen,
        Clear(ClearType::All),
        EnableBracketedPaste
    )?;
    // A new terminal draws everything again, without asking the terminal
    // where its cursor is (some never answer).
    *terminal = ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(std::io::stdout()))?;
    drop(held);
    gate.resume();
    Ok(out)
}

/// Edit a skill change's or a memory's text in your editor, the terminal
/// given back after as it was; what to send, if you changed it. What went
/// wrong is a note.
async fn editing(
    terminal: &mut DefaultTerminal,
    gate: &KeyGate,
    session: &Session,
    app: &mut App,
    what: Editing,
) -> anyhow::Result<Option<Request>> {
    release_mouse();
    let done = match what {
        Editing::Proposal(id) => edit_proposal(terminal, gate, session, id).await,
        Editing::Memory(memory) => edit_memory(terminal, gate, memory),
        Editing::Template { bot, text } => edit_template(terminal, gate, app, bot, &text),
        Editing::Starter { bot, text } => edit_starter(terminal, gate, app, &bot, &text),
    };
    // Your editor may have been open for long.
    app.now_ms = now_ms();
    if app.mouse_captured {
        capture_mouse();
    }
    let size = terminal.size()?;
    app.update(Msg::Resized {
        width: size.width,
        height: size.height,
    });
    Ok(match done {
        Ok(None) => {
            app.note("nothing changed: the text is as it was");
            None
        }
        Err(e) => {
            app.note(&format!("{e}"));
            None
        }
        Ok(edit) => edit,
    })
}

/// Open a memory's text, or nothing for a new one, in your editor on your
/// terminal; what you save is kept.
fn edit_memory(
    terminal: &mut DefaultTerminal,
    gate: &KeyGate,
    memory: MemoryEdit,
) -> anyhow::Result<Option<Request>> {
    let editor = editor::yours();
    let saved = set_aside(terminal, gate, || {
        editor::edit_with(&editor, &memory.text, ".md")
    })??;
    Ok(saved.map(|text| Request::Memory(MemoryCall::Save(MemoryEdit { text, ..memory }))))
}

/// Open a template's bot's `bot.toml` in your editor on your terminal;
/// what you save goes to forged as a narrowing of the bot, which the form
/// shows once forged has checked it.
fn edit_template(
    terminal: &mut DefaultTerminal,
    gate: &KeyGate,
    app: &mut App,
    bot: String,
    text: &str,
) -> anyhow::Result<Option<Request>> {
    let editor = editor::yours();
    let saved = set_aside(terminal, gate, || editor::edit_with(&editor, text, ".toml"))??;
    let Some(saved) = saved else {
        return Ok(None);
    };
    match app.narrowed(bot, saved) {
        Some(request) => Ok(Some(request)),
        None => anyhow::bail!("the template's form was closed; nothing was sent"),
    }
}

/// Open a starter bot's `bot.toml`, as you last narrowed it, in your
/// editor on your terminal; what you save goes to forged to check, and
/// first launch's list shows what it came to.
fn edit_starter(
    terminal: &mut DefaultTerminal,
    gate: &KeyGate,
    app: &mut App,
    bot: &str,
    text: &str,
) -> anyhow::Result<Option<Request>> {
    let editor = editor::yours();
    let saved = set_aside(terminal, gate, || editor::edit_with(&editor, text, ".toml"))??;
    let Some(saved) = saved else {
        return Ok(None);
    };
    match app.starter_narrowed(bot, saved) {
        Some(request) => Ok(Some(request)),
        None => anyhow::bail!("first launch's form was closed; nothing was sent"),
    }
}

/// Open a skill change's text, as forged has it now, in your editor on
/// your terminal; what you save is the edit to send.
async fn edit_proposal(
    terminal: &mut DefaultTerminal,
    gate: &KeyGate,
    session: &Session,
    id: u64,
) -> anyhow::Result<Option<Request>> {
    let Some(client) = session.client() else {
        anyhow::bail!("Forge's background service isn't connected yet");
    };
    let params = forge_proto::ApprovalParams {
        factory: session.factory(),
        id,
    };
    let text: forge_proto::ProposalText = client.call(method::PROPOSAL_GET, params).await?;
    let editor = editor::yours();
    let saved = set_aside(terminal, gate, || {
        editor::edit_with(&editor, &text.content, ".md")
    })??;
    Ok(saved.map(|content| Request::EditProposal { id, content }))
}

/// What the `!` line you're typing could become (spec §6.5), worked out
/// on a blocking thread from this Mac's folders, `$PATH` and shell
/// history. It runs nothing and calls nobody: forged never sees it.
async fn complete(
    line: String,
    folder: Option<PathBuf>,
    sources: Arc<OnceLock<shell::complete::Sources>>,
    tx: mpsc::UnboundedSender<Input>,
) {
    let typed = line.clone();
    let found = tokio::task::spawn_blocking(move || {
        let folder = folder.or_else(|| std::env::current_dir().ok());
        let sources = sources.get_or_init(shell::complete::Sources::load);
        shell::complete::complete(&typed, &folder.unwrap_or_default(), sources)
    });
    if let Ok(items) = found.await {
        // The TUI may have quit meanwhile; then nobody needs them.
        let _ = tx.send(Input::App(Msg::ShellCompleted { line, items }));
    }
}

/// Where your `!` commands run: the folder of the project you started the
/// TUI in, else the main project's, else where you started it.
async fn shell_folder(session: &Session) -> PathBuf {
    match session.client() {
        Some(client) => shell_folder_from(&client, session.factory()).await,
        None => std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
    }
}

/// [`shell_folder`], asked of forged.
async fn shell_folder_from(client: &Client, factory: Option<String>) -> PathBuf {
    let here = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let projects: Vec<ProjectInfo> = client
        .call(method::PROJECT_LIST, FactoryParams { factory })
        .await
        .unwrap_or_default();
    let path = |p: &ProjectInfo| p.path.as_ref().map(PathBuf::from);
    let started_in = projects
        .iter()
        .filter_map(path)
        .find(|p| here.starts_with(p));
    let main = || projects.iter().find(|p| p.main).and_then(path);
    started_in.or_else(main).unwrap_or(here)
}

/// A command you ran with `!` and what came of it.
struct Shot {
    channel: String,
    command: String,
    folder: PathBuf,
    ran: std::io::Result<shell::Ran>,
}

/// Put a `!` command and its output in the chat (spec §6.5).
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
        note(e.to_string());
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
            None => launch::reconnect().await,
        };
        // What to say once this connection is over: forged gone, unless it
        // answered and refused to serve a factory here.
        let over = match connected {
            Err(e) => vec![out_of_reach(&e)],
            Ok(mut c) => {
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
                        if let Some(c) = session.client()
                            && let Some(build) = launch::check_build(&c).await
                            && !send(Msg::AnotherBuild(build.detail))
                        {
                            return;
                        }
                        while let Some(n) = notes.recv().await {
                            let msg = match n.method.as_str() {
                                notify::EVENT => {
                                    serde_json::from_value(n.params).ok().map(Msg::Event)
                                }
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
                        vec![Msg::Disconnected]
                    }
                    Err(e) => {
                        let status = match &e {
                            forge::ClientError::Rpc(_) => {
                                c.call(method::DAEMON_STATUS, ()).await.ok()
                            }
                            _ => None,
                        };
                        subscribe_failed(e, status.as_ref()).await
                    }
                }
            }
        };
        *session.client.lock().expect("session lock poisoned") = None;
        for msg in over {
            if !send(msg) {
                return;
            }
        }
        tokio::time::sleep(RETRY).await;
    }
}

/// What the TUI is told when connecting again failed with `e`: forged is
/// gone, unless one of a version this TUI doesn't speak answered, as after
/// an upgrade with the TUI open. That one stays, so waiting won't help.
fn out_of_reach(e: &anyhow::Error) -> Msg {
    let refused = e.downcast_ref::<forge::ClientError>();
    if refused.is_some_and(forge::ClientError::is_another_version) {
        Msg::AnotherVersion
    } else {
        Msg::Disconnected
    }
}

/// What the TUI is told when subscribing failed with `e`: forged refusing
/// is forged up but serving no factory here ([`unserved`]), not an outage;
/// anything else is forged gone.
async fn subscribe_failed(e: forge::ClientError, status: Option<&DaemonStatus>) -> Vec<Msg> {
    match e {
        forge::ClientError::Rpc(refused) => vec![unserved(refused.message, status).await],
        e => vec![
            Msg::Note(format!("can't subscribe: {e}")),
            Msg::Disconnected,
        ],
    }
}

/// forged refused to serve a factory here, saying `why`: none is
/// registered yet (its status lists none), or it can't tell which.
async fn unserved(why: String, status: Option<&DaemonStatus>) -> Msg {
    if status.is_none_or(|s| !s.factories.is_empty()) {
        return Msg::Refused(why);
    }
    // It looks for the Git checkout you're in, on a disk that may be slow.
    match tokio::task::spawn_blocking(Here::now).await {
        Ok(here) => Msg::NoFactory(here),
        Err(e) => Msg::Refused(format!("{why}; looking where you are failed: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An upgrade with the TUI open: forged runs, and won't be heard from.
    #[test]
    fn a_forged_of_another_version_isnt_one_thats_off() {
        let refused = |code| {
            let e = forge_proto::RpcError::new(code, "protocol 17 isn't supported");
            out_of_reach(&forge::ClientError::Rpc(e).into())
        };
        let another = refused(forge_proto::code::VERSION_MISMATCH);
        assert!(matches!(another, Msg::AnotherVersion));
        let other = refused(forge_proto::code::FORBIDDEN);
        assert!(matches!(other, Msg::Disconnected));
        let gone = forge::ClientError::Closed.into();
        assert!(matches!(out_of_reach(&gone), Msg::Disconnected));
    }

    /// forged refusing to subscribe is no factory yet only when its status
    /// lists none; else its reason is shown.
    #[tokio::test]
    async fn a_refusal_with_no_factory_registered_is_a_first_launch() {
        let status = |factories: serde_json::Value| -> DaemonStatus {
            serde_json::from_value(serde_json::json!({ "version": "1", "protocol": 1,
                "pid": 1, "started_at_ms": 0, "data_dir": "/d", "socket": "/s",
                "factories": factories, "active_runs": 0 }))
            .expect("a status")
        };
        let none = status(serde_json::json!([]));
        assert!(matches!(
            unserved("why".into(), Some(&none)).await,
            Msg::NoFactory(_)
        ));
        let one = status(
            serde_json::json!([{ "id": "acme", "name": "acme", "path": "/f",
            "state": "ok", "bots": 4 }]),
        );
        for given in [Some(&one), None] {
            assert!(matches!(unserved("why".into(), given).await, Msg::Refused(w) if w == "why"));
        }
    }

    /// A refusal is forged up: never "forged down"; a closed connection is.
    #[tokio::test]
    async fn only_a_subscription_forged_couldnt_answer_is_forged_down() {
        let refused = forge::ClientError::Rpc(forge_proto::RpcError::new(
            forge_proto::code::CONFLICT,
            "no factory is registered",
        ));
        let said = subscribe_failed(refused, None).await;
        assert!(
            matches!(said.as_slice(), [Msg::Refused(w)] if w == "no factory is registered"),
            "{said:?}"
        );
        let said = subscribe_failed(forge::ClientError::Closed, None).await;
        assert!(
            matches!(said.as_slice(), [Msg::Note(n), Msg::Disconnected]
                if n == "can't subscribe: forged closed the connection"),
            "{said:?}"
        );
    }

    /// Notches already waiting when the first is taken are one turn; a key
    /// between two keeps its place.
    #[test]
    fn turns_of_the_wheel_in_a_row_are_one() {
        let turn = |notches| {
            let at = ratatui::layout::Position::new(60, 10);
            Input::Wheel(Turn { at, notches })
        };
        let mut waiting = vec![turn(1)];
        let key = Input::Key(KeyEvent::from(event::KeyCode::Esc));
        for input in [turn(1), turn(1), key, turn(-1), turn(-1)] {
            queue(&mut waiting, input);
        }
        assert!(
            matches!(
                waiting.as_slice(),
                [Input::Wheel(down), Input::Key(_), Input::Wheel(up)]
                    if (down.notches, up.notches) == (3, -2)
            ),
            "three down, a key, two up"
        );
    }
}
