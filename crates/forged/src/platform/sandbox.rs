//! The macOS sandbox (Seatbelt) around a bot's commands (spec §8.6).
//!
//! A sandboxed command, and everything it starts, writes only to the
//! folder its run works in and to the system's temporary folders. Never to
//! your projects, the factory or Forge's data, wherever they are, and it
//! can't even read Forge's data. It has the network, but no way to have
//! something outside the sandbox act for it: it reaches no service of
//! macOS that opens apps or starts jobs, no local socket but its own
//! (forged's, Docker's), and signals nothing it didn't start.
//!
//! The policy is closed: what it doesn't name is refused. `sandbox-exec`
//! applies it, so what it says holds from the program's first instruction,
//! and a command can't take it off.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::process::Command;

pub const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

/// What any command may do. Where it may write is added per run.
const POLICY: &str = r#"(version 1)
(deny default)

(allow process-exec process-fork)
(allow process-info* signal (target same-sandbox))
(allow file-read* file-test-existence)
(allow file-write-data file-ioctl
  (literal "/dev/null") (literal "/dev/zero") (literal "/dev/tty")
  (literal "/dev/dtracehelper") (regex #"^/dev/ttys[0-9]+$"))
(allow pseudo-tty sysctl-read ipc-posix-sem ipc-posix-shm*)

; The network, and name lookups.
(allow system-socket)
(allow network-bind network-inbound (local ip))
(allow network-outbound (remote ip) (literal "/private/var/run/mDNSResponder"))

; None of these starts a program or writes a file for who asks.
(allow mach-lookup
  (global-name "com.apple.FSEvents")
  (global-name "com.apple.SystemConfiguration.DNSConfiguration")
  (global-name "com.apple.SystemConfiguration.configd")
  (global-name "com.apple.TrustEvaluationAgent")
  (global-name "com.apple.bsd.dirhelper")
  (global-name "com.apple.logd")
  (global-name "com.apple.system.logger")
  (global-name "com.apple.system.notification_center")
  (global-name "com.apple.system.opendirectoryd.libinfo")
  (global-name "com.apple.system.opendirectoryd.membership")
  (global-name "com.apple.trustd")
  (global-name "com.apple.trustd.agent"))
"#;

/// What git writes in `.git` as it works: objects, refs and their logs,
/// the index, `HEAD` and the other `*_HEAD`s, packed refs, what a merge,
/// rebase or cherry-pick keeps while it goes on, the messages it edits, the
/// index a stash or a commit of named files makes for a while, the list of
/// refs a dumb server reads, and the lock file of each, which git renames
/// over it. None of them, spelled in any case, is a setting, a hook or the
/// place of another repository; but for an object store's own
/// ([`ELSEWHERE`]).
pub(super) const GITS_OWN: &str = r"/\.git/((objects|refs|logs|rebase-merge|rebase-apply|sequencer|rr-cache)(/|$)|(index|HEAD|[A-Z_]+_HEAD|packed-refs(\.new)?|shallow|info/refs|[A-Z_]+_(MSG|EDITMSG|MODE|RR|LOG|START|TERMS|NAMES|AUTOSTASH)|AUTO_MERGE|gc\.pid|gc\.log|next-index-[0-9]+|index\.stash\.[0-9]+)(\.lock)?$)";

/// What in `.git/objects` names another object store, in any case, whose repository git
/// would read.
pub(super) const ELSEWHERE: &str = r"/[oO][bB][jJ][eE][cC][tT][sS]/[iI][nN][fF][oO]/([hH][tT][tT][pP]-)?[aA][lL][tT][eE][rR][nN][aA][tT][eE][sS](\.[lL][oO][cC][kK])?$";

/// A folder named `.git`, in any case, as a repository's own is: one put
/// anywhere in a run's folder would be a repository your `git status` there
/// reads the config of, as it does a submodule's.
pub(super) const A_GIT: &str = r"/\.[gG][iI][tT](/|$)";

/// A file named `HEAD`, in any case, which makes the folder it's in look
/// like a bare repository to git, its config and hooks git's own.
pub(super) const A_HEAD: &str = r"/[hH][eE][aA][dD]$";

/// A `.git` in the folder's own `.git`, in any case: git writes none, and
/// one there could be moved out whole ([`planted`]).
pub(super) const A_GIT_IN_ITS_OWN: &str = r"/\.git/.*/\.[gG][iI][tT](/|$)";

/// What a command may do in a folder, and in all that's in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Access {
    Write,
    Read,
    Nothing,
}

impl Access {
    /// Its rule for the folder in the parameter `param`.
    fn rule(self, param: &str) -> String {
        let folder = format!("(subpath (param \"{param}\"))");
        match self {
            Self::Write => format!("(allow file-read* file-write* {folder})\n"),
            Self::Read => format!("(deny file-write* {folder})\n"),
            Self::Nothing => format!("(deny file-read* file-write* {folder})\n"),
        }
    }
}

/// The folders that matter to a run's commands. All are real paths: the
/// kernel compares them with where a file really is.
#[derive(Debug, Clone, Copy)]
pub struct Folders<'a> {
    /// The folder the run works in.
    pub work: &'a Path,
    /// Your projects and the factory.
    pub yours: &'a [PathBuf],
    /// Forge's data folder.
    pub forge: &'a Path,
    /// Whether Forge made `work`, a run's worktree: what was in it is then
    /// kept between runs ([`Plants`]).
    pub made: bool,
}

/// A policy, ready to start commands under.
#[derive(Debug, Clone)]
pub struct Sandbox {
    policy: String,
    /// The paths the policy names, as `NAME=path`, so none is read as part
    /// of it.
    params: Vec<OsString>,
    temp: PathBuf,
    /// The folder the run works in.
    work: PathBuf,
    /// What was in it when the run's first command started, if the run
    /// keeps that ([`Sandbox::keeping`]).
    plants: Option<Arc<Plants>>,
    /// Where what's planted goes, in Forge's data.
    quarantine: PathBuf,
    made: bool,
    /// Forge's data folder.
    forge: PathBuf,
}

impl Sandbox {
    /// The sandbox of a run's commands. The error says why there's none;
    /// its commands don't run then.
    pub fn new(folders: &Folders<'_>) -> Result<Self, String> {
        if !cfg!(target_os = "macos") {
            return Err("this bot's commands run in a sandbox, which only macOS has".into());
        }
        let shared = ["/private/tmp", "/private/var/tmp"].map(PathBuf::from);
        let mut temp = vec![own_temp().unwrap_or_else(|| shared[0].clone())];
        temp.extend(shared);
        Ok(Self::with_temp(folders, &temp))
    }

    /// The sandbox with the temporary folders `temp`; the first is its
    /// commands' `TMPDIR`.
    fn with_temp(folders: &Folders<'_>, temp: &[PathBuf]) -> Self {
        let mut places: Vec<_> = temp.iter().map(|at| (at.clone(), Access::Write)).collect();
        places.push((folders.forge.to_path_buf(), Access::Nothing));
        let yours = folders.yours.iter().filter(|at| *at != folders.work);
        places.extend(yours.map(|at| (at.clone(), Access::Read)));
        places.push((folders.work.to_path_buf(), Access::Write));
        // The last rule that names a file holds, so a folder inside another
        // comes after it: the run's worktree is inside Forge's data, and
        // Forge's data may be inside your project.
        places.sort_by_key(|(at, _)| at.components().count());

        let mut made = Self {
            policy: POLICY.to_string(),
            params: Vec::new(),
            temp: temp[0].clone(),
            work: folders.work.to_path_buf(),
            plants: None,
            quarantine: planted::folder(folders.forge),
            made: folders.made,
            forge: folders.forge.to_path_buf(),
        };
        for (at, access) in &places {
            let param = made.param(at);
            made.policy.push_str(&access.rule(&param));
        }
        made.keep_git(folders.work);
        made.reach(folders.work);
        // No flag or ACL, which would keep forged from reading or moving
        // what a command planted ([`planted`]); a file's mode it can undo.
        made.policy
            .push_str("(deny file-write-flags file-write-acl)\n");
        // Nor the run's folder itself: moved away and back, it could come
        // back with a `.git` of any making.
        let work = made.param(folders.work);
        let _ = writeln!(made.policy, "(deny {STAYS} (literal (param \"{work}\")))");
        // Nor a folder above it, or above one it may not write, where it may
        // write: the kernel checks a folder moved, not what's in it, so
        // another of any making could take its place.
        for above in above(folders, temp) {
            let at = made.param(above);
            let _ = writeln!(made.policy, "(deny {STAYS} (literal (param \"{at}\")))");
        }
        made
    }

    /// Whether its commands can move the refs of the repository they work
    /// in: not in a worktree Forge made, whose refs are in your checkout's
    /// `.git`, where they may not write (ADR 13).
    pub fn moves_refs(&self) -> bool {
        !self.made
    }

    /// What walls Forge's own git around this sandbox's commands, in its
    /// environment ([`walled`]).
    pub fn git_wall(&self) -> (String, String) {
        walled::mark(&self.work, &self.forge)
    }

    /// `program`, to be started in the sandbox; its arguments go after.
    pub fn command(&self, program: &str) -> Command {
        let mut cmd = Command::new(SANDBOX_EXEC);
        for param in &self.params {
            cmd.arg("-D").arg(param);
        }
        cmd.arg("-p").arg(&self.policy).arg("--").arg(program);
        cmd
    }

    /// The sandbox, with what was in its folder before the run's first
    /// command: what's planted after that is taken out, even by a process
    /// that outlived its command, since a command's own list would count
    /// it as there before.
    #[must_use]
    pub fn keeping(mut self, plants: Arc<Plants>) -> Self {
        self.plants = Some(plants);
        self
    }

    /// What was in its folder before: the run's, or else now.
    pub fn plants(&self) -> Arc<Plants> {
        self.plants
            .clone()
            .unwrap_or_else(|| Arc::new(Plants::before(&self.work, &self.quarantine, self.made)))
    }

    /// What was in its folder before the commands of the run `run`: as Forge
    /// made it, or in a folder of yours, as the run's first command found it.
    pub fn plants_of(&self, run: &str) -> Arc<Plants> {
        if self.made {
            return self.plants();
        }
        Arc::new(Plants::of_run(&self.work, &self.quarantine, run))
    }

    /// The temporary folder its commands can write to, for their `TMPDIR`.
    pub fn temp(&self) -> &Path {
        &self.temp
    }

    /// Git's own programs and settings in the folder stay as they are: your
    /// next `git status` there, outside the sandbox, would run what a hook
    /// or `core.fsmonitor` names, in `.git` or in a folder a file of it
    /// names (`commondir`, `gitdir`). So in `.git` only what git writes
    /// itself as it works may be written ([`GITS_OWN`]), and nothing else:
    /// not its settings, hooks, `info/`, `worktrees/` or `modules/`, nor a
    /// link, which would have your git write where it leads. In a worktree
    /// `.git` is a file, which says where its repository is.
    ///
    /// Nor is any other repository made in the folder, or a folder made to
    /// look like one ([`A_GIT`], [`A_HEAD`]).
    fn keep_git(&mut self, work: &Path) {
        let work_param = self.param(work);
        let git = work.join(".git");
        let own = if git.symlink_metadata().is_ok() {
            let param = self.param(&git);
            let rule = format!(
                "(deny file-write* (literal (param \"{param}\"))\n  \
                 (require-all (subpath (param \"{param}\"))\n    \
                 (require-not (regex #\"{GITS_OWN}\")))\n  \
                 (require-all (subpath (param \"{param}\")) (regex #\"{ELSEWHERE}\"))\n  \
                 (require-all (subpath (param \"{param}\")) (regex #\"{A_GIT_IN_ITS_OWN}\")))\n\
                 (deny file-write-create\n  \
                 (require-all (subpath (param \"{param}\")) (vnode-type SYMLINK)))\n"
            );
            self.policy.push_str(&rule);
            format!("\n    (require-not (subpath (param \"{param}\")))")
        } else {
            String::new()
        };
        let rule = format!(
            "(deny file-write*\n  \
             (require-all (subpath (param \"{work_param}\")) (regex #\"{A_GIT}\"){own})\n  \
             (require-all (subpath (param \"{work_param}\")) (regex #\"{A_HEAD}\"){own}\n    \
             (require-any (vnode-type REGULAR-FILE) (vnode-type SYMLINK))))\n"
        );
        self.policy.push_str(&rule);
    }

    /// Looking up the folders above `work`, which finding its real path
    /// does, though Forge's data may be one; and sockets in it.
    fn reach(&mut self, work: &Path) {
        for above in work.ancestors().skip(1) {
            let param = self.param(above);
            let rule = format!("(allow file-read-metadata (literal (param \"{param}\")))\n");
            self.policy.push_str(&rule);
        }
        let param = self.param(work);
        let rule = format!("(allow network* (subpath (param \"{param}\")))\n");
        self.policy.push_str(&rule);
    }

    fn param(&mut self, at: &Path) -> String {
        let name = format!("P{}", self.params.len());
        let mut value = OsString::from(format!("{name}="));
        value.push(at);
        self.params.push(value);
        name
    }
}

/// What a folder that must stay where it is may not have done to it: any
/// write. Moving, removing or remaking it are each an operation of their
/// own, but `setattrlist`, which sets a folder's mode, owner and ACL as
/// well as its times (`touch` uses it), is checked only as `file-write*`:
/// allowing `touch .` would let a command lock a folder above a project
/// and the sandbox stop knowing it. So `touch .` and a `tar` with a `./`
/// entry fail in the run's folder.
const STAYS: &str = "file-write*";

/// The folders above the run's own, Forge's data and your projects that are
/// a folder its commands may write, the run's own or a temporary one, or
/// inside one: moved, to another such folder too, something else would
/// take their place.
fn above<'a>(folders: &Folders<'a>, temp: &'a [PathBuf]) -> Vec<&'a Path> {
    let writable: Vec<&Path> = temp
        .iter()
        .map(PathBuf::as_path)
        .chain([folders.work])
        .collect();
    let inside = |at: &Path| writable.iter().any(|w| at.starts_with(w));
    let kept = folders.yours.iter().map(PathBuf::as_path);
    let mut above: Vec<&Path> = kept
        .chain([folders.forge, folders.work])
        .flat_map(|at| at.ancestors().skip(1))
        .filter(|at| inside(at))
        .collect();
    above.sort_unstable();
    above.dedup();
    above
}

/// Your temporary folder, if it's one macOS made for that: `TMPDIR` may
/// name any folder of yours.
fn own_temp() -> Option<PathBuf> {
    let real = std::env::temp_dir().canonicalize().ok()?;
    let made = ["/private/var/folders", "/private/tmp"];
    made.iter().any(|at| real.starts_with(at)).then_some(real)
}

/// The temporary folders a sandboxed command may write, as the sandbox
/// names them, and the names they go by: a program there may be a bot's.
pub fn writable_temp() -> Vec<PathBuf> {
    let mut temp: Vec<PathBuf> = ["/private/tmp", "/private/var/tmp", "/tmp", "/var/tmp"]
        .map(PathBuf::from)
        .into();
    temp.extend(own_temp());
    temp.extend(std::env::temp_dir().canonicalize().ok());
    temp.push(std::env::temp_dir());
    temp
}

pub mod planted;
pub mod walled;
pub use planted::Plants;

#[cfg(all(test, target_os = "macos"))]
mod tests;
