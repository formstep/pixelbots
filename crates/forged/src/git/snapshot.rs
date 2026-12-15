//! Snapshots (spec §8.6): a commit of the whole worktree, untracked files
//! included, whose parents are `HEAD` and any ref the command could lose,
//! saved under `refs/forge/snapshots/` before a destructive git command;
//! and restoring one.

use super::{SNAPSHOT_REFS, git};
use forge_core::git::{RefAtRisk, RefName, SnapshotKind};
use forge_store::git_snapshots::{GitSnapshot, NewGitSnapshot};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// A snapshot saved before a destructive git command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    /// The ref, under `refs/forge/snapshots/`.
    pub git_ref: String,
    /// The repo's top folder.
    pub repo: PathBuf,
    /// The snapshot commit: the worktree, untracked files included.
    pub commit: String,
    /// `HEAD` then, if the repo had a commit.
    pub head: Option<String>,
    /// The branch checked out then, if any.
    pub branch: Option<String>,
    /// Why it was saved.
    pub kind: SnapshotKind,
    /// The command it was saved before, as Forge shows it.
    pub command: String,
    /// Other refs the command could lose, with what they pointed at.
    pub saved: Vec<(String, String)>,
}

impl Snapshot {
    /// The snapshot as the store keeps it; `repo` is its folder as text.
    pub fn to_store<'a>(
        &'a self,
        repo: &'a str,
        run_id: Option<&'a str>,
        project: Option<&'a str>,
    ) -> NewGitSnapshot<'a> {
        NewGitSnapshot {
            git_ref: &self.git_ref,
            repo,
            commit: &self.commit,
            head: self.head.as_deref(),
            branch: self.branch.as_deref(),
            kind: self.kind,
            command: &self.command,
            saved: &self.saved,
            run_id,
            project,
        }
    }

    /// A snapshot as the store kept it.
    pub fn from_store(s: &GitSnapshot) -> Self {
        Self {
            git_ref: s.git_ref.clone(),
            repo: PathBuf::from(&s.repo),
            commit: s.commit.clone(),
            head: s.head.clone(),
            branch: s.branch.clone(),
            kind: s.kind,
            command: s.command.clone(),
            saved: s.saved.clone(),
        }
    }
}

/// Save the worktree and the refs `command` could lose, as `name`.
pub async fn snapshot(
    cwd: &Path,
    command: &str,
    kind: SnapshotKind,
    refs: &[RefAtRisk],
    name: &str,
    env: &[(String, String)],
) -> Result<Snapshot, String> {
    let repo = PathBuf::from(git(cwd, env, &["rev-parse", "--show-toplevel"]).await?);
    let head = git(&repo, env, &["rev-parse", "--verify", "-q", "HEAD"])
        .await
        .ok();
    let branch = git(&repo, env, &["symbolic-ref", "-q", "--short", "HEAD"])
        .await
        .ok();
    let git_dir = git(&repo, env, &["rev-parse", "--absolute-git-dir"]).await?;
    let index = Path::new(&git_dir).join(format!("forge-snapshot-{name}.index"));
    let tree = worktree_tree(&repo, env, head.as_deref(), &index).await;
    let _ = std::fs::remove_file(&index);
    let tree = tree?;
    let saved = at_risk(&repo, env, refs, branch.as_deref()).await?;
    let mut commit_tree: Vec<String> = vec!["commit-tree".into(), tree];
    for parent in head.iter().chain(saved.iter().map(|(_, sha)| sha)) {
        commit_tree.extend(["-p".into(), parent.clone()]);
    }
    commit_tree.extend(["-m".into(), format!("Forge snapshot before `{command}`")]);
    let mut env = env.to_vec();
    for (name, value) in [
        ("GIT_AUTHOR_NAME", "Forge"),
        ("GIT_AUTHOR_EMAIL", "forge@localhost"),
        ("GIT_COMMITTER_NAME", "Forge"),
        ("GIT_COMMITTER_EMAIL", "forge@localhost"),
    ] {
        env.push((name.into(), value.into()));
    }
    let commit_tree: Vec<&str> = commit_tree.iter().map(String::as_str).collect();
    let commit = git(&repo, &env, &commit_tree).await?;
    let git_ref = format!("{SNAPSHOT_REFS}{name}");
    git(&repo, &env, &["update-ref", &git_ref, &commit, ""]).await?;
    Ok(Snapshot {
        git_ref,
        repo,
        commit,
        head,
        branch,
        kind,
        command: command.to_string(),
        saved,
    })
}

/// The worktree as a tree, untracked files included, built in a scratch
/// index so yours isn't touched.
async fn worktree_tree(
    repo: &Path,
    env: &[(String, String)],
    head: Option<&str>,
    index: &Path,
) -> Result<String, String> {
    let mut env = env.to_vec();
    env.push(("GIT_INDEX_FILE".into(), index.display().to_string()));
    if let Some(head) = head {
        git(repo, &env, &["read-tree", head]).await?;
    }
    git(repo, &env, &["add", "-A"]).await?;
    git(repo, &env, &["write-tree"]).await
}

/// What the refs a command could lose point at now: the branches it
/// deletes, the stash entries it drops, the remote branch it overwrites
/// (`branch` is the current one), the tags and other refs it deletes or
/// moves, by name or by what their names start with. A name is matched
/// against every ref git lists, loose or packed, in any ASCII case, as a
/// Mac's disk takes it ([`RefName`]), and each match is kept under its
/// listed name, as the commit it leads to, so a snapshot commit can have
/// it as a parent. Refs that don't exist or lead to no commit are left
/// out. If git can't list the refs or the stash, the snapshot fails, so
/// the command doesn't run.
async fn at_risk(
    repo: &Path,
    env: &[(String, String)],
    refs: &[RefAtRisk],
    branch: Option<&str>,
) -> Result<Vec<(String, String)>, String> {
    if refs.is_empty() {
        return Ok(Vec::new());
    }
    let listed = list_refs(repo, env).await?;
    let mut saved: Vec<(String, String)> = Vec::new();
    let mut peel = Vec::new();
    let mut keep = |matches: &dyn Fn(&str) -> bool, peel: &mut Vec<String>| {
        for (name, commit) in listed.iter().filter(|(name, _)| matches(name)) {
            match commit {
                Some(commit) => saved.push((name.clone(), commit.clone())),
                None => peel.push(name.clone()),
            }
        }
    };
    let mut stashes = false;
    for r in refs {
        match r {
            RefAtRisk::Branch(b) => {
                let name = RefName::from(format!("refs/heads/{b}"));
                keep(&|listed| name.is(listed), &mut peel);
            }
            RefAtRisk::RemoteBranch { remote, branch: b } => {
                if let Some(b) = b.as_deref().or(branch) {
                    let name = RefName::from(format!("refs/remotes/{remote}/{b}"));
                    keep(&|listed| name.is(listed), &mut peel);
                }
            }
            RefAtRisk::Ref(name) => keep(&|listed| name.is(listed), &mut peel),
            RefAtRisk::RefsUnder(prefix) => keep(&|listed| prefix.starts(listed), &mut peel),
            RefAtRisk::StashEntry(entry) => peel.push(entry.clone()),
            RefAtRisk::AllStashes => stashes = true,
        }
    }
    let stash = RefName::from("refs/stash");
    if stashes && let Some((name, top)) = listed.iter().find(|(name, _)| stash.is(name)) {
        // The entries are its reflog; with none to read, the one it holds.
        let list = git(repo, env, &["log", "-g", "--format=%H", name]).await?;
        let mut entries: Vec<String> = list.lines().map(String::from).collect();
        if entries.is_empty() {
            entries.extend(top.clone());
        }
        saved.extend(
            entries
                .into_iter()
                .enumerate()
                .map(|(i, sha)| (format!("stash@{{{i}}}"), sha)),
        );
    }
    for name in peel {
        let commit = format!("{name}^{{commit}}");
        if let Ok(sha) = git(repo, env, &["rev-parse", "--verify", "-q", &commit]).await {
            saved.push((name, sha));
        }
    }
    let mut seen = std::collections::HashSet::new();
    saved.retain(|(name, _)| seen.insert(name.clone()));
    Ok(saved)
}

/// Every ref git lists, loose or packed, with the commit it leads to if
/// it's one or a tag of one; `None` for anything else (a tag of a tag),
/// for `rev-parse` to peel. One `for-each-ref` lists them all, however
/// many tags there are.
async fn list_refs(
    repo: &Path,
    env: &[(String, String)],
) -> Result<Vec<(String, Option<String>)>, String> {
    let format = "--format=%(refname) %(objecttype) %(objectname) %(*objecttype) %(*objectname)";
    let listed = git(repo, env, &["for-each-ref", format]).await?;
    Ok(listed
        .lines()
        .filter_map(|line| {
            // A ref's name has no spaces.
            let fields: Vec<&str> = line.split(' ').collect();
            let commit = match fields.as_slice() {
                [_, "commit", sha, ..] | [_, "tag", _, "commit", sha] => Some((*sha).to_string()),
                _ => None,
            };
            Some(((*fields.first()?).to_string(), commit))
        })
        .collect())
}

/// Put a repo back as `snap` saved it: the branch and its commit, the
/// files (as unstaged changes), and the refs it kept: each local ref back
/// at its commit, whether it was deleted or moved since (a tag that moved
/// comes back as a lightweight one), and the stash entries. What was
/// there is saved first as `before`, the refs this moves too, so a
/// restore can be undone as well. Files made since the snapshot are left
/// alone.
pub async fn restore(
    snap: &Snapshot,
    before: &str,
    env: &[(String, String)],
) -> Result<Snapshot, String> {
    let repo = &snap.repo;
    let moved: Vec<RefAtRisk> = snap
        .saved
        .iter()
        .filter(|(name, _)| puts_back(name))
        .map(|(name, _)| RefAtRisk::Ref(name.as_str().into()))
        .chain(snap.branch.iter().map(|b| RefAtRisk::Branch(b.clone())))
        .collect();
    let kind = SnapshotKind::Restore;
    let saved = snapshot(repo, "git restore", kind, &moved, before, env).await?;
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
    for (name, sha) in &snap.saved {
        if puts_back(name) {
            let commit = format!("{name}^{{commit}}");
            let now = git(repo, env, &["rev-parse", "--verify", "-q", &commit]).await;
            if now.as_ref() != Ok(sha) {
                // The ref itself, even if it's now a symbolic one.
                git(repo, env, &["update-ref", "--no-deref", name, sha]).await?;
            }
        } else if name.starts_with("stash@") {
            let message = format!("restored by Forge from {}", snap.git_ref);
            git(repo, env, &["stash", "store", "-m", &message, sha]).await?;
        }
    }
    Ok(saved)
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
    use forge_core::permissions::Hooks;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[tokio::test]
    async fn a_snapshot_keeps_the_refs_the_command_would_lose() {
        let repo = tempfile::tempdir().unwrap();
        let dir = repo.path();
        run_git(dir, &["init", "-q", "-b", "main"]);
        std::fs::write(dir.join("a.txt"), "one").unwrap();
        run_git(dir, &["add", "."]);
        run_git(dir, &["commit", "-qm", "one"]);
        run_git(dir, &["branch", "topic"]);
        run_git(dir, &["tag", "-a", "-m", "release", "v1"]);
        run_git(dir, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        for text in ["two", "three"] {
            std::fs::write(dir.join("a.txt"), text).unwrap();
            run_git(dir, &["stash", "-q"]);
        }
        let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
        let env = safe_env(dir, &env, Hooks::Off).await;
        let saved = |line: &'static str| {
            let env = env.clone();
            async move {
                let argv: Vec<String> = line.split(' ').map(String::from).collect();
                let cmd = forge_core::git::classify(&argv).unwrap();
                let kind = SnapshotKind::Before(cmd.destructive.unwrap());
                let name = line.replace([' ', '@', '{', '}', '/'], "-");
                let snap = snapshot(dir, line, kind, &cmd.at_risk, &name, &env)
                    .await
                    .unwrap();
                snap.saved.into_iter().map(|(r, _)| r).collect::<Vec<_>>()
            }
        };
        assert_eq!(
            saved("git branch -D topic gone").await,
            ["refs/heads/topic"]
        );
        assert_eq!(saved("git stash drop stash@{1}").await, ["stash@{1}"]);
        assert_eq!(saved("git stash drop 1").await, ["stash@{1}"]);
        assert_eq!(saved("git stash clear").await, ["stash@{0}", "stash@{1}"]);
        assert_eq!(
            saved("git push -f -o ci.skip origin main").await,
            ["refs/remotes/origin/main"]
        );
        assert_eq!(
            saved("git push -fu").await,
            ["refs/remotes/origin/main"],
            "the current branch's"
        );
        assert_eq!(
            saved("git tag -d v1 gone").await,
            ["refs/tags/v1"],
            "an annotated tag, as its commit"
        );
        assert_eq!(
            saved("git update-ref -d refs/heads/topic").await,
            ["refs/heads/topic"]
        );
        assert_eq!(
            saved("git branch -M main topic").await,
            ["refs/heads/main", "refs/heads/topic"]
        );
    }

    /// What a snapshot before `line` saves, or why it can't be saved.
    async fn saved(
        dir: &Path,
        env: &[(String, String)],
        line: &str,
    ) -> Result<Vec<(String, String)>, String> {
        // Not from the line: `refs/Stash` and `refs/STASH` would be one file.
        static SAVED: AtomicUsize = AtomicUsize::new(0);
        let argv: Vec<String> = line.split(' ').map(String::from).collect();
        let cmd = forge_core::git::classify(&argv).unwrap();
        let kind = SnapshotKind::Before(cmd.destructive.unwrap());
        let name = format!("s{}", SAVED.fetch_add(1, Ordering::Relaxed));
        let snap = snapshot(dir, line, kind, &cmd.at_risk, &name, env).await?;
        Ok(snap.saved)
    }

    fn rev(dir: &Path, name: &str) -> String {
        let out = std::process::Command::new("git")
            .args(["rev-parse", name])
            .current_dir(dir)
            .output()
            .unwrap();
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    /// A Mac's disk ignores case, but git compares the names of packed
    /// refs byte for byte: a ref is found among all of them, in any case,
    /// and kept once under the name git lists.
    #[tokio::test]
    async fn a_ref_is_found_in_any_case_packed_or_loose() {
        let repo = tempfile::tempdir().unwrap();
        let dir = repo.path();
        run_git(dir, &["init", "-q", "-b", "main"]);
        std::fs::write(dir.join("a.txt"), "one").unwrap();
        run_git(dir, &["add", "."]);
        run_git(dir, &["commit", "-qm", "one"]);
        run_git(dir, &["tag", "v1"]);
        run_git(dir, &["pack-refs", "--all"]);
        for text in ["two", "three"] {
            std::fs::write(dir.join("a.txt"), text).unwrap();
            run_git(dir, &["stash", "-q"]);
        }
        let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
        let env = safe_env(dir, &env, Hooks::Off).await;
        let v1 = vec![("refs/tags/v1".to_string(), rev(dir, "v1"))];
        for line in [
            "git update-ref refs/TAGS/v1 main",
            "git update-ref -d refs/tags/V1",
            "git tag -d v1 V1",
        ] {
            assert_eq!(saved(dir, &env, line).await.unwrap(), v1, "{line}");
        }
        let stashes: Vec<(String, String)> = ["stash@{0}", "stash@{1}"]
            .into_iter()
            .map(|e| (e.to_string(), rev(dir, e)))
            .collect();
        for line in [
            "git update-ref -d refs/Stash",
            "git update-ref -d refs/STASH",
        ] {
            assert_eq!(saved(dir, &env, line).await.unwrap(), stashes, "{line}");
        }
        // A stash without its reflog still holds its newest entry.
        std::fs::remove_file(dir.join(".git/logs/refs/stash")).unwrap();
        assert_eq!(
            saved(dir, &env, "git stash clear").await.unwrap(),
            stashes[..1]
        );
    }

    /// The refs at risk can't be found if git can't list the refs (one
    /// leads to a commit that's gone) or read the stash's reflog (`git
    /// log` refuses the config): the snapshot fails rather than keep
    /// nothing. A command that puts no ref at risk doesn't list them.
    #[tokio::test]
    async fn a_snapshot_fails_if_git_cant_list_what_it_would_save() {
        let repo = tempfile::tempdir().unwrap();
        let dir = repo.path();
        run_git(dir, &["init", "-q", "-b", "main"]);
        std::fs::write(dir.join("a.txt"), "one").unwrap();
        run_git(dir, &["add", "."]);
        run_git(dir, &["commit", "-qm", "one"]);
        run_git(dir, &["tag", "v1"]);
        std::fs::write(dir.join("a.txt"), "two").unwrap();
        run_git(dir, &["stash", "-q"]);
        let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
        let env = safe_env(dir, &env, Hooks::Off).await;
        run_git(dir, &["config", "log.date", "nonsense"]);
        let failed = saved(dir, &env, "git stash clear").await.unwrap_err();
        assert!(failed.contains("unknown date format"), "{failed}");
        run_git(dir, &["config", "--unset", "log.date"]);
        let gone = "1234567890123456789012345678901234567890\n";
        std::fs::write(dir.join(".git/refs/tags/gone"), gone).unwrap();
        for line in ["git tag -d v1", "git stash clear"] {
            let failed = saved(dir, &env, line).await.unwrap_err();
            assert!(failed.contains("for-each-ref"), "{line}: {failed}");
        }
        assert_eq!(saved(dir, &env, "git reset --hard").await.unwrap(), []);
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

    #[tokio::test]
    async fn a_snapshot_keeps_every_tag_a_fetch_could_move() {
        let repo = tempfile::tempdir().unwrap();
        let dir = repo.path();
        run_git(dir, &["init", "-q", "-b", "main"]);
        run_git(dir, &["commit", "-q", "--allow-empty", "-m", "one"]);
        let only = |name: &str| {
            let out = std::process::Command::new("git")
                .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
                .args(["commit-tree", "-p", "main", "-m", name, "main^{tree}"])
                .current_dir(dir)
                .output()
                .unwrap();
            String::from_utf8(out.stdout).unwrap().trim().to_string()
        };
        let (v1, v2) = (only("v1"), only("v2"));
        run_git(dir, &["tag", "v1", &v1]);
        run_git(dir, &["tag", "-a", "-m", "release", "v2", &v2]);
        // A tag of a tag, and one of a tree, which leads to no commit.
        run_git(dir, &["tag", "-a", "-m", "again", "v3", "v2"]);
        run_git(dir, &["tag", "v4", "main^{tree}"]);
        run_git(dir, &["branch", "topic"]);
        let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
        let env = safe_env(dir, &env, Hooks::Off).await;
        for (prefix, name) in [("refs/tags/", "lower"), ("refs/TAGS/", "upper")] {
            let refs = [RefAtRisk::RefsUnder(prefix.into())];
            let kind = SnapshotKind::Before(forge_core::git::Destructive::DeleteRef);
            let snap = snapshot(dir, "git fetch", kind, &refs, name, &env)
                .await
                .unwrap();
            assert_eq!(
                snap.saved,
                [
                    ("refs/tags/v1".to_string(), v1.clone()),
                    ("refs/tags/v2".to_string(), v2.clone()),
                    ("refs/tags/v3".to_string(), v2.clone()),
                ],
                "{prefix}"
            );
        }
    }
}
