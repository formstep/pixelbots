//! What a run starts with after its instructions and before its request
//! (spec §5.2, §5.5): the bot's memories that fit the request, then the
//! notes other bots left it. Both are read, given and marked in the
//! transaction that journals the run's seed, so a resumed run reads what it
//! started from and a note is given to one run only. Either one written
//! after reading untrusted content taints the run (§16.1).

use crate::context::{self, Recalled};
use forge_core::redact::Redactor;
use forge_llm::ChatMessage;
use forge_store::notes::{self, Note};
use forge_store::{Connection, StoreError, Tx, memories, runs};

/// What a run is given, before it's journaled.
#[derive(Debug, Clone, Default)]
pub struct Given {
    /// The messages, in order, for right after the system prompt.
    pub messages: Vec<ChatMessage>,
    recalled: Option<Recalled>,
    notes: Vec<Note>,
    tainted: bool,
}

/// What `bot`'s run for `request` is given: its memories that fit, and,
/// unless `with_notes` is false (an answer-only run), the notes waiting
/// for it. Each without the secrets known now.
pub fn given(
    conn: &Connection,
    bot: &str,
    request: &str,
    with_notes: bool,
    secrets: &Redactor,
) -> Result<Given, StoreError> {
    let found = memories::search(conn, bot, request, None, context::MEMORY_LIMIT)?;
    let recalled = context::recalled(&found, secrets);
    let notes = if with_notes {
        notes::for_run(conn, bot)?
    } else {
        Vec::new()
    };
    let mut given = Given {
        tainted: recalled.as_ref().is_some_and(|r| r.tainted),
        ..Given::default()
    };
    if let Some(r) = &recalled {
        given.messages.push(ChatMessage::user(r.text.clone()));
    }
    if let Some((text, tainted)) = context::notes_given(&notes, secrets) {
        given.messages.push(ChatMessage::user(text));
        given.tainted |= tainted;
    }
    given.recalled = recalled;
    given.notes = notes;
    Ok(given)
}

/// The run `run_id`, numbered `number`, was given `given`: its memories
/// count as used once more, its notes are delivered into it, and it's
/// tainted if one of them was.
pub fn gave(tx: &mut Tx<'_>, run_id: &str, number: i64, given: &Given) -> Result<(), StoreError> {
    if let Some(r) = &given.recalled {
        memories::used(tx, &r.ids)?;
    }
    notes::deliver(tx, &given.notes, run_id, number)?;
    if given.tainted {
        runs::taint(tx, run_id)?;
    }
    Ok(())
}
