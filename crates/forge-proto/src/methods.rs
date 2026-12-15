//! Method names, their params and results, and notifications.

use crate::notices::ApprovalNotice;
use crate::status::{
    ApprovalKind, ApprovalStatus, BotStatus, Budget, CheckStatus, FactoryState, FileOp, GrantScope,
    RunStatus, SnapshotKind, StepKind, StepStatus, TrustChange, Visibility, WaitReason,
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

    pub const BOARD_SHOW: &str = "board.show";
    pub const BOARD_LIST: &str = "board.list";
    pub const CARD_SHOW: &str = "card.show";
    pub const CARD_CREATE: &str = "card.create";
    pub const CARD_EDIT: &str = "card.edit";
    pub const CARD_MOVE: &str = "card.move";
    pub const CARD_COMMENT: &str = "card.comment";
    pub const CARD_SEARCH: &str = "card.search";

    /// Only for a bot's session, on a connection that said hello with its
    /// token.
    pub const TOOL_LIST: &str = "tool.list";
    pub const TOOL_CALL: &str = "tool.call";

    pub const GIT_SNAPSHOTS: &str = "git.snapshots";
    pub const GIT_RESTORE: &str = "git.restore";

    pub const SECRET_SET: &str = "secret.set";
    pub const SECRET_LIST: &str = "secret.list";
    pub const SECRET_DELETE: &str = "secret.delete";

    /// Make a channel (`/new-channel`): written to the factory's
    /// `channels.toml`. Yours alone; a bot's session can't call it.
    pub const CHANNEL_CREATE: &str = "channel.create";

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
    /// True when the message @mentions bots; false when the default bot answers.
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
    /// The card it works on, when a card in Ready started it (spec §10.1).
    #[serde(default)]
    pub card: Option<u64>,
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
}

impl Ask {
    pub fn kind(&self) -> ApprovalKind {
        match self {
            Self::Permission(_) => ApprovalKind::Permission,
            Self::Budget(_) => ApprovalKind::Budget,
            Self::Trust(_) => ApprovalKind::Trust,
            Self::Proposal(_) => ApprovalKind::Proposal,
            Self::Mention(_) => ApprovalKind::Mention,
        }
    }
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

    /// Whether it asks for a board action, which a bot does as itself.
    pub fn target_is_board(&self) -> bool {
        matches!(
            self.target,
            AskTarget::Card { .. } | AskTarget::Comment { .. }
        )
    }
}

/// What a permission ask would do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AskTarget {
    /// A command line as Forge parsed it and would run it, in `cwd`;
    /// `asking` are the commands in it that aren't allowed yet. Only a
    /// command can be edited before it's answered.
    Command {
        line: String,
        asking: Vec<String>,
        cwd: String,
    },
    /// A file action on a path in the run's workspace.
    File { op: FileOp, path: String },
    /// A card the bot would make, in Backlog of `project`'s board (the
    /// factory's own when `None`), as the bot.
    Card {
        #[serde(default)]
        project: Option<String>,
        title: String,
    },
    /// A comment the bot would write on card `card`, as the bot: the start
    /// of a long one, saying how long it is.
    Comment { card: u64, text: String },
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_channel_to_make_has_a_name_and_bots_and_nothing_else() {
        let ok: ChannelCreateParams =
            serde_json::from_value(json!({ "name": "ops", "bots": ["ops", "qa"] })).unwrap();
        assert_eq!((ok.name.as_str(), ok.bots.len()), ("ops", 2));
        for bad in [
            json!({ "name": "ops" }),
            json!({ "bots": ["ops"] }),
            json!({ "name": "ops", "bots": "ops" }),
            json!({ "name": "ops", "bots": ["ops"], "members": ["qa"] }),
            json!({ "name": "ops", "bots": ["ops"], "default_bot": "qa" }),
        ] {
            serde_json::from_value::<ChannelCreateParams>(bad.clone()).expect_err(&bad.to_string());
        }
    }

    #[test]
    fn an_answer_is_one_of_the_five_and_nothing_else() {
        let ok: ApprovalResolveParams =
            serde_json::from_value(json!({ "id": 3, "answer": "run", "command": "cargo test" }))
                .unwrap();
        assert_eq!(ok.answer, GrantScope::Run);
        for bad in [
            json!({ "id": 3, "answer": "always" }),
            json!({ "id": 3, "answer": "Run" }),
            json!({ "id": 3 }),
            json!({ "id": 3, "answer": "once", "rule": "rm …" }),
            json!({ "id": -1, "answer": "once" }),
        ] {
            serde_json::from_value::<ApprovalResolveParams>(bad.clone())
                .expect_err(&bad.to_string());
        }
    }

    #[test]
    fn an_ask_carries_its_kind_and_only_its_own_fields() {
        let trust = json!({
            "kind": "trust",
            "path": "bots/developer/bot.toml",
            "change": "new",
            "sha256": "ab"
        });
        let ask: Ask = serde_json::from_value(trust.clone()).unwrap();
        assert_eq!(ask.kind(), ApprovalKind::Trust);
        assert_eq!(serde_json::to_value(&ask).unwrap(), trust, "round trip");
        let budget =
            json!({ "kind": "budget", "budget": "tool_calls", "reached": "r", "more": "m" });
        let ask: Ask = serde_json::from_value(budget).unwrap();
        assert_eq!(ask.kind(), ApprovalKind::Budget);
        for bad in [
            json!({ "kind": "gate", "path": "x" }),
            json!({ "path": "x", "change": "new", "sha256": "ab" }),
            json!({ "kind": "trust", "path": "x", "change": "moved", "sha256": "ab" }),
            json!({ "kind": "trust", "path": "x", "change": "new", "sha256": "ab", "apply": true }),
            json!({ "kind": "budget", "budget": "money", "reached": "r", "more": "m" }),
            json!({ "kind": "permission", "tool": "t", "target": { "kind": "file",
                "op": "chmod", "path": "a" }, "keep": { "rules": ["x"] } }),
        ] {
            serde_json::from_value::<Ask>(bad.clone()).expect_err(&bad.to_string());
        }
    }

    #[test]
    fn a_restore_names_one_snapshot_and_nothing_else() {
        let ok: GitRestoreParams = serde_json::from_value(json!({ "id": 3 })).unwrap();
        assert_eq!(ok.id, 3);
        for bad in [
            json!({}),
            json!({ "id": -1 }),
            json!({ "id": 3, "force": true }),
        ] {
            assert!(
                serde_json::from_value::<GitRestoreParams>(bad.clone()).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_permission_ask_is_a_command_a_file_action_a_card_or_a_comment() {
        let command = json!({
            "tool": "run_command",
            "target": { "kind": "command", "line": "cargo test", "asking": ["cargo test"],
                "cwd": "/p" },
            "keep": { "rules": ["cargo test"] }
        });
        let ask: PermissionAsk = serde_json::from_value(command.clone()).unwrap();
        assert!(ask.keepable());
        let file = json!({
            "tool": "delete_file",
            "target": { "kind": "file", "op": "delete", "path": "a.txt" },
            "reason": "tidy",
            "keep": { "only_once": "a factory policy asks each time" }
        });
        let ask: PermissionAsk = serde_json::from_value(file.clone()).unwrap();
        assert!(!ask.keepable());
        assert_eq!(serde_json::to_value(&ask).unwrap(), file, "round trip");
        for target in [
            json!({ "kind": "card", "project": "app", "title": "Flaky test" }),
            json!({ "kind": "card", "project": null, "title": "Flaky test" }),
            json!({ "kind": "comment", "card": 3, "text": "Fixed" }),
        ] {
            let board = json!({ "tool": "t", "target": target, "reason": null,
                "keep": { "rules": ["board.comment"] } });
            let ask: PermissionAsk = serde_json::from_value(board.clone()).unwrap();
            assert_eq!(serde_json::to_value(&ask).unwrap(), board, "round trip");
        }
        let target = json!({ "kind": "file", "op": "delete", "path": "a" });
        let keep = json!({ "rules": ["x"] });
        for bad in [
            json!({ "tool": "t", "target": target, "keep": keep, "granted": true }),
            json!({ "tool": "t", "target": target }),
            json!({ "tool": "t", "keep": keep }),
            json!({ "tool": "t", "target": { "kind": "file", "op": "delete", "path": "a",
                "cwd": "/p" }, "keep": keep }),
            json!({ "tool": "t", "target": { "kind": "file", "op": "chmod", "path": "a" },
                "keep": keep }),
            json!({ "tool": "t", "target": { "kind": "command", "line": "ls" }, "keep": keep }),
            json!({ "tool": "t", "target": { "kind": "url", "path": "a" }, "keep": keep }),
            json!({ "tool": "t", "target": { "kind": "card" }, "keep": keep }),
            json!({ "tool": "t", "target": { "kind": "card", "title": "a", "column": "ready" },
                "keep": keep }),
            json!({ "tool": "t", "target": { "kind": "card", "title": "a", "author": "you" },
                "keep": keep }),
            json!({ "tool": "t", "target": { "kind": "comment", "card": 3 }, "keep": keep }),
            json!({ "tool": "t", "target": { "kind": "comment", "card": -3, "text": "a" },
                "keep": keep }),
            json!({ "tool": "t", "target": { "kind": "comment", "card": 3, "text": "a",
                "trust": "you" }, "keep": keep }),
            json!({ "tool": "t", "target": target, "keep": { "rules": ["x"],
                "only_once": "why" } }),
            json!({ "tool": "t", "target": target, "keep": { "all": true } }),
        ] {
            serde_json::from_value::<PermissionAsk>(bad.clone()).expect_err(&bad.to_string());
        }
    }

    #[test]
    fn a_replys_pieces_and_its_message_carry_its_number() {
        let piece = json!({ "factory": "acme", "run": 3, "run_id": "r1", "reply": 2,
            "bot": "developer", "channel": "all", "text": "Hi" });
        let d: RunDelta = serde_json::from_value(piece.clone()).unwrap();
        assert_eq!(d.reply, 2);
        assert_eq!(serde_json::to_value(&d).unwrap(), piece, "round trip");
        let reply = json!({ "seq": 3, "id": "m3", "channel": "all", "author": "developer",
            "author_kind": "bot", "text": "Hi", "ts_ms": 1, "run_id": "r1", "reply": 2,
            "visibility": "all", "approval": null });
        let m: MessageInfo = serde_json::from_value(reply.clone()).unwrap();
        assert_eq!(m.reply, Some(2));
        assert_eq!(serde_json::to_value(&m).unwrap(), reply, "round trip");
        for bad in [
            json!(-1),
            json!(1.5),
            json!("2"),
            json!(u64::from(u32::MAX) + 1),
        ] {
            let mut piece = piece.clone();
            piece["reply"] = bad.clone();
            serde_json::from_value::<RunDelta>(piece).expect_err(&bad.to_string());
            let mut reply = reply.clone();
            reply["reply"] = bad.clone();
            serde_json::from_value::<MessageInfo>(reply).expect_err(&bad.to_string());
        }
    }

    #[test]
    fn pieces_and_messages_from_before_replies_were_numbered_still_read() {
        let d: RunDelta = serde_json::from_value(json!({ "factory": "acme", "run": 3,
            "run_id": "r1", "bot": "developer", "channel": "all", "text": "Hi" }))
        .unwrap();
        assert_eq!(d.reply, 0);
        let m: MessageInfo = serde_json::from_value(json!({ "seq": 3, "id": "m3",
            "channel": "all", "author": "developer", "author_kind": "bot", "text": "Hi",
            "ts_ms": 1, "run_id": "r1" }))
        .unwrap();
        assert_eq!(m.reply, None);
    }

    #[test]
    fn params_and_asks_refuse_fields_they_dont_know() {
        fn both<T: serde::de::DeserializeOwned + std::fmt::Debug>(
            ok: serde_json::Value,
            field: &str,
        ) {
            if let Err(e) = serde_json::from_value::<T>(ok.clone()) {
                panic!("{ok}: {e}");
            }
            let mut extra = ok;
            extra[field] = json!(true);
            serde_json::from_value::<T>(extra.clone()).expect_err(&extra.to_string());
        }
        both::<ShellRecordParams>(
            json!({ "channel": "all", "command": "ls", "cwd": "/p", "output": "" }),
            "shared",
        );
        both::<MessageShareParams>(json!({ "id": "m1" }), "channel");
        let proposal = json!({ "bot": "developer", "file": "bots/developer/bot.toml",
            "rules": ["cargo test"], "from_approval": 3 });
        both::<ProposalAsk>(proposal.clone(), "accepted");
        let budget = json!({ "budget": "tool_calls", "reached": "r", "more": "m" });
        both::<BudgetAsk>(budget.clone(), "limit");
        // Inside an ask too, where its kind is a field.
        for (kind, mut fields) in [("proposal", proposal), ("budget", budget)] {
            fields["kind"] = json!(kind);
            both::<Ask>(fields, "granted");
        }
    }
}
