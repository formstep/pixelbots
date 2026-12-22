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

use crate::platform::process;
use crate::platform::sandbox::{SANDBOX_EXEC, walled};
use forge_core::permissions::Hooks;
use forge_core::trust::Committed;
use std::collections::HashMap;
use std::io;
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
pub mod step;
pub mod template;
mod tips;
pub mod worktree;
pub use restore::check_restore;
pub use snapshot::Snapshot;
pub use state::{Pending, Plan};
pub use tips::{Moves, Tips};

/// Where snapshots live in a repo.
pub const SNAPSHOT_REFS: &str = "refs/forge/snapshots/";
/// The longest one of Forge's own git commands may take.
const GIT_TIMEOUT: Duration = Duration::from_secs(120);

/// The most of what one of Forge's git commands says on stderr that's
/// read, when its stdout is read only up to a size.
const MOST_SAID: u64 = 64 * 1024;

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
/// for a commit nothing else reaches), so `gc` never takes them. An
/// address `<name>::<rest>` of a transport Forge lets through is rewritten
/// to one of a name it doesn't ([`REFUSED`]), wherever git takes it from:
/// a remote, a submodule, `.gitmodules`. New settings go last: a bot's
/// tests may name one by its number.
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
    // One for each of `TRANSPORTS`.
    ("url.refused-by-forge::.insteadOf", "https::"),
    ("url.refused-by-forge::.insteadOf", "ssh::"),
    ("url.refused-by-forge::.insteadOf", "http::"),
    ("url.refused-by-forge::.insteadOf", "git::"),
];

/// The transport an address is given where the one it names would start a
/// program: none Forge lets through, so git says
/// `transport 'refused-by-forge' not allowed` and starts nothing.
const REFUSED: &str = "refused-by-forge";

/// The config keys, named for a driver, a remote or refs, that Forge
/// makes harmless when a config sets them: the programs of a diff, filter
/// or merge driver or of the other end of a fetch or push, the program a
/// remote names in place of a transport (`vcs`), a remote's pruning, how
/// soon `gc` and `maintenance` expire reflog entries, for
/// all refs or those a pattern matches (`gc.<pattern>.reflogExpire`), and
/// how a submodule is updated, which may be a command. git
/// lists a key with its last part in lowercase.
const DISARMED: &str = r"^((diff|filter|merge)\..+\.(command|textconv|clean|smudge|process|driver)|remote\..+\.(uploadpack|receivepack|prune|prunetags|vcs)|gc\.(.+\.)?(reflogexpire|reflogexpireunreachable)|hook\..+\.command|submodule\..+\.update)$";

/// The transports git may use to reach another repository: the ones it
/// speaks itself to a server. For any other name, in an address
/// `<name>::<rest>` or `<name>://<rest>`, git starts a program
/// `git-remote-<name>` from the `PATH`, which the command didn't name;
/// `file` and `ext` are a repository on this Mac and a command. It starts
/// one for `<name>::<rest>` with one of these names too, or with none on
/// the `PATH` the alias `remote-<name>` of a config: [`FORCED`] rewrites
/// such an address, and [`rewritten_into`] says where a config's own
/// rewrite would undo that.
const TRANSPORTS: [&str; 4] = ["https", "ssh", "http", "git"];

/// The config keys that say which transports git may use, for all
/// (`protocol.allow`) or for one (`protocol.<name>.allow`). [`FORCED`]
/// sets two of them, so a git that reads the config finds some.
const TRANSPORT_KEYS: &str = r"^protocol\.(.+\.)?allow$";

/// The config keys that rewrite an address: one that starts with the
/// key's value starts with `<base>` instead (`url.<base>.insteadOf`, and
/// for a push `pushInsteadOf`). A base may be empty.
const REWRITE_KEYS: &str = r"^url\..*\.(insteadof|pushinsteadof)$";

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
    let set = in_config(cwd, &reading).await;
    let transports = match &set {
        Ok(set) => {
            for name in TRANSPORTS {
                if let Some(key) = rewritten_into(set, name) {
                    tracing::warn!(
                        key,
                        transport = name,
                        "git's config rewrites an address into one git starts a program for: its transport isn't let through"
                    );
                }
            }
            transports(set)
        }
        Err(why) => {
            let at = cwd.display();
            tracing::warn!(%at, error = %why, "git's config can't be read: no transport is let through");
            String::new()
        }
    };
    let set = set.unwrap_or_default();
    for (i, (key, value)) in set.iter().enumerate() {
        if key.starts_with("protocol.") || key.starts_with("url.") {
            continue;
        }
        // git goes by the last value of a key.
        if set[i + 1..].iter().any(|(later, _)| later == key) {
            continue;
        }
        // A hook a config names (`hook.<name>.command`) is a hook: it runs
        // only where hooks do.
        if key.starts_with("hook.") && hooks != Hooks::Off {
            continue;
        }
        config.extend(disarm(key, value));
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
        // No program between git and a `git://` server: of several
        // `core.gitProxy` git goes by the first, so a setting forced after
        // the config's can't say so.
        ("GIT_PROXY_COMMAND", ""),
        // Whatever a config says of a transport, and whoever wrote it.
        ("GIT_ALLOW_PROTOCOL", transports.as_str()),
    ] {
        out.push((name.into(), value.into()));
    }
    out
}

/// What the config git would read in `cwd` sets of the keys [`DISARMED`],
/// [`TRANSPORT_KEYS`] and [`REWRITE_KEYS`] cover, each with its value, in
/// git's order: the last of a key is the one git goes by. Or why it can't
/// be read.
async fn in_config(cwd: &Path, env: &[(String, String)]) -> Result<Vec<(String, String)>, String> {
    let keys = format!("{DISARMED}|{TRANSPORT_KEYS}|{REWRITE_KEYS}");
    let listed = git_raw(cwd, env, &["config", "--null", "--get-regexp", &keys]).await?;
    Ok(listed
        .split(|b| *b == 0)
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            // `<key>\n<value>`, or the key alone for a bare `key`.
            let entry = String::from_utf8_lossy(entry);
            let (key, value) = entry.split_once('\n').unwrap_or((&entry, ""));
            (key.to_string(), value.to_string())
        })
        .collect())
}

/// `GIT_ALLOW_PROTOCOL` for a config that sets `set`: those of
/// [`TRANSPORTS`] the config lets every git use, which is all of them
/// unless it says otherwise. One it lets only a git you start yourself use
/// (`user`) is left out: the variable can't say so, and a bot's isn't.
/// So is one a rewrite of the config's could start a program for
/// ([`rewritten_into`]).
fn transports(set: &[(String, String)]) -> String {
    let said = |key: &str| set.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v);
    let allowed = |name: &&str| {
        said(&format!("protocol.{name}.allow"))
            .or_else(|| said("protocol.allow"))
            .is_none_or(|policy| policy.eq_ignore_ascii_case("always"))
            && rewritten_into(set, name).is_none()
    };
    let allowed: Vec<&str> = TRANSPORTS.into_iter().filter(allowed).collect();
    allowed.join(":")
}

/// The first key of `set` whose rewrite could turn an address into
/// `<name>::<rest>`, for which git starts a program: its base starts with
/// `<name>::`, or is the start of it, the rest following in the address
/// (`url.ss.insteadOf = a/b` makes `a/bh::y` into `ssh::y`). git goes by
/// the longest rewrite that fits an address and, of two as long, by the
/// config's before Forge's own, so the transport is given up instead: an
/// address people rewrite to (`git@github.com:`, `ssh://git@github.com/`)
/// is neither.
fn rewritten_into<'a>(set: &'a [(String, String)], name: &str) -> Option<&'a str> {
    let program = format!("{name}::");
    set.iter().map(|(key, _)| key.as_str()).find(|key| {
        let base = key.strip_prefix("url.").and_then(|rest| {
            rest.strip_suffix(".insteadof")
                .or_else(|| rest.strip_suffix(".pushinsteadof"))
        });
        base.is_some_and(|base| program.starts_with(base) || base.starts_with(&program))
    })
}

/// What makes one key, set to `value`, harmless: filters and external diffs do nothing, a
/// textconv shows the file as it is, a merge driver always conflicts, a
/// remote's other end is git's own and its program one git refuses, a
/// remote prunes only when told to, a submodule a command would update is
/// left as it is (one git updates itself stays so), and reflog entries
/// never expire. Not git's defaults (90 days, 30 for
/// commits the ref no longer reaches, never for `refs/stash`): a pattern
/// may match the stash, and a config may keep entries longer.
fn disarm(key: &str, value: &str) -> Vec<(String, String)> {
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
        "vcs" => vec![(key.to_string(), REFUSED.into())],
        "update" if value.starts_with('!') => vec![(key.to_string(), "none".into())],
        "update" => Vec::new(),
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
    let out = timeout(GIT_TIMEOUT, process::output(&mut cmd))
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
    let out = timeout(GIT_TIMEOUT, process::output(&mut cmd))
        .await
        .map_err(|_slow| format!("`git {}` took too long", args.join(" ")))?
        .map_err(|e| format!("git can't be started: {e}"))?;
    finished(args, out)
}

/// Run one of Forge's own git commands; its stdout, or `None` if it writes
/// more than `most` bytes (it's stopped there), or why it failed.
async fn git_most(
    cwd: &Path,
    env: &[(String, String)],
    args: &[&str],
    most: usize,
) -> Result<Option<Vec<u8>>, String> {
    use tokio::io::AsyncReadExt;
    let mut cmd = command(cwd, env, args, Fed::Stdin);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let run = async {
        let mut child = process::spawn(&mut cmd)?;
        let (Some(mut stdout), Some(mut stderr)) = (child.stdout.take(), child.stderr.take())
        else {
            return Err(io::Error::other("no stdout or stderr"));
        };
        let over = u64::try_from(most).map_or(u64::MAX, |m| m.saturating_add(1));
        // Both are read at once, and to their end: git writing to one that
        // isn't read would wait for good. Past `most`, git is stopped.
        let read_out = async {
            let mut out = Vec::new();
            (&mut stdout).take(over).read_to_end(&mut out).await?;
            if out.len() > most {
                child.start_kill()?;
            }
            Ok::<_, io::Error>(out)
        };
        let read_said = async {
            let mut said = Vec::new();
            (&mut stderr).take(MOST_SAID).read_to_end(&mut said).await?;
            tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await?;
            Ok::<_, io::Error>(said)
        };
        let (out, said) = tokio::join!(read_out, read_said);
        let (out, said) = (out?, said?);
        if out.len() > most {
            return Ok(None);
        }
        let status = child.wait().await?;
        Ok::<_, io::Error>(Some(std::process::Output {
            status,
            stdout: out,
            stderr: said,
        }))
    };
    let ended = timeout(GIT_TIMEOUT, run)
        .await
        .map_err(|_slow| format!("`git {}` took too long", args.join(" ")))?
        .map_err(|e| format!("git can't be started: {e}"))?;
    ended.map(|out| finished(args, out)).transpose()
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
        let mut child = process::spawn(&mut cmd)?;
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
        let first = said(err.lines().next().unwrap_or(""));
        Err(format!("`git {}` failed: {first}", args.join(" ")))
    }
}

/// The most of a line of git's that Forge says.
const MOST_OF_A_LINE: usize = 300;

/// A line git wrote, as Forge says it: trimmed, at most
/// [`MOST_OF_A_LINE`] characters, and each a screen wouldn't show as it
/// is (a control character, a tab, one that reorders text or is drawn as
/// nothing) escaped, so what a repository or a server has git say (a
/// `remote:` line) can't change your terminal or turn its text around.
/// Letters besides ASCII stay: a branch may be named `özel`.
pub(crate) fn said(line: &str) -> String {
    let mut out = String::new();
    for c in line.trim().chars().take(MOST_OF_A_LINE) {
        let plain = c == ' ' || !c.is_whitespace();
        if plain && forge_core::template::unfit(c).is_none() {
            out.push(c);
        } else {
            out.extend(c.escape_unicode());
        }
    }
    out
}

#[cfg(test)]
mod tests;
