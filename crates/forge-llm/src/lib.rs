//! The model side of Forge's tests (spec §12, §18).
//!
//! Bots run in Claude Code, which runs the model; Forge calls no model API.
//! Tests and a try-out without a model use a fake `claude` whose model is
//! here: a [`Model`] streams one model turn, sending text deltas as they
//! come and returning the whole turn, with its tool calls and usage, at the
//! end. [`FakeModel`] scripts the turns; [`serve`] and [`RemoteFake`] let
//! a test's script reach the fake `claude` over a socket.

mod fake;
mod remote;

pub use fake::{FakeModel, FakeTurn};
pub use remote::{RemoteFake, Streamed, serve};

use forge_core::conversation::{ChatMessage, ToolCall, ToolSpec};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio::sync::mpsc;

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
    /// Input tokens served from the model's prompt cache.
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

/// Where deltas go while a turn streams. Sending never blocks the model
/// for long: if nobody is listening, deltas are dropped.
pub type DeltaSender = mpsc::UnboundedSender<String>;

/// A model the fake `claude` runs: a test's script, or one over a socket.
/// It isn't what runs a bot, which is Claude Code (ADR 6).
#[async_trait::async_trait]
pub trait Model: Send + Sync + std::fmt::Debug {
    /// Short name, e.g. `fake`.
    fn name(&self) -> &str;

    async fn stream(&self, req: ChatRequest, deltas: DeltaSender) -> Result<Completion, LlmError>;
}
