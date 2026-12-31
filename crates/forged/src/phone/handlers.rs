//! What does the calls that the gate of `calls` let through
//! (docs/spec-relay.md §5.4): the handlers a client on this Mac has, told
//! that a phone asks. A write gets to them by way of `writes`.
//!
//! It doesn't look at what's asked again: only `channels` calls it, with
//! what the gate gave it.

use super::writes::{Write, Writes};
use crate::daemon::Daemon;
use crate::rpc::{self, Failure};
use crate::server::Subscription;
use forge_core::caller::Caller;
use forge_proto::{Request, RpcError, code, method};
use serde_json::Value;
use std::pin::Pin;
use std::sync::Arc;

/// What a call comes to.
pub(super) struct Answer {
    pub(super) result: Value,
    /// The events to follow once that's said, if it asked for some.
    pub(super) events: Option<Subscription>,
}

impl From<Value> for Answer {
    fn from(result: Value) -> Self {
        Self {
            result,
            events: None,
        }
    }
}

/// What comes of a call, whenever it does.
pub(super) type Called = Pin<Box<dyn Future<Output = Result<Answer, RpcError>> + Send>>;

/// Whoever does a phone's calls.
pub(super) trait Calls: Send + Sync {
    /// The answer to the read `req` of phone `number`. It may take long:
    /// that holds up nothing else. When the phone goes, it's dropped.
    fn read(&self, number: u32, req: Request) -> Called;

    /// Do `write` of phone `number`. It goes on when the phone goes: only
    /// the wait for its answer is dropped.
    fn write(&self, number: u32, write: Write) -> Called;
}

/// forged's own handlers.
pub(super) struct Handlers {
    daemon: Arc<Daemon>,
    writes: Arc<Writes>,
}

impl Handlers {
    pub(super) fn new(daemon: Arc<Daemon>) -> Self {
        let writes = Arc::default();
        Self { daemon, writes }
    }
}

impl Calls for Handlers {
    fn read(&self, number: u32, req: Request) -> Called {
        let daemon = Arc::clone(&self.daemon);
        Box::pin(async move {
            if req.method != method::SUBSCRIBE {
                let by = Caller::Phone(number);
                let result = rpc::handle(&daemon, &req.method, req.params, by).await;
                return result.map(Answer::from).map_err(Failure::into_rpc);
            }
            let begun = Subscription::begin(&daemon, req.params).await?;
            let result = serde_json::to_value(&begun.result);
            Ok(Answer {
                result: result.map_err(|why| RpcError::new(code::INTERNAL, why.to_string()))?,
                events: Some(begun),
            })
        })
    }

    fn write(&self, number: u32, write: Write) -> Called {
        self.writes.begin(&self.daemon, number, write)
    }
}
