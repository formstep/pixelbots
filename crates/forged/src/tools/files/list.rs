//! `list_files`: a folder's entries by name, below it too if asked.

use super::{ListArgs, refused};
use crate::tools::Outcome;
use crate::workspace::Workspace;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::path::PathBuf;

/// The most entries it returns.
const MAX_ENTRIES: usize = 1000;

/// What the model is told about `list_files`.
pub fn spec() -> (&'static str, Value) {
    (
        "List a folder in the project. Folders end with `/`, symlinks with `@`.",
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Folder relative to the project folder; default `.`" },
                "recursive": { "type": "boolean", "description": "Include everything below the folder" }
            },
            "additionalProperties": false
        }),
    )
}

/// List a folder.
pub fn run(ws: &Workspace, args: &ListArgs) -> Outcome {
    let (file, real) = match ws.open_read(&args.path) {
        Ok(opened) => opened,
        Err(e) => return refused(&e),
    };
    if !file.metadata().is_ok_and(|m| m.is_dir()) {
        return Outcome::refused(format!(
            "`{}` is a file; read it with read_file.",
            args.path
        ));
    }
    let mut entries = Vec::new();
    let mut more = false;
    let mut folders = VecDeque::from([real]);
    while let Some(dir) = folders.pop_front() {
        let Ok(listing) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut names: Vec<PathBuf> = listing.filter_map(|e| e.ok().map(|e| e.path())).collect();
        names.sort();
        for path in names {
            // `.git` and the factory checkout aren't shown, as they can't be used.
            if ws.check(&path, "").is_err() {
                continue;
            }
            if entries.len() == MAX_ENTRIES {
                more = true;
                break;
            }
            let Ok(meta) = path.symlink_metadata() else {
                continue;
            };
            let shown = ws.relative(&path);
            if meta.is_symlink() {
                entries.push(format!("{shown}@"));
            } else if meta.is_dir() {
                entries.push(format!("{shown}/"));
                if args.recursive {
                    folders.push_back(path);
                }
            } else {
                entries.push(shown);
            }
        }
        if more {
            break;
        }
    }
    if entries.is_empty() {
        return Outcome::done("(empty folder)", None);
    }
    let mut text = entries.join("\n");
    if more {
        let _ = write!(
            text,
            "\n[… more entries not shown; list a smaller folder (at most {MAX_ENTRIES} entries)]"
        );
    }
    Outcome::done(text, None)
}
