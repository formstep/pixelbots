//! An OpenAI-compatible chat-completions adapter (spec §12). OpenRouter is
//! the default; the other APIs Forge knows by name are in [`ENDPOINTS`].

use crate::sse::SseParser;
use crate::tool_calls::Assembler;
use crate::{ChatMessage, ChatRequest, Completion, DeltaSender, LlmError, Provider, Role, Usage};
use serde_json::{Value, json};
use std::sync::Mutex;
use std::time::Duration;
use tokio::time::Instant;

/// One adapter per API key; share it between runs so its rate limiting
/// covers every call made with the key.
pub struct OpenAiCompat {
    name: String,
    base_url: String,
    /// `None` for a local server that takes no key.
    api_key: Option<String>,
    client: reqwest::Client,
    max_attempts: u32,
    /// After a 429, no call goes out before this moment.
    not_before: Mutex<Option<Instant>>,
}

// Written by hand so the API key never reaches a log line.
impl std::fmt::Debug for OpenAiCompat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenAiCompat")
            .field("name", &self.name)
            .field("base_url", &self.base_url)
            .field("api_key", &"<redacted>")
            .finish_non_exhaustive()
    }
}

/// What `model = "grok"` means on xAI: its alias for its newest Grok model.
pub const XAI_DEFAULT_MODEL: &str = "grok-latest";

/// An OpenAI-compatible API Forge knows by name: where it is, and whether
/// it needs a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Endpoint {
    /// The name in `forge.toml` (`provider = "openrouter"`), and of its key
    /// (`forge secret set openrouter`).
    pub name: &'static str,
    pub base_url: &'static str,
    pub auth: Auth,
}

/// How an endpoint is called.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Auth {
    /// With an API key you set.
    ApiKey,
    /// A server on this Mac that takes no key.
    Local,
}

/// The APIs Forge knows by name. Each is one base URL for the same adapter.
pub const ENDPOINTS: &[Endpoint] = &[
    Endpoint {
        name: "openrouter",
        base_url: "https://openrouter.ai/api/v1",
        auth: Auth::ApiKey,
    },
    Endpoint {
        name: "openai",
        base_url: "https://api.openai.com/v1",
        auth: Auth::ApiKey,
    },
    Endpoint {
        name: "deepseek",
        base_url: "https://api.deepseek.com/v1",
        auth: Auth::ApiKey,
    },
    Endpoint {
        name: "xai",
        base_url: "https://api.x.ai/v1",
        auth: Auth::ApiKey,
    },
    Endpoint {
        name: "ollama",
        base_url: "http://localhost:11434/v1",
        auth: Auth::Local,
    },
    Endpoint {
        name: "llamacpp",
        base_url: "http://localhost:8080/v1",
        auth: Auth::Local,
    },
];

/// The endpoint with this name.
pub fn endpoint(name: &str) -> Option<&'static Endpoint> {
    ENDPOINTS.iter().find(|e| e.name == name)
}

impl OpenAiCompat {
    /// An adapter for a known endpoint; `api_key` is required when it takes one.
    pub fn for_endpoint(endpoint: &Endpoint, api_key: Option<String>) -> Result<Self, LlmError> {
        if endpoint.auth == Auth::ApiKey && api_key.is_none() {
            return Err(LlmError::Provider(format!(
                "{} needs an API key",
                endpoint.name
            )));
        }
        Self::new(endpoint.name, endpoint.base_url, api_key)
    }

    pub fn new(name: &str, base_url: &str, api_key: Option<String>) -> Result<Self, LlmError> {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(120))
            .user_agent(concat!("forge/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| LlmError::Network(e.to_string()))?;
        Ok(Self {
            name: name.to_string(),
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key,
            client,
            max_attempts: 3,
            not_before: Mutex::new(None),
        })
    }

    fn body(&self, req: &ChatRequest) -> Value {
        let messages: Vec<Value> = req.messages.iter().map(wire_message).collect();
        let mut body = json!({
            "model": self.resolve_model(&req.model),
            "messages": messages,
            "stream": true,
            "stream_options": { "include_usage": true },
        });
        if !req.tools.is_empty() {
            let tools: Vec<Value> = req
                .tools
                .iter()
                .map(|t| {
                    json!({
                        "type": "function",
                        "function": {
                            "name": t.name,
                            "description": t.description,
                            "parameters": t.parameters,
                        }
                    })
                })
                .collect();
            body["tools"] = json!(tools);
        }
        if let Some(t) = req.temperature {
            body["temperature"] = json!(t);
        }
        if let Some(m) = req.max_output_tokens {
            body["max_tokens"] = json!(m);
        }
        body
    }

    /// Wait out a rate limit the provider asked for.
    async fn wait_turn(&self) {
        let until = *self.not_before.lock().expect("rate limit lock poisoned");
        if let Some(until) = until
            && until > Instant::now()
        {
            tokio::time::sleep_until(until).await;
        }
    }

    fn hold_off(&self, wait: Duration) {
        let until = Instant::now() + wait;
        let mut not_before = self.not_before.lock().expect("rate limit lock poisoned");
        if not_before.is_none_or(|t| t < until) {
            *not_before = Some(until);
        }
    }

    async fn attempt(
        &self,
        req: &ChatRequest,
        deltas: &DeltaSender,
        streamed: &mut bool,
    ) -> Result<Completion, LlmError> {
        self.wait_turn().await;
        let mut post = self
            .client
            .post(format!("{}/chat/completions", self.base_url));
        if let Some(key) = &self.api_key {
            post = post.bearer_auth(key);
        }
        let resp = post
            .json(&self.body(req))
            .send()
            .await
            .map_err(|e| LlmError::Network(e.without_url().to_string()))?;

        let status = resp.status();
        if !status.is_success() {
            let retry_after = resp
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
                .map(Duration::from_secs);
            let text = resp.text().await.unwrap_or_default();
            let detail: String = text.chars().take(300).collect();
            return Err(match status.as_u16() {
                401 | 403 => LlmError::Auth(self.name.clone()),
                429 => LlmError::RateLimited { retry_after },
                s if s >= 500 => LlmError::Provider(format!("HTTP {s}: {detail}")),
                s => LlmError::BadResponse(format!("HTTP {s}: {detail}")),
            });
        }

        let mut resp = resp;
        let mut parser = SseParser::new();
        let mut text = String::new();
        let mut calls = Assembler::default();
        let mut usage = Usage::default();
        let mut finish_reason = None;
        let mut pending = Vec::new();
        loop {
            let chunk = resp
                .chunk()
                .await
                .map_err(|e| LlmError::Network(e.without_url().to_string()))?;
            let done = chunk.is_none();
            match chunk {
                Some(bytes) => pending.extend(parser.push(&bytes)),
                None => pending.extend(parser.finish()),
            }
            for data in pending.drain(..) {
                if data.trim() == "[DONE]" {
                    continue;
                }
                let v: Value = serde_json::from_str(&data)
                    .map_err(|e| LlmError::BadResponse(e.to_string()))?;
                if let Some(err) = v.get("error") {
                    return Err(LlmError::Provider(err.to_string()));
                }
                if let Some(choice) = v["choices"].get(0) {
                    if let Some(d) = choice["delta"]["content"].as_str()
                        && !d.is_empty()
                    {
                        text.push_str(d);
                        *streamed = true;
                        let _ = deltas.send(d.to_string());
                    }
                    calls.push(&choice["delta"]["tool_calls"]);
                    if let Some(r) = choice["finish_reason"].as_str() {
                        finish_reason = Some(r.to_string());
                    }
                }
                if let Some(u) = v.get("usage").filter(|u| !u.is_null()) {
                    usage.input_tokens = u["prompt_tokens"].as_u64().unwrap_or(usage.input_tokens);
                    usage.output_tokens = u["completion_tokens"]
                        .as_u64()
                        .unwrap_or(usage.output_tokens);
                    usage.cached_tokens = u["prompt_tokens_details"]["cached_tokens"]
                        .as_u64()
                        .unwrap_or(usage.cached_tokens);
                }
            }
            if done {
                break;
            }
        }
        Ok(Completion {
            text,
            tool_calls: calls.finish(),
            usage,
            finish_reason,
        })
    }
}

/// A message in the chat-completions format.
fn wire_message(m: &ChatMessage) -> Value {
    let role = match m.role {
        Role::System => "system",
        Role::User => "user",
        Role::Assistant => "assistant",
        Role::Tool => "tool",
    };
    let mut v = json!({ "role": role, "content": m.content });
    if !m.tool_calls.is_empty() {
        let calls: Vec<Value> = m
            .tool_calls
            .iter()
            .map(|c| {
                json!({
                    "id": c.id,
                    "type": "function",
                    "function": { "name": c.name, "arguments": c.arguments },
                })
            })
            .collect();
        v["tool_calls"] = json!(calls);
    }
    if let Some(id) = &m.tool_call_id {
        v["tool_call_id"] = json!(id);
    }
    v
}

#[async_trait::async_trait]
impl Provider for OpenAiCompat {
    fn name(&self) -> &str {
        &self.name
    }

    fn resolve_model(&self, configured: &str) -> String {
        match (self.name.as_str(), configured) {
            ("xai", "grok") => XAI_DEFAULT_MODEL.to_string(),
            _ => configured.to_string(),
        }
    }

    async fn stream(&self, req: ChatRequest, deltas: DeltaSender) -> Result<Completion, LlmError> {
        let mut attempt = 0;
        loop {
            attempt += 1;
            let mut streamed = false;
            match self.attempt(&req, &deltas, &mut streamed).await {
                Ok(c) => return Ok(c),
                // Once text reached the chat, a retry would repeat it.
                Err(e) if e.is_transient() && !streamed && attempt < self.max_attempts => {
                    let backoff = Duration::from_millis(500 * 2u64.pow(attempt - 1));
                    let wait = match &e {
                        LlmError::RateLimited { retry_after } => {
                            let wait = retry_after.unwrap_or(backoff).min(Duration::from_secs(30));
                            // Every run using this key waits, not just this one.
                            self.hold_off(wait);
                            wait
                        }
                        _ => backoff,
                    };
                    tracing::warn!(provider = %self.name, attempt, error = %e, "retrying model call");
                    tokio::time::sleep(wait).await;
                }
                Err(e) => return Err(e),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// A one-request-per-connection HTTP server that replies with `responses` in turn.
    async fn serve(responses: Vec<String>) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            for resp in responses {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = vec![0u8; 65536];
                let mut seen = Vec::new();
                loop {
                    let n = sock.read(&mut buf).await.unwrap();
                    seen.extend_from_slice(&buf[..n]);
                    let s = String::from_utf8_lossy(&seen);
                    if let Some(h) = s.find("\r\n\r\n") {
                        let len = s[..h]
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length: ")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if seen.len() >= h + 4 + len {
                            break;
                        }
                    }
                }
                sock.write_all(resp.as_bytes()).await.unwrap();
                // The client may already have hung up; the reply was written either way.
                let _ = sock.shutdown().await;
            }
        });
        format!("http://{addr}/v1")
    }

    fn sse_ok(chunks: &[&str]) -> String {
        use std::fmt::Write;
        let mut body = String::new();
        for c in chunks {
            let delta = json!({"choices":[{"delta":{"content": c}}]});
            write!(body, "data: {delta}\n\n").unwrap();
        }
        write!(
            body,
            "data: {}\n\ndata: [DONE]\n\n",
            json!({"choices":[{"delta":{},"finish_reason":"stop"}],"usage":{"prompt_tokens":12,"completion_tokens":3}})
        )
        .unwrap();
        format!(
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n{body}"
        )
    }

    fn req() -> ChatRequest {
        ChatRequest {
            model: "grok".into(),
            messages: vec![ChatMessage::user("hi")],
            tools: Vec::new(),
            temperature: Some(0.2),
            max_output_tokens: None,
        }
    }

    fn sse(events: &[Value]) -> String {
        use std::fmt::Write;
        let mut body = String::new();
        for e in events {
            write!(body, "data: {e}\n\n").unwrap();
        }
        body.push_str("data: [DONE]\n\n");
        format!(
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n{body}"
        )
    }

    #[tokio::test]
    async fn streams_tool_calls_and_cached_usage() {
        let url = serve(vec![sse(&[
            json!({"choices":[{"delta":{"content":"Let me run it."}}]}),
            json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_1","type":"function","function":{"name":"run_command","arguments":""}}]}}]}),
            json!({"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"command\":\"cargo test\"}"}}]}}]}),
            json!({"choices":[{"delta":{},"finish_reason":"tool_calls"}],
                   "usage":{"prompt_tokens":100,"completion_tokens":7,"prompt_tokens_details":{"cached_tokens":64}}}),
        ])])
        .await;
        let p = OpenAiCompat::new("xai", &url, Some("k".into())).unwrap();
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let c = p.stream(req(), tx).await.unwrap();
        assert_eq!(c.text, "Let me run it.");
        assert_eq!(c.tool_calls.len(), 1);
        assert_eq!(c.tool_calls[0].id, "call_1");
        assert_eq!(c.tool_calls[0].name, "run_command");
        assert_eq!(c.tool_calls[0].arguments, "{\"command\":\"cargo test\"}");
        assert_eq!(c.usage.cached_tokens, 64);
        assert_eq!(c.finish_reason.as_deref(), Some("tool_calls"));
    }

    #[test]
    fn sends_tools_and_tool_messages_in_the_api_format() {
        let p = OpenAiCompat::new("openrouter", "http://x", Some("k".into())).unwrap();
        let mut r = req();
        r.tools = vec![crate::ToolSpec {
            name: "read_file".into(),
            description: "Read a file".into(),
            parameters: json!({"type":"object"}),
        }];
        r.messages.push(ChatMessage::assistant_calling(
            "",
            vec![crate::ToolCall {
                id: "c1".into(),
                name: "read_file".into(),
                arguments: "{}".into(),
            }],
        ));
        r.messages.push(ChatMessage::tool_result("c1", "contents"));
        let body = p.body(&r);
        assert_eq!(body["tools"][0]["type"], "function");
        assert_eq!(body["tools"][0]["function"]["name"], "read_file");
        assert_eq!(
            body["messages"][1]["tool_calls"][0]["function"]["name"],
            "read_file"
        );
        assert_eq!(body["messages"][2]["role"], "tool");
        assert_eq!(body["messages"][2]["tool_call_id"], "c1");
        assert!(p.body(&req()).get("tools").is_none(), "no tools, no key");
    }

    #[tokio::test]
    async fn a_rate_limit_holds_off_later_calls() {
        let limited = "HTTP/1.1 429 Too Many Requests\r\nretry-after: 1\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".to_string();
        let url = serve(vec![limited, sse_ok(&["ok"])]).await;
        let p = OpenAiCompat::new("xai", &url, Some("k".into())).unwrap();
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let started = std::time::Instant::now();
        assert_eq!(p.stream(req(), tx).await.unwrap().text, "ok");
        assert!(started.elapsed() >= Duration::from_millis(900));
        assert!(p.not_before.lock().unwrap().is_some());
    }

    #[tokio::test]
    async fn streams_text_and_usage() {
        let url = serve(vec![sse_ok(&["Hel", "lo", "!"])]).await;
        let p = OpenAiCompat::new("xai", &url, Some("k".into())).unwrap();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let c = p.stream(req(), tx).await.unwrap();
        assert_eq!(c.text, "Hello!");
        assert_eq!(
            c.usage,
            Usage {
                input_tokens: 12,
                cached_tokens: 0,
                output_tokens: 3
            }
        );
        assert_eq!(c.finish_reason.as_deref(), Some("stop"));
        let mut parts = Vec::new();
        while let Ok(d) = rx.try_recv() {
            parts.push(d);
        }
        assert_eq!(parts, ["Hel", "lo", "!"]);
    }

    #[tokio::test]
    async fn retries_server_errors_then_succeeds() {
        let err = "HTTP/1.1 503 Service Unavailable\r\ncontent-length: 4\r\nconnection: close\r\n\r\nbusy".to_string();
        let url = serve(vec![err, sse_ok(&["ok"])]).await;
        let p = OpenAiCompat::new("xai", &url, Some("k".into())).unwrap();
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        assert_eq!(p.stream(req(), tx).await.unwrap().text, "ok");
    }

    #[tokio::test]
    async fn auth_errors_are_not_retried() {
        let err = "HTTP/1.1 401 Unauthorized\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
            .to_string();
        let url = serve(vec![err]).await;
        let p = OpenAiCompat::new("xai", &url, Some("k".into())).unwrap();
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        assert_eq!(
            p.stream(req(), tx).await.unwrap_err(),
            LlmError::Auth("xai".into())
        );
    }

    #[test]
    fn known_endpoints_need_their_key_and_local_ones_none() {
        let openrouter = endpoint("openrouter").expect("openrouter");
        assert_eq!(openrouter.base_url, "https://openrouter.ai/api/v1");
        assert_eq!(
            OpenAiCompat::for_endpoint(openrouter, None).unwrap_err(),
            LlmError::Provider("openrouter needs an API key".into())
        );
        let local = OpenAiCompat::for_endpoint(endpoint("ollama").expect("ollama"), None).unwrap();
        assert_eq!(local.api_key, None);
        assert_eq!(endpoint("grok"), None);
        let mut names: Vec<&str> = ENDPOINTS.iter().map(|e| e.name).collect();
        names.dedup();
        assert_eq!(names.len(), ENDPOINTS.len(), "one endpoint per name");
    }

    #[tokio::test]
    async fn a_local_server_is_called_without_a_key() {
        let url = serve(vec![sse_ok(&["hi"])]).await;
        let p = OpenAiCompat::new("ollama", &url, None).unwrap();
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        assert_eq!(p.stream(req(), tx).await.unwrap().text, "hi");
    }

    #[test]
    fn resolves_grok() {
        let xai = endpoint("xai").expect("xai");
        let p = OpenAiCompat::for_endpoint(xai, Some("k".into())).unwrap();
        assert_eq!(p.resolve_model("grok"), "grok-latest");
        assert_eq!(p.resolve_model("grok-4.3"), "grok-4.3");
        let body = p.body(&req());
        assert_eq!(body["model"], "grok-latest");
        assert_eq!(body["stream"], true);
        assert_eq!(body["messages"][0]["role"], "user");
    }
}
