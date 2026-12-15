//! Putting a snapshot back (spec §8.6, `/git restore`). Everything it puts
//! back is checked before anything is touched; what is there is saved
//! first as another snapshot, which the caller records before the restore
//! goes on, so a restore that fails halfway can be undone too. Then the
//! refs move in one transaction, the stash entries come back, and the
//! files.

use super::refs::{list, stash_entries};
use super::snapshot::{Snapshot, snapshot};
use super::{git, git_input, lines};
use forge_core::git::{RefName, Saved, SnapshotKind};
use std::collections::HashSet;
use std::fmt::Write as _;

/// A restore, checked and ready to make.
#[derive(Debug)]
pub struct Restore<'a> {
    snap: &'a Snapshot,
    /// The `update-ref --stdin` lines that put the refs back.
    updates: String,
    /// What the refs it moves (and, if it puts files back, the branch it
    /// resets) hold now: saved first, so the restore can be undone.
    before: Vec<Saved>,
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
    let mut moved: Vec<RefName> = Vec::new();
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
        moved.push(name.as_str().into());
    }
    moved.extend(
        snap.branch
            .iter()
            .filter(|_| snap.files)
            .map(|b| RefName::from(format!("refs/heads/{b}"))),
    );
    // Nothing is saved, so nothing changes, beside a ref that leads to an
    // object that's gone.
    if !moved.is_empty()
        && let Some(broken) = listed.iter().find(|r| r.broken)
    {
        return Err(format!(
            "{} leads to an object that isn't in the repository (`git for-each-ref` lists it)",
            broken.name
        ));
    }
    let before: Vec<Saved> = listed
        .iter()
        .filter(|r| moved.iter().any(|m| m.is(&r.name)))
        .filter_map(|r| {
            Some(Saved::Ref {
                name: r.name.clone(),
                commit: r.commit.clone()?,
            })
        })
        .collect();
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
        before,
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
        let kind = SnapshotKind::Restore;
        let before = self.before.clone();
        snapshot(
            &snap.repo,
            "git restore",
            kind,
            before,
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
    use crate::git::safe_env;
    use crate::git::tests::run_git;
    use forge_core::git::Destructive;
    use forge_core::permissions::Hooks;

    /// A restore saves what it moves first; beside a ref that leads to an
    /// object that's gone it couldn't, so it doesn't start.
    #[tokio::test]
    async fn a_restore_doesnt_start_beside_a_broken_ref() {
        let repo = tempfile::tempdir().unwrap();
        let dir = repo.path();
        run_git(dir, &["init", "-q", "-b", "main"]);
        run_git(dir, &["commit", "-q", "--allow-empty", "-m", "one"]);
        run_git(dir, &["tag", "v1"]);
        let commit = std::process::Command::new("git")
            .args(["rev-parse", "v1"])
            .current_dir(dir)
            .output()
            .unwrap();
        let commit = String::from_utf8(commit.stdout).unwrap().trim().to_string();
        let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
        let env = safe_env(dir, &env, Hooks::Off).await;
        let snap = Snapshot {
            git_ref: "refs/forge/snapshots/t".into(),
            repo: dir.to_path_buf(),
            commit: commit.clone(),
            head: Some(commit.clone()),
            branch: Some("main".into()),
            kind: SnapshotKind::Before(Destructive::DeleteRef),
            command: "git tag -d v1".into(),
            saved: vec![Saved::Ref {
                name: "refs/tags/v1".into(),
                commit,
            }],
            files: false,
        };
        run_git(dir, &["tag", "-d", "v1"]);
        let gone = "1234567890123456789012345678901234567890\n";
        std::fs::write(dir.join(".git/refs/tags/gone"), gone).unwrap();
        let failed = check_restore(&snap, &env).await.unwrap_err();
        assert!(
            failed.contains("refs/tags/gone") && failed.contains("for-each-ref"),
            "{failed}"
        );
        std::fs::remove_file(dir.join(".git/refs/tags/gone")).unwrap();
        let restore = check_restore(&snap, &env).await.unwrap();
        restore.apply(&env).await.unwrap();
        let back = std::process::Command::new("git")
            .args(["rev-parse", "v1"])
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(back.status.success());
    }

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
