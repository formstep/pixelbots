//! Worktrees Forge makes for runs (spec §7.1), and removes.

use super::{git, git_with};
use crate::platform::beneath;
use nix::errno::Errno;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

/// What a worktree has checked out as it's made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Checkout<'a> {
    /// A commit, on no branch.
    Commit(&'a str),
    /// A branch that's made there, from a commit. One that's there already
    /// isn't taken over.
    NewBranch { name: &'a str, from: &'a str },
    /// A branch that's there, by its short name. Whether it's checked out
    /// elsewhere is for the caller to see to: this doesn't.
    Branch(&'a str),
}

/// Make a worktree of the repository `dir` at `at`, with `checkout`; its
/// commit's sha. `env` must come from [`super::safe_env`].
pub async fn add(
    dir: &Path,
    env: &[(String, String)],
    at: &Path,
    checkout: Checkout<'_>,
) -> Result<String, String> {
    let path = at.to_string_lossy();
    let sha = match checkout {
        Checkout::Commit(commit) | Checkout::NewBranch { from: commit, .. } => {
            commit_of(dir, env, commit).await?
        }
        Checkout::Branch(name) => commit_of(dir, env, &format!("refs/heads/{name}")).await?,
    };
    // One left half made, by a git or a forged that was killed, is made
    // again: its record is there without the worktree, and may be locked,
    // which takes the second `--force`.
    let mut add = vec!["worktree", "add", "--quiet", "--force", "--force"];
    let from = match checkout {
        Checkout::Commit(_) => {
            add.push("--detach");
            &sha
        }
        Checkout::NewBranch { name, .. } => {
            add.extend(["-b", name]);
            &sha
        }
        Checkout::Branch(name) => name,
    };
    add.extend(["--", &path, from]);
    let making = making(at);
    let held = File::create(&making).and_then(|file| file.lock_shared().map(|()| file));
    let held = held.map_err(|e| format!("{}: {e}", making.display()))?;
    let made = git_with(dir, env, &add, held.into()).await;
    // It's empty, and there's one only while a worktree is made.
    let _ = std::fs::remove_file(&making);
    made.map(|_| sha)
}

/// The file that the git that makes a worktree at `at` holds a lock on.
fn making(at: &Path) -> PathBuf {
    let name = at.file_name().unwrap_or_default().to_string_lossy();
    at.with_file_name(format!(".{name}.making"))
}

/// Whether a git that makes a worktree at `at` still runs: one a forged that
/// was killed had started goes on without it, writes there, and removes what
/// is at `at` if it fails.
pub fn is_made_now(at: &Path) -> bool {
    // Not one that can't be read either: nothing then says it ended.
    match File::open(making(at)) {
        Ok(file) => file.try_lock().is_err(),
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    }
}

/// The commit `commit` names in the repository `dir`, whatever else the
/// text could mean to git.
pub async fn commit_of(
    dir: &Path,
    env: &[(String, String)],
    commit: &str,
) -> Result<String, String> {
    let named = format!("{commit}^{{commit}}");
    let args = [
        "rev-parse",
        "--verify",
        "--quiet",
        "--end-of-options",
        &named,
    ];
    git(dir, env, &args)
        .await
        .map_err(|_unknown| format!("`{commit}` isn't a commit here"))
}

/// Remove the worktree at `at`, changed files and all, and what the
/// repositories `dirs` keep of it, if either is there. Forge removes them, not git: git reads a
/// folder's kind and then opens it by its name, so a process a run's
/// command left running can swap one for a link in between and have git
/// delete what the link leads to. Each folder is opened from the one above
/// it, none a link ([`beneath`]); a repository's own folder is its `.git`,
/// not where git, which reads a `HEAD` a bot may break, would look.
pub async fn remove(dirs: Vec<PathBuf>, at: &Path) -> Result<(), String> {
    let at = at.to_path_buf();
    tokio::task::spawn_blocking(move || removed(&dirs, &at))
        .await
        .map_err(|e| format!("the removal stopped: {e}"))?
}

fn removed(dirs: &[PathBuf], at: &Path) -> Result<(), String> {
    let failed = |e: Errno| format!("`{}` wasn't removed: {}", at.display(), beneath::why(e));
    // `at` as Forge named it, in its data folder's real path: not found
    // again through links, which a bot may put in the folders above it.
    let (Some(above), Some(name)) = (at.parent(), at.file_name()) else {
        return Err(failed(Errno::EINVAL));
    };
    let above = beneath::folder(above).map_err(failed)?;
    // What a repository keeps of it: the folder in its `worktrees` whose
    // `gitdir` names this one, as git wrote it there, where no bot may
    // write; not what the worktree's own `.git` says. Not `git worktree
    // prune`, which forgets every worktree of yours it can't find.
    let mut records: Vec<PathBuf> = dirs
        .iter()
        .filter_map(|dir| Some(dir.canonicalize().ok()?.join(".git/worktrees")))
        .collect();
    // Several projects may share one folder.
    records.sort();
    records.dedup();
    let kept: Vec<_> = records
        .iter()
        .filter_map(|records| kept_of(records, &at.join(".git")))
        .collect();
    match beneath::remove(above.as_fd(), name) {
        // A forged that was killed had come that far.
        Ok(()) | Err(Errno::ENOENT) => {}
        Err(e) => return Err(failed(e)),
    }
    for (records, name) in kept {
        beneath::remove(records.as_fd(), &name).map_err(failed)?;
    }
    Ok(())
}

/// The folder in `records`, a repository's `worktrees`, that git keeps for
/// the worktree whose `.git` is `git`: its `gitdir` file names it, as git
/// wrote it there, where no bot may write: by its text, or relative to
/// that folder without following a link, which a bot may have put where
/// one of yours was. Not one if two do.
fn kept_of(records: &Path, git: &Path) -> Option<(OwnedFd, OsString)> {
    let folder = beneath::folder(records).ok()?;
    let names = beneath::names(folder.as_fd(), 4096).ok()?;
    let mut matching = names.into_iter().filter(|(name, _)| {
        let Ok(record) = beneath::inner(folder.as_fd(), name) else {
            return false;
        };
        let Ok(text) = beneath::read(record.as_fd(), OsStr::new("gitdir")) else {
            return false;
        };
        let text = OsStr::from_bytes(text.strip_suffix(b"\n").unwrap_or(&text));
        // Relative to that folder, with `worktree.useRelativePaths`.
        lexical(&records.join(name).join(text)) == git
    });
    let (kept, _) = matching.next()?;
    matching.next().is_none().then_some((folder, kept))
}

/// `path` with its `.` and `..` taken out by name.
fn lexical(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Removing a worktree of Forge's forgets that one only: a worktree
    /// of yours that isn't where it was, on a disk not mounted now, stays
    /// known to your repository.
    #[tokio::test]
    async fn only_the_worktree_removed_is_forgotten() {
        let home = tempfile::tempdir().expect("a folder");
        let base = home.path().canonicalize().unwrap();
        let dir = base.join("app");
        let ok = std::process::Command::new("/bin/sh")
            .args(["-c", "git init -q app && git -C app -c user.name=t -c user.email=t@t \
                          commit -q --allow-empty -m x && git -C app worktree add -q --detach ../yours \
                          && mv yours elsewhere"])
            .current_dir(&base)
            .status()
            .unwrap();
        assert!(ok.success());
        let env = safe_env(&dir, &[("PATH".into(), "/usr/bin:/bin".into())], Hooks::Off).await;
        let at = base.join("wt");
        add(&dir, &env, &at, Checkout::Commit("HEAD"))
            .await
            .expect("made");
        remove(vec![dir.clone()], &at).await.expect("removed");
        assert!(!at.exists());
        assert!(!dir.join(".git/worktrees/wt").exists(), "forgotten");
        let yours = dir.join(".git/worktrees/yours");
        assert!(yours.exists(), "yours is still known");
        // Whichever of the folders keeps it, one that isn't there among them,
        // and one that two projects share.
        add(&dir, &env, &at, Checkout::Commit("HEAD"))
            .await
            .expect("made");
        let other = base.join("other");
        std::fs::create_dir_all(other.join(".git/worktrees")).unwrap();
        let folders = vec![base.join("gone"), other, dir.clone(), dir.clone()];
        remove(folders, &at).await.expect("removed");
        assert!(!dir.join(".git/worktrees/wt").exists(), "forgotten");
        assert!(yours.exists(), "yours is still known");
        // Nor one that its `.git`, which a bot may write, names.
        add(&dir, &env, &at, Checkout::Commit("HEAD"))
            .await
            .expect("made");
        std::fs::write(at.join(".git"), format!("gitdir: {}\n", yours.display())).unwrap();
        remove(vec![dir.clone()], &at).await.expect("removed");
        assert!(yours.exists(), "yours is still known");
        assert!(!dir.join(".git/worktrees/wt").exists(), "forgotten");
        // As git records it with relative paths.
        let relative = ["config", "worktree.useRelativePaths", "true"];
        let set = std::process::Command::new("git")
            .args(relative)
            .current_dir(&dir)
            .status();
        assert!(set.unwrap().success());
        add(&dir, &env, &at, Checkout::Commit("HEAD"))
            .await
            .expect("made");
        let record = std::fs::read_to_string(dir.join(".git/worktrees/wt/gitdir")).unwrap();
        assert!(!record.starts_with('/'), "{record}");
        remove(vec![dir.clone()], &at).await.expect("removed");
        assert!(
            !dir.join(".git/worktrees/wt").exists(),
            "forgotten: {record}"
        );
    }

    /// A git killed as it made a worktree leaves its record locked, with the
    /// folder half there or not at all, and the branch made: the branch is
    /// checked out all the same, and one there already isn't made anew.
    #[tokio::test]
    async fn a_worktree_left_half_made_is_made_on_the_branch_its_git_made() {
        let home = tempfile::tempdir().expect("a folder");
        let base = home.path().canonicalize().unwrap();
        let dir = base.join("app");
        let ok = std::process::Command::new("/bin/sh")
            .args([
                "-c",
                "git init -q app && git -C app -c user.name=t -c user.email=t@t \
                          commit -q --allow-empty -m x",
            ])
            .current_dir(&base)
            .status()
            .unwrap();
        assert!(ok.success());
        let env = safe_env(&dir, &[("PATH".into(), "/usr/bin:/bin".into())], Hooks::Off).await;
        let at = base.join("wt");
        let new = Checkout::NewBranch {
            name: "forge/card-1",
            from: "HEAD",
        };
        let sha = add(&dir, &env, &at, new).await.expect("made");
        std::fs::remove_dir_all(&at).unwrap();
        std::fs::write(dir.join(".git/worktrees/wt/locked"), "initializing").unwrap();
        let taken = add(&dir, &env, &at, new).await.expect_err("it's there");
        assert!(taken.contains("already exists"), "{taken}");
        let again = add(&dir, &env, &at, Checkout::Branch("forge/card-1")).await;
        assert_eq!(again.expect("made"), sha);
        let head = std::fs::read_to_string(dir.join(".git/worktrees/wt/HEAD")).unwrap();
        assert_eq!(head, "ref: refs/heads/forge/card-1\n");
        assert!(!dir.join(".git/worktrees/wt/locked").exists());
    }

    /// A `HEAD` a bot broke sends git to a repository above, which a bot
    /// may have made with a record naming the worktree: Forge looks only in
    /// the project's own `.git`.
    #[tokio::test]
    async fn the_record_is_looked_for_in_the_projects_own_git() {
        let home = tempfile::tempdir().expect("a folder");
        let base = home.path().canonicalize().unwrap();
        let dir = base.join("outer/app");
        let ok = std::process::Command::new("/bin/sh")
            .args([
                "-c",
                "git init -q outer && git init -q outer/app && git -C outer/app \
                          -c user.name=t -c user.email=t@t commit -q --allow-empty -m x",
            ])
            .current_dir(&base)
            .status()
            .unwrap();
        assert!(ok.success());
        let env = safe_env(&dir, &[("PATH".into(), "/usr/bin:/bin".into())], Hooks::Off).await;
        let at = base.join("wt");
        add(&dir, &env, &at, Checkout::Commit("HEAD"))
            .await
            .expect("made");
        let planted = base.join("outer/.git/worktrees/important");
        std::fs::create_dir_all(&planted).unwrap();
        std::fs::write(planted.join("gitdir"), format!("{}/.git\n", at.display())).unwrap();
        std::fs::write(dir.join(".git/HEAD"), "garbage\n").unwrap();
        remove(vec![dir.clone()], &at).await.expect("removed");
        assert!(
            planted.exists(),
            "a record of the repository above was removed"
        );
        assert!(!dir.join(".git/worktrees/wt").exists(), "forgotten");
    }

    /// A link a bot puts for a folder above Forge's data, to a folder of
    /// yours, has Forge remove nothing: it doesn't find the worktree again.
    #[tokio::test]
    async fn a_link_above_forges_data_leads_no_removal() {
        let home = tempfile::tempdir().expect("a folder");
        let base = home.path().canonicalize().unwrap();
        let dir = base.join("app");
        let ok = std::process::Command::new("/bin/sh")
            .args([
                "-c",
                "git init -q app && git -C app -c user.name=t -c user.email=t@t \
                          commit -q --allow-empty -m x && mkdir -p a/forge victim/Documents \
                          && touch victim/Documents/kept",
            ])
            .current_dir(&base)
            .status()
            .unwrap();
        assert!(ok.success());
        let env = safe_env(&dir, &[("PATH".into(), "/usr/bin:/bin".into())], Hooks::Off).await;
        let at = base.join("a/forge/wt");
        add(&dir, &env, &at, Checkout::Commit("HEAD"))
            .await
            .expect("made");
        std::fs::rename(base.join("a"), base.join("a_old")).unwrap();
        std::fs::create_dir_all(base.join("fake/forge")).unwrap();
        std::os::unix::fs::symlink(base.join("victim/Documents"), base.join("fake/forge/wt"))
            .unwrap();
        std::os::unix::fs::symlink(base.join("fake"), base.join("a")).unwrap();
        remove(vec![dir.clone()], &at)
            .await
            .expect_err("not found again");
        assert!(
            base.join("victim/Documents/kept").exists(),
            "yours was removed"
        );
    }

    /// Two records that name the worktree: neither is removed.
    #[tokio::test]
    async fn two_records_of_one_worktree_are_both_kept() {
        let home = tempfile::tempdir().expect("a folder");
        let base = home.path().canonicalize().unwrap();
        let dir = base.join("app");
        let ok = std::process::Command::new("/bin/sh")
            .args([
                "-c",
                "git init -q app && git -C app -c user.name=t -c user.email=t@t \
                          commit -q --allow-empty -m x",
            ])
            .current_dir(&base)
            .status()
            .unwrap();
        assert!(ok.success());
        let env = safe_env(&dir, &[("PATH".into(), "/usr/bin:/bin".into())], Hooks::Off).await;
        let at = base.join("wt");
        add(&dir, &env, &at, Checkout::Commit("HEAD"))
            .await
            .expect("made");
        let other = dir.join(".git/worktrees/other");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("gitdir"), format!("{}/.git\n", at.display())).unwrap();
        remove(vec![dir.clone()], &at).await.expect("removed");
        assert!(other.exists() && dir.join(".git/worktrees/wt").exists());
    }

    /// A link a bot puts where a worktree of yours was, to the one Forge
    /// removes, doesn't make Forge forget yours.
    #[tokio::test]
    async fn a_link_where_yours_was_doesnt_make_it_forgotten() {
        let home = tempfile::tempdir().expect("a folder");
        let base = home.path().canonicalize().unwrap();
        let dir = base.join("app");
        let ok = std::process::Command::new("/bin/sh")
            .args([
                "-c",
                "git init -q app && git -C app -c user.name=t -c user.email=t@t \
                          commit -q --allow-empty -m x && git -C app worktree add -q --detach ../a \
                          && mv a gone",
            ])
            .current_dir(&base)
            .status()
            .unwrap();
        assert!(ok.success());
        let env = safe_env(&dir, &[("PATH".into(), "/usr/bin:/bin".into())], Hooks::Off).await;
        let at = base.join("wt");
        add(&dir, &env, &at, Checkout::Commit("HEAD"))
            .await
            .expect("made");
        std::os::unix::fs::symlink(&at, base.join("a")).unwrap();
        remove(vec![dir.clone()], &at).await.expect("removed");
        assert!(dir.join(".git/worktrees/a").exists(), "yours was forgotten");
        assert!(!dir.join(".git/worktrees/wt").exists(), "forgotten");
    }

    /// A process a run left running swaps the worktree's folders for links
    /// to a folder outside, again and again, as the worktree is removed:
    /// nothing outside goes.
    #[tokio::test]
    async fn a_worktree_is_removed_without_following_a_link_swapped_in() {
        let python = Path::new("/usr/bin/python3");
        if !python.exists() {
            return;
        }
        let home = tempfile::tempdir().expect("a folder");
        let base = home.path().canonicalize().unwrap();
        let (dir, at, victim) = (base.join("app"), base.join("wt"), base.join("victim"));
        std::fs::create_dir_all(&victim).unwrap();
        for i in 0..200 {
            std::fs::write(victim.join(format!("f{i}")), "v").unwrap();
        }
        let sh = |line: &str| {
            let ok = std::process::Command::new("/bin/sh")
                .args(["-c", line])
                .current_dir(&base)
                .status()
                .unwrap();
            assert!(ok.success(), "{line}");
        };
        sh(
            "git init -q app && cd app && for i in $(seq 0 49); do mkdir d$i; \
            for j in 1 2 3 4 5 6 7 8; do echo x > d$i/f$j; done; done \
            && git add -A && git -c user.name=t -c user.email=t@t commit -qm x",
        );
        let env = safe_env(&dir, &[("PATH".into(), "/usr/bin:/bin".into())], Hooks::Off).await;
        add(&dir, &env, &at, Checkout::Commit("HEAD"))
            .await
            .expect("made");
        let racer = r"
import ctypes, os, sys, time
libc = ctypes.CDLL(None)
os.chdir(sys.argv[1])
for i in range(50):
    os.symlink(sys.argv[2], 'l%d' % i)
end = time.time() + 2
while time.time() < end:
    for i in range(50):
        libc.renamex_np(b'd%d' % i, b'l%d' % i, 2)
";
        let mut racing = std::process::Command::new(python)
            .args(["-c", racer])
            .arg(&at)
            .arg(&victim)
            .spawn()
            .unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        let _ = remove(vec![dir.clone()], &at).await;
        let _ = racing.wait();
        let left = std::fs::read_dir(&victim).unwrap().count();
        assert_eq!(left, 200, "files outside were deleted");
        // Once nothing swaps any more, it goes, its links as links.
        if at.exists() {
            remove(vec![dir.clone()], &at).await.expect("removed");
        }
        assert!(!at.exists());
        assert_eq!(std::fs::read_dir(&victim).unwrap().count(), 200);
    }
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
        // In Forge's data folder, whose real path forged finds as it starts.
        let real = home.path().canonicalize().expect("its real path");
        let at = real.join("worktrees/r1");
        std::fs::create_dir(real.join("worktrees")).expect("their folder");
        add(&dir, &env, &at, Checkout::Commit("main"))
            .await
            .expect("made");
        let text = std::fs::read_to_string(at.join("a.txt")).expect("its files");
        assert_eq!(text, "one\n");
        assert!(!ran.exists(), "something of the repository's ran");

        // Left as a forged that was killed leaves one, it's made again.
        std::fs::remove_dir_all(&at).expect("gone");
        add(&dir, &env, &at, Checkout::Commit("HEAD"))
            .await
            .expect("made again");
        std::fs::write(at.join("a.txt"), "changed\n").expect("a change");
        remove(vec![dir.clone()], &at).await.expect("removed");
        assert!(!at.exists());
        let left = git(&dir, &env, &["worktree", "list"])
            .await
            .expect("listed");
        assert_eq!(left.lines().count(), 1, "{left}");

        for nothing in ["nowhere", "--help", "HEAD:a.txt", ""] {
            let refused = add(&dir, &env, &at, Checkout::Commit(nothing))
                .await
                .expect_err(nothing);
            assert!(refused.contains("isn't a commit here"), "{refused}");
            assert!(!at.exists(), "{nothing}");
        }
        assert!(!ran.exists(), "something of the repository's ran");
    }
}
