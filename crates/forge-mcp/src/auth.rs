//! Signing in to a remote server with OAuth (spec §11): the sign-in in your
//! browser, which ends at a one-use listener on this Mac, and the tokens it
//! gives, kept where forged says and refreshed as they run out.

use crate::McpError;
use async_trait::async_trait;
use rmcp::transport::auth::{
    AuthClient, AuthError, AuthorizationManager, AuthorizationRequest, AuthorizationSession,
    CredentialRefreshGuard, CredentialStore, StoredCredentials,
};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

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
struct Kept(Arc<dyn Credentials>);

/// One lock for each sign-in, so two instances of a server never refresh
/// it at once: a server that gives a new refresh token with each refresh
/// would take the old one back, and sign the other instance out.
static REFRESHING: LazyLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
    LazyLock::new(Mutex::default);

fn kept_error(why: String) -> AuthError {
    AuthError::CredentialStoreError(why)
}

impl Kept {
    /// Run a blocking `Credentials` call off the runtime's threads: the
    /// Keychain can take a while.
    async fn blocking<T: Send + 'static>(
        &self,
        call: impl FnOnce(&dyn Credentials) -> Result<T, String> + Send + 'static,
    ) -> Result<T, AuthError> {
        let credentials = Arc::clone(&self.0);
        tokio::task::spawn_blocking(move || call(credentials.as_ref()))
            .await
            .map_err(|e| kept_error(e.to_string()))?
            .map_err(kept_error)
    }
}

#[async_trait]
impl CredentialStore for Kept {
    async fn load(&self) -> Result<Option<StoredCredentials>, AuthError> {
        let Some(text) = self.blocking(|c| c.load()).await? else {
            return Ok(None);
        };
        serde_json::from_str(&text)
            .map(Some)
            .map_err(|e| kept_error(format!("the kept sign-in doesn't read: {e}")))
    }

    async fn save(&self, credentials: StoredCredentials) -> Result<(), AuthError> {
        let text = serde_json::to_string(&credentials).map_err(|e| kept_error(e.to_string()))?;
        self.blocking(move |c| c.save(&text)).await
    }

    async fn clear(&self) -> Result<(), AuthError> {
        self.blocking(|c| c.clear()).await
    }

    async fn acquire_refresh_guard(&self) -> Result<Option<CredentialRefreshGuard>, AuthError> {
        let lock = {
            let mut locks = REFRESHING
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            Arc::clone(locks.entry(self.0.key().to_string()).or_default())
        };
        Ok(Some(CredentialRefreshGuard::new(lock.lock_owned().await)))
    }
}

/// An HTTP client that signs each request with the kept sign-in, and
/// refreshes it when it runs out.
pub(crate) async fn signed_client(
    url: &str,
    credentials: &Arc<dyn Credentials>,
) -> Result<AuthClient<reqwest::Client>, McpError> {
    let mut manager = AuthorizationManager::new(url)
        .await
        .map_err(|e| McpError::Start(e.to_string()))?;
    manager.set_credential_store(Kept(Arc::clone(credentials)));
    match manager.initialize_from_store().await {
        Ok(true) => Ok(AuthClient::new(reqwest::Client::default(), manager)),
        Ok(false) => Err(McpError::SignedOut),
        Err(e) => Err(McpError::Start(e.to_string())),
    }
}

/// A sign-in under way: you open [`SignIn::url`] in your browser, and the
/// server sends you back to a listener on this Mac with a code, which
/// [`SignIn::finish`] trades for tokens.
pub struct SignIn {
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
    /// address; the tokens will be kept in `credentials`.
    pub async fn start(url: &str, credentials: Arc<dyn Credentials>) -> Result<Self, McpError> {
        let failed = |e: AuthError| McpError::SignIn(e.to_string());
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .map_err(|e| McpError::SignIn(format!("no port for the sign-in to return to: {e}")))?;
        let port = listener
            .local_addr()
            .map_err(|e| McpError::SignIn(e.to_string()))?
            .port();
        let redirect = format!("http://127.0.0.1:{port}/callback");
        let mut manager = AuthorizationManager::new(url).await.map_err(failed)?;
        manager.set_credential_store(Kept(credentials));
        let found = manager
            .resolve_metadata_from_challenge(None)
            .await
            .map_err(failed)?;
        manager.set_metadata(found.metadata);
        let request = AuthorizationRequest::new(redirect.as_str()).with_client_name("Forge");
        let session = AuthorizationSession::new(manager, request)
            .await
            .map_err(|(_, e)| failed(e))?;
        if !is_web_address(&session.auth_url) {
            return Err(McpError::SignIn(format!(
                "the server's sign-in page `{}` isn't an https address",
                session.auth_url
            )));
        }
        Ok(Self {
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
        loop {
            let (mut stream, _) = self
                .listener
                .accept()
                .await
                .map_err(|e| McpError::SignIn(e.to_string()))?;
            let mut line = String::new();
            BufReader::new(&mut stream)
                .read_line(&mut line)
                .await
                .map_err(|e| McpError::SignIn(e.to_string()))?;
            let target = line.split(' ').nth(1).unwrap_or_default();
            if !target.starts_with("/callback?") {
                // A browser asks for its icon too.
                let _ = stream
                    .write_all(page("404 Not Found", "Not here.").as_bytes())
                    .await;
                continue;
            }
            let back = self.redirect.replace("/callback", "") + target;
            let traded = self
                .session
                .handle_callback_url(&back)
                .await
                .map(|_| ())
                .map_err(|e| McpError::SignIn(e.to_string()));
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

/// Whether a sign-in page is fit to open: https, or http on this Mac.
fn is_web_address(address: &str) -> bool {
    let Ok(parsed) = url::Url::parse(address) else {
        return false;
    };
    match parsed.scheme() {
        "https" => true,
        "http" => match parsed.host() {
            Some(url::Host::Domain(host)) => host.eq_ignore_ascii_case("localhost"),
            Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
            Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
            None => false,
        },
        _ => false,
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_web_address_is_opened() {
        assert!(is_web_address("https://auth.example/authorize?x=1"));
        assert!(is_web_address("http://127.0.0.1:4000/authorize"));
        assert!(is_web_address("http://localhost/authorize"));
        assert!(is_web_address("http://[::1]:80/authorize"));
        assert!(!is_web_address("http://auth.example/authorize"));
        assert!(!is_web_address("http://127.0.0.1.auth.example/authorize"));
        assert!(!is_web_address("file:///etc/passwd"));
        assert!(!is_web_address("javascript:alert(1)"));
        assert!(!is_web_address("-a Terminal"));
    }
}
