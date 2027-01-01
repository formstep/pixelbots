//! What a bot's `git` command does, and the forms Forge refuses (spec §8.6).
//!
//! Bots may use git freely in project repos, with a safety net: forms that
//! change git's configuration or run arbitrary programs are refused, every
//! command is classified as a read, a write or a push for the permission
//! check, and destructive commands are flagged so the daemon can save a
//! snapshot ref first. Running git and saving snapshots is the daemon's job.

mod args;
mod destructive;
mod fetch;
mod options;
mod own_branch;
mod refname;
mod refusals;
mod saved;
mod strategy;
mod unforced;

use args::{Args, Kind, Positionals, Refused, Sub, is_url};
use destructive::{at_risk, destructive, lists_only};
pub use fetch::Fetch;
pub use refname::RefName;
pub use refusals::publishes_snapshots;
use refusals::{
    diffs_submodules, loses_unrecoverably, may_touch_forge_refs, names_outside, pushes_to_itself,
    ref_not_ascii, refused_command, remote_helper,
};
pub use saved::Saved;
pub use strategy::{merge_options_fit, only_gits};
pub use unforced::Unforced;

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
        /// `reset --hard` or `reset --merge`/`--keep`, and `--abort` or
        /// `--skip` of a merge, rebase, cherry-pick, revert or `am`, which
        /// reset so: discards changes.
        ResetHard => "reset_hard",
        /// `clean` but as a dry run: deletes untracked files.
        Clean => "clean",
        /// `checkout -- <paths>`, `checkout .`, `restore <paths>`, `mv -f`:
        /// discards edits.
        DiscardChanges => "discard_changes",
        /// `push --force`, a `+refspec`, or a push that deletes a branch
        /// there: can drop commits on the remote.
        ForcePush => "force_push",
        /// `branch -D`, or `branch -M`/`-C` onto a branch that exists:
        /// deletes an unmerged branch, with its reflog.
        DeleteBranch => "delete_branch",
        /// `stash drop` or `stash clear`.
        DropStash => "drop_stash",
        /// A `reflog` command with an option Forge doesn't know, which may
        /// drop the history of refs (`reflog expire`, `delete` and `drop`
        /// are refused).
        DropReflog => "drop_reflog",
        /// `tag -d`, `tag -f`, `update-ref`, or a fetch that moves refs
        /// by force (`+<refspec>`, `--force`): deletes or moves a tag or
        /// another ref; a tag keeps no reflog.
        DeleteRef => "delete_ref",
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
    /// A ref by its full name (`refs/tags/v1`) that it deletes or moves:
    /// every ref that is it on a Mac's disk ([`RefName::is`]).
    Ref(RefName),
    /// Every ref whose full name starts with this on a Mac's disk
    /// ([`RefName::starts`]): `refs/tags/` for a fetch that moves every tag.
    RefsUnder(RefName),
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
    /// Its subcommand only ever reads (`log`, `status`), whatever its
    /// options: the daemon watches the refs across every other git
    /// command, one that reads by its options (`git branch`) too
    /// (spec §8.6).
    pub only_reads: bool,
    pub destructive: Option<Destructive>,
    /// The refs besides `HEAD` it can lose; empty unless destructive.
    pub at_risk: Vec<RefAtRisk>,
    /// The files and folders git opens itself, as given (`commit -F msg`,
    /// `apply p.diff`, `init sub`): the daemon checks each on disk, as the
    /// file tools would, since a symlink can lead anywhere, and runs the
    /// command on its own, not in a pipeline.
    pub files: Vec<String>,
    /// The words that name a repository or a ref (`fetch origin main`,
    /// `remote add up <url>`): checked on disk like `files`, since a
    /// repository may be a folder, but git opens none, a repository named
    /// by its path being refused (spec §8.6).
    pub repositories: Vec<String>,
    /// The first option Forge can't tell the meaning of: git's own rule for
    /// the command doesn't allow it, so it's asked about unless a command
    /// rule allows it.
    pub unknown: Option<String>,
    /// For a command that fetches or prunes: what it does with the
    /// refspecs in your config, which the daemon checks before it runs.
    pub fetch: Option<Fetch>,
    /// What it takes from your config whatever settings are forced: the
    /// daemon refuses it where that's a program.
    pub unforced: Option<Unforced>,
    /// It may talk to another repository (`push`, `fetch`, `pull`,
    /// `clone`, `submodule`, and `remote` but to list or read a URL): what
    /// it asks for or sends goes outside, so a tainted run asks first
    /// (spec §16.1).
    pub reaches_out: bool,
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
        "`git {0}` is refused: it deletes what Forge's snapshot can't save \
         (ignored files like `.env`, nested repositories, another worktree, \
         local branches or tags with their history, reflog entries, the history \
         a shallow fetch cuts off); do it by name instead, or leave it"
    )]
    Unrecoverable(String),
    #[error("`{0}` is refused: run git by its name, `git`, so it's the git on your PATH")]
    ByPath(String),
    #[error(
        "`git {0}` is refused: `{1}` in your git config makes it write into \
         `refs/forge/`, which holds Forge's snapshots"
    )]
    ConfigForgeRefs(String, String),
    #[error(
        "`git {0}` is refused: `{1}` in your git config makes it delete local \
         branches or tags, which Forge's snapshot can't save; fetch without `--prune`"
    )]
    ConfigPrunes(String, String),
    #[error(
        "`git {0}` is refused: Forge never lets git write or delete a ref whose name \
         isn't ASCII, since a Mac's disk takes some other letters for ASCII ones (`ſ` for `s`)"
    )]
    RefNotAscii(String),
    #[error(
        "`git {0}` is refused: `{1}` in your git config names a ref that isn't ASCII, \
         which a Mac's disk may take for another (`ſ` for `s`)"
    )]
    ConfigRefNotAscii(String, String),
    #[error(
        "`git {0}` is refused: for that address git starts a program, `git-remote-{1}`, \
         which the command doesn't name; give the address as `https://`, `ssh://`, \
         `http://` or `git://`, or as `user@host:path`"
    )]
    RemoteHelper(String, String),
    #[error(
        "`{0}` is refused: `pull.twohead` in your git config names a merge strategy \
         that isn't git's own, a program git would start; name one of git's, as in \
         `--strategy ort`"
    )]
    ConfigStrategy(String),
    #[error(
        "`{0}` is refused: `gc.recentObjectsHook` in your git config names a program \
         git would start"
    )]
    ConfigHook(String),
    #[error(
        "`{0}` is refused: a remote's `push` in your git config makes it push \
         `refs/forge/`, which holds Forge's snapshots; name what to push, as in \
         `git push origin main`"
    )]
    ConfigPublishes(String),
    #[error(
        "`git {form}` is refused: this run works in its card's own copy of the repository, on \
         `{branch}`, and every copy and the person's checkout share the other branches, the \
         tags, the worktrees and the stash; commit on `{branch}`, and leave the rest to the \
         person"
    )]
    OtherBranch { form: String, branch: String },
    #[error(
        "`git checkout {word}` is refused: this run works in its card's own copy of the \
         repository, on `{branch}`, and `{word}` may be another branch; a file goes after `--`, \
         as in `git checkout -- {word}`, and a commit after `--detach`, as in \
         `git checkout --detach {word}`"
    )]
    MayLeaveBranch { word: String, branch: String },
}

/// Whether a command runs git: `git` or one of git's own `git-<command>`
/// programs, by name or path, in any case, as a Mac's disk takes it (`GIT`).
///
/// A name besides ASCII never runs (see
/// [`crate::permissions::RuleSet::decide_command`]). Run by a path, it's
/// refused: `./git` may be a script a bot wrote.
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
    let name = crate::command::program_name(word).to_ascii_lowercase();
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
    classify_on(argv, None)
}

/// Classify `argv` as [`classify`] does, for a run in its card's copy of the
/// repository, on `branch`: one whose words write another branch, a tag or
/// the stash is refused too.
pub fn classify_on(argv: &[String], branch: Option<&str>) -> Result<GitCommand, GitRefusal> {
    if let Some(program) = argv.first().filter(|p| p.contains('/')) {
        return Err(GitRefusal::ByPath(program.clone()));
    }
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
    // Every word here too, an option's value among them.
    if let Some((word, name)) = rest.iter().find_map(|w| Some((w, remote_helper(sub, w)?))) {
        return Err(GitRefusal::RemoteHelper(
            format!("{sub} {word}"),
            name.into(),
        ));
    }
    if let Some(word) = rest.iter().find(|w| may_touch_forge_refs(sub, w)) {
        return Err(GitRefusal::ForgeRefs(format!("git {sub} {word}")));
    }
    if pushes_to_itself(sub, &given) {
        return Err(GitRefusal::PushToItself);
    }
    if let Some(form) = loses_unrecoverably(sub, &given) {
        return Err(GitRefusal::Unrecoverable(form));
    }
    if let Some(form) = strategy::not_gits(sub, &given).or_else(|| diffs_submodules(sub, &rest)) {
        return Err(GitRefusal::RunsPrograms(form));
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
    if action != GitAction::Read
        && let Some(name) = ref_not_ascii(sub, &given)
    {
        return Err(GitRefusal::RefNotAscii(format!("{sub} {name}")));
    }
    if action != GitAction::Read
        && let Some(branch) = branch
        && let Some(refused) = own_branch::refused(sub, &given, branch)
    {
        return Err(refused);
    }
    let destructive = destructive(sub, &given);
    let (files, repositories) = opened(found, &given);
    Ok(GitCommand {
        action,
        only_reads: found.action == GitAction::Read,
        destructive,
        at_risk: destructive
            .map(|_| at_risk(sub, &given))
            .unwrap_or_default(),
        files,
        repositories,
        unknown: given.unknown.map(String::from),
        fetch: fetch::fetch(sub, &given),
        unforced: unforced::unforced(sub, &given),
        reaches_out: reaches_out(sub, &given),
    })
}

/// Whether `git sub` may talk to another repository: a fetch names what
/// it asks for in its URL, so it can send out as surely as a push. `git
/// remote` stays here only to list the remotes or read a URL.
fn reaches_out(sub: &str, args: &Args<'_>) -> bool {
    match sub {
        "push" | "fetch" | "pull" | "clone" | "submodule" => true,
        "remote" => args.words.first().is_some_and(|w| *w != "get-url"),
        _ => false,
    }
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
        // brought back by `pixelbots git restore`.
        Refused::Unrecoverable => GitRefusal::Unrecoverable(shown.into()),
    }
}

/// The files and folders git opens itself, and the words that name a
/// repository or a ref (see [`GitCommand`]). Git opens the values of the
/// options that name a file, and the command's words when they're files
/// (`apply`, `bisect replay`) or folders (`init`, `clone`, `worktree add`,
/// `submodule add`, which clones into one). The words of `fetch`, `pull`,
/// `push` and `remote` name repositories and refs, and so does the value of
/// `push --repo`. `-` is stdin; a repository can be a URL instead.
fn opened(sub: &Sub, args: &Args<'_>) -> (Vec<String>, Vec<String>) {
    let values = args
        .options
        .iter()
        .filter(|o| o.spec.kind == Kind::File)
        .filter_map(|o| o.value);
    let words: &[&str] = match (sub.positionals, sub.name) {
        // `git bisect replay <log>` reads its log.
        (_, "bisect") if args.words.first() == Some(&"replay") => {
            args.words.get(1..).unwrap_or_default()
        }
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
    let kept = |w: &&str| *w != "-" && !url(w);
    // `git push --repo=<repository>` names one where no word does.
    let repo = args
        .options
        .iter()
        .filter(|o| sub.name == "push" && o.spec.long == "repo")
        .filter_map(|o| o.value);
    let words = repo.chain(words.iter().copied());
    let words = words.filter(kept).map(String::from);
    let files = values.filter(kept).map(String::from);
    if sub.positionals == Positionals::Repositories && sub.name != "submodule" {
        (files.collect(), words.collect())
    } else {
        (files.chain(words).collect(), Vec::new())
    }
}

/// What the tests of this module and its children share.
#[cfg(test)]
mod testing {
    use super::*;

    pub(super) fn git(cmd: &str) -> Result<GitCommand, GitRefusal> {
        let argv: Vec<String> = cmd.split_whitespace().map(String::from).collect();
        classify(&argv)
    }

    pub(super) fn action(cmd: &str) -> GitAction {
        git(cmd).unwrap().action
    }

    pub(super) fn destroys(cmd: &str) -> Option<Destructive> {
        git(cmd).unwrap().destructive
    }

    pub(super) fn refs_at_risk(cmd: &str) -> Vec<RefAtRisk> {
        git(cmd).unwrap().at_risk
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;

    /// A listing reads as its options say, but only a command that never
    /// writes is one the daemon needn't watch.
    #[test]
    fn only_a_command_that_never_writes_only_reads() {
        for cmd in ["git log --oneline", "git status", "git cat-file -p HEAD"] {
            assert!(git(cmd).unwrap().only_reads, "{cmd}");
        }
        for cmd in [
            "git branch",
            "git tag -l",
            "git stash list",
            "git commit -m x",
        ] {
            assert!(!git(cmd).unwrap().only_reads, "{cmd}");
        }
        assert_eq!(action("git branch"), GitAction::Read);
    }

    /// A tainted run asks before these (spec §16.1), whatever its rules.
    #[test]
    fn a_command_that_talks_to_another_repository_reaches_out() {
        for cmd in [
            "git push origin main",
            "git fetch https://example.com/x",
            "git --no-pager fetch origin",
            "git pull origin main",
            "git clone https://example.com/x copy",
            "git submodule add https://example.com/x sub",
            "git submodule update --init",
            "git remote add up https://example.com/x",
            "git remote set-url origin https://example.com/x",
            "git remote update",
            "git remote show origin",
            "git remote prune origin",
            "git-fetch origin",
        ] {
            assert!(git(cmd).unwrap().reaches_out, "{cmd}");
        }
        for cmd in [
            "git remote",
            "git remote -v",
            "git remote get-url origin",
            "git status",
            "git commit -m x",
            "git branch -a",
            "git log origin/main",
        ] {
            assert!(!git(cmd).unwrap().reaches_out, "{cmd}");
        }
    }

    #[test]
    fn a_snapshot_kind_reads_back_as_written() {
        let kinds = Destructive::ALL
            .iter()
            .map(|d| SnapshotKind::Before(*d))
            .chain([SnapshotKind::Restore]);
        for kind in kinds {
            assert_eq!(SnapshotKind::parse(kind.as_str()), Some(kind));
        }
        for not in ["", "Restore", "reset-hard", "before"] {
            assert_eq!(SnapshotKind::parse(not), None, "{not}");
        }
    }

    #[test]
    fn knows_git_by_its_program_name() {
        let argv = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        assert!(is_git(&argv("git status")));
        assert!(is_git(&argv("/usr/bin/git status")));
        assert!(is_git(&argv("GIT config a b")), "one program on a Mac");
        assert!(is_git(&argv("Git status")));
        assert!(is_git(&argv("/Library/Developer/git-core/git-config a b")));
        assert!(!is_git(&argv("gitk")));
        assert!(!is_git(&argv("legit status")));
        // Git's own programs are classified as their command.
        assert_eq!(classify(&argv("GIT config a b")), Err(GitRefusal::Config));
        assert_eq!(classify(&argv("git-config a b")), Err(GitRefusal::Config));
        assert_eq!(
            classify(&argv("git-upload-pack .")),
            Err(GitRefusal::Unknown("upload-pack".into()))
        );
        assert_eq!(
            classify(&argv("git-commit -m x")).map(|c| c.action),
            Ok(GitAction::Write)
        );
    }

    #[test]
    fn git_run_by_a_path_is_refused() {
        let argv = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        // `./git` may be a script a bot wrote.
        for cmd in [
            "./git status",
            "/usr/bin/git status",
            "sub/git-log",
            "../GIT status",
            "/opt/homebrew/bin/git config a b",
        ] {
            let program = cmd.split(' ').next().unwrap_or_default();
            assert_eq!(
                classify(&argv(cmd)),
                Err(GitRefusal::ByPath(program.into())),
                "{cmd}"
            );
        }
        assert_eq!(
            classify(&argv("git status")).map(|c| c.action),
            Ok(GitAction::Read)
        );
    }

    #[test]
    fn classifies_reads_writes_and_pushes() {
        for cmd in [
            "git status",
            "git --no-pager log --oneline",
            "git diff HEAD~1",
            "git branch -a",
            "git branch -vv --sort=-committerdate",
            "git branch --show-current",
            "git tag",
            "git tag -l -n3",
            "git stash list",
            "git remote -v",
            "git reflog",
            "git reflog show main",
        ] {
            assert_eq!(action(cmd), GitAction::Read, "{cmd}");
        }
        for cmd in [
            "git reflog expire --expire=now --all",
            "git reflog delete HEAD@{1}",
        ] {
            assert!(
                matches!(git(cmd), Err(GitRefusal::Unrecoverable(_))),
                "{cmd}: {:?}",
                git(cmd)
            );
        }
        for cmd in [
            "git commit -m fix",
            "git branch topic",
            "git branch -D topic",
            "git tag v1",
            "git stash",
            "git remote add evil https://x",
            "git reset --hard",
            // Flags only, but they change things.
            "git branch --set-upstream-to=origin/main",
            "git branch --unset-upstream",
            "git branch --edit-description",
            "git branch -u origin/main",
            "git tag -d",
        ] {
            assert_eq!(action(cmd), GitAction::Write, "{cmd}");
        }
        assert_eq!(action("git push origin main"), GitAction::Push);
    }

    #[test]
    fn names_the_files_git_opens_itself() {
        // Every one is checked on disk.
        let files = |cmd: &str| {
            let read = git(cmd).expect(cmd);
            [read.files, read.repositories].concat()
        };
        for (cmd, named) in [
            ("git commit -F msg.txt", &["msg.txt"][..]),
            ("git commit -qFmsg.txt", &["msg.txt"]),
            ("git commit --file=msg.txt", &["msg.txt"]),
            ("git commit -t tmpl.txt", &["tmpl.txt"]),
            ("git add --pathspec-from-file=list", &["list"]),
            ("git hash-object -w link/secret", &["link/secret"]),
            ("git apply p.diff q.diff", &["p.diff", "q.diff"]),
            ("git am series.mbox", &["series.mbox"]),
            ("git init sub", &["sub"]),
            ("git clone https://example.com/x.git copy", &["copy"]),
            ("git clone sub.git copy", &["sub.git", "copy"]),
            ("git worktree add wt main", &["wt", "main"]),
            ("git grep -f patterns main", &["patterns"]),
            // A repository can be a folder, and one name is any other.
            ("git fetch link main", &["link", "main"]),
            ("git fetch https://example.com/x.git main", &["main"]),
            ("git push origin main", &["origin", "main"]),
            ("git push host:repo.git main", &["main"]),
            ("git remote add mine sub.git", &["mine", "sub.git"]),
            // Stdin, and words git resolves in the repository.
            ("git commit -F -", &[]),
            ("git commit -m msg.txt", &[]),
            ("git add src/a.rs", &[]),
            ("git worktree list", &[]),
        ] {
            assert_eq!(files(cmd), named, "{cmd}");
        }
    }

    #[test]
    fn repositories_and_refs_are_named_not_opened() {
        let read = |cmd: &str| {
            let read = git(cmd).expect(cmd);
            (read.files, read.repositories)
        };
        let named = |words: &[&str]| words.iter().map(|w| (*w).to_string()).collect();
        for (cmd, repositories) in [
            ("git fetch --prune origin", &["origin"][..]),
            ("git fetch link main", &["link", "main"]),
            ("git pull origin main", &["origin", "main"]),
            ("git push origin main", &["origin", "main"]),
            ("git remote add up https://example.com/x.git", &["up"]),
            ("git remote add mine sub.git", &["mine", "sub.git"]),
            // `--repo` names the repository where no word does.
            ("git push --repo=link", &["link"]),
            ("git push --repo link main", &["link", "main"]),
            ("git push --repo=https://example.com/x.git", &[]),
        ] {
            assert_eq!(read(cmd), (vec![], named(repositories)), "{cmd}");
        }
        // Files and folders git opens.
        for (cmd, files) in [
            ("git apply p.diff", &["p.diff"][..]),
            ("git clone https://example.com/x.git copy", &["copy"]),
            ("git submodule add https://example.com/x.git lib", &["lib"]),
            ("git worktree add wt", &["wt"]),
            ("git bisect replay log", &["log"]),
        ] {
            assert_eq!(read(cmd).0, named(files), "{cmd}");
        }
    }

    #[test]
    fn a_bisect_log_replayed_is_a_file_git_opens() {
        assert_eq!(
            git("git bisect replay link/log").map(|c| c.files),
            Ok(vec!["link/log".to_string()])
        );
    }
}
