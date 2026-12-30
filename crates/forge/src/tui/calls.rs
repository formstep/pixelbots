//! The TUI's calls to forged: each [`Request`] the app asks for becomes
//! one RPC, and its answer comes back to the app as a [`Msg`]. Nothing
//! here draws or reads a key; the connection itself is the runtime's.

mod at_once;
mod board;
mod each;
mod models;
mod no;
pub(super) mod opening;
mod posts;
mod project_files;
mod projects;

use super::activity;
use super::app::{Msg, Request};
use super::board::BoardMsg;
use super::dialog::form::Answered;
use super::first_launch::{StarterCall, StarterMsg};
use super::install::{self, TemplateCall, TemplateMsg};
use super::knowledge::{KnowledgeCall, KnowledgeMsg};
use super::memory::{MemoryCall, MemoryEdit};
use super::messages::Page;
use super::routines::{RoutineCall, RoutinesMsg};
use super::secrets::{SecretCall, SecretsMsg};
use super::settings::lines::Line;
use super::{Input, Session, shell_folder_from};
use crate::cmd::{admin, mcp};
use crate::launch;
use forge::Client;
use forge_proto::{
    ApprovalInfo, ApprovalListParams, ApprovalResolveParams, ArtifactDetail, ArtifactInfo,
    ArtifactListParams, ArtifactParams, ArtifactPinParams, EventQueryParams, EventRecord,
    FactoryParams, GitRestoreParams, GitSnapshotsParams, HistoryParams, MacSettings,
    McpConnectParams, McpConnectReply, McpServerInfo, McpServerParams, MeInfo, MemoryCreateParams,
    MemoryInfo, MemoryListParams, MemoryParams, MemoryUpdateParams, MessageInfo,
    MessageShareParams, ProposalEditParams, RestoreResult, RoutineHistoryParams, RoutineInfo,
    RoutineParams, RoutineStarted, RoutinesPaused, RunListParams, RunParams, RunSummary,
    SecretInfo, SecretNameParams, SecretSetParams, SnapshotInfo, StarterAddParams,
    StarterSuggestParams, TemplateInstallParams, TemplatePreviewParams, UsageSummary,
    UsageSummaryParams, method,
};
use std::collections::BTreeMap;
use std::sync::Arc;
use tokio::sync::mpsc;

/// Do what the app asked and report back as a message.
pub(super) async fn perform(
    request: Request,
    session: Arc<Session>,
    tx: mpsc::UnboundedSender<Input>,
) {
    let msg = match request {
        Request::Filled(request) => answered(*request, &session).await,
        request => said(request, &session).await.map(|(msg, _)| msg),
    };
    // The TUI may have quit meanwhile; then nobody needs the answer.
    if let Some(msg) = msg {
        let _ = tx.send(Input::App(msg));
    }
}

/// What came of `request`, for the form that sent it.
async fn answered(request: Request, session: &Session) -> Option<Msg> {
    let (msg, refused) = said(request.clone(), session).await?;
    Some(Msg::Filled(Box::new(Answered {
        request,
        msg,
        refused,
    })))
}

/// What the app hears of `request`, if anything, and why it wasn't done if
/// it wasn't.
async fn said(request: Request, session: &Session) -> Option<(Msg, Option<String>)> {
    if let Request::NewFactory(plan) = request {
        let made = projects::make_factory(plan).await;
        return Some((Msg::FactoryMade(made), None));
    }
    let Some(client) = session.client() else {
        let why = "Forge's background service isn't connected yet".to_string();
        return Some((unsent(&request, why.clone()), Some(why)));
    };
    let msg = match call(&client, session.factory(), request).await {
        Ok(msg) => msg?,
        Err(e) => {
            let why = e.to_string();
            return Some((Msg::Note(why.clone()), Some(why)));
        }
    };
    let refused = match &msg {
        Msg::Board(BoardMsg::Changed(Err(why))) => Some(why.clone()),
        _ => None,
    };
    Some((msg, refused))
}

/// What the app hears about a request that never reached forged: an
/// answer's card comes back to be answered again.
fn unsent(request: &Request, why: String) -> Msg {
    match request {
        Request::Resolve { id, .. } | Request::Pick { id, .. } => Msg::Answered {
            id: *id,
            reply: Err(why),
        },
        Request::SayNo { no, .. } => Msg::NoRefused {
            no: no.clone(),
            why,
        },
        Request::Board(call) => Msg::Board(board::refused(call, why)),
        Request::Memory(MemoryCall::Load { bot, .. }) => Msg::Memories {
            bot: bot.clone(),
            answer: Err(why),
        },
        Request::ProjectFiles(call) => project_files::refused(call, why),
        Request::Routines(call) => Msg::Routines(RoutinesMsg::Failed(call.clone(), why)),
        Request::Template(call) => Msg::Template(TemplateMsg::Failed(call.clone(), why)),
        Request::Starter(call) => Msg::Starter(StarterMsg::Failed(call.clone(), why)),
        Request::LoadProjects => Msg::Projects(Err(why)),
        Request::LoadUsage => Msg::Usage(Err(why)),
        Request::LoadUsageOf(project) => Msg::UsageOf {
            project: project.clone(),
            answer: Err(why),
        },
        Request::LoadLimits => Msg::Limits(Err(why)),
        Request::LoadMacSettings | Request::SetMacSettings(_) => Msg::MacSettings(Err(why)),
        Request::LoadBotsAtOnce => Msg::BotsAtOnce(Err(why)),
        Request::SetBotsAtOnce(_) => Msg::BotsAtOnceSet(Err(why)),
        Request::Models(call) => models::failed(call.clone(), why),
        Request::Secrets(call) => Msg::Secrets(SecretsMsg::refused(call.line(), why)),
        Request::LoadRun(run) => Msg::RunUnread { run: *run, why },
        Request::LoadHistory(channel) => Msg::HistoryUnread {
            channel: channel.clone(),
            why,
        },
        Request::LoadOlder { channel, .. } => Msg::Older {
            channel: channel.clone(),
            answer: Err(why),
        },
        Request::Post(message) => Msg::Posted {
            message: message.clone(),
            answer: Err(why),
        },
        Request::Preview(message) => Msg::Preview {
            message: message.clone(),
            answer: Err(why),
        },
        _ => Msg::Note(why),
    }
}

async fn call(
    client: &Client,
    factory: Option<String>,
    request: Request,
) -> Result<Option<Msg>, forge::ClientError> {
    let run = |run| RunParams {
        factory: factory.clone(),
        run,
    };
    Ok(Some(match request {
        Request::Models(call) => models::call(client, factory, call).await,
        Request::Post(message) => posts::post(client, factory, message).await,
        Request::Preview(message) => posts::preview(client, factory, message).await,
        Request::LoadHistory(channel) => history(client, factory, channel).await,
        Request::LoadOlder { channel, before } => older(client, factory, channel, before).await,
        Request::LoadBots => Msg::Bots(
            client
                .call(method::BOT_LIST, FactoryParams { factory })
                .await?,
        ),
        Request::LoadRuns => runs(client, factory).await?,
        Request::LoadUsage => Msg::Usage(usage(client, factory, None).await),
        Request::LoadUsageOf(project) => Msg::UsageOf {
            answer: usage(client, factory, Some(project.clone())).await,
            project,
        },
        Request::LoadLimits => limits(client).await,
        Request::LoadMacSettings => mac_settings(client.call(method::SETTINGS_GET, ()).await),
        Request::SetMacSettings(settings) => {
            mac_settings(client.call(method::SETTINGS_SET, settings).await)
        }
        Request::LoadBotsAtOnce => at_once::load(client, factory).await,
        Request::SetBotsAtOnce(runs) => at_once::set(client, factory, runs).await,
        Request::LoadRun(n) => Msg::Run(Box::new(client.call(method::RUN_GET, run(n)).await?)),
        Request::LoadProjects => projects(client, factory).await,
        Request::LoadMe => Msg::Me(client.call::<_, MeInfo>(method::ME_GET, ()).await?.handle),
        Request::LoadShellFolder => Msg::ShellFolder(shell_folder_from(client, factory).await),
        Request::LoadActivity => Msg::Activity(
            client
                .call(method::EVENT_QUERY, activity::query(factory))
                .await?,
        ),
        Request::LoadAsks => return load_asks(client, factory).await.map(Some),
        Request::Resolve {
            id,
            answer,
            command,
        } => {
            let params = ApprovalResolveParams {
                factory,
                id,
                answer,
                command,
                words: None,
            };
            return Ok(Some(resolve(client, params).await));
        }
        Request::Pick { id, choice } => no::pick(client, factory, id, choice).await,
        Request::SayNo { no, command } => {
            return Ok(Some(no::say(client, factory, no, command).await));
        }
        Request::GitSnapshots => return snapshots(client, factory).await.map(Some),
        Request::GitRestore(id) => {
            let done: RestoreResult = client
                .call(method::GIT_RESTORE, GitRestoreParams { factory, id })
                .await?;
            Msg::Note(crate::cmd::git::restored(&done))
        }
        Request::Resume(n) => changed(&client.call(method::RUN_RESUME, run(n)).await?),
        Request::Cancel(n) => changed(&client.call(method::RUN_CANCEL, run(n)).await?),
        Request::StopRollCall(runs) => {
            return each::run(client, factory, method::RUN_CANCEL, runs).await;
        }
        Request::GoOn(runs) => return each::run(client, factory, method::RUN_RESUME, runs).await,
        Request::Discard(n) => changed(&client.call(method::RUN_DISCARD, run(n)).await?),
        Request::Doctor => Msg::Doctor(launch::doctor(client).await?),
        Request::LoadLog(search) => {
            let events = log_page(client, factory, &search).await?;
            Msg::Log { search, events }
        }
        Request::Board(call) => Msg::Board(board::make(client, factory, call).await),
        // Made on a connection of its own, and what a form sent: neither
        // comes here, see [`said`] and [`perform`].
        Request::NewFactory(_) | Request::Filled(_) => return Ok(None),
        Request::Share(id) => {
            let _: MessageInfo = client
                .call(method::MESSAGE_SHARE, MessageShareParams { factory, id })
                .await?;
            Msg::Note("shared with the chat's bots".into())
        }
        Request::EditProposal { id, content } => edit_text(client, factory, id, content).await?,
        Request::Memory(call) => memory(client, factory, call).await?,
        Request::Secrets(call) => {
            let line = call.line();
            let made = secrets(client, factory, call).await;
            Msg::Secrets(made.unwrap_or_else(|e| SecretsMsg::refused(line, e.to_string())))
        }
        Request::Knowledge(call) => Msg::Knowledge(knowledge(client, factory, call).await?),
        Request::ProjectFiles(call) => project_files::make(client, factory, call).await,
        Request::Routines(call) => Msg::Routines(routines(client, factory, call).await),
        Request::Template(call) => Msg::Template(template(client, factory, call).await),
        Request::Starter(call) => Msg::Starter(starter(client, factory, call).await),
    }))
}

/// How much of your subscriptions' limits is used.
async fn limits(client: &Client) -> Msg {
    let limits = client.call(method::USAGE_LIMITS, ()).await;
    Msg::Limits(limits.map_err(|e| e.to_string()))
}

/// A call for a bot's memory. Your text for a memory replaces its
/// text and keeps its tags; a new one has none.
async fn memory(
    client: &Client,
    factory: Option<String>,
    call: MemoryCall,
) -> Result<Msg, forge::ClientError> {
    let (did, m): (&str, MemoryInfo) = match call {
        MemoryCall::Load { bot, least_used } => {
            let params = MemoryListParams {
                factory,
                bot: bot.clone(),
                least_used,
                limit: None,
            };
            let list = client.call(method::MEMORY_LIST, params).await;
            let answer = list.map_err(|e| e.to_string());
            return Ok(Msg::Memories { bot, answer });
        }
        MemoryCall::Save(MemoryEdit {
            id: Some(id), text, ..
        }) => {
            let params = MemoryUpdateParams {
                factory,
                id,
                text,
                tags: None,
            };
            ("kept", client.call(method::MEMORY_UPDATE, params).await?)
        }
        MemoryCall::Save(MemoryEdit {
            id: None,
            bot,
            text,
        }) => {
            let params = MemoryCreateParams {
                factory,
                bot,
                text,
                tags: Vec::new(),
            };
            ("kept", client.call(method::MEMORY_CREATE, params).await?)
        }
        MemoryCall::Delete(id) => {
            let params = MemoryParams { factory, id };
            ("deleted", client.call(method::MEMORY_DELETE, params).await?)
        }
    };
    Ok(Msg::Note(format!("{did} memory {} of {}", m.id, m.bot)))
}

/// The factory's secrets, and its MCP servers.
async fn listed(
    client: &Client,
    factory: Option<String>,
) -> Result<(Vec<SecretInfo>, Vec<McpServerInfo>), forge::ClientError> {
    let of = |factory| FactoryParams { factory };
    let secrets = client
        .call(method::SECRET_LIST, of(factory.clone()))
        .await?;
    let servers = client.call(method::MCP_SERVERS, of(factory)).await?;
    Ok((secrets, servers))
}

/// A call for the secrets and servers. A value goes to forged and nowhere
/// else.
async fn secrets(
    client: &Client,
    factory: Option<String>,
    call: SecretCall,
) -> Result<SecretsMsg, forge::ClientError> {
    let changed = |line, note| SecretsMsg::Changed { line, note };
    let connected = |server: String| changed(Line::Server(server.clone()), mcp::connected(&server));
    Ok(match call {
        SecretCall::Load => {
            let (secrets, servers) = listed(client, factory).await?;
            SecretsMsg::Listed(secrets, servers)
        }
        SecretCall::Set { name, value } => {
            let params = SecretSetParams {
                factory,
                name: name.clone(),
                value: value.reveal(),
            };
            let () = client.call(method::SECRET_SET, params).await?;
            let note = admin::secret_set(&name);
            changed(Line::Secret(name), note)
        }
        SecretCall::Delete(name) => {
            let params = SecretNameParams {
                factory,
                name: name.clone(),
            };
            let () = client.call(method::SECRET_DELETE, params).await?;
            let note = admin::secret_deleted(&name);
            changed(Line::Secret(name), note)
        }
        SecretCall::Connect { server, values } => {
            let params = McpConnectParams {
                factory,
                server: server.clone(),
                values: values.into_iter().map(|(k, v)| (k, v.reveal())).collect(),
            };
            let _: McpConnectReply = client.call(method::MCP_CONNECT, params).await?;
            connected(server)
        }
        SecretCall::SignIn(server) => {
            let params = McpConnectParams {
                factory,
                server: server.clone(),
                values: BTreeMap::new(),
            };
            let reply: McpConnectReply = client.call(method::MCP_CONNECT, params).await?;
            match reply.sign_in {
                Some(page) => SecretsMsg::SignIn { server, page },
                None => connected(server),
            }
        }
        SecretCall::SignedIn(server) => {
            let params = McpServerParams {
                factory,
                server: server.clone(),
            };
            let () = client.call(method::MCP_CONNECT_WAIT, params).await?;
            connected(server)
        }
        SecretCall::Disconnect(server) => {
            let params = McpServerParams {
                factory,
                server: server.clone(),
            };
            let () = client.call(method::MCP_DISCONNECT, params).await?;
            let note = mcp::disconnected(&server);
            changed(Line::Server(server), note)
        }
    })
}

/// A call for the Knowledge screen. A pin answers with the list as it is
/// then; a document forged can't read answers with why.
async fn knowledge(
    client: &Client,
    factory: Option<String>,
    call: KnowledgeCall,
) -> Result<KnowledgeMsg, forge::ClientError> {
    let list = |factory| ArtifactListParams { factory };
    match call {
        KnowledgeCall::List => {
            let listed = client.call(method::ARTIFACT_LIST, list(factory)).await?;
            Ok(KnowledgeMsg::Listed(listed))
        }
        KnowledgeCall::Pin { id, pinned } => {
            let params = ArtifactPinParams {
                factory: factory.clone(),
                id,
                pinned,
            };
            let _: ArtifactInfo = client.call(method::ARTIFACT_PIN, params).await?;
            let listed = client.call(method::ARTIFACT_LIST, list(factory)).await?;
            Ok(KnowledgeMsg::Listed(listed))
        }
        KnowledgeCall::Get(id) => {
            let params = ArtifactParams { factory, id };
            let text = match client
                .call::<_, ArtifactDetail>(method::ARTIFACT_GET, params)
                .await
            {
                Ok(shown) => Ok(shown.text),
                Err(forge::ClientError::Rpc(why)) => Err(why.message),
                Err(e) => return Err(e),
            };
            Ok(KnowledgeMsg::Shown { id, text })
        }
    }
}

/// A call for first launch's form. The folder you're in goes with each
/// suggestion asked for, for forged to name the one it would read; once
/// you've said yes, the folder you said yes to goes instead, and only that
/// one is read.
async fn starter(client: &Client, factory: Option<String>, call: StarterCall) -> StarterMsg {
    let asked = call.clone();
    let here = std::env::current_dir()
        .ok()
        .map(|d| d.display().to_string());
    let reply = match call {
        StarterCall::Suggest { yes, answer } => {
            let params = StarterSuggestParams {
                factory,
                read: yes.is_some(),
                folder: yes.or(here),
                answer,
                narrowed: BTreeMap::new(),
            };
            client
                .call(method::STARTER_SUGGEST, params)
                .await
                .map(|s| StarterMsg::Suggested(asked.clone(), Box::new(s)))
        }
        StarterCall::Check { ref bot, ref text } => {
            let params = StarterSuggestParams {
                factory,
                narrowed: BTreeMap::from([(bot.clone(), text.clone())]),
                ..Default::default()
            };
            client
                .call(method::STARTER_SUGGEST, params)
                .await
                .map(|s| StarterMsg::Suggested(asked.clone(), Box::new(s)))
        }
        StarterCall::Add { bots, narrowed } => {
            let params = StarterAddParams {
                factory,
                bots,
                narrowed,
            };
            client
                .call(method::STARTER_ADD, params)
                .await
                .map(StarterMsg::Added)
        }
    };
    reply.unwrap_or_else(|e| StarterMsg::Failed(asked, e.to_string()))
}

/// A call for `/install`'s form. A path on this Mac is made whole from
/// where the TUI was started; the reply names what you asked, so one for
/// an earlier `/install` is told apart.
async fn template(client: &Client, factory: Option<String>, call: TemplateCall) -> TemplateMsg {
    let asked = call.clone();
    let reply = match call {
        TemplateCall::Preview(what) => {
            let params = TemplatePreviewParams {
                factory,
                url: install::whole(&what.url),
                folder: what.folder.clone(),
                at: what.at.clone(),
                narrowed: what.narrowed.clone(),
            };
            client
                .call(method::TEMPLATE_PREVIEW, params)
                .await
                .map(|p| TemplateMsg::Previewed(what, Box::new(p)))
        }
        TemplateCall::Install {
            url,
            folder,
            commit,
            digest,
            narrowed,
        } => {
            let params = TemplateInstallParams {
                factory,
                url,
                folder,
                commit,
                digest,
                narrowed,
            };
            client
                .call(method::TEMPLATE_INSTALL, params)
                .await
                .map(TemplateMsg::Installed)
        }
    };
    reply.unwrap_or_else(|e| TemplateMsg::Failed(asked, e.to_string()))
}

/// A call for the factory's routines. What it changes comes back as
/// an event, which lists them again; what forged refuses is said on the
/// page, where you asked.
async fn routines(client: &Client, factory: Option<String>, call: RoutineCall) -> RoutinesMsg {
    let asked = call.clone();
    routine_call(client, factory, call)
        .await
        .unwrap_or_else(|e| RoutinesMsg::Failed(asked, format!("forge: {e}")))
}

async fn routine_call(
    client: &Client,
    factory: Option<String>,
    call: RoutineCall,
) -> Result<RoutinesMsg, forge::ClientError> {
    let one = |name| RoutineParams {
        factory: factory.clone(),
        name,
    };
    let all = FactoryParams {
        factory: factory.clone(),
    };
    let asked = call.clone();
    let note = match call {
        RoutineCall::Load => {
            let list = client.call(method::ROUTINE_LIST, all).await?;
            return Ok(RoutinesMsg::Listed(list));
        }
        RoutineCall::LoadHappened(name) => {
            let params = RoutineHistoryParams {
                factory,
                name: name.clone(),
                limit: 20,
            };
            let fires = client.call(method::ROUTINE_HISTORY, params).await?;
            return Ok(RoutinesMsg::Happened(name, fires));
        }
        RoutineCall::SwitchOn(name) => {
            let now: RoutineInfo = client.call(method::ROUTINE_ENABLE, one(name)).await?;
            forge::routines::switched_on(&now)
        }
        RoutineCall::SwitchOff(name) => {
            let now: RoutineInfo = client.call(method::ROUTINE_DISABLE, one(name)).await?;
            forge::routines::switched_off(&now)
        }
        RoutineCall::RunNow(name) => {
            let run: RoutineStarted = client.call(method::ROUTINE_RUN_NOW, one(name)).await?;
            forge::routines::started(&run)
        }
        RoutineCall::PauseAll => {
            let paused: RoutinesPaused = client.call(method::ROUTINE_PAUSE_ALL, all).await?;
            forge::routines::paused(&paused, forge::routines::RESUME)
        }
        RoutineCall::ResumeAll => {
            let () = client.call(method::ROUTINE_RESUME_ALL, all).await?;
            forge::routines::RESUMED.into()
        }
    };
    Ok(RoutinesMsg::Did(asked, note))
}

/// The newest runs, and every older one that hasn't ended.
async fn runs(client: &Client, factory: Option<String>) -> Result<Msg, forge::ClientError> {
    let params = RunListParams {
        factory,
        limit: 200,
    };
    Ok(Msg::Runs(client.call(method::RUN_LIST, params).await?))
}

/// What the runs of `project` used, or the whole factory's; the page that
/// shows it says why it can't be read, as where an older forged can't say.
async fn usage(
    client: &Client,
    factory: Option<String>,
    project: Option<String>,
) -> Result<UsageSummary, String> {
    let params = UsageSummaryParams { factory, project };
    let asked = client.call(method::USAGE_SUMMARY, params);
    asked.await.map_err(|e| e.to_string())
}

/// This Mac's settings as forged has them now; their line says why it
/// couldn't read or keep them.
fn mac_settings(answer: Result<MacSettings, forge::ClientError>) -> Msg {
    Msg::MacSettings(answer.map_err(|e| e.to_string()))
}

/// The newest messages of a chat, which says why when they don't load.
async fn history(client: &Client, factory: Option<String>, channel: String) -> Msg {
    match messages(client, factory, channel.clone(), None).await {
        Ok(page) => Msg::History { channel, page },
        Err(e) => Msg::HistoryUnread {
            channel,
            why: e.to_string(),
        },
    }
}

/// The messages of a chat before the one numbered `before`; the chat
/// says why when they don't load.
async fn older(client: &Client, factory: Option<String>, channel: String, before: i64) -> Msg {
    let answer = messages(client, factory, channel.clone(), Some(before)).await;
    Msg::Older {
        channel,
        answer: answer.map_err(|e| e.to_string()),
    }
}

/// The last page of a chat's messages before the one numbered `before`.
async fn messages(
    client: &Client,
    factory: Option<String>,
    channel: String,
    before: Option<i64>,
) -> Result<Page, forge::ClientError> {
    let params = HistoryParams {
        factory,
        channel,
        before,
        limit: Page::ASK,
    };
    let found = client.call(method::CHANNEL_HISTORY, params).await?;
    Ok(Page::new(found))
}

/// The factory's projects; the chat says why forged couldn't list them.
async fn projects(client: &Client, factory: Option<String>) -> Msg {
    let listed = client
        .call(method::PROJECT_LIST, FactoryParams { factory })
        .await;
    Msg::Projects(listed.map_err(|e| forge::text::clean(&e.to_string())))
}

/// The newest page of the log matching `search` (spec §10.4).
async fn log_page(
    client: &Client,
    factory: Option<String>,
    search: &str,
) -> Result<Vec<EventRecord>, forge::ClientError> {
    client
        .call(
            method::EVENT_QUERY,
            EventQueryParams {
                factory,
                after_seq: None,
                before_seq: None,
                kind: None,
                text: Some(search.to_string()).filter(|s| !s.trim().is_empty()),
                limit: 500,
            },
        )
        .await
}

/// The permission asks waiting on you.
async fn load_asks(client: &Client, factory: Option<String>) -> Result<Msg, forge::ClientError> {
    Ok(Msg::Asks(
        client
            .call(
                method::APPROVAL_LIST,
                ApprovalListParams {
                    factory,
                    all: false,
                    limit: 100,
                },
            )
            .await?,
    ))
}

/// Answer an ask; a refusal gives its card back.
async fn resolve(client: &Client, params: ApprovalResolveParams) -> Msg {
    let id = params.id;
    let answered: Result<ApprovalInfo, _> = client.call(method::APPROVAL_RESOLVE, params).await;
    Msg::Answered {
        id,
        reply: answered.map(|_taken| ()).map_err(|e| e.to_string()),
    }
}

/// Replace a skill change's text; its card shows the new text once
/// `approval.edited` comes.
async fn edit_text(
    client: &Client,
    factory: Option<String>,
    id: u64,
    content: String,
) -> Result<Msg, forge::ClientError> {
    let params = ProposalEditParams {
        factory,
        id,
        content,
    };
    let _: ApprovalInfo = client.call(method::PROPOSAL_EDIT, params).await?;
    Ok(Msg::Note(format!(
        "your text replaces the proposed one in approval {id}"
    )))
}

/// The newest git snapshots, as a note.
async fn snapshots(client: &Client, factory: Option<String>) -> Result<Msg, forge::ClientError> {
    let found: Vec<SnapshotInfo> = client
        .call(
            method::GIT_SNAPSHOTS,
            GitSnapshotsParams { factory, limit: 5 },
        )
        .await?;
    Ok(Msg::Note(if found.is_empty() {
        crate::cmd::git::NONE.into()
    } else {
        found
            .iter()
            .map(|s| crate::cmd::git::line(s).trim().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    }))
}

fn changed(run: &RunSummary) -> Msg {
    Msg::Note(forge::runs::is_now(run))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::board::BoardCall;
    use crate::tui::composer::Outgoing;
    use crate::tui::page_prompt::About;
    use crate::tui::project_files::{ProjectFilesCall, ProjectFilesMsg};
    use crate::tui::saying_no::{No, NoTo};
    use forge_proto::GrantScope;

    #[test]
    fn what_never_left_says_so_where_it_was_asked() {
        let answer = Request::Resolve {
            id: 7,
            answer: GrantScope::Run,
            command: None,
        };
        assert!(matches!(
            unsent(&answer, "no connection".into()),
            Msg::Answered {
                id: 7,
                reply: Err(_)
            }
        ));
        let pick = Request::Pick { id: 9, choice: 2 };
        assert!(matches!(
            unsent(&pick, String::new()),
            Msg::Answered {
                id: 9,
                reply: Err(_)
            }
        ));
        let asked = crate::tui::not_done::tests::done_ask(7);
        let no = No {
            to: NoTo::of(&asked).expect("it takes words"),
            words: "the header".into(),
        };
        let answer = Request::SayNo {
            no: no.clone(),
            command: None,
        };
        assert!(matches!(
            unsent(&answer, String::new()),
            Msg::NoRefused { no: kept, .. } if kept == no
        ));
        let from_a_page = Outgoing {
            channel: "all".into(),
            text: "split it".into(),
            about: Some(About::Knowledge),
            bot: None,
        };
        for message in [from_a_page, Outgoing::in_chat("shop", "split it")] {
            assert!(matches!(
                unsent(&Request::Post(message.clone()), String::new()),
                Msg::Posted { answer: Err(_), message: kept } if kept == message
            ));
            assert!(matches!(
                unsent(&Request::Preview(message), String::new()),
                Msg::Preview { answer: Err(_), .. }
            ));
        }
        let history = Request::LoadHistory("shop".into());
        assert!(matches!(
            unsent(&history, String::new()),
            Msg::HistoryUnread { channel, .. } if channel == "shop"
        ));
        let boards = Request::Board(BoardCall::Boards);
        assert!(matches!(
            unsent(&boards, String::new()),
            Msg::Board(BoardMsg::Unlisted(_))
        ));
        let open = Request::Board(BoardCall::Open(83));
        assert!(matches!(
            unsent(&open, String::new()),
            Msg::Board(BoardMsg::Unopened { card: 83, .. })
        ));
        let list = Request::ProjectFiles(ProjectFilesCall::List("shop".into()));
        assert!(matches!(
            unsent(&list, String::new()),
            Msg::ProjectFiles(ProjectFilesMsg::Listed { project, answer: Err(_) })
                if project == "shop"
        ));
        let read = Request::ProjectFiles(ProjectFilesCall::Read {
            project: "shop".into(),
            number: 7,
            name: "plan.md".into(),
        });
        assert!(matches!(
            unsent(&read, String::new()),
            Msg::ProjectFiles(ProjectFilesMsg::Read {
                number: 7,
                answer: Err(_)
            })
        ));
        assert!(matches!(
            unsent(&Request::LoadAsks, String::new()),
            Msg::Note(_)
        ));
    }

    #[test]
    fn a_secret_or_server_that_never_left_says_so_on_its_line() {
        let load = Request::Secrets(SecretCall::Load);
        assert!(matches!(
            unsent(&load, String::new()),
            Msg::Secrets(SecretsMsg::Unlisted(_))
        ));
        let github = || "github".to_string();
        for call in [
            SecretCall::SignIn(github()),
            SecretCall::SignedIn(github()),
            SecretCall::Disconnect(github()),
            SecretCall::Connect {
                server: github(),
                values: Vec::new(),
            },
        ] {
            assert!(matches!(
                unsent(&Request::Secrets(call), String::new()),
                Msg::Secrets(SecretsMsg::Failed { line: Line::Server(id), .. }) if id == "github"
            ));
        }
        let delete = Request::Secrets(SecretCall::Delete("KEY".into()));
        assert!(matches!(
            unsent(&delete, String::new()),
            Msg::Secrets(SecretsMsg::Failed { line: Line::Secret(name), .. }) if name == "KEY"
        ));
    }
}
