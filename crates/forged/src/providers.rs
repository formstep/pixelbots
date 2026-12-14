//! Building the model provider a bot uses (spec §12).

use crate::platform::secrets;
use forge_llm::{FakeProvider, LlmError, OpenAiCompat, Provider};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

pub const KNOWN: &[&str] = &["xai", "fake"];

pub fn build(
    name: &str,
    data_dir: &Path,
    fake_delay: Duration,
) -> Result<Arc<dyn Provider>, LlmError> {
    match name {
        "fake" => Ok(Arc::new(FakeProvider::echo(fake_delay))),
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
