//! A connection to forged: say hello, make calls, receive notifications.
//!
//! Calls can run concurrently; each waits for the response with its id.
//! Notifications (events and model deltas) arrive on a separate channel.

use forge_proto::{
    HelloParams, HelloResult, Incoming, Notification, PROTOCOL_VERSION, Request, Response,
    RpcError, decode, encode, method,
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
        client.daemon = client
            .call(
                method::HELLO,
                HelloParams {
                    client: concat!("forge ", env!("CARGO_PKG_VERSION")).into(),
                    protocol: PROTOCOL_VERSION,
                    session: None,
                },
            )
            .await?;
        Ok(client)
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

    #[test]
    fn forgeds_refusal_is_said_once() {
        let e = anyhow::Error::from(ClientError::Rpc(RpcError::new(1, "no such run")));
        assert_eq!(format!("{e:#}"), "no such run");
    }
}
