//! Method names, their params and results, and notifications.

use crate::notices::ApprovalNotice;
use crate::status::{
    BotStatus, CheckStatus, FactoryState, RunStatus, StepKind, StepStatus, Visibility, WaitReason,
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
    /// Make a linked project the one runs work in when none is named.
    pub const PROJECT_DEFAULT: &str = "project.default";
    /// Forget where a project is on this Mac; its cards and runs stay.
    pub const PROJECT_UNLINK: &str = "project.unlink";

    /// The Chrome extension's one request (ADR 37): what the last page
    /// said, and which is next.
    pub const READER_NEXT: &str = "reader.next";
    /// Read one page in the Chrome the extension is in.
    pub const READER_READ: &str = "reader.read";
    /// Take a step in a tab that stays open there (ADR 43).
    pub const READER_STEP: &str = "reader.step";
    pub const READER_STATUS: &str = "reader.status";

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
    pub const ROUTINE_LIST: &str = "routine.list";
    pub const ROUTINE_GET: &str = "routine.get";
    /// What last happened to one.
    pub const ROUTINE_HISTORY: &str = "routine.history";
    /// Switch one on or off on this Mac.
    pub const ROUTINE_ENABLE: &str = "routine.enable";
    pub const ROUTINE_DISABLE: &str = "routine.disable";
    /// Start one's bot now, whatever it waits for.
    pub const ROUTINE_RUN_NOW: &str = "routine.run_now";
    /// Pause them all (the kill switch), and let them start again.
    pub const ROUTINE_PAUSE_ALL: &str = "routine.pause_all";
    pub const ROUTINE_RESUME_ALL: &str = "routine.resume_all";

    /// Workflow runs (spec §9.2). Yours alone; a bot's session can't call
    /// them. Start one of the factory's workflows.
    pub const USAGE_SUMMARY: &str = "usage.summary";
    pub const WORKFLOW_START: &str = "workflow.start";
    /// One workflow run, with each attempt at its steps.
    pub const WORKFLOW_GET_RUN: &str = "workflow.get_run";
    /// The factory's workflows, as its files say.
    pub const WORKFLOW_LIST: &str = "workflow.list";
    /// The newest workflow runs, newest first.
    pub const WORKFLOW_RUNS: &str = "workflow.runs";
    /// A running workflow run starts no step more until you resume it.
    pub const WORKFLOW_PAUSE: &str = "workflow.pause";
    /// A paused workflow run goes on, its steps' attempts counted afresh.
    pub const WORKFLOW_RESUME: &str = "workflow.resume";
    /// A workflow run ends, and its step's run is stopped.
    pub const WORKFLOW_CANCEL: &str = "workflow.cancel";

    /// Templates (spec §13.2, ADR 21). Yours alone; a bot's session can't
    /// call them. Read a template's commit and show all installing it
    /// would write; nothing is written.
    pub const TEMPLATE_PREVIEW: &str = "template.preview";
    /// Install the commit you previewed, if its files are the ones you saw.
    pub const TEMPLATE_INSTALL: &str = "template.install";
    /// The templates installed, as `forge.lock` pins them.
    pub const TEMPLATE_LIST: &str = "template.list";
    /// An installed template brought to a newer commit (ADR 26): shown,
    /// nothing written; or, given the commit and digest it showed, applied.
    pub const TEMPLATE_UPDATE: &str = "template.update";
    /// First launch (spec §13.1, ADR 22), yours alone like templates: the
    /// built-in `starter` template's bots, ticked or not by what Forge
    /// reads in your project's folder, with your OK, and what you said.
    pub const STARTER_SUGGEST: &str = "starter.suggest";
    /// Write bots of the built-in `starter` template into the factory as
    /// its own.
    pub const STARTER_ADD: &str = "starter.add";
    /// Setup runs (spec §6.3, ADR 23), yours alone: every bot with a setup
    /// and where it is.
    pub const SETUP_LIST: &str = "setup.list";
    /// Start a bot's setup run; nothing else starts one.
    pub const SETUP_START: &str = "setup.start";
    /// Put a bot's open setup off: it waits until you start it again.
    pub const SETUP_LATER: &str = "setup.later";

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
    /// The file forged was started from, as it was then; `None` from one
    /// that doesn't say yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<crate::ProgramFile>,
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

/// The one thing a `channel.update` changes, or the channel taken out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ChannelChange {
    /// What the channel is for; empty text takes its instructions away.
    Instructions { text: String },
    /// Bots to add to it, each a bot of the factory not in it yet.
    AddBots { bots: Vec<String> },
    /// Bots to take out of it; one bot at least stays.
    RemoveBots { bots: Vec<String> },
    /// Take the channel out of `channels.toml`; the answer is the channel
    /// as it was. Its messages stay. A forged from before refuses it as
    /// invalid params.
    #[expect(
        clippy::empty_enum_variants_with_brackets,
        reason = "braced, serde refuses a field beside its kind; a unit variant takes any"
    )]
    Remove {},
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
    /// Where: a channel's name, a bot's chat as `@qa`, or a card as `#62`.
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
    /// Where: a channel's name, a bot's chat as `@qa`, or a card as `#62`.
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
    /// something to confirm. False for the bot that answers what names
    /// nobody, or nothing.
    pub mentioned: bool,
    /// Where it goes: where it's written, or to the card it names, if it
    /// starts or continues the work there (spec §6.2). Empty from a forged
    /// that always leaves it where it's written.
    #[serde(default)]
    pub channel: String,
    pub runs: Vec<PlannedRun>,
    /// What comes of it that no run says, in Forge's words: a card's
    /// workflow works on it, or it waits for what works on the card.
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub unknown_mentions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedRun {
    pub bot: String,
    /// The model it runs in Claude Code; none is Claude Code's default.
    #[serde(default)]
    pub model: Option<String>,
    /// The card whose work it would start, being its bot (spec §6.2): the
    /// card's workflow, if it has one, else a run. It moves to In progress.
    #[serde(default)]
    pub card: Option<u64>,
    /// The project it would work on, if that isn't the default one: the
    /// cards the message names are on it.
    #[serde(default)]
    pub project: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PostResult {
    /// It, in the place it went to.
    pub message: MessageInfo,
    /// Runs started by this message: its @mentions, or a bot chat's bot.
    pub runs: Vec<RunSummary>,
    /// What came of it that no run says, as in [`PostPreview`].
    #[serde(default)]
    pub note: Option<String>,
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

/// `project.default`: the project to make the default on this Mac, one
/// linked here. Answers with it as it is now, a [`ProjectInfo`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectDefaultParams {
    #[serde(default)]
    pub factory: Option<String>,
    /// e.g. `app`
    pub project: String,
}

/// `project.unlink`: the project whose folder to forget on this Mac.
///
/// Answers with it as it was, a [`ProjectInfo`]. Refused while a run or a
/// workflow run in it hasn't ended, and for the default one while others
/// are linked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectUnlinkParams {
    #[serde(default)]
    pub factory: Option<String>,
    /// e.g. `app`
    pub project: String,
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
    /// The routine that started it, or the run that led to it.
    #[serde(default)]
    pub routine: Option<String>,
    /// How the message that asked for it begins, if one did. Only
    /// `run.list` says it, and `said`.
    #[serde(default)]
    pub asked: Option<String>,
    /// How the last thing its bot wrote in its channel begins, which says
    /// of a run that completed what came of it.
    #[serde(default)]
    pub said: Option<String>,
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
    /// How many of the newest are listed. Those that haven't ended are
    /// listed after them, however old they are.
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
    /// The last thing its bot wrote in its channel, whole.
    #[serde(default)]
    pub said: Option<String>,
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

#[cfg(test)]
mod tests;
