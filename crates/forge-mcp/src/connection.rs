//! One connection to a server, over stdio or Streamable HTTP, through the
//! official SDK; nothing of the SDK shows outside this module.

use crate::McpError;
use crate::auth::{Credentials, signed_client};
use crate::child::{Launch, Process, Stderr};
use crate::tool::{Called, Content, Tool};
use rmcp::model::{
    CallToolRequestParams, ClientCapabilities, ClientConfig, Implementation, JsonObject,
};
use rmcp::service::{NotificationContext, RunningService};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use rmcp::{ClientHandler, RoleClient, ServiceExt};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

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

/// The client's side of the protocol: it notices when the server says its
/// tools changed, so they're listed again.
#[derive(Debug, Clone)]
struct Client {
    info: ClientConfig,
    changed: Arc<AtomicBool>,
}

impl ClientHandler for Client {
    async fn on_tool_list_changed(&self, _context: NotificationContext<RoleClient>) {
        self.changed.store(true, Ordering::Release);
    }

    fn get_info(&self) -> ClientConfig {
        self.info.clone()
    }
}

/// An open connection. Its calls may run side by side.
#[derive(Debug)]
pub struct Connection {
    service: RunningService<RoleClient, Client>,
    process: Mutex<Option<Process>>,
    /// The last lines a local server wrote to stderr.
    stderr: Stderr,
    pid: Option<u32>,
    changed: Arc<AtomicBool>,
}

impl Connection {
    /// Connect and agree on the protocol, within `limit`.
    pub async fn open(transport: &Transport, limit: Duration) -> Result<Self, McpError> {
        let changed = Arc::new(AtomicBool::new(false));
        let client = Client {
            info: ClientConfig::new(
                ClientCapabilities::default(),
                Implementation::new("forge", env!("CARGO_PKG_VERSION")),
            ),
            changed: Arc::clone(&changed),
        };
        let (process, service) = match transport {
            Transport::Stdio(launch) => {
                let (mut process, stdout, stdin) = Process::spawn(launch)?;
                match tokio::time::timeout(limit, client.serve((stdout, stdin))).await {
                    Ok(Ok(service)) => (Some(process), service),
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
                let config = StreamableHttpClientTransportConfig::with_uri(remote.url.as_str());
                let started = match &remote.auth {
                    RemoteAuth::None => {
                        let http = StreamableHttpClientTransport::from_config(config);
                        tokio::time::timeout(limit, client.serve(http)).await
                    }
                    RemoteAuth::Bearer(token) => {
                        let http = StreamableHttpClientTransport::from_config(
                            config.auth_header(token.as_str()),
                        );
                        tokio::time::timeout(limit, client.serve(http)).await
                    }
                    RemoteAuth::OAuth(credentials) => {
                        let signed =
                            tokio::time::timeout(limit, signed_client(&remote.url, credentials))
                                .await
                                .map_err(|_elapsed| McpError::TimedOut(limit))??;
                        let http = StreamableHttpClientTransport::with_client(signed, config);
                        tokio::time::timeout(limit, client.serve(http)).await
                    }
                };
                match started {
                    Ok(Ok(service)) => (None, service),
                    failed => return Err(McpError::Start(start_failure(failed, limit))),
                }
            }
        };
        Ok(Self {
            service,
            stderr: process
                .as_ref()
                .map(|p| p.stderr.clone())
                .unwrap_or_default(),
            pid: process.as_ref().and_then(Process::id),
            process: Mutex::new(process),
            changed,
        })
    }

    /// The server's tools, every page of them, within `limit`. A tool
    /// listed without a name is left out.
    pub async fn tools(&self, limit: Duration) -> Result<Vec<Tool>, McpError> {
        self.changed.store(false, Ordering::Release);
        let listed = tokio::time::timeout(limit, self.service.peer().list_all_tools())
            .await
            .map_err(|_elapsed| McpError::TimedOut(limit))?
            .map_err(|e| self.failed(&e))?;
        Ok(listed
            .iter()
            .filter_map(|tool| serde_json::to_value(tool).ok())
            .filter_map(|tool| Tool::from_listed(&tool))
            .collect())
    }

    /// Whether the server said its tools changed since they were listed.
    pub fn tools_changed(&self) -> bool {
        self.changed.load(Ordering::Acquire)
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
        let answered = tokio::time::timeout(limit, self.service.peer().call_tool(params))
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
        self.service.is_closed()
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
    pub async fn close(&self) {
        self.service.cancellation_token().cancel();
        let process = self
            .process
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(process) = process {
            process.stop().await;
        }
    }

    fn failed(&self, e: &rmcp::ServiceError) -> McpError {
        McpError::Failed(with_stderr(e.to_string(), Some(&self.stderr)))
    }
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
        match Connection::open(&transport, Duration::from_secs(1)).await {
            Err(McpError::Start(why)) => assert!(why.contains("isn't https"), "{why}"),
            Err(e) => panic!("refused for another reason: {e}"),
            Ok(_) => panic!("a token went over plain http"),
        }
    }
}
