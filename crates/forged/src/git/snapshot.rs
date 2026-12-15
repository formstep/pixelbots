//! Snapshots (spec §8.6): a commit under `refs/forge/snapshots/` whose
//! parents are `HEAD` and the commits of the refs and stash entries it
//! keeps, and whose tree is the whole worktree, untracked files included,
//! when it holds the files too. [`super::state`] saves one around every git
//! command that may change the repository; [`super::restore`] puts one
//! back.

use super::refs::{Listed, list, stash_entries};
use super::{SNAPSHOT_REFS, git, git_input};
use forge_core::git::{RefAtRisk, RefName, Saved, SnapshotKind};
use forge_store::git_snapshots::{GitSnapshot, NewGitSnapshot};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// A snapshot saved around a git command, or before a restore.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    /// The ref, under `refs/forge/snapshots/`.
    pub git_ref: String,
    /// The repo's top folder.
    pub repo: PathBuf,
    /// The snapshot commit.
    pub commit: String,
    /// `HEAD` then, if the repo had a commit.
    pub head: Option<String>,
    /// The branch checked out then, if any.
    pub branch: Option<String>,
    /// Why it was saved.
    pub kind: SnapshotKind,
    /// The command it was saved before, as Forge shows it.
    pub command: String,
    /// The refs and stash entries it keeps, with the commits they led to.
    pub saved: Vec<Saved>,
    /// Its commit's tree is the worktree as it was, untracked files
    /// included, which a restore puts back; otherwise it keeps refs only
    /// and a restore leaves the files and the branch alone.
    pub files: bool,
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
            files: self.files,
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
            files: s.files,
        }
    }
}

/// Save `refs` as they are now and, with `files`, the worktree, as the
/// snapshot `name`.
pub async fn snapshot(
    cwd: &Path,
    command: &str,
    kind: SnapshotKind,
    refs: &[RefAtRisk],
    name: &str,
    env: &[(String, String)],
    files: bool,
) -> Result<Snapshot, String> {
    let repo = PathBuf::from(git(cwd, env, &["rev-parse", "--show-toplevel"]).await?);
    let (head, branch) = head(&repo, env).await;
    let tree = tree(&repo, env, head.as_deref(), files, name).await?;
    let saved = at_risk(&repo, env, refs, branch.as_deref()).await?;
    let parents: Vec<&str> = head
        .iter()
        .map(String::as_str)
        .chain(saved.iter().map(Saved::commit))
        .collect();
    let message = format!("Forge snapshot before `{command}`");
    let commit = write_commit(&repo, env, &tree, &parents, &message, true).await?;
    let git_ref = format!("{SNAPSHOT_REFS}{name}");
    git(&repo, env, &["update-ref", &git_ref, &commit, ""]).await?;
    Ok(Snapshot {
        git_ref,
        repo,
        commit,
        head,
        branch,
        kind,
        command: command.to_string(),
        saved,
        files,
    })
}

/// `HEAD`'s commit, if there is one, and the branch checked out, if any.
pub(super) async fn head(
    repo: &Path,
    env: &[(String, String)],
) -> (Option<String>, Option<String>) {
    let head = git(repo, env, &["rev-parse", "--verify", "-q", "HEAD"])
        .await
        .ok();
    let branch = git(repo, env, &["symbolic-ref", "-q", "--short", "HEAD"])
        .await
        .ok();
    (head, branch)
}

/// The tree a snapshot holds: with `files`, the worktree, untracked files
/// included, built in a scratch index (named for the snapshot `name`) so
/// yours isn't touched; otherwise `HEAD`'s, or with no commit yet the
/// empty tree.
pub(super) async fn tree(
    repo: &Path,
    env: &[(String, String)],
    head: Option<&str>,
    files: bool,
    name: &str,
) -> Result<String, String> {
    if !files {
        return match head {
            Some(head) => git(repo, env, &["rev-parse", &format!("{head}^{{tree}}")]).await,
            None => empty_tree(repo, env).await,
        };
    }
    let git_dir = git(repo, env, &["rev-parse", "--absolute-git-dir"]).await?;
    let index = Path::new(&git_dir).join(format!("forge-snapshot-{name}.index"));
    let mut scratch = env.to_vec();
    scratch.push(("GIT_INDEX_FILE".into(), index.display().to_string()));
    let tree = async {
        if let Some(head) = head {
            git(repo, &scratch, &["read-tree", head]).await?;
        }
        git(repo, &scratch, &["add", "-A"]).await?;
        git(repo, &scratch, &["write-tree"]).await
    }
    .await;
    let _ = std::fs::remove_file(&index);
    tree
}

/// The empty tree, written if it isn't there.
pub(super) async fn empty_tree(repo: &Path, env: &[(String, String)]) -> Result<String, String> {
    let write = ["hash-object", "-t", "tree", "-w", "--stdin"];
    git_input(repo, env, &write, "").await
}

/// Write a commit by Forge of `tree` with `parents`, in order, each a
/// commit that's there. `dated` gives it the time now; otherwise it's
/// dated 0, so the same tree and parents make the same commit, and a
/// repository whose refs haven't changed gets no new object.
pub(super) async fn write_commit(
    repo: &Path,
    env: &[(String, String)],
    tree: &str,
    parents: &[&str],
    message: &str,
    dated: bool,
) -> Result<String, String> {
    let when = if dated {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    } else {
        0
    };
    let mut text = format!("tree {tree}\n");
    for parent in parents {
        text.push_str("parent ");
        text.push_str(parent);
        text.push('\n');
    }
    let by = format!("Forge <forge@localhost> {when} +0000");
    let _ = write!(text, "author {by}\ncommitter {by}\n\n{message}\n");
    let write = ["hash-object", "-t", "commit", "-w", "--stdin"];
    git_input(repo, env, &write, &text).await
}

/// The refs `refs` names, as listed: the branches a command deletes, the
/// remote branch it overwrites (`branch` is the current one), the tags and
/// other refs it deletes or moves, by name or by what their names start
/// with. A name is matched against every ref git lists, loose or packed,
/// in any ASCII case, as a Mac's disk takes it ([`RefName`]).
pub(super) fn named<'a>(
    listed: &'a [Listed],
    refs: &[RefAtRisk],
    branch: Option<&str>,
) -> Vec<&'a Listed> {
    let mut names: Vec<RefName> = Vec::new();
    let mut prefixes: Vec<&RefName> = Vec::new();
    for r in refs {
        match r {
            RefAtRisk::Branch(b) => names.push(format!("refs/heads/{b}").into()),
            RefAtRisk::RemoteBranch { remote, branch: b } => {
                if let Some(b) = b.as_deref().or(branch) {
                    names.push(format!("refs/remotes/{remote}/{b}").into());
                }
            }
            RefAtRisk::Ref(name) => names.push(name.clone()),
            RefAtRisk::RefsUnder(prefix) => prefixes.push(prefix),
            // The stash, by its entries: see `at_risk`.
            RefAtRisk::StashEntry(_) | RefAtRisk::AllStashes => {}
        }
    }
    listed
        .iter()
        .filter(|r| {
            names.iter().any(|n| n.is(&r.name)) || prefixes.iter().any(|p| p.starts(&r.name))
        })
        .collect()
}

/// What the refs and stash entries `refs` names hold now ([`named`]),
/// each ref under its listed name, as the commit it leads to, so a
/// snapshot commit can have it as a parent. Refs that don't exist, lead to
/// no commit or to an object that's gone are left out.
async fn at_risk(
    repo: &Path,
    env: &[(String, String)],
    refs: &[RefAtRisk],
    branch: Option<&str>,
) -> Result<Vec<Saved>, String> {
    if refs.is_empty() {
        return Ok(Vec::new());
    }
    let listed = list(repo, env).await?;
    // Nothing is saved, so nothing changes, beside a ref that leads to an
    // object that's gone.
    if let Some(broken) = listed.iter().find(|r| r.broken) {
        return Err(format!(
            "`git for-each-ref` lists {}, which leads to an object that isn't in the repository",
            broken.name
        ));
    }
    let mut saved: Vec<Saved> = named(&listed, refs, branch)
        .into_iter()
        .filter_map(|r| {
            Some(Saved::Ref {
                name: r.name.clone(),
                commit: r.commit.clone()?,
            })
        })
        .collect();
    if refs.contains(&RefAtRisk::AllStashes) {
        let entries = stash_entries(repo, env, &listed).await?;
        saved.extend(
            entries
                .into_iter()
                .enumerate()
                .map(|(stash, commit)| Saved::Stash { stash, commit }),
        );
    }
    // `stash@{1}`, or `refs/stash@{1}` as a command may name it.
    for r in refs {
        let RefAtRisk::StashEntry(entry) = r else {
            continue;
        };
        let stash = entry
            .rsplit_once("@{")
            .and_then(|(_, n)| n.strip_suffix('}')?.parse().ok());
        let commit = format!("{entry}^{{commit}}");
        if let Some(stash) = stash
            && let Ok(commit) = git(repo, env, &["rev-parse", "--verify", "-q", &commit]).await
        {
            saved.push(Saved::Stash { stash, commit });
        }
    }
    let mut seen = std::collections::HashSet::new();
    saved.retain(|s| seen.insert(s.name()));
    Ok(saved)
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
                let snap = snapshot(dir, line, kind, &cmd.at_risk, &name, &env, true)
                    .await
                    .unwrap();
                snap.saved.iter().map(Saved::name).collect::<Vec<_>>()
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
        let snap = snapshot(dir, line, kind, &cmd.at_risk, &name, env, true).await?;
        Ok(pairs(&snap.saved))
    }

    fn pairs(saved: &[Saved]) -> Vec<(String, String)> {
        saved
            .iter()
            .map(|s| (s.name(), s.commit().to_string()))
            .collect()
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

    /// The stash's entries can't be found if git can't read its reflog
    /// (`git log` refuses the config): the snapshot fails rather than keep
    /// nothing. A ref that leads to an object that's gone is listed but
    /// can't be kept, and doesn't stop the others being kept (the backstop
    /// refuses a command that names it, see `state`). A command that puts
    /// no ref at risk doesn't list them.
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
        for line in ["git tag -d v1", "git tag -d gone v1", "git stash clear"] {
            let failed = saved(dir, &env, line).await.unwrap_err();
            assert!(failed.contains("for-each-ref"), "{line}: {failed}");
            assert!(failed.contains("refs/tags/gone"), "{line}: {failed}");
        }
        assert_eq!(saved(dir, &env, "git reset --hard").await.unwrap(), []);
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
            let snap = snapshot(dir, "git fetch", kind, &refs, name, &env, false)
                .await
                .unwrap();
            assert_eq!(
                pairs(&snap.saved),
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
