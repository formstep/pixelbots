//! Model providers (spec §12).
//!
//! A provider streams one model turn: it sends text deltas as they arrive and
//! returns the whole turn with its usage at the end. Cancelling is dropping
//! the future.

mod fake;
mod openai;
pub mod sse;

pub use fake::{FakeProvider, FakeTurn};
pub use openai::OpenAiCompat;

use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio::sync::mpsc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: Role,
    pub content: String,
}

impl ChatMessage {
    pub fn system(s: impl Into<String>) -> Self {
        Self {
            role: Role::System,
            content: s.into(),
        }
    }
    pub fn user(s: impl Into<String>) -> Self {
        Self {
            role: Role::User,
            content: s.into(),
        }
    }
    pub fn assistant(s: impl Into<String>) -> Self {
        Self {
            role: Role::Assistant,
            content: s.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    pub temperature: Option<f32>,
    pub max_output_tokens: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Completion {
    pub text: String,
    pub usage: Usage,
    pub finish_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum LlmError {
    #[error("the provider rejected the API key; set it again with `forge secret set {0}`")]
    Auth(String),
    #[error("rate limited by the provider")]
    RateLimited { retry_after: Option<Duration> },
    #[error("the provider failed: {0}")]
    Provider(String),
    #[error("couldn't reach the provider: {0}")]
    Network(String),
    #[error("the provider sent something unexpected: {0}")]
    BadResponse(String),
    #[error(
        "no API key for {0}; set one with `forge secret set {0}` or the {1} environment variable"
    )]
    MissingKey(String, String),
}

impl LlmError {
    /// Worth retrying if nothing was streamed yet.
    pub fn is_transient(&self) -> bool {
        matches!(
            self,
            Self::RateLimited { .. } | Self::Provider(_) | Self::Network(_)
        )
    }
}

/// Where deltas go while a turn streams. Sending never blocks the provider
/// for long: if nobody is listening, deltas are dropped.
pub type DeltaSender = mpsc::UnboundedSender<String>;

#[async_trait::async_trait]
pub trait Provider: Send + Sync {
    /// Short name, e.g. `xai` or `fake`.
    fn name(&self) -> &str;

    /// The model id sent to the API for a configured name, e.g. `grok` →
    /// `grok-latest`.
    fn resolve_model(&self, configured: &str) -> String {
        configured.to_string()
    }

    async fn stream(&self, req: ChatRequest, deltas: DeltaSender) -> Result<Completion, LlmError>;
}
