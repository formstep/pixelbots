//! A bot's memory (spec §5.3, §5.4): `save_memory` keeps a short note for
//! the bot's later runs, freely, with no ask. It's written with the call's
//! result, in one transaction, so once or not at all; whether the run had
//! read untrusted text by then is read in that transaction, and marks the
//! memory `!` (spec §16.1). Memories are private to the bot and never hold
//! a secret (§16.2).

use super::{Outcome, Write};
use forge_core::memory::{self, MAX_PER_BOT};
use forge_core::redact::Redactor;
use forge_store::memories::{self, Full, NewMemory};
use forge_store::{StoreError, Tx, runs};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveMemoryArgs {
    pub text: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

/// A checked memory, still to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemorySave {
    pub bot: String,
    pub run_id: String,
    pub body: String,
    pub tags: Vec<String>,
}

/// What the model is told about `save_memory`.
pub fn spec() -> (&'static str, Value) {
    (
        "Save a short note to your memory, for your later runs: a fact about this project, a \
         way of working the person asked for, a fix that worked, a pitfall. Your memories are \
         private to you; the ones that fit a request are given to you when a run starts, and \
         the person can read, edit and delete them. Save the gist in your own words, one thing \
         per memory, never a secret or a whole file.",
        json!({
            "type": "object",
            "properties": {
                "text": { "type": "string", "description": "The note, at most 2000 characters" },
                "tags": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Up to 8 words that help find it, lowercase with dashes"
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
    let (body, tags) = match memory::checked(&args.text, &args.tags) {
        Ok(checked) => checked,
        Err(why) => return Outcome::refused(format!("Nothing was saved: {why}.")),
    };
    if secrets.redact(&body) != body || tags.iter().any(|t| secrets.redact(t) != *t) {
        return Outcome::refused(
            "Nothing was saved: the memory holds what looks like a secret, and secrets never go \
             in memory.",
        );
    }
    Outcome::writing(Write::Memory(MemorySave {
        bot: bot.to_string(),
        run_id: run_id.to_string(),
        body,
        tags,
    }))
}

/// Write a checked memory in the caller's transaction: what the model is
/// told, and whether it was saved. Marked `!` if the run has read
/// untrusted text by now, or can't be found.
pub fn put(tx: &mut Tx<'_>, m: &MemorySave) -> Result<(String, bool), StoreError> {
    let tainted = runs::get(tx.conn(), &m.run_id)?.is_none_or(|r| r.tainted);
    let saved = memories::save(
        tx,
        NewMemory {
            bot: &m.bot,
            body: &m.body,
            tags: &m.tags,
            run_id: Some(&m.run_id),
            tainted,
            you: None,
        },
    )?;
    Ok(match saved {
        Ok(saved) if saved.tainted => (
            format!(
                "Saved as memory {}, marked as written after reading untrusted content.",
                saved.id
            ),
            true,
        ),
        Ok(saved) => (format!("Saved as memory {}.", saved.id), true),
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
