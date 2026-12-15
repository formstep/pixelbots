//! The TUI's state and how it changes. No terminal, no socket: messages come
//! in, the state changes, and effects for the runtime to perform come out.
//! That keeps every behavior testable without a screen or a daemon.

pub use super::composer::{Composer, ComposerMode};
use super::log::EventLog;
use forge::text::clean;
use forge_proto::{
    ApprovalInfo, BotInfo, ChannelInfo, Check, EventRecord, GrantScope, MessageInfo, PostPreview,
    RunDelta, RunStatus, RunSummary,
};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// Which screen is showing (spec §17.2; the others arrive with their milestones).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Chat,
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
    /// forged's reply to your answer to an ask: what it did, or why it
    /// refused (then the ask is yours to answer again).
    Answered {
        id: u64,
        reply: Result<String, String>,
    },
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
    /// Hidden from bots until you share it (spec §6.5).
    pub hidden: bool,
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
    pub bots: Vec<BotInfo>,
    /// The open channel: a shared one, or `@bot` for a bot chat.
    pub current: String,
    /// Highlighted sidebar row while browsing.
    pub sidebar: usize,
    pub logs: HashMap<String, ChannelLog>,
    pub streams: Vec<Stream>,
    pub runs: Vec<RunSummary>,
    pub run_cursor: usize,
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
}

impl Default for App {
    fn default() -> Self {
        Self {
            screen: Screen::Chat,
            focus: Focus::Typing,
            connection: Connection::Connecting,
            channels: vec!["all".into()],
            bots: Vec::new(),
            current: "all".into(),
            sidebar: 0,
            logs: HashMap::new(),
            streams: Vec::new(),
            runs: Vec::new(),
            run_cursor: 0,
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
        }
    }
}

impl App {
    pub fn update(&mut self, msg: Msg) -> Vec<Effect> {
        match msg {
            Msg::Connected { daemon, factory } => {
                self.connection = Connection::Connected { daemon, factory };
                // Replies cut off by a restart end with the run's events;
                // the asks are loaded again, unanswered ones with cards.
                self.streams.clear();
                self.answering.clear();
                vec![
                    Effect::Request(Request::LoadChannels),
                    Effect::Request(Request::LoadBots),
                    Effect::Request(Request::LoadRuns),
                    Effect::Request(Request::LoadAsks),
                    Effect::Request(Request::LoadHistory(self.current.clone())),
                ]
            }
            Msg::Disconnected => {
                self.connection = Connection::Lost;
                Vec::new()
            }
            Msg::Event(e) => self.event(e),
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
                self.channels = list
                    .into_iter()
                    .map(|c| c.name)
                    .filter(|n| !n.starts_with('@'))
                    .collect();
                Vec::new()
            }
            Msg::Bots(bots) => {
                self.bots = bots;
                Vec::new()
            }
            Msg::Runs(runs) => {
                self.runs = runs;
                self.run_cursor = self.run_cursor.min(self.runs.len().saturating_sub(1));
                Vec::new()
            }
            Msg::Asks(asks) => {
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
                    Ok(done) => self.note(&done),
                    Err(why) => {
                        self.answering.remove(&id);
                        self.note(&format!("ask {id} is still open: {why}"));
                    }
                }
                Vec::new()
            }
        }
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
            kind if kind.starts_with("approval.") => vec![Effect::Request(Request::LoadAsks)],
            kind if kind.starts_with("run.") => {
                if kind != "run.queued"
                    && kind != "run.running"
                    && let Some(id) = e.data["id"].as_str()
                {
                    // Ended or paused: whatever streamed isn't being written anymore.
                    self.streams.retain(|s| s.run_id != id);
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
                hidden: false,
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
        hidden,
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
                Effect::Request(Request::LoadHistory("all".into()))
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

    #[test]
    fn run_events_refresh_bots_and_runs_and_end_streams() {
        let mut app = App::default();
        app.update(delta("partial"));
        let effects = app.update(Msg::Event(EventRecord {
            seq: 9,
            factory: "acme".into(),
            ts_ms: 9,
            kind: "run.interrupted".into(),
            subject: "run:1".into(),
            data: json!({"run": 1, "id": "run-1"}),
        }));
        assert_eq!(
            effects,
            [
                Effect::Request(Request::LoadBots),
                Effect::Request(Request::LoadRuns)
            ]
        );
        assert!(app.streams.is_empty());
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
