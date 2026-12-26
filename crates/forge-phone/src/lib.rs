//! The connection between a phone and a Mac (docs/spec-relay.md §4), the same
//! code at both ends: TLS with both keys pinned, the pairing code, the
//! relay's wire and the bytes an answer signs.
//!
//! It has no socket, clock or thread but in `link`: bytes are handed in and
//! taken out. It knows nothing of Forge, so it doesn't say what a phone may
//! do; forged does. This is code that limits who reaches bots: each thing
//! it refuses has a test.

pub mod answer;
mod channel;
pub mod keys;
#[cfg(feature = "link")]
pub mod link;
pub mod pairing;
pub mod relay;
mod tls;

pub use channel::{Channel, Error, LINE, WAITING};
pub use tls::Peer;
