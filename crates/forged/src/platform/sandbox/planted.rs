//! What a sandboxed command leaves in its folder that git, run there
//! outside the sandbox, would obey: another repository (a folder or file
//! named `.git`, or a `HEAD` outside the folder's own `.git`), and in that
//! `.git` a link git would write through or another store of objects.
//!
//! The sandbox refuses each of these by name, as it's made. A folder moved
//! in whole is checked by its own name only, not by the names in it: one
//! made in the temporary folder, or in `.git/objects`, where anything may
//! be written, lands with all of it in one step. So forged reads the folder
//! before a command runs and after, without following links, and moves
//! what's new to a quarantine folder in Forge's data, where no bot reaches.
//!
//! It deletes nothing and fails closed. A process a command left running
//! may change the folder while forged works in it, so the move goes through
//! folders opened one by one without following a link, and moves the one
//! entry that was found or none. Anything forged can't read or move, it
//! runs no other command there, now or in a later run, until you've looked:
//! the sandbox lets no command set a flag or an ACL, but a folder's own
//! permissions can still hide what's in it.

use nix::errno::Errno;
use nix::fcntl::{AtFlags, OFlag, open, openat, renameat};
use nix::sys::stat::{Mode, fstatat};
use std::collections::HashSet;
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs::{self, DirEntry};
use std::io::ErrorKind;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

/// How the name of a list of what was in a folder ends.
const LISTED: &str = ".before";

/// What was in a run's folder before its commands: what's there now and
/// wasn't is a plant. A thing is known by its place and its inode, so one
/// moved away and another moved to its place is new.
#[derive(Debug)]
pub struct Plants {
    work: PathBuf,
    /// Whether what was first found, and a stop, are kept in Forge's data
    /// for later runs: only in a worktree Forge made, whose first list it
    /// took as it made it.
    kept: bool,
    /// The run whose list is kept in Forge's data until it ends, in a folder
    /// of yours.
    run: Option<String>,
    /// Forge's quarantine folder, where plants go.
    quarantine: PathBuf,
    before: HashSet<Found>,
    /// Why nothing more runs here, once something couldn't be read or moved.
    stuck: Mutex<Option<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Found {
    path: PathBuf,
    dev: u64,
    ino: u64,
}

impl Plants {
    /// The folder `work` as it was before the run's commands. In a worktree
    /// Forge made (`kept`), as Forge read it when it made it ([`Self::made`]),
    /// so what a process left running planted between runs is still new, and
    /// a stop holds for later runs; in a folder of yours, as it is now: one
    /// of yours changes between runs as you work.
    pub fn before(work: &Path, quarantine: &Path, kept: bool) -> Self {
        if !kept {
            let mut plants = Self::new(work, quarantine, false);
            match scan(work) {
                Ok(found) => plants.before = found.into_iter().collect(),
                Err(why) => {
                    plants.stop(&why);
                }
            }
            return plants;
        }
        let mut plants = Self::new(work, quarantine, true);
        let stuck = fs::read_to_string(plants.stuck_file()).ok();
        let listed = fs::read_to_string(plants.list_file()).ok();
        match (stuck, listed) {
            (Some(told), _) => *plants.stuck.lock().expect("stuck lock") = Some(told),
            (None, Some(listed)) => plants.before = parse_list(work, &listed),
            // Made before Forge kept lists: as it is now.
            (None, None) => plants.keep(),
        }
        plants
    }

    /// The folder of yours `work` as it was when the first command of the run
    /// `run` ran, also once the run is taken up again: what was planted
    /// while a forged started anew, or while the run waited, is still new.
    pub fn of_run(work: &Path, quarantine: &Path, run: &str) -> Self {
        let mut plants = Self {
            run: Some(run.to_string()),
            ..Self::new(work, quarantine, false)
        };
        match fs::read_to_string(plants.list_file()) {
            Ok(listed) => plants.before = parse_list(work, &listed),
            Err(why) if why.kind() == ErrorKind::NotFound => plants.keep(),
            Err(why) => {
                plants.stop(&format!(
                    "forge: couldn't read what was in the folder before ({why})"
                ));
            }
        }
        plants
    }

    /// The run `run` ended: no list is kept for it.
    pub fn forget_run(quarantine: &Path, run: &str) {
        let of_run = format!("{run}-");
        let kept = fs::read_dir(quarantine).into_iter().flatten().flatten();
        for file in kept {
            let name = file.file_name();
            let name = name.to_string_lossy();
            if name.starts_with(&of_run) && name.ends_with(LISTED) {
                let _ = fs::remove_file(file.path());
            }
        }
    }

    /// Forge has just made the worktree `work`: what's in it now was there
    /// before, for this run and later ones.
    pub fn made(work: &Path, quarantine: &Path) {
        let mut plants = Self::new(work, quarantine, true);
        let _ = fs::remove_file(plants.stuck_file());
        plants.keep();
    }

    /// Whether Forge kept what was in the worktree `work` once it made it
    /// ([`Self::made`]): one it didn't was left half made.
    pub fn were_kept(work: &Path, quarantine: &Path) -> bool {
        let plants = Self::new(work, quarantine, true);
        plants.list_file().exists() || plants.stuck_file().exists()
    }

    /// The worktree `work` is gone: nothing of it is kept.
    pub fn forget(work: &Path, quarantine: &Path) {
        let plants = Self::new(work, quarantine, true);
        let _ = fs::remove_file(plants.stuck_file());
        let _ = fs::remove_file(plants.list_file());
    }

    fn new(work: &Path, quarantine: &Path, kept: bool) -> Self {
        Self {
            work: work.to_path_buf(),
            kept,
            run: None,
            quarantine: quarantine.to_path_buf(),
            before: HashSet::new(),
            stuck: Mutex::new(None),
        }
    }

    /// Read the folder as it is, and keep that as what was there before.
    fn keep(&mut self) {
        match scan(&self.work) {
            Ok(found) => {
                self.before = found.into_iter().collect();
                let _ = fs::create_dir_all(&self.quarantine);
                if fs::write(self.list_file(), list(&self.work, &self.before)).is_err() {
                    self.stop("forge: couldn't keep what was in the folder");
                }
            }
            Err(why) => {
                self.stop(&why);
            }
        }
    }

    /// Move out what was planted, each said in a line, its path from the
    /// folder; nothing if nothing was. The error says why nothing more may
    /// run here: something couldn't be read or moved, now or before.
    pub fn take_out(&self) -> Result<String, String> {
        if let Some(told) = self.stuck() {
            return Err(told);
        }
        let found = match scan(&self.work) {
            Ok(found) => found,
            Err(why) => return Err(self.stop(&why)),
        };
        let mut said = String::new();
        for found in found.iter().filter(|f| !self.before.contains(f)) {
            let shown = found.path.strip_prefix(&self.work).unwrap_or(&found.path);
            if let Err(why) = self.quarantine(found) {
                let told = self.stop(&format!(
                    "forge: couldn't move `{}`, which git, run here outside the sandbox, would \
                     obey, out of the folder ({why})",
                    shown.display()
                ));
                return Err(format!("{said}{told}"));
            }
            let _ = writeln!(
                said,
                "forge: moved `{}`, which git, run here outside the sandbox, would obey, to {}",
                shown.display(),
                self.quarantine.display()
            );
        }
        Ok(said)
    }

    fn stuck(&self) -> Option<String> {
        self.stuck.lock().expect("stuck lock").clone()
    }

    /// Nothing more runs here, in this run or, in a worktree Forge made, a
    /// later one, until you've looked and deleted the file that says so.
    /// What's told, `why` first.
    fn stop(&self, why: &str) -> String {
        let told = if self.kept {
            let file = self.stuck_file();
            let told = format!(
                "{why}. Forge runs no more of its bots' sandboxed commands in {} until you've \
                 looked there and deleted {}",
                self.work.display(),
                file.display()
            );
            let _ = fs::create_dir_all(&self.quarantine);
            let _ = fs::write(&file, &told);
            told
        } else {
            format!(
                "{why}. Forge runs no more of this run's sandboxed commands in {} until you've \
                 looked there",
                self.work.display()
            )
        };
        *self.stuck.lock().expect("stuck lock") = Some(told.clone());
        told
    }

    fn stuck_file(&self) -> PathBuf {
        self.quarantine.join(format!("{}.stopped", key(&self.work)))
    }

    fn list_file(&self) -> PathBuf {
        let folder = key(&self.work);
        let name = match &self.run {
            Some(run) => format!("{run}-{folder}{LISTED}"),
            None => format!("{folder}{LISTED}"),
        };
        self.quarantine.join(name)
    }

    /// Move `found` into the quarantine folder: its folder reached from the
    /// run's folder one opened folder at a time, none of them a link, and
    /// moved only if it's still what was found.
    fn quarantine(&self, found: &Found) -> Result<(), Errno> {
        let rel = found
            .path
            .strip_prefix(&self.work)
            .map_err(|_outside| Errno::EINVAL)?;
        let name = rel.file_name().ok_or(Errno::EINVAL)?;
        let flags = OFlag::O_RDONLY | OFlag::O_DIRECTORY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC;
        let mut folder: OwnedFd = open(&self.work, flags, Mode::empty())?;
        for part in rel.parent().map(Path::components).into_iter().flatten() {
            let Component::Normal(part) = part else {
                return Err(Errno::EINVAL);
            };
            folder = openat(folder.as_fd(), part, flags, Mode::empty())?;
        }
        let now = fstatat(folder.as_fd(), name, AtFlags::AT_SYMLINK_NOFOLLOW)?;
        if u64::try_from(now.st_dev).ok() != Some(found.dev) || now.st_ino != found.ino {
            return Err(Errno::ESTALE);
        }
        fs::create_dir_all(&self.quarantine)
            .map_err(|why| why.raw_os_error().map_or(Errno::EIO, Errno::from_raw))?;
        let quarantine = open(&self.quarantine, flags, Mode::empty())?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let mut moved = format!("{stamp}-{}-", found.ino).into_bytes();
        moved.extend_from_slice(name.as_bytes());
        renameat(
            folder.as_fd(),
            name,
            quarantine.as_fd(),
            OsStr::from_bytes(&moved),
        )
    }
}

/// Where plants go, and the lists of worktrees Forge made, in Forge's
/// data folder `forge`.
pub fn folder(forge: &Path) -> PathBuf {
    forge.join("quarantine")
}

/// A file name for `work`'s files in the quarantine folder.
fn key(work: &Path) -> String {
    // FNV-1a: the same for the same folder in every build.
    let bytes = work.as_os_str().as_bytes().iter();
    let hash = bytes.fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

/// One entry after another, each ended by a NUL: a path may hold a line's
/// end, and one read as another would be moved out though it was there.
fn list(work: &Path, found: &HashSet<Found>) -> String {
    let mut text = String::new();
    for f in found {
        let rel = f.path.strip_prefix(work).unwrap_or(&f.path);
        let _ = write!(text, "{} {} {}\0", f.dev, f.ino, rel.display());
    }
    text
}

fn parse_list(work: &Path, text: &str) -> HashSet<Found> {
    // Until 2026-12-31 a line each.
    let end = if text.contains('\0') { '\0' } else { '\n' };
    text.split(end)
        .filter_map(|line| {
            let mut parts = line.splitn(3, ' ');
            let dev = parts.next()?.parse().ok()?;
            let ino = parts.next()?.parse().ok()?;
            let path = work.join(parts.next()?);
            Some(Found { path, dev, ino })
        })
        .collect()
}

/// Everything in `work` git would obey, as [`scan`] finds it.
#[cfg(test)]
pub fn found(work: &Path) -> Vec<PathBuf> {
    let found = scan(work).expect("read");
    found.into_iter().map(|found| found.path).collect()
}

/// Everything in `work` git would obey, without following links: each
/// `.git` but the folder's own, and what's in it is not read; in the
/// folder's own `.git`, each link and each list of other object stores;
/// elsewhere, each `HEAD` that isn't a folder (git reads a folder with one
/// as a repository, with `objects` and `refs` or a `commondir` that names
/// them). What can't be read is an error: it could hide any of them.
fn scan(work: &Path) -> Result<Vec<Found>, String> {
    let own = work.join(".git");
    let mut found = Vec::new();
    let mut folders = vec![work.to_path_buf()];
    let unread = |path: &Path, why: std::io::Error| {
        let rel = path.strip_prefix(work).unwrap_or(path);
        format!("forge: couldn't read `{}` ({why})", rel.display())
    };
    while let Some(folder) = folders.pop() {
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            // Gone since it was listed: nothing in it is there.
            Err(why) if why.kind() == ErrorKind::NotFound => continue,
            Err(why) => return Err(unread(&folder, why)),
        };
        let in_own = folder.starts_with(&own);
        for entry in entries {
            let entry = entry.map_err(|why| unread(&folder, why))?;
            let path = entry.path();
            let kind = match entry.file_type() {
                Ok(kind) => kind,
                Err(why) if why.kind() == ErrorKind::NotFound => continue,
                Err(why) => return Err(unread(&path, why)),
            };
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let is = |what: &str| name.eq_ignore_ascii_case(what);
            let obeyed = if path == own {
                false
            } else if is(".git") {
                true
            } else if in_own {
                kind.is_symlink() || is("alternates") || is("http-alternates")
            } else {
                is("HEAD") && !kind.is_dir()
            };
            if obeyed {
                found.extend(of(&entry).map_err(|why| unread(&path, why))?);
            } else if kind.is_dir() {
                folders.push(path);
            }
        }
    }
    Ok(found)
}

/// `entry` as found; `None` if it's gone since it was listed.
fn of(entry: &DirEntry) -> std::io::Result<Option<Found>> {
    // `DirEntry::metadata` doesn't follow a link.
    match entry.metadata() {
        Ok(meta) => Ok(Some(Found {
            path: entry.path(),
            dev: meta.dev(),
            ino: meta.ino(),
        })),
        Err(why) if why.kind() == ErrorKind::NotFound => Ok(None),
        Err(why) => Err(why),
    }
}

#[cfg(test)]
mod tests;
