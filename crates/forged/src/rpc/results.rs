//! `result.*`: what the bots' work came to, as you look at it (spec §10.3,
//! ADR 70). Yours alone, on this Mac: neither a bot's session nor a phone
//! calls them. Words go out without the secrets known now.

use super::{Failure, host, stored, wire};
use crate::daemon::Daemon;
use crate::redaction;
use forge_core::redact::Redactor;
use forge_proto::{
    PictureSide, ResultInfo, ResultListParams, ResultPictureParams, ToolImage, TriedInfo,
};
use forge_store::results::{self, Shown, Side};

/// The most listed at once.
const MOST: u32 = 200;

pub async fn list(daemon: &Daemon, p: ResultListParams) -> Result<Vec<ResultInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let limit = p.limit.min(MOST);
    let shown = host.store.read(move |c| results::list(c, limit)).await?;
    let secrets = redaction::for_factory(daemon, &host).await;
    Ok(shown.into_iter().map(|r| info(r, &secrets)).collect())
}

pub async fn picture(daemon: &Daemon, p: ResultPictureParams) -> Result<ToolImage, Failure> {
    use base64::Engine as _;
    let host = host(daemon, p.factory.as_deref())?;
    let side = match p.side {
        PictureSide::Before => Side::Before,
        PictureSide::After => Side::After,
    };
    let card = stored(p.card);
    let found = host
        .store
        .read(move |c| results::picture(c, card, side))
        .await?;
    let found = found
        .ok_or_else(|| Failure::not_found(format!("card #{} shows no such picture", p.card)))?;
    Ok(ToolImage {
        mime_type: found.mime_type,
        data: base64::engine::general_purpose::STANDARD.encode(found.bytes),
    })
}

fn info(shown: Shown, secrets: &Redactor) -> ResultInfo {
    let pictures = [
        (PictureSide::Before, shown.has_before),
        (PictureSide::After, shown.has_after),
    ];
    let tried = shown.tried.iter().map(|tried| TriedInfo {
        words: secrets.redact(&tried.words).into_owned(),
        worked: tried.worked,
    });
    ResultInfo {
        card: wire(shown.card),
        title: secrets.redact(&shown.title).into_owned(),
        project: shown.project,
        bot: shown.bot,
        run: wire(shown.run),
        words: secrets.redact(&shown.words).into_owned(),
        tried: tried.collect(),
        tainted: shown.tainted,
        at_ms: shown.at_ms,
        pictures: pictures
            .into_iter()
            .filter_map(|(side, has)| has.then_some(side))
            .collect(),
    }
}
