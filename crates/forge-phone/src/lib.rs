//! The connection between a phone and a Mac (docs/spec-relay.md §4), the same
//! code at both ends: the keys, the pairing code, the relay's wire and the
//! bytes an answer signs.
//!
//! It has no socket, clock or thread: bytes are handed in and taken out. It
//! knows nothing of Forge, so it doesn't say what a phone may do; forged
//! does. This is code that limits who reaches bots: each thing it refuses
//! has a test.

pub mod answer;
pub mod keys;
pub mod pairing;
pub mod relay;
