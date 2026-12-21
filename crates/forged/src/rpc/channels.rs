//! `channel.create` (spec §6.1, `/new-channel`): a channel you make is
//! appended to the factory's `channels.toml`, uncommitted until you commit
//! it, and the factory is loaded again so the channel shows at once.
//! `channel.update` (`/channel`) changes one that's there the same way:
//! what it's for, or its bots; or takes it out (`/remove-channel`), unless
//! it's `#all`, a bot's chat or one an automation posts in. Its messages
//! stay in the store.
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
//! [`info`] is how every answer here and `channel.list` (`chat`) gives a
//! shared channel to clients.

use super::{Failure, admitting, factory_edit, host};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use forge_core::automation::{Action, Automation};
use forge_core::config::Factory;
use forge_core::config::{
    ChangeError, ChannelChange, ChannelToml, NewChannelError, add_channel, change_channel,
    remove_channel,
};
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
        forge_proto::ChannelChange::Remove {} => return remove(daemon, &host, &p.name).await,
    };
    let file = file_of(&host, &p.name);
    let channel = factory_edit::change(daemon, &host, &file, None, |text, factory| {
        let changed =
            change_channel(text, &factory.bots, &p.name, &wanted).map_err(|e| unchanged(&e))?;
        kept_for_automations(factory, &changed.channel)?;
        Ok((changed.text, changed.channel))
    })
    .await?;
    Ok(info(&channel))
}

/// Take the channel `name` out of the `channels.toml` it's in (spec §4.1,
/// `/remove-channel`), unless an automation posts there; answer the
/// channel as it was. Its messages stay in the store, so a channel made
/// later under its name shows them again.
async fn remove(
    daemon: &Arc<Daemon>,
    host: &FactoryHost,
    name: &str,
) -> Result<ChannelInfo, Failure> {
    let file = file_of(host, name);
    let channel = factory_edit::change(daemon, host, &file, None, |text, factory| {
        let removed = remove_channel(text, &factory.bots, name).map_err(|e| unchanged(&e))?;
        unused_by_automations(factory, name)?;
        Ok((removed.text, removed.channel))
    })
    .await?;
    Ok(info(&channel))
}

/// The file the channel `name` is in as loaded; the factory's for one that
/// isn't, which refuses it as not there.
fn file_of(host: &FactoryHost, name: &str) -> String {
    host.loaded()
        .ok()
        .and_then(|l| l.factory.channel(name).map(ChannelToml::file))
        .unwrap_or_else(|| FILE.to_string())
}

/// Refuse to take out the channel `name` while an automation posts there,
/// naming its file: the factory wouldn't load without the channel.
fn unused_by_automations(factory: &Factory, name: &str) -> Result<(), Failure> {
    let posting = |a: &&Automation| a.channel.as_ref().is_some_and(|c| c.as_str() == name);
    match factory.automations.values().find(posting) {
        Some(a) => Err(Failure::new(
            code::CONFLICT,
            format!(
                "the automation `{}` posts in #{name}; change its channel in {}automations/{}.toml \
                 first",
                a.name,
                forge_core::template::top(a.template.as_ref()),
                a.name
            ),
        )),
        None => Ok(()),
    }
}

/// Refuse `channel` as it would be if a bot an automation sends to it
/// isn't in it anymore.
fn kept_for_automations(factory: &Factory, channel: &ChannelToml) -> Result<(), Failure> {
    let left = |a: &Automation| match &a.action {
        Action::Bot(bot) => a.channel.as_ref() == Some(&channel.name) && !channel.has(bot.as_str()),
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

/// A shared channel as clients get it. It has no default bot: in a shared
/// channel no bot answers without an @mention (spec §6.2), whatever an old
/// `default_bot` in its file says.
pub(super) fn info(channel: &ChannelToml) -> ChannelInfo {
    ChannelInfo {
        name: channel.name.to_string(),
        members: channel.members.iter().map(ToString::to_string).collect(),
        default_bot: None,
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
        | ChangeError::Everyone
        | ChangeError::AllStays => code::CONFLICT,
        ChangeError::BotsChat(_)
        | ChangeError::Instructions(_)
        | ChangeError::NoBots
        | ChangeError::UnknownBot(_)
        | ChangeError::Repeated(_) => code::INVALID_PARAMS,
    };
    Failure::new(code, e.to_string())
}
