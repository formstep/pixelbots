//! What running a call produced: what the model is told, and what's still
//! to write with it.

use super::{
    BoardWrite, FileChange, MemoryDrop, MemorySave, MemoryVerdicts, NoteSend, asking,
    project_files, proposals,
};
use crate::git::Snapshot;

/// What running a call produced.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    /// Whether the call did what it was asked.
    pub ok: bool,
    /// What the model is told.
    pub text: String,
    /// Whether the secrets are out of `text` yet.
    pub cleared: Cleared,
    /// The file it read, wrote or deleted, to record.
    pub change: Option<FileChange>,
    /// Snapshots of what git commands lost, to record.
    pub snapshots: Vec<Snapshot>,
    /// The refs a command line moved, to record (ADR 13).
    pub moves: crate::git::Moves,
    /// What's still to write: it's written with the call's result, in one
    /// transaction, so once or not at all, and what it says replaces
    /// `text` and `ok`.
    pub write: Option<Write>,
    /// Untrusted content it read, each said in a few words: the run is
    /// tainted by it in the transaction that gives it the result (spec
    /// §16.1).
    pub taints: Vec<String>,
    /// A picture the model sees beside the text; never journaled.
    pub image: Option<forge_proto::ToolImage>,
}

/// When the secrets are taken out of an outcome's text (spec §16.2).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Cleared {
    /// As it's stored, all of it.
    #[default]
    WhenStored,
    /// Out of all it read, before Forge's own label or fence was put around
    /// that ([`Outcome::wrapped`]).
    BeforeWrapped,
}

/// A write a call makes with its result (see [`Outcome::write`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Write {
    /// A card created, changed or commented on; boxed, as it carries what
    /// it changes and who a comment asks.
    Board(Box<BoardWrite>),
    /// A skill change or a brief put in Waiting.
    Proposal(proposals::Proposed),
    /// A project, a bot, or a change to one, put in Waiting; boxed, as it
    /// carries all of a plan.
    Ask(Box<asking::ToAsk>),
    /// A memory saved.
    Memory(MemorySave),
    /// A memory dropped.
    DropMemory(MemoryDrop),
    /// Which memories held and which were wrong.
    JudgeMemories(MemoryVerdicts),
    /// A note sent to another bot.
    Note(NoteSend),
    /// A version of a project's file, or one removed; boxed, as it carries
    /// its text.
    ProjectFile(Box<project_files::FileWrite>),
    /// What a card's work came to; boxed, as it carries pictures.
    Result(Box<forge_store::results::NewResult>),
    /// The answer to a question, from the run (its id) it started.
    Answer(String),
}

impl Outcome {
    pub fn done(text: impl Into<String>, change: Option<FileChange>) -> Self {
        Self {
            ok: true,
            text: text.into(),
            change,
            ..Self::default()
        }
    }

    /// What a call read, in Forge's own words that say whose it is and how
    /// far to trust it. It's told as it is: a bot can write a `.env` file
    /// whose values are those words, and clearing them would take the label
    /// or the fence off. So whoever makes `text` has cleared each thing it
    /// read of the secrets of at least the run's own folder.
    pub fn wrapped(text: impl Into<String>) -> Self {
        Self {
            cleared: Cleared::BeforeWrapped,
            ..Self::done(text, None)
        }
    }

    pub fn refused(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    /// A call allowed to go ahead that writes with its result, which
    /// replaces this text.
    pub fn writing(write: Write) -> Self {
        Self {
            write: Some(write),
            ..Self::refused("Nothing was written.")
        }
    }
}
