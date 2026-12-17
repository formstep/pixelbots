//! Things waiting on you (spec §3 *Waiting item*, §8.4, Appendix A).
//!
//! An approval is created when a run needs your answer: a permission ask, a
//! budget that ran out, a factory file that changed outside Forge. Its ask
//! says what is asked; your answer says what is allowed and for how long.

use crate::board::{BoardAction, Priority};
use crate::budget::Exhausted;
use crate::chat::Trust;
use crate::run::FileOp;
use crate::text::start;
use crate::trust::DiskState;
use serde::{Deserialize, Serialize};

str_enum!(
    /// What an approval asks.
    ApprovalKind {
        /// A run start you must confirm (a mention written by a bot, M2).
        RunStart => "run_start",
        /// A command, file, git or board action the bot's rules don't allow.
        Permission => "permission",
        /// A workflow gate (M5).
        Gate => "gate",
        /// A run interrupted by a crash.
        Interrupted => "interrupted",
        /// A proposed change to a shared file (M2).
        Proposal => "proposal",
        /// A factory file that changed outside Forge (spec §8.6).
        Trust => "trust",
        /// A connection that needs signing in again (M3).
        Reconnect => "reconnect",
        /// A workflow step that failed its attempts (M5).
        Escalation => "escalation",
        /// A run that reached a budget and asks to continue (spec §7.3).
        Budget => "budget",
        /// A bot that mentioned you in what it said (spec §6.2): to read,
        /// then clear.
        Mention => "mention",
        /// A change a bot proposes to one of its skills (spec §5.4).
        SkillChange => "skill_change",
        /// An MCP server's tools bots aren't offered until you OK them
        /// (spec §11).
        McpTools => "mcp_tools",
    }
);

str_enum!(
    ApprovalStatus {
        Pending => "pending",
        Approved => "approved",
        Rejected => "rejected",
        /// Nobody answered before the run ended.
        Expired => "expired",
        /// A newer approval took its place.
        Superseded => "superseded",
    }
);

str_enum!(
    /// Your answer to a permission ask (spec §8.4). Approving a run never adds
    /// a permission; only these answers do.
    GrantScope {
        /// This one call.
        Once => "once",
        /// Every matching call in this run.
        Run => "run",
        /// Always, for this bot, on this Mac (`local.toml`).
        Mac => "mac",
        /// Always, for everyone: a proposal to the bot's `bot.toml`.
        Team => "team",
        /// No.
        Deny => "deny",
    }
);

str_enum!(
    /// How a factory file changed outside Forge.
    TrustChange {
        Changed => "changed",
        New => "new",
        Deleted => "deleted",
    }
);

/// What an approval asks, by kind. The kinds not here (run starts, gates,
/// reconnects, escalations) come with the milestones that build them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Permission(PermissionAsk),
    Budget(BudgetAsk),
    Trust(TrustAsk),
    Proposal(ProposalAsk),
    Mention(MentionAsk),
    RunStart(RunStartAsk),
    /// A change a bot proposes to one of its skills: a proposal too.
    SkillChange(SkillChangeAsk),
    /// An MCP server's tools to OK before bots are offered them.
    McpTools(McpToolsAsk),
}

impl Ask {
    pub fn kind(&self) -> ApprovalKind {
        match self {
            Self::Permission(_) => ApprovalKind::Permission,
            Self::Budget(_) => ApprovalKind::Budget,
            Self::Trust(_) => ApprovalKind::Trust,
            Self::Proposal(_) => ApprovalKind::Proposal,
            Self::SkillChange(_) => ApprovalKind::SkillChange,
            Self::Mention(_) => ApprovalKind::Mention,
            Self::RunStart(_) => ApprovalKind::RunStart,
            Self::McpTools(_) => ApprovalKind::McpTools,
        }
    }
}

/// An MCP server's tools that bots aren't offered until you OK them.
///
/// Every tool of a server you haven't OK'd as `mcp/servers.toml` now has
/// it, else the tools that are new or changed since you did (spec §11).
/// Without tools, a server you haven't OK'd that Forge hasn't started:
/// its tools are listed, and asked about, once you OK it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpToolsAsk {
    pub server: String,
    /// Where it is: its command line or address.
    pub reach: String,
    /// The rest of its entry, a line each (`env = ["SSH_AUTH_SOCK"]`),
    /// which an OK covers too.
    #[serde(default)]
    pub settings: Vec<String>,
    /// The hash of its entry asked about: an OK is for this entry only.
    pub entry: String,
    /// Whether you OK'd the server as its entry now is; if not, every tool
    /// it has is asked about.
    pub known: bool,
    pub tools: Vec<McpToolAsked>,
}

impl McpToolsAsk {
    /// Whether it asks about the server alone, before it's started.
    pub fn server_only(&self) -> bool {
        !self.known && self.tools.is_empty()
    }
}

/// One tool asked about, as the model would be shown it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpToolAsked {
    pub name: String,
    /// The version asked about (the tool's hash).
    pub hash: String,
    pub description: String,
    /// Its arguments' names.
    pub arguments: Vec<String>,
    /// Its input schema, as the model is given it.
    #[serde(default)]
    pub schema: String,
    /// Whether you OK'd another version of it.
    pub changed: bool,
}

/// The most of a bot's message a mention ask keeps; the whole message is in
/// its channel.
pub const MENTION_TEXT: usize = 500;

/// A bot that mentioned you (`@you`, or your handle) in what it said.
///
/// Spec §6.2: what it said, to read. Answering only clears it: it starts
/// and resumes nothing. One per run, however often the run mentions you.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MentionAsk {
    pub bot: String,
    pub channel: String,
    /// The run that said it, by number.
    pub run: i64,
    /// What it said, at most [`MENTION_TEXT`] characters of it.
    pub text: String,
    /// The run had read untrusted content when it said it (spec §16.1).
    #[serde(default)]
    pub tainted: bool,
}

impl MentionAsk {
    /// What `bot` said in `channel`, kept to [`MENTION_TEXT`] characters.
    pub fn new(bot: &str, channel: &str, run: i64, said: &str) -> Self {
        Self {
            bot: bot.into(),
            channel: channel.into(),
            run,
            text: start(said, MENTION_TEXT),
            tainted: false,
        }
    }
}

/// A request for work from one bot to another: an `@bot` a bot wrote
/// (spec §5.5, §6.2).
///
/// Approving it starts `bot` in `channel` with your approval (spec §7.5),
/// asked by the message that mentions it; rejecting it starts nothing. A
/// run asks each bot once, however often it mentions it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunStartAsk {
    /// The bot it would start.
    pub bot: String,
    /// The bot whose message mentions it.
    pub by: String,
    pub channel: String,
    /// The run that wrote the message, by number.
    pub run: i64,
    /// The message, by id: the run it starts is asked by it.
    pub message: String,
    /// What the message says, at most [`MENTION_TEXT`] characters of it.
    pub text: String,
    /// Whose words the message is: a bot's, or from outside.
    pub trust: Trust,
    /// The run had read untrusted content when it wrote the message (spec
    /// §16.1).
    #[serde(default)]
    pub tainted: bool,
}

impl RunStartAsk {
    /// `by`'s message `message` in `channel`, from its run `run`, asking
    /// `bot` for work; what it says is kept to [`MENTION_TEXT`] characters.
    pub fn new(bot: &str, by: &str, channel: &str, run: i64, message: &str, said: &str) -> Self {
        Self {
            bot: bot.into(),
            by: by.into(),
            channel: channel.into(),
            run,
            message: message.into(),
            text: start(said, MENTION_TEXT),
            trust: Trust::Bot,
            tainted: false,
        }
    }
}

/// A bot asking for something its rules don't allow (spec §8.4): what it
/// would do, the bot's reason, and what an `always` answer would keep.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "StoredPermissionAsk", into = "StoredPermissionAsk")]
pub struct PermissionAsk {
    /// The tool called, e.g. `run_command` or `delete_file`.
    pub tool: String,
    pub target: AskTarget,
    /// Why the bot says it needs it.
    pub reason: Option<String>,
    pub keep: Keep,
}

/// What a permission ask would do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AskTarget {
    /// A command line as Forge parsed it and would run it, in `cwd`;
    /// `asking` are the commands in it that aren't allowed yet, `given`
    /// the secrets its commands would be given, by name (spec §16.2).
    Command {
        line: String,
        asking: Vec<String>,
        cwd: String,
        given: Vec<String>,
    },
    /// A file action on a path in the run's workspace, and what it would
    /// write there, as the ask shows it.
    File {
        op: FileOp,
        path: String,
        content: Option<String>,
    },
    /// A card the bot would make, in Backlog of `project`'s board (the
    /// factory's own when `None`), as the ask shows it.
    Card {
        project: Option<String>,
        title: String,
        description: String,
        labels: Vec<String>,
        priority: Option<Priority>,
    },
    /// A comment the bot would write on card `card`, as the ask shows it.
    Comment { card: i64, text: String },
    /// A call of an MCP server's tool, with its arguments as JSON, as the
    /// ask shows them.
    Tool {
        server: String,
        tool: String,
        arguments: String,
    },
}

impl AskTarget {
    /// The board action asked about, if it is one.
    pub fn board_action(&self) -> Option<BoardAction> {
        match self {
            Self::Card { .. } => Some(BoardAction::CreateCard),
            Self::Comment { .. } => Some(BoardAction::Comment),
            Self::Command { .. } | Self::File { .. } | Self::Tool { .. } => None,
        }
    }

    /// The secrets the ask named, as given to the command it's about.
    pub fn given(&self) -> &[String] {
        match self {
            Self::Command { given, .. } => given,
            Self::File { .. } | Self::Card { .. } | Self::Comment { .. } | Self::Tool { .. } => &[],
        }
    }
}

/// What an answer that keeps a rule (run, Mac, team) would keep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Keep {
    /// These rules, e.g. `npx playwright test …` or `files.delete`.
    Rules(Vec<String>),
    /// Nothing: only once or deny can be answered, for this reason.
    OnlyOnce(String),
}

impl Keep {
    /// Keep `rules`; with none, only once or deny can be answered.
    pub fn rules(rules: Vec<String>) -> Self {
        if rules.is_empty() {
            Self::OnlyOnce("nothing in it needs a rule now".into())
        } else {
            Self::Rules(rules)
        }
    }
}

/// A permission ask as stored, one flat JSON object; it reads back only
/// as a command, a file action, a card, a comment or a tool call, with
/// rules or a reason there are none.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredPermissionAsk {
    tool: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    command: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    asking: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file_op: Option<FileOp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    content: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    cwd: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    given: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    board: Option<BoardAction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    priority: Option<Priority>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    card: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    server: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mcp_tool: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    arguments: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rules: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    only_once: Option<String>,
}

impl TryFrom<StoredPermissionAsk> for PermissionAsk {
    type Error = String;

    fn try_from(s: StoredPermissionAsk) -> Result<Self, String> {
        let of_a_card = !(s.description.is_empty() && s.labels.is_empty() && s.priority.is_none());
        if of_a_card && s.board != Some(BoardAction::CreateCard) {
            return Err("only a card's ask has a description, labels or a priority".into());
        }
        if s.content.is_some() && s.file_op.is_none() {
            return Err("only a file action's ask has content".into());
        }
        let board = (s.board, s.project, s.title, s.card, s.text);
        let no_board = matches!(board, (None, None, None, None, None));
        let tool = (s.server, s.mcp_tool, s.arguments);
        let no_tool = matches!(tool, (None, None, None));
        // Only a command names commands, a folder to run in, or secrets.
        let only_its_own = s.asking.is_empty() && s.cwd.is_empty() && s.given.is_empty();
        let target = match (s.command, s.file_op, s.path, board) {
            (None, None, None, _) if no_board && only_its_own => match tool {
                (Some(server), Some(tool), Some(arguments)) => AskTarget::Tool {
                    server,
                    tool,
                    arguments,
                },
                _ => return Err("a tool call's ask names its server, tool and arguments".into()),
            },
            _ if !no_tool => {
                return Err(
                    "a permission ask is one command, file action, card, comment \
                            or tool call"
                        .into(),
                );
            }
            (Some(line), None, None, _) if no_board => AskTarget::Command {
                line,
                asking: s.asking,
                cwd: s.cwd,
                given: s.given,
            },
            (None, Some(op), Some(path), _)
                if no_board && s.asking.is_empty() && s.given.is_empty() =>
            {
                AskTarget::File {
                    op,
                    path,
                    content: s.content,
                }
            }
            (
                None,
                None,
                None,
                (Some(BoardAction::CreateCard), project, Some(title), None, None),
            ) if only_its_own => AskTarget::Card {
                project,
                title,
                description: s.description,
                labels: s.labels,
                priority: s.priority,
            },
            (
                None,
                None,
                None,
                (Some(BoardAction::Comment), None, None, Some(card), Some(text)),
            ) if only_its_own => AskTarget::Comment { card, text },
            _ => {
                return Err(
                    "a permission ask is a command, a file action, a card or a comment".into(),
                );
            }
        };
        let keep = match (s.rules.is_empty(), s.only_once) {
            (false, None) => Keep::Rules(s.rules),
            (true, Some(why)) => Keep::OnlyOnce(why),
            _ => return Err("a permission ask keeps its rules or says why it can't".into()),
        };
        Ok(Self {
            tool: s.tool,
            target,
            reason: s.reason,
            keep,
        })
    }
}

impl From<PermissionAsk> for StoredPermissionAsk {
    fn from(a: PermissionAsk) -> Self {
        let (rules, only_once) = match a.keep {
            Keep::Rules(rules) => (rules, None),
            Keep::OnlyOnce(why) => (Vec::new(), Some(why)),
        };
        let mut stored = Self {
            tool: a.tool,
            command: None,
            asking: Vec::new(),
            file_op: None,
            path: None,
            content: None,
            cwd: String::new(),
            given: Vec::new(),
            board: a.target.board_action(),
            project: None,
            title: None,
            description: String::new(),
            labels: Vec::new(),
            priority: None,
            card: None,
            text: None,
            server: None,
            mcp_tool: None,
            arguments: None,
            reason: a.reason,
            rules,
            only_once,
        };
        match a.target {
            AskTarget::Command {
                line,
                asking,
                cwd,
                given,
            } => {
                (stored.command, stored.asking, stored.cwd, stored.given) =
                    (Some(line), asking, cwd, given);
            }
            AskTarget::File { op, path, content } => {
                (stored.file_op, stored.path) = (Some(op), Some(path));
                stored.content = content;
            }
            AskTarget::Card {
                project,
                title,
                description,
                labels,
                priority,
            } => {
                (stored.project, stored.title) = (project, Some(title));
                (stored.description, stored.labels, stored.priority) =
                    (description, labels, priority);
            }
            AskTarget::Comment { card, text } => {
                (stored.card, stored.text) = (Some(card), Some(text));
            }
            AskTarget::Tool {
                server,
                tool,
                arguments,
            } => {
                (stored.server, stored.mcp_tool, stored.arguments) =
                    (Some(server), Some(tool), Some(arguments));
            }
        }
        stored
    }
}

/// A run that reached one of its budgets (spec §7.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BudgetAsk {
    pub budget: Exhausted,
    /// What it reached, e.g. "its tool-call budget (150 calls)".
    pub reached: String,
    /// What continuing grants, e.g. "150 more tool calls".
    pub more: String,
}

/// A factory file that decides what bots may do changed in a way Forge
/// didn't write and the factory's last commit doesn't hold (spec §8.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustAsk {
    /// The file, from the factory folder: `bots/developer/bot.toml`.
    pub path: String,
    pub change: TrustChange,
    /// The version asked about (its SHA-256, or `deleted` for a deletion):
    /// only that version is applied.
    pub sha256: DiskState,
}

/// An `always for the team` answer, proposed as rules for a bot's
/// `bot.toml` (spec §8.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposalAsk {
    pub bot: String,
    /// The file the rules go in, from the factory folder.
    pub file: String,
    pub rules: Vec<String>,
    /// The permission ask whose answer proposed it.
    pub from_approval: i64,
}

/// A change a bot proposes to a skill it uses (spec §5.2).
///
/// Accepting it writes the proposed text as `skills/<skill>/SKILL.md`, if
/// the file is still the one the change was made to; rejecting it changes
/// nothing. The text and that file's version are kept with the proposal,
/// not here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillChangeAsk {
    pub bot: String,
    pub skill: String,
    /// Why, in the bot's words, at most [`MENTION_TEXT`] characters.
    pub reason: String,
    /// Whether the run that proposed it had read content from outside
    /// (spec §16.1).
    pub tainted: bool,
}

impl SkillChangeAsk {
    pub fn new(bot: &str, skill: &str, reason: &str, tainted: bool) -> Self {
        Self {
            bot: bot.into(),
            skill: skill.into(),
            reason: start(reason, MENTION_TEXT),
            tainted,
        }
    }

    /// The file it changes, from the factory folder.
    pub fn file(&self) -> String {
        format!("skills/{}/SKILL.md", self.skill)
    }
}

/// Your answer, as stored with the approval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resolution {
    pub answer: GrantScope,
    /// The command as you edited it, if you did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// The rules the answer granted (run, Mac or team).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
}

impl Resolution {
    /// The answer to a yes-or-no ask: nothing edited, no rules.
    pub fn yes_no(answer: YesNo) -> Self {
        Self {
            answer: match answer {
                YesNo::Yes => GrantScope::Once,
                YesNo::No => GrantScope::Deny,
            },
            command: None,
            rules: Vec::new(),
        }
    }

    /// The status an approval with this answer has.
    pub fn status(&self) -> ApprovalStatus {
        if self.answer.allows() {
            ApprovalStatus::Approved
        } else {
            ApprovalStatus::Rejected
        }
    }
}

/// The approval one of Forge's notices in chat asks, or the one it answers.
///
/// An ask is posted where it arose (spec §8.4). This is stored with the
/// message, beside its words; clients key on it, never on the text. On the
/// wire it is `forge_proto::ApprovalNotice`, the same JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Notice {
    /// It asks approval `id`; `what` is what it asks in a line, without
    /// the bot's reason or how to answer: ``developer asks to run `ls` ``.
    Asks { id: i64, what: String },
    /// It is your answer to approval `id`.
    Answers { id: i64 },
}

/// The answer to an ask that is only yes or no (a budget, a trust ask).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YesNo {
    Yes,
    No,
}

/// How an ask was closed without an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closed {
    /// Its run ended first.
    Expired,
    /// A newer ask took its place.
    Superseded,
}

impl Closed {
    pub fn status(self) -> ApprovalStatus {
        match self {
            Self::Expired => ApprovalStatus::Expired,
            Self::Superseded => ApprovalStatus::Superseded,
        }
    }
}

impl ApprovalKind {
    /// Whether an open ask of this kind stays open when the run that made
    /// it ends: a proposal or a skill change is about a file, not the run.
    pub fn outlives_its_run(self) -> bool {
        matches!(self, Self::Proposal | Self::SkillChange)
    }
}

impl ApprovalStatus {
    pub fn is_open(self) -> bool {
        self == Self::Pending
    }
}

impl GrantScope {
    pub fn allows(self) -> bool {
        self != Self::Deny
    }

    /// Whether the answer keeps a rule beyond this one call.
    pub fn keeps(self) -> bool {
        matches!(self, Self::Run | Self::Mac | Self::Team)
    }

    /// The answer as yes or no: `once` or `deny`; others don't fit.
    pub fn yes_no(self) -> Option<YesNo> {
        match self {
            Self::Once => Some(YesNo::Yes),
            Self::Deny => Some(YesNo::No),
            Self::Run | Self::Mac | Self::Team => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_round_trip() {
        for k in ApprovalKind::ALL {
            assert_eq!(ApprovalKind::parse(k.as_str()), Some(*k));
        }
        for s in GrantScope::ALL {
            assert_eq!(GrantScope::parse(s.as_str()), Some(*s));
        }
        assert_eq!(ApprovalStatus::parse("nope"), None);
        assert!(!GrantScope::Deny.allows() && GrantScope::Once.allows());
    }

    #[test]
    fn only_once_and_deny_answer_yes_or_no() {
        assert_eq!(GrantScope::Once.yes_no(), Some(YesNo::Yes));
        assert_eq!(GrantScope::Deny.yes_no(), Some(YesNo::No));
        for keeps in [GrantScope::Run, GrantScope::Mac, GrantScope::Team] {
            assert_eq!(keeps.yes_no(), None, "{keeps}");
            assert!(keeps.keeps());
        }
        assert_eq!(
            Resolution::yes_no(YesNo::No).status(),
            ApprovalStatus::Rejected
        );
    }

    #[test]
    fn a_permission_ask_is_stored_flat_and_reads_back_only_whole() {
        use serde_json::json;
        let command = PermissionAsk {
            tool: "run_command".into(),
            target: AskTarget::Command {
                line: "cargo test".into(),
                asking: vec!["cargo test".into()],
                cwd: "/p".into(),
                given: vec!["DATABASE_URL".into()],
            },
            reason: Some("check".into()),
            keep: Keep::Rules(vec!["cargo test".into()]),
        };
        let stored = json!({ "tool": "run_command", "command": "cargo test",
            "asking": ["cargo test"], "cwd": "/p", "given": ["DATABASE_URL"], "reason": "check",
            "rules": ["cargo test"] });
        assert_eq!(serde_json::to_value(&command).unwrap(), stored);
        assert_eq!(
            serde_json::from_value::<PermissionAsk>(stored).unwrap(),
            command
        );
        let file = PermissionAsk {
            tool: "delete_file".into(),
            target: AskTarget::File {
                op: FileOp::Write,
                path: "a.txt".into(),
                content: Some("one\ntwo\n".into()),
            },
            reason: None,
            keep: Keep::OnlyOnce("a factory policy asks each time".into()),
        };
        let stored = json!({ "tool": "delete_file", "file_op": "write", "path": "a.txt",
            "content": "one\ntwo\n", "only_once": "a factory policy asks each time" });
        assert_eq!(serde_json::to_value(&file).unwrap(), stored);
        assert_eq!(
            serde_json::from_value::<PermissionAsk>(stored).unwrap(),
            file
        );
        // As M1 stored them: a file ask with the workspace as its `cwd`.
        let older = json!({ "tool": "delete_file", "file_op": "delete", "path": "a.txt",
            "cwd": "/p", "rules": ["files.delete"] });
        serde_json::from_value::<PermissionAsk>(older).expect("an older file ask");

        for bad in [
            json!({ "tool": "t", "cwd": "/p", "rules": ["x"] }),
            json!({ "tool": "t", "command": "ls", "file_op": "delete", "path": "a",
                "rules": ["x"] }),
            json!({ "tool": "t", "file_op": "delete", "rules": ["x"] }),
            json!({ "tool": "t", "path": "a", "rules": ["x"] }),
            json!({ "tool": "t", "file_op": "delete", "path": "a", "asking": ["ls"],
                "rules": ["x"] }),
            json!({ "tool": "t", "file_op": "delete", "path": "a", "given": ["K"],
                "rules": ["x"] }),
            json!({ "tool": "t", "command": "ls", "content": "x", "rules": ["x"] }),
            json!({ "tool": "t", "board": "create_card", "title": "a", "content": "x",
                "rules": ["x"] }),
            json!({ "tool": "t", "board": "comment", "card": 1, "text": "x", "given": ["K"],
                "rules": ["x"] }),
            json!({ "tool": "t", "command": "ls" }),
            json!({ "tool": "t", "command": "ls", "rules": ["ls"], "only_once": "why" }),
            json!({ "tool": "t", "command": "ls", "rules": ["ls"], "granted": true }),
        ] {
            serde_json::from_value::<PermissionAsk>(bad.clone()).expect_err(&bad.to_string());
        }
    }

    #[test]
    fn a_board_ask_is_stored_flat_and_reads_back_only_whole() {
        use serde_json::json;
        let card = PermissionAsk {
            tool: "create_card".into(),
            target: AskTarget::Card {
                project: Some("app".into()),
                title: "Flaky test".into(),
                description: "It fails one run in five.".into(),
                labels: vec!["tests".into()],
                priority: Some(Priority::High),
            },
            reason: Some("found it".into()),
            keep: Keep::Rules(vec!["board.create_card".into()]),
        };
        let stored = json!({ "tool": "create_card", "board": "create_card", "project": "app",
            "title": "Flaky test", "description": "It fails one run in five.",
            "labels": ["tests"], "priority": "high", "reason": "found it",
            "rules": ["board.create_card"] });
        assert_eq!(serde_json::to_value(&card).unwrap(), stored);
        assert_eq!(
            serde_json::from_value::<PermissionAsk>(stored).unwrap(),
            card
        );
        let comment = PermissionAsk {
            tool: "comment_on_card".into(),
            target: AskTarget::Comment {
                card: 3,
                text: "Fixed in abc123".into(),
            },
            reason: None,
            keep: Keep::OnlyOnce("a factory policy asks each time for board.comment".into()),
        };
        let stored = json!({ "tool": "comment_on_card", "board": "comment", "card": 3,
            "text": "Fixed in abc123",
            "only_once": "a factory policy asks each time for board.comment" });
        assert_eq!(serde_json::to_value(&comment).unwrap(), stored);
        assert_eq!(
            serde_json::from_value::<PermissionAsk>(stored).unwrap(),
            comment
        );
        // As M3 stored them: only the title.
        let older = json!({ "tool": "create_card", "board": "create_card", "title": "a",
            "rules": ["board.create_card"] });
        serde_json::from_value::<PermissionAsk>(older).expect("an older card ask");
        // A board ask is one action, whole, and nothing else.
        for bad in [
            json!({ "tool": "t", "board": "comment", "card": 3, "text": "hi",
                "description": "x", "rules": ["x"] }),
            json!({ "tool": "t", "board": "comment", "card": 3, "text": "hi",
                "labels": ["x"], "rules": ["x"] }),
            json!({ "tool": "t", "command": "ls", "priority": "high", "rules": ["x"] }),
            json!({ "tool": "t", "board": "create_card", "rules": ["x"] }),
            json!({ "tool": "t", "board": "create_card", "title": "a", "card": 3,
                "rules": ["x"] }),
            json!({ "tool": "t", "board": "create_card", "title": "a", "command": "ls",
                "rules": ["x"] }),
            json!({ "tool": "t", "board": "create_card", "title": "a", "cwd": "/p",
                "rules": ["x"] }),
            json!({ "tool": "t", "board": "comment", "card": 3, "rules": ["x"] }),
            json!({ "tool": "t", "board": "comment", "text": "hi", "rules": ["x"] }),
            json!({ "tool": "t", "board": "comment", "card": 3, "text": "hi",
                "project": "app", "rules": ["x"] }),
            json!({ "tool": "t", "board": "comment", "card": 3, "text": "hi",
                "file_op": "delete", "path": "a", "rules": ["x"] }),
            json!({ "tool": "t", "board": "move", "card": 3, "rules": ["x"] }),
            json!({ "tool": "t", "title": "a", "rules": ["x"] }),
            json!({ "tool": "t", "command": "ls", "card": 3, "rules": ["x"] }),
            json!({ "tool": "t", "file_op": "delete", "path": "a", "text": "x",
                "rules": ["x"] }),
        ] {
            serde_json::from_value::<PermissionAsk>(bad.clone()).expect_err(&bad.to_string());
        }
    }

    #[test]
    fn a_tool_calls_ask_is_stored_flat_and_reads_back_only_whole() {
        use serde_json::json;
        let call = PermissionAsk {
            tool: "github__get_issue".into(),
            target: AskTarget::Tool {
                server: "github".into(),
                tool: "get_issue".into(),
                arguments: r#"{"id":"7"}"#.into(),
            },
            reason: None,
            keep: Keep::Rules(vec!["github.get_issue".into()]),
        };
        let stored = json!({ "tool": "github__get_issue", "server": "github",
            "mcp_tool": "get_issue", "arguments": r#"{"id":"7"}"#,
            "rules": ["github.get_issue"] });
        assert_eq!(serde_json::to_value(&call).unwrap(), stored);
        assert_eq!(
            serde_json::from_value::<PermissionAsk>(stored).unwrap(),
            call
        );
        for bad in [
            json!({ "tool": "t", "server": "github", "mcp_tool": "x", "rules": ["x"] }),
            json!({ "tool": "t", "server": "github", "arguments": "{}", "rules": ["x"] }),
            json!({ "tool": "t", "server": "github", "mcp_tool": "x", "arguments": "{}",
                "command": "ls", "rules": ["x"] }),
            json!({ "tool": "t", "server": "github", "mcp_tool": "x", "arguments": "{}",
                "file_op": "delete", "path": "a", "rules": ["x"] }),
            json!({ "tool": "t", "server": "github", "mcp_tool": "x", "arguments": "{}",
                "board": "comment", "card": 3, "text": "x", "rules": ["x"] }),
            json!({ "tool": "t", "server": "github", "mcp_tool": "x", "arguments": "{}",
                "given": ["K"], "rules": ["x"] }),
            json!({ "tool": "t", "server": "github", "mcp_tool": "x", "arguments": "{}",
                "cwd": "/p", "rules": ["x"] }),
            json!({ "tool": "t", "command": "ls", "server": "github", "rules": ["x"] }),
        ] {
            serde_json::from_value::<PermissionAsk>(bad.clone()).expect_err(&bad.to_string());
        }
    }

    #[test]
    fn a_notice_says_which_approval_it_asks_or_answers() {
        use serde_json::json;
        let asks = Notice::Asks {
            id: 7,
            what: "developer asks to run `ls`".into(),
        };
        let stored = json!({ "asks": { "id": 7, "what": "developer asks to run `ls`" } });
        assert_eq!(serde_json::to_value(&asks).unwrap(), stored);
        assert_eq!(serde_json::from_value::<Notice>(stored).unwrap(), asks);
        let answers = json!({ "answers": { "id": 7 } });
        assert_eq!(
            serde_json::from_value::<Notice>(answers).unwrap(),
            Notice::Answers { id: 7 }
        );
        for bad in [
            json!({ "closes": { "id": 7 } }),
            json!({ "asks": { "id": 7 } }),
            json!({ "answers": 7 }),
        ] {
            serde_json::from_value::<Notice>(bad.clone()).expect_err(&bad.to_string());
        }
    }

    #[test]
    fn keeping_no_rules_is_only_once() {
        assert_eq!(
            Keep::rules(Vec::new()),
            Keep::OnlyOnce("nothing in it needs a rule now".into())
        );
        assert_eq!(
            Keep::rules(vec!["ls".into()]),
            Keep::Rules(vec!["ls".into()])
        );
    }
}
