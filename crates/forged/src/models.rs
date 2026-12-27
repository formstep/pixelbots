//! Your choice for this factory on this Mac. Only a user post sets it.
//! A checkout or a bot message cannot opt you into a second subscription.

use crate::daemon::Daemon;
use std::{fs, io};

pub const HELP: &str = ":model codex gpt-6.1-sol · :model claude sonnet · :model default";

pub fn codex(model: Option<&str>) -> bool {
    model.is_some_and(|s| s.starts_with("gpt-"))
}

pub fn command(text: &str) -> bool {
    text.split_whitespace().next() == Some(":model")
}

fn parse(text: &str) -> Result<&str, &'static str> {
    let mut words = text.split_whitespace();
    match (words.next(), words.next(), words.next(), words.next()) {
        (Some(":model"), Some("default"), None, None) => Ok("default"),
        (Some(":model"), Some(provider), Some(name), None)
            if name.len() <= 80
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
                && match provider {
                    "codex" => name.starts_with("gpt-") && name.len() > 4,
                    "claude" => {
                        matches!(name, "opus" | "sonnet" | "haiku") || name.starts_with("claude-")
                    }
                    _ => false,
                } =>
        {
            Ok(name)
        }
        _ => Err(HELP),
    }
}

pub async fn choice(daemon: &Daemon, id: &str, change: Option<&str>) -> io::Result<Option<String>> {
    let path = daemon.cfg.data_dir.join(format!("model-{id}"));
    let tmp = path.with_extension(daemon.ids.new_uuid().to_string());
    let value = change.map(str::to_owned);
    tokio::task::spawn_blocking(move || {
        let text = if let Some(text) = value {
            parse(&text).map_err(io::Error::other)?;
            fs::write(&tmp, &text)?;
            fs::rename(tmp, path)?;
            text
        } else {
            match fs::read_to_string(path) {
                Ok(text) => text,
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(e),
            }
        };
        let name = parse(&text).map_err(io::Error::other)?;
        Ok((name != "default").then(|| name.to_owned()))
    })
    .await
    .map_err(io::Error::other)?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requires_one_matching_model_or_reset() {
        for bad in [
            ":model codex sonnet",
            ":model claude gpt-6.1-sol",
            ":model codex --help",
            ":model codex gpt-x --help",
            ":model other opus",
            ":model default x",
            ":model codex gpt-x/y",
            ":model codex gpt-",
            ":model",
        ] {
            parse(bad).unwrap_err();
        }
        assert_eq!(parse(":model codex gpt-6.1-sol"), Ok("gpt-6.1-sol"));
        assert_eq!(parse(":model claude opus"), Ok("opus"));
        assert_eq!(parse(":model default"), Ok("default"));
    }
}
