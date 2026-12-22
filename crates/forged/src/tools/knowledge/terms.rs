//! `propose_glossary_term` (spec §5.4, ADR 24): a bot proposes a term, what
//! it means and the words the team doesn't use for it, a row of
//! `knowledge/GLOSSARY.md`, whose Avoid cell the wording check blocks on
//! (ADR 18). You see the row in the glossary as it is; accepting writes it
//! into the glossary as it is then, so terms proposed one after another
//! don't stale each other. One proposal of a term waits at a time.

use super::super::proposals::{Proposed, Proposer, Proposing, reason};
use super::super::{Outcome, Write};
use crate::files::{self, Unreadable};
use forge_core::approval::TermAsk;
use forge_core::files::{GLOSSARY, MAX_SHOWN};
use forge_core::glossary::entry::Entry;
use forge_core::redact::Redactor;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProposeTermArgs {
    pub term: String,
    pub meaning: String,
    /// The words the team doesn't use for it.
    #[serde(default)]
    pub avoid: Vec<String>,
    pub reason: String,
}

/// What the model is told about `propose_glossary_term`.
pub fn spec() -> (&'static str, Value) {
    (
        "Propose a term for the factory's glossary, `knowledge/GLOSSARY.md`: the term, what it \
         means in a sentence or two, and the words the team doesn't use for it, which the \
         wording check then blocks. A term the glossary has already gets this meaning and \
         these words in its row. The person sees the row and nothing is written until they \
         accept it; go on with your work meanwhile. One proposal of a term waits at a time.",
        json!({
            "type": "object",
            "properties": {
                "term": { "type": "string", "description": "The term, as the team writes it, e.g. `Order`" },
                "meaning": { "type": "string", "description": "What it means, on one line" },
                "avoid": { "type": "array", "items": { "type": "string" }, "description": "Words the team doesn't use for it, e.g. `purchase`; none if there are none" },
                "reason": { "type": "string", "description": "Why, in a sentence, shown with the term" }
            },
            "required": ["term", "meaning", "reason"],
            "additionalProperties": false
        }),
    )
}

/// A proposed term, its row and reason checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Term {
    pub entry: Entry,
    /// Trimmed, on one line.
    pub reason: String,
}

/// What a proposal of `term` would write, as its call's summary says it.
pub fn target(term: &str) -> String {
    format!("{GLOSSARY}: {term}")
}

/// Check a proposed term, before it's decided: what the model is told if
/// it's refused. Refused: a row the glossary can't hold ([`Entry::new`]),
/// a cell that holds what looks like a secret, and a reason that's
/// missing, more than a line, hides anything or holds a secret.
pub fn check(args: &ProposeTermArgs, secrets: &Redactor) -> Result<Term, String> {
    let entry = Entry::new(&args.term, &args.meaning, &args.avoid)
        .and_then(|entry| secret_free(&entry, secrets).map(|()| entry))
        .map_err(|why| format!("Nothing was proposed: {why}."))?;
    Ok(Term {
        entry,
        reason: reason(&args.reason, secrets)?,
    })
}

/// Why `entry` can't be written, if one of its cells holds what looks like
/// a secret: the factory's knowledge is shared through Git.
pub fn secret_free(entry: &Entry, secrets: &Redactor) -> Result<(), String> {
    let mut cells = [&entry.term, &entry.meaning]
        .into_iter()
        .chain(&entry.avoid);
    if cells.any(|cell| secrets.holds_secret(cell)) {
        return Err(
            "the term's row holds what looks like a secret; the factory's knowledge is shared \
             through Git"
                .into(),
        );
    }
    Ok(())
}

/// The factory's glossary at `root` as it is (empty for none), and as it
/// would be with `entry`: refused if it can't be read, can't take the row,
/// or would be more than Forge shows. Blocking: it reads a file.
pub fn applied(root: &Path, entry: &Entry) -> Result<(String, String), String> {
    let now = match files::read(root, GLOSSARY) {
        Ok(text) => text,
        Err(Unreadable::Gone) => String::new(),
        Err(e) => return Err(format!("`{GLOSSARY}`: {e}")),
    };
    let written = entry.into_glossary(&now)?;
    if u64::try_from(written.len()).is_ok_and(|n| n > MAX_SHOWN) {
        return Err(format!(
            "the glossary would be larger than {} KB",
            MAX_SHOWN / 1024
        ));
    }
    Ok((now, written))
}

/// Propose a checked term to the factory at `root`, as `by`: refused if
/// the glossary can't take its row now. Blocking: file system work.
pub fn propose(root: &Path, term: Term, by: Proposer) -> Outcome {
    if let Err(why) = applied(root, &term.entry) {
        return Outcome::refused(format!("Nothing was proposed: {why}."));
    }
    // Marked when it's put in Waiting, as the run is then.
    let ask = TermAsk::new(&by.bot, &term.entry, &term.reason, true);
    let proposed = Proposed::new(Proposing::Term(ask), term.entry.meaning, String::new(), by);
    Outcome::writing(Write::Proposal(proposed))
}

#[cfg(test)]
mod tests;
