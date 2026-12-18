//! Method names, their params and results, and notifications.

use crate::notices::ApprovalNotice;
use crate::status::{
    ApprovalKind, ApprovalStatus, BotStatus, Budget, CardPriority, CheckStatus, FactoryState,
    FileOp, GrantScope, RunStatus, SnapshotKind, StepKind, StepStatus, Trust, TrustChange,
    Visibility, WaitReason,
};
use serde::{Deserialize, Serialize};

/// Method names, `group.verb` (spec §14.2).
pub mod method {
    pub const HELLO: &str = "session.hello";
    pub const PING: &str = "session.ping";
    pub const SUBSCRIBE: &str = "session.subscribe";
    pub const UNSUBSCRIBE: &str = "session.unsubscribe";

    pub const DAEMON_STATUS: &str = "daemon.status";
    pub const DAEMON_RESTART: &str = "daemon.restart";
    pub const DAEMON_DOCTOR: &str = "daemon.doctor";

    pub const FACTORY_LIST: &str = "factory.list";
    pub const FACTORY_REGISTER: &str = "factory.register";
    pub const FACTORY_VALIDATE: &str = "factory.validate";
    pub const FACTORY_RELOAD: &str = "factory.reload";
    pub const FACTORY_INIT: &str = "factory.init";

    pub const CHANNEL_LIST: &str = "channel.list";
    pub const CHANNEL_HISTORY: &str = "channel.history";
    pub const CHANNEL_POST: &str = "channel.post";
    pub const CHANNEL_PREVIEW: &str = "channel.preview";

    pub const BOT_LIST: &str = "bot.list";

    pub const SHELL_RECORD: &str = "shell.record";
    pub const MESSAGE_SHARE: &str = "message.share";

    pub const PROJECT_LIST: &str = "project.list";
    pub const PROJECT_LINK: &str = "project.link";

    pub const RUN_LIST: &str = "run.list";
    pub const RUN_GET: &str = "run.get";
    pub const RUN_CANCEL: &str = "run.cancel";
    pub const RUN_RESUME: &str = "run.resume";
    pub const RUN_DISCARD: &str = "run.discard";

    pub const EVENT_QUERY: &str = "event.query";

    pub const APPROVAL_LIST: &str = "approval.list";
    pub const APPROVAL_GET: &str = "approval.get";
    pub const APPROVAL_RESOLVE: &str = "approval.resolve";
    /// The text a skill change would write, to edit it, or the one of a
    /// file a bot asks to write, to read it whole.
    pub const PROPOSAL_GET: &str = "proposal.get";
    /// Change the text a skill change would write, before you answer it.
    pub const PROPOSAL_EDIT: &str = "proposal.edit";

    pub const BOARD_SHOW: &str = "board.show";
    pub const BOARD_LIST: &str = "board.list";
    pub const CARD_SHOW: &str = "card.show";
    pub const CARD_CREATE: &str = "card.create";
    pub const CARD_EDIT: &str = "card.edit";
    pub const CARD_MOVE: &str = "card.move";
    pub const CARD_COMMENT: &str = "card.comment";
    /// Which runs a comment's `@bot`s would start, to confirm them.
    pub const CARD_COMMENT_PREVIEW: &str = "card.comment_preview";
    pub const CARD_SEARCH: &str = "card.search";

    pub const MEMORY_LIST: &str = "memory.list";
    pub const MEMORY_SEARCH: &str = "memory.search";
    pub const MEMORY_CREATE: &str = "memory.create";
    pub const MEMORY_UPDATE: &str = "memory.update";
    pub const MEMORY_DELETE: &str = "memory.delete";

    pub const ARTIFACT_LIST: &str = "artifact.list";
    pub const ARTIFACT_GET: &str = "artifact.get";
    pub const ARTIFACT_PIN: &str = "artifact.pin";

    /// Only for a bot's session, on a connection that said hello with its
    /// token.
    pub const TOOL_LIST: &str = "tool.list";
    pub const TOOL_CALL: &str = "tool.call";

    pub const GIT_SNAPSHOTS: &str = "git.snapshots";
    pub const GIT_RESTORE: &str = "git.restore";

    pub const SECRET_SET: &str = "secret.set";
    pub const SECRET_LIST: &str = "secret.list";
    pub const SECRET_DELETE: &str = "secret.delete";

    /// The factory's MCP servers, and how each is now.
    pub const MCP_SERVERS: &str = "mcp.servers";
    /// A server's tools, as it lists them now (starting it if it isn't).
    pub const MCP_TOOLS: &str = "mcp.tools";
    /// Start a server and list its tools, to see that it works.
    pub const MCP_TEST: &str = "mcp.test";
    /// Give a server what it needs to let forged in (`/connect`), kept on
    /// this Mac; for a sign-in, the page to sign in on.
    pub const MCP_CONNECT: &str = "mcp.connect";
    /// Wait for a sign-in `mcp.connect` started to finish.
    pub const MCP_CONNECT_WAIT: &str = "mcp.connect_wait";
    /// Remove what this Mac keeps for a server, and stop it.
    pub const MCP_DISCONNECT: &str = "mcp.disconnect";

    /// What starts bots without you typing (spec §9.1), and how each is on
    /// this Mac. Yours alone; a bot's session can't call them.
    pub const AUTOMATION_LIST: &str = "automation.list";
    pub const AUTOMATION_GET: &str = "automation.get";
    /// What last happened to one.
    pub const AUTOMATION_HISTORY: &str = "automation.history";
    /// Switch one on or off on this Mac.
    pub const AUTOMATION_ENABLE: &str = "automation.enable";
    pub const AUTOMATION_DISABLE: &str = "automation.disable";
    /// Start one's bot now, whatever it waits for.
    pub const AUTOMATION_RUN_NOW: &str = "automation.run_now";
    /// Pause them all (the kill switch), and let them start again.
    pub const AUTOMATION_PAUSE_ALL: &str = "automation.pause_all";
    pub const AUTOMATION_RESUME_ALL: &str = "automation.resume_all";

    /// Make a channel (`/new-channel`): written to the factory's
    /// `channels.toml`. Yours alone; a bot's session can't call it.
    pub const CHANNEL_CREATE: &str = "channel.create";
    /// Change a channel in `channels.toml`: what it's for, or its bots.
    /// Yours alone, like making one.
    pub const CHANNEL_UPDATE: &str = "channel.update";

    /// Connect a project to its repository on GitHub with your token, kept
    /// on this Mac, and forget it again. Yours alone; a bot's session can't
    /// call them.
    pub const GITHUB_CONNECT: &str = "github.connect";
    pub const GITHUB_DISCONNECT: &str = "github.disconnect";

    /// Your handle on this Mac (spec §6.2): read it, or set it. Yours
    /// alone; a bot's session can't call them.
    pub const ME_GET: &str = "me.get";
    pub const ME_SET: &str = "me.set";
}

/// Notification names.
pub mod notify {
    /// A stored event, in order, with its sequence number.
    pub const EVENT: &str = "event";
    /// Streaming model output; not stored, not replayed.
    pub const RUN_DELTA: &str = "run.delta";
}

// ------------------------------------------------------------------ session

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HelloParams {
    /// e.g. `forge 0.1.0`
    pub client: String,
    pub protocol: u32,
    /// A bot's session: the token forged made for it. The connection may
    /// then call `tool.*` and nothing else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HelloResult {
    pub daemon_version: String,
    pub protocol: u32,
    pub min_protocol: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PingResult {
    pub now_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SubscribeParams {
    /// Omit when only one factory is registered.
    #[serde(default)]
    pub factory: Option<String>,
    /// Replay stored events after this sequence number, then stream live.
    /// Omit to receive only new events.
    #[serde(default)]
    pub since_seq: Option<i64>,
    /// Also receive `run.delta` notifications.
    #[serde(default)]
    pub deltas: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubscribeResult {
    pub factory: String,
    /// The newest stored event at the time of subscribing.
    pub last_seq: i64,
}

// ------------------------------------------------------------------- daemon

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DaemonStatus {
    pub version: String,
    pub protocol: u32,
    pub pid: u32,
    pub started_at_ms: i64,
    pub data_dir: String,
    pub socket: String,
    pub factories: Vec<FactorySummary>,
    pub active_runs: u32,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RestartParams {
    /// Let running runs reach a step boundary and suspend them first.
    #[serde(default)]
    pub drain: bool,
}

/// One line of `forge doctor`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Check {
    pub name: String,
    pub status: CheckStatus,
    pub detail: String,
}

// ------------------------------------------------------------------ factory

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FactorySummary {
    pub id: String,
    pub name: String,
    pub path: String,
    pub state: FactoryState,
    #[serde(default)]
    pub problem: Option<String>,
    pub bots: u32,
    pub channels: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PathParams {
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InitParams {
    /// An empty or new folder.
    pub path: String,
    pub id: String,
    pub name: String,
    /// The model its bots run in Claude Code, e.g. `sonnet`; none is
    /// Claude Code's default.
    #[serde(default)]
    pub model: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct FactoryParams {
    #[serde(default)]
    pub factory: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Issue {
    pub file: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValidateResult {
    pub ok: bool,
    #[serde(default)]
    pub factory: Option<String>,
    pub issues: Vec<Issue>,
}

// ------------------------------------------------------------ channels, bots

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChannelInfo {
    pub name: String,
    pub members: Vec<String>,
    #[serde(default)]
    pub default_bot: Option<String>,
    /// What the channel is for, if its `channels.toml` says (spec §6.1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions: Option<String>,
}

/// Who you are on this Mac: the handle bots may mention you by, beside
/// `@you`. The answer to `me.get` and `me.set`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeInfo {
    pub handle: Option<String>,
}

/// Your handle to set (`None` clears it): lowercase letters, digits and
/// `-`, starting with a letter; not `you`, `forge` or a bot's id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeSetParams {
    pub handle: Option<String>,
}

/// A channel to make (spec §6.1); the answer is its [`ChannelInfo`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelCreateParams {
    #[serde(default)]
    pub factory: Option<String>,
    /// Lowercase letters, digits and `-`, starting with a letter.
    pub name: String,
    /// Its bots, each once; the first answers messages without an
    /// @mention.
    pub bots: Vec<String>,
    /// What it's for: one paragraph of plain text, at most 500 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions: Option<String>,
}

/// A change to a channel (spec §6.1); the answer is its [`ChannelInfo`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelUpdateParams {
    #[serde(default)]
    pub factory: Option<String>,
    /// A channel of `channels.toml`, never a bot's chat.
    pub name: String,
    pub change: ChannelChange,
}

/// The one thing a `channel.update` changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ChannelChange {
    /// What the channel is for; empty text takes its instructions away.
    Instructions { text: String },
    /// Bots to add to it, each a bot of the factory not in it yet.
    AddBots { bots: Vec<String> },
    /// Bots to take out of it; one bot at least stays.
    RemoveBots { bots: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BotInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub status: BotStatus,
    #[serde(default)]
    pub run: Option<u64>,
    /// How many notes from other bots wait for its next run (spec §5.5).
    #[serde(default)]
    pub notes: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub channel: String,
    /// Messages with a sequence number below this one; omit for the newest.
    #[serde(default)]
    pub before: Option<i64>,
    #[serde(default = "default_limit")]
    pub limit: u32,
}

pub(crate) fn default_limit() -> u32 {
    50
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PostParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub channel: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MessageInfo {
    /// Sequence number within the factory; also the cursor for history.
    pub seq: i64,
    pub id: String,
    pub channel: String,
    /// `you`, or a bot id.
    pub author: String,
    pub author_kind: String,
    pub text: String,
    pub ts_ms: i64,
    /// The run that wrote it, for bot replies and run notices.
    #[serde(default)]
    pub run_id: Option<String>,
    /// For a bot's reply: its number in its run, as on the `run.delta`
    /// pieces it streamed as. Other messages, and replies from before
    /// forged numbered them, have none.
    #[serde(default)]
    pub reply: Option<u32>,
    #[serde(default = "everyone")]
    pub visibility: Visibility,
    /// For a notice from Forge about an approval: the one it asks or
    /// answers. Messages from before forged said so have none.
    #[serde(default)]
    pub approval: Option<ApprovalNotice>,
}

fn everyone() -> Visibility {
    Visibility::All
}

impl MessageInfo {
    /// Hidden from bots until you share it.
    pub fn hidden(&self) -> bool {
        self.visibility == Visibility::Humans
    }
}

/// A command you ran with `!` and what it printed (spec §6.5).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShellRecordParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub channel: String,
    pub command: String,
    /// The folder it ran in.
    pub cwd: String,
    /// What it printed, as plain text.
    pub output: String,
    /// `None` if it was killed by a signal.
    #[serde(default)]
    pub exit_code: Option<i32>,
}

/// Share your shell output with the channel's bots.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MessageShareParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub id: String,
}

/// What posting a message would start, without posting it (the confirm line
/// of spec §6.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PostPreview {
    /// True when the message @mentions anyone but you: then there's
    /// something to confirm. False for a bot chat's own bot, or nothing.
    pub mentioned: bool,
    pub runs: Vec<PlannedRun>,
    #[serde(default)]
    pub unknown_mentions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedRun {
    pub bot: String,
    /// The model it runs in Claude Code; none is Claude Code's default.
    #[serde(default)]
    pub model: Option<String>,
    /// The card it would work as the card's own run: one the message names
    /// as `#62` whose bot this is (spec §6.2). It moves to In progress.
    #[serde(default)]
    pub card: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PostResult {
    pub message: MessageInfo,
    /// Runs started by this message: its @mentions, or a bot chat's bot.
    pub runs: Vec<RunSummary>,
    /// @mentions that don't match a bot.
    #[serde(default)]
    pub unknown_mentions: Vec<String>,
}

// ----------------------------------------------------------------- projects

/// A project and its checkout on this Mac (spec §3, §14.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectInfo {
    pub id: String,
    pub path: String,
    /// Interactive runs work here unless told otherwise.
    pub default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectLinkParams {
    #[serde(default)]
    pub factory: Option<String>,
    /// e.g. `app`
    pub project: String,
    /// The checkout's folder on this Mac.
    pub path: String,
}

// --------------------------------------------------------------------- runs

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunSummary {
    pub number: u64,
    pub id: String,
    pub bot: String,
    pub channel: String,
    pub status: RunStatus,
    #[serde(default)]
    pub wait_reason: Option<WaitReason>,
    pub authorization: String,
    pub mode: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    #[serde(default)]
    pub error: Option<String>,
    pub tokens_in: u64,
    pub tokens_out: u64,
    /// The project the run works on, if any.
    #[serde(default)]
    pub project: Option<String>,
    /// The card it works on, when a card in Ready started it (spec §10.1).
    #[serde(default)]
    pub card: Option<u64>,
    /// It has read untrusted content (spec §16.1).
    #[serde(default)]
    pub tainted: bool,
    /// What it read that tainted it, in a few words each.
    #[serde(default)]
    pub taint_sources: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunParams {
    #[serde(default)]
    pub factory: Option<String>,
    /// The run's number, as in `run #152`.
    pub run: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunListParams {
    #[serde(default)]
    pub factory: Option<String>,
    #[serde(default = "default_limit")]
    pub limit: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepInfo {
    pub n: u32,
    pub kind: StepKind,
    /// The tool a `tool_call` step ran.
    #[serde(default)]
    pub tool: Option<String>,
    pub status: StepStatus,
    pub started_at_ms: i64,
    #[serde(default)]
    pub finished_at_ms: Option<i64>,
    #[serde(default)]
    pub summary: Option<String>,
    /// The secrets its command was given, by name.
    #[serde(default)]
    pub secrets: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunDetail {
    pub run: RunSummary,
    pub steps: Vec<StepInfo>,
    pub config_snapshot: String,
    /// The folder the run works in (your checkout for interactive runs).
    #[serde(default)]
    pub workspace: Option<String>,
}

/// A piece of a bot's reply as the model writes it (spec §14.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunDelta {
    pub factory: String,
    pub run: u64,
    pub run_id: String,
    /// The reply it's a piece of: its run's first is 0, each next one more.
    /// The reply's stored message carries the same number. forged before
    /// numbering replies sent none: 0.
    #[serde(default)]
    pub reply: u32,
    pub bot: String,
    pub channel: String,
    pub text: String,
}

// ---------------------------------------------------------------- approvals

/// Something waiting on you (spec §3, §8.4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApprovalInfo {
    pub id: u64,
    pub status: ApprovalStatus,
    /// The run that waits for it, as in `run #152`.
    #[serde(default)]
    pub run: Option<u64>,
    /// The bot that asked, or `forge`.
    pub requested_by: String,
    /// Where it was asked.
    #[serde(default)]
    pub channel: Option<String>,
    /// What is asked.
    pub ask: Ask,
    /// The answer given, once answered.
    #[serde(default)]
    pub answer: Option<GrantScope>,
    pub created_at_ms: i64,
}

/// What an approval asks, tagged with its kind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Ask {
    /// A call the bot's rules don't allow: answered with any grant scope.
    Permission(PermissionAsk),
    /// A budget reached: `once` continues with one more allotment, `deny`
    /// stops the run.
    Budget(BudgetAsk),
    /// A factory file changed: `once` applies the change, `deny` keeps the
    /// version in force.
    Trust(TrustAsk),
    /// Rules proposed for the team.
    Proposal(ProposalAsk),
    /// A bot mentioned you: `once` (seen) or `deny` (dismissed) clears it,
    /// and nothing else happens.
    Mention(MentionAsk),
    /// A bot asked another bot for work: `once` starts that bot with your
    /// approval, `deny` starts nothing.
    RunStart(RunStartAsk),
    /// A change a bot proposes to one of its skills, a proposal: `once`
    /// writes it, `deny` changes nothing.
    SkillChange(SkillChangeAsk),
    /// An MCP server's tools: `once` offers these versions to bots, `deny`
    /// leaves them out.
    McpTools(crate::McpToolsAsk),
}

impl Ask {
    pub fn kind(&self) -> ApprovalKind {
        match self {
            Self::Permission(_) => ApprovalKind::Permission,
            Self::Budget(_) => ApprovalKind::Budget,
            Self::Trust(_) => ApprovalKind::Trust,
            Self::Proposal(_) => ApprovalKind::Proposal,
            Self::SkillChange(_) => ApprovalKind::SkillChange,
            Self::McpTools(_) => ApprovalKind::McpTools,
            Self::Mention(_) => ApprovalKind::Mention,
            Self::RunStart(_) => ApprovalKind::RunStart,
        }
    }
}

/// A change a bot proposes to a skill it uses (spec §5.2): what it would
/// change in the file as it is now, as a diff, folded around the changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillChangeAsk {
    pub bot: String,
    pub skill: String,
    /// The file it changes, from the factory folder.
    pub file: String,
    /// Why, in the bot's words.
    pub reason: String,
    /// Whether the run that proposed it had read content from outside.
    pub tainted: bool,
    /// From the file as it is to the proposed text: the changed lines with
    /// a few around them; `gap` lines stand for unchanged ones left out.
    #[serde(default)]
    pub diff: Vec<DiffLine>,
    /// Changed lines left out of `diff`, which is cut when long.
    #[serde(default)]
    pub more: u32,
    /// Whether the file changed since the proposal was made: accepting it
    /// is refused then.
    #[serde(default)]
    pub stale: bool,
}

/// One line of a diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiffLine {
    pub kind: DiffKind,
    /// Its number in the new text (`kept`, `added`) or the old (`removed`);
    /// for a `gap`, how many unchanged lines it stands for.
    pub line: u32,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffKind {
    Kept,
    Added,
    Removed,
    Gap,
}

/// What a write a bot asks to do would change in its file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AskedWrite {
    /// Whether there's no such file yet.
    pub new: bool,
    /// Whether the file would hold nothing.
    pub empty: bool,
    /// How many lines are new, and how many of the old go.
    pub added: u32,
    pub removed: u32,
    /// Like [`SkillChangeAsk::diff`].
    pub diff: Vec<DiffLine>,
    /// Changed lines left out of `diff`, which is cut when long:
    /// `proposal.get` has the whole text.
    pub more: u32,
}

/// The text a skill change, or a file a bot asks to write, would have
/// (`proposal.get`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProposalText {
    /// The proposal's approval.
    pub id: u64,
    /// The file it would write, from the factory folder or the run's.
    pub file: String,
    pub content: String,
}

/// Your text for a skill change (`proposal.edit`): it replaces the bot's,
/// checked as the bot's was, and the proposal still waits for your answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProposalEditParams {
    #[serde(default)]
    pub factory: Option<String>,
    /// The proposal's approval.
    pub id: u64,
    pub content: String,
}

/// A bot that mentioned you (`@you`, or your handle) in what it said.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MentionAsk {
    pub bot: String,
    pub channel: String,
    /// The run that said it, by number.
    pub run: i64,
    /// What it said, cut to 500 characters; the whole message is in the
    /// channel.
    pub text: String,
    /// The run had read untrusted content when it said it: shown as `!`.
    #[serde(default)]
    pub tainted: bool,
}

/// A request for work from one bot to another: an `@bot` a bot wrote
/// (spec §5.5, §6.2). Approving it starts `bot` in `channel`, asked by the
/// message that mentions it.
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
    /// What the message says: all of it while the ask waits for you, as the
    /// bot it starts reads all of it; its first 500 characters after.
    pub text: String,
    /// Whose words the message is: a bot's, or from outside.
    pub trust: Trust,
    /// The model the bot would run on, as a confirm line says it.
    #[serde(default)]
    pub model: Option<String>,
    /// The project whose checkout the run would work in; `None` for none.
    #[serde(default)]
    pub project: Option<String>,
    /// The run had read untrusted content when it wrote the message: shown
    /// as `!`.
    #[serde(default)]
    pub tainted: bool,
}

/// Rules an `always for the team` answer proposes for a bot's `bot.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProposalAsk {
    pub bot: String,
    /// The file the rules go in, from the factory folder.
    pub file: String,
    pub rules: Vec<String>,
    /// The permission ask whose answer proposed them.
    pub from_approval: u64,
}

/// A run that reached one of its budgets (spec §7.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BudgetAsk {
    pub budget: Budget,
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
    /// The SHA-256 of the version asked about (`deleted` for a deletion):
    /// only that version is applied.
    pub sha256: String,
    /// What the change is: from the version in force to the one asked
    /// about, like [`SkillChangeAsk::diff`]. Empty if it can't be shown.
    #[serde(default)]
    pub diff: Vec<DiffLine>,
    /// Changed lines left out of `diff`, which is cut when long.
    #[serde(default)]
    pub more: u32,
    /// Whether the file changed again since it was asked about: trusting it
    /// is refused then, and it's asked about anew.
    #[serde(default)]
    pub stale: bool,
}

/// A bot asking for something its rules don't allow (spec §8.4): what it
/// would do, the bot's reason, and what an `always` answer would keep.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PermissionAsk {
    /// The tool called, e.g. `run_command` or `delete_file`.
    pub tool: String,
    pub target: AskTarget,
    /// Why the bot says it needs it.
    #[serde(default)]
    pub reason: Option<String>,
    pub keep: Keep,
}

impl PermissionAsk {
    /// Whether an answer that keeps a rule (run, Mac, team) can be given.
    pub fn keepable(&self) -> bool {
        matches!(self.keep, Keep::Rules(_))
    }

    /// Whether it works on this Mac as whoever the run works as: you, in
    /// an interactive run (spec §8.6). A bot writes on the board as itself,
    /// and an MCP server's tool acts as the server does.
    pub fn works_as_the_run(&self) -> bool {
        matches!(
            self.target,
            AskTarget::Command { .. } | AskTarget::File { .. }
        )
    }
}

/// A command of an asked line, and the secrets it would be given, by name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GivenTo {
    pub command: String,
    pub secrets: Vec<String>,
}

/// What a permission ask would do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AskTarget {
    /// A command line as Forge parsed it and would run it, in `cwd`, with
    /// its own line breaks and tabs: a client shows where they are;
    /// `asking` are the commands in it that aren't allowed yet, `given`
    /// the ones that would be given a secret. Only a command can be edited
    /// before it's answered.
    Command {
        line: String,
        asking: Vec<String>,
        cwd: String,
        #[serde(default)]
        given: Vec<GivenTo>,
    },
    /// A file action on a path in the run's workspace; of a write, what it
    /// would change there, unless forged can't tell.
    File {
        op: FileOp,
        path: String,
        #[serde(default)]
        write: Option<AskedWrite>,
    },
    /// A card the bot would make, in Backlog of `project`'s board (the
    /// factory's own when `None`), as the bot; of a long description, the
    /// start, saying how long it is.
    Card {
        #[serde(default)]
        project: Option<String>,
        title: String,
        #[serde(default)]
        description: String,
        #[serde(default)]
        labels: Vec<String>,
        #[serde(default)]
        priority: Option<CardPriority>,
    },
    /// A comment the bot would write on card `card`, as the bot: the start
    /// of a long one, saying how long it is.
    Comment { card: u64, text: String },
    /// A call of an MCP server's tool, with its arguments as JSON, whole:
    /// an OK covers all of them.
    Tool {
        server: String,
        tool: String,
        arguments: String,
    },
}

/// What an answer that keeps a rule would keep.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Keep {
    /// These rules, e.g. `npx playwright test …` or `files.delete`.
    Rules(Vec<String>),
    /// Nothing: only once or deny can be answered, for this reason.
    OnlyOnce(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApprovalListParams {
    #[serde(default)]
    pub factory: Option<String>,
    /// Only pending ones unless set.
    #[serde(default)]
    pub all: bool,
    #[serde(default = "default_limit")]
    pub limit: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApprovalParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub id: u64,
}

/// Your answer to an ask (spec §8.4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovalResolveParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub id: u64,
    pub answer: GrantScope,
    /// The command as you edited it; it runs instead, checked again.
    #[serde(default)]
    pub command: Option<String>,
}

// ------------------------------------------------------------------ git

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GitSnapshotsParams {
    #[serde(default)]
    pub factory: Option<String>,
    #[serde(default = "default_limit")]
    pub limit: u32,
}

/// Restore a snapshot (spec §8.6, `/git restore`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GitRestoreParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub id: u64,
}

/// A snapshot saved before a destructive git command.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotInfo {
    pub id: u64,
    pub kind: SnapshotKind,
    /// The command it was saved before.
    pub command: String,
    pub repo: String,
    pub branch: Option<String>,
    pub git_ref: String,
    /// The run whose command it was saved before.
    pub run: Option<u64>,
    pub created_at_ms: i64,
    pub restored: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RestoreResult {
    pub restored: SnapshotInfo,
    /// What was there before the restore, saved so it can be undone.
    pub before: SnapshotInfo,
}

#[cfg(test)]
mod tests;
