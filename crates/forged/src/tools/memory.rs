//! A bot's memory (spec §5.3, §5.4): `save_memory` keeps a short note for
//! the bot's later runs, freely, with no ask. It's written with the call's
//! result, in one transaction, so once or not at all; whether the run had
//! read untrusted text by then is read in that transaction, and marks the
//! memory `!` (spec §16.1). Memories are private to the bot and never hold
//! a secret (§16.2).
//!
//! It's of the run's project. One for every project is saved only if you
//! told the bot so (ADR 67), which that transaction reads too.

use super::{Outcome, Write, board};
use forge_core::memory::{self, Kept, MAX_PER_BOT};
use forge_core::redact::Redactor;
use forge_store::memories::{self, By, For, Full, NewMemory};
use forge_store::{StoreError, Tx, runs};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveMemoryArgs {
    pub text: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub every_project: bool,
}

/// A checked memory, still to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemorySave {
    pub bot: String,
    pub run_id: String,
    pub body: String,
    pub tags: Vec<String>,
    pub kept_for: For,
}

/// What the model is told about `save_memory`.
pub fn spec() -> (&'static str, Value) {
    (
        "Save a short note to your memory, for your later runs: a fact about this project, a \
         way of working the person asked for, a fix that worked, a pitfall. Your memories are \
         private to you, and of the project this run is in: your runs there start with the ones \
         that fit, and the person can read, edit and delete them. Save the gist in your own \
         words, one thing per memory, never a secret or a whole file.",
        json!({
            "type": "object",
            "properties": {
                "text": { "type": "string", "description": "The note, at most 2000 characters" },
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
                }
            },
            "required": ["text"],
            "additionalProperties": false
        }),
    )
}

/// Check a memory `bot` saves in run `run_id`: refused if it's empty, too
/// long, holds a character you wouldn't see or a secret, or has a tag that
/// isn't a plain word.
pub fn save(args: &SaveMemoryArgs, bot: &str, run_id: &str, secrets: &Redactor) -> Outcome {
    let (body, tags) = match memory::checked(Kept::Memory, &args.text, &args.tags, secrets) {
        Ok(checked) => checked,
        Err(why) => return Outcome::refused(format!("Nothing was saved: {why}.")),
    };
    Outcome::writing(Write::Memory(MemorySave {
        bot: bot.to_string(),
        run_id: run_id.to_string(),
        body,
        tags,
        kept_for: if args.every_project {
            For::EveryProject
        } else {
            For::ItsProject
        },
    }))
}

/// Write a checked memory in the caller's transaction: what the model is
/// told, and whether it was saved. Marked `!` if the run has read
/// untrusted text by now, or can't be found. One for every project is
/// refused unless you told the bot so, as the run is now.
pub fn put(tx: &mut Tx<'_>, m: &MemorySave) -> Result<(String, bool), StoreError> {
    if m.kept_for == For::EveryProject {
        let Some(run) = runs::get(tx.conn(), &m.run_id)? else {
            return Err(StoreError::NotFound(format!("there's no run {}", m.run_id)));
        };
        if let Err(why) = board::requester(tx.conn(), &run)?.you_told() {
            let said = format!(
                "Nothing was saved: a memory for every project is saved only in a run the person \
                 started with their own message, and {why}. Leave out `every_project` to save it \
                 for this project."
            );
            return Ok((said, false));
        }
    }
    let saved = memories::save(
        tx,
        NewMemory {
            bot: &m.bot,
            body: &m.body,
            tags: &m.tags,
            by: By::Run(&m.run_id, m.kept_for),
        },
    )?;
    let whose = match m.kept_for {
        For::ItsProject => "",
        For::EveryProject => ", for every project",
    };
    Ok(match saved {
        Ok(saved) if saved.tainted => (
            format!(
                "Saved as memory {}, marked as written after reading untrusted content.",
                saved.id
            ),
            true,
        ),
        Ok(saved) => (format!("Saved as memory {}{whose}.", saved.id), true),
        Err(Full) => (
            format!(
                "Nothing was saved: you keep {MAX_PER_BOT} memories, the most a bot keeps. The \
                 person prunes them on your Memory tab; go on without this one."
            ),
            false,
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(text: &str, tags: &[&str]) -> SaveMemoryArgs {
        SaveMemoryArgs {
            text: text.into(),
            tags: tags.iter().map(|t| (*t).to_string()).collect(),
            every_project: false,
        }
    }

    #[test]
    fn a_memory_with_a_secret_or_hidden_text_is_never_saved() {
        let secrets = Redactor::new(["hunter2-very-secret".to_string()]);
        let saved = |a: &SaveMemoryArgs| save(a, "qa", "r", &secrets);
        let ok = saved(&args("  Seed the db first. ", &["DB"]));
        assert_eq!(
            ok.write,
            Some(Write::Memory(MemorySave {
                bot: "qa".into(),
                run_id: "r".into(),
                body: "Seed the db first.".into(),
                tags: vec!["db".into()],
                kept_for: For::ItsProject,
            }))
        );
        for (a, why) in [
            (
                args("the key is hunter2-very-secret", &[]),
                "looks like a secret",
            ),
            (args("ok", &["hunter2-very-secret"]), "looks like a secret"),
            (args("a\u{202E}b", &[]), "U+202E"),
            (args("", &[]), "empty"),
            (args("ok", &["two words"]), "isn't a tag"),
        ] {
            let refused = saved(&a);
            assert!(!refused.ok && refused.write.is_none(), "{why}");
            assert!(refused.text.contains(why), "{why}: {}", refused.text);
        }
    }
}
