//! The bots' sessions forged is running, by token (ADR 0006).
//!
//! A session's MCP server (`forged mcp`) says hello with the token forged
//! made for it, and its `tool.*` calls go to the run that owns the token.
//! The token is dropped when the session ends, so an old one is refused.

use forge_proto::{ToolCallResult, ToolInfo};
use serde_json::Value;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::Read as _;
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, oneshot};

/// A tool request from a session, for the run driving it.
#[derive(Debug)]
pub enum SessionCall {
    List {
        reply: oneshot::Sender<Vec<ToolInfo>>,
    },
    Call {
        name: String,
        arguments: Value,
        reply: oneshot::Sender<ToolCallResult>,
    },
}

/// Where a session's requests go.
#[derive(Debug, Clone)]
pub struct Link {
    pub run_id: String,
    pub calls: mpsc::UnboundedSender<SessionCall>,
}

#[derive(Debug, Default)]
pub struct Sessions {
    open: Mutex<HashMap<String, Link>>,
}

impl Sessions {
    /// Open a session for a run: its token, valid until the guard drops.
    pub fn open(self: &Arc<Self>, link: Link) -> std::io::Result<Open> {
        let token = token()?;
        self.open
            .lock()
            .map_err(|_poisoned| std::io::Error::other("the session table is poisoned"))?
            .insert(token.clone(), link);
        Ok(Open {
            sessions: Arc::clone(self),
            token,
        })
    }

    /// The session a token belongs to, while it's open.
    pub fn get(&self, token: &str) -> Option<Link> {
        self.open.lock().ok()?.get(token).cloned()
    }
}

/// An open session's token; dropping it ends the session's access.
#[derive(Debug)]
pub struct Open {
    sessions: Arc<Sessions>,
    pub token: String,
}

impl Drop for Open {
    fn drop(&mut self) {
        if let Ok(mut open) = self.sessions.open.lock() {
            open.remove(&self.token);
        }
    }
}

/// 32 random bytes, as hex.
fn token() -> std::io::Result<String> {
    let mut bytes = [0u8; 32];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().fold(String::with_capacity(64), |mut hex, b| {
        let _ = write!(hex, "{b:02x}");
        hex
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_works_only_while_its_session_is_open() {
        let sessions = Arc::new(Sessions::default());
        let (calls, _rx) = mpsc::unbounded_channel();
        let link = Link {
            run_id: "r1".into(),
            calls,
        };
        let a = sessions.open(link.clone()).expect("a session");
        let b = sessions.open(link).expect("another");
        assert_ne!(a.token, b.token);
        assert_eq!(a.token.len(), 64);
        assert!(sessions.get(&a.token).is_some());
        assert!(sessions.get("").is_none());
        assert!(sessions.get(&a.token[..63]).is_none());
        let old = a.token.clone();
        drop(a);
        assert!(sessions.get(&old).is_none(), "an ended session's token");
        assert!(sessions.get(&b.token).is_some());
    }
}
