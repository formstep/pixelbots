//! The TUI's state and how it changes. No terminal, no socket: messages come
//! in, the state changes, and effects for the runtime to perform come out.
//! That keeps every behavior testable without a screen or a daemon.

mod effect;
mod msg;

pub use self::effect::{Editing, Effect, Request};
pub use self::msg::Msg;
use super::activity::Activity;
use super::asks::Asks;
use super::board::{Board, BoardCall};
use super::completion::Completing;
pub use super::composer::{Composer, ComposerMode};
use super::composer::{Outgoing, Posted};
use super::details::Details;
use super::factory::{self, FactoryPage};
use super::files::FilesTab;
use super::first_launch::LaunchForm;
use super::folds::Folds;
use super::install::InstallForm;
use super::log::EventLog;
use super::memory::MemoryTab;
use super::messages::{ChannelLog, Place};
use super::new_factory::NewFactory;
use super::page_prompt::{About, PagePrompt};
use super::panes::Panes;
use super::routines::RoutinesTab;
pub use super::screens::{Focus, Part, Screen};
use super::secrets::SecretsPage;
use super::selection::Selection;
use super::settings::Settings;
use super::spots::Spots;
use super::to_card::Plan;
use super::view::Laid;
use crate::replies::{Replies, Stream};
use forge_proto::{
    ApprovalInfo, Ask, BotInfo, ChannelInfo, Check, EventRecord, MessageInfo, PostPreview,
    RunChanged, RunDetail, RunStatus, RunSummary, ToolCalled,
};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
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
    /// The first of the sidebar's channels' and bots' rows in view, once you
    /// turned the wheel over them; until then they follow the open chat.
    pub(super) sidebar_from: Option<usize>,
    /// Which runs stand whole in a chat, and which show their steps.
    pub(super) folds: Folds,
    pub connection: Connection,
    /// Shared channels in sidebar order (`all` first).
    pub channels: Vec<String>,
    /// What forged says of each channel: its bots and what it's for.
    pub about: HashMap<String, ChannelInfo>,
    /// The main project, for the header; `None` until it's loaded.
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
    /// The run whose steps couldn't be read, and why.
    unread: Option<(u64, String)>,
    /// The first of the selected run's steps shown, once pgup scrolled
    /// them; `None` follows the newest.
    pub steps_from: Option<usize>,
    /// What bots did with their tools, by run.
    pub activity: Activity,
    /// The factory page, and the routines on it.
    pub factory: FactoryPage,
    pub routines: RoutinesTab,
    /// The log: every event, searchable.
    pub log: EventLog,
    pub composer: Composer,
    /// What the prompt under a page keeps besides what you write.
    pub(super) page_prompt: PagePrompt,
    /// Whether you've hidden the prompt: then it's drawn only while you
    /// write in it or it has something to say.
    pub prompt_off: bool,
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
            sidebar_from: None,
            folds: Folds::default(),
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
            unread: None,
            steps_from: None,
            activity: Activity::default(),
            factory: FactoryPage::default(),
            routines: RoutinesTab::default(),
            log: EventLog::default(),
            composer: Composer::default(),
            page_prompt: PagePrompt::default(),
            prompt_off: false,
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
        let effects = self.take(msg);
        self.settle_page();
        effects
    }

    fn take(&mut self, msg: Msg) -> Vec<Effect> {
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
            Msg::Event(e) => self.heard(e),
            Msg::Board(m) => {
                self.board.take(m);
                Vec::new()
            }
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
            Msg::Usage(usage) => {
                self.factory.usage = Some(usage);
                self.relisted()
            }
            Msg::Run(detail) => self.run_read(*detail),
            Msg::RunUnread { run, why } => {
                self.unread = Some((run, why));
                Vec::new()
            }
            Msg::Project(project) => {
                self.project = project;
                Vec::new()
            }
            Msg::Projects(listed) => self.projects_listed(listed),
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
            Msg::Routines(msg) => self.routines_msg(msg),
            Msg::Template(msg) => self.template_msg(msg),
            Msg::Starter(msg) => self.starter_msg(msg),
            Msg::Setup(msg) => self.setup_msg(msg),
            Msg::Doctor(checks) => self.doctored(&checks),
            Msg::Preview { message, answer } => self.previewed(message, answer),
            Msg::Posted { message, answer } => self.posted(message, answer),
            Msg::Note(text) => {
                self.note(&text);
                Vec::new()
            }
            Msg::Filled(answer) => self.form_answered(*answer),
            Msg::Tick => {
                self.frame = self.frame.wrapping_add(1);
                Vec::new()
            }
            Msg::Resized { width, height } => self.resized(width, height),
            Msg::Answered { id, reply } => self.answer_replied(id, reply),
            Msg::WhatsMissingRefused { answer, why } => self.whats_missing_refused(&answer, why),
        }
    }

    /// An event of the factory: for the board, the screen you're on and
    /// the rest of the app.
    fn heard(&mut self, e: EventRecord) -> Vec<Effect> {
        let mut effects = board(self.board.heard(&e));
        effects.extend(self.screen_heard(&e));
        effects.extend(self.event(e));
        effects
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
            && *self.place_here() != Place::Newest
            && let Some(place) = super::view::without_blanks(self)
        {
            self.go_to(place);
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
            // Whether a card is done is asked anew if something changed, and
            // this ask is gone, also if forged hasn't said so yet.
            let asked = self.asks.get(id);
            let open = asked.is_some_and(|a| !matches!(a.ask, Ask::Done(_)));
            self.note(&if open {
                format!("ask {id} is still open: {why}")
            } else {
                format!("forge: {why}")
            });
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
        effects.extend(self.board.open.map(Self::read_card));
        effects.extend(self.factory_reconnected());
        effects
    }

    /// The screen was drawn at `at`: a card first shown now starts
    /// settling, if the terminal has room for one.
    pub fn drawn(&mut self, at: Instant) {
        let room = self.panes.height >= CARD_HEIGHT;
        // A dialog over it hides it: it settles once that's gone.
        let room = room && self.dialog.is_none();
        let card = self.card().or_else(|| self.saying_whats_missing());
        let card = card.filter(|_| room).map(|a| a.id);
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

    /// What Enter sends now: the composer's text, to the open channel or,
    /// under a page, where it says (`page_prompt`); or why it can't be sent.
    pub fn outgoing(&self) -> Result<Outgoing, String> {
        let text = self.composer.text().trim();
        let Some(about) = self.page_about() else {
            return Ok(Outgoing::in_chat(&self.current, text));
        };
        Ok(Outgoing {
            channel: match about {
                About::Card(card) => format!("#{card}"),
                _ => self.page_channel(text)?,
            },
            text: text.into(),
            about: Some(about),
        })
    }

    /// The daemon said what `message` would start: confirm @mentions first,
    /// what goes to a card from elsewhere, and a run that would work the
    /// card a page named as its own, which moves the card; send anything
    /// else now. Ignored if you edited it or went to another chat or page
    /// meanwhile.
    fn previewed(&mut self, message: Outgoing, answer: Result<PostPreview, String>) -> Vec<Effect> {
        let writing = message.about.is_none() || self.focus == Focus::Typing;
        let still = writing && self.outgoing().as_ref() == Ok(&message);
        match answer {
            Err(why) if message.about.is_none() => self.note(&format!("forge: {why}")),
            Err(why) if still => self.refuse(why),
            Ok(preview) if still => {
                let mentions = preview.mentioned && !preview.runs.is_empty();
                let card = message.page_card();
                let works = card.is_some() && preview.runs.iter().any(|run| run.card == card);
                let plan = Plan::of(&message, preview);
                if !mentions && !works && plan.card.is_none() {
                    return self.post(message);
                }
                self.composer.confirm(message, plan);
            }
            Ok(_) | Err(_) => {}
        }
        Vec::new()
    }

    /// Post `message`, which is what the composer holds. Under a page the
    /// keys are the page's again.
    pub fn post(&mut self, message: Outgoing) -> Vec<Effect> {
        self.keep_plan(&message);
        self.composer.take();
        if message.about.is_some() {
            self.focus = Focus::Within;
        }
        if message.channel == *self.here() {
            self.show_newest();
        }
        vec![Effect::Request(Request::Post(message))]
    }

    /// What came of a message you posted. One from the chat shows there
    /// itself, so only what's wrong is said, and where it is if it went to
    /// a card.
    fn posted(&mut self, message: Outgoing, answer: Result<Posted, String>) -> Vec<Effect> {
        match (message.about, answer) {
            (Some(about), answer) => self.posted_from_page(about, message, answer),
            (None, Ok(posted)) => self.posted_from_chat(&message, &posted),
            (None, Err(why)) => self.note(&format!("forge: {why}")),
        }
        Vec::new()
    }

    /// Say in the chat whom a message named that isn't there.
    pub(super) fn note_unknown(&mut self, posted: &Posted) {
        if !posted.unknown.is_empty() {
            self.note(&posted.unknown_names());
        }
    }

    fn event(&mut self, e: EventRecord) -> Vec<Effect> {
        self.last_seq = self.last_seq.max(e.seq);
        self.log.take(&e);
        match e.kind.as_str() {
            ToolCalled::KIND => match self.activity.take(&e) {
                // A step of the run the runs' page shows.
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
            // A request for work says where it would work, and whether that
            // folder is linked here.
            kind if of_projects(kind) => vec![
                Effect::Request(Request::LoadProject),
                Effect::Request(Request::LoadShellFolder),
                Effect::Request(Request::LoadAsks),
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
            // A run that ends changes what's said of the one that started
            // it, and what the day used.
            Screen::Factory if self.factory.part.is_list() => Self::factory_heard(kind),
            Screen::Chat
            | Screen::Board
            | Screen::Factory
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

    /// The replies being written in the place you're in.
    pub fn streams_here(&self) -> impl Iterator<Item = &Stream> {
        let here = self.here();
        self.replies.writing().filter(move |s| s.channel == *here)
    }

    /// The run the runs' page is on, or the one picked in the factory page's
    /// list.
    pub fn selected_run(&self) -> Option<&RunSummary> {
        match self.factory.part {
            Part::Runs => self.runs.get(self.run_cursor),
            Part::Overview => match self.factory_item()? {
                factory::Item::Run(number) => self.run_numbered(number),
                _ => None,
            },
            Part::Bots | Part::Routines | Part::Connections | Part::Log => None,
        }
    }

    /// Whether the factory page shows its runs, on whichever.
    pub fn on_runs(&self) -> bool {
        self.screen == Screen::Factory && self.factory.part == Part::Runs
    }

    /// Whether the factory page shows run `number` in full.
    fn showing_run(&self, number: u64) -> bool {
        self.screen == Screen::Factory && self.selected_run().is_some_and(|r| r.number == number)
    }

    /// The steps you asked for came: they're shown, unless you moved on
    /// while they loaded.
    fn run_read(&mut self, detail: RunDetail) -> Vec<Effect> {
        let selected = self.selected_run().map(|r| r.number);
        if selected == Some(detail.run.number) {
            self.detail = Some(detail);
            self.unread = None;
        }
        Vec::new()
    }

    /// Why the steps of run `number` can't be shown, if they were asked for
    /// and couldn't be read.
    pub fn unread(&self, number: u64) -> Option<&str> {
        let (run, why) = self.unread.as_ref()?;
        (*run == number).then_some(why.as_str())
    }

    /// Ask for the selected run's steps while the factory page shows them;
    /// another run's are dropped at once, so they never show under its name,
    /// and its steps start at the newest.
    pub fn load_detail(&mut self) -> Vec<Effect> {
        let selected = self.selected_run().map(|r| r.number);
        if self.detail.as_ref().map(|d| d.run.number) != selected {
            self.detail = None;
            self.steps_from = None;
        }
        match selected {
            Some(n) if self.screen == Screen::Factory => {
                vec![Effect::Request(Request::LoadRun(n))]
            }
            _ => Vec::new(),
        }
    }

    /// Whether anything on screen moves: a bot at work, a reply being
    /// written, how long a run has gone on, or a card or a form in the chat
    /// settling, whose keys the footer names once it has. Only then does the
    /// runtime tick.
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
        // The factory page says how long each run has gone on, a roll call's
        // too, which no bot's status tells of.
        let timed = self.screen == Screen::Factory && self.running() > 0;
        self.bots.iter().any(working)
            || self.replies.writing().next().is_some()
            || settling
            || timed
    }

    /// Bots working right now, for the footer: each once, though it reads
    /// for your `@all` beside its other work.
    pub fn running(&self) -> usize {
        let at_work = self.runs.iter().filter(|r| r.status == RunStatus::Running);
        at_work.map(|r| &r.bot).collect::<HashSet<_>>().len()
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

    /// The ask that takes the keys: the oldest one in the place you're in
    /// that you haven't put off (spec §17.3, focused card). Not while you're
    /// writing a message, so a `y` you type never answers an ask that just
    /// came in.
    pub fn card(&self) -> Option<&ApprovalInfo> {
        if self.screen == Screen::Waiting {
            return self.waiting_ask();
        }
        // A form is where the chat's card goes, and yours to finish.
        let form =
            self.install.is_some() || self.launch.is_some() || self.new_factory_form().is_some();
        if self.card_page().is_none() {
            let room = self.card_room() && !form;
            return room.then(|| self.asks.card_in(&self.here())).flatten();
        }
        if self.saying_whats_missing().is_some() {
            return None;
        }
        // What you began to say is missing is kept, and its ask stays.
        let within = self.focus != Focus::Typing;
        let ask = self.asks.card_in(&self.here());
        ask.filter(|a| !self.is_drafting() || (within && matches!(a.ask, Ask::Done(_))))
    }

    /// Whether the chat has room for a card or a form: it's on screen and
    /// you aren't writing a draft.
    pub fn card_room(&self) -> bool {
        self.screen == Screen::Chat && !self.is_drafting()
    }

    /// Whether you're writing something to send.
    fn is_drafting(&self) -> bool {
        matches!(
            self.composer_mode(),
            ComposerMode::Message | ComposerMode::Confirm | ComposerMode::Shell
        )
    }

    /// What the composer holds.
    pub fn composer_mode(&self) -> ComposerMode {
        self.composer.mode()
    }

    /// Your edit of the card's command, if you made one.
    pub fn edit_for(&self, id: u64) -> Option<&str> {
        self.asks.edit_for(id)
    }
}

/// The board's calls, as effects.
pub fn board(calls: Vec<BoardCall>) -> Vec<Effect> {
    calls
        .into_iter()
        .map(|c| Effect::Request(Request::Board(c)))
        .collect()
}

/// Whether an event of `kind` changes the projects or where their folders
/// are.
pub(super) fn of_projects(kind: &str) -> bool {
    kind.starts_with("project.") || kind.starts_with("folder.")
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
