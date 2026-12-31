//! `show_result`: what a card's work came to, for you to look at (spec
//! §10.5, ADR 70): a sentence, what was tried, and a picture before and
//! after.
//!
//! It needs no permission of its own. Its pictures are files the bot may
//! read without asking you, or none is taken: that's settled by
//! [`crate::runs`], before anything here opens one.

use super::files::read::image_kind;
use super::files::read_all;
use super::{Outcome, Write};
use crate::workspace::Workspace;
use forge_core::redact::Redactor;
use forge_core::text::{Lines, unseen};
use forge_store::results::{self, NewResult, Picture, Tried};
use forge_store::{StoreError, Tx};
use serde::Deserialize;
use serde_json::{Value, json};

/// The most of a picture, in bytes: its base64 fits in one answer.
const MAX_PICTURE: usize = 2 * 1024 * 1024;
/// The most of its width times its height: a whole page on a sharp screen,
/// several screens long. A flat picture of a hundred times that is a small
/// file, and takes gigabytes to draw.
const MAX_PIXELS: u64 = 40_000_000;
const MAX_WORDS: usize = 200;
const MAX_TRIED: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShowResultArgs {
    pub words: String,
    #[serde(default)]
    pub before: Option<String>,
    #[serde(default)]
    pub after: Option<String>,
    #[serde(default)]
    pub tried: Vec<TriedArgs>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TriedArgs {
    pub words: String,
    pub worked: bool,
}

impl ShowResultArgs {
    /// Whether it names a file to read.
    pub fn has_pictures(&self) -> bool {
        self.before.is_some() || self.after.is_some()
    }
}

/// What the model is told about `show_result`.
pub fn spec() -> (&'static str, Value) {
    (
        "Show the person what this card's work came to, in the app's Results. Use it once the \
         work is done and it changes something a person can see or use: say in one plain sentence \
         what's different now, show a screenshot of it, and one of how it was before your change \
         if there was something. Take both of the same place, in the same size. Name what you \
         really tried and whether it worked, also what didn't. Shown again, it replaces what you \
         showed of this card.",
        json!({
            "type": "object",
            "properties": {
                "words": { "type": "string", "description": "What's different now, for somebody who doesn't know the code, at most 200 characters" },
                "after": { "type": "string", "description": "A PNG or JPEG of how it is now, at most 2 MB: its path in the project folder" },
                "before": { "type": "string", "description": "One of how it was before, if it was there" },
                "tried": {
                    "type": "array",
                    "maxItems": MAX_TRIED,
                    "description": "What you tried in the product itself, in a few words each",
                    "items": {
                        "type": "object",
                        "properties": {
                            "words": { "type": "string", "description": "e.g. `Opens in Excel`" },
                            "worked": { "type": "boolean" }
                        },
                        "required": ["words", "worked"],
                        "additionalProperties": false
                    }
                }
            },
            "required": ["words"],
            "additionalProperties": false
        }),
    )
}

/// Check what's shown and read its pictures: the write still to make, or
/// why not.
pub fn check(
    ws: Option<&Workspace>,
    run_id: String,
    args: &ShowResultArgs,
    secrets: &Redactor,
) -> Outcome {
    match checked(ws, run_id, args, secrets) {
        Ok(new) => Outcome::writing(Write::Result(Box::new(new))),
        Err(why) => Outcome::refused(format!("Nothing was shown: {why}")),
    }
}

fn checked(
    ws: Option<&Workspace>,
    run_id: String,
    args: &ShowResultArgs,
    secrets: &Redactor,
) -> Result<NewResult, String> {
    if args.after.is_none() && args.tried.is_empty() {
        return Err("give a picture of how it is now, or say what you tried.".into());
    }
    if args.before.is_some() && args.after.is_none() {
        return Err("a picture of before needs one of now.".into());
    }
    if args.tried.len() > MAX_TRIED {
        return Err(format!("name at most {MAX_TRIED} things you tried."));
    }
    let words = line("words", &args.words, secrets)?;
    let tried = args.tried.iter().map(|tried| {
        let words = line("tried", &tried.words, secrets)?;
        Ok(Tried {
            words,
            worked: tried.worked,
        })
    });
    let tried = tried.collect::<Result<_, String>>()?;
    let read = |path: &Option<String>| match (path, ws) {
        (None, _) => Ok(None),
        (Some(_), None) => Err("this run has no project folder to read a picture from.".into()),
        (Some(path), Some(ws)) => picture(ws, path, secrets).map(Some),
    };
    Ok(NewResult {
        run_id,
        words,
        tried,
        before: read(&args.before)?,
        after: read(&args.after)?,
    })
}

/// One line of words that you see all of, without a secret.
fn line(what: &str, text: &str, secrets: &Redactor) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > MAX_WORDS {
        return Err(format!("`{what}` has 1 to {MAX_WORDS} characters."));
    }
    if unseen(text, Lines::One).is_some() {
        return Err(format!(
            "`{what}` is one line, with no character that can't be seen."
        ));
    }
    if secrets.holds_secret(text) {
        return Err(format!("`{what}` holds a secret."));
    }
    Ok(text.to_string())
}

/// A picture as it is on disk now, checked as `read_file` checks a path.
fn picture(ws: &Workspace, path: &str, secrets: &Redactor) -> Result<Picture, String> {
    let (file, real) = ws.open_read(path).map_err(|e| format!("{e}."))?;
    let shown = ws.relative(&real);
    let bytes = read_all(&file, &shown)?;
    let Some(mime_type) = image_kind(&bytes) else {
        return Err(format!("`{shown}` is no PNG or JPEG."));
    };
    if bytes.len() > MAX_PICTURE {
        return Err(format!(
            "`{shown}` is {} bytes; a picture has at most {MAX_PICTURE}. Make it smaller.",
            bytes.len()
        ));
    }
    match size::of(&bytes) {
        None => return Err(format!("`{shown}` doesn't say how big it is.")),
        Some((width, height)) if u64::from(width) * u64::from(height) > MAX_PIXELS => {
            return Err(format!(
                "`{shown}` is {width} by {height}; a picture has at most {MAX_PIXELS} pixels. \
                 Make it smaller."
            ));
        }
        Some(_) => {}
    }
    // Text can stand in a picture's file, behind its first bytes.
    if secrets.holds_secret(&String::from_utf8_lossy(&bytes)) {
        return Err(format!("`{shown}` holds a secret."));
    }
    Ok(Picture {
        mime_type: mime_type.into(),
        bytes,
    })
}

/// Keep it in the caller's transaction: what the model is told, and whether
/// it was kept.
pub fn put(tx: &mut Tx<'_>, new: &NewResult) -> Result<(String, bool), StoreError> {
    Ok(match results::show(tx, new)? {
        Some(card) => (
            format!("The person can see it in Results, under card #{card}."),
            true,
        ),
        None => (
            "Nothing was shown: this run works on no card.".into(),
            false,
        ),
    })
}

mod size;
#[cfg(test)]
mod tests;
