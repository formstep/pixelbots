//! A folder's checks on a card's work merged with the branch it goes back
//! to (spec §10.1), run in the card's copy: its files are the merge's
//! meanwhile, which the store knows before and until they're put back
//! ([`Arrival::has_the_copy`]), so nobody takes them for the card's work.
//!
//! What runs is the bots' code, so it gets no more than the commands of the
//! card's bots had: their sandbox if one of them has it, and no secret.
//!
//! [`Arrival::has_the_copy`]: forge_store::card_arrivals::Arrival::has_the_copy

use crate::checks::{Checking, Ran, Reach, end_of};
use crate::copies::said;
use crate::daemon::Daemon;
use crate::git::step;
use crate::host::FactoryHost;
use crate::runner::Ending;
use crate::worktrees;
use forge_core::arrival::{Cause, Trouble};
use forge_store::card_copies::{self, Copy};
use forge_store::{StoreError, card_arrivals, runs};
use std::path::Path;
use tokio_util::sync::CancellationToken;

/// Run `command`, a check of `folder`, in the copy on the commit `merge`,
/// and on nothing that an earlier check left. `pass` tells its snapshots
/// from another's.
///
/// `Ok(None)` if it passed, else why the work can't come in; the error is
/// that the copy can't be used any more, and why.
pub(super) async fn check(
    (daemon, host): (&Daemon, &FactoryHost),
    (copy, folder): (&Copy, &str),
    (merge, command): (&str, &str),
    pass: &str,
    stop: &CancellationToken,
) -> Result<Option<Cause>, Broken> {
    let top = Path::new(&copy.path);
    let put = {
        let _one_at_a_time = host.copies.lock().await;
        let env = worktrees::wall(daemon, top).await;
        step::put_files(top, &env, merge).await
    };
    put.map_err(|e| broken("Git refused to put the merge in the card's copy", Some(e)))?;
    let path = copy.path.clone();
    let there = host.store.read(move |c| runs::in_folder(c, &path)).await;
    let there = there.map_err(|e| broken(said(e), None))?;
    let loaded = host.loaded().map_err(|e| broken(e, None))?;
    let bots = &loaded.factory.bots;
    let sandboxed = there.iter().any(|run| {
        // One that's gone may have had it.
        let bot = bots.get(run.bot.as_str());
        bot.is_none_or(|bot| bot.config.permissions.sandbox.holds(run.mode))
    });
    let last = there.last().and_then(|run| bots.get(run.bot.as_str()));
    let checking = Checking {
        daemon,
        host,
        top,
        reach: if sandboxed || there.is_empty() {
            Reach::Worktree
        } else {
            Reach::Mac
        },
        env: last.map_or(&[], |bot| &bot.config.permissions.env),
        snapshots: &format!("card-{}-", copy.card),
        stop,
    };
    // One that planted what Forge's git would obey has the copy gone.
    let ran = checking.ran(&[command.to_string()], pass).await;
    let ran = ran.map_err(|told| {
        let said = format!("`{command}` left what it mustn't in the card's copy, which is removed");
        broken(said, Some(told))
    });
    let unpassed = match ran? {
        Ran::Passed => return Ok(None),
        Ran::Unrun(why) => return Ok(Some(not_started(command, &why, folder))),
        Ran::Unpassed(unpassed) => unpassed,
    };
    if let Some(Ending::Exited(127)) = unpassed.ending
        && let Some(last) = unpassed.printed.trim_end().lines().last()
        && last.starts_with("forge: command not found: ")
    {
        return Ok(Some(not_started(
            command,
            "there's no such program",
            folder,
        )));
    }
    let ran_out_ms = match unpassed.ending {
        None => return Ok(Some(not_started(command, &unpassed.said, folder))),
        Some(Ending::TimedOut(limit)) => Some(u64::try_from(limit.as_millis()).unwrap_or(u64::MAX)),
        Some(Ending::Exited(_) | Ending::Signalled(_) | Ending::Stopped) => None,
    };
    Ok(Some(Cause::Check {
        command: command.into(),
        ran_out_ms,
        printed: end_of(&unpassed.printed),
    }))
}

/// The check `command` of `folder` was never at work, and `why`: that's
/// yours to mend and no bot's.
fn not_started(command: &str, why: &str, folder: &str) -> Cause {
    let why = why.trim_end_matches('.');
    Cause::Other(Trouble {
        said: format!("`{command}` couldn't be started: {why}"),
        to_do: Some(format!(
            "Change it with `forge folder change {folder} --check \"…\"`{}",
            Trouble::OR_AGAIN
        )),
        ..Trouble::default()
    })
}

/// A copy that a check left so that Forge's git mustn't, or can't, work in
/// it, and why.
#[derive(Debug)]
pub(super) struct Broken(pub Trouble);

fn broken(said: impl Into<String>, printed: Option<String>) -> Broken {
    Broken(Trouble {
        said: said.into(),
        printed,
        ..Trouble::default()
    })
}

/// Put the files of the copy of `card` back to what its branch has, if a
/// check had them; a copy where that can't be done goes, and is made again
/// from the branch.
pub(super) async fn put_back(
    daemon: &Daemon,
    host: &FactoryHost,
    card: i64,
) -> Result<(), StoreError> {
    let _one_at_a_time = host.copies.lock().await;
    let read = move |c: &forge_store::Connection| {
        let yes = card_arrivals::of_card(c, card)?;
        Ok((yes, card_copies::of_card(c, card)?))
    };
    let (yes, copy) = host.store.read(read).await?;
    if !yes.is_some_and(|yes| yes.unclean) {
        return Ok(());
    }
    if let Some(copy) = copy.filter(|copy| copy.there) {
        let top = Path::new(&copy.path);
        let env = worktrees::wall(daemon, top).await;
        let put = async {
            step::on(top, &env, &copy.branch).await?;
            // To the branch as it is: a commit you made there meanwhile
            // stays, and has you asked again.
            step::put_files(top, &env, "HEAD").await
        };
        if let Err(e) = put.await {
            tracing::warn!(card, error = %e, "a check left its copy so that it's made again");
            remove(daemon, host, &copy).await?;
        }
    }
    cleaned(daemon, host, card).await
}

/// Remove `copy`, which a check broke: nothing of the card's is in it but
/// what its branch has.
pub(super) async fn give_up(
    daemon: &Daemon,
    host: &FactoryHost,
    copy: &Copy,
) -> Result<(), StoreError> {
    let _one_at_a_time = host.copies.lock().await;
    remove(daemon, host, copy).await?;
    cleaned(daemon, host, copy.card).await
}

async fn remove(daemon: &Daemon, host: &FactoryHost, copy: &Copy) -> Result<(), StoreError> {
    let card = copy.card;
    let removing = host.write(daemon.now_ms(), move |tx| {
        card_copies::removing(tx, card).map(drop)
    });
    removing.await?;
    worktrees::remove(daemon, host, Path::new(&copy.path)).await;
    Ok(())
}

async fn cleaned(daemon: &Daemon, host: &FactoryHost, card: i64) -> Result<(), StoreError> {
    let write = move |tx: &mut forge_store::Tx<'_>| card_arrivals::cleaned(tx, card);
    host.write(daemon.now_ms(), write).await
}
