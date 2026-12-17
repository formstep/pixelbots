//! Servers that don't stop talking.

use crate::server::{LIMIT, call, docs, read, supervisor, works};
use forge_mcp::{Remote, RemoteAuth, Transport};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncWriteExt, BufReader};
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
    let supervisor = supervisor(LIMIT);
    let transport = Transport::Http(Remote {
        url,
        auth: RemoteAuth::None,
    });
    // Whether it's hung up on first or answers first is up to it.
    let _ = call(&supervisor, &docs(None), &transport, LIMIT).await;
    let hung_up = tokio::time::timeout(LIMIT * 2, hung_up.notified()).await;
    hung_up.expect("it's hung up on");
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
