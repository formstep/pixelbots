//! Files reached one opened folder at a time, none of them a link: what a
//! process a run left running can't lead elsewhere by swapping a folder
//! on the way for a link to another.

use nix::dir::{Dir, Type};
use nix::errno::Errno;
use nix::fcntl::{OFlag, open, openat, renameat};
use nix::sys::stat::{FchmodatFlags, Mode, fchmod, fchmodat, fstat, mkdirat};
use nix::unistd::{UnlinkatFlags, unlinkat};
use std::ffi::{OsStr, OsString};
use std::io::Read as _;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

const FOLDER: OFlag = OFlag::O_RDONLY
    .union(OFlag::O_DIRECTORY)
    .union(OFlag::O_NOFOLLOW)
    .union(OFlag::O_CLOEXEC);

/// How a folder is opened to be gone through, or to make something in: one
/// you may not list may still be. It can't be read from what's opened.
const WAY: OFlag = OFlag::from_bits_retain(nix::libc::O_SEARCH)
    .union(OFlag::O_NOFOLLOW)
    .union(OFlag::O_CLOEXEC);

/// The folder at `path`, an absolute one with no `.` or `..`, opened from
/// `/` a folder at a time; a link on the way is `ELOOP` or `ENOTDIR`.
pub fn folder(path: &Path) -> Result<OwnedFd, Errno> {
    let mut parts = path.components().peekable();
    if parts.next() != Some(Component::RootDir) {
        return Err(Errno::EINVAL);
    }
    let mut at = open("/", FOLDER, Mode::empty())?;
    while let Some(part) = parts.next() {
        let Component::Normal(part) = part else {
            return Err(Errno::EINVAL);
        };
        let how = if parts.peek().is_some() { WAY } else { FOLDER };
        at = openat(at.as_fd(), part, how, Mode::empty())?;
    }
    Ok(at)
}

/// The folder `inside` of the folder `top`, an absolute path, with those
/// that aren't there made: opened from `top` a folder at a time, so nothing
/// is made where a link on the way leads. It's opened to make a file in, not
/// to be listed.
pub fn made(top: &Path, inside: &Path) -> Result<OwnedFd, Errno> {
    let next = |at: &OwnedFd, name| openat(at.as_fd(), name, WAY, Mode::empty());
    let mut at = open(top, WAY, Mode::empty())?;
    for part in inside.components() {
        let Component::Normal(part) = part else {
            return Err(Errno::EINVAL);
        };
        at = match next(&at, part) {
            Err(Errno::ENOENT) => {
                match mkdirat(at.as_fd(), part, Mode::from_bits_truncate(0o777)) {
                    // Made by another meanwhile.
                    Ok(()) | Err(Errno::EEXIST) => next(&at, part)?,
                    Err(e) => return Err(e),
                }
            }
            opened => opened?,
        };
    }
    Ok(at)
}

/// The folder `name` in `parent`, not a link.
pub fn inner(parent: BorrowedFd<'_>, name: &OsStr) -> Result<OwnedFd, Errno> {
    openat(parent, name, FOLDER, Mode::empty())
}

/// The folder `name` in `parent`, not a link, opened to be emptied: made
/// yours to list and change first if it wasn't, as a command may have left
/// it (a mode it may set).
fn to_empty(parent: BorrowedFd<'_>, name: &OsStr) -> Result<OwnedFd, Errno> {
    let folder = match inner(parent, name) {
        Err(Errno::EACCES) => {
            // A link's own mode, if one took its place: nothing it leads to.
            fchmodat(parent, name, Mode::S_IRWXU, FchmodatFlags::NoFollowSymlink)?;
            inner(parent, name)?
        }
        opened => opened?,
    };
    let mode = Mode::from_bits_truncate(fstat(folder.as_fd())?.st_mode);
    if !mode.contains(Mode::S_IRWXU) {
        fchmod(folder.as_fd(), mode | Mode::S_IRWXU)?;
    }
    Ok(folder)
}

/// What the file `name` in `parent` holds, not through a link.
pub fn read(parent: BorrowedFd<'_>, name: &OsStr) -> Result<Vec<u8>, Errno> {
    let flags = OFlag::O_RDONLY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC;
    let file = openat(parent, name, flags, Mode::empty())?;
    let mut text = Vec::new();
    std::fs::File::from(file)
        .read_to_end(&mut text)
        .map_err(|why| why.raw_os_error().map_or(Errno::EIO, Errno::from_raw))?;
    Ok(text)
}

/// The names in the folder `at`, but `.` and `..`, each with its kind:
/// the first `most` it lists.
pub fn names(at: BorrowedFd<'_>, most: usize) -> Result<Vec<(OsString, Option<Type>)>, Errno> {
    let mut dir = Dir::from_fd(at.try_clone_to_owned().map_err(|_dup| Errno::EMFILE)?)?;
    let mut names = Vec::new();
    for entry in dir.iter() {
        let entry = entry?;
        let name = OsStr::from_bytes(entry.file_name().to_bytes());
        if name != "." && name != ".." {
            names.push((name.to_owned(), entry.file_type()));
            if names.len() == most {
                break;
            }
        }
    }
    Ok(names)
}

/// How many folders deep [`remove`] holds open at once; a folder deeper
/// is moved up to the top one first, so no tree a bot makes runs Forge out
/// of files it may open, or of stack.
const DEEPEST: usize = 16;

/// How many names [`remove`] lists of a folder at once: a process a run
/// left running may keep adding to it.
const CHUNK: usize = 1024;

/// How long [`remove`] goes on at most, from when it starts, not waiting
/// its turn: what's left stays, for the next try to go on with. It's
/// checked before each name, so one slow to remove (a file in very many
/// pieces) can take it past this.
pub const LONGEST: Duration = Duration::from_secs(60);

/// How many removals go on at once, each holding at most [`DEEPEST`]
/// folders open.
const AT_ONCE: usize = 3;
static GOING: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());

/// One of the [`AT_ONCE`] removals, while it lasts.
struct Going;

impl Going {
    fn start() -> Self {
        let (count, freed) = &GOING;
        let mut going = count.lock().unwrap_or_else(PoisonError::into_inner);
        while *going >= AT_ONCE {
            going = freed.wait(going).unwrap_or_else(PoisonError::into_inner);
        }
        *going += 1;
        Self
    }
}

impl Drop for Going {
    fn drop(&mut self) {
        let (count, freed) = &GOING;
        *count.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        freed.notify_one();
    }
}

/// Why a removal failed, in words: `ETIMEDOUT`'s own are of networks.
pub fn why(e: Errno) -> String {
    match e {
        Errno::ETIMEDOUT => "its time was up, something may still be adding to it".into(),
        other => other.to_string(),
    }
}

/// Remove the file at `path`, an absolute one with no `.` or `..`, its
/// folder reached as [`folder`] reaches it; a link there is removed, not
/// followed, and a folder stays (`EPERM`, as macOS says it).
pub fn remove_file_at(path: &Path) -> Result<(), Errno> {
    let (Some(above), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(Errno::EINVAL);
    };
    unlinkat(folder(above)?.as_fd(), name, UnlinkatFlags::NoRemoveDir)
}

/// Remove `name` in `parent`, and what's in it if it's a folder, each
/// folder opened from the one above it; a link is removed, not followed.
/// It stops with `ETIMEDOUT` after [`LONGEST`].
pub fn remove(parent: BorrowedFd<'_>, name: &OsStr) -> Result<(), Errno> {
    removed_by(parent, name, LONGEST)
}

fn removed_by(parent: BorrowedFd<'_>, name: &OsStr, longest: Duration) -> Result<(), Errno> {
    match unlinkat(parent, name, UnlinkatFlags::NoRemoveDir) {
        // A folder: macOS says `EPERM`.
        Err(Errno::EPERM | Errno::EISDIR) => {}
        done => return done,
    }
    // Its time starts once it goes: not while others, stuck, hold the way.
    let _going = Going::start();
    let until = Instant::now() + longest;
    let top = to_empty(parent, name)?;
    let mut moved = 0;
    loop {
        if Instant::now() >= until {
            return Err(Errno::ETIMEDOUT);
        }
        let names = names(top.as_fd(), CHUNK)?;
        if names.is_empty() {
            return unlinkat(parent, name, UnlinkatFlags::RemoveDir);
        }
        let way = Way {
            top: top.as_fd(),
            until,
            nonce,
        };
        for (inside, _) in names {
            way.emptied(top.as_fd(), &inside, 1, &mut moved)?;
        }
    }
}

/// A number nobody can tell beforehand: the OS's randomness, which each
/// [`RandomState`] is keyed from.
fn nonce() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish()
}

/// The folder a removal started at, and when it stops.
struct Way<'t> {
    top: BorrowedFd<'t>,
    until: Instant,
    /// A number for each name a folder is moved up under, drawn anew for
    /// each: what a bot saw of one tells it nothing of the next.
    nonce: fn() -> u64,
}

impl Way<'_> {
    /// Remove `name` in `parent`, `depth` folders below the top one; a
    /// folder at [`DEEPEST`] is moved into the top one, to be removed from
    /// there.
    fn emptied(
        &self,
        parent: BorrowedFd<'_>,
        name: &OsStr,
        depth: usize,
        moved: &mut u64,
    ) -> Result<(), Errno> {
        if Instant::now() >= self.until {
            return Err(Errno::ETIMEDOUT);
        }
        match unlinkat(parent, name, UnlinkatFlags::NoRemoveDir) {
            Err(Errno::EPERM | Errno::EISDIR) => {}
            done => return done,
        }
        if depth >= DEEPEST {
            // Moved to another folder, a folder's `..` changes: macOS
            // wants it writable.
            drop(to_empty(parent, name)?);
            for _ in 0..8 {
                *moved += 1;
                let up = OsString::from(format!(".forge-deep-{:x}-{moved}", (self.nonce)()));
                match renameat(parent, name, self.top, up.as_os_str()) {
                    // Taken, by a folder (`EEXIST`, `ENOTEMPTY`) or by a
                    // file or link (`ENOTDIR`): another.
                    Err(Errno::EEXIST | Errno::ENOTEMPTY | Errno::ENOTDIR) => {}
                    done => return done,
                }
            }
            return Err(Errno::EEXIST);
        }
        let folder = to_empty(parent, name)?;
        loop {
            let names = names(folder.as_fd(), CHUNK)?;
            if names.is_empty() {
                break;
            }
            for (inside, _) in names {
                self.emptied(folder.as_fd(), &inside, depth + 1, moved)?;
            }
        }
        unlinkat(parent, name, UnlinkatFlags::RemoveDir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Remove what's at `path`, an absolute one with no `.` or `..`, reached
    /// as [`folder`] reaches it.
    fn remove_at(path: &Path) -> Result<(), Errno> {
        let (Some(above), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(Errno::EINVAL);
        };
        remove(folder(above)?.as_fd(), name)
    }

    /// Nothing outside is reached through a link on the way, or inside.
    #[test]
    fn a_link_isnt_followed() {
        let dir = tempfile::tempdir().expect("a folder");
        let base = dir.path().canonicalize().expect("its real path");
        forge_testkit::write(&base, "outside/kept.txt", "x");
        forge_testkit::write(&base, "gone/a/b.txt", "x");
        std::os::unix::fs::symlink(base.join("outside"), base.join("gone/a/link")).unwrap();
        std::os::unix::fs::symlink(base.join("outside"), base.join("through")).unwrap();
        assert_eq!(folder(&base.join("through")).unwrap_err(), Errno::ENOTDIR);
        assert_eq!(
            folder(&base.join("gone/../outside")).unwrap_err(),
            Errno::EINVAL
        );
        let top = folder(&base).expect("opened");
        remove(top.as_fd(), OsStr::new("gone")).expect("removed");
        assert!(!base.join("gone").exists());
        assert!(base.join("outside/kept.txt").exists());
        remove(top.as_fd(), OsStr::new("through")).expect("removed");
        assert!(base.join("outside/kept.txt").exists());
        assert_eq!(
            read(top.as_fd(), OsStr::new("through")).unwrap_err(),
            Errno::ENOENT
        );
    }

    /// One file goes: a link in its place goes itself, a folder stays, and
    /// a link on the way there leads to no file.
    #[test]
    fn a_file_is_removed_where_it_is_and_nothing_a_link_leads_to() {
        let dir = tempfile::tempdir().expect("a folder");
        let base = dir.path().canonicalize().expect("its real path");
        forge_testkit::write(&base, "outside/kept.txt", "x");
        forge_testkit::write(&base, "in/a.txt", "x");
        forge_testkit::write(&base, "in/folder/b.txt", "x");
        std::os::unix::fs::symlink(base.join("outside"), base.join("through")).unwrap();
        std::os::unix::fs::symlink(base.join("outside/kept.txt"), base.join("in/link")).unwrap();

        remove_file_at(&base.join("in/a.txt")).expect("removed");
        assert!(!base.join("in/a.txt").exists());
        remove_file_at(&base.join("in/link")).expect("the link itself");
        base.join("in/link").symlink_metadata().expect_err("gone");
        assert_eq!(
            remove_file_at(&base.join("through/kept.txt")).unwrap_err(),
            Errno::ENOTDIR
        );
        assert!(base.join("outside/kept.txt").exists());
        assert_eq!(
            remove_file_at(&base.join("in/folder")).unwrap_err(),
            Errno::EPERM
        );
        assert!(base.join("in/folder/b.txt").exists());
        assert_eq!(
            remove_file_at(&base.join("in/../outside/kept.txt")).unwrap_err(),
            Errno::EINVAL
        );
        assert_eq!(remove_file_at(Path::new("/")).unwrap_err(), Errno::EINVAL);
        assert_eq!(
            remove_file_at(&base.join("in/a.txt")).unwrap_err(),
            Errno::ENOENT
        );
    }

    /// A folder a command made unreadable, or one it may not change, is
    /// removed all the same; a folder outside a link in it leads to keeps
    /// its mode.
    #[test]
    fn a_folder_left_unwritable_or_unreadable_is_removed() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("a folder");
        let base = dir.path().canonicalize().expect("its real path");
        forge_testkit::write(&base, "outside/kept.txt", "x");
        forge_testkit::write(&base, "gone/shut/a.txt", "x");
        forge_testkit::write(&base, "gone/fixed/deep/b.txt", "x");
        // Moved up from so deep, as it can't be removed from there.
        let deep: Vec<String> = (1..=DEEPEST).map(|n| format!("d{n}")).collect();
        let deep = format!("gone/{}", deep.join("/"));
        forge_testkit::write(&base, &format!("{deep}/c.txt"), "x");
        std::os::unix::fs::symlink(base.join("outside"), base.join("gone/link")).unwrap();
        let mode = |at: &str, mode| {
            let set = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(base.join(at), set).expect("a mode");
        };
        mode("outside", 0o555);
        mode("gone/shut", 0o000);
        mode("gone/fixed/deep", 0o555);
        mode(&deep, 0o555);
        mode("gone/fixed", 0o555);
        mode("gone", 0o500);
        remove_at(&base.join("gone")).expect("removed");
        assert!(!base.join("gone").exists());
        let outside = std::fs::metadata(base.join("outside")).expect("there");
        assert_eq!(outside.permissions().mode() & 0o777, 0o555, "as it was");
        mode("outside", 0o755);
    }

    /// A folder moved up to the top one takes a name nothing else has
    /// there: one a bot took, with a link, a file or a folder, is passed
    /// over, and nothing a link leads to is touched. Each name has its own
    /// nonce: a bot that saw the first and took every name after it under
    /// that one doesn't stop the removal.
    #[test]
    fn a_name_a_bot_took_doesnt_stop_a_removal() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static DRAWN: AtomicU64 = AtomicU64::new(0x2a);
        let dir = tempfile::tempdir().expect("a folder");
        let base = dir.path().canonicalize().expect("its real path");
        let taken = |nonce, n| format!("top/.forge-deep-{nonce:x}-{n}");
        forge_testkit::write(&base, "outside/kept.txt", "x");
        forge_testkit::write(&base, "top/a/deep/c.txt", "x");
        std::os::unix::fs::symlink(base.join("outside"), base.join(taken(0x2a, 1))).unwrap();
        // Every name after the first, under its nonce.
        for n in 2..=8 {
            forge_testkit::write(&base, &taken(0x2a, n), "x");
        }
        // The next two, under theirs: by a file and by a folder.
        forge_testkit::write(&base, &taken(0x2b, 2), "x");
        forge_testkit::write(&base, &format!("{}/full.txt", taken(0x2c, 3)), "x");
        let top = folder(&base.join("top")).expect("opened");
        let way = Way {
            top: top.as_fd(),
            until: Instant::now() + LONGEST,
            nonce: || DRAWN.fetch_add(1, Ordering::Relaxed),
        };
        let parent = folder(&base.join("top/a")).expect("opened");
        let mut moved = 0;
        way.emptied(parent.as_fd(), OsStr::new("deep"), DEEPEST, &mut moved)
            .expect("moved up");
        assert!(base.join(taken(0x2d, 4)).join("c.txt").exists());
        assert!(base.join("outside/kept.txt").exists());
        assert_ne!(nonce(), nonce(), "a new one each time");
    }

    /// No program Forge starts is given a folder it opened.
    #[test]
    fn a_folder_opened_reaches_no_program() {
        use nix::fcntl::{FcntlArg, FdFlag, fcntl};
        let dir = tempfile::tempdir().expect("a folder");
        let base = dir.path().canonicalize().expect("its real path");
        for opened in [made(&base, Path::new("a/b")), folder(&base)] {
            let flags = fcntl(opened.expect("opened"), FcntlArg::F_GETFD);
            let flags = FdFlag::from_bits_retain(flags.expect("its flags"));
            assert!(flags.contains(FdFlag::FD_CLOEXEC));
        }
    }

    /// A folder on the way that you may not list is gone through all the
    /// same, and what's below it listed and removed.
    #[test]
    fn a_way_that_cant_be_listed_is_gone_through() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("a folder");
        let base = dir.path().canonicalize().expect("its real path");
        forge_testkit::write(&base, "shut/in/gone/a.txt", "x");
        let mode = |mode| {
            let set = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(base.join("shut"), set).expect("a mode");
        };
        mode(0o300);
        let listed = folder(&base.join("shut/in")).and_then(|at| names(at.as_fd(), 9));
        let removed = remove_at(&base.join("shut/in/gone"));
        mode(0o700);
        let listed: Vec<_> = listed.expect("listed").into_iter().map(|n| n.0).collect();
        assert_eq!(listed, ["gone"]);
        assert_eq!(removed, Ok(()));
        assert!(!base.join("shut/in/gone").exists());
    }

    /// A path with a link above what it names removes nothing.
    #[test]
    fn nothing_is_removed_through_a_link_above() {
        let dir = tempfile::tempdir().expect("a folder");
        let base = dir.path().canonicalize().expect("its real path");
        forge_testkit::write(&base, "victim/run/deep/kept", "x");
        std::os::unix::fs::symlink(base.join("victim"), base.join("a")).unwrap();
        assert_eq!(remove_at(&base.join("a/run")), Err(Errno::ENOTDIR));
        // The link further up, where a folder is only gone through.
        let further = remove_at(&base.join("a/run/deep"));
        assert!(matches!(further, Err(Errno::ENOTDIR | Errno::ELOOP)));
        assert!(base.join("victim/run/deep/kept").exists());
        remove_at(&base.join("victim/run")).expect("removed");
        assert!(!base.join("victim/run").exists());
    }

    /// A folder something keeps adding to isn't emptied forever: Forge
    /// stops when its time is up.
    #[test]
    fn a_folder_kept_full_is_given_up() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let dir = tempfile::tempdir().expect("a folder");
        let base = dir.path().canonicalize().expect("its real path");
        forge_testkit::write(&base, "gone/a", "x");
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let writers: Vec<_> = (0..4)
            .map(|w| {
                let (stop, adding) = (std::sync::Arc::clone(&stop), base.join("gone"));
                std::thread::spawn(move || {
                    for n in 0u64.. {
                        if stop.load(Ordering::Relaxed) {
                            break;
                        }
                        let _ = std::fs::write(adding.join(format!("{w}-{n}")), "x");
                    }
                })
            })
            .collect();
        let (told, heard) = std::sync::mpsc::channel();
        let at = base.clone();
        std::thread::spawn(move || {
            let top = folder(&at).expect("opened");
            let longest = Duration::from_secs(1);
            let _ = told.send(removed_by(top.as_fd(), OsStr::new("gone"), longest));
        });
        let ended = heard.recv_timeout(Duration::from_secs(5));
        stop.store(true, Ordering::Relaxed);
        for writer in writers {
            writer.join().expect("stopped");
        }
        let _done_or_given_up = ended.expect("it gave up in time");
    }

    /// A removal's time starts when it goes, not while it waits its turn
    /// behind others.
    #[test]
    fn waiting_its_turn_takes_none_of_its_time() {
        let dir = tempfile::tempdir().expect("a folder");
        let base = dir.path().canonicalize().expect("its real path");
        forge_testkit::write(&base, "gone/a", "x");
        let (held, holding) = std::sync::mpsc::channel::<()>();
        let holders: Vec<_> = (0..AT_ONCE)
            .map(|_| {
                let held = held.clone();
                std::thread::spawn(move || {
                    let _going = Going::start();
                    held.send(()).expect("told");
                    std::thread::sleep(Duration::from_millis(1500));
                })
            })
            .collect();
        for _ in 0..AT_ONCE {
            holding.recv().expect("held");
        }
        let top = folder(&base).expect("opened");
        let removed = removed_by(top.as_fd(), OsStr::new("gone"), Duration::from_secs(1));
        for holder in holders {
            holder.join().expect("done");
        }
        assert_eq!(removed, Ok(()));
    }

    /// A tree deeper than Forge opens at once is removed all the same.
    #[test]
    fn a_deep_tree_is_removed() {
        let dir = tempfile::tempdir().expect("a folder");
        let base = dir.path().canonicalize().expect("its real path");
        // Each folder made in the one above, a path too long to name.
        let mut at = folder(&base).expect("opened");
        let mut name = OsStr::new("gone");
        for _ in 0..(DEEPEST * 64 + 3) {
            nix::sys::stat::mkdirat(at.as_fd(), name, Mode::S_IRWXU).expect("made");
            at = inner(at.as_fd(), name).expect("opened");
            name = OsStr::new("d");
        }
        let top = folder(&base).expect("opened");
        remove(top.as_fd(), OsStr::new("gone")).expect("removed");
        assert!(!base.join("gone").exists());
    }
}
