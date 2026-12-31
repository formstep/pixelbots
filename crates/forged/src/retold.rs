//! What a bot of the factory is told, and new instructions a bot proposes for
//! it (ADR 51): the one file that holds them, as it is now, against what you
//! were asked about.

use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::inside::{self, ReadError};
use crate::plans::in_use;
use crate::redaction;
use forge_core::approval::{BotChangeAsk, Was};
use forge_core::config::{Bot, MAX_GUARDED};
use forge_core::diff::Change;
use forge_core::redact::Redactor;

/// What `bot` is told now, and in which file, or why there's none that Forge
/// would change.
pub async fn told(host: &FactoryHost, bot: &str) -> Result<(String, String), String> {
    let loaded = in_use(host)?;
    let found = loaded.factory.bots.get(bot);
    let file = file(found.ok_or_else(|| format!("there's no bot called `{bot}`"))?)?;
    let (root, rel) = (host.path.clone(), file.clone());
    let read = tokio::task::spawn_blocking(move || inside::read(&root, &rel, MAX_GUARDED));
    match read.await {
        Ok(Ok(text)) => Ok((file, text)),
        Ok(Err(ReadError::NotFound)) => Err(format!("{file} isn't there")),
        Ok(Err(ReadError::NotPlain)) => Err(format!("{file} isn't a plain file in the factory")),
        Ok(Err(ReadError::TooBig(_))) => Err(format!("{file} is too big")),
        Ok(Err(ReadError::Io(e))) => Err(format!("{file} can't be read ({e})")),
        Err(e) => Err(format!("{file} can't be read ({e})")),
    }
}

/// The file with what `bot` is told, from the factory folder: a bot's own,
/// never a template's, and never one that says what a bot may do, whatever
/// its `bot.toml` calls its instructions.
fn file(bot: &Bot) -> Result<String, String> {
    let id = &bot.config.bot.id;
    if let Some(template) = &bot.template {
        return Err(format!(
            "`{id}` comes with the template `{template}`, which an update of it changes"
        ));
    }
    let file = format!("{}/{}", bot.dir(), bot.config.context.system_prompt);
    // In any case: a Mac's disk takes `BOT.TOML` for `bot.toml`.
    if file.to_lowercase().ends_with(".toml") {
        return Err(format!(
            "what `{id}` is told is in {file}, which holds settings"
        ));
    }
    Ok(file)
}

/// What's true of the file since you were asked.
#[derive(Debug, PartialEq, Eq)]
pub enum Now {
    /// It's as it was: your yes writes it.
    AsAsked,
    /// It says already what it would.
    Written,
    /// It holds this now, and you'd be asked anew.
    Changed(String),
    /// It can't be written, and why.
    Cant(String),
}

/// How `ask` stands with the factory as it is.
pub async fn now(host: &FactoryHost, ask: &BotChangeAsk) -> Now {
    match told(host, ask.bot.as_str()).await {
        Err(why) => Now::Cant(why),
        Ok((file, _)) if file != ask.file => Now::Cant(format!(
            "what `{}` is told is in {file} now, not in {}",
            ask.bot, ask.file
        )),
        Ok((_, text)) if text == ask.instructions.now => Now::Written,
        Ok((_, text)) if text == ask.instructions.was => Now::AsAsked,
        Ok((_, text)) => Now::Changed(text),
    }
}

/// `told` as you'd be asked about it: it changes something, and all of that
/// shows. You say yes to what you see.
pub fn shows_whole(told: &Was<String>, secrets: &Redactor) -> Result<(), String> {
    if told.was == told.now {
        return Err("that changes nothing of what the bot is told".into());
    }
    if Change::between(&told.was, &told.now, secrets).more() > 0 {
        return Err("more lines of its instructions change than the person can be shown".into());
    }
    Ok(())
}

/// `ask` anew, now that its file holds `was`.
pub async fn anew(
    daemon: &Daemon,
    host: &FactoryHost,
    ask: &BotChangeAsk,
    was: String,
) -> Result<BotChangeAsk, String> {
    let instructions = Was {
        was,
        now: ask.instructions.now.clone(),
    };
    let secrets = redaction::for_factory(daemon, host).await;
    shows_whole(&instructions, &secrets)?;
    Ok(BotChangeAsk {
        instructions,
        again: true,
        ..ask.clone()
    })
}
