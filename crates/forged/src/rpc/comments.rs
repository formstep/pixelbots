//! `card.comment` and `card.comment_preview`: your comment on a card, and
//! the bots its `@bot`s ask (spec §6.2, §10.1).
//!
//! Each bot a comment of yours mentions is asked as a message of yours
//! would ask it: the comment goes to the bot's chat naming the card, and
//! starts the bot there with your confirmation, as the card's own run if
//! it's the card's bot. A card has no channel, so `@all` asks nobody; a
//! mention of you starts nothing. A bot's comment asks through Waiting
//! (`requests::from_comment`).

use super::board::{comment_info, missing, number, unfit};
use super::chat::ask_in_chat;
use super::{Failure, admitting, host};
use crate::daemon::Daemon;
use crate::requests::on_card;
use crate::runs;
use forge_core::board::{self, Who};
use forge_core::chat::{Trust, card_refs, mentions};
use forge_core::config::Factory;
use forge_proto::{CardCommentParams, CommentResult, PlannedRun, PostPreview, code};
use forge_store::cards;
use std::sync::Arc;

pub async fn comment(daemon: &Arc<Daemon>, p: CardCommentParams) -> Result<CommentResult, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let body = board::comment(&p.text).map_err(unfit)?;
    let (bots, unknown_mentions) = asked(daemon, &host, &body)?;
    let n = number(p.number);
    let comment = host
        .write(daemon.now_ms(), move |tx| {
            cards::comment(tx, n, &Who::You, &body, Trust::You)
        })
        .await?;
    let said = on_card(n, &comment.body);
    let mut runs = Vec::with_capacity(bots.len());
    for bot in &bots {
        runs.push(ask_in_chat(daemon, &host, &said, bot).await?);
    }
    Ok(CommentResult {
        comment: comment_info(&comment),
        runs,
        unknown_mentions,
    })
}

/// Which runs a comment would start, so you can confirm them (spec §6.2),
/// and which card each would work: the commented card, if it's that bot's.
pub async fn preview(daemon: &Daemon, p: &CardCommentParams) -> Result<PostPreview, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let (bots, unknown_mentions) = asked(daemon, &host, &p.text)?;
    let n = number(p.number);
    if host.store.read(move |c| cards::get(c, n)).await?.is_none() {
        return Err(missing(p.number));
    }
    let loaded = host.loaded().ok();
    let named = card_refs(&on_card(n, &p.text));
    let mut planned = Vec::with_capacity(bots.len());
    for id in bots {
        let model = loaded.as_ref().and_then(|l| {
            let bot = l.factory.bots.get(id.as_str())?;
            crate::context::model(&l.factory, bot)
        });
        planned.push(PlannedRun {
            card: runs::would_work(&host, &id, &named).await?,
            bot: id,
            model,
        });
    }
    Ok(PostPreview {
        mentioned: !planned.is_empty() || !unknown_mentions.is_empty(),
        runs: planned,
        unknown_mentions,
    })
}

/// The bots `text` asks and the mentions that ask nobody. Asking a bot
/// needs the factory; a comment that mentions nobody doesn't.
fn asked(
    daemon: &Daemon,
    host: &crate::host::FactoryHost,
    text: &str,
) -> Result<(Vec<String>, Vec<String>), Failure> {
    if mentions(text).is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let loaded = host
        .loaded()
        .map_err(|why| Failure::new(code::CONFLICT, format!("the factory can't be used: {why}")))?;
    let you = |m: &str| daemon.me.is(m, |_| false);
    Ok(targets(&loaded.factory, text, you))
}

/// Each bot of `factory` that `text` mentions, and the mentions that
/// ask nobody: `@all` (a comment has no channel) and names that aren't a
/// bot's or yours.
fn targets(
    factory: &Factory,
    text: &str,
    you: impl Fn(&str) -> bool,
) -> (Vec<String>, Vec<String>) {
    let (mut bots, mut unknown) = (Vec::new(), Vec::new());
    for m in mentions(text) {
        if factory.bots.contains_key(m.as_str()) {
            bots.push(m);
        } else if !you(&m) {
            unknown.push(m);
        }
    }
    (bots, unknown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comment_asks_each_bot_it_mentions_and_all_is_nobody() {
        let dir = forge_testkit::temp_factory();
        let f = forge_core::config::load_factory(dir.path()).unwrap();
        let you = |m: &str| m == "you" || m == "onur";
        assert_eq!(
            targets(
                &f,
                "@developer, @all and @ghost: @developer again, @you",
                you
            ),
            (
                vec!["developer".to_string()],
                vec!["all".to_string(), "ghost".to_string()]
            )
        );
        assert_eq!(targets(&f, "@onur look", you), (vec![], vec![]));
    }
}
