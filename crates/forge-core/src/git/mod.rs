//! What a bot's `git` command does, and the forms Forge refuses (spec §8.6).
//!
//! Bots may use git freely in project repos, with a safety net: forms that
//! change git's configuration or run arbitrary programs are refused, every
//! command is classified as a read, a write or a push for the permission
//! check, and destructive commands are flagged so the daemon can save a
//! snapshot ref first. Running git and saving snapshots is the daemon's job.

mod args;
mod destructive;
mod options;
mod refusals;
#[cfg(test)]
mod tests;

use args::{Args, Kind, Positionals, Refused, Sub, is_url};
use destructive::{at_risk, destructive, lists_only};
use refusals::{may_touch_forge_refs, names_outside, pushes_to_itself, refused_command};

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
    /// The files and folders git opens itself, as given (`commit -F msg`,
    /// `apply p.diff`, `init sub`): the daemon checks each on disk, as the
    /// file tools would, since a symlink can lead anywhere.
    pub files: Vec<String>,
    /// The first option Forge can't tell the meaning of: git's own rule for
    /// the command doesn't allow it, so it's asked about unless a command
    /// rule allows it.
    pub unknown: Option<String>,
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
        "`git push .` is refused: it changes this repository's refs without naming \
         them; use `git branch` or `git update-ref`"
    )]
    PushToItself,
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

    if sub == "config" {
        return Err(GitRefusal::Config);
    }
    if let Some(refused) = refused_command(sub, &rest) {
        return Err(refused);
    }
    let found = Sub::find(sub);
    let given = found.map(|s| s.read(&rest)).unwrap_or_default();
    if let Some((why, option)) = given.refused() {
        return Err(refusal(why, &format!("{sub} {option}")));
    }
    // Every word and every value, whatever the option: a table that's
    // wrong about one never lets a path through.
    if let Some(word) = rest.iter().find(|w| names_outside(w)) {
        return Err(GitRefusal::Outside(format!("{sub} {word}")));
    }
    if let Some((option, value)) = given.values().find(|(_, v)| names_outside(v)) {
        return Err(GitRefusal::Outside(format!("{sub} {option} {value}")));
    }
    if let Some(word) = rest.iter().find(|w| may_touch_forge_refs(sub, w)) {
        return Err(GitRefusal::ForgeRefs(format!("git {sub} {word}")));
    }
    if pushes_to_itself(sub, &given) {
        return Err(GitRefusal::PushToItself);
    }
    let Some(found) = found else {
        return Err(GitRefusal::Unknown(sub.into()));
    };

    let action = if lists_only(sub, &given) {
        GitAction::Read
    } else {
        found.action
    };
    // Lowercase: on a Mac's disk `refs/Forge/` is the same folder.
    let names_forge_refs = rest
        .iter()
        .any(|a| a.to_ascii_lowercase().contains("refs/forge"));
    if action != GitAction::Read && names_forge_refs {
        return Err(GitRefusal::ForgeRefs(format!("git {sub}")));
    }
    let destructive = destructive(sub, &given);
    Ok(GitCommand {
        action,
        destructive,
        at_risk: destructive
            .map(|_| at_risk(sub, &given))
            .unwrap_or_default(),
        files: files(found, &given),
        unknown: given.unknown.map(String::from),
    })
}

/// The refusal for an option the table refuses; `shown` is the command and
/// the option (`clean -x`).
fn refusal(why: Refused, shown: &str) -> GitRefusal {
    match why {
        Refused::OtherFiles => GitRefusal::OtherFiles(shown.into()),
        Refused::RunsPrograms => GitRefusal::RunsPrograms(shown.into()),
        Refused::Config => GitRefusal::Config,
        Refused::ForgeRefs => GitRefusal::ForgeRefs(format!("git {shown}")),
        // A snapshot holds what git tracks or could: ignored files can't be
        // brought back by `/git restore`.
        Refused::Unrecoverable => GitRefusal::Unrecoverable(shown.into()),
    }
}

/// The files and folders git opens itself: the values of the options that
/// name one, and the command's words when they're files (`apply`), folders
/// (`init`) or may be a repository's folder (`fetch`, `remote add`). `-`
/// is stdin; a repository can be a URL instead.
fn files(sub: &Sub, args: &Args<'_>) -> Vec<String> {
    let values = args
        .options
        .iter()
        .filter(|o| o.spec.kind == Kind::File)
        .filter_map(|o| o.value);
    let words: &[&str] = match (sub.positionals, sub.name) {
        (Positionals::Pathspecs, _) => &[],
        // `git worktree add <path>`, `git remote add <name> <url>`: the
        // first word is what to do.
        (Positionals::Folders | Positionals::Repositories, "worktree" | "remote" | "submodule") => {
            args.words.get(1..).unwrap_or_default()
        }
        (Positionals::Files | Positionals::Folders | Positionals::Repositories, _) => &args.words,
    };
    let url = |w: &str| {
        (sub.positionals == Positionals::Repositories || sub.name == "clone") && is_url(w)
    };
    values
        .chain(words.iter().copied())
        .filter(|w| *w != "-" && !url(w))
        .map(String::from)
        .collect()
}
