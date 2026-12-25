//! Reading a git command's arguments against the options git lists for it
//! ([`super::options`]), the way git reads them: abbreviated long options,
//! clusters of short ones, values attached or in the next word. Every
//! check then looks options up by name instead of matching text.
//!
//! An option git doesn't list for the command, or an abbreviation that
//! could mean two, is unknown: Forge can't tell what it does, so the
//! command is asked about instead of allowed (spec §8.6).

use super::GitAction;

/// A git command bots may run, and every option git lists for it.
pub(super) struct Sub {
    pub name: &'static str,
    pub action: GitAction,
    pub positionals: Positionals,
    /// The options, written as `scripts/git_options.py` documents.
    pub options: &'static str,
}

/// What a command's words that aren't options are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Positionals {
    /// Revisions and pathspecs, which git resolves inside the repository.
    Pathspecs,
    /// Files git opens itself (`git apply p.diff`).
    Files,
    /// Folders git creates or works in (`git init sub`).
    Folders,
    /// Repositories, by name, URL or folder (`git fetch ../x`), and refs.
    Repositories,
}

/// How an option takes a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Takes {
    Nothing,
    /// Attached (`--opt=v`, `-ov`) or the next word.
    Value,
    /// Only attached: `--opt` alone has none.
    Attached,
}

/// What Forge makes of an option.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Kind {
    /// Refused, whatever the bot's rules.
    Refused(Refused),
    /// Its value is a file git opens itself, checked on disk.
    File,
    Allowed,
}

/// Why an option is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Refused {
    OtherFiles,
    RunsPrograms,
    Config,
    ForgeRefs,
    Unrecoverable,
}

/// One option git lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Spec {
    pub short: Option<char>,
    /// Empty for an option with only a short form.
    pub long: &'static str,
    pub takes: Takes,
    pub kind: Kind,
}

/// An option as given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Given<'a> {
    pub spec: Spec,
    /// `--no-<long>`.
    pub negated: bool,
    pub value: Option<&'a str>,
    /// As Forge shows it: `-x`, or the long name in full (`--exec`).
    pub shown: String,
    /// Read from an option's value that reads as an option (see
    /// [`Sub::read`]): git may well take it as the value.
    pub guessed: bool,
}

/// A command's arguments, read.
#[derive(Debug, Default)]
pub(super) struct Args<'a> {
    pub options: Vec<Given<'a>>,
    /// The words that aren't options or their values, in order.
    pub words: Vec<&'a str>,
    /// How many of them stand before the `--` that ends the options, if
    /// it's given.
    pub before_dashes: Option<usize>,
    /// The first option Forge can't tell the meaning of, as given.
    pub unknown: Option<&'a str>,
}

impl Args<'_> {
    /// Whether git takes the option with this long name as given: as git
    /// reads them, its last occurrence counts, so `--no-<long>` after it
    /// cancels it, and a guessed one doesn't count ([`Given::guessed`]).
    /// For the checks it relaxes; those it makes more careful use
    /// [`Self::may_have`].
    pub fn has(&self, long: &str) -> bool {
        self.options
            .iter()
            .rev()
            .find(|o| !o.guessed && o.spec.long == long)
            .is_some_and(|o| !o.negated)
    }

    /// Whether the option with this long name may be given: any occurrence
    /// not negated, guessed or not. For the checks it makes more careful,
    /// so neither a later `--no-<long>` nor a mistake in the table about
    /// what takes a value relaxes them.
    pub fn may_have(&self, long: &str) -> bool {
        self.options
            .iter()
            .any(|o| !o.negated && o.spec.long == long)
    }

    /// Whether the option with this short letter may be given, guessed or
    /// not: a short option can't be negated.
    pub fn has_short(&self, short: char) -> bool {
        self.options
            .iter()
            .any(|o| !o.negated && o.spec.short == Some(short))
    }

    /// The first option given that Forge refuses.
    pub fn refused(&self) -> Option<(Refused, &str)> {
        self.options.iter().find_map(|o| match o.spec.kind {
            Kind::Refused(why) => Some((why, o.shown.as_str())),
            Kind::File | Kind::Allowed => None,
        })
    }

    /// Every option given with a value, as shown and the value, for the
    /// checks that apply to any word.
    pub fn values(&self) -> impl Iterator<Item = (&str, &str)> {
        self.options
            .iter()
            .filter_map(|o| Some((o.shown.as_str(), o.value?)))
    }
}

impl Sub {
    /// The command called `name`, if bots may run it.
    pub fn find(name: &str) -> Option<&'static Self> {
        super::options::SUBCOMMANDS.iter().find(|s| s.name == name)
    }

    /// Every option it lists. A token that doesn't parse is a bug in the
    /// table, which a test reads whole; here it's left out, so the option
    /// is unknown and asked about.
    fn specs(&self) -> impl Iterator<Item = Spec> {
        self.options.split_whitespace().filter_map(Spec::parse)
    }

    /// Whether `-<n>` is a count (`git log -3`).
    fn counts(&self) -> bool {
        self.options.split_whitespace().any(|t| t == "#")
    }

    /// Read `args`, the words after the command's name.
    pub fn read<'a>(&self, args: &[&'a str]) -> Args<'a> {
        let mut out = Args::default();
        let mut taken = Vec::new();
        let mut words = args.iter().copied();
        while let Some(word) = words.next() {
            if word == "--" {
                out.before_dashes = Some(out.words.len());
                out.words.extend(words.by_ref());
                break;
            }
            let mut rest = words.by_ref().inspect(|w| taken.push(*w));
            if let Some(body) = word.strip_prefix("--") {
                self.read_long(word, body, &mut rest, &mut out);
            } else if let Some(body) = word.strip_prefix('-').filter(|b| !b.is_empty()) {
                self.read_short(word, body, &mut rest, &mut out);
            } else {
                out.words.push(word);
            }
        }
        // A value taken from the next word that reads as an option may be
        // one: git's help doesn't always say whether a value is optional
        // (`-U`, `--expand-tabs`), and a refused option, a file or a
        // destructive one must not hide behind such a mistake. It can't
        // make the command unknown: it may well be a value.
        for word in taken
            .into_iter()
            .filter(|w| w.len() > 1 && w.starts_with('-'))
        {
            let guessed = self.read(&[word]).options.into_iter();
            out.options
                .extend(guessed.map(|o| Given { guessed: true, ..o }));
        }
        out
    }

    fn read_long<'a>(
        &self,
        word: &'a str,
        body: &'a str,
        rest: &mut impl Iterator<Item = &'a str>,
        out: &mut Args<'a>,
    ) {
        let (name, attached) = match body.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (body, None),
        };
        let Some((spec, negated)) = self.long(name) else {
            out.unknown.get_or_insert(word);
            return;
        };
        let value = match (spec.takes, negated, attached) {
            // Refused whatever its value.
            (_, _, attached) if matches!(spec.kind, Kind::Refused(_)) => attached,
            (Takes::Nothing, _, Some(_)) | (_, true, Some(_)) => {
                // git refuses a value here; Forge can't say what it means.
                out.unknown.get_or_insert(word);
                return;
            }
            (Takes::Value, false, None) => rest.next(),
            (_, _, attached) => attached,
        };
        let prefix = if negated { "--no-" } else { "--" };
        out.options.push(Given {
            spec,
            negated,
            value,
            shown: format!("{prefix}{}", spec.long),
            guessed: false,
        });
    }

    fn read_short<'a>(
        &self,
        word: &'a str,
        body: &'a str,
        rest: &mut impl Iterator<Item = &'a str>,
        out: &mut Args<'a>,
    ) {
        for (at, letter) in body.char_indices() {
            let after = &body[at + letter.len_utf8()..];
            let Some(spec) = self.short(letter) else {
                if self.counts() && body[at..].bytes().all(|b| b.is_ascii_digit()) {
                    return;
                }
                // Read on as if it took no value, so a refused letter
                // after it is still seen.
                out.unknown.get_or_insert(word);
                continue;
            };
            let value = match spec.takes {
                Takes::Nothing => None,
                Takes::Value if after.is_empty() => rest.next(),
                Takes::Value | Takes::Attached => Some(after).filter(|v| !v.is_empty()),
            };
            out.options.push(Given {
                spec,
                negated: false,
                value,
                shown: format!("-{letter}"),
                guessed: false,
            });
            if spec.takes != Takes::Nothing {
                return;
            }
        }
    }

    /// The option `-<letter>`. The same letter can be listed more than
    /// once (by `git stash push` and `git stash show`): it must take its
    /// value the same way in each, and the most careful kind applies.
    fn short(&self, letter: char) -> Option<Spec> {
        merge(self.specs().filter(|s| s.short == Some(letter)))
    }

    /// The option `--<name>` and whether it's negated, by its full name or
    /// one only it starts with (git's abbreviations); `--no-<name>` negates
    /// an option unless git lists that name itself.
    fn long(&self, name: &str) -> Option<(Spec, bool)> {
        if name.is_empty() {
            return None;
        }
        let exact = |n: &str| merge(self.specs().filter(|s| s.long == n));
        if let Some(spec) = exact(name) {
            return Some((spec, false));
        }
        let unnegated = name.strip_prefix("no-");
        if let Some(spec) = unnegated.and_then(exact) {
            return Some((spec, true));
        }
        // An abbreviation: every option it could mean.
        let mut meant: Vec<(&'static str, bool)> = self
            .specs()
            .filter(|s| !s.long.is_empty() && s.long.starts_with(name))
            .map(|s| (s.long, false))
            .chain(
                unnegated
                    .into_iter()
                    .flat_map(|n| {
                        self.specs()
                            .filter(move |s| !s.long.is_empty() && s.long.starts_with(n))
                    })
                    .map(|s| (s.long, true)),
            )
            .collect();
        meant.sort_unstable();
        meant.dedup();
        let specs: Vec<Option<(Spec, bool)>> = meant
            .iter()
            .map(|(long, negated)| exact(long).map(|spec| (spec, *negated)))
            .collect();
        if let [Some(one)] = specs.as_slice() {
            return Some(*one);
        }
        // git refuses an ambiguous one; if it could mean an option Forge
        // refuses, it's refused, so no spelling lets that one through.
        specs
            .into_iter()
            .flatten()
            .find(|(spec, _)| matches!(spec.kind, Kind::Refused(_)))
    }
}

/// Specs listed for one option, as one: `None` when there are none or they
/// take a value differently.
fn merge(specs: impl Iterator<Item = Spec>) -> Option<Spec> {
    let mut merged: Option<Spec> = None;
    for spec in specs {
        merged = match merged {
            None => Some(spec),
            Some(had) if had.takes != spec.takes => return None,
            Some(had) => Some(Spec {
                kind: had.kind.min(spec.kind),
                long: if had.long.is_empty() {
                    spec.long
                } else {
                    had.long
                },
                ..had
            }),
        };
    }
    merged
}

impl Spec {
    /// Read one token of the table: `<short>|<long>`, then `=` or `?`,
    /// then `@` or `!` and a letter.
    pub fn parse(token: &'static str) -> Option<Self> {
        let (short, rest) = token.split_once('|')?;
        let mut letters = short.chars();
        let short = letters.next();
        if letters.next().is_some() {
            return None;
        }
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
            .unwrap_or(rest.len());
        let (long, mut tail) = rest.split_at(end);
        if short.is_none() && long.is_empty() {
            return None;
        }
        let takes = if let Some(t) = tail.strip_prefix('=') {
            tail = t;
            Takes::Value
        } else if let Some(t) = tail.strip_prefix('?') {
            tail = t;
            Takes::Attached
        } else {
            Takes::Nothing
        };
        let kind = match tail {
            "" => Kind::Allowed,
            "@" => Kind::File,
            "!o" => Kind::Refused(Refused::OtherFiles),
            "!p" => Kind::Refused(Refused::RunsPrograms),
            "!c" => Kind::Refused(Refused::Config),
            "!r" => Kind::Refused(Refused::ForgeRefs),
            "!u" => Kind::Refused(Refused::Unrecoverable),
            _ => return None,
        };
        Some(Self {
            short,
            long,
            takes,
            kind,
        })
    }
}

/// Whether a word names another repository by URL (`https://…`,
/// `host:path`) rather than a folder here.
pub(super) fn is_url(word: &str) -> bool {
    word.contains("://")
        || word
            .split_once(':')
            .is_some_and(|(host, _)| !host.is_empty() && !host.contains('/'))
}

#[cfg(test)]
mod tests {
    use crate::git::testing::*;
    use crate::git::*;

    /// git takes the last of an option and its `--no-` form; Forge reads
    /// it so for the checks it relaxes, and any occurrence for those it
    /// makes more careful. An option read from another's value counts
    /// only for those.
    #[test]
    fn the_last_occurrence_of_an_option_counts() {
        fn read<'a>(sub: &str, line: &'a str) -> args::Args<'a> {
            let words: Vec<&str> = line.split(' ').collect();
            args::Sub::find(sub).unwrap().read(&words)
        }
        let given = read("branch", "--list --no-list -D x");
        assert!(!given.has("list") && given.may_have("list"));
        let given = read("branch", "--no-list --list x*");
        assert!(given.has("list") && given.may_have("list"));
        let given = read("tag", "-m --list x");
        assert_eq!(given.words, ["x"]);
        assert!(!given.has("list") && given.may_have("list"), "guessed");
        let given = read("fetch", "-p --no-prune origin");
        assert!(!given.has("prune") && given.may_have("prune"));
    }

    #[test]
    fn every_option_git_lists_reads() {
        let mut names: Vec<&str> = options::SUBCOMMANDS.iter().map(|s| s.name).collect();
        let all = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all, "a command listed twice");
        for sub in options::SUBCOMMANDS {
            for token in sub.options.split_whitespace() {
                assert!(
                    token == "#" || args::Spec::parse(token).is_some(),
                    "git {}: `{token}`",
                    sub.name
                );
            }
        }
    }

    #[test]
    fn refuses_options_in_any_spelling() {
        let refused = |cmds: &[&str], why: fn(&GitRefusal) -> bool| {
            for cmd in cmds {
                assert!(git(cmd).as_ref().is_err_and(why), "{cmd}: {:?}", git(cmd));
            }
        };
        // A value attached in a cluster is checked like any other.
        refused(
            &[
                "git commit -qF../outside/secret",
                "git commit -qF/etc/hosts",
                "git commit -qt../tmpl",
                "git diff -RO../order",
            ],
            |e| matches!(e, GitRefusal::Outside(_)),
        );
        // Files git reads or writes that Forge can't check.
        refused(
            &[
                "git apply --unsafe-paths p.diff",
                "git apply --unsafe p.diff",
                "git hash-object -w --stdin-paths",
                "git hash-object -w --stdin-p",
                "git init --template=tmpl sub",
                "git init --temp=tmpl sub",
                "git clone --template=tmpl . sub",
                "git gc --expire-to=old",
                "git maintenance register",
                "git maintenance start",
                "git maintenance unregister",
                "git maintenance stop",
                // An abbreviation that could mean a refused option.
                "git log --out=x",
            ],
            |e| matches!(e, GitRefusal::OtherFiles(_)),
        );
        // `refs/forge/` by pattern or mirror.
        refused(
            &[
                "git push --prune . refs/heads/*:refs/*",
                "git push -f . refs/heads/*:refs/*",
                "git push origin refs/*:refs/*",
                "git push origin refs/*",
                "git push origin +refs/heads/*:refs/*",
                "git push --mirror origin",
                "git push --mirr origin",
                "git push --mirror .",
                "git remote add --mirr=fetch backup sub.git",
            ],
            |e| matches!(e, GitRefusal::ForgeRefs(_)),
        );
        refused(
            &[
                "git push . HEAD:main",
                "git push ./ main",
                "git push --repo=. main",
                // git pushes to its first word, whatever `--repo` says.
                "git push --repo=origin . main:x",
            ],
            |e| matches!(e, GitRefusal::PushToItself),
        );
        // Ignored files a snapshot can't save.
        refused(
            &[
                "git clean -f -e !.env",
                "git clean -f --exclude=!.env",
                "git clean -f --excl=x",
                "git clean -fe!.env",
            ],
            |e| matches!(e, GitRefusal::Unrecoverable(_)),
        );
        // A shallow repository loses the history behind its cut, snapshots
        // and all; `--unshallow` only adds history.
        refused(
            &[
                "git fetch --depth=1",
                "git fetch --depth 1 origin",
                "git fetch --dep=1",
                "git fetch --deepen=1",
                "git fetch --shallow-since=2020-01-01",
                "git fetch --shallow-exclude=v1",
                "git fetch --update-shallow origin",
                "git pull --depth=1",
                "git pull --deepen 1 origin main",
                "git pull --shallow-since=2020-01-01",
                "git pull --shallow-exclude=v1",
                "git pull --update-shallow",
                "git submodule update --depth 1",
            ],
            |e| matches!(e, GitRefusal::Unrecoverable(_)),
        );
        git("git fetch --unshallow origin").unwrap();
        // A browser or an info reader.
        refused(&["git help -w commit", "git help --web commit"], |e| {
            matches!(e, GitRefusal::RunsPrograms(_))
        });
    }

    #[test]
    fn every_option_the_table_refuses_is_refused_in_every_form() {
        for sub in options::SUBCOMMANDS {
            for spec in sub.options.split_whitespace().filter_map(args::Spec::parse) {
                let args::Kind::Refused(why) = spec.kind else {
                    continue;
                };
                let short = spec.short.map(|s| format!("-{s}"));
                let long = (!spec.long.is_empty()).then(|| format!("--{}", spec.long));
                let forms = short
                    .iter()
                    .flat_map(|s| {
                        [
                            s.clone(),
                            format!("{s}x"),
                            format!("{s} x"),
                            format!("-q{}", &s[1..]),
                        ]
                    })
                    .chain(
                        long.iter()
                            .flat_map(|l| [l.clone(), format!("{l}=x"), format!("{l} x")]),
                    );
                for form in forms {
                    let cmd = format!("git {} {form}", sub.name);
                    let refused = git(&cmd);
                    let right = match (why, &refused) {
                        (args::Refused::OtherFiles, Err(GitRefusal::OtherFiles(_)))
                        | (args::Refused::RunsPrograms, Err(GitRefusal::RunsPrograms(_)))
                        | (args::Refused::Config, Err(GitRefusal::Config))
                        | (args::Refused::ForgeRefs, Err(GitRefusal::ForgeRefs(_)))
                        | (args::Refused::Unrecoverable, Err(GitRefusal::Unrecoverable(_))) => true,
                        // `-q` doesn't mean quiet everywhere.
                        _ => form.starts_with("-q") && refused.is_err(),
                    };
                    assert!(right, "{cmd}: {refused:?}");
                }
            }
        }
    }

    #[test]
    fn an_option_forge_doesnt_know_is_named() {
        let unknown = |cmd: &str| git(cmd).expect(cmd).unknown;
        for (cmd, option) in [
            ("git commit --frobnicate", "--frobnicate"),
            ("git status --no-such-thing", "--no-such-thing"),
            ("git commit -qQ", "-qQ"),
            // Could mean `--all`, `--amend` or `--author`.
            ("git commit --a", "--a"),
            // A value git refuses for an option that takes none.
            ("git commit --amend=x", "--amend=x"),
        ] {
            assert_eq!(unknown(cmd).as_deref(), Some(option), "{cmd}");
        }
        for cmd in [
            "git commit -am fix",
            "git commit --amend --no-edit",
            "git commit --no-verify -m x",
            "git log --oneline -3",
            "git log -n 3 --format=%h",
            "git push -u origin main",
            "git status -sb",
            "git diff --stat HEAD~1",
            "git tag -l -n3",
            "git checkout -b topic",
            "git stash push -m wip",
        ] {
            assert_eq!(unknown(cmd), None, "{cmd}");
        }
    }

    #[test]
    fn abbreviated_options_count_for_the_safety_net() {
        for (cmd, kind) in [
            ("git reset --har", Destructive::ResetHard),
            ("git reset --ha HEAD~1", Destructive::ResetHard),
            ("git switch --discard main", Destructive::DiscardChanges),
            ("git clean --forc", Destructive::Clean),
            (
                "git restore --staged --work src/a.rs",
                Destructive::DiscardChanges,
            ),
            ("git push --forc origin main", Destructive::ForcePush),
            ("git push --force-with origin main", Destructive::ForcePush),
            ("git branch --del --forc topic", Destructive::DeleteBranch),
            // An option Forge doesn't know may be the one that loses work.
            ("git reset --frobnicate", Destructive::ResetHard),
            ("git switch --frobnicate main", Destructive::DiscardChanges),
        ] {
            assert_eq!(destroys(cmd), Some(kind), "{cmd}");
        }
        assert_eq!(destroys("git reset --soft HEAD~1"), None);
        assert_eq!(destroys("git restore --staged src/a.rs"), None);
    }

    /// Everyday git, as bots and people type it: none of it asks for want of
    /// knowing an option.
    const EVERYDAY: &[&str] = &[
        "git status",
        "git status -s",
        "git status -sb",
        "git status --short --branch",
        "git status --porcelain",
        "git status --porcelain=v1 -z",
        "git log",
        "git log --oneline",
        "git log --oneline -10",
        "git log -n 5",
        "git log --graph --oneline --all --decorate",
        "git log -p -1",
        "git log --stat",
        "git log --author=dev --since=2.weeks",
        "git log --format=%H%x09%s",
        "git log --pretty=format:%h",
        "git log -S needle",
        "git log -G regex",
        "git log --follow -- src/a.rs",
        "git log main..HEAD",
        "git log --name-only --no-merges",
        "git log --name-status",
        "git log -1 --format=%cd --date=iso",
        "git log --oneline -3 -- api/src/orders/",
        "git diff",
        "git diff --cached",
        "git diff --staged",
        "git diff --stat",
        "git diff --name-only",
        "git diff HEAD~1",
        "git diff main...HEAD",
        "git diff -U0",
        "git diff --word-diff",
        "git diff --color=never",
        "git diff --check",
        "git diff --merge-base main",
        "git diff -- src/",
        "git diff --numstat",
        "git diff --name-status HEAD",
        "git show",
        "git show HEAD",
        "git show --stat HEAD",
        "git show HEAD:src/a.rs",
        "git show --name-only HEAD~2",
        "git show -s --format=%B",
        "git add .",
        "git add -A",
        "git add -u",
        "git add --all",
        "git add src/a.rs",
        "git commit -m fix",
        "git commit -am fix",
        "git commit -qam change",
        "git commit --amend --no-edit",
        "git commit --amend -m fix",
        "git commit -m title -m body",
        "git commit --allow-empty -m empty",
        "git commit --fixup HEAD",
        "git commit -s -m signed",
        "git checkout main",
        "git checkout -b topic",
        "git checkout -B topic",
        "git checkout -- src/a.rs",
        "git checkout HEAD~1 -- src/a.rs",
        "git switch main",
        "git switch -c topic",
        "git switch -",
        "git restore src/a.rs",
        "git restore --staged src/a.rs",
        "git restore --source=HEAD~1 src/a.rs",
        "git reset",
        "git reset HEAD src/a.rs",
        "git reset --soft HEAD~1",
        "git reset --hard HEAD",
        "git reset --mixed",
        "git rm src/a.rs",
        "git rm --cached src/a.rs",
        "git rm -r dir",
        "git mv a.rs b.rs",
        "git merge topic",
        "git merge --no-ff topic",
        "git merge --abort",
        "git merge --squash topic",
        "git merge -m merge topic",
        "git rebase main",
        "git rebase --continue",
        "git rebase --abort",
        "git rebase --onto main a b",
        "git cherry-pick abc123",
        "git cherry-pick --continue",
        "git cherry-pick -x abc123",
        "git cherry-pick --no-commit abc123",
        "git revert abc123",
        "git revert --no-edit abc123",
        "git stash",
        "git stash -u",
        "git stash push -m wip",
        "git stash list",
        "git stash pop",
        "git stash apply",
        "git stash show -p",
        "git stash drop stash@{1}",
        "git branch",
        "git branch -a",
        "git branch -vv",
        "git branch -d topic",
        "git branch -D topic",
        "git branch -m old new",
        "git branch --show-current",
        "git branch --merged",
        "git tag",
        "git tag v1",
        "git tag -a v1 -m release",
        "git tag -l",
        "git tag -d v1",
        "git fetch",
        "git fetch origin",
        "git fetch --all",
        "git fetch --prune",
        "git fetch origin main",
        "git fetch --tags",
        "git pull",
        "git pull --rebase",
        "git pull --ff-only",
        "git pull origin main",
        "git push",
        "git push origin main",
        "git push -u origin topic",
        "git push --force-with-lease",
        "git push --tags",
        "git push origin --delete topic",
        "git push -f -o ci.skip origin main",
        "git blame src/a.rs",
        "git blame -L 10,20 src/a.rs",
        "git grep needle",
        "git grep -n needle",
        "git grep -i needle -- src/",
        "git ls-files",
        "git ls-files --others --exclude-standard",
        "git ls-files -m",
        "git rev-parse HEAD",
        "git rev-parse --abbrev-ref HEAD",
        "git rev-parse --show-toplevel",
        "git rev-parse --short HEAD",
        "git worktree list",
        "git worktree add wt -b topic",
        "git remote -v",
        "git remote add origin https://example.com/x.git",
        "git remote show origin",
        "git clean -fd",
        "git clean -n",
        "git describe --tags",
        "git describe --always --dirty",
        "git shortlog -sn",
        "git apply p.diff",
        "git apply --check p.diff",
        "git apply --3way p.diff",
        "git am p.mbox",
        "git format-patch -1 HEAD",
        "git bisect start",
        "git bisect good",
        "git bisect bad",
        "git bisect reset",
        "git init",
        "git init -b main",
        "git clone https://example.com/x.git",
        "git clone --depth 1 https://example.com/x.git",
        "git cat-file -p HEAD",
        "git cat-file -t abc123",
        "git reflog",
        "git reflog show main",
        "git merge-base main HEAD",
        "git rev-list --count HEAD",
        "git submodule update --init --recursive",
        "git sparse-checkout list",
        "git count-objects -v",
        "git check-ignore -v src/a.rs",
        "git notes list",
        "git version",
    ];

    #[test]
    fn everyday_git_is_known() {
        let asked: Vec<String> = EVERYDAY
            .iter()
            .filter_map(|cmd| match git(cmd) {
                Err(e) => Some(format!("{cmd}: {e}")),
                Ok(read) => read.unknown.map(|o| format!("{cmd}: {o}")),
            })
            .collect();
        assert!(asked.is_empty(), "{asked:#?}");
    }

    #[test]
    fn a_refused_option_never_hides_behind_a_value() {
        // If the table is wrong that the option before takes the next word,
        // the refused one is still seen.
        for cmd in [
            "git log --expand-tabs --output=x.txt",
            "git diff -U --output=x.txt",
            "git commit -m --pathspec-from-file=/etc/x",
            "git rebase -s --exec=make main",
        ] {
            assert!(git(cmd).is_err(), "{cmd}: {:?}", git(cmd));
        }
        assert_eq!(
            destroys("git reset -q --pathspec-from-file - --hard"),
            Some(Destructive::ResetHard)
        );
    }
}
