//! `phone.*` (docs/spec-relay.md §5.9): pairing a phone, listing those that
//! are, removing one and saying what they may answer, from this Mac alone.
//! `server` refuses them on a bot's session, and no list of a phone's calls
//! has them.

use super::{Failure, admitting};
use crate::daemon::Daemon;
use forge_proto::{
    PhonePairAsks, PhonePairConfirmParams, PhonePairConfirmed, PhonePairParams,
    PhonePairStartParams, PhonePairStarted, PhoneRemoveParams, PhoneRemoved, PhoneSetParams,
    PhoneStatus,
};

pub async fn start(daemon: &Daemon, p: PhonePairStartParams) -> Result<PhonePairStarted, Failure> {
    admitting(daemon)?;
    let phones = &daemon.phones;
    Ok(phones.start(p.relay.as_deref(), p.pass.as_deref()).await?)
}

pub async fn wait(daemon: &Daemon, p: PhonePairParams) -> Result<PhonePairAsks, Failure> {
    Ok(daemon.phones.asks(&p.pairing).await?)
}

pub async fn confirm(
    daemon: &Daemon,
    p: PhonePairConfirmParams,
) -> Result<PhonePairConfirmed, Failure> {
    Ok(daemon.phones.confirm(&p.pairing, p.yes).await?)
}

pub async fn cancel(daemon: &Daemon, p: PhonePairParams) -> Result<(), Failure> {
    Ok(daemon.phones.cancel(&p.pairing).await?)
}

pub async fn status(daemon: &Daemon) -> Result<PhoneStatus, Failure> {
    Ok(daemon.phones.listed().await?)
}

/// Also while forged drains: who's to be shut out doesn't wait for that.
pub async fn remove(daemon: &Daemon, p: PhoneRemoveParams) -> Result<PhoneRemoved, Failure> {
    Ok(daemon.phones.remove(p.number).await?)
}

/// Also while forged drains, as [`remove`].
pub async fn set(daemon: &Daemon, p: PhoneSetParams) -> Result<(), Failure> {
    let phones = &daemon.phones;
    Ok(phones.take_signed_answers(p.signed_answers).await?)
}
