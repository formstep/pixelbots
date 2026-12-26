//! Whose turn it is in a card's copy (spec §7.1): one run at a time writes
//! there, however each was started. A run waits for its turn before it takes
//! a slot, and takes its turn in the transaction that places it in the copy;
//! from then on the copy is its own until it ends. Runs that only answer
//! read there beside it.
//!
//! A workflow run has its turn while it runs, its checks and commits too,
//! and leaves the copy to others while it waits for you. It goes on only
//! once none of them works there.

use super::card_of;
use crate::daemon::Daemon;
use crate::host::{FactoryHost, post_notice};
use forge_core::workflow::WorkflowStatus;
use forge_store::card_copies::{self, Copy};
use forge_store::runs::{self, Run};
use forge_store::workflow_runs::{self, WorkflowRun};
use forge_store::{Connection, StoreError, messages};
use tokio_util::sync::CancellationToken;

/// How far back a card is searched for a line that `run` waits.
const LINES_READ: u32 = 100;

/// Wait until it's `run`'s turn in its card's copy, if it's to work in one;
/// false if `stop` came first. The card says what it waits for.
pub async fn wait(
    daemon: &Daemon,
    host: &FactoryHost,
    run: &Run,
    stop: &CancellationToken,
) -> Result<bool, StoreError> {
    let mut written = host.seq.subscribe();
    let mut told = None;
    loop {
        written.borrow_and_update();
        let Some(card) = card_of(host, run).await? else {
            return Ok(true);
        };
        let waiting = run.clone();
        let read = move |c: &Connection| match card_copies::of_card(c, card)? {
            Some(copy) => held_by(c, &copy, &waiting),
            None => Ok(None),
        };
        let Some(by) = host.store.read(read).await? else {
            return Ok(true);
        };
        if told.as_ref() != Some(&by) {
            tell(daemon, host, run, &by).await?;
            told = Some(by);
        }
        tokio::select! {
            () = stop.cancelled() => return Ok(false),
            more = written.changed() => if more.is_err() {
                return Ok(false);
            },
        }
    }
}

/// Say where `run` writes that it waits for `by`, unless a forged that
/// stopped since has said it.
async fn tell(daemon: &Daemon, host: &FactoryHost, run: &Run, by: &str) -> Result<(), StoreError> {
    let text = format!(
        "{} waits as run #{}: {by} works in this card's copy, and one run at a time does.",
        run.bot, run.number
    );
    let (id, run) = (daemon.ids.new_uuid().to_string(), run.clone());
    host.write(daemon.now_ms(), move |tx| {
        let said = messages::history(tx.conn(), &run.channel, None, LINES_READ)?;
        if said.iter().any(|m| m.text == text) {
            return Ok(());
        }
        post_notice(tx, &id, &run.channel, &text, Some(&run.id))
    })
    .await
}

/// What has its turn in `copy`, if `run` must wait for that. One that's
/// placed there has its turn already.
pub(super) fn held_by(
    conn: &Connection,
    copy: &Copy,
    run: &Run,
) -> Result<Option<String>, StoreError> {
    let placed = run.workspace_path.as_ref() == Some(&copy.path);
    if placed || run.mode.only_answers() {
        return Ok(None);
    }
    if let Some(writer) = writers(conn, copy)?.first() {
        return Ok(Some(format!("run #{}", writer.number)));
    }
    let workflows = workflow_runs::of_card(conn, copy.card)?;
    let running = workflows
        .last()
        .filter(|w| w.status == WorkflowStatus::Running && w.worktree_path.is_some());
    Ok(running.map(|w| format!("workflow run #{}", w.number)))
}

/// Whether the workflow run `run` must wait, as a run that's no step of one
/// has its turn in its card's copy.
pub fn keeps_waiting(conn: &Connection, run: &WorkflowRun) -> Result<bool, StoreError> {
    let Some(card) = run.card.filter(|_| run.worktree_path.is_some()) else {
        return Ok(false);
    };
    let Some(copy) = card_copies::of_card(conn, card)? else {
        return Ok(false);
    };
    let writers = writers(conn, &copy)?;
    Ok(writers.iter().any(|run| run.workflow_run.is_none()))
}

/// The runs placed in `copy` that may write there and haven't ended.
fn writers(conn: &Connection, copy: &Copy) -> Result<Vec<Run>, StoreError> {
    let mut there = runs::unfinished(conn)?;
    there.retain(|run| run.workspace_path.as_ref() == Some(&copy.path) && !run.mode.only_answers());
    Ok(there)
}
