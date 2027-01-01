//! Your choice for this factory on this Mac. Only a user post switches providers.
//! A checkout or a bot message cannot opt you into a second subscription.

use crate::daemon::Daemon;
use std::{fs, io};

pub const HELP: &str =
    ":model codex gpt-6.1-sol · :model claude sonnet · :model default · :model @bot";

pub fn codex(model: Option<&str>) -> bool {
    model.is_some_and(|s| s.starts_with("gpt-"))
}

/// The exact command a settings client can send to restore this choice.
pub fn selection(model: Option<&str>) -> String {
    match model {
        None => ":model default".into(),
        Some(name) if codex(model) => format!(":model codex {name}"),
        Some(name) => format!(":model claude {name}"),
    }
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

/// Refuse merging a rename with an existing personal model pin.
pub async fn unused_bot(daemon: &Daemon, factory: &str, bot: &str) -> io::Result<()> {
    let path = daemon.cfg.data_dir.join(format!("model-{factory}@{bot}"));
    match tokio::fs::symlink_metadata(path).await {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
        Ok(_) => Err(io::Error::other(
            "the new bot id already has a model pin; choose another name",
        )),
    }
}

/// Move an individual model pin with its bot; retrying after a crash is a
/// no-op. The destination was checked before the rename journal was made.
pub async fn rename_bot(daemon: &Daemon, factory: &str, old: &str, new: &str) -> io::Result<()> {
    let old = daemon.cfg.data_dir.join(format!("model-{factory}@{old}"));
    let new = daemon.cfg.data_dir.join(format!("model-{factory}@{new}"));
    match tokio::fs::symlink_metadata(&old).await {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
        Ok(metadata) if metadata.is_file() => {
            if tokio::fs::symlink_metadata(&new).await.is_ok() {
                return Err(io::Error::other("the new bot id already has a model pin"));
            }
            tokio::fs::rename(old, new).await
        }
        Ok(_) => Err(io::Error::other("the bot model pin isn't a plain file")),
    }
}

/// The provider remains a factory decision. A pin for a different provider
/// sleeps until the operator switches back. Both ids are validated slugs,
/// so the separator cannot collide with a factory or another bot.
pub async fn for_run(daemon: &Daemon, id: &str, bot: &str) -> io::Result<Option<String>> {
    let selected = choice(daemon, id, None).await?;
    let pin = choice(daemon, &format!("{id}@{bot}"), None).await?;
    Ok(effective(selected, pin))
}

fn effective(selected: Option<String>, pin: Option<String>) -> Option<String> {
    match (selected, pin) {
        (Some(factory), Some(bot)) if codex(Some(&factory)) == codex(Some(&bot)) => Some(bot),
        (factory, _) => factory,
    }
}

/// Handle a bot-specific command before the normal factory-wide command.
/// Reuse the same validation and atomic store. A post never starts the bot.
pub async fn bot_command(
    daemon: &Daemon,
    id: &str,
    factory: &forge_core::config::Factory,
    text: &str,
) -> io::Result<Option<String>> {
    let mut words = text.split_whitespace().skip(1);
    let Some(bot) = words.next().and_then(|word| word.strip_prefix('@')) else {
        return Ok(None);
    };
    let config = factory
        .bots
        .get(bot)
        .ok_or_else(|| io::Error::other("unknown bot id"))?;
    let usage = "use :model @bot, :model @bot codex gpt-6.3-astra, :model @bot claude opus or :model @bot default";
    let change = match (words.next(), words.next(), words.next()) {
        (None, None, None) => None,
        (Some("default"), None, None) => Some(":model default".to_owned()),
        (Some(provider @ ("codex" | "claude")), Some(model), None) => {
            Some(format!(":model {provider} {model}"))
        }
        _ => return Err(io::Error::other(usage)),
    };
    let selected = choice(daemon, id, None).await?;
    let pin = choice(daemon, &format!("{id}@{bot}"), change.as_deref()).await?;
    let detail = match &pin {
        None => "inherits factory".to_owned(),
        Some(model) if selected.is_some() && codex(selected.as_deref()) == codex(Some(model)) => {
            "individual model".to_owned()
        }
        Some(model) => format!("{model} inactive with this factory setting"),
    };
    let name = effective(selected, pin)
        .or_else(|| crate::context::model(factory, config))
        .unwrap_or_else(|| "Claude default".into());
    Ok(Some(format!(":model @{bot} · {name} · {detail}")))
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

    #[test]
    fn a_pin_cannot_select_a_provider() {
        let sol = Some("gpt-6.1-sol".to_owned());
        let astra = Some("gpt-6.3-astra".to_owned());
        let opus = Some("opus".to_owned());
        assert_eq!(effective(sol.clone(), astra.clone()), astra);
        assert_eq!(effective(sol.clone(), None), sol);
        assert_eq!(effective(sol.clone(), opus.clone()), sol);
        assert_eq!(effective(opus.clone(), astra.clone()), opus);
        assert_eq!(effective(None, astra), None);
    }
}
