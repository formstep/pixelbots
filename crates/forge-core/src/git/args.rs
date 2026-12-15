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
}

/// A command's arguments, read.
#[derive(Debug, Default)]
pub(super) struct Args<'a> {
    pub options: Vec<Given<'a>>,
    /// The words that aren't options or their values, in order.
    pub words: Vec<&'a str>,
    /// The first option Forge can't tell the meaning of, as given.
    pub unknown: Option<&'a str>,
}

impl Args<'_> {
    /// Whether the option with this long name is given and not negated.
    pub fn has(&self, long: &str) -> bool {
        self.options
            .iter()
            .any(|o| !o.negated && o.spec.long == long)
    }

    /// Whether the option with this short letter is given and not negated.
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
            out.options.extend(self.read(&[word]).options);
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
