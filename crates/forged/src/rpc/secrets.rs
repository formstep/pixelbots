//! `secret.*`: store and remove API keys. Values come in, never go out.

use super::Failure;
use crate::daemon::Daemon;
use crate::platform::secrets;
use forge_proto::{SecretInfo, SecretNameParams, SecretSetParams, code};

pub fn set(daemon: &Daemon, p: SecretSetParams) -> Result<SecretInfo, Failure> {
    let source = secrets::set(&daemon.cfg.data_dir, &p.name, &p.value)
        .map_err(|e| Failure::new(code::INVALID_PARAMS, format!("{e:#}")))?;
    tracing::info!(name = %p.name, store = source.as_str(), "secret stored");
    Ok(SecretInfo {
        name: p.name,
        present: true,
        source: Some(source.as_str().into()),
    })
}

/// Which known secrets are present, and where from. Never the values.
pub fn list(daemon: &Daemon) -> Vec<SecretInfo> {
    crate::providers::keyed()
        .iter()
        .map(|name| {
            let found = secrets::get(&daemon.cfg.data_dir, name);
            SecretInfo {
                name: (*name).to_string(),
                present: found.is_some(),
                source: found.map(|(_, s)| s.as_str().to_string()),
            }
        })
        .collect()
}

pub fn delete(daemon: &Daemon, p: SecretNameParams) -> Result<SecretInfo, Failure> {
    secrets::delete(&daemon.cfg.data_dir, &p.name)
        .map_err(|e| Failure::new(code::INVALID_PARAMS, format!("{e:#}")))?;
    Ok(SecretInfo {
        present: secrets::get(&daemon.cfg.data_dir, &p.name).is_some(),
        source: None,
        name: p.name,
    })
}
