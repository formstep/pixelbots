//! Every permission decision a run met (spec §7.6, Appendix A): what was
//! asked for, how it was decided and by which rule or answer. Each one is
//! announced as `permission.decided` for the log.

use crate::{Result, Tx, named, named_if_any};
use forge_core::permissions::{Capability, DecidedBy, Verdict};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;
use serde_json::json;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Decision {
    pub run_id: String,
    pub call_key: String,
    pub capability: Capability,
    /// The command line or path.
    pub target: String,
    pub outcome: Verdict,
    pub matched_rule: Option<String>,
    /// Who decided; `None` when no rule did (asking by default).
    pub source: Option<DecidedBy>,
    pub approval_id: Option<i64>,
}

pub fn record(tx: &mut Tx<'_>, run_subject: &str, d: &Decision) -> Result<()> {
    tx.conn().execute(
        "INSERT INTO permission_decisions
             (run_id, call_key, capability, target, outcome, matched_rule, source, approval_id, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            d.run_id,
            d.call_key,
            d.capability.as_str(),
            d.target,
            d.outcome.as_str(),
            d.matched_rule,
            d.source.map(DecidedBy::as_str),
            d.approval_id,
            tx.now_ms()
        ],
    )?;
    tx.event("permission.decided", run_subject, json!(d))?;
    Ok(())
}

/// A run's decisions, oldest first.
pub fn for_run(conn: &Connection, run_id: &str) -> Result<Vec<Decision>> {
    let mut st = conn.prepare_cached(
        "SELECT run_id, call_key, capability, target, outcome, matched_rule, source, approval_id
         FROM permission_decisions WHERE run_id = ?1 ORDER BY id",
    )?;
    let rows = st.query_map([run_id], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// What the ask `approval` of a run was about, as it was asked: the first
/// decision that names it, before the one your answer makes.
pub fn asked(conn: &Connection, run_id: &str, approval: i64) -> Result<Option<Decision>> {
    let mut st = conn.prepare_cached(
        "SELECT run_id, call_key, capability, target, outcome, matched_rule, source, approval_id
         FROM permission_decisions WHERE run_id = ?1 AND approval_id = ?2 ORDER BY id LIMIT 1",
    )?;
    Ok(st
        .query_row(params![run_id, approval], from_row)
        .optional()?)
}

/// How many of a run's calls each verdict decided: allowed, asked, refused.
pub fn outcomes(conn: &Connection, run_id: &str) -> Result<Outcomes> {
    let mut st = conn.prepare_cached(
        "SELECT outcome, COUNT(*) FROM permission_decisions WHERE run_id = ?1 GROUP BY outcome",
    )?;
    let mut counted = Outcomes::default();
    let mut rows = st.query([run_id])?;
    while let Some(r) = rows.next()? {
        let n: i64 = r.get(1)?;
        let n = u64::try_from(n).unwrap_or_default();
        match named(r, 0, "verdict", Verdict::parse)? {
            Verdict::Allow => counted.allowed = n,
            Verdict::Ask => counted.asked = n,
            Verdict::Deny => counted.refused = n,
        }
    }
    Ok(counted)
}

/// A run's calls, counted by how they were decided.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Outcomes {
    pub allowed: u64,
    pub asked: u64,
    pub refused: u64,
}

impl Outcomes {
    /// Whether no call was decided.
    pub fn none(self) -> bool {
        self == Self::default()
    }
}

fn from_row(r: &Row<'_>) -> rusqlite::Result<Decision> {
    Ok(Decision {
        run_id: r.get(0)?,
        call_key: r.get(1)?,
        capability: named(r, 2, "capability", Capability::parse)?,
        target: r.get(3)?,
        outcome: named(r, 4, "verdict", Verdict::parse)?,
        matched_rule: r.get(5)?,
        source: named_if_any(r, 6, "decider", DecidedBy::parse)?,
        approval_id: r.get(7)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approvals;
    use crate::testing::{insert_run, store};
    use forge_core::approval::{Ask, BudgetAsk};
    use forge_core::budget::Exhausted;

    #[tokio::test]
    async fn decisions_are_kept_and_announced() {
        let (_dir, store) = store().await;
        let d = Decision {
            run_id: "r".into(),
            call_key: "r/2/0".into(),
            capability: Capability::Command,
            target: "cargo test".into(),
            outcome: Verdict::Ask,
            matched_rule: None,
            source: None,
            approval_id: None,
        };
        let saved = d.clone();
        let ((), events) = store
            .write(3, move |tx| {
                insert_run(tx, "r")?;
                record(tx, "run:1", &saved)
            })
            .await
            .unwrap();
        let e = events.last().unwrap();
        assert_eq!(
            (e.kind.as_str(), e.data["outcome"].as_str()),
            ("permission.decided", Some("ask"))
        );
        assert_eq!(store.read(|c| for_run(c, "r")).await.unwrap(), [d]);
        let counted = store.read(|c| outcomes(c, "r")).await.unwrap();
        let none = store.read(|c| outcomes(c, "other")).await.unwrap();
        assert_eq!(
            (counted, none.none()),
            (
                Outcomes {
                    allowed: 0,
                    asked: 1,
                    refused: 0
                },
                true
            )
        );
    }

    /// Your answer to an ask is a decision of its own, which names the ask
    /// too: what was asked is the first.
    #[tokio::test]
    async fn an_asks_decision_is_the_one_that_asked() {
        let (_dir, store) = store().await;
        let decided = |target: &str, outcome, approval_id| Decision {
            run_id: "r".into(),
            call_key: "r/2/0".into(),
            capability: Capability::Command,
            target: target.into(),
            outcome,
            matched_rule: None,
            source: None,
            approval_id,
        };
        let asked_it = decided("cargo test", Verdict::Ask, Some(2));
        let all = [
            decided("ls", Verdict::Allow, None),
            decided("make", Verdict::Ask, Some(1)),
            asked_it.clone(),
            decided("cargo test", Verdict::Deny, Some(2)),
        ];
        store
            .write(3, move |tx| {
                insert_run(tx, "r")?;
                for _ in 1..=2 {
                    let ask = Ask::Budget(BudgetAsk {
                        budget: Exhausted::Tokens,
                        reached: "r".into(),
                        more: "m".into(),
                    });
                    let new = approvals::NewApproval {
                        ask: &ask,
                        run_id: Some("r"),
                        call_key: None,
                        requested_by: "developer",
                        channel: Some("all"),
                    };
                    approvals::ask(tx, new)?;
                }
                all.iter().try_for_each(|d| record(tx, "run:1", d))
            })
            .await
            .unwrap();
        let of = async |run: &'static str, ask| store.read(move |c| asked(c, run, ask)).await;
        assert_eq!(of("r", 2).await.unwrap(), Some(asked_it));
        assert_eq!(of("r", 8).await.unwrap(), None);
        assert_eq!(of("other", 2).await.unwrap(), None);
    }

    #[tokio::test]
    async fn a_decision_that_doesnt_read_is_corrupt_not_skipped() {
        let (_dir, store) = store().await;
        for (column, value) in [
            ("capability", "files.chmod"),
            ("outcome", "maybe"),
            ("source", "someone"),
        ] {
            let sql = format!("UPDATE permission_decisions SET {column} = ?1");
            store
                .write(1, move |tx| {
                    tx.conn().execute("DELETE FROM permission_decisions", [])?;
                    if crate::runs::get(tx.conn(), "r")?.is_none() {
                        insert_run(tx, "r")?;
                    }
                    tx.conn().execute(
                        "INSERT INTO permission_decisions
                             (run_id, call_key, capability, target, outcome, at)
                         VALUES ('r', 'r/1/0', 'command', 'ls', 'allow', 0)",
                        [],
                    )?;
                    tx.conn().execute(&sql, [value])?;
                    Ok(())
                })
                .await
                .unwrap();
            store
                .read(|c| for_run(c, "r"))
                .await
                .expect_err(&format!("an unknown {column} is refused"));
        }
    }
}
