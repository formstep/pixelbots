//! The model side of Forge's tests (spec §12, §18).
//!
//! Bots run in Claude Code, which runs the model; Forge calls no model API.
//! Tests and a try-out without a model use a fake `claude` whose model is
//! here: a [`Provider`] streams one model turn, sending text deltas as they
//! come and returning the whole turn, with its tool calls and usage, at the
//! end. [`FakeProvider`] scripts the turns; [`serve`] and [`RemoteFake`] let
//! a test's script reach the fake `claude` over a socket.

mod fake;
mod remote;

pub use fake::{FakeProvider, FakeTurn};
pub use remote::{RemoteFake, Streamed, serve};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;
use tokio::sync::mpsc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
    /// The result of a tool call, answering the call with the same id.
    Tool,
}

/// A tool the model asked to call. `arguments` is JSON text exactly as the
/// model wrote it; the tool parses (and may reject) it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
    /// The model message that made the call, when the model said (a Claude
    /// Code session's message id): calls made together share it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// A tool the model may call: its name, what it does, and a JSON Schema for
/// its arguments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: Role,
    pub content: String,
    /// The calls an assistant message makes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<ToolCall>,
    /// For a tool message: the call it answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
}

impl ChatMessage {
    fn new(role: Role, content: impl Into<String>) -> Self {
        Self {
            role,
            content: content.into(),
            tool_calls: Vec::new(),
            tool_call_id: None,
        }
    }

    pub fn system(s: impl Into<String>) -> Self {
        Self::new(Role::System, s)
    }

    pub fn user(s: impl Into<String>) -> Self {
        Self::new(Role::User, s)
    }

    pub fn assistant(s: impl Into<String>) -> Self {
        Self::new(Role::Assistant, s)
    }

    /// An assistant turn that calls tools (its text may be empty).
    pub fn assistant_calling(s: impl Into<String>, calls: Vec<ToolCall>) -> Self {
        Self {
            tool_calls: calls,
            ..Self::new(Role::Assistant, s)
        }
    }

    /// The result of the tool call `id`.
    pub fn tool_result(id: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            tool_call_id: Some(id.into()),
            ..Self::new(Role::Tool, content)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    /// The tools the model may call this turn; empty for none.
    pub tools: Vec<ToolSpec>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Usage {
    pub input_tokens: u64,
    /// Input tokens served from the provider's prompt cache.
    #[serde(default)]
    pub cached_tokens: u64,
    pub output_tokens: u64,
}

impl Usage {
    pub fn total(&self) -> u64 {
        self.input_tokens + self.output_tokens
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Completion {
    pub text: String,
    /// The tools the model wants called before it continues; empty when the
    /// turn is its final answer.
    pub tool_calls: Vec<ToolCall>,
    pub usage: Usage,
    pub finish_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum LlmError {
    /// The subscription's usage limit is reached.
    #[error("your usage limit is reached")]
    RateLimited { retry_after: Option<Duration> },
    #[error("the model failed: {0}")]
    Provider(String),
    #[error("couldn't reach the model: {0}")]
    Network(String),
}

/// Where deltas go while a turn streams. Sending never blocks the provider
/// for long: if nobody is listening, deltas are dropped.
pub type DeltaSender = mpsc::UnboundedSender<String>;

#[async_trait::async_trait]
pub trait Provider: Send + Sync + std::fmt::Debug {
    /// Short name, e.g. `fake`.
    fn name(&self) -> &str;

    async fn stream(&self, req: ChatRequest, deltas: DeltaSender) -> Result<Completion, LlmError>;
}
