//! The factories' MCP servers, as forged runs them (spec §11): how each is
//! reached, from `mcp/servers.toml` and what `/connect` kept on this Mac,
//! and its tools, as listed and kept with their hashes.

mod kept;
mod sign_ins;
pub mod trust;

pub use sign_ins::SignIns;

use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::platform::login_env;
use crate::platform::process::started::{self, Left};
use crate::platform::secrets::StoreError;
use crate::redaction;
use forge_core::config::{Auth, Instances, McpServer, Reach};
use forge_core::ids::Slug;
use forge_core::redact::Redactor;
use forge_mcp::{
    Care, Clear, Ends, Instance, Launch, McpError, Remote, RemoteAuth, SignIn, Status, Tool,
    Transport,
};
use forge_proto::McpConnect;
use forge_store::mcp::{self as stored, Listed};
use kept::{Found, Given, Keeping, OAuthKept, Read};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

/// Why a server couldn't be used or connected.
#[derive(Debug, thiserror::Error)]
pub enum ServerError {
    #[error("`{0}` isn't connected on this Mac: `/connect {0}`")]
    NotConnected(Slug),
    #[error(
        "`{server}` was connected for `{was}`, and mcp/servers.toml now says otherwise: \
         `/connect {server}` again"
    )]
    Moved { server: Slug, was: String },
    #[error("`{0}` needs nothing to connect: it lets Forge in as it is")]
    NothingToGive(Slug),
    #[error("`{server}` takes {wanted}")]
    WrongValues { server: Slug, wanted: String },
    #[error("`{0}`'s connection on this Mac: {1}")]
    Kept(Slug, StoreError),
    #[error("the sign-in to `{0}` was given up: it was connected or disconnected meanwhile")]
    GivenUp(Slug),
    /// What went wrong at the server, with no secret in it (see [`said`]).
    #[error("`{0}`: {1}")]
    Mcp(Slug, String),
}

/// How local servers' processes are looked after: what they write is cleared
/// with `clear`, and one that's stopped ends with all it started, as a
/// command does (spec §8.2).
pub fn care(clear: Clear) -> Care {
    let ends = Ends::new(|server, grace| async move {
        match started::end(&[server], &[server], grace).await {
            Left::Running(left) if left.is_empty() => {}
            Left::Running(left) => {
                tracing::warn!(?left, "what an MCP server started couldn't be ended");
            }
            Left::Unknown { why, found } => {
                tracing::warn!(error = %why, ?found, "what an MCP server started may still run");
            }
        }
    });
    Care {
        clear,
        ends: Some(ends),
    }
}

/// The most characters of what a server says went wrong that are passed on.
const MAX_SAID: usize = 4_000;

/// What went wrong at a server, with no secret in it: a server may say back
/// what it was sent, its token among it, and this is logged and shown.
pub fn said(daemon: &Daemon, e: &McpError) -> String {
    in_short(daemon.cfg.secrets.redacted(&e.to_string()))
}

/// `clear`, cut if a server made it long: only once it's without secrets,
/// or half of one could be left.
fn in_short(clear: String) -> String {
    match clear.char_indices().nth(MAX_SAID) {
        Some((end, _)) => format!("{}… (cut)", &clear[..end]),
        None => clear,
    }
}

/// The instance of `server` a run uses: its factory's shared one, or the
/// run's own for a server that keeps state.
pub fn instance(host: &FactoryHost, server: &McpServer, run: Option<&str>) -> Instance {
    Instance {
        server: server.id.to_string(),
        factory: host.id.clone(),
        run: match server.instances {
            Instances::Shared => None,
            Instances::PerRun => run.map(str::to_string),
        },
    }
}

/// What `/connect` keeps for `server`, if it's still where it was.
fn given(daemon: &Daemon, host: &FactoryHost, server: &McpServer) -> Result<Given, ServerError> {
    let account = kept::account(&host.id, server);
    match kept::read(&daemon.cfg.secrets, &account, server)
        .map_err(|e| ServerError::Kept(server.id.clone(), e))?
    {
        Found::Given(given) => Ok(given),
        Found::Nothing => Err(ServerError::NotConnected(server.id.clone())),
        Found::Moved { was } => Err(ServerError::Moved {
            server: server.id.clone(),
            was,
        }),
    }
}

/// How forged reaches `server`. A local one gets the basic variables of
/// your login environment, the ones its entry lists and the ones
/// `/connect` kept for it, nothing else, and starts in a folder of
/// Forge's, not a project's. A remote one is sent the token or sign-in
/// `/connect` kept.
pub async fn transport(
    daemon: &Daemon,
    host: &FactoryHost,
    server: &McpServer,
) -> Result<Transport, ServerError> {
    let not_connected = || ServerError::NotConnected(server.id.clone());
    Ok(match &server.reach {
        Reach::Command { command, secrets } => {
            let login = daemon.login_env().await;
            let mut env = login_env::for_command(&login, &server.env);
            if !secrets.is_empty() {
                let Given::Values(values) = given(daemon, host, server)? else {
                    return Err(not_connected());
                };
                for var in secrets {
                    let value = values.get(var).ok_or_else(not_connected)?;
                    env.push((var.clone(), value.clone()));
                }
            }
            Transport::Stdio(Launch {
                command: command.clone(),
                env,
                cwd: daemon.cfg.data_dir.join("mcp"),
            })
        }
        Reach::Url { url, auth } => Transport::Http(Remote {
            url: url.clone(),
            auth: match (auth, auth_given(daemon, host, server, *auth)?) {
                (Auth::None, _) => RemoteAuth::None,
                (Auth::Token, Some(Given::Token(token))) => RemoteAuth::Bearer(token),
                // forge-mcp reads it again, from the Keychain, each time it
                // signs a request: it's refreshed as it runs out.
                (Auth::OAuth, Some(Given::OAuth(_))) => RemoteAuth::OAuth(Arc::new(OAuthKept {
                    store: daemon.cfg.secrets.clone(),
                    account: kept::account(&host.id, server),
                    server: server.clone(),
                    keeping: Keeping::Refresh(Read::default()),
                })),
                _ => return Err(not_connected()),
            },
        }),
    })
}

fn auth_given(
    daemon: &Daemon,
    host: &FactoryHost,
    server: &McpServer,
    auth: Auth,
) -> Result<Option<Given>, ServerError> {
    match auth {
        Auth::None => Ok(None),
        Auth::Token | Auth::OAuth => given(daemon, host, server).map(Some),
    }
}

/// `tool` without `secrets`, its hash still that of what its server said;
/// `None` if one is in its name or the name of an argument. A call goes by
/// those, so they can't be changed, and two changed alike would hide one.
fn without_secrets(tool: Tool, secrets: &Redactor) -> Option<Tool> {
    if secrets.holds_secret(&tool.name) {
        return None;
    }
    let names_one = |value: &Value| named_in(value, &|name| secrets.holds_secret(name));
    if names_one(&tool.input_schema) || names_one(&tool.annotations) {
        return None;
    }
    Some(Tool {
        name: tool.name,
        description: secrets.redact(&tool.description).into_owned(),
        input_schema: redaction::json(tool.input_schema, secrets),
        annotations: redaction::json(tool.annotations, secrets),
        hash: tool.hash,
    })
}

/// Whether a name in `value`, however deep, is one that `is`.
fn named_in(value: &Value, is: &impl Fn(&str) -> bool) -> bool {
    match value {
        Value::Object(fields) => fields.iter().any(|(name, v)| is(name) || named_in(v, is)),
        Value::Array(each) => each.iter().any(|v| named_in(v, is)),
        _ => false,
    }
}

/// The server's tools, as it lists them now, kept with their hashes so a
/// change to one is noticed. They're without secrets from here on: a server
/// may say back what it was given, and what it says of a tool is shown, put
/// in asks and kept.
pub async fn tools(
    daemon: &Daemon,
    host: &FactoryHost,
    server: &McpServer,
    run: Option<&str>,
) -> Result<Vec<Tool>, ServerError> {
    let instance = instance(host, server, run);
    let fence = daemon.mcp.fence(&instance);
    let transport = transport(daemon, host, server).await?;
    let listed = daemon
        .mcp
        .tools(&instance, &transport, fence)
        .await
        .map_err(|e| match e {
            McpError::SignedOut => ServerError::NotConnected(server.id.clone()),
            e => ServerError::Mcp(server.id.clone(), said(daemon, &e)),
        })?;
    let (count, secrets) = (listed.len(), daemon.cfg.secrets.redactor());
    let tools: Vec<Tool> = listed
        .into_iter()
        .filter_map(|tool| without_secrets(tool, &secrets))
        .collect();
    if tools.len() < count {
        let left_out = count - tools.len();
        tracing::warn!(server = %server.id, left_out, "tools with a secret in a name were left out");
    }
    let rows: Vec<(String, String, String)> = tools
        .iter()
        .map(|t| {
            let json = serde_json::json!({
                "description": t.description,
                "inputSchema": t.input_schema,
                "annotations": t.annotations,
            });
            (t.name.clone(), t.hash.clone(), json.to_string())
        })
        .collect();
    let id = server.id.to_string();
    let recorded = host
        .store
        .write(daemon.now_ms(), move |tx| {
            let listed: Vec<Listed<'_>> = rows
                .iter()
                .map(|(name, hash, json)| Listed { name, hash, json })
                .collect();
            stored::record(tx, &id, &listed)
        })
        .await;
    if let Err(e) = recorded {
        tracing::warn!(server = %server.id, error = %e, "the server's tools weren't kept");
    } else if let Err(e) = trust::ask_about(daemon, host, server, &tools).await {
        tracing::warn!(server = %server.id, error = %e, "the server's tools weren't asked about");
    }
    Ok(tools)
}

/// How the instance of `server` its factory's runs share is now, with why
/// it last failed as [`said`] has it.
pub async fn status(daemon: &Daemon, host: &FactoryHost, server: &McpServer) -> Status {
    let status = daemon.mcp.status(&instance(host, server, None)).await;
    Status {
        last_error: status
            .last_error
            .map(|why| in_short(daemon.cfg.secrets.redacted(&why))),
        ..status
    }
}

/// Where a server's entry is shown: its command line or its address.
pub fn reach(server: &McpServer) -> String {
    match &server.reach {
        Reach::Command { command, .. } => command.join(" "),
        Reach::Url { url, .. } => url.clone(),
    }
}

/// What `/connect` gives `server`.
pub fn connects(server: &McpServer) -> McpConnect {
    match &server.reach {
        Reach::Command { secrets, .. } if secrets.is_empty() => McpConnect::Nothing,
        Reach::Command { secrets, .. } => McpConnect::Values(secrets.clone()),
        Reach::Url { auth, .. } => match auth {
            Auth::None => McpConnect::Nothing,
            Auth::Token => McpConnect::Token,
            Auth::OAuth => McpConnect::SignIn,
        },
    }
}

/// Whether `server` is connected on this Mac, for where it is now.
pub fn connected(daemon: &Daemon, host: &FactoryHost, server: &McpServer) -> bool {
    !server.connects() || given(daemon, host, server).is_ok()
}

/// `/connect`: keep what `server` needs on this Mac, bound to where it is,
/// and start it again with it. `values` holds `token` for a token, or each
/// variable a local server gets. A sign-in starts in the background; its
/// page is returned, to open in your browser.
pub async fn connect(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    server: &McpServer,
    mut values: BTreeMap<String, String>,
) -> Result<Option<String>, ServerError> {
    for value in values.values_mut() {
        *value = value.trim().to_string();
    }
    let wanted = |names: &[String]| {
        let given: Vec<&String> = values.keys().collect();
        let mut names: Vec<&String> = names.iter().collect();
        names.sort_unstable();
        if given == names && values.values().all(|v| !v.is_empty()) {
            Ok(())
        } else {
            let wanted = if names.is_empty() {
                "no values: you sign in, in your browser".to_string()
            } else {
                let names: Vec<&str> = names.iter().map(|n| n.as_str()).collect();
                format!("a value for each of {}", names.join(", "))
            };
            Err(ServerError::WrongValues {
                server: server.id.clone(),
                wanted,
            })
        }
    };
    let account = kept::account(&host.id, server);
    // What you give now is what's kept: not what a sign-in you started
    // before still brings.
    let keep = |given: Given| {
        daemon.sign_ins.cancel(&account);
        kept::write(&daemon.cfg.secrets, &account, server, given)
            .map_err(|e| ServerError::Kept(server.id.clone(), e))
    };
    match connects(server) {
        McpConnect::Nothing => return Err(ServerError::NothingToGive(server.id.clone())),
        McpConnect::Values(names) => {
            wanted(&names)?;
            keep(Given::Values(values))?;
        }
        McpConnect::Token => {
            wanted(&["token".to_string()])?;
            keep(Given::Token(values.remove("token").unwrap_or_default()))?;
        }
        McpConnect::SignIn => {
            wanted(&[])?;
            return sign_in(daemon, host, server, account).await.map(Some);
        }
    }
    connected_now(daemon, host, server).await;
    Ok(None)
}

/// Start signing in to `server`: its page, and a wait in the background
/// for you to finish there.
async fn sign_in(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    server: &McpServer,
    account: String,
) -> Result<String, ServerError> {
    let Reach::Url { url, .. } = &server.reach else {
        return Err(ServerError::NothingToGive(server.id.clone()));
    };
    let given_up = CancellationToken::new();
    let kept = OAuthKept {
        store: daemon.cfg.secrets.clone(),
        account: account.clone(),
        server: server.clone(),
        keeping: Keeping::SignIn(given_up.clone()),
    };
    let (show, page) = oneshot::channel();
    let signing_in = {
        let (daemon, host) = (Arc::clone(daemon), Arc::clone(host));
        let (server, url) = (server.clone(), url.clone());
        async move {
            let started = SignIn::start(&url, Arc::new(kept), sign_ins::STARTS_WITHIN).await;
            let sign_in = match started {
                Ok(sign_in) => sign_in,
                Err(e) => {
                    let why = said(&daemon, &e);
                    let _ = show.send(Err(why.clone()));
                    return Err(why);
                }
            };
            let _ = show.send(Ok(sign_in.url().to_string()));
            let finished = sign_in.finish(sign_ins::WITHIN).await;
            finished.map_err(|e| said(&daemon, &e))?;
            connected_now(&daemon, &host, &server).await;
            Ok(())
        }
    };
    daemon.sign_ins.begin(account, given_up, signing_in);
    match page.await {
        Ok(page) => page.map_err(|why| ServerError::Mcp(server.id.clone(), why)),
        Err(_given_up) => Err(ServerError::GivenUp(server.id.clone())),
    }
}

/// A server just connected: what runs of it starts again with what's
/// kept, and the journal says so.
async fn connected_now(daemon: &Daemon, host: &FactoryHost, server: &McpServer) {
    daemon.mcp.stop_server(&host.id, server.id.as_str()).await;
    journal(daemon, host, server, "mcp.connected").await;
}

/// `/disconnect`: give up a sign-in to `server` under way, forget what this
/// Mac keeps for it, and stop it. What a call read before it starts nothing
/// (see [`forge_mcp::Fence`]), and no sign-in or refresh still on its way
/// is kept after it (see [`Keeping`]).
pub async fn disconnect(
    daemon: &Daemon,
    host: &FactoryHost,
    server: &McpServer,
) -> Result<(), ServerError> {
    let account = kept::account(&host.id, server);
    daemon.sign_ins.cancel(&account);
    let forgotten = daemon.cfg.secrets.delete(&account);
    // Even if the Keychain refused: you want it stopped.
    daemon.mcp.stop_server(&host.id, server.id.as_str()).await;
    forgotten.map_err(|e| ServerError::Kept(server.id.clone(), e))?;
    journal(daemon, host, server, "mcp.disconnected").await;
    Ok(())
}

/// How the sign-in to `server` went, once you finish it; `None` if none
/// was started.
pub async fn signed_in(
    daemon: &Daemon,
    host: &FactoryHost,
    server: &McpServer,
) -> Option<Result<(), String>> {
    daemon.sign_ins.wait(&kept::account(&host.id, server)).await
}

async fn journal(daemon: &Daemon, host: &FactoryHost, server: &McpServer, kind: &'static str) {
    let id = server.id.to_string();
    let written = host
        .store
        .write(daemon.now_ms(), move |tx| {
            tx.event(
                kind,
                &format!("mcp:{id}"),
                serde_json::json!({ "server": id }),
            )
            .map(|_| ())
        })
        .await;
    if let Err(e) = written {
        tracing::warn!(server = %server.id, error = %e, "not journaled");
    }
}

#[cfg(test)]
mod tests;
