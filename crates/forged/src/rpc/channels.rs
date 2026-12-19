//! `channel.create` (spec §6.1, `/new-channel`): a channel you make is
//! appended to the factory's `channels.toml`, uncommitted until you commit
//! it, and the factory is loaded again so the channel shows at once.
//! `channel.update` (`/channel`) changes one that's there the same way:
//! what it's for, or its bots.
//!
//! A channel an installed template has is changed in the template's
//! `channels.toml`, your copy of it (ADR 21); a new one goes in the
//! factory's, and never takes a name a template's channel has.
//!
//! Only you make and change channels: a bot's session calls its tools and nothing else
//! (`server`), and no tool makes one. `channels.toml` decides which bots
//! read a channel, so it's among the files whose changes wait for your trust
//! (spec §8.6): a change made outside Forge applies only once you confirm
//! it, and while one waits Forge writes nothing there, which would trust it
//! unseen. What Forge writes is trusted as yours, so it asks nothing.
//! Every change Forge makes there goes through [`factory_edit::change`].
//! A change that takes a bot out of the channel an automation of its
//! answers in (ADR 25) is refused, as the factory wouldn't load after it.

use super::{Failure, admitting, factory_edit, host};
use crate::daemon::Daemon;
use forge_core::automation::{Action, Automation};
use forge_core::config::{
    ChangeError, ChannelChange, ChannelToml, NewChannelError, add_channel, change_channel,
};
use forge_core::{Slug, config::Factory};
use forge_proto::{ChannelCreateParams, ChannelInfo, ChannelUpdateParams, code};
use std::sync::Arc;

/// The file channels are defined in, in the factory folder.
const FILE: &str = "channels.toml";

pub async fn create(daemon: &Arc<Daemon>, p: ChannelCreateParams) -> Result<ChannelInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let channel = factory_edit::change(daemon, &host, FILE, None, |text, factory| {
        if factory.channel(&p.name).is_some() {
            return Err(refused(&NewChannelError::Exists(p.name.clone())));
        }
        let about = p.instructions.as_deref();
        let added =
            add_channel(text, &factory.bots, &p.name, &p.bots, about).map_err(|e| refused(&e))?;
        Ok((added.text, added.channel))
    })
    .await?;
    Ok(info(&channel))
}

pub async fn update(daemon: &Arc<Daemon>, p: ChannelUpdateParams) -> Result<ChannelInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let wanted = match p.change {
        forge_proto::ChannelChange::Instructions { text } => ChannelChange::Instructions(text),
        forge_proto::ChannelChange::AddBots { bots } => ChannelChange::Add(bots),
        forge_proto::ChannelChange::RemoveBots { bots } => ChannelChange::Remove(bots),
    };
    // The file the channel is in as loaded; one that has moved since is
    // refused as not there.
    let file = host
        .loaded()
        .ok()
        .and_then(|l| l.factory.channel(&p.name).map(ChannelToml::file))
        .unwrap_or_else(|| FILE.to_string());
    let channel = factory_edit::change(daemon, &host, &file, None, |text, factory| {
        let changed =
            change_channel(text, &factory.bots, &p.name, &wanted).map_err(|e| unchanged(&e))?;
        kept_for_automations(factory, &changed.channel)?;
        Ok((changed.text, changed.channel))
    })
    .await?;
    // As `channel.list` says it: `#all`'s default bot may be the factory's.
    let default_bot = host
        .loaded()
        .ok()
        .and_then(|l| l.factory.default_bot_for(channel.name.as_str()).cloned());
    Ok(ChannelInfo {
        default_bot: default_bot.as_ref().map(ToString::to_string),
        ..info(&channel)
    })
}

/// Refuse `channel` as it would be if a bot an automation sends to it
/// isn't in it anymore.
fn kept_for_automations(factory: &Factory, channel: &ChannelToml) -> Result<(), Failure> {
    let left = |a: &Automation| match &a.action {
        Action::Bot(bot) => a.channel.as_ref() == Some(&channel.name) && !in_channel(channel, bot),
        Action::Workflow(_) => false,
    };
    match factory.automations.values().find(|a| left(a)) {
        Some(a) => Err(Failure::new(
            code::CONFLICT,
            format!(
                "the automation `{}` has {} answer in #{}; change its file first",
                a.name,
                a.action.words(),
                channel.name
            ),
        )),
        None => Ok(()),
    }
}

/// Whether `bot` is in `channel`: listed, or every bot is.
fn in_channel(channel: &ChannelToml, bot: &Slug) -> bool {
    channel.members.is_empty() || channel.members.contains(bot)
}

/// A channel as clients get it.
fn info(channel: &ChannelToml) -> ChannelInfo {
    ChannelInfo {
        name: channel.name.to_string(),
        members: channel.members.iter().map(ToString::to_string).collect(),
        default_bot: channel.default_bot.as_ref().map(ToString::to_string),
        instructions: channel.instructions.clone(),
    }
}

/// A channel that can't be made, said with the code a client acts on.
fn refused(e: &NewChannelError) -> Failure {
    let code = match e {
        NewChannelError::Exists(_) | NewChannelError::Broken(_) => code::CONFLICT,
        NewChannelError::Name(_)
        | NewChannelError::NoBots
        | NewChannelError::UnknownBot(_)
        | NewChannelError::Repeated(_)
        | NewChannelError::Instructions(_) => code::INVALID_PARAMS,
    };
    Failure::new(code, e.to_string())
}

/// A channel that can't be changed, said with the code a client acts on.
fn unchanged(e: &ChangeError) -> Failure {
    let code = match e {
        ChangeError::NoChannel(_) => code::NOT_FOUND,
        ChangeError::NoTable(_)
        | ChangeError::Broken(_)
        | ChangeError::AlreadyIn(..)
        | ChangeError::NotIn(..)
        | ChangeError::LastBot(_)
        | ChangeError::Everyone => code::CONFLICT,
        ChangeError::Instructions(_)
        | ChangeError::NoBots
        | ChangeError::UnknownBot(_)
        | ChangeError::Repeated(_) => code::INVALID_PARAMS,
    };
    Failure::new(code, e.to_string())
}
