//! What a bot's `git` command does, and the forms Forge refuses (spec §8.6).
//!
//! Bots may use git freely in project repos, with a safety net: forms that
//! change git's configuration or run arbitrary programs are refused, every
//! command is classified as a read, a write or a push for the permission
//! check, and destructive commands are flagged so the daemon can save a
//! snapshot ref first. Running git and saving snapshots is the daemon's job.

mod args;
mod destructive;
mod refusals;
#[cfg(test)]
mod tests;

use args::{has_long, has_short};
use destructive::{at_risk, destructive, lists_only};
use refusals::{may_prune_forge_refs, names_outside, other_files, runs_programs};

str_enum!(
    /// What a git command needs permission for (`git = { read, write, push }`).
    GitAction {
        Read => "read",
        Write => "write",
        Push => "push",
    }
);

str_enum!(
    /// A command that can lose work; the daemon saves a snapshot ref before it.
    Destructive {
        /// `reset --hard` or `reset --merge`/`--keep`: discards changes.
        ResetHard => "reset_hard",
        /// `clean -f`: deletes untracked files.
        Clean => "clean",
        /// `checkout -- <paths>`, `checkout .`, `restore <paths>`: discards edits.
        DiscardChanges => "discard_changes",
        /// `push --force` or a `+refspec`: can drop commits on the remote.
        ForcePush => "force_push",
        /// `branch -D`: deletes an unmerged branch.
        DeleteBranch => "delete_branch",
        /// `stash drop` or `stash clear`.
        DropStash => "drop_stash",
        /// `reflog expire` or `reflog delete`: drops the history of refs.
        DropReflog => "drop_reflog",
    }
);

/// Why a snapshot is saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(into = "String", try_from = "String")]
pub enum SnapshotKind {
    /// Before a destructive command.
    Before(Destructive),
    /// Before a restore, so the restore can be undone.
    Restore,
}

impl SnapshotKind {
    /// The name the store and the protocol use: the destructive command's
    /// kind, or `restore`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Before(d) => d.as_str(),
            Self::Restore => "restore",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "restore" => Some(Self::Restore),
            _ => Destructive::parse(text).map(Self::Before),
        }
    }
}

impl From<SnapshotKind> for String {
    fn from(kind: SnapshotKind) -> Self {
        kind.as_str().into()
    }
}

impl TryFrom<String> for SnapshotKind {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        Self::parse(&text).ok_or_else(|| format!("not a snapshot kind: {text:?}"))
    }
}

/// A ref besides `HEAD` that a destructive command can lose; its snapshot
/// keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefAtRisk {
    /// A local branch it deletes.
    Branch(String),
    /// One stash entry it drops, like `stash@{0}`.
    StashEntry(String),
    /// Every stash entry (`stash clear`).
    AllStashes,
    /// The remote-tracking branch a force push overwrites; `None` for the
    /// current branch's.
    RemoteBranch {
        remote: String,
        branch: Option<String>,
    },
}

/// What a git command does, as far as permissions and the safety net care.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitCommand {
    pub action: GitAction,
    pub destructive: Option<Destructive>,
    /// The refs besides `HEAD` it can lose; empty unless destructive.
    pub at_risk: Vec<RefAtRisk>,
}

/// Why a git command is refused, whatever the bot's permissions.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GitRefusal {
    #[error("`git config` is refused; Forge sets git's configuration")]
    Config,
    #[error("`git {0}` is refused: it changes git's configuration for this command")]
    GlobalOption(String),
    #[error("`git {0}` is refused: it runs other programs")]
    RunsPrograms(String),
    #[error("`git {0}` isn't a git command Forge knows; aliases are refused")]
    Unknown(String),
    #[error("`git` needs a command, e.g. `git status`")]
    Missing,
    #[error("`{0}` is refused: `refs/forge/` holds Forge's snapshots")]
    ForgeRefs(String),
    #[error("`git {0}` is refused: it reads or writes files Forge doesn't check")]
    OtherFiles(String),
    #[error(
        "`git {0}` is refused: git works inside the project; name paths from \
         the project's folder, without `..` or `/` at the start"
    )]
    Outside(String),
    #[error(
        "`git {0}` is refused: it deletes ignored files (like `.env`), which \
         Forge's snapshot can't save; delete them by name instead"
    )]
    Unrecoverable(String),
}

/// Whether a command runs git: its program is `git` or one of git's own
/// `git-<command>` programs, by name or path, in any case (`GIT` runs git
/// on a Mac's disk).
pub fn is_git(argv: &[String]) -> bool {
    argv.first().is_some_and(|p| git_program(p).is_some())
}

/// A program that runs git.
enum GitProgram {
    /// `git` itself.
    Git,
    /// One of git's `git-<command>` programs, with its command.
    Command(String),
}

fn git_program(word: &str) -> Option<GitProgram> {
    let name = crate::permissions::program_name(word).to_ascii_lowercase();
    if name == "git" {
        return Some(GitProgram::Git);
    }
    name.strip_prefix("git-")
        .map(|sub| GitProgram::Command(sub.to_string()))
}

/// Global options that change nothing about what git may touch.
const HARMLESS_GLOBAL: &[&str] = &[
    "--no-pager",
    "-P",
    "--no-optional-locks",
    "--literal-pathspecs",
];

const READS: &[&str] = &[
    "status",
    "log",
    "diff",
    "show",
    "blame",
    "grep",
    "ls-files",
    "ls-tree",
    "rev-parse",
    "describe",
    "shortlog",
    "cat-file",
    "show-ref",
    "merge-base",
    "name-rev",
    "for-each-ref",
    "count-objects",
    "rev-list",
    "diff-tree",
    "diff-index",
    "diff-files",
    "whatchanged",
    "check-ignore",
    "check-attr",
    "version",
    "help",
    "range-diff",
];

const WRITES: &[&str] = &[
    "add",
    "commit",
    "checkout",
    "switch",
    "restore",
    "reset",
    "rm",
    "mv",
    "merge",
    "rebase",
    "cherry-pick",
    "revert",
    "clean",
    "fetch",
    "pull",
    "am",
    "apply",
    "init",
    "clone",
    "worktree",
    "notes",
    "gc",
    "prune",
    "format-patch",
    "remote",
    "branch",
    "tag",
    "stash",
    "submodule",
    "bisect",
    "sparse-checkout",
    "update-ref",
    "update-index",
    "read-tree",
    "write-tree",
    "commit-tree",
    "hash-object",
    "symbolic-ref",
    "pack-refs",
    "maintenance",
    "archive",
    "reflog",
];

/// Classify `argv`, a command that runs git (see [`is_git`]).
pub fn classify(argv: &[String]) -> Result<GitCommand, GitRefusal> {
    // `git-commit -m x` is `git commit -m x`.
    let named = match argv.first().and_then(|p| git_program(p)) {
        Some(GitProgram::Command(sub)) => Some(sub),
        Some(GitProgram::Git) | None => None,
    };
    let mut words = named
        .as_deref()
        .into_iter()
        .chain(argv.iter().skip(1).map(String::as_str))
        .peekable();
    let sub = loop {
        match words.next() {
            None => return Err(GitRefusal::Missing),
            Some(w) if HARMLESS_GLOBAL.contains(&w) => {}
            Some(w) if w.starts_with('-') => return Err(GitRefusal::GlobalOption(w.into())),
            Some(w) => break w,
        }
    };
    let rest: Vec<&str> = words.collect();

    if sub == "config" || (sub == "clone" && (has_short(&rest, 'c') || has_long(&rest, "--config")))
    {
        return Err(GitRefusal::Config);
    }
    if let Some(what) = runs_programs(sub, &rest) {
        return Err(GitRefusal::RunsPrograms(what));
    }
    if let Some(what) = other_files(sub, &rest) {
        return Err(GitRefusal::OtherFiles(what));
    }
    if let Some(word) = rest.iter().find(|w| names_outside(w)) {
        return Err(GitRefusal::Outside(format!("{sub} {word}")));
    }
    if let Some(word) = rest.iter().find(|w| may_prune_forge_refs(sub, w)) {
        return Err(GitRefusal::ForgeRefs(format!("git {sub} {word}")));
    }
    // A snapshot holds what git tracks or could: ignored files can't be
    // brought back by `/git restore`.
    if let Some(flag) = ['x', 'X'].into_iter().find(|f| has_short(&rest, *f))
        && sub == "clean"
    {
        return Err(GitRefusal::Unrecoverable(format!("clean -{flag}")));
    }

    let action = if sub == "push" {
        GitAction::Push
    } else if READS.contains(&sub) || lists_only(sub, &rest) {
        GitAction::Read
    } else if WRITES.contains(&sub) {
        GitAction::Write
    } else {
        return Err(GitRefusal::Unknown(sub.into()));
    };
    // Lowercase: on a Mac's disk `refs/Forge/` is the same folder.
    let names_forge_refs = rest
        .iter()
        .any(|a| a.to_ascii_lowercase().contains("refs/forge"));
    if action != GitAction::Read && names_forge_refs {
        return Err(GitRefusal::ForgeRefs(format!("git {sub}")));
    }
    let destructive = destructive(sub, &rest);
    Ok(GitCommand {
        action,
        destructive,
        at_risk: destructive.map(|_| at_risk(sub, &rest)).unwrap_or_default(),
    })
}
