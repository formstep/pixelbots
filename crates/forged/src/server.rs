//! The Unix socket (spec §14.2, §16.7): only your user may connect, every
//! client says hello first, and subscribers get stored events in order plus
//! live model output.

use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::rpc::{self, Failure};
use anyhow::Context;
use forge_core::descriptors::{polled, unshared};
use forge_proto::{
    EventRecord, HelloParams, HelloResult, Incoming, MIN_PROTOCOL_VERSION, Notification,
    PROTOCOL_VERSION, Request, Response, RpcError, RunDelta, SubscribeParams, SubscribeResult,
    code, decode, encode, method, notify,
};
use forge_store::events;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{broadcast, mpsc, watch};
use tokio::task::JoinSet;

/// The longest request line accepted.
const MAX_LINE: u64 = 4 * 1024 * 1024;
/// Events sent per read of the log while a subscriber catches up.
const REPLAY_BATCH: u32 = 500;
/// How many events and deltas a subscriber may be sent ahead of what it
/// has read.
const AHEAD: usize = 1024;

/// Bind the socket. The daemon lock is held, so an existing socket file is
/// left over from a daemon that died and can go.
pub fn bind(path: &Path) -> anyhow::Result<UnixListener> {
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e).context("can't remove the old socket"),
    }
    let listener = unshared(|| UnixListener::bind(path))
        .with_context(|| format!("can't listen on {}", path.display()))?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

pub async fn serve(daemon: Arc<Daemon>, listener: UnixListener) {
    let me = nix::unistd::geteuid().as_raw();
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            accepted = polled(|cx| listener.poll_accept(cx)) => match accepted {
                Ok((stream, _)) => match stream.peer_cred() {
                    Ok(cred) if cred.uid() == me => {
                        connections.spawn(Connection::new(Arc::clone(&daemon)).run(stream));
                    }
                    Ok(cred) => tracing::warn!(uid = cred.uid(), "refused a connection from another user"),
                    Err(e) => tracing::warn!(error = %e, "refused a connection without credentials"),
                },
                Err(e) => {
                    tracing::error!(error = %e, "accept failed");
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
            },
            Some(_) = connections.join_next() => {}
        }
    }
}

struct Connection {
    daemon: Arc<Daemon>,
    hello: bool,
    /// A bot's session: its token. Such a connection calls `tool.*` and
    /// nothing else.
    session: Option<String>,
    /// Subscriptions; aborted when the connection ends.
    subscriptions: JoinSet<()>,
}

impl Connection {
    fn new(daemon: Arc<Daemon>) -> Self {
        Self {
            daemon,
            hello: false,
            session: None,
            subscriptions: JoinSet::new(),
        }
    }

    async fn run(mut self, stream: UnixStream) {
        let (read, mut write) = stream.into_split();
        let (out, mut outbox) = mpsc::unbounded_channel::<String>();
        // What subscriptions send waits here for the client to read, and
        // they wait with it: a client that stops reading is sent no more.
        let (notes, mut ahead) = mpsc::channel::<String>(AHEAD);
        let writer = tokio::spawn(async move {
            loop {
                // An answer first: one asked for after a subscription
                // began comes before the events that waited meanwhile.
                let line = tokio::select! {
                    biased;
                    line = outbox.recv() => line,
                    Some(line) = ahead.recv() => Some(line),
                };
                let Some(line) = line else { break };
                if write.write_all(line.as_bytes()).await.is_err() {
                    break;
                }
            }
        });

        let mut reader = BufReader::new(read);
        let mut line = String::new();
        loop {
            line.clear();
            match (&mut reader).take(MAX_LINE + 1).read_line(&mut line).await {
                Ok(0) | Err(_) => break,
                Ok(_) if !line.ends_with('\n') => {
                    let too_big = RpcError::new(code::INVALID_REQUEST, "message too large");
                    send(&out, &Response::err(None, too_big));
                    break;
                }
                Ok(_) => {}
            }
            match decode(&line) {
                Ok(Incoming::Request(req)) => self.request(req, &out, &notes).await,
                // Clients don't send notifications or responses in this protocol.
                Ok(_) => {}
                Err(e) => {
                    send(&out, &Response::err(None, e));
                }
            }
        }
        self.subscriptions.abort_all();
        drop(out);
        let _ = writer.await;
    }

    /// Answer `req` on `out`; a subscription it begins sends on `notes`.
    async fn request(
        &mut self,
        req: Request,
        out: &mpsc::UnboundedSender<String>,
        notes: &mpsc::Sender<String>,
    ) {
        let reply = match req.method.as_str() {
            method::HELLO => self.hello(&req),
            _ if !self.hello => Err(RpcError::new(
                code::HELLO_REQUIRED,
                "say session.hello first",
            )),
            method::TOOL_LIST | method::TOOL_CALL => {
                let Some(token) = self.session.clone() else {
                    let only = "only a bot's session calls tools";
                    send(
                        out,
                        &respond(req.id, Err(RpcError::new(code::FORBIDDEN, only))),
                    );
                    return;
                };
                let daemon = Arc::clone(&self.daemon);
                let out = out.clone();
                tokio::spawn(async move {
                    let result = tools(&daemon, &token, &req.method, req.params).await;
                    send(&out, &respond(req.id, result.map_err(Failure::into_rpc)));
                });
                return;
            }
            _ if self.session.is_some() => Err(RpcError::new(
                code::FORBIDDEN,
                "a bot's session calls its tools and nothing else",
            )),
            method::SUBSCRIBE => match self.subscribe(&req, out, notes).await {
                // The subscription sent its own reply before its first event.
                Ok(()) => return,
                Err(e) => Err(e),
            },
            _ => {
                // Each request runs on its own task so a slow one never blocks
                // the connection; its response is sent when it's ready.
                let daemon = Arc::clone(&self.daemon);
                let out = out.clone();
                tokio::spawn(async move {
                    let result = rpc::handle(&daemon, &req.method, req.params).await;
                    send(&out, &respond(req.id, result.map_err(Failure::into_rpc)));
                });
                return;
            }
        };
        send(out, &respond(req.id, reply));
    }

    fn hello(&mut self, req: &Request) -> Result<serde_json::Value, RpcError> {
        let params: HelloParams = rpc::params(req.params.clone()).map_err(Failure::into_rpc)?;
        if !(MIN_PROTOCOL_VERSION..=PROTOCOL_VERSION).contains(&params.protocol) {
            let advice = if params.protocol < MIN_PROTOCOL_VERSION {
                "upgrade forge"
            } else {
                "forged is older than this forge; restart it with `forge daemon restart`"
            };
            return Err(RpcError::new(
                code::VERSION_MISMATCH,
                format!(
                    "protocol {} isn't supported (this forged speaks {MIN_PROTOCOL_VERSION} to {PROTOCOL_VERSION}); {advice}",
                    params.protocol
                ),
            ));
        }
        if let Some(token) = &params.session {
            if self.hello {
                return Err(RpcError::new(
                    code::FORBIDDEN,
                    "a session says hello once, before anything else",
                ));
            }
            if self.daemon.sessions.get(token).is_none() {
                return Err(RpcError::new(
                    code::FORBIDDEN,
                    "that isn't a session forged is running",
                ));
            }
        } else if self.session.is_some() {
            return Err(RpcError::new(
                code::FORBIDDEN,
                "a session says hello once, before anything else",
            ));
        }
        self.session.clone_from(&params.session);
        self.hello = true;
        tracing::debug!(client = %params.client, "client connected");
        Ok(serde_json::to_value(HelloResult {
            daemon_version: env!("CARGO_PKG_VERSION").into(),
            protocol: PROTOCOL_VERSION,
            min_protocol: MIN_PROTOCOL_VERSION,
        })
        .unwrap_or_default())
    }

    async fn subscribe(
        &mut self,
        req: &Request,
        out: &mpsc::UnboundedSender<String>,
        notes: &mpsc::Sender<String>,
    ) -> Result<(), RpcError> {
        let params: SubscribeParams = rpc::params(req.params.clone()).map_err(Failure::into_rpc)?;
        let host = rpc::host(&self.daemon, params.factory.as_deref()).map_err(Failure::into_rpc)?;
        // Subscribe to wake-ups before reading the log, so nothing written in
        // between is missed.
        let wake = host.seq.subscribe();
        let deltas = params.deltas.then(|| host.deltas.subscribe());
        let last_seq = host
            .store
            .read(events::last_seq)
            .await
            .map_err(|e| Failure::from(e).into_rpc())?;

        let result = SubscribeResult {
            factory: host.id.clone(),
            last_seq,
        };
        send(out, &Response::ok(req.id, result));
        self.subscriptions.spawn(forward(
            host,
            params.since_seq.unwrap_or(last_seq),
            wake,
            deltas,
            notes.clone(),
        ));
        Ok(())
    }
}

/// Send stored events after `cursor` in order, then live events and deltas,
/// until the client goes away. While the client doesn't read, no more
/// lines wait for it than `out` holds: the events after those stay in the
/// log until it reads, and the deltas meanwhile are skipped.
async fn forward(
    host: Arc<FactoryHost>,
    mut cursor: i64,
    mut wake: watch::Receiver<i64>,
    mut deltas: Option<broadcast::Receiver<RunDelta>>,
    out: mpsc::Sender<String>,
) {
    loop {
        loop {
            let after = cursor;
            let Ok(batch) = host
                .store
                .read(move |c| events::after(c, after, REPLAY_BATCH))
                .await
            else {
                return;
            };
            let caught_up = batch.len() < REPLAY_BATCH as usize;
            for e in batch {
                cursor = e.seq;
                let record = EventRecord {
                    seq: e.seq,
                    factory: host.id.clone(),
                    ts_ms: e.ts_ms,
                    kind: e.kind,
                    subject: e.subject,
                    data: e.data,
                };
                if !note(&out, &Notification::new(notify::EVENT, record)).await {
                    return;
                }
            }
            if caught_up {
                break;
            }
        }
        tokio::select! {
            changed = wake.changed() => if changed.is_err() { return },
            Some(delta) = next_delta(&mut deltas) => {
                if !note(&out, &Notification::new(notify::RUN_DELTA, delta)).await {
                    return;
                }
            },
        }
    }
}

/// The next delta, or never if this subscription doesn't want deltas.
async fn next_delta(deltas: &mut Option<broadcast::Receiver<RunDelta>>) -> Option<RunDelta> {
    let Some(rx) = deltas else {
        return std::future::pending().await;
    };
    loop {
        match rx.recv().await {
            Ok(d) => return Some(d),
            // A slow client skips deltas; the stored reply is complete anyway.
            Err(broadcast::error::RecvError::Lagged(_)) => {}
            Err(broadcast::error::RecvError::Closed) => return None,
        }
    }
}

/// A session's `tool.*` request.
async fn tools(
    daemon: &Daemon,
    token: &str,
    name: &str,
    params: serde_json::Value,
) -> Result<serde_json::Value, Failure> {
    let value = |v: Result<_, serde_json::Error>| {
        v.map_err(|e| Failure::new(code::INTERNAL, e.to_string()))
    };
    if name == method::TOOL_LIST {
        return value(serde_json::to_value(rpc::tools::list(daemon, token).await?));
    }
    let call = rpc::tools::call(daemon, token, rpc::params(params)?).await?;
    value(serde_json::to_value(call))
}

/// Queue a line for the client; false once the client has gone.
fn send(out: &mpsc::UnboundedSender<String>, msg: &impl serde::Serialize) -> bool {
    out.send(encode(msg)).is_ok()
}

/// Queue a subscription's line for the client, once it has read enough of
/// those before it; false once the client has gone.
async fn note(out: &mpsc::Sender<String>, msg: &Notification) -> bool {
    out.send(encode(msg)).await.is_ok()
}

fn respond(id: u64, result: Result<serde_json::Value, RpcError>) -> Response {
    match result {
        Ok(value) => Response::ok(id, value),
        Err(e) => Response::err(Some(id), e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon::DaemonConfig;

    /// A client that stops reading (a `forge` suspended with ctrl-z, or
    /// piped into a pager) is sent no more than a few events ahead: what it
    /// hasn't taken stays in the log, not in forged's memory, and it gets
    /// every one of them, in order, once it reads again.
    #[tokio::test]
    async fn a_subscriber_that_stops_reading_is_kept_only_a_few_events_ahead() {
        let home = tempfile::tempdir().expect("a home");
        let cfg = DaemonConfig {
            login_env: Some([("PATH".to_string(), "/usr/bin:/bin".to_string())].into()),
            ..DaemonConfig::in_dir(home.path().join("data"))
        };
        let daemon = Daemon::start(cfg).await.expect("forged starts");
        let factory = home.path().join("acme");
        forge_testkit::write_factory(&factory);
        let host = daemon
            .register("test-factory", &factory)
            .await
            .expect("registered");
        let logged = 3 * AHEAD;
        host.write(daemon.now_ms(), move |tx| {
            for n in 0..logged {
                tx.event("test.happened", "test", serde_json::json!({ "n": n }))?;
            }
            Ok(())
        })
        .await
        .expect("logged");
        let last = *host.seq.borrow();

        let (out, mut outbox) = mpsc::channel(AHEAD);
        let wake = host.seq.subscribe();
        let forwarding = tokio::spawn(forward(Arc::clone(&host), 0, wake, None, out));
        // Nobody reads: let the forwarder get as far as it will, and each
        // time give it a turn of the store, which it reads the log from.
        for _ in 0..logged {
            host.store.read(|_| Ok(())).await.expect("a turn");
            tokio::task::yield_now().await;
            assert!(outbox.len() <= AHEAD, "{} lines wait", outbox.len());
        }
        assert_eq!(outbox.len(), AHEAD, "as far ahead as it goes");

        let mut seen = 0;
        while seen < last {
            let line = outbox.recv().await.expect("the next event");
            let note: Notification = serde_json::from_str(&line).expect("a notification");
            let event: EventRecord = serde_json::from_value(note.params).expect("an event");
            assert_eq!(event.seq, seen + 1, "in order, none left out");
            seen = event.seq;
        }
        forwarding.abort();
    }
}
