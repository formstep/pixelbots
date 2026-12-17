//! A server on this Mac that answers as its test says, and how Forge uses it.

use forge_mcp::{Instance, Limits, McpError, Remote, RemoteAuth, Supervisor, Transport};
use serde_json::{Map, Value, json};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

pub const LIMIT: Duration = Duration::from_secs(10);

/// A request a server got.
#[derive(Clone, Debug)]
pub struct Got {
    pub method: String,
    /// What was asked for, without its query: a path, or through a proxy a
    /// whole address.
    pub target: String,
    pub token: Option<String>,
    pub body: String,
}

pub type Answer = Pin<Box<dyn Future<Output = String> + Send>>;

/// A server on this Mac.
#[derive(Clone)]
pub struct Server {
    pub base: String,
    got: Arc<Mutex<Vec<Got>>>,
}

impl Server {
    /// One that answers each request as `answer` does, given its own
    /// address.
    pub async fn start(answer: impl Fn(String, Got) -> Answer + Send + Sync + 'static) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await;
        Self::on(listener.expect("a port"), answer)
    }

    pub fn on(
        listener: tokio::net::TcpListener,
        answer: impl Fn(String, Got) -> Answer + Send + Sync + 'static,
    ) -> Self {
        let server = Self {
            base: format!("http://{}", listener.local_addr().expect("its address")),
            got: Arc::default(),
        };
        let (serving, answer) = (server.clone(), Arc::new(answer));
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let (server, answer) = (serving.clone(), Arc::clone(&answer));
                tokio::spawn(async move {
                    let mut stream = BufReader::new(stream);
                    let Some(got) = read(&mut stream).await else {
                        return;
                    };
                    server.got.lock().expect("what it got").push(got.clone());
                    let answer = answer(server.base, got).await;
                    let _ = stream.get_mut().write_all(answer.as_bytes()).await;
                });
            }
        });
        server
    }

    pub fn url(&self) -> String {
        format!("{}/mcp", self.base)
    }

    pub fn got(&self) -> Vec<Got> {
        self.got.lock().expect("what it got").clone()
    }

    /// How many requests it got at `path`.
    pub fn asked(&self, path: &str) -> usize {
        self.got().iter().filter(|got| got.target == path).count()
    }

    pub fn transport(&self, auth: RemoteAuth) -> Transport {
        Transport::Http(Remote {
            url: self.url(),
            auth,
        })
    }
}

pub async fn read(stream: &mut BufReader<tokio::net::TcpStream>) -> Option<Got> {
    let mut first = String::new();
    stream.read_line(&mut first).await.ok()?;
    let mut words = first.split(' ');
    let method = words.next()?.to_string();
    let target = words.next()?.split('?').next()?.to_string();
    let (mut token, mut length) = (None, 0);
    loop {
        let mut line = String::new();
        if stream.read_line(&mut line).await.ok()? == 0 || line == "\r\n" {
            break;
        }
        let (name, value) = line.trim_end().split_once(": ").unwrap_or_default();
        match name.to_ascii_lowercase().as_str() {
            "authorization" => token = value.strip_prefix("Bearer ").map(str::to_string),
            "content-length" => length = value.parse().unwrap_or(0),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body).await.ok()?;
    Some(Got {
        method,
        target,
        token,
        body: String::from_utf8_lossy(&body).into_owned(),
    })
}

pub fn answer(status: &str, headers: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

pub fn said(body: &Value) -> String {
    answer(
        "200 OK",
        "Content-Type: application/json\r\n",
        &body.to_string(),
    )
}

/// What a server that works answers, with a session to end.
pub fn works(got: &Got) -> String {
    let message: Value = serde_json::from_str(&got.body).unwrap_or_default();
    let result = match message["method"].as_str() {
        Some("initialize") => json!({
            "protocolVersion": message["params"]["protocolVersion"],
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "docs", "version": "1" },
        }),
        Some("tools/call") => json!({ "content": [{ "type": "text", "text": "done" }] }),
        Some(_) => return answer("202 Accepted", "", ""),
        None if got.method == "DELETE" => return answer("200 OK", "", ""),
        None => return answer("405 Method Not Allowed", "", ""),
    };
    let body = json!({ "jsonrpc": "2.0", "id": message["id"], "result": result }).to_string();
    let headers = "Content-Type: application/json\r\nMcp-Session-Id: s1\r\n";
    answer("200 OK", headers, &body)
}

pub fn docs(run: Option<&str>) -> Instance {
    Instance {
        server: "docs".into(),
        factory: "acme".into(),
        run: run.map(str::to_string),
    }
}

/// Servers that have `start` to start.
pub fn supervisor(start: Duration) -> Arc<Supervisor> {
    Arc::new(Supervisor::new(Limits {
        start,
        ..Limits::default()
    }))
}

pub async fn call(
    supervisor: &Supervisor,
    instance: &Instance,
    transport: &Transport,
    limit: Duration,
) -> Result<(), McpError> {
    let fence = supervisor.fence(instance);
    let called = supervisor.call(instance, transport, fence, "x", Map::new(), limit);
    called.await.map(|_| ())
}
