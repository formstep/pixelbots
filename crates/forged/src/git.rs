//! Forge's own use of git (spec §8.6): the settings forced on every command
//! a bot runs, and the snapshot refs that keep what its git commands lose,
//! so you can restore them.
//!
//! The settings go through git's environment (`GIT_CONFIG_COUNT`), which
//! beats every config file: no fsmonitor, no hooks unless the bot has
//! `hooks = "always"`, no credential helpers, no external diff, no pruning
//! a fetch isn't asked for, reflogs kept, and the diff, filter and merge
//! drivers the repo's config names made harmless.
//! A snapshot is a commit whose parents are `HEAD` and the commits of the
//! refs and stash entries a command lost, and whose tree is the whole
//! worktree when the command could discard files; it lives under
//! `refs/forge/snapshots/`, which bots can't change ([`snapshot`]). Which
//! refs were lost is read from the repository around each git command that
//! may change it ([`state`]), not from the command's words.

use crate::platform::sandbox::{SANDBOX_EXEC, walled};
use forge_core::permissions::Hooks;
use forge_core::trust::Committed;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;
use tokio::time::timeout;

pub mod branches;
mod refs;
mod restore;
mod snapshot;
mod state;
pub mod worktree;
pub use restore::check_restore;
pub use snapshot::Snapshot;
pub use state::{Pending, Plan};

/// Where snapshots live in a repo.
pub const SNAPSHOT_REFS: &str = "refs/forge/snapshots/";
/// The longest one of Forge's own git commands may take.
const GIT_TIMEOUT: Duration = Duration::from_secs(120);

/// Settings forced on every command a bot runs. A bare repo is used only
/// when named: files a bot writes can look like one (`HEAD`, `objects/`,
/// `config`) without any `.git` in their paths, and its config would be
/// git's. The programs a config can name run as git's own, so they are
/// pinned to the usual ones, and nothing is signed. A repository named by
/// its path is refused: git starts the other end's git without these
/// settings, under that repository's own config and hooks. A fetch prunes
/// only when told to (`--prune`, checked by `forge_core::git`): pruning
/// turned on in a config can delete local branches and tags, which no
/// snapshot saves. Every branch keeps a reflog, as git's default is: a
/// branch moved by `branch -f`, a rebase or a fetch keeps its old commits
/// in it; and no reflog entry expires (git's own default is 90 days, 30
/// for a commit nothing else reaches), so `gc` never takes them. New
/// settings go last: a bot's tests may name one by its number.
const FORCED: &[(&str, &str)] = &[
    ("safe.bareRepository", "explicit"),
    ("core.fsmonitor", "false"),
    ("credential.helper", ""),
    ("core.askPass", ""),
    ("core.sshCommand", "ssh"),
    ("diff.external", ""),
    ("protocol.ext.allow", "never"),
    ("core.pager", "cat"),
    ("commit.gpgSign", "false"),
    ("tag.gpgSign", "false"),
    ("gpg.program", "gpg"),
    ("gpg.ssh.program", "ssh-keygen"),
    ("gpg.x509.program", "gpgsm"),
    ("protocol.file.allow", "never"),
    ("fetch.prune", "false"),
    ("fetch.pruneTags", "false"),
    ("core.logAllRefUpdates", "true"),
    ("gc.reflogExpire", "never"),
    ("gc.reflogExpireUnreachable", "never"),
    // A checkout or reset goes into no repository a bot may have planted.
    ("submodule.recurse", "false"),
];

/// The config keys, named for a driver, a remote or refs, that Forge
/// makes harmless when a config sets them: the programs of a diff, filter
/// or merge driver or of the other end of a fetch or push, a remote's
/// pruning, and how soon `gc` and `maintenance` expire reflog entries, for
/// all refs or those a pattern matches (`gc.<pattern>.reflogExpire`). git
/// lists a key with its last part in lowercase.
const DISARMED: &str = r"^((diff|filter|merge)\..+\.(command|textconv|clean|smudge|process|driver)|remote\..+\.(uploadpack|receivepack|prune|prunetags)|gc\.(.+\.)?(reflogexpire|reflogexpireunreachable)|hook\..+\.command)$";

/// The environment for a bot's command: `env` without any `GIT_` variable
/// it had, plus the forced settings (spec §8.6).
pub async fn safe_env(cwd: &Path, env: &[(String, String)], hooks: Hooks) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = env
        .iter()
        .filter(|(name, _)| !name.starts_with("GIT_"))
        .cloned()
        .collect();
    let mut config: Vec<(String, String)> = FORCED
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
    if hooks == Hooks::Off {
        config.push(("core.hooksPath".into(), "/dev/null".into()));
    }
    // Read with the settings forced, as every git of Forge's runs.
    let mut reading = out.clone();
    reading.push(("GIT_CONFIG_COUNT".into(), FORCED.len().to_string()));
    for (i, (key, value)) in FORCED.iter().enumerate() {
        reading.push((format!("GIT_CONFIG_KEY_{i}"), (*key).to_string()));
        reading.push((format!("GIT_CONFIG_VALUE_{i}"), (*value).to_string()));
    }
    for key in armed(cwd, &reading).await {
        // A hook a config names (`hook.<name>.command`) is a hook: it runs
        // only where hooks do.
        if key.starts_with("hook.") && hooks != Hooks::Off {
            continue;
        }
        config.extend(disarm(&key));
    }
    out.push(("GIT_CONFIG_COUNT".into(), config.len().to_string()));
    for (i, (key, value)) in config.into_iter().enumerate() {
        out.push((format!("GIT_CONFIG_KEY_{i}"), key));
        out.push((format!("GIT_CONFIG_VALUE_{i}"), value));
    }
    for (name, value) in [
        ("GIT_TERMINAL_PROMPT", "0"),
        ("GIT_PAGER", "cat"),
        ("GIT_EDITOR", ":"),
        ("GIT_SEQUENCE_EDITOR", ":"),
    ] {
        out.push((name.into(), value.into()));
    }
    out
}

/// The keys [`DISARMED`] covers that are set in the config git would read
/// in `cwd`.
async fn armed(cwd: &Path, env: &[(String, String)]) -> Vec<String> {
    let listed = git(
        cwd,
        env,
        &["config", "--null", "--name-only", "--get-regexp", DISARMED],
    )
    .await
    .unwrap_or_default();
    listed
        .split('\0')
        .filter(|k| !k.is_empty())
        .map(String::from)
        .collect()
}

/// What makes one key harmless: filters and external diffs do nothing, a
/// textconv shows the file as it is, a merge driver always conflicts, a
/// remote's other end is git's own, a remote prunes only when told to, and
/// reflog entries never expire. Not git's defaults (90 days, 30 for
/// commits the ref no longer reaches, never for `refs/stash`): a pattern
/// may match the stash, and a config may keep entries longer.
fn disarm(key: &str) -> Vec<(String, String)> {
    let Some((driver, setting)) = key.rsplit_once('.') else {
        return Vec::new();
    };
    if driver.starts_with("hook.") {
        return vec![(format!("{driver}.enabled"), "false".into())];
    }
    match setting {
        "clean" | "smudge" | "process" => vec![
            (key.to_string(), String::new()),
            (format!("{driver}.required"), "false".into()),
        ],
        "textconv" => vec![(key.to_string(), "cat".into())],
        // The program `false` for a merge driver; no for pruning.
        "driver" | "prune" | "prunetags" => vec![(key.to_string(), "false".into())],
        "reflogexpire" | "reflogexpireunreachable" => vec![(key.to_string(), "never".into())],
        "uploadpack" => vec![(key.to_string(), "git-upload-pack".into())],
        "receivepack" => vec![(key.to_string(), "git-receive-pack".into())],
        _ => vec![(key.to_string(), String::new())],
    }
}

/// Whether a repo has nothing uncommitted, untracked files included. A
/// folder that isn't a repo counts as not clean, so the snapshot is tried
/// and its failure said.
pub async fn is_clean(cwd: &Path, env: &[(String, String)]) -> bool {
    git(cwd, env, &["status", "--porcelain"])
        .await
        .is_ok_and(|out| out.is_empty())
}

/// The remotes' refspecs and tag options in the config git reads in `cwd`
/// (`remote.<name>.fetch`, `remote.<name>.tagopt`), for
/// [`forge_core::git::Fetch::configured`]. `env` must come from
/// [`safe_env`].
pub async fn fetch_config(
    cwd: &Path,
    env: &[(String, String)],
) -> Result<Vec<(String, String)>, String> {
    let listed = git_raw(cwd, env, &["config", "--list", "--null"]).await?;
    Ok(listed
        .split(|b| *b == 0)
        .map(String::from_utf8_lossy)
        .filter_map(|entry| {
            // `<key>\n<value>`, or the key alone for a bare `key`.
            let (key, value) = entry.split_once('\n').unwrap_or((&entry, ""));
            let wanted = key.starts_with("remote.")
                && matches!(key.rsplit_once('.'), Some((_, "fetch" | "tagopt")));
            wanted.then(|| (key.to_string(), value.to_string()))
        })
        .collect())
}

/// Where the `origin` remote of the repository `cwd` is in fetches from;
/// `None` if it has none. `env` must come from [`safe_env`].
pub async fn origin(cwd: &Path, env: &[(String, String)]) -> Option<String> {
    git(cwd, env, &["remote", "get-url", "origin"]).await.ok()
}

/// Whether the repository `cwd` is in has commit `sha`. `env` must come
/// from [`safe_env`].
pub async fn has_commit(cwd: &Path, env: &[(String, String)], sha: &str) -> bool {
    let object = format!("{sha}^{{commit}}");
    git(cwd, env, &["cat-file", "-e", &object]).await.is_ok()
}

/// The most pull requests one fetch asks `origin` for.
const PULLS_A_FETCH: usize = 50;

/// Fetch the commits of pull requests `numbers` from the repository at
/// `url`, where GitHub keeps them at `refs/pull/<number>/head`, writing no
/// ref: a few fetches for many. `credentials` are written to git on its
/// file 3 alone, for the credential helper `env` names to read (see
/// [`crate::github::fetch`]); no other program forged starts is given them,
/// and they're in no variable or argument a process list shows. `env` must
/// come from [`safe_env`].
pub async fn fetch_pulls(
    cwd: &Path,
    env: &[(String, String)],
    url: &str,
    numbers: &[u64],
    credentials: &str,
) -> Result<(), String> {
    for some in numbers.chunks(PULLS_A_FETCH) {
        let from: Vec<String> = some.iter().map(|n| format!("refs/pull/{n}/head")).collect();
        let mut args = vec![
            "fetch",
            "--quiet",
            "--no-tags",
            "--no-write-fetch-head",
            "--no-recurse-submodules",
            url,
        ];
        args.extend(from.iter().map(String::as_str));
        git_fed(cwd, env, &args, credentials, Fed::Fd3).await?;
    }
    Ok(())
}

/// The names of the settings that `pattern` matches and the repository
/// `cwd` is in sets itself: in `.git/config`, a worktree's
/// `config.worktree`, or a file either includes. Yours, global or the
/// system's, aren't. `env` must come from [`safe_env`].
pub async fn repo_settings(
    cwd: &Path,
    env: &[(String, String)],
    pattern: &str,
) -> Result<Vec<String>, String> {
    let args = [
        "config",
        "--show-scope",
        "--null",
        "--name-only",
        "--get-regexp",
        pattern,
    ];
    let mut cmd = command(cwd, env, &args, Fed::Stdin);
    cmd.stdin(Stdio::null());
    let out = timeout(GIT_TIMEOUT, cmd.output())
        .await
        .map_err(|_slow| format!("`git {}` took too long", args.join(" ")))?
        .map_err(|e| format!("git can't be started: {e}"))?;
    // Nothing matched: git says so by its status, 1, and writes nothing.
    if out.status.code() == Some(1) && out.stdout.is_empty() {
        return Ok(Vec::new());
    }
    let listed = finished(&args, out)?;
    let listed = String::from_utf8_lossy(&listed);
    // `<scope>\0<name>\0`, for each.
    let fields: Vec<&str> = listed.split('\0').collect();
    Ok(fields
        .chunks_exact(2)
        .filter(|pair| matches!(pair[0], "local" | "worktree"))
        .map(|pair| pair[1].to_string())
        .collect())
}

/// `env`, from [`safe_env`], with `settings` forced too, after its own.
pub fn with_settings(
    env: &[(String, String)],
    settings: &[(String, String)],
) -> Vec<(String, String)> {
    let count = |(name, value): &(String, String)| {
        (name == "GIT_CONFIG_COUNT")
            .then(|| value.parse::<usize>().ok())
            .flatten()
    };
    let had = env.iter().find_map(count).unwrap_or(0);
    let mut out: Vec<(String, String)> = env
        .iter()
        .filter(|(name, _)| name != "GIT_CONFIG_COUNT")
        .cloned()
        .collect();
    for (i, (key, value)) in settings.iter().enumerate() {
        out.push((format!("GIT_CONFIG_KEY_{}", had + i), key.clone()));
        out.push((format!("GIT_CONFIG_VALUE_{}", had + i), value.clone()));
    }
    out.push((
        "GIT_CONFIG_COUNT".into(),
        (had + settings.len()).to_string(),
    ));
    out
}

/// The top folder of the repository `cwd` is in, as git finds it; `None`
/// if it isn't in one. `env` must come from [`safe_env`].
pub async fn top(cwd: &Path, env: &[(String, String)]) -> Option<PathBuf> {
    git(cwd, env, &["rev-parse", "--show-toplevel"])
        .await
        .ok()
        .map(PathBuf::from)
}

/// The real path of the repository `dir` is in, shared by all its
/// worktrees; `None` if it isn't in one. `env` must come from [`safe_env`].
pub async fn common_dir(dir: &Path, env: &[(String, String)]) -> Option<PathBuf> {
    let found = git(
        dir,
        env,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
    .await
    .ok()?;
    PathBuf::from(found).canonicalize().ok()
}

/// What HEAD holds at `rel`, a path relative to `dir`, a folder anywhere
/// inside a repo (a factory can be a subfolder). `env` must come from
/// [`safe_env`].
pub async fn committed(dir: &Path, env: &[(String, String)], rel: &str) -> Committed {
    let listing = git_raw(
        dir,
        env,
        &["--literal-pathspecs", "ls-tree", "-z", "HEAD", "--", rel],
    )
    .await;
    let Ok(listing) = listing else {
        return Committed::Unknown;
    };
    let Some(entry) = listing.split(|b| *b == 0).find(|e| !e.is_empty()) else {
        return Committed::Absent;
    };
    // `<mode> <type> <id>\t<path>`
    let entry = String::from_utf8_lossy(entry);
    let Some((meta, path)) = entry.split_once('\t') else {
        return Committed::Unknown;
    };
    let fields: Vec<&str> = meta.split(' ').collect();
    match fields.as_slice() {
        ["100644" | "100755", "blob", id] if path == rel => {
            match git_raw(dir, env, &["cat-file", "blob", id]).await {
                Ok(bytes) => Committed::Present(bytes),
                Err(_) => Committed::Unknown,
            }
        }
        _ => Committed::Unknown,
    }
}

/// The last commit that changed a file: who made it, when, and the run its
/// `Forge-Run` trailer names, if a bot's (spec §10.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastCommit {
    pub author: String,
    pub at_ms: i64,
    pub run: Option<u64>,
}

/// The most commits [`last_commits`] looks through.
const LAST_COMMITS: &str = "--max-count=2000";

/// The last commit that changed each file in `folder`, a folder relative to
/// `dir` (itself anywhere inside a repo), by path relative to `dir`, in one
/// `git log`; empty if git can't say. `env` must come from [`safe_env`].
pub async fn last_commits(
    dir: &Path,
    env: &[(String, String)],
    folder: &str,
) -> HashMap<String, LastCommit> {
    let format = "--format=%x01%an%x00%at%x00%(trailers:key=Forge-Run,valueonly,separator=%x2C)";
    // Names as they are, not quoted with octal escapes; a name git still
    // quotes (a `"`, `\` or control character in it) shows no commit.
    let args = [
        "-c",
        "core.quotePath=false",
        "--literal-pathspecs",
        "log",
        LAST_COMMITS,
        "--relative",
        "--name-only",
        format,
        "--",
        folder,
    ];
    let Ok(out) = git(dir, env, &args).await else {
        return HashMap::new();
    };
    let mut found = HashMap::new();
    for commit in out.split('\u{1}') {
        let mut lines = commit.lines();
        let Some(made) = lines.next().and_then(last_commit) else {
            continue;
        };
        for path in lines.filter(|l| !l.is_empty()) {
            found
                .entry(path.to_string())
                .or_insert_with(|| made.clone());
        }
    }
    found
}

/// A commit as `last_commits` prints it: `<author>\0<time>\0<runs>`.
fn last_commit(line: &str) -> Option<LastCommit> {
    let mut fields = line.split('\0');
    let author = fields.next().filter(|a| !a.is_empty())?.to_string();
    let at: i64 = fields.next()?.trim().parse().ok()?;
    let run = fields.next().and_then(|r| {
        let first = r.split(',').next()?.trim();
        first.trim_start_matches('#').parse().ok()
    });
    Some(LastCommit {
        author,
        at_ms: at.saturating_mul(1000),
        run,
    })
}

/// Run one of Forge's own git commands; its trimmed stdout, or why it
/// failed.
async fn git(cwd: &Path, env: &[(String, String)], args: &[&str]) -> Result<String, String> {
    let out = git_raw(cwd, env, args).await?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

/// Run one of Forge's own git commands; its stdout as is, or why it failed.
async fn git_raw(cwd: &Path, env: &[(String, String)], args: &[&str]) -> Result<Vec<u8>, String> {
    let mut cmd = command(cwd, env, args, Fed::Stdin);
    cmd.stdin(Stdio::null());
    let out = timeout(GIT_TIMEOUT, cmd.output())
        .await
        .map_err(|_slow| format!("`git {}` took too long", args.join(" ")))?
        .map_err(|e| format!("git can't be started: {e}"))?;
    finished(args, out)
}

/// Run one of Forge's own git commands with `input` on its stdin; its
/// stdout, or why it failed.
async fn git_input(
    cwd: &Path,
    env: &[(String, String)],
    args: &[&str],
    input: &str,
) -> Result<String, String> {
    git_fed(cwd, env, args, input, Fed::Stdin).await
}

/// Where a git command is given what Forge writes to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fed {
    /// Its stdin.
    Stdin,
    /// Its file 3, which git and what it starts inherit, for a credential
    /// helper to read; its stdin is empty.
    Fd3,
}

/// How `/bin/sh` starts git with what's written to it on file 3: the
/// shell's stdin is moved there, and git's is empty.
const ON_FD3: &str = r#"exec 3<&0 </dev/null; exec git "$@""#;

/// Run one of Forge's own git commands with `input` given to it as `fed`
/// says; its stdout, or why it failed.
async fn git_fed(
    cwd: &Path,
    env: &[(String, String)],
    args: &[&str],
    input: &str,
    fed: Fed,
) -> Result<String, String> {
    use tokio::io::AsyncWriteExt;
    if matches!(fed, Fed::Fd3) && env.iter().any(|(k, _)| k == walled::MARK) {
        return Err("a walled git is given nothing on file 3".into());
    }
    let mut cmd = command(cwd, env, args, fed);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let run = async {
        let mut child = cmd.spawn()?;
        let stdin = child.stdin.take();
        let input = input.as_bytes().to_vec();
        // Written while the output is read: either can fill its pipe.
        let writing = tokio::spawn(async move {
            if let Some(mut stdin) = stdin {
                let _ = stdin.write_all(&input).await;
            }
        });
        let out = child.wait_with_output().await;
        let _ = writing.await;
        out
    };
    let out = timeout(GIT_TIMEOUT, run)
        .await
        .map_err(|_slow| format!("`git {}` took too long", args.join(" ")))?
        .map_err(|e| format!("git can't be started: {e}"))?;
    let out = finished(args, out)?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

/// One line for each item, `suffix` after it: a git command's stdin.
fn lines<'a>(items: impl IntoIterator<Item = &'a str>, suffix: &str) -> String {
    let mut text = String::new();
    for item in items {
        text.push_str(item);
        text.push_str(suffix);
        text.push('\n');
    }
    text
}

fn command(cwd: &Path, env: &[(String, String)], args: &[&str], fed: Fed) -> Command {
    let wall = env.iter().rev().find(|(k, _)| k == walled::MARK);
    let mut path = absolute_path(env);
    // Nor in the folder a bot wrote, or its repository.
    if let Some((_, marked)) = wall {
        let written = walled::written(marked);
        let inside = |f: &str| {
            let real = Path::new(f)
                .canonicalize()
                .unwrap_or_else(|_| PathBuf::from(f));
            written
                .iter()
                .any(|w| Path::new(f).starts_with(w) || real.starts_with(w))
        };
        let outside = path.split(':').filter(|f| !inside(f));
        path = outside.collect::<Vec<_>>().join(":");
    }
    let mut cmd = match (wall, fed) {
        // Where a sandboxed bot may have written: walled, git alone.
        (Some((_, marked)), _) => {
            let git = on_path(&path).unwrap_or_else(|| PathBuf::from("/usr/bin/git"));
            let mut cmd = Command::new(SANDBOX_EXEC);
            cmd.args(walled::args(marked, &git));
            cmd
        }
        (None, Fed::Stdin) => Command::new("git"),
        (None, Fed::Fd3) => {
            let mut sh = Command::new("/bin/sh");
            sh.args(["-c", ON_FD3, "git"]);
            sh
        }
    };
    cmd.args(args)
        .current_dir(cwd)
        .env_clear()
        .envs(
            env.iter()
                .filter(|(k, _)| k != walled::MARK)
                .map(|(k, v)| (k, v)),
        )
        .env("PATH", path)
        .kill_on_drop(true);
    cmd
}

/// The `git` the first folder of `path` that has one holds.
fn on_path(path: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    path.split(':')
        .map(|dir| Path::new(dir).join("git"))
        .find(|git| {
            std::fs::metadata(git).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

/// The folders of `env`'s `PATH` named from `/`: one named from where git
/// runs, a project's `node_modules/.bin` or an empty entry, is a folder a
/// bot can write, and the `git` there would be forged's, its token too.
fn absolute_path(env: &[(String, String)]) -> String {
    let path = env.iter().rev().find(|(k, _)| k == "PATH");
    let folders = path.map_or("", |(_, v)| v.as_str()).split(':');
    // Nor a temporary folder, where a sandboxed bot may have put a `git`.
    let temp = crate::platform::sandbox::writable_temp();
    let reachable = |f: &str| {
        let real = Path::new(f)
            .canonicalize()
            .unwrap_or_else(|_| PathBuf::from(f));
        temp.iter()
            .any(|t| Path::new(f).starts_with(t) || real.starts_with(t))
    };
    let absolute: Vec<&str> = folders
        .filter(|f| f.starts_with('/') && !reachable(f))
        .collect();
    if absolute.is_empty() {
        "/usr/bin:/bin".into()
    } else {
        absolute.join(":")
    }
}

/// What a finished git command wrote to stdout, or why it failed.
fn finished(args: &[&str], out: std::process::Output) -> Result<Vec<u8>, String> {
    if out.status.success() {
        Ok(out.stdout)
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        let first = err.lines().next().unwrap_or("").trim();
        Err(format!("`git {}` failed: {first}", args.join(" ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value<'a>(env: &'a [(String, String)], key: &str) -> Option<&'a str> {
        let i = env
            .iter()
            .find(|(k, v)| k.starts_with("GIT_CONFIG_KEY_") && v == key)
            .map(|(k, _)| k.trim_start_matches("GIT_CONFIG_KEY_").to_string())?;
        env.iter()
            .find(|(k, _)| *k == format!("GIT_CONFIG_VALUE_{i}"))
            .map(|(_, v)| v.as_str())
    }

    #[tokio::test]
    async fn git_settings_are_forced_and_a_bots_git_variables_dropped() {
        let dir = std::env::temp_dir();
        let env = vec![
            ("PATH".to_string(), "/usr/bin:/bin".to_string()),
            ("GIT_DIR".to_string(), "/elsewhere".to_string()),
            (
                "GIT_CONFIG_PARAMETERS".to_string(),
                "'core.fsmonitor'='x'".to_string(),
            ),
        ];
        let safe = safe_env(&dir, &env, Hooks::Off).await;
        assert!(
            safe.iter()
                .all(|(k, _)| k != "GIT_DIR" && k != "GIT_CONFIG_PARAMETERS")
        );
        assert_eq!(value(&safe, "core.fsmonitor"), Some("false"));
        assert_eq!(value(&safe, "core.hooksPath"), Some("/dev/null"));
        assert_eq!(value(&safe, "credential.helper"), Some(""));
        assert_eq!(value(&safe, "safe.bareRepository"), Some("explicit"));
        assert_eq!(value(&safe, "commit.gpgSign"), Some("false"));
        assert_eq!(value(&safe, "core.sshCommand"), Some("ssh"));
        let hooks_on = safe_env(&dir, &env, Hooks::Run).await;
        assert_eq!(value(&hooks_on, "core.hooksPath"), None);
    }

    /// Files a bot may write that look like a bare repo with a config of
    /// its own: git never uses them as a repo.
    #[tokio::test]
    async fn a_planted_bare_repo_is_never_used() {
        let dir = tempfile::tempdir().unwrap();
        let x = dir.path().join("x");
        for folder in ["objects/info", "refs/heads"] {
            std::fs::create_dir_all(x.join(folder)).unwrap();
        }
        std::fs::write(x.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(
            x.join("config"),
            "[core]\n\tbare = true\n\tsshCommand = \"touch ../PLANTED #\"\n",
        )
        .unwrap();
        let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
        let env = safe_env(&x, &env, Hooks::Off).await;
        git(&x, &env, &["rev-parse", "--git-dir"])
            .await
            .expect_err("not a repo");
        git(&x, &env, &["fetch", "ssh://example.invalid/y"])
            .await
            .expect_err("not a repo");
        assert!(!dir.path().join("PLANTED").exists());
    }

    /// A hook a config names runs no more than one in `.git/hooks` does
    /// where hooks are off; it does where they're on.
    #[tokio::test]
    async fn a_config_hook_is_a_hook() {
        let repo = tempfile::tempdir().unwrap();
        run_git(repo.path(), &["init", "-q"]);
        run_git(repo.path(), &["config", "hook.planted.event", "pre-commit"]);
        run_git(
            repo.path(),
            &["config", "hook.planted.command", "touch PLANTED"],
        );
        let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
        let off = safe_env(repo.path(), &env, Hooks::Off).await;
        assert_eq!(value(&off, "hook.planted.enabled"), Some("false"));
        let commit = ["-c", "user.name=t", "-c", "user.email=t@x", "commit", "-q"];
        git(
            repo.path(),
            &off,
            &[&commit[..], &["--allow-empty", "-m", "x"]].concat(),
        )
        .await
        .expect("committed");
        assert!(!repo.path().join("PLANTED").exists(), "the hook ran");
        let on = safe_env(repo.path(), &env, Hooks::Run).await;
        assert_eq!(value(&on, "hook.planted.enabled"), None);
    }

    /// forged's git is found in folders named from `/` alone: one named
    /// from the project, or an empty entry, is a bot's to write.
    #[test]
    fn forgeds_git_is_found_only_from_the_top() {
        let env = |path: &str| vec![("PATH".to_string(), path.to_string())];
        assert_eq!(
            absolute_path(&env("node_modules/.bin::/opt/bin:./bin:/usr/bin")),
            "/opt/bin:/usr/bin"
        );
        assert_eq!(absolute_path(&env("bin")), "/usr/bin:/bin");
        assert_eq!(absolute_path(&[]), "/usr/bin:/bin");
        // Nor from a temporary folder, which a sandboxed bot may write.
        let temp = std::env::temp_dir();
        let temp = temp.to_str().unwrap().trim_end_matches('/');
        let path = format!("/tmp/x:/private/var/tmp/y:{temp}/z:/usr/bin");
        assert_eq!(absolute_path(&env(&path)), "/usr/bin");
    }

    /// A walled git is given no token: it'd go to its stdin.
    #[tokio::test]
    async fn a_walled_git_is_given_nothing_on_file_3() {
        let env = vec![walled::mark(Path::new("/"), Path::new("/nowhere"))];
        let fed = git_fed(Path::new("/"), &env, &["version"], "secret", Fed::Fd3).await;
        fed.expect_err("refused");
    }

    /// A walled git isn't one in the folder a sandboxed bot wrote.
    #[tokio::test]
    async fn a_walled_git_isnt_found_in_the_runs_folder() {
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        let dir = tempfile::tempdir_in(target).expect("a folder outside the temporary ones");
        let top = dir.path().canonicalize().unwrap();
        let fake = format!("#!/bin/sh\ntouch {}/RAN\n", top.display());
        forge_testkit::write(&top, "bin/git", &fake);
        let runs = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        std::fs::set_permissions(top.join("bin/git"), runs).unwrap();
        let path = format!("{}/bin:/usr/bin:/bin", top.display());
        let env = vec![
            ("PATH".to_string(), path),
            walled::mark(&top, Path::new("/nowhere")),
        ];
        let said = git_fed(&top, &env, &["version"], "", Fed::Stdin).await;
        assert!(said.expect("git ran").starts_with("git version"));
        assert!(!top.join("RAN").exists(), "the bot's git ran");
    }

    #[tokio::test]
    async fn a_remotes_other_end_is_gits_own() {
        let repo = tempfile::tempdir().unwrap();
        run_git(repo.path(), &["init", "-q"]);
        run_git(
            repo.path(),
            &[
                "config",
                "remote.origin.uploadpack",
                "touch PLANTED; git-upload-pack",
            ],
        );
        let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
        let env = safe_env(repo.path(), &env, Hooks::Off).await;
        assert_eq!(
            value(&env, "remote.origin.uploadpack"),
            Some("git-upload-pack")
        );
    }

    #[tokio::test]
    async fn a_fetch_prunes_only_when_told_to() {
        let repo = tempfile::tempdir().unwrap();
        run_git(repo.path(), &["init", "-q"]);
        for (key, value) in [
            ("remote.origin.prune", "true"),
            ("remote.origin.pruneTags", "true"),
            ("remote.my.fork.prune", "true"),
        ] {
            run_git(repo.path(), &["config", key, value]);
        }
        let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
        let env = safe_env(repo.path(), &env, Hooks::Off).await;
        for key in [
            "fetch.prune",
            "fetch.pruneTags",
            "remote.origin.prune",
            "remote.origin.prunetags",
            "remote.my.fork.prune",
        ] {
            assert_eq!(value(&env, key), Some("false"), "{key}");
        }
    }

    #[tokio::test]
    async fn reflogs_keep_their_entries_whatever_the_config_says() {
        let repo = tempfile::tempdir().unwrap();
        run_git(repo.path(), &["init", "-q"]);
        for (key, value) in [
            ("gc.reflogExpire", "now"),
            ("gc.reflogExpireUnreachable", "now"),
            ("gc.refs/heads/*.reflogExpire", "now"),
            ("gc.*.reflogExpireUnreachable", "now"),
            ("gc.refs/stash.reflogExpire", "now"),
            ("core.logAllRefUpdates", "false"),
        ] {
            run_git(repo.path(), &["config", key, value]);
        }
        let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
        let env = safe_env(repo.path(), &env, Hooks::Off).await;
        for key in [
            "gc.reflogexpire",
            "gc.reflogexpireunreachable",
            "gc.refs/heads/*.reflogexpire",
            "gc.*.reflogexpireunreachable",
            "gc.refs/stash.reflogexpire",
        ] {
            assert_eq!(value(&env, key), Some("never"), "{key}");
        }
        assert_eq!(value(&env, "core.logAllRefUpdates"), Some("true"));
    }

    /// git's defaults expire reflog entries after 90 days, 30 for a commit
    /// nothing else reaches; for a bot they never expire, with no config
    /// saying so.
    #[tokio::test]
    async fn an_old_reflog_entry_outlives_gc() {
        let repo = tempfile::tempdir().unwrap();
        let dir = repo.path();
        run_git(dir, &["init", "-q", "-b", "main"]);
        run_git(dir, &["commit", "-q", "--allow-empty", "-m", "one"]);
        // A commit made and reset away long ago: only reflogs reach it.
        let long_ago = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
                .args(args)
                .env("GIT_COMMITTER_DATE", "2001-01-01T00:00:00Z")
                .current_dir(dir)
                .output()
                .unwrap();
            assert!(out.status.success(), "git {args:?}");
            String::from_utf8(out.stdout).unwrap().trim().to_string()
        };
        long_ago(&["commit", "-q", "--allow-empty", "-m", "two"]);
        let old = long_ago(&["rev-parse", "HEAD"]);
        long_ago(&["reset", "-q", "--hard", "HEAD~1"]);
        let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
        let env = safe_env(dir, &env, Hooks::Off).await;
        assert_eq!(value(&env, "gc.reflogExpire"), Some("never"));
        assert_eq!(value(&env, "gc.reflogExpireUnreachable"), Some("never"));
        for args in [
            &["gc", "-q", "--prune=now"][..],
            &["maintenance", "run", "--task=reflog-expire"],
            &["gc", "-q", "--prune=now"],
        ] {
            git(dir, &env, args).await.unwrap();
        }
        let ok = std::process::Command::new("git")
            .args(["cat-file", "-e", &old])
            .current_dir(dir)
            .status()
            .unwrap();
        assert!(ok.success(), "{old} is gone");
    }

    pub(super) fn run_git(dir: &Path, args: &[&str]) {
        let ok = std::process::Command::new("git")
            .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "git {args:?}");
    }

    #[tokio::test]
    async fn what_the_last_commit_holds_in_a_subfolder() {
        let repo = tempfile::tempdir().unwrap();
        let factory = repo.path().join("factory");
        std::fs::create_dir_all(factory.join("policies")).unwrap();
        std::fs::write(factory.join("forge.toml"), "one\r\n").unwrap();
        std::fs::write(factory.join("policies/*.toml"), "star").unwrap();
        let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
        let env = safe_env(&factory, &env, Hooks::Off).await;
        assert_eq!(
            committed(&factory, &env, "forge.toml").await,
            Committed::Unknown,
            "not a repo yet"
        );
        run_git(repo.path(), &["init", "-q"]);
        assert_eq!(
            committed(&factory, &env, "forge.toml").await,
            Committed::Unknown,
            "no commit yet"
        );
        run_git(repo.path(), &["add", "factory/forge.toml"]);
        run_git(repo.path(), &["commit", "-qm", "one"]);
        std::fs::write(factory.join("forge.toml"), "two").unwrap();
        run_git(repo.path(), &["add", "factory/forge.toml"]);

        assert_eq!(
            committed(&factory, &env, "forge.toml").await,
            Committed::Present(b"one\r\n".to_vec()),
            "HEAD, not the index, byte for byte"
        );
        assert_eq!(
            committed(&factory, &env, "policies/*.toml").await,
            Committed::Absent
        );
        std::fs::write(factory.join("policies/a.toml"), "a").unwrap();
        run_git(repo.path(), &["add", "factory/policies"]);
        run_git(repo.path(), &["commit", "-qm", "policies"]);
        assert_eq!(
            committed(&factory, &env, "policies/*.toml").await,
            Committed::Present(b"star".to_vec()),
            "a path, not a pattern that also matches a.toml"
        );
        assert_eq!(
            committed(&factory, &env, "policies").await,
            Committed::Unknown,
            "a folder is no file"
        );
    }

    #[tokio::test]
    async fn the_refspecs_and_tag_options_in_your_config() {
        let repo = tempfile::tempdir().unwrap();
        let dir = repo.path();
        run_git(dir, &["init", "-q"]);
        let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
        let env = safe_env(dir, &env, Hooks::Off).await;
        assert_eq!(fetch_config(dir, &env).await, Ok(vec![]));
        for (key, value) in [
            ("remote.origin.url", "https://example.com/x.git"),
            ("remote.origin.fetch", "+refs/heads/*:refs/remotes/origin/*"),
            ("remote.my.fork.tagOpt", "--tags"),
            ("core.fetch", "x"),
        ] {
            run_git(dir, &["config", key, value]);
        }
        run_git(
            dir,
            &[
                "config",
                "--add",
                "remote.origin.fetch",
                "+refs/tags/*:refs/tags/*",
            ],
        );
        let pair = |k: &str, v: &str| (k.to_string(), v.to_string());
        assert_eq!(
            fetch_config(dir, &env).await,
            Ok(vec![
                pair("remote.origin.fetch", "+refs/heads/*:refs/remotes/origin/*"),
                pair("remote.origin.fetch", "+refs/tags/*:refs/tags/*"),
                pair("remote.my.fork.tagopt", "--tags"),
            ])
        );
        // One git can't read hides what it says: the fetch is refused.
        let config = dir.join(".git/config");
        let text = std::fs::read_to_string(&config).unwrap();
        std::fs::write(&config, text.replacen(']', "", 1)).unwrap();
        let failed = fetch_config(dir, &env).await.unwrap_err();
        assert!(failed.contains("bad config"), "{failed}");
    }

    #[test]
    fn drivers_are_made_harmless() {
        assert_eq!(
            disarm("filter.lfs.process"),
            [
                ("filter.lfs.process".to_string(), String::new()),
                ("filter.lfs.required".to_string(), "false".to_string())
            ]
        );
        assert_eq!(
            disarm("diff.word.textconv"),
            [("diff.word.textconv".to_string(), "cat".to_string())]
        );
        assert_eq!(
            disarm("merge.ours.driver"),
            [("merge.ours.driver".to_string(), "false".to_string())]
        );
        assert_eq!(
            disarm("diff.x.command"),
            [("diff.x.command".to_string(), String::new())]
        );
        assert_eq!(
            disarm("hook.lint.command"),
            [("hook.lint.enabled".to_string(), "false".to_string())]
        );
    }
}
