//! The protocol between `forge` and `forged` (spec §14.2).
//!
//! JSON-RPC 2.0, one JSON object per line, over a Unix socket. Clients depend
//! on this crate only, never on the daemon's internals.

mod about;
mod approvals;
mod arrivals;
mod board;
mod columns;
mod deleted_bots;
mod events;
mod files;
mod git;
mod github;
mod limits;
mod mcp;
mod memory;
mod methods;
mod notices;
mod paired;
mod pairing;
pub mod paths;
mod pause;
pub mod phone;
mod program;
mod project_files;
mod projects;
mod reader;
mod renamed_bots;
mod results;
mod routines;
mod secrets;
mod settings;
mod status;
mod templates;
mod tools;
mod usage;
mod wire;
mod workflows;

pub use about::{BotAbout, BotAboutParams, RuleAbout, RuleMode, SkillAbout};
pub use approvals::{
    Answered, ApprovalInfo, ApprovalListParams, ApprovalParams, ApprovalResolveParams, Ask,
    AskTarget, AskedFolder, AskedWrite, BotChangeAsk, BranchFile, BriefAsk, BudgetAsk, ComesIn,
    DecisionAsk, DiffKind, DiffLine, DoneAsk, DoneBranch, DoneChanged, EditAsk, EditedFile,
    FilesChanged, GateAsk, GivenTo, Keep, LastSaid, LineCount, MentionAsk, MoveAsk, NewBot,
    NewBotAsk, PermissionAsk, PlanAsk, PlanCard, PlanSetsOff, PlanThen, ProjectChangeAsk,
    ProposalAsk, ProposalEditParams, ProposalText, QuestionAnswerParams, QuestionAsk, ReadCodeAsk,
    ReadyAsk, RunStartAsk, Said, SetsOff, SkillChangeAsk, StartAsk, StaysAsk, TermAsk, TrustAsk,
    Was,
};
pub use arrivals::{
    CameIn, CardComing, CardNews, ComingNow, DidntComeIn, NotInWhy, Trouble, YourFiles,
};
pub use board::{
    ALL, Actor, BoardInfo, BoardParams, BoardSummary, CardCopy, CardCreateParams, CardDetail,
    CardEditParams, CardInfo, CardMoveParams, CardParams, CardRun, CardSearchParams,
    CardWorkflowRun, CardWorks, ColumnCount, CopyToCome, Set,
};
pub use columns::{BoardColumn, ColumnInfo, Starts};
pub use deleted_bots::{BotDeleteParams, BotDeletion, DeletedBot};
pub use events::{EventQueryParams, EventRecord, RunChanged, ToolCalled};
pub use files::{
    ArtifactDetail, ArtifactInfo, ArtifactListParams, ArtifactParams, ArtifactPinParams,
};
pub use git::{GitRestoreParams, GitSnapshotsParams, RestoreResult, SnapshotInfo};
pub use github::{GithubConnectParams, GithubConnected, GithubDisconnectParams};
pub use limits::{LimitsRead, ProviderLimits, UsageLimit, UsageLimits};
pub use mcp::{
    McpConnect, McpConnectParams, McpConnectReply, McpServerInfo, McpServerParams, McpTestReport,
    McpToolAsked, McpToolInfo, McpToolsAsk,
};
pub use memory::{
    GoneMemory, MemoryGone, MemoryInfo, MemoryList, MemoryListParams, MemorySearchParams,
    MemoryWent, MemoryWhose,
};
pub use methods::{
    BotInfo, Check, DaemonStatus, Face, FactoryParams, FactorySummary, HelloParams, HelloResult,
    HistoryParams, InitParams, Issue, MeInfo, MeSetParams, MessageInfo, MessageShareParams,
    PathParams, PingResult, PlannedRun, PostParams, PostPreview, PostResult, RestartParams,
    RunDelta, RunDetail, RunListParams, RunParams, RunSummary, ShellRecordParams, StepInfo,
    SubscribeParams, SubscribeResult, ValidateResult,
};
pub use methods::{method, notify};
pub use notices::{ApprovalNotice, AskEnded, Ending};
pub use paired::{
    PhoneConnection, PhoneFailed, PhoneInfo, PhoneRemoveParams, PhoneRemoved, PhoneSetParams,
    PhoneStatus, PhoneUnfinished,
};
pub use pairing::{
    PhonePairAsks, PhonePairConfirmParams, PhonePairConfirmed, PhonePairParams,
    PhonePairStartParams, PhonePairStarted, PhonePassNeeded,
};
pub use pause::{WorkParams, WorkState};
pub use program::ProgramFile;
pub use project_files::{
    FileChanged, FileDetail, FileInfo, FileListParams, FileParams, FileVersion,
};
pub use projects::{
    FolderChangeParams, FolderInfo, FolderLinkParams, FolderUnlinkParams, LEAD_CHAT, NewFolder,
    ProjectChangeParams, ProjectDeleteParams, ProjectDeletion, ProjectInfo, ProjectNewParams,
};
pub use reader::{
    ReaderAsked, ReaderDone, ReaderNext, ReaderNextParams, ReaderOutcome, ReaderPage, ReaderReach,
    ReaderReadParams, ReaderSentOn, ReaderStatus, ReaderStep, ReaderStepParams, ReaderStepped,
    ReaderWhat,
};
pub use renamed_bots::{BotRenameParams, BotRenamed};
pub use results::{
    PictureSide, ResultCursor, ResultInfo, ResultListParams, ResultPage, ResultPictureParams,
    TriedInfo,
};
pub use routines::{
    FiredRun, FiredWorkflowRun, RoutineAction, RoutineFire, RoutineHistoryParams, RoutineInfo,
    RoutineList, RoutineParams, RoutineStarted, RoutinesPaused,
};
pub use secrets::{SecretInfo, SecretNameParams, SecretSetParams, SecretUse};
pub use settings::{BotsAtOnce, BotsAtOnceSetParams, MacSettings};
pub use status::{
    ApprovalKind, ApprovalStatus, ArtifactKind, AttemptStatus, BotStatus, Budget, CardColumn,
    CardPriority, CheckStatus, FactoryState, FileOp, FireOutcome, GrantScope, RoutineSwitch,
    RunStatus, SnapshotKind, Standing, StepKind, StepStatus, TriggerKind, Trust, TrustChange,
    Visibility, WaitReason, WorkflowStatus,
};
pub use templates::{
    ChangedBy, TemplateBot, TemplateBotChange, TemplateChange, TemplateFile, TemplateInfo,
    TemplateInstallParams, TemplateInstalled, TemplateListParams, TemplateMcp, TemplateNewBot,
    TemplatePreview, TemplatePreviewParams, TemplateUpdate, TemplateUpdateParams,
};
pub use tools::{ToolCallParams, ToolCallResult, ToolImage, ToolInfo, ToolList};
pub use usage::{UsageSummary, UsageSummaryParams, Used, UsedInDay};
pub use wire::{Incoming, Notification, Request, Response, RpcError, decode, encode};
pub use workflows::{
    WorkflowAttempt, WorkflowInfo, WorkflowRunInfo, WorkflowRunParams, WorkflowRunsParams,
    WorkflowStartParams,
};

/// Bumped on any change to methods, params or notifications that a client
/// or a forged of before can't do without.
pub const PROTOCOL_VERSION: u32 = 50;
/// The protocol of the oldest client this build's forged still serves.
///
/// 50: a result optionally says when it was accepted (`done_at_ms`);
/// older clients pass over it. Ordering still uses when it was shown.
/// Project result pages and totals include only accepted work for every
/// caller; the unscoped local list keeps previews for pending Done asks.
/// 49: project pages and totals on `result.list`; without a project the
/// legacy array reply stays unchanged.
/// 48: `bot.rename`, which older clients never call.
/// 47: `factory.work_state`, `factory.pause` and `factory.resume`; older
/// clients never call them. The pause also defers their run starts.
/// 46: `bot.deletion` and `bot.delete`, which an older client never calls, and
/// a factory's `deleted_bots`, which one passes over.
/// 45: a memory has its score, and may have gone with one, which an older
/// client can't read.
/// 44: an approval may be a `read_code` (whether a new factory's lead may
/// read your code), which an older client can't read. `factory.init` takes
/// the starter's `bots` to make, and `starter.suggest` and `starter.add` are
/// gone.
/// 43: `project.deletion` and `project.delete`, which an older client never
/// calls.
/// 42: `phone.set` and `bot.about`, which an older client never calls.
/// 41: `result.list` and `result.picture`, which an older client never calls.
/// 40: an approval may be a `new_bot` or a `bot_change` (a bot proposes a
/// bot, or what one is told), which an older client can't read, and a `plan`
/// has the bots it makes (`new_bots`), which one would pass over.
/// 39: a memory says whose it is, what it was learned from and where, and
/// how it went, which an older client can't read; `memory.list` has those
/// that are gone and no order of its own (`least_used`), and `memory.create`,
/// `memory.update` and `memory.delete` are gone (ADR 67).
/// 38: an approval may be a `plan` or a `project_change` (a bot proposes a
/// project, or changes to one), which an older client can't read.
/// 37 has `settings.bots_at_once.*`, which an older forged doesn't know.
/// 36 has `phone.pair.*`, `phone.status` and `phone.remove`, which an older
/// forged doesn't know. A message about an ask says how the ask ended
/// (`ended`), and so does the event that it did, which an older forged
/// doesn't send; an older client doesn't heed it.
/// 35: `card.show` says whether a run that had read untrusted content wrote
/// the card (`tainted`), which an older forged doesn't send; an older client
/// doesn't heed it.
/// 34 says how each run, bot and card stands in one word (`standing`), which
/// an older forged doesn't send; an older client doesn't heed it.
/// 33: an approval may be a `question` (a bot asks you something), which a
/// run waits for with the reason `you`; an older client can read neither.
/// Its answer is `said`, given with `question.answer`, which an older
/// forged doesn't know.
/// 32 has each bot's `face` in `bot.list`, which an older forged doesn't
/// send; an older client doesn't heed it.
/// 31: `artifact.list` lists Knowledge alone, the main project's product
/// document (kind `product`) and design among it, which an older client
/// can't read; the kinds for what runs made or was brought in are gone, and
/// each has a `path`.
/// 30: a run may wait for your word that it may go on, your Claude limit
/// having reset (wait reason `go_on`), which an older client can't read.
/// `settings.get` and `settings.set` are new, which an older forged doesn't
/// know, and a message says when your limit resets (`limit_resets_at_ms`).
/// 29: `usage.summary` no longer tells the day's use apart (`by_bot`,
/// `by_start` and `by_card` are gone), which an older client can't read.
/// `run.list` says the title of the card a run works on (`card_title`).
/// 28 has `file.list` and `file.get`, which an older forged doesn't know,
/// and a `project` in `usage.summary`, which an older forged doesn't heed:
/// it answers for the whole factory.
/// 27 has `usage.limits`, which an older forged doesn't know.
/// 26: your yes to a finished card brings its work in, which an older client
/// can't read: a card says how far that got (`coming`) or that your checkout
/// is on no branch (`on_no_branch`), `card.show` which copy a card gets
/// (`gets_copy`), a message what came of it (`news`), and the ask what a yes
/// would do now. `card.take_back` and a folder's `checks` are new, which an
/// older forged doesn't know.
/// 25: `project.list` says which projects are `quiet`, which an older client
/// can't read, and `board.show` takes `all` for one board with every
/// project's cards, which an older forged knows no project by.
/// 24: a project has the chat, and channels are gone (ADR 46), so
/// `channel.list`, `.create` and `.update` are too. `project.list` says of
/// each project who answers there, how many cards are open, whether
/// something waits and when it was last written in. `channel.post`,
/// `.preview` and `.history` take a place: `all`, a project's name, a bot's
/// chat or a card. `workflow.start` and a routine name no `channel`, a
/// factory's summary counts none (`channels`), and a template brings none.
/// A card works in a copy of its own too. `folder.change` is new, which an
/// older forged doesn't serve, and a folder says how copies of it are made
/// (`copies`, `bring`) and a `done` ask the `branch` the work is on, which
/// an older client can't read.
/// 23: a project is one thing (ADR 46), made and changed with
/// `project.new` and `project.change`; the folders it may work in are
/// `folder.*`'s, and `project.link`, `.default` and `.unlink` are gone.
/// Every card, board, run and workflow run names its project.
/// An approval may be a `done` (a card whose work ended: is it done?),
/// which an older client can't read; `approval.resolve` takes `words` with
/// its no, which an older forged refuses.
/// 22: a card is a place to write in, named `#62` as a channel is by its
/// name: `channel.post`, `channel.preview` and `channel.history` take it,
/// `card.comment` and `card.comment_preview` are gone, `card.show` gives
/// the card without what's written on it, and a mention names its `message`
/// where its ask said `written`.
/// 21: routines are routines, in every name on the wire: `routine.*`, the
/// events, and what an ask says a move sets off.
/// 20: a board may have columns of its own (`columns`, a card's `place`,
/// the columns of a move a bot asks to make), which an older client can't
/// read or name to `card.move`.
/// 19: a permission ask's target may be a card a bot would move or edit,
/// which an older client can't read; `card.show` says who wrote the card's
/// description (`description_by`), which an older client shows as its
/// maker's.
/// 18: a mention's ask says where its words stand (`written`), which 17 did
/// without.
/// 17: a run may wait for Claude Code to start (wait reason `start`), which
/// an older client can't read.
/// 16: `workflow.*` and `template.*` are new, which an older forged doesn't
/// serve;
/// `card.edit` may name a card's workflow, which an older forged refuses;
/// a card a bot asks to make may be in Ready (`ready`), which an older
/// client would show as one in Backlog; and an automation may start a
/// workflow (`action`, `workflow_run`, `automation.run_now`'s reply, the
/// fire outcome `refused`), which an older client can't read; a card's
/// workflow run says if you paused it (`you_paused`), which an older
/// client shows as one that asks you; a workflow run may wait at a gate
/// (`waiting_gate`, an ask of kind `gate`), which an older client can't read;
/// a bot may propose a brief, a glossary term or a decision record (asks
/// of kind `brief`, `term` and `decision`), which an older client can't
/// read either; and an automation may name the channel its bot answers in
/// (`channel`), which an older client refuses.
/// 15: `automation.*` and `github.*` are new, which an older forged doesn't
/// serve.
/// 14: an ask to write a file says what changes in it, not its new content,
/// and `proposal.get` has the whole text.
/// 13: an ask says all your OK covers: a file's new content, all of a card,
/// and what changed in a factory file you're asked to trust.
/// 12: secrets belong to a factory and are named by its files
/// (`secret.list` takes the factory and says where each is used); a
/// command ask says which secrets the command is given. `mcp.*` is new; an
/// approval may be an `mcp_tools` ask, a permission ask may be about a
/// `tool` (an MCP server's), and a tool's result may carry an image.
/// 11: `artifact.list`, `artifact.get` and `artifact.pin` (the Files
/// screen) and `card.comment_preview` are new, which an older forged
/// doesn't serve; `card.comment` answers with the runs its `@bot`s
/// started, which an older client can't read.
/// 10: a run may wait for another bot's answer to its question (wait
/// reason `question`), which an older client can't read.
/// 9: an approval may be a `skill_change` (a proposal), which an older
/// client can't read; `proposal.get` and `proposal.edit` are new.
/// 8: an approval may be a `run_start` (a bot asked another bot for work),
/// which an older client can't read.
/// 7: a bot has no `avatar` any more, which an older client requires.
/// 6: an approval may be a `mention` (a bot mentioned you), which an older
/// client can't read; `me.get` and `me.set` are new.
/// 5: a permission ask's target may be a card or a comment a bot would
/// write on the board, which an older client can't read.
/// 4: bots run in Claude Code: `tool.*` for their sessions, and a factory
/// or a planned run names a model, no provider.
pub const MIN_PROTOCOL_VERSION: u32 = 45;

/// Error codes. Negative codes are JSON-RPC's own; positive ones are Forge's.
pub mod code {
    /// The constants it's given, and `ALL` of them by name, so that none is
    /// added without a fixture for the phone (`tests/phone.rs`).
    macro_rules! codes {
        ($($(#[$meta:meta])* pub const $name:ident: i64 = $code:literal;)+) => {
            $($(#[$meta])* pub const $name: i64 = $code;)+

            /// Every code there is, by its name.
            pub const ALL: &[(&str, i64)] = &[$((stringify!($name), $name)),+];
        };
    }

    codes! {
        pub const PARSE_ERROR: i64 = -32700;
        pub const INVALID_REQUEST: i64 = -32600;
        pub const METHOD_NOT_FOUND: i64 = -32601;
        pub const INVALID_PARAMS: i64 = -32602;
        pub const INTERNAL: i64 = -32603;

        /// The client must say hello first, or its protocol version isn't supported.
        pub const VERSION_MISMATCH: i64 = 1;
        pub const NOT_FOUND: i64 = 2;
        /// The factory didn't pass validation; `data` holds the issues.
        pub const INVALID_FACTORY: i64 = 3;
        /// The request conflicts with the current state, e.g. resuming a finished run.
        pub const CONFLICT: i64 = 4;
        pub const HELLO_REQUIRED: i64 = 5;
        /// The daemon is shutting down and not admitting new work.
        pub const SHUTTING_DOWN: i64 = 6;
        /// Not allowed on this connection: a bot's session calls tools and
        /// nothing else, and only a bot's session calls tools.
        pub const FORBIDDEN: i64 = 7;
        /// The folder with your code that `factory.init` was given won't do;
        /// nothing was made.
        pub const INVALID_FOLDER: i64 = 8;
        /// A phone wrote more in a minute than it may; the same request goes
        /// through later.
        pub const TOO_MANY: i64 = 9;
        /// The answer is longer than a phone takes: asking for less helps.
        pub const TOO_LONG: i64 = 10;
    }
}

/// What the tests of the wire's shapes ask of a type.
#[cfg(test)]
pub(crate) mod testing {
    use serde::Serialize;
    use serde::de::DeserializeOwned;
    use serde_json::Value;
    use std::fmt::Debug;

    /// `value` goes out as exactly `wire`, and `wire` is read as `value`:
    /// a field renamed, added or left out on either side fails one of the
    /// two.
    pub(crate) fn on_the_wire<T>(value: &T, wire: &Value)
    where
        T: Serialize + DeserializeOwned + PartialEq + Debug,
    {
        assert_eq!(&serde_json::to_value(value).expect("it's sent"), wire);
        let read: T = serde_json::from_value(wire.clone()).expect("it's read");
        assert_eq!(&read, value);
    }

    /// What a peer that says only `wire` is taken to mean.
    pub(crate) fn read<T: DeserializeOwned>(wire: Value) -> T {
        let shown = wire.to_string();
        serde_json::from_value(wire).unwrap_or_else(|e| panic!("{shown}: {e}"))
    }

    /// `wire` isn't a `T`: one field too many, too few, or of another kind.
    pub(crate) fn refused<T: DeserializeOwned + Debug>(wire: Value) {
        let shown = wire.to_string();
        serde_json::from_value::<T>(wire).expect_err(&shown);
    }
}
