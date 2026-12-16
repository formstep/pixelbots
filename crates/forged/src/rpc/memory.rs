//! `memory.*`: a bot's memories, as you see and change them on its Memory
//! tab (spec §5.3). Yours alone: a bot's session calls its tools and
//! nothing else (`server`), and saves memories with `save_memory`.
//!
//! What you write is checked as a bot's save is: never empty, too long,
//! with a character you wouldn't see or a secret. Texts go out without the
//! secrets known now.

use super::{Failure, admitting, host};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::redaction;
use forge_core::memory::{self, MAX_PER_BOT};
use forge_core::redact::Redactor;
use forge_proto::{
    MemoryCreateParams, MemoryInfo, MemoryList, MemoryListParams, MemoryParams, MemorySearchParams,
    MemoryUpdateParams, code,
};
use forge_store::memories::{self, Full, Memory, NewMemory};
use std::sync::Arc;

/// The most memories one call lists: all a bot keeps.
fn max_list() -> u32 {
    u32::try_from(MAX_PER_BOT).unwrap_or(u32::MAX)
}
/// The longest search, in characters.
const MAX_QUERY: usize = 500;

pub async fn list(daemon: &Daemon, p: MemoryListParams) -> Result<MemoryList, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let limit = p.limit.unwrap_or_else(max_list).min(max_list());
    let bot = p.bot;
    let (found, count) = host
        .store
        .read(move |c| {
            let found = if p.least_used {
                memories::least_used(c, &bot, limit)?
            } else {
                memories::list(c, &bot, limit)?
            };
            Ok((found, memories::count(c, &bot)?))
        })
        .await?;
    Ok(listed(daemon, &host, &found, count).await)
}

pub async fn search(daemon: &Daemon, p: MemorySearchParams) -> Result<MemoryList, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    if p.query.trim().is_empty() {
        return Err(invalid("say what to search for"));
    }
    if p.query.chars().count() > MAX_QUERY {
        return Err(invalid(format!(
            "the search is too long; at most {MAX_QUERY} characters"
        )));
    }
    let limit = p.limit.unwrap_or_else(max_list).min(max_list());
    let bot = p.bot;
    let (found, count) = host
        .store
        .read(move |c| {
            let found = memories::search(c, &bot, &p.query, p.since_ms, limit)?;
            Ok((found, memories::count(c, &bot)?))
        })
        .await?;
    Ok(listed(daemon, &host, &found, count).await)
}

/// Write a memory for a bot of the factory.
pub async fn create(daemon: &Arc<Daemon>, p: MemoryCreateParams) -> Result<MemoryInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let loaded = host
        .loaded()
        .map_err(|why| Failure::new(code::CONFLICT, format!("the factory can't be used: {why}")))?;
    if !loaded.factory.bots.contains_key(p.bot.as_str()) {
        return Err(Failure::new(
            code::NOT_FOUND,
            format!("there's no bot `{}` in the factory", p.bot),
        ));
    }
    let secrets = redaction::for_factory(daemon, &host).await;
    let (body, tags) = yours(&p.text, &p.tags, &secrets)?;
    let you = who(daemon);
    let bot = p.bot;
    let saved = host
        .write(daemon.now_ms(), move |tx| {
            memories::save(
                tx,
                NewMemory {
                    bot: &bot,
                    body: &body,
                    tags: &tags,
                    run_id: None,
                    tainted: false,
                    you: Some(&you),
                },
            )
        })
        .await?
        .map_err(|Full| {
            Failure::new(
                code::CONFLICT,
                format!("the bot keeps {MAX_PER_BOT} memories, the most it may; delete some first"),
            )
        })?;
    Ok(info(&saved, &secrets))
}

/// Replace a memory's text and tags with yours. Where it came from, and
/// its `!`, stay.
pub async fn update(daemon: &Arc<Daemon>, p: MemoryUpdateParams) -> Result<MemoryInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let secrets = redaction::for_factory(daemon, &host).await;
    let (body, tags) = yours(&p.text, p.tags.as_deref().unwrap_or_default(), &secrets)?;
    let tags = p.tags.is_some().then_some(tags);
    let you = who(daemon);
    let updated = host
        .write(daemon.now_ms(), move |tx| {
            memories::update(tx, p.id, &body, tags.as_deref(), &you)
        })
        .await?;
    Ok(info(&updated, &secrets))
}

pub async fn delete(daemon: &Arc<Daemon>, p: MemoryParams) -> Result<MemoryInfo, Failure> {
    admitting(daemon)?;
    let host: Arc<FactoryHost> = host(daemon, p.factory.as_deref())?;
    let gone = host
        .write(daemon.now_ms(), move |tx| memories::delete(tx, p.id))
        .await?;
    let secrets = redaction::for_factory(daemon, &host).await;
    Ok(info(&gone, &secrets))
}

/// Who of you writes: your handle, or `you`.
fn who(daemon: &Daemon) -> String {
    daemon
        .me
        .handle()
        .map_or_else(|| forge_core::chat::YOU.to_string(), String::from)
}

/// Your text and tags as they're kept, or why they can't be.
fn yours(
    text: &str,
    tags: &[String],
    secrets: &Redactor,
) -> Result<(String, Vec<String>), Failure> {
    let (body, tags) = memory::checked(text, tags)
        .map_err(|why| invalid(format!("the memory can't be kept: {why}")))?;
    if secrets.redact(&body) != body || tags.iter().any(|t| secrets.redact(t) != *t) {
        return Err(invalid(
            "the memory can't be kept: it holds what looks like a secret, and secrets never go \
             in memory",
        ));
    }
    Ok((body, tags))
}

async fn listed(daemon: &Daemon, host: &FactoryHost, found: &[Memory], count: usize) -> MemoryList {
    let secrets = redaction::for_factory(daemon, host).await;
    MemoryList {
        memories: found.iter().map(|m| info(m, &secrets)).collect(),
        count: u32::try_from(count).unwrap_or(u32::MAX),
        max: max_list(),
    }
}

fn info(m: &Memory, secrets: &Redactor) -> MemoryInfo {
    MemoryInfo {
        id: m.id,
        bot: m.bot.clone(),
        text: secrets.redact(&m.body).into_owned(),
        tags: m
            .tags
            .iter()
            .map(|t| secrets.redact(t).into_owned())
            .collect(),
        run: m.run,
        tainted: m.tainted,
        by_you: m.created_by == "you" || m.user_actor_id.is_some(),
        created_at_ms: m.created_at_ms,
        updated_at_ms: m.updated_at_ms,
        last_used_at_ms: m.last_used_at_ms,
        use_count: m.use_count,
    }
}

fn invalid(why: impl Into<String>) -> Failure {
    Failure::new(code::INVALID_PARAMS, why)
}
