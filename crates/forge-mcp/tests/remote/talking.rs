//! Servers that don't stop talking.

use crate::server::{LIMIT, call, docs, read, supervisor, works};
use forge_mcp::{Remote, RemoteAuth, Transport};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;

/// A server that asks whether Forge is there without end, and takes no
/// answer: it's hung up on, where each answer would be kept for it.
#[tokio::test(flavor = "multi_thread")]
async fn a_server_that_asks_without_end_is_hung_up_on() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let url = format!("http://{}/mcp", listener.local_addr().expect("its address"));
    let hung_up = Arc::new(Notify::new());
    let told = Arc::clone(&hung_up);
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(asks(BufReader::new(stream), Arc::clone(&told)));
        }
    });
    // It asks only once it's started: one that a busy Mac starts too late
    // is given up, and never asks.
    let supervisor = supervisor(LIMIT * 6);
    let transport = Transport::Http(Remote {
        url,
        auth: RemoteAuth::None,
    });
    // Whether it's hung up on first or answers first is up to it.
    let called = call(&supervisor, &docs(None), &transport, LIMIT).await;
    let hung_up = tokio::time::timeout(LIMIT * 2, hung_up.notified()).await;
    assert!(hung_up.is_ok(), "never hung up on; the call: {called:?}");
    supervisor.stop_all().await;
}

/// Answer one request of a client: on an event stream, ask for pings until
/// `hung_up`; take an answer and never say so; and the rest as a server does.
async fn asks(mut stream: BufReader<TcpStream>, hung_up: Arc<Notify>) {
    let Some(mut got) = read(&mut stream).await else {
        return;
    };
    let stream = stream.get_mut();
    if got.method == "GET" {
        let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n";
        let _ = stream.write_all(head.as_bytes()).await;
        for id in 0.. {
            let ping = json!({ "jsonrpc": "2.0", "id": id, "method": "ping" });
            let event = format!("data: {ping}\n\n");
            if stream.write_all(event.as_bytes()).await.is_err() {
                return hung_up.notify_one();
            }
        }
    }
    let mut message: Value = serde_json::from_str(&got.body).unwrap_or_default();
    if message.get("result").is_some() {
        std::future::pending::<()>().await;
    }
    if message["method"] == "initialize" {
        // The last version with an event stream of its own.
        message["params"]["protocolVersion"] = json!("2025-06-18");
        got.body = message.to_string();
    }
    let _ = stream.write_all(works(&got).as_bytes()).await;
}

/// A server that opens an event stream for each answer of Forge's and
/// leaves it open: Forge keeps none, where each would be a connection, and
/// forged has only so many.
#[tokio::test(flavor = "multi_thread")]
async fn a_stream_opened_for_an_answer_isnt_kept() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let url = format!("http://{}/mcp", listener.local_addr().expect("its address"));
    let held = Arc::new(Held::default());
    let serving = Arc::clone(&held);
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(holds(BufReader::new(stream), Arc::clone(&serving)));
        }
    });
    let supervisor = supervisor(LIMIT);
    let transport = Transport::Http(Remote {
        url,
        auth: RemoteAuth::None,
    });
    let called = call(&supervisor, &docs(None), &transport, LIMIT).await;
    called.expect("an answer");
    let asked = tokio::time::timeout(LIMIT, held.asked.notified()).await;
    asked.expect("every ping is answered");
    let most = held.most.load(Ordering::SeqCst);
    assert!(most < PINGS / 4, "{most} connections open at once");
    supervisor.stop_all().await;
}

/// How often the server of [`holds`] asks: enough to see connections pile
/// up, and few enough to let them.
const PINGS: usize = 100;

/// The connections a server holds open for answers it got.
#[derive(Default)]
struct Held {
    open: AtomicUsize,
    most: AtomicUsize,
    taken: Notify,
    /// Told once every ping has had its answer.
    asked: Notify,
}

/// Answer one request of a client: on an event stream, [`PINGS`] pings, one
/// after the other's answer; an event stream held open for each answer; and
/// the rest as a server does.
async fn holds(mut stream: BufReader<TcpStream>, held: Arc<Held>) {
    let Some(mut got) = read(&mut stream).await else {
        return;
    };
    let stream = stream.get_mut();
    let events = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n";
    if got.method == "GET" {
        let _ = stream.write_all(events.as_bytes()).await;
        for id in 0..PINGS {
            let ping = json!({ "jsonrpc": "2.0", "id": id, "method": "ping" });
            let _ = stream
                .write_all(format!("data: {ping}\n\n").as_bytes())
                .await;
            held.taken.notified().await;
        }
        held.asked.notify_one();
        return std::future::pending().await;
    }
    let mut message: Value = serde_json::from_str(&got.body).unwrap_or_default();
    if message.get("result").is_some() {
        let open = held.open.fetch_add(1, Ordering::SeqCst) + 1;
        held.most.fetch_max(open, Ordering::SeqCst);
        let _ = stream.write_all(events.as_bytes()).await;
        held.taken.notify_one();
        let _ = stream.read(&mut [0]).await; // until Forge lets it go
        held.open.fetch_sub(1, Ordering::SeqCst);
        return;
    }
    if message["method"] == "initialize" {
        // The last version with an event stream of its own.
        message["params"]["protocolVersion"] = json!("2025-06-18");
        got.body = message.to_string();
    }
    let _ = stream.write_all(works(&got).as_bytes()).await;
}

/// A server that answers a call never, and whose event stream never rests:
/// it's stopped all the same, and the call with it.
#[tokio::test(flavor = "multi_thread")]
async fn a_server_that_keeps_talking_doesnt_hold_up_a_stop() {
    let listener = TcpListener::bind("127.0.0.1:0").await;
    let listener = listener.expect("a port");
    let url = format!("http://{}/mcp", listener.local_addr().expect("its address"));
    let called = Arc::new(Notify::new());
    let told = Arc::clone(&called);
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(talk(BufReader::new(stream), Arc::clone(&told)));
        }
    });
    let supervisor = supervisor(LIMIT);
    let transport = Transport::Http(Remote {
        url,
        auth: RemoteAuth::None,
    });
    let calling = {
        let supervisor = Arc::clone(&supervisor);
        tokio::spawn(async move { call(&supervisor, &docs(None), &transport, LIMIT * 60).await })
    };
    called.notified().await;
    let stopping = supervisor.stop_server("acme", "docs");
    let stopped = tokio::time::timeout(LIMIT * 2, stopping).await;
    stopped.expect("the stop returns");
    let ended = tokio::time::timeout(LIMIT, calling).await;
    let ended = ended.expect("the call ends").expect("joined");
    ended.expect_err("the call was dropped");
}

/// Answer one request of a client: an event stream with an event every few
/// milliseconds; nothing for a call, which `called` is told of; and the rest
/// as a server does.
async fn talk(mut stream: BufReader<TcpStream>, called: Arc<Notify>) {
    let Some(mut got) = read(&mut stream).await else {
        return;
    };
    let stream = stream.get_mut();
    if got.method == "GET" {
        let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n";
        let _ = stream.write_all(head.as_bytes()).await;
        let changed = r#"{"jsonrpc":"2.0","method":"notifications/tools/list_changed"}"#;
        let event = format!("data: {changed}\n\n");
        while stream.write_all(event.as_bytes()).await.is_ok() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        return;
    }
    let mut message: Value = serde_json::from_str(&got.body).unwrap_or_default();
    if message["method"] == "tools/call" {
        called.notify_one();
        std::future::pending::<()>().await;
    }
    if message["method"] == "initialize" {
        // The last version with an event stream of its own.
        message["params"]["protocolVersion"] = json!("2025-06-18");
        got.body = message.to_string();
    }
    let _ = stream.write_all(works(&got).as_bytes()).await;
}
