//! A card's copy goes once the card is done, or after 7 days in which
//! nothing ran in it (spec §7.1). The card's branch goes with it once your
//! yes brought the work in; else it stays, and the copy is made again from
//! it when work goes on. What's in it and not committed is committed first,
//! and a copy where that can't be done stays.

use super::left;
use crate::daemon::Daemon;
use crate::git::copying;
use crate::host::FactoryHost;
use crate::worktrees;
use forge_core::Slug;
use forge_store::card_arrivals::Step;
use forge_store::card_copies::{self, Copy};
use forge_store::{Connection, StoreError, card_arrivals, cards};
use std::path::Path;
use std::sync::Arc;

/// Look in every factory, again and again, until forged stops. Apart from the
/// other looks, as a large copy takes a while to remove.
pub async fn keep_looking(daemon: Arc<Daemon>) {
    let mut ticks = tokio::time::interval(daemon.cfg.here.looks_every);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    while !daemon.is_draining() {
        ticks.tick().await;
        for host in daemon.hosts() {
            if let Err(e) = look(&daemon, &host).await {
                tracing::error!(factory = %host.id, error = %e, "cards' copies can't be looked at");
            }
        }
    }
}

/// Have each branch take the commit a stopped forged wrote for it, and
/// remove the copies of the cards that are done. One whose work can't be
/// committed is left to [`sweep`], which tries less often.
async fn look(daemon: &Daemon, host: &FactoryHost) -> Result<(), StoreError> {
    for (copy, done) in there(host).await? {
        if done && copy.problem.is_none() {
            remove(daemon, host, copy.card).await?;
        } else if copy.unlanded.is_some() {
            let _one_at_a_time = host.copies.lock().await;
            let card = copy.card;
            let read = host.store.read(move |c| card_copies::of_card(c, card));
            if let Some(copy) = read.await?
                && let Err(e) = left::land(daemon, host, copy).await
            {
                tracing::error!(card, error = %e, "a card's commit isn't on its branch yet");
            }
        }
    }
    Ok(())
}

/// Remove the copies that nothing ran in for `stays_ms`, those of the cards
/// that are done, and what's left on disk of any that isn't there.
pub async fn sweep(daemon: &Daemon, host: &FactoryHost, stays_ms: i64) -> Result<(), StoreError> {
    for (copy, done) in there(host).await? {
        if done || daemon.now_ms() - copy.used_at_ms >= stays_ms {
            remove(daemon, host, copy.card).await?;
        }
    }
    let Ok(entries) = std::fs::read_dir(worktrees::folder(daemon, host)) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(card) = name.strip_prefix(NAMED).and_then(|n| n.parse().ok()) else {
            continue;
        };
        // One that's being made isn't there yet either.
        let _one_at_a_time = host.copies.lock().await;
        let copy = host.store.read(move |c| card_copies::of_card(c, card));
        if copy.await?.is_none_or(|copy| !copy.there) {
            worktrees::remove(daemon, host, &entry.path()).await;
        }
    }
    Ok(())
}

/// What the folder of a card's copy is called, before the card's number.
pub const NAMED: &str = "card-";

/// The copies that are there, each with whether its card is done.
async fn there(host: &FactoryHost) -> Result<Vec<(Copy, bool)>, StoreError> {
    let read = |c: &Connection| {
        let all = card_copies::there(c)?.into_iter().map(|copy| {
            let card = cards::get(c, copy.card)?;
            let done = card.is_some_and(|card| card.is_done());
            Ok((copy, done))
        });
        all.collect()
    };
    host.store.read(read).await
}

/// Remove the copy of `card` unless something works in it, or on the card:
/// after its work is committed, and written down before anything of it goes.
async fn remove(daemon: &Daemon, host: &FactoryHost, card: i64) -> Result<(), StoreError> {
    let _one_at_a_time = host.copies.lock().await;
    let copy = host.store.read(move |c| card_copies::of_card(c, card));
    let Some(copy) = copy.await?.filter(|copy| copy.there) else {
        return Ok(());
    };
    // What's in it isn't all the card's work while that comes in.
    let comes_in = move |c: &Connection| {
        let yes = card_arrivals::of_card(c, card)?;
        Ok(yes.is_some_and(|yes| yes.turn.is_some() || yes.has_the_copy()))
    };
    if host.store.read(comes_in).await? || left::busy(host, &copy).await? {
        return Ok(());
    }
    let path = copy.path.clone();
    // One that somebody removed has nothing left to commit.
    let has_files = Path::new(&path).is_dir();
    if has_files {
        left::settle(daemon, host, copy).await?;
    }
    let removing = host.write(daemon.now_ms(), move |tx| {
        let copy = card_copies::of_card(tx.conn(), card)?;
        let Some(copy) = copy.filter(|copy| copy.there && copy.unlanded.is_none()) else {
            return Ok(false);
        };
        if has_files && let Some(why) = &copy.problem {
            tracing::warn!(card, %why, "a card's copy stays: what's in it isn't committed");
            return Ok(false);
        }
        // Work may have begun since.
        if left::works_in(tx.conn(), &copy)? {
            return Ok(false);
        }
        card_copies::removing(tx, card).map(|_| true)
    });
    if removing.await? {
        worktrees::remove(daemon, host, Path::new(&path)).await;
        tracing::info!(card, "a card's copy is removed");
        if let Err(e) = drop_branch(daemon, host, card).await? {
            tracing::warn!(card, error = %e, "the branch of a card whose work is in stays");
        }
    }
    Ok(())
}

/// The copies of `project`'s cards that are there.
pub async fn of_project(host: &FactoryHost, project: &Slug) -> Result<Vec<Copy>, StoreError> {
    let of = project.clone();
    let read = move |c: &Connection| {
        let mut its = Vec::new();
        for copy in card_copies::there(c)? {
            if cards::get(c, copy.card)?.is_some_and(|card| card.project == of.as_str()) {
                its.push(copy);
            }
        }
        Ok(its)
    };
    host.store.read(read).await
}

/// Commit what's in `copies`, each onto its card's branch, as their project
/// is to be deleted (ADR 71): the branches stay. The first card of which
/// something can't be committed: its chat says why. The caller holds
/// [`FactoryHost::copies`].
pub async fn commit_all(
    daemon: &Daemon,
    host: &FactoryHost,
    copies: Vec<Copy>,
) -> Result<Option<i64>, StoreError> {
    for copy in copies {
        let card = copy.card;
        // One that somebody removed has nothing left to commit.
        if !Path::new(&copy.path).is_dir() {
            continue;
        }
        left::settle(daemon, host, copy).await?;
        let read = host.store.read(move |c| card_copies::of_card(c, card));
        // What's written for its branch isn't there until that takes it.
        if read
            .await?
            .is_some_and(|copy| copy.problem.is_some() || copy.unlanded.is_some())
        {
            return Ok(Some(card));
        }
    }
    Ok(None)
}

/// Delete the branch of `card`, whose copy is gone, if your yes brought its
/// work in: the merge has all of it. Only from the commit that's in.
async fn drop_branch(
    daemon: &Daemon,
    host: &FactoryHost,
    card: i64,
) -> Result<Result<(), String>, StoreError> {
    let read = move |c: &Connection| {
        let yes = card_arrivals::of_card(c, card)?;
        Ok((yes, card_copies::of_card(c, card)?))
    };
    let (Some(yes), Some(copy)) = host.store.read(read).await? else {
        return Ok(Ok(()));
    };
    let Step::In(came) = yes.step else {
        return Ok(Ok(()));
    };
    let dir = Path::new(&copy.repository);
    let env = worktrees::git_env(daemon, dir).await;
    Ok(copying::drop_merged(dir, &env, &copy.branch, &came.onto).await)
}
