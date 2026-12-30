//! What the app is told: what forged answered or sent, and what the
//! runtime saw of the terminal and the clock.

use crate::tui::board::BoardMsg;
use crate::tui::completion::Item;
use crate::tui::composer::{Outgoing, Posted};
use crate::tui::dialog::form::Answered;
use crate::tui::first_launch::StarterMsg;
use crate::tui::install::TemplateMsg;
use crate::tui::knowledge::KnowledgeMsg;
use crate::tui::messages::Page;
use crate::tui::new_factory::Made;
use crate::tui::opening::{Lit, Opened};
use crate::tui::project_files::ProjectFilesMsg;
use crate::tui::routines::RoutinesMsg;
use crate::tui::saying_no::No;
use crate::tui::secrets::SecretsMsg;
use forge::folders::Here;
use forge_proto::{
    ApprovalInfo, BotInfo, BotsAtOnce, Check, EventRecord, MacSettings, MemoryList, PostPreview,
    ProjectInfo, RunDelta, RunDetail, RunSummary, UsageLimits, UsageSummary,
};
use std::path::PathBuf;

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
    /// A chat's newest messages.
    History {
        channel: String,
        page: Page,
    },
    /// A chat's newest messages can't be read, as this says.
    HistoryUnread {
        channel: String,
        why: String,
    },
    /// The messages of a chat before the loaded ones, or why they
    /// didn't load.
    Older {
        channel: String,
        answer: Result<Page, String>,
    },
    Bots(Vec<BotInfo>),
    Runs(Vec<RunSummary>),
    Run(Box<RunDetail>),
    /// The steps of a run can't be read, as this says.
    RunUnread {
        run: u64,
        why: String,
    },
    /// What the factory's runs used, or why forged couldn't say.
    Usage(Result<UsageSummary, String>),
    /// What a project's runs used, or why forged couldn't say.
    UsageOf {
        project: String,
        answer: Result<UsageSummary, String>,
    },
    /// How much of your subscriptions' limits is used, or why forged
    /// couldn't say.
    Limits(Result<UsageLimits, String>),
    /// This Mac's settings that forged goes by, or why it couldn't read or
    /// keep them.
    MacSettings(Result<MacSettings, String>),
    /// How many bots work at once on this Mac, or why forged couldn't say.
    BotsAtOnce(Result<BotsAtOnce, String>),
    /// The number you set, as it holds now, or why it isn't kept.
    BotsAtOnceSet(Result<BotsAtOnce, String>),
    Models(
        crate::tui::settings::models::Call,
        crate::tui::settings::models::Reply,
    ),
    /// The factory's projects, or why forged couldn't list them.
    Projects(Result<Vec<ProjectInfo>, String>),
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
    /// A bot's memories, for its page, or why they can't be read.
    Memories {
        bot: String,
        answer: Result<MemoryList, String>,
    },
    /// What forged said of the secrets and servers.
    Secrets(SecretsMsg),
    /// Which runs a message would start, or why forged can't say.
    Preview {
        message: Outgoing,
        answer: Result<PostPreview, String>,
    },
    /// What came of posting a message, or why it wasn't posted.
    Posted {
        message: Outgoing,
        answer: Result<Posted, String>,
    },
    /// A line from the client itself, shown in the open chat.
    Note(String),
    /// What came of a request a form sent.
    Filled(Box<Answered>),
    /// Time passed while something on screen moves: the next frame.
    Tick,
    /// Time passed while something on screen goes out of date
    /// ([`App::out_of_date`](super::App::out_of_date)).
    ReadAgain,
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
    /// forged didn't take a no of yours with its words, and why.
    NoRefused {
        no: No,
        why: String,
    },
    /// The connection ended, as this says, before forged's answer to a no of
    /// yours: whether it took it shows once the asks are listed again.
    NoInDoubt {
        no: No,
        why: String,
    },
    Board(BoardMsg),
    Knowledge(KnowledgeMsg),
    ProjectFiles(ProjectFilesMsg),
    /// Your text editor was asked to open something, or why it couldn't be.
    Opened {
        lit: Lit,
        answer: Result<Opened, String>,
    },
    Routines(RoutinesMsg),
    /// What forged said for `/install`'s form.
    Template(TemplateMsg),
    /// What forged said for first launch's form.
    Starter(StarterMsg),
}
