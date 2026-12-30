//! A card's work on its way into the branch it goes back to (spec §10.1):
//! begun by your yes to the commit its branch is at, a folder's cards one
//! at a time and in the order of your yeses.
//!
//! How far it got is written before it's done, so a forged stopped in
//! between goes on from there. Whoever does a step names the turn it's
//! done for ([`Arrival::turn`]): once you took your yes back, or moved the
//! card, that turn is over and nothing more is written for it.

use crate::{Result, StoreError, Tx, cards, counters, json, json_if_any};
use forge_core::arrival::{Arrived, Cause, Missed};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

/// A card's work that comes in, is in, or didn't come in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arrival {
    pub card: i64,
    /// The folder of the repository it comes into.
    pub repository: String,
    /// The commit of the card's branch that you said yes to.
    pub tip: String,
    pub agreed_at_ms: i64,
    /// The ask you said yes to.
    pub approval: i64,
    /// Its place among those that come in, the lowest first; `None` if it
    /// doesn't now.
    pub turn: Option<i64>,
    pub step: Step,
    /// The last time it didn't come in.
    pub missed: Option<Missed>,
    /// The files of the card's copy are those of a merge that's checked,
    /// also once its turn is over, until they're put back ([`cleaned`]).
    pub unclean: bool,
}

impl Arrival {
    /// Whether nothing else may work in the card's copy now.
    pub fn has_the_copy(&self) -> bool {
        self.unclean || matches!(self.step, Step::Solving { .. })
    }
}

/// How far a card's work got.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum Step {
    /// Its turn hasn't come.
    Waiting,
    /// `again`: your branch moved on while it was checked.
    Merging {
        again: bool,
    },
    /// `merge` is in the files of the card's copy, and `command` runs.
    Checking {
        merge: String,
        command: String,
    },
    /// The branch is about to move, or has. It can't be taken back.
    Landing {
        from: String,
        merge: String,
        /// Those it passed.
        checks: Vec<String>,
    },
    /// They conflict in `files`, and `with` is about to be merged into the
    /// card's branch, for its bot.
    Solving {
        files: Vec<String>,
        with: String,
    },
    /// It isn't in, and nothing is under way.
    Back,
    In(Arrived),
}

const COLUMNS: &str = "card, repository, tip, agreed_at, approval, turn, step, missed, unclean";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Arrival> {
    Ok(Arrival {
        card: r.get(0)?,
        repository: r.get(1)?,
        tip: r.get(2)?,
        agreed_at_ms: r.get(3)?,
        approval: r.get(4)?,
        turn: r.get(5)?,
        step: json(r, 6)?,
        missed: json_if_any(r, 7)?,
        unclean: r.get(8)?,
    })
}

/// What came of your last yes to `card`, if it had a branch then.
pub fn of_card(conn: &Connection, card: i64) -> Result<Option<Arrival>> {
    let sql = format!("SELECT {COLUMNS} FROM card_arrivals WHERE card = ?1");
    Ok(conn.query_row(&sql, [card], from_row).optional()?)
}

/// The cards whose work comes in, in their order.
pub fn coming(conn: &Connection) -> Result<Vec<Arrival>> {
    those(conn, "turn IS NOT NULL ORDER BY turn")
}

/// Those whose turn is over and whose copy isn't put back yet.
pub fn to_clean(conn: &Connection) -> Result<Vec<Arrival>> {
    those(conn, "turn IS NULL AND unclean = 1")
}

fn those(conn: &Connection, which: &str) -> Result<Vec<Arrival>> {
    let sql = format!("SELECT {COLUMNS} FROM card_arrivals WHERE {which}");
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map([], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// `card`'s work, if it comes in now.
pub fn coming_of(conn: &Connection, card: i64) -> Result<Option<Arrival>> {
    Ok(of_card(conn, card)?.filter(|arrival| arrival.turn.is_some()))
}

/// Your yes `approval` to `card` at the commit `tip`: it comes in after
/// those you said yes to before.
pub fn agreed(
    tx: &mut Tx<'_>,
    card: i64,
    repository: &str,
    tip: &str,
    approval: i64,
) -> Result<Arrival> {
    // Never one that was given before: that one may still be worked on.
    let turn = counters::next(tx, "arrival")?;
    tx.conn().execute(
        "INSERT INTO card_arrivals (card, repository, tip, agreed_at, approval, turn, step)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (card) DO UPDATE SET repository = excluded.repository, tip = excluded.tip,
             agreed_at = excluded.agreed_at, approval = excluded.approval, turn = excluded.turn,
             step = excluded.step",
        params![
            card,
            repository,
            tip,
            tx.now_ms(),
            approval,
            turn,
            text(&Step::Waiting)?
        ],
    )?;
    written(tx, card)
}

/// The work of turn `turn` is at `step`; `None`, and nothing is written, if
/// that turn is over.
pub fn at_step(tx: &mut Tx<'_>, card: i64, turn: i64, step: &Step) -> Result<Option<Arrival>> {
    if !is_turn(tx.conn(), card, turn)? {
        return Ok(None);
    }
    let checks = matches!(step, Step::Checking { .. });
    tx.conn().execute(
        "UPDATE card_arrivals SET step = ?2, unclean = unclean OR ?3 WHERE card = ?1",
        params![card, text(step)?, checks],
    )?;
    written(tx, card).map(Some)
}

/// The files of `card`'s copy are its work again, or the copy is gone.
pub fn cleaned(tx: &mut Tx<'_>, card: i64) -> Result<()> {
    let sql = "UPDATE card_arrivals SET unclean = 0 WHERE card = ?1 AND unclean = 1";
    if tx.conn().execute(sql, [card])? > 0 {
        written(tx, card)?;
    }
    Ok(())
}

/// It didn't come in because of `cause`, and its turn is over; `None` if it
/// was already.
pub fn missed(tx: &mut Tx<'_>, card: i64, turn: i64, cause: Cause) -> Result<Option<Missed>> {
    if !is_turn(tx.conn(), card, turn)? {
        return Ok(None);
    }
    let before = of_card(tx.conn(), card)?.and_then(|arrival| arrival.missed);
    let missed = Missed::after(before.as_ref(), cause, tx.now_ms());
    tx.conn().execute(
        "UPDATE card_arrivals SET turn = NULL, step = ?2, missed = ?3 WHERE card = ?1",
        params![card, text(&Step::Back)?, text(&missed)?],
    )?;
    cards::finished::again(tx, card)?;
    written(tx, card)?;
    Ok(Some(missed))
}

/// It's in, and its turn is over. If you put its card in Done meanwhile,
/// what was done on it is answered for now, but for work that came since;
/// else that's so as it's moved.
pub fn arrived(tx: &mut Tx<'_>, card: i64, arrived: Arrived) -> Result<()> {
    tx.conn().execute(
        "UPDATE card_arrivals SET turn = NULL, step = ?2, missed = NULL WHERE card = ?1",
        params![card, text(&Step::In(arrived))?],
    )?;
    if cards::get(tx.conn(), card)?.is_some_and(|card| card.is_done()) {
        cards::finished::in_done(tx, card)?;
    }
    written(tx, card).map(drop)
}

/// Your yes to `card` counts no more: it's as it was before that. `None` if
/// it doesn't come in, or if your branch or the card's moves already.
pub fn take_back(tx: &mut Tx<'_>, card: i64) -> Result<Option<Arrival>> {
    let coming = coming_of(tx.conn(), card)?;
    let goes_on = |a: &Arrival| matches!(a.step, Step::Landing { .. } | Step::Solving { .. });
    let Some(was) = coming.filter(|a| !goes_on(a)) else {
        return Ok(None);
    };
    tx.conn().execute(
        "UPDATE card_arrivals SET turn = NULL, step = ?2 WHERE card = ?1",
        params![card, text(&Step::Back)?],
    )?;
    cards::finished::again(tx, card)?;
    written(tx, card)?;
    Ok(Some(was))
}

/// You said what to do about `card`: what went wrong before isn't counted.
pub fn begin_anew(tx: &mut Tx<'_>, card: i64) -> Result<()> {
    tx.conn().execute(
        "UPDATE card_arrivals SET missed = json_set(missed, '$.in_a_row', 0)
         WHERE card = ?1 AND missed IS NOT NULL",
        [card],
    )?;
    Ok(())
}

/// Whether `turn` is still `card`'s.
pub fn is_turn(conn: &Connection, card: i64, turn: i64) -> Result<bool> {
    Ok(of_card(conn, card)?.is_some_and(|arrival| arrival.turn == Some(turn)))
}

/// `card`'s arrival as it's written now, which clients are told changed.
fn written(tx: &mut Tx<'_>, card: i64) -> Result<Arrival> {
    let data = serde_json::json!({ "number": card, "by": "forge" });
    tx.event("card.arrival", &cards::subject(card), data)?;
    of_card(tx.conn(), card)?
        .ok_or_else(|| StoreError::NotFound(format!("card #{card} never came in")))
}

fn text(value: &impl Serialize) -> Result<String> {
    serde_json::to_string(value).map_err(|e| StoreError::Corrupt(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::testing::make;
    use crate::cards::{By, move_to};
    use crate::testing::store;
    use forge_core::board::Column;

    /// Cards #1 and #2, of which you said yes to #2 first.
    async fn with<R: Send + 'static>(
        f: impl FnOnce(&mut Tx<'_>, i64, i64) -> Result<R> + Send + 'static,
    ) -> R {
        let (_dir, store) = store().await;
        let done = store.write(5, |tx| {
            for title in ["Export", "Filter"] {
                make(tx, title, Column::InProgress)?;
            }
            let second = agreed(tx, 2, "/shop", "bbb", 8)?.turn;
            let first = agreed(tx, 1, "/shop", "aaa", 9)?.turn;
            f(tx, first.expect("a turn"), second.expect("a turn"))
        });
        done.await.expect("written").0
    }

    fn landing() -> Step {
        Step::Landing {
            from: "m".into(),
            merge: "n".into(),
            checks: Vec::new(),
        }
    }

    fn cause() -> Cause {
        Cause::Conflicts {
            files: vec!["a".into()],
            with: "m".into(),
            unmarked: Vec::new(),
        }
    }

    #[tokio::test]
    async fn cards_come_in_in_the_order_of_your_yeses() {
        with(|tx, _, second| {
            let cards = |tx: &Tx<'_>| -> Result<Vec<i64>> {
                Ok(coming(tx.conn())?.iter().map(|a| a.card).collect())
            };
            assert_eq!(cards(tx)?, [2, 1]);
            // One you say yes to again goes behind.
            missed(tx, 2, second, cause())?;
            assert_eq!(cards(tx)?, [1]);
            agreed(tx, 2, "/shop", "ccc", 10)?;
            assert_eq!(cards(tx)?, [1, 2]);
            Ok(())
        })
        .await;
    }

    /// Taken back, moved, or missed: nothing more is written for that yes,
    /// also when you've given another since.
    #[tokio::test]
    async fn nothing_is_written_for_a_turn_thats_over() {
        with(|tx, turn, second| {
            assert_eq!(take_back(tx, 1)?.map(|a| a.tip).as_deref(), Some("aaa"));
            agreed(tx, 1, "/shop", "aaa", 11)?;
            assert_eq!(at_step(tx, 1, turn, &landing())?, None);
            assert_eq!(missed(tx, 1, turn, cause())?, None);
            assert_eq!(of_card(tx.conn(), 1)?.map(|a| a.step), Some(Step::Waiting));

            let version = cards::get(tx.conn(), 2)?.expect("a card").version;
            move_to(tx, 2, version, Column::Backlog, By::You)?;
            assert_eq!(at_step(tx, 2, second, &landing())?, None);
            Ok(())
        })
        .await;
    }

    /// Once the branch moves, a yes can't be taken back: the work may be in.
    #[tokio::test]
    async fn a_yes_isnt_taken_back_once_the_branch_moves() {
        with(|tx, turn, _| {
            at_step(tx, 1, turn, &landing())?.expect("its turn");
            assert_eq!(take_back(tx, 1)?, None);
            let version = cards::get(tx.conn(), 1)?.expect("a card").version;
            move_to(tx, 1, version, Column::Done, By::You)?;
            assert_eq!(of_card(tx.conn(), 1)?.and_then(|a| a.turn), Some(turn));
            Ok(())
        })
        .await;
    }

    /// Its copy has a merge's files from before a check begins until
    /// they're put back, whatever becomes of the yes meanwhile.
    #[tokio::test]
    async fn a_copy_stays_unclean_until_its_put_back() {
        with(|tx, turn, _| {
            let check = Step::Checking {
                merge: "n".into(),
                command: "test".into(),
            };
            at_step(tx, 1, turn, &check)?.expect("its turn");
            take_back(tx, 1)?.expect("it's taken back");
            let left: Vec<i64> = to_clean(tx.conn())?.iter().map(|a| a.card).collect();
            assert_eq!(left, [1]);
            let anew = agreed(tx, 1, "/shop", "aaa", 9)?;
            assert!(anew.has_the_copy(), "a new yes doesn't make it clean");
            cleaned(tx, 1)?;
            assert!(!of_card(tx.conn(), 1)?.expect("it").has_the_copy());
            Ok(())
        })
        .await;
    }

    #[tokio::test]
    async fn what_went_wrong_is_counted_until_you_say_what_to_do() {
        with(|tx, turn, _| {
            let again = |tx: &mut Tx<'_>, turn| {
                let missed = missed(tx, 1, turn, cause())?.expect("its turn");
                let next = agreed(tx, 1, "/shop", "aaa", 9)?.turn.expect("a turn");
                Ok::<_, StoreError>((missed.in_a_row, next))
            };
            let (first, turn) = again(tx, turn)?;
            let (second, turn) = again(tx, turn)?;
            begin_anew(tx, 1)?;
            let (anew, _) = again(tx, turn)?;
            assert_eq!((first, second, anew), (1, 2, 1));
            Ok(())
        })
        .await;
    }
}
