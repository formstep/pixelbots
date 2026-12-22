//! Where a repository's branches, remote-tracking branches and `HEAD` are,
//! around a bot's command line: which refs it moved (ADR 13), whatever its
//! words, a script's commit or a branch put on an old commit included.

use super::git;
use forge_store::run_moves::Move;
use std::collections::BTreeMap;
use std::path::Path;

/// Which refs a command line moved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Moves {
    /// These; none outside a repository.
    Known(Vec<Move>),
    /// The refs couldn't be read around it, or what it left running may
    /// still move them: the run is unsettled (ADR 13).
    Unknown,
}

impl Default for Moves {
    fn default() -> Self {
        Self::Known(Vec::new())
    }
}

/// Each ref's object, by its full name; the worktree's `HEAD` as `HEAD`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tips(BTreeMap<String, String>);

impl Tips {
    /// The refs of the repository `repo` is in. A `HEAD` not yet on a
    /// commit isn't one.
    pub async fn of(repo: &Path, env: &[(String, String)]) -> Result<Self, String> {
        let format = "--format=%(refname) %(objectname)";
        let listed = git(
            repo,
            env,
            &["for-each-ref", format, "refs/heads/", "refs/remotes/"],
        )
        .await?;
        let mut tips: BTreeMap<String, String> = listed
            .lines()
            .filter_map(|line| line.split_once(' '))
            .map(|(name, sha)| (name.to_owned(), sha.to_owned()))
            .collect();
        let head = git(
            repo,
            env,
            &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"],
        )
        .await;
        if let Ok(head) = head {
            tips.insert("HEAD".into(), head);
        }
        Ok(Self(tips))
    }

    /// The refs `self` has at another commit than `before` had them at, or
    /// that `before` didn't have.
    pub fn moved_since(&self, before: &Self) -> Vec<Move> {
        self.0
            .iter()
            .filter(|(name, sha)| before.0.get(*name) != Some(*sha))
            .map(|(name, sha)| Move {
                name: name.clone(),
                sha: sha.clone(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tips(all: &[(&str, &str)]) -> Tips {
        Tips(
            all.iter()
                .map(|(n, s)| ((*n).into(), (*s).into()))
                .collect(),
        )
    }

    /// A ref moved, or new, is; one gone or where it was isn't.
    #[test]
    fn moved_is_what_is_somewhere_else_now() {
        let before = tips(&[
            ("refs/heads/main", "a"),
            ("refs/heads/gone", "a"),
            ("HEAD", "a"),
        ]);
        let after = tips(&[
            ("refs/heads/main", "b"),
            ("refs/heads/new", "a"),
            ("HEAD", "a"),
        ]);
        let moved: Vec<(String, String)> = after
            .moved_since(&before)
            .into_iter()
            .map(|m| (m.name, m.sha))
            .collect();
        let want = [("refs/heads/main", "b"), ("refs/heads/new", "a")];
        assert_eq!(moved, want.map(|(n, s)| (n.to_string(), s.to_string())));
    }
}
