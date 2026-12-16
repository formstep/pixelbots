//! Permission rules and how they combine (spec §8).
//!
//! Allows add up across team rules, personal grants and run grants; then
//! ceilings apply: a factory policy's `ask` caps an allow at asking; a
//! `never` from anywhere (factory policy, the bot, a grant) always wins;
//! anything not covered is `ask`. Approving a run never adds a permission.
//! Commands, file actions, git actions and board actions all combine so.

use crate::board::BoardAction;
use crate::command::{CommandLine, RedirectKind};
use crate::git;
use crate::run::FileOp;
use serde::{Deserialize, Serialize};

mod rules;

pub use rules::{
    BoardRule, CommandRule, FileRule, GitRule, Grant, Mode, RuleError, RuleSource, program_name,
    same_program, suggest_rule,
};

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
    /// `[permissions.board]`, for one board action.
    Board(BoardAction),
}

impl Capability {
    /// `command`, or the kind and the action: `files.write`,
    /// `board.comment`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Command => "command",
            Self::Files(FileOp::Read) => "files.read",
            Self::Files(FileOp::Write) => "files.write",
            Self::Files(FileOp::Delete) => "files.delete",
            Self::Board(BoardAction::CreateCard) => "board.create_card",
            Self::Board(BoardAction::Comment) => "board.comment",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        if text == "command" {
            return Some(Self::Command);
        }
        if let Some(action) = text.strip_prefix("board.") {
            return BoardAction::parse(action).map(Self::Board);
        }
        FileOp::parse(text.strip_prefix("files.")?).map(Self::Files)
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

impl SegmentDecision {
    /// A command that never runs, whatever the rules, and why.
    fn refused(argv: Vec<String>, why: String) -> Self {
        Self {
            argv,
            verdict: Verdict::Deny,
            rule: None,
            source: None,
            refused: Some(why),
        }
    }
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

/// The decision for one action (a file access, a board action), and where
/// it came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionDecision {
    pub verdict: Verdict,
    pub source: Option<RuleSource>,
}

impl ActionDecision {
    /// Combine the modes of the rules for one action.
    fn of(modes: &[(Mode, RuleSource)]) -> Self {
        let (verdict, by) = combine(modes);
        Self {
            verdict,
            source: by.map(|i| modes[i].1),
        }
    }
}

/// Whether a factory policy asks each time among these modes, so no grant
/// can lift them.
fn capped(mut modes: impl Iterator<Item = (Mode, RuleSource)>) -> bool {
    modes.any(|(m, s)| s == RuleSource::FactoryPolicy && m == Mode::Ask)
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
    pub board: Vec<BoardRule>,
}

/// Whether a bot's git commands run the repo's hooks (`git.hooks`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hooks {
    Run,
    /// Hooks point at nothing: the default.
    Off,
}

impl RuleSet {
    /// Decide a command line. A program named in letters besides ASCII is
    /// refused: a Mac's disk takes some of them for ASCII ones (`ß` for
    /// `ss`, `ﬁ` for `fi`, `ſ` for `s`), so `ßh` runs `ssh` and no rule
    /// could tell. A git command is checked for the forms Forge refuses
    /// (spec §8.6), then decided by its command rules and the bot's rule
    /// for its git action together: allows add up and a `never` wins, as
    /// everywhere. A git option Forge doesn't know is asked about unless a
    /// command rule allows it.
    pub fn decide_command(&self, line: &CommandLine) -> CommandDecision {
        let segments = line
            .segments
            .iter()
            .map(|seg| {
                let argv = seg.argv.clone();
                if let Some(program) = argv.first().filter(|p| !p.is_ascii()) {
                    let why = format!(
                        "`{program}` is refused: Forge never runs a program whose name isn't \
                         ASCII, since a Mac's disk takes some other letters for ASCII ones \
                         (`ß` for `ss`)"
                    );
                    return SegmentDecision::refused(argv, why);
                }
                let mut modes: Vec<(Mode, RuleSource, String)> = self
                    .commands
                    .iter()
                    .filter(|r| r.matches(&seg.argv))
                    .map(|r| (r.mode, r.source, r.text.clone()))
                    .collect();
                if git::is_git(&seg.argv) {
                    match git::classify(&seg.argv) {
                        Err(why) => return SegmentDecision::refused(argv, why.to_string()),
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

    pub fn decide_file(&self, op: FileOp) -> ActionDecision {
        ActionDecision::of(&self.file_modes(op).collect::<Vec<_>>())
    }

    fn file_modes(&self, op: FileOp) -> impl Iterator<Item = (Mode, RuleSource)> + '_ {
        self.files
            .iter()
            .filter(move |r| r.op == op)
            .map(|r| (r.mode, r.source))
    }

    /// Decide a board action by its rules (`[permissions.board]`).
    pub fn decide_board(&self, action: BoardAction) -> ActionDecision {
        ActionDecision::of(&self.board_modes(action).collect::<Vec<_>>())
    }

    fn board_modes(&self, action: BoardAction) -> impl Iterator<Item = (Mode, RuleSource)> + '_ {
        self.board
            .iter()
            .filter(move |r| r.action == action)
            .map(|r| (r.mode, r.source))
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
        capped(self.file_modes(op))
    }

    /// Whether a factory policy asks each time for this board action.
    pub fn capped_board(&self, action: BoardAction) -> bool {
        capped(self.board_modes(action))
    }

    /// Why `grant` can't be kept as a team rule under these rules, if it
    /// can't: a factory policy asks each time for it, so no rule can let it
    /// through, or a rule says never, which wins (spec §8.3).
    pub fn cant_keep(&self, grant: &Grant) -> Option<String> {
        let (capped, never, what) = match grant {
            Grant::Command { rule, .. } => {
                let Ok(rule) = CommandRule::parse(rule, Mode::Always, RuleSource::Bot) else {
                    return Some(format!("`{rule}` isn't a rule"));
                };
                let never = self
                    .commands
                    .iter()
                    .any(|r| r.mode == Mode::Never && r.matches(&rule.words));
                (
                    self.capped_command(&rule.words),
                    never,
                    format!("`{}`", rule.text),
                )
            }
            Grant::Files { op, .. } => (
                self.capped_file(*op),
                self.never_files(*op),
                format!("files.{op}"),
            ),
            Grant::Board { action, .. } => (
                self.capped_board(*action),
                self.never_board(*action),
                format!("board.{action}"),
            ),
        };
        if never {
            Some(format!("a rule says never for {what}"))
        } else if capped {
            Some(format!("a factory policy asks each time for {what}"))
        } else {
            None
        }
    }

    /// Whether a file access is never allowed, so its tool isn't offered.
    pub fn never_files(&self, op: FileOp) -> bool {
        self.decide_file(op).verdict == Verdict::Deny
    }

    /// Whether a board action is never allowed, so its tool isn't offered.
    pub fn never_board(&self, action: BoardAction) -> bool {
        self.decide_board(action).verdict == Verdict::Deny
    }

    pub fn extend(&mut self, other: Self) {
        self.commands.extend(other.commands);
        self.files.extend(other.files);
        self.git.extend(other.git);
        self.hooks.extend(other.hooks);
        self.board.extend(other.board);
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
    use crate::command::parse;
    use crate::git::GitAction;

    #[test]
    fn a_team_rule_isnt_kept_under_a_policy_that_asks_or_a_never() {
        let always = |rule: &str| Grant::Command {
            rule: rule.into(),
            mode: Mode::Always,
        };
        let mut rules = RuleSet::from_grants(
            &[
                Grant::Command {
                    rule: "git push …".into(),
                    mode: Mode::Ask,
                },
                Grant::Files {
                    op: FileOp::Delete,
                    mode: Mode::Ask,
                },
                Grant::Board {
                    action: BoardAction::Comment,
                    mode: Mode::Ask,
                },
            ],
            RuleSource::FactoryPolicy,
        )
        .unwrap();
        rules.extend(
            RuleSet::from_grants(
                &[
                    Grant::Command {
                        rule: "rm …".into(),
                        mode: Mode::Never,
                    },
                    Grant::Files {
                        op: FileOp::Write,
                        mode: Mode::Never,
                    },
                ],
                RuleSource::Bot,
            )
            .unwrap(),
        );
        for (grant, why) in [
            (
                always("git push origin main"),
                "a factory policy asks each time for `git push origin main`",
            ),
            (always("rm -rf x"), "a rule says never for `rm -rf x`"),
            (
                Grant::Files {
                    op: FileOp::Delete,
                    mode: Mode::Always,
                },
                "a factory policy asks each time for files.delete",
            ),
            (
                Grant::Files {
                    op: FileOp::Write,
                    mode: Mode::Always,
                },
                "a rule says never for files.write",
            ),
            (
                Grant::Board {
                    action: BoardAction::Comment,
                    mode: Mode::Always,
                },
                "a factory policy asks each time for board.comment",
            ),
            (always("ls; rm x"), "`ls; rm x` isn't a rule"),
        ] {
            assert_eq!(rules.cant_keep(&grant).as_deref(), Some(why));
        }
        for fine in [
            always("ls"),
            always("git status"),
            Grant::Files {
                op: FileOp::Read,
                mode: Mode::Always,
            },
            Grant::Board {
                action: BoardAction::CreateCard,
                mode: Mode::Always,
            },
        ] {
            assert_eq!(rules.cant_keep(&fine), None, "{fine:?}");
        }
    }

    #[test]
    fn capabilities_and_deciders_read_back_as_written_and_nothing_else_reads() {
        let capabilities = [Capability::Command]
            .into_iter()
            .chain(FileOp::ALL.iter().map(|op| Capability::Files(*op)))
            .chain(BoardAction::ALL.iter().map(|a| Capability::Board(*a)));
        for c in capabilities {
            assert_eq!(Capability::parse(c.as_str()), Some(c));
        }
        let deciders = [DecidedBy::You]
            .into_iter()
            .chain(RuleSource::ALL.iter().map(|s| DecidedBy::Rule(*s)));
        for d in deciders {
            assert_eq!(DecidedBy::parse(d.as_str()), Some(d));
        }
        for not in [
            "",
            "files",
            "files.",
            "files.run",
            "Command",
            "commands",
            "board",
            "board.",
            "board.move",
            "board.Comment",
            "files.comment",
            "board.read",
        ] {
            assert_eq!(Capability::parse(not), None, "{not}");
        }
        for not in ["", "You", "me", "policy"] {
            assert_eq!(DecidedBy::parse(not), None, "{not}");
        }
        serde_json::from_str::<Capability>(r#""files.chmod""#).expect_err("refused");
        serde_json::from_str::<DecidedBy>(r#""someone""#).expect_err("refused");
    }

    pub(super) fn rule(text: &str, mode: Mode) -> CommandRule {
        CommandRule::parse(text, mode, RuleSource::Bot).unwrap()
    }

    /// Decide through the path forged uses: a rule set with only these
    /// command rules.
    pub(super) fn decide_line(cmd: &str, rules: &[CommandRule]) -> CommandDecision {
        let set = RuleSet {
            commands: rules.to_vec(),
            ..RuleSet::default()
        };
        set.decide_command(&parse(cmd).unwrap())
    }

    pub(super) fn decide(cmd: &str, rules: &[CommandRule]) -> Verdict {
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

    pub(super) fn sourced(text: &str, mode: Mode, source: RuleSource) -> CommandRule {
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

    pub(super) fn argv(line: &str) -> Vec<String> {
        parse(line).unwrap().segments.remove(0).argv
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
            ActionDecision {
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

    fn board(rules: &[(BoardAction, Mode, RuleSource)]) -> RuleSet {
        RuleSet {
            board: rules
                .iter()
                .map(|&(action, mode, source)| BoardRule {
                    action,
                    mode,
                    source,
                })
                .collect(),
            ..RuleSet::default()
        }
    }

    #[test]
    fn board_rules_combine_the_same_way_each_action_on_its_own() {
        use BoardAction::{Comment, CreateCard};
        let allows = [
            RuleSource::Bot,
            RuleSource::PersonalGrant,
            RuleSource::RunGrant,
        ];
        for allow in allows {
            let open = board(&[(CreateCard, Mode::Always, allow)]);
            assert_eq!(open.decide_board(CreateCard).verdict, Verdict::Allow);
            assert_eq!(
                open.decide_board(Comment).verdict,
                Verdict::Ask,
                "an allow for one action allows no other"
            );
            // A `never` from any source beats it.
            for never in RuleSource::ALL {
                let rules = board(&[
                    (CreateCard, Mode::Always, allow),
                    (CreateCard, Mode::Never, *never),
                ]);
                let d = rules.decide_board(CreateCard);
                assert_eq!(
                    (d.verdict, d.source),
                    (Verdict::Deny, Some(*never)),
                    "{allow:?} {never:?}"
                );
                assert!(rules.never_board(CreateCard));
            }
            // A policy's `ask` caps it, and no grant lifts the cap.
            let capped = board(&[
                (Comment, Mode::Always, allow),
                (Comment, Mode::Ask, RuleSource::FactoryPolicy),
            ]);
            assert_eq!(capped.decide_board(Comment).verdict, Verdict::Ask);
            assert!(capped.capped_board(Comment) && !capped.capped_board(CreateCard));
        }
        // A policy's `always` allows nothing, and a team `ask` is no cap.
        let policy = board(&[(Comment, Mode::Always, RuleSource::FactoryPolicy)]);
        assert_eq!(policy.decide_board(Comment).verdict, Verdict::Ask);
        let team = board(&[(Comment, Mode::Ask, RuleSource::Bot)]);
        assert!(!team.capped_board(Comment));
        assert_eq!(
            RuleSet::default().decide_board(CreateCard).verdict,
            Verdict::Ask,
            "anything not covered is asked about"
        );
        assert!(!RuleSet::default().never_board(Comment));
    }

    #[test]
    fn extending_a_rule_set_keeps_its_board_rules() {
        let mut rules = board(&[(BoardAction::Comment, Mode::Always, RuleSource::Bot)]);
        rules.extend(board(&[(
            BoardAction::Comment,
            Mode::Never,
            RuleSource::FactoryPolicy,
        )]));
        assert_eq!(
            rules.decide_board(BoardAction::Comment).verdict,
            Verdict::Deny,
            "a policy's `never` added later still wins"
        );
    }
}
