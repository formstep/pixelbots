//! The safety net's backstop (spec §8.6): what a git command loses is read
//! from the repository, not from the command's words. Before a pipeline
//! with a git command that may change the repository, every local ref
//! (all but `refs/remotes/` and Forge's own) and every stash entry is
//! recorded, and a pending snapshot keeps their commits reachable while it
//! runs, so a `gc` beside it can't take them. After, the snapshot keeps
//! what was deleted, or moved where no reflog keeps the old commit, and
//! lets go of the rest; if nothing was lost, it goes. A command the
//! classifier misses loses nothing; what the classifier says still names
//! the snapshot's kind and keeps one that holds the files.

use super::refs::{Listed, list, refuse_broken, stash_entries};
use super::snapshot::{Snapshot, empty_tree, head, named, tree, write_commit};
use super::{SNAPSHOT_REFS, git, git_input, is_clean, lines};
use forge_core::git::{Destructive, RefAtRisk, RefName, Saved, SnapshotKind};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// What the git commands of one pipeline may do, as their words say.
#[derive(Debug, Default)]
pub struct Plan {
    /// The commands that may change the repository, as Forge shows them.
    commands: Vec<String>,
    /// What each destructive one can lose, in order.
    kinds: Vec<Destructive>,
    /// The refs they put at risk.
    at_risk: Vec<RefAtRisk>,
}

impl Plan {
    /// Add a command that may change the repository, and what it can
    /// lose, if the classifier knows.
    pub fn add(&mut self, shown: String, loses: Option<(Destructive, Vec<RefAtRisk>)>) {
        self.commands.push(shown);
        if let Some((kind, refs)) = loses {
            self.kinds.push(kind);
            self.at_risk.extend(refs);
        }
    }

    /// No command in it may change the repository.
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    /// The commands, as a snapshot names them.
    pub fn shown(&self) -> String {
        self.commands.join(" | ")
    }

    fn has(&self, kind: Destructive) -> bool {
        self.kinds.contains(&kind)
    }
}

/// A repository's refs and stash before a pipeline, kept reachable by a
/// pending snapshot while it runs.
#[derive(Debug)]
pub struct Pending {
    repo: PathBuf,
    git_ref: String,
    commit: String,
    tree: String,
    head: Option<String>,
    branch: Option<String>,
    files: bool,
    /// What the first destructive command can lose.
    kind: Option<Destructive>,
    /// A force push: what it loses is on the remote.
    pushes: bool,
    command: String,
    /// Every local ref that holds a commit and isn't symbolic.
    refs: Vec<Listed>,
    /// The stash's entries, newest first.
    stash: Vec<String>,
    /// The commits in each local branch's reflog.
    reflogs: HashMap<String, Vec<String>>,
    /// The remote-tracking refs a command puts at risk (a force push's).
    remote: Vec<Saved>,
    /// What to say before the pipeline runs.
    pub notes: Vec<String>,
}

/// A ref Forge watches: one in this repository, not a remote's or its own.
fn local(name: &str) -> bool {
    let name = RefName::from(name);
    !name.starts_with("refs/remotes/") && !name.starts_with("refs/forge/")
}

/// Tags keep no reflog, and there can be many.
fn tag(name: &str) -> bool {
    RefName::from(name).starts_with("refs/tags/")
}

impl Pending {
    /// Record the refs and stash of the repository `cwd` is in, and keep
    /// their commits reachable as the snapshot `name`, before the
    /// commands in `plan` run. Nothing to keep outside a repository. A ref
    /// that leads to an object that's gone can't be kept: beside one, a
    /// command whose words put refs at risk fails ([`refuse_broken`]), and
    /// any other write goes on with a note. A stash that can't be read
    /// fails every write.
    pub async fn before(
        cwd: &Path,
        env: &[(String, String)],
        plan: &Plan,
        name: &str,
    ) -> Result<Option<Self>, String> {
        let Some((repo, worktree)) = repository(cwd, env, plan).await? else {
            return Ok(None);
        };
        let (head, branch) = head(&repo, env).await;
        let listed = list(&repo, env).await?;
        let mut notes = Vec::new();
        let named = named(&listed, &plan.at_risk, branch.as_deref());
        // Nothing a snapshot would keep changes beside a broken ref.
        if !plan.at_risk.is_empty() {
            refuse_broken(&listed)?;
        }
        for broken in listed.iter().filter(|r| r.broken && local(&r.name)) {
            notes.push(format!(
                "forge: {} leads to an object that isn't in the repository; no snapshot can keep it\n",
                broken.name
            ));
        }
        let stash = match listed
            .iter()
            .find(|r| RefName::from("refs/stash").is(&r.name))
        {
            // Its entries can't be read: noted with the other broken refs.
            Some(top) if top.broken => Vec::new(),
            // A stash that's there but can't be read (`git log` refuses
            // the config) can't be kept: nothing runs that could drop it.
            _ => stash_entries(&repo, env, &listed).await?,
        };
        let refs: Vec<Listed> = listed
            .iter()
            .filter(|r| local(&r.name) && r.symref.is_none() && r.commit.is_some())
            .filter(|r| !RefName::from("refs/stash").is(&r.name))
            .cloned()
            .collect();
        let branches: Vec<&str> = refs
            .iter()
            .filter(|r| !tag(&r.name))
            .map(|r| r.name.as_str())
            .collect();
        let reflogs = match reflogs(&repo, env, &branches).await {
            Ok(reflogs) => reflogs,
            Err(e) => {
                notes.push(format!(
                    "forge: the reflogs can't be read ({e}); a snapshot keeps the refs, not them\n"
                ));
                HashMap::new()
            }
        };
        let remote: Vec<Saved> = named
            .iter()
            .filter(|r| !local(&r.name))
            .filter_map(|r| {
                Some(Saved::Ref {
                    name: r.name.clone(),
                    commit: r.commit.clone()?,
                })
            })
            .collect();
        let files = worktree
            && (plan.has(Destructive::ResetHard)
                || plan.has(Destructive::Clean)
                || (plan.has(Destructive::DiscardChanges) && !is_clean(&repo, env).await));
        let tree = tree(&repo, env, head.as_deref(), files, name).await?;
        let mut pending = Self {
            repo,
            git_ref: format!("{SNAPSHOT_REFS}{name}"),
            commit: String::new(),
            tree,
            head,
            branch,
            files,
            kind: plan.kinds.first().copied(),
            pushes: plan.has(Destructive::ForcePush),
            command: plan.shown(),
            refs,
            stash,
            reflogs,
            remote,
            notes,
        };
        pending.commit = pending.keep(env).await?;
        Ok(Some(pending))
    }

    /// Write the pending snapshot: `HEAD` and every commit recorded, as
    /// parents. Tags go in a commit of their own, which stays the same
    /// while they do: one with thousands of parents isn't written again
    /// each time.
    async fn keep(&self, env: &[(String, String)]) -> Result<String, String> {
        let repo = &self.repo;
        let mut tags: Vec<&str> = self
            .refs
            .iter()
            .filter(|r| tag(&r.name))
            .filter_map(|r| r.commit.as_deref())
            .collect();
        tags.sort_unstable();
        tags.dedup();
        let tags = if tags.is_empty() {
            None
        } else {
            let empty = empty_tree(repo, env).await?;
            let message = "Forge: the tags a snapshot keeps";
            Some(write_commit(repo, env, &empty, &tags, message, false).await?)
        };
        let mut kept: Vec<&str> = self
            .refs
            .iter()
            .filter(|r| !tag(&r.name))
            .filter_map(|r| r.commit.as_deref())
            .chain(self.stash.iter().map(String::as_str))
            .chain(self.reflogs.values().flatten().map(String::as_str))
            .chain(self.remote.iter().map(Saved::commit))
            .chain(tags.as_deref())
            .collect();
        kept.sort_unstable();
        kept.dedup();
        let parents: Vec<&str> = self.head.as_deref().into_iter().chain(kept).collect();
        let message = format!("Forge snapshot before `{}`", self.command);
        let commit = write_commit(repo, env, &self.tree, &parents, &message, false).await?;
        git(repo, env, &["update-ref", &self.git_ref, &commit, ""]).await?;
        Ok(commit)
    }

    /// After the pipeline ran: the snapshot of what it lost, if anything,
    /// and what to say. A pipeline that was stopped may have left
    /// something running: its snapshot keeps everything, as does one
    /// whose refs can't be read after.
    pub async fn after(
        self,
        env: &[(String, String)],
        stopped: bool,
    ) -> (Option<Snapshot>, Vec<String>) {
        let mut notes = Vec::new();
        let (lost, gone, unread) = match self.lost(env).await {
            Ok((lost, gone)) => (lost, gone, false),
            Err(e) => {
                notes.push(format!(
                    "forge: the refs can't be read after `{}` ({e}); the snapshot keeps them all\n",
                    self.command
                ));
                // What was lost can't be told: a restore puts back all.
                (self.recorded(), Vec::new(), true)
            }
        };
        let whole = stopped || unread;
        let keep = whole || self.files || self.pushes || !lost.is_empty() || !gone.is_empty();
        if !keep {
            let delete = ["update-ref", "-d", &self.git_ref, &self.commit];
            let _ = git(&self.repo, env, &delete).await;
            return (None, notes);
        }
        let commit = if whole {
            Ok(self.commit.clone())
        } else {
            self.slim(env, &lost, &gone).await
        };
        let commit = match commit {
            Ok(commit) => commit,
            Err(e) => {
                notes.push(format!("forge: the snapshot keeps them all ({e})\n"));
                self.commit.clone()
            }
        };
        notes.push(format!(
            "forge: saved your work as {} before `{}`\n",
            self.git_ref, self.command
        ));
        let kind = self.kind.unwrap_or_else(|| lost_kind(&lost));
        let saved = lost.into_iter().chain(self.remote).collect();
        let snap = Snapshot {
            git_ref: self.git_ref,
            repo: self.repo,
            commit,
            head: self.head,
            branch: self.branch,
            kind: SnapshotKind::Before(kind),
            command: self.command,
            saved,
            files: self.files,
        };
        (Some(snap), notes)
    }

    /// The snapshot kept whole, without reading the repository again: for
    /// when git may not run there after the pipeline ([`crate::platform::sandbox::Plants`]).
    pub fn whole(self) -> (Snapshot, String) {
        let note = format!(
            "forge: saved your work as {} before `{}`\n",
            self.git_ref, self.command
        );
        let recorded = self.recorded();
        let kind = self.kind.unwrap_or_else(|| lost_kind(&recorded));
        let snap = Snapshot {
            git_ref: self.git_ref,
            repo: self.repo,
            commit: self.commit,
            head: self.head,
            branch: self.branch,
            kind: SnapshotKind::Before(kind),
            command: self.command,
            saved: recorded.into_iter().chain(self.remote).collect(),
            files: self.files,
        };
        (snap, note)
    }

    /// Every ref and stash entry recorded before the pipeline, as a
    /// snapshot saves them.
    fn recorded(&self) -> Vec<Saved> {
        let refs = self.refs.iter().filter_map(|r| {
            Some(Saved::Ref {
                name: r.name.clone(),
                commit: r.commit.clone()?,
            })
        });
        let stash = self
            .stash
            .iter()
            .enumerate()
            .map(|(stash, commit)| Saved::Stash {
                stash,
                commit: commit.clone(),
            });
        refs.chain(stash).collect()
    }

    /// What the commands lost: each ref deleted, made symbolic, or moved
    /// where its reflog doesn't keep the commit it held, and each stash
    /// entry no longer in the stash; and the commits a reflog kept that
    /// none does now.
    async fn lost(&self, env: &[(String, String)]) -> Result<(Vec<Saved>, Vec<String>), String> {
        let listed = list(&self.repo, env).await?;
        let now: HashMap<&str, &Listed> = listed.iter().map(|r| (r.name.as_str(), r)).collect();
        let held = |name: &str| {
            now.get(name)
                .filter(|after| after.symref.is_none() && !after.broken)
        };
        // Branches made by the pipeline: one may be another renamed.
        let before: HashSet<&str> = self.refs.iter().map(|r| r.name.as_str()).collect();
        let made: Vec<&Listed> = listed
            .iter()
            .filter(|r| local(&r.name) && !tag(&r.name) && !before.contains(r.name.as_str()))
            .filter(|r| r.symref.is_none() && !r.broken && r.commit.is_some())
            .collect();
        // Unreadable, no reflog keeps anything.
        let names: Vec<&str> = self
            .refs
            .iter()
            .map(|r| r.name.as_str())
            .filter(|name| !tag(name) && held(name).is_some())
            .chain(made.iter().map(|r| r.name.as_str()))
            .collect();
        let reflogs = reflogs(&self.repo, env, &names).await.unwrap_or_default();
        // A branch deleted while a new one holds its commit and every
        // commit its reflog held (`branch -m x x/y`) was renamed: nothing
        // of it is lost, and nothing could put it back beside the new one.
        let renamed = |r: &Listed, commit: &str| {
            let old = self.reflogs.get(&r.name).map_or(&[][..], Vec::as_slice);
            !tag(&r.name)
                && !now.contains_key(r.name.as_str())
                && made.iter().any(|m| {
                    m.commit.as_deref() == Some(commit)
                        && reflogs
                            .get(&m.name)
                            .is_some_and(|log| old.iter().all(|c| log.contains(c)))
                })
        };
        let mut lost = Vec::new();
        for r in &self.refs {
            let Some(commit) = r.commit.as_deref() else {
                continue;
            };
            // Deleted, made symbolic, leading to an object that's gone, or
            // moved where its reflog doesn't keep the commit it held.
            let kept = held(&r.name).is_some_and(|after| {
                after.commit.as_deref() == Some(commit)
                    || reflogs
                        .get(&r.name)
                        .is_some_and(|c| c.iter().any(|c| c == commit))
            });
            if !kept && !renamed(r, commit) {
                lost.push(Saved::Ref {
                    name: r.name.clone(),
                    commit: commit.to_string(),
                });
            }
        }
        // What a reflog kept before and none does now: a deleted ref's,
        // or one `branch -M` replaced.
        let still: HashSet<&str> = reflogs.values().flatten().map(String::as_str).collect();
        let mut gone: Vec<String> = self
            .reflogs
            .values()
            .flatten()
            .filter(|c| !still.contains(c.as_str()))
            .cloned()
            .collect();
        gone.sort_unstable();
        gone.dedup();
        // Unreadable now, every entry may be gone.
        let now: HashSet<String> = stash_entries(&self.repo, env, &listed)
            .await
            .unwrap_or_default()
            .into_iter()
            .collect();
        lost.extend(
            self.stash
                .iter()
                .enumerate()
                .filter(|(_, commit)| !now.contains(*commit))
                .map(|(stash, commit)| Saved::Stash {
                    stash,
                    commit: commit.clone(),
                }),
        );
        Ok((lost, gone))
    }

    /// The snapshot's commit, holding only what was lost: `HEAD` then, the
    /// commits lost, those no reflog keeps now, and the remote-tracking
    /// refs a command put at risk. It replaces the pending
    /// one if nothing moved the ref since.
    async fn slim(
        &self,
        env: &[(String, String)],
        lost: &[Saved],
        gone: &[String],
    ) -> Result<String, String> {
        let mut kept: Vec<&str> = lost
            .iter()
            .chain(&self.remote)
            .map(Saved::commit)
            .chain(gone.iter().map(String::as_str))
            .collect();
        kept.sort_unstable();
        kept.dedup();
        let parents: Vec<&str> = self.head.as_deref().into_iter().chain(kept).collect();
        let message = format!("Forge snapshot before `{}`", self.command);
        let commit = write_commit(&self.repo, env, &self.tree, &parents, &message, true).await?;
        let update = ["update-ref", &self.git_ref, &commit, &self.commit];
        git(&self.repo, env, &update).await?;
        Ok(commit)
    }
}

/// The repository `cwd` is in, and whether it has a worktree: from inside
/// its `.git` folder there's none, and it's watched from there. Outside a repository there's nothing to
/// keep, but a command that can lose work doesn't run without its
/// snapshot.
async fn repository(
    cwd: &Path,
    env: &[(String, String)],
    plan: &Plan,
) -> Result<Option<(PathBuf, bool)>, String> {
    match git(cwd, env, &["rev-parse", "--show-toplevel"]).await {
        Ok(top) => Ok(Some((PathBuf::from(top), true))),
        Err(e) => match git(cwd, env, &["rev-parse", "--absolute-git-dir"]).await {
            Ok(dir) => Ok(Some((PathBuf::from(dir), false))),
            Err(_) if plan.kinds.is_empty() => Ok(None),
            Err(_) => Err(e),
        },
    }
}

/// What a command the classifier missed lost, as a snapshot's kind.
fn lost_kind(lost: &[Saved]) -> Destructive {
    let branch = RefName::from("refs/heads/");
    if lost.iter().any(|s| matches!(s, Saved::Stash { .. })) {
        Destructive::DropStash
    } else if lost
        .iter()
        .any(|s| matches!(s, Saved::Ref { name, .. } if branch.starts(name)))
    {
        Destructive::DeleteBranch
    } else {
        Destructive::DeleteRef
    }
}

/// The commits in each of `names`' reflogs, in one `git log`.
async fn reflogs(
    repo: &Path,
    env: &[(String, String)],
    names: &[&str],
) -> Result<HashMap<String, Vec<String>>, String> {
    let mut reflogs: HashMap<String, Vec<String>> = HashMap::new();
    if names.is_empty() {
        return Ok(reflogs);
    }
    let log = ["log", "-g", "--format=%gD %H", "--stdin"];
    let out = git_input(repo, env, &log, &lines(names.iter().copied(), "")).await?;
    for line in out.lines() {
        // `refs/heads/main@{2} <commit>`
        let Some((entry, commit)) = line.split_once(' ') else {
            continue;
        };
        if let Some((name, _)) = entry.rsplit_once("@{") {
            reflogs
                .entry(name.to_string())
                .or_default()
                .push(commit.to_string());
        }
    }
    Ok(reflogs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::safe_env;
    use crate::git::tests::run_git;
    use forge_core::permissions::Hooks;

    fn show(dir: &Path, what: &str) -> String {
        let out = std::process::Command::new("git")
            .args(["show", what])
            .current_dir(dir)
            .output()
            .unwrap();
        String::from_utf8(out.stdout).unwrap()
    }

    async fn env(dir: &Path) -> Vec<(String, String)> {
        let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
        safe_env(dir, &env, Hooks::Off).await
    }

    fn repo() -> tempfile::TempDir {
        let repo = tempfile::tempdir().unwrap();
        let dir = repo.path();
        run_git(dir, &["init", "-q", "-b", "main"]);
        std::fs::write(dir.join("a.txt"), "one\n").unwrap();
        run_git(dir, &["add", "."]);
        run_git(dir, &["commit", "-qm", "one"]);
        repo
    }

    /// Get `line` ready as the runner does: its words' plan, then the
    /// refs and stash recorded (or why they can't be).
    async fn ready(dir: &Path, env: &[(String, String)], line: &str) -> Result<bool, String> {
        let argv: Vec<String> = line.split(' ').map(String::from).collect();
        let cmd = forge_core::git::classify(&argv).unwrap();
        let mut plan = Plan::default();
        plan.add(line.into(), cmd.destructive.map(|d| (d, cmd.at_risk)));
        let name = line.replace([' ', '@', '{', '}', '/', '-'], "_");
        let pending = Pending::before(dir, env, &plan, &name).await?;
        Ok(pending.is_some())
    }

    /// The stash's entries can't be found if git can't read its reflog
    /// (`git log` refuses the config), and a command whose words put refs
    /// at risk doesn't run beside any ref that leads to an object that's
    /// gone: nothing could be saved. A command that puts no ref at risk
    /// runs.
    #[tokio::test]
    async fn a_snapshot_fails_if_git_cant_list_what_it_would_save() {
        let repo = repo();
        let dir = repo.path();
        run_git(dir, &["tag", "v1"]);
        std::fs::write(dir.join("a.txt"), "two\n").unwrap();
        run_git(dir, &["stash", "-q"]);
        let env = env(dir).await;
        run_git(dir, &["config", "log.date", "nonsense"]);
        let failed = ready(dir, &env, "git stash clear").await.unwrap_err();
        assert!(failed.contains("unknown date format"), "{failed}");
        run_git(dir, &["config", "--unset", "log.date"]);
        let gone = "1234567890123456789012345678901234567890\n";
        std::fs::write(dir.join(".git/refs/tags/gone"), gone).unwrap();
        for line in ["git tag -d v1", "git tag -d gone v1", "git stash clear"] {
            let failed = ready(dir, &env, line).await.unwrap_err();
            assert!(failed.contains("for-each-ref"), "{line}: {failed}");
            assert!(failed.contains("refs/tags/gone"), "{line}: {failed}");
        }
        assert!(ready(dir, &env, "git reset --hard").await.unwrap());
        // Any ref git lists, a remote's or Forge's own too.
        std::fs::remove_file(dir.join(".git/refs/tags/gone")).unwrap();
        for broken in ["refs/remotes/origin/gone", "refs/forge/snapshots/gone"] {
            let file = dir.join(".git").join(broken);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, gone).unwrap();
            let failed = ready(dir, &env, "git tag -d v1").await.unwrap_err();
            assert!(failed.contains(broken), "{failed}");
            std::fs::remove_file(&file).unwrap();
        }
    }

    /// Each command of a pipeline counts: a worktree is saved if any of
    /// them could discard files, not only the first.
    #[tokio::test]
    async fn a_pipeline_saves_the_files_if_any_command_could_discard_them() {
        let repo = repo();
        let dir = repo.path();
        run_git(dir, &["tag", "v1"]);
        std::fs::write(dir.join("a.txt"), "an edit\n").unwrap();
        let env = env(dir).await;
        let mut plan = Plan::default();
        let tag = vec![RefAtRisk::Ref("refs/tags/v1".into())];
        plan.add("git tag -d v1".into(), Some((Destructive::DeleteRef, tag)));
        plan.add(
            "git reset --hard".into(),
            Some((Destructive::ResetHard, vec![])),
        );
        let pending = Pending::before(dir, &env, &plan, "both")
            .await
            .unwrap()
            .unwrap();
        run_git(dir, &["tag", "-d", "v1"]);
        run_git(dir, &["reset", "-q", "--hard"]);
        let snap = pending.after(&env, false).await.0.expect("kept");
        assert!(snap.files);
        assert_eq!(snap.kind, SnapshotKind::Before(Destructive::DeleteRef));
        assert_eq!(show(dir, &format!("{}:a.txt", snap.git_ref)), "an edit\n");
    }

    /// What a force push loses is on the remote: its snapshot keeps the
    /// remote-tracking branch as it was, though no local ref changed.
    #[tokio::test]
    async fn a_force_push_keeps_the_remote_branch_it_overwrites() {
        let repo = repo();
        let dir = repo.path();
        run_git(dir, &["commit", "-q", "--allow-empty", "-m", "two"]);
        run_git(dir, &["update-ref", "refs/remotes/origin/main", "HEAD~1"]);
        let theirs = rev(dir, "origin/main");
        let env = env(dir).await;
        let mut plan = Plan::default();
        let remote = vec![RefAtRisk::RemoteBranch {
            remote: "origin".into(),
            branch: None,
        }];
        plan.add(
            "git push -f origin main".into(),
            Some((Destructive::ForcePush, remote)),
        );
        let pending = Pending::before(dir, &env, &plan, "push")
            .await
            .unwrap()
            .unwrap();
        run_git(dir, &["update-ref", "refs/remotes/origin/main", "main"]);
        let snap = pending.after(&env, false).await.0.expect("kept");
        assert_eq!(
            snap.saved,
            [Saved::Ref {
                name: "refs/remotes/origin/main".into(),
                commit: theirs
            }]
        );
    }

    /// Deleting a branch on the remote deletes the ref here that kept its
    /// commits: the snapshot keeps them.
    #[tokio::test]
    async fn a_push_that_deletes_a_remote_branch_keeps_its_commits() {
        let (repo, remote) = (repo(), tempfile::tempdir().unwrap());
        let dir = repo.path();
        let at = remote.path().display().to_string();
        run_git(dir, &["init", "-q", "--bare", &at]);
        run_git(dir, &["remote", "add", "origin", &at]);
        run_git(dir, &["commit", "-q", "--allow-empty", "-m", "theirs"]);
        run_git(dir, &["push", "-q", "origin", "main:topic"]);
        let theirs = rev(dir, "origin/topic");
        run_git(dir, &["reset", "-q", "--hard", "HEAD~1"]);
        let env = env(dir).await;
        for line in ["push -q origin --delete topic", "push -q origin :topic"] {
            let words: Vec<&str> = line.split(' ').collect();
            let argv = ["git"].iter().chain(&words).map(|w| (*w).to_string());
            let cmd = forge_core::git::classify(&argv.collect::<Vec<_>>()).unwrap();
            let mut plan = Plan::default();
            plan.add(line.into(), cmd.destructive.map(|d| (d, cmd.at_risk)));
            let name = line.replace([' ', ':'], "_");
            let pending = Pending::before(dir, &env, &plan, &name).await;
            run_git(dir, &words);
            let snap = pending.unwrap().unwrap().after(&env, false).await.0;
            let saved = Saved::Ref {
                name: "refs/remotes/origin/topic".into(),
                commit: theirs.clone(),
            };
            assert_eq!(snap.expect("kept").saved, [saved], "{line}");
            run_git(
                dir,
                &[
                    "push",
                    "-q",
                    "origin",
                    &format!("{theirs}:refs/heads/topic"),
                ],
            );
        }
    }

    /// If the refs can't be read after, what was lost can't be told: the
    /// snapshot keeps every ref, and says so.
    #[tokio::test]
    async fn refs_that_cant_be_read_after_keep_the_snapshot_whole() {
        let repo = repo();
        let dir = repo.path();
        run_git(dir, &["tag", "v1"]);
        run_git(dir, &["pack-refs", "--all"]);
        let env = env(dir).await;
        let mut plan = Plan::default();
        plan.add("git commit".into(), None);
        let pending = Pending::before(dir, &env, &plan, "unread")
            .await
            .unwrap()
            .unwrap();
        let pending_commit = pending.commit.clone();
        let packed = dir.join(".git/packed-refs");
        let refs = std::fs::read_to_string(&packed).unwrap();
        std::fs::write(&packed, format!("{refs}garbage\n")).unwrap();
        let (snap, notes) = pending.after(&env, false).await;
        std::fs::write(&packed, refs).unwrap();
        let snap = snap.expect("kept");
        assert_eq!(snap.commit, pending_commit);
        assert!(
            notes[0].contains("the refs can't be read after"),
            "{notes:?}"
        );
    }

    /// A stash that's there but can't be read (here `git log` refuses the
    /// config) can't be kept, so nothing runs that could drop it, whatever
    /// its words name: a symbolic ref can name the stash by another name.
    #[tokio::test]
    async fn a_stash_that_cant_be_read_stops_every_git_write() {
        let repo = repo();
        let dir = repo.path();
        std::fs::write(dir.join("a.txt"), "two\n").unwrap();
        run_git(dir, &["stash", "-q"]);
        run_git(dir, &["config", "log.date", "nonsense"]);
        let env = env(dir).await;
        let mut plan = Plan::default();
        plan.add("git update-ref -d refs/heads/s".into(), None);
        let failed = Pending::before(dir, &env, &plan, "s").await.unwrap_err();
        assert!(failed.contains("unknown date format"), "{failed}");
    }

    /// A stash whose newest entry is gone can't be kept, like any broken
    /// ref: a write that puts no ref at risk goes on with a note, and a
    /// command that puts refs at risk, however it names the stash, doesn't.
    #[tokio::test]
    async fn a_broken_stash_stops_a_command_that_puts_refs_at_risk() {
        let repo = repo();
        let dir = repo.path();
        for edit in ["two\n", "three\n"] {
            std::fs::write(dir.join("a.txt"), edit).unwrap();
            run_git(dir, &["stash", "-q"]);
        }
        let gone = "1111111111111111111111111111111111111111\n";
        std::fs::write(dir.join(".git/refs/stash"), gone).unwrap();
        let env = env(dir).await;
        let mut plan = Plan::default();
        plan.add("git commit".into(), None);
        let pending = Pending::before(dir, &env, &plan, "c")
            .await
            .unwrap()
            .unwrap();
        assert!(
            pending.notes[0].starts_with("forge: refs/stash leads to"),
            "{:?}",
            pending.notes
        );
        // However a command names the stash, in any case.
        for line in [
            "git stash drop stash@{1}",
            "git stash drop 1",
            "git stash clear",
            "git update-ref -d refs/Stash",
            "git update-ref -d refs/STASH",
        ] {
            let failed = ready(dir, &env, line).await.unwrap_err();
            assert!(
                failed.contains("refs/stash leads to an object"),
                "{line}: {failed}"
            );
        }
    }

    /// Run from inside the `.git` folder, where git has no worktree, the
    /// repository is watched from that folder. (A bare repository isn't
    /// used unless named, which a bot can't: `safe.bareRepository`.)
    #[tokio::test]
    async fn a_repository_is_watched_from_inside_its_git_folder() {
        let repo = repo();
        let dir = repo.path().join(".git");
        run_git(repo.path(), &["tag", "v1"]);
        let env = env(&dir).await;
        let mut plan = Plan::default();
        plan.add("git update-ref -d refs/tags/v1".into(), None);
        let pending = Pending::before(&dir, &env, &plan, "inside")
            .await
            .unwrap()
            .unwrap();
        run_git(repo.path(), &["update-ref", "-d", "refs/tags/v1"]);
        let snap = pending.after(&env, false).await.0.expect("kept");
        assert_eq!(snap.saved.len(), 1, "{:?}", snap.saved);
        assert!(!snap.files);
    }

    fn rev(dir: &Path, name: &str) -> String {
        let out = std::process::Command::new("git")
            .args(["rev-parse", name])
            .current_dir(dir)
            .output()
            .unwrap();
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    /// A pipeline that was stopped may have left something running: its
    /// snapshot keeps every ref, not only what was lost so far. One that
    /// lost nothing lets its pending snapshot go.
    #[tokio::test]
    async fn a_stopped_pipeline_keeps_every_ref_and_one_that_lost_nothing_none() {
        let repo = tempfile::tempdir().unwrap();
        let dir = repo.path();
        run_git(dir, &["init", "-q", "-b", "main"]);
        run_git(dir, &["commit", "-q", "--allow-empty", "-m", "one"]);
        run_git(dir, &["commit", "-q", "--allow-empty", "-m", "two"]);
        run_git(dir, &["branch", "other", "HEAD~1"]);
        run_git(dir, &["tag", "v1", "HEAD"]);
        let env = env(dir).await;
        let mut plan = Plan::default();
        plan.add("git tag -d v1".into(), None);

        let pending = Pending::before(dir, &env, &plan, "stopped")
            .await
            .unwrap()
            .unwrap();
        run_git(dir, &["tag", "-d", "v1"]);
        let (snap, _) = pending.after(&env, true).await;
        let snap = snap.expect("kept");
        assert_eq!(
            snap.saved,
            [Saved::Ref {
                name: "refs/tags/v1".into(),
                commit: rev(dir, "main")
            }]
        );
        let parents = rev(dir, &format!("{}^@", snap.git_ref));
        assert!(parents.contains(&rev(dir, "other")), "every ref: {parents}");
        assert_eq!(snap.commit, rev(dir, &snap.git_ref));

        let pending = Pending::before(dir, &env, &plan, "nothing")
            .await
            .unwrap()
            .unwrap();
        let (snap, notes) = pending.after(&env, false).await;
        assert_eq!((snap, notes), (None, Vec::new()));
        let out = std::process::Command::new("git")
            .args(["for-each-ref", "--format=%(refname)", "refs/forge/"])
            .current_dir(dir)
            .output()
            .unwrap();
        let refs = String::from_utf8(out.stdout).unwrap();
        assert_eq!(refs.trim(), "refs/forge/snapshots/stopped");
    }
}
