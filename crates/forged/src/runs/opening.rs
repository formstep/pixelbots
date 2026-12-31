//! What a new run starts from (spec §5.2, §5.5, §6.2), in this order:
//! - its instructions;
//! - what it's given: the names of the knowledge that fits what it's asked,
//!   its bot's memories, of its project and for every project, the notes
//!   other bots left it, which files its project has, for the factory's lead
//!   how the factory is, and what other runs its bot has under way (a run
//!   queued with its opening is told these two last, as it starts);
//! - what it reads of its chat;
//! - its task.
//!
//! It is built, journaled and marked in the transaction that makes or
//! starts the run, so a resumed run reads what it started from and a note
//! is given to one run only. Anything in it that was written after reading
//! untrusted content taints the run (§16.1); a marked memory and a marked
//! file are only told of by number, which doesn't.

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
    /// What its knowledge and its memories are found for.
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
    /// go the names of the knowledge that fits, its bot's memories of its
    /// project and for every project and, unless the run only answers, the
    /// notes waiting for the bot, each without the secrets known now, and the
    /// names of its project's files.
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
        let found = memories::matching::for_run(conn, id, work.project(), request)?;
        let recalled = context::recalled(&found, mode, secrets);
        let mut opening = Self {
            given,
            asked,
            recalled: None,
            notes: Vec::new(),
            sources: Vec::new(),
        };
        if let Some(text) = context::known(factory, bot, request, secrets) {
            opening.give(ChatMessage::user(text));
        }
        if let Some(r) = recalled {
            opening.give(ChatMessage::user(r.text.clone()));
            opening.recalled = Some(r);
        }
        // A run that only answers can't act on them: they wait for one that can.
        if !mode.only_answers() {
            opening.hand_over(notes::for_run(conn, id)?, secrets);
        }
        let files = project_files::list(conn, work.project(), Which::Current)?;
        if let Some(text) = context::files_there(work.project(), &files, secrets) {
            opening.give(ChatMessage::user(text));
        }
        opening.sources.extend(trust::of_messages(history));
        Ok(opening)
    }

    /// Give it `notes`, without `secrets`: they're delivered into the run
    /// that starts from this, and a marked one taints it.
    pub fn hand_over(&mut self, notes: Vec<Note>, secrets: &Redactor) {
        if let Some((text, tainted)) = context::notes_given(&notes, secrets) {
            self.give(ChatMessage::user(text));
            if tainted {
                let source = "a note left after reading untrusted content";
                self.sources.push(source.into());
            }
        }
        self.notes.extend(notes);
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
    /// which is returned. Its memories that fit count as used once more, its
    /// notes are delivered into the run, and the run is tainted by what it
    /// read.
    pub(crate) fn begin(self, tx: &mut Tx<'_>, run: &Run) -> Result<Vec<ChatMessage>, StoreError> {
        let mut messages = self.given;
        messages.extend(self.asked);
        for message in &messages {
            journal::append(tx, &run.id, message)?;
        }
        if let Some(r) = &self.recalled {
            memories::used(tx, &r.fitting)?;
        }
        notes::deliver(tx, &self.notes, &run.id, run.number)?;
        trust::taint(tx, &run.id, &self.sources)?;
        Ok(messages)
    }
}
