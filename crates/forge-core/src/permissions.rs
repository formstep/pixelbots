//! Permission rules and how they combine (spec §8).
//!
//! Allows add up across team rules, personal grants and run grants; then
//! ceilings apply: a factory policy's `ask` caps an allow at asking; a
//! `never` from anywhere (factory policy, the bot, a grant) always wins;
//! anything not covered is `ask`. Approving a run never adds a permission.

use crate::command::{CommandLine, ParseError, RedirectKind, parse, quote};
use crate::git::{self, GitAction};
use crate::run::FileOp;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Always,
    #[default]
    Ask,
    Never,
}

str_enum!(
    /// Where a rule came from. Used for display and audit; precedence is the
    /// same for all sources except that `never` always wins.
    RuleSource {
        /// `policies/` in the factory repo.
        FactoryPolicy => "factory_policy",
        /// `bots/<id>/bot.toml` (team rule).
        Bot => "bot",
        /// Your grant on this Mac (`local.toml`).
        PersonalGrant => "personal_grant",
        /// A grant for one run.
        RunGrant => "run_grant",
    }
);

impl RuleSource {
    /// Where a rule comes from, for messages.
    pub fn place(self) -> &'static str {
        match self {
            Self::FactoryPolicy => "a factory policy",
            Self::Bot => "the bot's bot.toml",
            Self::PersonalGrant => "your grants on this Mac",
            Self::RunGrant => "this run's grants",
        }
    }
}

/// A command rule: exact words, or a prefix ending in `…` (or `...`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandRule {
    pub words: Vec<String>,
    pub prefix: bool,
    pub mode: Mode,
    pub source: RuleSource,
    /// The rule as written, for display.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RuleError {
    #[error("rule `{0}` is empty")]
    Empty(String),
    #[error("rule `{0}` must be one command, without operators or redirects")]
    NotSingle(String),
    #[error("rule `{0}`: `…` may only be the last word")]
    MisplacedEllipsis(String),
    #[error("rule `{rule}`: {reason}")]
    Parse { rule: String, reason: ParseError },
}

fn is_ellipsis(w: &str) -> bool {
    w == "…" || w == "..."
}

impl CommandRule {
    pub fn parse(text: &str, mode: Mode, source: RuleSource) -> Result<Self, RuleError> {
        let line = match parse(text) {
            Ok(line) => line,
            Err(ParseError::Empty) => return Err(RuleError::Empty(text.to_string())),
            Err(reason) => {
                return Err(RuleError::Parse {
                    rule: text.to_string(),
                    reason,
                });
            }
        };
        let [segment] = line.segments.as_slice() else {
            return Err(RuleError::NotSingle(text.to_string()));
        };
        if !segment.redirects.is_empty() {
            return Err(RuleError::NotSingle(text.to_string()));
        }
        let mut words = segment.argv.clone();
        let prefix = words.last().is_some_and(|w| is_ellipsis(w));
        if prefix {
            words.pop();
        }
        if words.iter().any(|w| is_ellipsis(w)) {
            return Err(RuleError::MisplacedEllipsis(text.to_string()));
        }
        if words.is_empty() {
            return Err(RuleError::Empty(text.to_string()));
        }
        Ok(Self {
            words,
            prefix,
            mode,
            source,
            text: text.to_string(),
        })
    }

    /// Whether the rule covers `argv`. An `always` covers exactly its
    /// words; a `never` or a factory policy's `ask` also covers its program
    /// by any path or case (`/bin/rm`, `RM`: one program on a Mac's disk),
    /// so a rule that holds a bot back can't be stepped around.
    pub fn matches(&self, argv: &[String]) -> bool {
        let n = self.words.len();
        if argv.len() < n || (!self.prefix && argv.len() != n) {
            return false;
        }
        let restricts = self.mode == Mode::Never
            || (self.mode == Mode::Ask && self.source == RuleSource::FactoryPolicy);
        let program = if restricts {
            same_program(&argv[0], &self.words[0])
        } else {
            argv[0] == self.words[0]
        };
        program && argv[1..n] == self.words[1..]
    }
}

/// Whether two program words name the same program: the same file name,
/// in any case.
pub fn same_program(a: &str, b: &str) -> bool {
    program_name(a).eq_ignore_ascii_case(program_name(b))
}

/// A program word's file name: `rm` for `/bin/rm`.
pub fn program_name(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

str_enum!(
    /// How a call is decided.
    Verdict {
        Allow => "allow",
        Ask => "ask",
        Deny => "deny",
    }
);

/// What a call needs permission for (spec §8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "&'static str", try_from = "String")]
pub enum Capability {
    /// The command rules, for each command in the line.
    Command,
    /// `[permissions.files]`, for one file action.
    Files(FileOp),
}

impl Capability {
    /// `command`, or `files.` and the action: `files.write`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Command => "command",
            Self::Files(FileOp::Read) => "files.read",
            Self::Files(FileOp::Write) => "files.write",
            Self::Files(FileOp::Delete) => "files.delete",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "command" => Some(Self::Command),
            _ => FileOp::parse(text.strip_prefix("files.")?).map(Self::Files),
        }
    }
}

impl From<Capability> for &'static str {
    fn from(c: Capability) -> Self {
        c.as_str()
    }
}

impl TryFrom<String> for Capability {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        Self::parse(&text).ok_or_else(|| format!("not a capability: {text:?}"))
    }
}

/// Who decided a call: a rule, from where, or you, answering it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "&'static str", try_from = "String")]
pub enum DecidedBy {
    Rule(RuleSource),
    You,
}

impl DecidedBy {
    /// Where the rule came from (`bot`, `factory_policy`, …), or `you`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rule(source) => source.as_str(),
            Self::You => "you",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "you" => Some(Self::You),
            _ => RuleSource::parse(text).map(Self::Rule),
        }
    }
}

impl From<DecidedBy> for &'static str {
    fn from(d: DecidedBy) -> Self {
        d.as_str()
    }
}

impl TryFrom<String> for DecidedBy {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        Self::parse(&text).ok_or_else(|| format!("not who decides: {text:?}"))
    }
}

/// The decision for one command inside a command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SegmentDecision {
    pub argv: Vec<String>,
    pub verdict: Verdict,
    /// The rule that decided it, if any.
    pub rule: Option<String>,
    /// Where that rule came from.
    pub source: Option<RuleSource>,
    /// Why it can never run, whatever the rules (a refused git form).
    pub refused: Option<String>,
}

/// The decision for a redirect: a file Forge opens for a command (`< in`,
/// `> out`), decided by the bot's file rules like the file tools.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedirectDecision {
    pub op: FileOp,
    /// The file as written.
    pub target: String,
    pub verdict: Verdict,
    /// Where the deciding rule came from.
    pub source: Option<RuleSource>,
}

impl RedirectDecision {
    /// How the redirect reads, e.g. `> out.txt`.
    pub fn shown(&self) -> String {
        let arrow = if self.op == FileOp::Read { "<" } else { ">" };
        format!("{arrow} {}", self.target)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandDecision {
    /// `Deny` if any command or redirect is denied, else `Ask` if any needs
    /// asking, else `Allow`.
    pub verdict: Verdict,
    pub segments: Vec<SegmentDecision>,
    pub redirects: Vec<RedirectDecision>,
}

/// Combine the rules that apply to one thing.
///
/// A `never` from anywhere wins; otherwise an `always` from a team rule or a
/// grant allows it, unless a factory policy caps it at `ask`; otherwise ask.
/// Returns the verdict and the index of the rule that decided it.
fn combine(rules: &[(Mode, RuleSource)]) -> (Verdict, Option<usize>) {
    let find =
        |pred: &dyn Fn(Mode, RuleSource) -> bool| rules.iter().position(|&(m, s)| pred(m, s));
    if let Some(i) = find(&|m, _| m == Mode::Never) {
        return (Verdict::Deny, Some(i));
    }
    let allowed = find(&|m, s| m == Mode::Always && s != RuleSource::FactoryPolicy);
    let capped = find(&|m, s| m == Mode::Ask && s == RuleSource::FactoryPolicy);
    match (allowed, capped) {
        (Some(_), Some(cap)) => (Verdict::Ask, Some(cap)),
        (Some(allow), None) => (Verdict::Allow, Some(allow)),
        (None, _) => (Verdict::Ask, find(&|_, _| true)),
    }
}

/// A command line is denied if any command or redirect is, asked about if
/// any needs asking, and allowed otherwise.
fn overall(segments: Vec<SegmentDecision>, redirects: Vec<RedirectDecision>) -> CommandDecision {
    let verdicts = || {
        segments
            .iter()
            .map(|s| s.verdict)
            .chain(redirects.iter().map(|r| r.verdict))
    };
    let verdict = if verdicts().any(|v| v == Verdict::Deny) {
        Verdict::Deny
    } else if verdicts().any(|v| v == Verdict::Ask) {
        Verdict::Ask
    } else {
        Verdict::Allow
    };
    CommandDecision {
        verdict,
        segments,
        redirects,
    }
}

/// The rule an `always` answer to an ask suggests (spec §8.4).
///
/// The program and up to two subcommand words, then `…` if more follows:
/// `npx playwright test web/a.spec.ts` becomes `npx playwright test …`.
/// Without a subcommand word the rule is the exact command, so `rm -rf
/// target` never covers `rm -rf other`. `None` if no rule can say it: a
/// word holding `…` would read as "anything" in a rule.
pub fn suggest_rule(argv: &[String]) -> Option<String> {
    if argv.iter().any(|w| w.contains('…')) {
        return None;
    }
    let (program, rest) = argv.split_first()?;
    let subcommands = rest.iter().take(2).take_while(|w| is_subcommand(w)).count();
    let text = if subcommands == 0 || subcommands == rest.len() {
        argv.iter().map(|w| quote(w)).collect::<Vec<_>>().join(" ")
    } else {
        let mut words: Vec<String> = std::iter::once(program)
            .chain(&rest[..subcommands])
            .map(|w| quote(w))
            .collect();
        words.push("…".into());
        words.join(" ")
    };
    let rule = CommandRule::parse(&text, Mode::Always, RuleSource::RunGrant).ok()?;
    rule.matches(argv).then_some(text)
}

/// A word that names a subcommand, like `test` or `run-script`, not an
/// option, a path or a value.
fn is_subcommand(word: &str) -> bool {
    word.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// A permission given beyond the team rules: on this Mac (a personal
/// grant, in `local.toml`) or for one run (a run grant).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Grant {
    Command { rule: String, mode: Mode },
    Files { op: FileOp, mode: Mode },
}

impl Grant {
    /// The grant as a rule from `source`; a command grant must be a valid rule.
    pub fn to_rules(&self, source: RuleSource) -> Result<RuleSet, RuleError> {
        Ok(match self {
            Self::Command { rule, mode } => RuleSet {
                commands: vec![CommandRule::parse(rule, *mode, source)?],
                ..RuleSet::default()
            },
            Self::Files { op, mode } => RuleSet {
                files: vec![FileRule {
                    op: *op,
                    mode: *mode,
                    source,
                }],
                ..RuleSet::default()
            },
        })
    }
}

/// A rule for one kind of file access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileRule {
    pub op: FileOp,
    pub mode: Mode,
    pub source: RuleSource,
}

/// The decision for a file access, and where it came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileDecision {
    pub verdict: Verdict,
    pub source: Option<RuleSource>,
}

/// A rule for one kind of git action (`git = { read, write, push }`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GitRule {
    pub action: GitAction,
    pub mode: Mode,
    pub source: RuleSource,
}

/// Every rule in force for one bot in one run (spec §8.3, §8.5): its team
/// rules, your personal grants for it, the run's grants and the factory's
/// policies.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuleSet {
    pub commands: Vec<CommandRule>,
    pub files: Vec<FileRule>,
    pub git: Vec<GitRule>,
    /// Whether git hooks may run (`git.hooks`); off unless `always`.
    pub hooks: Vec<(Mode, RuleSource)>,
}

/// Whether a bot's git commands run the repo's hooks (`git.hooks`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hooks {
    Run,
    /// Hooks point at nothing: the default.
    Off,
}

impl RuleSet {
    /// Decide a command line. A git command is checked for the forms Forge
    /// refuses (spec §8.6), then decided by its command rules and the
    /// bot's rule for its git action together: allows add up and a `never`
    /// wins, as everywhere. A git option Forge doesn't know is asked about
    /// unless a command rule allows it.
    pub fn decide_command(&self, line: &CommandLine) -> CommandDecision {
        let segments = line
            .segments
            .iter()
            .map(|seg| {
                let argv = seg.argv.clone();
                let mut modes: Vec<(Mode, RuleSource, String)> = self
                    .commands
                    .iter()
                    .filter(|r| r.matches(&seg.argv))
                    .map(|r| (r.mode, r.source, r.text.clone()))
                    .collect();
                if git::is_git(&seg.argv) {
                    match git::classify(&seg.argv) {
                        Err(why) => {
                            return SegmentDecision {
                                argv,
                                verdict: Verdict::Deny,
                                rule: None,
                                source: None,
                                refused: Some(why.to_string()),
                            };
                        }
                        // With an option Forge doesn't know, the bot's git
                        // rule can't allow it: only a command rule can.
                        Ok(cmd) => modes.extend(
                            self.git
                                .iter()
                                .filter(|r| r.action == cmd.action)
                                .filter(|r| cmd.unknown.is_none() || r.mode != Mode::Always)
                                .map(|r| (r.mode, r.source, format!("git.{}", r.action))),
                        ),
                    }
                }
                let pairs: Vec<(Mode, RuleSource)> = modes.iter().map(|m| (m.0, m.1)).collect();
                let (verdict, by) = combine(&pairs);
                SegmentDecision {
                    argv,
                    verdict,
                    rule: by.map(|i| modes[i].2.clone()),
                    source: by.map(|i| modes[i].1),
                    refused: None,
                }
            })
            .collect();
        overall(segments, self.decide_redirects(line))
    }

    /// The line's redirects, each decided by the file rules: `<` reads,
    /// `>` and `>>` (of either stream) write. `2>&1` opens no file.
    pub fn decide_redirects(&self, line: &CommandLine) -> Vec<RedirectDecision> {
        line.segments
            .iter()
            .flat_map(|seg| &seg.redirects)
            .filter_map(|r| {
                let op = match r.kind {
                    RedirectKind::In => FileOp::Read,
                    RedirectKind::Out
                    | RedirectKind::Append
                    | RedirectKind::Err
                    | RedirectKind::ErrAppend => FileOp::Write,
                    RedirectKind::ErrToOut => return None,
                };
                let decided = self.decide_file(op);
                Some(RedirectDecision {
                    op,
                    target: r.target.clone(),
                    verdict: decided.verdict,
                    source: decided.source,
                })
            })
            .collect()
    }

    /// Whether git hooks may run for this bot: only when `always`.
    pub fn hooks(&self) -> Hooks {
        if combine(&self.hooks).0 == Verdict::Allow {
            Hooks::Run
        } else {
            Hooks::Off
        }
    }

    pub fn decide_file(&self, op: FileOp) -> FileDecision {
        let matching: Vec<&FileRule> = self.files.iter().filter(|r| r.op == op).collect();
        let modes: Vec<(Mode, RuleSource)> = matching.iter().map(|r| (r.mode, r.source)).collect();
        let (verdict, by) = combine(&modes);
        FileDecision {
            verdict,
            source: by.map(|i| matching[i].source),
        }
    }

    /// Whether a factory policy asks each time for this command, so no
    /// grant can let it through.
    pub fn capped_command(&self, argv: &[String]) -> bool {
        self.commands.iter().any(|r| {
            r.source == RuleSource::FactoryPolicy && r.mode == Mode::Ask && r.matches(argv)
        })
    }

    /// Whether a factory policy asks each time for this file action.
    pub fn capped_file(&self, op: FileOp) -> bool {
        self.files
            .iter()
            .any(|r| r.source == RuleSource::FactoryPolicy && r.mode == Mode::Ask && r.op == op)
    }

    /// Whether a file access is never allowed, so its tool isn't offered.
    pub fn never_files(&self, op: FileOp) -> bool {
        self.decide_file(op).verdict == Verdict::Deny
    }

    pub fn extend(&mut self, other: Self) {
        self.commands.extend(other.commands);
        self.files.extend(other.files);
        self.git.extend(other.git);
        self.hooks.extend(other.hooks);
    }

    /// Rules from grants. One that doesn't parse is an error, never left
    /// out: a dropped `never` would allow what it forbids.
    pub fn from_grants<'g>(
        grants: impl IntoIterator<Item = &'g Grant>,
        source: RuleSource,
    ) -> Result<Self, RuleError> {
        let mut set = Self::default();
        for g in grants {
            set.extend(g.to_rules(source)?);
        }
        Ok(set)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capabilities_and_deciders_read_back_as_written_and_nothing_else_reads() {
        let capabilities = [Capability::Command]
            .into_iter()
            .chain(FileOp::ALL.iter().map(|op| Capability::Files(*op)));
        for c in capabilities {
            assert_eq!(Capability::parse(c.as_str()), Some(c));
        }
        let deciders = [DecidedBy::You]
            .into_iter()
            .chain(RuleSource::ALL.iter().map(|s| DecidedBy::Rule(*s)));
        for d in deciders {
            assert_eq!(DecidedBy::parse(d.as_str()), Some(d));
        }
        for not in ["", "files", "files.", "files.run", "Command", "commands"] {
            assert_eq!(Capability::parse(not), None, "{not}");
        }
        for not in ["", "You", "me", "policy"] {
            assert_eq!(DecidedBy::parse(not), None, "{not}");
        }
        serde_json::from_str::<Capability>(r#""files.chmod""#).expect_err("refused");
        serde_json::from_str::<DecidedBy>(r#""someone""#).expect_err("refused");
    }

    fn rule(text: &str, mode: Mode) -> CommandRule {
        CommandRule::parse(text, mode, RuleSource::Bot).unwrap()
    }

    /// Decide through the path forged uses: a rule set with only these
    /// command rules.
    fn decide_line(cmd: &str, rules: &[CommandRule]) -> CommandDecision {
        let set = RuleSet {
            commands: rules.to_vec(),
            ..RuleSet::default()
        };
        set.decide_command(&parse(cmd).unwrap())
    }

    fn decide(cmd: &str, rules: &[CommandRule]) -> Verdict {
        decide_line(cmd, rules).verdict
    }

    #[test]
    fn exact_and_prefix_rules() {
        let rules = [
            rule("cargo test", Mode::Always),
            rule("npx playwright test …", Mode::Always),
        ];
        assert_eq!(decide("cargo test", &rules), Verdict::Allow);
        assert_eq!(decide("cargo test --test orders", &rules), Verdict::Ask);
        assert_eq!(
            decide("npx playwright test web/tests/orders.spec.ts", &rules),
            Verdict::Allow
        );
        assert_eq!(decide("npx playwright show-report", &rules), Verdict::Ask);
    }

    #[test]
    fn every_part_of_a_chain_must_be_allowed() {
        let rules = [rule("npm test", Mode::Always)];
        let d = decide_line("npm test && rm -rf x", &rules);
        assert_eq!(d.verdict, Verdict::Ask);
        assert_eq!(d.segments[0].verdict, Verdict::Allow);
        assert_eq!(d.segments[1].verdict, Verdict::Ask);
    }

    #[test]
    fn never_always_wins() {
        let rules = [
            rule("git …", Mode::Always),
            CommandRule::parse("git push --force …", Mode::Never, RuleSource::FactoryPolicy)
                .unwrap(),
            CommandRule::parse(
                "git push --force …",
                Mode::Always,
                RuleSource::PersonalGrant,
            )
            .unwrap(),
        ];
        assert_eq!(decide("git status", &rules), Verdict::Allow);
        let d = decide_line("git push --force origin main", &rules);
        assert_eq!(d.verdict, Verdict::Deny);
        assert_eq!(d.segments[0].rule.as_deref(), Some("git push --force …"));
        assert_eq!(d.segments[0].source, Some(RuleSource::FactoryPolicy));
    }

    #[test]
    fn grants_add_up() {
        let rules = [
            rule("cargo test …", Mode::Ask),
            CommandRule::parse("cargo test …", Mode::Always, RuleSource::RunGrant).unwrap(),
        ];
        assert_eq!(decide("cargo test --test orders", &rules), Verdict::Allow);
    }

    #[test]
    fn three_dots_also_mean_prefix() {
        let r = rule("cargo ...", Mode::Always);
        assert!(r.prefix);
        assert_eq!(r.words, vec!["cargo"]);
    }

    #[test]
    fn bad_rules_are_rejected() {
        assert!(matches!(
            CommandRule::parse("", Mode::Always, RuleSource::Bot),
            Err(RuleError::Empty(_))
        ));
        assert!(matches!(
            CommandRule::parse("…", Mode::Always, RuleSource::Bot),
            Err(RuleError::Empty(_))
        ));
        assert!(matches!(
            CommandRule::parse("a && b", Mode::Always, RuleSource::Bot),
            Err(RuleError::NotSingle(_))
        ));
        assert!(matches!(
            CommandRule::parse("cargo test > x", Mode::Always, RuleSource::Bot),
            Err(RuleError::NotSingle(_))
        ));
        assert!(matches!(
            CommandRule::parse("cargo … test", Mode::Always, RuleSource::Bot),
            Err(RuleError::MisplacedEllipsis(_))
        ));
        assert!(matches!(
            CommandRule::parse("echo $HOME", Mode::Always, RuleSource::Bot),
            Err(RuleError::Parse { .. })
        ));
    }

    fn sourced(text: &str, mode: Mode, source: RuleSource) -> CommandRule {
        CommandRule::parse(text, mode, source).unwrap()
    }

    #[test]
    fn combine_modes() {
        use RuleSource::{Bot, FactoryPolicy, PersonalGrant, RunGrant};
        assert_eq!(combine(&[]), (Verdict::Ask, None));
        assert_eq!(
            combine(&[(Mode::Ask, Bot), (Mode::Always, RunGrant)]),
            (Verdict::Allow, Some(1))
        );
        assert_eq!(
            combine(&[(Mode::Always, PersonalGrant), (Mode::Never, Bot)]),
            (Verdict::Deny, Some(1))
        );
        // A policy's `always` allows nothing: policies only cap.
        assert_eq!(
            combine(&[(Mode::Always, FactoryPolicy)]),
            (Verdict::Ask, Some(0))
        );
    }

    #[test]
    fn a_policy_ask_caps_every_allow() {
        for allow in [
            RuleSource::Bot,
            RuleSource::PersonalGrant,
            RuleSource::RunGrant,
        ] {
            let rules = [
                sourced("curl …", Mode::Always, allow),
                sourced("curl …", Mode::Ask, RuleSource::FactoryPolicy),
            ];
            let d = decide_line("curl https://example.com", &rules);
            assert_eq!(d.verdict, Verdict::Ask, "{allow:?}");
            assert_eq!(d.segments[0].rule.as_deref(), Some("curl …"));
        }
    }

    fn git_rules(read: Mode, write: Mode, push: Mode) -> RuleSet {
        RuleSet {
            git: [
                (GitAction::Read, read),
                (GitAction::Write, write),
                (GitAction::Push, push),
            ]
            .into_iter()
            .map(|(action, mode)| GitRule {
                action,
                mode,
                source: RuleSource::Bot,
            })
            .collect(),
            ..RuleSet::default()
        }
    }

    #[test]
    fn git_is_decided_by_its_action_and_its_refused_forms_never_run() {
        let rules = git_rules(Mode::Always, Mode::Always, Mode::Ask);
        let verdict = |cmd: &str| rules.decide_command(&parse(cmd).unwrap());
        assert_eq!(verdict("git status").verdict, Verdict::Allow);
        assert_eq!(verdict("git commit -m fix").verdict, Verdict::Allow);
        let push = verdict("git push origin main");
        assert_eq!(
            (push.verdict, push.segments[0].rule.as_deref()),
            (Verdict::Ask, Some("git.push"))
        );
        for refused in [
            "git config user.name x",
            "git -c core.hooksPath=x commit",
            "git co main",
            "git rebase --exec make main",
            "git filter-branch --tree-filter x",
            "git status && git config a b",
        ] {
            let d = verdict(refused);
            assert_eq!(d.verdict, Verdict::Deny, "{refused}");
            assert!(d.segments.iter().any(|s| s.refused.is_some()), "{refused}");
        }
        // Even an `always` for every command can't let a refused form run.
        let mut open = rules.clone();
        open.commands
            .push(sourced("git …", Mode::Always, RuleSource::PersonalGrant));
        assert_eq!(
            open.decide_command(&parse("git config a b").unwrap())
                .verdict,
            Verdict::Deny
        );
        assert_eq!(
            open.decide_command(&parse("git push origin main").unwrap())
                .verdict,
            Verdict::Allow,
            "allows add up"
        );
        // A `never` from either side wins.
        let mut closed = git_rules(Mode::Always, Mode::Never, Mode::Always);
        assert_eq!(
            closed
                .decide_command(&parse("git reset --hard").unwrap())
                .verdict,
            Verdict::Deny
        );
        closed.git = git_rules(Mode::Always, Mode::Always, Mode::Always).git;
        closed
            .commands
            .push(sourced("git push …", Mode::Never, RuleSource::Bot));
        assert_eq!(
            closed
                .decide_command(&parse("git push origin main").unwrap())
                .verdict,
            Verdict::Deny
        );
    }

    #[test]
    fn a_git_option_forge_doesnt_know_is_asked_about() {
        let rules = git_rules(Mode::Always, Mode::Always, Mode::Always);
        let verdict =
            |rules: &RuleSet, cmd: &str| rules.decide_command(&parse(cmd).unwrap()).verdict;
        for cmd in [
            "git commit --frobnicate",
            "git status --no-such-thing",
            "git commit --a",
            "git push --frobnicate origin main",
        ] {
            assert_eq!(verdict(&rules, cmd), Verdict::Ask, "{cmd}");
        }
        // A command rule can allow it; a `never` still refuses it.
        let mut open = rules.clone();
        open.commands.push(sourced(
            "git commit --frobnicate",
            Mode::Always,
            RuleSource::PersonalGrant,
        ));
        assert_eq!(verdict(&open, "git commit --frobnicate"), Verdict::Allow);
        let closed = git_rules(Mode::Always, Mode::Never, Mode::Always);
        assert_eq!(verdict(&closed, "git commit --frobnicate"), Verdict::Deny);
    }

    #[test]
    fn hooks_run_only_when_always() {
        for (mode, hooks) in [
            (Mode::Always, Hooks::Run),
            (Mode::Ask, Hooks::Off),
            (Mode::Never, Hooks::Off),
        ] {
            let rules = RuleSet {
                hooks: vec![(mode, RuleSource::Bot)],
                ..RuleSet::default()
            };
            assert_eq!(rules.hooks(), hooks, "{mode:?}");
        }
        assert_eq!(RuleSet::default().hooks(), Hooks::Off, "off when not set");
    }

    #[test]
    fn a_policy_ask_is_a_cap_no_grant_lifts() {
        let rules = RuleSet {
            commands: vec![
                sourced("curl …", Mode::Ask, RuleSource::FactoryPolicy),
                sourced("wget …", Mode::Ask, RuleSource::Bot),
            ],
            files: vec![FileRule {
                op: FileOp::Delete,
                mode: Mode::Ask,
                source: RuleSource::FactoryPolicy,
            }],
            ..RuleSet::default()
        };
        assert!(rules.capped_command(&argv("curl https://x")));
        assert!(
            !rules.capped_command(&argv("wget https://x")),
            "a team ask isn't a cap"
        );
        assert!(rules.capped_file(FileOp::Delete));
        assert!(!rules.capped_file(FileOp::Write));
    }

    #[test]
    fn a_redirect_is_decided_by_the_file_rules() {
        let rules = |read: Mode, write: Mode| RuleSet {
            commands: vec![sourced("echo …", Mode::Always, RuleSource::Bot)],
            files: vec![
                FileRule {
                    op: FileOp::Read,
                    mode: read,
                    source: RuleSource::Bot,
                },
                FileRule {
                    op: FileOp::Write,
                    mode: write,
                    source: RuleSource::Bot,
                },
            ],
            ..RuleSet::default()
        };
        let decide = |rules: &RuleSet, cmd: &str| rules.decide_command(&parse(cmd).unwrap());
        let never = rules(Mode::Always, Mode::Never);
        for written in [
            "echo x > src/lib.rs",
            "echo x >> src/lib.rs",
            "echo x 2> log",
            "echo x 2>> log",
        ] {
            let d = decide(&never, written);
            assert_eq!(d.verdict, Verdict::Deny, "{written}");
            assert_eq!(d.redirects[0].op, FileOp::Write, "{written}");
        }
        assert_eq!(decide(&never, "echo x < in.txt").verdict, Verdict::Allow);
        assert_eq!(decide(&never, "echo x 2>&1").verdict, Verdict::Allow);
        let ask = rules(Mode::Ask, Mode::Always);
        let d = decide(&ask, "echo x < in.txt > out.txt");
        assert_eq!(d.verdict, Verdict::Ask);
        assert_eq!(d.redirects[0].shown(), "< in.txt");
        assert_eq!(d.redirects[1].verdict, Verdict::Allow);
        assert_eq!(decide(&ask, "echo x").verdict, Verdict::Allow);
    }

    #[test]
    fn a_never_or_a_cap_covers_its_program_by_any_path_or_case() {
        let mut commands = vec![
            sourced("rm …", Mode::Never, RuleSource::Bot),
            sourced("curl …", Mode::Ask, RuleSource::FactoryPolicy),
            sourced("rmdir …", Mode::Always, RuleSource::Bot),
        ];
        // Each variant is allowed by a rule of its own: the `never` and
        // the cap still win.
        for allowed in ["/bin/rm", "RM", "./Rm", "curl", "/usr/bin/curl", "CURL"] {
            let rule = format!("{allowed} …");
            commands.push(sourced(&rule, Mode::Always, RuleSource::PersonalGrant));
        }
        let rules = RuleSet {
            commands,
            ..RuleSet::default()
        };
        let verdict = |cmd: &str| rules.decide_command(&parse(cmd).unwrap()).verdict;
        for never in ["rm -rf src", "/bin/rm -rf src", "RM -rf src", "./Rm x"] {
            assert_eq!(verdict(never), Verdict::Deny, "{never}");
        }
        for capped in ["curl x", "/usr/bin/curl x", "CURL x"] {
            assert_eq!(verdict(capped), Verdict::Ask, "{capped}");
        }
        assert_eq!(verdict("rmdir x"), Verdict::Allow, "another program");
        // An `always` stays exact.
        let exact = RuleSet {
            commands: vec![sourced("ls …", Mode::Always, RuleSource::Bot)],
            ..RuleSet::default()
        };
        let verdict = |cmd: &str| exact.decide_command(&parse(cmd).unwrap()).verdict;
        assert_eq!(verdict("ls -la"), Verdict::Allow);
        assert_eq!(verdict("/bin/ls -la"), Verdict::Ask);
        assert_eq!(verdict("LS -la"), Verdict::Ask);
    }

    #[test]
    fn a_never_from_any_source_beats_every_allow() {
        let sources = [
            RuleSource::FactoryPolicy,
            RuleSource::Bot,
            RuleSource::PersonalGrant,
            RuleSource::RunGrant,
        ];
        for never in sources {
            for allow in [
                RuleSource::Bot,
                RuleSource::PersonalGrant,
                RuleSource::RunGrant,
            ] {
                let rules = [
                    sourced("rm …", Mode::Always, allow),
                    sourced("rm -rf …", Mode::Never, never),
                ];
                assert_eq!(
                    decide("rm -rf target", &rules),
                    Verdict::Deny,
                    "{never:?} {allow:?}"
                );
                assert_eq!(decide("rm target", &rules), Verdict::Allow);
            }
        }
    }

    fn argv(line: &str) -> Vec<String> {
        parse(line).unwrap().segments.remove(0).argv
    }

    #[test]
    fn suggested_rules_cover_the_command_and_no_more_than_its_subcommand() {
        let cases = [
            ("cargo test", Some("cargo test")),
            (
                "npx playwright test web/tests/orders.spec.ts",
                Some("npx playwright test …"),
            ),
            ("cargo test --test orders", Some("cargo test …")),
            ("rm -rf target", Some("rm -rf target")),
            ("cat src/lib.rs", Some("cat src/lib.rs")),
            ("git push origin main --force", Some("git push origin …")),
            ("./gradlew build", Some("./gradlew build")),
            ("'my tool' run", Some("'my tool' run")),
            ("ls", Some("ls")),
        ];
        for (line, want) in cases {
            let args = argv(line);
            let got = suggest_rule(&args);
            assert_eq!(got.as_deref(), want, "{line}");
            let rule =
                CommandRule::parse(&got.unwrap(), Mode::Always, RuleSource::RunGrant).unwrap();
            assert!(rule.matches(&args), "{line}");
        }
        // A rule never reaches a different program.
        let rule = CommandRule::parse(
            &suggest_rule(&argv("cargo test")).unwrap(),
            Mode::Always,
            RuleSource::RunGrant,
        )
        .unwrap();
        assert!(!rule.matches(&argv("cargo test --release")));
        assert!(!rule.matches(&argv("cargo build")));
        // Without a subcommand, only the exact command is kept.
        let rule = CommandRule::parse(
            &suggest_rule(&argv("rm -rf target")).unwrap(),
            Mode::Always,
            RuleSource::RunGrant,
        )
        .unwrap();
        assert!(!rule.matches(&argv("rm -rf other")));
        assert!(!rule.matches(&argv("rm -rf target /")));
        assert_eq!(suggest_rule(&[]), None);
        for literal in ["echo …", "echo a…b", "cat 'x …'"] {
            assert_eq!(
                suggest_rule(&argv(literal)),
                None,
                "`{literal}` would become a wildcard"
            );
        }
        assert_eq!(
            suggest_rule(&["…".to_string()]),
            None,
            "an ellipsis can't be a program"
        );
    }

    #[test]
    fn grants_are_stored_as_tagged_json_and_checked() {
        let g = Grant::Command {
            rule: "cargo test …".into(),
            mode: Mode::Always,
        };
        let json = serde_json::to_string(&g).unwrap();
        assert_eq!(
            json,
            r#"{"kind":"command","rule":"cargo test …","mode":"always"}"#
        );
        assert_eq!(serde_json::from_str::<Grant>(&json).unwrap(), g);
        let f: Grant =
            serde_json::from_str(r#"{"kind":"files","op":"write","mode":"always"}"#).unwrap();
        assert_eq!(f.to_rules(RuleSource::RunGrant).unwrap().files.len(), 1);
        serde_json::from_str::<Grant>(r#"{"kind":"files","op":"write","mode":"always","x":1}"#)
            .unwrap_err();
        serde_json::from_str::<Grant>(r#"{"kind":"network","mode":"always"}"#).unwrap_err();
        let bad = Grant::Command {
            rule: "a && b".into(),
            mode: Mode::Always,
        };
        bad.to_rules(RuleSource::PersonalGrant).unwrap_err();
        assert_eq!(
            RuleSet::from_grants([&g], RuleSource::PersonalGrant)
                .unwrap()
                .commands
                .len(),
            1
        );
        RuleSet::from_grants([&g, &bad], RuleSource::PersonalGrant)
            .expect_err("a bad grant fails the whole set, never drops out");
    }

    #[test]
    fn file_rules_combine_the_same_way() {
        let rules = RuleSet {
            commands: Vec::new(),
            files: vec![
                FileRule {
                    op: FileOp::Write,
                    mode: Mode::Ask,
                    source: RuleSource::Bot,
                },
                FileRule {
                    op: FileOp::Write,
                    mode: Mode::Always,
                    source: RuleSource::PersonalGrant,
                },
                FileRule {
                    op: FileOp::Delete,
                    mode: Mode::Always,
                    source: RuleSource::Bot,
                },
                FileRule {
                    op: FileOp::Delete,
                    mode: Mode::Ask,
                    source: RuleSource::FactoryPolicy,
                },
                FileRule {
                    op: FileOp::Read,
                    mode: Mode::Always,
                    source: RuleSource::Bot,
                },
                FileRule {
                    op: FileOp::Read,
                    mode: Mode::Never,
                    source: RuleSource::RunGrant,
                },
            ],
            ..RuleSet::default()
        };
        assert_eq!(
            rules.decide_file(FileOp::Write),
            FileDecision {
                verdict: Verdict::Allow,
                source: Some(RuleSource::PersonalGrant)
            }
        );
        assert_eq!(rules.decide_file(FileOp::Delete).verdict, Verdict::Ask);
        assert_eq!(rules.decide_file(FileOp::Read).verdict, Verdict::Deny);
        assert!(rules.never_files(FileOp::Read) && !rules.never_files(FileOp::Write));
        assert_eq!(
            RuleSet::default().decide_file(FileOp::Read).verdict,
            Verdict::Ask
        );
    }
}
