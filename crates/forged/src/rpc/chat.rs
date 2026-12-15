//! `channel.*` and `bot.list`: reading and posting in channels and bot chats.
//!
//! Posting is where runs begin in M0: your message starts one run per
//! @mentioned bot, or the channel's default bot when nobody is mentioned
//! (spec §6.2). Mentions written by bots never start runs.

use super::{Failure, admitting, host, message_info, run_summary};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::redaction;
use crate::runs::{self, Start};
use forge_core::authz::Authorization;
use forge_core::chat::{Visibility, bot_chat, bot_of_chat, mentions};
use forge_core::config::Factory;
use forge_core::run::RunStatus;
use forge_proto::{
    BotInfo, BotStatus, ChannelInfo, FactoryParams, HistoryParams, MessageInfo, MessageShareParams,
    PlannedRun, PostParams, PostPreview, PostResult, ShellRecordParams, code,
};
use forge_store::messages::{self, NewMessage};
use std::path::Path;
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
        instructions: c.instructions.clone(),
    });
    let bot_chats = f.bots.keys().map(|b| ChannelInfo {
        name: bot_chat(b.as_str()),
        members: vec![b.to_string()],
        default_bot: Some(b.to_string()),
        instructions: None,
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
    let you = |m: &str| daemon.me.is(m, |_| false);
    let (targets, unknown_mentions) = targets(&loaded.factory, &p.channel, &text, you);

    let new = Posted {
        channel: &p.channel,
        text: &text,
        from: Origin::You,
    };
    let (message, runs) = publish(daemon, &host, new, &targets).await?;
    Ok(PostResult {
        message: message_info(message),
        runs,
        unknown_mentions,
    })
}

/// A message of yours to store.
struct Posted<'a> {
    channel: &'a str,
    text: &'a str,
    from: Origin,
}

/// What a message of yours is: words you wrote, or a command you ran with
/// what it printed.
#[derive(Clone, Copy)]
enum Origin {
    You,
    /// Who sees it: bots only in a bot chat.
    Shell(Visibility),
}

impl Origin {
    fn author_kind(self) -> &'static str {
        match self {
            Self::You => "you",
            Self::Shell(_) => "shell",
        }
    }

    /// What a program printed is a log, whoever ran it (spec §16.1).
    fn trust(self) -> &'static str {
        match self {
            Self::You => "you",
            Self::Shell(_) => "external",
        }
    }

    fn visibility(self) -> Visibility {
        match self {
            Self::You => Visibility::All,
            Self::Shell(visibility) => visibility,
        }
    }
}

/// Store a message of yours and start a run for each of `targets`, with
/// your authorization (spec §7.5).
async fn publish(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    new: Posted<'_>,
    targets: &[String],
) -> Result<(messages::Message, Vec<forge_proto::RunSummary>), Failure> {
    let id = daemon.ids.new_uuid().to_string();
    let (channel, text) = (new.channel.to_string(), new.text.to_string());
    let (author_kind, trust) = (new.from.author_kind(), new.from.trust());
    let visibility = new.from.visibility();
    let message = host
        .write(daemon.now_ms(), move |tx| {
            messages::insert(
                tx,
                NewMessage {
                    id: &id,
                    channel: &channel,
                    author: "you",
                    author_kind,
                    trust,
                    text: &text,
                    run_id: None,
                    reply: None,
                    visibility,
                    approval: None,
                },
            )
        })
        .await?;
    let mut started = Vec::with_capacity(targets.len());
    for bot in targets {
        let start = Start {
            bot,
            channel: new.channel,
            trigger_message: Some(&message.id),
            authorization: Authorization::YouConfirmed,
        };
        started.push(run_summary(&runs::start(daemon, host, start).await?));
    }
    Ok((message, started))
}

/// The most of a shell command's output kept: its start and its end.
const SHELL_HEAD: usize = 48 * 1024;
const SHELL_TAIL: usize = 16 * 1024;

/// Record a command you ran with `!` (spec §6.5). In a bot's chat the bot
/// sees it and starts a run to react; anywhere else it's hidden from bots
/// until you share it. Secrets are removed from it first (spec §16.2).
pub async fn shell_record(
    daemon: &Arc<Daemon>,
    p: ShellRecordParams,
) -> Result<PostResult, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let loaded = host
        .loaded()
        .map_err(|why| Failure::new(code::CONFLICT, format!("the factory can't be used: {why}")))?;
    let command = p.command.trim();
    if command.is_empty() {
        return Err(Failure::new(code::INVALID_PARAMS, "the command is empty"));
    }
    check_channel(&loaded.factory, &p.channel)?;
    let ending = p
        .exit_code
        .map_or_else(|| "[killed]".to_string(), |c| format!("[exit code {c}]"));
    let output = keep_ends(p.output.trim_end());
    let text = if output.is_empty() {
        format!("$ {command}\n{ending}")
    } else {
        format!("$ {command}\n{output}\n{ending}")
    };
    let secrets = redaction::redactor(daemon, Some(Path::new(&p.cwd))).await;
    let text = secrets.redact(&text).into_owned();
    let bot = bot_of_chat(&p.channel).filter(|b| loaded.factory.bots.contains_key(*b));
    let (visibility, targets) = match bot {
        Some(bot) => (Visibility::All, vec![bot.to_string()]),
        None => (Visibility::Humans, Vec::new()),
    };
    let new = Posted {
        channel: &p.channel,
        text: &text,
        from: Origin::Shell(visibility),
    };
    let (message, runs) = publish(daemon, &host, new, &targets).await?;
    Ok(PostResult {
        message: message_info(message),
        runs,
        unknown_mentions: Vec::new(),
    })
}

/// Share shell output with the channel's bots. It starts nothing: they see
/// it the next time they run there.
pub async fn share(daemon: &Daemon, p: MessageShareParams) -> Result<MessageInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let id = p.id.clone();
    let shared = host
        .write(daemon.now_ms(), move |tx| messages::share(tx, &id))
        .await?;
    Ok(message_info(shared))
}

/// The start and end of a long text, with how much was left out between.
fn keep_ends(text: &str) -> String {
    if text.len() <= SHELL_HEAD + SHELL_TAIL {
        return text.to_string();
    }
    let mut head = SHELL_HEAD;
    while !text.is_char_boundary(head) {
        head -= 1;
    }
    let mut tail = text.len() - SHELL_TAIL;
    while !text.is_char_boundary(tail) {
        tail += 1;
    }
    format!(
        "{}\n[… {} bytes not kept …]\n{}",
        &text[..head],
        tail - head,
        &text[tail..]
    )
}

/// Which runs `post` would start, so you can confirm them (spec §6.2).
pub fn preview(daemon: &Daemon, p: &PostParams) -> Result<PostPreview, Failure> {
    let loaded = loaded(daemon, p.factory.as_deref())?;
    let f = &loaded.factory;
    check_channel(f, &p.channel)?;
    let you = |m: &str| daemon.me.is(m, |_| false);
    let (bots, unknown_mentions) = targets(f, &p.channel, &p.text, you);
    // A message that mentions only you is one with no mention: nothing to
    // confirm.
    let mentioned = mentions(&p.text)
        .iter()
        .any(|m| f.bots.contains_key(m.as_str()) || !you(m));
    let runs = bots
        .iter()
        .filter_map(|id| f.bots.get(id.as_str()))
        .map(|bot| PlannedRun {
            bot: bot.config.bot.id.to_string(),
            model: crate::context::model(f, bot),
        })
        .collect();
    Ok(PostPreview {
        mentioned,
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

/// The bots a message starts, and the mentions that are neither bots nor
/// you (`you`: is this name you?). Mentioning you starts nothing.
fn targets(
    factory: &Factory,
    channel: &str,
    text: &str,
    you: impl Fn(&str) -> bool,
) -> (Vec<String>, Vec<String>) {
    let (known, mut unknown): (Vec<String>, Vec<String>) = mentions(text)
        .into_iter()
        .partition(|m| factory.bots.contains_key(m.as_str()));
    unknown.retain(|m| !you(m));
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
        let you = |m: &str| m == "you" || m == "onur";
        assert_eq!(
            targets(&f, "all", "@developer and @ghost, fix it", you),
            (vec!["developer".to_string()], vec!["ghost".to_string()])
        );
        assert_eq!(
            targets(&f, "all", "no mention here", you),
            (vec!["product-owner".to_string()], vec![])
        );
        assert_eq!(
            targets(&f, "@developer", "hi", you),
            (vec!["developer".to_string()], vec![])
        );
        assert_eq!(
            targets(&f, "all", "@you and @onur: note to self", you),
            (vec!["product-owner".to_string()], vec![]),
            "you start no run and aren't strangers"
        );
        check_channel(&f, "@ghost").unwrap_err();
        check_channel(&f, "incidents").unwrap();
    }
}
