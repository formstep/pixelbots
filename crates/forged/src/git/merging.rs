//! How a card's branch comes into the branch it goes back to (spec §7.1):
//! the merge, made as objects alone so that no file and no branch changes
//! ([`merged`], [`write`]); the merge the other way, whose conflicts a bot
//! solves in the card's copy ([`begin`], [`marked`], [`quit`]); and the one
//! move of your branch, with your checkout's files ([`bring_in`]).
//!
//! No force, no hook, no filter and no merge driver: `env` must come from
//! [`super::safe_env`]. When any of this is done, and what comes of it, is
//! `copies::arriving`'s.

use super::{copying, git, git_raw, output, step};
use std::collections::HashSet;
use std::path::Path;

/// What merging one commit into another comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Merged {
    /// The tree of both, written.
    Fits { tree: String },
    /// They change these files in ways that don't go together.
    Conflicts(Vec<String>),
}

/// Merge the commits `ours` and `theirs`, writing objects only.
pub async fn merged(
    dir: &Path,
    env: &[(String, String)],
    ours: &str,
    theirs: &str,
) -> Result<Merged, String> {
    let args = [
        "merge-tree",
        "--write-tree",
        "-z",
        "--name-only",
        "--no-messages",
        ours,
        theirs,
    ];
    let out = output(dir, env, &args).await?;
    // 1 says there are conflicts; anything above, that it couldn't merge.
    let conflicts = match out.status.code() {
        Some(0) => false,
        Some(1) => true,
        _ => return Err(super::failed(&args, &out)),
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let mut parts = text.split('\0').filter(|part| !part.is_empty());
    let tree = parts.next().ok_or("git merged into no tree")?.to_string();
    Ok(if conflicts {
        Merged::Conflicts(parts.map(String::from).collect())
    } else {
        Merged::Fits { tree }
    })
}

/// Write the commit that merges `theirs` into `ours` as `tree`: Forge's,
/// saying `message`.
pub async fn write(
    dir: &Path,
    env: &[(String, String)],
    tree: &str,
    (ours, theirs): (&str, &str),
    message: &str,
) -> Result<String, String> {
    let said = step::Said {
        bot: "forge",
        message,
    };
    step::write(dir, env, tree, &[ours, theirs], said).await
}

/// Begin to merge the commit `theirs` into the branch the worktree `top` is
/// on, and leave it there with both sides marked in the files they conflict
/// in. Nothing is committed.
pub async fn begin(top: &Path, env: &[(String, String)], theirs: &str) -> Result<(), String> {
    // Git merges for somebody it knows only, also where it commits nothing.
    let args = [
        "-c",
        "user.name=Forge",
        "-c",
        "user.email=forge@localhost",
        "merge",
        "--quiet",
        "--no-commit",
        "--no-ff",
        theirs,
    ];
    let out = output(top, env, &args).await?;
    // It ends with 1 on conflicts, as on much else.
    if under_way(top, env).await.as_deref() == Some(theirs) {
        return Ok(());
    }
    Err(super::failed(&args, &out))
}

/// The commit whose merge in the worktree `top` isn't finished.
pub async fn under_way(top: &Path, env: &[(String, String)]) -> Option<String> {
    let head = ["rev-parse", "-q", "--verify", "MERGE_HEAD"];
    git(top, env, &head).await.ok()
}

/// Have the worktree `top` forget the merge under way, its files as they
/// are.
pub async fn quit(top: &Path, env: &[(String, String)]) -> Result<(), String> {
    git(top, env, &["merge", "--quit"]).await.map(drop)
}

/// The most of a file that's looked through for marks.
const MOST_READ: u64 = 16 << 20;

/// The files of the merge under way in `top` that still have both sides
/// marked in them: a commit of those would keep the marks.
pub async fn marked(top: &Path, env: &[(String, String)]) -> Result<Vec<String>, String> {
    // Those the merge left unmerged; `resolve-undo` has them once added.
    let mut files = HashSet::new();
    for args in [
        &["ls-files", "--unmerged", "-z"][..],
        &["ls-files", "--resolve-undo", "-z"],
    ] {
        let listed = git_raw(top, env, args).await?;
        for entry in listed.split(|b| *b == 0).filter(|e| !e.is_empty()) {
            // `<mode> <id> <stage>\t<path>`
            let entry = String::from_utf8_lossy(entry);
            files.extend(entry.split_once('\t').map(|(_, path)| path.to_string()));
        }
    }
    let top = top.to_path_buf();
    let look = move || {
        let mut marked: Vec<String> = files
            .into_iter()
            .filter(|path| has_marks(&top.join(path)))
            .collect();
        marked.sort();
        marked
    };
    let looked = tokio::task::spawn_blocking(look).await;
    looked.map_err(|e| format!("its files can't be looked through: {e}"))
}

/// Whether the file at `path` has a line that begins a side of a conflict
/// and one that ends it. One that's a link isn't followed.
fn has_marks(path: &Path) -> bool {
    use std::io::Read;
    let is_file = path.symlink_metadata().is_ok_and(|m| m.is_file());
    let Some(file) = is_file.then(|| std::fs::File::open(path).ok()).flatten() else {
        return false;
    };
    let mut text = Vec::new();
    if file.take(MOST_READ).read_to_end(&mut text).is_err() {
        return false;
    }
    let has = |mark: &[u8]| {
        text.split(|b| *b == b'\n')
            .any(|line| line.starts_with(mark))
    };
    has(b"<<<<<<< ") && has(b">>>>>>> ")
}

/// One move of a branch: from the commit it was merged at to the merge.
#[derive(Debug, Clone, Copy)]
pub struct Move<'a> {
    /// The branch, by its short name.
    pub branch: &'a str,
    pub from: &'a str,
    pub to: &'a str,
}

/// Why a branch didn't move. Nothing has changed then, but for
/// [`NotIn::Stays`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotIn {
    /// It isn't where it was merged at any more.
    Moved,
    /// It's gone.
    Gone,
    /// These files of yours are in the way.
    InTheWay(Vec<String>),
    /// Git wouldn't, and why.
    Refused(String),
    /// Git wouldn't change your files, and why, nor move the branch back:
    /// it's at the merge.
    Stays(String),
}

/// Move the branch as `step` says, if it's still at `step.from`, and with it
/// the files of the checkout `on_it`, which is on that branch. One that has
/// moved there already, by a forged that was stopped then, has its files
/// brought along as far as they aren't.
pub async fn bring_in(
    dir: &Path,
    env: &[(String, String)],
    on_it: Option<&Path>,
    step: Move<'_>,
) -> Result<(), NotIn> {
    let refused = NotIn::Refused;
    let found = copying::branch(dir, env, step.branch).await;
    let at = found.map_err(refused)?.ok_or(NotIn::Gone)?.tip;
    let to_there = [step.from, step.to];
    if at == step.to {
        return match on_it {
            Some(files) => along(files, env, to_there).await.map_err(refused),
            None => Ok(()),
        };
    }
    if at != step.from {
        return Err(NotIn::Moved);
    }
    if let Some(files) = on_it {
        let yours = in_the_way(files, env, step.from, step.to).await;
        let yours = yours.map_err(refused)?;
        if !yours.is_empty() {
            return Err(NotIn::InTheWay(yours));
        }
        // A file that was only touched isn't one you changed.
        let _ = git(files, env, &["update-index", "-q", "--refresh"]).await;
        let [from, to] = to_there;
        let would = ["read-tree", "-n", "-m", "-u", from, to];
        git(files, env, &would).await.map_err(refused)?;
    }
    // The branch first: git moves it only from `from`, whoever else moves
    // it now. A forged stopped after this brings the files along as it
    // starts, above.
    let full = format!("refs/heads/{}", step.branch);
    let message = "forge: a card's work comes in";
    let moves = ["update-ref", "-m", message, &full, step.to, step.from];
    if let Err(why) = git(dir, env, &moves).await {
        let now = copying::branch(dir, env, step.branch).await;
        return Err(match now {
            Ok(Some(now)) if now.tip == step.from => refused(why),
            Ok(None) => NotIn::Gone,
            _ => NotIn::Moved,
        });
    }
    if let Some(files) = on_it
        && let Err(why) = along(files, env, to_there).await
    {
        // You changed one in that moment.
        let message = "forge: a card's work didn't come in";
        let back = ["update-ref", "-m", message, &full, step.from, step.to];
        return Err(match git(dir, env, &back).await {
            Ok(_) => NotIn::Refused(why),
            Err(e) => NotIn::Stays(format!("{why}\n{e}")),
        });
    }
    Ok(())
}

/// Bring the files and index of the checkout `files` along from the first
/// commit to the second, over nothing that isn't as either has it.
async fn along(
    files: &Path,
    env: &[(String, String)],
    [from, to]: [&str; 2],
) -> Result<(), String> {
    let args = ["read-tree", "-m", "-u", from, to];
    git(files, env, &args).await.map(drop)
}

/// The files of yours in the checkout `files` that a change from commit
/// `from` to commit `to` would write over: changed and not committed, or
/// there without Git tracking them, ignored ones too.
pub async fn in_the_way(
    files: &Path,
    env: &[(String, String)],
    from: &str,
    to: &str,
) -> Result<Vec<String>, String> {
    let changes = step::changed(files, env, from, to).await?;
    yours_among(files, env, &changes.into_iter().collect()).await
}

/// The files of yours in the checkout `files` that a change of the paths
/// `changes` would write over.
pub async fn yours_among(
    files: &Path,
    env: &[(String, String)],
    changes: &HashSet<String>,
) -> Result<Vec<String>, String> {
    let folders: HashSet<&str> = changes.iter().flat_map(|path| above(path)).collect();
    let mut yours: Vec<String> = copying::uncommitted(files, env).await?;
    // One below a file that comes is in the way too, and so is one in place
    // of the folder of one.
    yours.retain(|path| {
        changes.contains(path)
            || folders.contains(path.as_str())
            || above(path).any(|folder| changes.contains(folder))
    });
    for path in changes {
        // What Git ignores is in no list of what you changed.
        let there = files.join(path).symlink_metadata().is_ok();
        if there && !yours.contains(path) && !copying::tracks(files, env, path).await? {
            yours.push(path.clone());
        }
    }
    yours.sort();
    Ok(yours)
}

/// The folders above `path`, a path as Git names one.
fn above(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/').map(|(at, _)| &path[..at])
}

#[cfg(test)]
mod tests;
