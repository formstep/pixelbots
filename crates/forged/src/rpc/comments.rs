//! `card.comment` and `card.comment_preview`: your comment on a card, and
//! the bots its `@bot`s ask (spec §6.2, §10.1).
//!
//! Each bot a comment of yours mentions is asked as a message of yours
//! would ask it: the comment goes to the bot's chat naming the card, and
//! starts the bot there with your confirmation, as the card's own run if
//! it's the card's bot. A card has no channel, so `@all` asks nobody; a
//! mention of you starts nothing. A bot's comment asks through Waiting
//! (`requests::ask`).

use super::board::{comment_info, missing, number, unfit};
use super::chat::{ask_in_chat, planned};
use super::{Failure, admitting, host};
use crate::daemon::Daemon;
use crate::host::{FactoryHost, Loaded};
use crate::requests::on_card;
use forge_core::board::{self, Who};
use forge_core::chat::{Asked, Trust, Writer, card_refs, mentions};
use forge_proto::{CardCommentParams, CommentResult, PostPreview, code};
use forge_store::cards;
use std::sync::Arc;

pub async fn comment(daemon: &Arc<Daemon>, p: CardCommentParams) -> Result<CommentResult, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let body = board::comment(&p.text).map_err(unfit)?;
    let (asked, _) = asked(daemon, &host, &body)?;
    let n = number(p.number);
    let comment = host
        .write(daemon.now_ms(), move |tx| {
            cards::comment(tx, n, &Who::You, &body, Trust::You)
        })
        .await?;
    let said = on_card(n, &comment.body);
    let mut runs = Vec::with_capacity(asked.bots.len());
    for bot in &asked.bots {
        runs.push(ask_in_chat(daemon, &host, &said, bot).await?);
    }
    Ok(CommentResult {
        comment: comment_info(&comment),
        runs,
        unknown_mentions: asked.unknown,
    })
}

/// Which runs a comment would start, so you can confirm them (spec §6.2),
/// and which card each would work: the commented card, if it's that bot's.
pub async fn preview(daemon: &Daemon, p: &CardCommentParams) -> Result<PostPreview, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let (asked, loaded) = asked(daemon, &host, &p.text)?;
    let n = number(p.number);
    if host.store.read(move |c| cards::get(c, n)).await?.is_none() {
        return Err(missing(p.number));
    }
    let runs = match &loaded {
        Some(l) => {
            planned(
                &host,
                &l.factory,
                &asked.bots,
                &card_refs(&on_card(n, &p.text)),
            )
            .await?
        }
        None => Vec::new(),
    };
    Ok(PostPreview {
        mentioned: !runs.is_empty() || !asked.unknown.is_empty(),
        runs,
        unknown_mentions: asked.unknown,
    })
}

/// What `text` asks as your comment, and the factory it asks of: a
/// comment that mentions nobody asks nothing, and needs no factory.
fn asked(
    daemon: &Daemon,
    host: &FactoryHost,
    text: &str,
) -> Result<(Asked, Option<Arc<Loaded>>), Failure> {
    if mentions(text).is_empty() {
        return Ok((Asked::default(), None));
    }
    let loaded = host
        .loaded()
        .map_err(|why| Failure::new(code::CONFLICT, format!("the factory can't be used: {why}")))?;
    let you = |m: &str| daemon.me.is(m, |_| false);
    let asked = forge_core::chat::asked(&loaded.factory, text, Writer::YouOnCard, you);
    Ok((asked, Some(loaded)))
}
