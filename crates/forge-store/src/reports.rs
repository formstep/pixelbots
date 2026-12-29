//! Durable batches for the lead's optional reports (ADR 62).
//!
//! Record facts in the transaction that changes them, not by polling the
//! board later. A card's update is consumed once until work is reopened;
//! a pending project wrap-up can replace it without losing other cards.
//! No model text, picture path or URL is stored here. Starting the read-only
//! runs and writing their prose belong to the daemon.

pub(crate) mod changes;
mod current;
mod starts;
pub use current::unchanged;
pub use starts::{for_run, in_flight, queue, silence, skip, skip_pending, start, started_today};

use crate::cards::Card;
use crate::{Connection, Result, StoreError, Tx, named};
use forge_core::board::Column;
use rusqlite::{OptionalExtension, params};

/// How long changes share a batch, from its first change, never sliding.
pub const BATCH_MS: i64 = 30_000;

/// A fact worth considering for a report, not a promise that one will speak.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Finished,
    Failed,
    NeedsYou,
    ProjectDone,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Finished => "finished",
            Self::Failed => "failed",
            Self::NeedsYou => "needs_you",
            Self::ProjectDone => "project_done",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s {
            "finished" => Some(Self::Finished),
            "failed" => Some(Self::Failed),
            "needs_you" => Some(Self::NeedsYou),
            "project_done" => Some(Self::ProjectDone),
            _ => None,
        }
    }
}

/// A batch's factual inputs. The daemon reads and fences any source text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub kind: Kind,
    /// A run id, approval id, or the completed project's name.
    pub source: String,
    pub card: Option<i64>,
    /// A wrap-up must not repeat a card's already reported individual update.
    pub include_card: bool,
    /// The card's work generation at this change; continued work advances
    /// it. Of a workflow run on no card, its own round. None of the rest.
    pub round: Option<i64>,
}

/// Whose work a fact is of, and so which later work makes it stale.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Of {
    Card(i64),
    /// This round of a workflow run on no card: resuming begins the next.
    Round(u32),
    /// Nothing that goes on: each source is a fact once.
    Nothing,
}

/// Changes destined for one chat, with one fixed deadline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Batch {
    pub id: i64,
    pub place: String,
    pub opened_at: i64,
    pub ready_at: i64,
    pub items: Vec<Item>,
}

/// Record a finished card, failed run or answer-needed change. A card's
/// subsequent changes collapse into its one pending update. Non-card
/// sources are consumed once by kind and id.
pub fn record(tx: &mut Tx<'_>, kind: Kind, source: &str, card: Option<i64>) -> Result<()> {
    record_of(tx, kind, source, card.map_or(Of::Nothing, Of::Card))
}

/// [`record`], naming the round of a workflow run that's on no card.
pub(crate) fn record_of(tx: &mut Tx<'_>, kind: Kind, source: &str, of: Of) -> Result<()> {
    if kind == Kind::ProjectDone {
        return Err(StoreError::Conflict(
            "a project report requires its last open card to come to Done".into(),
        ));
    }
    let (key, card, round) = match of {
        Of::Card(number) => {
            let (round, consumed) = card_round(tx, number)?;
            if consumed || replace_pending(tx, number, round, kind, source)? {
                return Ok(());
            }
            (format!("card:{number}:{round}"), Some(number), Some(round))
        }
        Of::Round(round) => {
            let key = format!("{}:{source}:{round}", kind.as_str());
            (key, None, Some(i64::from(round)))
        }
        Of::Nothing => (format!("{}:{source}", kind.as_str()), None, None),
    };
    if has(tx.conn(), &key)? {
        return Ok(());
    }
    let batch = batch(tx, "all")?;
    insert(
        tx,
        batch,
        &key,
        &Item {
            kind,
            source: source.to_string(),
            card,
            include_card: card.is_some(),
            round,
        },
    )
}

/// Whether a pending update of `card` takes this fact in, and is there.
///
/// Pending facts aren't consumed updates. Replace only an unstarted card
/// fact, preserving its fixed deadline; a wrap-up already owns the same
/// card's update and must not grow a duplicate factory item.
fn replace_pending(
    tx: &mut Tx<'_>,
    card: i64,
    round: i64,
    kind: Kind,
    source: &str,
) -> Result<bool> {
    let pending: bool = tx.conn().query_row(
        "SELECT EXISTS (SELECT 1 FROM report_items i JOIN report_batches b ON b.id = i.batch
            WHERE i.card = ?1 AND i.round = ?2 AND b.closed_at IS NULL)",
        params![card, round],
        |r| r.get(0),
    )?;
    if pending {
        tx.conn().execute(
            "UPDATE report_items SET kind = ?3, source = ?4 WHERE card = ?1 AND round = ?2
                AND kind <> 'project_done' AND batch IN (SELECT id FROM report_batches
                    WHERE closed_at IS NULL)",
            params![card, round, kind.as_str(), source],
        )?;
    }
    Ok(pending)
}

/// Record a checked move in its own transaction, after the card was moved.
/// Backlog alone isn't open work and the main project never gets a wrap-up.
pub(crate) fn after_move(tx: &mut Tx<'_>, before: &Card, after: &Card) -> Result<()> {
    if before.column == Column::Done && after.column != Column::Done {
        work_started(tx, after.number)?;
    }
    let open = matches!(
        before.column,
        Column::Ready | Column::InProgress | Column::Review
    );
    if !open || after.column != Column::Done {
        return Ok(());
    }
    let main: bool = tx
        .conn()
        .query_row(
            "SELECT main FROM projects WHERE name = ?1",
            [&after.project],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(true);
    let still_open: bool = tx.conn().query_row(
        "SELECT EXISTS (SELECT 1 FROM cards WHERE project = ?1
            AND column_key IN ('ready', 'in_progress', 'review'))",
        [&after.project],
        |r| r.get(0),
    )?;
    if main || still_open {
        return Ok(());
    }
    wrap_up(tx, after)
}

/// Nonempty unqueued batches due at `now_ms`, wrap-ups first, in change order.
pub fn ready(conn: &Connection, now_ms: i64) -> Result<Vec<Batch>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id FROM report_batches WHERE closed_at IS NULL AND run_id IS NULL
            AND ready_at <= ?1 AND EXISTS (SELECT 1 FROM report_items WHERE batch = report_batches.id)
         ORDER BY place = 'all', opened_at, id",
    )?;
    let ids = stmt
        .query_map([now_ms], |r| r.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    ids.into_iter().map(|id| get(conn, id)).collect()
}

/// The batch as it stands now, including overlap changes made while queued.
pub fn get(conn: &Connection, id: i64) -> Result<Batch> {
    let mut batch = conn.query_row(
        "SELECT place, opened_at, ready_at FROM report_batches WHERE id = ?1",
        [id],
        |r| {
            Ok(Batch {
                id,
                place: r.get(0)?,
                opened_at: r.get(1)?,
                ready_at: r.get(2)?,
                items: Vec::new(),
            })
        },
    )?;
    let mut stmt = conn.prepare_cached(
        "SELECT kind, source, card, include_card, round FROM report_items WHERE batch = ?1
         ORDER BY created_at, rowid",
    )?;
    batch.items = stmt
        .query_map([id], |r| {
            Ok(Item {
                kind: named(r, 0, "report kind", Kind::parse)?,
                source: r.get(1)?,
                card: r.get(2)?,
                include_card: r.get(3)?,
                round: r.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(batch)
}

fn has(conn: &Connection, key: &str) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM report_items WHERE key = ?1)",
        [key],
        |r| r.get(0),
    )?)
}

/// One unstarted batch per chat in each fixed window. A missed deadline
/// never extends it, even if the daemon hasn't claimed the batch yet.
fn batch(tx: &mut Tx<'_>, place: &str) -> Result<i64> {
    let now = tx.now_ms();
    let id = tx
        .conn()
        .query_row(
            "SELECT id FROM report_batches WHERE place = ?1 AND closed_at IS NULL
            AND run_id IS NULL AND opened_at <= ?2 AND ready_at > ?2 ORDER BY id DESC LIMIT 1",
            params![place, now],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = id {
        return Ok(id);
    }
    tx.conn().execute(
        "INSERT INTO report_batches (place, opened_at, ready_at) VALUES (?1, ?2, ?3)",
        params![place, now, now.saturating_add(BATCH_MS)],
    )?;
    Ok(tx.conn().last_insert_rowid())
}

fn card_round(tx: &mut Tx<'_>, card: i64) -> Result<(i64, bool)> {
    tx.conn().execute(
        "INSERT OR IGNORE INTO report_cards (card) VALUES (?1)",
        [card],
    )?;
    Ok(tx.conn().query_row(
        "SELECT round, consumed FROM report_cards WHERE card = ?1",
        [card],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?)
}

/// Starting distinct work invalidates any earlier outcome, even without
/// a Done transition. Workflow steps and resumed sessions aren't new work.
/// So does reopening the card, which has no outcome then until work on it
/// ends once more: closed by hand, it repeats none of an earlier round.
pub(crate) fn work_started(tx: &mut Tx<'_>, card: i64) -> Result<()> {
    // Historical runs can outlive their card. They have no live work to
    // report and must not create a dangling report-card foreign key.
    tx.conn().execute(
        "INSERT OR IGNORE INTO report_cards (card) SELECT number FROM cards WHERE number = ?1",
        [card],
    )?;
    tx.conn().execute(
        "UPDATE report_cards SET round = round + 1, consumed = 0, outcome = NULL WHERE card = ?1",
        [card],
    )?;
    Ok(())
}

/// The work on `card` in this round ended, as `source` says. It's kept
/// beside the updates, which it may outlive: a wrap-up tells it later.
pub(crate) fn came_out(tx: &mut Tx<'_>, card: i64, source: &str) -> Result<()> {
    card_round(tx, card)?;
    tx.conn().execute(
        "UPDATE report_cards SET outcome = ?2 WHERE card = ?1",
        params![card, source],
    )?;
    Ok(())
}

/// The run or workflow run whose outcome `item` is to tell: of a project
/// that's complete, what its last card's work came to in this round, if
/// any did.
pub fn outcome(conn: &Connection, item: &Item) -> Result<Option<String>> {
    if item.kind != Kind::ProjectDone {
        return Ok(Some(item.source.clone()));
    }
    let outcome = conn
        .query_row(
            "SELECT outcome FROM report_cards WHERE card = ?1 AND round = ?2",
            params![item.card, item.round],
            |r| r.get(0),
        )
        .optional()?;
    Ok(outcome.flatten())
}

fn consume(tx: &mut Tx<'_>, batch: i64) -> Result<()> {
    tx.conn().execute(
        "UPDATE report_cards SET consumed = 1 WHERE EXISTS (
            SELECT 1 FROM report_items i WHERE i.batch = ?1 AND i.card = report_cards.card
                AND i.round = report_cards.round AND i.include_card = 1)",
        [batch],
    )?;
    Ok(())
}

fn insert(tx: &mut Tx<'_>, batch: i64, key: &str, item: &Item) -> Result<()> {
    tx.conn().execute(
        "INSERT INTO report_items (key, batch, kind, source, card, round, include_card, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            key,
            batch,
            item.kind.as_str(),
            item.source,
            item.card,
            item.round,
            item.include_card,
            tx.now_ms()
        ],
    )?;
    Ok(())
}

fn wrap_up(tx: &mut Tx<'_>, card: &Card) -> Result<()> {
    let key = format!("project:{}:{}:{}", card.project, card.number, card.version);
    if has(tx.conn(), &key)? {
        return Ok(());
    }
    let (round, consumed) = card_round(tx, card.number)?;
    // Only this card's pending factory update is replaced, including one
    // whose run is queued but hasn't started. Started reports are immutable.
    let replaced = tx.conn().execute(
        "DELETE FROM report_items WHERE card = ?1 AND round = ?2
            AND kind <> 'project_done' AND batch IN (SELECT id FROM report_batches
                WHERE place = 'all' AND closed_at IS NULL)",
        params![card.number, round],
    )?;
    let batch = batch(tx, &card.project)?;
    insert(
        tx,
        batch,
        &key,
        &Item {
            kind: Kind::ProjectDone,
            source: card.project.clone(),
            card: Some(card.number),
            include_card: !consumed || replaced > 0,
            round: Some(round),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::testing::{make, new};
    use crate::cards::{self, By};
    use crate::projects::{self, NewProject};
    use crate::testing::store;
    use forge_core::Slug;
    use forge_core::board::Who;

    fn project(tx: &mut Tx<'_>, name: &str) -> Result<()> {
        projects::make(
            tx,
            &NewProject {
                name: Slug::new(name).unwrap(),
                about: String::new(),
                folder: None,
                columns: None,
                bots: Vec::new(),
            },
        )?;
        Ok(())
    }

    fn card(tx: &mut Tx<'_>, project: &str, column: Column) -> Result<i64> {
        Ok(cards::create(
            tx,
            &cards::NewCard {
                project,
                ..new("Export CSV", column, None)
            },
            &Who::You,
        )?
        .number)
    }

    fn move_to(tx: &mut Tx<'_>, number: i64, column: Column) -> Result<Card> {
        let was = cards::get(tx.conn(), number)?.unwrap();
        cards::move_to(tx, number, was.version, column, By::You)
    }

    #[tokio::test]
    async fn a_project_completion_cannot_be_invented_as_an_ordinary_update() {
        let (_dir, store) = store().await;
        let refused = store
            .write(100, |tx| record(tx, Kind::ProjectDone, "export", None))
            .await;
        assert!(
            matches!(refused, Err(StoreError::Conflict(_))),
            "{refused:?}"
        );
        assert!(store.read(|c| ready(c, i64::MAX)).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn non_card_failures_and_answer_needed_changes_are_each_consumed_once() {
        let (_dir, store) = store().await;
        store
            .write(100, |tx| {
                for _ in 0..2 {
                    record(tx, Kind::Failed, "run-1", None)?;
                    record(tx, Kind::NeedsYou, "ask-1", None)?;
                }
                Ok(())
            })
            .await
            .unwrap();
        let due = store.read(|c| ready(c, 30_100)).await.unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(
            due[0].items.iter().map(|i| i.kind).collect::<Vec<_>>(),
            [Kind::Failed, Kind::NeedsYou]
        );
    }

    #[tokio::test]
    async fn a_queued_factory_update_can_be_replaced_without_starting_an_empty_report() {
        let (_dir, store) = store().await;
        let (n, _) = store
            .write(100, |tx| {
                project(tx, "export")?;
                let n = card(tx, "export", Column::Review)?;
                record(tx, Kind::Finished, "export-run", Some(n))?;
                Ok(n)
            })
            .await
            .unwrap();
        store
            .write(30_100, move |tx| {
                let id = ready(tx.conn(), tx.now_ms())?[0].id;
                assert!(queue(tx, id, "factory-report")?);
                move_to(tx, n, Column::Done)?;
                assert!(
                    start(
                        tx,
                        "factory-report",
                        &forge_core::config::ChatSection::default()
                    )?
                    .is_none()
                );
                assert_eq!(started_today(tx.conn(), tx.now_ms())?, 0);
                Ok(())
            })
            .await
            .unwrap();
        let due = store.read(|c| ready(c, 60_100)).await.unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].place, "export");
        assert!(due[0].items[0].include_card);
    }

    #[tokio::test]
    async fn a_queued_factory_batch_yields_to_a_later_due_wrap_up_without_losing_other_cards() {
        for claim_at in [60_099, 60_100] {
            let (_dir, store) = store().await;
            let ((last, batch), _) = store
                .write(100, |tx| {
                    project(tx, "export")?;
                    let last = card(tx, "export", Column::Review)?;
                    let other = make(tx, "Small fix", Column::Review)?;
                    record(tx, Kind::Finished, "export-run", Some(last))?;
                    record(tx, Kind::Finished, "other-run", Some(other))?;
                    Ok((last, ready(tx.conn(), 30_100)?[0].id))
                })
                .await
                .unwrap();
            store
                .write(30_100, move |tx| {
                    crate::testing::insert_run(tx, "factory-report")?;
                    assert!(queue(tx, batch, "factory-report")?);
                    move_to(tx, last, Column::Done)?;
                    Ok(())
                })
                .await
                .unwrap();
            store
                .write(claim_at, move |tx| {
                    let started = start(
                        tx,
                        "factory-report",
                        &forge_core::config::ChatSection::default(),
                    )?;
                    if claim_at < 60_100 {
                        assert!(
                            started.is_some(),
                            "an undued wrap-up doesn't preempt unrelated work"
                        );
                    } else {
                        assert!(started.is_none(), "due wrap-up gets the next start");
                        assert_eq!(started_today(tx.conn(), tx.now_ms())?, 0);
                        assert!(for_run(tx.conn(), "factory-report")?.is_none());
                        assert_eq!(
                            crate::runs::get(tx.conn(), "factory-report")?
                                .unwrap()
                                .status,
                            forge_core::run::RunStatus::Cancelled,
                            "detach and cancellation survive together"
                        );
                        let due = ready(tx.conn(), tx.now_ms())?;
                        assert_eq!(
                            due.iter().map(|b| b.place.as_str()).collect::<Vec<_>>(),
                            ["export", "all"]
                        );
                        assert_eq!(due[1].id, batch);
                        assert_eq!(due[1].items[0].source, "other-run");
                        assert!(queue(tx, due[0].id, "wrap-up")?);
                        assert!(
                            start(tx, "wrap-up", &forge_core::config::ChatSection::default())?
                                .is_some()
                        );
                        assert!(queue(tx, batch, "next-factory-report")?);
                        assert_eq!(
                            start(
                                tx,
                                "next-factory-report",
                                &forge_core::config::ChatSection::default()
                            )?
                            .unwrap()
                            .items[0]
                                .source,
                            "other-run"
                        );
                    }
                    Ok(())
                })
                .await
                .unwrap();
        }
    }

    #[tokio::test]
    async fn an_empty_factory_batch_cannot_be_queued_after_replacement() {
        let (_dir, store) = store().await;
        let (n, _) = store
            .write(100, |tx| {
                project(tx, "export")?;
                let n = card(tx, "export", Column::Review)?;
                record(tx, Kind::Finished, "export-run", Some(n))?;
                Ok(n)
            })
            .await
            .unwrap();
        store
            .write(30_100, move |tx| {
                let id = ready(tx.conn(), tx.now_ms())?[0].id;
                move_to(tx, n, Column::Done)?;
                assert!(!queue(tx, id, "empty-report")?);
                assert!(for_run(tx.conn(), "empty-report")?.is_none());
                Ok(())
            })
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn reopened_work_can_report_after_the_earlier_round_was_claimed() {
        let (_dir, store) = store().await;
        let (n, _) = store
            .write(100, |tx| {
                let n = make(tx, "Small fix", Column::Review)?;
                record(tx, Kind::Finished, "run-1", Some(n))?;
                Ok(n)
            })
            .await
            .unwrap();
        store
            .write(30_100, move |tx| {
                let id = ready(tx.conn(), tx.now_ms())?[0].id;
                assert!(queue(tx, id, "report-1")?);
                assert!(
                    start(tx, "report-1", &forge_core::config::ChatSection::default())?.is_some()
                );
                move_to(tx, n, Column::Done)?;
                move_to(tx, n, Column::Ready)?;
                record(tx, Kind::Finished, "run-2", Some(n))
            })
            .await
            .unwrap();
        let due = store.read(|c| ready(c, 60_100)).await.unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].items[0].source, "run-2");
    }

    #[tokio::test]
    async fn a_later_project_completion_doesnt_repeat_a_claimed_individual_update() {
        let (_dir, store) = store().await;
        let (n, _) = store
            .write(100, |tx| {
                project(tx, "export")?;
                let n = card(tx, "export", Column::Review)?;
                record(tx, Kind::Finished, "export-run", Some(n))?;
                Ok(n)
            })
            .await
            .unwrap();
        store
            .write(30_100, move |tx| {
                let id = ready(tx.conn(), tx.now_ms())?[0].id;
                assert!(queue(tx, id, "factory-report")?);
                assert!(
                    start(
                        tx,
                        "factory-report",
                        &forge_core::config::ChatSection::default()
                    )?
                    .is_some()
                );
                move_to(tx, n, Column::Done)?;
                record(tx, Kind::Finished, "export-run", Some(n))?;
                Ok(())
            })
            .await
            .unwrap();
        let due = store.read(|c| ready(c, 60_100)).await.unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].place, "export");
        assert!(!due[0].items[0].include_card);
    }

    #[tokio::test]
    async fn close_changes_share_a_fixed_not_sliding_thirty_second_batch() {
        let (_dir, store) = store().await;
        store
            .write(100, |tx| record(tx, Kind::Failed, "run-1", None))
            .await
            .unwrap();
        store
            .write(29_999, |tx| record(tx, Kind::Failed, "run-2", None))
            .await
            .unwrap();
        let before = store.read(|c| ready(c, 30_099)).await.unwrap();
        assert!(before.is_empty());
        let due = store.read(|c| ready(c, 30_100)).await.unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].ready_at, 30_100);
        assert_eq!(
            due[0]
                .items
                .iter()
                .map(|i| i.source.as_str())
                .collect::<Vec<_>>(),
            ["run-1", "run-2"]
        );
        store
            .write(30_100, |tx| record(tx, Kind::Failed, "run-3", None))
            .await
            .unwrap();
        let later = store.read(|c| ready(c, 60_100)).await.unwrap();
        assert_eq!(later.len(), 2, "at the deadline a new fixed batch begins");
    }

    #[tokio::test]
    async fn no_change_queues_nothing_and_one_card_is_recorded_only_once() {
        let (_dir, store) = store().await;
        assert!(store.read(|c| ready(c, i64::MAX)).await.unwrap().is_empty());
        let (n, _) = store
            .write(100, |tx| {
                let n = make(tx, "Small fix", Column::Review)?;
                record(tx, Kind::Finished, "run-1", Some(n))?;
                Ok(n)
            })
            .await
            .unwrap();
        store
            .write(29_999, move |tx| {
                record(tx, Kind::Failed, "run-2", Some(n))?;
                record(tx, Kind::NeedsYou, "ask-1", Some(n))
            })
            .await
            .unwrap();
        let due = store.read(|c| ready(c, 30_100)).await.unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(
            due[0].ready_at, 30_100,
            "updated facts don't slide the deadline"
        );
        assert_eq!(due[0].items.len(), 1);
        assert_eq!(
            due[0].items[0].kind,
            Kind::NeedsYou,
            "the latest fact in one update"
        );
    }

    #[tokio::test]
    async fn a_wrap_up_replaces_only_its_card_in_the_pending_factory_batch() {
        let (_dir, store) = store().await;
        store
            .write(100, |tx| {
                project(tx, "export")?;
                let last = card(tx, "export", Column::Review)?;
                let other = make(tx, "Small fix", Column::Review)?;
                record(tx, Kind::Finished, "export-run", Some(last))?;
                record(tx, Kind::Finished, "other-run", Some(other))?;
                move_to(tx, last, Column::Done)?;
                Ok(())
            })
            .await
            .unwrap();
        let due = store.read(|c| ready(c, 30_100)).await.unwrap();
        assert_eq!(
            due.iter().map(|b| b.place.as_str()).collect::<Vec<_>>(),
            ["export", "all"]
        );
        assert_eq!(due[0].items[0].kind, Kind::ProjectDone);
        assert!(due[0].items[0].include_card);
        assert_eq!(
            due[1]
                .items
                .iter()
                .map(|i| i.source.as_str())
                .collect::<Vec<_>>(),
            ["other-run"]
        );
    }

    #[tokio::test]
    async fn only_the_last_open_card_completes_a_project_once_and_backlog_doesnt_count() {
        let (_dir, store) = store().await;
        store
            .write(100, |tx| {
                project(tx, "export")?;
                let first = card(tx, "export", Column::Ready)?;
                let last = card(tx, "export", Column::InProgress)?;
                let idea = card(tx, "export", Column::Backlog)?;
                move_to(tx, first, Column::Done)?;
                assert!(ready(tx.conn(), 30_100)?.is_empty(), "not the last card");
                move_to(tx, last, Column::Done)?;
                move_to(tx, last, Column::Done)?;
                move_to(tx, idea, Column::Done)?;
                Ok(())
            })
            .await
            .unwrap();
        let due = store.read(|c| ready(c, 30_100)).await.unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(
            due[0].items.len(),
            1,
            "two cards ending and a no-op don't repeat the completion"
        );
    }

    #[tokio::test]
    async fn main_project_cards_get_factory_updates_and_never_wrap_ups() {
        let (_dir, store) = store().await;
        store
            .write(100, |tx| {
                let n = make(tx, "Small fix", Column::Review)?;
                record(tx, Kind::Finished, "small-run", Some(n))?;
                move_to(tx, n, Column::Done)?;
                Ok(())
            })
            .await
            .unwrap();
        let due = store.read(|c| ready(c, 30_100)).await.unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].place, "all");
        assert_eq!(due[0].items[0].kind, Kind::Finished);
    }

    #[tokio::test]
    async fn two_projects_ending_together_have_separate_wrap_ups() {
        let (_dir, store) = store().await;
        store
            .write(100, |tx| {
                for name in ["export", "search"] {
                    project(tx, name)?;
                    let n = card(tx, name, Column::Review)?;
                    move_to(tx, n, Column::Done)?;
                }
                Ok(())
            })
            .await
            .unwrap();
        let due = store.read(|c| ready(c, 30_100)).await.unwrap();
        assert_eq!(
            due.iter().map(|b| b.place.as_str()).collect::<Vec<_>>(),
            ["export", "search"]
        );
    }

    #[tokio::test]
    async fn reopening_a_done_card_allows_a_distinct_project_completion() {
        let (_dir, store) = store().await;
        store
            .write(100, |tx| {
                project(tx, "export")?;
                let n = card(tx, "export", Column::Review)?;
                move_to(tx, n, Column::Done)?;
                move_to(tx, n, Column::Ready)?;
                record(tx, Kind::Finished, "second-run", Some(n))?;
                move_to(tx, n, Column::Done)?;
                Ok(())
            })
            .await
            .unwrap();
        let due = store.read(|c| ready(c, 30_100)).await.unwrap();
        assert_eq!(due.len(), 1, "close completions share the project message");
        assert_eq!(due[0].items.len(), 2, "a distinct completion isn't lost");
    }
}
