//! Worktrees Forge makes for runs (spec §7.1), and removes.

use super::git;
use std::path::Path;

/// Check `commit` of the repository `dir` is in out at `at`, on no branch.
/// `env` must come from [`super::safe_env`].
pub async fn add(
    dir: &Path,
    env: &[(String, String)],
    at: &Path,
    commit: &str,
) -> Result<(), String> {
    let path = at.to_string_lossy();
    // A commit, whatever the text could else mean to git.
    let commit = format!("{commit}^{{commit}}");
    let args = ["rev-parse", "--verify", "--quiet", "--end-of-options"];
    let sha = git(dir, env, &[&args[..], &[&commit]].concat())
        .await
        .map_err(|_unknown| format!("`{commit}` isn't a commit here"))?;
    // One left half made, by a forged that was killed, is made again.
    let add = ["worktree", "add", "--quiet", "--force", "--detach"];
    git(dir, env, &[&add[..], &["--", &path, &sha]].concat()).await?;
    Ok(())
}

/// Remove the worktree at `at`, changed files and all.
pub async fn remove(dir: &Path, env: &[(String, String)], at: &Path) -> Result<(), String> {
    let path = at.to_string_lossy();
    let args = ["worktree", "remove", "--force", "--force", "--", &*path];
    git(dir, env, &args).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::safe_env;
    use forge_core::permissions::Hooks;
    use std::os::unix::fs::PermissionsExt;

    /// A repository whose config and hooks run programs: what Forge's own
    /// git does there must start none of them.
    #[tokio::test]
    async fn a_worktree_is_made_without_running_what_the_repository_names() {
        let home = tempfile::tempdir().expect("a folder");
        let dir = home.path().join("app");
        std::fs::create_dir(&dir).expect("a project");
        let ran = home.path().join("ran");
        let path = ("PATH".to_string(), "/usr/bin:/bin".to_string());
        let yours = [
            path.clone(),
            ("GIT_AUTHOR_NAME".into(), "Ada".into()),
            ("GIT_AUTHOR_EMAIL".into(), "ada@example.com".into()),
            ("GIT_COMMITTER_NAME".into(), "Ada".into()),
            ("GIT_COMMITTER_EMAIL".into(), "ada@example.com".into()),
            ("HOME".into(), home.path().display().to_string()),
        ];
        let touch = format!("touch {}; cat", ran.display());
        std::fs::write(dir.join("a.txt"), "one\n").expect("a file");
        std::fs::write(dir.join(".gitattributes"), "*.txt filter=f\n").expect("attributes");
        for args in [
            &["init", "-q", "-b", "main"][..],
            &["add", "."],
            &["commit", "-q", "-m", "one"],
            &["config", "filter.f.smudge", &touch],
            &["config", "core.fsmonitor", &touch],
        ] {
            git(&dir, &yours, args).await.expect("set up");
        }
        let hook = dir.join(".git/hooks/post-checkout");
        std::fs::write(&hook, format!("#!/bin/sh\ntouch {}\n", ran.display())).expect("a hook");
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).expect("runs");

        let env = safe_env(&dir, &[path], Hooks::Off).await;
        let at = home.path().join("worktrees/r1");
        std::fs::create_dir(home.path().join("worktrees")).expect("their folder");
        add(&dir, &env, &at, "main").await.expect("made");
        let text = std::fs::read_to_string(at.join("a.txt")).expect("its files");
        assert_eq!(text, "one\n");
        assert!(!ran.exists(), "something of the repository's ran");

        // Left as a forged that was killed leaves one, it's made again.
        std::fs::remove_dir_all(&at).expect("gone");
        add(&dir, &env, &at, "HEAD").await.expect("made again");
        std::fs::write(at.join("a.txt"), "changed\n").expect("a change");
        remove(&dir, &env, &at).await.expect("removed");
        assert!(!at.exists());
        let left = git(&dir, &env, &["worktree", "list"])
            .await
            .expect("listed");
        assert_eq!(left.lines().count(), 1, "{left}");

        for nothing in ["nowhere", "--help", "HEAD:a.txt", ""] {
            let refused = add(&dir, &env, &at, nothing).await.expect_err(nothing);
            assert!(refused.contains("isn't a commit here"), "{refused}");
            assert!(!at.exists(), "{nothing}");
        }
        assert!(!ran.exists(), "something of the repository's ran");
    }
}
