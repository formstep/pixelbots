//! The file tools (spec §7.1): `write_file` and `delete_file` here, the
//! others in modules of their own.
//!
//! Interactive runs work in your checkout without a lock, so a write is
//! refused if the file changed since the bot last saw it: the bot reads it
//! again and redoes its change. What it saw is the SHA-256 of the whole file
//! as it read or wrote it, even when only a part was shown.

mod call;
pub(crate) mod edit;
pub(crate) mod list;
pub(crate) mod read;
pub(crate) mod search;

pub use call::{
    EditArgs, FileCall, ListArgs, ReadArgs, SearchArgs, WriteArgs, check_file_call, run_file_tool,
};

use super::Outcome;
use crate::workspace::{PathError, Workspace};
use forge_core::approval::AskedWrite;
use forge_core::diff::{Change, LineCount};
use forge_core::digest::sha256_hex;
use forge_core::redact::Redactor;
use forge_core::run::FileOp;
use forge_core::text::before_and_after;
use forge_store::file_changes::NewFileChange;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Files larger than this aren't read at all.
const MAX_READ: u64 = 8 * 1024 * 1024;

/// A file a call read, wrote or deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    /// The real path.
    pub path: String,
    pub op: FileOp,
    /// SHA-256 of the bytes before a write or delete.
    pub before: Option<String>,
    /// SHA-256 of the bytes read or written; `None` after a delete.
    pub after: Option<String>,
    /// The path as it's shown, from the project folder.
    pub shown: String,
    /// The lines a write or a delete puts in and takes out, if it's text.
    pub lines: Option<LineCount>,
}

impl FileChange {
    /// The change as it's recorded for the run `run_id`, whose events are
    /// about `run_subject`.
    pub fn of_run<'a>(
        &'a self,
        run_id: &'a str,
        run_subject: &'a str,
        project: &'a str,
    ) -> NewFileChange<'a> {
        NewFileChange {
            run_id,
            run_subject,
            project,
            path: &self.path,
            op: self.op,
            before_hash: self.before.as_deref(),
            after_hash: self.after.as_deref(),
            shown: &self.shown,
            lines: self.lines,
        }
    }
}

/// What a run last saw of each file, by real path: the hash of the bytes it
/// read or wrote, or `None` for a file it deleted.
#[derive(Debug, Clone, Default)]
pub struct FileMemory(HashMap<String, Option<String>>);

impl FileMemory {
    /// From the run's recorded file changes (after a resume).
    pub fn from_seen(seen: HashMap<String, Option<String>>) -> Self {
        Self(seen)
    }

    pub fn remember(&mut self, change: &FileChange) {
        self.0.insert(change.path.clone(), change.after.clone());
    }

    fn get(&self, real: &Path) -> Option<&Option<String>> {
        self.0.get(&key(real))
    }
}

fn key(real: &Path) -> String {
    real.to_string_lossy().into_owned()
}

/// A file's bytes, if it's a file Forge reads whole.
pub(super) fn read_all(file: &File, shown: &str) -> Result<Vec<u8>, String> {
    let meta = file
        .metadata()
        .map_err(|e| format!("`{shown}` can't be read: {e}"))?;
    if meta.is_dir() {
        return Err(format!("`{shown}` is a folder; list it with list_files."));
    }
    if meta.len() > MAX_READ {
        return Err(format!(
            "`{shown}` is {} bytes; files over {MAX_READ} bytes aren't read.",
            meta.len()
        ));
    }
    let mut bytes = Vec::new();
    file.take(MAX_READ + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("`{shown}` can't be read: {e}"))?;
    Ok(bytes)
}

/// What the model is told about `write_file`.
pub fn write_spec() -> (&'static str, Value) {
    (
        "Create a file or replace its whole content. An existing file must be read \
         first; if it changed since you read it, the write is refused: read it again \
         and redo your change.",
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Path relative to the project folder" },
                "content": { "type": "string", "description": "The file's complete new content" }
            },
            "required": ["path", "content"],
            "additionalProperties": false
        }),
    )
}

pub fn write(ws: &Workspace, memory: &FileMemory, args: &WriteArgs) -> Outcome {
    match put(ws, memory, &args.path, args.content.as_bytes()) {
        Ok(put) => {
            let lines = args.content.lines().count();
            let verb = if put.created { "Created" } else { "Wrote" };
            Outcome::done(
                format!("{verb} `{}` ({lines} lines).", put.shown),
                Some(put.change),
            )
        }
        Err(why) => Outcome::refused(why),
    }
}

/// Write a screenshot's PNG to `path` as `write_file` writes (spec §11):
/// the same checks, and the bot reads it with `read_file` to see it.
pub fn put_screenshot(
    ws: &Workspace,
    memory: &FileMemory,
    path: &str,
    png: &[u8],
    said: &str,
) -> Outcome {
    match put(ws, memory, path, png) {
        Ok(put) => {
            let kb = png.len().div_ceil(1024);
            let mut text = format!(
                "Saved a screenshot to `{}` ({kb} KB); read it with read_file to see it.",
                put.shown
            );
            if !said.is_empty() {
                text = format!("{text}\n{said}");
            }
            Outcome::done(text, Some(put.change))
        }
        Err(why) => Outcome::refused(format!("The screenshot wasn't saved: {why}")),
    }
}

/// A file written whole.
struct Put {
    shown: String,
    created: bool,
    change: FileChange,
}

/// Replace what `path` holds with `bytes`, if the bot saw it as it is now
/// (or it's new). The error is what the bot is told.
fn put(ws: &Workspace, memory: &FileMemory, path: &str, bytes: &[u8]) -> Result<Put, String> {
    let opened = ws.open_write(path).map_err(|e| format!("{e}."))?;
    let held = if opened.created {
        Held::made(ws, opened.file, opened.real)
    } else {
        Held::seen(ws, memory, opened.file, opened.real)?
    };
    held.replace(bytes)
}

/// A file opened to be changed, as the bot last saw it, or new.
struct Held {
    file: File,
    real: PathBuf,
    shown: String,
    /// What it holds.
    old: Vec<u8>,
    /// Whether it was made a moment ago.
    made: bool,
}

impl Held {
    /// A file just made.
    fn made(ws: &Workspace, file: File, real: PathBuf) -> Self {
        let shown = ws.relative(&real);
        Self {
            file,
            real,
            shown,
            old: Vec::new(),
            made: true,
        }
    }

    /// A file that was there: read, and refused unless it's as the bot
    /// last saw it.
    fn seen(
        ws: &Workspace,
        memory: &FileMemory,
        file: File,
        real: PathBuf,
    ) -> Result<Self, String> {
        let shown = ws.relative(&real);
        let old = read_all(&file, &shown)?;
        unchanged(memory.get(&real), &sha256_hex(&old), &shown)?;
        Ok(Self {
            file,
            real,
            shown,
            old,
            made: false,
        })
    }

    /// Replace what it holds with `bytes`, or leave it as it was.
    fn replace(self, bytes: &[u8]) -> Result<Put, String> {
        let Self {
            mut file,
            real,
            shown,
            old,
            made,
        } = self;
        let mut emptied = false;
        let mut fill = |bytes: &[u8]| {
            file.set_len(0)?;
            emptied = true;
            file.seek(SeekFrom::Start(0))?;
            file.write_all(bytes)
        };
        // A write that fails halfway, as on a full disk, gives back what the
        // file held: it may be what you haven't committed.
        if let Err(e) = fill(bytes) {
            let put_back = fill(&old).is_ok();
            let lost = if emptied && !put_back {
                ", nor what it held put back"
            } else {
                ""
            };
            return Err(format!("`{shown}` can't be written{lost}: {e}"));
        }
        Ok(Put {
            created: made,
            change: FileChange {
                path: key(&real),
                op: FileOp::Write,
                before: (!made).then(|| sha256_hex(&old)),
                after: Some(sha256_hex(bytes)),
                shown: shown.clone(),
                lines: LineCount::between(&old, bytes),
            },
            shown,
        })
    }
}

/// What the model is told about `delete_file`.
pub fn delete_spec() -> (&'static str, Value) {
    (
        "Delete a file you have read. Folders can't be deleted.",
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Path relative to the project folder" }
            },
            "required": ["path"],
            "additionalProperties": false
        }),
    )
}

pub fn delete(ws: &Workspace, memory: &FileMemory, path: &str) -> Outcome {
    let Deletable { real, shown, bytes } = match deletable(ws, memory, path) {
        Ok(there) => there,
        Err(why) => return Outcome::refused(why),
    };
    if let Err(e) = remove(&real) {
        return Outcome::refused(format!("`{shown}` can't be deleted: {e}"));
    }
    Outcome::done(
        format!("Deleted `{shown}`."),
        Some(FileChange {
            path: key(&real),
            op: FileOp::Delete,
            before: Some(sha256_hex(&bytes)),
            after: None,
            lines: LineCount::between(&bytes, &[]),
            shown,
        }),
    )
}

/// Remove the file at `real`, where it was when it was opened and checked:
/// its folders are opened one from the other, none of them a link, so one
/// that a process the run left behind swapped for a link since leads to no
/// file elsewhere.
fn remove(real: &Path) -> std::io::Result<()> {
    crate::platform::beneath::remove_file_at(real).map_err(std::io::Error::from)
}

/// Whether a read could go ahead, changing nothing.
pub fn check_read(ws: &Workspace, path: &str) -> Result<(), String> {
    ws.open_read(path).map(drop).map_err(|e| format!("{e}."))
}

/// Whether a write could go ahead, changing nothing: the path checks and
/// the stale-write check, so a write refused anyway is never asked about.
pub fn check_write(ws: &Workspace, memory: &FileMemory, path: &str) -> Result<(), String> {
    match current(ws, path)? {
        Some(now) => now.unchanged(memory),
        None => ws.resolve_new(path).map(drop).map_err(|e| format!("{e}.")),
    }
}

/// A file as it is now, read whole.
struct Current {
    bytes: Vec<u8>,
    real: PathBuf,
    shown: String,
}

impl Current {
    /// The stale-write check of it.
    fn unchanged(&self, memory: &FileMemory) -> Result<(), String> {
        unchanged(
            memory.get(&self.real),
            &sha256_hex(&self.bytes),
            &self.shown,
        )
    }
}

/// What's at `path` now, changing nothing; `None` if nothing is. The error
/// is what the bot is told.
fn current(ws: &Workspace, path: &str) -> Result<Option<Current>, String> {
    let (file, real) = match ws.open_read(path) {
        Ok(opened) => opened,
        Err(PathError::Io(_, e)) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{e}.")),
    };
    let shown = ws.relative(&real);
    if file.metadata().is_ok_and(|m| m.is_dir()) {
        return Err(format!("{}.", PathError::Folder(shown)));
    }
    let bytes = read_all(&file, &shown)?;
    Ok(Some(Current { bytes, real, shown }))
}

/// The file a write or a delete of `path` would act on, as it's shown:
/// the one a link leads to. `None` if it can't be told.
pub fn acts_on(ws: &Workspace, path: &str) -> Option<String> {
    let real = match ws.open_read(path) {
        Ok((_, real)) => real,
        Err(_) => ws.resolve_new(path).ok()?,
    };
    Some(ws.relative(&real))
}

/// What a write of `new` to `path` would change there now, without
/// `secrets`. `None` if what's there can't be read.
pub fn asked_write(
    ws: &Workspace,
    path: &str,
    new: &str,
    secrets: &Redactor,
) -> Option<AskedWrite> {
    let old = current(ws, path).ok()?;
    Some(asked_change(
        old.as_ref().map(|c| c.bytes.as_slice()),
        new,
        secrets,
    ))
}

/// Why a write or an edit you OK'd doesn't go ahead, if what it would make
/// of `path` isn't what its ask `shown`: a file is there that wasn't, or
/// what's hidden in it moved what an edit finds. The bot is told to make
/// the call again, which asks about what it would do now. The lines shown
/// changing aren't compared, as a diff past its time can come out
/// otherwise; that the file is as the bot last saw it is checked as it's
/// written.
pub fn drift(path: &str, shown: Option<&AskedWrite>, now: Option<&AskedWrite>) -> Option<String> {
    let made = |w: &AskedWrite| (w.new, w.text.clone());
    if shown.map(made) == now.map(made) {
        return None;
    }
    let appeared = shown.is_some_and(|s| s.new) && now.is_some_and(|n| !n.new);
    Some(if appeared {
        format!(
            "Nothing was done: there's a file at `{path}` now, and the person was shown a new \
             one. Read it, then make the call again to ask them about it."
        )
    } else {
        format!(
            "Nothing was done: it would change `{path}` otherwise than the person was shown. \
             Read it, then make the call again to ask them about it."
        )
    })
}

/// What a file that holds `old` (`None` for no file) would change to hold
/// `new`, without `secrets`.
fn asked_change(old: Option<&[u8]>, new: &str, secrets: &Redactor) -> AskedWrite {
    let (was, is) = before_and_after(old.unwrap_or_default(), new.as_bytes());
    AskedWrite {
        new: old.is_none(),
        change: Change::between(&was, &is, secrets),
        text: secrets.redact(new).into_owned(),
    }
}

/// Whether a delete could go ahead, changing nothing.
pub fn check_delete(ws: &Workspace, memory: &FileMemory, path: &str) -> Result<(), String> {
    deletable(ws, memory, path).map(drop)
}

/// A file that may be deleted: it's as the bot last saw it.
struct Deletable {
    real: PathBuf,
    shown: String,
    bytes: Vec<u8>,
}

/// The file at `path`, if it may be deleted. The error is what the bot is
/// told.
fn deletable(ws: &Workspace, memory: &FileMemory, path: &str) -> Result<Deletable, String> {
    let (file, real) = ws.open_deletable(path).map_err(|e| format!("{e}."))?;
    let shown = ws.relative(&real);
    let bytes = read_all(&file, &shown)?;
    unchanged(memory.get(&real), &sha256_hex(&bytes), &shown)?;
    Ok(Deletable { real, shown, bytes })
}

/// The stale-write check: an existing file may be changed only if it is as
/// the bot last saw it.
fn unchanged(seen: Option<&Option<String>>, now: &str, shown: &str) -> Result<(), String> {
    match seen {
        Some(Some(hash)) if hash == now => Ok(()),
        None => Err(format!(
            "`{shown}` exists and you haven't read it; read it first."
        )),
        Some(_) => Err(format!(
            "`{shown}` changed since you last read it; read it again and redo your change."
        )),
    }
}

fn refused(e: &PathError) -> Outcome {
    Outcome::refused(format!("{e}."))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A project, its workspace and what a run saw of its files; the
    /// other file tools' tests use it too.
    pub(crate) struct Fixture {
        _dir: tempfile::TempDir,
        pub(crate) root: PathBuf,
        pub(crate) ws: Workspace,
        pub(crate) memory: FileMemory,
    }

    impl Fixture {
        pub(crate) fn read(&mut self, path: &str) -> Outcome {
            let out = read::run(
                &self.ws,
                &ReadArgs {
                    path: path.into(),
                    offset: None,
                    limit: None,
                },
                &Redactor::default(),
            );
            self.remember(&out);
            out
        }

        pub(crate) fn write(&mut self, path: &str, content: &str) -> Outcome {
            let out = write(
                &self.ws,
                &self.memory,
                &WriteArgs {
                    path: path.into(),
                    content: content.into(),
                },
            );
            self.remember(&out);
            out
        }

        fn delete(&mut self, path: &str) -> Outcome {
            let out = delete(&self.ws, &self.memory, path);
            self.remember(&out);
            out
        }

        fn list(&self, path: &str, recursive: bool) -> Outcome {
            list::run(
                &self.ws,
                &ListArgs {
                    path: path.into(),
                    recursive,
                },
            )
        }

        pub(crate) fn remember(&mut self, out: &Outcome) {
            if let Some(change) = &out.change {
                self.memory.remember(change);
            }
        }

        pub(crate) fn on_disk(&self, rel: &str) -> String {
            std::fs::read_to_string(self.root.join(rel)).unwrap()
        }
    }

    /// A project with a `.git`, the factory inside it at `factory/`, and a
    /// folder next to it.
    pub(crate) fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        let root = base.join("project");
        for d in [
            "project/.git",
            "project/src",
            "project/factory",
            "forge-data",
            "outside",
        ] {
            std::fs::create_dir_all(base.join(d)).unwrap();
        }
        std::fs::write(root.join("src/lib.rs"), "fn a() {}\n").unwrap();
        std::fs::write(root.join("README.md"), "# shop\n").unwrap();
        std::fs::write(root.join(".git/config"), "[core]").unwrap();
        std::fs::write(root.join("factory/forge.toml"), "[factory]").unwrap();
        std::fs::write(base.join("outside/secret.txt"), "s").unwrap();
        let ws = Workspace::new(&root, &root.join("factory"), &base.join("forge-data")).unwrap();
        Fixture {
            _dir: dir,
            root,
            ws,
            memory: FileMemory::default(),
        }
    }

    #[test]
    fn read_then_write_then_write_again() {
        let mut f = fixture();
        let out = f.read("src/lib.rs");
        assert!(out.ok);
        assert_eq!(out.text, "fn a() {}\n");
        let change = out.change.unwrap();
        assert_eq!(change.op, FileOp::Read);
        assert_eq!(
            change.after.as_deref(),
            Some(sha256_hex(b"fn a() {}\n").as_str())
        );

        let out = f.write("src/lib.rs", "fn b() {}\n");
        assert!(out.ok, "{}", out.text);
        assert_eq!(out.text, "Wrote `src/lib.rs` (1 lines).");
        let change = out.change.unwrap();
        assert_eq!(change.before, Some(sha256_hex(b"fn a() {}\n")));
        assert_eq!(change.after, Some(sha256_hex(b"fn b() {}\n")));
        assert_eq!(change.shown, "src/lib.rs");
        assert_eq!(change.lines.map(|l| (l.added, l.removed)), Some((1, 1)));
        // Its own write is what it last saw, so it may write again.
        assert!(f.write("src/lib.rs", "x").ok);
        assert_eq!(f.on_disk("src/lib.rs"), "x");
    }

    #[test]
    fn an_existing_file_must_be_read_first() {
        let mut f = fixture();
        // Refused before it's asked about, too.
        assert_eq!(
            check_write(&f.ws, &f.memory, "src/lib.rs"),
            Err("`src/lib.rs` exists and you haven't read it; read it first.".into())
        );
        assert_eq!(check_write(&f.ws, &f.memory, "src/new.rs"), Ok(()));
        let out = f.write("src/lib.rs", "clobbered");
        assert!(!out.ok);
        assert_eq!(
            out.text,
            "`src/lib.rs` exists and you haven't read it; read it first."
        );
        assert!(out.change.is_none());
        assert_eq!(f.on_disk("src/lib.rs"), "fn a() {}\n");
        assert!(!f.delete("README.md").ok);
        assert!(f.root.join("README.md").exists());
    }

    #[test]
    fn a_write_is_refused_if_the_file_changed_since_it_was_read() {
        let mut f = fixture();
        f.read("src/lib.rs");
        std::fs::write(f.root.join("src/lib.rs"), "fn yours() {}\n").unwrap();
        let out = f.write("src/lib.rs", "fn mine() {}\n");
        assert!(!out.ok);
        assert!(
            out.text.contains("changed since you last read it"),
            "{}",
            out.text
        );
        assert_eq!(
            f.on_disk("src/lib.rs"),
            "fn yours() {}\n",
            "your edit is kept"
        );
        let out = f.delete("src/lib.rs");
        assert!(
            !out.ok && out.text.contains("changed since"),
            "{}",
            out.text
        );

        // Read again, and the change goes through.
        f.read("src/lib.rs");
        assert!(f.write("src/lib.rs", "fn mine() {}\n").ok);
    }

    /// What you're asked to OK is about the file a link leads to, as it
    /// is, or says it can't tell.
    #[test]
    fn an_ask_to_write_tells_what_goes_and_what_comes() {
        let f = fixture();
        std::os::unix::fs::symlink("src", f.root.join("code")).unwrap();
        std::os::unix::fs::symlink("../outside", f.root.join("escape")).unwrap();
        let secrets = Redactor::new(["s3cr3t-value-123".to_string()]);
        let asked = |path: &str, new: &str| asked_write(&f.ws, path, new, &secrets);

        let change = asked("code/lib.rs", "let k = \"s3cr3t-value-123\";\n").unwrap();
        assert!(!change.new);
        assert_eq!((change.change.added, change.change.removed), (1, 1));
        assert_eq!(change.text, "let k = \"[redacted]\";\n");
        assert_eq!(acts_on(&f.ws, "code/lib.rs").unwrap(), "src/lib.rs");

        let new = asked("code/new.rs", "a\nb\n").unwrap();
        assert!(new.new);
        assert_eq!((new.change.added, new.change.removed), (2, 0));
        assert_eq!(acts_on(&f.ws, "code/new.rs").unwrap(), "src/new.rs");

        // Bytes that are no text don't pass for the mark a bot writes back.
        std::fs::write(f.root.join("latin.txt"), b"caf\xE9\n").unwrap();
        let latin = asked("latin.txt", "caf\u{fffd}\n").unwrap();
        assert_eq!((latin.change.added, latin.change.removed), (1, 1));

        for cant in ["src", "escape/secret.txt"] {
            assert_eq!(asked(cant, "x"), None, "{cant}");
        }
        assert_eq!(acts_on(&f.ws, "escape/secret.txt"), None);
    }

    #[test]
    fn new_files_are_created_with_their_folders() {
        let mut f = fixture();
        let out = f.write("src/orders/new.rs", "a\nb\n");
        assert!(out.ok);
        assert_eq!(out.text, "Created `src/orders/new.rs` (2 lines).");
        assert_eq!(out.change.unwrap().before, None);
        assert_eq!(f.on_disk("src/orders/new.rs"), "a\nb\n");
    }

    #[test]
    fn a_deleted_file_can_be_recreated_but_one_that_reappeared_must_be_read() {
        let mut f = fixture();
        f.read("README.md");
        let out = f.delete("README.md");
        assert!(out.ok, "{}", out.text);
        let change = out.change.unwrap();
        assert_eq!(change.after, None);
        assert_eq!(change.shown, "README.md");
        assert_eq!(change.lines.map(|l| (l.added, l.removed)), Some((0, 1)));
        assert!(!f.root.join("README.md").exists());
        assert!(f.write("README.md", "# new\n").ok);

        f.delete("README.md");
        std::fs::write(f.root.join("README.md"), "# someone else's\n").unwrap();
        assert!(!f.write("README.md", "# mine\n").ok);
        assert_eq!(f.on_disk("README.md"), "# someone else's\n");
    }

    #[test]
    fn refused_paths_change_nothing() {
        let mut f = fixture();
        let outside = f.root.parent().unwrap().join("outside");
        std::os::unix::fs::symlink(&outside, f.root.join("escape")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), f.root.join("s.txt")).unwrap();
        for path in [
            ".git/config",
            ".GIT/config",
            "factory/forge.toml",
            "factory/bots/x/bot.toml",
            "escape/secret.txt",
            "escape/new.txt",
            "s.txt",
            "../outside/secret.txt",
            "/etc/hosts",
        ] {
            for out in [f.read(path), f.write(path, "x"), f.delete(path)] {
                assert!(!out.ok, "{path}: {}", out.text);
                assert!(out.change.is_none(), "{path}");
            }
        }
        assert_eq!(f.on_disk(".git/config"), "[core]");
        assert_eq!(f.on_disk("factory/forge.toml"), "[factory]");
        assert!(!f.root.join("factory/bots").exists());
        assert!(!outside.join("new.txt").exists());
        assert_eq!(
            std::fs::read_to_string(outside.join("secret.txt")).unwrap(),
            "s"
        );
    }

    /// What a process the run left behind can do between the checks of a
    /// delete and the delete: the file's folder becomes a link to another
    /// that holds a file of its name.
    #[test]
    fn a_delete_whose_folder_became_a_link_removes_nothing_elsewhere() {
        let f = fixture();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("a.txt"), "yours\n").unwrap();
        forge_testkit::write(&f.root, "dir/a.txt", "the bot's\n");
        let (_opened, real) = f.ws.open_deletable("dir/a.txt").unwrap();

        std::fs::rename(f.root.join("dir"), f.root.join("was")).unwrap();
        std::os::unix::fs::symlink(outside.path(), f.root.join("dir")).unwrap();

        remove(&real).expect_err("its folder is a link now");
        assert_eq!(
            std::fs::read_to_string(outside.path().join("a.txt")).unwrap(),
            "yours\n"
        );
        assert_eq!(
            f.on_disk("was/a.txt"),
            "the bot's\n",
            "nor the one it checked"
        );
    }

    #[test]
    fn folders_are_neither_read_nor_deleted() {
        let mut f = fixture();
        let out = f.read("src");
        assert!(!out.ok && out.text.contains("is a folder"), "{}", out.text);
        let out = f.delete("src");
        assert!(!out.ok && out.text.contains("is a folder"), "{}", out.text);
        assert!(f.root.join("src/lib.rs").exists());
    }

    /// An OK covers what its ask showed: a file there now where a new one
    /// was shown, or any other change, isn't made.
    #[test]
    fn an_ok_covers_only_what_its_ask_showed() {
        let none = Redactor::default();
        let new = asked_change(None, "a\n", &none);
        let over = asked_change(Some(b"b\n"), "a\n", &none);
        let other = asked_change(Some(b"b\n"), "c\n", &none);
        assert_eq!(drift("x", Some(&new), Some(&new)), None);
        assert_eq!(drift("x", None, None), None);
        // The lines shown changing aren't compared: past its time a diff can
        // come out otherwise. The file the bot saw is checked as it's
        // written.
        let elsewise = AskedWrite {
            change: asked_change(Some(b"z\n"), "a\n", &none).change,
            ..over.clone()
        };
        assert_eq!(drift("x", Some(&over), Some(&elsewise)), None);
        let appeared = drift("x", Some(&new), Some(&over)).expect("refused");
        assert!(appeared.starts_with("Nothing was done: there's a file at `x` now"));
        for (shown, now) in [
            (Some(&over), Some(&other)),
            (Some(&over), None),
            (None, Some(&over)),
            (Some(&over), Some(&new)),
        ] {
            let moved = drift("x", shown, now).expect("refused");
            assert!(
                moved.starts_with("Nothing was done: it would change `x` otherwise"),
                "{moved}"
            );
        }
    }

    #[test]
    fn listing_hides_git_and_the_factory() {
        let f = fixture();
        std::fs::create_dir_all(f.root.join("src/deep")).unwrap();
        std::fs::write(f.root.join("src/deep/x.rs"), "").unwrap();
        std::os::unix::fs::symlink(f.root.join("README.md"), f.root.join("link.md")).unwrap();
        assert_eq!(f.list(".", false).text, "README.md\nlink.md@\nsrc/");
        assert_eq!(
            f.list(".", true).text,
            "README.md\nlink.md@\nsrc/\nsrc/deep/\nsrc/lib.rs\nsrc/deep/x.rs"
        );
        assert_eq!(f.list("src/deep", false).text, "src/deep/x.rs");
        assert!(!f.list(".git", false).ok);
        assert!(!f.list("factory", false).ok);
        assert!(!f.list("README.md", false).ok);
        std::fs::create_dir(f.root.join("empty")).unwrap();
        assert_eq!(f.list("empty", false).text, "(empty folder)");
    }

    /// A write that fails halfway, as on a full disk, leaves the file as it
    /// was: it may hold what you haven't committed.
    #[test]
    fn a_write_that_fails_halfway_leaves_the_file_as_it_was() {
        const NO_ROOM: &str = "FORGE_TEST_NO_ROOM";
        const NAME: &str =
            "tools::files::tests::a_write_that_fails_halfway_leaves_the_file_as_it_was";
        // No file larger than 512 bytes, in a process of its own: the limit
        // is a whole process's.
        if std::env::var_os(NO_ROOM).is_none() {
            let limited = "trap '' XFSZ; ulimit -f 1; exec \"$0\" --exact \"$1\"";
            let mut alone = std::process::Command::new("/bin/sh");
            alone
                .args(["-c", limited])
                .arg(std::env::current_exe().unwrap())
                .arg(NAME)
                .env(NO_ROOM, "1")
                .stdout(std::process::Stdio::piped());
            let started = forge_core::descriptors::unshared(|| alone.spawn());
            let out = started.unwrap().wait_with_output().unwrap();
            let said = String::from_utf8_lossy(&out.stdout);
            assert!(out.status.success() && said.contains("1 passed"), "{said}");
            return;
        }
        let mut f = fixture();
        let yours = "yours\n".repeat(50);
        std::fs::write(f.root.join("src/lib.rs"), &yours).unwrap();
        f.read("src/lib.rs");
        let out = f.write("src/lib.rs", &"the bot's\n".repeat(200));
        assert!(
            !out.ok && out.text.contains("can't be written"),
            "{}",
            out.text
        );
        assert_eq!(f.on_disk("src/lib.rs"), yours);
        // It's as the bot last saw it, so a smaller change goes through.
        assert!(f.write("src/lib.rs", "small\n").ok);
    }

    /// A file that can't even be emptied holds what it held: the bot isn't
    /// told that it's lost.
    #[test]
    fn a_file_that_cant_be_emptied_isnt_said_to_be_lost() {
        let f = fixture();
        let real = f.root.join("src/lib.rs");
        let held = Held {
            // For reading only, so it can't be.
            file: File::open(&real).unwrap(),
            shown: "src/lib.rs".into(),
            old: std::fs::read(&real).unwrap(),
            real,
            made: false,
        };
        let why = held.replace(b"the bot's").err().expect("it can't be");
        assert!(why.starts_with("`src/lib.rs` can't be written: "), "{why}");
    }
}
