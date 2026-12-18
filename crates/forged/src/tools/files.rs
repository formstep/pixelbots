//! `read_file`, `list_files`, `write_file`, `edit_file` and `delete_file`
//! (spec §7.1).
//!
//! Interactive runs work in your checkout without a lock, so a write is
//! refused if the file changed since the bot last saw it: the bot reads it
//! again and redoes its change. What it saw is the SHA-256 of the whole file
//! as it read or wrote it, even when only a part was shown.

pub(crate) mod edit;

use super::{ListArgs, Outcome, ReadArgs, WriteArgs};
use crate::workspace::{PathError, Workspace};
use forge_core::approval::AskedWrite;
use forge_core::diff::Change;
use forge_core::digest::sha256_hex;
use forge_core::redact::Redactor;
use forge_core::run::FileOp;
use forge_core::text::before_and_after;
use std::collections::{HashMap, VecDeque};
use std::fmt::Write as _;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// The most of a file shown at once: its first and last 16 KB (spec §7.4).
const SHOWN_HEAD: usize = 16 * 1024;
const SHOWN_TAIL: usize = 16 * 1024;
/// Files larger than this aren't read at all.
const MAX_READ: u64 = 8 * 1024 * 1024;
/// The largest image shown to the model, in bytes: its base64 stays under
/// the 5 MB an image may be.
pub(crate) const MAX_IMAGE: usize = 3_750_000;
/// The most entries `list_files` returns.
const MAX_ENTRIES: usize = 1000;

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

/// Read a file. Secrets are removed from the whole text before the part
/// asked for is cut from it, so a key split across lines can't slip out
/// (spec §16.2).
pub fn read(ws: &Workspace, args: &ReadArgs, secrets: &Redactor) -> Outcome {
    let (file, real) = match ws.open_read(&args.path) {
        Ok(opened) => opened,
        Err(e) => return refused(&e),
    };
    let shown = ws.relative(&real);
    let bytes = match read_all(&file, &shown) {
        Ok(bytes) => bytes,
        Err(why) => return Outcome::refused(why),
    };
    let change = FileChange {
        path: key(&real),
        op: FileOp::Read,
        before: None,
        after: Some(sha256_hex(&bytes)),
    };
    if let Some(kind) = image_kind(&bytes) {
        return image(&shown, &bytes, kind, change);
    }
    let Ok(text) = std::str::from_utf8(&bytes) else {
        let why = format!(
            "`{shown}` isn't text ({} bytes); it can't be shown.",
            bytes.len()
        );
        return Outcome::done(why, Some(change));
    };
    Outcome::done(excerpt(&secrets.redact(text), args), Some(change))
}

/// A PNG or a JPEG, told by its first bytes, never by its name.
pub(crate) fn image_kind(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else {
        None
    }
}

/// An image the model sees with the result. The text, which is what's
/// journaled, says what it is; the pixels are never kept, and Forge can't
/// look in them for secrets.
fn image(shown: &str, bytes: &[u8], mime_type: &str, change: FileChange) -> Outcome {
    use base64::Engine as _;
    if bytes.len() > MAX_IMAGE {
        let why = format!(
            "`{shown}` is an image of {} bytes; images over {MAX_IMAGE} bytes aren't shown.",
            bytes.len()
        );
        return Outcome::done(why, Some(change));
    }
    // A PNG's size is in its header.
    let size = if mime_type == "image/png" && bytes.len() >= 24 {
        let edge = |at: usize| {
            u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        format!("{}x{}, ", edge(16), edge(20))
    } else {
        String::new()
    };
    let hash = change.after.clone().unwrap_or_default();
    let text = format!(
        "`{shown}` is an image ({mime_type}, {size}{} bytes, sha256 {}); it's shown with this \
         result.",
        bytes.len(),
        hash.get(..12).unwrap_or(&hash)
    );
    let mut outcome = Outcome::done(text, Some(change));
    outcome.image = Some(forge_proto::ToolImage {
        mime_type: mime_type.into(),
        data: base64::engine::general_purpose::STANDARD.encode(bytes),
    });
    outcome
}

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

/// The lines asked for, shortened in the middle if they're long.
fn excerpt(text: &str, args: &ReadArgs) -> String {
    if args.offset.is_none() && args.limit.is_none() {
        return shorten(text);
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let first = args.offset.unwrap_or(1).max(1);
    if first > lines.len() {
        return format!("[the file has {} lines]", lines.len());
    }
    let last = args
        .limit
        .map_or(lines.len(), |n| (first + n.max(1) - 1).min(lines.len()));
    let part: String = lines[first - 1..last].concat();
    format!(
        "[lines {first}–{last} of {}]\n{}",
        lines.len(),
        shorten(&part)
    )
}

/// The first and last 16 KB of a long text, cut at line ends where possible.
pub(super) fn shorten(text: &str) -> String {
    if text.len() <= SHOWN_HEAD + SHOWN_TAIL {
        return text.to_string();
    }
    let mut head_end = floor_boundary(text, SHOWN_HEAD);
    if let Some(nl) = text[..head_end].rfind('\n') {
        head_end = nl + 1;
    }
    let mut tail_start = ceil_boundary(text, text.len() - SHOWN_TAIL);
    if let Some(nl) = text[tail_start..].find('\n') {
        tail_start += nl + 1;
    }
    let hidden = text[head_end..tail_start].matches('\n').count();
    format!(
        "{}[… {hidden} lines not shown; read them with offset and limit …]\n{}",
        &text[..head_end],
        &text[tail_start..]
    )
}

pub fn list(ws: &Workspace, args: &ListArgs) -> Outcome {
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
        unchanged(memory.get(&real), Some(&sha256_hex(&old)), &shown)?;
        Ok(Self {
            file,
            real,
            shown,
            old,
            made: false,
        })
    }

    /// Replace what it holds with `bytes`.
    fn replace(self, bytes: &[u8]) -> Result<Put, String> {
        let Self {
            mut file,
            real,
            shown,
            old,
            made,
        } = self;
        file.set_len(0)
            .and_then(|()| file.seek(SeekFrom::Start(0)))
            .and_then(|_| file.write_all(bytes))
            .map_err(|e| format!("`{shown}` can't be written: {e}"))?;
        Ok(Put {
            created: made,
            change: FileChange {
                path: key(&real),
                op: FileOp::Write,
                before: (!made).then(|| sha256_hex(&old)),
                after: Some(sha256_hex(bytes)),
            },
            shown,
        })
    }
}

pub fn delete(ws: &Workspace, memory: &FileMemory, path: &str) -> Outcome {
    let (file, real) = match ws.open_deletable(path) {
        Ok(opened) => opened,
        Err(e) => return refused(&e),
    };
    let shown = ws.relative(&real);
    let hash = match read_all(&file, &shown) {
        Ok(bytes) => sha256_hex(&bytes),
        Err(why) => return Outcome::refused(why),
    };
    if let Err(why) = unchanged(memory.get(&real), Some(&hash), &shown) {
        return Outcome::refused(why);
    }
    if let Err(e) = std::fs::remove_file(&real) {
        return Outcome::refused(format!("`{shown}` can't be deleted: {e}"));
    }
    Outcome::done(
        format!("Deleted `{shown}`."),
        Some(FileChange {
            path: key(&real),
            op: FileOp::Delete,
            before: Some(hash),
            after: None,
        }),
    )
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
            Some(&sha256_hex(&self.bytes)),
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

/// Why a write or an edit you OK'd doesn't go ahead, if it would change
/// `path` otherwise than its ask `shown`: a file is there that wasn't, or
/// what's hidden in it moved what an edit finds. The bot is told to make
/// the call again, which asks about what it would do now.
pub fn drift(path: &str, shown: Option<&AskedWrite>, now: Option<&AskedWrite>) -> Option<String> {
    if shown == now {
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
    let (file, real) = ws.open_deletable(path).map_err(|e| format!("{e}."))?;
    let shown = ws.relative(&real);
    let hash = sha256_hex(&read_all(&file, &shown)?);
    unchanged(memory.get(&real), Some(&hash), &shown)
}

/// The stale-write check: an existing file may be changed only if it is as
/// the bot last saw it. A missing file may always be created.
fn unchanged(seen: Option<&Option<String>>, now: Option<&str>, shown: &str) -> Result<(), String> {
    let Some(now) = now else {
        return Ok(());
    };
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

/// The largest char boundary at or before `i`.
fn floor_boundary(text: &str, mut i: usize) -> usize {
    while !text.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// The smallest char boundary at or after `i`.
fn ceil_boundary(text: &str, mut i: usize) -> usize {
    while !text.is_char_boundary(i) {
        i += 1;
    }
    i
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
            let out = read(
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
            list(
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
    fn a_key_read_in_part_is_still_removed() {
        let mut f = fixture();
        let key = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAA\n\
                   QyNTUxOQAAACD0000000000\n-----END OPENSSH PRIVATE KEY-----\nafter\n";
        std::fs::write(f.root.join("id_ed25519"), key).unwrap();
        let part = read(
            &f.ws,
            &ReadArgs {
                path: "id_ed25519".into(),
                offset: Some(2),
                limit: Some(2),
            },
            &Redactor::default(),
        );
        assert_eq!(part.text, "[lines 2–3 of 5]\n[redacted]\n[redacted]\n");
        let whole = f.read("id_ed25519");
        assert!(
            whole.text.ends_with("[redacted]\nafter\n"),
            "{}",
            whole.text
        );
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
        // Its own write is what it last saw, so it may write again.
        assert!(f.write("src/lib.rs", "x").ok);
        assert_eq!(f.on_disk("src/lib.rs"), "x");
    }

    #[test]
    fn an_existing_file_must_be_read_first() {
        let mut f = fixture();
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
        assert_eq!(out.change.as_ref().unwrap().after, None);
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

    #[test]
    fn folders_are_neither_read_nor_deleted() {
        let mut f = fixture();
        let out = f.read("src");
        assert!(!out.ok && out.text.contains("is a folder"), "{}", out.text);
        let out = f.delete("src");
        assert!(!out.ok && out.text.contains("is a folder"), "{}", out.text);
        assert!(f.root.join("src/lib.rs").exists());
    }

    #[test]
    fn binary_files_are_described_not_shown() {
        let mut f = fixture();
        std::fs::write(f.root.join("logo.png"), [0x89, b'P', 0xff, 0xfe]).unwrap();
        let out = f.read("logo.png");
        assert!(out.ok);
        assert_eq!(
            out.text,
            "`logo.png` isn't text (4 bytes); it can't be shown."
        );
        assert!(out.change.is_some(), "a read binary file may be replaced");
        assert!(out.image.is_none(), "a name isn't what makes an image");
    }

    /// A PNG or a JPEG goes to the model as an image; what's kept, the
    /// text, only says what it was.
    #[test]
    fn an_image_is_shown_to_the_model_and_described_in_the_text() {
        use base64::Engine as _;
        let mut f = fixture();
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend([0, 0, 1, 0x77, 0, 0, 0, 0xC8, 8, 6, 0, 0, 0]);
        std::fs::write(f.root.join("shot.png"), &png).unwrap();
        let out = f.read("shot.png");
        assert!(out.ok);
        assert!(
            out.text
                .starts_with("`shot.png` is an image (image/png, 375x200, 29 bytes, sha256 "),
            "{}",
            out.text
        );
        let image = out.image.unwrap();
        assert_eq!(image.mime_type, "image/png");
        let sent = base64::engine::general_purpose::STANDARD
            .decode(image.data)
            .unwrap();
        assert_eq!(sent, png);

        std::fs::write(f.root.join("photo"), [0xFF, 0xD8, 0xFF, 0xE0, 1, 2]).unwrap();
        assert_eq!(f.read("photo").image.unwrap().mime_type, "image/jpeg");

        let mut big = png.clone();
        big.resize(MAX_IMAGE + 1, 0);
        std::fs::write(f.root.join("big.png"), &big).unwrap();
        let out = f.read("big.png");
        assert!(out.image.is_none());
        assert!(
            out.text.contains("images over 3750000 bytes aren't shown"),
            "{}",
            out.text
        );
    }

    #[test]
    fn long_files_show_their_ends_and_parts_on_request() {
        let mut f = fixture();
        let text = (1..=5000).fold(String::new(), |mut text, n| {
            let _ = writeln!(text, "line {n}");
            text
        });
        std::fs::write(f.root.join("big.txt"), &text).unwrap();
        let out = f.read("big.txt");
        assert!(out.text.starts_with("line 1\nline 2\n"));
        assert!(out.text.ends_with("line 5000\n"));
        assert!(
            out.text
                .contains("lines not shown; read them with offset and limit")
        );
        assert!(out.text.len() < 33 * 1024);
        assert_eq!(out.change.unwrap().after, Some(sha256_hex(text.as_bytes())));

        let part = read(
            &f.ws,
            &ReadArgs {
                path: "big.txt".into(),
                offset: Some(10),
                limit: Some(2),
            },
            &Redactor::default(),
        );
        assert_eq!(part.text, "[lines 10–11 of 5000]\nline 10\nline 11\n");
        let beyond = read(
            &f.ws,
            &ReadArgs {
                path: "big.txt".into(),
                offset: Some(9000),
                limit: None,
            },
            &Redactor::default(),
        );
        assert_eq!(beyond.text, "[the file has 5000 lines]");
    }

    #[test]
    fn shortening_respects_characters() {
        let text = "é".repeat(20_000);
        let short = shorten(&text);
        assert!(short.starts_with('é') && short.ends_with('é'));
        assert!(short.contains("not shown"));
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
}
