//! Method names, their params and results, and notifications.

use crate::status::{
    BotStatus, CheckStatus, FactoryState, RunStatus, StepKind, StepStatus, WaitReason,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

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

    pub const PROJECT_LIST: &str = "project.list";
    pub const PROJECT_LINK: &str = "project.link";

    pub const RUN_LIST: &str = "run.list";
    pub const RUN_GET: &str = "run.get";
    pub const RUN_CANCEL: &str = "run.cancel";
    pub const RUN_RESUME: &str = "run.resume";
    pub const RUN_DISCARD: &str = "run.discard";

    pub const EVENT_QUERY: &str = "event.query";

    pub const SECRET_SET: &str = "secret.set";
    pub const SECRET_LIST: &str = "secret.list";
    pub const SECRET_DELETE: &str = "secret.delete";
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
    /// `xai` or `fake`.
    pub provider: String,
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
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BotInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub avatar: String,
    pub status: BotStatus,
    #[serde(default)]
    pub run: Option<u64>,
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

fn default_limit() -> u32 {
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
}

/// What posting a message would start, without posting it (the confirm line
/// of spec §6.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PostPreview {
    /// True when the message @mentions bots; false when the default bot answers.
    pub mentioned: bool,
    pub runs: Vec<PlannedRun>,
    #[serde(default)]
    pub unknown_mentions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedRun {
    pub bot: String,
    pub provider: String,
    pub model: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PostResult {
    pub message: MessageInfo,
    /// Runs started by this message (its @mentions or the channel's default bot).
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

// ------------------------------------------------------------------- events

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventQueryParams {
    #[serde(default)]
    pub factory: Option<String>,
    #[serde(default)]
    pub after_seq: Option<i64>,
    #[serde(default = "default_limit")]
    pub limit: u32,
}

/// A stored event (the outbox and audit log, spec §15.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventRecord {
    pub seq: i64,
    pub factory: String,
    pub ts_ms: i64,
    /// e.g. `message.posted`, `run.started`, `run.interrupted`.
    pub kind: String,
    /// What the event is about, e.g. `run:152` or `channel:all`.
    pub subject: String,
    pub data: Value,
}

/// Streaming model output for one run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunDelta {
    pub factory: String,
    pub run: u64,
    pub run_id: String,
    pub bot: String,
    pub channel: String,
    pub text: String,
}

// ------------------------------------------------------------------ secrets

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecretSetParams {
    /// e.g. `xai`
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecretNameParams {
    pub name: String,
}

/// Names only; values never leave forged.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecretInfo {
    pub name: String,
    pub present: bool,
    /// `keychain`, `file` or `env`.
    pub source: Option<String>,
}
