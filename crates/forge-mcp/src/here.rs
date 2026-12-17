//! Reaching a server on this Mac: directly, never through the proxy your
//! environment names. A proxy would read what's sent over plain http, a
//! token or a sign-in among it, and couldn't reach this Mac anyway.

use rmcp::transport::auth::{
    AuthError, OAuthHttpClient, OAuthHttpClientError, OAuthHttpClientFuture, OAuthHttpRequest,
    default_oauth_http_client,
};
use std::sync::Arc;
use std::time::Duration;

/// How long a request of a sign-in may take: the SDK's own limit.
const ANSWERS_WITHIN: Duration = Duration::from_secs(30);

/// The most read of an answer to a sign-in's request.
const MAX_ANSWER: usize = 1024 * 1024;

/// What a server on this Mac is signed in to with: this Mac is reached
/// directly, and whoever else signs you in as the SDK would reach them.
struct Here<Elsewhere> {
    direct: reqwest::Client,
    elsewhere: Elsewhere,
}

/// The client for the sign-in of a server on this Mac.
pub(crate) fn sign_in_client() -> Result<Arc<dyn OAuthHttpClient>, AuthError> {
    let direct = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(ANSWERS_WITHIN)
        .build()
        .map_err(|e| AuthError::InternalError(e.to_string()))?;
    Ok(Arc::new(Here {
        direct,
        elsewhere: default_oauth_http_client()?,
    }))
}

impl<Elsewhere: OAuthHttpClient> OAuthHttpClient for Here<Elsewhere> {
    fn execute(&self, request: OAuthHttpRequest) -> OAuthHttpClientFuture<'_> {
        if !forge_core::address::on_this_mac(&request.request.uri().to_string()) {
            return self.elsewhere.execute(request);
        }
        Box::pin(async move {
            let sent = reqwest::Request::try_from(request.request).map_err(boxed)?;
            let mut answer = self.direct.execute(sent).await.map_err(boxed)?;
            let mut response = http::Response::new(Vec::new());
            *response.status_mut() = answer.status();
            *response.headers_mut() = std::mem::take(answer.headers_mut());
            while let Some(chunk) = answer.chunk().await.map_err(boxed)? {
                if response.body().len() + chunk.len() > MAX_ANSWER {
                    return Err(format!("it answered with more than {MAX_ANSWER} bytes").into());
                }
                response.body_mut().extend_from_slice(&chunk);
            }
            Ok(response)
        })
    }
}

fn boxed(e: reqwest::Error) -> OAuthHttpClientError {
    Box::new(e)
}
