//! `propose_adr` (ADR 24): a bot proposes a decision record for
//! `knowledge/adr/`, a name for its file and its whole text, as it proposes
//! a brief ([`super::super::briefs`]). Accepting it makes
//! `knowledge/adr/<number>-<name>.md`, numbered then, one after the highest
//! there, so decisions proposed one after another don't take each other's
//! number. Only a name no decision has can be proposed, and one proposal of
//! a name waits at a time.

use super::super::briefs::{self, ProposeBriefArgs};
use super::super::proposals::{Proposed, Proposer, Proposing};
use super::super::{Outcome, Write};
use forge_core::Slug;
use forge_core::approval::{DecisionAsk, decision_name, decision_number, decisions};
use forge_core::files::KNOWLEDGE;
use forge_core::redact::Redactor;
use serde_json::{Value, json};
use std::path::Path;

/// A name, a text and why: as a brief's.
pub type ProposeAdrArgs = ProposeBriefArgs;

/// What the model is told about `propose_adr`.
pub fn spec() -> (&'static str, Value) {
    (
        "Propose a decision record for the factory's `knowledge/adr/`: a name for its file and \
         its whole text in Markdown (what was decided, why, and what else was weighed), with \
         why you propose it. Forge numbers it when the person accepts it: give the name \
         without a number. The person sees it and nothing is written until they accept it; \
         go on with your work meanwhile. Only a name no decision has yet can be proposed.",
        json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "The file's name without its number or `.md`, e.g. `store-events-in-sqlite`: lowercase letters, digits and `-`" },
                "content": { "type": "string", "description": "The decision record's complete text" },
                "reason": { "type": "string", "description": "Why, in a sentence, shown with the decision" }
            },
            "required": ["name", "content", "reason"],
            "additionalProperties": false
        }),
    )
}

/// A proposed decision, its name, text and reason checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub name: Slug,
    pub content: String,
    /// Trimmed, on one line.
    pub reason: String,
}

/// What a proposal of the decision `name` would make, its number to come.
pub fn target(name: &str) -> String {
    format!("{}/NNNN-{name}.md", decisions())
}

/// Check a proposed decision, before it's decided, as a brief is checked:
/// what the model is told if it's refused.
pub fn check(args: &ProposeAdrArgs, secrets: &Redactor) -> Result<Decision, String> {
    let checked = briefs::check(args, secrets)?;
    Ok(Decision {
        name: checked.name,
        content: checked.content,
        reason: checked.reason,
    })
}

/// Why a decision's text can't be proposed (or kept by your edit, or
/// written), if it can't: as a brief's.
pub fn check_text(text: &str, secrets: &Redactor) -> Result<(), String> {
    briefs::check_text(text, secrets)
}

/// The files of the factory's decisions at `root`, by name: none if
/// `knowledge/adr/` isn't there; refused if it, or `knowledge/`, is there
/// but isn't a folder (a link to one isn't). Blocking: file system work.
pub fn files(root: &Path) -> Result<Vec<String>, String> {
    for folder in [KNOWLEDGE.to_string(), decisions()] {
        match root.join(&folder).symlink_metadata() {
            Err(_) => return Ok(Vec::new()), // made when one is accepted
            Ok(m) if !m.is_dir() => return Err(format!("`{folder}` isn't a folder")),
            Ok(_) => {}
        }
    }
    let read = std::fs::read_dir(root.join(decisions()))
        .map_err(|e| format!("`{}` can't be read: {e}", decisions()))?;
    Ok(read
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect())
}

/// The file of the decision `name` at `root`, if one has it, whatever its
/// number. Blocking: file system work.
pub fn named(root: &Path, name: &Slug) -> Result<Option<String>, String> {
    Ok(files(root)?
        .into_iter()
        .find(|file| decision_name(file) == Some(name.as_str())))
}

/// The number the next decision at `root` gets: one after the highest
/// there, 1 for the first. Blocking: file system work.
pub fn next(root: &Path) -> Result<u32, String> {
    let highest = files(root)?
        .iter()
        .filter_map(|file| decision_number(file))
        .max()
        .unwrap_or(0);
    highest
        .checked_add(1)
        .ok_or_else(|| "the decisions' numbers have run out".into())
}

/// Propose a checked decision to the factory at `root`, as `by`: refused
/// if a decision has its name, or `knowledge/adr/` isn't a plain folder in
/// the factory. Blocking: file system work.
pub fn propose(root: &Path, decision: Decision, by: Proposer) -> Outcome {
    match named(root, &decision.name) {
        Err(why) => return Outcome::refused(format!("Nothing was proposed: {why}.")),
        Ok(Some(file)) => {
            return Outcome::refused(format!(
                "Nothing was proposed: a decision `{}` is there already ({}/{file}); propose \
                 it under another name.",
                decision.name,
                decisions()
            ));
        }
        Ok(None) => {}
    }
    // Marked when it's put in Waiting, as the run is then.
    let ask = DecisionAsk::new(&by.bot, &decision.name, &decision.reason, true);
    let proposed = Proposed::new(
        Proposing::Decision(ask),
        decision.content,
        String::new(),
        by,
    );
    Outcome::writing(Write::Proposal(proposed))
}

#[cfg(test)]
mod tests;
