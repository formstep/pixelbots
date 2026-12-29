//! A phone's entry into forged (docs/spec-relay.md §5).
//!
//! The read-only gate, the store of paired phones, the Mac's keys, the
//! relay's pass and the rules of a pairing are built first, without a socket
//! or access to the daemon. Transport and dispatch remain on card #206; the
//! Unix socket and bot-session gates are deliberately separate.

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "card #206: gate precedes the phone transport")
)]
mod calls;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "card #206: the keys precede the pairing")
)]
mod keys;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "card #206: the store precedes the pairing")
)]
mod paired;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "card #206: the pairing precedes the link")
)]
mod pairing;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "card #206: the pass precedes the link")
)]
mod pass;
