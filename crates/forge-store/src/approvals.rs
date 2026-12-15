//! Things waiting on you (spec §3 *Waiting item*, §8.4, Appendix A).
//!
//! An approval is asked once: a tool call's ask carries the call's key, and
//! the key is unique, so a resumed run finds its ask instead of making a
//! second one. Answering is a compare-and-set on `pending`: the first answer
//! wins and a second one is refused.

use crate::{Result, StoreError, Tx};
use forge_core::approval::{ApprovalKind, ApprovalStatus};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq)]
pub struct Approval {
    pub id: i64,
    pub kind: ApprovalKind,
    pub status: ApprovalStatus,
    pub run_id: Option<String>,
    pub call_key: Option<String>,
    pub requested_by: String,
    pub channel: Option<String>,
    /// What is asked, as the caller's JSON.
    pub payload: String,
    /// Your answer, as the caller's JSON.
    pub resolution: Option<String>,
    pub resolved_at_ms: Option<i64>,
    pub created_at_ms: i64,
}

/// An approval to ask.
#[derive(Debug, Clone, Copy)]
pub struct NewApproval<'a> {
    pub kind: ApprovalKind,
    pub run_id: Option<&'a str>,
    pub call_key: Option<&'a str>,
    pub requested_by: &'a str,
    pub channel: Option<&'a str>,
    pub payload: &'a str,
}

const COLUMNS: &str = "id, kind, status, run_id, call_key, requested_by, channel, payload, \
    resolution, resolved_at, created_at";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Approval> {
    let kind: String = r.get(1)?;
    let status: String = r.get(2)?;
    Ok(Approval {
        id: r.get(0)?,
        kind: ApprovalKind::parse(&kind).ok_or_else(|| crate::unknown("approval kind", &kind))?,
        status: ApprovalStatus::parse(&status)
            .ok_or_else(|| crate::unknown("approval status", &status))?,
        run_id: r.get(3)?,
        call_key: r.get(4)?,
        requested_by: r.get(5)?,
        channel: r.get(6)?,
        payload: r.get(7)?,
        resolution: r.get(8)?,
        resolved_at_ms: r.get(9)?,
        created_at_ms: r.get(10)?,
    })
}

fn event_data(a: &Approval) -> Value {
    json!({
        "id": a.id,
        "kind": a.kind.as_str(),
        "status": a.status.as_str(),
        "run_id": a.run_id,
        "requested_by": a.requested_by,
        "channel": a.channel,
    })
}

fn subject(a: &Approval) -> String {
    format!("approval:{}", a.id)
}

/// Ask; announced as `approval.requested`.
pub fn ask(tx: &mut Tx<'_>, new: NewApproval<'_>) -> Result<Approval> {
    tx.conn().execute(
        "INSERT INTO approvals (kind, status, run_id, call_key, requested_by, channel, payload, created_at)
         VALUES (?1, 'pending', ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            new.kind.as_str(),
            new.run_id,
            new.call_key,
            new.requested_by,
            new.channel,
            new.payload,
            tx.now_ms()
        ],
    )?;
    let id = tx.conn().last_insert_rowid();
    let approval = must_get(tx.conn(), id)?;
    tx.event(
        "approval.requested",
        &subject(&approval),
        event_data(&approval),
    )?;
    Ok(approval)
}

pub fn get(conn: &Connection, id: i64) -> Result<Option<Approval>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM approvals WHERE id = ?1"),
            [id],
            from_row,
        )
        .optional()?)
}

fn must_get(conn: &Connection, id: i64) -> Result<Approval> {
    get(conn, id)?.ok_or_else(|| StoreError::NotFound(format!("approval {id}")))
}

/// The ask for a tool call, if one was made.
pub fn by_call(conn: &Connection, call_key: &str) -> Result<Option<Approval>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM approvals WHERE call_key = ?1"),
            [call_key],
            from_row,
        )
        .optional()?)
}

/// The kinds of ask that end with their run, as a SQL list.
fn ending_with_run() -> String {
    ApprovalKind::ALL
        .iter()
        .filter(|k| !k.outlives_its_run())
        .map(|k| format!("'{}'", k.as_str()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Whether a run has an ask still waiting for an answer.
pub fn has_pending(conn: &Connection, run_id: &str) -> Result<bool> {
    Ok(conn.query_row(
        &format!(
            "SELECT EXISTS (SELECT 1 FROM approvals
                            WHERE run_id = ?1 AND status = 'pending' AND kind IN ({}))",
            ending_with_run()
        ),
        [run_id],
        |r| r.get(0),
    )?)
}

/// Approvals with this status, oldest first.
pub fn with_status(conn: &Connection, status: ApprovalStatus, limit: u32) -> Result<Vec<Approval>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM approvals WHERE status = ?1 ORDER BY id LIMIT ?2"
    ))?;
    let rows = st.query_map(params![status.as_str(), limit], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The newest approvals, newest first.
pub fn recent(conn: &Connection, limit: u32) -> Result<Vec<Approval>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM approvals ORDER BY id DESC LIMIT ?1"
    ))?;
    let rows = st.query_map([limit], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Answer a pending approval; announced as `approval.resolved`. Refused if
/// it was already answered or has expired.
pub fn resolve(
    tx: &mut Tx<'_>,
    id: i64,
    status: ApprovalStatus,
    resolution: &str,
    resolved_by: &str,
) -> Result<Approval> {
    if status.is_open() {
        return Err(StoreError::Conflict(
            "an answer must approve or reject".into(),
        ));
    }
    let changed = tx.conn().execute(
        "UPDATE approvals SET status = ?2, resolution = ?3, resolved_by = ?4, resolved_at = ?5
         WHERE id = ?1 AND status = 'pending'",
        params![id, status.as_str(), resolution, resolved_by, tx.now_ms()],
    )?;
    let approval = must_get(tx.conn(), id)?;
    if changed == 0 {
        return Err(StoreError::Conflict(format!(
            "approval {id} is already {}",
            approval.status
        )));
    }
    tx.event(
        "approval.resolved",
        &subject(&approval),
        event_data(&approval),
    )?;
    Ok(approval)
}

/// A run ended: its open asks can't be answered anymore. Proposals it
/// made outlive it.
pub fn expire_for_run(tx: &mut Tx<'_>, run_id: &str) -> Result<()> {
    let open: Vec<i64> = {
        let mut st = tx.conn().prepare_cached(&format!(
            "SELECT id FROM approvals
             WHERE run_id = ?1 AND status = 'pending' AND kind IN ({})",
            ending_with_run()
        ))?;
        let rows = st.query_map([run_id], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    for id in open {
        tx.conn().execute(
            "UPDATE approvals SET status = 'expired', resolved_at = ?2 WHERE id = ?1",
            params![id, tx.now_ms()],
        )?;
        let approval = must_get(tx.conn(), id)?;
        tx.event(
            "approval.expired",
            &subject(&approval),
            event_data(&approval),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runs;
    use crate::testing::{insert_run, store};
    use forge_core::run::{RunStatus, WaitReason};

    fn permission(key: &str) -> NewApproval<'_> {
        NewApproval {
            kind: ApprovalKind::Permission,
            run_id: Some("r"),
            call_key: Some(key),
            requested_by: "developer",
            channel: Some("all"),
            payload: "{}",
        }
    }

    #[tokio::test]
    async fn a_call_is_asked_once_and_answered_once() {
        let (_dir, store) = store().await;
        let (asked, events) = store
            .write(5, |tx| {
                insert_run(tx, "r")?;
                ask(tx, permission("r/2/0"))
            })
            .await
            .unwrap();
        assert_eq!(asked.status, ApprovalStatus::Pending);
        assert_eq!(events.last().unwrap().kind, "approval.requested");

        let again = store.write(6, |tx| ask(tx, permission("r/2/0"))).await;
        again.expect_err("the same call can't be asked twice");

        let found = store.read(|c| by_call(c, "r/2/0")).await.unwrap().unwrap();
        assert_eq!(found.id, asked.id);
        let pending = store
            .read(|c| with_status(c, ApprovalStatus::Pending, 10))
            .await
            .unwrap();
        assert_eq!(pending.len(), 1);

        let id = asked.id;
        let (done, _) = store
            .write(7, move |tx| {
                resolve(
                    tx,
                    id,
                    ApprovalStatus::Approved,
                    r#"{"scope":"once"}"#,
                    "you",
                )
            })
            .await
            .unwrap();
        assert_eq!(done.status, ApprovalStatus::Approved);
        assert_eq!(done.resolved_at_ms, Some(7));

        let second = store
            .write(8, move |tx| {
                resolve(
                    tx,
                    id,
                    ApprovalStatus::Rejected,
                    r#"{"scope":"deny"}"#,
                    "you",
                )
            })
            .await;
        assert!(
            matches!(second, Err(StoreError::Conflict(ref m)) if m.contains("already approved")),
            "{second:?}"
        );
        let open = store
            .write(8, move |tx| {
                resolve(tx, id, ApprovalStatus::Pending, "{}", "you")
            })
            .await;
        open.unwrap_err();
        let missing = store
            .write(8, |tx| {
                resolve(tx, 99, ApprovalStatus::Approved, "{}", "you")
            })
            .await;
        assert!(
            matches!(missing, Err(StoreError::NotFound(_))),
            "{missing:?}"
        );
    }

    #[tokio::test]
    async fn a_run_that_ends_expires_its_asks() {
        let (_dir, store) = store().await;
        let (asked, _) = store
            .write(5, |tx| {
                insert_run(tx, "r")?;
                runs::set_status(tx, "r", RunStatus::Running, None, None)?;
                runs::set_status(
                    tx,
                    "r",
                    RunStatus::Waiting,
                    Some(WaitReason::Permission),
                    None,
                )?;
                ask(
                    tx,
                    NewApproval {
                        kind: ApprovalKind::Proposal,
                        call_key: None,
                        ..permission("")
                    },
                )?;
                ask(tx, permission("r/2/0"))
            })
            .await
            .unwrap();
        let ((), events) = store
            .write(6, |tx| {
                runs::set_status(tx, "r", RunStatus::Cancelled, None, None).map(drop)
            })
            .await
            .unwrap();
        assert!(events.iter().any(|e| e.kind == "approval.expired"));
        let id = asked.id;
        let gone = store.read(move |c| get(c, id)).await.unwrap().unwrap();
        assert_eq!(gone.status, ApprovalStatus::Expired);
        let proposals = store
            .read(|c| with_status(c, ApprovalStatus::Pending, 10))
            .await
            .unwrap();
        assert_eq!(proposals.len(), 1, "a proposal outlives its run");
        assert_eq!(proposals[0].kind, ApprovalKind::Proposal);
        let late = store
            .write(7, move |tx| {
                resolve(tx, id, ApprovalStatus::Approved, "{}", "you")
            })
            .await;
        late.expect_err("an expired ask can't be answered");
    }
}
