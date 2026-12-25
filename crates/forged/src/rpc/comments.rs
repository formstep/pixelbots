//! `card.comment` and `card.comment_preview`: your comment on a card, and
//! the bots its `@bot`s ask (spec §6.2, §10.1).
//!
//! Each bot a comment of yours mentions is asked as a message of yours
//! would ask it: the comment goes to the bot's chat naming the card, and
//! starts the bot there with your confirmation, as the card's own run if
//! it's the card's bot. A card has no channel, so `@all` asks nobody; a
//! mention of you starts nothing. A bot's comment asks through Waiting
//! (`requests::ask`).

use super::board::{comment_info, missing, unfit};
use super::chat::{Said, drive, planned};
use super::{Failure, admitting, host};
use crate::daemon::Daemon;
use crate::host::{FactoryHost, Loaded};
use crate::requests::on_card;
use crate::rpc::stored;
use forge_core::board::{self, Who};
use forge_core::chat::{Asked, Writer, card_refs, mentions};
use forge_proto::{CardCommentParams, CommentResult, PostPreview};
use forge_store::cards;
use std::sync::Arc;

pub async fn comment(daemon: &Arc<Daemon>, p: CardCommentParams) -> Result<CommentResult, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let body = board::comment(&p.text).map_err(unfit)?;
    let (asked, _) = asked(daemon, &host, &body)?;
    let n = stored(p.number);
    let said = on_card(n, &body);
    let asks = asked
        .bots
        .iter()
        .map(|bot| Said::in_chat_of(daemon, &host, &said, bot))
        .collect::<Result<Vec<_>, _>>()?;
    // The comment, its messages in the bots' chats and their runs are made
    // together: a card that's gone, or a run that can't start, keeps none.
    let (comment, made) = host
        .write(daemon.now_ms(), move |tx| {
            let comment = cards::comment(tx, n, &Who::You, &body, None)?;
            let mut made = Vec::with_capacity(asks.len());
            for ask in &asks {
                made.extend(ask.write(tx)?.1);
            }
            Ok((comment, made))
        })
        .await?;
    Ok(CommentResult {
        comment: comment_info(&comment),
        runs: drive(daemon, &host, made),
        unknown_mentions: asked.unknown,
    })
}

/// Which runs a comment would start, so you can confirm them (spec §6.2),
/// and which card each would work: the commented card, if it's that bot's.
pub async fn preview(daemon: &Daemon, p: &CardCommentParams) -> Result<PostPreview, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let (asked, loaded) = asked(daemon, &host, &p.text)?;
    let n = stored(p.number);
    if host.store.read(move |c| cards::get(c, n)).await?.is_none() {
        return Err(missing(p.number));
    }
    let runs = match &loaded {
        Some(l) => {
            planned(
                &host,
                &l.factory,
                &asked.runs().collect::<Vec<_>>(),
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
    let loaded = crate::rpc::loaded(host)?;
    let you = |m: &str| daemon.me.is(m, |_| false);
    let asked = forge_core::chat::asked(&loaded.factory, text, Writer::YouOnCard(None), you);
    Ok((asked, Some(loaded)))
}
