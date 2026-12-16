//! The CLI's commands, grouped by what they act on.

pub mod admin;
pub mod approvals;
pub mod cards;
pub mod chat;
pub mod git;
pub mod mcp;
pub mod memory;
pub mod projects;
pub mod runs;

/// `--factory`, as the protocol's params expect it.
fn factory_params(factory: Option<String>) -> forge_proto::FactoryParams {
    forge_proto::FactoryParams { factory }
}
