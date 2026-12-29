//! A phone's entry into forged (docs/spec-relay.md §5).
//!
//! The read-only gate and the store of paired phones are built first,
//! without a socket or access to the daemon. Pairing, transport and dispatch
//! remain on card #206; the Unix socket and bot-session gates are
//! deliberately separate.

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "card #206: gate precedes the phone transport")
)]
mod calls;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "card #206: the store precedes the pairing")
)]
mod paired;
