//! A forged for the commands' tests: it says hello, answers each call as a
//! test says, and keeps the calls it got. It knows nothing of factories.

use forge::Client;
use forge_proto::{PROTOCOL_VERSION, Request, Response, encode, method};
use serde::Serialize;
use serde_json::json;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;
use tokio::task::JoinHandle;

pub struct FakeForged {
    served: JoinHandle<Vec<Request>>,
    /// Holds the socket.
    _dir: tempfile::TempDir,
}

/// A client connected to a the background service that writes what `answer` returns for
/// each call after hello: its response, then any notifications.
pub async fn start(answer: impl Fn(&Request) -> String + Send + 'static) -> (Client, FakeForged) {
    let dir = tempfile::tempdir().expect("a folder");
    let socket = dir.path().join("forged.sock");
    let listener = UnixListener::bind(&socket).expect("bound");
    let served = tokio::spawn(serve(listener, answer));
    let client = Client::connect(&socket).await.expect("connected");
    (client, FakeForged { served, _dir: dir })
}

/// The response to `call`, as a line.
pub fn ok(call: &Request, result: impl Serialize) -> String {
    encode(&Response::ok(call.id, result))
}

impl FakeForged {
    /// The calls it got, in order, once the client is dropped.
    pub async fn calls(self) -> Vec<Request> {
        self.served.await.expect("served")
    }
}

async fn serve(listener: UnixListener, answer: impl Fn(&Request) -> String + Send) -> Vec<Request> {
    let (stream, _) = listener.accept().await.expect("a client");
    let (read, mut write) = stream.into_split();
    let mut lines = BufReader::new(read).lines();
    let mut calls = Vec::new();
    while let Some(line) = lines.next_line().await.expect("a line") {
        let call: Request = serde_json::from_str(&line).expect("a request");
        let out = if call.method == method::HELLO {
            let hello = json!({ "daemon_version": "test", "protocol": PROTOCOL_VERSION,
                "min_protocol": PROTOCOL_VERSION });
            ok(&call, hello)
        } else {
            answer(&call)
        };
        write.write_all(out.as_bytes()).await.expect("written");
        calls.push(call);
    }
    calls
}
