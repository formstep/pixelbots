//! Putting a snapshot back (spec §8.6, `/git restore`). Everything it puts
//! back is checked before anything is touched; what is there is saved
//! first as another snapshot, which the caller records before the restore
//! goes on, so a restore that fails halfway can be undone too. Then the
//! refs move in one transaction, the stash entries come back, and the
//! files.

use super::refs::{list, stash_entries};
use super::snapshot::{Snapshot, snapshot};
use super::{git, git_input, lines};
use forge_core::git::{RefAtRisk, RefName, Saved, SnapshotKind};
use std::collections::HashSet;
use std::fmt::Write as _;

/// A restore, checked and ready to make.
#[derive(Debug)]
pub struct Restore<'a> {
    snap: &'a Snapshot,
    /// The `update-ref --stdin` lines that put the refs back.
    updates: String,
    /// The refs they move.
    moved: Vec<RefAtRisk>,
    /// The stash entries that aren't in the stash now, oldest first.
    stashes: Vec<&'a str>,
}

/// Check that `snap` can be put back, touching nothing: every commit it
/// needs is in the repository, a stash entry's commit is one, and git
/// takes every ref it puts back, by name and by lock (a transaction
/// prepared and aborted).
pub async fn check_restore<'a>(
    snap: &'a Snapshot,
    env: &[(String, String)],
) -> Result<Restore<'a>, String> {
    let repo = &snap.repo;
    let listed = list(repo, env).await?;
    let mut updates = String::new();
    let mut moved = Vec::new();
    let mut needed: Vec<&str> = std::iter::once(snap.commit.as_str())
        .chain(snap.head.as_deref())
        .collect();
    for saved in &snap.saved {
        let Saved::Ref { name, commit } = saved else {
            continue;
        };
        if !puts_back(name) {
            continue;
        }
        needed.push(commit);
        let there = listed.iter().find(|r| &r.name == name);
        if there.is_some_and(|r| r.symref.is_none() && r.commit.as_ref() == Some(commit)) {
            continue;
        }
        // The ref itself, even if it's now a symbolic one.
        let _ = writeln!(updates, "update {name} {commit}");
        moved.push(RefAtRisk::Ref(name.as_str().into()));
    }
    let now: HashSet<String> = stash_entries(repo, env, &listed)
        .await?
        .into_iter()
        .collect();
    let mut stashes: Vec<(usize, &str)> = snap
        .saved
        .iter()
        .filter_map(|saved| match saved {
            Saved::Stash { stash, commit } if !now.contains(commit) => {
                Some((*stash, commit.as_str()))
            }
            _ => None,
        })
        .collect();
    stashes.sort_unstable_by_key(|(stash, _)| std::cmp::Reverse(*stash));
    let stashes: Vec<&str> = stashes.into_iter().map(|(_, commit)| commit).collect();
    let objects: Vec<&str> = needed
        .iter()
        .copied()
        .chain(stashes.iter().copied())
        .collect();
    if let Some(object) = not_commits(repo, env, &objects).await?.first() {
        return Err(format!(
            "it needs commit {object}, which isn't in the repository"
        ));
    }
    // A stash entry is a commit with the index as its second parent. One
    // without (a plain commit a bot put in the stash's reflog) can't go
    // back in the stash; the snapshot still keeps it, and the rest of the
    // restore goes on.
    let seconds: Vec<String> = stashes.iter().map(|c| format!("{c}^2")).collect();
    let seconds: Vec<&str> = seconds.iter().map(String::as_str).collect();
    let plain = not_commits(repo, env, &seconds).await?;
    let stashes: Vec<&str> = stashes
        .into_iter()
        .filter(|c| !plain.contains(&format!("{c}^2").as_str()))
        .collect();
    if !updates.is_empty() {
        let dry_run = format!("start\n{updates}prepare\nabort\n");
        git_input(
            repo,
            env,
            &["update-ref", "--no-deref", "--stdin"],
            &dry_run,
        )
        .await?;
    }
    Ok(Restore {
        snap,
        updates,
        moved,
        stashes,
    })
}

impl Restore<'_> {
    /// Save what is there now as the snapshot `name`: the refs this moves
    /// and, if it puts files back, the worktree and the branch it resets.
    pub async fn save_before(
        &self,
        name: &str,
        env: &[(String, String)],
    ) -> Result<Snapshot, String> {
        let snap = self.snap;
        let moved: Vec<RefAtRisk> = self
            .moved
            .iter()
            .cloned()
            .chain(
                snap.branch
                    .iter()
                    .filter(|_| snap.files)
                    .map(|b| RefAtRisk::Branch(b.clone())),
            )
            .collect();
        let kind = SnapshotKind::Restore;
        snapshot(
            &snap.repo,
            "git restore",
            kind,
            &moved,
            name,
            env,
            snap.files,
        )
        .await
    }

    /// Put the snapshot back: the refs it kept, each at its commit, in one
    /// transaction (a tag that moved comes back as a lightweight one); the
    /// stash entries no longer in the stash; then, if it holds the files,
    /// the branch and its commit, and the files as unstaged changes. Files
    /// made since the snapshot are left alone.
    pub async fn apply(self, env: &[(String, String)]) -> Result<(), String> {
        let snap = self.snap;
        let repo = &snap.repo;
        let message = format!("restored by Forge from {}", snap.git_ref);
        if !self.updates.is_empty() {
            let update = ["update-ref", "--no-deref", "-m", &message, "--stdin"];
            git_input(repo, env, &update, &self.updates).await?;
        }
        // As `git stash store` does, but on `refs/stash` itself: if a bot
        // made it a symbolic ref, the entries mustn't move its target.
        for commit in self.stashes {
            let store = ["update-ref", "--no-deref", "--create-reflog", "-m"];
            let store = [&store[..], &[&message, "refs/stash", commit]].concat();
            git(repo, env, &store).await?;
        }
        if !snap.files {
            return Ok(());
        }
        match (&snap.branch, &snap.head) {
            (Some(branch), Some(head)) => {
                git(repo, env, &["checkout", "-q", "-f", "-B", branch, head]).await?;
            }
            (None, Some(head)) => {
                git(repo, env, &["checkout", "-q", "-f", "--detach", head]).await?;
            }
            _ => {}
        }
        git(repo, env, &["checkout", "-q", &snap.commit, "--", "."]).await?;
        if snap.head.is_some() {
            git(repo, env, &["reset", "-q"]).await?;
        }
        Ok(())
    }
}

/// Those of `objects` that aren't commits in the repository.
async fn not_commits<'o>(
    repo: &std::path::Path,
    env: &[(String, String)],
    objects: &[&'o str],
) -> Result<Vec<&'o str>, String> {
    if objects.is_empty() {
        return Ok(Vec::new());
    }
    let input = lines(objects.iter().copied(), "");
    let kinds = git_input(
        repo,
        env,
        &["cat-file", "--batch-check=%(objecttype)"],
        &input,
    )
    .await?;
    let mut kinds = kinds.lines();
    Ok(objects
        .iter()
        .copied()
        .filter(|_| kinds.next() != Some("commit"))
        .collect())
}

/// Whether a restore puts a ref it saved back where it was: a local ref,
/// not a remote-tracking one (the remote has moved on), not the stash
/// (its entries are put back one by one), and never Forge's own.
fn puts_back(name: &str) -> bool {
    let name = RefName::from(name);
    name.starts_with("refs/")
        && !name.starts_with("refs/remotes/")
        && !name.starts_with("refs/forge/")
        && !name.is("refs/stash")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_restore_puts_back_local_refs_only() {
        for name in ["refs/heads/x", "refs/tags/v1", "refs/notes/commits"] {
            assert!(puts_back(name), "{name}");
        }
        for name in [
            "refs/remotes/origin/main",
            "refs/stash",
            "refs/Stash",
            "refs/forge/snapshots/1",
            "refs/Forge/snapshots/1",
            "stash@{0}",
        ] {
            assert!(!puts_back(name), "{name}");
        }
    }
}
