//! What the app asks of the runtime: calls to forged, and what only a
//! terminal, an editor or a browser can do.

use crate::tui::board::BoardCall;
use crate::tui::composer::Outgoing;
use crate::tui::files::FilesCall;
use crate::tui::first_launch::StarterCall;
use crate::tui::install::TemplateCall;
use crate::tui::memory::{MemoryCall, MemoryEdit};
use crate::tui::new_factory::Plan;
use crate::tui::not_done::WhatsMissing;
use crate::tui::routines::RoutineCall;
use crate::tui::secrets::SecretCall;
use crate::tui::setups::SetupCall;
use forge_proto::{ChannelChange, GrantScope};
use std::path::PathBuf;

/// Something the runtime should do for the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// A call to forged; its answer comes back as a [`super::Msg`].
    Request(Request),
    /// Run a command on your terminal and record it in `channel` (spec §6.5).
    Shell {
        channel: String,
        command: String,
    },
    /// Work out what the `!` line you're typing could become, off the key
    /// path and on this Mac only; the answer is [`super::Msg::ShellCompleted`].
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
    Post(Outgoing),
    /// Ask which runs a message would start, before posting it.
    Preview(Outgoing),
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
    /// Load what the factory's runs used, for its page.
    LoadUsage,
    /// Load one run with its steps, for the runs' page.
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
    /// Answer the ask whether a card is done with what's missing.
    WhatsMissing(WhatsMissing),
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
    /// Cancel every run left of a roll call, in this order.
    StopRollCall(Vec<u64>),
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
    /// The factory's routines: listed, switched, started, paused.
    Routines(RoutineCall),
    /// `/install`'s form: a template previewed, or installed.
    Template(TemplateCall),
    /// First launch's form: starter bots suggested, checked or added.
    Starter(StarterCall),
    /// `/setup`: bots' setups listed, or one started.
    Setup(SetupCall),
}
