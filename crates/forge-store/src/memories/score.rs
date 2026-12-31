//! When a memory's score moves (ADR 67, points 3 and 14 to 17).
//!
//! Its bot says that it held or was wrong ([`judge`]), or a week of its
//! bot's work had no use for it ([`weigh`]). The numbers are
//! `forge_core::memory::score`'s.
//!
//! What each run said is kept (`memory_judged`), so that a card counts once.
//! Two of two projects that say the same become one for every project here,
//! as their scores get there.

use super::gone::{self, Going, How};
use super::{COLUMNS, FROM, Memory, Refused, Whose, may_touch, must_get, query};
use crate::runs::{self, Run};
use crate::{Result, StoreError, Tx};
use forge_core::chat::Place;
use forge_core::memory::score::{self, IDLE_WEEK, LOWEST, WEEK_MS};
use rusqlite::{Connection, params};

/// What a bot says of a memory at the end of its work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Held,
    Wrong,
}

/// What came of a verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Came {
    Scored,
    /// This run said it before, or one of the same card that it held.
    Already,
    /// It was wrong, but is for every project: a bot's word alone doesn't take
    /// it.
    Stays,
    /// Its score is too low now: it's gone.
    Dropped,
    /// It and one of another project became the one of this number, for
    /// every project.
    General(i64),
}

/// `bot` says in the run `run_id` that its memory `id` held or was wrong.
///
/// A run judges what it can be given: its project's, those for every project
/// and those whose project isn't known. A marked run judges only marked ones.
/// One whose project isn't known is this project's from the first run in
/// which it held.
pub fn judge(
    tx: &mut Tx<'_>,
    bot: &str,
    id: i64,
    run_id: &str,
    verdict: Verdict,
) -> Result<Result<Came, Refused>> {
    let Some(memory) = super::current(tx.conn(), bot, id)? else {
        return Ok(Err(Refused::Missing));
    };
    let run = run(tx.conn(), run_id)?;
    if !may_touch(run.tainted, &memory) {
        return Ok(Err(Refused::Unmarked));
    }
    if matches!(&memory.whose, Whose::Project(project) if *project != run.project) {
        return Ok(Err(Refused::Elsewhere));
    }
    match verdict {
        Verdict::Held => held(tx, &memory, &run),
        Verdict::Wrong => wrong(tx, &memory, &run),
    }
    .map(Ok)
}

pub(super) fn run(conn: &Connection, id: &str) -> Result<Run> {
    runs::get(conn, id)?.ok_or_else(|| StoreError::NotFound(format!("there's no run {id}")))
}

/// `saved`, which `run` saved just now, says the same as `same`: two of two
/// projects, both marked or neither, held once each where they are, and may
/// become one at once. `saved` as it is after that, gone if the other stays.
pub(super) fn said_the_same(
    tx: &mut Tx<'_>,
    saved: Memory,
    same: &Memory,
    run: &Run,
) -> Result<Memory> {
    let of_two_projects = matches!(
        (&saved.whose, &same.whose),
        (Whose::Project(one), Whose::Project(other)) if one != other
    );
    if !of_two_projects || saved.tainted != same.tainted {
        return Ok(saved);
    }
    set(tx, saved.id, score::held(saved.score))?;
    held(tx, same, run)?;
    let saved = super::of_bot(tx.conn(), &saved.bot, saved.id)?;
    Ok(saved.expect("it was saved just now"))
}

/// `memory` held in `run`, which may be of another project if the bot saved
/// there that it says the same.
fn held(tx: &mut Tx<'_>, memory: &Memory, run: &Run) -> Result<Came> {
    if !keep_verdict(tx, memory.id, run, Verdict::Held)? {
        return Ok(Came::Already);
    }
    let its_project = match &memory.whose {
        Whose::Project(project) => Some(project.as_str()),
        Whose::NotKnown => Some(run.project.as_str()),
        Whose::EveryProject => None,
    };
    tx.conn().execute(
        "UPDATE memories SET score = ?2, project = ?3 WHERE id = ?1",
        params![memory.id, score::held(memory.score), its_project],
    )?;
    let memory = must_get(tx.conn(), memory.id)?;
    Ok(match general_with(tx.conn(), &memory)? {
        Some((other, score)) => Came::General(become_one(tx, memory, other, score, run)?),
        None => Came::Scored,
    })
}

/// `memory` was wrong in `run`. One for every project stops at the lowest
/// score: a bot's word alone doesn't undo what holds elsewhere, or what you
/// said (ADR 67, points 8 and 14).
fn wrong(tx: &mut Tx<'_>, memory: &Memory, run: &Run) -> Result<Came> {
    if !keep_verdict(tx, memory.id, run, Verdict::Wrong)? {
        return Ok(Came::Already);
    }
    let score = score::wrong(memory.score);
    if matches!(memory.whose, Whose::EveryProject) {
        set(tx, memory.id, score.max(LOWEST))?;
        return Ok(Came::Stays);
    }
    set(tx, memory.id, score)?;
    if score >= LOWEST {
        return Ok(Came::Scored);
    }
    let dropped = Going {
        how: How::Dropped,
        run: Some(&run.id),
        why: Some("it was wrong"),
    };
    gone::go(tx, memory, dropped)?;
    Ok(Came::Dropped)
}

fn set(tx: &Tx<'_>, id: i64, score: i64) -> Result<()> {
    let sql = "UPDATE memories SET score = ?2 WHERE id = ?1";
    tx.conn().execute(sql, [id, score])?;
    Ok(())
}

/// Keep what `run` says of the memory `id`; whether it counts. That it held
/// counts once for each card, however many runs work on that, and once for a
/// run without one.
pub(super) fn keep_verdict(tx: &Tx<'_>, id: i64, run: &Run, verdict: Verdict) -> Result<bool> {
    let card = run.card.or_else(|| Place::card_of(&run.channel));
    let kept = tx.conn().execute(
        "INSERT INTO memory_judged (memory, run_id, held, card, at)
         SELECT ?1, ?2, ?3, ?4, ?5 WHERE NOT EXISTS (
             SELECT 1 FROM memory_judged
             WHERE memory = ?1 AND held = ?3 AND (run_id = ?2 OR (?3 AND card = ?4)))",
        params![id, run.id, verdict == Verdict::Held, card, tx.now_ms()],
    )?;
    Ok(kept == 1)
}

/// The memory of another project that says the same as `memory`, as their
/// bot said, and the score of the one they become; if neither is marked and
/// their scores are enough. The one with the highest score, if more do.
fn general_with(conn: &Connection, memory: &Memory) -> Result<Option<(Memory, i64)>> {
    let Whose::Project(project) = &memory.whose else {
        return Ok(None);
    };
    if memory.tainted {
        return Ok(None);
    }
    let same = query(
        conn,
        &format!(
            "SELECT {COLUMNS} FROM {FROM}
             WHERE (m.same_as = ?1 OR m.id = ?2) AND m.bot_id = ?3 AND m.project != ?4
                 AND m.tainted = 0 AND m.deleted_at IS NULL
             ORDER BY m.score DESC, m.id DESC LIMIT 1"
        ),
        params![memory.id, memory.same_as, memory.bot, project],
    )?;
    Ok(same.into_iter().next().and_then(|other| {
        let score = score::of_both(memory.score, other.score)?;
        Some((other, score))
    }))
}

/// Two that say the same become one for every project: the one with the
/// higher score, or else the newer, stays with its number, and the other
/// goes for it. Which one stays.
fn become_one(tx: &mut Tx<'_>, one: Memory, other: Memory, score: i64, run: &Run) -> Result<i64> {
    let (stays, goes) = if (one.score, one.id) > (other.score, other.id) {
        (one, other)
    } else {
        (other, one)
    };
    tx.conn().execute(
        "UPDATE memories SET general = 1, project = NULL, score = ?2 WHERE id = ?1",
        [stays.id, score],
    )?;
    tx.conn().execute(
        "UPDATE memories SET merged_into = ?2 WHERE id = ?1",
        [goes.id, stays.id],
    )?;
    let replaced = Going {
        how: How::Replaced,
        run: Some(&run.id),
        why: Some("it said the same as one of another project, and one is kept for every project"),
    };
    gone::go(tx, &goes, replaced)?;
    Ok(stays.id)
}

/// Take what they lose from the memories that a week went by for, and let
/// those go whose score is too low then. How many went.
///
/// A memory's weeks are counted from when it was saved. One counts if its
/// bot worked in the memory's project then, or in any for one that's of
/// none, and the memory neither fitted a request nor held. A run that only
/// answers is no work, and a marked one's doesn't count: it can't say that
/// an unmarked memory held, so its silence proves nothing. Several weeks may
/// have ended since the last look, as when forged was stopped.
pub fn weigh(tx: &mut Tx<'_>) -> Result<usize> {
    let sql = "UPDATE memories AS m SET weighed_at = weighed_at + ?2,
             score = score - ?3 * (
                 COALESCE(last_used_at, 0) <= weighed_at
                 AND NOT EXISTS (SELECT 1 FROM memory_judged j
                     WHERE j.memory = m.id AND j.held AND j.at > m.weighed_at)
                 AND EXISTS (SELECT 1 FROM runs r JOIN run_steps s ON s.run_id = r.id
                     WHERE r.bot = m.bot_id AND (m.project IS NULL OR r.project = m.project)
                         AND r.tainted = 0
                         AND r.mode NOT IN (SELECT value FROM json_each(?4))
                         AND r.created_at <= m.weighed_at + ?2
                         AND (r.finished_at IS NULL OR r.finished_at > m.weighed_at)
                         AND s.started_at > m.weighed_at AND s.started_at <= m.weighed_at + ?2))
         WHERE deleted_at IS NULL AND weighed_at + ?2 <= ?1";
    let answering = runs::only_answering();
    // Each round takes one week of each memory that has one ended.
    while tx
        .conn()
        .execute(sql, params![tx.now_ms(), WEEK_MS, IDLE_WEEK, answering])?
        > 0
    {}
    let faded = query(
        tx.conn(),
        &format!("SELECT {COLUMNS} FROM {FROM} WHERE m.deleted_at IS NULL AND m.score < ?1"),
        [LOWEST],
    )?;
    for memory in &faded {
        let going = Going {
            how: How::Faded,
            run: None,
            why: None,
        };
        gone::go(tx, memory, going)?;
    }
    Ok(faded.len())
}

#[cfg(test)]
mod tests;
