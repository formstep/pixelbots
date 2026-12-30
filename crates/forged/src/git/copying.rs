//! What Forge asks a repository to make a card's copy of it (spec §7.1):
//! which branch your checkout is on and what in it isn't committed, whether
//! a copy would have every file, and what may be brought along. `env` must
//! come from [`super::safe_env`], as for all of Forge's git.

use super::{git, git_most, git_raw};
use forge_core::approval::EditedFile;
use forge_core::diff::{FilesChanged, LineCount};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// The most bytes of names, or of counts of lines, that are read.
const MOST: usize = 16 << 20;

/// The branch `dir` is on, by its short name; `None` if it's on none.
pub async fn on_branch(dir: &Path, env: &[(String, String)]) -> Option<String> {
    let head = git(dir, env, &["symbolic-ref", "-q", "HEAD"]).await.ok()?;
    head.strip_prefix("refs/heads/").map(String::from)
}

/// Whether the checkout `top` is on no branch, read without git from the
/// file it keeps that in; false wherever that doesn't say so, and then
/// [`on_branch`] has the word.
pub fn is_on_none(top: &Path) -> bool {
    let dot_git = top.join(".git");
    let folder = if dot_git.is_dir() {
        dot_git
    } else {
        // A worktree's says where its own is.
        let link = std::fs::read_to_string(&dot_git).unwrap_or_default();
        match link.trim_end().strip_prefix("gitdir: ") {
            Some(at) => top.join(at),
            None => return false,
        }
    };
    let head = std::fs::read_to_string(folder.join("HEAD")).unwrap_or_default();
    let head = head.trim_end();
    !head.is_empty() && head.bytes().all(|b| b.is_ascii_hexdigit())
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

/// Whether the branch `name` has the commit `sha`; not if either is gone, or
/// Git can't say.
pub async fn has(dir: &Path, env: &[(String, String)], name: &str, sha: &str) -> bool {
    contains(dir, env, name, sha).await.unwrap_or(false)
}

/// Whether the branch `name` has the commit `sha`, or why Git can't say. One
/// that's gone has none.
pub async fn contains(
    dir: &Path,
    env: &[(String, String)],
    name: &str,
    sha: &str,
) -> Result<bool, String> {
    let full = format!("refs/heads/{name}");
    let args = [
        "for-each-ref",
        "--format=%(refname)",
        "--contains",
        sha,
        &full,
    ];
    let listed = git(dir, env, &args).await?;
    Ok(listed.lines().any(|line| line == full))
}

/// Delete the branch `name` if `onto` has all of it and it's checked out
/// nowhere; nothing else happens to it then.
pub async fn drop_merged(
    dir: &Path,
    env: &[(String, String)],
    name: &str,
    onto: &str,
) -> Result<(), String> {
    let Some(branch) = branch(dir, env, name).await? else {
        return Ok(());
    };
    if branch.checked_out.is_some() || !has(dir, env, onto, &branch.tip).await {
        return Ok(());
    }
    let full = format!("refs/heads/{name}");
    // Only from the commit just looked at.
    let args = ["update-ref", "-d", &full, &branch.tip];
    git(dir, env, &args).await.map(drop)
}

/// Whether the commit `sha` is `tip` or one before it.
pub async fn is_in(dir: &Path, env: &[(String, String)], sha: &str, tip: &str) -> bool {
    let args = ["merge-base", "--is-ancestor", sha, tip];
    git(dir, env, &args).await.is_ok()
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

/// The commit where `tip` left the branch `onto`, or `base` if that's gone.
pub async fn left_at(
    dir: &Path,
    env: &[(String, String)],
    (onto, base): (&str, &str),
    tip: &str,
) -> String {
    let onto = format!("refs/heads/{onto}");
    let left = git(dir, env, &["merge-base", &onto, tip]).await;
    left.unwrap_or_else(|_gone| base.to_string())
}

/// How much the commit `tip` changed since it left the branch `onto`, or
/// since `base` if that's gone.
pub async fn changed(
    dir: &Path,
    env: &[(String, String)],
    onto: (&str, &str),
    tip: &str,
) -> Result<FilesChanged, String> {
    let from = left_at(dir, env, onto, tip).await;
    Ok(summed(&between(dir, env, &from, tip).await?))
}

/// How much the worktree `top` changed since its branch left `onto`, or
/// since `base` if that's gone, with what isn't committed. Something may
/// work in it meanwhile, so nothing is written there.
pub async fn so_far(
    top: &Path,
    env: &[(String, String)],
    onto: (&str, &str),
) -> Result<FilesChanged, String> {
    let from = left_at(top, env, onto, "HEAD").await;
    let mut total = summed(&differing(top, env, &[&from]).await?);
    let args = ["ls-files", "--others", "--exclude-standard", "-z"];
    let Some(new) = git_most(top, env, &args, MOST).await? else {
        return Err("too many files to count are new".into());
    };
    let top = top.to_path_buf();
    let counting = tokio::task::spawn_blocking(move || {
        for path in new.split(|b| *b == 0).filter(|path| !path.is_empty()) {
            total.files += 1;
            total.added += lines_of(&top.join(&*String::from_utf8_lossy(path)));
        }
        total
    });
    counting.await.map_err(|e| e.to_string())
}

/// The most of a new file that's counted.
const MOST_COUNTED: u64 = 1 << 20;

/// How many lines the text file at `path` has; none of any other, and of
/// what a link leads to.
fn lines_of(path: &Path) -> u64 {
    use std::io::Read;
    if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return 0;
    }
    let Ok(file) = std::fs::File::open(path) else {
        return 0;
    };
    let mut text = Vec::new();
    if file.take(MOST_COUNTED).read_to_end(&mut text).is_err() || text.contains(&0) {
        return 0;
    }
    let lines = text.split(|b| *b == b'\n').count();
    // What's after the last line's end is no line if there's nothing.
    let ended = usize::from(text.last().is_none_or(|b| *b == b'\n'));
    u64::try_from(lines - ended).unwrap_or(u64::MAX)
}

fn summed(files: &[EditedFile]) -> FilesChanged {
    let mut total = FilesChanged::default();
    for file in files {
        let lines = file.lines.unwrap_or_default();
        total.files += 1;
        total.added += u64::from(lines.added);
        total.removed += u64::from(lines.removed);
    }
    total
}

/// The files that differ between the commits `from` and `to`, with the
/// lines put in and taken out of each that's text.
pub async fn between(
    dir: &Path,
    env: &[(String, String)],
    from: &str,
    to: &str,
) -> Result<Vec<EditedFile>, String> {
    differing(dir, env, &[from, to]).await
}

/// The files that differ between two commits, or between one and the files
/// of the worktree `dir`.
async fn differing(
    dir: &Path,
    env: &[(String, String)],
    commits: &[&str],
) -> Result<Vec<EditedFile>, String> {
    let mut args = vec![
        "--no-optional-locks",
        "diff",
        "--raw",
        "--numstat",
        "-z",
        "--no-renames",
        "--no-ext-diff",
        "--no-textconv",
        "--end-of-options",
    ];
    args.extend(commits);
    args.push("--");
    let Some(listed) = git_most(dir, env, &args, MOST).await? else {
        return Err("too many files to count have changed".into());
    };
    let mut entries = listed.split(|b| *b == 0).map(String::from_utf8_lossy);
    let (mut deleted, mut files) = (HashSet::new(), Vec::new());
    while let Some(entry) = entries.next() {
        // First `:<modes> <ids> <status>` and the path of each, then
        // `<added>\t<removed>\t<path>`, with `-` for both of one that's no
        // text.
        if let Some(raw) = entry.strip_prefix(':') {
            let path = entries.next().unwrap_or_default();
            if raw.ends_with('D') {
                deleted.insert(path);
            }
            continue;
        }
        let mut fields = entry.splitn(3, '\t');
        let (Some(added), Some(removed), Some(path)) =
            (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let lines = added.parse().ok().zip(removed.parse().ok());
        files.push(EditedFile {
            path: path.to_string(),
            lines: lines.map(|(added, removed)| LineCount { added, removed }),
            deleted: deleted.contains(path),
        });
    }
    Ok(files)
}

/// How many commits `tip` has that `than` hasn't.
pub async fn ahead(
    dir: &Path,
    env: &[(String, String)],
    tip: &str,
    than: &str,
) -> Result<u32, String> {
    let range = format!("{than}..{tip}");
    let args = ["rev-list", "--count", "--end-of-options", &range];
    let counted = git(dir, env, &args).await?;
    counted
        .parse()
        .map_err(|_none| "git counted nothing".into())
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

    async fn tip_of(repo: &Repo, name: &str) -> Option<String> {
        let found = branch(repo.at(), &repo.env, name).await.expect("read");
        found.map(|branch| branch.tip)
    }

    #[tokio::test]
    async fn a_branch_goes_once_the_one_it_goes_back_to_has_all_of_it() {
        let repo = Repo::new().await;
        let (at, env) = (repo.at(), &*repo.env);
        sh(at, &["checkout", "-q", "-b", "forge/card-80"]);
        repo.write("a.txt", "the card's\n");
        repo.commit();
        sh(at, &["checkout", "-q", "main"]);
        let tip = tip_of(&repo, "forge/card-80").await;
        // `main` hasn't its commit, `gone` isn't there, and `forge` is only
        // where the card's own branch is, which has all of itself.
        for onto in ["main", "gone", "forge"] {
            let kept = drop_merged(at, env, "forge/card-80", onto).await;
            assert_eq!(kept, Ok(()), "{onto}");
            assert_eq!(tip_of(&repo, "forge/card-80").await, tip, "{onto}");
        }
        sh(at, &["merge", "-q", "--no-ff", "-m", "in", "forge/card-80"]);
        // The second time there's none.
        for _ in 0..2 {
            let gone = drop_merged(at, env, "forge/card-80", "main").await;
            assert_eq!(gone, Ok(()));
            assert_eq!(tip_of(&repo, "forge/card-80").await, None);
        }
    }

    /// In your checkout, or in another worktree.
    #[tokio::test]
    async fn a_branch_thats_checked_out_stays() {
        let repo = Repo::new().await;
        let (at, env) = (repo.at(), &*repo.env);
        let other = tempfile::tempdir().expect("a folder");
        let path = other.path().join("copy");
        let path = path.to_str().expect("a path");
        sh(at, &["worktree", "add", "-q", "-b", "there", path]);
        sh(at, &["checkout", "-q", "-b", "here"]);
        for name in ["here", "there"] {
            assert_eq!(drop_merged(at, env, name, "main").await, Ok(()));
            assert!(tip_of(&repo, name).await.is_some(), "{name}");
        }
        sh(at, &["checkout", "-q", "main"]);
        sh(at, &["worktree", "remove", path]);
        for name in ["here", "there"] {
            assert_eq!(drop_merged(at, env, name, "main").await, Ok(()));
            assert_eq!(tip_of(&repo, name).await, None, "{name}");
        }
    }

    /// Somebody commits on it between the look and the end of it.
    #[tokio::test]
    async fn a_branch_that_moved_since_it_was_looked_at_stays() {
        let repo = Repo::new().await;
        let at = repo.at();
        sh(at, &["branch", "card"]);
        sh(at, &["checkout", "-q", "-b", "newer"]);
        repo.write("a.txt", "newer\n");
        repo.commit();
        sh(at, &["checkout", "-q", "main"]);
        let newer = tip_of(&repo, "newer").await.expect("there");
        let moves = format!("/usr/bin/git update-ref refs/heads/card {newer}");
        let git = forge_testkit::git::Racing::new(" update-ref ", &moves);
        let env = git.env(repo.env.clone());
        let kept = drop_merged(at, &env, "card", "main").await;
        assert!(git.happened(), "nothing changed in between");
        assert!(kept.is_err(), "it's said: {kept:?}");
        assert_eq!(tip_of(&repo, "card").await, Some(newer));
    }

    /// Read from the file, it says what git says, in a worktree too.
    #[tokio::test]
    async fn a_checkout_on_no_branch_is_told_without_git() {
        let repo = Repo::new().await;
        assert!(!is_on_none(repo.at()));
        assert!(!is_on_none(&repo.at().join("nowhere")));
        let other = repo.at().join("other");
        let path = other.to_str().expect("a path");
        sh(repo.at(), &["worktree", "add", "-q", "--detach", path]);
        assert!(is_on_none(&other));
        sh(&other, &["checkout", "-q", "-b", "fix"]);
        assert!(!is_on_none(&other));
        sh(repo.at(), &["checkout", "-q", "--detach"]);
        assert!(is_on_none(repo.at()));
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
        let count = |files, added| {
            let removed = 0;
            Ok(FilesChanged {
                files,
                added,
                removed,
            })
        };
        // Not committed, and new to Git, they count as well.
        assert_eq!(so_far(at, env, ("main", &base)).await, count(2, 3));
        repo.commit();
        let tip = branch(at, env, "card").await.unwrap().expect("there").tip;
        let counted = changed(at, env, ("main", &base), &tip).await;
        assert_eq!(counted, count(2, 3));
        // What main got since isn't the card's, merged into it or not.
        sh(at, &["checkout", "-q", "main"]);
        repo.write("c.txt", "main's\n");
        repo.commit();
        sh(at, &["checkout", "-q", "card"]);
        sh(at, &["merge", "-q", "-m", "main", "main"]);
        let tip = branch(at, env, "card").await.unwrap().expect("there").tip;
        let counted = changed(at, env, ("main", &base), &tip).await;
        assert_eq!(counted, count(2, 3));
        let main = branch(at, env, "main").await.unwrap().expect("there").tip;
        assert_eq!(ahead(at, env, &main, &base).await, Ok(1));
        assert_eq!(ahead(at, env, &main, &tip).await, Ok(0));
        let since_base = changed(at, env, ("gone", &base), &tip).await;
        assert_eq!(since_base, count(3, 4));
    }

    /// Each file with its lines; none for one that isn't text, and one
    /// that's gone is said to be.
    #[tokio::test]
    async fn each_file_between_two_commits_is_told() {
        let repo = Repo::new().await;
        let (at, env) = (repo.at(), &*repo.env);
        repo.write("b.bin", "\0\0");
        repo.write("tab\there", "1\n");
        std::fs::remove_file(at.join("a.txt")).unwrap();
        repo.commit();
        let files = between(at, env, "HEAD~1", "HEAD").await.expect("read");
        let lines = |added, removed| Some(LineCount { added, removed });
        let told = files.iter().map(|f| (f.path.as_str(), f.lines, f.deleted));
        assert_eq!(
            told.collect::<Vec<_>>(),
            [
                ("a.txt", lines(0, 1), true),
                ("b.bin", None, false),
                ("tab\there", lines(1, 0), false),
            ]
        );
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
