//! Where a card's work is, or will be, as its page says it (spec §7.1,
//! §17.2): in its copy, or in your checkout and why.

use crate::board::done::by_pull_request;
use crate::copies;
use crate::daemon::Daemon;
use crate::git::copying;
use crate::host::FactoryHost;
use crate::local::Folder;
use crate::rpc::{Failure, approvals::files_changed, stored};
use crate::worktrees;
use forge_core::diff::FilesChanged;
use forge_proto::{Actor, CardColumn, CardCopy, CardInfo, CardWorks, CopyToCome};
use forge_store::card_arrivals::{self, Arrival, Step};
use forge_store::card_copies::{self, Copy};
use std::path::Path;

/// `None` if there's nowhere to say: its project has no folder, its folder
/// is on no branch, or no bot would begin it.
pub(super) async fn of(
    daemon: &Daemon,
    host: &FactoryHost,
    card: &CardInfo,
) -> Result<Option<CardWorks>, Failure> {
    let n = stored(card.number);
    let read = move |c: &forge_store::Connection| {
        let copy = card_copies::of_card(c, n)?;
        let checkout = card_copies::checkout(c, n)?;
        Ok((copy, checkout, card_arrivals::of_card(c, n)?))
    };
    let (copy, checkout, yes) = host.store.read(read).await?;
    let place = host.workplaces().find(&card.project).ok();
    let folder = place.and_then(|place| place.folder);
    if let Some(copy) = copy {
        let brings = folder.map(|f| host.local.copying(&f.name).bring);
        let merges_nothing = match host.loaded() {
            Ok(loaded) => {
                let read =
                    move |c: &forge_store::Connection| by_pull_request(c, &loaded.factory, n);
                host.store.read(read).await?
            }
            Err(_) => false,
        };
        let changed = changed(daemon, host, &copy).await?;
        return Ok(Some(CardWorks::Copy(CardCopy {
            brings: brings.unwrap_or_default(),
            by_pull_request: merges_nothing,
            ..in_copy(copy, changed, yes)
        })));
    }
    let Some(folder) = folder else {
        return Ok(None);
    };
    if let Some(why) = checkout {
        return Ok(Some(in_checkout(&folder, why)));
    }
    let to_begin = matches!(card.assignee, Some(Actor::Bot(_))) && card.column != CardColumn::Done;
    if !to_begin {
        return Ok(None);
    }
    Ok(to_come(daemon, host, &folder).await)
}

fn in_checkout(folder: &Folder, why: String) -> CardWorks {
    CardWorks::Checkout {
        folder: folder.path.display().to_string(),
        why,
    }
}

fn in_copy(copy: Copy, changed: Option<FilesChanged>, yes: Option<Arrival>) -> CardCopy {
    let came = match yes.map(|yes| yes.step) {
        Some(Step::In(came)) => Some(came),
        _ => None,
    };
    CardCopy {
        branch: copy.branch,
        onto: copy.onto,
        folder: copy.there.then_some(copy.path),
        changed: changed.map(files_changed),
        left_out: copy.left_out.files,
        left_out_names: copy.left_out.names,
        not_committed: copy.problem,
        brings: Vec::new(),
        is_in: came.is_some(),
        merged: came.and_then(|came| came.merge),
        by_pull_request: false,
    }
}

/// How much `copy` changed: while a run of the card's works there it's
/// counted now, what isn't committed too.
async fn changed(
    daemon: &Daemon,
    host: &FactoryHost,
    copy: &Copy,
) -> Result<Option<FilesChanged>, Failure> {
    let (top, there) = (Path::new(&copy.path), copy.clone());
    let read = move |c: &forge_store::Connection| copies::left::working_in(c, &there);
    if host.store.read(read).await?.is_empty() || !copy.there || !top.is_dir() {
        return Ok(copy.changed);
    }
    let env = worktrees::wall(daemon, top).await;
    let counted = copying::so_far(top, &env, (&copy.onto, &copy.base)).await;
    Ok(counted.ok().or(copy.changed))
}

/// What a card of a project that works in `folder` gets as it starts.
async fn to_come(daemon: &Daemon, host: &FactoryHost, folder: &Folder) -> Option<CardWorks> {
    let dir = folder.path.as_path();
    let env = worktrees::git_env(daemon, dir).await;
    if let Some(why) = copies::why_not(host, folder, &env).await.ok()? {
        return Some(in_checkout(folder, why));
    }
    let onto = copying::on_branch(dir, &env).await?;
    let left_out = copying::uncommitted(dir, &env).await.ok()?;
    Some(CardWorks::GetsCopy(CopyToCome {
        onto,
        left_out: u32::try_from(left_out.len()).unwrap_or(u32::MAX),
        brings: host.local.copying(&folder.name).bring,
    }))
}
