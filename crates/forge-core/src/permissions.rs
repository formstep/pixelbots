//! Permission rules and how they combine (spec §8).
//!
//! Allows add up across team rules, personal grants and run grants; then
//! ceilings apply: a factory policy's `ask` caps an allow at asking; a
//! `never` from anywhere (factory policy, the bot, a grant) always wins;
//! anything not covered is `ask`. Approving a run never adds a permission.
//! Commands, file actions, git actions and board actions all combine so.

use crate::board::BoardAction;
use crate::git::GitAction;
use crate::run::{FileOp, WorkspaceKind};
use serde::{Deserialize, Serialize};

mod commands;
mod rules;

pub use commands::{CommandDecision, RedirectDecision, SegmentDecision};

pub use rules::{
    BoardRule, CommandRule, FileRule, GitRule, Grant, McpRule, Mode, RuleError, RuleSource,
    is_ellipsis, same_program, suggest_rule,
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
    /// `permissions.mcp`, for one tool of an MCP server.
    Mcp,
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
            Self::Board(BoardAction::ReadyCard) => "board.ready_card",
            Self::Board(BoardAction::ProposeBrief) => "board.propose_brief",
            Self::Mcp => "mcp",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "command" => return Some(Self::Command),
            "mcp" => return Some(Self::Mcp),
            _ => {}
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

/// A file or board action. Each is decided on its own by the rules for it
/// (spec §8.1), where a command's rules match its words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    File(FileOp),
    Board(BoardAction),
}

impl std::fmt::Display for Action {
    /// As a rule names it: `files.delete`, `board.comment`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::File(op) => write!(f, "files.{op}"),
            Self::Board(action) => write!(f, "board.{action}"),
        }
    }
}

/// The decision for one [`Action`], and where it came from.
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
    pub mcp: Vec<McpRule>,
}

/// Whether a bot's git commands run the repo's hooks (`git.hooks`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hooks {
    Run,
    /// Hooks point at nothing: the default.
    Off,
}

impl RuleSet {
    /// Whether git hooks may run for this bot: only when `always`.
    pub fn hooks(&self) -> Hooks {
        if combine(&self.hooks).0 == Verdict::Allow {
            Hooks::Run
        } else {
            Hooks::Off
        }
    }

    /// Decide an action by its rules (`[permissions.files]`,
    /// `[permissions.board]`).
    pub fn decide(&self, action: Action) -> ActionDecision {
        let modes = self.modes(action);
        // A card in Ready starts work (ADR 15), and a brief writes in the
        // factory folder (ADR 19): with no rule of the bot's or a grant of
        // yours for it, never. A policy only caps: its `ask` opens nothing.
        let ruled = modes.iter().any(|(_, s)| *s != RuleSource::FactoryPolicy);
        let own_rule_only = [BoardAction::ReadyCard, BoardAction::ProposeBrief];
        if !ruled && own_rule_only.iter().any(|&a| action == Action::Board(a)) {
            return ActionDecision {
                verdict: Verdict::Deny,
                source: None,
            };
        }
        ActionDecision::of(&modes)
    }

    /// The modes of the rules for `action`, with where each came from.
    fn modes(&self, action: Action) -> Vec<(Mode, RuleSource)> {
        match action {
            Action::File(op) => self
                .files
                .iter()
                .filter(|r| r.op == op)
                .map(|r| (r.mode, r.source))
                .collect(),
            Action::Board(action) => self
                .board
                .iter()
                .filter(|r| r.action == action)
                .map(|r| (r.mode, r.source))
                .collect(),
        }
    }

    /// Decide a call of `server`'s `tool` by the `mcp` rules: anything
    /// not covered is asked about.
    pub fn decide_tool(&self, server: &str, tool: &str) -> ActionDecision {
        ActionDecision::of(&self.tool_modes(server, tool))
    }

    fn tool_modes(&self, server: &str, tool: &str) -> Vec<(Mode, RuleSource)> {
        self.mcp
            .iter()
            .filter(|r| r.matches(server, tool))
            .map(|r| (r.mode, r.source))
            .collect()
    }

    /// Whether a rule says never for `server`'s `tool`, so it isn't
    /// offered.
    pub fn never_tool(&self, server: &str, tool: &str) -> bool {
        self.decide_tool(server, tool).verdict == Verdict::Deny
    }

    /// Whether a factory policy asks each time for `server`'s `tool`, so
    /// no grant can let it through.
    pub fn capped_tool(&self, server: &str, tool: &str) -> bool {
        capped(self.tool_modes(server, tool).into_iter())
    }

    /// Whether a factory policy asks each time for this command, so no
    /// grant can let it through.
    pub fn capped_command(&self, argv: &[String]) -> bool {
        self.commands.iter().any(|r| {
            r.source == RuleSource::FactoryPolicy && r.mode == Mode::Ask && r.matches(argv)
        })
    }

    /// Whether a factory policy asks each time for this action, so no grant
    /// can let it through.
    pub fn capped(&self, action: Action) -> bool {
        capped(self.modes(action).into_iter())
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
            Grant::Files { op, .. } => self.keeping(Action::File(*op)),
            Grant::Board { action, .. } => self.keeping(Action::Board(*action)),
            Grant::Mcp { server, tool, .. } => (
                self.capped_tool(server, tool),
                self.never_tool(server, tool),
                format!("{server}.{tool}"),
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

    /// Whether a rule caps `action`, whether one says never for it, and how
    /// a rule names it: what [`Self::cant_keep`] needs of an action.
    fn keeping(&self, action: Action) -> (bool, bool, String) {
        (self.capped(action), self.never(action), action.to_string())
    }

    /// Whether an action is never allowed, so its tool isn't offered.
    pub fn never(&self, action: Action) -> bool {
        self.decide(action).verdict == Verdict::Deny
    }

    pub fn extend(&mut self, other: Self) {
        self.commands.extend(other.commands);
        self.files.extend(other.files);
        self.git.extend(other.git);
        self.hooks.extend(other.hooks);
        self.board.extend(other.board);
        self.mcp.extend(other.mcp);
    }

    /// What every run an automation started may do without asking (spec
    /// §9.1): read and comment. In a snapshot it may change no file, nor
    /// the repository, which the copy shares with your checkout: such a
    /// change would go nowhere, or where nobody asked for it.
    pub fn automated(workspace: WorkspaceKind) -> Self {
        let source = RuleSource::AutomatedRun;
        let mut files = vec![(FileOp::Read, Mode::Always)];
        let mut git = vec![(GitAction::Read, Mode::Always, source)];
        let never_moves = |source| {
            [
                (GitAction::Write, Mode::Never, source),
                (GitAction::Push, Mode::Never, source),
            ]
        };
        match workspace {
            WorkspaceKind::Snapshot => {
                files.extend([(FileOp::Write, Mode::Never), (FileOp::Delete, Mode::Never)]);
                git.extend(never_moves(source));
            }
            WorkspaceKind::Branch => git.extend(never_moves(RuleSource::WorkflowBranch)),
            WorkspaceKind::Checkout | WorkspaceKind::None => {}
        }
        Self {
            files: files
                .into_iter()
                .map(|(op, mode)| FileRule { op, mode, source })
                .collect(),
            git: git
                .into_iter()
                .map(|(action, mode, source)| GitRule {
                    action,
                    mode,
                    source,
                })
                .collect(),
            board: vec![BoardRule {
                action: BoardAction::Comment,
                mode: Mode::Always,
                source,
            }],
            ..Self::default()
        }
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
    fn an_mcp_tool_is_asked_about_unless_a_rule_covers_it_and_never_wins() {
        let rule = |server: &str, tools: &[&str], mode, source| McpRule {
            server: server.into(),
            tools: tools.iter().map(|t| (*t).to_string()).collect(),
            mode,
            source,
        };
        let rules = RuleSet {
            mcp: vec![
                rule(
                    "github",
                    &["get_pull_request", "list_issues"],
                    Mode::Always,
                    RuleSource::Bot,
                ),
                rule(
                    "github",
                    &["merge_pull_request"],
                    Mode::Never,
                    RuleSource::Bot,
                ),
                rule("sentry", &[], Mode::Never, RuleSource::Bot),
                rule("linear", &[], Mode::Always, RuleSource::Bot),
                rule(
                    "linear",
                    &["delete_issue"],
                    Mode::Ask,
                    RuleSource::FactoryPolicy,
                ),
            ],
            ..RuleSet::default()
        };
        let verdict = |server, tool| rules.decide_tool(server, tool).verdict;
        assert_eq!(verdict("github", "get_pull_request"), Verdict::Allow);
        assert_eq!(
            verdict("github", "create_issue"),
            Verdict::Ask,
            "not covered"
        );
        assert_eq!(verdict("github", "merge_pull_request"), Verdict::Deny);
        assert_eq!(verdict("sentry", "get_issue"), Verdict::Deny, "every tool");
        assert_eq!(
            verdict("linear", "list_issues"),
            Verdict::Allow,
            "every tool"
        );
        assert_eq!(
            verdict("linear", "delete_issue"),
            Verdict::Ask,
            "a policy caps it"
        );
        assert_eq!(verdict("jira", "get_issue"), Verdict::Ask, "another server");
        assert!(rules.never_tool("sentry", "anything"));
        assert!(!rules.never_tool("github", "create_issue"));
        let keep = |server: &str, tool: &str| {
            rules.cant_keep(&Grant::Mcp {
                server: server.into(),
                tool: tool.into(),
                mode: Mode::Always,
            })
        };
        assert_eq!(
            keep("github", "merge_pull_request").as_deref(),
            Some("a rule says never for github.merge_pull_request")
        );
        assert_eq!(
            keep("linear", "delete_issue").as_deref(),
            Some("a factory policy asks each time for linear.delete_issue")
        );
        assert_eq!(keep("github", "create_issue"), None);
    }

    #[test]
    fn capabilities_and_deciders_read_back_as_written_and_nothing_else_reads() {
        let capabilities = [Capability::Command, Capability::Mcp]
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

    /// The team's rules add to it, but change nothing in a snapshot, and
    /// move no ref on a workflow's branch.
    #[test]
    fn an_automated_run_reads_and_comments() {
        let decide = |workspace, line: &str| {
            let mut rules = RuleSet {
                commands: vec![
                    sourced("git commit …", Mode::Always, RuleSource::Bot),
                    sourced("cargo test …", Mode::Always, RuleSource::Bot),
                ],
                files: vec![FileRule {
                    op: FileOp::Write,
                    mode: Mode::Always,
                    source: RuleSource::Bot,
                }],
                ..RuleSet::default()
            };
            rules.extend(RuleSet::automated(workspace));
            let line = parse(line).expect(line);
            rules.decide_command(&line).verdict
        };
        let (snapshot, branch) = (WorkspaceKind::Snapshot, WorkspaceKind::Branch);
        for (line, in_snapshot, on_branch) in [
            ("git log --oneline", Verdict::Allow, Verdict::Allow),
            ("cargo test --workspace", Verdict::Allow, Verdict::Allow),
            ("curl https://example.com", Verdict::Ask, Verdict::Ask),
            ("git commit -m x", Verdict::Deny, Verdict::Deny),
            ("git push origin main", Verdict::Deny, Verdict::Deny),
            ("git branch -D main", Verdict::Deny, Verdict::Deny),
            ("git status", Verdict::Allow, Verdict::Allow),
        ] {
            assert_eq!(decide(snapshot, line), in_snapshot, "{line} in a snapshot");
            assert_eq!(decide(branch, line), on_branch, "{line} on a branch");
        }
        let rules = RuleSet::automated(snapshot);
        for (action, verdict) in [
            (Action::File(FileOp::Read), Verdict::Allow),
            (Action::File(FileOp::Write), Verdict::Deny),
            (Action::File(FileOp::Delete), Verdict::Deny),
            (Action::Board(BoardAction::Comment), Verdict::Allow),
            (Action::Board(BoardAction::CreateCard), Verdict::Ask),
        ] {
            assert_eq!(rules.decide(action).verdict, verdict, "{action}");
        }
        assert_eq!(rules.hooks(), Hooks::Off);
        assert_eq!(rules.decide_tool("docs", "search").verdict, Verdict::Ask);
        let on_branch = RuleSet::automated(branch).decide(Action::File(FileOp::Write));
        assert_eq!(on_branch.verdict, Verdict::Ask);
        // On a workflow's branch forged commits, and says so (ADR 14).
        let commit = parse("git commit -m x").unwrap();
        let mut rules = RuleSet::automated(branch);
        rules.extend(RuleSet {
            commands: vec![sourced("git commit …", Mode::Always, RuleSource::Bot)],
            ..RuleSet::default()
        });
        let refused = rules.decide_command(&commit);
        assert_eq!(refused.verdict, Verdict::Deny);
        let by = refused.segments[0].source;
        assert_eq!(by, Some(RuleSource::WorkflowBranch));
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
        assert!(rules.capped(Action::File(FileOp::Delete)));
        assert!(!rules.capped(Action::File(FileOp::Write)));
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
        parse(line).unwrap().segments.remove(0).words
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
            rules.decide(Action::File(FileOp::Write)),
            ActionDecision {
                verdict: Verdict::Allow,
                source: Some(RuleSource::PersonalGrant)
            }
        );
        assert_eq!(
            rules.decide(Action::File(FileOp::Delete)).verdict,
            Verdict::Ask
        );
        assert_eq!(
            rules.decide(Action::File(FileOp::Read)).verdict,
            Verdict::Deny
        );
        assert!(
            rules.never(Action::File(FileOp::Read)) && !rules.never(Action::File(FileOp::Write))
        );
        assert_eq!(
            RuleSet::default()
                .decide(Action::File(FileOp::Read))
                .verdict,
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

    /// A brief is proposed only by a rule of its own (ADR 19): no rule, or
    /// a rule for another board action, is never; its own `ask` or
    /// `always` offers the tool (the proposal is itself the ask); a `never`
    /// from anywhere beats it.
    #[test]
    fn a_brief_needs_a_rule_of_its_own() {
        use BoardAction::{CreateCard, ProposeBrief, ReadyCard};
        let brief = Action::Board(ProposeBrief);
        assert_eq!(RuleSet::default().decide(brief).verdict, Verdict::Deny);
        for other in [CreateCard, ReadyCard, BoardAction::Comment] {
            let rules = board(&[(other, Mode::Always, RuleSource::Bot)]);
            assert_eq!(rules.decide(brief).verdict, Verdict::Deny, "{other:?}");
        }
        let capped = board(&[(ProposeBrief, Mode::Ask, RuleSource::FactoryPolicy)]);
        assert_eq!(capped.decide(brief).verdict, Verdict::Deny);
        let asks = board(&[(ProposeBrief, Mode::Ask, RuleSource::Bot)]);
        assert_eq!(asks.decide(brief).verdict, Verdict::Ask);
        let always = board(&[(ProposeBrief, Mode::Always, RuleSource::Bot)]);
        assert_eq!(always.decide(brief).verdict, Verdict::Allow);
        for &never in RuleSource::ALL {
            let rules = board(&[
                (ProposeBrief, Mode::Always, RuleSource::Bot),
                (ProposeBrief, Mode::Never, never),
            ]);
            assert_eq!(rules.decide(brief).verdict, Verdict::Deny, "{never:?}");
        }
    }

    /// A card in Ready starts work: no rule is never, not ask; a rule for
    /// another action doesn't reach it; its own rule decides it as any
    /// other, and a `never` from anywhere beats it (ADR 15).
    #[test]
    fn a_card_in_ready_needs_a_rule_of_its_own() {
        use BoardAction::{CreateCard, ReadyCard};
        let none = RuleSet::default().decide(Action::Board(ReadyCard));
        assert_eq!((none.verdict, none.source), (Verdict::Deny, None));
        // A policy that asks caps a rule; alone it opens nothing.
        let capped = board(&[(ReadyCard, Mode::Ask, RuleSource::FactoryPolicy)]);
        assert_eq!(
            capped.decide(Action::Board(ReadyCard)).verdict,
            Verdict::Deny
        );
        let both = board(&[
            (ReadyCard, Mode::Always, RuleSource::Bot),
            (ReadyCard, Mode::Ask, RuleSource::FactoryPolicy),
        ]);
        assert_eq!(both.decide(Action::Board(ReadyCard)).verdict, Verdict::Ask);
        for granted in [RuleSource::PersonalGrant, RuleSource::RunGrant] {
            let rules = board(&[(ReadyCard, Mode::Always, granted)]);
            assert_eq!(
                rules.decide(Action::Board(ReadyCard)).verdict,
                Verdict::Allow
            );
        }
        let card = board(&[(CreateCard, Mode::Always, RuleSource::Bot)]);
        assert_eq!(card.decide(Action::Board(ReadyCard)).verdict, Verdict::Deny);
        let asks = board(&[(ReadyCard, Mode::Ask, RuleSource::Bot)]);
        assert_eq!(asks.decide(Action::Board(ReadyCard)).verdict, Verdict::Ask);
        let always = board(&[(ReadyCard, Mode::Always, RuleSource::Bot)]);
        assert_eq!(
            always.decide(Action::Board(ReadyCard)).verdict,
            Verdict::Allow
        );
        for &never in RuleSource::ALL {
            let rules = board(&[
                (ReadyCard, Mode::Always, RuleSource::Bot),
                (ReadyCard, Mode::Never, never),
            ]);
            assert_eq!(
                rules.decide(Action::Board(ReadyCard)).verdict,
                Verdict::Deny
            );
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
            assert_eq!(
                open.decide(Action::Board(CreateCard)).verdict,
                Verdict::Allow
            );
            assert_eq!(
                open.decide(Action::Board(Comment)).verdict,
                Verdict::Ask,
                "an allow for one action allows no other"
            );
            // A `never` from any source beats it.
            for never in RuleSource::ALL {
                let rules = board(&[
                    (CreateCard, Mode::Always, allow),
                    (CreateCard, Mode::Never, *never),
                ]);
                let d = rules.decide(Action::Board(CreateCard));
                assert_eq!(
                    (d.verdict, d.source),
                    (Verdict::Deny, Some(*never)),
                    "{allow:?} {never:?}"
                );
                assert!(rules.never(Action::Board(CreateCard)));
            }
            // A policy's `ask` caps it, and no grant lifts the cap.
            let capped = board(&[
                (Comment, Mode::Always, allow),
                (Comment, Mode::Ask, RuleSource::FactoryPolicy),
            ]);
            assert_eq!(capped.decide(Action::Board(Comment)).verdict, Verdict::Ask);
            assert!(
                capped.capped(Action::Board(Comment)) && !capped.capped(Action::Board(CreateCard))
            );
        }
        // A policy's `always` allows nothing, and a team `ask` is no cap.
        let policy = board(&[(Comment, Mode::Always, RuleSource::FactoryPolicy)]);
        assert_eq!(policy.decide(Action::Board(Comment)).verdict, Verdict::Ask);
        let team = board(&[(Comment, Mode::Ask, RuleSource::Bot)]);
        assert!(!team.capped(Action::Board(Comment)));
        assert_eq!(
            RuleSet::default().decide(Action::Board(CreateCard)).verdict,
            Verdict::Ask,
            "anything not covered is asked about"
        );
        assert!(!RuleSet::default().never(Action::Board(Comment)));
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
            rules.decide(Action::Board(BoardAction::Comment)).verdict,
            Verdict::Deny,
            "a policy's `never` added later still wins"
        );
    }
}
