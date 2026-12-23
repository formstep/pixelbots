//! `reader.*` (ADR 37): the extension's request for the next page, and
//! pages you read yourself (`forge reader read`).

use super::Failure;
use crate::daemon::Daemon;
use crate::reader::{Asking, Page};
use forge_core::browser::PageUrl;
use forge_proto::{
    ReaderAsked, ReaderNext, ReaderNextParams, ReaderOutcome, ReaderPage, ReaderReadParams,
    ReaderStatus,
};

pub async fn next(daemon: &Daemon, p: ReaderNextParams) -> Result<ReaderNext, Failure> {
    let done = p.done.map(|done| {
        let outcome = match done.outcome {
            ReaderOutcome::Page(page) => Ok(Page {
                url: page.url,
                title: page.title,
                status: page.status,
                text: page.text,
            }),
            ReaderOutcome::Failed(why) => Err(why),
        };
        (done.id, outcome)
    });
    let asking = Asking {
        profile: p.profile,
        sites: p.sites,
        done,
    };
    let next = daemon.reader.next(asking).await;
    let page = next.map_err(|taken| Failure::conflict(taken.to_string()))?;
    Ok(ReaderNext {
        page: page.map(|page| ReaderAsked {
            id: page.id,
            url: page.url,
        }),
    })
}

pub async fn read(daemon: &Daemon, p: ReaderReadParams) -> Result<ReaderPage, Failure> {
    let url = PageUrl::parse(&p.url).map_err(|e| Failure::invalid(e.to_string()))?;
    if !url.is_https() {
        return Err(Failure::invalid(format!(
            "`{url}` isn't an `https` address, and Forge Reader opens no other"
        )));
    }
    let page = daemon.reader.read(&url).await;
    let page = page.map_err(|e| Failure::conflict(e.to_string()))?;
    Ok(ReaderPage {
        url: page.url,
        title: page.title,
        status: page.status,
        text: page.text,
    })
}

pub fn status(daemon: &Daemon) -> ReaderStatus {
    let sites = daemon.reader.sites();
    ReaderStatus {
        connected: sites.is_some(),
        sites: sites.unwrap_or_default(),
    }
}
