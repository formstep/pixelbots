//! The fake over HTTP: the protocol, answered with JSON, and, when its file
//! says `"oauth"`, an OAuth server of its own for signing in. It publishes
//! where to sign in, lets clients register, sends the browser straight back
//! with a code (checked against the client's PKCE challenge), and gives
//! access tokens that run out after `expires_in` seconds with refresh
//! tokens that work once: each refresh gives a new one.
//!
//! The file may also hold:
//!
//! - `"log": true`: each MCP request that comes is a line of `<file>.log`,
//!   its method, or `DELETE` for the end of a session.
//! - `"session": true`: a client is given a session, and ends it.
//! - `"broken": true`: a tool's call is answered with a server error.
//! - `"redirect": "<address>"`: what's asked of `/mcp` is sent on there.
//!
//! For tests, `"oauth"` may also hold:
//!
//! - `"sign_in_at"`: another sign-in page to publish, one Forge won't open.
//! - `"client_secret"`: given to each client that registers, and wanted
//!   each time one asks for tokens.
//! - `"issuer"`: a path, as if another OAuth server signed clients in now.
//! - `"hold"`: `"refresh"` or `"metadata"`, whose requests wait for as long
//!   as the file says so; `<file>.held` is there once one does.

use super::Fake;
use base64::Engine;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

/// Where an OAuth server says how it signs clients in.
const METADATA: &str = "/.well-known/oauth-authorization-server";

/// Serve on `listener` until the task is dropped.
pub async fn serve_http(listener: TcpListener, config: PathBuf) {
    let server = Arc::new(Server {
        fake: Fake {
            config,
            ..Fake::default()
        },
        oauth: Mutex::default(),
    });
    while let Ok((stream, _)) = listener.accept().await {
        let server = Arc::clone(&server);
        tokio::spawn(async move {
            let _ = server.answer(stream).await;
        });
    }
}

struct Server {
    fake: Fake,
    oauth: Mutex<Signed>,
}

/// Who the OAuth server signed in, and with what.
#[derive(Default)]
struct Signed {
    issued: u64,
    clients: HashSet<String>,
    /// Codes not yet traded, with the client, address and PKCE challenge
    /// each was given for.
    codes: HashMap<String, (String, String, String)>,
    access: HashMap<String, Instant>,
    refresh: HashSet<String>,
}

/// One request.
struct Request {
    method: String,
    path: String,
    query: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    async fn read(stream: &mut TcpStream) -> std::io::Result<Option<Self>> {
        let mut reader = BufReader::new(stream);
        let mut first = String::new();
        if reader.read_line(&mut first).await? == 0 {
            return Ok(None);
        }
        let mut parts = first.split(' ');
        let method = parts.next().unwrap_or_default().to_string();
        let target = parts.next().unwrap_or_default();
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let mut headers = Vec::new();
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).await? == 0 || line == "\r\n" {
                break;
            }
            if let Some((key, value)) = line.trim_end().split_once(':') {
                headers.push((key.to_ascii_lowercase(), value.trim().to_string()));
            }
        }
        let mut request = Self {
            method,
            path: path.to_string(),
            query: query.to_string(),
            headers,
            body: Vec::new(),
        };
        let length: usize = request
            .header("content-length")
            .and_then(|l| l.parse().ok())
            .unwrap_or(0);
        request.body = vec![0u8; length];
        reader.read_exact(&mut request.body).await?;
        Ok(Some(request))
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    fn bearer(&self) -> Option<&str> {
        self.header("authorization")?.strip_prefix("Bearer ")
    }

    fn form(text: &[u8]) -> HashMap<String, String> {
        url::form_urlencoded::parse(text).into_owned().collect()
    }
}

/// A response's status, extra headers and JSON body.
type Answer = (&'static str, Vec<String>, String);

fn answer(status: &'static str, body: &Value) -> Answer {
    (status, Vec::new(), body.to_string())
}

impl Server {
    async fn answer(&self, mut stream: TcpStream) -> std::io::Result<()> {
        let Some(request) = Request::read(&mut stream).await? else {
            return Ok(());
        };
        self.hold(&request).await;
        let config = self.fake.config();
        let base = format!("http://{}", request.header("host").unwrap_or("127.0.0.1"));
        let signing_in = config
            .get("oauth")
            .and_then(|o| self.oauth(&request, &base, o));
        let (status, headers, reply) = match signing_in {
            Some(answered) => answered,
            None => self.protocol(&request, &base, &config).await,
        };
        let headers: String = headers.iter().flat_map(|h| [h.as_str(), "\r\n"]).collect();
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
             {headers}Connection: close\r\n\r\n{reply}",
            reply.len()
        );
        stream.write_all(response.as_bytes()).await
    }

    /// Wait while the file holds requests like `request`.
    async fn hold(&self, request: &Request) {
        let refresh = || {
            Request::form(&request.body)
                .get("grant_type")
                .is_some_and(|g| g == "refresh_token")
        };
        let kind = match request.path.as_str() {
            "/token" if refresh() => "refresh",
            p if p.starts_with(METADATA) => "metadata",
            _ => return,
        };
        while self.fake.config()["oauth"]["hold"] == kind {
            let _ = std::fs::write(self.fake.config.with_extension("held"), kind);
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// An MCP request. With OAuth, it bears a token the server gave that
    /// hasn't run out; with a token, that one.
    async fn protocol(&self, request: &Request, base: &str, config: &Value) -> Answer {
        let signed_in = if config.get("oauth").is_some() {
            let signed = self.signed();
            request
                .bearer()
                .and_then(|t| signed.access.get(t))
                .is_some_and(|until| Instant::now() < *until)
        } else {
            let wanted = config["token"].as_str();
            wanted.is_none() || request.bearer() == wanted
        };
        if !signed_in {
            let challenge = format!(
                "WWW-Authenticate: Bearer resource_metadata=\"{base}/.well-known/\
                 oauth-protected-resource\""
            );
            return ("401 Unauthorized", vec![challenge], String::new());
        }
        if let Some(to) = config["redirect"].as_str()
            && request.path == "/mcp"
        {
            let to = format!("Location: {to}");
            return ("307 Temporary Redirect", vec![to], String::new());
        }
        if request.method == "DELETE" && config["session"] == true {
            self.log("DELETE");
            return ("200 OK", Vec::new(), String::new());
        }
        if request.method != "POST" {
            return ("405 Method Not Allowed", Vec::new(), String::new());
        }
        let message: Value = serde_json::from_slice(&request.body).unwrap_or(Value::Null);
        let asked = message["method"].as_str().unwrap_or("?");
        if config["log"] == true {
            self.log(asked);
        }
        if config["broken"] == true && asked == "tools/call" {
            return ("500 Internal Server Error", Vec::new(), String::new());
        }
        let session = config["session"] == true && asked == "initialize";
        let headers = session.then(|| "Mcp-Session-Id: s1".to_string());
        match self.fake.handle(&message).await {
            Some(answered) => (
                "200 OK",
                headers.into_iter().collect(),
                answered.to_string(),
            ),
            None => ("202 Accepted", Vec::new(), String::new()),
        }
    }

    fn log(&self, method: &str) {
        let _ = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(self.fake.config.with_extension("log"))
            .and_then(|mut f| writeln!(f, "{method}"));
    }

    fn signed(&self) -> std::sync::MutexGuard<'_, Signed> {
        self.oauth
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The OAuth server's own addresses; `None` for anything else.
    fn oauth(&self, request: &Request, base: &str, set: &Value) -> Option<Answer> {
        let lasts = Duration::from_secs(set["expires_in"].as_u64().unwrap_or(3600));
        let sign_in = set["sign_in_at"]
            .as_str()
            .map_or_else(|| format!("{base}/authorize"), str::to_string);
        let issuer = format!("{base}{}", set["issuer"].as_str().unwrap_or_default());
        let path = request.path.as_str();
        Some(match (request.method.as_str(), path) {
            ("GET", p) if p.starts_with("/.well-known/oauth-protected-resource") => answer(
                "200 OK",
                &json!({ "resource": format!("{base}/mcp"), "authorization_servers": [issuer] }),
            ),
            ("GET", p) if p.starts_with(METADATA) => answer(
                "200 OK",
                &json!({
                    "issuer": issuer,
                    "authorization_endpoint": sign_in,
                    "token_endpoint": format!("{base}/token"),
                    "registration_endpoint": format!("{base}/register"),
                    "response_types_supported": ["code"],
                    "grant_types_supported": ["authorization_code", "refresh_token"],
                    "code_challenge_methods_supported": ["S256"],
                    "token_endpoint_auth_methods_supported": [
                        if set["client_secret"].is_null() { "none" } else { "client_secret_post" },
                    ],
                }),
            ),
            ("GET", p) if p.starts_with("/.well-known/") => answer("404 Not Found", &json!({})),
            ("POST", "/register") => {
                let asked: Value = serde_json::from_slice(&request.body).unwrap_or(Value::Null);
                let mut signed = self.signed();
                signed.issued += 1;
                let client = format!("client-{}", signed.issued);
                signed.clients.insert(client.clone());
                let mut registered = json!({
                    "client_id": client,
                    "redirect_uris": asked["redirect_uris"],
                    "token_endpoint_auth_method": "none",
                });
                if let Some(secret) = set["client_secret"].as_str() {
                    registered["client_secret"] = secret.into();
                    registered["token_endpoint_auth_method"] = "client_secret_post".into();
                }
                answer("201 Created", &registered)
            }
            ("GET", "/authorize") => self.authorize(&Request::form(request.query.as_bytes())),
            ("POST", "/token") => {
                let asked = Request::form(&request.body);
                if asked.get("client_secret").map(String::as_str) == set["client_secret"].as_str() {
                    self.token(&asked, lasts)
                } else {
                    answer("401 Unauthorized", &json!({ "error": "invalid_client" }))
                }
            }
            _ => return None,
        })
    }

    /// Send the browser straight back with a code, as if you'd signed in.
    fn authorize(&self, asked: &HashMap<String, String>) -> Answer {
        let field = |name: &str| asked.get(name).cloned().unwrap_or_default();
        let mut signed = self.signed();
        if !signed.clients.contains(&field("client_id")) || field("code_challenge_method") != "S256"
        {
            return answer("400 Bad Request", &json!({ "error": "invalid_request" }));
        }
        signed.issued += 1;
        let code = format!("code-{}", signed.issued);
        signed.codes.insert(
            code.clone(),
            (
                field("client_id"),
                field("redirect_uri"),
                field("code_challenge"),
            ),
        );
        let back = url::Url::parse_with_params(
            &field("redirect_uri"),
            [("code", code.as_str()), ("state", field("state").as_str())],
        )
        .map(String::from)
        .unwrap_or_default();
        (
            "302 Found",
            vec![format!("Location: {back}")],
            String::new(),
        )
    }

    fn token(&self, asked: &HashMap<String, String>, lasts: Duration) -> Answer {
        let field = |name: &str| asked.get(name).cloned().unwrap_or_default();
        let mut signed = self.signed();
        let granted =
            match field("grant_type").as_str() {
                "authorization_code" => signed.codes.remove(&field("code")).is_some_and(
                    |(client, redirect, challenge)| {
                        let verifier = Sha256::digest(field("code_verifier").as_bytes());
                        client == field("client_id")
                            && redirect == field("redirect_uri")
                            && challenge
                                == base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(verifier)
                    },
                ),
                "refresh_token" => signed.refresh.remove(&field("refresh_token")),
                _ => false,
            };
        if !granted {
            return answer("400 Bad Request", &json!({ "error": "invalid_grant" }));
        }
        signed.issued += 1;
        let n = signed.issued;
        let (access, refresh) = (format!("access-{n}"), format!("refresh-{n}"));
        signed.access.insert(access.clone(), Instant::now() + lasts);
        signed.refresh.insert(refresh.clone());
        answer(
            "200 OK",
            &json!({
                "access_token": access,
                "token_type": "Bearer",
                "expires_in": lasts.as_secs(),
                "refresh_token": refresh,
            }),
        )
    }
}
