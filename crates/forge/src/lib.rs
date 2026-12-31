//! The Forge client library: a connection to forged and terminal-safe text.
//!
//! The `forge` binary (CLI, later the TUI) is built on this; tests drive the
//! daemon through it too, so they use the same path people do.

pub mod arrivals;
pub mod asks;
pub mod builds;
pub mod cards;
pub mod client;
pub mod columns;
pub mod faces;
pub mod folders;
pub mod glyphs;
pub mod memories;
pub mod mentions;
pub mod pairing;
pub mod routines;
pub mod runs;
pub mod templates;
pub mod text;
pub mod web;
pub mod when;
pub mod works;

pub use client::{Client, ClientError};
