//! The TUI's state and how it changes. No terminal, no socket: messages come
//! in, the state changes, and effects for the runtime to perform come out.
//! That keeps every behavior testable without a screen or a daemon.

use super::activity::Activity;
use super::board::{Board, BoardCall, BoardMsg};
pub use super::composer::{Composer, ComposerMode};
use super::log::EventLog;
use forge::text::clean;
use forge_proto::{
    ApprovalInfo, ApprovalNotice, BotInfo, ChannelInfo, Check, EventRecord, GrantScope,
    MessageInfo, PostPreview, RunChanged, RunDelta, RunDetail, RunStatus, RunSummary, ToolCalled,
};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// Which screen is showing (spec §17.2; the others arrive with their milestones).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Chat,
    Board,
    Runs,
}

/// The Runs screen's tabs (spec §10.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RunsTab {
    #[default]
    Runs,
    Log,
}

/// What the keys act on (spec §17.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// Writing in the composer: letters are text.
    Typing,
    /// Moving through lists: letters are commands.
    Browsing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Connection {
    Connecting,
    Connected {
        daemon: String,
        factory: String,
    },
    /// forged went away; the runtime keeps trying.
    Lost,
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
    Quit,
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
    LoadChannels,
    LoadBots,
    LoadRuns,
    /// Load one run with its steps, for the Runs screen's detail.
    LoadRun(u64),
    /// Load the project interactive runs work on, for the header.
    LoadProject,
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
    /// Load the newest page of the log for a search.
    LoadLog(String),
    Board(BoardCall),
}

/// Something that happened, for the app to take in.
#[derive(Debug, Clone)]
pub enum Msg {
    Connected {
        daemon: String,
        factory: String,
    },
    Disconnected,
    Event(EventRecord),
    Delta(RunDelta),
    History {
        channel: String,
        messages: Vec<MessageInfo>,
    },
    Channels(Vec<ChannelInfo>),
    Bots(Vec<BotInfo>),
    Runs(Vec<RunSummary>),
    Run(Box<RunDetail>),
    /// The factory's default project, if it has one.
    Project(Option<String>),
    /// `tool.called` events from the log.
    Activity(Vec<EventRecord>),
    Asks(Vec<ApprovalInfo>),
    Doctor(Vec<Check>),
    /// A page of the log for a search.
    Log {
        search: String,
        events: Vec<EventRecord>,
    },
    Preview {
        text: String,
        preview: PostPreview,
    },
    /// A line from the client itself, shown in the current channel.
    Note(String),
    /// forged's reply to your answer to an ask: that it took it, or why it
    /// refused (then the ask is yours to answer again).
    Answered {
        id: u64,
        reply: Result<(), String>,
    },
    Board(BoardMsg),
}

/// How long a card is on screen before it takes keys, so a key pressed as
/// it appears (while typing, or a double press) answers nothing.
pub const CARD_SETTLE: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Author {
    You,
    /// A command you ran with `!`, and what it printed.
    Shell,
    Bot,
    Forge,
    /// Written by this TUI, not stored anywhere.
    Local,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: Option<String>,
    pub author: String,
    pub kind: Author,
    pub text: String,
    pub ts_ms: i64,
    /// The run that wrote it, for bot replies and run notices.
    pub run_id: Option<String>,
    /// Hidden from bots until you share it (spec §6.5).
    pub hidden: bool,
    /// For a notice from Forge about an approval: the one it asks or
    /// answers.
    pub approval: Option<ApprovalNotice>,
}

/// A reply being written right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stream {
    pub run_id: String,
    pub run: u64,
    pub bot: String,
    pub channel: String,
    pub text: String,
}

#[derive(Debug, Default)]
pub struct ChannelLog {
    pub entries: Vec<Entry>,
    ids: HashSet<String>,
    pub loaded: bool,
}

impl ChannelLog {
    fn push(&mut self, entry: Entry) {
        if let Some(id) = &entry.id
            && !self.ids.insert(id.clone())
        {
            return;
        }
        self.entries.push(entry);
    }
}

#[derive(Debug)]
pub struct App {
    pub screen: Screen,
    pub focus: Focus,
    pub connection: Connection,
    /// Shared channels in sidebar order (`all` first).
    pub channels: Vec<String>,
    /// The bot that gets a channel's messages without an @mention.
    pub routes: HashMap<String, String>,
    /// The project interactive runs work on, for the header.
    pub project: Option<String>,
    pub bots: Vec<BotInfo>,
    /// The open channel: a shared one, or `@bot` for a bot chat.
    pub current: String,
    /// Highlighted sidebar row while browsing.
    pub sidebar: usize,
    pub logs: HashMap<String, ChannelLog>,
    pub streams: Vec<Stream>,
    pub runs: Vec<RunSummary>,
    pub run_cursor: usize,
    /// The run last loaded with its steps; shown while it's the selected one.
    pub detail: Option<RunDetail>,
    /// What bots did with their tools, by run.
    pub activity: Activity,
    pub runs_tab: RunsTab,
    /// The log tab: every event, searchable.
    pub log: EventLog,
    pub composer: Composer,
    /// Lines scrolled up from the newest message.
    pub scroll: usize,
    /// The first key of a two-key command (`g` then a screen letter).
    pub pending_g: bool,
    /// Newest event seen; resubscribing starts after it.
    pub last_seq: i64,
    /// Permission asks waiting on you, oldest first.
    pub asks: Vec<ApprovalInfo>,
    /// Asks you put off with esc; they stay under waiting.
    pub later: HashSet<u64>,
    /// Your edited command for an ask, used by the answer you pick next;
    /// kept until the ask is gone, so a refused answer loses no edit.
    pub edited: Option<(u64, String)>,
    /// Asks you answered whose reply hasn't come: they show no card.
    pub answering: HashSet<u64>,
    /// The card last drawn, and when it first was.
    pub shown: Option<(u64, Instant)>,
    /// The Board screen.
    pub board: Board,
}

impl Default for App {
    fn default() -> Self {
        Self {
            screen: Screen::Chat,
            focus: Focus::Typing,
            connection: Connection::Connecting,
            channels: vec!["all".into()],
            routes: HashMap::new(),
            project: None,
            bots: Vec::new(),
            current: "all".into(),
            sidebar: 0,
            logs: HashMap::new(),
            streams: Vec::new(),
            runs: Vec::new(),
            run_cursor: 0,
            detail: None,
            activity: Activity::default(),
            runs_tab: RunsTab::default(),
            log: EventLog::default(),
            composer: Composer::default(),
            scroll: 0,
            pending_g: false,
            last_seq: 0,
            asks: Vec::new(),
            later: HashSet::new(),
            edited: None,
            answering: HashSet::new(),
            shown: None,
            board: Board::default(),
        }
    }
}

impl App {
    pub fn update(&mut self, msg: Msg) -> Vec<Effect> {
        match msg {
            Msg::Connected { daemon, factory } => self.connected(daemon, factory),
            Msg::Disconnected => {
                self.connection = Connection::Lost;
                Vec::new()
            }
            Msg::Event(e) => {
                let mut effects = board(self.board.heard(&e));
                effects.extend(self.event(e));
                effects
            }
            Msg::Board(m) => board(self.board.take(m)),
            Msg::Delta(d) => {
                self.delta(d);
                Vec::new()
            }
            Msg::History { channel, messages } => {
                let log = self.logs.entry(channel).or_default();
                log.loaded = true;
                for m in messages {
                    log.push(entry(m));
                }
                log.entries.sort_by_key(|e| e.ts_ms);
                Vec::new()
            }
            Msg::Channels(list) => {
                self.take_channels(list);
                Vec::new()
            }
            Msg::Bots(bots) => {
                self.bots = bots;
                Vec::new()
            }
            Msg::Runs(runs) => {
                self.runs = runs;
                self.run_cursor = self.run_cursor.min(self.runs.len().saturating_sub(1));
                self.load_detail()
            }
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
            Msg::Doctor(checks) => {
                for c in checks {
                    let glyph = forge::glyphs::check(c.status);
                    self.note(&format!("{glyph} {} · {}", c.name, c.detail));
                }
                Vec::new()
            }
            Msg::Preview { text, preview } => self.previewed(&text, preview),
            Msg::Note(text) => {
                self.note(&text);
                Vec::new()
            }
            Msg::Answered { id, reply } => {
                match reply {
                    // forged posts what you answered; nothing to add.
                    Ok(()) => {}
                    Err(why) => {
                        self.answering.remove(&id);
                        self.note(&format!("ask {id} is still open: {why}"));
                    }
                }
                Vec::new()
            }
        }
    }

    /// forged answered: load everything that shows.
    fn connected(&mut self, daemon: String, factory: String) -> Vec<Effect> {
        self.connection = Connection::Connected { daemon, factory };
        // Replies cut off by a restart end with the run's events; the asks
        // are loaded again, unanswered ones with cards.
        self.streams.clear();
        self.answering.clear();
        let mut effects = vec![
            Effect::Request(Request::LoadChannels),
            Effect::Request(Request::LoadBots),
            Effect::Request(Request::LoadRuns),
            Effect::Request(Request::LoadAsks),
            Effect::Request(Request::LoadHistory(self.current.clone())),
            Effect::Request(Request::LoadProject),
            Effect::Request(Request::LoadActivity),
        ];
        effects.extend(board(self.board.reconnected()));
        effects
    }

    /// The screen was drawn at `at`: a card first shown now starts settling.
    pub fn drawn(&mut self, at: Instant) {
        let card = self.card().map(|a| a.id);
        self.shown = match (self.shown, card) {
            (Some((shown, since)), Some(id)) if shown == id => Some((shown, since)),
            (_, Some(id)) => Some((id, at)),
            (_, None) => None,
        };
    }

    /// The card that takes keys now: one drawn and on screen for
    /// [`CARD_SETTLE`] (spec §17.3: a key never answers an ask you haven't
    /// seen).
    pub fn live_card(&self) -> Option<u64> {
        let id = self.card()?.id;
        match self.shown {
            Some((shown, since)) if shown == id && since.elapsed() >= CARD_SETTLE => Some(id),
            _ => None,
        }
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
        self.scroll = 0;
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
                    if let Some(run) = &m.run_id
                        && m.author_kind == "bot"
                    {
                        self.streams.retain(|s| &s.run_id != run);
                    }
                    let channel = m.channel.clone();
                    self.logs.entry(channel).or_default().push(entry(m));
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
            "channel.created" | "factory.loaded" => vec![
                Effect::Request(Request::LoadChannels),
                Effect::Request(Request::LoadBots),
            ],
            "project.linked" => vec![Effect::Request(Request::LoadProject)],
            kind if kind.starts_with("approval.") => vec![Effect::Request(Request::LoadAsks)],
            kind if kind.starts_with("run.") => {
                // A run's change of state (`run.granted` isn't one).
                if let Ok(run) = RunChanged::deserialize(&e.data)
                    && !matches!(run.status, RunStatus::Queued | RunStatus::Running)
                {
                    // Ended or paused: whatever streamed isn't being written anymore.
                    self.streams.retain(|s| s.run_id != run.id);
                }
                vec![
                    Effect::Request(Request::LoadBots),
                    Effect::Request(Request::LoadRuns),
                ]
            }
            _ => Vec::new(),
        }
    }

    fn delta(&mut self, d: RunDelta) {
        if let Some(s) = self.streams.iter_mut().find(|s| s.run_id == d.run_id) {
            s.text.push_str(&clean(&d.text));
            return;
        }
        self.streams.push(Stream {
            text: clean(&d.text),
            run_id: d.run_id,
            run: d.run,
            bot: d.bot,
            channel: d.channel,
        });
    }

    /// A line from the TUI itself in the open channel.
    pub fn note(&mut self, text: &str) {
        self.logs
            .entry(self.current.clone())
            .or_default()
            .push(Entry {
                id: None,
                author: "forge".into(),
                kind: Author::Local,
                text: text.to_string(),
                ts_ms: jiff::Timestamp::now().as_millisecond(),
                run_id: None,
                hidden: false,
                approval: None,
            });
    }

    /// Open a channel or bot chat, loading its history the first time.
    pub fn open(&mut self, channel: &str) -> Vec<Effect> {
        self.current = channel.to_string();
        self.scroll = 0;
        self.composer.unconfirm();
        let loaded = self.logs.get(channel).is_some_and(|l| l.loaded);
        if loaded {
            Vec::new()
        } else {
            vec![Effect::Request(Request::LoadHistory(channel.to_string()))]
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

    pub fn entries(&self) -> &[Entry] {
        self.logs.get(&self.current).map_or(&[], |l| &l.entries)
    }

    pub fn streams_here(&self) -> impl Iterator<Item = &Stream> {
        self.streams.iter().filter(|s| s.channel == self.current)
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
    /// another run's are dropped at once, so they never show under its name.
    pub fn load_detail(&mut self) -> Vec<Effect> {
        let selected = self.selected_run().map(|r| r.number);
        if self.detail.as_ref().map(|d| d.run.number) != selected {
            self.detail = None;
        }
        match selected {
            Some(n) if self.screen == Screen::Runs => vec![Effect::Request(Request::LoadRun(n))],
            _ => Vec::new(),
        }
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

    /// The asks waiting on you, as loaded: what you noted about asks that
    /// are gone goes with them.
    fn take_asks(&mut self, asks: Vec<ApprovalInfo>) {
        self.asks = asks
            .into_iter()
            // The kinds answered in place so far.
            .filter(|a| {
                matches!(
                    a.ask,
                    forge_proto::Ask::Permission(_)
                        | forge_proto::Ask::Budget(_)
                        | forge_proto::Ask::Trust(_)
                )
            })
            .collect();
        let open: HashSet<u64> = self.asks.iter().map(|a| a.id).collect();
        self.later.retain(|id| open.contains(id));
        self.answering.retain(|id| open.contains(id));
        if matches!(self.composer, Composer::AskEdit { id, .. } if !open.contains(&id)) {
            self.composer = Composer::default();
        }
        self.edited = self.edited.take().filter(|(id, _)| open.contains(id));
    }

    fn take_channels(&mut self, list: Vec<ChannelInfo>) {
        self.routes = list
            .iter()
            .filter_map(|c| Some((c.name.clone(), c.default_bot.clone()?)))
            .collect();
        self.channels = list
            .into_iter()
            .map(|c| c.name)
            .filter(|n| !n.starts_with('@'))
            .collect();
    }

    /// What needs you: interrupted runs and permission asks (spec §17.2,
    /// Waiting).
    pub fn waiting(&self) -> usize {
        self.runs
            .iter()
            .filter(|r| r.status == RunStatus::Interrupted)
            .count()
            + self.asks.len()
    }

    /// The ask that takes the keys: the oldest one in the open channel you
    /// haven't put off (spec §17.3, focused card). Not while you're writing
    /// a message, so a `y` you type never answers an ask that just came in.
    pub fn card(&self) -> Option<&ApprovalInfo> {
        let writing = matches!(
            self.composer_mode(),
            ComposerMode::Message | ComposerMode::Confirm | ComposerMode::Shell
        );
        if self.screen != Screen::Chat || writing {
            return None;
        }
        self.asks.iter().find(|a| {
            a.channel.as_deref() == Some(self.current.as_str())
                && !self.later.contains(&a.id)
                && !self.answering.contains(&a.id)
        })
    }

    /// What the composer holds.
    pub fn composer_mode(&self) -> ComposerMode {
        self.composer.mode()
    }

    /// Your edit of the card's command, if you made one.
    pub fn edit_for(&self, id: u64) -> Option<&str> {
        self.edited
            .as_ref()
            .filter(|(edited, _)| *edited == id)
            .map(|(_, command)| command.as_str())
    }
}

/// The board's calls, as effects.
pub fn board(calls: Vec<BoardCall>) -> Vec<Effect> {
    calls
        .into_iter()
        .map(|c| Effect::Request(Request::Board(c)))
        .collect()
}

fn entry(m: MessageInfo) -> Entry {
    let hidden = m.hidden();
    let kind = match m.author_kind.as_str() {
        "you" => Author::You,
        "shell" => Author::Shell,
        "forge" => Author::Forge,
        _ => Author::Bot,
    };
    Entry {
        id: Some(m.id),
        author: m.author,
        kind,
        text: clean(&m.text),
        ts_ms: m.ts_ms,
        run_id: m.run_id,
        hidden,
        approval: m.approval.map(super::notices::taken),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    pub fn message(seq: i64, channel: &str, author: &str, kind: &str, text: &str) -> MessageInfo {
        MessageInfo {
            seq,
            id: format!("m{seq}"),
            channel: channel.into(),
            author: author.into(),
            author_kind: kind.into(),
            text: text.into(),
            ts_ms: seq,
            run_id: (kind == "bot").then(|| "run-1".to_string()),
            visibility: forge_proto::Visibility::All,
            approval: None,
        }
    }

    pub fn posted(seq: i64, m: &MessageInfo) -> Msg {
        Msg::Event(EventRecord {
            seq,
            factory: "acme".into(),
            ts_ms: seq,
            kind: "message.posted".into(),
            subject: format!("channel:{}", m.channel),
            data: serde_json::to_value(m).unwrap(),
        })
    }

    pub fn delta(text: &str) -> Msg {
        Msg::Delta(RunDelta {
            factory: "acme".into(),
            run: 1,
            run_id: "run-1".into(),
            bot: "developer".into(),
            channel: "all".into(),
            text: text.into(),
        })
    }

    #[test]
    fn connecting_loads_everything_and_drops_stale_streams() {
        let mut app = App::default();
        app.update(delta("half a"));
        let effects = app.update(Msg::Connected {
            daemon: "0.1.0".into(),
            factory: "acme".into(),
        });
        assert!(app.streams.is_empty());
        assert_eq!(
            effects,
            [
                Effect::Request(Request::LoadChannels),
                Effect::Request(Request::LoadBots),
                Effect::Request(Request::LoadRuns),
                Effect::Request(Request::LoadAsks),
                Effect::Request(Request::LoadHistory("all".into())),
                Effect::Request(Request::LoadProject),
                Effect::Request(Request::LoadActivity)
            ]
        );
    }

    #[test]
    fn a_streamed_reply_becomes_its_message() {
        let mut app = App::default();
        app.update(delta("Hel"));
        app.update(delta("lo\u{1b}[2J"));
        assert_eq!(app.streams[0].text, "Hello", "escape sequences are removed");

        let reply = message(2, "all", "developer", "bot", "Hello");
        app.update(posted(5, &reply));
        assert!(app.streams.is_empty());
        assert_eq!(app.entries()[0].text, "Hello");
        assert_eq!(app.last_seq, 5);
    }

    #[test]
    fn history_and_events_never_show_a_message_twice() {
        let mut app = App::default();
        let m = message(1, "all", "you", "you", "hi");
        app.update(posted(1, &m));
        app.update(Msg::History {
            channel: "all".into(),
            messages: vec![m],
        });
        assert_eq!(app.entries().len(), 1);
    }

    /// The event forged appends when run #1 (`run-1`) becomes `status`.
    fn run_changed(seq: i64, status: RunStatus) -> Msg {
        let run = RunChanged {
            run: 1,
            id: "run-1".into(),
            bot: "developer".into(),
            channel: "all".into(),
            status,
            wait_reason: None,
            authorization: "you_confirmed".into(),
            error: None,
            card: None,
            unknown_steps: Vec::new(),
        };
        Msg::Event(EventRecord {
            seq,
            factory: "acme".into(),
            ts_ms: seq,
            kind: format!("run.{status}"),
            subject: "run:1".into(),
            data: serde_json::to_value(run).unwrap(),
        })
    }

    #[test]
    fn run_events_refresh_bots_and_runs_and_end_streams() {
        let reload = [
            Effect::Request(Request::LoadBots),
            Effect::Request(Request::LoadRuns),
        ];
        let mut app = App::default();
        app.update(delta("partial"));
        assert_eq!(app.update(run_changed(8, RunStatus::Running)), reload);
        let granted = Msg::Event(EventRecord {
            seq: 9,
            factory: "acme".into(),
            ts_ms: 9,
            kind: "run.granted".into(),
            subject: "run:1".into(),
            data: json!({ "run_id": "run-1", "grant": "{}" }),
        });
        assert_eq!(app.update(granted), reload);
        assert_eq!(app.streams.len(), 1, "still being written");
        assert_eq!(app.update(run_changed(10, RunStatus::Interrupted)), reload);
        assert!(app.streams.is_empty());
    }

    #[test]
    fn the_runs_screen_loads_the_selected_runs_steps_and_drops_another_runs() {
        use crate::tui::keys::tests::run;
        let detail = |r: &RunSummary| {
            Msg::Run(Box::new(RunDetail {
                run: r.clone(),
                steps: Vec::new(),
                config_snapshot: String::new(),
                workspace: None,
            }))
        };
        let (first, second) = (
            run(2, "all", RunStatus::Running),
            run(1, "all", RunStatus::Completed),
        );
        let mut app = App::default();
        let listed = Msg::Runs(vec![first.clone(), second.clone()]);
        assert!(app.update(listed.clone()).is_empty(), "not while in chat");
        app.screen = Screen::Runs;
        let load = |n| vec![Effect::Request(Request::LoadRun(n))];
        assert_eq!(app.update(listed), load(2));
        app.update(detail(&second));
        assert!(app.detail.is_none(), "run #1 isn't the selected one");
        app.update(detail(&first));
        assert_eq!(app.detail.as_ref().map(|d| d.run.number), Some(2));

        // A step of the selected run reloads it; another run's doesn't.
        let step = |run: u64| {
            let called = ToolCalled {
                run,
                ..crate::tui::activity::tests::call("r", "run_command", "ls")
            };
            Msg::Event(crate::tui::activity::tests::event(9, 9, &called))
        };
        assert_eq!(app.update(step(2)), load(2));
        assert!(app.update(step(1)).is_empty());

        app.run_cursor = 1;
        assert_eq!(app.load_detail(), load(1));
        assert!(
            app.detail.is_none(),
            "run #2's steps never show under run #1"
        );
    }

    #[test]
    fn an_accepted_answer_adds_no_note_and_a_refused_one_says_why() {
        let mut app = App::default();
        app.answering.insert(7);
        app.update(Msg::Answered {
            id: 7,
            reply: Ok(()),
        });
        assert!(app.entries().is_empty(), "forged posts what you answered");
        app.update(Msg::Answered {
            id: 7,
            reply: Err("it was answered already".into()),
        });
        assert_eq!(
            app.entries()[0].text,
            "ask 7 is still open: it was answered already"
        );
        assert!(!app.answering.contains(&7), "its card comes back");
    }

    #[test]
    fn channels_say_which_bot_gets_messages_without_a_mention() {
        let mut app = App::default();
        let channel = |name: &str, default_bot: Option<&str>| ChannelInfo {
            name: name.into(),
            members: Vec::new(),
            default_bot: default_bot.map(String::from),
        };
        app.update(Msg::Channels(vec![
            channel("all", Some("product-owner")),
            channel("@developer", None),
        ]));
        assert_eq!(app.channels, ["all"], "bot chats are listed with the bots");
        assert_eq!(
            app.routes.get("all").map(String::as_str),
            Some("product-owner")
        );
        assert_eq!(app.running(), 0);
    }

    #[test]
    fn opening_a_channel_loads_its_history_once() {
        let mut app = App::default();
        assert_eq!(
            app.open("@developer"),
            [Effect::Request(Request::LoadHistory("@developer".into()))]
        );
        app.update(Msg::History {
            channel: "@developer".into(),
            messages: Vec::new(),
        });
        app.open("all");
        assert!(app.open("@developer").is_empty());
    }
}
