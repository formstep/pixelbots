//! The HTTP client of a server you signed in to with OAuth: each request
//! bears the sign-in's access token, refreshed when it runs out or when the
//! server refuses it.
//!
//! The SDK has one too (`AuthClient`), but it refreshes inside the request,
//! so a call given up meanwhile gives up the refresh. A server may take a
//! refresh token only once, so the tokens it gave for it have to be kept or
//! you're signed out: here a refresh goes on by itself until they are.

use http::{HeaderName, HeaderValue};
use rmcp::model::ClientJsonRpcMessage;
use rmcp::transport::auth::{AuthError, AuthorizationManager};
use rmcp::transport::streamable_http_client::{
    SseError, StreamableHttpClient, StreamableHttpError, StreamableHttpPostResponse,
    StreamableHttpResponseLimits,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::Mutex;
use tokio_util::task::TaskTracker;

type Headers = HashMap<HeaderName, HeaderValue>;
type HttpError = StreamableHttpError<reqwest::Error>;
type Events = futures_core::stream::BoxStream<'static, Result<sse_stream::Sse, SseError>>;

#[derive(Clone)]
pub(crate) struct Signed {
    http: reqwest::Client,
    manager: Arc<Mutex<AuthorizationManager>>,
    /// Where reads of the token are tracked, with any refresh they need:
    /// whoever stops the server waits for them, and closes it, after which
    /// no token is read.
    refreshes: TaskTracker,
    /// Whether the server took back the sign-in: no token it still takes
    /// could be had.
    out: Arc<AtomicBool>,
}

impl std::fmt::Debug for Signed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Signed").finish_non_exhaustive()
    }
}

impl Signed {
    pub(crate) fn new(
        http: reqwest::Client,
        manager: AuthorizationManager,
        refreshes: TaskTracker,
    ) -> Self {
        Self {
            http,
            manager: Arc::new(Mutex::new(manager)),
            refreshes,
            out: Arc::default(),
        }
    }

    /// Whether the server refused the last request for want of a sign-in.
    pub(crate) fn signed_out(&self) -> bool {
        self.out.load(Ordering::Acquire)
    }

    /// The token to send: the kept one, refreshed first if it has run out or
    /// is the one the server `refused`. `None` if there's none to send.
    async fn token(&self, refused: Option<String>) -> Result<Option<String>, AuthError> {
        // Counted first: a stop then either waits for this one, or has
        // closed the tracker by now.
        let counted = self.refreshes.token();
        if self.refreshes.is_closed() {
            return Err(AuthError::InternalError("the server was stopped".into()));
        }
        let manager = Arc::clone(&self.manager);
        let reading = self.refreshes.spawn(async move {
            let manager = manager.lock().await;
            let token = manager.get_access_token().await?;
            if refused.is_none_or(|refused| refused != token) {
                return Ok(token);
            }
            manager.refresh_token().await?;
            manager.get_access_token().await
        });
        drop(counted);
        match reading.await {
            Ok(Ok(token)) => Ok(Some(token)),
            Ok(Err(AuthError::AuthorizationRequired | AuthError::TokenRefreshRejected(_))) => {
                Ok(None)
            }
            Ok(Err(e)) => Err(e),
            Err(e) => Err(AuthError::InternalError(e.to_string())),
        }
    }

    /// Send a request, as `send` does with a token, and once more with a new
    /// token if the server refuses the first.
    async fn signed<T, Sent>(&self, send: impl Fn(Option<String>) -> Sent) -> Result<T, HttpError>
    where
        Sent: Future<Output = Result<T, HttpError>>,
    {
        let token = self.token(None).await?;
        let mut answer = send(token.clone()).await;
        if token.is_some()
            && matches!(answer, Err(StreamableHttpError::AuthRequired(_)))
            && let Some(fresh) = self.token(token).await?
        {
            answer = send(Some(fresh)).await;
        }
        let refused = matches!(answer, Err(StreamableHttpError::AuthRequired(_)));
        self.out.store(refused, Ordering::Release);
        answer
    }
}

/// Each request as the plain client sends it, with the token. The transport
/// is given no token of its own to send, so `_auth_header` is always `None`.
impl StreamableHttpClient for Signed {
    type Error = reqwest::Error;

    async fn post_message(
        &self,
        uri: Arc<str>,
        message: ClientJsonRpcMessage,
        session_id: Option<Arc<str>>,
        auth_header: Option<String>,
        custom_headers: Headers,
    ) -> Result<StreamableHttpPostResponse, HttpError> {
        let limits = StreamableHttpResponseLimits::default();
        self.post_message_with_response_limits(
            uri,
            message,
            session_id,
            auth_header,
            custom_headers,
            limits,
        )
        .await
    }

    async fn post_message_with_response_limits(
        &self,
        uri: Arc<str>,
        message: ClientJsonRpcMessage,
        session_id: Option<Arc<str>>,
        _auth_header: Option<String>,
        custom_headers: Headers,
        limits: StreamableHttpResponseLimits,
    ) -> Result<StreamableHttpPostResponse, HttpError> {
        self.signed(|token| {
            let (uri, message) = (Arc::clone(&uri), message.clone());
            let (session_id, custom_headers) = (session_id.clone(), custom_headers.clone());
            self.http.post_message_with_response_limits(
                uri,
                message,
                session_id,
                token,
                custom_headers,
                limits,
            )
        })
        .await
    }

    async fn delete_session(
        &self,
        uri: Arc<str>,
        session_id: Arc<str>,
        _auth_header: Option<String>,
        custom_headers: Headers,
    ) -> Result<(), HttpError> {
        self.signed(|token| {
            let (uri, session_id) = (Arc::clone(&uri), Arc::clone(&session_id));
            self.http
                .delete_session(uri, session_id, token, custom_headers.clone())
        })
        .await
    }

    async fn get_stream(
        &self,
        uri: Arc<str>,
        session_id: Option<Arc<str>>,
        last_event_id: Option<String>,
        _auth_header: Option<String>,
        custom_headers: Headers,
    ) -> Result<Events, HttpError> {
        self.signed(|token| {
            let (uri, last_event_id) = (Arc::clone(&uri), last_event_id.clone());
            self.http.get_stream(
                uri,
                session_id.clone(),
                last_event_id,
                token,
                custom_headers.clone(),
            )
        })
        .await
    }

    async fn get_stream_with_max_sse_event_size(
        &self,
        uri: Arc<str>,
        session_id: Option<Arc<str>>,
        last_event_id: Option<String>,
        _auth_header: Option<String>,
        custom_headers: Headers,
        max_sse_event_size: usize,
    ) -> Result<Events, HttpError> {
        self.signed(|token| {
            let (uri, last_event_id) = (Arc::clone(&uri), last_event_id.clone());
            let (session_id, custom_headers) = (session_id.clone(), custom_headers.clone());
            self.http.get_stream_with_max_sse_event_size(
                uri,
                session_id,
                last_event_id,
                token,
                custom_headers,
                max_sse_event_size,
            )
        })
        .await
    }
}
