//! `find_memories`: a bot looks up its own memories, of every project, by
//! their words or by a number. It changes nothing, so a roll call and an
//! answer to another bot have it too.
//!
//! A marked one is only named among those found by words. Asked for by its
//! number it's read, and taints the run (spec §16.1). So is one that's gone,
//! while its words are kept.

use super::Outcome;
use crate::context::{fenced, memory_named, memory_told};
use forge_core::redact::Redactor;
use forge_store::memories::gone::{Gone, How};
use forge_store::memories::{self, Memory, matching};
use forge_store::{Connection, StoreError};
use serde::Deserialize;
use serde_json::{Value, json};
use std::fmt::Write as _;

/// The most that are found by words.
const MOST: u32 = 10;

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FindMemoriesArgs {
    #[serde(default)]
    pub words: Option<String>,
    #[serde(default)]
    pub number: Option<i64>,
}

/// What the model is told about `find_memories`.
pub fn spec() -> (&'static str, Value) {
    (
        "Look up your own memories, those of every project. With `words` you get the 10 that match \
         best; with a `number` that one whole, also why you saved it and, for 30 days after it's \
         replaced or dropped, what became of it. Use it to find the one the person means, or to \
         say why you believe something. One saved after reading untrusted content is only named \
         among those found by words: reading it by its number counts as reading that content.",
        json!({
            "type": "object",
            "properties": {
                "words": { "type": "string", "description": "Words to look for in their texts and tags; any of them matches" },
                "number": { "type": "integer", "description": "One memory's number" }
            },
            "additionalProperties": false
        }),
    )
}

/// What `bot` asked for of its memories, without `secrets`.
pub fn find(
    conn: &Connection,
    bot: &str,
    args: &FindMemoriesArgs,
    secrets: &Redactor,
) -> Result<Outcome, StoreError> {
    match (&args.words, args.number) {
        (Some(words), None) => by_words(conn, bot, words, secrets),
        (None, Some(number)) => by_number(conn, bot, number, secrets),
        _ => Ok(Outcome::refused("Give either `words` or a `number`.")),
    }
}

fn by_words(
    conn: &Connection,
    bot: &str,
    words: &str,
    secrets: &Redactor,
) -> Result<Outcome, StoreError> {
    let found = matching::search(conn, bot, words, None, MOST)?;
    if found.is_empty() {
        return Ok(Outcome::done(
            "None of your memories has any of these words. Try others that say the same.",
            None,
        ));
    }
    let mut text = String::from("Your memories with any of these words, the best match first:");
    for memory in &found {
        if memory.tainted {
            let _ = write!(
                text,
                "\n\n{}: ! saved after reading untrusted content from outside, so not shown here",
                memory_named(memory)
            );
        } else {
            let _ = write!(text, "\n\n{}", memory_told(memory, secrets));
        }
    }
    Ok(Outcome::wrapped(text))
}

fn by_number(
    conn: &Connection,
    bot: &str,
    number: i64,
    secrets: &Redactor,
) -> Result<Outcome, StoreError> {
    let Some(memory) = memories::of_bot(conn, bot, number)? else {
        return Ok(Outcome::refused(format!(
            "You have no memory {number}, or it went more than 30 days ago."
        )));
    };
    let mut text = memory_told(&memory, secrets);
    let _ = write!(text, "\n\n{}", learned(&memory, secrets));
    if let Some(old) = memory.replaces {
        let _ = write!(text, "\nIt took the place of memory {old}.");
    }
    if let Some(other) = memory.same_as {
        let _ = write!(text, "\nIt says the same as memory {other}.");
    }
    if let Some(gone) = &memory.gone {
        let _ = write!(text, "\n\n{}", went(gone, secrets));
    }
    let mut outcome = Outcome::wrapped(text);
    if memory.tainted {
        outcome.taints = vec![format!(
            "memory {number}, saved after reading untrusted content"
        )];
    }
    Ok(outcome)
}

/// What a memory was learned from: Forge knows the card, and its bot said
/// the rest.
fn learned(memory: &Memory, secrets: &Redactor) -> String {
    let on = on_card(memory.card);
    match &memory.why {
        Some(why) => format!("Learned{on} from this:\n{}", reason(why, secrets)),
        None if memory.card.is_some() => format!("Learned{on}. No reason was kept."),
        None => "No reason was kept.".into(),
    }
}

/// How a memory went. Why one was replaced, the one in its place says.
fn went(gone: &Gone, secrets: &Redactor) -> String {
    let mut said = String::from("It's gone: ");
    match (gone.how, gone.replaced_by) {
        (How::Replaced, Some(by)) => {
            let _ = write!(said, "memory {by} took its place");
        }
        (How::Replaced, None) => said.push_str("another took its place"),
        (How::Dropped, _) => said.push_str("you dropped it"),
        (How::MadeRoom, _) => said.push_str("it had the lowest score, and made room for another"),
        (How::Faded, _) => said.push_str("it wasn't needed for a while"),
        (How::Deleted, _) => said.push_str("the person deleted it"),
        (How::EarlierBot, _) => said.push_str("an earlier bot with your id kept it, not you"),
    }
    if let Some(run) = gone.run {
        let _ = write!(said, " in run #{run}");
    }
    said.push_str(&on_card(gone.card));
    match &gone.why {
        Some(why) => {
            let _ = write!(said, ", for this:\n{}", reason(why, secrets));
        }
        None => said.push('.'),
    }
    said
}

fn on_card(card: Option<i64>) -> String {
    card.map(|card| format!(" on card #{card}"))
        .unwrap_or_default()
}

fn reason(why: &str, secrets: &Redactor) -> String {
    fenced("why", &secrets.redact(why))
}
