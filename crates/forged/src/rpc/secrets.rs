//! `secret.*`: store and remove secrets. Values come in, never go out.

use super::Failure;
use crate::daemon::Daemon;
use forge_proto::{SecretInfo, SecretNameParams, SecretSetParams, code};

fn refused(e: impl std::fmt::Display) -> Failure {
    Failure::new(code::INVALID_PARAMS, e.to_string())
}

pub fn set(daemon: &Daemon, p: SecretSetParams) -> Result<SecretInfo, Failure> {
    let store = &daemon.cfg.secrets;
    store.set(&p.name, &p.value).map_err(refused)?;
    tracing::info!(name = %p.name, store = store.as_str(), "secret stored");
    Ok(SecretInfo {
        name: p.name,
        present: true,
        source: Some(store.as_str().into()),
    })
}

/// Which known secrets are present, and where from. Never the values.
/// None is known by name yet: bots run on your Claude subscription, which
/// Claude Code keeps (ADR 0006); MCP servers' credentials come in M3.
pub fn list(_daemon: &Daemon) -> Vec<SecretInfo> {
    Vec::new()
}

pub fn delete(daemon: &Daemon, p: SecretNameParams) -> Result<SecretInfo, Failure> {
    let store = &daemon.cfg.secrets;
    store.delete(&p.name).map_err(refused)?;
    Ok(SecretInfo {
        present: store.get(&p.name).map_err(refused)?.is_some(),
        source: None,
        name: p.name,
    })
}
