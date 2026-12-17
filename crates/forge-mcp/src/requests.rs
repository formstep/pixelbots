//! The requests sent to a remote server over one connection, which end with
//! it.
//!
//! The SDK sends them from a task of its own. A start that's given up
//! doesn't end that task: it goes on with the request it was at, waits as
//! long as the server holds it, and sends the next with the same token. So
//! every request goes through a gate, whatever signs it, and whoever ends
//! the connection shuts it.

use http::{HeaderName, HeaderValue};
use rmcp::model::ClientJsonRpcMessage;
use rmcp::transport::streamable_http_client::{
    SseError, StreamableHttpClient, StreamableHttpError, StreamableHttpPostResponse,
    StreamableHttpResponseLimits,
};
use std::collections::HashMap;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use tokio_util::sync::{CancellationToken, WaitForCancellationFutureOwned};
use tokio_util::task::TaskTracker;

/// The fewest milliseconds before an event stream that ended is asked for
/// again, whatever its server says.
const MIN_RETRY: u64 = 1_000;

pub(crate) type Headers = HashMap<HeaderName, HeaderValue>;
pub(crate) type Events =
    futures_core::stream::BoxStream<'static, Result<sse_stream::Sse, SseError>>;

/// The gate one connection's requests go through.
#[derive(Debug, Clone, Default)]
pub(crate) struct Requests {
    ended: CancellationToken,
    under_way: TaskTracker,
}

impl Requests {
    /// `client`, sending only until these requests end.
    pub(crate) fn through<C>(&self, client: C) -> Gated<C> {
        Gated {
            client,
            requests: self.clone(),
        }
    }

    /// Send nothing more, and give up what's under way, the events a server
    /// sends included.
    pub(crate) fn shut(&self) {
        self.ended.cancel();
    }

    /// [`Self::shut`] them. Once it returns, what was under way has been
    /// given up, with the connection it was sent on.
    pub(crate) async fn end(&self) {
        self.shut();
        self.under_way.close();
        self.under_way.wait().await;
    }

    /// Send `request` in a task of its own, given up with whoever waits for
    /// it. The SDK polls its requests only between the events a server
    /// sends, and one that never rests would keep [`Self::end`] waiting.
    async fn send<T, E>(
        &self,
        request: impl Future<Output = Result<T, StreamableHttpError<E>>> + Send + 'static,
    ) -> Result<T, StreamableHttpError<E>>
    where
        T: Send + 'static,
        E: std::error::Error + Send + Sync + 'static,
    {
        let ended = self.ended.clone();
        let sending = self.under_way.spawn(async move {
            tokio::select! {
                biased;
                () = ended.cancelled() => Err(StreamableHttpError::TransportChannelClosed),
                answer = request => answer,
            }
        });
        tokio_util::task::AbortOnDropHandle::new(sending).await?
    }

    fn until_ended(&self, events: Events) -> Events {
        Box::pin(UntilEnded {
            events,
            ended: Box::pin(self.ended.clone().cancelled_owned()),
        })
    }
}

/// A server's events, until its connection ends. One that says to ask again
/// at once when they end would be asked without end, so it's asked again
/// after [`MIN_RETRY`].
struct UntilEnded {
    events: Events,
    ended: Pin<Box<WaitForCancellationFutureOwned>>,
}

impl futures_core::Stream for UntilEnded {
    type Item = Result<sse_stream::Sse, SseError>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        if self.ended.as_mut().poll(cx).is_ready() {
            return Poll::Ready(None);
        }
        let mut event = std::task::ready!(self.events.as_mut().poll_next(cx));
        if let Some(Ok(sse)) = &mut event {
            sse.retry = sse.retry.map(|ms| ms.max(MIN_RETRY));
        }
        Poll::Ready(event)
    }
}

/// A client whose requests go through [`Requests`].
#[derive(Debug, Clone)]
pub(crate) struct Gated<C> {
    client: C,
    requests: Requests,
}

impl<C: StreamableHttpClient + Sync> StreamableHttpClient for Gated<C> {
    type Error = C::Error;

    async fn post_message(
        &self,
        uri: Arc<str>,
        message: ClientJsonRpcMessage,
        session_id: Option<Arc<str>>,
        auth_header: Option<String>,
        custom_headers: Headers,
    ) -> Result<StreamableHttpPostResponse, StreamableHttpError<C::Error>> {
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
        auth_header: Option<String>,
        custom_headers: Headers,
        limits: StreamableHttpResponseLimits,
    ) -> Result<StreamableHttpPostResponse, StreamableHttpError<C::Error>> {
        let asks = matches!(message, ClientJsonRpcMessage::Request(_));
        let client = self.client.clone();
        let posted = async move {
            client
                .post_message_with_response_limits(
                    uri,
                    message,
                    session_id,
                    auth_header,
                    custom_headers,
                    limits,
                )
                .await
        };
        Ok(match self.requests.send(posted).await? {
            StreamableHttpPostResponse::Sse(events, session) if asks => {
                StreamableHttpPostResponse::Sse(self.requests.until_ended(events), session)
            }
            // Only a request has an answer to wait for. The SDK would keep
            // the events a server sends for anything else open for as long
            // as the server does, one connection for each.
            StreamableHttpPostResponse::Sse(..) => StreamableHttpPostResponse::Accepted,
            answer => answer,
        })
    }

    async fn delete_session(
        &self,
        uri: Arc<str>,
        session_id: Arc<str>,
        auth_header: Option<String>,
        custom_headers: Headers,
    ) -> Result<(), StreamableHttpError<C::Error>> {
        let client = self.client.clone();
        let deleted = async move {
            client
                .delete_session(uri, session_id, auth_header, custom_headers)
                .await
        };
        self.requests.send(deleted).await
    }

    async fn get_stream(
        &self,
        uri: Arc<str>,
        session_id: Option<Arc<str>>,
        last_event_id: Option<String>,
        auth_header: Option<String>,
        custom_headers: Headers,
    ) -> Result<Events, StreamableHttpError<C::Error>> {
        let client = self.client.clone();
        let got = async move {
            client
                .get_stream(uri, session_id, last_event_id, auth_header, custom_headers)
                .await
        };
        Ok(self.requests.until_ended(self.requests.send(got).await?))
    }

    async fn get_stream_with_max_sse_event_size(
        &self,
        uri: Arc<str>,
        session_id: Option<Arc<str>>,
        last_event_id: Option<String>,
        auth_header: Option<String>,
        custom_headers: Headers,
        max_sse_event_size: usize,
    ) -> Result<Events, StreamableHttpError<C::Error>> {
        let client = self.client.clone();
        let got = async move {
            client
                .get_stream_with_max_sse_event_size(
                    uri,
                    session_id,
                    last_event_id,
                    auth_header,
                    custom_headers,
                    max_sse_event_size,
                )
                .await
        };
        Ok(self.requests.until_ended(self.requests.send(got).await?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tokio::sync::oneshot;

    type Answer = Result<(), StreamableHttpError<std::io::Error>>;

    /// A request never answered, which says when it's sent, and whose
    /// second channel closes once it's given up.
    fn unanswered() -> (
        impl Future<Output = Answer> + Send + 'static,
        oneshot::Receiver<()>,
        oneshot::Receiver<()>,
    ) {
        let (sent, is_sent) = oneshot::channel();
        let (held, given_up) = oneshot::channel::<()>();
        let request = async move {
            let _held = held;
            let _ = sent.send(());
            std::future::pending().await
        };
        (request, is_sent, given_up)
    }

    /// Its events once and at once, as a server has them that ends the stream.
    struct Once(Option<sse_stream::Sse>);

    impl futures_core::Stream for Once {
        type Item = Result<sse_stream::Sse, SseError>;

        fn poll_next(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Option<Self::Item>> {
            Poll::Ready(self.0.take().map(Ok))
        }
    }

    #[tokio::test]
    async fn a_server_is_asked_for_its_events_again_once_a_second_at_most() {
        for (says, waits) in [(0, MIN_RETRY), (999, MIN_RETRY), (5_000, 5_000)] {
            let event = sse_stream::Sse::default().retry(says);
            let events = Requests::default().until_ended(Box::pin(Once(Some(event))));
            let mut events = events;
            let heard = std::future::poll_fn(|cx| events.as_mut().poll_next(cx)).await;
            let heard = heard.expect("an event").expect("read");
            assert_eq!(heard.retry, Some(waits), "said {says}");
        }
    }

    /// On one thread, so nothing but waiting for it lets the request go.
    #[tokio::test]
    async fn once_they_have_ended_nothing_is_under_way() {
        let requests = Requests::default();
        let (request, is_sent, mut given_up) = unanswered();
        let sending = {
            let requests = requests.clone();
            tokio::spawn(async move { requests.send(request).await })
        };
        is_sent.await.expect("it's sent");
        requests.end().await;
        let closed = oneshot::error::TryRecvError::Closed;
        assert_eq!(given_up.try_recv(), Err(closed), "it was given up");
        sending.await.expect("it ran").expect_err("no answer");
    }

    #[tokio::test]
    async fn a_request_is_given_up_with_whoever_waits_for_it() {
        let requests = Requests::default();
        let (request, is_sent, given_up) = unanswered();
        {
            let sending = requests.send(request);
            tokio::select! {
                answer = sending => panic!("{answer:?}"),
                sent = is_sent => sent.expect("it's sent"),
            }
        }
        let gone = tokio::time::timeout(Duration::from_secs(5), given_up).await;
        gone.expect("it's given up").expect_err("not answered");
    }
}
