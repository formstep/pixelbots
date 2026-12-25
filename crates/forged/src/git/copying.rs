//! What Forge asks a repository to make a card's copy of it (spec §7.1):
//! which branch your checkout is on and what in it isn't committed, whether
//! a copy would have every file, and what may be brought along. `env` must
//! come from [`super::safe_env`], as for all of Forge's git.

use super::{git, git_most, git_raw};
use std::path::{Path, PathBuf};

/// The most bytes of names, or of counts of lines, that are read.
const MOST: usize = 16 << 20;

/// The branch `dir` is on, by its short name; `None` if it's on none.
pub async fn on_branch(dir: &Path, env: &[(String, String)]) -> Option<String> {
    let head = git(dir, env, &["symbolic-ref", "-q", "HEAD"]).await.ok()?;
    head.strip_prefix("refs/heads/").map(String::from)
}

/// A branch of a repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    /// The commit it's at.
    pub tip: String,
    /// The worktree it's checked out in, if it's in one.
    pub checked_out: Option<PathBuf>,
}

/// The branch `name` of the repository `dir` is in, if there is one.
pub async fn branch(
    dir: &Path,
    env: &[(String, String)],
    name: &str,
) -> Result<Option<Branch>, String> {
    let full = format!("refs/heads/{name}");
    let format = "--format=%(objectname) %(refname)%00%(worktreepath)";
    // A pattern without a `*` is the ref itself, or a folder of refs.
    let listed = git(dir, env, &["for-each-ref", format, &full]).await?;
    Ok(listed.lines().find_map(|line| {
        let (named, at) = line.split_once('\0')?;
        let (tip, found) = named.split_once(' ')?;
        (found == full).then(|| Branch {
            tip: tip.to_string(),
            checked_out: (!at.is_empty()).then(|| PathBuf::from(at)),
        })
    }))
}

/// Whether the branch `name` has the commit `sha`; not if either is gone.
pub async fn has(dir: &Path, env: &[(String, String)], name: &str, sha: &str) -> bool {
    let full = format!("refs/heads/{name}");
    let args = [
        "for-each-ref",
        "--format=%(refname)",
        "--contains",
        sha,
        &full,
    ];
    let listed = git(dir, env, &args).await.unwrap_or_default();
    listed.lines().any(|line| line == full)
}

/// Why a worktree of the newest commit of `dir` wouldn't have every file as
/// your checkout does, if it wouldn't: Forge fetches no submodule and runs
/// no filter that a repository names.
pub async fn left_short(
    dir: &Path,
    env: &[(String, String)],
) -> Result<Option<&'static str>, String> {
    let listed = git_raw(dir, env, &["ls-tree", "-r", "-z", "--full-tree", "HEAD"]).await?;
    let mut attributes = Vec::new();
    for entry in listed.split(|b| *b == 0).filter(|e| !e.is_empty()) {
        // `<mode> <type> <id>\t<path>`
        let entry = String::from_utf8_lossy(entry);
        let Some((meta, path)) = entry.split_once('\t') else {
            continue;
        };
        let mut fields = meta.split(' ');
        let (mode, id) = (fields.next(), fields.nth(1));
        if mode == Some("160000") || path == ".gitmodules" {
            return Ok(Some("it uses submodules"));
        }
        let name = path.rsplit('/').next();
        if name.is_some_and(|name| name.eq_ignore_ascii_case(".gitattributes")) {
            attributes.extend(id.map(String::from));
        }
    }
    let mut why = None;
    for id in attributes {
        let text = git_raw(dir, env, &["cat-file", "blob", &id]).await?;
        match filter_in(&String::from_utf8_lossy(&text)) {
            Some("lfs") => return Ok(Some("it uses Git LFS")),
            Some(_) => why = Some("it uses a filter of Git's"),
            None => {}
        }
    }
    Ok(why)
}

/// The first filter that the attributes `text` set for any file: LFS, if
/// that's among them.
fn filter_in(text: &str) -> Option<&str> {
    let lines = text.lines().map(str::trim_start);
    let set = lines
        .filter(|line| !line.starts_with('#'))
        .flat_map(|line| {
            // The first word is the pattern.
            let words = line.split_whitespace().skip(1);
            words.filter_map(|word| word.strip_prefix("filter="))
        });
    let filters: Vec<&str> = set.collect();
    let lfs = filters.iter().find(|name| **name == "lfs");
    lfs.or(filters.first()).copied()
}

/// The files in the checkout `dir` that differ from its newest commit and
/// aren't ignored, new ones too, by their paths from its top.
pub async fn uncommitted(dir: &Path, env: &[(String, String)]) -> Result<Vec<String>, String> {
    let args = [
        "--no-optional-locks",
        "status",
        "--porcelain",
        "-z",
        "--no-renames",
        "--untracked-files=all",
    ];
    let Some(listed) = git_most(dir, env, &args, MOST).await? else {
        return Err("too many files to list have changed".into());
    };
    let entries = listed.split(|b| *b == 0).filter(|e| e.len() > 3);
    // `XY <path>`
    Ok(entries
        .map(|entry| String::from_utf8_lossy(&entry[3..]).into_owned())
        .collect())
}

/// How many files the commit `tip` changed since it left the branch `onto`,
/// or since `base` if that's gone, with the lines it added and removed.
pub async fn changed(
    dir: &Path,
    env: &[(String, String)],
    (onto, base): (&str, &str),
    tip: &str,
) -> Result<(u32, u64, u64), String> {
    let onto = format!("refs/heads/{onto}");
    let left = git(dir, env, &["merge-base", &onto, tip]).await;
    let from = left.unwrap_or_else(|_gone| base.to_string());
    let args = [
        "diff",
        "--numstat",
        "-z",
        "--no-renames",
        "--no-ext-diff",
        "--no-textconv",
        "--end-of-options",
        &from,
        tip,
        "--",
    ];
    let Some(listed) = git_most(dir, env, &args, MOST).await? else {
        return Err("too many files to count have changed".into());
    };
    let mut total = (0, 0, 0);
    for entry in listed.split(|b| *b == 0).filter(|e| !e.is_empty()) {
        // `<added>\t<removed>\t<path>`, or `-` for both of a file that's no
        // text.
        let entry = String::from_utf8_lossy(entry);
        let mut counts = entry.split('\t').map(|n| n.parse().unwrap_or(0));
        total.0 += 1;
        total.1 += counts.next().unwrap_or(0);
        total.2 += counts.next().unwrap_or(0);
    }
    Ok(total)
}

/// Whether git ignores `path`, a path in the worktree `dir`, there or not;
/// a folder's ends with `/`. One it tracks is never ignored.
pub async fn ignores(dir: &Path, env: &[(String, String)], path: &str) -> bool {
    let args = ["check-ignore", "-q", "--", path];
    git(dir, env, &args).await.is_ok()
}

/// Whether git tracks `path` in the worktree `dir`, or anything in it.
pub async fn tracks(dir: &Path, env: &[(String, String)], path: &str) -> Result<bool, String> {
    let args = ["--literal-pathspecs", "ls-files", "-z", "--", path];
    git_most(dir, env, &args, 1)
        .await
        .map(|listed| listed.is_none_or(|names| !names.is_empty()))
}

/// Whether a merge or the like in the worktree `dir` isn't finished: its
/// files may have both sides marked in them, and a commit of them would
/// lose where one side came from.
pub async fn is_merging(dir: &Path, env: &[(String, String)]) -> Result<bool, String> {
    if !git(dir, env, &["ls-files", "--unmerged"]).await?.is_empty() {
        return Ok(true);
    }
    let under_way = ["rev-parse", "-q", "--verify", "MERGE_HEAD"];
    Ok(git(dir, env, &under_way).await.is_ok())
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
            forge_testkit::write(dir.path(), "a.txt", "one\n");
            for args in [
                &["init", "-q", "-b", "main"][..],
                &["add", "."],
                &["commit", "-q", "-m", "one"],
            ] {
                sh(dir.path(), args);
            }
            let base = [("PATH".to_string(), "/usr/bin:/bin".to_string())];
            let env = safe_env(dir.path(), &base, Hooks::Off).await;
            Self { dir, env }
        }

        fn at(&self) -> &Path {
            self.dir.path()
        }

        fn write(&self, path: &str, text: &str) {
            forge_testkit::write(self.at(), path, text);
        }

        fn commit(&self) {
            sh(self.at(), &["add", "-A"]);
            sh(self.at(), &["commit", "-q", "-m", "more"]);
        }
    }

    fn sh(at: &Path, args: &[&str]) {
        let done = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .current_dir(at)
            .status();
        assert!(done.expect("git").success(), "{args:?}");
    }

    #[tokio::test]
    async fn a_branch_is_found_by_its_whole_name_and_where_its_checked_out() {
        let repo = Repo::new().await;
        let (at, env) = (repo.at(), &*repo.env);
        sh(at, &["branch", "forge/card-80"]);
        assert_eq!(on_branch(at, env).await.as_deref(), Some("main"));
        let main = branch(at, env, "main").await.unwrap().expect("there");
        let here = at.canonicalize().unwrap();
        assert_eq!(main.checked_out, Some(here));
        let card = branch(at, env, "forge/card-80").await.unwrap();
        assert_eq!(card.expect("there").checked_out, None);
        for not_one in ["forge/card-8", "forge", "forge/*"] {
            assert_eq!(branch(at, env, not_one).await, Ok(None), "{not_one}");
        }
        assert!(has(at, env, "forge/card-80", &main.tip).await);
        repo.write("a.txt", "two\n");
        repo.commit();
        let tip = branch(at, env, "main").await.unwrap().expect("there").tip;
        assert!(!has(at, env, "forge/card-80", &tip).await);
        sh(at, &["checkout", "-q", "--detach"]);
        assert_eq!(on_branch(at, env).await, None);
    }

    #[tokio::test]
    async fn a_repository_with_lfs_a_filter_or_a_submodule_has_files_a_copy_lacks() {
        let repo = Repo::new().await;
        let (at, env) = (repo.at(), &*repo.env);
        assert_eq!(left_short(at, env).await, Ok(None));
        repo.write(".gitattributes", "# *.x filter=lfs\n*.txt text -filter\n");
        repo.commit();
        assert_eq!(left_short(at, env).await, Ok(None), "none is set");
        repo.write("web/.gitattributes", "*.key filter=crypt\n");
        repo.commit();
        let filter = Some("it uses a filter of Git's");
        assert_eq!(left_short(at, env).await, Ok(filter));
        repo.write("img/.gitattributes", "*.png filter=lfs diff=lfs -text\n");
        repo.commit();
        assert_eq!(left_short(at, env).await, Ok(Some("it uses Git LFS")));

        let with = Repo::new().await;
        with.write(".gitmodules", "[submodule \"x\"]\n");
        with.commit();
        let uses = left_short(with.at(), &with.env).await;
        assert_eq!(uses, Ok(Some("it uses submodules")));

        // A repository committed inside another, which no `.gitmodules` names.
        let inner = Repo::new().await;
        let (at, env) = (inner.at(), &*inner.env);
        let tip = branch(at, env, "main").await.unwrap().expect("there").tip;
        let entry = format!("160000,{tip},lib");
        sh(at, &["update-index", "--add", "--cacheinfo", &entry]);
        sh(at, &["commit", "-q", "-m", "lib"]);
        assert_eq!(left_short(at, env).await, Ok(Some("it uses submodules")));
    }

    #[tokio::test]
    async fn what_isnt_committed_and_what_a_branch_changed_are_counted() {
        let repo = Repo::new().await;
        let (at, env) = (repo.at(), &*repo.env);
        assert_eq!(uncommitted(at, env).await, Ok(vec![]));
        let base = branch(at, env, "main").await.unwrap().expect("there").tip;
        sh(at, &["checkout", "-q", "-b", "card"]);
        repo.write("a.txt", "one\ntwo\n");
        repo.write("new/b c.txt", "1\n2\n");
        repo.write("x.log", "x");
        repo.write(".git/info/exclude", "*.log\n");
        let left = uncommitted(at, env).await.expect("listed");
        assert_eq!(left, ["a.txt", "new/b c.txt"]);
        repo.commit();
        let tip = branch(at, env, "card").await.unwrap().expect("there").tip;
        let counted = changed(at, env, ("main", &base), &tip).await;
        assert_eq!(counted, Ok((2, 3, 0)));
        // What main got since isn't the card's, merged into it or not.
        sh(at, &["checkout", "-q", "main"]);
        repo.write("c.txt", "main's\n");
        repo.commit();
        sh(at, &["checkout", "-q", "card"]);
        sh(at, &["merge", "-q", "-m", "main", "main"]);
        let tip = branch(at, env, "card").await.unwrap().expect("there").tip;
        let counted = changed(at, env, ("main", &base), &tip).await;
        assert_eq!(counted, Ok((2, 3, 0)));
        let since_base = changed(at, env, ("gone", &base), &tip).await;
        assert_eq!(since_base, Ok((3, 4, 0)));
    }

    #[tokio::test]
    async fn only_what_git_ignores_and_tracks_nothing_of_is_ignored() {
        let repo = Repo::new().await;
        let (at, env) = (repo.at(), &*repo.env);
        repo.write(".gitignore", "node_modules/\n.env\n");
        repo.write("kept/.env", "x");
        sh(at, &["add", "-f", "kept/.env"]);
        repo.commit();
        for (path, ignored, tracked) in [
            ("node_modules/", true, false),
            // As a file: only a folder is ignored.
            ("node_modules", false, false),
            (".env", true, false),
            ("kept/.env", false, true),
            ("kept", false, true),
            ("a.txt", false, true),
            ("*.txt", false, false),
        ] {
            assert_eq!(ignores(at, env, path).await, ignored, "{path}");
            assert_eq!(tracks(at, env, path).await, Ok(tracked), "{path}");
        }
    }

    #[tokio::test]
    async fn a_merge_with_both_sides_left_marked_isnt_finished() {
        let repo = Repo::new().await;
        let (at, env) = (repo.at(), &*repo.env);
        sh(at, &["checkout", "-q", "-b", "card"]);
        repo.write("a.txt", "card\n");
        repo.commit();
        sh(at, &["checkout", "-q", "main"]);
        repo.write("a.txt", "main\n");
        repo.commit();
        assert_eq!(is_merging(at, env).await, Ok(false));
        let conflicts = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t", "merge", "card"])
            .current_dir(at)
            .output();
        assert!(!conflicts.expect("git").status.success());
        assert_eq!(is_merging(at, env).await, Ok(true));
        sh(at, &["add", "-A"]);
        assert_eq!(is_merging(at, env).await, Ok(true), "not committed yet");
    }
}
