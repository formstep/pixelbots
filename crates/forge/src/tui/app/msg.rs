//! What the app is told: what forged answered or sent, and what the
//! runtime saw of the terminal and the clock.

use crate::tui::board::BoardMsg;
use crate::tui::completion::Item;
use crate::tui::composer::{Outgoing, Posted};
use crate::tui::dialog::form::Answered;
use crate::tui::files::FilesMsg;
use crate::tui::first_launch::StarterMsg;
use crate::tui::install::TemplateMsg;
use crate::tui::messages::Page;
use crate::tui::new_factory::Made;
use crate::tui::not_done::WhatsMissing;
use crate::tui::routines::RoutinesMsg;
use crate::tui::secrets::SecretsMsg;
use crate::tui::setups::SetupMsg;
use forge::folders::Here;
use forge_proto::{
    ApprovalInfo, BotInfo, ChannelChange, ChannelInfo, Check, EventRecord, MemoryList, PostPreview,
    ProjectInfo, RunDelta, RunDetail, RunSummary, UsageSummary,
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
    /// The steps of a run can't be read, as this says.
    RunUnread {
        run: u64,
        why: String,
    },
    /// What the factory's runs used, or why forged couldn't say.
    Usage(Result<UsageSummary, String>),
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
    /// A line from the client itself, shown in the current channel.
    Note(String),
    /// Why the folder you named isn't linked.
    NotLinked(String),
    /// What came of a request a form sent.
    Filled(Box<Answered>),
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
    /// forged didn't take what you said is missing on a card, and why.
    WhatsMissingRefused {
        answer: WhatsMissing,
        why: String,
    },
    Board(BoardMsg),
    Files(FilesMsg),
    Routines(RoutinesMsg),
    /// What forged said for `/install`'s form.
    Template(TemplateMsg),
    /// What forged said for first launch's form.
    Starter(StarterMsg),
    /// What forged said for `/setup`.
    Setup(SetupMsg),
}
