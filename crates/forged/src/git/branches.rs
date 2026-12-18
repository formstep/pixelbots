//! What forged watches of a project's repository (spec §9.1): its branches,
//! and which of them have a commit that wasn't there before.

use super::{git, git_input};
use std::collections::BTreeMap;
use std::path::Path;

/// The commit each branch is at, by the branch's name.
pub type Branches = BTreeMap<String, String>;

/// A branch that has commits it didn't have when it was last looked at.
///
/// Who made them isn't known: a commit's message, its `Forge-Run` trailer
/// too, is anyone's to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
    pub branch: String,
    /// The branch's newest commit.
    pub sha: String,
}

/// The local branches of the repository `dir` is in. `env` must come from
/// [`super::safe_env`], as for the others here.
pub async fn branches(dir: &Path, env: &[(String, String)]) -> Result<Branches, String> {
    let format = "--format=%(objectname) %(refname:lstrip=2)";
    let listed = git(dir, env, &["for-each-ref", format, "refs/heads/"]).await?;
    Ok(listed
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(sha, branch)| (branch.to_string(), sha.to_string()))
        .collect())
}

/// The branches that moved to a commit they didn't have, or came with one
/// no branch had, between `before` and `now`: one moved on to where another
/// is has moved too. A branch made where another was, or moved back to an
/// old commit, hasn't.
pub async fn moved(
    dir: &Path,
    env: &[(String, String)],
    before: &Branches,
    now: &Branches,
) -> Result<Vec<Moved>, String> {
    let mut moved = Vec::new();
    for (branch, sha) in now {
        let had: Vec<&String> = match before.get(branch) {
            Some(had) if had == sha => continue,
            Some(had) => vec![had],
            None => before.values().collect(),
        };
        if has_new(dir, env, sha, &had).await? {
            moved.push(Moved {
                branch: branch.clone(),
                sha: sha.clone(),
            });
        }
    }
    Ok(moved)
}

/// Whether `sha` or a commit behind it isn't reachable from `had`.
async fn has_new(
    dir: &Path,
    env: &[(String, String)],
    sha: &str,
    had: &[&String],
) -> Result<bool, String> {
    let mut revisions = format!("{sha}\n");
    for old in had {
        revisions.push('^');
        revisions.push_str(old);
        revisions.push('\n');
    }
    // A commit a branch had may be gone by now.
    let args = ["rev-list", "--max-count=1", "--ignore-missing", "--stdin"];
    let new = git_input(dir, env, &args, &revisions).await?;
    Ok(!new.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::safe_env;
    use forge_core::permissions::Hooks;

    struct Repo {
        dir: tempfile::TempDir,
        env: Vec<(String, String)>,
    }

    impl Repo {
        async fn new() -> Self {
            let dir = tempfile::tempdir().expect("a folder");
            let base = [
                ("PATH", "/usr/bin:/bin:/opt/homebrew/bin"),
                ("HOME", dir.path().to_str().expect("a path")),
                ("GIT_AUTHOR_NAME", "Ada"),
            ]
            .map(|(k, v)| (k.to_string(), v.to_string()));
            let mut env = safe_env(dir.path(), &base, Hooks::Off).await;
            for who in ["AUTHOR", "COMMITTER"] {
                env.push((format!("GIT_{who}_NAME"), "Ada".into()));
                env.push((format!("GIT_{who}_EMAIL"), "ada@example.com".into()));
            }
            let repo = Self { dir, env };
            repo.git(&["init", "-q", "-b", "main"]).await;
            repo
        }

        async fn git(&self, args: &[&str]) -> String {
            git(self.dir.path(), &self.env, args).await.expect("git")
        }

        async fn commit(&self, message: &str) -> String {
            self.git(&["commit", "-q", "--allow-empty", "-m", message])
                .await;
            self.git(&["rev-parse", "HEAD"]).await
        }

        async fn branches(&self) -> Branches {
            branches(self.dir.path(), &self.env).await.expect("listed")
        }

        async fn moved_since(&self, before: &Branches) -> Vec<(String, String)> {
            let now = self.branches().await;
            let moved = moved(self.dir.path(), &self.env, before, &now).await;
            let moved = moved.expect("compared").into_iter();
            moved.map(|m| (m.branch, m.sha)).collect()
        }
    }

    #[tokio::test]
    async fn a_branch_moves_when_it_has_a_commit_none_had() {
        let repo = Repo::new().await;
        let none = repo.branches().await;
        assert!(none.is_empty(), "no commit yet");
        let first = repo.commit("one").await;
        assert_eq!(
            repo.moved_since(&none).await,
            [("main".into(), first.clone())]
        );

        let seen = repo.branches().await;
        assert!(repo.moved_since(&seen).await.is_empty());
        repo.git(&["branch", "from-main"]).await;
        assert!(repo.moved_since(&seen).await.is_empty(), "no new commit");

        repo.git(&["switch", "-q", "from-main"]).await;
        repo.commit("two").await;
        let last = repo.commit("three").await;
        let expected = [("from-main".to_string(), last.clone())];
        assert_eq!(repo.moved_since(&seen).await, expected, "its newest only");

        // Moved on to where another is: it has commits it didn't have.
        let seen = repo.branches().await;
        repo.git(&["switch", "-q", "main"]).await;
        repo.git(&["merge", "-q", "--ff-only", "from-main"]).await;
        let expected = [("main".to_string(), last.clone())];
        assert_eq!(repo.moved_since(&seen).await, expected, "fast-forwarded");
        repo.git(&["switch", "-q", "from-main"]).await;

        let seen = repo.branches().await;
        repo.git(&["reset", "-q", "--hard", &first]).await;
        repo.git(&["branch", "-D", "main"]).await;
        assert!(repo.moved_since(&seen).await.is_empty(), "moved back, gone");
    }

    #[tokio::test]
    async fn a_commit_that_is_gone_doesnt_stop_the_next_from_being_seen() {
        let repo = Repo::new().await;
        let gone = Branches::from([("main".into(), "1".repeat(40))]);
        let first = repo.commit("one").await;
        assert_eq!(repo.moved_since(&gone).await, [("main".into(), first)]);
    }
}
