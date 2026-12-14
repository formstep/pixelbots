//! Building the model provider a bot uses (spec §12).

use crate::daemon::DaemonConfig;
use crate::platform::secrets;
use forge_llm::{FakeProvider, LlmError, OpenAiCompat, Provider};
use std::path::Path;
use std::sync::Arc;

pub const KNOWN: &[&str] = &["xai", "fake"];

pub fn build(name: &str, cfg: &DaemonConfig) -> Result<Arc<dyn Provider>, LlmError> {
    let data_dir: &Path = &cfg.data_dir;
    match name {
        "fake" => Ok(match &cfg.fake {
            Some(scripted) => Arc::clone(scripted) as Arc<dyn Provider>,
            None => Arc::new(FakeProvider::echo(cfg.fake_delay)),
        }),
        "xai" => {
            let (key, _) = secrets::get(data_dir, "xai")
                .ok_or_else(|| LlmError::MissingKey("xai".into(), secrets::env_var("xai")))?;
            Ok(Arc::new(OpenAiCompat::xai(key)?))
        }
        other => Err(LlmError::Provider(format!(
            "unknown provider `{other}`; use one of: {}",
            KNOWN.join(", ")
        ))),
    }
}
