//! `result.*`: what the bots' work came to, as you look at it (spec §10.5,
//! ADR 70). A phone reads completed work and picture pieces through its
//! own projection. No bot calls them. Words omit the secrets known now.

use super::{Failure, Reply, host, ok, params, stored, wire};
use crate::daemon::Daemon;
use crate::redaction;
use forge_core::caller::Caller;
use forge_core::redact::Redactor;
use forge_proto::{
    PictureSide, ResultInfo, ResultListParams, ResultPictureParams, ToolImage, TriedInfo,
};
use forge_store::results::{self, Shown, Side};
use serde_json::Value;

/// The most listed at once.
const MOST: u32 = 200;

#[cfg(test)]
mod tests;

pub async fn list(daemon: &Daemon, p: Value, by: Caller) -> Reply {
    if matches!(by, Caller::Phone(_)) {
        return crate::phone::results::list(daemon, params(p)?).await;
    }
    listing(daemon, params(p)?, results::pages::Visibility::Local).await
}

pub(crate) async fn listing(
    daemon: &Daemon,
    p: ResultListParams,
    visibility: results::pages::Visibility,
) -> Reply {
    let before = p
        .before
        .map(|c| {
            let card = i64::try_from(c.card)
                .ok()
                .filter(|card| *card > 0)
                .ok_or_else(|| Failure::invalid("invalid result cursor card"))?;
            Ok::<_, Failure>(results::pages::Cursor {
                at_ms: c.at_ms,
                card,
            })
        })
        .transpose()?;
    if before.is_some() && p.project.is_none() {
        return Err(Failure::invalid("a result cursor needs a project"));
    }
    let project = p
        .project
        .map(|name| forge_core::Slug::new(&name).map_err(|e| Failure::invalid(e.to_string())))
        .transpose()?;
    let host = host(daemon, p.factory.as_deref())?;
    let limit = p.limit.min(MOST);
    if let Some(project) = project {
        let page = host
            .store
            .read(move |c| {
                // A project's Done list and its total never include previews.
                // Only the unscoped local list below serves pending Done asks.
                results::pages::list(
                    c,
                    &project,
                    before,
                    limit,
                    results::pages::Visibility::Finished,
                )
            })
            .await?;
        let secrets = redaction::for_factory(daemon, &host).await;
        return ok(forge_proto::ResultPage {
            results: page
                .results
                .into_iter()
                .map(|r| info(r, &secrets))
                .collect(),
            total: wire(page.total),
            next: page.next.map(|c| forge_proto::ResultCursor {
                at_ms: c.at_ms,
                card: wire(c.card),
            }),
        });
    }
    let shown = host
        .store
        .read(move |c| match visibility {
            results::pages::Visibility::Local => results::list(c, limit),
            results::pages::Visibility::Finished => results::finished_list(c, limit),
        })
        .await?;
    let secrets = redaction::for_factory(daemon, &host).await;
    ok(shown
        .into_iter()
        .map(|r| info(r, &secrets))
        .collect::<Vec<_>>())
}

pub async fn picture(daemon: &Daemon, p: Value, by: Caller) -> Reply {
    use base64::Engine as _;
    if matches!(by, Caller::Phone(_)) {
        return ok(crate::phone::results::picture(daemon, params(p)?).await?);
    }
    let p: ResultPictureParams = params(p)?;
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
    ok(ToolImage {
        mime_type: found.mime_type,
        data: base64::engine::general_purpose::STANDARD.encode(found.bytes),
    })
}

pub(crate) fn info(shown: Shown, secrets: &Redactor) -> ResultInfo {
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
        done_at_ms: shown.done_at_ms,
        pictures: pictures
            .into_iter()
            .filter_map(|(side, has)| has.then_some(side))
            .collect(),
    }
}
