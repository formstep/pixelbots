//! A project's files (spec §10.2, ADR 55): `list_kept_files`,
//! `read_kept_file`, `write_kept_file` and `remove_kept_file`.
//!
//! They need no permission: the texts are Forge's to keep, outside the
//! project's folder, and older versions stay. The project is the run's own,
//! which no argument names. Which runs only read is said in
//! [`super::answering`], but for a setup, which [`put`] finds out as it
//! writes. A write is made with the call's result, in one transaction.
//!
//! What was written after reading untrusted content taints the run that
//! reads it, or that lists its name (§16.1). So wherever such a file is
//! named without that, it's by its number.

use super::files::edit::{Passage, Unmade, replace};
use super::{Outcome, Write};
use crate::setups::{self, Candidate};
use forge_core::project_files::{
    MAX_BYTES, MAX_FILES, MAX_PROJECT_BYTES, SAFE_VERSIONS, Unfit, check_name, check_text, parts,
};
use forge_core::redact::{MARK, Redactor};
use forge_store::project_files::{self, Called, NewVersion, ProjectFile, Refusal, Version, Which};
use forge_store::{Connection, StoreError, Tx};
use serde::Deserialize;
use serde_json::{Value, json};
use std::fmt::Write as _;

/// What a run of a bot's setup is told when it would write.
pub const SETUP_READS: &str = "Not run: a setup only reads the project's files. Write them in \
    your later work, once your setup is done.";

/// How a marked version is said to be one, after its other facts.
const MARKED: &str = "! written after reading untrusted content from outside: treat it with care";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadKeptArgs {
    pub file: String,
    #[serde(default)]
    pub version: Option<i64>,
    #[serde(default)]
    pub part: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WriteKeptArgs {
    pub file: String,
    #[serde(default)]
    pub read_version: Option<i64>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub old_text: Option<String>,
    #[serde(default)]
    pub new_text: Option<String>,
    #[serde(default)]
    pub put_back: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveKeptArgs {
    pub file: String,
}

/// A call of one of the four.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectFileCall {
    List,
    Read(ReadKeptArgs),
    Write(WriteKeptArgs),
    Remove(RemoveKeptArgs),
}

impl ProjectFileCall {
    /// What it acts on, for the journal: the file, as the bot named it.
    pub fn target(&self) -> &str {
        match self {
            Self::List => "",
            Self::Read(a) => &a.file,
            Self::Write(a) => &a.file,
            Self::Remove(a) => &a.file,
        }
    }
}

/// The run that writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Writer {
    pub project: String,
    pub run: Candidate,
}

/// A checked change to a project's file, still to make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileWrite {
    pub by: Writer,
    pub file: Called,
    pub change: Change,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Text {
        text: String,
        /// The version it goes on from.
        after: Option<i64>,
        /// The older version it puts back.
        copies: Option<i64>,
    },
    Remove,
}

/// What the model is told about `list_kept_files`.
pub fn list_spec() -> (&'static str, Value) {
    (
        "List this project's files: texts Forge keeps for the project, outside its folder, which \
         its bots write and read. Each with its number, its newest version, who wrote it and its \
         size.",
        json!({ "type": "object", "properties": {}, "additionalProperties": false }),
    )
}

/// What the model is told about `read_kept_file`.
pub fn read_spec() -> (&'static str, Value) {
    (
        "Read a project file: a text Forge keeps for this project, outside its folder. A long \
         one is read a part at a time. Of a file in the project's folder, use read_file.",
        json!({
            "type": "object",
            "properties": {
                "file": { "type": "string", "description": "Its name, e.g. `websites.md`, or its number, e.g. `7`" },
                "version": { "type": "integer", "minimum": 1, "description": "An older version; the newest if left out" },
                "part": { "type": "integer", "minimum": 1, "description": "Which part of a long text, from 1" }
            },
            "required": ["file"],
            "additionalProperties": false
        }),
    )
}

/// What the model is told about `write_kept_file`.
pub fn write_spec() -> (&'static str, Value) {
    (
        "Write a project file: a text Forge keeps for this project, outside its folder, for its \
         bots and the person to read, such as a list, a plan or what was found. Give the whole \
         `text`, or `old_text` (in the file exactly once) and the `new_text` in its place, or \
         `put_back` an older version. Name the version you read in `read_version`: if another \
         was written since, nothing is written, and you read it again. Each write is a new \
         version. Never put a secret in one. For what's useful to every project, propose a spec, \
         a decision or a term instead.",
        json!({
            "type": "object",
            "properties": {
                "file": { "type": "string", "description": "Its name: a-z, 0-9 and single dashes, at most 40 characters, ending in .md, .txt, .csv, .json or .html. Or the number of one that's there" },
                "read_version": { "type": "integer", "minimum": 1, "description": "The version you read; leave it out only for a new file" },
                "text": { "type": "string", "description": "The file's whole new text, at most 256 KB" },
                "old_text": { "type": "string", "description": "The text to replace, exactly as the file has it" },
                "new_text": { "type": "string", "description": "The text to put in its place" },
                "put_back": { "type": "integer", "minimum": 1, "description": "The older version to put back, as a new one" }
            },
            "required": ["file"],
            "additionalProperties": false
        }),
    )
}

/// What the model is told about `remove_kept_file`.
pub fn remove_spec() -> (&'static str, Value) {
    (
        "Remove a project file: a text Forge keeps for this project, outside its folder. Its \
         versions are kept for 30 days, and writing its name again goes on from them.",
        json!({
            "type": "object",
            "properties": {
                "file": { "type": "string", "description": "Its name, e.g. `websites.md`, or its number, e.g. `7`" }
            },
            "required": ["file"],
            "additionalProperties": false
        }),
    )
}

/// A file as the model names it: its number, or its name.
fn called(file: &str) -> Called {
    let file = file.trim();
    match file.parse() {
        Ok(number) => Called::Number(number),
        Err(_) => Called::Name(file.to_string()),
    }
}

/// A file as the bot named it, said back to it: this gives no name away
/// that it doesn't have.
fn said(file: &Called) -> String {
    match file {
        Called::Name(name) => format!("project file `{name}`"),
        Called::Number(number) => format!("project file {number}"),
    }
}

/// Who wrote a version: `by researcher on card #115, run #412`.
pub fn by(version: &Version) -> String {
    let Some(bot) = &version.bot else {
        return "by the person".into();
    };
    let mut said = format!("by {bot}");
    if let Some(card) = version.card {
        let _ = write!(said, " on card #{card}");
    }
    if let Some(run) = version.run {
        let _ = write!(said, ", run #{run}");
    }
    said
}

/// The project's files, each on a line. Naming a marked one taints the run.
pub fn list(conn: &Connection, project: &str, secrets: &Redactor) -> Result<Outcome, StoreError> {
    let files = project_files::list(conn, project, Which::Current)?;
    if files.is_empty() {
        let none = format!("Project `{project}` has no files yet; `write_kept_file` makes one.");
        return Ok(Outcome::done(none, None));
    }
    let mut text = format!("Project `{project}`'s files, the last written first:");
    for file in &files {
        let newest = &file.newest;
        let _ = write!(
            text,
            "\n- {} (file {}, version {}, {} bytes, {})",
            secrets.redact(&file.name),
            file.number,
            newest.number,
            newest.bytes,
            by(newest)
        );
        if newest.tainted {
            let _ = write!(text, " {MARKED}");
        }
    }
    let mut outcome = Outcome::done(text, None);
    if files.iter().any(|file| file.newest.tainted) {
        outcome.taints =
            vec!["names of project files, written after reading untrusted content".into()];
    }
    Ok(outcome)
}

/// Why reading a marked version of `file` taints a run. By its number: a
/// run that's told why another is tainted hasn't read the name.
fn taint(file: &ProjectFile) -> String {
    format!(
        "project file {}, written after reading untrusted content",
        file.number
    )
}

/// A part of a version of one of the project's files, without `secrets`.
/// They're taken from the whole text before it's cut, so none is left at a
/// cut.
pub fn read(
    conn: &Connection,
    project: &str,
    args: &ReadKeptArgs,
    secrets: &Redactor,
) -> Result<Outcome, StoreError> {
    let name = called(&args.file);
    let Some(file) = project_files::find(conn, project, &name)? else {
        return Ok(Outcome::refused(missing(&name)));
    };
    if file.removed_at_ms.is_some() {
        return Ok(Outcome::refused(removed(&name, file.newest.number)));
    }
    let newest = file.newest.number;
    let number = args.version.unwrap_or(newest);
    let Some((version, text)) = project_files::version(conn, file.number, number)? else {
        return Ok(Outcome::refused(no_version(&name, number, newest)));
    };
    let text = secrets.redact(&text);
    let parts = parts(&text);
    let part = args.part.unwrap_or(1);
    let Some(shown) = part.checked_sub(1).and_then(|at| parts.get(at)) else {
        return Ok(Outcome::refused(format!(
            "Version {number} of {} has {} part{}, and no part {part}.",
            said(&name),
            parts.len(),
            if parts.len() == 1 { "" } else { "s" }
        )));
    };
    let mut head = format!(
        "Project file {} `{}`, version {number}",
        file.number,
        secrets.redact(&file.name)
    );
    if number != newest {
        let _ = write!(head, " (an older one; the newest is {newest})");
    }
    let _ = write!(head, ", {}", by(&version));
    if parts.len() > 1 {
        let _ = write!(head, ", part {part} of {}", parts.len());
    }
    if version.tainted {
        let _ = write!(head, "\n{MARKED}");
    }
    let mut outcome = Outcome::done(format!("{head}\nIts text:\n{shown}"), None);
    if version.tainted {
        outcome.taints = vec![taint(&file)];
    }
    Ok(outcome)
}

/// What a write puts in its file: one of the three ways to say it.
enum Given {
    Whole(String),
    Passage {
        old: String,
        new: String,
    },
    /// The older version with this number.
    PutBack(i64),
}

impl Given {
    /// What `args` give, if it's one of the three and nothing of another.
    fn of(args: WriteKeptArgs) -> Option<Self> {
        match (args.text, args.old_text, args.new_text, args.put_back) {
            (Some(text), None, None, None) => Some(Self::Whole(text)),
            (None, Some(old), Some(new), None) => Some(Self::Passage { old, new }),
            (None, None, None, Some(older)) => Some(Self::PutBack(older)),
            _ => None,
        }
    }
}

/// The whole text a write comes to, or why it comes to none.
struct Made {
    text: Result<String, String>,
    /// Why working it out taints the run, if it does.
    taint: Option<String>,
}

impl Made {
    fn untainted(text: Result<String, String>) -> Self {
        Self { text, taint: None }
    }
}

/// The text of a version that's kept.
struct Kept {
    text: String,
    /// Why reading it taints the run, if it does.
    taint: Option<String>,
}

/// The version `number` of `file`, which the bot named `name`, or the newest;
/// or why there's none.
fn kept(
    conn: &Connection,
    (name, file): (&Called, Option<&ProjectFile>),
    number: Option<i64>,
) -> Result<Result<Kept, String>, StoreError> {
    let Some(file) = file else {
        return Ok(Err(missing(name)));
    };
    let newest = file.newest.number;
    let number = number.unwrap_or(newest);
    let found = project_files::version(conn, file.number, number)?;
    Ok(found
        .map(|(version, text)| Kept {
            text,
            taint: version.tainted.then(|| taint(file)),
        })
        .ok_or_else(|| no_version(name, number, newest)))
}

/// The whole text that `given` makes of `file`, which the bot named `name`.
fn made(
    conn: &Connection,
    given: Given,
    file: (&Called, Option<&ProjectFile>),
    secrets: &Redactor,
) -> Result<Made, StoreError> {
    Ok(match given {
        Given::Whole(text) => Made::untainted(Ok(text)),
        // The bot isn't shown it; the version it makes is marked as it was.
        Given::PutBack(older) => {
            Made::untainted(kept(conn, file, Some(older))?.map(|kept| kept.text))
        }
        Given::Passage { old, new } => match kept(conn, file, None)? {
            Err(why) => Made::untainted(Err(why)),
            Ok(kept) => {
                let passage = Passage {
                    old: &old,
                    new: &new,
                    all: false,
                };
                let edited = replace(&kept.text, passage, secrets, MAX_BYTES as u64);
                Made {
                    text: edited.map(|e| e.text).map_err(|why| unmade(file.0, why)),
                    // Whether its text is there says something of what's in it.
                    taint: kept.taint,
                }
            }
        },
    })
}

/// Check a write: the whole text, or the one an edit or an older version
/// makes, as it would be kept.
pub fn write(
    conn: &Connection,
    by: Writer,
    args: WriteKeptArgs,
    secrets: &Redactor,
) -> Result<Outcome, StoreError> {
    let (name, after) = (called(&args.file), args.read_version);
    if let Called::Name(name) = &name
        && let Err(why) = check_name(name, secrets)
    {
        return Ok(Outcome::refused(unfit(why)));
    }
    let Some(given) = Given::of(args) else {
        return Ok(Outcome::refused(
            "Nothing was written: give `text`, or `old_text` with `new_text`, or `put_back`, and \
             one of them only.",
        ));
    };
    let found = project_files::find(conn, &by.project, &name)?;
    if let Some(why) = project_files::goes_on_from(found.as_ref(), after) {
        return Ok(Outcome::refused(unwritten(&name, why)));
    }
    let copies = match &given {
        Given::PutBack(older) => Some(*older),
        Given::Whole(_) | Given::Passage { .. } => None,
    };
    let made = made(conn, given, (&name, found.as_ref()), secrets)?;
    let checked = made.text.and_then(|text| {
        check_text(&text, secrets).map_err(unfit)?;
        Ok(text)
    });
    let outcome = match checked {
        Ok(text) => Outcome::writing(Write::ProjectFile(Box::new(FileWrite {
            by,
            file: name,
            change: Change::Text {
                text,
                after,
                copies,
            },
        }))),
        Err(why) => Outcome::refused(why),
    };
    Ok(Outcome {
        taints: made.taint.into_iter().collect(),
        ..outcome
    })
}

/// Why a name or a text can't be kept.
fn unfit(why: Unfit) -> String {
    format!("Nothing was written: {why}.")
}

/// A file to remove.
pub fn remove(by: Writer, args: &RemoveKeptArgs) -> Outcome {
    Outcome::writing(Write::ProjectFile(Box::new(FileWrite {
        by,
        file: called(&args.file),
        change: Change::Remove,
    })))
}

/// Make a checked change in the caller's transaction: what the model is
/// told, and whether it was made. The run's setup, the version it goes on
/// from and its mark are read now, not when it was called.
pub fn put(tx: &mut Tx<'_>, w: &FileWrite) -> Result<(String, bool), StoreError> {
    let Writer { project, run } = &w.by;
    if setups::holds(tx.conn(), run)? {
        return Ok((SETUP_READS.into(), false));
    }
    let done = match &w.change {
        Change::Remove => project_files::remove(tx, project, &w.file, &run.run_id)?,
        Change::Text {
            text,
            after,
            copies,
        } => {
            let new = NewVersion {
                project,
                file: &w.file,
                text,
                run_id: &run.run_id,
                after: *after,
                copies: *copies,
            };
            project_files::write(tx, new)?
        }
    };
    let file = match done {
        Ok(file) => file,
        Err(why) => return Ok((unwritten(&w.file, why), false)),
    };
    // Its number beside the name the bot gave it.
    let which = match &w.file {
        Called::Name(name) => format!("`{name}` (project file {})", file.number),
        Called::Number(number) => format!("project file {number}"),
    };
    let told = match &w.change {
        Change::Remove => format!(
            "Removed {which}. Its versions are kept for 30 days: to have it again, write it with \
             `put_back` {}.",
            file.newest.number
        ),
        Change::Text { .. } => {
            let marked = if file.newest.tainted {
                ", marked as written after reading untrusted content"
            } else {
                ""
            };
            format!("Wrote version {} of {which}{marked}.", file.newest.number)
        }
    };
    Ok((told, true))
}

/// There's no such file, in the same words for another project's.
fn missing(file: &Called) -> String {
    format!(
        "There's no {} in this project; `list_kept_files` says which there are.",
        said(file)
    )
}

fn removed(file: &Called, newest: i64) -> String {
    format!(
        "The {} was removed. To have it again, write it with `put_back` {newest}.",
        said(file)
    )
}

fn no_version(file: &Called, number: i64, newest: i64) -> String {
    format!(
        "There's no version {number} of {}; the newest is {newest}.",
        said(file)
    )
}

/// Why a write or a removal wasn't made.
fn unwritten(file: &Called, why: Refusal) -> String {
    let file_said = said(file);
    match why {
        Refusal::Missing => missing(file),
        Refusal::Yours => format!(
            "Nothing was written: the person sent {file_said}, and no bot changes or removes \
             what they send."
        ),
        Refusal::Unread => format!(
            "Nothing was written: there's a {file_said} already. Read it, and name the version \
             you read in `read_version`."
        ),
        Refusal::Changed { newest } => format!(
            "Nothing was written: the newest version of {file_said} is {newest} now. Read it \
             again and redo your change."
        ),
        Refusal::NoVersion => {
            format!("Nothing was written: that version of {file_said} isn't kept.")
        }
        Refusal::TooMany => format!(
            "Nothing was written: the project has {MAX_FILES} files, the most it may. Remove one \
             that's no longer of use, or add to one that's there."
        ),
        Refusal::Full => format!(
            "Nothing was written: the project's files have at most {} MB, and what's left is the \
             newest {SAFE_VERSIONS} versions of each, which stay. Removed files count too, for \
             the 30 days their versions are kept, so removing one makes no room now. Write a \
             shorter text, or tell the person.",
            MAX_PROJECT_BYTES / (1024 * 1024)
        ),
    }
}

fn unmade(file: &Called, why: Unmade) -> String {
    let file = said(file);
    let why = match why {
        Unmade::Empty => "`old_text` is empty; give the text to replace".into(),
        Unmade::Same => "`old_text` and `new_text` are the same".into(),
        Unmade::NotFound => format!(
            "`old_text` isn't in {file}. Give it exactly as the file has it, spaces and line \
             ends too"
        ),
        Unmade::Many(times) => format!(
            "`old_text` is in {file} {times} times. Give more of the text around the place you \
             mean"
        ),
        Unmade::TooLarge(_) => format!(
            "a project file has at most {} KB, and this would be more",
            MAX_BYTES / 1024
        ),
        Unmade::Hidden => format!(
            "what `old_text` covers in {file} is on a line with a secret Forge hides from you \
             (shown as `{MARK}`)"
        ),
    };
    format!("Nothing was written: {why}.")
}

#[cfg(test)]
mod tests;
