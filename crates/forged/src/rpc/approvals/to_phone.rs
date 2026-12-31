//! What waits on you, for a paired phone (docs/spec-relay.md §6.2): the asks
//! as the Mac's clients get them, with the hash an answer signs, and an
//! answer with its signature taken out. What a phone may answer is
//! [`crate::phone::answers`]' to say.

use super::Failure;
use super::shown::as_sent;
use crate::daemon::Daemon;
use crate::phone::answers::{self, Answerer, SignedRequest};
use crate::rpc::{host, params};
use forge_proto::phone::PhoneApproval;
use forge_proto::{ApprovalInfo, ApprovalListParams, ApprovalParams};
use serde_json::Value;
use std::sync::Arc;

/// [`super::list`], as a phone gets it.
pub async fn list(daemon: &Daemon, p: ApprovalListParams) -> Result<Vec<PhoneApproval>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let asks = super::listed(daemon, &host, &p).await?;
    let asks = asks.into_iter().map(|ask| with_hash(&host.id, ask));
    Ok(asks.collect())
}

/// [`super::get`], as a phone gets it.
pub async fn get(daemon: &Daemon, p: ApprovalParams) -> Result<PhoneApproval, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let (ask, run) = super::find(&host, p.id).await?;
    let ask = as_sent((daemon, &host), &ask, run.as_ref()).await;
    Ok(with_hash(&host.id, ask))
}

fn with_hash(factory: &str, info: ApprovalInfo) -> PhoneApproval {
    let shown = answers::shown(factory, &info).map(|hash| hash.to_string());
    PhoneApproval { info, shown }
}

/// [`super::resolve`], of the phone with this number in the write with this
/// id. What it signed is no field of the answer: it's taken out before the
/// answer's own type reads the rest.
pub async fn resolve(
    daemon: &Arc<Daemon>,
    mut answer: Value,
    (number, request_id): (u32, String),
) -> Result<ApprovalInfo, Failure> {
    let signed = answer
        .as_object_mut()
        .and_then(|fields| fields.remove("signed"));
    let signed = signed
        .map(params)
        .transpose()?
        .map(|signed| SignedRequest { signed, request_id });
    super::resolve(daemon, params(answer)?, Answerer::Phone { number, signed }).await
}
