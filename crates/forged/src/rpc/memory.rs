//! `memory.*`: a bot's memories, as you see them on its Memory tab (spec
//! §5.3). Yours alone, and to read: a bot keeps its memories up with its
//! tools (ADR 67), and its session calls those and nothing else (`server`).
//!
//! Texts, tags and reasons go out without the secrets known now.

use super::{Failure, host};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::redaction;
use forge_core::memory::MAX_PER_BOT;
use forge_core::redact::Redactor;
use forge_proto::{
    GoneMemory, MemoryGone, MemoryInfo, MemoryList, MemoryListParams, MemorySearchParams,
    MemoryWent, MemoryWhose,
};
use forge_store::memories::gone::{self, How, Went};
use forge_store::memories::{self, Memory, Whose};

/// The most memories one call lists: all a bot keeps.
fn max_list() -> u32 {
    u32::try_from(MAX_PER_BOT).unwrap_or(u32::MAX)
}
/// The longest search, in characters.
const MAX_QUERY: usize = 500;

/// What a call found.
struct Found {
    kept: Vec<Memory>,
    gone: Vec<Went>,
    /// How many the bot keeps in all.
    count: usize,
}

pub async fn list(daemon: &Daemon, p: MemoryListParams) -> Result<MemoryList, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let limit = p.limit.unwrap_or_else(max_list).min(max_list());
    let bot = p.bot;
    let now_ms = daemon.now_ms();
    let found = host
        .store
        .read(move |c| {
            Ok(Found {
                kept: memories::list(c, &bot, limit)?,
                gone: gone::lately(c, &bot, now_ms)?,
                count: memories::count(c, &bot)?,
            })
        })
        .await?;
    Ok(listed(daemon, &host, &found).await)
}

pub async fn search(daemon: &Daemon, p: MemorySearchParams) -> Result<MemoryList, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    if p.query.trim().is_empty() {
        return Err(Failure::invalid("say what to search for"));
    }
    if p.query.chars().count() > MAX_QUERY {
        return Err(Failure::invalid(format!(
            "the search is too long; at most {MAX_QUERY} characters"
        )));
    }
    let limit = p.limit.unwrap_or_else(max_list).min(max_list());
    let bot = p.bot;
    let found = host
        .store
        .read(move |c| {
            Ok(Found {
                kept: memories::matching::search(c, &bot, &p.query, p.since_ms, limit)?,
                gone: Vec::new(),
                count: memories::count(c, &bot)?,
            })
        })
        .await?;
    Ok(listed(daemon, &host, &found).await)
}

async fn listed(daemon: &Daemon, host: &FactoryHost, found: &Found) -> MemoryList {
    let secrets = redaction::for_factory(daemon, host).await;
    MemoryList {
        memories: found.kept.iter().map(|m| info(m, &secrets)).collect(),
        gone: found.gone.iter().map(|m| gone_info(m, &secrets)).collect(),
        count: u32::try_from(found.count).unwrap_or(u32::MAX),
        max: max_list(),
    }
}

/// A memory without `secrets`.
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
        whose: match &m.whose {
            Whose::Project(project) => MemoryWhose::Project(project.clone()),
            Whose::EveryProject => MemoryWhose::EveryProject,
            Whose::NotKnown => MemoryWhose::NotKnown,
        },
        why: without(m.why.as_deref(), secrets),
        place: place(m.card, m.chat.as_deref()),
        tainted: m.tainted,
        by_you: m.created_by == "you" || m.user_actor_id.is_some(),
        updated_at_ms: m.updated_at_ms,
        last_used_at_ms: m.last_used_at_ms,
        score: Some(m.score),
    }
}

/// The same of one that went, with how.
fn gone_info(went: &Went, secrets: &Redactor) -> GoneMemory {
    let gone = &went.gone;
    // Told as one that was dropped, for a reason of Forge's own, so that no
    // client has to know another way to go.
    let faded = (gone.how == How::Faded).then(|| "not needed for a while".to_string());
    GoneMemory {
        memory: info(&went.memory, secrets),
        gone: MemoryGone {
            at_ms: gone.at_ms,
            how: match gone.how {
                How::Replaced => MemoryWent::Replaced,
                How::Dropped | How::Faded => MemoryWent::Dropped,
                How::MadeRoom => MemoryWent::MadeRoom,
                How::Deleted => MemoryWent::Deleted,
                How::EarlierBot => MemoryWent::EarlierBot,
            },
            why: faded.or_else(|| without(went.why.as_deref(), secrets)),
            place: place(gone.card, gone.chat.as_deref()),
            now: without(went.now.as_deref(), secrets),
        },
    }
}

fn without(text: Option<&str>, secrets: &Redactor) -> Option<String> {
    text.map(|text| secrets.redact(text).into_owned())
}

/// Where a run was: on its card, or else in its chat.
fn place(card: Option<i64>, chat: Option<&str>) -> Option<String> {
    card.map(|card| format!("#{card}"))
        .or_else(|| chat.map(String::from))
}
