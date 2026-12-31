//! `judge_memories`: a bot says at the end of its work which of its memories
//! held and which were wrong, and their scores move (ADR 67, points 14 to
//! 16). A run that's given memories it can judge is told to call it
//! (`crate::runs::opening`). What may be judged, and what comes of it,
//! is the store's to say.

use super::{Keeper, why_not};
use crate::tools::{Outcome, Write};
use forge_store::memories::Refused;
use forge_store::memories::score::{self, Came, Verdict};
use forge_store::{StoreError, Tx};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JudgeMemoriesArgs {
    #[serde(default)]
    pub held: Vec<i64>,
    #[serde(default)]
    pub wrong: Vec<i64>,
}

impl JudgeMemoriesArgs {
    /// What it says, in a line: `held 3, 5; wrong 7`.
    pub fn target(&self) -> String {
        let said = [("held", &self.held), ("wrong", &self.wrong)];
        let said = said.into_iter().filter(|(_, numbers)| !numbers.is_empty());
        let said: Vec<String> = said
            .map(|(verdict, numbers)| {
                let numbers: Vec<String> = numbers.iter().map(i64::to_string).collect();
                format!("{verdict} {}", numbers.join(", "))
            })
            .collect();
        if said.is_empty() {
            "none held or wrong".into()
        } else {
            said.join("; ")
        }
    }
}

/// What a run says of its bot's memories, still to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryVerdicts {
    pub by: Keeper,
    pub args: JudgeMemoriesArgs,
}

/// What the model is told about `judge_memories`.
pub fn spec() -> (&'static str, Value) {
    (
        "Say which of your memories held in this run's work and which were wrong, by their \
         numbers, before your last message. One held if you relied on it and it was so; that it \
         was given to you is no reason. Leave out what the work didn't show. Those that hold are \
         given to your later runs first, and those that are wrong go in time. If you know what's \
         right in place of a wrong one, save that with `save_memory` and `replaces` instead.",
        json!({
            "type": "object",
            "properties": {
                "held": {
                    "type": "array",
                    "items": { "type": "integer" },
                    "description": "The numbers of those that held; empty if none did"
                },
                "wrong": {
                    "type": "array",
                    "items": { "type": "integer" },
                    "description": "The numbers of those that were wrong; empty if none was"
                }
            },
            "additionalProperties": false
        }),
    )
}

/// Check what a run says of its bot's memories: none both held and was wrong.
pub fn judge(args: JudgeMemoriesArgs, by: Keeper) -> Outcome {
    if let Some(both) = args.held.iter().find(|id| args.wrong.contains(id)) {
        return Outcome::refused(format!(
            "Nothing was changed: memory {both} is in both `held` and `wrong`. Name it in one."
        ));
    }
    Outcome::writing(Write::JudgeMemories(MemoryVerdicts { by, args }))
}

/// Write what a run said in the caller's transaction: what the model is
/// told, a line for each memory, and whether each could be judged.
pub fn put(tx: &mut Tx<'_>, m: &MemoryVerdicts) -> Result<(String, bool), StoreError> {
    let Keeper { bot, run_id } = &m.by;
    let held = m.args.held.iter().map(|id| (*id, Verdict::Held));
    let wrong = m.args.wrong.iter().map(|id| (*id, Verdict::Wrong));
    let (mut said, mut all) = (Vec::new(), true);
    for (id, verdict) in held.chain(wrong) {
        said.push(match score::judge(tx, bot, id, run_id, verdict)? {
            Ok(came) => came_of(id, verdict, came),
            Err(refused) => {
                all = false;
                format!("Memory {id} wasn't judged: {}", unjudged(refused))
            }
        });
    }
    if said.is_empty() {
        said.push("Kept as they are.".into());
    }
    Ok((said.join("\n"), all))
}

/// Why a memory isn't judged. A marked run isn't told to save anything
/// beside it: what held would only be there twice, once marked.
fn unjudged(refused: Refused) -> String {
    match refused {
        Refused::Unmarked => {
            "this run read untrusted content, so it can't judge that memory. Nothing to do.".into()
        }
        other => why_not(other),
    }
}

/// What the model is told came of its `verdict` on memory `id`.
pub(super) fn came_of(id: i64, verdict: Verdict, came: Came) -> String {
    match (came, verdict) {
        (Came::Scored, Verdict::Held) => format!("Memory {id} held."),
        (Came::Scored, Verdict::Wrong) => format!("Memory {id} was wrong."),
        (Came::Already, Verdict::Held) => {
            format!("Memory {id} held, which counts once for each card, and has.")
        }
        (Came::Already, Verdict::Wrong) => {
            format!("Memory {id} was wrong, which this run said already.")
        }
        (Came::Stays, _) => format!(
            "Memory {id} was wrong. It's for every project, so it stays: say in your reply that \
             it's wrong, so that the person can tell you to forget it."
        ),
        (Came::Dropped, _) => format!(
            "Memory {id} was wrong once too often, and is dropped. It can be read by its number \
             for 30 days."
        ),
        (Came::General(stays), _) => format!(
            "Memory {id} held, and so did the one of another project that says the same: they're \
             one now, memory {stays}, for every project."
        ),
    }
}
