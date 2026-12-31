//! A card's own copy of the repository (spec §7.1).
//!
//! It's the worktree on a branch of the card's that all work on the card
//! happens in. A card has at most one, and one that began in your checkout
//! stays there ([`checkout`]).
//!
//! What's written here comes before the change on disk or after it, so a
//! forged stopped in between finds out how far it got: a copy not
//! [`there`](Copy::there) has no run's work in it, whatever its folder
//! holds, and a commit that's [`unlanded`](Copy::unlanded) is written and
//! may not be on the branch yet.

use crate::{Result, StoreError, Tx, json_if_any};
use forge_core::diff::FilesChanged;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// A card's copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copy {
    pub card: i64,
    /// The folder of the repository it's a copy of.
    pub repository: String,
    /// Its own folder.
    pub path: String,
    /// Its branch, by its short name (`forge/card-80`).
    pub branch: String,
    /// The commit the branch began at.
    pub base: String,
    /// The branch its work goes back to, by its short name.
    pub onto: String,
    /// Whether it's made and not removed since. While it isn't, its folder
    /// may be there half made or half removed, with nothing to keep.
    pub there: bool,
    /// The newest commit Forge knows the branch at.
    pub tip: String,
    /// The commit of a run's work that's written, on its way to the branch.
    pub unlanded: Option<Unlanded>,
    /// How much the branch changed since its base, once that was counted.
    pub changed: Option<FilesChanged>,
    /// What you had changed and not committed when it was made.
    pub left_out: LeftOut,
    /// Why what the last run left isn't committed, if it isn't.
    pub problem: Option<String>,
    /// When it was made, or work in it last ended.
    pub used_at_ms: i64,
}

impl Copy {
    /// Whether its branch has a commit since its base, or is about to.
    pub fn has_work(&self) -> bool {
        self.tip != self.base || self.unlanded.is_some()
    }
}

/// A commit that's written and not known to be on the branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unlanded {
    pub sha: String,
    /// The commit the branch moves from.
    pub parent: String,
}

/// Your files with changes you hadn't committed, which a copy doesn't have.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeftOut {
    pub files: u32,
    /// The first few, by their paths in the repository.
    pub names: Vec<String>,
}

/// A copy about to be made.
#[derive(Debug, Clone, Copy)]
pub struct Making<'a> {
    pub card: i64,
    pub repository: &'a str,
    pub path: &'a str,
    pub branch: &'a str,
    pub base: &'a str,
    pub onto: &'a str,
}

const COLUMNS: &str = "card, repository, path, branch, base_sha, onto, there, tip, unlanded, \
    changed, left_out, problem, used_at";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Copy> {
    Ok(Copy {
        card: r.get(0)?,
        repository: r.get(1)?,
        path: r.get(2)?,
        branch: r.get(3)?,
        base: r.get(4)?,
        onto: r.get(5)?,
        there: r.get(6)?,
        tip: r.get(7)?,
        unlanded: json_if_any(r, 8)?,
        changed: json_if_any(r, 9)?,
        left_out: crate::json(r, 10)?,
        problem: r.get(11)?,
        used_at_ms: r.get(12)?,
    })
}

/// The copy of `card`, there or not, if it ever had one.
pub fn of_card(conn: &Connection, card: i64) -> Result<Option<Copy>> {
    let sql = format!("SELECT {COLUMNS} FROM card_copies WHERE card = ?1");
    Ok(conn.query_row(&sql, [card], from_row).optional()?)
}

/// The copy whose folder is `path`.
pub fn at(conn: &Connection, path: &str) -> Result<Option<Copy>> {
    let sql = format!("SELECT {COLUMNS} FROM card_copies WHERE path = ?1");
    Ok(conn.query_row(&sql, [path], from_row).optional()?)
}

/// Every copy that's there, by card.
pub fn there(conn: &Connection) -> Result<Vec<Copy>> {
    let sql = format!("SELECT {COLUMNS} FROM card_copies WHERE there = 1 ORDER BY card");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn found(conn: &Connection, card: i64) -> Result<Copy> {
    of_card(conn, card)?.ok_or_else(|| StoreError::NotFound(format!("card #{card} has no copy")))
}

/// Say that a copy is about to be made, before anything of it is: it takes
/// the place of one that isn't there any more, and begins anew.
pub fn making(tx: &mut Tx<'_>, new: Making<'_>) -> Result<Copy> {
    if of_card(tx.conn(), new.card)?.is_some_and(|copy| copy.there) {
        return Err(StoreError::Conflict(format!(
            "card #{} has a copy already",
            new.card
        )));
    }
    tx.conn().execute(
        "INSERT OR REPLACE INTO card_copies (card, repository, path, branch, base_sha, onto,
             there, tip, left_out, used_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?5, ?7, ?8)",
        params![
            new.card,
            new.repository,
            new.path,
            new.branch,
            new.base,
            new.onto,
            text(&LeftOut::default())?,
            tx.now_ms(),
        ],
    )?;
    found(tx.conn(), new.card)
}

/// The copy of `card` is there, its branch at `tip`, without `left_out`.
pub fn made(tx: &mut Tx<'_>, card: i64, tip: &str, left_out: &LeftOut) -> Result<Copy> {
    tx.conn().execute(
        "UPDATE card_copies SET there = 1, tip = ?2, left_out = ?3, problem = NULL, used_at = ?4
         WHERE card = ?1",
        params![card, tip, text(left_out)?, tx.now_ms()],
    )?;
    let copy = found(tx.conn(), card)?;
    event(tx, &copy, "card.copied")?;
    Ok(copy)
}

/// The copy of `card` is about to be removed; its branch stays. Refused
/// while a commit of its work isn't on the branch yet.
pub fn removing(tx: &mut Tx<'_>, card: i64) -> Result<Copy> {
    let copy = found(tx.conn(), card)?;
    if copy.unlanded.is_some() {
        return Err(StoreError::Conflict(format!(
            "a commit of card #{card} isn't on its branch yet"
        )));
    }
    tx.conn()
        .execute("UPDATE card_copies SET there = 0 WHERE card = ?1", [card])?;
    let copy = found(tx.conn(), card)?;
    event(tx, &copy, "card.copy_removed")?;
    Ok(copy)
}

/// What work in a copy came to as it ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Left {
    /// All of it is on the branch, which is at this commit.
    Nothing { tip: String },
    /// It's written as a commit, for the branch to take ([`landed`]).
    Written(Unlanded),
    /// It's in the copy and not committed, and why.
    Uncommitted(String),
}

/// Work in the copy of `card` ended, and `changed` is how much its branch
/// changed by then, if it could be counted.
pub fn worked(
    tx: &mut Tx<'_>,
    card: i64,
    left: &Left,
    changed: Option<FilesChanged>,
) -> Result<Copy> {
    let (tip, unlanded, problem) = match left {
        Left::Nothing { tip } => (Some(tip), None, None),
        Left::Written(work) => (None, Some(text(work)?), None),
        Left::Uncommitted(why) => (None, None, Some(why)),
    };
    let changed = changed.map(|changed| text(&changed)).transpose()?;
    tx.conn().execute(
        "UPDATE card_copies SET tip = COALESCE(?2, tip), unlanded = ?3, problem = ?4,
             changed = COALESCE(?5, changed), used_at = ?6
         WHERE card = ?1",
        params![card, tip, unlanded, problem, changed, tx.now_ms()],
    )?;
    found(tx.conn(), card)
}

/// The branch of `card` has the commit `sha`, which was unlanded.
pub fn landed(tx: &mut Tx<'_>, card: i64, sha: &str) -> Result<()> {
    tx.conn().execute(
        "UPDATE card_copies SET tip = ?2, unlanded = NULL, problem = NULL
         WHERE card = ?1 AND json_extract(unlanded, '$.sha') = ?2",
        params![card, sha],
    )?;
    Ok(())
}

/// The branch of `card` didn't take its unlanded commit, and `why`. The
/// commit stays known: the copy's folder is gone, so nothing else has what's
/// in it.
pub fn not_landed(tx: &mut Tx<'_>, card: i64, why: &str) -> Result<Copy> {
    tx.conn().execute(
        "UPDATE card_copies SET problem = ?2 WHERE card = ?1",
        params![card, why],
    )?;
    found(tx.conn(), card)
}

/// Why `card` works in your checkout, if it began there.
pub fn checkout(conn: &Connection, card: i64) -> Result<Option<String>> {
    let sql = "SELECT why FROM card_checkouts WHERE card = ?1";
    Ok(conn.query_row(sql, [card], |r| r.get(0)).optional()?)
}

/// `card` begins in your checkout, and why: later work on it finds what it
/// left there, so it stays.
pub fn in_checkout(tx: &mut Tx<'_>, card: i64, why: &str) -> Result<()> {
    tx.conn().execute(
        "INSERT INTO card_checkouts (card, why) VALUES (?1, ?2) ON CONFLICT (card) DO NOTHING",
        params![card, why],
    )?;
    Ok(())
}

fn event(tx: &mut Tx<'_>, copy: &Copy, kind: &str) -> Result<()> {
    let data = json!({ "number": copy.card, "branch": copy.branch, "by": "forge" });
    tx.event(kind, &format!("card:{}", copy.card), data)
        .map(drop)
}

fn text(value: &impl Serialize) -> Result<String> {
    serde_json::to_string(value).map_err(|e| StoreError::Corrupt(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::testing::make;
    use crate::events;
    use crate::testing::store;
    use forge_core::board::Column;

    const MAKING: Making<'static> = Making {
        card: 1,
        repository: "/shop",
        path: "/data/worktrees/card-1",
        branch: "forge/card-1",
        base: "aaa",
        onto: "main",
    };

    async fn with<R: Send + 'static>(
        f: impl FnOnce(&mut Tx<'_>) -> Result<R> + Send + 'static,
    ) -> R {
        let (_dir, store) = store().await;
        let done = store.write(5, |tx| {
            make(tx, "Export", Column::Ready)?;
            f(tx)
        });
        done.await.expect("written").0
    }

    #[tokio::test]
    async fn a_card_has_one_copy_from_when_its_made_until_its_removed() {
        let (made_twice, gone, again) = with(|tx| {
            let copy = making(tx, MAKING)?;
            assert!(!copy.there, "nothing of it is there yet");
            // A forged stopped as it made it makes it again.
            making(tx, MAKING)?;
            let left_out = LeftOut {
                files: 1,
                names: vec!["a.txt".into()],
            };
            let copy = made(tx, 1, "aaa", &left_out)?;
            assert_eq!((copy.there, &copy.left_out), (true, &left_out));
            assert_eq!(at(tx.conn(), MAKING.path)?.as_ref(), Some(&copy));
            assert_eq!(there(tx.conn())?, [copy]);
            let made_twice = making(tx, MAKING).is_err();
            let gone = removing(tx, 1)?;
            assert_eq!(there(tx.conn())?, []);
            let events = events::about(tx.conn(), "card:1", 9)?;
            let kinds: Vec<_> = events.iter().map(|e| e.kind.as_str()).collect();
            assert_eq!(kinds, ["card.created", "card.copied", "card.copy_removed"]);
            Ok((made_twice, gone, making(tx, MAKING).is_ok()))
        })
        .await;
        assert!(made_twice, "one copy at a time");
        assert_eq!((gone.there, gone.branch.as_str()), (false, "forge/card-1"));
        assert!(again);
    }

    /// A commit that's written is kept until the branch has it, whatever
    /// else happens, and the copy stays as long.
    #[tokio::test]
    async fn a_commit_is_kept_until_the_branch_has_it() {
        let copy = with(|tx| {
            making(tx, MAKING)?;
            made(tx, 1, "aaa", &LeftOut::default())?;
            let work = Unlanded {
                sha: "bbb".into(),
                parent: "aaa".into(),
            };
            let changed = FilesChanged {
                files: 2,
                added: 5,
                removed: 1,
            };
            let copy = worked(tx, 1, &Left::Written(work.clone()), Some(changed))?;
            assert_eq!((copy.tip.as_str(), copy.unlanded), ("aaa", Some(work)));
            assert!(removing(tx, 1).is_err(), "its work isn't on the branch");
            landed(tx, 1, "ccc")?;
            assert!(found(tx.conn(), 1)?.unlanded.is_some(), "another commit");
            landed(tx, 1, "bbb")?;
            let copy = found(tx.conn(), 1)?;
            assert_eq!((copy.tip.as_str(), copy.changed), ("bbb", Some(changed)));
            removing(tx, 1)
        })
        .await;
        assert_eq!((copy.unlanded, copy.there), (None, false));
    }

    #[tokio::test]
    async fn what_isnt_committed_is_said_until_it_is() {
        with(|tx| {
            making(tx, MAKING)?;
            made(tx, 1, "aaa", &LeftOut::default())?;
            let left = Left::Uncommitted("it isn't on its branch".into());
            let copy = worked(tx, 1, &left, None)?;
            assert_eq!(copy.problem.as_deref(), Some("it isn't on its branch"));
            let tip = "aaa".into();
            let copy = worked(tx, 1, &Left::Nothing { tip }, Some(FilesChanged::default()))?;
            assert_eq!(copy.problem, None);
            Ok(())
        })
        .await;
    }

    #[tokio::test]
    async fn a_card_that_began_in_your_checkout_keeps_its_first_reason() {
        let why = with(|tx| {
            assert_eq!(checkout(tx.conn(), 1)?, None);
            in_checkout(tx, 1, "copies are off for shop")?;
            in_checkout(tx, 1, "it uses Git LFS")?;
            checkout(tx.conn(), 1)
        })
        .await;
        assert_eq!(why.as_deref(), Some("copies are off for shop"));
    }
}
