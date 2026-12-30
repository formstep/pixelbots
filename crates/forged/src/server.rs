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
use tokio::sync::{OwnedSemaphorePermit, Semaphore, broadcast, mpsc, watch};
use tokio::task::JoinSet;

/// The longest request line accepted.
const MAX_LINE: u64 = 4 * 1024 * 1024;
/// Events sent per read of the log while a subscriber catches up.
const REPLAY_BATCH: u32 = 500;
/// How many events and deltas a subscriber may be sent ahead of what it
/// has read.
const AHEAD: usize = 1024;
/// How many answers a connection may owe its client at once: requests it
/// has taken whose answers the client hasn't been written yet. At that
/// many, no more is read from the client until it takes one.
const OWED: usize = 256;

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
    /// The requests being answered. A client that goes away is still done
    /// what it asked for: the connection ends when they have. They stop
    /// with the connection when forged stops.
    requests: JoinSet<()>,
    /// A place for each answer the client may still be owed ([`OWED`]).
    owed: Arc<Semaphore>,
}

/// An answer on its way to the client. It holds its place among those the
/// connection may owe until it's written, or the client has gone.
struct Answer {
    line: String,
    place: OwnedSemaphorePermit,
}

/// Where a connection's answers are queued: never more than [`OWED`], as
/// each holds a place.
type Answers = mpsc::UnboundedSender<Answer>;

impl Connection {
    fn new(daemon: Arc<Daemon>) -> Self {
        Self {
            daemon,
            hello: false,
            session: None,
            subscriptions: JoinSet::new(),
            requests: JoinSet::new(),
            owed: Arc::new(Semaphore::new(OWED)),
        }
    }

    async fn run(mut self, stream: UnixStream) {
        let (read, mut write) = stream.into_split();
        let (out, mut outbox) = mpsc::unbounded_channel::<Answer>();
        // What subscriptions send waits here for the client to read, and
        // they wait with it: a client that stops reading is sent no more.
        let (notes, mut ahead) = mpsc::channel::<String>(AHEAD);
        let writer = tokio::spawn(async move {
            loop {
                // An answer first: one asked for after a subscription
                // began comes before the events that waited meanwhile.
                let (line, place) = tokio::select! {
                    biased;
                    answer = outbox.recv() => match answer {
                        Some(Answer { line, place }) => (line, Some(place)),
                        None => break,
                    },
                    Some(line) = ahead.recv() => (line, None),
                };
                if write.write_all(line.as_bytes()).await.is_err() {
                    break;
                }
                // The client has the answer: its place is free.
                drop(place);
            }
        });

        let mut reader = BufReader::new(read);
        let mut line = String::new();
        loop {
            // A client that doesn't take its answers is asked no more of:
            // what it sends waits in the socket, not in forged's memory.
            let Ok(place) = Arc::clone(&self.owed).acquire_owned().await else {
                break;
            };
            while self.requests.try_join_next().is_some() {}
            line.clear();
            match (&mut reader).take(MAX_LINE + 1).read_line(&mut line).await {
                Ok(0) | Err(_) => break,
                Ok(_) if !line.ends_with('\n') => {
                    let too_big = RpcError::new(code::INVALID_REQUEST, "message too large");
                    send(&out, place, &Response::err(None, too_big));
                    break;
                }
                Ok(_) => {}
            }
            match decode(&line) {
                Ok(Incoming::Request(req)) => self.request(req, place, &out, &notes).await,
                // Clients don't send notifications or responses in this protocol.
                Ok(_) => {}
                Err(e) => send(&out, place, &Response::err(None, e)),
            }
        }
        self.subscriptions.abort_all();
        while self.requests.join_next().await.is_some() {}
        drop(out);
        let _ = writer.await;
    }

    /// Answer `req` on `out`, in the place `place` among the answers owed;
    /// a subscription it begins sends on `notes`.
    async fn request(
        &mut self,
        req: Request,
        place: OwnedSemaphorePermit,
        out: &Answers,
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
                    let only = RpcError::new(code::FORBIDDEN, "only a bot's session calls tools");
                    send(out, place, &respond(req.id, Err(only)));
                    return;
                };
                let daemon = Arc::clone(&self.daemon);
                let out = out.clone();
                self.requests.spawn(async move {
                    let result = tools(&daemon, &token, &req.method, req.params).await;
                    send(
                        &out,
                        place,
                        &respond(req.id, result.map_err(Failure::into_rpc)),
                    );
                });
                return;
            }
            _ if self.session.is_some() => Err(RpcError::new(
                code::FORBIDDEN,
                "a bot's session calls its tools and nothing else",
            )),
            method::SUBSCRIBE => match Subscription::begin(&self.daemon, req.params).await {
                Ok(begun) => {
                    // Its answer is queued before its first event is.
                    send(out, place, &Response::ok(req.id, &begun.result));
                    self.subscriptions.spawn(forward(
                        begun.host,
                        begun.cursor,
                        begun.wake,
                        begun.deltas,
                        notes.clone(),
                    ));
                    return;
                }
                Err(e) => Err(e),
            },
            _ => {
                // Each request runs on its own task so a slow one never blocks
                // the connection; its response is sent when it's ready.
                let daemon = Arc::clone(&self.daemon);
                let out = out.clone();
                self.requests.spawn(async move {
                    let result = rpc::handle(&daemon, &req.method, req.params).await;
                    send(
                        &out,
                        place,
                        &respond(req.id, result.map_err(Failure::into_rpc)),
                    );
                });
                return;
            }
        };
        send(out, place, &respond(req.id, reply));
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
}

/// A subscription about to begin: its answer, and what [`forward`] sends
/// its events from. A phone's begins the same way, and is sent less
/// (`phone`).
pub(crate) struct Subscription {
    pub(crate) result: SubscribeResult,
    pub(crate) host: Arc<FactoryHost>,
    pub(crate) cursor: i64,
    pub(crate) wake: watch::Receiver<i64>,
    pub(crate) deltas: Option<broadcast::Receiver<RunDelta>>,
}

impl Subscription {
    /// What the subscription that `params` ask for begins with.
    pub(crate) async fn begin(
        daemon: &Daemon,
        params: serde_json::Value,
    ) -> Result<Self, RpcError> {
        let params: SubscribeParams = rpc::params(params).map_err(Failure::into_rpc)?;
        let host = rpc::host(daemon, params.factory.as_deref()).map_err(Failure::into_rpc)?;
        // Subscribe to wake-ups before reading the log, so nothing written in
        // between is missed.
        let wake = host.seq.subscribe();
        let deltas = params.deltas.then(|| host.deltas.subscribe());
        let last_seq = host
            .store
            .read(events::last_seq)
            .await
            .map_err(|e| Failure::from(e).into_rpc())?;

        Ok(Self {
            result: SubscribeResult {
                factory: host.id.clone(),
                last_seq,
            },
            host,
            cursor: params.since_seq.unwrap_or(last_seq),
            wake,
            deltas,
        })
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
pub(crate) async fn next_delta(
    deltas: &mut Option<broadcast::Receiver<RunDelta>>,
) -> Option<RunDelta> {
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

/// Queue an answer for the client, in its place among those owed. Once
/// the client has gone, nothing is queued and the place is free.
fn send(out: &Answers, place: OwnedSemaphorePermit, msg: &impl serde::Serialize) {
    let answer = Answer {
        line: encode(msg),
        place,
    };
    // Nobody is left to answer when this fails.
    let _gone = out.send(answer);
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
    use crate::testing::{forged, forged_with_factory};
    use std::collections::BTreeSet;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    fn hello() -> String {
        let params = HelloParams {
            client: "test".into(),
            protocol: PROTOCOL_VERSION,
            session: None,
        };
        encode(&Request::new(0, method::HELLO, params))
    }

    /// A client that asks and asks and reads no answer is asked no more
    /// of once forged owes it [`OWED`] answers: the rest of what it sends
    /// waits in the socket, not answered into forged's memory. When it
    /// reads, every answer comes.
    #[tokio::test]
    async fn a_client_that_takes_no_answers_is_owed_only_so_many() {
        const ASKED: usize = 3 * OWED;
        let (_home, daemon) = forged().await;
        let (client, served) = UnixStream::pair().expect("a socket");
        let connection = Connection::new(Arc::clone(&daemon));
        let owed = Arc::clone(&connection.owed);
        let serving = tokio::spawn(connection.run(served));
        let (answers, mut asks) = client.into_split();

        // Each asks for a method there isn't, by a long name: the answer
        // names it, so a few fill the socket both ways.
        let sent = Arc::new(AtomicUsize::new(0));
        let asking = tokio::spawn({
            let sent = Arc::clone(&sent);
            async move {
                asks.write_all(hello().as_bytes()).await.expect("hello");
                let nowhere = "x".repeat(8000);
                for id in 1..=ASKED {
                    let ask = encode(&Request::new(id as u64, nowhere.as_str(), ()));
                    asks.write_all(ask.as_bytes()).await.expect("asked");
                    sent.fetch_add(1, Ordering::SeqCst);
                }
                asks
            }
        });
        let all_taken = || sent.load(Ordering::SeqCst) == ASKED;
        tokio::time::timeout(Duration::from_secs(30), async {
            while owed.available_permits() > 0 {
                assert!(!all_taken(), "every request was taken, and no answer read");
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("forged stops taking requests");
        for _ in 0..1000 {
            tokio::task::yield_now().await;
            assert!(!all_taken(), "the rest wait in the socket");
        }

        let mut answers = BufReader::new(answers).lines();
        let mut answered = BTreeSet::new();
        while answered.len() <= ASKED {
            let line = answers.next_line().await.expect("read").expect("an answer");
            let answer: Response = serde_json::from_str(&line).expect("a response");
            answered.insert(answer.id.expect("its request's id"));
        }
        assert_eq!(answered, (0..=ASKED as u64).collect::<BTreeSet<_>>());
        drop(asking.await.expect("all asked"));
        serving.await.expect("the connection ends");
    }

    /// A client that asks a bot and goes away without waiting for the
    /// answer has asked it: the connection ends once what it asked for is
    /// done, so the run it started is driven, not left queued until forged
    /// starts again.
    #[tokio::test]
    async fn what_a_client_asked_for_is_done_though_it_left() {
        let (_home, daemon, host) = forged_with_factory().await;
        let (mut client, served) = UnixStream::pair().expect("a socket");
        let serving = tokio::spawn(Connection::new(Arc::clone(&daemon)).run(served));
        let post = forge_proto::PostParams {
            factory: None,
            channel: "all".into(),
            text: "@developer ship it".into(),
        };
        let asked = hello() + &encode(&Request::new(1, method::CHANNEL_POST, post));
        client.write_all(asked.as_bytes()).await.expect("asked");
        drop(client);
        serving.await.expect("the connection ends");

        // There's no `claude` here: a run that's driven fails for it.
        let mut wake = host.seq.subscribe();
        let driven = async {
            loop {
                let run = host.store.read(|c| forge_store::runs::by_number(c, 1));
                if let Some(run) = run.await.expect("read")
                    && run.status != forge_core::run::RunStatus::Queued
                {
                    return run.status;
                }
                wake.changed().await.expect("the store is open");
            }
        };
        let status = tokio::time::timeout(Duration::from_secs(10), driven).await;
        assert_eq!(status, Ok(forge_core::run::RunStatus::Failed));
    }

    /// A request still being answered when its connection is given up, as
    /// every connection is when forged stops, stops with it: nothing is
    /// left answering nobody.
    #[tokio::test]
    async fn a_request_being_answered_stops_with_its_connection() {
        use crate::sessions::{Link, SessionCall};
        let (_home, daemon) = forged().await;
        let (calls, mut called) = mpsc::unbounded_channel();
        let run_id = "r1".to_string();
        let session = daemon
            .sessions
            .open(Link { run_id, calls })
            .expect("a session");
        let (mut client, served) = UnixStream::pair().expect("a socket");
        let serving = tokio::spawn(Connection::new(Arc::clone(&daemon)).run(served));
        let hello = HelloParams {
            client: "test".into(),
            protocol: PROTOCOL_VERSION,
            session: Some(session.token.clone()),
        };
        let asked = encode(&Request::new(0, method::HELLO, hello))
            + &encode(&Request::new(1, method::TOOL_LIST, ()));
        client.write_all(asked.as_bytes()).await.expect("asked");
        // Its run has the request, and doesn't answer.
        let Some(SessionCall::List { mut reply }) = called.recv().await else {
            panic!("the session's request reaches its run");
        };

        serving.abort();
        tokio::time::timeout(Duration::from_secs(10), reply.closed())
            .await
            .expect("nobody waits for the answer");
    }

    /// A client that stops reading (a `forge` suspended with ctrl-z, or
    /// piped into a pager) is sent no more than a few events ahead: what it
    /// hasn't taken stays in the log, not in forged's memory, and it gets
    /// every one of them, in order, once it reads again.
    #[tokio::test]
    async fn a_subscriber_that_stops_reading_is_kept_only_a_few_events_ahead() {
        let (_home, daemon, host) = forged_with_factory().await;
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
