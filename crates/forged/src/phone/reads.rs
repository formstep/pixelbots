//! What answers the reads that the gate of `calls` let through
//! (docs/spec-relay.md §5.4): the handlers a client on this Mac has.
//!
//! It doesn't look at what's asked again: only `channels` calls it, with
//! what the gate gave it.

use crate::daemon::Daemon;
use crate::rpc::{self, Failure};
use crate::server::Subscription;
use forge_proto::{Request, RpcError, code, method};
use serde_json::Value;
use std::pin::Pin;
use std::sync::Arc;

/// What a read comes to.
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

/// What comes of a read, whenever it does.
pub(super) type Reading = Pin<Box<dyn Future<Output = Result<Answer, RpcError>> + Send>>;

pub(super) trait Reads: Send + Sync {
    /// The answer to `req` of phone `number`. It may take long: that holds
    /// up nothing else. When the phone goes, it's dropped.
    fn answer(&self, number: u32, req: Request) -> Reading;
}

/// forged's own handlers.
pub(super) struct Handlers(pub(super) Arc<Daemon>);

impl Reads for Handlers {
    fn answer(&self, _: u32, req: Request) -> Reading {
        let daemon = Arc::clone(&self.0);
        Box::pin(async move {
            if req.method != method::SUBSCRIBE {
                let result = rpc::handle(&daemon, &req.method, req.params).await;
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
}
