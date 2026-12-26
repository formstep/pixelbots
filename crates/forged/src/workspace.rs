//! Where a run may touch files, checked on disk (spec §7.1, §8.6).
//!
//! A run works in one folder: your checkout for interactive runs, a worktree
//! of its own, made by Forge, for automated and workflow runs. Every path a
//! bot names is opened first and then checked by where the kernel says the
//! open file really is, so case tricks, symlinks and ignorable Unicode can't
//! get past the rules:
//!
//! - nothing outside the workspace,
//! - nothing inside `.git` at any depth,
//! - nothing inside the factory repository (it's a privilege boundary; bots
//!   change factory files only through proposals),
//! - nothing inside Forge's own data folder, where your personal grants,
//!   databases and logs live (a project linked at your home folder must not
//!   let a bot grant itself permissions), but for the run's own worktree.
//!
//! This module decides which paths are allowed. Reading, writing and the
//! stale-write check are the file tools' job.

use crate::platform::sandbox::{Folders, Sandbox, walled};
use crate::platform::{beneath, realpath};
use nix::errno::Errno;
use nix::unistd::{UnlinkatFlags, unlinkat};
use std::fs::File;
use std::io;
use std::os::fd::AsFd;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum PathError {
    #[error("`{0}` is outside the workspace")]
    Outside(String),
    #[error("`{0}` is inside .git; bots never touch git's own files")]
    Git(String),
    #[error(
        "`{0}` would make its folder a repository git, run there, reads the settings of; \
         bots write no file named HEAD"
    )]
    Head(String),
    #[error("`{0}` is in the factory repository; change factory files with a proposal")]
    Factory(String),
    #[error("`{0}` is in Forge's own data folder; bots never touch it")]
    ForgeData(String),
    #[error(
        "`{0}` isn't a usable path: use one without `..`; a relative path starts at the top of \
         the workspace, or in a command at the folder it runs in, and an absolute path inside \
         the workspace works from anywhere"
    )]
    Invalid(String),
    #[error("`{0}` is a symlink; name the file it points to")]
    Symlink(String),
    #[error("`{0}` is a folder")]
    Folder(String),
    #[error("`{0}` isn't a file or a folder (a pipe or a device); bots use plain files")]
    NotPlain(String),
    #[error("`{0}`: {1}")]
    Io(String, io::Error),
}

/// A file opened for writing, not yet changed.
#[derive(Debug)]
pub struct Opened {
    pub file: File,
    /// Where the file really is.
    pub real: PathBuf,
    /// Whether opening it created it.
    pub created: bool,
}

#[derive(Debug, Clone)]
pub struct Workspace {
    /// Real path of the workspace folder.
    root: PathBuf,
    /// Where a relative path starts: `root`, or the folder in it that a
    /// command runs in ([`Workspace::starting_at`]).
    start: PathBuf,
    /// Real path of the factory checkout, which bots may never touch.
    factory: PathBuf,
    /// Real path of the daemon's data folder, which bots may never touch.
    forge_data: PathBuf,
    kind: Kind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A folder of yours.
    Yours,
    /// A worktree in the data folder, made for this run: nothing else
    /// there is in its root.
    Worktree,
}

impl Workspace {
    /// A workspace at `root`, guarding the factory checkout at `factory` and
    /// the daemon's data folder at `forge_data`.
    pub fn new(root: &Path, factory: &Path, forge_data: &Path) -> io::Result<Self> {
        let root = real_dir(root)?;
        Ok(Self {
            start: root.clone(),
            root,
            factory: real_dir(factory)?,
            forge_data: real_dir(forge_data)?,
            kind: Kind::Yours,
        })
    }

    /// The workspace of a run whose worktree Forge made at `root`, right in
    /// `worktrees`, where it makes them. Anything else in the data folder,
    /// another run's worktree too, is as far off as from anywhere.
    pub fn worktree(
        root: &Path,
        worktrees: &Path,
        factory: &Path,
        forge_data: &Path,
    ) -> io::Result<Self> {
        let made = Self {
            kind: Kind::Worktree,
            ..Self::new(root, factory, forge_data)?
        };
        if made.root.parent() != Some(real_dir(worktrees)?.as_path()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "it isn't a worktree Forge made",
            ));
        }
        Ok(made)
    }

    /// This workspace for the files a command running in `folder` names, as
    /// its redirects do: a relative path starts there, as in a shell. What
    /// may be touched stays the same, and so does what a path is shown
    /// relative to.
    #[must_use]
    pub fn starting_at(&self, folder: &Path) -> Self {
        Self {
            start: folder.to_path_buf(),
            ..self.clone()
        }
    }

    /// The real path of the workspace folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// What the workspace folder is, if it's somewhere bots may never
    /// touch, so that every path in it would be refused.
    pub fn off_limits(&self) -> Option<&'static str> {
        if self.root.starts_with(&self.factory) {
            Some("the factory's own folder")
        } else if self.kind == Kind::Yours && self.root.starts_with(&self.forge_data) {
            Some("Forge's data folder")
        } else {
            None
        }
    }

    /// The sandbox of commands that run here (spec §8.6). `projects` are the
    /// folders of yours Forge knows, which stay as they are unless this is
    /// one.
    pub fn sandbox(&self, projects: &[PathBuf]) -> Result<Sandbox, String> {
        let mut yours = Vec::new();
        let mut repositories = Vec::new();
        for at in projects {
            match real_dir(at) {
                Ok(real) => {
                    repositories.extend(repository_of(&real));
                    yours.push(real);
                }
                // One that isn't there has nothing in it to keep.
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                    ) => {}
                // One that can't be read the sandbox can't keep as it is.
                Err(e) => {
                    return Err(format!(
                        "your project folder `{}` can't be read: {e}",
                        at.display()
                    ));
                }
            }
        }
        if self.kind == Kind::Worktree {
            // Its refs, objects and hooks are your repository's.
            repositories.extend(walled::repository(&self.root));
        }
        // What git writes in the run's own `.git` the sandbox decides.
        repositories.retain(|at| !at.starts_with(&self.root));
        yours.extend(repositories);
        yours.push(self.factory.clone());
        Sandbox::new(&Folders {
            work: &self.root,
            yours: &yours,
            forge: &self.forge_data,
            made: self.kind == Kind::Worktree,
        })
    }

    /// Open an existing file or folder for reading.
    pub fn open_read(&self, given: &str) -> Result<(File, PathBuf), PathError> {
        let path = self.join(given)?;
        let file = realpath::open_read(&path).map_err(|e| open_error(given, e))?;
        let real = realpath::of(&file).map_err(|e| PathError::Io(given.into(), e))?;
        self.check(&real, given)?;
        Ok((file, real))
    }

    /// Open a file for reading and writing, creating it and its folders if
    /// needed. Nothing is truncated: the caller checks what the file holds
    /// before changing it. A file this call created is removed again if its
    /// real path is refused.
    ///
    /// The folders, the file and its removal are reached from the workspace
    /// a folder at a time, through no link: a process a command left running
    /// may swap one on the way at any moment, and nothing is to be made, or
    /// removed, where it leads.
    pub fn open_write(&self, given: &str) -> Result<Opened, PathError> {
        let path = self.join(given)?;
        // A folder with a `HEAD` is a repository to git, as the sandbox
        // knows (`platform::sandbox`): this tool writes outside it.
        if path.file_name().is_some_and(is_head) {
            return Err(PathError::Head(given.into()));
        }
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(PathError::Invalid(given.into()));
        };
        let failed = |e: Errno| open_error(given, e.into());
        // Said to be a folder, and not made as a file.
        if given.ends_with('/') || given.ends_with("/.") {
            return Err(failed(Errno::EISDIR));
        }
        let parent = self.parent(parent, given)?;
        let inside = parent.strip_prefix(&self.root).unwrap_or(&parent);
        let folder = beneath::made(&self.root, inside).map_err(failed)?;
        let opened = realpath::open_rw_in(folder.as_fd(), name);
        let (file, created) = opened.map_err(|e| open_error(given, e))?;
        let real = realpath::of(&file).map_err(|e| PathError::Io(given.into(), e))?;
        if let Err(refused) = self.check(&real, given) {
            if created {
                // We made it a moment ago; leave nothing behind.
                let _ = unlinkat(folder.as_fd(), name, UnlinkatFlags::NoRemoveDir);
            }
            return Err(refused);
        }
        Ok(Opened {
            file,
            real,
            created,
        })
    }

    /// Open a file that's there to change it in place: checked like a
    /// write, and nothing is made, neither the file nor its folders.
    pub fn open_existing(&self, given: &str) -> Result<(File, PathBuf), PathError> {
        let path = self.join(given)?;
        let file = realpath::open_existing_rw(&path).map_err(|e| open_error(given, e))?;
        let real = realpath::of(&file).map_err(|e| PathError::Io(given.into(), e))?;
        self.check(&real, given)?;
        Ok((file, real))
    }

    /// Open an existing file to delete it: checked like a read, and it must
    /// be a file, not a folder.
    pub fn open_deletable(&self, given: &str) -> Result<(File, PathBuf), PathError> {
        let (file, real) = self.open_read(given)?;
        let meta = file
            .metadata()
            .map_err(|e| PathError::Io(given.into(), e))?;
        if meta.is_dir() {
            return Err(PathError::Folder(given.into()));
        }
        Ok((file, real))
    }

    /// A path for a redirect or a command argument that may not exist yet:
    /// the nearest existing ancestor is resolved and checked, and the rest
    /// must be plain names.
    pub fn resolve_new(&self, given: &str) -> Result<PathBuf, PathError> {
        self.resolve(&self.join(given)?, given)
    }

    /// Where `path`, `given` joined, is or will be (see `resolve_new`).
    fn resolve(&self, path: &Path, given: &str) -> Result<PathBuf, PathError> {
        let mut existing = path;
        let mut rest = Vec::new();
        while existing.symlink_metadata().is_err() {
            let name = existing
                .file_name()
                .ok_or_else(|| PathError::Invalid(given.into()))?;
            rest.push(name.to_os_string());
            existing = existing
                .parent()
                .ok_or_else(|| PathError::Invalid(given.into()))?;
        }
        let mut real = real_dir(existing).map_err(|e| PathError::Io(given.into(), e))?;
        for name in rest.into_iter().rev() {
            real.push(name);
        }
        self.check(&real, given)?;
        Ok(real)
    }

    /// The path relative to the workspace, for showing to the bot.
    pub fn relative(&self, real: &Path) -> String {
        real.strip_prefix(&self.root)
            .unwrap_or(real)
            .to_string_lossy()
            .into_owned()
    }

    /// Whether a real path is one a bot may touch.
    pub fn check(&self, real: &Path, shown: &str) -> Result<(), PathError> {
        if !real.starts_with(&self.root) {
            return Err(PathError::Outside(shown.into()));
        }
        if real.starts_with(&self.factory) {
            return Err(PathError::Factory(shown.into()));
        }
        if self.kind == Kind::Yours && real.starts_with(&self.forge_data) {
            return Err(PathError::ForgeData(shown.into()));
        }
        let inside = real.strip_prefix(&self.root).unwrap_or(real);
        if inside.components().any(|c| is_git(c.as_os_str())) {
            return Err(PathError::Git(shown.into()));
        }
        Ok(())
    }

    /// The path meant by `given`: joined to where relative paths start.
    /// Absolute paths are taken as they are. Either must then turn out to be
    /// inside; `..` is refused outright.
    fn join(&self, given: &str) -> Result<PathBuf, PathError> {
        let path = Path::new(given);
        if given.is_empty() || given.contains('\0') {
            return Err(PathError::Invalid(given.into()));
        }
        if path.components().any(|c| matches!(c, Component::ParentDir)) {
            return Err(PathError::Invalid(given.into()));
        }
        if path.components().any(|c| is_git(c.as_os_str())) {
            return Err(PathError::Git(given.into()));
        }
        Ok(if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.start.join(path)
        })
    }

    /// Where the folder `parent` of a file to be written really is, or will
    /// be: checked, and nothing is made.
    fn parent(&self, parent: &Path, given: &str) -> Result<PathBuf, PathError> {
        if !parent.is_dir() {
            return self.resolve(parent, given);
        }
        let real = real_dir(parent).map_err(|e| PathError::Io(given.into(), e))?;
        self.check(&real, given)?;
        Ok(real)
    }
}

/// The repository whose work tree holds the folder `at`, a project or a
/// part of one: its top and its git folders, all yours, wherever they are
/// (a temporary folder the sandbox could otherwise write). A hook or a ref
/// written there would run, or move, outside the sandbox.
fn repository_of(at: &Path) -> Vec<PathBuf> {
    let has_git = |top: &&Path| top.join(".git").symlink_metadata().is_ok();
    let Some(top) = at.ancestors().find(has_git) else {
        return Vec::new();
    };
    std::iter::once(top.to_path_buf())
        .chain(walled::repository(top))
        .collect()
}

/// Where an existing path really is, as the kernel names it (with the case
/// stored on disk, which a path string may not have).
fn real_dir(path: &Path) -> io::Result<PathBuf> {
    realpath::of(&realpath::open_read(&path.canonicalize()?)?)
}

fn open_error(given: &str, e: io::Error) -> PathError {
    // O_NOFOLLOW on a symlink fails with ELOOP.
    if e.raw_os_error() == Some(nix::errno::Errno::ELOOP as i32) {
        PathError::Symlink(given.into())
    } else if e.kind() == io::ErrorKind::InvalidInput {
        PathError::NotPlain(given.into())
    } else {
        PathError::Io(given.into(), e)
    }
}

/// `.git` in any case, ignoring characters some file systems ignore in names.
fn is_git(name: &std::ffi::OsStr) -> bool {
    let name: String = name
        .to_string_lossy()
        .chars()
        .filter(|c| !is_ignorable(*c))
        .collect();
    name.eq_ignore_ascii_case(".git")
}

/// `HEAD` in any case, ignoring what [`is_git`] ignores.
fn is_head(name: &std::ffi::OsStr) -> bool {
    let name: String = name
        .to_string_lossy()
        .chars()
        .filter(|c| !is_ignorable(*c))
        .collect();
    name.eq_ignore_ascii_case("HEAD")
}

/// Zero-width and direction marks: invisible, and dropped by some file systems.
fn is_ignorable(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{FEFF}')
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    struct Fixture {
        _dir: tempfile::TempDir,
        root: PathBuf,
        ws: Workspace,
    }

    /// A project of yours that isn't there is left out of the sandbox; one
    /// that can't be read, as a folder locked above it leaves it, refuses
    /// the sandbox: it would no longer be kept as it is. The sandbox is
    /// the Mac's.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_project_that_cant_be_read_refuses_the_sandbox() {
        use std::os::unix::fs::PermissionsExt;
        let f = fixture();
        let base = f.root.parent().expect("its folder").to_path_buf();
        let (gone, locked) = (base.join("gone/project"), base.join("locked/project"));
        std::fs::create_dir_all(&locked).unwrap();
        f.ws.sandbox(&[gone]).expect("a sandbox without it");
        let mode =
            |m| std::fs::set_permissions(base.join("locked"), std::fs::Permissions::from_mode(m));
        mode(0o000).unwrap();
        let refused = f.ws.sandbox(std::slice::from_ref(&locked));
        mode(0o755).unwrap();
        let Err(why) = refused else {
            panic!("a sandbox that doesn't keep it");
        };
        assert!(why.contains("can't be read"), "{why}");
    }

    /// A project with a `.git`, the factory inside it at `factory/` (as
    /// forge-dev is inside the Forge repo), Forge's data inside it at
    /// `forge-data/` (as when your home folder is linked), and a folder
    /// outside it.
    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        let root = base.join("project");
        for d in [
            "project/.git",
            "project/src",
            "project/factory",
            "project/forge-data/factories/acme",
            "outside",
        ] {
            std::fs::create_dir_all(base.join(d)).unwrap();
        }
        std::fs::write(root.join("src/lib.rs"), "fn a() {}").unwrap();
        std::fs::write(root.join(".git/config"), "[core]").unwrap();
        std::fs::write(root.join("factory/forge.toml"), "[factory]").unwrap();
        std::fs::write(root.join("forge-data/factories/acme/local.toml"), "").unwrap();
        std::fs::write(base.join("outside/secret.txt"), "s").unwrap();
        let ws = Workspace::new(&root, &root.join("factory"), &root.join("forge-data")).unwrap();
        Fixture {
            _dir: dir,
            root,
            ws,
        }
    }

    #[test]
    fn reads_and_writes_inside_the_workspace() {
        let f = fixture();
        let (_, real) = f.ws.open_read("src/lib.rs").unwrap();
        assert_eq!(real, f.root.join("src/lib.rs"));
        let mut opened = f.ws.open_write("src/new/deep.rs").unwrap();
        assert!(opened.created);
        opened.file.write_all(b"x").unwrap();
        assert_eq!(opened.real, f.root.join("src/new/deep.rs"));
        assert_eq!(f.ws.relative(&opened.real), "src/new/deep.rs");
        assert!(!f.ws.open_write("src/lib.rs").unwrap().created);
    }

    /// A worktree is in Forge's data folder, where nothing else is the
    /// run's: your grants, the database, another run's worktree.
    #[test]
    fn a_runs_worktree_is_all_it_reaches_of_forges_data() {
        let f = fixture();
        let data = f.root.join("forge-data");
        let worktrees = data.join("factories/acme/worktrees");
        for run in ["r1", "r2"] {
            std::fs::create_dir_all(worktrees.join(run)).unwrap();
            std::fs::write(worktrees.join(run).join("a.rs"), "fn a() {}").unwrap();
        }
        std::fs::write(worktrees.join("r1/.git"), "gitdir: elsewhere").unwrap();
        let (local, others) = (
            data.join("factories/acme/local.toml"),
            worktrees.join("r2/a.rs"),
        );
        std::os::unix::fs::symlink(&local, worktrees.join("r1/mine")).unwrap();
        let made = |at: &Path| Workspace::worktree(at, &worktrees, &f.root.join("factory"), &data);
        let ws = made(&worktrees.join("r1")).unwrap();
        assert_eq!(ws.off_limits(), None);
        ws.open_read("a.rs").expect("its own");
        assert!(ws.open_write("b.rs").expect("a new one").created);
        for refused in [&local, &others, &f.root.join("src/lib.rs")] {
            let refused = refused.to_str().unwrap();
            assert!(
                matches!(ws.open_read(refused), Err(PathError::Outside(_))),
                "{refused}"
            );
        }
        assert!(matches!(
            ws.open_read("mine"),
            Err(PathError::Outside(_) | PathError::Symlink(_))
        ));
        assert!(matches!(ws.open_read(".git"), Err(PathError::Git(_))));

        for elsewhere in [
            &data,
            &data.join("factories/acme"),
            &worktrees,
            &worktrees.join("r1/sub"),
            &f.root,
        ] {
            std::fs::create_dir_all(elsewhere).unwrap();
            made(elsewhere).expect_err(&elsewhere.display().to_string());
        }
        let linked = Workspace::new(&worktrees.join("r1"), &f.root.join("factory"), &data).unwrap();
        assert!(linked.off_limits().is_some(), "not as a project");
        assert!(matches!(
            linked.open_read("a.rs"),
            Err(PathError::ForgeData(_))
        ));
    }

    #[test]
    fn refuses_a_pipe_without_waiting_on_it() {
        let f = fixture();
        nix::unistd::mkfifo(&f.root.join("out.pipe"), nix::sys::stat::Mode::S_IRWXU).unwrap();
        assert!(matches!(
            f.ws.open_read("out.pipe"),
            Err(PathError::NotPlain(_))
        ));
        assert!(matches!(
            f.ws.open_write("out.pipe"),
            Err(PathError::NotPlain(_))
        ));
    }

    /// A file named `HEAD` beside a `config`, `objects` and `refs` is a
    /// repository git obeys: no file of that name is written, in any case.
    #[test]
    fn refuses_to_write_a_head() {
        let f = fixture();
        std::fs::create_dir_all(f.root.join("web")).unwrap();
        std::fs::write(f.root.join("web/head"), "x").unwrap();
        for rel in ["x/HEAD", "x/head", "Head", "web/head", "x/HE\u{200B}AD"] {
            assert!(
                matches!(f.ws.open_write(rel), Err(PathError::Head(_))),
                "{rel}"
            );
        }
        assert!(!f.root.join("x").exists());
        f.ws.open_read("web/head").expect("read, it may be");
        f.ws.open_write("x/HEADER.md").expect("not a HEAD");
        f.ws.open_write("src/Head/index.js")
            .expect("a folder named Head");
    }

    #[test]
    fn refuses_git_in_any_case_at_any_depth() {
        let f = fixture();
        std::fs::create_dir_all(f.root.join("vendor/lib/.git")).unwrap();
        for rel in [
            ".git/config",
            ".GIT/config",
            ".Git/HEAD",
            "vendor/lib/.git/x",
            ".git",
        ] {
            assert!(
                matches!(f.ws.open_read(rel), Err(PathError::Git(_))),
                "{rel}"
            );
            assert!(
                matches!(f.ws.open_write(rel), Err(PathError::Git(_))),
                "{rel}"
            );
        }
        assert!(matches!(
            f.ws.open_write(".g\u{200B}it/config"),
            Err(PathError::Git(_))
        ));
        assert_eq!(
            std::fs::read_to_string(f.root.join(".git/config")).unwrap(),
            "[core]"
        );
    }

    #[test]
    fn refuses_paths_outside_and_parent_components() {
        let f = fixture();
        let outside = f.root.parent().unwrap().join("outside/secret.txt");
        assert!(matches!(
            f.ws.open_read(&outside.to_string_lossy()),
            Err(PathError::Outside(_))
        ));
        assert!(matches!(
            f.ws.open_read("../outside/secret.txt"),
            Err(PathError::Invalid(_))
        ));
        assert!(matches!(
            f.ws.open_write("/etc/passwd"),
            Err(PathError::Outside(_))
        ));
        f.ws.open_read("").unwrap_err();
    }

    #[test]
    fn refuses_symlinks_that_leave_the_workspace() {
        let f = fixture();
        let outside = f.root.parent().unwrap().join("outside");
        std::os::unix::fs::symlink(&outside, f.root.join("escape")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), f.root.join("s.txt")).unwrap();
        assert!(matches!(
            f.ws.open_read("escape/secret.txt"),
            Err(PathError::Outside(_))
        ));
        assert!(matches!(
            f.ws.open_write("escape/new.txt"),
            Err(PathError::Outside(_))
        ));
        assert!(!outside.join("new.txt").exists(), "nothing is left behind");
        assert!(matches!(
            f.ws.open_read("s.txt"),
            Err(PathError::Symlink(_))
        ));
        assert!(matches!(
            f.ws.open_write("s.txt"),
            Err(PathError::Symlink(_))
        ));
        assert_eq!(
            std::fs::read_to_string(outside.join("secret.txt")).unwrap(),
            "s"
        );
    }

    /// A process a command left running swaps a folder for a link to one
    /// outside, over and over, while files are written there: nothing is
    /// made outside, and a file that's there isn't removed, taken for one
    /// that was just made.
    #[test]
    fn a_folder_swapped_for_a_link_leads_no_write_outside() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let f = fixture();
        let outside = f.root.parent().unwrap().join("outside");
        let dir = f.root.join("dir");
        let there = || {
            let names = std::fs::read_dir(&outside).unwrap();
            let names = names.map(|entry| entry.unwrap().file_name());
            names.collect::<Vec<_>>()
        };
        let stop = AtomicBool::new(false);
        std::thread::scope(|threads| {
            threads.spawn(|| {
                // Each fails where a write got there first.
                for n in 0.. {
                    let _ = std::fs::create_dir(&dir);
                    let _ = std::fs::rename(&dir, f.root.join(format!("was{n}")));
                    let _ = std::os::unix::fs::symlink(&outside, &dir);
                    let _ = std::fs::remove_file(&dir);
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                }
            });
            for n in 0..2000 {
                for name in ["secret.txt", &format!("new{n}"), &format!("in{n}/new")] {
                    let _ = f.ws.open_write(&format!("dir/{name}"));
                }
                if there() != ["secret.txt"] {
                    break;
                }
            }
            stop.store(true, Ordering::Relaxed);
        });
        assert_eq!(there(), ["secret.txt"]);
    }

    /// A path that says it's a folder makes no file of that name.
    #[test]
    fn a_path_of_a_folder_makes_no_file() {
        let f = fixture();
        for given in ["new/", "new/.", "src/", "src/."] {
            let refused = f.ws.open_write(given).unwrap_err();
            assert!(matches!(refused, PathError::Io(..)), "{given}: {refused}");
        }
        assert!(!f.root.join("new").exists());
    }

    #[test]
    fn refuses_the_factory_checkout() {
        let f = fixture();
        assert!(matches!(
            f.ws.open_read("factory/forge.toml"),
            Err(PathError::Factory(_))
        ));
        assert!(matches!(
            f.ws.open_write("factory/bots/x/bot.toml"),
            Err(PathError::Factory(_))
        ));
        assert!(matches!(
            f.ws.resolve_new("factory/new.toml"),
            Err(PathError::Factory(_))
        ));
        assert!(!f.root.join("factory/bots").exists());
    }

    /// What a file just made really is tells whether it's refused: it's
    /// taken away again. Here the factory's folder is gone, and the file
    /// has its name.
    #[test]
    fn a_new_file_that_turns_out_refused_is_removed() {
        let f = fixture();
        std::fs::remove_dir_all(f.root.join("factory")).unwrap();
        let refused = f.ws.open_write("factory").unwrap_err();
        assert!(matches!(refused, PathError::Factory(_)), "{refused}");
        assert!(!f.root.join("factory").exists());
    }

    /// A folder on the way that may be gone through, but not listed, is no
    /// reason to refuse a write; nor is the workspace's own.
    #[test]
    fn a_file_is_written_below_a_folder_that_cant_be_listed() {
        use std::os::unix::fs::PermissionsExt;
        let f = fixture();
        let shut = f.root.join("shut");
        std::fs::create_dir_all(shut.join("in")).unwrap();
        let mode = |mode| {
            for at in [&shut, &f.root] {
                std::fs::set_permissions(at, std::fs::Permissions::from_mode(mode)).unwrap();
            }
        };
        mode(0o300);
        let opened = ["shut/in/b.txt", "shut/in/new/c.txt"].map(|given| {
            let opened = f.ws.open_write(given);
            opened
                .map(|opened| opened.created)
                .map_err(|e| e.to_string())
        });
        mode(0o700);
        assert_eq!(opened, [Ok(true), Ok(true)], "made");
    }

    #[test]
    fn opening_for_writing_changes_nothing() {
        let f = fixture();
        std::fs::write(f.root.join("src/keep.txt"), "old").unwrap();
        let opened = f.ws.open_write("src/keep.txt").unwrap();
        drop(opened);
        assert_eq!(
            std::fs::read_to_string(f.root.join("src/keep.txt")).unwrap(),
            "old"
        );
    }

    #[test]
    fn refuses_nul_bytes_and_empty_paths() {
        let f = fixture();
        for rel in ["src/a\0b.rs", ""] {
            assert!(
                matches!(f.ws.open_read(rel), Err(PathError::Invalid(_))),
                "{rel:?}"
            );
            assert!(
                matches!(f.ws.open_write(rel), Err(PathError::Invalid(_))),
                "{rel:?}"
            );
            assert!(
                matches!(f.ws.open_deletable(rel), Err(PathError::Invalid(_))),
                "{rel:?}"
            );
            assert!(
                matches!(f.ws.resolve_new(rel), Err(PathError::Invalid(_))),
                "{rel:?}"
            );
        }
    }

    #[test]
    fn deleting_is_refused_where_writing_is() {
        let f = fixture();
        let outside = f.root.parent().unwrap().join("outside");
        std::os::unix::fs::symlink(&outside, f.root.join("escape")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), f.root.join("s.txt")).unwrap();
        assert!(matches!(
            f.ws.open_deletable(".git/config"),
            Err(PathError::Git(_))
        ));
        assert!(matches!(
            f.ws.open_deletable(".GIT/config"),
            Err(PathError::Git(_))
        ));
        assert!(matches!(
            f.ws.open_deletable("factory/forge.toml"),
            Err(PathError::Factory(_))
        ));
        assert!(matches!(
            f.ws.open_deletable("escape/secret.txt"),
            Err(PathError::Outside(_))
        ));
        assert!(matches!(
            f.ws.open_deletable("s.txt"),
            Err(PathError::Symlink(_))
        ));
        assert!(matches!(
            f.ws.open_deletable(&outside.join("secret.txt").to_string_lossy()),
            Err(PathError::Outside(_))
        ));
        assert!(matches!(
            f.ws.open_deletable("src"),
            Err(PathError::Folder(_))
        ));
        assert_eq!(
            f.ws.open_deletable("src/lib.rs").unwrap().1,
            f.root.join("src/lib.rs")
        );
    }

    /// A file changed in place is refused where a write is, and opening
    /// one that isn't there makes nothing.
    #[test]
    fn changing_in_place_is_refused_where_writing_is() {
        let f = fixture();
        let outside = f.root.parent().unwrap().join("outside");
        std::os::unix::fs::symlink(&outside, f.root.join("escape")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), f.root.join("s.txt")).unwrap();
        let refused = |given: &str| f.ws.open_existing(given).unwrap_err();
        assert!(matches!(refused(".git/config"), PathError::Git(_)));
        assert!(matches!(refused(".GIT/config"), PathError::Git(_)));
        assert!(matches!(
            refused("factory/forge.toml"),
            PathError::Factory(_)
        ));
        assert!(matches!(
            refused("escape/secret.txt"),
            PathError::Outside(_)
        ));
        assert!(matches!(refused("s.txt"), PathError::Symlink(_)));
        assert!(matches!(
            refused(&outside.join("secret.txt").to_string_lossy()),
            PathError::Outside(_)
        ));
        // Given plainly, even where it would lead inside.
        assert!(matches!(refused(""), PathError::Invalid(_)));
        assert!(matches!(
            refused("src/../src/lib.rs"),
            PathError::Invalid(_)
        ));
        assert!(matches!(refused("src"), PathError::Io(..)));
        assert!(matches!(refused("src/new.rs"), PathError::Io(..)));
        assert!(matches!(refused("src/new/x.rs"), PathError::Io(..)));
        assert!(!f.root.join("src/new.rs").exists(), "nothing is made");
        assert!(!f.root.join("src/new").exists(), "nothing is made");
        assert_eq!(
            f.ws.open_existing("src/lib.rs").unwrap().1,
            f.root.join("src/lib.rs")
        );
    }

    #[test]
    fn new_paths_are_checked_through_their_nearest_folder() {
        let f = fixture();
        let outside = f.root.parent().unwrap().join("outside");
        std::os::unix::fs::symlink(&outside, f.root.join("escape")).unwrap();
        assert!(matches!(
            f.ws.resolve_new("escape/new/x.txt"),
            Err(PathError::Outside(_))
        ));
        assert!(matches!(
            f.ws.resolve_new("/tmp/x"),
            Err(PathError::Outside(_))
        ));
        assert!(matches!(
            f.ws.resolve_new(".git/hooks/x"),
            Err(PathError::Git(_))
        ));
        assert!(matches!(
            f.ws.resolve_new("a/.Git/x"),
            Err(PathError::Git(_))
        ));
        assert_eq!(
            f.ws.resolve_new("src/new/x.txt").unwrap(),
            f.root.join("src/new/x.txt")
        );
        assert!(
            !f.root.join("src/new").exists(),
            "resolving creates nothing"
        );
    }

    #[test]
    fn refuses_forges_own_data() {
        let f = fixture();
        let local = "forge-data/factories/acme/local.toml";
        assert!(matches!(
            f.ws.open_read(local),
            Err(PathError::ForgeData(_))
        ));
        assert!(matches!(
            f.ws.open_write(local),
            Err(PathError::ForgeData(_))
        ));
        assert!(matches!(
            f.ws.resolve_new("forge-data/factories/acme/new.toml"),
            Err(PathError::ForgeData(_))
        ));
        assert!(matches!(
            f.ws.open_deletable(local),
            Err(PathError::ForgeData(_))
        ));
        // On a disk that ignores case (a Mac's, by default) it's the same.
        if f.root.join("FORGE-DATA").exists() {
            assert!(matches!(
                f.ws.open_read("FORGE-DATA/factories/acme/local.toml"),
                Err(PathError::ForgeData(_))
            ));
        }
        assert!(!f.root.join("forge-data/factories/acme/new.toml").exists());
    }

    /// macOS file systems ignore case: `FACTORY` is the factory.
    #[cfg(target_os = "macos")]
    #[test]
    fn refuses_the_factory_in_another_case() {
        let f = fixture();
        assert!(matches!(
            f.ws.open_read("FACTORY/forge.toml"),
            Err(PathError::Factory(_))
        ));
        assert!(matches!(
            f.ws.open_write("Factory/forge.toml"),
            Err(PathError::Factory(_))
        ));
        assert!(matches!(
            f.ws.open_write("FACTORY/bots/x/bot.toml"),
            Err(PathError::Factory(_))
        ));
        assert!(matches!(
            f.ws.resolve_new("FACTORY/new.toml"),
            Err(PathError::Factory(_))
        ));
        assert!(
            !f.root.join("factory/bots").exists(),
            "no folders were made"
        );
        assert_eq!(
            std::fs::read_to_string(f.root.join("factory/forge.toml")).unwrap(),
            "[factory]"
        );
    }
}
