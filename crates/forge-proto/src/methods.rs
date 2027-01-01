//! Method names, their params and results, and notifications.

use crate::arrivals::CardNews;
use crate::deleted_bots::DeletedBot;
use crate::notices::{ApprovalNotice, AskEnded};
use crate::status::{
    BotStatus, CheckStatus, FactoryState, RunStatus, Standing, StepKind, StepStatus, Visibility,
    WaitReason,
};
use serde::{Deserialize, Serialize};

/// The constants it's given, and `ALL` of them, so that no method is added
/// without being in what walks the list ([`crate::phone`]).
macro_rules! named {
    ($($(#[$meta:meta])* pub const $name:ident: &str = $text:literal;)+) => {
        $($(#[$meta])* pub const $name: &str = $text;)+

        /// Every method there is.
        pub const ALL: &[&str] = &[$($name),+];
    };
}

/// Method names, `group.verb` (spec §14.2).
pub mod method {
    named! {
        pub const HELLO: &str = "session.hello";
        pub const PING: &str = "session.ping";
        pub const SUBSCRIBE: &str = "session.subscribe";

        pub const DAEMON_STATUS: &str = "daemon.status";
        pub const DAEMON_RESTART: &str = "daemon.restart";
        pub const DAEMON_DOCTOR: &str = "daemon.doctor";

        pub const FACTORY_LIST: &str = "factory.list";
        pub const FACTORY_REGISTER: &str = "factory.register";
        pub const FACTORY_VALIDATE: &str = "factory.validate";
        pub const FACTORY_RELOAD: &str = "factory.reload";
        pub const FACTORY_INIT: &str = "factory.init";
        /// Human-only, on this Mac or a paired device. A pause is durable.
        pub const FACTORY_WORK_STATE: &str = "factory.work_state";
        pub const FACTORY_PAUSE: &str = "factory.pause";
        pub const FACTORY_RESUME: &str = "factory.resume";

        /// What's written in a place, by the name `channel` gives it.
        ///
        /// The place is the lead's chat ([`crate::LEAD_CHAT`]), a project or a
        /// card; and for the history alone, the chat a bot had of its own,
        /// which takes nothing any more. This and the two under it kept their
        /// names from when a project's chat was a channel.
        pub const CHANNEL_HISTORY: &str = "channel.history";
        pub const CHANNEL_POST: &str = "channel.post";
        pub const CHANNEL_PREVIEW: &str = "channel.preview";

        pub const BOT_LIST: &str = "bot.list";
        pub const BOT_ABOUT: &str = "bot.about";
        /// What deleting a bot would take, or what's in the way of it (ADR
        /// 71). Yours alone, at this Mac, as is the next: neither a bot's
        /// session nor a phone can call them.
        pub const BOT_DELETION: &str = "bot.deletion";
        /// Delete a bot with its files in the factory and its memories, for
        /// good. What it said and did stays.
        pub const BOT_DELETE: &str = "bot.delete";
        /// Give a bot an unused id; yours alone on the factory's Mac.
        pub const BOT_RENAME: &str = "bot.rename";

        pub const SHELL_RECORD: &str = "shell.record";
        pub const MESSAGE_SHARE: &str = "message.share";

        /// The factory's projects (spec §4.4), and how each stands. Yours alone;
        /// a bot's session can't call them, nor `folder.*`.
        ///
        /// One event says that the list isn't as it was: `project.*` for what a
        /// project is, `card.*` for how many are open, `approval.*` for whether
        /// it waits, and `message.posted` for when it was last written in.
        pub const PROJECT_LIST: &str = "project.list";
        pub const PROJECT_NEW: &str = "project.new";
        pub const PROJECT_CHANGE: &str = "project.change";
        /// What deleting a project would take, or what's in the way of it (ADR
        /// 71). Yours alone, at this Mac, as is the next: neither a bot's
        /// session nor a phone can call them.
        pub const PROJECT_DELETION: &str = "project.deletion";
        /// Delete a project with its cards, its chat, its files and its
        /// memories, for good. Its folder, its branches and the bots stay.
        pub const PROJECT_DELETE: &str = "project.delete";

        /// The folders on this Mac that projects may work in (spec §14.4).
        pub const FOLDER_LIST: &str = "folder.list";
        pub const FOLDER_LINK: &str = "folder.link";
        /// Forget where a folder is on this Mac; what's in it stays.
        pub const FOLDER_UNLINK: &str = "folder.unlink";
        /// Say how the copies its cards work in are made.
        pub const FOLDER_CHANGE: &str = "folder.change";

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
        /// Answer a bot's question to you, with one of its choices or your own
        /// words. Yours alone; a bot's session can't call it, nor a paired
        /// phone.
        pub const QUESTION_ANSWER: &str = "question.answer";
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
        /// Take back your yes to a card whose work comes in, until it's in: you're
        /// asked again. It takes the card's number.
        pub const CARD_TAKE_BACK: &str = "card.take_back";

        /// A bot's memories, to read: it keeps them up itself (ADR 67).
        pub const MEMORY_LIST: &str = "memory.list";
        pub const MEMORY_SEARCH: &str = "memory.search";

        pub const ARTIFACT_LIST: &str = "artifact.list";
        pub const ARTIFACT_GET: &str = "artifact.get";
        pub const ARTIFACT_PIN: &str = "artifact.pin";

        /// A project's files (ADR 55), to read. Yours alone; a bot's session
        /// can't call them.
        pub const FILE_LIST: &str = "file.list";
        pub const FILE_GET: &str = "file.get";

        /// What the bots' work came to (ADR 70).
        pub const RESULT_LIST: &str = "result.list";
        /// Answered with a `ToolImage`.
        pub const RESULT_PICTURE: &str = "result.picture";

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

        /// What the factory's runs used, and how much of your subscriptions'
        /// limits is used on the whole Mac (ADR 56). Yours alone; a bot's
        /// session can't call them.
        pub const USAGE_SUMMARY: &str = "usage.summary";
        pub const USAGE_LIMITS: &str = "usage.limits";

        /// Workflow runs (spec §9.2). Yours alone; a bot's session can't call
        /// them. Start one of the factory's workflows.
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

        /// Connect a folder to its repository on GitHub with your token, kept
        /// on this Mac, and forget it again. Yours alone; a bot's session can't
        /// call them.
        pub const GITHUB_CONNECT: &str = "github.connect";
        pub const GITHUB_DISCONNECT: &str = "github.disconnect";

        /// Your handle on this Mac (spec §6.2): read it, or set it. Yours
        /// alone; a bot's session can't call them.
        pub const ME_GET: &str = "me.get";
        pub const ME_SET: &str = "me.set";

        /// What you switched on this Mac that forged goes by. Yours alone; a
        /// bot's session can't call them. A paired phone reads them and sets
        /// none.
        pub const SETTINGS_GET: &str = "settings.get";
        pub const SETTINGS_SET: &str = "settings.set";
        /// How many of a factory's bots work at once on this Mac. Yours alone,
        /// at this Mac: neither a bot's session nor a phone can call them.
        pub const BOTS_AT_ONCE_GET: &str = "settings.bots_at_once.get";
        pub const BOTS_AT_ONCE_SET: &str = "settings.bots_at_once.set";

        /// Pair a phone (docs/spec-relay.md §4.5). Yours alone, at this Mac:
        /// neither a bot's session nor a phone can call them. Start a pairing,
        /// which ends the one before; the other three name it.
        pub const PHONE_PAIR_START: &str = "phone.pair.start";
        /// Wait until a phone asks, and say which digits it has to show.
        pub const PHONE_PAIR_WAIT: &str = "phone.pair.wait";
        /// Say whether it shows them.
        pub const PHONE_PAIR_CONFIRM: &str = "phone.pair.confirm";
        pub const PHONE_PAIR_CANCEL: &str = "phone.pair.cancel";
        /// The paired phones, and the relay they come by. Yours alone, at this
        /// Mac, as is the next.
        pub const PHONE_STATUS: &str = "phone.status";
        /// Remove one for good: from then on it's refused everything.
        pub const PHONE_REMOVE: &str = "phone.remove";
        /// Turn the answers that phones sign on or off.
        pub const PHONE_SET: &str = "phone.set";
    }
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
    /// The bots you deleted, for their faces on what they said and did.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deleted_bots: Vec<DeletedBot>,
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
    /// Your code: the folder its first project works in, and is named
    /// after. Without one that's named after the factory, and works
    /// without files.
    #[serde(default)]
    pub folder: Option<crate::NewFolder>,
    /// Bots of the built-in `starter` to make with it, beside its lead, by
    /// id; `all` is every one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bots: Vec<String>,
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
    /// Why it doesn't load.
    pub issues: Vec<Issue>,
    /// What the files of one that loads say that Forge ignores.
    #[serde(default)]
    pub ignored: Vec<Issue>,
}

// -------------------------------------------------------- you, bots, messages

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

/// Which face a bot has (spec §17.4). forged picks it and the bot keeps it;
/// a client only draws it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Face {
    /// 0 to 11: robot, hound, mouse, cat, block, squid, bear, fox, chick,
    /// dome, bug, beetle. Then, for a factory with more than twelve bots, 12 to
    /// 23, which have no names; a client that has only twelve takes them modulo
    /// that.
    pub shape: u8,
    /// 0 to 11: sky, violet, teal, rose, lime, orchid, indigo, ice, straw,
    /// plum, moss, lilac.
    pub hue: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BotInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub face: Face,
    /// For a client at protocol 33, which knows no `standing`; nothing else
    /// reads it.
    pub status: BotStatus,
    /// How its newest open run stands; `None` for a bot with none.
    #[serde(default)]
    pub standing: Option<Standing>,
    #[serde(default)]
    pub run: Option<u64>,
    /// The card that run works on, if it's one's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<u64>,
    /// How many notes from other bots wait for its next run (spec §5.5).
    #[serde(default)]
    pub notes: u32,
    /// Whether its rules let it propose a project (`projects = "ask"`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub proposes_projects: bool,
    /// Whether they let it propose a bot (`bots = "ask"`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub proposes_bots: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryParams {
    #[serde(default)]
    pub factory: Option<String>,
    /// The place: `all`, a project's name, a card as `#62`, or the chat a bot
    /// had of its own as `@qa`.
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
    /// The place: `all`, a project's name, or a card as `#62`.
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
    /// How that ask ended, as it stands now: said in `channel.history`,
    /// while a message just posted leaves it to the ask's own event. Not
    /// said while the ask waits, nor of one that's gone from the store.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<AskEnded>,
    /// For a notice from Forge about a card's work coming in: what came of
    /// it, which `text` says in short.
    #[serde(default)]
    pub news: Option<CardNews>,
    /// For a notice from Forge that your Claude limit is reached: when it
    /// resets. Few messages are one, so the others don't say it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_resets_at_ms: Option<i64>,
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

/// Share your shell output with the bots that read where it stands.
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
    /// The project it would work on, if that isn't the main one: the
    /// place's, as a card's is its board's.
    #[serde(default)]
    pub project: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PostResult {
    /// It, in the place it went to.
    pub message: MessageInfo,
    /// Runs started by this message: its @mentions, or whoever answers what
    /// names nobody.
    pub runs: Vec<RunSummary>,
    /// What came of it that no run says, as in [`PostPreview`].
    #[serde(default)]
    pub note: Option<String>,
    /// @mentions that don't match a bot.
    #[serde(default)]
    pub unknown_mentions: Vec<String>,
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
    /// How it stands, of both.
    pub standing: Standing,
    pub authorization: String,
    pub mode: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    #[serde(default)]
    pub error: Option<String>,
    pub tokens_in: u64,
    pub tokens_out: u64,
    /// The project the run is for.
    pub project: String,
    /// The card it works on, when a card in Ready started it (spec §10.1).
    #[serde(default)]
    pub card: Option<u64>,
    /// That card's title now. Only `run.list` says it, `asked` and `said`.
    #[serde(default)]
    pub card_title: Option<String>,
    /// It has read untrusted content (spec §16.1).
    #[serde(default)]
    pub tainted: bool,
    /// What it read that tainted it, in a few words each.
    #[serde(default)]
    pub taint_sources: Vec<String>,
    /// The routine that started it, or the run that led to it.
    #[serde(default)]
    pub routine: Option<String>,
    /// How the message that asked for it begins, if one did.
    #[serde(default)]
    pub asked: Option<String>,
    /// How the last thing its bot wrote there begins, which says of a run that completed what came of it.
    #[serde(default)]
    pub said: Option<String>,
    /// For a run that waits for your Claude limit: when it resets, if Claude
    /// Code said when. Only `run.list` says it, and few runs wait so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_resets_at_ms: Option<i64>,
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
    /// The last thing its bot wrote there, whole.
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
