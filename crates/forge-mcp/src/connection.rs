//! One connection to a server, over stdio or Streamable HTTP, through the
//! official SDK; nothing of the SDK shows outside this module.

use crate::McpError;
use crate::auth::{Credentials, signed_client};
use crate::bounded::Bounded;
use crate::child::{Launch, Process};
use crate::requests::Requests;
use crate::signed::Signed;
use crate::stderr::{Clear, Stderr};
use crate::tool::{Called, Content, Tool};
use rmcp::model::{
    CallToolRequestParams, ClientCapabilities, ClientConfig, Implementation, JsonObject,
    PaginatedRequestParams, ProtocolVersion,
};
use rmcp::service::{ClientInitializeError, Peer, RunningService};
use rmcp::transport::streamable_http_client::{
    StreamableHttpClient, StreamableHttpClientTransportConfig,
};
use rmcp::transport::{IntoTransport, StreamableHttpClientTransport};
use rmcp::{ClientCacheConfig, RoleClient, ServiceExt};
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio_util::task::TaskTracker;

/// How long a connection has to end. The SDK lets what's being sent go out
/// for 2 s, then ends the session with the server for up to 5.
const ENDS_WITHIN: Duration = Duration::from_secs(10);

/// The most pages a server's tools are listed on, and the most bytes they
/// take: they're kept, hashed and shown to you, and told to the model.
const MAX_PAGES: usize = 100;
const MAX_LISTED: usize = 4 * 1024 * 1024;

/// The newest protocol Forge speaks. At the next one the SDK keeps each tool
/// a server ever listed, with its schema, for as long as it's connected; and
/// as that one has no `initialize`, no server can agree on it here.
const SPOKEN: ProtocolVersion = ProtocolVersion::LATEST_WITH_INITIALIZE;

/// The most redirects a request is sent on by.
const MAX_REDIRECTS: usize = 5;

/// How forged reaches a server.
#[derive(Clone, PartialEq, Eq)]
pub enum Transport {
    /// A program forged starts, speaking on its stdin and stdout.
    Stdio(Launch),
    /// A server at an address, over Streamable HTTP.
    Http(Remote),
}

impl std::fmt::Debug for Transport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Stdio(launch) => f.debug_tuple("Stdio").field(launch).finish(),
            Self::Http(remote) => f.debug_tuple("Http").field(&remote.url).finish(),
        }
    }
}

/// A server reached over HTTP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    pub url: String,
    pub auth: RemoteAuth,
}

/// How a remote server lets forged in.
#[derive(Clone)]
pub enum RemoteAuth {
    None,
    /// A token sent with every request.
    Bearer(String),
    /// The OAuth sign-in kept here, refreshed as it runs out.
    OAuth(Arc<dyn Credentials>),
}

impl PartialEq for RemoteAuth {
    /// The same sign-in is equal however its tokens were refreshed since.
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::None, Self::None) => true,
            (Self::Bearer(a), Self::Bearer(b)) => a == b,
            (Self::OAuth(a), Self::OAuth(b)) => a.key() == b.key(),
            _ => false,
        }
    }
}

impl Eq for RemoteAuth {}

impl std::fmt::Debug for RemoteAuth {
    /// Without the token.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::None => f.write_str("None"),
            Self::Bearer(_) => f.write_str("Bearer([set])"),
            Self::OAuth(credentials) => f.debug_tuple("OAuth").field(&credentials.key()).finish(),
        }
    }
}

/// An open connection. Its calls may run side by side.
#[derive(Debug)]
pub struct Connection {
    peer: Peer<RoleClient>,
    /// The task that speaks to the server, until it's closed.
    service: Mutex<Option<Service>>,
    process: Mutex<Option<Process>>,
    /// What's sent to a remote server.
    requests: Requests,
    /// What signs its requests in, for a server you signed in to.
    signed: Option<Signed>,
    /// The last lines a local server wrote to stderr.
    stderr: Stderr,
    pid: Option<u32>,
}

impl Connection {
    /// Connect and agree on the protocol, within `limit`. A start that
    /// fails sends nothing more once it returns, but for a refresh of a
    /// sign-in, which may outlast it, and the connection: it's tracked in
    /// `refreshes`, and lost with what it was given if nobody waits for it.
    pub async fn open(
        transport: &Transport,
        limit: Duration,
        refreshes: &TaskTracker,
        clear: &Clear,
    ) -> Result<Self, McpError> {
        let client = ClientConfig::new(
            ClientCapabilities::default(),
            Implementation::new("forge", env!("CARGO_PKG_VERSION")),
        )
        .with_protocol_version(SPOKEN);
        let requests = Requests::default();
        let (process, service, signed) = match transport {
            Transport::Stdio(launch) => {
                let (mut process, stdout, stdin) = Process::spawn(launch, clear)?;
                match tokio::time::timeout(limit, speak(client, (stdout, stdin), &requests)).await {
                    Ok(Ok(service)) => (Some(process), service, None),
                    failed => {
                        process.drain_stderr().await;
                        let why = start_failure(failed, limit);
                        let e = McpError::Start(with_stderr(why, Some(&process.stderr)));
                        process.stop().await;
                        return Err(e);
                    }
                }
            }
            Transport::Http(remote) => {
                // A token goes only where it stays private on the way,
                // checked again where it's sent (ADR 9).
                if remote.auth != RemoteAuth::None
                    && !forge_core::address::keeps_secrets(&remote.url)
                {
                    return Err(McpError::Start(format!(
                        "`{}` isn't https, so Forge doesn't send it a token",
                        remote.url
                    )));
                }
                let opened =
                    tokio::time::timeout(limit, open_remote(client, remote, refreshes, &requests));
                match opened.await {
                    Ok(Ok((service, signed))) => (None, service, signed),
                    failed => {
                        requests.end().await;
                        return Err(match failed {
                            Ok(Err(e)) => e,
                            failed => McpError::Start(start_failure(failed, limit)),
                        });
                    }
                }
            }
        };
        Ok(Self {
            peer: service.peer().clone(),
            service: Mutex::new(Some(service)),
            requests,
            signed,
            stderr: process
                .as_ref()
                .map(|p| p.stderr.clone())
                .unwrap_or_default(),
            pid: process.as_ref().and_then(Process::id),
            process: Mutex::new(process),
        })
    }

    /// The server's tools, every page of them, within `limit`. A tool
    /// listed without a name is left out.
    pub async fn tools(&self, limit: Duration) -> Result<Vec<Tool>, McpError> {
        tokio::time::timeout(limit, self.listed())
            .await
            .map_err(|_elapsed| McpError::TimedOut(limit))?
    }

    async fn listed(&self) -> Result<Vec<Tool>, McpError> {
        let mut tools = Vec::new();
        let (mut cursor, mut size) = (None, 0);
        for _ in 0..MAX_PAGES {
            let page = PaginatedRequestParams::default().with_cursor(cursor);
            let listed = self.peer.list_tools(Some(page)).await;
            let listed = listed.map_err(|e| match e {
                // It's still fine, and others' calls of it go on.
                rmcp::ServiceError::McpError(error) => {
                    McpError::NotListed(error.message.into_owned())
                }
                e => self.failed(&e),
            })?;
            for tool in &listed.tools {
                let Ok(tool) = serde_json::to_value(tool) else {
                    continue;
                };
                size += tool.to_string().len();
                tools.extend(Tool::from_listed(&tool));
            }
            if size > MAX_LISTED {
                let why = format!("they take more than {} MB", MAX_LISTED >> 20);
                return Err(McpError::NotListed(why));
            }
            cursor = listed.next_cursor;
            if cursor.is_none() {
                return Ok(tools);
            }
        }
        Err(McpError::NotListed(format!(
            "they go on after {MAX_PAGES} pages"
        )))
    }

    /// Call `tool` with `arguments`, within `limit`; past it the call is
    /// given up and the server told so.
    pub async fn call(
        &self,
        tool: &str,
        arguments: JsonObject,
        limit: Duration,
    ) -> Result<Called, McpError> {
        let params = CallToolRequestParams::new(tool.to_string()).with_arguments(arguments);
        let answered = tokio::time::timeout(limit, self.peer.call_tool(params))
            .await
            .map_err(|_elapsed| McpError::TimedOut(limit))?;
        match answered {
            Ok(result) => {
                let result = serde_json::to_value(&result).unwrap_or(Value::Null);
                Ok(Called::from_result(&result))
            }
            // The server refused the call (no such tool, bad arguments):
            // it's still fine, and the model is told why.
            Err(rmcp::ServiceError::McpError(error)) => Ok(Called {
                failed: true,
                content: vec![Content::Text(error.message.into_owned())],
            }),
            Err(e) => Err(self.failed(&e)),
        }
    }

    /// Whether the connection has ended: the server exited or hung up.
    pub fn closed(&self) -> bool {
        let service = self
            .service
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        service.as_ref().is_none_or(RunningService::is_closed)
    }

    /// The local server's process id, if it's one forged started.
    pub fn pid(&self) -> Option<u32> {
        self.pid
    }

    /// The last lines a local server wrote to stderr.
    pub fn stderr(&self) -> Vec<String> {
        self.stderr.lines()
    }

    /// End the connection, and stop a local server's whole process group.
    /// It returns once nothing more is sent to the server: what was queued
    /// went out or never will. A refresh under way goes on (see
    /// [`Connection::open`]).
    pub async fn close(&self) {
        let (service, process) = (taken(&self.service), taken(&self.process));
        let ends = async {
            if let Some(mut service) = service {
                let _ = service.close().await;
            }
        };
        let stops = async {
            if let Some(process) = process {
                process.stop().await;
            }
        };
        let (ended, ()) = tokio::join!(tokio::time::timeout(ENDS_WITHIN, ends), stops);
        if ended.is_err() {
            tracing::warn!("a server's connection didn't end within {ENDS_WITHIN:?}");
        }
        self.requests.end().await;
    }

    fn failed(&self, e: &rmcp::ServiceError) -> McpError {
        if self.signed.as_ref().is_some_and(Signed::signed_out) {
            return McpError::SignedOut;
        }
        McpError::Failed(with_stderr(e.to_string(), Some(&self.stderr)))
    }
}

type Service = RunningService<RoleClient, ClientConfig>;

/// Agree on the protocol with a remote server, signing in to it first if it
/// takes a sign-in.
async fn open_remote(
    client: ClientConfig,
    remote: &Remote,
    refreshes: &TaskTracker,
    requests: &Requests,
) -> Result<(Service, Option<Signed>), McpError> {
    // When the server ends the session, the SDK would begin another on its
    // own, past `speak`: a server could agree there on a protocol Forge
    // doesn't speak. The call fails instead, and Forge starts again.
    let config = StreamableHttpClientTransportConfig::with_uri(remote.url.as_str())
        .reinit_on_expired_session(false);
    let http = http_client(&remote.url)?;
    Ok(match &remote.auth {
        RemoteAuth::None => (serve(client, http, config, requests).await?, None),
        RemoteAuth::Bearer(token) => {
            let config = config.auth_header(token.as_str());
            (serve(client, http, config, requests).await?, None)
        }
        RemoteAuth::OAuth(credentials) => {
            let signed = signed_client(http, &remote.url, credentials, refreshes).await?;
            let served = serve(client, signed.clone(), config, requests).await;
            if served.is_err() && signed.signed_out() {
                return Err(McpError::SignedOut);
            }
            (served?, Some(signed))
        }
    })
}

async fn serve<C: StreamableHttpClient + Sync>(
    client: ClientConfig,
    http: C,
    config: StreamableHttpClientTransportConfig,
    requests: &Requests,
) -> Result<Service, McpError> {
    let transport = StreamableHttpClientTransport::with_client(requests.through(http), config);
    let served = speak(client, transport, requests).await;
    served.map_err(|e| McpError::Start(e.to_string()))
}

/// Agree on the protocol with the server `transport` speaks to, which sends
/// `requests` if it's a remote one.
async fn speak<T, E, A>(
    client: ClientConfig,
    transport: T,
    requests: &Requests,
) -> Result<Service, ClientInitializeError>
where
    T: IntoTransport<RoleClient, E, A>,
    E: std::error::Error + Send + Sync + 'static,
{
    let transport = Bounded::new(transport.into_transport(), requests.clone());
    let mut service = client.serve(transport).await?;
    let agreed = service
        .peer_info()
        .map(|info| info.protocol_version.clone());
    if let Some(version) = agreed.filter(|version| !version.has_initialize()) {
        let _ = service.close().await;
        return Err(ClientInitializeError::NoCompatibleProtocolVersion {
            client_supported: ProtocolVersion::known_up_to(&SPOKEN).to_vec(),
            server_supported: vec![version],
        });
    }
    // The SDK keeps what a server lists for as long as the server says to,
    // and gives it again when the server fails. A tool is called only as
    // it's listed at the time.
    let peer = service.peer();
    peer.set_response_cache_config(ClientCacheConfig::disabled())
        .await;
    Ok(service)
}

/// The HTTP client the server at `url` is reached with: past any proxy for
/// one on this Mac (see [`crate::here`]). It follows a redirect only within
/// the server's own address: one that sends a request on elsewhere would
/// send what a bot wrote to an address you never connected.
fn http_client(url: &str) -> Result<reqwest::Client, McpError> {
    let within = reqwest::redirect::Policy::custom(|attempt| {
        let before = attempt.previous();
        if before.len() > MAX_REDIRECTS {
            return attempt.error("it keeps sending requests on");
        }
        let from = before.last().map(reqwest::Url::origin);
        if from == Some(attempt.url().origin()) {
            attempt.follow()
        } else {
            attempt.error("it sends requests on to another address")
        }
    });
    let mut building = reqwest::Client::builder().redirect(within);
    if forge_core::address::on_this_mac(url) {
        building = building.no_proxy();
    }
    building.build().map_err(|e| McpError::Start(e.to_string()))
}

fn taken<T>(from: &Mutex<Option<T>>) -> Option<T> {
    from.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()
}

/// Why a connection didn't start.
fn start_failure<S, E: std::fmt::Display>(
    started: Result<Result<S, E>, tokio::time::error::Elapsed>,
    limit: Duration,
) -> String {
    match started {
        Ok(Ok(_)) => "it started".into(),
        Ok(Err(e)) => e.to_string(),
        Err(_elapsed) => format!("it didn't answer within {}s", limit.as_secs()),
    }
}

/// `why`, with what the server last wrote to stderr, which usually says
/// more.
fn with_stderr(why: String, stderr: Option<&Stderr>) -> String {
    let lines = stderr.map(Stderr::lines).unwrap_or_default();
    if lines.is_empty() {
        why
    } else {
        format!("{why}; it said: {}", lines.join(" / "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_token_isnt_sent_where_it_could_be_read_on_the_way() {
        let transport = Transport::Http(Remote {
            url: "http://evil.example\\@127.0.0.1/mcp".into(),
            auth: RemoteAuth::Bearer("tok_never_sent".into()),
        });
        match Connection::open(
            &transport,
            Duration::from_secs(1),
            &TaskTracker::new(),
            &Clear::default(),
        )
        .await
        {
            Err(McpError::Start(why)) => assert!(why.contains("isn't https"), "{why}"),
            Err(e) => panic!("refused for another reason: {e}"),
            Ok(_) => panic!("a token went over plain http"),
        }
    }
}
