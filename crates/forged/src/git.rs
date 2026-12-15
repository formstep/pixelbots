//! Forge's own use of git (spec §8.6): the settings forced on every command
//! a bot runs, and the snapshot refs saved before destructive git commands
//! so you can restore them.
//!
//! The settings go through git's environment (`GIT_CONFIG_COUNT`), which
//! beats every config file: no fsmonitor, no hooks unless the bot has
//! `hooks = "always"`, no credential helpers, no external diff, no pruning
//! a fetch isn't asked for, reflogs kept, and the diff, filter and merge
//! drivers the repo's config names made harmless.
//! A snapshot is a commit of the whole worktree, untracked files included,
//! whose parents are `HEAD` and any ref the command could lose; it lives
//! under `refs/forge/snapshots/`, which bots can't change.

use forge_core::git::{RefAtRisk, SnapshotKind};
use forge_core::permissions::Hooks;
use forge_core::trust::Committed;
use forge_store::git_snapshots::{GitSnapshot, NewGitSnapshot};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;
use tokio::time::timeout;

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
/// in it.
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
];

/// The config keys, named for a driver, a remote or refs, that Forge
/// makes harmless when a config sets them: the programs of a diff, filter
/// or merge driver or of the other end of a fetch or push, a remote's
/// pruning, and how soon `gc` and `maintenance` expire reflog entries, for
/// all refs or those a pattern matches (`gc.<pattern>.reflogExpire`). git
/// lists a key with its last part in lowercase.
const DISARMED: &str = r"^((diff|filter|merge)\..+\.(command|textconv|clean|smudge|process|driver)|remote\..+\.(uploadpack|receivepack|prune|prunetags)|gc\.(.+\.)?(reflogexpire|reflogexpireunreachable))$";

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
    for key in armed(cwd, &out).await {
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

/// A snapshot saved before a destructive git command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    /// The ref, under `refs/forge/snapshots/`.
    pub git_ref: String,
    /// The repo's top folder.
    pub repo: PathBuf,
    /// The snapshot commit: the worktree, untracked files included.
    pub commit: String,
    /// `HEAD` then, if the repo had a commit.
    pub head: Option<String>,
    /// The branch checked out then, if any.
    pub branch: Option<String>,
    /// Why it was saved.
    pub kind: SnapshotKind,
    /// The command it was saved before, as Forge shows it.
    pub command: String,
    /// Other refs the command could lose, with what they pointed at.
    pub saved: Vec<(String, String)>,
}

impl Snapshot {
    /// The snapshot as the store keeps it; `repo` is its folder as text.
    pub fn to_store<'a>(
        &'a self,
        repo: &'a str,
        run_id: Option<&'a str>,
        project: Option<&'a str>,
    ) -> NewGitSnapshot<'a> {
        NewGitSnapshot {
            git_ref: &self.git_ref,
            repo,
            commit: &self.commit,
            head: self.head.as_deref(),
            branch: self.branch.as_deref(),
            kind: self.kind,
            command: &self.command,
            saved: &self.saved,
            run_id,
            project,
        }
    }

    /// A snapshot as the store kept it.
    pub fn from_store(s: &GitSnapshot) -> Self {
        Self {
            git_ref: s.git_ref.clone(),
            repo: PathBuf::from(&s.repo),
            commit: s.commit.clone(),
            head: s.head.clone(),
            branch: s.branch.clone(),
            kind: s.kind,
            command: s.command.clone(),
            saved: s.saved.clone(),
        }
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

/// The top folder of the repository `cwd` is in, as git finds it; `None`
/// if it isn't in one. `env` must come from [`safe_env`].
pub async fn top(cwd: &Path, env: &[(String, String)]) -> Option<PathBuf> {
    git(cwd, env, &["rev-parse", "--show-toplevel"])
        .await
        .ok()
        .map(PathBuf::from)
}

/// Save the worktree and the refs `command` could lose, as `name`.
pub async fn snapshot(
    cwd: &Path,
    command: &str,
    kind: SnapshotKind,
    refs: &[RefAtRisk],
    name: &str,
    env: &[(String, String)],
) -> Result<Snapshot, String> {
    let repo = PathBuf::from(git(cwd, env, &["rev-parse", "--show-toplevel"]).await?);
    let head = git(&repo, env, &["rev-parse", "--verify", "-q", "HEAD"])
        .await
        .ok();
    let branch = git(&repo, env, &["symbolic-ref", "-q", "--short", "HEAD"])
        .await
        .ok();
    let git_dir = git(&repo, env, &["rev-parse", "--absolute-git-dir"]).await?;
    let index = Path::new(&git_dir).join(format!("forge-snapshot-{name}.index"));
    let tree = worktree_tree(&repo, env, head.as_deref(), &index).await;
    let _ = std::fs::remove_file(&index);
    let tree = tree?;
    let saved = at_risk(&repo, env, refs, branch.as_deref()).await;
    let mut commit_tree: Vec<String> = vec!["commit-tree".into(), tree];
    for parent in head.iter().chain(saved.iter().map(|(_, sha)| sha)) {
        commit_tree.extend(["-p".into(), parent.clone()]);
    }
    commit_tree.extend(["-m".into(), format!("Forge snapshot before `{command}`")]);
    let mut env = env.to_vec();
    for (name, value) in [
        ("GIT_AUTHOR_NAME", "Forge"),
        ("GIT_AUTHOR_EMAIL", "forge@localhost"),
        ("GIT_COMMITTER_NAME", "Forge"),
        ("GIT_COMMITTER_EMAIL", "forge@localhost"),
    ] {
        env.push((name.into(), value.into()));
    }
    let commit_tree: Vec<&str> = commit_tree.iter().map(String::as_str).collect();
    let commit = git(&repo, &env, &commit_tree).await?;
    let git_ref = format!("{SNAPSHOT_REFS}{name}");
    git(&repo, &env, &["update-ref", &git_ref, &commit, ""]).await?;
    Ok(Snapshot {
        git_ref,
        repo,
        commit,
        head,
        branch,
        kind,
        command: command.to_string(),
        saved,
    })
}

/// The worktree as a tree, untracked files included, built in a scratch
/// index so yours isn't touched.
async fn worktree_tree(
    repo: &Path,
    env: &[(String, String)],
    head: Option<&str>,
    index: &Path,
) -> Result<String, String> {
    let mut env = env.to_vec();
    env.push(("GIT_INDEX_FILE".into(), index.display().to_string()));
    if let Some(head) = head {
        git(repo, &env, &["read-tree", head]).await?;
    }
    git(repo, &env, &["add", "-A"]).await?;
    git(repo, &env, &["write-tree"]).await
}

/// What the refs a command could lose point at now: the branches it
/// deletes, the stash entries it drops, the remote branch it overwrites
/// (`branch` is the current one), the tags and other refs it deletes or
/// moves, by name or by what their names start with. Each is kept as the
/// commit it leads to, so a snapshot commit can have it as a parent; refs
/// that don't exist or lead to no commit are left out.
async fn at_risk(
    repo: &Path,
    env: &[(String, String)],
    refs: &[RefAtRisk],
    branch: Option<&str>,
) -> Vec<(String, String)> {
    let mut names = Vec::new();
    let mut saved = Vec::new();
    for r in refs {
        match r {
            RefAtRisk::Branch(b) => names.push(format!("refs/heads/{b}")),
            RefAtRisk::StashEntry(entry) => names.push(entry.clone()),
            RefAtRisk::AllStashes => {
                let list = git(repo, env, &["log", "-g", "--format=%H", "refs/stash"])
                    .await
                    .unwrap_or_default();
                saved.extend(
                    list.lines()
                        .enumerate()
                        .map(|(i, sha)| (format!("stash@{{{i}}}"), sha.to_string())),
                );
            }
            RefAtRisk::RemoteBranch { remote, branch: b } => {
                if let Some(b) = b.as_deref().or(branch) {
                    names.push(format!("refs/remotes/{remote}/{b}"));
                }
            }
            RefAtRisk::Ref(name) => names.push(name.clone()),
            RefAtRisk::RefsUnder(prefix) => {
                let (peeled, others) = refs_under(repo, env, prefix).await;
                saved.extend(peeled);
                names.extend(others);
            }
        }
    }
    for name in names {
        let commit = format!("{name}^{{commit}}");
        if let Ok(sha) = git(repo, env, &["rev-parse", "--verify", "-q", &commit]).await {
            saved.push((name, sha));
        }
    }
    saved
}

/// The refs whose names start with `prefix`, in any case: those that lead
/// to a commit or are a tag of one, with the commit, then any other (a tag
/// of a tag), for `rev-parse` to peel. One `for-each-ref` lists them all,
/// however many tags there are.
async fn refs_under(
    repo: &Path,
    env: &[(String, String)],
    prefix: &str,
) -> (Vec<(String, String)>, Vec<String>) {
    let format = "--format=%(refname) %(objecttype) %(objectname) %(*objecttype) %(*objectname)";
    let listed = git(repo, env, &["for-each-ref", format])
        .await
        .unwrap_or_default();
    let prefix = prefix.to_ascii_lowercase();
    let mut peeled = Vec::new();
    let mut others = Vec::new();
    for line in listed.lines() {
        // A ref's name has no spaces.
        let fields: Vec<&str> = line.split(' ').collect();
        let Some(name) = fields
            .first()
            .filter(|n| n.to_ascii_lowercase().starts_with(&prefix))
        else {
            continue;
        };
        match fields.as_slice() {
            [_, "commit", sha, ..] | [_, "tag", _, "commit", sha] => {
                peeled.push(((*name).to_string(), (*sha).to_string()));
            }
            _ => others.push((*name).to_string()),
        }
    }
    (peeled, others)
}

/// Put a repo back as `snap` saved it: the branch and its commit, the
/// files (as unstaged changes), and the refs it kept: a branch or a tag
/// that is gone (a tag as a lightweight one), and the stash entries. What
/// was there is saved first as `before`, so a restore can be undone too.
/// Files made since the snapshot are left alone.
pub async fn restore(
    snap: &Snapshot,
    before: &str,
    env: &[(String, String)],
) -> Result<Snapshot, String> {
    let repo = &snap.repo;
    let saved = snapshot(repo, "git restore", SnapshotKind::Restore, &[], before, env).await?;
    match (&snap.branch, &snap.head) {
        (Some(branch), Some(head)) => {
            git(repo, env, &["checkout", "-q", "-f", "-B", branch, head]).await?;
        }
        (None, Some(head)) => {
            git(repo, env, &["checkout", "-q", "-f", "--detach", head]).await?;
        }
        _ => {}
    }
    git(repo, env, &["checkout", "-q", &snap.commit, "--", "."]).await?;
    if snap.head.is_some() {
        git(repo, env, &["reset", "-q"]).await?;
    }
    for (name, sha) in &snap.saved {
        if name.starts_with("refs/heads/") || name.starts_with("refs/tags/") {
            if git(repo, env, &["rev-parse", "--verify", "-q", name])
                .await
                .is_err()
            {
                git(repo, env, &["update-ref", name, sha, ""]).await?;
            }
        } else if name.starts_with("stash@") {
            let message = format!("restored by Forge from {}", snap.git_ref);
            git(repo, env, &["stash", "store", "-m", &message, sha]).await?;
        }
    }
    Ok(saved)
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

/// Run one of Forge's own git commands; its trimmed stdout, or why it
/// failed.
async fn git(cwd: &Path, env: &[(String, String)], args: &[&str]) -> Result<String, String> {
    let out = git_raw(cwd, env, args).await?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

/// Run one of Forge's own git commands; its stdout as is, or why it failed.
async fn git_raw(cwd: &Path, env: &[(String, String)], args: &[&str]) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new("git");
    cmd.args(args)
        .current_dir(cwd)
        .env_clear()
        .envs(env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let out = timeout(GIT_TIMEOUT, cmd.output())
        .await
        .map_err(|_slow| format!("`git {}` took too long", args.join(" ")))?
        .map_err(|e| format!("git can't be started: {e}"))?;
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

    fn run_git(dir: &Path, args: &[&str]) {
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
    async fn a_snapshot_keeps_the_refs_the_command_would_lose() {
        let repo = tempfile::tempdir().unwrap();
        let dir = repo.path();
        run_git(dir, &["init", "-q", "-b", "main"]);
        std::fs::write(dir.join("a.txt"), "one").unwrap();
        run_git(dir, &["add", "."]);
        run_git(dir, &["commit", "-qm", "one"]);
        run_git(dir, &["branch", "topic"]);
        run_git(dir, &["tag", "-a", "-m", "release", "v1"]);
        run_git(dir, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        for text in ["two", "three"] {
            std::fs::write(dir.join("a.txt"), text).unwrap();
            run_git(dir, &["stash", "-q"]);
        }
        let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
        let env = safe_env(dir, &env, Hooks::Off).await;
        let saved = |line: &'static str| {
            let env = env.clone();
            async move {
                let argv: Vec<String> = line.split(' ').map(String::from).collect();
                let cmd = forge_core::git::classify(&argv).unwrap();
                let kind = SnapshotKind::Before(cmd.destructive.unwrap());
                let name = line.replace([' ', '@', '{', '}', '/'], "-");
                let snap = snapshot(dir, line, kind, &cmd.at_risk, &name, &env)
                    .await
                    .unwrap();
                snap.saved.into_iter().map(|(r, _)| r).collect::<Vec<_>>()
            }
        };
        assert_eq!(
            saved("git branch -D topic gone").await,
            ["refs/heads/topic"]
        );
        assert_eq!(saved("git stash drop stash@{1}").await, ["stash@{1}"]);
        assert_eq!(saved("git stash clear").await, ["stash@{0}", "stash@{1}"]);
        assert_eq!(
            saved("git push -f -o ci.skip origin main").await,
            ["refs/remotes/origin/main"]
        );
        assert_eq!(
            saved("git push -fu").await,
            ["refs/remotes/origin/main"],
            "the current branch's"
        );
        assert_eq!(
            saved("git tag -d v1 gone").await,
            ["refs/tags/v1"],
            "an annotated tag, as its commit"
        );
        assert_eq!(
            saved("git update-ref -d refs/heads/topic").await,
            ["refs/heads/topic"]
        );
        assert_eq!(
            saved("git branch -M main topic").await,
            ["refs/heads/main", "refs/heads/topic"]
        );
    }

    #[tokio::test]
    async fn a_snapshot_keeps_every_tag_a_fetch_could_move() {
        let repo = tempfile::tempdir().unwrap();
        let dir = repo.path();
        run_git(dir, &["init", "-q", "-b", "main"]);
        run_git(dir, &["commit", "-q", "--allow-empty", "-m", "one"]);
        let only = |name: &str| {
            let out = std::process::Command::new("git")
                .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
                .args(["commit-tree", "-p", "main", "-m", name, "main^{tree}"])
                .current_dir(dir)
                .output()
                .unwrap();
            String::from_utf8(out.stdout).unwrap().trim().to_string()
        };
        let (v1, v2) = (only("v1"), only("v2"));
        run_git(dir, &["tag", "v1", &v1]);
        run_git(dir, &["tag", "-a", "-m", "release", "v2", &v2]);
        // A tag of a tag, and one of a tree, which leads to no commit.
        run_git(dir, &["tag", "-a", "-m", "again", "v3", "v2"]);
        run_git(dir, &["tag", "v4", "main^{tree}"]);
        run_git(dir, &["branch", "topic"]);
        let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
        let env = safe_env(dir, &env, Hooks::Off).await;
        for (prefix, name) in [("refs/tags/", "lower"), ("refs/TAGS/", "upper")] {
            let refs = [RefAtRisk::RefsUnder(prefix.into())];
            let kind = SnapshotKind::Before(forge_core::git::Destructive::DeleteRef);
            let snap = snapshot(dir, "git fetch", kind, &refs, name, &env)
                .await
                .unwrap();
            assert_eq!(
                snap.saved,
                [
                    ("refs/tags/v1".to_string(), v1.clone()),
                    ("refs/tags/v2".to_string(), v2.clone()),
                    ("refs/tags/v3".to_string(), v2.clone()),
                ],
                "{prefix}"
            );
        }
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
    }
}
