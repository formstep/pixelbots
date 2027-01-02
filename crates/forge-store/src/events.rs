//! The event log (`events`) and how far each consumer has read it
//! (`consumer_offsets`). Events are appended through [`crate::Tx::event`].

use crate::{Result, Tx};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Event {
    pub seq: i64,
    pub ts_ms: i64,
    /// e.g. `message.posted`, `run.interrupted`.
    pub kind: String,
    /// What the event is about, e.g. `run:152`, `channel:all`.
    pub subject: String,
    pub data: Value,
}

pub(crate) fn append(
    conn: &Connection,
    ts_ms: i64,
    kind: &str,
    subject: &str,
    data: Value,
) -> Result<Event> {
    conn.prepare_cached("INSERT INTO events (ts, kind, subject, data) VALUES (?1, ?2, ?3, ?4)")?
        .execute(params![ts_ms, kind, subject, data.to_string()])?;
    Ok(Event {
        seq: conn.last_insert_rowid(),
        ts_ms,
        kind: kind.into(),
        subject: subject.into(),
        data,
    })
}

/// Say in an event's `data` which paired phone did what it tells of, as
/// `via`, if one did (docs/spec-relay.md §5.8).
pub(crate) fn say_via(data: &mut Value, phone: Option<u32>) {
    if let Some(phone) = phone {
        data["via"] = json!({ "phone": phone });
    }
}

fn from_row(r: &Row<'_>) -> rusqlite::Result<Event> {
    let data: String = r.get(4)?;
    Ok(Event {
        seq: r.get(0)?,
        ts_ms: r.get(1)?,
        kind: r.get(2)?,
        subject: r.get(3)?,
        data: serde_json::from_str(&data).unwrap_or(Value::Null),
    })
}

/// Up to `limit` events after `seq`, oldest first.
pub fn after(conn: &Connection, seq: i64, limit: u32) -> Result<Vec<Event>> {
    let mut st = conn.prepare_cached(
        "SELECT seq, ts, kind, subject, data FROM events WHERE seq > ?1 ORDER BY seq LIMIT ?2",
    )?;
    let rows = st.query_map(params![seq, limit], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Which events [`find`] returns.
#[derive(Debug, Clone, Copy, Default)]
pub struct Find<'a> {
    /// Read forward from here, the oldest first.
    pub after: Option<i64>,
    /// Without `after`, the newest page before this (or of all).
    pub before: Option<i64>,
    /// Only events of this kind, e.g. `tool.called`.
    pub kind: Option<&'a str>,
    /// Only events whose kind, subject or data contain this, any case.
    pub text: Option<&'a str>,
    pub limit: u32,
}

/// Events as [`Find`] says, always oldest first.
pub fn find(conn: &Connection, f: &Find<'_>) -> Result<Vec<Event>> {
    let mut st = conn.prepare_cached(&find_sql(f))?;
    let text = f.text.map(str::trim).filter(|t| !t.is_empty());
    let range = (f.after.unwrap_or(0), f.before.unwrap_or(i64::MAX));
    let rows = st.query_map(params![range.0, range.1, f.kind, text, f.limit], from_row)?;
    let mut out: Vec<Event> = rows.collect::<rusqlite::Result<_>>()?;
    if f.after.is_none() {
        out.reverse();
    }
    Ok(out)
}

/// The query [`find`] runs, with `?1`..`?5` for the range, the kind, the
/// search and the limit. A kind is matched on its own (`kind = ?3`, not
/// `?3 IS NULL OR …`), so SQLite reads it from `events_by_kind`.
fn find_sql(f: &Find<'_>) -> String {
    let order = if f.after.is_some() { "ASC" } else { "DESC" };
    let kind = if f.kind.is_some() {
        "kind = ?3"
    } else {
        "?3 IS NULL"
    };
    format!(
        "SELECT seq, ts, kind, subject, data FROM events
         WHERE seq > ?1 AND seq < ?2 AND {kind}
           AND (?4 IS NULL OR instr(lower(kind || ' ' || subject || ' ' || data), lower(?4)) > 0)
         ORDER BY seq {order} LIMIT ?5"
    )
}

/// The newest `limit` events about `subject`, e.g. `card:61`, oldest first.
pub fn about(conn: &Connection, subject: &str, limit: u32) -> Result<Vec<Event>> {
    let mut st = conn.prepare_cached(
        "SELECT seq, ts, kind, subject, data FROM events WHERE subject = ?1
         ORDER BY seq DESC LIMIT ?2",
    )?;
    let rows = st.query_map(params![subject, limit], from_row)?;
    let mut out: Vec<Event> = rows.collect::<rusqlite::Result<_>>()?;
    out.reverse();
    Ok(out)
}

pub fn last_seq(conn: &Connection) -> Result<i64> {
    Ok(conn
        .prepare_cached("SELECT COALESCE(MAX(seq), 0) FROM events")?
        .query_row([], |r| r.get(0))?)
}

/// Where a consumer (dispatcher, notifier, ...) has read up to; 0 if never.
pub fn offset(conn: &Connection, consumer: &str) -> Result<i64> {
    let seq = conn
        .prepare_cached("SELECT seq FROM consumer_offsets WHERE consumer = ?1")?
        .query_row([consumer], |r| r.get(0))
        .optional()?;
    Ok(seq.unwrap_or(0))
}

/// Advance a consumer, in the same transaction as the work it did.
pub fn set_offset(tx: &mut Tx<'_>, consumer: &str, seq: i64) -> Result<()> {
    tx.conn()
        .prepare_cached(
            "INSERT INTO consumer_offsets (consumer, seq) VALUES (?1, ?2)
             ON CONFLICT(consumer) DO UPDATE SET seq = excluded.seq",
        )?
        .execute(params![consumer, seq])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::store;

    #[tokio::test]
    async fn a_subjects_events_come_newest_page_oldest_first() {
        let (_dir, store) = store().await;
        store
            .write(1, |tx| {
                for kind in ["card.created", "card.moved", "card.changed"] {
                    tx.event(kind, "card:61", serde_json::json!({}))?;
                    tx.event(kind, "card:62", serde_json::json!({}))?;
                }
                Ok(())
            })
            .await
            .unwrap();
        let kinds = |events: Vec<Event>| events.into_iter().map(|e| e.kind).collect::<Vec<_>>();
        let all = store.read(|c| about(c, "card:61", 10)).await.unwrap();
        assert_eq!(kinds(all), ["card.created", "card.moved", "card.changed"]);
        let newest = store.read(|c| about(c, "card:61", 2)).await.unwrap();
        assert_eq!(kinds(newest), ["card.moved", "card.changed"]);
    }

    #[tokio::test]
    async fn the_log_is_searched_newest_page_first() {
        let (_dir, store) = store().await;
        store
            .write(1, |tx| {
                tx.event(
                    "run.queued",
                    "run:1",
                    serde_json::json!({ "bot": "developer" }),
                )?;
                tx.event(
                    "tool.called",
                    "run:1",
                    serde_json::json!({ "summary": "cargo TEST" }),
                )?;
                tx.event("run.completed", "run:1", serde_json::json!({}))?;
                tx.event(
                    "tool.called",
                    "run:2",
                    serde_json::json!({ "summary": "ls 100%" }),
                )
            })
            .await
            .unwrap();
        let all = store.read(|c| find(c, &page(None, 10))).await.unwrap();
        assert_eq!(
            all.len(),
            6,
            "with the lead's chat's and the main project's"
        );
        let first = all[2].seq;
        let newest = store.read(|c| find(c, &page(None, 2))).await.unwrap();
        assert_eq!(
            newest[0].kind, "run.completed",
            "the newest page, oldest first"
        );
        let before = newest[0].seq;
        let older = store
            .read(move |c| find(c, &page(Some(before), 10)))
            .await
            .unwrap();
        assert_eq!(older.len(), 4);
        assert_eq!(older[2].seq, first);
        let hits = store
            .read(|c| find(c, &matching("Cargo test")))
            .await
            .unwrap();
        assert_eq!(hits.len(), 1, "case is ignored");
        let hits = store.read(|c| find(c, &matching("run:2"))).await.unwrap();
        assert_eq!(hits[0].kind, "tool.called", "subjects are searched");
        let hits = store.read(|c| find(c, &matching("100%"))).await.unwrap();
        assert_eq!(hits.len(), 1, "% is a character, not a wildcard");
        let hits = store.read(|c| find(c, &matching("  "))).await.unwrap();
        assert_eq!(hits.len(), 6, "a blank search finds everything");
        let forward = store
            .read(move |c| {
                find(
                    c,
                    &Find {
                        after: Some(first),
                        text: Some("tool"),
                        limit: 1,
                        ..Find::default()
                    },
                )
            })
            .await
            .unwrap();
        assert_eq!(
            forward[0].subject, "run:1",
            "forward from `after`, oldest first"
        );
    }

    #[tokio::test]
    async fn a_kind_is_matched_whole_and_its_newest_page_comes_first() {
        let (_dir, store) = store().await;
        store
            .write(1, |tx| {
                for run in ["run:1", "run:2", "run:3"] {
                    tx.event("tool.called", run, serde_json::json!({ "summary": "ls" }))?;
                }
                tx.event(
                    "message.posted",
                    "channel:all",
                    serde_json::json!({ "text": "what does tool.called mean?" }),
                )?;
                tx.event("tool.called.later", "run:4", serde_json::json!({}))?;
                tx.event("TOOL.CALLED", "run:5", serde_json::json!({}))
            })
            .await
            .unwrap();
        let of_kind = |limit| Find {
            kind: Some("tool.called"),
            limit,
            ..Find::default()
        };
        let subjects =
            |events: Vec<Event>| events.into_iter().map(|e| e.subject).collect::<Vec<_>>();
        let all = store.read(move |c| find(c, &of_kind(10))).await.unwrap();
        assert_eq!(
            subjects(all),
            ["run:1", "run:2", "run:3"],
            "not a message that mentions it, nor a kind that starts with it or differs in case"
        );
        let newest = store.read(move |c| find(c, &of_kind(2))).await.unwrap();
        assert_eq!(subjects(newest), ["run:2", "run:3"]);
        let both = store
            .read(|c| {
                find(
                    c,
                    &Find {
                        kind: Some("message.posted"),
                        text: Some("TOOL"),
                        limit: 10,
                        ..Find::default()
                    },
                )
            })
            .await
            .unwrap();
        assert_eq!(
            subjects(both),
            ["channel:all"],
            "a kind and a search both apply"
        );
        let plan: String = store
            .read(move |c| {
                let sql = format!("EXPLAIN QUERY PLAN {}", find_sql(&of_kind(10)));
                let args = params![0, i64::MAX, "tool.called", None::<&str>, 10];
                Ok(c.query_row(&sql, args, |r| r.get(3))?)
            })
            .await
            .unwrap();
        assert!(plan.contains("events_by_kind"), "read by its index: {plan}");
    }

    fn page(before: Option<i64>, limit: u32) -> Find<'static> {
        Find {
            before,
            limit,
            ..Find::default()
        }
    }

    fn matching(text: &str) -> Find<'_> {
        Find {
            text: Some(text),
            limit: 10,
            ..Find::default()
        }
    }

    #[tokio::test]
    async fn offsets_start_at_zero_and_advance() {
        let (_dir, store) = store().await;
        assert_eq!(store.read(|c| offset(c, "dispatcher")).await.unwrap(), 0);
        store
            .write(2, |tx| set_offset(tx, "dispatcher", 7))
            .await
            .unwrap();
        assert_eq!(store.read(|c| offset(c, "dispatcher")).await.unwrap(), 7);
        store
            .write(3, |tx| {
                set_offset(tx, "other", 5)?;
                set_offset(tx, "dispatcher", 9)
            })
            .await
            .unwrap();
        assert_eq!(store.read(|c| offset(c, "dispatcher")).await.unwrap(), 9);
        assert_eq!(store.read(|c| offset(c, "other")).await.unwrap(), 5);
        assert_eq!(store.read(|c| offset(c, "unseen")).await.unwrap(), 0);
    }
}
