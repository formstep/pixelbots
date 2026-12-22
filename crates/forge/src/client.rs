//! A connection to forged: say hello, make calls, receive notifications.
//!
//! Calls can run concurrently; each waits for the response with its id.
//! Notifications (events and model deltas) arrive on a separate channel.

use forge_proto::{
    HelloParams, HelloResult, Incoming, MIN_PROTOCOL_VERSION, Notification, PROTOCOL_VERSION,
    Request, Response, RpcError, code, decode, encode, method,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::net::unix::OwnedWriteHalf;
use tokio::sync::{mpsc, oneshot};

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("can't reach forged: {0}")]
    Io(#[from] std::io::Error),
    /// forged's own words, once: not also as a source, which error
    /// chains would print again.
    #[error(transparent)]
    Rpc(#[from] RpcError),
    #[error("forged closed the connection")]
    Closed,
    #[error("forged sent something unexpected: {0}")]
    Decode(String),
}

impl ClientError {
    /// Whether forged runs but speaks no protocol this build does: one of
    /// the two was upgraded, or went back, without the other.
    pub fn is_another_version(&self) -> bool {
        matches!(self, Self::Rpc(refused) if refused.code == code::VERSION_MISMATCH)
    }
}

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Response>>>>;

#[derive(Debug)]
pub struct Client {
    writer: tokio::sync::Mutex<OwnedWriteHalf>,
    pending: Pending,
    next_id: AtomicU64,
    notifications: Option<mpsc::UnboundedReceiver<Notification>>,
    pub daemon: HelloResult,
}

impl Client {
    /// Connect to the socket and say hello.
    pub async fn connect(socket: &Path) -> Result<Self, ClientError> {
        let stream = UnixStream::connect(socket).await?;
        let (read, write) = stream.into_split();
        let pending: Pending = Arc::default();
        let (notify, notifications) = mpsc::unbounded_channel();
        // Ends when forged closes the socket; pending calls then fail as Closed.
        tokio::spawn(read_loop(
            BufReader::new(read),
            Arc::clone(&pending),
            notify,
        ));

        let mut client = Self {
            writer: tokio::sync::Mutex::new(write),
            pending,
            next_id: AtomicU64::new(1),
            notifications: Some(notifications),
            daemon: HelloResult {
                daemon_version: String::new(),
                protocol: 0,
                min_protocol: 0,
            },
        };
        client.daemon = client.hello().await?;
        Ok(client)
    }

    /// Say hello in this build's protocol, or the oldest it speaks to a
    /// forged that refuses it as too new. One that refuses both is
    /// answered with what it said of the first.
    async fn hello(&self) -> Result<HelloResult, ClientError> {
        match self.hello_in(PROTOCOL_VERSION).await {
            Err(ClientError::Rpc(refused)) if refused.code == code::VERSION_MISMATCH => self
                .hello_in(MIN_PROTOCOL_VERSION)
                .await
                .map_err(|_also_refused| ClientError::Rpc(refused)),
            answered => answered,
        }
    }

    async fn hello_in(&self, protocol: u32) -> Result<HelloResult, ClientError> {
        let hello = HelloParams {
            client: concat!("forge ", env!("CARGO_PKG_VERSION")).into(),
            protocol,
            session: None,
        };
        self.call(method::HELLO, hello).await
    }

    /// Take the notification stream; there is only one per connection.
    pub fn notifications(&mut self) -> mpsc::UnboundedReceiver<Notification> {
        self.notifications
            .take()
            .expect("notifications are taken once per connection")
    }

    pub async fn call<P: Serialize, R: DeserializeOwned>(
        &self,
        method: &str,
        params: P,
    ) -> Result<R, ClientError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (reply, response) = oneshot::channel();
        self.pending
            .lock()
            .expect("pending calls lock poisoned")
            .insert(id, reply);
        let line = encode(&Request::new(id, method, params));
        self.writer.lock().await.write_all(line.as_bytes()).await?;

        let response = response.await.map_err(|_closed| ClientError::Closed)?;
        if let Some(e) = response.error {
            return Err(ClientError::Rpc(e));
        }
        let value = response.result.unwrap_or_default();
        serde_json::from_value(value).map_err(|e| ClientError::Decode(e.to_string()))
    }
}

async fn read_loop(
    mut reader: BufReader<tokio::net::unix::OwnedReadHalf>,
    pending: Pending,
    notify: mpsc::UnboundedSender<Notification>,
) {
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line).await {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        match decode(&line) {
            Ok(Incoming::Response(r)) => {
                let waiting = r.id.and_then(|id| {
                    pending
                        .lock()
                        .expect("pending calls lock poisoned")
                        .remove(&id)
                });
                if let Some(reply) = waiting {
                    // The caller may have stopped waiting; that's fine.
                    let _ = reply.send(r);
                }
            }
            Ok(Incoming::Notification(n)) => {
                let _ = notify.send(n);
            }
            Ok(Incoming::Request(_)) | Err(_) => {}
        }
    }
    // Dropping the senders wakes every pending call with `Closed`.
    pending.lock().expect("pending calls lock poisoned").clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::UnixListener;

    /// Connect to a forged that speaks only protocol `speaks`; the
    /// protocols it was asked for, with what came of it.
    async fn connected_to(speaks: u32) -> (Vec<u64>, Result<Client, ClientError>) {
        let dir = tempfile::tempdir().expect("a folder");
        let socket = dir.path().join("forged.sock");
        let listener = UnixListener::bind(&socket).expect("bound");
        let served = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("a client");
            let (read, mut write) = stream.into_split();
            let mut lines = BufReader::new(read).lines();
            let mut asked = Vec::new();
            while let Some(line) = lines.next_line().await.expect("a line") {
                let call: Request = serde_json::from_str(&line).expect("a request");
                let protocol = call.params["protocol"].as_u64().expect("a version");
                asked.push(protocol);
                let answer = if protocol == u64::from(speaks) {
                    let hello = HelloResult {
                        daemon_version: "test".into(),
                        protocol: speaks,
                        min_protocol: speaks,
                    };
                    Response::ok(call.id, hello)
                } else {
                    let why = format!("protocol {protocol} isn't supported");
                    Response::err(Some(call.id), RpcError::new(code::VERSION_MISMATCH, why))
                };
                let sent = write.write_all(encode(&answer).as_bytes()).await;
                sent.expect("written");
            }
            asked
        });
        let mut connected = Client::connect(&socket).await;
        // Its answers end with the connection.
        let daemon = connected.as_ref().map(|c| c.daemon.clone()).ok();
        if let Ok(client) = &mut connected {
            client.writer.get_mut().shutdown().await.expect("closed");
        }
        assert!(daemon.is_none_or(|d| d.protocol == speaks));
        (served.await.expect("served"), connected)
    }

    /// The bots' own Forge may run a forged of before this build.
    #[tokio::test]
    async fn a_forged_one_protocol_back_is_spoken_to_in_its_own() {
        let (asked, connected) = connected_to(MIN_PROTOCOL_VERSION).await;
        assert_eq!(
            asked,
            [PROTOCOL_VERSION, MIN_PROTOCOL_VERSION].map(u64::from)
        );
        connected.expect("connected");
        let (asked, connected) = connected_to(PROTOCOL_VERSION).await;
        assert_eq!(asked, [u64::from(PROTOCOL_VERSION)], "asked once");
        connected.expect("connected");
    }

    #[tokio::test]
    async fn a_forged_too_old_or_new_refuses_with_its_own_words() {
        let (_, connected) = connected_to(MIN_PROTOCOL_VERSION - 1).await;
        let refused = connected.expect_err("refused");
        let first = format!("protocol {PROTOCOL_VERSION} isn't supported");
        assert_eq!(refused.to_string(), first);
    }

    #[test]
    fn forgeds_refusal_is_said_once() {
        let e = anyhow::Error::from(ClientError::Rpc(RpcError::new(1, "no such run")));
        assert_eq!(format!("{e:#}"), "no such run");
    }
}
