//! Every permission decision a run met (spec §7.6, Appendix A): what was
//! asked for, how it was decided and by which rule or answer. Each one is
//! announced as `permission.decided` for the log.

use crate::{Result, Tx};
use rusqlite::{Connection, params};
use serde::Serialize;
use serde_json::json;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Decision {
    pub run_id: String,
    pub call_key: String,
    /// `command`, `files.read`, `files.write` or `files.delete`.
    pub capability: String,
    /// The command line or path.
    pub target: String,
    /// `allow`, `deny` or `ask`.
    pub outcome: String,
    pub matched_rule: Option<String>,
    /// Where the rule came from, or `you` for an answer.
    pub source: Option<String>,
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
            d.capability,
            d.target,
            d.outcome,
            d.matched_rule,
            d.source,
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
    let rows = st.query_map([run_id], |r| {
        Ok(Decision {
            run_id: r.get(0)?,
            call_key: r.get(1)?,
            capability: r.get(2)?,
            target: r.get(3)?,
            outcome: r.get(4)?,
            matched_rule: r.get(5)?,
            source: r.get(6)?,
            approval_id: r.get(7)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{insert_run, store};

    #[tokio::test]
    async fn decisions_are_kept_and_announced() {
        let (_dir, store) = store().await;
        let d = Decision {
            run_id: "r".into(),
            call_key: "r/2/0".into(),
            capability: "command".into(),
            target: "cargo test".into(),
            outcome: "ask".into(),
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
    }
}
