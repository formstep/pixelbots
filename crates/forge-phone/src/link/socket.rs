//! One WebSocket to a relay, at either end's side of it: how it's opened,
//! kept alive and left. What its messages mean is `link`'s.

use super::LinkError;
use crate::relay::{PING_EVERY, PONG_WITHIN, Refusal, RelayAddress, Why};
use futures_util::{SinkExt, StreamExt};
use rustls::ClientConfig;
use rustls::crypto::aws_lc_rs::default_provider;
use rustls::pki_types::ServerName;
use rustls_platform_verifier::BuilderVerifierExt;
use std::future::poll_fn;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, ready};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio::time::{Instant, Sleep, sleep_until, timeout};
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::{HeaderValue, Request, header::USER_AGENT};
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{self, Message};
use tokio_tungstenite::{WebSocketStream, client_async_with_config};

/// From the name's look-up to the relay's answer.
const CONNECT_WITHIN: Duration = Duration::from_secs(10);
/// How long the last words may take. Nobody waits for more.
const LEAVE_WITHIN: Duration = Duration::from_secs(2);

/// TCP, or TLS over it.
trait Stream: AsyncRead + AsyncWrite + Send + Unpin {}

impl<S: AsyncRead + AsyncWrite + Send + Unpin> Stream for S {}

pub(super) struct Socket {
    inner: WebSocketStream<Box<dyn Stream>>,
    /// Something was written that may not be sent yet.
    unsent: bool,
    /// Writing failed. Why, what's still to be read may say.
    broken: bool,
    /// Text messages that were written.
    texts: u64,
    /// Those that went out before the last ping, and before the last one
    /// that got its pong.
    before_ping: u64,
    heard: u64,
    /// When the last ping was due.
    pinged: Instant,
    ping: Ping,
    /// Rings when the next ping is due, or its pong late.
    timer: Pin<Box<Sleep>>,
}

/// How it stands with the last ping.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Ping {
    Due,
    Sent,
    Answered,
}

impl std::fmt::Debug for Socket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Socket")
            .field("broken", &self.broken)
            .field("ping", &self.ping)
            .finish_non_exhaustive()
    }
}

impl Socket {
    /// `longest` is the most bytes a message of the relay may have.
    pub(super) async fn connect(
        relay: &RelayAddress,
        path: &str,
        end: &str,
        headers: &[(&'static str, String)],
        longest: usize,
    ) -> Result<Self, LinkError> {
        let inner = timeout(CONNECT_WITHIN, dial(relay, path, end, headers, longest)).await;
        let inner = inner.map_err(|_late| unreachable("no answer within 10 seconds"))??;
        let now = Instant::now();
        Ok(Self {
            inner,
            unsent: false,
            broken: false,
            texts: 0,
            before_ping: 0,
            heard: 0,
            pinged: now,
            ping: Ping::Answered,
            timer: Box::pin(sleep_until(now + PING_EVERY)),
        })
    }

    /// How many text messages reached the relay's end of the socket: a pong
    /// came for a ping that went out after them.
    pub(super) fn heard(&self) -> u64 {
        self.heard
    }

    /// The next message with something in it, or the pong of the last ping.
    /// Meanwhile it sends what `outgoing` gives, and pings. Dropped before
    /// it's ready, it loses nothing.
    pub(super) async fn next(
        &mut self,
        mut outgoing: impl FnMut(&mut Context<'_>) -> Option<Message>,
    ) -> Result<Message, LinkError> {
        poll_fn(|cx| {
            loop {
                self.write(cx, &mut outgoing);
                // Before the timer: a pong may have come while nobody asked.
                if let Poll::Ready(got) = self.read(cx) {
                    return Poll::Ready(got);
                }
                ready!(self.timer.as_mut().poll(cx));
                if self.ping != Ping::Answered {
                    return Poll::Ready(Err(LinkError::Silent));
                }
                self.ping = Ping::Due;
                self.pinged = Instant::now();
                self.timer.as_mut().reset(self.pinged + PONG_WITHIN);
            }
        })
        .await
    }

    /// Send the rest of what `outgoing` gives, close the socket, and wait
    /// for the relay to do so too: what's unread when a socket goes can take
    /// what was sent with it.
    pub(super) async fn leave(&mut self, mut outgoing: impl FnMut() -> Option<Message>) {
        let mut close = Some(Message::Close(None));
        let leave = poll_fn(|cx| {
            self.write(cx, &mut |_: &mut Context<'_>| {
                outgoing().or_else(|| close.take())
            });
            while !self.broken {
                if ready!(self.read(cx)).is_err() {
                    break;
                }
            }
            Poll::Ready(())
        });
        // A relay that doesn't answer keeps nobody.
        let _ = timeout(LEAVE_WITHIN, leave).await;
    }

    /// Write as much as there is and fits.
    fn write(
        &mut self,
        cx: &mut Context<'_>,
        outgoing: &mut impl FnMut(&mut Context<'_>) -> Option<Message>,
    ) {
        while !self.broken {
            match self.inner.poll_ready_unpin(cx) {
                Poll::Ready(Ok(())) => {}
                Poll::Ready(Err(_)) => self.broken = true,
                Poll::Pending => return,
            }
            let message = if self.ping == Ping::Due {
                self.ping = Ping::Sent;
                self.before_ping = self.texts;
                Message::Ping(tungstenite::Bytes::new())
            } else if let Some(message) = outgoing(cx) {
                self.texts += u64::from(message.is_text());
                message
            } else {
                break;
            };
            self.broken |= self.inner.start_send_unpin(message).is_err();
            self.unsent = true;
        }
        if self.unsent && !self.broken {
            match self.inner.poll_flush_unpin(cx) {
                Poll::Ready(Ok(())) => self.unsent = false,
                Poll::Ready(Err(_)) => self.broken = true,
                Poll::Pending => {}
            }
        }
    }

    fn read(&mut self, cx: &mut Context<'_>) -> Poll<Result<Message, LinkError>> {
        loop {
            let Some(got) = ready!(self.inner.poll_next_unpin(cx)) else {
                return Poll::Ready(Err(LinkError::Lost));
            };
            return Poll::Ready(match got {
                Ok(Message::Pong(pong)) => {
                    if self.ping != Ping::Sent {
                        continue;
                    }
                    self.ping = Ping::Answered;
                    self.heard = self.before_ping;
                    self.timer.as_mut().reset(self.pinged + PING_EVERY);
                    Ok(Message::Pong(pong))
                }
                // Its pong goes out by itself.
                Ok(Message::Ping(_) | Message::Frame(_)) => continue,
                Ok(Message::Close(frame)) => {
                    let why = frame.and_then(|frame| Why::of(frame.code.into()));
                    Err(why.map_or(LinkError::Lost, LinkError::Closed))
                }
                Ok(message) => Ok(message),
                Err(why) => Err(ended(&why)),
            });
        }
    }
}

/// What it means that reading failed.
fn ended(why: &tungstenite::Error) -> LinkError {
    use tungstenite::Error;
    use tungstenite::error::ProtocolError::ResetWithoutClosingHandshake;
    match why {
        Error::Protocol(ResetWithoutClosingHandshake) => LinkError::Lost,
        Error::Capacity(_) | Error::Protocol(_) | Error::Utf8(_) => LinkError::Nonsense,
        _ => LinkError::Lost,
    }
}

fn unreachable(why: impl Into<Box<dyn std::error::Error>>) -> LinkError {
    LinkError::Unreachable(why.into().to_string())
}

async fn dial(
    relay: &RelayAddress,
    path: &str,
    end: &str,
    headers: &[(&'static str, String)],
    longest: usize,
) -> Result<WebSocketStream<Box<dyn Stream>>, LinkError> {
    let request = request(relay, path, end, headers).map_err(unreachable)?;
    let tcp = TcpStream::connect((relay.host(), relay.port())).await;
    let tcp = tcp.map_err(unreachable)?;
    tcp.set_nodelay(true).map_err(unreachable)?;
    // Bytes that name a door or a pass go over TLS, but on this Mac.
    let stream: Box<dyn Stream> = if relay.is_here() {
        Box::new(tcp)
    } else {
        let config = outer_tls().map_err(unreachable)?;
        Box::new(over_tls(relay, tcp, config).await?)
    };
    let config = WebSocketConfig::default()
        .max_message_size(Some(longest))
        .max_frame_size(Some(longest));
    let opened = client_async_with_config(request, stream, Some(config)).await;
    let (socket, _) = opened.map_err(|why| match why {
        tungstenite::Error::Http(answer) => {
            let status = answer.status().as_u16();
            Refusal::of(status).map_or(LinkError::NoRelay(status), LinkError::Refused)
        }
        why => unreachable(why),
    })?;
    Ok(socket)
}

fn request(
    relay: &RelayAddress,
    path: &str,
    end: &str,
    headers: &[(&'static str, String)],
) -> Result<Request<()>, tungstenite::Error> {
    let scheme = if relay.is_here() { "ws" } else { "wss" };
    let mut request = format!("{scheme}://{relay}{path}").into_client_request()?;
    let all = request.headers_mut();
    all.insert(USER_AGENT, HeaderValue::from_str(end)?);
    for (name, value) in headers {
        let mut value = HeaderValue::from_str(value)?;
        value.set_sensitive(true);
        all.insert(*name, value);
    }
    Ok(request)
}

/// TLS with whoever shows a certificate for the relay's name, which `config`
/// checks.
async fn over_tls(
    relay: &RelayAddress,
    tcp: TcpStream,
    config: ClientConfig,
) -> Result<TlsStream<TcpStream>, LinkError> {
    let name = ServerName::try_from(relay.host().to_string()).map_err(unreachable)?;
    let connected = TlsConnector::from(Arc::new(config)).connect(name, tcp);
    connected.await.map_err(unreachable)
}

/// Ordinary TLS to the relay, checked against the system's roots.
fn outer_tls() -> Result<ClientConfig, rustls::Error> {
    let config = ClientConfig::builder_with_provider(Arc::new(default_provider()))
        .with_safe_default_protocol_versions()?
        .with_platform_verifier()?
        .with_no_client_auth();
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_testkit::certificate::SelfSigned;
    use rustls::ServerConfig;
    use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
    use rustls_platform_verifier::Verifier;
    use tokio::net::TcpListener;
    use tokio_rustls::TlsAcceptor;

    /// Connect to `relay`, where a server shows a certificate for `host`.
    /// The system would trust it, so that its name alone is in question.
    async fn shown_one_for(host: &str, relay: &str) -> Result<(), LinkError> {
        let SelfSigned { der, pkcs8 } = SelfSigned::of(host);
        let shown = CertificateDer::from(der);
        let provider = Arc::new(default_provider());
        let trusts = Verifier::new_with_extra_roots([shown.clone()], Arc::clone(&provider));
        let phone = ClientConfig::builder_with_provider(Arc::clone(&provider))
            .with_safe_default_protocol_versions()
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(trusts.unwrap()))
            .with_no_client_auth();
        let server = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![shown], PrivatePkcs8KeyDer::from(pkcs8).into())
            .unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let tcp = TcpStream::connect(listener.local_addr().unwrap()).await;
        let relay = relay.parse().unwrap();
        let (connected, _) = tokio::join!(over_tls(&relay, tcp.unwrap(), phone), async {
            let (stream, _) = listener.accept().await.unwrap();
            TlsAcceptor::from(Arc::new(server)).accept(stream).await
        });
        connected.map(drop)
    }

    #[tokio::test]
    async fn refuses_a_relays_certificate_for_another_name() {
        for relay in ["relay.example", "relay.example:8787"] {
            assert_eq!(shown_one_for("relay.example", relay).await, Ok(()));
        }
        for other in ["other.example", "example", "a.relay.example", "127.0.0.1"] {
            let refused = shown_one_for(other, "relay.example").await;
            let Err(LinkError::Unreachable(why)) = refused else {
                panic!("it took one for {other}: {refused:?}");
            };
            assert!(why.contains("NotValidForName"), "{why}");
        }
    }
}
