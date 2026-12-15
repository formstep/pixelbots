//! The protocol between `forge` and `forged` (spec §14.2).
//!
//! JSON-RPC 2.0, one JSON object per line, over a Unix socket. Clients depend
//! on this crate only, never on the daemon's internals.

mod board;
mod methods;
pub mod paths;
mod status;
mod wire;

pub use board::{
    Actor, BoardInfo, BoardParams, CardCommentParams, CardCreateParams, CardDetail, CardEditParams,
    CardInfo, CardMoveParams, CardParams, CommentInfo, Set,
};
pub use methods::{
    ApprovalInfo, ApprovalListParams, ApprovalParams, ApprovalResolveParams, Ask, AskTarget,
    BotInfo, BudgetAsk, ChannelInfo, Check, DaemonStatus, EventQueryParams, EventRecord,
    FactoryParams, FactorySummary, GitRestoreParams, GitSnapshotsParams, HelloParams, HelloResult,
    HistoryParams, InitParams, Issue, Keep, MessageInfo, MessageShareParams, PathParams,
    PermissionAsk, PingResult, PlannedRun, PostParams, PostPreview, PostResult, ProjectInfo,
    ProjectLinkParams, ProposalAsk, RestartParams, RestoreResult, RunDelta, RunDetail,
    RunListParams, RunParams, RunSummary, SecretInfo, SecretNameParams, SecretSetParams,
    ShellRecordParams, SnapshotInfo, StepInfo, SubscribeParams, SubscribeResult, TrustAsk,
    ValidateResult,
};
pub use methods::{method, notify};
pub use status::{
    ApprovalKind, ApprovalStatus, BotStatus, Budget, CardColumn, CardPriority, CheckStatus,
    FactoryState, FileOp, GrantScope, RunStatus, SnapshotKind, StepKind, StepStatus, Trust,
    TrustChange, Visibility, WaitReason,
};
pub use wire::{Incoming, Notification, Request, Response, RpcError, decode, encode};

/// Bumped on any incompatible change to methods, params or notifications.
pub const PROTOCOL_VERSION: u32 = 3;
/// The oldest protocol this build still speaks. 3: a permission ask is a
/// command or a file action, and keeps rules or says why it can't.
pub const MIN_PROTOCOL_VERSION: u32 = 3;

/// Error codes. Negative codes are JSON-RPC's own; positive ones are Forge's.
pub mod code {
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
}
