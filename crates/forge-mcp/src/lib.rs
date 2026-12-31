//! Forge's MCP client (spec §11), on the official Rust MCP SDK (`rmcp`),
//! which nothing outside this crate sees: local servers over stdio, each in a
//! process group of its own with only the environment it's given, and remote
//! ones over Streamable HTTP; a supervisor that keeps one instance of each
//! server, or one per run, and starts it again when it stops; OAuth sign-in
//! for remote ones; and each tool's hash, so forged notices when a server
//! changes what a tool says it does.

mod auth;
mod bounded;
mod child;
mod connection;
pub mod fake;
mod here;
pub mod http;
mod requests;
mod signed;
mod stderr;
mod supervisor;
mod tool;

pub use auth::{Credentials, SignIn};
pub use child::{Care, Ends, Launch};
pub use connection::{Connection, Remote, RemoteAuth, Transport};
pub use stderr::Clear;
pub use supervisor::{Fence, Instance, Limits, Status, Supervisor};
pub use tool::{Called, Content, Tool, hash};

use std::time::Duration;

/// Why a server couldn't be used.
#[derive(Debug, thiserror::Error)]
pub enum McpError {
    /// It didn't start or connect.
    #[error("it didn't start: {0}")]
    Start(String),
    /// A request to it failed.
    #[error("it failed: {0}")]
    Failed(String),
    /// It didn't list its tools, though it still answers.
    #[error("it didn't list its tools: {0}")]
    NotListed(String),
    #[error("it didn't answer within {}s", .0.as_secs())]
    TimedOut(Duration),
    /// It failed lately and isn't started again yet.
    #[error("{why}; Forge starts it again in {}s", .retry_in.as_secs().max(1))]
    Down { why: String, retry_in: Duration },
    /// It takes an OAuth sign-in, and none is kept for it.
    #[error("Forge isn't signed in to it")]
    SignedOut,
    /// Signing in to it didn't work.
    #[error("signing in failed: {0}")]
    SignIn(String),
    /// It was stopped after what it's given was read: it was connected
    /// again, or disconnected.
    #[error("it was connected again or disconnected as it was about to start; try again")]
    Stopped,
}
