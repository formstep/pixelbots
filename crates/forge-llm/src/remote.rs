//! The fake model over a Unix socket. A test serves its scripted
//! [`FakeProvider`] with [`serve`]; the fake `claude` executable, a separate
//! process, asks it for each turn through [`RemoteFake`], so scripted turns
//! reach Forge by the path a real session takes.
//!
//! One turn per connection: the request as a JSON line, then a [`Streamed`]
//! line per text delta and one line that ends the turn.

use crate::{ChatRequest, Completion, DeltaSender, FakeProvider, LlmError, Provider, Usage};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::mpsc;

/// One line of a turn's reply.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Streamed {
    Delta {
        text: String,
    },
    Done {
        text: String,
        tool_calls: Vec<crate::ToolCall>,
        usage: Usage,
    },
    /// The turn failed; `usage_limit` says the subscription's limit was
    /// reached, so a session waits instead of failing.
    Failed {
        message: String,
        usage_limit: bool,
    },
}

/// Serve `provider` on `listener` until the task is dropped.
pub async fn serve(provider: Arc<FakeProvider>, listener: UnixListener) {
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            return;
        };
        let provider = Arc::clone(&provider);
        tokio::spawn(async move {
            // A broken connection is the client's problem: it ends its turn.
            let _ = turn(&provider, stream).await;
        });
    }
}

async fn turn(provider: &FakeProvider, stream: UnixStream) -> std::io::Result<()> {
    let (read, mut write) = stream.into_split();
    let mut line = String::new();
    BufReader::new(read).read_line(&mut line).await?;
    let request: ChatRequest = serde_json::from_str(&line).map_err(std::io::Error::other)?;
    let (tx, mut rx) = mpsc::unbounded_channel();
    let reply = provider.stream(request, tx).await;
    while let Ok(text) = rx.try_recv() {
        send(&mut write, &Streamed::Delta { text }).await?;
    }
    let end = match reply {
        Ok(c) => Streamed::Done {
            text: c.text,
            tool_calls: c.tool_calls,
            usage: c.usage,
        },
        Err(e) => Streamed::Failed {
            usage_limit: matches!(e, LlmError::RateLimited { .. }),
            message: e.to_string(),
        },
    };
    send(&mut write, &end).await
}

async fn send(
    write: &mut tokio::net::unix::OwnedWriteHalf,
    line: &Streamed,
) -> std::io::Result<()> {
    let mut text = serde_json::to_string(line).map_err(std::io::Error::other)?;
    text.push('\n');
    write.write_all(text.as_bytes()).await
}

/// A [`Provider`] that asks a fake model served on `socket`.
#[derive(Debug)]
pub struct RemoteFake {
    pub socket: PathBuf,
}

#[async_trait::async_trait]
impl Provider for RemoteFake {
    fn name(&self) -> &'static str {
        "fake"
    }

    async fn stream(&self, req: ChatRequest, deltas: DeltaSender) -> Result<Completion, LlmError> {
        let lost = |e: std::io::Error| LlmError::Network(format!("the fake model: {e}"));
        let stream = UnixStream::connect(&self.socket).await.map_err(lost)?;
        let (read, mut write) = stream.into_split();
        let mut line = serde_json::to_string(&req)
            .map_err(|e| LlmError::Provider(format!("a request: {e}")))?;
        line.push('\n');
        write.write_all(line.as_bytes()).await.map_err(lost)?;
        let mut lines = BufReader::new(read).lines();
        while let Some(line) = lines.next_line().await.map_err(lost)? {
            let streamed: Streamed = serde_json::from_str(&line)
                .map_err(|e| LlmError::Provider(format!("the fake model: {e}")))?;
            match streamed {
                Streamed::Delta { text } => {
                    let _ = deltas.send(text);
                }
                Streamed::Done {
                    text,
                    tool_calls,
                    usage,
                } => {
                    return Ok(Completion {
                        text,
                        tool_calls,
                        usage,
                        finish_reason: None,
                    });
                }
                Streamed::Failed {
                    message,
                    usage_limit,
                } => {
                    return Err(if usage_limit {
                        LlmError::RateLimited { retry_after: None }
                    } else {
                        LlmError::Provider(message)
                    });
                }
            }
        }
        Err(LlmError::Network(
            "the fake model closed the turn early".into(),
        ))
    }
}
