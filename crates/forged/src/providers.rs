//! Building the model provider a bot uses (spec §12).

use crate::daemon::DaemonConfig;
use crate::platform::secrets;
use forge_llm::{Auth, ENDPOINTS, FakeProvider, LlmError, OpenAiCompat, Provider};
use std::sync::Arc;

/// The provider names `forge.toml` may use: every known endpoint, and
/// `fake` (no model is called).
pub fn known() -> Vec<&'static str> {
    ENDPOINTS.iter().map(|e| e.name).chain(["fake"]).collect()
}

/// The providers that need a key you set with `forge secret set`.
pub fn keyed() -> Vec<&'static str> {
    ENDPOINTS
        .iter()
        .filter(|e| e.auth == Auth::ApiKey)
        .map(|e| e.name)
        .collect()
}

pub fn build(name: &str, cfg: &DaemonConfig) -> Result<Arc<dyn Provider>, LlmError> {
    if name == "fake" {
        return Ok(match &cfg.fake {
            Some(scripted) => Arc::clone(scripted) as Arc<dyn Provider>,
            None => Arc::new(FakeProvider::echo(cfg.fake_delay)),
        });
    }
    let endpoint = forge_llm::endpoint(name).ok_or_else(|| {
        LlmError::Provider(format!(
            "unknown provider `{name}`; use one of: {}",
            known().join(", ")
        ))
    })?;
    let key = match endpoint.auth {
        Auth::Local => None,
        Auth::ApiKey => {
            let (key, _) = secrets::get(&cfg.data_dir, name)
                .ok_or_else(|| LlmError::MissingKey(name.into(), secrets::env_var(name)))?;
            Some(key)
        }
    };
    Ok(Arc::new(OpenAiCompat::for_endpoint(endpoint, key)?))
}
