//! What a bot's `git` command does, and the forms Forge refuses (spec §8.6).
//!
//! Bots may use git freely in project repos, with a safety net: forms that
//! change git's configuration or run arbitrary programs are refused, every
//! command is classified as a read, a write or a push for the permission
//! check, and destructive commands are flagged so the daemon can save a
//! snapshot ref first. Running git and saving snapshots is the daemon's job.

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

/// Whether a word, or an option's value, names a path that may be outside
/// the project: absolute, from home, a `file:` URL, or through `..`. Git
/// diffs two such paths without `--no-index` and reads or writes them for
/// `commit -F`, `hash-object`, `worktree add`, `bundle create`, `clone`
/// and more, which the file permissions never see. Revision ranges like
/// `main..topic` have no `..` part and stay allowed.
fn names_outside(word: &str) -> bool {
    let mut values = vec![word];
    if let Some((_, value)) = word.split_once('=') {
        values.push(value);
    }
    // A short option's value can be attached: `-F/etc/passwd`.
    if !word.starts_with("--")
        && let Some(value) = word.strip_prefix('-').and_then(|w| w.get(1..))
    {
        values.push(value);
    }
    values.into_iter().any(|v| {
        v.starts_with('/')
            || v.starts_with('~')
            || v.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("file:"))
            || v.split('/').any(|part| part == "..")
    })
}

/// Whether a fetch could delete `refs/forge/` without naming it: a refspec
/// whose destination is a pattern covering it (`+refs/*:refs/*` with
/// `--prune`), or a mirror remote that fetches that way.
fn may_prune_forge_refs(sub: &str, word: &str) -> bool {
    if !matches!(sub, "fetch" | "pull" | "remote" | "clone") {
        return false;
    }
    if word.starts_with("--mirror") {
        return true;
    }
    word.split_once(':').is_some_and(|(_, dest)| {
        let dest = dest.to_ascii_lowercase();
        dest.split_once('*')
            .is_some_and(|(prefix, _)| "refs/forge/".starts_with(prefix))
    })
}

/// The forms that make git read or write a file it names itself, which the
/// file permissions and the runner's path checks never see: a diff, log or
/// archive written to `--output`, `format-patch -o`, a diff of files
/// outside the repo (`--no-index`), `blame --contents`, and ref updates
/// read from stdin (a redirect), which the `refs/forge` check can't read.
fn other_files(sub: &str, args: &[&str]) -> Option<String> {
    let long = ["--output", "--output-directory", "--no-index", "--contents"]
        .into_iter()
        .find(|option| has_long(args, option));
    if let Some(option) = long {
        return Some(format!("{sub} {option}"));
    }
    if matches!(sub, "format-patch" | "archive") && has_short(args, 'o') {
        return Some(format!("{sub} -o"));
    }
    if matches!(sub, "update-ref" | "fetch" | "push") && has_long(args, "--stdin") {
        return Some(format!("{sub} --stdin"));
    }
    None
}

/// The forms that make git run another program: `rebase --exec`,
/// `filter-branch`, the merge and diff tools, `--upload-pack` and its
/// kin, and a pager for `grep`'s matches.
fn runs_programs(sub: &str, args: &[&str]) -> Option<String> {
    let has = |word: &str| args.contains(&word);
    if sub == "rebase" && (has_short(args, 'x') || has_long(args, "--exec")) {
        return Some("rebase --exec".into());
    }
    if matches!(
        sub,
        "filter-branch" | "filter-repo" | "mergetool" | "difftool"
    ) || (sub == "submodule" && has("foreach"))
        || (sub == "bisect" && has("run"))
    {
        return Some(sub.to_string());
    }
    for option in [
        "--upload-pack",
        "--receive-pack",
        "--exec",
        "--open-files-in-pager",
    ] {
        if has_long(args, option) {
            return Some(format!("{sub} {option}"));
        }
    }
    if sub == "clone" && has_short(args, 'u') {
        return Some("clone -u".into());
    }
    if sub == "grep" && has_short(args, 'O') {
        return Some("grep -O".into());
    }
    None
}

/// `git branch`, `git tag`, `git stash list`, `git remote -v` and the like
/// only list things.
fn lists_only(sub: &str, args: &[&str]) -> bool {
    let only_flags = args.iter().all(|a| a.starts_with('-'));
    match sub {
        // Only flags known to list: `--set-upstream-to=x` and
        // `--edit-description` are flags too, and change things.
        "branch" => args.iter().all(|a| lists(a, "arvl")),
        "tag" => args.iter().all(|a| lists(a, "ln0123456789")),
        "remote" => {
            only_flags
                || args
                    .first()
                    .is_some_and(|a| matches!(*a, "show" | "get-url"))
        }
        "stash" => args.first().is_some_and(|a| matches!(*a, "list" | "show")),
        "worktree" => args.first() == Some(&"list"),
        "notes" => args.first().is_some_and(|a| matches!(*a, "list" | "show")),
        "reflog" => args
            .first()
            .is_none_or(|a| a.starts_with('-') || matches!(*a, "show" | "exists")),
        _ => false,
    }
}

fn destructive(sub: &str, args: &[&str]) -> Option<Destructive> {
    let long = |flag: &str| args.contains(&flag);
    let flag = |short: char, long_form: &str| has_short(args, short) || long(long_form);
    let first = positionals(sub, args).first().copied();
    match sub {
        "reset" if long("--hard") || long("--merge") || long("--keep") => {
            Some(Destructive::ResetHard)
        }
        "clean" if flag('f', "--force") => Some(Destructive::Clean),
        // `git checkout x` discards your edits to `x` when it names a
        // file, which can't be told from a branch here: any checkout with
        // a target may discard, and the snapshot is skipped when nothing
        // is uncommitted.
        "checkout" if first.is_some() || flag('f', "--force") => Some(Destructive::DiscardChanges),
        "switch" if flag('f', "--force") || long("--discard-changes") => {
            Some(Destructive::DiscardChanges)
        }
        "rm" if flag('f', "--force") => Some(Destructive::DiscardChanges),
        "reflog" if matches!(first, Some("expire" | "delete")) => Some(Destructive::DropReflog),
        "restore" if !flag('S', "--staged") || flag('W', "--worktree") => {
            Some(Destructive::DiscardChanges)
        }
        "push"
            if flag('f', "--force")
                || args.iter().any(|a| a.starts_with("--force-with-lease"))
                || positionals(sub, args).iter().any(|p| p.starts_with('+')) =>
        {
            Some(Destructive::ForcePush)
        }
        "branch" if has_short(args, 'D') || (flag('d', "--delete") && flag('f', "--force")) => {
            Some(Destructive::DeleteBranch)
        }
        "stash" if matches!(first, Some("drop" | "clear")) => Some(Destructive::DropStash),
        _ => None,
    }
}

/// The refs besides `HEAD` that a destructive `sub` loses.
fn at_risk(sub: &str, args: &[&str]) -> Vec<RefAtRisk> {
    let plain = positionals(sub, args);
    match (sub, plain.as_slice()) {
        ("branch", names) => names
            .iter()
            .map(|b| RefAtRisk::Branch((*b).into()))
            .collect(),
        ("stash", ["clear", ..]) => vec![RefAtRisk::AllStashes],
        ("stash", [_drop, entry, ..]) => vec![RefAtRisk::StashEntry((*entry).into())],
        ("stash", _) => vec![RefAtRisk::StashEntry("stash@{0}".into())],
        ("push", [remote, specs @ ..]) if !specs.is_empty() => specs
            .iter()
            .map(|spec| {
                let spec = spec.trim_start_matches('+');
                let dst = spec.rsplit(':').next().unwrap_or(spec);
                RefAtRisk::RemoteBranch {
                    remote: (*remote).into(),
                    branch: Some(dst.strip_prefix("refs/heads/").unwrap_or(dst).into()),
                }
            })
            .collect(),
        ("push", remote) => vec![RefAtRisk::RemoteBranch {
            remote: remote.first().map_or("origin", |r| *r).into(),
            branch: None,
        }],
        _ => Vec::new(),
    }
}

/// The words of `sub`'s arguments that aren't options or option values.
fn positionals<'a>(sub: &str, args: &[&'a str]) -> Vec<&'a str> {
    // Options whose value is the next word.
    let takes_value: &[&str] = match sub {
        "push" => &["-o", "--push-option", "--repo"],
        "branch" => &["-u", "--set-upstream-to"],
        "stash" => &["-m", "--message"],
        _ => &[],
    };
    let mut out = Vec::new();
    let mut words = args.iter();
    while let Some(word) = words.next() {
        if *word == "--" {
            out.extend(words.copied());
            break;
        }
        if takes_value.contains(word) {
            words.next();
        } else if !word.starts_with('-') {
            out.push(*word);
        }
    }
    out
}

/// A `branch` or `tag` argument that only changes how things are listed:
/// short flags from `letters`, or a long listing option.
fn lists(arg: &str, letters: &str) -> bool {
    const LONG: &[&str] = &[
        "--list",
        "--all",
        "--remotes",
        "--verbose",
        "--show-current",
        "--ignore-case",
        "--omit-empty",
        "--color",
        "--no-color",
        "--column",
        "--no-column",
        "--abbrev",
        "--no-abbrev",
        "--sort",
        "--format",
    ];
    let name = arg.split('=').next().unwrap_or(arg);
    LONG.contains(&name)
        || arg
            .strip_prefix('-')
            .is_some_and(|r| !r.is_empty() && r.chars().all(|c| letters.contains(c)))
}

/// Whether a short flag is set, alone (`-f`) or in a cluster (`-fd`). A
/// short option with its value attached (`-ofoo`) can read as a flag: for
/// a refusal that refuses too much, never too little, and for the safety
/// net it only saves a snapshot too many.
fn has_short(args: &[&str], flag: char) -> bool {
    args.iter().any(|a| is_short_flag(a, flag))
}

/// Whether a long option is given, with or without `=value`, or as any
/// abbreviation of it: git takes `--upload` for `--upload-pack` when no
/// other option of the command starts so.
fn has_long(args: &[&str], option: &str) -> bool {
    args.iter().any(|a| {
        let name = a.split('=').next().unwrap_or(a);
        name.len() > 2 && name.starts_with("--") && option.starts_with(name)
    })
}

/// `-f`, or a cluster of short flags containing it like `-fd`.
fn is_short_flag(arg: &str, flag: char) -> bool {
    arg.strip_prefix('-')
        .is_some_and(|rest| !rest.starts_with('-') && rest.contains(flag))
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn git(cmd: &str) -> Result<GitCommand, GitRefusal> {
        let argv: Vec<String> = cmd.split_whitespace().map(String::from).collect();
        classify(&argv)
    }

    fn action(cmd: &str) -> GitAction {
        git(cmd).unwrap().action
    }

    fn destroys(cmd: &str) -> Option<Destructive> {
        git(cmd).unwrap().destructive
    }

    fn at_risk(cmd: &str) -> Vec<RefAtRisk> {
        git(cmd).unwrap().at_risk
    }

    #[test]
    fn short_flags_count_in_clusters() {
        for cmd in [
            "git push -fu origin main",
            "git push -uf origin main",
            "git push origin main -f",
        ] {
            assert_eq!(destroys(cmd), Some(Destructive::ForcePush), "{cmd}");
        }
        for cmd in [
            "git branch -df topic",
            "git branch -Dq topic",
            "git branch --delete -f topic",
        ] {
            assert_eq!(destroys(cmd), Some(Destructive::DeleteBranch), "{cmd}");
        }
        assert_eq!(
            destroys("git branch -d topic"),
            None,
            "merged only: git refuses to lose it"
        );
        assert_eq!(
            destroys("git switch -fc topic"),
            Some(Destructive::DiscardChanges)
        );
        assert_eq!(destroys("git restore -S src/a.rs"), None, "the index only");
        assert_eq!(
            destroys("git restore -SW src/a.rs"),
            Some(Destructive::DiscardChanges)
        );
    }

    #[test]
    fn the_refs_a_destructive_command_can_lose() {
        let remote = |remote: &str, branch: Option<&str>| RefAtRisk::RemoteBranch {
            remote: remote.into(),
            branch: branch.map(String::from),
        };
        assert_eq!(
            at_risk("git push -f -o ci.skip origin main"),
            [remote("origin", Some("main"))],
            "an option's value isn't the remote"
        );
        assert_eq!(
            at_risk("git push origin +topic:refs/heads/main next"),
            [
                remote("origin", Some("main")),
                remote("origin", Some("next"))
            ]
        );
        assert_eq!(at_risk("git push --force"), [remote("origin", None)]);
        assert_eq!(
            at_risk("git branch -D a b"),
            [RefAtRisk::Branch("a".into()), RefAtRisk::Branch("b".into())]
        );
        assert_eq!(
            at_risk("git stash drop -q stash@{2}"),
            [RefAtRisk::StashEntry("stash@{2}".into())]
        );
        assert_eq!(
            at_risk("git stash drop"),
            [RefAtRisk::StashEntry("stash@{0}".into())]
        );
        assert_eq!(at_risk("git stash clear"), [RefAtRisk::AllStashes]);
        assert_eq!(at_risk("git reset --hard"), []);
        assert_eq!(at_risk("git push origin main"), [], "not destructive");
    }

    #[test]
    fn refuses_config_and_its_back_doors() {
        assert_eq!(git("git config user.name x"), Err(GitRefusal::Config));
        assert_eq!(
            git("git -c core.hooksPath=/tmp commit"),
            Err(GitRefusal::GlobalOption("-c".into()))
        );
        assert_eq!(
            git("git --config-env=a=b status"),
            Err(GitRefusal::GlobalOption("--config-env=a=b".into()))
        );
        assert_eq!(
            git("git -C /etc status"),
            Err(GitRefusal::GlobalOption("-C".into()))
        );
        assert_eq!(
            git("git --git-dir=/tmp/x status"),
            Err(GitRefusal::GlobalOption("--git-dir=/tmp/x".into()))
        );
        assert_eq!(
            git("git --work-tree=/ status"),
            Err(GitRefusal::GlobalOption("--work-tree=/".into()))
        );
    }

    #[test]
    fn refuses_forms_that_run_programs() {
        for cmd in [
            "git rebase --exec make main",
            "git rebase -x make main",
            "git rebase --exec=make main",
            "git filter-branch --tree-filter rm",
            "git filter-repo --path x",
            "git submodule foreach make",
            "git bisect run make",
            "git mergetool",
            "git difftool HEAD",
            "git fetch --upload-pack=touch origin",
            "git clone -u touch ../a b",
            "git push --receive-pack=touch origin main",
            "git archive --exec=touch --remote=x HEAD",
            "git grep -Otouch main",
            "git grep --open-files-in-pager=touch main",
            // Short options in a cluster, long ones abbreviated.
            "git rebase -ix make main",
            "git rebase --exe=make main",
            "git fetch --upload=touch origin",
            "git push --receive=touch origin main",
            "git clone -qu touch ../a b",
            "git grep -iOtouch main",
            "git grep --open-files=touch main",
        ] {
            assert!(
                matches!(git(cmd), Err(GitRefusal::RunsPrograms(_))),
                "{cmd}"
            );
        }
        assert_eq!(
            git("git clone -c core.fsmonitor=touch ../a b"),
            Err(GitRefusal::Config)
        );
        for cmd in [
            "git clone --config=core.hooksPath=x ../a b",
            "git clone -qc core.fsmonitor=touch ../a b",
            "git clone -ccore.fsmonitor=touch ../a b",
            "git clone --conf=core.hooksPath=x ../a b",
        ] {
            assert_eq!(git(cmd), Err(GitRefusal::Config), "{cmd}");
        }
        // `push -u` sets the upstream; it runs nothing.
        assert_eq!(action("git push -u origin topic"), GitAction::Push);
    }

    #[test]
    fn refuses_files_git_would_name_itself() {
        for cmd in [
            "git log --output=/Users/me/.zshrc --format=x",
            "git diff --output /tmp/x",
            "git show --outp=/tmp/x HEAD",
            "git diff --no-index /Users/me/.ssh/id_rsa /dev/null",
            "git grep --no-index secret",
            "git blame --contents=/etc/passwd src/lib.rs",
            "git archive --output=/tmp/a.tar HEAD",
            "git archive -o /tmp/a.tar HEAD",
            "git archive -vo /tmp/a.tar HEAD",
            "git format-patch -o /tmp/patches HEAD~1",
            "git format-patch --output-directory=/tmp/p HEAD~1",
            "git update-ref --stdin",
            "git fetch --stdin origin",
            "git push --stdin origin",
        ] {
            assert!(
                matches!(git(cmd), Err(GitRefusal::OtherFiles(_))),
                "{cmd}: {:?}",
                git(cmd)
            );
        }
        // Their look-alikes still work.
        assert_eq!(action("git log --oneline"), GitAction::Read);
        assert_eq!(action("git diff main..topic"), GitAction::Read);
        assert_eq!(action("git log main...topic -- src/a.rs"), GitAction::Read);
        assert_eq!(action("git show HEAD:src/a.rs"), GitAction::Read);
        assert_eq!(
            action("git clone https://github.com/acme/shop.git shop"),
            GitAction::Write
        );
        assert_eq!(
            action("git fetch origin +refs/heads/*:refs/remotes/origin/*"),
            GitAction::Write
        );
        assert_eq!(
            action("git diff --output-indicator-new=+ HEAD"),
            GitAction::Read
        );
        assert_eq!(action("git format-patch HEAD~1"), GitAction::Write);
        assert_eq!(action("git checkout --ours src/lib.rs"), GitAction::Write);
    }

    #[test]
    fn refuses_paths_outside_the_project() {
        for cmd in [
            // `diff` without `--no-index` diffs files outside.
            "git diff ../outside/secret /dev/null",
            "git diff /Users/me/.ssh/id_rsa src/a.rs",
            "git diff src/a.rs ../../x",
            "git commit -F /Users/me/.zshrc",
            "git commit -F/Users/me/.zshrc",
            "git commit --file=/Users/me/.zshrc",
            "git tag -a v1 -F ../notes",
            "git hash-object -w /etc/passwd",
            "git add --pathspec-from-file=/tmp/list",
            "git worktree add /tmp/elsewhere",
            "git bundle create ../all.bundle --all",
            "git checkout-index -a --prefix=/tmp/copy/",
            "git clone /Users/me/other-repo copy",
            "git clone file:///Users/me/other-repo copy",
            "git fetch ~/other-repo main",
            "git remote add mine ../other-repo",
            "git log -- ~",
        ] {
            assert!(
                matches!(git(cmd), Err(GitRefusal::Outside(_))),
                "{cmd}: {:?}",
                git(cmd)
            );
        }
    }

    #[test]
    fn refuses_cleaning_what_a_snapshot_cant_save() {
        for cmd in [
            "git clean -fdx",
            "git clean -fX",
            "git clean -x -f",
            "git clean -n -x",
        ] {
            assert!(
                matches!(git(cmd), Err(GitRefusal::Unrecoverable(_))),
                "{cmd}: {:?}",
                git(cmd)
            );
        }
        assert_eq!(
            git("git clean -fd").map(|c| c.destructive),
            Ok(Some(Destructive::Clean))
        );
    }

    #[test]
    fn refuses_changing_forges_snapshots() {
        for cmd in [
            "git update-ref -d refs/forge/snapshots/1",
            "git update-ref -d refs/Forge/snapshots/1",
            "git update-ref -d REFS/FORGE/snapshots/1",
            "git push origin refs/forge/snapshots/1",
            "git tag -d refs/forge/snapshots/1",
            // Patterns that cover it, and mirrors that fetch that way.
            "git fetch --prune origin +refs/*:refs/*",
            "git fetch -p origin refs/*:refs/*",
            "git pull origin +refs/f*:refs/f*",
            "git fetch origin +refs/*:REFS/*",
            "git remote add --mirror=fetch backup https://example.com/x.git",
            "git clone --mirror https://example.com/x.git",
        ] {
            assert!(matches!(git(cmd), Err(GitRefusal::ForgeRefs(_))), "{cmd}");
        }
        assert_eq!(action("git show refs/forge/snapshots/1"), GitAction::Read);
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
    fn refuses_aliases_and_unknown_commands() {
        assert_eq!(git("git co main"), Err(GitRefusal::Unknown("co".into())));
        assert_eq!(git("git"), Err(GitRefusal::Missing));
        assert_eq!(git("git --no-pager"), Err(GitRefusal::Missing));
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
            assert_eq!(action(cmd), GitAction::Write, "{cmd}");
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
    fn flags_destructive_commands() {
        assert_eq!(
            destroys("git reset --hard HEAD~1"),
            Some(Destructive::ResetHard)
        );
        assert_eq!(destroys("git reset --soft HEAD~1"), None);
        assert_eq!(destroys("git clean -fd"), Some(Destructive::Clean));
        assert_eq!(destroys("git clean -n"), None);
        assert_eq!(
            destroys("git checkout -- ."),
            Some(Destructive::DiscardChanges)
        );
        assert_eq!(
            destroys("git checkout ."),
            Some(Destructive::DiscardChanges)
        );
        assert_eq!(
            destroys("git checkout src/a.rs"),
            Some(Destructive::DiscardChanges),
            "a path without `--` discards edits too"
        );
        assert_eq!(destroys("git switch main"), None);
        assert_eq!(
            destroys("git switch --discard-changes main"),
            Some(Destructive::DiscardChanges)
        );
        assert_eq!(
            destroys("git rm -f a.rs"),
            Some(Destructive::DiscardChanges)
        );
        assert_eq!(destroys("git rm --cached a.rs"), None);
        assert_eq!(
            destroys("git reflog expire --expire=now --all"),
            Some(Destructive::DropReflog)
        );
        assert_eq!(
            destroys("git restore src/a.rs"),
            Some(Destructive::DiscardChanges)
        );
        assert_eq!(destroys("git restore --staged src/a.rs"), None);
        assert_eq!(
            destroys("git push --force origin main"),
            Some(Destructive::ForcePush)
        );
        assert_eq!(
            destroys("git push origin +main"),
            Some(Destructive::ForcePush)
        );
        assert_eq!(
            destroys("git push --force-with-lease origin main"),
            Some(Destructive::ForcePush)
        );
        assert_eq!(destroys("git push origin main"), None);
        assert_eq!(
            destroys("git branch -D topic"),
            Some(Destructive::DeleteBranch)
        );
        assert_eq!(destroys("git stash drop"), Some(Destructive::DropStash));
        assert_eq!(destroys("git commit -am x"), None);
    }
}
