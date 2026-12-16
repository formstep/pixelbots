//! Notes between bots (spec §5.5): `leave_note` leaves another bot a note,
//! delivered into its next run, with no ask. It's written with the call's
//! result, in one transaction; whether the run had read untrusted content
//! by then is read in that transaction and marks the note. A note never
//! holds a secret (§16.2), and the bot it's for reads it as a bot's words.

use super::{Outcome, Write};
use forge_core::memory;
use forge_core::redact::Redactor;
use forge_store::notes::{self, Full, MAX_WAITING, NewNote};
use forge_store::{StoreError, Tx, runs};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeaveNoteArgs {
    pub bot: String,
    pub text: String,
}

/// A checked note, still to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteSend {
    pub from_bot: String,
    pub to_bot: String,
    pub run_id: String,
    pub body: String,
}

/// What the model is told about `leave_note`.
pub fn spec() -> (&'static str, Value) {
    (
        "Leave another bot a note for its next run: something it should know or change in its \
         own work, such as a term its tests use that the glossary has replaced. It's delivered \
         when that bot next starts, without starting it, and the person can follow it in the \
         log. It doesn't ask the bot for work: for that, mention it in your reply.",
        json!({
            "type": "object",
            "properties": {
                "bot": { "type": "string", "description": "The bot's id, e.g. `qa`" },
                "text": { "type": "string", "description": "The note, at most 2000 characters" }
            },
            "required": ["bot", "text"],
            "additionalProperties": false
        }),
    )
}

/// The run that leaves a note.
#[derive(Debug, Clone)]
pub struct Sender<'a> {
    pub bot: &'a str,
    pub run_id: &'a str,
    /// The factory's bots, by id.
    pub bots: Vec<&'a str>,
}

/// Check a note: refused for yourself, a bot that isn't in the factory,
/// text a memory couldn't hold, or a secret.
pub fn leave(args: &LeaveNoteArgs, by: &Sender<'_>, secrets: &Redactor) -> Outcome {
    let to = args.bot.trim().trim_start_matches('@');
    if to == by.bot {
        return Outcome::refused(
            "Nothing was sent: a note is for another bot; keep a note for yourself with \
             `save_memory`.",
        );
    }
    if !by.bots.contains(&to) {
        return Outcome::refused(format!(
            "Nothing was sent: `{to}` isn't a bot here. The bots are: {}.",
            by.bots.join(", ")
        ));
    }
    let body = match memory::checked(&args.text, &[]) {
        Ok((body, _)) => body,
        Err(why) => {
            return Outcome::refused(format!(
                "Nothing was sent: {}.",
                why.replace("memory", "note")
            ));
        }
    };
    if secrets.redact(&body) != body {
        return Outcome::refused(
            "Nothing was sent: the note holds what looks like a secret, and secrets never go to \
             another bot.",
        );
    }
    Outcome::writing(Write::Note(NoteSend {
        from_bot: by.bot.to_string(),
        to_bot: to.to_string(),
        run_id: by.run_id.to_string(),
        body,
    }))
}

/// Send a checked note in the caller's transaction: what the model is
/// told, and whether it was sent. Marked if the run has read untrusted
/// content by now, or can't be found.
pub fn put(tx: &mut Tx<'_>, n: &NoteSend) -> Result<(String, bool), StoreError> {
    let tainted = runs::get(tx.conn(), &n.run_id)?.is_none_or(|r| r.tainted);
    let sent = notes::send(
        tx,
        NewNote {
            from_bot: &n.from_bot,
            to_bot: &n.to_bot,
            body: &n.body,
            run_id: &n.run_id,
            tainted,
        },
    )?;
    Ok(match sent {
        Ok(note) => (
            format!(
                "Left note {} for {}: it's delivered into {}'s next run.",
                note.id, n.to_bot, n.to_bot
            ),
            true,
        ),
        Err(Full) => (
            format!(
                "Nothing was sent: {} has {MAX_WAITING} notes waiting already, the most it \
                 gets; go on without this one.",
                n.to_bot
            ),
            false,
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_is_for_another_bot_here_and_holds_no_secret() {
        let secrets = Redactor::new(["tok-4f9a2c7e1b".to_string()]);
        let by = Sender {
            bot: "domain-expert",
            run_id: "r",
            bots: vec!["domain-expert", "qa"],
        };
        let left = |bot: &str, text: &str| {
            let args = LeaveNoteArgs {
                bot: bot.into(),
                text: text.into(),
            };
            leave(&args, &by, &secrets)
        };
        assert_eq!(
            left("@qa", " Say account, not customer. ").write,
            Some(Write::Note(NoteSend {
                from_bot: "domain-expert".into(),
                to_bot: "qa".into(),
                run_id: "r".into(),
                body: "Say account, not customer.".into(),
            }))
        );
        for (bot, text, why) in [
            ("domain-expert", "Me.", "a note is for another bot"),
            (
                "nobody",
                "Hi.",
                "`nobody` isn't a bot here. The bots are: domain-expert, qa.",
            ),
            ("qa", " ", "the note is empty"),
            ("qa", "a\u{202E}b", "U+202E"),
            ("qa", "The token is tok-4f9a2c7e1b.", "looks like a secret"),
        ] {
            let refused = left(bot, text);
            assert!(!refused.ok && refused.write.is_none(), "{why}");
            assert!(refused.text.contains(why), "{why}: {}", refused.text);
        }
    }
}
