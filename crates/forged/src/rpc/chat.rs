//! `channel.*` and `bot.list`: reading and posting in channels and bot chats.
//!
//! Posting is where runs begin in M0: your message starts one run per
//! @mentioned bot, or the channel's default bot when nobody is mentioned
//! (spec §6.2). Mentions written by bots never start runs.

use super::{Failure, admitting, host, message_info, run_summary};
use crate::daemon::Daemon;
use crate::runs::{self, Start};
use forge_core::authz::Authorization;
use forge_core::chat::{bot_chat, bot_of_chat, mentions};
use forge_core::config::Factory;
use forge_core::run::RunStatus;
use forge_proto::{
    BotInfo, BotStatus, ChannelInfo, FactoryParams, HistoryParams, MessageInfo, PlannedRun,
    PostParams, PostPreview, PostResult, code,
};
use forge_store::messages::{self, NewMessage};
use std::sync::Arc;

/// The longest message you can post, in characters.
const MAX_MESSAGE: usize = 100_000;

pub fn channels(daemon: &Daemon, p: &FactoryParams) -> Result<Vec<ChannelInfo>, Failure> {
    let loaded = loaded(daemon, p.factory.as_deref())?;
    let f = &loaded.factory;
    let shared = f.channels.iter().map(|c| ChannelInfo {
        name: c.name.to_string(),
        members: c.members.iter().map(ToString::to_string).collect(),
        default_bot: f.default_bot_for(c.name.as_str()).map(ToString::to_string),
    });
    let bot_chats = f.bots.keys().map(|b| ChannelInfo {
        name: bot_chat(b.as_str()),
        members: vec![b.to_string()],
        default_bot: Some(b.to_string()),
    });
    Ok(shared.chain(bot_chats).collect())
}

pub async fn history(daemon: &Daemon, p: HistoryParams) -> Result<Vec<MessageInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let limit = p.limit.min(500);
    let found = host
        .store
        .read(move |c| messages::history(c, &p.channel, p.before, limit))
        .await?;
    Ok(found.into_iter().map(message_info).collect())
}

pub async fn post(daemon: &Arc<Daemon>, p: PostParams) -> Result<PostResult, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let loaded = host
        .loaded()
        .map_err(|why| Failure::new(code::CONFLICT, format!("the factory can't be used: {why}")))?;
    let text = p.text.trim().to_string();
    if text.is_empty() {
        return Err(Failure::new(code::INVALID_PARAMS, "the message is empty"));
    }
    if text.chars().count() > MAX_MESSAGE {
        return Err(Failure::new(
            code::INVALID_PARAMS,
            "the message is too long",
        ));
    }
    check_channel(&loaded.factory, &p.channel)?;
    let (targets, unknown_mentions) = targets(&loaded.factory, &p.channel, &text);

    let id = daemon.ids.new_uuid().to_string();
    let channel = p.channel.clone();
    let message = host
        .write(daemon.now_ms(), move |tx| {
            messages::insert(
                tx,
                NewMessage {
                    id: &id,
                    channel: &channel,
                    author: "you",
                    author_kind: "you",
                    trust: "you",
                    text: &text,
                    run_id: None,
                },
            )
        })
        .await?;

    let mut started = Vec::with_capacity(targets.len());
    for bot in &targets {
        let start = Start {
            bot,
            channel: &p.channel,
            trigger_message: Some(&message.id),
            authorization: Authorization::YouConfirmed,
        };
        started.push(run_summary(&runs::start(daemon, &host, start).await?));
    }
    Ok(PostResult {
        message: message_info(message),
        runs: started,
        unknown_mentions,
    })
}

/// Which runs `post` would start, so you can confirm them (spec §6.2).
pub fn preview(daemon: &Daemon, p: &PostParams) -> Result<PostPreview, Failure> {
    let loaded = loaded(daemon, p.factory.as_deref())?;
    let f = &loaded.factory;
    check_channel(f, &p.channel)?;
    let (bots, unknown_mentions) = targets(f, &p.channel, &p.text);
    let runs = bots
        .iter()
        .filter_map(|id| f.bots.get(id.as_str()))
        .map(|bot| PlannedRun {
            bot: bot.config.bot.id.to_string(),
            provider: crate::context::provider_name(f, bot).to_string(),
            model: bot
                .config
                .model
                .model
                .clone()
                .unwrap_or_else(|| f.forge.defaults.model.clone()),
        })
        .collect();
    Ok(PostPreview {
        mentioned: !mentions(&p.text).is_empty(),
        runs,
        unknown_mentions,
    })
}

pub async fn bots(daemon: &Daemon, p: FactoryParams) -> Result<Vec<BotInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let loaded = host
        .loaded()
        .map_err(|why| Failure::new(code::CONFLICT, why))?;
    let open = host
        .store
        .read(|c| {
            forge_store::runs::with_status(
                c,
                &[
                    RunStatus::Queued,
                    RunStatus::Running,
                    RunStatus::Waiting,
                    RunStatus::Interrupted,
                ],
            )
        })
        .await?;
    Ok(loaded
        .factory
        .bots
        .values()
        .map(|b| {
            let id = b.config.bot.id.as_str();
            // The newest open run decides the status shown.
            let current = open.iter().rev().find(|r| r.bot == id);
            BotInfo {
                id: id.to_string(),
                name: b.config.bot.name.clone(),
                description: b.config.bot.description.clone(),
                avatar: b.config.bot.avatar.clone(),
                status: bot_status(current.map(|r| r.status)),
                run: current.and_then(|r| u64::try_from(r.number).ok()),
            }
        })
        .collect())
}

/// What a bot shows, from the status of its newest open run.
/// Ended, suspended and not-yet-confirmed runs leave the bot idle.
fn bot_status(run: Option<RunStatus>) -> BotStatus {
    match run {
        Some(RunStatus::Queued) => BotStatus::Queued,
        Some(RunStatus::Running) => BotStatus::Running,
        Some(RunStatus::Waiting) => BotStatus::Waiting,
        Some(RunStatus::Interrupted) => BotStatus::Interrupted,
        None
        | Some(
            RunStatus::Proposed
            | RunStatus::Completed
            | RunStatus::Failed
            | RunStatus::Cancelled
            | RunStatus::Rejected
            | RunStatus::Suspended,
        ) => BotStatus::Idle,
    }
}

fn loaded(daemon: &Daemon, factory: Option<&str>) -> Result<Arc<crate::host::Loaded>, Failure> {
    host(daemon, factory)?
        .loaded()
        .map_err(|why| Failure::new(code::CONFLICT, format!("the factory can't be used: {why}")))
}

fn check_channel(factory: &Factory, channel: &str) -> Result<(), Failure> {
    let exists = match bot_of_chat(channel) {
        Some(bot) => factory.bots.contains_key(bot),
        None => factory.channel(channel).is_some(),
    };
    if exists {
        Ok(())
    } else {
        Err(Failure::new(
            code::NOT_FOUND,
            format!("there's no channel `{channel}`"),
        ))
    }
}

/// The bots a message starts, and the mentions that aren't bots.
fn targets(factory: &Factory, channel: &str, text: &str) -> (Vec<String>, Vec<String>) {
    let (known, unknown): (Vec<String>, Vec<String>) = mentions(text)
        .into_iter()
        .partition(|m| factory.bots.contains_key(m.as_str()));
    if !known.is_empty() {
        return (known, unknown);
    }
    let fallback = factory
        .default_bot_for(channel)
        .map(ToString::to_string)
        .into_iter()
        .collect();
    (fallback, unknown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mentions_pick_bots_and_report_strangers() {
        let dir = forge_testkit::temp_factory();
        let f = forge_core::config::load_factory(dir.path()).unwrap();
        assert_eq!(
            targets(&f, "all", "@developer and @ghost, fix it"),
            (vec!["developer".to_string()], vec!["ghost".to_string()])
        );
        assert_eq!(
            targets(&f, "all", "no mention here"),
            (vec!["product-owner".to_string()], vec![])
        );
        assert_eq!(
            targets(&f, "@developer", "hi"),
            (vec!["developer".to_string()], vec![])
        );
        check_channel(&f, "@ghost").unwrap_err();
        check_channel(&f, "incidents").unwrap();
    }
}
