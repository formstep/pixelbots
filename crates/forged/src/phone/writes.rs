//! A phone's write is done once (docs/spec-relay.md §5.5), and only so many
//! are in a minute (§5.7).
//!
//! The id the phone gave it is kept in its factory's database before the
//! write is done, and its result after. The same id again gets that result,
//! and while the first is being done, waits for it. A write that's refused
//! did nothing, so its id is forgotten; one that Forge failed at (`INTERNAL`)
//! may be half done, and its id stays without a result. Once begun, a write is
//! done to the end, also when its phone leaves or is removed meanwhile: it
//! belongs to what `Phones::leave` waits for, not to the phone's channel.

use super::handlers::{Answer, Called};
use super::{conflict, invalid};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::rpc::{self, Failure};
use forge_core::digest::sha256_hex;
use forge_core::ids::is_uuid;
use forge_proto::{Request, RpcError, code, method};
use forge_store::phone_requests::{self, Known, RequestKey};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use tokio::time::Instant;

/// A write the gate let through, its `request_id` taken out of its params:
/// the handlers' types refuse a field they don't know.
#[derive(Debug, Clone)]
pub(super) struct Write {
    pub(super) req: Request,
    pub(super) request_id: String,
}

impl Write {
    pub(super) fn read(req: &Request) -> Result<Self, RpcError> {
        let mut req = req.clone();
        let params = req.params.as_object_mut();
        let id = params.and_then(|params| params.remove("request_id"));
        let id = id.as_ref().and_then(Value::as_str);
        let id = id.filter(|id| is_uuid(id));
        let request_id = id.ok_or_else(|| invalid("a phone's write needs a request_id"))?;
        Ok(Self {
            request_id: request_id.to_string(),
            req,
        })
    }

    /// What it asks for: another write under its id has another.
    fn digest(&self) -> String {
        let asked = Value::from(vec![
            Value::from(self.req.method.as_str()),
            self.req.params.clone(),
        ]);
        sha256_hex(asked.to_string().as_bytes())
    }
}

/// The writes of all phones, for as long as forged runs: a phone that
/// connects anew gets no new minute.
#[derive(Default)]
pub(super) struct Writes {
    minutes: Mutex<Minutes>,
    turns: Mutex<Turns>,
}

/// Who does a write now, by its factory and its id.
type Turns = HashMap<(String, RequestKey), Weak<tokio::sync::Mutex<()>>>;

impl Writes {
    /// Do `write` of phone `number`, unless it's done already. Dropped, only
    /// the wait for it ends.
    pub(super) fn begin(
        self: &Arc<Self>,
        daemon: &Arc<Daemon>,
        number: u32,
        write: Write,
    ) -> Called {
        let (writes, its) = (Arc::clone(self), Arc::clone(daemon));
        let doing = async move { writes.once(&its, number, write).await };
        let doing = daemon.phones.serving.spawn(doing);
        Box::pin(async move {
            doing.await.unwrap_or_else(|why| {
                tracing::error!(number, "a phone's write broke off: {why}");
                Err(RpcError::new(code::INTERNAL, "Forge failed at it"))
            })
        })
    }

    async fn once(
        &self,
        daemon: &Arc<Daemon>,
        number: u32,
        write: Write,
    ) -> Result<Answer, RpcError> {
        let may = self.minutes().take(number, Instant::now());
        if !may {
            let why = "too many requests; wait a minute";
            return Err(RpcError::new(code::TOO_MANY, why));
        }
        let factory = write.req.params.get("factory").and_then(Value::as_str);
        // These controls must name their factory before their request_id
        // can be journaled in that factory's store (never the default's).
        if matches!(
            write.req.method.as_str(),
            method::FACTORY_PAUSE | method::FACTORY_RESUME
        ) && factory.is_none_or(str::is_empty)
        {
            return Err(invalid("name the factory explicitly"));
        }
        let host = rpc::host(daemon, factory).map_err(Failure::into_rpc)?;
        let digest = write.digest();
        let request_id = write.request_id;
        let key = RequestKey {
            phone: number,
            request_id: request_id.clone(),
        };
        let turn = self.turn(&host, &key);
        let _until_done = turn.lock().await;
        let begun = key.clone();
        let known = host
            .write(daemon.now_ms(), move |tx| {
                phone_requests::begin(tx, &begun, &digest)
            })
            .await;
        match known.map_err(|e| Failure::from(e).into_rpc())? {
            Known::New => {}
            Known::Done(result) => {
                let result: Result<Value, _> = serde_json::from_str(&result);
                let result = result.map_err(|e| RpcError::new(code::INTERNAL, e.to_string()))?;
                return Ok(result.into());
            }
            Known::Another => {
                return Err(conflict("this request_id was used for another request"));
            }
            Known::Unfinished => {
                return Err(conflict(
                    "Forge stopped or failed while it did this; look whether it was done before \
                     you send it again",
                ));
            }
        }
        let Request { method, params, .. } = write.req;
        let by = (number, request_id);
        let done = rpc::write_from_phone(daemon, &method, params, by).await;
        let done = done.map_err(Failure::into_rpc);
        if let Err(why) = &done
            && why.code == code::INTERNAL
        {
            // Some of it may be done: its id stays, without a result.
            tracing::error!(number, method, error = %why.message, "a phone's write failed");
            return done.map(Answer::from);
        }
        let result = done.as_ref().ok().map(Value::to_string);
        let kept = host
            .write(daemon.now_ms(), move |tx| match &result {
                Some(result) => phone_requests::done(tx, &key, result),
                None => phone_requests::refused(tx, &key),
            })
            .await;
        if let Err(e) = kept {
            // Sent again, it's refused as one that nobody knows the end of.
            tracing::error!(number, method, error = %e, "what came of a phone's write isn't kept");
        }
        done.map(Answer::from)
    }

    fn minutes(&self) -> std::sync::MutexGuard<'_, Minutes> {
        self.minutes.lock().expect("the phones' minutes")
    }

    /// What whoever does the write `key` holds until it's done.
    fn turn(&self, host: &FactoryHost, key: &RequestKey) -> Arc<tokio::sync::Mutex<()>> {
        let mut turns = self.turns.lock().expect("the writes being done");
        turns.retain(|_, turn| turn.strong_count() > 0);
        let turn = turns.entry((host.id.clone(), key.clone())).or_default();
        turn.upgrade().unwrap_or_else(|| {
            let new = Arc::default();
            *turn = Arc::downgrade(&new);
            new
        })
    }
}

/// The writes a phone may send in [`MINUTE`].
const IN_A_MINUTE: usize = 60;
const MINUTE: Duration = Duration::from_secs(60);

/// When each phone's last writes came, the oldest first.
#[derive(Debug, Default)]
struct Minutes(HashMap<u32, VecDeque<Instant>>);

impl Minutes {
    /// Whether phone `number` may write at `now`; then it's counted. One
    /// that's refused isn't, or a phone that goes on trying never may again.
    fn take(&mut self, number: u32, now: Instant) -> bool {
        let came = self.0.entry(number).or_default();
        while came.front().is_some_and(|at| *at + MINUTE <= now) {
            came.pop_front();
        }
        let may = came.len() < IN_A_MINUTE;
        if may {
            came.push_back(now);
        }
        may
    }
}

#[cfg(test)]
mod tests;
