//! A bot's memory (spec §5.3, §5.4): `save_memory` keeps a short note for
//! the bot's later runs, freely, with no ask, and `drop_memory` lets one go.
//! [`find`] looks them up, and with [`judge`] a bot says which held. Each is
//! written with the call's result, in one transaction, so once or not at
//! all; whether the run had read untrusted text by then is read in that
//! transaction, and marks the memory `!` (spec §16.1). Memories are private
//! to the bot and never hold a secret (§16.2).
//!
//! One is of the run's project. One for every project is saved only if you
//! told the bot so (ADR 67), which that transaction reads too. If the bot
//! has others like a new one, it's shown them first, and says what the new
//! one is to them.

pub mod find;
pub mod judge;

use super::{Cleared, Outcome, Write, board};
use crate::context::{memory_named, memory_told};
use forge_core::memory::score::Source;
use forge_core::memory::{self, Kept, MAX_PER_BOT, MAX_WHY, Unkept};
use forge_core::redact::Redactor;
use forge_store::memories::score::{self, Came, Verdict};
use forge_store::memories::{self, Beside, For, Memory, NewMemory, Refused, Whose};
use forge_store::memories::{gone, matching};
use forge_store::runs::{self, Run};
use forge_store::{Connection, StoreError, Tx};
use serde::Deserialize;
use serde_json::{Value, json};
use std::fmt::Write as _;

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveMemoryArgs {
    pub text: String,
    pub why: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub every_project: bool,
    #[serde(default)]
    pub replaces: Option<i64>,
    #[serde(default)]
    pub same_as: Option<i64>,
    #[serde(default)]
    pub new: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DropMemoryArgs {
    pub number: i64,
    pub why: String,
}

/// The run that saves, drops or judges, and its bot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keeper {
    pub bot: String,
    pub run_id: String,
}

/// A checked memory, still to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemorySave {
    pub by: Keeper,
    pub body: String,
    pub tags: Vec<String>,
    pub why: String,
    pub kept_for: For,
    pub beside: Option<Beside>,
}

/// A memory to drop, with its reason checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryDrop {
    pub by: Keeper,
    pub id: i64,
    pub why: String,
}

/// What a bot says a new memory is to those it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Said {
    Nothing,
    New,
    Beside(Beside),
}

impl Said {
    /// What `args` say, if it's one thing.
    fn of(args: &SaveMemoryArgs) -> Option<Self> {
        match (args.replaces, args.same_as, args.new) {
            (None, None, false) => Some(Self::Nothing),
            (None, None, true) => Some(Self::New),
            (Some(id), None, false) => Some(Self::Beside(Beside::Replaces(id))),
            (None, Some(id), false) => Some(Self::Beside(Beside::SameAs(id))),
            _ => None,
        }
    }
}

/// What the model is told about `save_memory`.
pub fn spec() -> (&'static str, Value) {
    (
        "Save a short note to your memory, for your later runs. Save one when the person \
         corrected you, when a review found something, or when something failed and you found out \
         why. Keep what will help in later work, not a record of this run: on a card, your reply \
         already tells that. Where a test, a lint or a script would catch it, that beats a \
         memory: add it, or if you can't, say so in your reply. Where a skill of yours should \
         have said it, propose the change. Say when it applies and what to do then, in your own \
         words: one thing per memory, never a \
         secret or a whole file. Your memories are private to you, and of the project \
         this run is in: your runs there start with the ones that fit. If you have others like \
         it, nothing is saved yet: you're shown them, and save it again with `replaces`, \
         `same_as` or `new`. When the person says that one of yours is wrong or has changed, \
         replace it, or let it go with `drop_memory`.",
        json!({
            "type": "object",
            "properties": {
                "text": { "type": "string", "description": "The note, at most 2000 characters" },
                "why": {
                    "type": "string",
                    "description": format!("What you learned it from, in a line of at most {MAX_WHY} characters; Forge adds the run and its card")
                },
                "tags": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Up to 8 words that help find it, lowercase with dashes"
                },
                "every_project": {
                    "type": "boolean",
                    "description": "Keep it for your runs in every project, not only this \
                                    one's: for what the person told you that holds everywhere. \
                                    Only a run they started with their own message, which read \
                                    nothing from outside, may do that"
                },
                "replaces": {
                    "type": "integer",
                    "description": "The number of the memory whose place it takes: that one goes, \
                                    and this one is for the same project"
                },
                "same_as": {
                    "type": "integer",
                    "description": "The number of a memory that says the same. If that's one this \
                                    project's runs have already, nothing new is saved"
                },
                "new": {
                    "type": "boolean",
                    "description": "It's new, though others share its words: all of them stand"
                }
            },
            "required": ["text", "why"],
            "additionalProperties": false
        }),
    )
}

/// What the model is told about `drop_memory`.
pub fn drop_spec() -> (&'static str, Value) {
    (
        "Drop one of your memories: one that's wrong, or that the person told you to forget. One \
         for every project, or of another project, goes only in a run they started with their own \
         message, which read nothing from outside; one saved after reading untrusted content, in \
         any run that read nothing from outside. If another is right in its place, use \
         `save_memory` with `replaces` instead. A dropped one can still be read by its number for \
         30 days. `find_memories` has the numbers.",
        json!({
            "type": "object",
            "properties": {
                "number": { "type": "integer", "description": "The memory's number" },
                "why": {
                    "type": "string",
                    "description": format!("Why it goes, in a line of at most {MAX_WHY} characters")
                }
            },
            "required": ["number", "why"],
            "additionalProperties": false
        }),
    )
}

/// Check a memory to save: refused if it's empty, too long, holds a
/// character you wouldn't see or a secret, or has a tag that isn't a plain
/// word; and shown those it's like, if there are any and the bot didn't say
/// what it is to them.
pub fn save(
    conn: &Connection,
    args: &SaveMemoryArgs,
    by: Keeper,
    secrets: &Redactor,
) -> Result<Outcome, StoreError> {
    let unkept = |why: Unkept| Outcome::refused(format!("Nothing was saved: {why}."));
    let (body, tags) = match memory::checked(Kept::Memory, &args.text, &args.tags, secrets) {
        Ok(checked) => checked,
        Err(why) => return Ok(unkept(why)),
    };
    let why = match memory::why(&args.why, secrets) {
        Ok(why) => why,
        Err(why) => return Ok(unkept(why)),
    };
    let beside = match Said::of(args) {
        Some(Said::Beside(beside)) => Some(beside),
        Some(Said::New) => None,
        Some(Said::Nothing) => {
            let alike = matching::alike(conn, &by.bot, &body)?;
            if !alike.is_empty() {
                return Ok(shown(&alike, secrets));
            }
            None
        }
        None => {
            return Ok(Outcome::refused(
                "Nothing was saved: give one of `replaces`, `same_as` and `new`, not more.",
            ));
        }
    };
    Ok(Outcome::writing(Write::Memory(MemorySave {
        by,
        body,
        tags,
        why,
        kept_for: if args.every_project {
            For::EveryProject
        } else {
            For::ItsProject
        },
        beside,
    })))
}

/// The memories a new one is like, for the bot to say what it is to them. A
/// marked one is told by its number, so this taints no run.
fn shown(alike: &[Memory], secrets: &Redactor) -> Outcome {
    let mut text = String::from(
        "Nothing was saved yet: you have memories that share at least half of this one's words.",
    );
    for memory in alike {
        if memory.tainted {
            let _ = write!(
                text,
                "\n\n{}, saved after reading untrusted content: reading it with `find_memories` \
                 counts as reading that content.",
                memory_named(memory)
            );
        } else {
            let _ = write!(text, "\n\n{}", memory_told(memory, secrets));
        }
    }
    text.push_str(
        "\n\nSave it again and say which it is: `replaces` with a number if it takes that one's \
         place, `same_as` with a number if it says the same, or `new` if neither.",
    );
    Outcome {
        cleared: Cleared::BeforeWrapped,
        ..Outcome::refused(text)
    }
}

/// Check a memory to drop.
pub fn drop_one(args: &DropMemoryArgs, by: Keeper, secrets: &Redactor) -> Outcome {
    match memory::why(&args.why, secrets) {
        Ok(why) => Outcome::writing(Write::DropMemory(MemoryDrop {
            by,
            id: args.number,
            why,
        })),
        Err(why) => Outcome::refused(format!("Nothing was dropped: {why}.")),
    }
}

/// Write a checked memory in the caller's transaction: what the model is
/// told, and whether it went as asked. Marked `!` if the run has read
/// untrusted text by now; an error if there's no such run. One for every
/// project is refused unless you told the bot so, as the run is now, and so
/// is one that replaces another project's.
pub fn put(tx: &mut Tx<'_>, m: &MemorySave) -> Result<(String, bool), StoreError> {
    let Keeper { bot, run_id } = &m.by;
    let run = keepers_run(tx.conn(), run_id)?;
    let told = board::requester(tx.conn(), &run)?.you_told();
    if m.kept_for == For::EveryProject
        && let Err(why) = told
    {
        let said = format!(
            "Nothing was saved: a memory for every project is saved only in a run the person \
             started with their own message, and {why}. Leave out `every_project` to save it \
             for this project."
        );
        return Ok((said, false));
    }
    match m.beside {
        Some(Beside::SameAs(id)) => {
            let other = memories::current(tx.conn(), bot, id)?;
            if other.is_some_and(|other| says_it_already(&other, &run, m.kept_for)) {
                // It held, then. That a marked run can't say so of an
                // unmarked one changes nothing here.
                let came = score::judge(tx, bot, id, run_id, Verdict::Held)?;
                let said = match came {
                    Ok(came @ Came::General(_)) => {
                        let came = judge::came_of(id, Verdict::Held, came);
                        format!("Nothing new was saved. {came}")
                    }
                    _ => format!("Nothing new was saved: memory {id} says it already."),
                };
                return Ok((said, true));
            }
        }
        Some(Beside::Replaces(id)) if m.kept_for == For::ItsProject => {
            // One for every project is refused by the store, whoever asks.
            let elsewhere = memories::current(tx.conn(), bot, id)?
                .filter(|old| old.whose != Whose::EveryProject)
                .and_then(|old| held_elsewhere(&old, &run));
            if let Some(held) = elsewhere
                && let Err(why) = told
            {
                let said = format!(
                    "Nothing was saved: memory {id} is {held}. It's replaced only in a run the \
                     person started with their own message, and {why}. Save this one as `new`, or \
                     with `same_as`: both stand."
                );
                return Ok((said, false));
            }
        }
        Some(Beside::Replaces(_)) | None => {}
    }
    let new = NewMemory {
        bot,
        body: &m.body,
        tags: &m.tags,
        why: &m.why,
        run: run_id,
        source: match told {
            Ok(()) => Source::You,
            Err(_) => Source::Learned,
        },
        kept_for: m.kept_for,
        beside: m.beside,
    };
    Ok(match memories::save(tx, new)? {
        Ok(saved) => (said_saved(&saved, &run), true),
        Err(refused) => (format!("Nothing was saved: {}", why_not(refused)), false),
    })
}

/// Whether `other` does for `run` what a new one that says the same would. A
/// marked one doesn't in a run that isn't: what you say there is how a mark
/// is left behind. One whose project isn't known does if the run can say
/// that it held, which makes it this project's.
fn says_it_already(other: &Memory, run: &Run, kept_for: For) -> bool {
    let is_given = match &other.whose {
        Whose::EveryProject => true,
        Whose::Project(project) => kept_for == For::ItsProject && *project == run.project,
        Whose::NotKnown => kept_for == For::ItsProject && run.tainted == other.tainted,
    };
    is_given && (run.tainted || !other.tainted)
}

fn said_saved(saved: &Memory, run: &Run) -> String {
    // It became one with the one it says the same as, which stays.
    if let Some(stays) = saved.gone.as_ref().and_then(|gone| gone.replaced_by) {
        return format!("Saved: memory {stays}, which says the same, is for every project now.");
    }
    let mut said = format!("Saved as memory {}", saved.id);
    match &saved.whose {
        Whose::EveryProject => said.push_str(", for every project"),
        Whose::Project(project) if *project != run.project => {
            let _ = write!(said, ", for {project}");
        }
        Whose::Project(_) | Whose::NotKnown => {}
    }
    if let Some(old) = saved.replaces {
        let _ = write!(said, ", in place of memory {old}");
    }
    if saved.tainted {
        said.push_str(", marked as written after reading untrusted content");
    }
    said.push('.');
    said
}

fn keepers_run(conn: &Connection, run_id: &str) -> Result<Run, StoreError> {
    runs::get(conn, run_id)?.ok_or_else(|| StoreError::NotFound(format!("there's no run {run_id}")))
}

/// Drop a memory in the caller's transaction: what the model is told, and
/// whether it went. An unmarked one that's for every project, or another
/// project's, goes only if you told the bot so, as the run is now.
pub fn put_drop(tx: &mut Tx<'_>, m: &MemoryDrop) -> Result<(String, bool), StoreError> {
    let Keeper { bot, run_id } = &m.by;
    let run = keepers_run(tx.conn(), run_id)?;
    let elsewhere = memories::current(tx.conn(), bot, m.id)?
        .filter(|memory| !memory.tainted)
        .and_then(|memory| held_elsewhere(&memory, &run));
    if let Some(held) = elsewhere
        && let Err(why) = board::requester(tx.conn(), &run)?.you_told()
    {
        let said = format!(
            "Nothing was dropped: memory {} is {held}. It's dropped only in a run the person \
             started with their own message, and {why}. If it's wrong, say so in your reply with \
             its number: they can tell you to forget it in the factory's chat. What holds in this \
             project you can save as `new`: both stand.",
            m.id
        );
        return Ok((said, false));
    }
    Ok(match gone::drop_one(tx, bot, m.id, run_id, &m.why)? {
        Ok(dropped) => {
            let said = format!(
                "Dropped memory {}. It can be read by its number for 30 days.",
                dropped.id
            );
            (said, true)
        }
        Err(refused) => (format!("Nothing was dropped: {}", why_not(refused)), false),
    })
}

/// Whose `memory` is, if it holds in other projects than `run`'s.
fn held_elsewhere(memory: &Memory, run: &Run) -> Option<String> {
    match &memory.whose {
        Whose::EveryProject => Some("for every project".into()),
        Whose::Project(project) if *project != run.project => {
            Some(format!("from {project}, not from this project"))
        }
        Whose::Project(_) | Whose::NotKnown => None,
    }
}

/// Why a memory isn't saved, dropped or judged, and what to do instead.
fn why_not(refused: Refused) -> String {
    match refused {
        Refused::Missing => "you have no memory of that number, or it's gone. `find_memories` \
             says which you have."
            .into(),
        Refused::Unmarked => "this run read untrusted content, and that memory was saved without \
             any, so it stays as it is. Save what you learned beside it, as `new`."
            .into(),
        Refused::Elsewhere => "it's another project's, and only that one's runs show whether it \
             holds."
            .into(),
        Refused::General => "that memory is for every project, and one for this project alone \
             doesn't take its place. Save yours as `new`: both stand, and in this project it \
             comes first."
            .into(),
        Refused::Marked => "a memory saved after reading untrusted content is never for every \
             project, nor is one that takes its place. Save what the person told you as `new`, \
             and let the marked one go with `drop_memory`."
            .into(),
        Refused::Full => format!(
            "you keep {MAX_PER_BOT} memories, the most a bot keeps, and one saved after reading \
             untrusted content takes no other's place. Go on without this one."
        ),
    }
}

#[cfg(test)]
mod tests;
