//! `phone.pair.*` (docs/spec-relay.md §5.9): pairing a phone, from this Mac
//! alone. `server` refuses them on a bot's session, and no list of a phone's
//! calls has them.

use super::{Failure, admitting};
use crate::daemon::Daemon;
use forge_proto::{
    PhonePairAsks, PhonePairConfirmParams, PhonePairConfirmed, PhonePairParams,
    PhonePairStartParams, PhonePairStarted,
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
