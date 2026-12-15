//! Pure domain logic for Forge (spec §14.3).
//!
//! This crate knows nothing about tokio, SQL, HTTP, MCP or the TUI. Everything
//! here is deterministic and fast to test: ids, the factory configuration and
//! its validation, the command parser, permission rules, run states and the
//! authorization model.

pub mod approval;
pub mod authz;
pub mod budget;
pub mod chat;
pub mod command;
pub mod config;
pub mod git;
pub mod ids;
pub mod permissions;
pub mod redact;
pub mod run;

pub use ids::{Clock, IdGen, RunId, Slug, SystemClock, UuidV7};
