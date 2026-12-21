//! The TUI's calls to forged: each [`Request`] the app asks for becomes
//! one RPC, and its answer comes back to the app as a [`Msg`]. Nothing
//! here draws or reads a key; the connection itself is the runtime's.

mod projects;

use super::activity;
use super::app::{Msg, Request};
use super::automations::{AutomationCall, AutomationsMsg};
use super::board::{BoardCall, BoardMsg, Commented, Hold};
use super::dialog::form::Answered;
use super::files::{FilesCall, FilesMsg};
use super::first_launch::{StarterCall, StarterMsg};
use super::install::{self, TemplateCall, TemplateMsg};
use super::memory::{MemoryCall, MemoryEdit};
use super::messages::Page;
use super::secrets::{SecretCall, SecretsMsg};
use super::setups::{SetupCall, SetupMsg};
use super::{Input, Session, shell_folder_from};
use forge::Client;
use forge_proto::{
    ApprovalInfo, ApprovalListParams, ApprovalResolveParams, ArtifactDetail, ArtifactInfo,
    ArtifactListParams, ArtifactParams, ArtifactPinParams, AutomationHistoryParams, AutomationInfo,
    AutomationParams, AutomationStarted, AutomationsPaused, BoardParams, CardCommentParams,
    CardCreateParams, CardEditParams, CardInfo, CardMoveParams, CardParams, CardPriority,
    ChannelChange, ChannelCreateParams, ChannelUpdateParams, CommentResult, EventQueryParams,
    EventRecord, FactoryParams, GitRestoreParams, GitSnapshotsParams, HistoryParams,
    McpConnectParams, McpConnectReply, McpServerInfo, McpServerParams, MeInfo, MemoryCreateParams,
    MemoryInfo, MemoryList, MemoryListParams, MemoryParams, MemoryUpdateParams, MessageInfo,
    MessageShareParams, PostParams, PostPreview, PostResult, ProjectInfo, ProposalEditParams,
    RestoreResult, RunListParams, RunParams, RunSummary, SecretNameParams, SecretSetParams,
    SetupLaterParams, SetupListParams, SetupStartParams, SetupStarted, SnapshotInfo,
    StarterAddParams, StarterSuggestParams, TemplateInstallParams, TemplatePreviewParams,
    WorkflowRunInfo, WorkflowRunParams, method,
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
            return Some((Msg::Note(format!("forge: {why}")), Some(why)));
        }
    };
    let refused = match &msg {
        Msg::Board(BoardMsg::Changed(Err(why))) | Msg::NotLinked(why) => Some(why.clone()),
        _ => None,
    };
    Some((msg, refused))
}

/// What the app hears about a request that never reached forged: an
/// answer's card comes back to be answered again.
fn unsent(request: &Request, why: String) -> Msg {
    match request {
        Request::Resolve { id, .. } => Msg::Answered {
            id: *id,
            reply: Err(why),
        },
        Request::Board(call) => Msg::Board(board_refused(call, why)),
        Request::Automations(call) => Msg::Automations(AutomationsMsg::Failed(call.clone(), why)),
        Request::Template(call) => Msg::Template(TemplateMsg::Failed(call.clone(), why)),
        Request::Starter(call) => Msg::Starter(StarterMsg::Failed(call.clone(), why)),
        Request::Setup(_) => Msg::Setup(SetupMsg::Failed(why)),
        Request::LoadProjects => Msg::Projects(Err(why)),
        Request::LoadOlder { channel, .. } => Msg::Older {
            channel: channel.clone(),
            answer: Err(why),
        },
        _ => Msg::Note(why),
    }
}

/// A board call forged didn't take, said where the board shows it; a
/// prompt you sent stays open.
fn board_refused(call: &BoardCall, why: String) -> BoardMsg {
    match call {
        BoardCall::Load | BoardCall::Open(_) => BoardMsg::Failed(why),
        BoardCall::Comment { .. } | BoardCall::CommentPreview { .. } => {
            BoardMsg::Commented(Err(why))
        }
        BoardCall::Create { .. } | BoardCall::Edit(_) | BoardCall::Move { .. } => {
            BoardMsg::Changed(Err(why))
        }
        BoardCall::Hold { .. } => BoardMsg::Held(Err(why)),
        // Offers only: none to offer until it's there.
        BoardCall::Workflows => BoardMsg::Workflows(Vec::new()),
    }
}

/// Make a board call; whatever forged says comes back as a [`BoardMsg`].
async fn board(client: &Client, factory: Option<String>, call: BoardCall) -> BoardMsg {
    let reply = match call.clone() {
        BoardCall::Load => client
            .call(
                method::BOARD_SHOW,
                BoardParams {
                    factory,
                    project: None,
                },
            )
            .await
            .map(BoardMsg::Loaded),
        BoardCall::Open(number) => client
            .call(method::CARD_SHOW, CardParams { factory, number })
            .await
            .map(|d| BoardMsg::Opened(Box::new(d))),
        BoardCall::Create { column, title } => {
            let params = CardCreateParams {
                factory,
                project: None,
                column,
                title,
                description: String::new(),
                priority: CardPriority::Normal,
                labels: Vec::new(),
                assignee: None,
                due: None,
                blocked_by: Vec::new(),
            };
            changed_card(client.call(method::CARD_CREATE, params).await)
        }
        BoardCall::Edit(params) => changed_card(
            client
                .call(method::CARD_EDIT, CardEditParams { factory, ..params })
                .await,
        ),
        BoardCall::Move {
            number,
            version,
            column,
        } => {
            let params = CardMoveParams {
                factory,
                number,
                version,
                column,
            };
            changed_card(client.call(method::CARD_MOVE, params).await)
        }
        BoardCall::Comment { number, text } => {
            let params = CardCommentParams {
                factory,
                number,
                text,
            };
            client
                .call::<_, CommentResult>(method::CARD_COMMENT, params)
                .await
                .map(|done| {
                    BoardMsg::Commented(Ok(Commented {
                        number,
                        started: done.runs.into_iter().map(|r| (r.bot, r.number)).collect(),
                        unknown: done.unknown_mentions,
                    }))
                })
        }
        BoardCall::CommentPreview { number, text } => {
            let params = CardCommentParams {
                factory,
                number,
                text: text.clone(),
            };
            client
                .call(method::CARD_COMMENT_PREVIEW, params)
                .await
                .map(|preview| BoardMsg::Previewed {
                    number,
                    text,
                    preview,
                })
        }
        BoardCall::Hold { run, hold } => held(client, factory, run, hold).await,
        BoardCall::Workflows => client
            .call(method::WORKFLOW_LIST, FactoryParams { factory })
            .await
            .map(BoardMsg::Workflows),
    };
    reply.unwrap_or_else(|e| board_refused(&call, e.to_string()))
}

/// Pause workflow run `run`, or let it go on; what it is now.
async fn held(
    client: &Client,
    factory: Option<String>,
    run: u64,
    hold: Hold,
) -> Result<BoardMsg, forge::ClientError> {
    let method = match hold {
        Hold::Pause => method::WORKFLOW_PAUSE,
        Hold::Resume => method::WORKFLOW_RESUME,
    };
    let params = WorkflowRunParams {
        factory,
        number: run,
    };
    let now: WorkflowRunInfo = client.call(method, params).await?;
    Ok(BoardMsg::Held(Ok((now.number, now.status))))
}

fn changed_card(
    reply: Result<CardInfo, forge::ClientError>,
) -> Result<BoardMsg, forge::ClientError> {
    reply.map(|c| BoardMsg::Changed(Ok(Box::new(c))))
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
        Request::Post { channel, text } => {
            let params = PostParams {
                factory,
                channel,
                text,
            };
            return post(client, params).await;
        }
        Request::Preview { channel, text } => preview(client, factory, channel, text).await?,
        Request::LoadHistory(channel) => history(client, factory, channel).await?,
        Request::LoadOlder { channel, before } => older(client, factory, channel, before).await,
        Request::LoadChannels => Msg::Channels(
            client
                .call(method::CHANNEL_LIST, FactoryParams { factory })
                .await?,
        ),
        Request::LoadBots => Msg::Bots(
            client
                .call(method::BOT_LIST, FactoryParams { factory })
                .await?,
        ),
        Request::LoadRuns => runs(client, factory).await?,
        Request::LoadRun(n) => Msg::Run(Box::new(client.call(method::RUN_GET, run(n)).await?)),
        Request::LoadProject => project(client, factory).await?,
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
            };
            return Ok(Some(resolve(client, params).await));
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
        Request::Discard(n) => changed(&client.call(method::RUN_DISCARD, run(n)).await?),
        Request::Doctor => Msg::Doctor(client.call(method::DAEMON_DOCTOR, ()).await?),
        Request::LoadLog(search) => {
            let events = log_page(client, factory, &search).await?;
            Msg::Log { search, events }
        }
        Request::Board(call) => Msg::Board(board(client, factory, call).await),
        // Made on a connection of its own, and what a form sent: neither
        // comes here, see [`said`] and [`perform`].
        Request::NewFactory(_) | Request::Filled(_) => return Ok(None),
        Request::LinkProject(folder) => projects::linked(client, factory, &folder).await,
        Request::NewChannel {
            name,
            bots,
            instructions,
        } => {
            let params = (factory, name, bots, instructions);
            Msg::ChannelMade(new_channel(client, params).await?)
        }
        Request::ChangeChannel { name, change } => {
            change_channel(client, factory, name, change).await?
        }
        Request::Share(id) => {
            let _: MessageInfo = client
                .call(method::MESSAGE_SHARE, MessageShareParams { factory, id })
                .await?;
            Msg::Note("shared with the channel's bots".into())
        }
        Request::EditProposal { id, content } => edit_text(client, factory, id, content).await?,
        Request::Memory(call) => memory(client, factory, call).await?,
        Request::Secrets(call) => secrets(client, factory, call).await?,
        Request::Files(call) => Msg::Files(files(client, factory, call).await?),
        Request::Automations(call) => Msg::Automations(automations(client, factory, call).await),
        Request::Template(call) => Msg::Template(template(client, factory, call).await),
        Request::Starter(call) => Msg::Starter(starter(client, factory, call).await),
        Request::Setup(call) => Msg::Setup(setup(client, factory, call).await),
    }))
}

/// A call for a bot's Memory tab. Your text for a memory replaces its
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
            let list: MemoryList = client.call(method::MEMORY_LIST, params).await?;
            return Ok(Msg::Memories { bot, list });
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

/// A call for the secrets and servers. A value goes to forged and nowhere
/// else.
async fn secrets(
    client: &Client,
    factory: Option<String>,
    call: SecretCall,
) -> Result<Msg, forge::ClientError> {
    Ok(match call {
        SecretCall::Load => {
            let secrets = client
                .call(
                    method::SECRET_LIST,
                    FactoryParams {
                        factory: factory.clone(),
                    },
                )
                .await?;
            let servers: Vec<McpServerInfo> = client
                .call(method::MCP_SERVERS, FactoryParams { factory })
                .await?;
            Msg::Secrets(SecretsMsg::Listed(secrets, servers))
        }
        SecretCall::Set { name, value } => {
            let params = SecretSetParams {
                factory,
                name: name.clone(),
                value: value.reveal(),
            };
            let () = client.call(method::SECRET_SET, params).await?;
            Msg::Secrets(SecretsMsg::Changed(format!("{name} set on this Mac")))
        }
        SecretCall::Delete(name) => {
            let params = SecretNameParams {
                factory,
                name: name.clone(),
            };
            let () = client.call(method::SECRET_DELETE, params).await?;
            Msg::Secrets(SecretsMsg::Changed(format!("{name} deleted from this Mac")))
        }
        SecretCall::Connect { server, values } => {
            let params = McpConnectParams {
                factory,
                server: server.clone(),
                values: values.into_iter().map(|(k, v)| (k, v.reveal())).collect(),
            };
            let _: McpConnectReply = client.call(method::MCP_CONNECT, params).await?;
            Msg::Secrets(SecretsMsg::Changed(format!(
                "{server} connected on this Mac"
            )))
        }
        SecretCall::SignIn(server) => {
            let params = McpConnectParams {
                factory,
                server: server.clone(),
                values: BTreeMap::new(),
            };
            let reply: McpConnectReply = client.call(method::MCP_CONNECT, params).await?;
            match reply.sign_in {
                Some(page) => Msg::Secrets(SecretsMsg::SignIn { server, page }),
                None => Msg::Secrets(SecretsMsg::Changed(format!(
                    "{server} connected on this Mac"
                ))),
            }
        }
        SecretCall::SignedIn(server) => {
            let params = McpServerParams {
                factory,
                server: server.clone(),
            };
            let () = client.call(method::MCP_CONNECT_WAIT, params).await?;
            Msg::Secrets(SecretsMsg::Changed(format!(
                "{server} connected on this Mac"
            )))
        }
        SecretCall::Disconnect(server) => {
            let params = McpServerParams {
                factory,
                server: server.clone(),
            };
            let () = client.call(method::MCP_DISCONNECT, params).await?;
            Msg::Secrets(SecretsMsg::Changed(format!(
                "{server} disconnected on this Mac"
            )))
        }
    })
}

/// A call for the Files screen. A pin answers with the list as it is
/// then; a file forged won't show answers with why.
async fn files(
    client: &Client,
    factory: Option<String>,
    call: FilesCall,
) -> Result<FilesMsg, forge::ClientError> {
    let list = |factory| ArtifactListParams { factory };
    match call {
        FilesCall::List => {
            let listed = client.call(method::ARTIFACT_LIST, list(factory)).await?;
            Ok(FilesMsg::Listed(listed))
        }
        FilesCall::Pin { id, pinned } => {
            let params = ArtifactPinParams {
                factory: factory.clone(),
                id,
                pinned,
            };
            let _: ArtifactInfo = client.call(method::ARTIFACT_PIN, params).await?;
            let listed = client.call(method::ARTIFACT_LIST, list(factory)).await?;
            Ok(FilesMsg::Listed(listed))
        }
        FilesCall::Get(id) => {
            let params = ArtifactParams { factory, id };
            let text = match client
                .call::<_, ArtifactDetail>(method::ARTIFACT_GET, params)
                .await
            {
                Ok(shown) => Ok(shown.text),
                Err(forge::ClientError::Rpc(why)) => Err(why.message),
                Err(e) => return Err(e),
            };
            Ok(FilesMsg::Shown { id, text })
        }
    }
}

/// A call for first launch's form. The folder you're in goes with each
/// suggestion asked for, for forged to name the one it would read; once
/// you've said yes, the folder you said yes to goes instead, and only that
/// one is read.
/// A call for `/setup`; what forged refused is said as it said it.
async fn setup(client: &Client, factory: Option<String>, call: SetupCall) -> SetupMsg {
    let reply = match call {
        SetupCall::List => client
            .call(method::SETUP_LIST, SetupListParams { factory })
            .await
            .map(SetupMsg::Listed),
        SetupCall::Start(bot) => client
            .call::<_, SetupStarted>(method::SETUP_START, SetupStartParams { factory, bot })
            .await
            .map(|s| SetupMsg::Started(s.run.bot)),
        SetupCall::Later(bot) => client
            .call(method::SETUP_LATER, SetupLaterParams { factory, bot })
            .await
            .map(SetupMsg::Listed),
    };
    reply.unwrap_or_else(|e| SetupMsg::Failed(forge::text::clean(&e.to_string())))
}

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
    reply.unwrap_or_else(|e| StarterMsg::Failed(asked, format!("forge: {e}")))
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
    reply.unwrap_or_else(|e| TemplateMsg::Failed(asked, format!("forge: {e}")))
}

/// A call for the Runs screen's automations. What it changes comes back as
/// an event, which lists them again; what forged refuses is said on the
/// tab, where you asked.
async fn automations(
    client: &Client,
    factory: Option<String>,
    call: AutomationCall,
) -> AutomationsMsg {
    let asked = call.clone();
    automation_call(client, factory, call)
        .await
        .unwrap_or_else(|e| AutomationsMsg::Failed(asked, format!("forge: {e}")))
}

async fn automation_call(
    client: &Client,
    factory: Option<String>,
    call: AutomationCall,
) -> Result<AutomationsMsg, forge::ClientError> {
    let one = |name| AutomationParams {
        factory: factory.clone(),
        name,
    };
    let all = FactoryParams {
        factory: factory.clone(),
    };
    Ok(AutomationsMsg::Did(match call {
        AutomationCall::Load => {
            let list = client.call(method::AUTOMATION_LIST, all).await?;
            return Ok(AutomationsMsg::Listed(list));
        }
        AutomationCall::LoadHappened(name) => {
            let params = AutomationHistoryParams {
                factory,
                name: name.clone(),
                limit: 20,
            };
            let fires = client.call(method::AUTOMATION_HISTORY, params).await?;
            return Ok(AutomationsMsg::Happened(name, fires));
        }
        AutomationCall::SwitchOn(name) => {
            let now: AutomationInfo = client.call(method::AUTOMATION_ENABLE, one(name)).await?;
            format!("{} is on", now.name)
        }
        AutomationCall::SwitchOff(name) => {
            let now: AutomationInfo = client.call(method::AUTOMATION_DISABLE, one(name)).await?;
            format!("{} is off on this Mac", now.name)
        }
        AutomationCall::RunNow(name) => {
            let run: AutomationStarted = client.call(method::AUTOMATION_RUN_NOW, one(name)).await?;
            forge::automations::started(&run)
        }
        AutomationCall::PauseAll => {
            let paused: AutomationsPaused = client.call(method::AUTOMATION_PAUSE_ALL, all).await?;
            forge::automations::paused(&paused)
        }
        AutomationCall::ResumeAll => {
            let () = client.call(method::AUTOMATION_RESUME_ALL, all).await?;
            forge::automations::RESUMED.into()
        }
    }))
}

/// Make a channel (`/new-channel`): the factory, its name, its bots and
/// what it's for.
async fn new_channel(
    client: &Client,
    (factory, name, bots, instructions): (Option<String>, String, Vec<String>, Option<String>),
) -> Result<forge_proto::ChannelInfo, forge::ClientError> {
    let params = ChannelCreateParams {
        factory,
        name,
        bots,
        instructions,
    };
    client.call(method::CHANNEL_CREATE, params).await
}

/// Which runs a message would start, before it's sent.
async fn preview(
    client: &Client,
    factory: Option<String>,
    channel: String,
    text: String,
) -> Result<Msg, forge::ClientError> {
    let params = PostParams {
        factory,
        channel,
        text: text.clone(),
    };
    let preview: PostPreview = client.call(method::CHANNEL_PREVIEW, params).await?;
    Ok(Msg::Preview { text, preview })
}

/// Change what a channel is for, or its bots (`/instructions`, `/add-bot`,
/// `/remove-bot`), or take it out (`/remove-channel`): a forged from
/// before that refuses it, which is said plainly.
async fn change_channel(
    client: &Client,
    factory: Option<String>,
    name: String,
    change: ChannelChange,
) -> Result<Msg, forge::ClientError> {
    let params = ChannelUpdateParams {
        factory,
        name,
        change: change.clone(),
    };
    match client.call(method::CHANNEL_UPDATE, params).await {
        Ok(now) => Ok(Msg::ChannelChanged { now, change }),
        Err(e) if crate::cmd::channels::unknown_to_forged(&e) => {
            Ok(Msg::Note(crate::cmd::channels::OLDER_FORGED.into()))
        }
        Err(e) => Err(e),
    }
}

/// The newest runs.
async fn runs(client: &Client, factory: Option<String>) -> Result<Msg, forge::ClientError> {
    let params = RunListParams {
        factory,
        limit: 200,
    };
    Ok(Msg::Runs(client.call(method::RUN_LIST, params).await?))
}

/// The newest messages of a channel.
async fn history(
    client: &Client,
    factory: Option<String>,
    channel: String,
) -> Result<Msg, forge::ClientError> {
    let page = messages(client, factory, channel.clone(), None).await?;
    Ok(Msg::History { channel, page })
}

/// The messages of a channel before the one numbered `before`; the chat
/// says why when they don't load.
async fn older(client: &Client, factory: Option<String>, channel: String, before: i64) -> Msg {
    let answer = messages(client, factory, channel.clone(), Some(before)).await;
    Msg::Older {
        channel,
        answer: answer.map_err(|e| e.to_string()),
    }
}

/// The last page of a channel's messages before the one numbered `before`.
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

/// The project interactive runs work on, if the factory has one.
async fn project(client: &Client, factory: Option<String>) -> Result<Msg, forge::ClientError> {
    let projects: Vec<ProjectInfo> = client
        .call(method::PROJECT_LIST, FactoryParams { factory })
        .await?;
    let default = projects.into_iter().find(|p| p.default);
    Ok(Msg::Project(default.map(|p| p.id)))
}

/// The factory's projects and their folders, for Settings; why forged
/// couldn't list them is said there.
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

/// Post a message; a note only if it @mentions no bot by that name.
async fn post(client: &Client, params: PostParams) -> Result<Option<Msg>, forge::ClientError> {
    let posted: PostResult = client.call(method::CHANNEL_POST, params).await?;
    if posted.unknown_mentions.is_empty() {
        return Ok(None);
    }
    let names: Vec<String> = posted
        .unknown_mentions
        .iter()
        .map(|m| format!("@{m}"))
        .collect();
    Ok(Some(Msg::Note(format!(
        "no bot called {}",
        names.join(", ")
    ))))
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
        "no snapshots yet".into()
    } else {
        found
            .iter()
            .map(|s| crate::cmd::git::line(s).trim().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    }))
}

fn changed(run: &RunSummary) -> Msg {
    Msg::Note(format!("run #{} is {}", run.number, run.status))
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_proto::GrantScope;

    #[test]
    fn an_answer_that_never_left_gives_its_card_back() {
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
        assert!(matches!(
            unsent(&Request::LoadAsks, String::new()),
            Msg::Note(_)
        ));
    }
}
