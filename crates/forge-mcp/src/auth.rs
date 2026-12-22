//! Signing in to a remote server with OAuth (spec §11): the sign-in in your
//! browser, which ends at a one-use listener on this Mac, and the tokens it
//! gives, kept where forged says and refreshed as they run out.

use crate::McpError;
use crate::here;
use crate::signed::Signed;
use async_trait::async_trait;
use forge_core::descriptors::{polled, unshared};
use rmcp::transport::auth::{
    AuthError, AuthorizationManager, AuthorizationMetadata, AuthorizationRequest,
    AuthorizationSession, CredentialRefreshGuard, CredentialStore, OAuthClientConfig,
    StoredCredentials,
};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::OwnedMutexGuard;
use tokio::task::JoinSet;
use tokio_util::task::TaskTracker;

/// The longest first line of a request the sign-in's listener reads.
const MAX_REQUEST_LINE: u64 = 16 * 1024;

/// Where a server's sign-in is kept: forged keeps it in the Keychain, bound
/// to the address it was given for. The value is the SDK's, as text.
pub trait Credentials: Send + Sync + std::fmt::Debug {
    /// Which sign-in this is: two handles with the same key keep the same
    /// one, and refresh it one at a time.
    fn key(&self) -> &str;
    /// The sign-in, if there is one for this address.
    fn load(&self) -> Result<Option<String>, String>;
    fn save(&self, value: &str) -> Result<(), String>;
    fn clear(&self) -> Result<(), String>;
}

/// A sign-in as the SDK keeps it, through [`Credentials`].
struct Kept {
    credentials: Arc<dyn Credentials>,
    /// Where its refreshes are tracked: once it's closed none is begun.
    refreshes: TaskTracker,
    /// What the server gave Forge as it registered to prove it's the same
    /// client each time it asks for tokens, if it gave it anything. The SDK
    /// doesn't keep it.
    client_secret: Option<String>,
}

/// Where a kept sign-in has its client secret, beside what the SDK keeps.
const CLIENT_SECRET: &str = "client_secret";

/// One lock for each sign-in, by its key (see [`hold`]).
static HELD: LazyLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
    LazyLock::new(Mutex::default);

/// Hold the sign-in `key`: whoever reads one and then writes or clears it
/// holds it throughout, whether it's refreshed, started with or made.
///
/// Two instances of a server then never refresh it at once: a server that
/// gives a new refresh token with each refresh would take the old one back,
/// and sign the other instance out. And when you sign in again, nothing
/// that read the sign-in before puts the old one back over the new.
async fn hold(key: &str) -> OwnedMutexGuard<()> {
    let lock = {
        let mut held = HELD
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Arc::clone(held.entry(key.to_string()).or_default())
    };
    lock.lock_owned().await
}

fn kept_error(why: String) -> AuthError {
    AuthError::CredentialStoreError(why)
}

impl Kept {
    /// The kept sign-in, and its client secret if it has one.
    async fn read(&self) -> Result<Option<(StoredCredentials, Option<String>)>, AuthError> {
        let Some(text) = self.blocking(|c| c.load()).await? else {
            return Ok(None);
        };
        let unread = |e| kept_error(format!("the kept sign-in doesn't read: {e}"));
        let kept: Value = serde_json::from_str(&text).map_err(unread)?;
        let secret = kept[CLIENT_SECRET].as_str().map(str::to_string);
        let credentials = serde_json::from_value(kept).map_err(unread)?;
        Ok(Some((credentials, secret)))
    }

    /// Run a blocking `Credentials` call off the runtime's threads: the
    /// Keychain can take a while.
    async fn blocking<T: Send + 'static>(
        &self,
        call: impl FnOnce(&dyn Credentials) -> Result<T, String> + Send + 'static,
    ) -> Result<T, AuthError> {
        let credentials = Arc::clone(&self.credentials);
        tokio::task::spawn_blocking(move || call(credentials.as_ref()))
            .await
            .map_err(|e| kept_error(e.to_string()))?
            .map_err(kept_error)
    }
}

#[async_trait]
impl CredentialStore for Kept {
    async fn load(&self) -> Result<Option<StoredCredentials>, AuthError> {
        Ok(self.read().await?.map(|(credentials, _)| credentials))
    }

    async fn save(&self, credentials: StoredCredentials) -> Result<(), AuthError> {
        let mut kept = serde_json::to_value(&credentials).map_err(|e| kept_error(e.to_string()))?;
        if let Some(secret) = &self.client_secret {
            kept[CLIENT_SECRET] = secret.as_str().into();
        }
        let text = kept.to_string();
        self.blocking(move |c| c.save(&text)).await
    }

    async fn clear(&self) -> Result<(), AuthError> {
        self.blocking(|c| c.clear()).await
    }

    async fn acquire_refresh_guard(&self) -> Result<Option<CredentialRefreshGuard>, AuthError> {
        let held = hold(self.credentials.key()).await;
        // It may have waited for another server's refresh, and the stop of
        // its own for both.
        if self.refreshes.is_closed() {
            return Err(AuthError::InternalError("the server was stopped".into()));
        }
        Ok(Some(CredentialRefreshGuard::new(held)))
    }
}

/// What signs you in to the server at `url`.
async fn manager(url: &str) -> Result<AuthorizationManager, AuthError> {
    if forge_core::address::on_this_mac(url) {
        AuthorizationManager::new_with_oauth_http_client(url, here::sign_in_client()?).await
    } else {
        AuthorizationManager::new(url).await
    }
}

/// How the server `manager` is for signs you in, unless the code or a token
/// would go where it could be read on the way: the server names those
/// addresses, so they're checked like its own (ADR 9).
async fn found(manager: &AuthorizationManager) -> Result<AuthorizationMetadata, String> {
    let resolved = manager.resolve_metadata().await;
    let found = resolved.map_err(|e| e.to_string())?.metadata;
    let given_to = [
        Some(&found.token_endpoint),
        found.registration_endpoint.as_ref(),
    ];
    for address in given_to.into_iter().flatten() {
        if !forge_core::address::keeps_secrets(address) {
            return Err(format!(
                "the server has you signed in at `{address}`, which isn't an https address"
            ));
        }
    }
    Ok(found)
}

/// `http`, signing each request with the kept sign-in, and refreshing it
/// when it runs out, in a task `refreshes` tracks.
pub(crate) async fn signed_client(
    http: reqwest::Client,
    url: &str,
    credentials: &Arc<dyn Credentials>,
    refreshes: &TaskTracker,
) -> Result<Signed, McpError> {
    let failed = |e: AuthError| McpError::Start(e.to_string());
    let mut manager = manager(url).await.map_err(failed)?;
    // It clears a sign-in made where the server no longer signs you in:
    // held from before that's read, so it's never one you make meanwhile.
    let _held = hold(credentials.key()).await;
    let found = found(&manager).await.map_err(McpError::Start)?;
    let signs_in = found.issuer.clone();
    manager.set_metadata(found);
    let mut kept = Kept {
        credentials: Arc::clone(credentials),
        refreshes: refreshes.clone(),
        client_secret: None,
    };
    let made = kept.read().await.map_err(failed)?;
    let (made, client_secret) = made.unzip();
    kept.client_secret = client_secret.flatten();
    let client = made
        .as_ref()
        .zip(kept.client_secret.as_ref())
        .map(|(made, secret)| {
            OAuthClientConfig::new(&made.client_id, url).with_client_secret(secret)
        });
    manager.set_credential_store(kept);
    match (made.as_ref().map(|kept| kept.issuer.as_ref()), signs_in) {
        // Whoever signs you in now never gave what's kept, so it isn't sent
        // to them. The SDK sees to two that both say who they are; a
        // server that says nothing it takes to sign you in itself.
        (Some(None), Some(_)) => return Err(McpError::SignedOut),
        // Kept, since the server may only be out of order.
        (Some(Some(made_at)), None) => {
            return Err(McpError::Start(format!(
                "you signed in at `{made_at}`, and the server doesn't say now who signs you in"
            )));
        }
        _ => {}
    }
    let signed_in = manager.initialize_from_store().await;
    if let (Ok(true), Some(client)) = (&signed_in, client) {
        manager.configure_client(client).map_err(failed)?;
    }
    match signed_in {
        Ok(true) => Ok(Signed::new(http, manager, refreshes.clone())),
        Ok(false) => Err(McpError::SignedOut),
        Err(e) => Err(failed(e)),
    }
}

/// A sign-in under way: you open [`SignIn::url`] in your browser, and the
/// server sends you back to a listener on this Mac with a code, which
/// [`SignIn::finish`] trades for tokens.
pub struct SignIn {
    /// The sign-in's key: see [`Credentials::key`].
    key: String,
    session: AuthorizationSession,
    listener: TcpListener,
    redirect: String,
}

impl std::fmt::Debug for SignIn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SignIn")
            .field("redirect", &self.redirect)
            .finish_non_exhaustive()
    }
}

impl SignIn {
    /// Find how the server at `url` signs you in, register Forge with it
    /// if it lets clients register themselves, and make the sign-in's
    /// address, all `within` the time given; the tokens will be kept in
    /// `credentials`.
    pub async fn start(
        url: &str,
        credentials: Arc<dyn Credentials>,
        within: Duration,
    ) -> Result<Self, McpError> {
        tokio::time::timeout(within, Self::begin(url, credentials))
            .await
            .map_err(|_elapsed| {
                McpError::SignIn(format!(
                    "the server didn't say where to sign in within {}s",
                    within.as_secs()
                ))
            })?
    }

    async fn begin(url: &str, credentials: Arc<dyn Credentials>) -> Result<Self, McpError> {
        let failed = |e: AuthError| McpError::SignIn(e.to_string());
        let listener = unshared(|| std::net::TcpListener::bind(("127.0.0.1", 0)))
            .and_then(|listener| {
                listener.set_nonblocking(true)?;
                TcpListener::from_std(listener)
            })
            .map_err(|e| McpError::SignIn(format!("no port for the sign-in to return to: {e}")))?;
        let port = listener
            .local_addr()
            .map_err(|e| McpError::SignIn(e.to_string()))?
            .port();
        let redirect = format!("http://127.0.0.1:{port}/callback");
        let mut manager = manager(url).await.map_err(failed)?;
        let key = credentials.key().to_string();
        let found = found(&manager).await.map_err(McpError::SignIn)?;
        manager.set_metadata(found);
        // Registered here, not by the session: it doesn't say what it was
        // given, and a client secret is needed for every refresh.
        let scopes = manager.select_scopes(None, &[]);
        let wanted: Vec<&str> = scopes.iter().map(String::as_str).collect();
        let client = manager
            .register_client("Forge", &redirect, &wanted)
            .await
            .map_err(failed)?;
        manager.set_credential_store(Kept {
            credentials,
            refreshes: TaskTracker::new(),
            client_secret: client.client_secret.clone(),
        });
        let mut request = AuthorizationRequest::new(redirect.as_str())
            .with_scopes(scopes)
            .with_preregistered_client(client.client_id);
        if let Some(secret) = client.client_secret {
            request = request.with_client_secret(secret);
        }
        let session = AuthorizationSession::new(manager, request)
            .await
            .map_err(|(_, e)| failed(e))?;
        if !forge_core::address::keeps_secrets(&session.auth_url) {
            return Err(McpError::SignIn(format!(
                "the server's sign-in page `{}` isn't an https address",
                session.auth_url
            )));
        }
        Ok(Self {
            key,
            session,
            listener,
            redirect,
        })
    }

    /// The page to sign in on, in your browser.
    pub fn url(&self) -> &str {
        &self.session.auth_url
    }

    /// Wait up to `within` for the browser to come back, once: trade its
    /// code for tokens, which are kept, and tell the browser how it went.
    /// A visit with the wrong state, or none, ends the sign-in.
    pub async fn finish(self, within: Duration) -> Result<(), McpError> {
        tokio::time::timeout(within, self.answer())
            .await
            .map_err(|_elapsed| {
                McpError::SignIn(format!(
                    "you didn't sign in within {} minutes",
                    within.as_secs() / 60
                ))
            })?
    }

    async fn answer(self) -> Result<(), McpError> {
        // A browser opens connections before it needs them, and may say
        // nothing on one: each is read by itself.
        let mut visits = JoinSet::new();
        loop {
            let (mut stream, line) = tokio::select! {
                accepted = polled(|cx| self.listener.poll_accept(cx)) => {
                    let (stream, _) = accepted.map_err(|e| McpError::SignIn(e.to_string()))?;
                    visits.spawn(asked(stream));
                    continue;
                }
                Some(visit) = visits.join_next() => match visit {
                    Ok(Ok(asked)) => asked,
                    // It went away, or sent what isn't a request.
                    Ok(Err(_)) | Err(_) => continue,
                },
            };
            let target = line.split(' ').nth(1).unwrap_or_default();
            if !target.starts_with("/callback?") {
                // A browser asks for its icon too.
                let _ = stream
                    .write_all(page("404 Not Found", "Not here.").as_bytes())
                    .await;
                continue;
            }
            let back = self.redirect.replace("/callback", "") + target;
            let held = hold(&self.key).await;
            let traded = self
                .session
                .handle_callback_url(&back)
                .await
                .map(|_| ())
                .map_err(|e| McpError::SignIn(e.to_string()));
            drop(held);
            let said = match &traded {
                Ok(()) => page("200 OK", "Forge is signed in. You can close this tab."),
                Err(e) => page(
                    "400 Bad Request",
                    &format!("Forge couldn't sign in: {}", escape(&e.to_string())),
                ),
            };
            let _ = stream.write_all(said.as_bytes()).await;
            return traded;
        }
    }
}

/// What a browser asks for on `stream`: its request's first line.
async fn asked(stream: TcpStream) -> std::io::Result<(TcpStream, String)> {
    let mut stream = BufReader::new(stream);
    let mut line = String::new();
    (&mut stream)
        .take(MAX_REQUEST_LINE)
        .read_line(&mut line)
        .await?;
    Ok((stream.into_inner(), line))
}

fn page(status: &str, said: &str) -> String {
    let body = format!(
        "<!doctype html><meta charset=utf-8><title>Forge</title><p style=\"font: 16px \
         system-ui; margin: 3em\">{said}</p>"
    );
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    )
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
