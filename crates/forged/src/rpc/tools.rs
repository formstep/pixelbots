//! `tool.*`: a bot's session asks for its tools and calls them (ADR 0006).
//!
//! The token names the session; the run driving it decides and runs each
//! call. Only the server's session connections get here.

use super::Failure;
use crate::daemon::Daemon;
use crate::sessions::{Link, SessionCall};
use forge_proto::{ToolCallParams, ToolCallResult, ToolList, code};
use tokio::sync::oneshot;

fn link(daemon: &Daemon, token: &str) -> Result<Link, Failure> {
    daemon.sessions.get(token).ok_or_else(|| {
        Failure::new(
            code::FORBIDDEN,
            "this session has ended; its tools can't be called",
        )
    })
}

fn ended() -> Failure {
    Failure::new(code::FORBIDDEN, "this session has ended")
}

pub async fn list(daemon: &Daemon, token: &str) -> Result<ToolList, Failure> {
    let link = link(daemon, token)?;
    let (reply, answer) = oneshot::channel();
    link.calls
        .send(SessionCall::List { reply })
        .map_err(|_closed| ended())?;
    let tools = answer.await.map_err(|_dropped| ended())?;
    Ok(ToolList { tools })
}

pub async fn call(
    daemon: &Daemon,
    token: &str,
    p: ToolCallParams,
) -> Result<ToolCallResult, Failure> {
    let link = link(daemon, token)?;
    let (reply, answer) = oneshot::channel();
    link.calls
        .send(SessionCall::Call {
            name: p.name,
            arguments: p.arguments,
            reply,
        })
        .map_err(|_closed| ended())?;
    answer.await.map_err(|_dropped| ended())
}
