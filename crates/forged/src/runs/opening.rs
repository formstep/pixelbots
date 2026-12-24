//! What a new run starts from (spec §5.2, §5.5, §6.2), in this order:
//! - its instructions;
//! - what it's given: the bot's memories that fit its request, then the
//!   notes other bots left it;
//! - what it reads of its channel;
//! - its task.
//!
//! It is built, journaled and marked in the transaction that makes or
//! starts the run, so a resumed run reads what it started from and a note
//! is given to one run only. Anything in it that was written after reading
//! untrusted content taints the run (§16.1).

use crate::context::{self, Recalled};
use forge_core::redact::Redactor;
use forge_core::run::RunMode;
use forge_llm::ChatMessage;
use forge_store::notes::{self, Note};
use forge_store::{Connection, StoreError, Tx, memories};

/// A new run's first messages, and what giving them does.
#[derive(Debug, Clone)]
pub struct Opening {
    messages: Vec<ChatMessage>,
    recalled: Option<Recalled>,
    notes: Vec<Note>,
    /// What in it taints the run, if anything.
    sources: Vec<String>,
}

impl Opening {
    /// `seed` comes from [`context::seed`]: the bot's instructions, then
    /// what it reads of its channel. Between them go its memories that fit
    /// `request` and, unless a run of `mode` only answers, the notes
    /// waiting for it, each without the secrets known now.
    pub fn new(
        conn: &Connection,
        seed: Vec<ChatMessage>,
        bot: &str,
        request: &str,
        mode: RunMode,
        secrets: &Redactor,
    ) -> Result<Self, StoreError> {
        let found = memories::search(conn, bot, request, None, context::MEMORY_LIMIT)?;
        let recalled = context::recalled(&found, secrets);
        // A run that only answers can't act on them: they wait for one that can.
        let notes = if mode.only_answers() {
            Vec::new()
        } else {
            notes::for_run(conn, bot)?
        };
        let mut given = Vec::new();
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
        let mut messages = seed;
        let after_instructions = messages.len().min(1);
        messages.splice(after_instructions..after_instructions, given);
        Ok(Self {
            messages,
            recalled,
            notes,
            sources,
        })
    }

    /// Add what comes after what it reads: its task, or what it was asked.
    pub fn push(&mut self, message: ChatMessage) {
        self.messages.push(message);
    }

    /// It reads what `sources` say taints it (from [`super::trust`]).
    pub fn read(&mut self, sources: Vec<String>) {
        self.sources.extend(sources);
    }

    pub fn messages(&self) -> &[ChatMessage] {
        &self.messages
    }

    /// The run `run_id`, numbered `number`, started from this. Its memories
    /// count as used once more, its notes are delivered into it, and it's
    /// tainted by what it read.
    pub fn opened(&self, tx: &mut Tx<'_>, run_id: &str, number: i64) -> Result<(), StoreError> {
        if let Some(r) = &self.recalled {
            memories::used(tx, &r.ids)?;
        }
        notes::deliver(tx, &self.notes, run_id, number)?;
        super::trust::taint(tx, run_id, &self.sources)
    }

    pub fn into_messages(self) -> Vec<ChatMessage> {
        self.messages
    }
}
