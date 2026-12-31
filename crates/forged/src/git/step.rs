//! forged's commit of a workflow step's work (ADR 14). A step's bot
//! changes files on its workflow run's branch, and may not move a ref
//! there; when its run completes, Forge's git, walled as it is for a
//! snapshot (ADR 11), writes the commit. The branch moves after the move
//! is recorded as the step's run's, so a look at the branches never sees
//! the commit before Forge knows whose it is. A check's commands run on
//! the branch's commit ([`tip`]), and the worktree is put back to it after
//! ([`restore`]), so what they left behind is nobody's work.

use super::{git, git_input, git_most, output, said};
use std::fmt::Write as _;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// A step's commit, written and not yet on its branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    pub sha: String,
    /// The commit the branch is at, which it moves from.
    pub parent: String,
    /// The branch's full name (`refs/heads/forge/build-feature-3`).
    pub branch: String,
}

/// Who a step's commit is by, and what it says.
#[derive(Debug, Clone, Copy)]
pub struct Said<'a> {
    /// The bot, as the commit's author.
    pub bot: &'a str,
    pub message: &'a str,
}

/// Write the commit of what changed in the worktree `top` since the
/// commit its branch `branch` is at; none if nothing did. If what's there
/// merges the commit `merging`, that's its second parent. `env` walls
/// Forge's git there.
pub async fn commit(
    top: &Path,
    env: &[(String, String)],
    branch: &str,
    said: Said<'_>,
    merging: Option<&str>,
) -> Result<Option<Work>, String> {
    let branch = on(top, env, branch).await?;
    let parent = git(top, env, &["rev-parse", "--verify", "-q", &branch]).await?;
    git(top, env, &["add", "-A"]).await?;
    let tree = git(top, env, &["write-tree"]).await?;
    let before = git(top, env, &["rev-parse", &format!("{parent}^{{tree}}")]).await?;
    // A merge is a commit also where it changes no file.
    if tree == before && merging.is_none() {
        return Ok(None);
    }
    let mut parents = vec![parent.as_str()];
    parents.extend(merging);
    let sha = write(top, env, &tree, &parents, said).await?;
    Ok(Some(Work {
        sha,
        parent,
        branch,
    }))
}

/// Write the commit of `tree` with `parents`, in order; its sha. No branch
/// has it yet.
pub(super) async fn write(
    dir: &Path,
    env: &[(String, String)],
    tree: &str,
    parents: &[&str],
    said: Said<'_>,
) -> Result<String, String> {
    let when = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let mut text = format!("tree {tree}\n");
    for parent in parents {
        let _ = writeln!(text, "parent {parent}");
    }
    let bot = said.bot;
    let _ = write!(
        text,
        "author {bot} <{bot}@forge.invalid> {when} +0000\n\
         committer Forge <forge@localhost> {when} +0000\n\n{}\n",
        said.message
    );
    let write = ["hash-object", "-t", "commit", "-w", "--stdin"];
    git_input(dir, env, &write, &text).await
}

/// Move the branch to `work`'s commit, if it's still where the commit was
/// made from; nothing if it's there already.
pub async fn land(top: &Path, env: &[(String, String)], work: &Work) -> Result<(), String> {
    let now = git(top, env, &["rev-parse", "--verify", "-q", &work.branch]).await?;
    if now == work.sha {
        return Ok(());
    }
    if now != work.parent {
        return Err(format!(
            "it moved to {now}, from {} where the commit was made",
            work.parent
        ));
    }
    // The worktree's index is the commit's tree already: `commit` added
    // the step's files to it.
    let to = ["update-ref", &work.branch, &work.sha, &work.parent];
    let ended = output(top, env, &to).await?;
    if ended.status.success() {
        return Ok(());
    }
    // Without the command, whose commit is another each time it's tried: the
    // same reason is said once.
    let why = String::from_utf8_lossy(&ended.stderr);
    Err(said(why.lines().next().unwrap_or("git didn't say why")))
}

/// The full name of `branch`, if the worktree `top` has it checked out.
pub async fn on(top: &Path, env: &[(String, String)], branch: &str) -> Result<String, String> {
    let branch = format!("refs/heads/{branch}");
    let checked_out = git(top, env, &["symbolic-ref", "-q", "HEAD"]).await;
    if checked_out.as_deref() != Ok(branch.as_str()) {
        return Err(format!("the worktree isn't on `{branch}` any more"));
    }
    Ok(branch)
}

/// What changes from commit `from` to commit `to` in the repository of
/// `top`: `git diff` with no lines around a change, renames found, every
/// file as text (an attribute or a NUL byte doesn't make one a binary that
/// shows no line), and no program of a diff or a text conversion a config
/// names; `None` if it's more than `most` bytes.
pub async fn diff(
    top: &Path,
    env: &[(String, String)],
    from: &str,
    to: &str,
    most: usize,
) -> Result<Option<String>, String> {
    let args = [
        "diff",
        "--text",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--find-renames",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        "-U0",
        "--end-of-options",
        from,
        to,
        "--",
    ];
    let out = git_most(top, env, &args, most).await?;
    Ok(out.map(|bytes| String::from_utf8_lossy(&bytes).into_owned()))
}

/// The commit the worktree `top` is at.
pub async fn tip(top: &Path, env: &[(String, String)]) -> Result<String, String> {
    git(top, env, &["rev-parse", "--verify", "-q", "HEAD"]).await
}

/// The most bytes of path names [`changed`] reads.
const MOST_NAMES: usize = 1 << 20;

/// The paths that differ between commits `from` and `to` in the repository
/// of `top`, as git names them: a renamed file is its two paths. A path
/// that isn't UTF-8, or more than [`MOST_NAMES`] bytes of them, is an
/// error.
pub async fn changed(
    top: &Path,
    env: &[(String, String)],
    from: &str,
    to: &str,
) -> Result<Vec<String>, String> {
    let args = [
        "diff",
        "--name-only",
        "-z",
        "--no-renames",
        "--no-ext-diff",
        "--no-textconv",
        "--end-of-options",
        from,
        to,
        "--",
    ];
    let Some(out) = git_most(top, env, &args, MOST_NAMES).await? else {
        let most = MOST_NAMES >> 20;
        return Err(format!("the paths from {from} to {to} are over {most} MB"));
    };
    out.split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| {
            String::from_utf8(p.to_vec())
                .map_err(|_not_utf8| format!("a path from {from} to {to} isn't UTF-8"))
        })
        .collect()
}

/// Put the files and index of the worktree `top` at the commit `at`, with
/// no file git doesn't ignore beside them, and leave its branch where it
/// is: `HEAD` doesn't move, so a forged stopped meanwhile finds the branch
/// as it was.
pub async fn put_files(top: &Path, env: &[(String, String)], at: &str) -> Result<(), String> {
    git(top, env, &["read-tree", "-u", "--reset", at]).await?;
    git(top, env, &["clean", "-q", "-f", "-d"]).await.map(drop)
}

/// Make each of `paths` in the worktree `top` and its index as it is at
/// the commit `at`: its file if `at` has one, none if not. Each must be a
/// path `at` or the index has; each is a path, never a pattern. The branch
/// doesn't move.
pub async fn bring(
    top: &Path,
    env: &[(String, String)],
    at: &str,
    paths: &[String],
) -> Result<(), String> {
    let source = format!("--source={at}");
    let args = [
        "--literal-pathspecs",
        "restore",
        &source,
        "--staged",
        "--worktree",
        "--pathspec-from-file=-",
        "--pathspec-file-nul",
    ];
    git_input(top, env, &args, &paths.join("\0"))
        .await
        .map(drop)
}

/// Put the worktree `top` back to the commit `at`: its files and index as
/// the commit has them, and no file git doesn't ignore beside them.
pub async fn restore(top: &Path, env: &[(String, String)], at: &str) -> Result<(), String> {
    git(top, env, &["reset", "-q", "--hard", at]).await?;
    git(top, env, &["clean", "-q", "-f", "-d"]).await.map(drop)
}
