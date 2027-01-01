//! Forge's own use of git (spec §8.6): the settings forced on every command
//! a bot runs ([`settings`]), and the snapshot refs that keep what its git
//! commands lose, so you can restore them.
//!
//! A snapshot is a commit whose parents are `HEAD` and the commits of the
//! refs and stash entries a command lost, and whose tree is the whole
//! worktree when the command could discard files; it lives under
//! `refs/forge/snapshots/`, which bots can't change ([`snapshot`]). Which
//! refs were lost is read from the repository around each git command that
//! may change it ([`state`]), not from the command's words.

use crate::platform::process;
use crate::platform::sandbox::{SANDBOX_EXEC, walled};
use forge_core::trust::Committed;
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;
use tokio::time::timeout;

pub mod branches;
pub mod copying;
pub mod merging;
mod refs;
mod restore;
mod settings;
mod snapshot;
mod state;
pub mod step;
pub mod template;
mod tips;
pub mod worktree;
pub use restore::check_restore;
pub use settings::{Configs, refuses_by, safe_env, with_settings};
pub use snapshot::Snapshot;
pub use state::{Pending, Plan};
pub use tips::{Moves, Tips};

/// Where snapshots live in a repo.
pub const SNAPSHOT_REFS: &str = "refs/forge/snapshots/";
/// The longest one of Forge's own git commands may take.
const GIT_TIMEOUT: Duration = Duration::from_secs(120);

/// The most of what one of Forge's git commands says on stderr that's
/// read, when its stdout is read only up to a size.
const MOST_SAID: u64 = 64 * 1024;

/// Whether a repo has nothing uncommitted, untracked files included. A
/// folder that isn't a repo counts as not clean, so the snapshot is tried
/// and its failure said.
pub async fn is_clean(cwd: &Path, env: &[(String, String)]) -> bool {
    git(cwd, env, &["status", "--porcelain"])
        .await
        .is_ok_and(|out| out.is_empty())
}

/// The remotes' refspecs and tag options in the config git reads in `cwd`
/// (`remote.<name>.fetch`, `remote.<name>.tagopt`), for
/// [`forge_core::git::Fetch::configured`]. `env` must come from
/// [`safe_env`].
pub async fn fetch_config(
    cwd: &Path,
    env: &[(String, String)],
) -> Result<Vec<(String, String)>, String> {
    let listed = git_raw(cwd, env, &["config", "--list", "--null"]).await?;
    Ok(listed
        .split(|b| *b == 0)
        .map(String::from_utf8_lossy)
        .filter_map(|entry| {
            // `<key>\n<value>`, or the key alone for a bare `key`.
            let (key, value) = entry.split_once('\n').unwrap_or((&entry, ""));
            let wanted = key.starts_with("remote.")
                && matches!(key.rsplit_once('.'), Some((_, "fetch" | "tagopt")));
            wanted.then(|| (key.to_string(), value.to_string()))
        })
        .collect())
}

/// Where the `origin` remote of the repository `cwd` is in fetches from;
/// `None` if it has none. `env` must come from [`safe_env`].
pub async fn origin(cwd: &Path, env: &[(String, String)]) -> Option<String> {
    git(cwd, env, &["remote", "get-url", "origin"]).await.ok()
}

/// Whether the repository `cwd` is in has commit `sha`. `env` must come
/// from [`safe_env`].
pub async fn has_commit(cwd: &Path, env: &[(String, String)], sha: &str) -> bool {
    let object = format!("{sha}^{{commit}}");
    git(cwd, env, &["cat-file", "-e", &object]).await.is_ok()
}

/// The most pull requests one fetch asks `origin` for.
const PULLS_A_FETCH: usize = 50;

/// Fetch the commits of pull requests `numbers` from the repository at
/// `url`, where GitHub keeps them at `refs/pull/<number>/head`, writing no
/// ref: a few fetches for many. `credentials` are written to git on its
/// file 3 alone, for the credential helper `env` names to read (see
/// [`crate::github::fetch`]); no other program forged starts is given them,
/// and they're in no variable or argument a process list shows. `env` must
/// come from [`safe_env`].
pub async fn fetch_pulls(
    cwd: &Path,
    env: &[(String, String)],
    url: &str,
    numbers: &[u64],
    credentials: &str,
) -> Result<(), String> {
    for some in numbers.chunks(PULLS_A_FETCH) {
        let from: Vec<String> = some.iter().map(|n| format!("refs/pull/{n}/head")).collect();
        let mut args = vec![
            "fetch",
            "--quiet",
            "--no-tags",
            "--no-write-fetch-head",
            "--no-recurse-submodules",
            url,
        ];
        args.extend(from.iter().map(String::as_str));
        git_fed(cwd, env, &args, credentials, Fed::Fd3).await?;
    }
    Ok(())
}

/// The names of the settings that `pattern` matches and the repository
/// `cwd` is in sets itself: in `.git/config`, a worktree's
/// `config.worktree`, or a file either includes. Yours, global or the
/// system's, aren't. `env` must come from [`safe_env`].
pub async fn repo_settings(
    cwd: &Path,
    env: &[(String, String)],
    pattern: &str,
) -> Result<Vec<String>, String> {
    let args = [
        "config",
        "--show-scope",
        "--null",
        "--name-only",
        "--get-regexp",
        pattern,
    ];
    let out = output(cwd, env, &args).await?;
    // Nothing matched: git says so by its status, 1, and writes nothing.
    if out.status.code() == Some(1) && out.stdout.is_empty() {
        return Ok(Vec::new());
    }
    let listed = finished(&args, out)?;
    let listed = String::from_utf8_lossy(&listed);
    // `<scope>\0<name>\0`, for each.
    let fields: Vec<&str> = listed.split('\0').collect();
    Ok(fields
        .chunks_exact(2)
        .filter(|pair| matches!(pair[0], "local" | "worktree"))
        .map(|pair| pair[1].to_string())
        .collect())
}

/// The top folder of the repository `cwd` is in, as git finds it; `None`
/// if it isn't in one. `env` must come from [`safe_env`].
pub async fn top(cwd: &Path, env: &[(String, String)]) -> Option<PathBuf> {
    git(cwd, env, &["rev-parse", "--show-toplevel"])
        .await
        .ok()
        .map(PathBuf::from)
}

/// The real path of the repository `dir` is in, shared by all its
/// worktrees; `None` if it isn't in one. `env` must come from [`safe_env`].
pub async fn common_dir(dir: &Path, env: &[(String, String)]) -> Option<PathBuf> {
    let found = git(
        dir,
        env,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
    .await
    .ok()?;
    PathBuf::from(found).canonicalize().ok()
}

/// What HEAD holds at `rel`, a path relative to `dir`, a folder anywhere
/// inside a repo (a factory can be a subfolder). `env` must come from
/// [`safe_env`].
pub async fn committed(dir: &Path, env: &[(String, String)], rel: &str) -> Committed {
    let listing = git_raw(
        dir,
        env,
        &["--literal-pathspecs", "ls-tree", "-z", "HEAD", "--", rel],
    )
    .await;
    let Ok(listing) = listing else {
        return Committed::Unknown;
    };
    let Some(entry) = listing.split(|b| *b == 0).find(|e| !e.is_empty()) else {
        return Committed::Absent;
    };
    // `<mode> <type> <id>\t<path>`
    let entry = String::from_utf8_lossy(entry);
    let Some((meta, path)) = entry.split_once('\t') else {
        return Committed::Unknown;
    };
    let fields: Vec<&str> = meta.split(' ').collect();
    match fields.as_slice() {
        ["100644" | "100755", "blob", id] if path == rel => {
            match git_raw(dir, env, &["cat-file", "blob", id]).await {
                Ok(bytes) => Committed::Present(bytes),
                Err(_) => Committed::Unknown,
            }
        }
        _ => Committed::Unknown,
    }
}

/// How much of a folder a repository keeps once it's removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InHistory {
    /// Some of it is in a commit that `HEAD` has.
    pub committed: bool,
    /// Something in it is in none as it is now, an ignored file too.
    pub uncommitted: bool,
}

/// How much of `folder`, a path relative to `dir`, its repository keeps:
/// nothing if there's none, or git can't say. `env` must come from
/// [`safe_env`].
pub async fn in_history(dir: &Path, env: &[(String, String)], folder: &str) -> InHistory {
    let commits = [
        "--literal-pathspecs",
        "log",
        "--max-count=1",
        "--format=%H",
        "--",
        folder,
    ];
    let changes = [
        "--literal-pathspecs",
        "status",
        "--porcelain",
        "--ignored",
        "--",
        folder,
    ];
    let commits = git(dir, env, &commits).await;
    let changes = git(dir, env, &changes).await;
    InHistory {
        committed: commits.is_ok_and(|found| !found.is_empty()),
        uncommitted: changes.map_or(true, |found| !found.is_empty()),
    }
}

/// The last commit that changed a file: who made it, when, and the run its
/// `Forge-Run` trailer names, if a bot's (spec §10.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastCommit {
    pub author: String,
    pub at_ms: i64,
    pub run: Option<u64>,
}

/// The last commit that changed each file in `folder`, a folder relative to
/// `dir` (itself anywhere inside a repo), by path relative to `dir`, in one
/// `git log` of at most 2000 commits; empty if git can't say. `env` must
/// come from [`safe_env`].
pub async fn last_commits(
    dir: &Path,
    env: &[(String, String)],
    folder: &str,
) -> HashMap<String, LastCommit> {
    commits_of(dir, env, folder, "--max-count=2000").await
}

/// As [`last_commits`], of the one file `path`: git stops at the newest, so
/// a long history isn't walked to its start.
pub async fn last_commit(dir: &Path, env: &[(String, String)], path: &str) -> Option<LastCommit> {
    let mut found = commits_of(dir, env, path, "--max-count=1").await;
    found.remove(path)
}

async fn commits_of(
    dir: &Path,
    env: &[(String, String)],
    path: &str,
    most: &str,
) -> HashMap<String, LastCommit> {
    let format = "--format=%x01%an%x00%at%x00%(trailers:key=Forge-Run,valueonly,separator=%x2C)";
    // Names as they are, not quoted with octal escapes; a name git still
    // quotes (a `"`, `\` or control character in it) shows no commit.
    let args = [
        "-c",
        "core.quotePath=false",
        "--literal-pathspecs",
        "log",
        most,
        // Git names no file of a merge, so it can't be a file's last commit.
        "--no-merges",
        "--relative",
        "--name-only",
        format,
        "--",
        path,
    ];
    let Ok(out) = git(dir, env, &args).await else {
        return HashMap::new();
    };
    let mut found = HashMap::new();
    for commit in out.split('\u{1}') {
        let mut lines = commit.lines();
        let Some(made) = lines.next().and_then(made_by) else {
            continue;
        };
        for path in lines.filter(|l| !l.is_empty()) {
            found
                .entry(path.to_string())
                .or_insert_with(|| made.clone());
        }
    }
    found
}

/// A commit as `commits_of` has git print it: `<author>\0<time>\0<runs>`.
fn made_by(line: &str) -> Option<LastCommit> {
    let mut fields = line.split('\0');
    let author = fields.next().filter(|a| !a.is_empty())?.to_string();
    let at: i64 = fields.next()?.trim().parse().ok()?;
    let run = fields.next().and_then(|r| {
        let first = r.split(',').next()?.trim();
        first.trim_start_matches('#').parse().ok()
    });
    Some(LastCommit {
        author,
        at_ms: at.saturating_mul(1000),
        run,
    })
}

/// Run one of Forge's own git commands; its trimmed stdout, or why it
/// failed.
async fn git(cwd: &Path, env: &[(String, String)], args: &[&str]) -> Result<String, String> {
    let out = git_raw(cwd, env, args).await?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

/// Run one of Forge's own git commands; its stdout as is, or why it failed.
async fn git_raw(cwd: &Path, env: &[(String, String)], args: &[&str]) -> Result<Vec<u8>, String> {
    git_with(cwd, env, args, Stdio::null()).await
}

/// [`git_raw`] with `stdin`, which it isn't to read: an open file that git
/// keeps open for as long as it runs, whether or not forged does.
async fn git_with(
    cwd: &Path,
    env: &[(String, String)],
    args: &[&str],
    stdin: Stdio,
) -> Result<Vec<u8>, String> {
    finished(args, ended(cwd, env, args, stdin).await?)
}

/// Run one of Forge's own git commands whose status says more than whether
/// it failed: all it wrote, and how it ended.
async fn output(
    cwd: &Path,
    env: &[(String, String)],
    args: &[&str],
) -> Result<std::process::Output, String> {
    ended(cwd, env, args, Stdio::null()).await
}

async fn ended(
    cwd: &Path,
    env: &[(String, String)],
    args: &[&str],
    stdin: Stdio,
) -> Result<std::process::Output, String> {
    let mut cmd = command(cwd, env, args, Fed::Stdin);
    cmd.stdin(stdin);
    timeout(GIT_TIMEOUT, process::output(&mut cmd))
        .await
        .map_err(|_slow| format!("`git {}` took too long", args.join(" ")))?
        .map_err(|e| format!("git can't be started: {e}"))
}

/// Run one of Forge's own git commands; its stdout, or `None` if it writes
/// more than `most` bytes (it's stopped there), or why it failed.
async fn git_most(
    cwd: &Path,
    env: &[(String, String)],
    args: &[&str],
    most: usize,
) -> Result<Option<Vec<u8>>, String> {
    use tokio::io::AsyncReadExt;
    let mut cmd = command(cwd, env, args, Fed::Stdin);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let run = async {
        let mut child = process::spawn(&mut cmd)?;
        let (Some(mut stdout), Some(mut stderr)) = (child.stdout.take(), child.stderr.take())
        else {
            return Err(io::Error::other("no stdout or stderr"));
        };
        let over = u64::try_from(most).map_or(u64::MAX, |m| m.saturating_add(1));
        // Both are read at once, and to their end: git writing to one that
        // isn't read would wait for good. Past `most`, git is stopped.
        let read_out = async {
            let mut out = Vec::new();
            (&mut stdout).take(over).read_to_end(&mut out).await?;
            if out.len() > most {
                child.start_kill()?;
            }
            Ok::<_, io::Error>(out)
        };
        let read_said = async {
            let mut said = Vec::new();
            (&mut stderr).take(MOST_SAID).read_to_end(&mut said).await?;
            tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await?;
            Ok::<_, io::Error>(said)
        };
        let (out, said) = tokio::join!(read_out, read_said);
        let (out, said) = (out?, said?);
        if out.len() > most {
            return Ok(None);
        }
        let status = child.wait().await?;
        Ok::<_, io::Error>(Some(std::process::Output {
            status,
            stdout: out,
            stderr: said,
        }))
    };
    let ended = timeout(GIT_TIMEOUT, run)
        .await
        .map_err(|_slow| format!("`git {}` took too long", args.join(" ")))?
        .map_err(|e| format!("git can't be started: {e}"))?;
    ended.map(|out| finished(args, out)).transpose()
}

/// Run one of Forge's own git commands with `input` on its stdin; its
/// stdout, or why it failed.
async fn git_input(
    cwd: &Path,
    env: &[(String, String)],
    args: &[&str],
    input: &str,
) -> Result<String, String> {
    git_fed(cwd, env, args, input, Fed::Stdin).await
}

/// Where a git command is given what Forge writes to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fed {
    /// Its stdin.
    Stdin,
    /// Its file 3, which git and what it starts inherit, for a credential
    /// helper to read; its stdin is empty.
    Fd3,
}

/// How `/bin/sh` starts git with what's written to it on file 3: the
/// shell's stdin is moved there, and git's is empty.
const ON_FD3: &str = r#"exec 3<&0 </dev/null; exec git "$@""#;

/// Run one of Forge's own git commands with `input` given to it as `fed`
/// says; its stdout, or why it failed.
async fn git_fed(
    cwd: &Path,
    env: &[(String, String)],
    args: &[&str],
    input: &str,
    fed: Fed,
) -> Result<String, String> {
    use tokio::io::AsyncWriteExt;
    if matches!(fed, Fed::Fd3) && env.iter().any(|(k, _)| k == walled::MARK) {
        return Err("a walled git is given nothing on file 3".into());
    }
    let mut cmd = command(cwd, env, args, fed);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let run = async {
        let mut child = process::spawn(&mut cmd)?;
        let stdin = child.stdin.take();
        let input = input.as_bytes().to_vec();
        // Written while the output is read: either can fill its pipe.
        let writing = tokio::spawn(async move {
            if let Some(mut stdin) = stdin {
                let _ = stdin.write_all(&input).await;
            }
        });
        let out = child.wait_with_output().await;
        let _ = writing.await;
        out
    };
    let out = timeout(GIT_TIMEOUT, run)
        .await
        .map_err(|_slow| format!("`git {}` took too long", args.join(" ")))?
        .map_err(|e| format!("git can't be started: {e}"))?;
    let out = finished(args, out)?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

/// One line for each item, `suffix` after it: a git command's stdin.
fn lines<'a>(items: impl IntoIterator<Item = &'a str>, suffix: &str) -> String {
    let mut text = String::new();
    for item in items {
        text.push_str(item);
        text.push_str(suffix);
        text.push('\n');
    }
    text
}

fn command(cwd: &Path, env: &[(String, String)], args: &[&str], fed: Fed) -> Command {
    let wall = env.iter().rev().find(|(k, _)| k == walled::MARK);
    let mut path = absolute_path(env);
    // Nor in the folder a bot wrote, or its repository.
    if let Some((_, marked)) = wall {
        let written = walled::written(marked);
        let inside = |f: &str| {
            let real = Path::new(f)
                .canonicalize()
                .unwrap_or_else(|_| PathBuf::from(f));
            written
                .iter()
                .any(|w| Path::new(f).starts_with(w) || real.starts_with(w))
        };
        let outside = path.split(':').filter(|f| !inside(f));
        path = outside.collect::<Vec<_>>().join(":");
    }
    let mut cmd = match (wall, fed) {
        // Where a sandboxed bot may have written: walled, git alone.
        (Some((_, marked)), _) => {
            let git = on_path(&path).unwrap_or_else(|| PathBuf::from("/usr/bin/git"));
            let mut cmd = Command::new(SANDBOX_EXEC);
            cmd.args(walled::args(marked, &git));
            cmd
        }
        (None, Fed::Stdin) => Command::new("git"),
        (None, Fed::Fd3) => {
            let mut sh = Command::new("/bin/sh");
            sh.args(["-c", ON_FD3, "git"]);
            sh
        }
    };
    cmd.args(args)
        .current_dir(cwd)
        .env_clear()
        .envs(
            env.iter()
                .filter(|(k, _)| k != walled::MARK)
                .map(|(k, v)| (k, v)),
        )
        .env("PATH", path)
        .kill_on_drop(true);
    cmd
}

/// The `git` the first folder of `path` that has one holds.
fn on_path(path: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    path.split(':')
        .map(|dir| Path::new(dir).join("git"))
        .find(|git| {
            std::fs::metadata(git).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

/// The folders of `env`'s `PATH` named from `/`: one named from where git
/// runs, a project's `node_modules/.bin` or an empty entry, is a folder a
/// bot can write, and the `git` there would be forged's, its token too.
fn absolute_path(env: &[(String, String)]) -> String {
    let path = env.iter().rev().find(|(k, _)| k == "PATH");
    let folders = path.map_or("", |(_, v)| v.as_str()).split(':');
    // Nor a temporary folder, where a sandboxed bot may have put a `git`.
    let temp = crate::platform::sandbox::writable_temp();
    let reachable = |f: &str| {
        let real = Path::new(f)
            .canonicalize()
            .unwrap_or_else(|_| PathBuf::from(f));
        temp.iter()
            .any(|t| Path::new(f).starts_with(t) || real.starts_with(t))
    };
    let absolute: Vec<&str> = folders
        .filter(|f| f.starts_with('/') && !reachable(f))
        .collect();
    if absolute.is_empty() {
        "/usr/bin:/bin".into()
    } else {
        absolute.join(":")
    }
}

/// What a finished git command wrote to stdout, or why it failed.
fn finished(args: &[&str], out: std::process::Output) -> Result<Vec<u8>, String> {
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(failed(args, &out))
    }
}

/// Why a git command that ended as `out` failed, in its first words.
fn failed(args: &[&str], out: &std::process::Output) -> String {
    let err = String::from_utf8_lossy(&out.stderr);
    let first = said(err.lines().next().unwrap_or(""));
    format!("`git {}` failed: {first}", args.join(" "))
}

/// The most of a line of git's that Forge says.
const MOST_OF_A_LINE: usize = 300;

/// A line git wrote, as Forge says it: trimmed, at most
/// [`MOST_OF_A_LINE`] characters, and each a screen wouldn't show as it
/// is (a control character, a tab, one that reorders text or is drawn as
/// nothing) escaped, so what a repository or a server has git say (a
/// `remote:` line) can't change your terminal or turn its text around.
/// Letters besides ASCII stay: a branch may be named `özel`.
pub(crate) fn said(line: &str) -> String {
    let mut out = String::new();
    for c in line.trim().chars().take(MOST_OF_A_LINE) {
        let plain = c == ' ' || !c.is_whitespace();
        if plain && forge_core::template::unfit(c).is_none() {
            out.push(c);
        } else {
            out.extend(c.escape_unicode());
        }
    }
    out
}

#[cfg(test)]
mod tests;
