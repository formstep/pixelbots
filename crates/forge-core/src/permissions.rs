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
    BoardRule, BotsRule, CommandRule, FileRule, GitRule, Grant, McpRule, Mode, ProjectsRule,
    RuleError, RuleSource, is_ellipsis, same_program, suggest_rule,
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
    /// `permissions.projects`, for a project a bot proposes or would change.
    Projects,
    /// `permissions.bots`, for a bot a bot proposes or would change.
    Bots,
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
            Self::Board(BoardAction::MoveCard) => "board.move_card",
            Self::Board(BoardAction::EditCard) => "board.edit_card",
            Self::Board(BoardAction::ProposeBrief) => "board.propose_brief",
            Self::Board(BoardAction::ProposeGlossaryTerm) => "board.propose_glossary_term",
            Self::Board(BoardAction::ProposeAdr) => "board.propose_adr",
            Self::Mcp => "mcp",
            Self::Projects => "projects",
            Self::Bots => "bots",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "command" => return Some(Self::Command),
            "mcp" => return Some(Self::Mcp),
            "projects" => return Some(Self::Projects),
            "bots" => return Some(Self::Bots),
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
    /// Only the bot's own `bot.toml` says it: no grant and no policy does.
    pub projects: ProjectsRule,
    /// As `projects`: only the bot's own `bot.toml` says it.
    pub bots: BotsRule,
    /// The branch of the card whose copy of the repository the run works in:
    /// the only one its git commands may write. `None` anywhere else.
    pub own_branch: Option<String>,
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
        // Starting work on a card (ADR 15), and a brief, a glossary term or
        // a decision, which write in the factory folder (ADR 19, ADR 24):
        // with no rule of the bot's or a grant of yours for it, never. A
        // policy only caps: its `ask` opens nothing.
        let ruled = modes.iter().any(|(_, s)| *s != RuleSource::FactoryPolicy);
        let own_rule_only = [
            BoardAction::ReadyCard,
            BoardAction::ProposeBrief,
            BoardAction::ProposeGlossaryTerm,
            BoardAction::ProposeAdr,
        ];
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
            Grant::Git { action, .. } => {
                let of = self.git.iter().filter(|r| r.action == *action);
                let modes = of.map(|r| (r.mode, r.source));
                let never = modes.clone().any(|(mode, _)| mode == Mode::Never);
                (capped(modes), never, format!("git.{action}"))
            }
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
        if other.projects == ProjectsRule::Ask {
            self.projects = ProjectsRule::Ask;
        }
        if other.bots == BotsRule::Ask {
            self.bots = BotsRule::Ask;
        }
        self.own_branch = self.own_branch.take().or(other.own_branch);
    }

    /// What every run a routine started may do without asking (spec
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
mod tests;
