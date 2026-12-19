//! `propose_brief` (spec §9.3 step 1, ADR 19): a bot proposes a new brief
//! for `knowledge/briefs/`, and it waits for you as a proposal: you see its
//! text and nothing is written until you accept it (the accept is
//! `rpc/approvals/brief.rs`). The bot gives a name, never a path, and only
//! a brief of a name no file has; the run goes on meanwhile. The tool is
//! offered only by the bot's own `propose_brief` rule, which decides it as
//! a board call's does (`runs/agent/board.rs`), and the proposal is itself
//! the ask.

use super::skills::{Proposer, plain_text};
use super::{Outcome, Write};
use crate::host::post_approval_notice;
use forge_core::Slug;
use forge_core::approval::{Ask, BriefAsk, Notice, brief_file};
use forge_core::files::KNOWLEDGE;
use forge_core::redact::Redactor;
use forge_core::text::{Lines, unseen};
use forge_store::approvals::{self, NewApproval};
use forge_store::proposals::{self, NewProposal};
use forge_store::{StoreError, Tx, runs};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;

/// The most a brief may say, in bytes.
pub const MAX_BRIEF: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProposeBriefArgs {
    /// The file's name without `.md`: lowercase letters, digits and `-`.
    pub name: String,
    /// The whole text of the brief.
    pub content: String,
    pub reason: String,
}

/// What the model is told about `propose_brief`.
pub fn spec() -> (&'static str, Value) {
    (
        "Propose a new brief, the spec of a feature, for the factory's `knowledge/briefs/`: \
         a name for its file and its whole text in Markdown, with why. The person sees it and \
         nothing is written until they accept it; go on with your work meanwhile. Only a \
         name no brief has yet can be proposed.",
        json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "The file's name without `.md`, e.g. `csv-export`: lowercase letters, digits and `-`" },
                "content": { "type": "string", "description": "The brief's complete text" },
                "reason": { "type": "string", "description": "Why, in a sentence, shown with the brief" }
            },
            "required": ["name", "content", "reason"],
            "additionalProperties": false
        }),
    )
}

/// A brief, checked and ready to put in Waiting with the call's result,
/// in one transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BriefProposal {
    pub ask: BriefAsk,
    pub content: String,
    pub run_id: String,
    pub channel: String,
    pub notice_id: String,
}

/// A proposed brief, its name, text and reason checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Brief {
    pub name: Slug,
    pub content: String,
    /// Trimmed, on one line.
    pub reason: String,
}

impl Brief {
    /// The factory file it would make.
    pub fn file(&self) -> String {
        brief_file(self.name.as_str())
    }
}

/// Check a proposed brief, before it's decided: what the model is told if
/// it's refused. Refused: a name that isn't a slug, a text that's empty,
/// too big, has characters a person wouldn't see or holds a secret, and a
/// reason that's missing, more than a line, hides anything or holds a
/// secret.
pub fn check(args: &ProposeBriefArgs, secrets: &Redactor) -> Result<Brief, String> {
    let Ok(name) = Slug::new(args.name.trim()) else {
        return Err(
            "Nothing was proposed: `name` is the file's name without `.md`, in \
                    lowercase letters, digits and `-`, like `csv-export`."
                .into(),
        );
    };
    check_text(&args.content, secrets).map_err(|why| format!("Nothing was proposed: {why}."))?;
    let reason = args.reason.trim();
    if reason.is_empty() {
        return Err("Nothing was proposed: say why, in `reason`.".into());
    }
    if unseen(reason, Lines::One).is_some() || secrets.holds_secret(reason) {
        return Err(
            "Nothing was proposed: say why in plain words, on one line, with nothing hidden \
             and no secret."
                .into(),
        );
    }
    Ok(Brief {
        name,
        content: args.content.clone(),
        reason: reason.to_string(),
    })
}

/// Propose a checked brief to the factory at `root`, as `by`: refused if a
/// file has its name, or `knowledge/briefs/` isn't a plain folder in the
/// factory. Blocking: file system work.
pub fn propose(root: &Path, brief: Brief, by: Proposer) -> Outcome {
    if let Err(why) = free(root, &brief.name) {
        return Outcome::refused(format!("Nothing was proposed: {why}."));
    }
    Outcome::writing(Write::Brief(BriefProposal {
        // Marked when it's put in Waiting, as the run is then.
        ask: BriefAsk::new(&by.bot, &brief.name, &brief.reason, true),
        content: brief.content,
        run_id: by.run_id,
        channel: by.channel,
        notice_id: by.notice_id,
    }))
}

/// Why a brief's text can't be proposed (or kept by your edit, or
/// written), if it can't.
pub fn check_text(text: &str, secrets: &Redactor) -> Result<(), String> {
    plain_text(
        text,
        MAX_BRIEF,
        "the factory's knowledge is shared through Git",
        secrets,
    )
}

/// Why the brief `name` can't be made in the factory at `root` now, if it
/// can't: something has its name, or `knowledge/` or `knowledge/briefs/`
/// is there but isn't a folder (a link to one isn't). Blocking: file
/// system work.
pub fn free(root: &Path, name: &Slug) -> Result<(), String> {
    for folder in [KNOWLEDGE.to_string(), format!("{KNOWLEDGE}/briefs")] {
        match root.join(&folder).symlink_metadata() {
            Err(_) => return Ok(()), // made when it's accepted
            Ok(m) if !m.is_dir() => return Err(format!("`{folder}` isn't a folder")),
            Ok(_) => {}
        }
    }
    let rel = brief_file(name.as_str());
    match root.join(&rel).symlink_metadata() {
        Err(_) => Ok(()),
        Ok(_) => Err(format!(
            "a brief `{name}` is there already ({rel}); propose it under another name"
        )),
    }
}

/// Whether the factory file `rel` at `root` is a plain file, really inside
/// the factory folder, with `text`: a brief already written. Blocking:
/// file system work.
pub fn written(root: &Path, rel: &str, text: &str) -> bool {
    let most = u64::try_from(text.len()).map_or(u64::MAX, |n| n.saturating_add(1));
    crate::inside::read(root, rel, most).is_ok_and(|now| now == text)
}

/// Put a checked brief in Waiting, in the caller's transaction, with a
/// notice in the run's channel: what the model is told, and whether it was
/// proposed. One brief of a name waits at a time, from any run; it's
/// marked tainted if the run has read content from outside by now (spec
/// §16.1).
pub fn put(tx: &mut Tx<'_>, p: &BriefProposal) -> Result<(String, bool), StoreError> {
    let mut p = p.clone();
    p.ask.tainted = runs::tainted(tx.conn(), &p.run_id)?;
    let file = p.ask.file();
    if proposals::waiting_for(tx.conn(), &file)? {
        return Ok((
            format!(
                "Nothing was proposed: a brief `{}` already waits for the person; propose \
                 this one under another name.",
                p.ask.name
            ),
            false,
        ));
    }
    let ask = Ask::Brief(p.ask.clone());
    let approval = approvals::ask(
        tx,
        NewApproval {
            ask: &ask,
            run_id: Some(&p.run_id),
            call_key: None,
            requested_by: &p.ask.bot,
            channel: Some(&p.channel),
        },
    )?;
    let id = approval.id;
    proposals::add(
        tx,
        NewProposal {
            approval_id: id,
            kind: "brief",
            target_path: &file,
            origin_run_id: Some(&p.run_id),
            tainted: p.ask.tainted,
            // A new file: no version it was made to.
            base_sha256: "",
            content: &p.content,
        },
    )?;
    let what = format!("{} proposes the brief {}", p.ask.bot, p.ask.name);
    let text = format!(
        "{what}; it's in Waiting (approval {id}). Nothing is written to {file} until you \
         accept it."
    );
    let about = Notice::Asks { id, what };
    post_approval_notice(
        tx,
        &p.notice_id,
        &p.channel,
        &text,
        Some(&p.run_id),
        "factory",
        &about,
    )?;
    Ok((
        format!(
            "Proposed the brief `{}` (approval {id}). Nothing is written until the person \
             accepts it; go on with your work.",
            p.ask.name
        ),
        true,
    ))
}

#[cfg(test)]
mod tests;
