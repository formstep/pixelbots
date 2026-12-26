//! What a new run starts from (spec §5.2, §5.5, §6.2), in this order:
//! - its instructions;
//! - what it's given: the bot's memories that fit its request, the notes
//!   other bots left it, which files its project has, and for the factory's
//!   lead how the factory is;
//! - what it reads of its chat;
//! - its task.
//!
//! It is built, journaled and marked in the transaction that makes or
//! starts the run, so a resumed run reads what it started from and a note
//! is given to one run only. Anything in it that was written after reading
//! untrusted content taints the run (§16.1).

use super::{journal, trust};
use crate::context::{self, Recalled, Work};
use forge_core::Slug;
use forge_core::config::{Bot, Factory};
use forge_core::conversation::ChatMessage;
use forge_core::redact::Redactor;
use forge_core::run::RunMode;
use forge_store::messages::Message;
use forge_store::notes::{self, Note};
use forge_store::project_files::{self, Which};
use forge_store::runs::{self, NewRun, Run};
use forge_store::{Connection, StoreError, Tx, memories};

/// What an opening is made from: whose run it is, what it's for, and what
/// it's asked.
#[derive(Debug, Clone, Copy)]
pub struct Basis<'a> {
    pub factory: &'a Factory,
    pub bot: &'a Bot,
    pub mode: RunMode,
    pub work: Work<'a>,
    /// Your handle, if you set one.
    pub you: Option<&'a Slug>,
    /// What it reads of its chat.
    pub history: &'a [Message],
    /// What its memories are found for.
    pub request: &'a str,
    pub secrets: &'a Redactor,
}

/// A new run's first messages, and what giving them does. [`Self::queue`]
/// and [`Self::begin`] do all of it at once, and nothing does a part.
#[derive(Debug)]
pub struct Opening {
    /// Its bot's instructions, then what it's given.
    given: Vec<ChatMessage>,
    /// What it reads of its chat, then its task.
    asked: Vec<ChatMessage>,
    recalled: Option<Recalled>,
    notes: Vec<Note>,
    /// What in it taints the run, if anything.
    sources: Vec<String>,
}

impl Opening {
    /// Its bot's instructions and what it reads of its chat. Between them
    /// go its bot's memories that fit what it's asked and, unless the run
    /// only answers, the notes waiting for the bot, each without the
    /// secrets known now, and the names of its project's files.
    pub fn of(conn: &Connection, basis: &Basis<'_>) -> Result<Self, StoreError> {
        let Basis {
            factory,
            bot,
            mode,
            work,
            you,
            history,
            request,
            secrets,
        } = *basis;
        let mut given = context::seed(factory, bot, history, work, you.map(Slug::as_str));
        // The first is its instructions.
        let asked = given.split_off(1);
        let id = bot.config.bot.id.as_str();
        let found = memories::search(conn, id, request, None, context::MEMORY_LIMIT)?;
        let recalled = context::recalled(&found, secrets);
        // A run that only answers can't act on them: they wait for one that can.
        let notes = if mode.only_answers() {
            Vec::new()
        } else {
            notes::for_run(conn, id)?
        };
        let mut sources = Vec::new();
        if let Some(r) = &recalled {
            given.push(ChatMessage::user(r.text.clone()));
            if r.tainted {
                sources.push("a memory saved after reading untrusted content".into());
            }
        }
        if let Some((text, tainted)) = context::notes_given(&notes, secrets) {
            given.push(ChatMessage::user(text));
            if tainted {
                sources.push("a note left after reading untrusted content".into());
            }
        }
        let files = project_files::list(conn, work.project(), Which::Current)?;
        if let Some(text) = context::files_there(work.project(), &files, secrets) {
            given.push(ChatMessage::user(text));
        }
        sources.extend(trust::of_messages(history));
        Ok(Self {
            given,
            asked,
            recalled,
            notes,
            sources,
        })
    }

    /// Add to what it's given, before what it reads of its chat.
    pub fn give(&mut self, message: ChatMessage) {
        self.given.push(message);
    }

    /// Add what comes after what it reads: its task, or what it was asked.
    pub fn push(&mut self, message: ChatMessage) {
        self.asked.push(message);
    }

    /// It reads what `sources` say taints it (from [`super::trust`]).
    pub fn read(&mut self, sources: Vec<String>) {
        self.sources.extend(sources);
    }

    /// Make the run `new`, queued, which starts from this. [`super::spawn`]
    /// drives it once the transaction is in.
    pub fn queue(self, tx: &mut Tx<'_>, new: NewRun<'_>) -> Result<Run, StoreError> {
        let run = runs::insert(tx, new)?;
        self.begin(tx, &run)?;
        Ok(run)
    }

    /// `run` starts from this: it's journaled as the run's conversation,
    /// which is returned. Its memories count as used once more, its notes
    /// are delivered into the run, and the run is tainted by what it read.
    pub(super) fn begin(self, tx: &mut Tx<'_>, run: &Run) -> Result<Vec<ChatMessage>, StoreError> {
        let mut messages = self.given;
        messages.extend(self.asked);
        for message in &messages {
            journal::append(tx, &run.id, message)?;
        }
        if let Some(r) = &self.recalled {
            memories::used(tx, &r.ids)?;
        }
        notes::deliver(tx, &self.notes, &run.id, run.number)?;
        trust::taint(tx, &run.id, &self.sources)?;
        Ok(messages)
    }
}
