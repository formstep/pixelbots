//! The TUI's state and how it changes. No terminal, no socket: messages come
//! in, the state changes, and effects for the runtime to perform come out.
//! That keeps every behavior testable without a screen or a daemon.

mod effect;
mod msg;

pub use self::effect::{Editing, Effect, Request};
pub use self::msg::Msg;
use super::about::Uses;
use super::activity::Activity;
use super::after_limit::AfterLimit;
use super::asks::Asks;
use super::board::{Board, BoardCall};
use super::completion::Completing;
pub use super::composer::{Composer, ComposerMode};
use super::composer::{Outgoing, Posted};
use super::details::Details;
use super::drafts::Drafts;
use super::factory::{self, FactoryPage};
use super::first_launch::LaunchForm;
use super::folds::Folds;
use super::install::InstallForm;
use super::knowledge::KnowledgeTab;
use super::log::EventLog;
use super::memory::MemoryTab;
use super::messages::{ChatLog, Place};
use super::new_factory::NewFactory;
use super::page_prompt::{About, PagePrompt};
use super::panes::Panes;
use super::project_files::ProjectFiles;
use super::projects::Projects;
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
    ApprovalInfo, Ask, BotInfo, Check, EventRecord, FileChanged, LEAD_CHAT, MessageInfo,
    PostPreview, RunChanged, RunDetail, RunStatus, RunSummary, ToolCalled,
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
    /// The projects' pages, each as you left it.
    pub(super) pages: super::project::Pages,
    /// Where a bot's chat was opened from.
    pub(super) bot_from: super::bot_chat::From,
    /// The page of all projects.
    pub(super) overview: super::overview::Overview,
    /// What the `projects` tab goes back to.
    pub(super) left_projects: super::tabs::LeftProjects,
    /// Which runs stand whole in a chat, and which show their steps.
    pub(super) folds: Folds,
    pub connection: Connection,
    pub projects: Projects,
    pub bots: Vec<BotInfo>,
    /// The open chat: the lead's, a project by its name, or `@bot` for
    /// another bot's.
    pub current: String,
    /// What's picked in the chat: the lead's chat, or a project.
    pub(super) picked: String,
    /// Who led when that was last known.
    pub(super) led_by: Option<String>,
    pub logs: HashMap<String, ChatLog>,
    /// Bots' replies being written right now.
    replies: Replies,
    pub runs: Vec<RunSummary>,
    pub run_cursor: usize,
    /// The run last loaded with its steps; shown while it's the selected one.
    pub detail: Option<RunDetail>,
    /// The run you stopped from a chat, and which chat, until it has.
    pub(super) stopping: Option<(u64, String)>,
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
    /// What you began to write elsewhere.
    pub(super) drafts: Drafts,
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
    /// Where the other chats and cards were, by the name of their place.
    pub(super) places: HashMap<String, Place>,
    /// What's looked for in it, or how that ended.
    pub(super) search: Option<super::looking::Search>,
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
    /// The cards by column: the open project's, or all.
    pub board: Board,
    /// The Memory tab of a bot.
    pub memory: MemoryTab,
    /// The Settings screen's secrets and servers.
    pub secrets: SecretsPage,
    /// The Knowledge screen.
    pub knowledge: KnowledgeTab,
    /// The files the projects' bots write.
    pub(super) project_files: ProjectFiles,
    /// What each project's runs used, for the page of what it's about.
    pub(super) uses: Uses,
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
    /// The time now, as the runtime last told it: nothing here, and nothing
    /// that's drawn, reads the clock itself.
    pub now_ms: i64,
    /// Which frame what moves on screen is at; a tick is one frame.
    pub frame: usize,
    /// The terminal's size.
    pub panes: Panes,
    /// Whether the TUI has the mouse (to click and scroll);
    /// `/mouse` gives it back to the terminal.
    pub mouse_captured: bool,
    /// The Settings screen, and the colors it switches.
    pub settings: Settings,
    /// What becomes of work that stopped at your Claude limit.
    pub after_limit: AfterLimit,
}

impl Default for App {
    fn default() -> Self {
        Self {
            screen: Screen::Chat,
            focus: Focus::Typing,
            details: Details::default(),
            pages: super::project::Pages::default(),
            bot_from: super::bot_chat::From::default(),
            overview: super::overview::Overview::default(),
            left_projects: super::tabs::LeftProjects::default(),
            folds: Folds::default(),
            connection: Connection::Connecting,
            projects: Projects::default(),
            bots: Vec::new(),
            current: LEAD_CHAT.into(),
            picked: LEAD_CHAT.into(),
            led_by: None,
            logs: HashMap::new(),
            replies: Replies::default(),
            runs: Vec::new(),
            run_cursor: 0,
            detail: None,
            stopping: None,
            unread: None,
            steps_from: None,
            activity: Activity::default(),
            factory: FactoryPage::default(),
            routines: RoutinesTab::default(),
            log: EventLog::default(),
            composer: Composer::default(),
            drafts: Drafts::default(),
            page_prompt: PagePrompt::default(),
            prompt_off: false,
            recalled: None,
            place: Place::default(),
            places: HashMap::new(),
            search: None,
            last_seq: 0,
            asks: Asks::default(),
            waiting_at: super::waiting::Selection::default(),
            board: Board::default(),
            memory: MemoryTab::default(),
            secrets: SecretsPage::default(),
            knowledge: KnowledgeTab::default(),
            project_files: ProjectFiles::default(),
            uses: Uses::default(),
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
            now_ms: 0,
            frame: 0,
            panes: Panes::default(),
            mouse_captured: true,
            settings: Settings::default(),
            after_limit: AfterLimit::default(),
        }
    }
}

impl App {
    pub fn update(&mut self, msg: Msg) -> Vec<Effect> {
        self.selection_met(&msg);
        let effects = self.take(msg);
        self.settled(effects)
    }

    /// What a key, the mouse or forged did, once the page you're on now fits
    /// it.
    pub(super) fn settled(&mut self, effects: Vec<Effect>) -> Vec<Effect> {
        self.settle_project();
        self.settle_page();
        self.settle_said();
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
            Msg::HistoryUnread { channel, why } => self.history_unread(channel, &why),
            Msg::Older { channel, answer } => self.older_came(channel, answer),
            Msg::Bots(bots) => self.bots_loaded(bots),
            Msg::Runs(runs) => self.runs_listed(runs),
            Msg::Usage(usage) => {
                self.factory.usage = Some(usage);
                self.relisted()
            }
            Msg::UsageOf { project, answer } => self.use_told(project, answer),
            Msg::Limits(told) => {
                self.factory.limits_told(told);
                Vec::new()
            }
            Msg::MacSettings(told) => self.mac_settings_told(told),
            Msg::Run(detail) => self.run_read(*detail),
            Msg::RunUnread { run, why } => {
                self.unread = Some((run, why));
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
            Msg::Knowledge(msg) => self.knowledge_msg(msg),
            Msg::ProjectFiles(msg) => self.project_files_msg(msg),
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
            Msg::ReadAgain => self.out_of_date(),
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
    /// rows that kept its messages in place go.
    fn resized(&mut self, width: u16, height: u16) -> Vec<Effect> {
        let was = std::mem::replace(&mut self.panes, Panes { width, height });
        if was != self.panes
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
            Effect::Request(Request::LoadProjects),
            Effect::Request(Request::LoadBots),
            Effect::Request(Request::LoadRuns),
            Effect::Request(Request::LoadAsks),
            Effect::Request(Request::LoadHistory(self.current.clone())),
            Effect::Request(Request::LoadMe),
            Effect::Request(Request::LoadMacSettings),
            Effect::Request(Request::LoadShellFolder),
            Effect::Request(Request::LoadActivity),
        ];
        // The chat names cards (`#62`) and completes them, so the board
        // is loaded with everything else and kept current from then on.
        effects.extend(board(self.board.visit()));
        effects.extend(self.board.open.map(Self::read_card));
        effects.extend(self.load_files_written_here());
        effects.extend(self.load_about());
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
        self.may_go_on_drawn(room, at);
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

    /// What Enter sends now: the composer's text, to the open chat or,
    /// under a page, where it says (`page_prompt`); or why it can't be sent.
    pub fn outgoing(&self) -> Result<Outgoing, String> {
        let text = self.composer.text().trim();
        let Some(about) = self.page_about() else {
            return Ok(Outgoing::in_chat(&self.current, text));
        };
        if !matches!(about, About::Card(_)) {
            self.reads_it(text)?;
        }
        Ok(Outgoing {
            channel: self.page_place(about),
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
            Err(why) if still => self.refuse(why),
            // It's a draft there. Changed since, its next `⏎` asks anew.
            Err(why) if !self.writes_in(&message.channel) => {
                self.note_in(message.channel, &format!("forge: {why}"));
            }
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
            self.focus = self.screen.focus(Focus::Within);
        }
        if message.channel == *self.here() {
            self.show_newest();
        }
        // It would stand in the middle of your talk with the lead.
        if message.channel == LEAD_CHAT {
            self.drop_launch();
        }
        vec![Effect::Request(Request::Post(message))]
    }

    /// What came of a message you posted. One from the chat shows there
    /// itself, so only what's wrong is said, and where it is if it went to
    /// a card. One that wasn't posted is yours to send again.
    fn posted(&mut self, message: Outgoing, answer: Result<Posted, String>) -> Vec<Effect> {
        match (message.about, answer) {
            (Some(about), answer) => self.posted_from_page(about, message, answer),
            (None, Ok(posted)) => self.posted_from_chat(&message, &posted),
            (None, Err(why)) => self.not_posted(message, why),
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
                let mut effects = Vec::new();
                if let Ok(m) = serde_json::from_value::<MessageInfo>(e.data) {
                    // Written in, a quiet project is one no more.
                    let project = self.projects.named(&m.channel);
                    if project.is_some_and(|project| project.quiet) {
                        effects.push(Effect::Request(Request::LoadProjects));
                    }
                    // A stored reply isn't being written anymore.
                    if let Some(run) = &m.run_id
                        && m.author_kind == "bot"
                    {
                        self.replies.stored(run, m.reply);
                    }
                    let log = self.logs.entry(m.channel.clone()).or_default();
                    log.posted(m);
                }
                effects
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
            FileChanged::KIND => self.file_changed(&e),
            // Who leads, and so answers in each project, is the factory's.
            "factory.loaded" => vec![
                Effect::Request(Request::LoadProjects),
                Effect::Request(Request::LoadBots),
            ],
            // A request for work says where it would work, and whether that
            // folder is linked here.
            kind if kind.starts_with("project.") || kind.starts_with("folder.") => vec![
                Effect::Request(Request::LoadProjects),
                Effect::Request(Request::LoadShellFolder),
                Effect::Request(Request::LoadAsks),
            ],
            // The overview says of each project how much is left and whether
            // it asks you.
            kind if kind.starts_with("card.") => vec![Effect::Request(Request::LoadProjects)],
            kind if kind.starts_with("approval.") => vec![
                Effect::Request(Request::LoadAsks),
                Effect::Request(Request::LoadProjects),
            ],
            // The factory page counts each bot's waiting notes.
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
            Screen::Knowledge if kind.starts_with("artifact.") || kind == "factory.loaded" => {
                vec![Self::load_knowledge()]
            }
            Screen::Memory if kind.starts_with("memory.") => vec![self.memory.load()],
            Screen::Settings => Self::settings_heard(kind),
            Screen::About => self.about_heard(kind),
            // A run that ends changes what's said of the one that started
            // it, and what the day used.
            Screen::Factory if self.factory.part.is_list() => Self::factory_heard(kind),
            Screen::Chat
            | Screen::Projects
            | Screen::Project
            | Screen::Card
            | Screen::ProjectFiles
            | Screen::Factory
            | Screen::Waiting
            | Screen::Knowledge
            | Screen::Memory => Vec::new(),
        }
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
    /// written, how long a run has gone on, a card or a form in the chat
    /// settling, whose keys the footer names once it has, or a file's text
    /// that takes long enough to say so soon. Only then does the runtime tick.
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
            || self.lead_at_work()
            || self.replies.writing().next().is_some()
            || settling
            || timed
            || self.will_say_file_loads()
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
            self.take_draft_back();
        }
    }

    /// How many things wait on you (spec §17.2): what Waiting lists.
    pub fn waiting(&self) -> usize {
        self.waiting_items().len()
    }

    /// The ask that's shown: the oldest one in the place you're in that you
    /// haven't put off (spec §17.3, focused card). On a card's page it stands
    /// as you write too, and has the keys while you don't. In a chat it has
    /// them as it shows, and so isn't there while you're writing a message: a
    /// `y` you type never answers an ask that just came in.
    pub fn card(&self) -> Option<&ApprovalInfo> {
        let shows = match self.screen {
            Screen::Waiting => return self.waiting_ask(),
            Screen::Card => self.saying_whats_missing().is_none(),
            // A form is where the chat's card goes, and yours to finish.
            Screen::Chat => {
                let form = self.install.is_some()
                    || self.launch.is_some()
                    || self.new_factory_form().is_some();
                !form && self.card_room()
            }
            _ => false,
        };
        shows.then(|| self.asks.card_in(&self.here())).flatten()
    }

    /// Whether the chat has room for a card or a form: it's on screen and you
    /// aren't writing a draft.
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

#[cfg(test)]
pub(crate) mod tests;
