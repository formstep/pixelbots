//! Pairing a phone, as the calls to forged and what a person is asked in
//! between (docs/spec-relay.md §4.5). The command line asks at a terminal,
//! tests without one.

use crate::{Client, ClientError};
use forge_proto::{
    PhonePairAsks, PhonePairConfirmParams, PhonePairConfirmed, PhonePairParams,
    PhonePairStartParams, PhonePairStarted, PhonePassNeeded, method,
};
use std::io;

/// Whoever pairs a phone at this Mac.
pub trait Person {
    /// The pass of `relay`, which is needed because of `why`.
    fn pass(&mut self, relay: &str, why: &str) -> io::Result<String>;

    /// Show the code a phone has to be given.
    fn show(&mut self, code: &str);

    /// Whether the phone in your hand shows the digits of the one that asks.
    fn is_theirs(&mut self, asks: &PhonePairAsks) -> io::Result<bool>;
}

#[derive(Debug, thiserror::Error)]
pub enum PairError {
    #[error(transparent)]
    Forged(#[from] ClientError),
    #[error("can't ask you: {0}")]
    Person(#[from] io::Error),
}

/// Pair a phone through `relay`, or the paired phones' one. Its number, once
/// it came back and that's saved; `None`: you refused it.
///
/// A person who can't be asked refuses.
pub async fn pair(
    client: &Client,
    relay: Option<String>,
    person: &mut impl Person,
) -> Result<Option<u32>, PairError> {
    let PhonePairStarted { pairing, code, .. } = start(client, relay, person).await?;
    person.show(&code);
    let wait = PhonePairParams {
        pairing: pairing.clone(),
    };
    let asks: PhonePairAsks = client.call(method::PHONE_PAIR_WAIT, wait).await?;
    let answer = person.is_theirs(&asks);
    let confirm = PhonePairConfirmParams {
        pairing,
        yes: matches!(answer, Ok(true)),
    };
    let done: PhonePairConfirmed = client.call(method::PHONE_PAIR_CONFIRM, confirm).await?;
    answer?;
    Ok(done.number)
}

/// Open a pairing. A pass is asked for once at most, and goes to forged for
/// the relay it was asked for.
async fn start(
    client: &Client,
    relay: Option<String>,
    person: &mut impl Person,
) -> Result<PhonePairStarted, PairError> {
    let first = PhonePairStartParams { relay, pass: None };
    let refused = match client.call(method::PHONE_PAIR_START, first).await {
        Err(ClientError::Rpc(refused)) => refused,
        started => return Ok(started?),
    };
    let needed = refused.data.clone().map(serde_json::from_value);
    let Some(Ok(PhonePassNeeded { needs_pass_for })) = needed else {
        return Err(ClientError::Rpc(refused).into());
    };
    let pass = person.pass(&needs_pass_for, &refused.message)?;
    let again = PhonePairStartParams {
        relay: Some(needs_pass_for),
        pass: Some(pass),
    };
    Ok(client.call(method::PHONE_PAIR_START, again).await?)
}
