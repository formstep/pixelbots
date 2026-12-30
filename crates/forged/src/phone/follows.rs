//! The events one phone follows (docs/spec-relay.md §5.6): one subscription
//! for each factory, what was missed first and then what happens.
//!
//! A phone that reads slowly is sent them later, and forged keeps few of
//! them meanwhile: each subscription goes on only when its line was taken,
//! and until then the events stay in the log.

use super::pieces::Pieces;
use super::{calls, until};
use crate::host::FactoryHost;
use crate::rpc;
use crate::server::{Subscription, next_delta};
use forge_phone::LINE;
use forge_proto::{Notification, encode, notify};
use forge_store::{Connection, StoreError, events};
use std::collections::BTreeMap;
use std::sync::Arc;
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_util::task::AbortOnDropHandle;

/// The bytes of events a subscription reads ahead, but for the last one.
const AHEAD: usize = 1 << 20;
/// The events it looks through at a time, those a phone isn't sent too.
const LOOKS: usize = 500;

pub(super) struct Follows {
    /// By the factory's id.
    by: BTreeMap<String, Following>,
    /// Subscriptions begun so far.
    begun: u64,
    out: mpsc::Sender<Note>,
    notes: mpsc::Receiver<Note>,
}

struct Following {
    number: u64,
    /// Held to end it.
    _task: AbortOnDropHandle<()>,
}

/// What a subscription has for the phone.
struct Note {
    of: u64,
    line: Result<String, StoreError>,
}

impl Follows {
    pub(super) fn none() -> Self {
        let (out, notes) = mpsc::channel(1);
        Self {
            by: BTreeMap::new(),
            begun: 0,
            out,
            notes,
        }
    }

    /// Follow what `begun` says, in place of the subscription to the same
    /// factory: nothing of that one comes any more.
    pub(super) fn begin(&mut self, begun: Subscription) {
        self.begun += 1;
        let factory = begun.host.id.clone();
        let out = Out {
            of: self.begun,
            to: self.out.clone(),
        };
        let task = tokio::spawn(async move {
            // The phone went, or the factory did.
            let _ = follow(begun, out).await;
        });
        let following = Following {
            number: self.begun,
            _task: AbortOnDropHandle::new(task),
        };
        self.by.insert(factory, following);
    }

    /// The next line for the phone. An error if some can't be read: the
    /// phone couldn't tell that they're missing. Dropped before, it loses
    /// nothing.
    pub(super) async fn next(&mut self) -> Result<String, StoreError> {
        loop {
            let note = self.notes.recv().await.expect("this holds a sender");
            if self.by.values().any(|its| its.number == note.of) {
                return note.line;
            }
        }
    }
}

/// Nobody follows any more, or there's nothing more to follow.
struct Gone;

struct Out {
    of: u64,
    to: mpsc::Sender<Note>,
}

impl Out {
    /// Hand over a line, and wait until it was taken.
    async fn hand(&self, line: Result<String, StoreError>) -> Result<(), Gone> {
        let note = Note { of: self.of, line };
        self.to.send(note).await.map_err(|_gone| Gone)?;
        // There's room for one, so there's some again once it was taken.
        self.to.reserve().await.map(drop).map_err(|_gone| Gone)
    }
}

/// Hand over the events after the cursor in order, then those that come and
/// what bots are writing.
async fn follow(begun: Subscription, out: Out) -> Result<(), Gone> {
    let Subscription {
        host,
        mut cursor,
        mut wake,
        mut deltas,
        ..
    } = begun;
    let mut pieces = Pieces::default();
    let mut is_behind = true;
    loop {
        while is_behind {
            let (after, whose) = (cursor, Arc::clone(&host));
            let read = host.store.read(move |c| Batch::after(c, &whose, after));
            let batch = match read.await {
                Ok(batch) => batch,
                Err(why) => return out.hand(Err(why)).await,
            };
            if let Some((seq, kind)) = &batch.too_long {
                tracing::warn!(factory = %host.id, seq, kind, "an event is too long for a phone");
            }
            for line in batch.lines {
                out.hand(Ok(line)).await?;
            }
            cursor = batch.to;
            is_behind = !batch.is_last;
        }
        tokio::select! {
            changed = wake.changed() => {
                changed.map_err(|_gone| Gone)?;
                is_behind = true;
            }
            Some(piece) = next_delta(&mut deltas), if pieces.has_room() => {
                pieces.add(piece, Instant::now());
            }
            () = until(pieces.due()) => {
                if let Some(piece) = pieces.take(Instant::now()) {
                    let run = piece.run_id.clone();
                    let line = encode(&Notification::new(notify::RUN_DELTA, piece));
                    out.hand(Ok(line)).await?;
                    pieces.went(&run, Instant::now());
                }
            }
        }
    }
}

/// Some events of the log.
struct Batch {
    /// Those a phone is sent.
    lines: Vec<String>,
    /// The last that was looked at.
    to: i64,
    /// There was none after it.
    is_last: bool,
    /// The number and kind of the last line, if no phone takes one that
    /// long: it closes the channel, each time the phone comes back.
    too_long: Option<(i64, String)>,
}

impl Batch {
    fn after(log: &Connection, host: &FactoryHost, after: i64) -> Result<Self, StoreError> {
        let mut batch = Self {
            lines: Vec::new(),
            to: after,
            is_last: false,
            too_long: None,
        };
        let mut bytes = 0;
        for _ in 0..LOOKS {
            // One at a time: a few hundred long ones would be much to hold.
            let Some(event) = events::after(log, batch.to, 1)?.pop() else {
                batch.is_last = true;
                break;
            };
            batch.to = event.seq;
            if !calls::event(&event.kind) {
                continue;
            }
            let kind = event.kind.clone();
            let record = rpc::event_record(host, event);
            let line = encode(&Notification::new(notify::EVENT, record));
            bytes += line.len();
            if line.trim_end().len() > LINE {
                batch.too_long = Some((batch.to, kind));
            }
            batch.lines.push(line);
            if bytes >= AHEAD {
                break;
            }
        }
        Ok(batch)
    }
}

#[cfg(test)]
mod tests;
