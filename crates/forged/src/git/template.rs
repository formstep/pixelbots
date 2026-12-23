//! Reading a template (ADR 21): one commit of a repository you name, read
//! without a checkout.
//!
//! git is given nothing of yours: no `HOME`, no global or system config
//! (so no credential helper, no `url.*.insteadOf`, no extra header or
//! cookie file), no prompt, the `https` protocol alone, no fetch of an
//! object it lacks (a promisor's, which a repository's own config names)
//! and no replacement of one object by another (`refs/replace`).
//! A repository on `https://` is fetched into a new bare repository of
//! Forge's own under its data, one commit deep, dropped once read; a fetch
//! that grows it past its limit, or takes too long, is stopped. A
//! repository on this Mac isn't fetched (git would start the other end
//! through a shell, under that repository's own config): it's read where
//! it is, walled ([`walled::reading`]), by a git that writes nothing,
//! starts only git, reaches no network and reads nothing of Forge's data. What's read is listed first, its
//! sizes checked before any file is ([`check_listing`]), then each file
//! read whole.

use super::settings::FORCED;
use super::{Fed, GIT_TIMEOUT, MOST_SAID, command, git, git_most};
use crate::platform::process;
use crate::platform::sandbox::walled;
use forge_core::template::{Listed, MAX_FILE, Source, check_listing, check_text, check_toml};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

/// The ref a fetch writes the commit to, in Forge's bare repository.
const FETCHED: &str = "refs/forge/fetched";
/// How often a fetch's growth is looked at.
const LOOK_EVERY: Duration = Duration::from_millis(100);
/// The most a template's tree listing may hold.
const MOST_LISTED: usize = 4 << 20;

/// Where a template's commit is read from, and how git is started there.
#[derive(Debug)]
pub struct Reading {
    /// The repository: its git folder.
    git_dir: PathBuf,
    /// Where git runs.
    cwd: PathBuf,
    env: Vec<(String, String)>,
    /// Forge's copy of a repository fetched, dropped with the reading.
    _fetched: Option<tempfile::TempDir>,
}

/// The commit `at` names (a branch, tag or commit; the default branch if
/// `None`) of `source`, and where it's read from: fetched from `https://`
/// into a new bare repository in `fetched`, no more than `most` bytes, or
/// the repository on this Mac, walled away from `forge`, Forge's data.
/// git is found on `path`. `at` must have passed
/// `forge_core::template::check_at`.
pub async fn open(
    source: &Source,
    at: Option<&str>,
    fetched: &Path,
    forge: &Path,
    path: &str,
    most: u64,
) -> Result<(Reading, String), String> {
    match source {
        Source::Https(_) => fetch(fetched, env(path, None), source, at, most).await,
        Source::Local(dir) => {
            let wall = walled::reading(forge).ok_or("Forge's data can't be walled off")?;
            let reading = local(dir, env(path, Some(wall))).await?;
            let commit = resolve(&reading, at.unwrap_or("HEAD")).await?;
            Ok((reading, commit))
        }
    }
}

/// The repository whose top is `dir`, a worktree's or a bare one.
async fn local(dir: &Path, env: Vec<(String, String)>) -> Result<Reading, String> {
    let not = || format!("`{}` isn't a Git repository's top folder", dir.display());
    if !dir.is_dir() {
        return Err(not());
    }
    let found = git(
        dir,
        &env,
        &["rev-parse", "--absolute-git-dir", "--show-prefix"],
    )
    .await;
    let git_dir = match found {
        // A worktree's top has no prefix: git prints an empty line.
        Ok(said) if said.lines().count() == 1 => PathBuf::from(said),
        Ok(_) => return Err(not()),
        // A bare repository is used only when named.
        Err(_) => {
            let named = format!("--git-dir={}", dir.display());
            let found = git(dir, &env, &[&named, "rev-parse", "--absolute-git-dir"]).await;
            PathBuf::from(found.map_err(|_not_one| not())?)
        }
    };
    Ok(Reading {
        git_dir,
        cwd: dir.to_path_buf(),
        env,
        _fetched: None,
    })
}

/// The commit `at` names in the repository `reading` reads.
async fn resolve(reading: &Reading, at: &str) -> Result<String, String> {
    let commit = format!("{at}^{{commit}}");
    let git_dir = git_dir(&reading.git_dir);
    let args = [
        git_dir.as_str(),
        "rev-parse",
        "--verify",
        "--quiet",
        "--end-of-options",
        &commit,
    ];
    git(&reading.cwd, &reading.env, &args)
        .await
        .map_err(|_none| format!("the repository has no branch, tag or commit `{at}`"))
}

/// The environment of a template's git: `PATH` from `path` and nothing
/// else of yours, Forge's settings, `https` alone, and the wall `wall` for
/// a repository on this Mac.
fn env(path: &str, wall: Option<(String, String)>) -> Vec<(String, String)> {
    let mut config: Vec<(&str, &str)> = FORCED.to_vec();
    config.extend([
        ("core.hooksPath", "/dev/null"),
        ("protocol.allow", "never"),
        ("protocol.https.allow", "always"),
        ("http.followRedirects", "initial"),
        // A fetch would start it after itself, on its own (in no group it's
        // stopped with), with a lock file in the copy that's to be removed.
        ("maintenance.auto", "false"),
        ("gc.auto", "0"),
    ]);
    let mut env: Vec<(String, String)> = [
        ("PATH", path),
        ("HOME", "/var/empty"),
        ("GIT_CONFIG_NOSYSTEM", "1"),
        ("GIT_CONFIG_GLOBAL", "/dev/null"),
        ("GIT_TERMINAL_PROMPT", "0"),
        ("GCM_INTERACTIVE", "never"),
        ("GIT_ALLOW_PROTOCOL", "https"),
        ("GIT_NO_LAZY_FETCH", "1"),
        // A repository's `refs/replace` would make a commit name other
        // files than the ones pinned.
        ("GIT_NO_REPLACE_OBJECTS", "1"),
    ]
    .iter()
    .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
    .collect();
    env.push(("GIT_CONFIG_COUNT".into(), config.len().to_string()));
    for (i, (key, value)) in config.into_iter().enumerate() {
        env.push((format!("GIT_CONFIG_KEY_{i}"), key.into()));
        env.push((format!("GIT_CONFIG_VALUE_{i}"), value.into()));
    }
    env.extend(wall);
    env
}

/// Fetch `at` (the default branch if `None`) of `source` as one commit,
/// no more than `most` bytes, into a new bare repository in `fetched`,
/// with git in `env`; that repository, and the commit's SHA.
async fn fetch(
    fetched: &Path,
    env: Vec<(String, String)>,
    source: &Source,
    at: Option<&str>,
    most: u64,
) -> Result<(Reading, String), String> {
    let copy = std::fs::create_dir_all(fetched).and_then(|()| tempfile::tempdir_in(fetched));
    let copy = copy.map_err(|e| format!("Forge's copy of it can't be made: {e}"))?;
    let repo = copy.path();
    git(repo, &env, &["init", "--bare", "--quiet", "--template="]).await?;
    let reading = Reading {
        git_dir: repo.to_path_buf(),
        cwd: repo.to_path_buf(),
        env,
        _fetched: None,
    };
    let git_dir = git_dir(repo);
    let refspec = format!("+{}:{FETCHED}", at.unwrap_or("HEAD"));
    let args = [
        git_dir.as_str(),
        "fetch",
        "--quiet",
        "--depth=1",
        "--no-tags",
        "--no-recurse-submodules",
        "--no-write-fetch-head",
        "--end-of-options",
        source.git_arg(),
        &refspec,
    ];
    let mut cmd = command(&reading.cwd, &reading.env, &args, Fed::Stdin);
    // Its own group, stopped as a whole: what it starts (the pack it
    // writes, the other end on this Mac) stops with it.
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .process_group(0);
    let mut child = process::spawn(&mut cmd).map_err(|e| format!("git can't be started: {e}"))?;
    let stderr = child.stderr.take();
    let said = tokio::spawn(async move {
        use tokio::io::AsyncReadExt;
        let mut said = Vec::new();
        if let Some(mut stderr) = stderr {
            let _ = (&mut stderr).take(MOST_SAID).read_to_end(&mut said).await;
            let _ = tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await;
        }
        said
    });
    let started = Instant::now();
    let status = loop {
        tokio::select! {
            status = child.wait() => break status.map_err(|e| format!("git failed: {e}"))?,
            () = tokio::time::sleep(LOOK_EVERY) => {
                let stop = if size(repo.to_path_buf()).await > most {
                    Some(format!("it's over {} MB", most >> 20))
                } else if started.elapsed() > GIT_TIMEOUT {
                    Some(format!("it took over {} s", GIT_TIMEOUT.as_secs()))
                } else {
                    None
                };
                if let Some(why) = stop {
                    // Its folder goes next: nothing may write there then.
                    if let Some(group) = child.id() {
                        process::kill_groups(&[group]).await;
                    }
                    let _ = child.start_kill();
                    let _ = child.wait().await;
                    return Err(format!("the fetch was stopped: {why}"));
                }
            }
        }
    };
    let said = said.await.unwrap_or_default();
    // Fetched between two looks.
    if size(repo.to_path_buf()).await > most {
        return Err(format!(
            "the fetch was stopped: it's over {} MB",
            most >> 20
        ));
    }
    if !status.success() {
        let said = String::from_utf8_lossy(&said);
        let first = said.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
        return Err(format!("the fetch failed: {}", super::said(first)));
    }
    let commit = resolve(&reading, FETCHED).await?;
    let reading = Reading {
        _fetched: Some(copy),
        ..reading
    };
    Ok((reading, commit))
}

/// The files of `commit`'s folder `folder` (its top if empty) in the
/// repository `reading` reads, by their paths in the folder, each text;
/// or every reason it isn't a template that fits. `folder` must have
/// passed `forge_core::template::check_folder`.
pub async fn read(
    reading: &Reading,
    commit: &str,
    folder: &str,
) -> Result<BTreeMap<String, String>, Vec<String>> {
    let (cwd, env) = (reading.cwd.as_path(), reading.env.as_slice());
    let git_dir = git_dir(&reading.git_dir);
    let tree = if folder.is_empty() {
        format!("{commit}^{{tree}}")
    } else {
        format!("{commit}:{folder}")
    };
    let args = [
        git_dir.as_str(),
        "ls-tree",
        "-r",
        "-z",
        "--long",
        "--end-of-options",
        &tree,
    ];
    let listing = match git_most(cwd, env, &args, MOST_LISTED).await {
        Ok(Some(listing)) => listing,
        Ok(None) => return Err(vec!["it lists too many files".into()]),
        Err(_) if !folder.is_empty() => {
            return Err(vec![format!("commit {commit} has no folder `{folder}`")]);
        }
        Err(e) => return Err(vec![e]),
    };
    let (blobs, mut problems) = entries(&listing);
    let listed: Vec<Listed> = blobs
        .iter()
        .map(|(path, (_, size))| Listed {
            path: path.clone(),
            size: *size,
        })
        .collect();
    problems.extend(check_listing(&listed));
    if !problems.is_empty() {
        return Err(problems);
    }
    let most = usize::try_from(MAX_FILE).unwrap_or(usize::MAX);
    let mut files = BTreeMap::new();
    for (path, (object, _)) in blobs {
        let args = [git_dir.as_str(), "cat-file", "blob", object.as_str()];
        match git_most(cwd, env, &args, most).await {
            Ok(Some(bytes)) => match String::from_utf8(bytes) {
                Ok(text) => match check_text(&path, &text).or_else(|| {
                    // What a TOML file says once read is checked too.
                    let ext = std::path::Path::new(&path).extension();
                    let toml = ext.is_some_and(|e| e.eq_ignore_ascii_case("toml"));
                    toml.then(|| check_toml(&path, &text)).flatten()
                }) {
                    Some(why) => problems.push(why),
                    None => {
                        files.insert(path, text);
                    }
                },
                Err(_binary) => problems.push(format!("`{path}` isn't text")),
            },
            Ok(None) => problems.push(format!("`{path}` is over {} MB", MAX_FILE >> 20)),
            Err(e) => problems.push(format!("`{path}` can't be read: {e}")),
        }
    }
    if problems.is_empty() {
        Ok(files)
    } else {
        Err(problems)
    }
}

/// A tree's listing (`ls-tree -r -z --long`) as its files, by path, each
/// its object and size; and why any other entry can't be in a template.
fn entries(listing: &[u8]) -> (BTreeMap<String, (String, u64)>, Vec<String>) {
    let mut blobs = BTreeMap::new();
    let mut problems = Vec::new();
    for entry in listing.split(|b| *b == 0).filter(|e| !e.is_empty()) {
        let Some(tab) = entry.iter().position(|b| *b == b'\t') else {
            problems.push("git listed an entry it didn't name".into());
            continue;
        };
        let Ok(path) = std::str::from_utf8(&entry[tab + 1..]) else {
            problems.push("a path in it isn't UTF-8".into());
            continue;
        };
        // A template's names are ASCII (`template::Part`): one that isn't
        // is said with what isn't escaped, so nothing in it reaches a
        // screen as it is.
        if !path.chars().all(|c| c == ' ' || c.is_ascii_graphic()) {
            problems.push(format!(
                "`{}` can't be a name in a template: only ASCII letters, digits, spaces and \
                 punctuation are",
                path.escape_default()
            ));
            continue;
        }
        let meta = String::from_utf8_lossy(&entry[..tab]);
        let mut meta = meta.split_whitespace();
        let (mode, object, size) = (meta.next(), meta.nth(1), meta.next());
        match (mode, object, size.and_then(|s| s.parse::<u64>().ok())) {
            (Some("120000"), ..) => problems.push(format!("`{path}` is a link")),
            (Some("160000"), ..) => problems.push(format!("`{path}` is a submodule")),
            (Some("100644" | "100755"), Some(object), Some(size)) => {
                blobs.insert(path.to_string(), (object.to_string(), size));
            }
            _ => problems.push(format!("`{path}` isn't a file")),
        }
    }
    (blobs, problems)
}

/// `--git-dir=<repo>`: a bare repository is used only when named
/// (`safe.bareRepository`), and one named is the one used.
fn git_dir(repo: &Path) -> String {
    format!("--git-dir={}", repo.display())
}

/// The bytes the files under `dir` hold.
async fn size(dir: PathBuf) -> u64 {
    tokio::task::spawn_blocking(move || {
        let mut total = 0;
        let mut next = vec![dir];
        while let Some(dir) = next.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                match entry.file_type() {
                    Ok(t) if t.is_dir() => next.push(entry.path()),
                    Ok(t) if t.is_file() => {
                        total += entry.metadata().map_or(0, |m| m.len());
                    }
                    _ => {}
                }
            }
        }
        total
    })
    .await
    .unwrap_or(0)
}

#[cfg(test)]
mod tests;
