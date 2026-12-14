//! An OpenAI-compatible chat-completions adapter. xAI is the default
//! (`https://api.x.ai/v1`); any compatible endpoint works.

use crate::sse::SseParser;
use crate::{ChatRequest, Completion, DeltaSender, LlmError, Provider, Usage};
use serde_json::{Value, json};
use std::time::Duration;

pub struct OpenAiCompat {
    name: String,
    base_url: String,
    api_key: String,
    client: reqwest::Client,
    max_attempts: u32,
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

pub const XAI_BASE_URL: &str = "https://api.x.ai/v1";
/// What `model = "grok"` means: xAI's alias for its newest Grok model.
pub const XAI_DEFAULT_MODEL: &str = "grok-latest";

impl OpenAiCompat {
    pub fn new(name: &str, base_url: &str, api_key: String) -> Result<Self, LlmError> {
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
        })
    }

    pub fn xai(api_key: String) -> Result<Self, LlmError> {
        Self::new("xai", XAI_BASE_URL, api_key)
    }

    fn body(&self, req: &ChatRequest) -> Value {
        let mut body = json!({
            "model": self.resolve_model(&req.model),
            "messages": req.messages,
            "stream": true,
            "stream_options": { "include_usage": true },
        });
        if let Some(t) = req.temperature {
            body["temperature"] = json!(t);
        }
        if let Some(m) = req.max_output_tokens {
            body["max_tokens"] = json!(m);
        }
        body
    }

    async fn attempt(
        &self,
        req: &ChatRequest,
        deltas: &DeltaSender,
        streamed: &mut bool,
    ) -> Result<Completion, LlmError> {
        let resp = self
            .client
            .post(format!("{}/chat/completions", self.base_url))
            .bearer_auth(&self.api_key)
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
                Some(bytes) => pending.extend(parser.push(&String::from_utf8_lossy(&bytes))),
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
                    if let Some(r) = choice["finish_reason"].as_str() {
                        finish_reason = Some(r.to_string());
                    }
                }
                if let Some(u) = v.get("usage").filter(|u| !u.is_null()) {
                    usage.input_tokens = u["prompt_tokens"].as_u64().unwrap_or(usage.input_tokens);
                    usage.output_tokens = u["completion_tokens"]
                        .as_u64()
                        .unwrap_or(usage.output_tokens);
                }
            }
            if done {
                break;
            }
        }
        Ok(Completion {
            text,
            usage,
            finish_reason,
        })
    }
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
                    let wait = match &e {
                        LlmError::RateLimited {
                            retry_after: Some(d),
                        } => (*d).min(Duration::from_secs(30)),
                        _ => Duration::from_millis(500 * 2u64.pow(attempt - 1)),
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
    use crate::ChatMessage;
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
            temperature: Some(0.2),
            max_output_tokens: None,
        }
    }

    #[tokio::test]
    async fn streams_text_and_usage() {
        let url = serve(vec![sse_ok(&["Hel", "lo", "!"])]).await;
        let p = OpenAiCompat::new("xai", &url, "k".into()).unwrap();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let c = p.stream(req(), tx).await.unwrap();
        assert_eq!(c.text, "Hello!");
        assert_eq!(
            c.usage,
            Usage {
                input_tokens: 12,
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
        let p = OpenAiCompat::new("xai", &url, "k".into()).unwrap();
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        assert_eq!(p.stream(req(), tx).await.unwrap().text, "ok");
    }

    #[tokio::test]
    async fn auth_errors_are_not_retried() {
        let err = "HTTP/1.1 401 Unauthorized\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
            .to_string();
        let url = serve(vec![err]).await;
        let p = OpenAiCompat::new("xai", &url, "k".into()).unwrap();
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        assert_eq!(
            p.stream(req(), tx).await.unwrap_err(),
            LlmError::Auth("xai".into())
        );
    }

    #[test]
    fn resolves_grok() {
        let p = OpenAiCompat::xai("k".into()).unwrap();
        assert_eq!(p.resolve_model("grok"), "grok-latest");
        assert_eq!(p.resolve_model("grok-4.3"), "grok-4.3");
        let body = p.body(&req());
        assert_eq!(body["model"], "grok-latest");
        assert_eq!(body["stream"], true);
        assert_eq!(body["messages"][0]["role"], "user");
    }
}
