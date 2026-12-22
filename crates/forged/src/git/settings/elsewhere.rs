//! The configs git may read for a bot's command besides the one of the
//! folder it runs in: a submodule's, which `git status` and `git diff` go
//! into too, another worktree's, and a file an `includeIf` names, which the
//! command may meet the condition of (`git worktree add` for `onbranch:`).
//!
//! The settings Forge forces reach git there, but which keys to make
//! harmless is read from the config, so these are read as well. All of them
//! go through one git, as files it includes, and where there are none, no
//! other git is started.

use super::{Config, in_config, with_settings};
use crate::git::git_raw;
use crate::platform::sandbox::walled;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// The most files one git is given: a process's environment has a limit.
const MOST: usize = 500;

/// What git's configs elsewhere set, of the keys [`in_config`] reads. `own`
/// is what the config in `cwd` says, and `env` how that was read.
pub(super) async fn configs(
    cwd: &Path,
    env: &[(String, String)],
    own: &Config,
) -> Vec<(String, String)> {
    let mut next = own.included.clone();
    if let Some(top) = top(cwd) {
        let named = own.git_dirs.iter().map(|dir| top.join(dir));
        next.extend(files(top, env, named.collect()).await);
    }
    // Only the files named: yours and the Mac's were read with `own`.
    let mut reading = env.to_vec();
    reading.push(("GIT_CONFIG_NOSYSTEM".into(), "1".into()));
    reading.push(("GIT_CONFIG_GLOBAL".into(), "/dev/null".into()));
    let mut set = Vec::new();
    let mut seen = HashSet::new();
    while !next.is_empty() {
        next.retain(|file| seen.insert(place(file)));
        let mut found = Vec::new();
        let mut unread: Vec<&[String]> = next.chunks(MOST).collect();
        while let Some(files) = unread.pop() {
            let include = |file: &String| ("include.path".to_string(), file.clone());
            let included: Vec<_> = files.iter().map(include).collect();
            match in_config(Path::new("/"), &with_settings(&reading, &included)).await {
                Ok(config) => {
                    set.extend(config.set);
                    found.extend(config.included);
                }
                // One git can't read keeps none of the others unread.
                Err(_) if files.len() > 1 => {
                    let (some, rest) = files.split_at(files.len() / 2);
                    unread.extend([some, rest]);
                }
                Err(why) => {
                    tracing::warn!(file = %files.concat(), error = %why, "a config git may read can't be read");
                }
            }
        }
        next = found;
    }
    set
}

/// The folder of the repository git finds from `cwd`: the nearest that has one.
pub(super) fn top(cwd: &Path) -> Option<&Path> {
    cwd.ancestors()
        .find(|at| !walled::repository(at).is_empty())
}

/// What tells one file named to git from another: a relative path in it
/// starts from the folder it's named in, so a link isn't what it leads to.
fn place(file: &str) -> PathBuf {
    let file = Path::new(file);
    let folder = file.parent().and_then(|at| at.canonicalize().ok());
    match (folder, file.file_name()) {
        (Some(folder), Some(name)) => folder.join(name),
        _ => file.to_path_buf(),
    }
}

/// The config files of the repositories git may go into from the one in
/// `top`, and of those in `named`, but not that one's own `config`.
async fn files(top: &Path, env: &[(String, String)], named: Vec<PathBuf>) -> Vec<String> {
    let own: Vec<PathBuf> = walled::repository(top)
        .iter()
        .map(|dir| dir.join("config"))
        .collect();
    let mut dirs = named;
    let mut seen = HashSet::new();
    let mut tops = vec![top.to_path_buf()];
    while let Some(top) = tops.pop() {
        let repository = walled::repository(&top);
        let Some(git_dir) = repository.first() else {
            continue;
        };
        if seen.insert(git_dir.clone()) {
            tops.extend(links(&top, git_dir, env).await);
            dirs.extend(repository);
        }
    }
    let found = tokio::task::spawn_blocking(move || {
        let mut found = Found::default();
        for dir in &dirs {
            found.git_dir(dir);
        }
        found.configs
    });
    let found = found.await.unwrap_or_default();
    found
        .into_iter()
        .filter(|config| !own.contains(config))
        .filter_map(|config| config.into_os_string().into_string().ok())
        .collect()
}

/// The folders of `top` its index has as repositories of their own, a
/// submodule's or one that was only added.
async fn links(top: &Path, git_dir: &Path, env: &[(String, String)]) -> Vec<PathBuf> {
    // An index has a file's mode as it is, a repository's as these bytes.
    // One without them, and without the `link` to a shared index, which may
    // have them, needs no git to list it.
    let index = tokio::fs::read(git_dir.join("index")).await;
    let index = index.unwrap_or_default();
    if !index
        .windows(4)
        .any(|w| w == [0, 0, 0xE0, 0] || w == b"link")
    {
        return Vec::new();
    }
    let args = ["ls-files", "--stage", "-z", "--full-name", "--", ":/"];
    let listed = git_raw(top, env, &args).await.unwrap_or_else(|why| {
        tracing::warn!(at = %top.display(), error = %why, "the repositories in a folder can't be listed");
        Vec::new()
    });
    listed
        .split(|b| *b == 0)
        .filter_map(|entry| std::str::from_utf8(entry).ok()?.strip_prefix("160000 "))
        .filter_map(|entry| Some(top.join(entry.split_once('\t')?.1)))
        .collect()
}

/// The configs found in repositories' own folders.
#[derive(Default)]
struct Found {
    configs: Vec<PathBuf>,
    seen: HashSet<PathBuf>,
}

impl Found {
    /// Those of the repository `dir`, of its submodules' and of its
    /// worktrees and theirs.
    fn git_dir(&mut self, dir: &Path) {
        if !self.enter(dir) {
            return;
        }
        for name in ["config", "config.worktree"] {
            let config = dir.join(name);
            if config.is_file() {
                self.configs.push(config);
            }
        }
        self.under(&dir.join("modules"));
        for worktree in folders(&dir.join("worktrees")) {
            self.git_dir(&worktree);
        }
    }

    /// Those of the repositories under `dir`: a submodule's name, and so its
    /// folder, may have more than one part. None is inside another's, which
    /// git refuses.
    fn under(&mut self, dir: &Path) {
        for inner in folders(dir) {
            if is_git_dir(&inner) {
                self.git_dir(&inner);
            } else if self.enter(&inner) {
                self.under(&inner);
            }
        }
    }

    /// Whether `dir` is one not looked in yet: a link may lead back.
    fn enter(&mut self, dir: &Path) -> bool {
        dir.canonicalize().is_ok_and(|dir| self.seen.insert(dir))
    }
}

/// The folders in `dir`, and links to one.
fn folders(dir: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    entries
        .map(|entry| entry.path())
        .filter(|at| at.is_dir())
        .collect()
}

/// Whether git takes `dir` for a repository.
fn is_git_dir(dir: &Path) -> bool {
    let head = dir.join("HEAD");
    let refs = |to: &str| to.trim_start().starts_with("refs/");
    let named = match std::fs::read_link(&head) {
        Ok(to) => to.to_str().is_some_and(refs),
        Err(_) => std::fs::read_to_string(&head).is_ok_and(|head| {
            head.strip_prefix("ref:").is_some_and(refs)
                || head.trim_end().len() >= 40
                    && head.trim_end().bytes().all(|b| b.is_ascii_hexdigit())
        }),
    };
    named && dir.join("objects").is_dir() && dir.join("refs").is_dir()
}
