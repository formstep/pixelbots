//! Protocol methods (spec §14.2): parse params, call into the daemon, shape
//! the result. Store rows become protocol types here and nowhere else.
//!
//! `session.*` lives in `server`, because it's about the connection.

mod about;
mod approvals;
mod arrivals;
mod artifacts;
mod board;
mod chat;
mod daemon;
mod deleting_bot;
mod factory;
mod factory_edit;
mod folders;
mod git;
mod github;
mod mcp;
mod me;
mod memory;
mod pause;
mod phone;
mod project_files;
mod projects;
mod reader;
pub(crate) mod renaming_bot;
pub(crate) mod results;
mod routines;
mod runs;
mod secrets;
mod settings;
mod templates;
pub mod tools;
mod trial;
mod usage;
mod workflows;

use crate::daemon::Daemon;
use crate::host::{FactoryHost, Loaded};
use crate::phone::answers::Answerer;
use crate::workflows::Control;
use forge_core::caller::Caller;
use forge_proto::{RpcError, code, method};
use forge_store::StoreError;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::sync::Arc;

pub use templates::FETCHED as TEMPLATE_FETCHES;
pub use trial::TRIED as TEMPLATE_TRIES;

/// A failed request, convertible from the errors handlers meet.
#[derive(Debug)]
pub struct Failure(RpcError);

impl Failure {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self(RpcError::new(code, message))
    }

    /// The request can't be right, whatever the factory holds.
    pub(crate) fn invalid(message: impl Into<String>) -> Self {
        Self::new(code::INVALID_PARAMS, message)
    }

    /// The request doesn't go with how things are now.
    pub(crate) fn conflict(message: impl Into<String>) -> Self {
        Self::new(code::CONFLICT, message)
    }

    /// What the request names isn't there.
    pub(crate) fn not_found(message: impl Into<String>) -> Self {
        Self::new(code::NOT_FOUND, message)
    }

    /// Forge failed at it.
    fn internal(message: impl Into<String>) -> Self {
        Self::new(code::INTERNAL, message)
    }

    /// Forge failed after some of the request was stored. Whatever `e` is,
    /// it's no refusal: a phone's request that's refused is done again when
    /// it's sent again (`crate::phone`).
    #[expect(clippy::needless_pass_by_value, reason = "it's what `map_err` gives")]
    fn half_done(e: StoreError) -> Self {
        Self::internal(e.to_string())
    }

    pub fn into_rpc(self) -> RpcError {
        self.0
    }
}

impl From<RpcError> for Failure {
    fn from(e: RpcError) -> Self {
        Self(e)
    }
}

impl From<StoreError> for Failure {
    fn from(e: StoreError) -> Self {
        let code = match &e {
            StoreError::NotFound(_) => code::NOT_FOUND,
            StoreError::Conflict(_) | StoreError::Paused => code::CONFLICT,
            _ => code::INTERNAL,
        };
        Self::new(code, e.to_string())
    }
}

impl From<anyhow::Error> for Failure {
    fn from(e: anyhow::Error) -> Self {
        Self::new(code::INTERNAL, format!("{e:#}"))
    }
}

pub type Reply = Result<Value, Failure>;

/// Handle one request (everything except `session.*`), from `by`. What a
/// phone may call at all is `crate::phone`'s to say, before it's here.
pub async fn handle(daemon: &Arc<Daemon>, name: &str, params_json: Value, by: Caller) -> Reply {
    let p = params_json;
    match name {
        method::PING => ok(forge_proto::PingResult {
            now_ms: daemon.now_ms(),
        }),
        method::DAEMON_STATUS => ok(daemon::status(daemon)),
        method::DAEMON_RESTART => daemon::restart(daemon, params(p)?),
        method::DAEMON_DOCTOR => ok(daemon::doctor(daemon).await),

        method::FACTORY_LIST => ok(daemon
            .hosts()
            .iter()
            .map(|h| h.summary())
            .collect::<Vec<_>>()),
        method::FACTORY_VALIDATE => ok(factory::validate(params(p)?).await),
        method::FACTORY_REGISTER => ok(factory::register(daemon, params(p)?).await?),
        method::FACTORY_INIT => ok(factory::init(daemon, params(p)?).await?),
        method::FACTORY_RELOAD => ok(factory::reload(daemon, params(p)?).await?),

        method::READER_NEXT => ok(reader::next(daemon, params(p)?).await?),
        method::READER_READ => ok(reader::read(daemon, params(p)?).await?),
        method::READER_STEP => ok(reader::step(daemon, params(p)?).await?),
        method::READER_STATUS => ok(reader::status(daemon)),

        method::CHANNEL_HISTORY => ok(chat::history(daemon, params(p)?).await?),
        method::CHANNEL_POST => ok(chat::post(daemon, params(p)?, by).await?),
        method::SHELL_RECORD => ok(chat::shell_record(daemon, params(p)?).await?),
        method::MESSAGE_SHARE => ok(chat::share(daemon, params(p)?).await?),
        method::CHANNEL_PREVIEW => ok(chat::preview(daemon, &params(p)?).await?),
        method::BOT_LIST => ok(chat::bots(daemon, params(p)?).await?),
        method::BOT_ABOUT => ok(about::bot(daemon, params(p)?).await?),
        method::BOT_DELETION => ok(deleting_bot::deletion(daemon, params(p)?).await?),
        method::BOT_DELETE => ok(deleting_bot::delete(daemon, params(p)?).await?),
        method::BOT_RENAME => ok(renaming_bot::rename(daemon, params(p)?, by).await?),
        method::ME_GET => ok(me::get(daemon)),
        method::ME_SET => ok(me::set(daemon, params(p)?).await?),

        method::PROJECT_LIST => ok(projects::list(daemon, params(p)?).await?),
        method::PROJECT_NEW => ok(projects::new(daemon, params(p)?).await?),
        method::PROJECT_CHANGE => ok(projects::change(daemon, params(p)?).await?),
        method::PROJECT_DELETION => ok(projects::deleting::deletion(daemon, params(p)?).await?),
        method::PROJECT_DELETE => ok(projects::deleting::delete(daemon, params(p)?).await?),
        method::FOLDER_LIST => ok(folders::list(daemon, &params(p)?)?),
        method::FOLDER_LINK => ok(folders::link(daemon, params(p)?).await?),
        method::FOLDER_UNLINK => ok(folders::unlink(daemon, params(p)?).await?),
        method::FOLDER_CHANGE => ok(folders::change(daemon, params(p)?).await?),

        method::RUN_LIST => ok(runs::list(daemon, params(p)?).await?),
        method::RUN_GET => ok(runs::get(daemon, params(p)?).await?),
        method::RUN_CANCEL => ok(runs::cancel(daemon, params(p)?, by).await?),
        method::RUN_RESUME => ok(runs::resume(daemon, params(p)?).await?),
        method::RUN_DISCARD => ok(runs::discard(daemon, params(p)?).await?),
        method::EVENT_QUERY => ok(runs::events(daemon, params(p)?).await?),

        method::APPROVAL_LIST => match by {
            Caller::Mac => ok(approvals::list(daemon, params(p)?).await?),
            Caller::Phone(_) => ok(approvals::to_phone::list(daemon, params(p)?).await?),
        },
        method::APPROVAL_GET => match by {
            Caller::Mac => ok(approvals::get(daemon, params(p)?).await?),
            Caller::Phone(_) => ok(approvals::to_phone::get(daemon, params(p)?).await?),
        },
        method::APPROVAL_RESOLVE => match by {
            Caller::Mac => ok(approvals::resolve(daemon, params(p)?, Answerer::Mac).await?),
            // Its answers come by [`write_from_phone`] alone.
            Caller::Phone(_) => Err(Failure::new(
                code::FORBIDDEN,
                "a phone answers by a write with a request_id",
            )),
        },
        method::PROPOSAL_GET => ok(approvals::proposed::text(daemon, params(p)?).await?),
        method::QUESTION_ANSWER => ok(approvals::question::answer(daemon, params(p)?, by).await?),
        method::PROPOSAL_EDIT => ok(approvals::proposed::edit(daemon, params(p)?).await?),
        method::MEMORY_LIST => ok(memory::list(daemon, params(p)?).await?),
        method::MEMORY_SEARCH => ok(memory::search(daemon, params(p)?).await?),
        method::ARTIFACT_LIST => ok(artifacts::list(daemon, params(p)?).await?),
        method::ARTIFACT_GET => ok(artifacts::get(daemon, params(p)?).await?),
        method::ARTIFACT_PIN => ok(artifacts::pin(daemon, params(p)?).await?),
        method::FILE_LIST => ok(project_files::list(daemon, params(p)?).await?),
        method::FILE_GET => ok(project_files::get(daemon, params(p)?).await?),
        method::RESULT_LIST => results::list(daemon, p, by).await,
        method::RESULT_PICTURE => results::picture(daemon, p, by).await,
        method::BOARD_SHOW => ok(board::show(daemon, params(p)?).await?),
        method::BOARD_LIST => ok(board::list(daemon, params(p)?).await?),
        method::CARD_SHOW => ok(board::card(daemon, params(p)?).await?),
        method::CARD_CREATE => ok(board::create(daemon, params(p)?).await?),
        method::CARD_EDIT => ok(board::edit(daemon, params(p)?).await?),
        method::CARD_MOVE => ok(board::move_card(daemon, params(p)?).await?),
        method::CARD_TAKE_BACK => ok(arrivals::take_back(daemon, params(p)?).await?),
        method::CARD_SEARCH => ok(board::search(daemon, params(p)?).await?),
        method::GIT_SNAPSHOTS => ok(git::snapshots(daemon, params(p)?).await?),
        method::GIT_RESTORE => ok(git::restore(daemon, params(p)?).await?),

        method::SECRET_SET => ok(secrets::set(daemon, &params(p)?)?),
        method::SECRET_LIST => ok(secrets::list(daemon, params(p)?).await?),
        method::SECRET_DELETE => ok(secrets::delete(daemon, &params(p)?)?),
        method::GITHUB_CONNECT => ok(github::connect(daemon, params(p)?).await?),
        method::GITHUB_DISCONNECT => ok(github::disconnect(daemon, &params(p)?)?),

        method::MCP_SERVERS => ok(mcp::servers(daemon, params(p)?).await?),
        method::MCP_TOOLS => ok(mcp::tools(daemon, params(p)?).await?),
        method::MCP_TEST => ok(mcp::test(daemon, params(p)?).await?),
        method::MCP_CONNECT => ok(mcp::connect(daemon, params(p)?).await?),
        method::MCP_CONNECT_WAIT => ok(mcp::connect_wait(daemon, params(p)?).await?),
        method::MCP_DISCONNECT => ok(mcp::disconnect(daemon, params(p)?).await?),

        other => more(daemon, other, p, by).await,
    }
}

/// Handle the write with this id of the phone with this number. Its answer to
/// an ask may be signed, and the signature is over the id too; for every
/// other write it's as [`handle`] does it.
pub async fn write_from_phone(
    daemon: &Arc<Daemon>,
    name: &str,
    params: Value,
    (number, request_id): (u32, String),
) -> Reply {
    if name == method::APPROVAL_RESOLVE {
        return ok(approvals::to_phone::resolve(daemon, params, (number, request_id)).await?);
    }
    handle(daemon, name, params, Caller::Phone(number)).await
}

/// Routines, usage, phones, templates, settings and workflows.
async fn more(daemon: &Arc<Daemon>, name: &str, p: Value, by: Caller) -> Reply {
    match name {
        method::FACTORY_WORK_STATE => ok(pause::state(daemon, params(p)?, by).await?),
        method::FACTORY_PAUSE => ok(pause::pause(daemon, params(p)?, by).await?),
        method::FACTORY_RESUME => ok(pause::resume(daemon, params(p)?, by).await?),
        method::ROUTINE_LIST => ok(routines::list(daemon, params(p)?).await?),
        method::ROUTINE_GET => ok(routines::get(daemon, params(p)?).await?),
        method::ROUTINE_HISTORY => ok(routines::history(daemon, params(p)?).await?),
        method::ROUTINE_ENABLE => ok(routines::enable(daemon, params(p)?).await?),
        method::ROUTINE_DISABLE => ok(routines::disable(daemon, params(p)?).await?),
        method::ROUTINE_RUN_NOW => ok(routines::run_now(daemon, params(p)?).await?),
        method::ROUTINE_PAUSE_ALL => ok(routines::pause_all(daemon, params(p)?).await?),
        method::ROUTINE_RESUME_ALL => ok(routines::resume_all(daemon, params(p)?).await?),
        method::USAGE_SUMMARY => ok(usage::summary(daemon, params(p)?).await?),
        method::USAGE_LIMITS => ok(usage::limits(daemon)),

        method::PHONE_PAIR_START => ok(phone::start(daemon, params(p)?).await?),
        method::PHONE_PAIR_WAIT => ok(phone::wait(daemon, params(p)?).await?),
        method::PHONE_PAIR_CONFIRM => ok(phone::confirm(daemon, params(p)?).await?),
        method::PHONE_PAIR_CANCEL => ok(phone::cancel(daemon, params(p)?).await?),
        method::PHONE_STATUS => ok(phone::status(daemon).await?),
        method::PHONE_REMOVE => ok(phone::remove(daemon, params(p)?).await?),
        method::PHONE_SET => ok(phone::set(daemon, params(p)?).await?),

        method::TEMPLATE_PREVIEW => ok(templates::preview(daemon, params(p)?).await?),
        method::TEMPLATE_INSTALL => ok(templates::install(daemon, params(p)?).await?),
        method::TEMPLATE_LIST => ok(templates::list(daemon, params(p)?).await?),
        method::TEMPLATE_UPDATE => ok(templates::update(daemon, params(p)?).await?),
        method::SETTINGS_GET => ok(settings::get(daemon).await),
        method::SETTINGS_SET => ok(settings::set(daemon, params(p)?).await?),
        method::BOTS_AT_ONCE_GET => ok(settings::bots_at_once(daemon, &params(p)?)?),
        method::BOTS_AT_ONCE_SET => ok(settings::set_bots_at_once(daemon, &params(p)?)?),

        method::WORKFLOW_START => ok(workflows::start(daemon, params(p)?).await?),
        method::WORKFLOW_GET_RUN => ok(workflows::get_run(daemon, params(p)?).await?),
        method::WORKFLOW_LIST => ok(workflows::list(daemon, &params(p)?)?),
        method::WORKFLOW_RUNS => ok(workflows::runs(daemon, params(p)?).await?),
        method::WORKFLOW_PAUSE => ok(workflows::control(daemon, params(p)?, Control::Pause).await?),
        method::WORKFLOW_RESUME => {
            ok(workflows::control(daemon, params(p)?, Control::Resume).await?)
        }
        method::WORKFLOW_CANCEL => {
            // No phone calls it: its own stops say where you wrote them.
            let cancel = Control::Cancel(Caller::Mac);
            ok(workflows::control(daemon, params(p)?, cancel).await?)
        }

        other => Err(Failure::new(
            code::METHOD_NOT_FOUND,
            format!("there's no method `{other}`"),
        )),
    }
}

/// A number or id from the wire as the store keeps it: one too large for
/// the store is no row there.
fn stored(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// A number or id from the store as the wire carries it; the store's are
/// never negative.
fn wire(n: i64) -> u64 {
    u64::try_from(n).unwrap_or_default()
}

/// The factory's config, or why it can't be used now.
fn loaded(host: &FactoryHost) -> Result<Arc<Loaded>, Failure> {
    host.loaded()
        .map_err(|why| Failure::conflict(format!("the factory can't be used: {why}")))
}

/// An event of `host`'s log as the wire carries it.
pub(crate) fn event_record(
    host: &FactoryHost,
    e: forge_store::events::Event,
) -> forge_proto::EventRecord {
    forge_proto::EventRecord {
        seq: e.seq,
        factory: host.id.clone(),
        ts_ms: e.ts_ms,
        kind: e.kind,
        subject: e.subject,
        data: e.data,
    }
}

fn ok(value: impl Serialize) -> Reply {
    serde_json::to_value(value).map_err(|e| Failure::internal(e.to_string()))
}

/// Parse a method's params; absent params mean `{}`.
pub fn params<T: DeserializeOwned>(value: Value) -> Result<T, Failure> {
    let value = if value.is_null() {
        Value::Object(serde_json::Map::new())
    } else {
        value
    };
    serde_json::from_value(value).map_err(|e| Failure::invalid(e.to_string()))
}

/// The factory a request is about: the one named, or the only one registered.
pub fn host(daemon: &Daemon, factory: Option<&str>) -> Result<Arc<FactoryHost>, Failure> {
    if let Some(id) = factory {
        return daemon
            .host(id)
            .ok_or_else(|| Failure::not_found(format!("no factory `{id}` is registered")));
    }
    let mut hosts = daemon.hosts();
    match hosts.len() {
        1 => Ok(hosts.remove(0)),
        0 => Err(Failure::not_found(
            "no factory is registered; run `pixelbots factory init <folder>` or `pixelbots factory register <folder>`",
        )),
        _ => Err(Failure::invalid(
            "several factories are registered; say which with --factory",
        )),
    }
}

/// Refuse new work while the daemon drains.
fn admitting(daemon: &Daemon) -> Result<(), Failure> {
    if daemon.is_draining() {
        return Err(Failure::new(
            code::SHUTTING_DOWN,
            "forged is shutting down; try again in a moment",
        ));
    }
    Ok(())
}

fn message_info(m: forge_store::messages::Message) -> forge_proto::MessageInfo {
    forge_proto::MessageInfo {
        seq: m.seq,
        id: m.id,
        channel: m.channel,
        author: m.author,
        author_kind: m.author_kind,
        text: m.text,
        ts_ms: m.ts_ms,
        run_id: m.run_id,
        reply: m.reply,
        visibility: match m.visibility {
            forge_core::chat::Visibility::All => forge_proto::Visibility::All,
            forge_core::chat::Visibility::Humans => forge_proto::Visibility::Humans,
        },
        approval: m.approval.map(approval_notice),
        ended: None,
        news: m.news.map(arrivals::news),
        limit_resets_at_ms: m.limit_resets_at_ms,
    }
}

/// How a run stands (spec §17.2).
fn run_standing(run: &forge_store::runs::Run) -> forge_core::standing::Standing {
    forge_core::standing::Standing::of_run(run.status, run.wait_reason)
}

fn standing(s: forge_core::standing::Standing) -> forge_proto::Standing {
    use forge_core::standing::Standing as D;
    use forge_proto::Standing as W;
    match s {
        D::Queued => W::Queued,
        D::Working => W::Working,
        D::AsksYou => W::AsksYou,
        D::CanGoOn => W::CanGoOn,
        D::WaitsForClaude => W::WaitsForClaude,
        D::NotStarting => W::NotStarting,
        D::Finished => W::Finished,
        D::Failed => W::Failed,
        D::Stopped => W::Stopped,
        D::NotStarted => W::NotStarted,
        D::Paused => W::Paused,
        D::Interrupted => W::Interrupted,
        D::WaitsForCards => W::WaitsForCards,
        D::NeedsABot => W::NeedsABot,
        D::OnNoBranch => W::OnNoBranch,
        D::ComingIn => W::ComingIn,
        D::DidntComeIn => W::DidntComeIn,
    }
}

/// The wire form of what a notice is about: the same JSON as the store's
/// `message.posted` event carries.
fn approval_notice(n: forge_core::approval::Notice) -> forge_proto::ApprovalNotice {
    use forge_core::approval::Notice as D;
    use forge_proto::ApprovalNotice as W;
    match n {
        D::Asks { id: n, what } => W::Asks { id: wire(n), what },
        D::Answers { id: n } => W::Answers { id: wire(n) },
    }
}

/// The wire form of how an ask ended: the same JSON as its last event has.
fn ask_ended(ended: forge_core::approval::AskEnded) -> forge_proto::AskEnded {
    use forge_core::approval::Ending as D;
    use forge_proto::Ending as W;
    forge_proto::AskEnded {
        kind: approval_kind(ended.kind),
        command: ended.command,
        how: match ended.how {
            D::Answered { answer, edited } => W::Answered {
                answer: grant_scope_info(answer),
                edited,
            },
            D::Expired => W::Expired,
            D::Superseded => W::Superseded,
        },
    }
}

fn approval_kind(k: forge_core::approval::ApprovalKind) -> forge_proto::ApprovalKind {
    use forge_core::approval::ApprovalKind as D;
    use forge_proto::ApprovalKind as W;
    match k {
        D::RunStart => W::RunStart,
        D::Permission => W::Permission,
        D::Gate => W::Gate,
        D::Interrupted => W::Interrupted,
        D::Proposal => W::Proposal,
        D::Trust => W::Trust,
        D::Reconnect => W::Reconnect,
        D::Escalation => W::Escalation,
        D::Budget => W::Budget,
        D::Mention => W::Mention,
        D::SkillChange => W::SkillChange,
        D::McpTools => W::McpTools,
        D::Brief => W::Brief,
        D::Term => W::Term,
        D::Decision => W::Decision,
        D::Done => W::Done,
        D::Question => W::Question,
        D::Plan => W::Plan,
        D::ProjectChange => W::ProjectChange,
        D::NewBot => W::NewBot,
        D::BotChange => W::BotChange,
        D::ReadCode => W::ReadCode,
    }
}

/// The wire form of a run's status. Exhaustive, so a new domain state can't
/// reach the wire unmapped.
fn run_status(s: forge_core::run::RunStatus) -> forge_proto::RunStatus {
    use forge_core::run::RunStatus as D;
    use forge_proto::RunStatus as W;
    match s {
        D::Proposed => W::Proposed,
        D::Queued => W::Queued,
        D::Running => W::Running,
        D::Waiting => W::Waiting,
        D::Completed => W::Completed,
        D::Failed => W::Failed,
        D::Cancelled => W::Cancelled,
        D::Rejected => W::Rejected,
        D::Suspended => W::Suspended,
        D::Interrupted => W::Interrupted,
    }
}

fn wait_reason(w: forge_core::run::WaitReason) -> forge_proto::WaitReason {
    use forge_core::run::WaitReason as D;
    use forge_proto::WaitReason as W;
    match w {
        D::Permission => W::Permission,
        D::Gate => W::Gate,
        D::Budget => W::Budget,
        D::Provider => W::Provider,
        D::GoOn => W::GoOn,
        D::Question => W::Question,
        D::Start => W::Start,
        D::You => W::You,
    }
}

fn approval_status(s: forge_core::approval::ApprovalStatus) -> forge_proto::ApprovalStatus {
    use forge_core::approval::ApprovalStatus as D;
    use forge_proto::ApprovalStatus as W;
    match s {
        D::Pending => W::Pending,
        D::Approved => W::Approved,
        D::Rejected => W::Rejected,
        D::Expired => W::Expired,
        D::Superseded => W::Superseded,
    }
}

pub(super) fn grant_scope(s: forge_proto::GrantScope) -> forge_core::approval::GrantScope {
    use forge_core::approval::GrantScope as D;
    use forge_proto::GrantScope as W;
    match s {
        W::Once => D::Once,
        W::Run => D::Run,
        W::Mac => D::Mac,
        W::Team => D::Team,
        W::Deny => D::Deny,
    }
}

fn grant_scope_info(s: forge_core::approval::GrantScope) -> forge_proto::GrantScope {
    use forge_core::approval::GrantScope as D;
    use forge_proto::GrantScope as W;
    match s {
        D::Once => W::Once,
        D::Run => W::Run,
        D::Mac => W::Mac,
        D::Team => W::Team,
        D::Deny => W::Deny,
    }
}

fn file_op(op: forge_core::run::FileOp) -> forge_proto::FileOp {
    use forge_core::run::FileOp as D;
    use forge_proto::FileOp as W;
    match op {
        D::Read => W::Read,
        D::Write => W::Write,
        D::Delete => W::Delete,
    }
}

fn budget(b: forge_core::budget::Exhausted) -> forge_proto::Budget {
    use forge_core::budget::Exhausted as D;
    use forge_proto::Budget as W;
    match b {
        D::Tokens => W::Tokens,
        D::ToolCalls => W::ToolCalls,
        D::WallTime => W::WallTime,
    }
}

pub(crate) fn snapshot_kind(k: forge_core::git::SnapshotKind) -> forge_proto::SnapshotKind {
    use forge_core::git::{Destructive as D, SnapshotKind as K};
    use forge_proto::SnapshotKind as W;
    match k {
        K::Before(D::ResetHard) => W::ResetHard,
        K::Before(D::Clean) => W::Clean,
        K::Before(D::DiscardChanges) => W::DiscardChanges,
        K::Before(D::ForcePush) => W::ForcePush,
        K::Before(D::DeleteBranch) => W::DeleteBranch,
        K::Before(D::DropStash) => W::DropStash,
        K::Before(D::DropReflog) => W::DropReflog,
        K::Before(D::DeleteRef) => W::DeleteRef,
        K::Restore => W::Restore,
    }
}

/// Where a piece of content came from (spec §16.1), as clients read it.
fn trust_label(t: forge_core::chat::Trust) -> forge_proto::Trust {
    use forge_core::chat::Trust as D;
    use forge_proto::Trust as W;
    match t {
        D::You => W::You,
        D::Factory => W::Factory,
        D::Bot => W::Bot,
        D::External => W::External,
    }
}

fn trust_change(c: forge_core::approval::TrustChange) -> forge_proto::TrustChange {
    use forge_core::approval::TrustChange as D;
    use forge_proto::TrustChange as W;
    match c {
        D::Changed => W::Changed,
        D::New => W::New,
        D::Deleted => W::Deleted,
    }
}

fn step_kind(k: forge_core::run::StepKind) -> forge_proto::StepKind {
    use forge_core::run::StepKind as D;
    use forge_proto::StepKind as W;
    match k {
        D::ModelCall => W::ModelCall,
        D::ToolCall => W::ToolCall,
    }
}

pub(crate) fn step_status(s: forge_core::run::StepStatus) -> forge_proto::StepStatus {
    use forge_core::run::StepStatus as D;
    use forge_proto::StepStatus as W;
    match s {
        D::Started => W::Started,
        D::Finished => W::Finished,
        D::Unknown => W::Unknown,
        D::Failed => W::Failed,
    }
}

/// A run without what's written about it, which `run.list` adds.
fn run_summary(r: &forge_store::runs::Run) -> forge_proto::RunSummary {
    forge_proto::RunSummary {
        number: wire(r.number),
        id: r.id.clone(),
        bot: r.bot.clone(),
        channel: r.channel.clone(),
        status: run_status(r.status),
        wait_reason: r.wait_reason.map(wait_reason),
        standing: standing(run_standing(r)),
        authorization: r.authorization.as_str().into(),
        mode: r.mode.as_str().into(),
        created_at_ms: r.created_at_ms,
        updated_at_ms: r.updated_at_ms,
        error: r.error.clone(),
        tokens_in: wire(r.tokens_in),
        tokens_out: wire(r.tokens_out),
        project: r.project.clone(),
        card: r.card.map(wire),
        card_title: None,
        tainted: r.tainted,
        taint_sources: r.taint_sources.clone(),
        routine: r.routine.clone(),
        asked: None,
        said: None,
        limit_resets_at_ms: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_fails_once_some_is_stored_is_never_said_as_a_refusal() {
        for e in [
            StoreError::Conflict("it ended".into()),
            StoreError::NotFound("it's gone".into()),
            StoreError::Closed,
        ] {
            assert_eq!(Failure::half_done(e).into_rpc().code, code::INTERNAL);
        }
    }

    /// Past the phone's own way in, nothing would look at what it signed.
    #[tokio::test]
    async fn a_phones_answer_that_isnt_a_write_of_its_own_is_refused() {
        let (_home, daemon, _host) = crate::testing::forged_with_factory().await;
        let answered = async |by| {
            let answer = serde_json::json!({ "id": 1, "answer": "once" });
            let said = handle(&daemon, method::APPROVAL_RESOLVE, answer, by).await;
            said.expect_err("refused").into_rpc().code
        };
        assert_eq!(answered(Caller::Phone(1)).await, code::FORBIDDEN);
        // The Mac's is looked up: there's no such ask.
        assert_eq!(answered(Caller::Mac).await, code::NOT_FOUND);
    }

    /// A client reads it from history and from the ask's event alike.
    #[test]
    fn how_an_ask_ended_is_the_same_json_from_the_store_and_on_the_wire() {
        use forge_core::approval::{ApprovalKind, AskEnded, Ending, GrantScope};
        let mut ways = vec![Ending::Expired, Ending::Superseded];
        for &answer in GrantScope::ALL {
            ways.extend([true, false].map(|edited| Ending::Answered { answer, edited }));
        }
        for &kind in ApprovalKind::ALL {
            for &how in &ways {
                for command in [true, false] {
                    let ours = AskEnded { kind, command, how };
                    assert_eq!(
                        serde_json::to_value(ask_ended(ours)).unwrap(),
                        serde_json::to_value(ours).unwrap()
                    );
                }
            }
        }
    }

    #[test]
    fn a_standing_has_the_same_word_on_the_wire() {
        let ours = forge_core::standing::Standing::ALL;
        for &ours in ours {
            assert_eq!(standing(ours).as_str(), ours.as_str());
        }
        assert_eq!(ours.len(), forge_proto::Standing::ALL.len());
    }
}
