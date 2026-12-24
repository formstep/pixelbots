//! Forge's own git where a sandboxed bot may have written (ADR 11): what
//! git reads there may name a program to start (a nested repository's
//! filter, which `add -A` and `status` run), lead git out of the folder (a
//! link moved into `.git/refs`, a `.git/HEAD` broken so git looks above),
//! or name another store of objects. No setting of git's stops them all, so
//! that git runs walled: it writes only the folder and its repository,
//! starts only git, reaches no network and reads nothing of Forge's data.
//!
//! Forge's git is given the wall through its environment ([`MARK`]), as it
//! is given its forced settings, and `git::command` starts it in it.

use crate::platform::process;
use std::collections::HashMap;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// The variable that walls Forge's git; never given to a bot's command.
pub const MARK: &str = "FORGE_GIT_WALL";

/// What git may do in its wall, but write.
const POLICY: &str = r#"(version 1)
(deny default)
(allow process-fork)
(allow process-info* signal (target same-sandbox))
(allow file-read* file-test-existence)
(allow file-write-data file-ioctl (literal "/dev/null"))
(allow sysctl-read ipc-posix-sem ipc-posix-shm*)
(allow mach-lookup
  (global-name "com.apple.bsd.dirhelper")
  (global-name "com.apple.logd")
  (global-name "com.apple.system.logger")
  (global-name "com.apple.system.opendirectoryd.libinfo")
  (global-name "com.apple.system.opendirectoryd.membership"))
"#;

/// The environment entry that walls Forge's git in the worktree `top`: it
/// may write there and in the repository `top/.git` is or names, as Forge
/// reads it, not as git, which a broken `HEAD` would send above, finds it;
/// and it reads nothing in `forge`, Forge's data, but `top`.
pub fn mark(top: &Path, forge: &Path) -> (String, String) {
    // The kernel compares real paths.
    let real = |at: &Path| at.canonicalize().unwrap_or_else(|_| at.to_path_buf());
    let (top, forge) = (&real(top), &real(forge));
    let mut text = String::new();
    let mut shown = true;
    let mut each = |kind: char, path: &Path| match path.to_str() {
        Some(path) if !path.contains(['\n', '"', '\\']) => {
            let _ = writeln!(text, "{kind} {path}");
        }
        _ => shown = false,
    };
    each('n', forge);
    each('w', top);
    for path in repository(top) {
        each('g', &path);
    }
    // A path the wall can't name: git writes nothing.
    if !shown {
        text = "-".into();
    }
    (MARK.to_string(), text)
}

/// The environment entry that walls Forge's git reading a repository on
/// this Mac that isn't Forge's (an installed template's source, ADR 21):
/// it writes nothing, starts only git, reaches no network and reads
/// nothing in `forge`, Forge's data.
/// `None` if the wall can't name `forge`.
pub fn reading(forge: &Path) -> Option<(String, String)> {
    let forge = forge.canonicalize().unwrap_or_else(|_| forge.to_path_buf());
    let forge = forge.to_str().filter(|f| !f.contains(['\n', '"', '\\']))?;
    Some((MARK.to_string(), format!("n {forge}\n")))
}

/// The repository the worktree `top` uses: its git folder, and the folder
/// it shares with its other worktrees if that's another; none if `top`
/// has no `.git` of its own, or it can't be read.
pub fn repository(top: &Path) -> Vec<PathBuf> {
    let dot = top.join(".git");
    let Ok(meta) = std::fs::symlink_metadata(&dot) else {
        return Vec::new();
    };
    let gitdir = if meta.is_dir() {
        dot.canonicalize().ok()
    } else if meta.is_file() {
        let named = std::fs::read_to_string(&dot).ok();
        let named = named.as_deref().and_then(|t| t.strip_prefix("gitdir: "));
        named.and_then(|n| top.join(n.trim_end_matches('\n')).canonicalize().ok())
    } else {
        None
    };
    let Some(gitdir) = gitdir else {
        return Vec::new();
    };
    let common = std::fs::read_to_string(gitdir.join("commondir")).ok();
    let common = common.and_then(|c| gitdir.join(c.trim_end_matches('\n')).canonicalize().ok());
    std::iter::once(gitdir).chain(common).collect()
}

/// The top of the worktree git works in from `at`: the nearest folder that
/// has a repository ([`repository`]).
pub fn top(at: &Path) -> Option<&Path> {
    at.ancestors().find(|top| !repository(top).is_empty())
}

/// The repository git works in from `at`, the one all its worktrees share,
/// as its files say: git itself finds none where a bot broke the `HEAD`.
pub fn shared(at: &Path) -> Option<PathBuf> {
    top(at).and_then(|top| repository(top).pop())
}

/// The folders `marked` lets git write: a program there may be a bot's.
pub fn written(marked: &str) -> Vec<PathBuf> {
    let lines = marked.lines().filter_map(|line| line.split_once(' '));
    let written = lines.filter(|(kind, path)| matches!(*kind, "w" | "g") && !path.is_empty());
    written.map(|(_, path)| PathBuf::from(path)).collect()
}

/// `sandbox-exec`'s arguments to start `git` (found on `PATH`), or the one
/// it stands for ([`Programs::git`]), walled as `marked` says; the git
/// command's own arguments go after them. A mark that can't be read lets
/// git write nothing.
pub fn args(marked: &str, git: &Path) -> Vec<OsString> {
    let mut made = Made::default();
    let mut places: Vec<(PathBuf, char)> = marked
        .lines()
        .filter_map(|line| {
            let (kind, path) = line.split_once(' ')?;
            let kind = kind.chars().next()?;
            (!path.is_empty()).then(|| (PathBuf::from(path), kind))
        })
        .collect();
    // The last rule that names a file holds: a folder inside another after it.
    places.sort_by_key(|(at, _)| at.components().count());
    let mut policy = POLICY.to_string();
    let programs = programs(git);
    let exec: Vec<String> = programs
        .may_start
        .iter()
        .map(|(at, folder)| {
            let param = made.param(at);
            let kind = if *folder { "subpath" } else { "literal" };
            format!("({kind} (param \"{param}\"))")
        })
        .collect();
    let _ = writeln!(policy, "(allow process-exec {})", exec.join(" "));
    for (at, kind) in &places {
        let param = made.param(at);
        let rule = match kind {
            'w' | 'g' => "allow file-read* file-write*",
            _ => "deny file-read* file-write*",
        };
        let _ = writeln!(policy, "({rule} (subpath (param \"{param}\")))");
    }
    keep_git(&mut policy, &mut made, &places);
    let mut args = made.params;
    args.extend(["-p".into(), policy.into(), programs.git.into()]);
    args
}

/// What the sandbox keeps from a bot's git (`Sandbox::keep_git`), kept
/// from Forge's too, even through a link a bot moved in: in the folder,
/// no other repository (a `.git`, a `HEAD` file) and no change to its
/// `.git` file; in the repository (each `g` place, but the one inside it
/// that's another of them), only what git writes as it works
/// ([`super::GITS_OWN`]) and Forge's index for a snapshot, no other store
/// of objects, no `.git` and no new link.
fn keep_git(policy: &mut String, made: &mut Made, places: &[(PathBuf, char)]) {
    let repository: Vec<&PathBuf> = places
        .iter()
        .filter(|(_, kind)| *kind == 'g')
        .map(|(at, _)| at)
        .collect();
    let mut outside = String::new();
    for at in &repository {
        let param = made.param(at);
        let _ = write!(outside, " (require-not (subpath (param \"{param}\")))");
    }
    for (top, _) in places.iter().filter(|(_, kind)| *kind == 'w') {
        let param = made.param(top);
        let (a_git, a_head) = (super::A_GIT, super::A_HEAD);
        let _ = writeln!(
            policy,
            "(deny file-write*\n  \
             (require-all (subpath (param \"{param}\")) (regex #\"{a_git}\"){outside})\n  \
             (require-all (subpath (param \"{param}\")) (regex #\"{a_head}\"){outside}\n    \
             (require-any (vnode-type REGULAR-FILE) (vnode-type SYMLINK))))"
        );
    }
    let own = super::GITS_OWN.strip_prefix(r"/\.git/").unwrap_or("$^");
    let (elsewhere, nested) = (super::ELSEWHERE, super::A_GIT_IN_ITS_OWN);
    for at in &repository {
        let param = made.param(at);
        let mut inner = String::new();
        for other in repository.iter().filter(|o| *o != at && o.starts_with(at)) {
            let param = made.param(other);
            let _ = write!(inner, " (require-not (subpath (param \"{param}\")))");
        }
        let at = escape(&at.to_string_lossy());
        let _ = writeln!(
            policy,
            "(deny file-write*\n  \
             (require-all (subpath (param \"{param}\")){inner}\n    \
             (require-not (regex #\"^{at}/({own}|forge-snapshot-[^/]+\\.index(\\.lock)?$)\")))\n  \
             (require-all (subpath (param \"{param}\")) (regex #\"{elsewhere}\"))\n  \
             (require-all (subpath (param \"{param}\")) (regex #\"{nested}\")))\n\
             (deny file-write-create\n  \
             (require-all (subpath (param \"{param}\")) (vnode-type SYMLINK)))"
        );
    }
}

/// `text` as a regex matches it.
fn escape(text: &str) -> String {
    let mut escaped = String::new();
    for c in text.chars() {
        if r"\.+*?()|[]{}^$".contains(c) {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

#[derive(Default)]
struct Made {
    params: Vec<OsString>,
}

impl Made {
    fn param(&mut self, at: &Path) -> String {
        let name = format!("P{}", self.params.len() / 2);
        let mut value = OsString::from(format!("{name}="));
        value.push(at);
        self.params.extend(["-D".into(), value]);
        name
    }
}

/// The programs of one git on `PATH`.
#[derive(Clone)]
struct Programs {
    /// The one to start: the `git` beside its exec path, which a shim like
    /// `/usr/bin/git` stands for. The shim itself looks for it with
    /// `xcodebuild` now and then where Xcode is the one chosen, which the
    /// wall refuses.
    git: PathBuf,
    /// What git may start: each a path, and whether it's a folder.
    may_start: Vec<(PathBuf, bool)>,
}

/// The programs of `git`. It may start itself, as `PATH` names it and as
/// it really is, and the programs in its exec path (`git --exec-path`),
/// with the `git` beside them.
fn programs(git: &Path) -> Programs {
    static FOUND: OnceLock<Mutex<HashMap<PathBuf, Programs>>> = OnceLock::new();
    let found = FOUND.get_or_init(Mutex::default);
    if let Some(known) = found.lock().expect("git programs lock").get(git) {
        return known.clone();
    }
    let mut programs = Programs {
        git: git.to_path_buf(),
        may_start: vec![(git.to_path_buf(), false)],
    };
    let real = git.canonicalize().ok();
    programs.may_start.extend(real.map(|real| (real, false)));
    // Started with nothing of a repository's: from `/`, with no config.
    let mut cmd = std::process::Command::new(git);
    cmd.arg("--exec-path")
        .current_dir("/")
        .env_clear()
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null");
    let exec_path = process::output_blocking(&mut cmd)
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .and_then(|text| PathBuf::from(text.trim()).canonicalize().ok());
    if let Some(exec_path) = exec_path {
        if let Ok(beside) = exec_path.join("../../bin/git").canonicalize() {
            programs.may_start.push((beside.clone(), false));
            programs.git = beside;
        }
        programs.may_start.push((exec_path, true));
    }
    found
        .lock()
        .expect("git programs lock")
        .insert(git.to_path_buf(), programs.clone());
    programs
}

#[cfg(test)]
mod tests;
