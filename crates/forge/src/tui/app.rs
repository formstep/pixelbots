//! The TUI's state and how it changes. No terminal, no socket: messages come
//! in, the state changes, and effects for the runtime to perform come out.
//! That keeps every behavior testable without a screen or a daemon.

use super::activity::Activity;
use super::asks::Asks;
use super::automations::{AutomationCall, AutomationsMsg, AutomationsTab};
use super::board::{Awaiting, Board, BoardCall, BoardMsg};
use super::completion::{Completing, Item};
pub use super::composer::{Composer, ComposerMode};
use super::details::Details;
use super::files::{FilesCall, FilesMsg, FilesTab};
use super::first_launch::{LaunchForm, StarterCall, StarterMsg};
use super::install::{InstallForm, TemplateCall, TemplateMsg};
use super::log::EventLog;
use super::memory::{MemoryCall, MemoryEdit, MemoryTab};
use super::messages::{ChannelLog, Page, Place};
use super::new_factory::{Made, NewFactory, Plan};
use super::panes::Panes;
pub use super::screens::{Focus, RunsTab, Screen};
use super::secrets::{SecretCall, SecretsMsg, SecretsPage};
use super::selection::Selection;
use super::settings::Settings;
use super::setups::{SetupCall, SetupMsg};
use super::spots::Spots;
use super::view::Laid;
use crate::replies::{Replies, Stream};
use forge::folders::Here;
use forge_proto::{
    ApprovalInfo, BotInfo, ChannelChange, ChannelInfo, Check, EventRecord, GrantScope, MemoryList,
    MessageInfo, PostPreview, ProjectInfo, RunChanged, RunDelta, RunDetail, RunStatus, RunSummary,
    ToolCalled,
};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Connection {
    Connecting,
    Connected {
        daemon: String,
        factory: String,
        build: Build,
    },
    /// forged went away; the runtime keeps trying.
    Lost,
    /// forged runs, but in a version this TUI doesn't speak: one of them was
    /// upgraded, or went back, while this was open.
    AnotherVersion,
    /// forged answers, but no factory is registered yet; the runtime keeps
    /// trying, so one made meanwhile opens here.
    NoFactory,
    /// forged answers, but won't serve a factory here, for this reason
    /// (several are registered and none was named, or the one named isn't).
    Refused(String),
}

/// Which build of forged answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Build {
    /// The one this forge would start, as far as is known.
    This,
    /// Another, such as the one that ran before an upgrade.
    Another,
}

/// Something the runtime should do for the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// A call to forged; its answer comes back as a [`Msg`].
    Request(Request),
    /// Run a command on your terminal and record it in `channel` (spec §6.5).
    Shell {
        channel: String,
        command: String,
    },
    /// Work out what the `!` line you're typing could become, off the key
    /// path and on this Mac only; the answer is [`Msg::ShellCompleted`].
    /// Never a call to forged.
    Complete {
        line: String,
        /// Where `!` runs, if known yet: paths complete from there.
        folder: Option<PathBuf>,
    },
    /// Open a text in your editor, setting the TUI aside until you close
    /// it.
    Edit(Editing),
    /// Take the mouse from the terminal (`/mouse`).
    CaptureMouse,
    /// Give the mouse back to the terminal (`/mouse`).
    ReleaseMouse,
    /// Open a web page in your browser: a server's sign-in page
    /// (`/connect`).
    OpenPage(String),
    Quit,
}

/// What your editor opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Editing {
    /// A skill change's text, by approval; what you save replaces it
    /// (`proposal.edit`).
    Proposal(u64),
    /// A memory, or an empty one; what you save is kept (`memory.update`,
    /// `memory.create`).
    Memory(MemoryEdit),
    /// A template's bot's `bot.toml`, in `/install`'s form; what you save
    /// narrows the bot, if forged finds it does (spec §13.2, `p`).
    Template { bot: String, text: String },
    /// A starter bot's `bot.toml`, in first launch's form; the same.
    Starter { bot: String, text: String },
}

/// A call to forged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Post {
        channel: String,
        text: String,
    },
    /// Ask which runs a message would start, before posting it.
    Preview {
        channel: String,
        text: String,
    },
    LoadHistory(String),
    /// Load the page of a channel's messages before the one numbered
    /// `before`.
    LoadOlder {
        channel: String,
        before: i64,
    },
    LoadChannels,
    LoadBots,
    LoadRuns,
    /// Load one run with its steps, for the Runs screen's detail.
    LoadRun(u64),
    /// Load the project interactive runs work on, for the header.
    LoadProject,
    /// Load the factory's projects and their folders, for Settings.
    LoadProjects,
    /// Make a linked project the default on this Mac.
    MakeDefault(String),
    /// Load your handle, to complete `@` with.
    LoadMe,
    /// Load the folder your `!` commands run in, to complete paths from.
    LoadShellFolder,
    /// Load the tool calls of the log, to show under bots' messages.
    LoadActivity,
    /// Load the permission asks waiting on you.
    LoadAsks,
    /// Answer an ask, with the command as you edited it.
    Resolve {
        id: u64,
        answer: GrantScope,
        command: Option<String>,
    },
    /// Replace a skill change's text with yours.
    EditProposal {
        id: u64,
        content: String,
    },
    /// List the git snapshots, as a note.
    GitSnapshots,
    /// Put a git snapshot back.
    GitRestore(u64),
    Resume(u64),
    Cancel(u64),
    Discard(u64),
    Doctor,
    /// Share a message hidden from bots with them.
    Share(String),
    /// Make a factory, where there's none yet.
    NewFactory(Plan),
    /// Have bots work on the code in a folder (`/link-project`).
    LinkProject(PathBuf),
    /// One a form sent, which waits to hear what came of it.
    Filled(Box<Request>),
    /// Make a channel (`/new-channel`).
    NewChannel {
        name: String,
        bots: Vec<String>,
        instructions: Option<String>,
    },
    /// Change a channel: what it's for, or its bots.
    ChangeChannel {
        name: String,
        change: ChannelChange,
    },
    /// Load the newest page of the log for a search.
    LoadLog(String),
    /// A bot's memories, for its Memory tab.
    Memory(MemoryCall),
    /// The secrets and servers Settings lists, a value set or deleted, or
    /// a server connected.
    Secrets(SecretCall),
    /// The Files screen's list, a file's text, or a pin.
    Files(FilesCall),
    Board(BoardCall),
    /// The Runs screen's automations: listed, switched, started, paused.
    Automations(AutomationCall),
    /// `/install`'s form: a template previewed, or installed.
    Template(TemplateCall),
    /// First launch's form: starter bots suggested, checked or added.
    Starter(StarterCall),
    /// `/setup`: bots' setups listed, or one started.
    Setup(SetupCall),
}

/// Something that happened, for the app to take in.
#[derive(Debug, Clone)]
pub enum Msg {
    Connected {
        daemon: String,
        factory: String,
    },
    Disconnected,
    /// The forged connected to isn't the build this forge would start;
    /// what to do about it, in words.
    AnotherBuild(String),
    /// The forged that answers speaks no protocol this TUI does.
    AnotherVersion,
    /// forged answers, but no factory is registered; where you are is what
    /// Forge suggests one from.
    NoFactory(Here),
    /// What came of making one.
    FactoryMade(Made),
    /// forged answers, but won't serve a factory here, and says why.
    Refused(String),
    Event(EventRecord),
    Delta(RunDelta),
    /// A channel's newest messages.
    History {
        channel: String,
        page: Page,
    },
    /// The messages of a channel before the loaded ones, or why they
    /// didn't load.
    Older {
        channel: String,
        answer: Result<Page, String>,
    },
    Channels(Vec<ChannelInfo>),
    /// forged made the channel you asked for.
    ChannelMade(ChannelInfo),
    /// forged changed a channel as you asked; this is the channel now.
    ChannelChanged {
        now: ChannelInfo,
        change: ChannelChange,
    },
    Bots(Vec<BotInfo>),
    Runs(Vec<RunSummary>),
    Run(Box<RunDetail>),
    /// The factory's default project, if it has one.
    Project(Option<String>),
    /// The factory's projects and their folders, or why forged couldn't
    /// list them.
    Projects(Result<Vec<ProjectInfo>, String>),
    /// The project you made the default, or why it isn't.
    DefaultProject(Result<ProjectInfo, String>),
    /// The folder your `!` commands run in.
    ShellFolder(PathBuf),
    /// Your handle on this Mac, if you set one (spec §6.2).
    Me(Option<String>),
    /// What a `!` line could become, from the runtime.
    ShellCompleted {
        line: String,
        items: Vec<Item>,
    },
    /// `tool.called` events from the log.
    Activity(Vec<EventRecord>),
    Asks(Vec<ApprovalInfo>),
    Doctor(Vec<Check>),
    /// A page of the log for a search.
    Log {
        search: String,
        events: Vec<EventRecord>,
    },
    /// A bot's memories, for its Memory tab.
    Memories {
        bot: String,
        list: MemoryList,
    },
    /// What forged said of the secrets and servers.
    Secrets(SecretsMsg),
    Preview {
        text: String,
        preview: PostPreview,
    },
    /// A line from the client itself, shown in the current channel.
    Note(String),
    /// Why the folder you named isn't linked.
    NotLinked(String),
    /// What came of a request a form sent.
    Filled(Box<super::dialog::form::Answered>),
    /// Time passed while something on screen moves: the next frame.
    Tick,
    /// The terminal's size, at the start and whenever it changes.
    Resized {
        width: u16,
        height: u16,
    },
    /// forged's reply to your answer to an ask: that it took it, or why it
    /// refused (then the ask is yours to answer again).
    Answered {
        id: u64,
        reply: Result<(), String>,
    },
    Board(BoardMsg),
    Files(FilesMsg),
    Automations(AutomationsMsg),
    /// What forged said for `/install`'s form.
    Template(TemplateMsg),
    /// What forged said for first launch's form.
    Starter(StarterMsg),
    /// What forged said for `/setup`.
    Setup(SetupMsg),
}

/// How long a card is on screen before it takes keys, so a key pressed as
/// it appears (while typing, or a double press) answers nothing.
pub const CARD_SETTLE: Duration = Duration::from_millis(400);
/// The lines a terminal needs for a card to say what it asks, or that it
/// leaves something out: in a shorter one it takes no keys.
pub const CARD_HEIGHT: u16 = 14;

#[derive(Debug)]
pub struct App {
    pub screen: Screen,
    pub focus: Focus,
    /// Which screens show their details (spec §17.1).
    pub details: Details,
    pub connection: Connection,
    /// Shared channels in sidebar order (`all` first).
    pub channels: Vec<String>,
    /// What forged says of each channel: its bots and what it's for.
    pub about: HashMap<String, ChannelInfo>,
    /// The project interactive runs work on, for the header.
    pub project: Option<String>,
    pub bots: Vec<BotInfo>,
    /// The open channel: a shared one, or `@bot` for a bot chat.
    pub current: String,
    pub logs: HashMap<String, ChannelLog>,
    /// Bots' replies being written right now.
    replies: Replies,
    pub runs: Vec<RunSummary>,
    pub run_cursor: usize,
    /// The run last loaded with its steps; shown while it's the selected one.
    pub detail: Option<RunDetail>,
    /// The first of the selected run's steps shown, once pgup scrolled
    /// them; `None` follows the newest.
    pub steps_from: Option<usize>,
    /// What bots did with their tools, by run.
    pub activity: Activity,
    pub runs_tab: RunsTab,
    /// The Runs screen's automations tab.
    pub automations: AutomationsTab,
    /// The log tab: every event, searchable.
    pub log: EventLog,
    pub composer: Composer,
    /// The message of yours `↑` brought back into the composer, by its
    /// number; it counts while the composer holds it unchanged.
    pub(super) recalled: Option<i64>,
    /// Where the open chat is scrolled to.
    pub place: Place,
    /// The mention's message that `o` looks for in it.
    pub(super) sought: Option<super::mentions::Sought>,
    /// What the chats say, as last laid out.
    pub(super) laid: Laid,
    /// The text you're selecting with the mouse, or just did.
    pub(super) selection: Option<Selection>,
    /// What's asked over the page, which has the keys while it is.
    pub dialog: Option<super::dialog::Dialog>,
    /// Where the parts of the screen stand, as last drawn.
    pub(super) spots: Spots,
    /// Newest event seen; resubscribing starts after it.
    pub last_seq: i64,
    /// The asks waiting on you, and what you did with each so far.
    pub asks: Asks,
    /// The item Waiting has selected.
    pub waiting_at: super::waiting::Selection,
    /// The Board screen.
    pub board: Board,
    /// The Memory tab of a bot.
    pub memory: MemoryTab,
    /// The Settings screen's secrets and servers.
    pub secrets: SecretsPage,
    /// The Files screen.
    pub files: FilesTab,
    /// `/install`'s form, while it's open.
    pub install: Option<InstallForm>,
    /// What Forge asks while there's no factory.
    pub new_factory: Option<NewFactory>,
    /// First launch's form, while it's open.
    pub launch: Option<LaunchForm>,
    /// First launch's form opened by itself once: it doesn't again.
    pub launch_offered: bool,
    /// The completion list's memory: what you picked or closed, and what
    /// your `!` line could become.
    pub completing: Completing,
    /// Your handle, if you set one: `@` completes it beside `@you`.
    pub handle: Option<String>,
    /// The folder your `!` commands run in, once forged said.
    pub shell_folder: Option<PathBuf>,
    /// Which frame what moves on screen is at; a tick is one frame.
    pub frame: usize,
    /// The terminal's size and how wide you dragged the sidebar.
    pub panes: Panes,
    /// Whether the TUI has the mouse (to drag the divider and scroll);
    /// `/mouse` gives it back to the terminal.
    pub mouse_captured: bool,
    /// The Settings screen, and the colors it switches.
    pub settings: Settings,
}

impl Default for App {
    fn default() -> Self {
        Self {
            screen: Screen::Chat,
            focus: Focus::Typing,
            details: Details::default(),
            connection: Connection::Connecting,
            channels: vec!["all".into()],
            about: HashMap::new(),
            project: None,
            bots: Vec::new(),
            current: "all".into(),
            logs: HashMap::new(),
            replies: Replies::default(),
            runs: Vec::new(),
            run_cursor: 0,
            detail: None,
            steps_from: None,
            activity: Activity::default(),
            runs_tab: RunsTab::default(),
            automations: AutomationsTab::default(),
            log: EventLog::default(),
            composer: Composer::default(),
            recalled: None,
            place: Place::default(),
            sought: None,
            last_seq: 0,
            asks: Asks::default(),
            waiting_at: super::waiting::Selection::default(),
            board: Board::default(),
            memory: MemoryTab::default(),
            secrets: SecretsPage::default(),
            files: FilesTab::default(),
            install: None,
            new_factory: None,
            launch: None,
            launch_offered: false,
            laid: Laid::default(),
            selection: None,
            dialog: None,
            spots: Spots::default(),
            completing: Completing::default(),
            handle: None,
            shell_folder: None,
            frame: 0,
            panes: Panes::default(),
            mouse_captured: true,
            settings: Settings::default(),
        }
    }
}

impl App {
    pub fn update(&mut self, msg: Msg) -> Vec<Effect> {
        self.selection_met(&msg);
        let read = self.reads();
        let effects = self.told(msg);
        self.reread(read.as_ref());
        effects
    }

    fn told(&mut self, msg: Msg) -> Vec<Effect> {
        match msg {
            Msg::Connected { daemon, factory } => self.connected(daemon, factory),
            Msg::Disconnected => {
                self.connection = Connection::Lost;
                Vec::new()
            }
            Msg::AnotherVersion => self.another_version(),
            Msg::AnotherBuild(why) => self.another_build(&why),
            Msg::NoFactory(here) => self.no_factory(here),
            Msg::FactoryMade(made) => self.factory_made(made),
            Msg::Refused(why) => {
                // Why is said in the chat, which the form would cover.
                self.close_new_factory();
                let text = format!("forge: {why}");
                self.unserved(Connection::Refused(why), &text)
            }
            Msg::Event(e) => {
                let mut effects = board(self.board.heard(&e));
                effects.extend(self.screen_heard(&e));
                effects.extend(self.event(e));
                effects
            }
            Msg::Board(m) => self.board_answered(m),
            Msg::Delta(d) => {
                // Its reply is drawn whole, not by what the piece added.
                self.replies.piece(d);
                Vec::new()
            }
            Msg::History { channel, page } => self.history(channel, page),
            Msg::Older { channel, answer } => self.older_came(channel, answer),
            Msg::Channels(list) => self.take_channels(list),
            Msg::ChannelMade(made) => self.channel_made(made),
            Msg::ChannelChanged { now, change } => self.channel_changed(now, &change),
            Msg::Bots(bots) => self.bots_loaded(bots),
            Msg::Runs(runs) => self.runs_listed(runs),
            Msg::Run(detail) => {
                // You may have moved on while it loaded.
                if self
                    .selected_run()
                    .is_some_and(|r| r.number == detail.run.number)
                {
                    self.detail = Some(*detail);
                }
                Vec::new()
            }
            Msg::Project(project) => {
                self.project = project;
                Vec::new()
            }
            Msg::Projects(listed) => self.projects_listed(listed),
            Msg::DefaultProject(answer) => self.default_answered(answer),
            Msg::ShellFolder(folder) => {
                self.shell_folder = Some(folder);
                Vec::new()
            }
            Msg::Me(handle) => {
                self.handle = handle;
                Vec::new()
            }
            Msg::ShellCompleted { line, items } => {
                self.shell_completed(line, items);
                Vec::new()
            }
            Msg::Activity(events) => {
                for e in &events {
                    self.activity.take(e);
                }
                Vec::new()
            }
            Msg::Asks(asks) => {
                self.take_asks(asks);
                Vec::new()
            }
            Msg::Log { search, events } => {
                self.log.loaded(&search, events);
                Vec::new()
            }
            Msg::Memories { bot, list } => self.memories_listed(&bot, list),
            Msg::Secrets(msg) => self.secrets_msg(msg),
            Msg::Files(msg) => self.files_msg(msg),
            Msg::Automations(msg) => self.automations_msg(msg),
            Msg::Template(msg) => self.template_msg(msg),
            Msg::Starter(msg) => self.starter_msg(msg),
            Msg::Setup(msg) => self.setup_msg(msg),
            Msg::Doctor(checks) => self.doctored(&checks),
            Msg::Preview { text, preview } => self.previewed(&text, preview),
            Msg::Note(text) => {
                self.note(&text);
                Vec::new()
            }
            Msg::NotLinked(why) => {
                self.note(&format!("That folder isn't linked: {why}."));
                Vec::new()
            }
            Msg::Filled(answer) => self.form_answered(*answer),
            Msg::Tick => {
                self.frame = self.frame.wrapping_add(1);
                Vec::new()
            }
            Msg::Resized { width, height } => self.resized(width, height),
            Msg::Answered { id, reply } => self.answer_replied(id, reply),
        }
    }

    /// The terminal's size now. Another one wraps the chat anew, so blank
    /// rows that kept its messages in place go, and under the sidebar's
    /// width a width being changed is dropped, as the sidebar is.
    fn resized(&mut self, width: u16, height: u16) -> Vec<Effect> {
        let was = (self.panes.width, self.panes.height);
        (self.panes.width, self.panes.height) = (width, height);
        if width < super::panes::SIDEBAR_FROM {
            self.settings.resizing = None;
        }
        if was != (width, height)
            && self.place != Place::Newest
            && let Some(place) = super::view::without_blanks(self)
        {
            self.place = place;
        }
        Vec::new()
    }

    /// What `/doctor` found, a line a check.
    fn doctored(&mut self, checks: &[Check]) -> Vec<Effect> {
        for c in checks {
            let glyph = forge::glyphs::check(c.status).glyph;
            self.note(&format!("{glyph} {} · {}", c.name, c.detail));
        }
        Vec::new()
    }

    /// forged's reply to your answer to ask `id`: taken (it posts what you
    /// answered; nothing to add), or refused, and the ask is yours again.
    fn answer_replied(&mut self, id: u64, reply: Result<(), String>) -> Vec<Effect> {
        if let Err(why) = reply {
            self.asks.refused(id);
            self.note(&format!("ask {id} is still open: {why}"));
        }
        Vec::new()
    }

    /// forged answers but serves no factory here: say why once, not at
    /// every retry.
    fn unserved(&mut self, connection: Connection, why: &str) -> Vec<Effect> {
        if self.connection != connection {
            self.note(why);
        }
        self.connection = connection;
        Vec::new()
    }

    /// Only a new TUI speaks to that forged, so this one says to open one.
    fn another_version(&mut self) -> Vec<Effect> {
        let how = "the Forge that runs now is of another version than this window: \
                   /quit, then open `forge` again. Your bots go on meanwhile.";
        self.unserved(Connection::AnotherVersion, how)
    }

    /// The footer says another build runs for as long as it does, and the
    /// chat what to do about it, once.
    fn another_build(&mut self, why: &str) -> Vec<Effect> {
        if let Connection::Connected { build, .. } = &mut self.connection
            && std::mem::replace(build, Build::Another) == Build::This
        {
            self.note(why);
        }
        Vec::new()
    }

    /// forged answered: load everything that shows.
    fn connected(&mut self, daemon: String, factory: String) -> Vec<Effect> {
        self.connection = Connection::Connected {
            daemon,
            factory,
            build: Build::This,
        };
        self.close_new_factory();
        // Replies cut off by a restart end with the run's events; the asks
        // are loaded again, unanswered ones with cards.
        self.replies.reconnected();
        self.asks.reconnected();
        let mut effects = vec![
            Effect::Request(Request::LoadChannels),
            Effect::Request(Request::LoadBots),
            Effect::Request(Request::LoadRuns),
            Effect::Request(Request::LoadAsks),
            Effect::Request(Request::LoadHistory(self.current.clone())),
            Effect::Request(Request::LoadProject),
            Effect::Request(Request::LoadMe),
            Effect::Request(Request::LoadShellFolder),
            Effect::Request(Request::LoadActivity),
        ];
        // The chat names cards (`#62`) and completes them, so the board
        // is loaded with everything else and kept current from then on.
        effects.extend(board(self.board.visit()));
        effects
    }

    /// The screen was drawn at `at`: a card first shown now starts
    /// settling, if the terminal has room for one.
    pub fn drawn(&mut self, at: Instant) {
        let room = self.panes.height >= CARD_HEIGHT;
        // A dialog over it hides it: it settles once that's gone.
        let room = room && self.dialog.is_none();
        let card = self.card().filter(|_| room).map(|a| a.id);
        self.asks.drawn(card, at);
        // The form settles as a card does, from when it's first drawn
        // with its preview; hidden, it starts again.
        let shown = room && self.install_form().is_some();
        if let Some(form) = self.install.as_mut() {
            let ready = matches!(form.stage, super::install::Stage::Shown(_));
            form.drawn = match form.drawn {
                Some(since) if shown && ready => Some(since),
                _ if shown && ready => Some(at),
                _ => None,
            };
        }
        let shown = room && self.launch_form().is_some() && self.install_form().is_none();
        if let Some(form) = self.launch.as_mut() {
            form.drawn = match form.drawn {
                Some(since) if shown => Some(since),
                _ if shown => Some(at),
                _ => None,
            };
        }
    }

    /// The card that takes keys now: one drawn and on screen for
    /// [`CARD_SETTLE`] (spec §17.3: a key never answers an ask you haven't
    /// seen).
    pub fn live_card(&self) -> Option<u64> {
        let id = self.card()?.id;
        self.asks.settled(id, CARD_SETTLE).then_some(id)
    }

    /// The daemon said what a message would start: confirm @mentions first,
    /// send anything else now. Ignored if you edited the text meanwhile.
    fn previewed(&mut self, text: &str, preview: PostPreview) -> Vec<Effect> {
        if self.composer.text().trim() != text {
            return Vec::new();
        }
        if preview.mentioned && !preview.runs.is_empty() {
            self.composer.confirm(preview.runs);
            return Vec::new();
        }
        self.send()
    }

    /// Post the composer's text to the open channel.
    pub fn send(&mut self) -> Vec<Effect> {
        let text = self.composer.take().trim().to_string();
        self.show_newest();
        vec![Effect::Request(Request::Post {
            channel: self.current.clone(),
            text,
        })]
    }

    fn event(&mut self, e: EventRecord) -> Vec<Effect> {
        self.last_seq = self.last_seq.max(e.seq);
        self.log.take(&e);
        match e.kind.as_str() {
            ToolCalled::KIND => match self.activity.take(&e) {
                // A step of the run the Runs screen shows.
                Some(called) if self.showing_run(called.run) => self.load_detail(),
                _ => Vec::new(),
            },
            "message.posted" => {
                if let Ok(m) = serde_json::from_value::<MessageInfo>(e.data) {
                    // A stored reply isn't being written anymore.
                    if let Some(run) = &m.run_id
                        && m.author_kind == "bot"
                    {
                        self.replies.stored(run, m.reply);
                    }
                    let log = self.logs.entry(m.channel.clone()).or_default();
                    log.posted(m);
                }
                Vec::new()
            }
            "message.shared" => {
                if let Ok(m) = serde_json::from_value::<MessageInfo>(e.data)
                    && let Some(log) = self.logs.get_mut(&m.channel)
                {
                    for entry in &mut log.entries {
                        if entry.id.as_deref() == Some(m.id.as_str()) {
                            entry.hidden = m.hidden();
                        }
                    }
                }
                Vec::new()
            }
            _ if lists_changed(&e) => vec![
                Effect::Request(Request::LoadChannels),
                Effect::Request(Request::LoadBots),
            ],
            "project.linked" | "project.default_set" => vec![
                Effect::Request(Request::LoadProject),
                Effect::Request(Request::LoadShellFolder),
            ],
            kind if kind.starts_with("approval.") => vec![Effect::Request(Request::LoadAsks)],
            // The sidebar counts each bot's waiting notes.
            "note.sent" | "note.delivered" | "note.returned" => {
                vec![Effect::Request(Request::LoadBots)]
            }
            kind if kind.starts_with("run.") => {
                // A run's change of state (`run.granted` isn't one).
                if let Ok(run) = RunChanged::deserialize(&e.data) {
                    self.replies.run_changed(&run);
                }
                vec![
                    Effect::Request(Request::LoadBots),
                    Effect::Request(Request::LoadRuns),
                ]
            }
            _ => Vec::new(),
        }
    }

    /// What the screen on show loads again for event `e`, so it shows
    /// things as they are. The board, which the chat reads too, listens
    /// from when it is first visited (`Board::heard`).
    fn screen_heard(&self, e: &EventRecord) -> Vec<Effect> {
        let kind = e.kind.as_str();
        match self.screen {
            // Pins, and the factory's knowledge, which a load may change.
            Screen::Files if kind.starts_with("artifact.") || lists_changed(e) => {
                vec![Self::load_files()]
            }
            Screen::Memory if kind.starts_with("memory.") => vec![self.memory.load()],
            Screen::Settings => Self::settings_heard(kind),
            // A run that ends changes what's said of the one that started it.
            Screen::Runs
                if self.runs_tab == RunsTab::Automations
                    && (kind.starts_with("automation.")
                        || kind.starts_with("run.")
                        || kind == "factory.loaded") =>
            {
                vec![Self::load_automations()]
            }
            Screen::Chat
            | Screen::Board
            | Screen::Runs
            | Screen::Waiting
            | Screen::Files
            | Screen::Memory => Vec::new(),
        }
    }

    /// Sidebar rows: shared channels, then each bot's chat (`@id`).
    pub fn sidebar_rows(&self) -> Vec<String> {
        self.channels
            .iter()
            .cloned()
            .chain(self.bots.iter().map(|b| format!("@{}", b.id)))
            .collect()
    }

    /// The replies being written in the open channel.
    pub fn streams_here(&self) -> impl Iterator<Item = &Stream> {
        self.replies.writing().filter(|s| s.channel == self.current)
    }

    /// The run the Runs screen is on.
    pub fn selected_run(&self) -> Option<&RunSummary> {
        self.runs.get(self.run_cursor)
    }

    /// Whether the Runs screen shows run `number`.
    fn showing_run(&self, number: u64) -> bool {
        self.screen == Screen::Runs && self.selected_run().is_some_and(|r| r.number == number)
    }

    /// Ask for the selected run's steps while the Runs screen shows them;
    /// another run's are dropped at once, so they never show under its name,
    /// and its steps start at the newest.
    pub fn load_detail(&mut self) -> Vec<Effect> {
        let selected = self.selected_run().map(|r| r.number);
        if self.detail.as_ref().map(|d| d.run.number) != selected {
            self.detail = None;
            self.steps_from = None;
        }
        match selected {
            Some(n) if self.screen == Screen::Runs => vec![Effect::Request(Request::LoadRun(n))],
            _ => Vec::new(),
        }
    }

    /// Whether anything on screen moves: a bot at work, a reply being
    /// written, or a card or a form in the chat settling, whose keys the
    /// footer names once it has. Only then does the runtime tick.
    pub fn animating(&self) -> bool {
        let working = |b: &BotInfo| b.status == forge_proto::BotStatus::Running;
        // In a terminal too short for a card, none settles.
        let room = self.panes.height >= CARD_HEIGHT;
        let settling = room
            && ((self.card().is_some() && self.live_card().is_none())
                || self.install_form().is_some_and(|f| {
                    matches!(f.stage, super::install::Stage::Shown(_)) && !self.install_settled()
                })
                || (self.launch_form().is_some() && !self.launch_settled()));
        self.bots.iter().any(working) || self.replies.writing().next().is_some() || settling
    }

    /// Runs working right now, for the footer.
    pub fn running(&self) -> usize {
        self.runs
            .iter()
            .filter(|r| r.status == RunStatus::Running)
            .count()
    }

    /// The number of the run with this id, as in `run #152`.
    pub fn run_number(&self, id: &str) -> Option<u64> {
        self.runs.iter().find(|r| r.id == id).map(|r| r.number)
    }

    /// The asks waiting on you, as loaded: an ask's command you were
    /// editing goes with the ask.
    fn take_asks(&mut self, asks: Vec<ApprovalInfo>) {
        self.asks.take(asks);
        if matches!(self.composer, Composer::AskEdit { id, .. } if self.asks.get(id).is_none()) {
            self.composer = Composer::default();
        }
    }

    /// How many things wait on you (spec §17.2): what Waiting lists.
    pub fn waiting(&self) -> usize {
        self.waiting_items().len()
    }

    /// The ask that takes the keys: the oldest one in the open channel you
    /// haven't put off (spec §17.3, focused card). Not while you're writing
    /// a message, so a `y` you type never answers an ask that just came in.
    pub fn card(&self) -> Option<&ApprovalInfo> {
        if self.screen == Screen::Waiting {
            return self.waiting_ask();
        }
        // A form is where the card goes, and yours to finish.
        let form =
            self.install.is_some() || self.launch.is_some() || self.new_factory_form().is_some();
        if !self.card_room() || form {
            return None;
        }
        self.asks.card_in(&self.current)
    }

    /// Whether the chat has room for a card or a form: it's on screen and
    /// you aren't writing a draft.
    pub fn card_room(&self) -> bool {
        let writing = matches!(
            self.composer_mode(),
            ComposerMode::Message | ComposerMode::Confirm | ComposerMode::Shell
        );
        self.screen == Screen::Chat && !writing
    }

    /// What the composer holds.
    pub fn composer_mode(&self) -> ComposerMode {
        self.composer.mode()
    }

    /// Your edit of the card's command, if you made one.
    pub fn edit_for(&self, id: u64) -> Option<&str> {
        self.asks.edit_for(id)
    }

    /// forged's answer to a board call: on the board, and in the chat too
    /// when a command there asked for the change.
    fn board_answered(&mut self, msg: BoardMsg) -> Vec<Effect> {
        let asked_here =
            self.board.awaiting == Some(Awaiting::Chat) && matches!(msg, BoardMsg::Changed(_));
        let calls = self.board.take(msg);
        if asked_here && let Some(said) = self.board.notice.as_ref().map(|n| n.text.clone()) {
            self.note(&said);
        }
        board(calls)
    }
}

/// The board's calls, as effects.
pub fn board(calls: Vec<BoardCall>) -> Vec<Effect> {
    calls
        .into_iter()
        .map(|c| Effect::Request(Request::Board(c)))
        .collect()
}

/// Whether event `e` changes the channels and bots forged lists: a factory
/// load, or a channel made outside one. A channel a new load makes names
/// its snapshot; that load's `factory.loaded`, in the same write, brings
/// the lists, so asking for them on both would ask twice.
fn lists_changed(e: &EventRecord) -> bool {
    match e.kind.as_str() {
        "factory.loaded" => true,
        "channel.created" => e.data.get("snapshot").is_none(),
        _ => false,
    }
}

#[cfg(test)]
pub(crate) mod tests;
