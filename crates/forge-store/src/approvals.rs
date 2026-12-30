//! Things waiting on you (spec §3 *Waiting item*, §8.4, Appendix A).
//!
//! An approval is asked once: a tool call's ask carries the call's key, and
//! the key is unique, so a resumed run finds its ask instead of making a
//! second one. Answering is a compare-and-set on `pending`: the first answer
//! wins and a second one is refused.
//!
//! The ask is stored as its kind and the JSON of what that kind asks; your
//! answer as the JSON of the resolution. Both are read back typed: a row
//! that doesn't read is corrupt, never an ask with nothing in it.

mod done;
mod question;

pub use done::{ask_done, close_done, not_done, open_done};
pub use question::{Questions, questions};

use crate::cards::finished;
use crate::{Result, StoreError, Tx, named};
use forge_core::approval::{
    ApprovalKind, ApprovalStatus, Ask, AskEnded, BriefAsk, BudgetAsk, Closed, DecisionAsk, DoneAsk,
    GateAsk, McpToolsAsk, MentionAsk, PermissionAsk, ProposalAsk, QuestionAsk, Resolution,
    RunStartAsk, SkillChangeAsk, TermAsk, TrustAsk,
};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct Approval {
    pub id: i64,
    pub ask: Ask,
    pub status: ApprovalStatus,
    pub run_id: Option<String>,
    pub call_key: Option<String>,
    pub requested_by: String,
    pub channel: Option<String>,
    /// Your answer, once given.
    pub resolution: Option<Resolution>,
    pub resolved_at_ms: Option<i64>,
    pub created_at_ms: i64,
    /// The workflow run it asks for, if it's a gate's.
    pub workflow_run_id: Option<String>,
}

impl Approval {
    pub fn kind(&self) -> ApprovalKind {
        self.ask.kind()
    }

    /// How it ended; `None` while it waits.
    pub fn ended(&self) -> Option<AskEnded> {
        AskEnded::of(self.kind(), self.status, self.resolution.as_ref())
    }
}

/// An approval to ask.
#[derive(Debug, Clone, Copy)]
pub struct NewApproval<'a> {
    pub ask: &'a Ask,
    pub run_id: Option<&'a str>,
    pub call_key: Option<&'a str>,
    pub requested_by: &'a str,
    pub channel: Option<&'a str>,
}

const COLUMNS: &str = "id, kind, status, run_id, call_key, requested_by, channel, payload, \
    resolution, resolved_at, created_at, workflow_run_id";

/// What an ask of a kind holds, as stored.
fn payload(ask: &Ask) -> Result<String> {
    let json = match ask {
        Ask::Permission(a) => serde_json::to_string(a),
        Ask::Budget(a) => serde_json::to_string(a),
        Ask::Trust(a) => serde_json::to_string(a),
        Ask::Proposal(a) => serde_json::to_string(a),
        Ask::Mention(a) => serde_json::to_string(a),
        Ask::RunStart(a) => serde_json::to_string(a),
        Ask::SkillChange(a) => serde_json::to_string(a),
        Ask::McpTools(a) => serde_json::to_string(a),
        Ask::Gate(a) => serde_json::to_string(a),
        Ask::Brief(a) => serde_json::to_string(a),
        Ask::Term(a) => serde_json::to_string(a),
        Ask::Decision(a) => serde_json::to_string(a),
        Ask::Done(a) => serde_json::to_string(a),
        Ask::Question(a) => serde_json::to_string(a),
    };
    json.map_err(|e| StoreError::Corrupt(format!("an ask that can't be stored: {e}")))
}

/// The stored ask of `kind`.
fn read_ask(kind: ApprovalKind, payload: &str) -> std::result::Result<Ask, String> {
    let ask = match kind {
        ApprovalKind::Permission => {
            serde_json::from_str::<PermissionAsk>(payload).map(Ask::Permission)
        }
        ApprovalKind::Budget => serde_json::from_str::<BudgetAsk>(payload).map(Ask::Budget),
        ApprovalKind::Trust => serde_json::from_str::<TrustAsk>(payload).map(Ask::Trust),
        ApprovalKind::Proposal => serde_json::from_str::<ProposalAsk>(payload).map(Ask::Proposal),
        ApprovalKind::SkillChange => {
            serde_json::from_str::<SkillChangeAsk>(payload).map(Ask::SkillChange)
        }
        ApprovalKind::Mention => serde_json::from_str::<MentionAsk>(payload).map(Ask::Mention),
        ApprovalKind::RunStart => serde_json::from_str::<RunStartAsk>(payload).map(Ask::RunStart),
        ApprovalKind::McpTools => serde_json::from_str::<McpToolsAsk>(payload).map(Ask::McpTools),
        ApprovalKind::Gate => serde_json::from_str::<GateAsk>(payload).map(Ask::Gate),
        ApprovalKind::Brief => serde_json::from_str::<BriefAsk>(payload).map(Ask::Brief),
        ApprovalKind::Term => serde_json::from_str::<TermAsk>(payload).map(Ask::Term),
        ApprovalKind::Decision => serde_json::from_str::<DecisionAsk>(payload).map(Ask::Decision),
        ApprovalKind::Done => serde_json::from_str::<Box<DoneAsk>>(payload).map(Ask::Done),
        ApprovalKind::Question => serde_json::from_str::<QuestionAsk>(payload).map(Ask::Question),
        other => return Err(format!("a {other} ask isn't built yet")),
    };
    ask.map_err(|e| format!("a {kind} ask that doesn't read: {e}"))
}

fn corrupt(why: String) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, why.into())
}

/// Your answer in column `at`, if there is one.
fn read_resolution(r: &Row<'_>, at: usize) -> rusqlite::Result<Option<Resolution>> {
    let stored: Option<String> = r.get(at)?;
    let read = stored.map(|json| serde_json::from_str(&json)).transpose();
    read.map_err(|e| corrupt(format!("an answer that doesn't read: {e}")))
}

fn from_row(r: &Row<'_>) -> rusqlite::Result<Approval> {
    let kind: String = r.get(1)?;
    let kind = ApprovalKind::parse(&kind).ok_or_else(|| crate::unknown("approval kind", &kind))?;
    let payload: String = r.get(7)?;
    Ok(Approval {
        id: r.get(0)?,
        ask: read_ask(kind, &payload).map_err(corrupt)?,
        status: named(r, 2, "approval status", ApprovalStatus::parse)?,
        run_id: r.get(3)?,
        call_key: r.get(4)?,
        requested_by: r.get(5)?,
        channel: r.get(6)?,
        resolution: read_resolution(r, 8)?,
        resolved_at_ms: r.get(9)?,
        created_at_ms: r.get(10)?,
        workflow_run_id: r.get(11)?,
    })
}

/// What an approval's events say of it: how it ended too, once it has, so a
/// client that hears it needs no history to know.
fn event_data(a: &Approval) -> Value {
    let mut data = json!({
        "id": a.id,
        "kind": a.kind().as_str(),
        "status": a.status.as_str(),
        "run_id": a.run_id,
        "requested_by": a.requested_by,
        "channel": a.channel,
    });
    if let Some(ended) = a.ended() {
        data["ended"] = json!(ended);
    }
    data
}

fn subject(a: &Approval) -> String {
    format!("approval:{}", a.id)
}

/// Ask; announced as `approval.requested`.
pub fn ask(tx: &mut Tx<'_>, new: NewApproval<'_>) -> Result<Approval> {
    insert(tx, new, None)
}

/// Ask for your OK at workflow run `workflow_run_id`'s gate, in `channel`:
/// forge asks, for no run of a bot's.
pub fn ask_at_gate(
    tx: &mut Tx<'_>,
    ask: &GateAsk,
    workflow_run_id: &str,
    channel: &str,
) -> Result<Approval> {
    let ask = Ask::Gate(ask.clone());
    let new = NewApproval {
        ask: &ask,
        run_id: None,
        call_key: None,
        requested_by: "forge",
        channel: Some(channel),
    };
    insert(tx, new, Some(workflow_run_id))
}

fn insert(
    tx: &mut Tx<'_>,
    new: NewApproval<'_>,
    workflow_run_id: Option<&str>,
) -> Result<Approval> {
    let payload = payload(new.ask)?;
    tx.conn().execute(
        "INSERT INTO approvals (kind, status, run_id, call_key, requested_by, channel, payload, \
         created_at, workflow_run_id) VALUES (?1, 'pending', ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            new.ask.kind().as_str(),
            new.run_id,
            new.call_key,
            new.requested_by,
            new.channel,
            payload,
            tx.now_ms(),
            workflow_run_id
        ],
    )?;
    let id = tx.conn().last_insert_rowid();
    let approval = must_get(tx.conn(), id)?;
    tx.event(
        "approval.requested",
        &subject(&approval),
        event_data(&approval),
    )?;
    crate::reports::changes::asked(tx, &approval)?;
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

/// How each of the approvals `ids` ended, by its id. One that still waits
/// isn't among them, nor is one that's gone.
pub fn ended_of(conn: &Connection, ids: &[i64]) -> Result<HashMap<i64, AskEnded>> {
    let ids = serde_json::to_string(ids).unwrap_or_default();
    let mut st = conn.prepare_cached(
        "SELECT id, kind, status, resolution FROM approvals
         WHERE id IN (SELECT value FROM json_each(?1)) AND status <> 'pending'",
    )?;
    let rows = st.query_map([ids], |r| {
        let kind = named(r, 1, "approval kind", ApprovalKind::parse)?;
        let status = named(r, 2, "approval status", ApprovalStatus::parse)?;
        let resolution = read_resolution(r, 3)?;
        Ok((r.get(0)?, AskEnded::of(kind, status, resolution.as_ref())))
    })?;
    let mut ended = HashMap::new();
    for row in rows {
        let (id, how) = row?;
        ended.extend(how.map(|how| (id, how)));
    }
    Ok(ended)
}

fn must_get(conn: &Connection, id: i64) -> Result<Approval> {
    get(conn, id)?.ok_or_else(|| StoreError::NotFound(format!("approval {id}")))
}

/// Approval `id`, refused unless it still waits for an answer: for whoever
/// does something about it before [`answer`] would refuse.
pub fn still_open(conn: &Connection, id: i64) -> Result<Approval> {
    let approval = must_get(conn, id)?;
    if approval.status != ApprovalStatus::Pending {
        return Err(closed_already(&approval));
    }
    Ok(approval)
}

fn closed_already(approval: &Approval) -> StoreError {
    let Approval { id, status, .. } = approval;
    StoreError::Conflict(format!("approval {id} is already {status}"))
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

/// The approvals of `kind` that are `status`, oldest first.
pub fn of_kind(
    conn: &Connection,
    kind: ApprovalKind,
    status: ApprovalStatus,
) -> Result<Vec<Approval>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM approvals WHERE kind = ?1 AND status = ?2 ORDER BY id"
    ))?;
    let rows = st.query_map(params![kind.as_str(), status.as_str()], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// What `bot` asked that nobody has answered yet, newest first.
pub fn pending_of(conn: &Connection, bot: &str) -> Result<Vec<Approval>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM approvals WHERE requested_by = ?1 AND status = 'pending'
         ORDER BY id DESC"
    ))?;
    let rows = st.query_map([bot], from_row)?;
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
/// it was already answered or closed. The first answer wins.
pub fn answer(
    tx: &mut Tx<'_>,
    id: i64,
    resolution: &Resolution,
    resolved_by: &str,
) -> Result<Approval> {
    let stored = serde_json::to_string(resolution)
        .map_err(|e| StoreError::Corrupt(format!("an answer that can't be stored: {e}")))?;
    let answered = settle(
        tx,
        id,
        resolution.status(),
        Some(&stored),
        resolved_by,
        "approval.resolved",
    )?;
    if let Ask::Done(asked) = &answered.ask {
        match answered.status {
            ApprovalStatus::Rejected => finished::answered(tx, asked.card)?,
            _ => finished::not_due(tx, asked.card)?,
        }
    }
    Ok(answered)
}

/// What an approval asks was changed by you (a proposal's text);
/// announced as `approval.edited`.
pub fn edited(tx: &mut Tx<'_>, id: i64) -> Result<()> {
    let approval = must_get(tx.conn(), id)?;
    tx.event(
        "approval.edited",
        &subject(&approval),
        event_data(&approval),
    )?;
    Ok(())
}

/// Close a pending approval without an answer; announced as
/// `approval.expired` or `approval.superseded`.
pub fn close(tx: &mut Tx<'_>, id: i64, how: Closed, by: &str) -> Result<Approval> {
    let status = how.status();
    settle(tx, id, status, None, by, &format!("approval.{status}"))
}

/// Move a pending approval to `status`, once.
fn settle(
    tx: &mut Tx<'_>,
    id: i64,
    status: ApprovalStatus,
    resolution: Option<&str>,
    by: &str,
    event: &str,
) -> Result<Approval> {
    let changed = tx.conn().execute(
        "UPDATE approvals SET status = ?2, resolution = ?3, resolved_by = ?4, resolved_at = ?5
         WHERE id = ?1 AND status = 'pending'",
        params![id, status.as_str(), resolution, by, tx.now_ms()],
    )?;
    let approval = must_get(tx.conn(), id)?;
    if changed == 0 {
        return Err(closed_already(&approval));
    }
    tx.event(event, &subject(&approval), event_data(&approval))?;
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
        close(tx, id, Closed::Expired, "forge")?;
    }
    Ok(())
}

/// A workflow run ended: its gate's ask can't be answered anymore.
pub fn expire_for_workflow_run(tx: &mut Tx<'_>, workflow_run_id: &str) -> Result<()> {
    let open: Vec<i64> = {
        let mut st = tx.conn().prepare_cached(
            "SELECT id FROM approvals WHERE workflow_run_id = ?1 AND status = 'pending'",
        )?;
        let rows = st.query_map([workflow_run_id], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    for id in open {
        close(tx, id, Closed::Expired, "forge")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runs;
    use crate::testing::{insert_run, store};
    use forge_core::approval::{GrantScope, YesNo};
    use forge_core::run::{RunStatus, WaitReason};

    fn asking() -> Ask {
        Ask::Permission(PermissionAsk {
            tool: "run_command".into(),
            target: forge_core::approval::AskTarget::Command {
                line: "ls".into(),
                asking: vec!["ls".into()],
                cwd: "/p".into(),
                given: Vec::new(),
            },
            reason: None,
            keep: forge_core::approval::Keep::Rules(vec!["ls".into()]),
        })
    }

    fn permission<'a>(key: &'a str, ask: &'a Ask) -> NewApproval<'a> {
        NewApproval {
            ask,
            run_id: Some("r"),
            call_key: Some(key),
            requested_by: "developer",
            channel: Some("all"),
        }
    }

    fn answered(answer: GrantScope) -> Resolution {
        Resolution {
            answer,
            command: None,
            rules: Vec::new(),
            words: None,
            said: None,
        }
    }

    #[tokio::test]
    async fn a_bots_open_asks_are_its_own_newest_first() {
        let (_dir, store) = store().await;
        let (open, _) = store
            .write(5, |tx| {
                insert_run(tx, "r")?;
                let asking = asking();
                let mut asked = Vec::new();
                for (key, requested_by) in
                    [("a", "qa"), ("b", "lead"), ("c", "qa"), ("answered", "qa")]
                {
                    let new = permission(key, &asking);
                    asked.push(ask(
                        tx,
                        NewApproval {
                            requested_by,
                            ..new
                        },
                    )?);
                }
                answer(tx, asked[3].id, &answered(GrantScope::Once), "you")?;
                pending_of(tx.conn(), "qa")
            })
            .await
            .unwrap();
        let keys: Vec<_> = open.iter().filter_map(|a| a.call_key.as_deref()).collect();
        assert_eq!(keys, ["c", "a"]);
    }

    #[tokio::test]
    async fn a_call_is_asked_once_and_answered_once() {
        let (_dir, store) = store().await;
        let (asked, events) = store
            .write(5, |tx| {
                insert_run(tx, "r")?;
                ask(tx, permission("r/2/0", &asking()))
            })
            .await
            .unwrap();
        assert_eq!(asked.status, ApprovalStatus::Pending);
        assert_eq!(asked.ask, asking(), "read back as asked");
        assert_eq!(events.last().unwrap().kind, "approval.requested");

        let again = store
            .write(6, |tx| ask(tx, permission("r/2/0", &asking())))
            .await;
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
                answer(tx, id, &answered(GrantScope::Once), "you")
            })
            .await
            .unwrap();
        assert_eq!(done.status, ApprovalStatus::Approved);
        assert_eq!(done.resolution, Some(answered(GrantScope::Once)));
        assert_eq!(done.resolved_at_ms, Some(7));

        let second = store
            .write(8, move |tx| {
                answer(tx, id, &answered(GrantScope::Deny), "you")
            })
            .await;
        assert!(
            matches!(second, Err(StoreError::Conflict(ref m)) if m.contains("already approved")),
            "{second:?}"
        );
        let closed = store
            .write(8, move |tx| close(tx, id, Closed::Superseded, "forge"))
            .await;
        assert!(
            matches!(closed, Err(StoreError::Conflict(ref m)) if m.contains("already approved")),
            "an answered ask isn't closed: {closed:?}"
        );
        // No answer leaves an ask open.
        for scope in GrantScope::ALL {
            assert_ne!(answered(*scope).status(), ApprovalStatus::Pending);
        }
        assert_eq!(
            Resolution::yes_no(YesNo::Yes).status(),
            ApprovalStatus::Approved
        );
        let missing = store
            .write(8, |tx| answer(tx, 99, &answered(GrantScope::Once), "you"))
            .await;
        assert!(
            matches!(missing, Err(StoreError::NotFound(_))),
            "{missing:?}"
        );
    }

    /// What an ask's last event says of how it ended is what's read of it
    /// later.
    #[tokio::test]
    async fn how_an_ask_ended_is_in_its_event_and_read_of_many_at_once() {
        use forge_core::approval::Ending;
        let (_dir, store) = store().await;
        let ((ids, found), events) = store
            .write(5, |tx| {
                insert_run(tx, "r")?;
                let mut ids = Vec::new();
                for key in ["once", "edited", "deny", "expired", "superseded", "waits"] {
                    ids.push(ask(tx, permission(key, &asking()))?.id);
                }
                let edited = Resolution {
                    command: Some("ls -a".into()),
                    ..answered(GrantScope::Run)
                };
                answer(tx, ids[0], &answered(GrantScope::Once), "you")?;
                answer(tx, ids[1], &edited, "you")?;
                answer(tx, ids[2], &answered(GrantScope::Deny), "you")?;
                close(tx, ids[3], Closed::Expired, "forge")?;
                close(tx, ids[4], Closed::Superseded, "forge")?;
                let mut asked = ids.clone();
                asked.push(999);
                let found = ended_of(tx.conn(), &asked)?;
                Ok((ids, found))
            })
            .await
            .unwrap();
        let how = |answer, edited| Ending::Answered { answer, edited };
        let wanted = [
            Some(how(GrantScope::Once, false)),
            Some(how(GrantScope::Run, true)),
            Some(how(GrantScope::Deny, false)),
            Some(Ending::Expired),
            Some(Ending::Superseded),
            None,
        ];
        let read: Vec<_> = ids.iter().map(|id| found.get(id).map(|e| e.how)).collect();
        assert_eq!(read, wanted);
        assert_eq!(found.len(), 5, "not one that waits, nor one that's gone");
        let ends = |kind: &str| !matches!(kind, "approval.requested" | "approval.edited");
        for event in events.iter().filter(|e| e.kind.starts_with("approval.")) {
            let id = event.data["id"].as_i64().unwrap();
            let said = event.data.get("ended").cloned();
            let wanted = found.get(&id).filter(|_| ends(&event.kind));
            assert_eq!(said, wanted.map(|e| json!(e)), "{}", event.kind);
        }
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
                let proposal = Ask::Proposal(ProposalAsk {
                    bot: "developer".into(),
                    file: "bots/developer/bot.toml".into(),
                    rules: vec!["ls".into()],
                    from_approval: 1,
                });
                ask(
                    tx,
                    NewApproval {
                        call_key: None,
                        ..permission("", &proposal)
                    },
                )?;
                let change = Ask::SkillChange(SkillChangeAsk::new(
                    "developer",
                    "test-design",
                    "Name the cases.",
                    false,
                ));
                ask(
                    tx,
                    NewApproval {
                        call_key: None,
                        ..permission("", &change)
                    },
                )?;
                let name = forge_core::Slug::new("csv-export").unwrap();
                let brief = Ask::Brief(BriefAsk::new("lead", &name, "Asked.", false));
                ask(
                    tx,
                    NewApproval {
                        call_key: None,
                        ..permission("", &brief)
                    },
                )?;
                ask(tx, permission("r/2/0", &asking()))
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
        let kinds: Vec<ApprovalKind> = proposals.iter().map(Approval::kind).collect();
        assert_eq!(
            kinds,
            [
                ApprovalKind::Proposal,
                ApprovalKind::SkillChange,
                ApprovalKind::Brief
            ],
            "a proposal, a skill change and a brief outlive their run"
        );
        let late = store
            .write(7, move |tx| {
                answer(tx, id, &answered(GrantScope::Once), "you")
            })
            .await;
        late.expect_err("an expired ask can't be answered");
    }

    /// A skill change is a proposal too; rules proposed before it still
    /// read as rules, and the text a skill change would write is kept apart
    /// from its ask.
    #[tokio::test]
    async fn a_skill_change_and_rules_for_the_team_are_both_proposals() {
        let (_dir, store) = store().await;
        let rules = Ask::Proposal(ProposalAsk {
            bot: "developer".into(),
            file: "bots/developer/bot.toml".into(),
            rules: vec!["ls".into()],
            from_approval: 1,
        });
        let change = Ask::SkillChange(SkillChangeAsk::new(
            "qa",
            "test-design",
            "the seeding step was missing",
            true,
        ));
        let stored = change.clone();
        let (asked, _) = store
            .write(5, move |tx| {
                insert_run(tx, "r")?;
                // As a rules proposal was stored before skill changes were.
                tx.conn().execute(
                    "INSERT INTO approvals (kind, status, requested_by, payload, created_at)
                     VALUES ('proposal', 'pending', 'developer', ?1, 1)",
                    [r#"{"bot":"developer","file":"bots/developer/bot.toml","rules":["ls"],"from_approval":1}"#],
                )?;
                let new = |ask| NewApproval {
                    call_key: None,
                    ..permission("", ask)
                };
                let change = ask(tx, new(&stored))?;
                crate::proposals::add(
                    tx,
                    crate::proposals::NewProposal {
                        approval_id: change.id,
                        kind: "skill",
                        target_path: "skills/test-design/SKILL.md",
                        origin_run_id: Some("r"),
                        tainted: true,
                        base_sha256: "ab",
                        content: "new text",
                    },
                )?;
                Ok(change)
            })
            .await
            .unwrap();
        let pending = store
            .read(|c| with_status(c, ApprovalStatus::Pending, 10))
            .await
            .unwrap();
        let asks: Vec<&Ask> = pending.iter().map(|a| &a.ask).collect();
        assert_eq!(asks, [&rules, &change]);
        let kinds: Vec<ApprovalKind> = pending.iter().map(Approval::kind).collect();
        assert_eq!(kinds, [ApprovalKind::Proposal, ApprovalKind::SkillChange]);

        let id = asked.id;
        let (kept, waiting) = store
            .read(move |c| {
                Ok((
                    crate::proposals::by_approval(c, id)?,
                    crate::proposals::waiting_from(c, "r", "skills/test-design/SKILL.md")?,
                ))
            })
            .await
            .unwrap();
        let kept = kept.unwrap();
        assert_eq!(
            (
                kept.content.as_str(),
                kept.base_sha256.as_str(),
                kept.tainted
            ),
            ("new text", "ab", true)
        );
        assert!(waiting);
        let ((), events) = store
            .write(6, move |tx| {
                crate::proposals::set_content(tx, id, "your text")?;
                answer(tx, id, &answered(GrantScope::Deny), "you").map(drop)
            })
            .await
            .unwrap();
        let kinds: Vec<&str> = events.iter().map(|e| e.kind.as_str()).collect();
        assert_eq!(kinds, ["approval.edited", "approval.resolved"]);
        let (kept, waiting) = store
            .read(move |c| {
                Ok((
                    crate::proposals::by_approval(c, id)?,
                    crate::proposals::waiting_from(c, "r", "skills/test-design/SKILL.md")?,
                ))
            })
            .await
            .unwrap();
        assert_eq!(kept.unwrap().content, "your text");
        assert!(!waiting, "answered, it waits no more");
    }

    #[tokio::test]
    async fn an_ask_that_doesnt_read_is_corrupt_not_empty() {
        let (_dir, store) = store().await;
        store
            .write(5, |tx| {
                insert_run(tx, "r")?;
                ask(tx, permission("r/2/0", &asking()))?;
                tx.conn()
                    .execute("UPDATE approvals SET payload = '{\"tool\":1}'", [])?;
                Ok(())
            })
            .await
            .unwrap();
        let read = store.read(|c| get(c, 1)).await;
        assert!(read.is_err(), "{read:?}");
    }

    /// A gate's ask names its workflow run, which finds it while it's open
    /// and closes it when the run ends; no other ask is touched.
    #[tokio::test]
    async fn a_gate_is_asked_for_its_workflow_run_and_closes_with_it() {
        let (_dir, store) = store().await;
        let gate = GateAsk {
            workflow: "feature".into(),
            run: 1,
            step: "approve".into(),
            attempt: 1,
            card: Some(61),
            commit: Some("1a2b3c4".into()),
        };
        let asked_gate = gate.clone();
        let (asked, _) = store
            .write(5, move |tx| {
                let inputs = json!({});
                let new = crate::workflow_runs::NewWorkflowRun {
                    id: "w",
                    number: 1,
                    workflow: "feature",
                    version: 1,
                    config_snapshot: "snap",
                    inputs: &inputs,
                    channel: "all",
                    project: "shop",
                    card: None,
                    worktree: None,
                    authorization: forge_core::authz::Authorization::StandingPolicy,
                    chain: None,
                    budget_tokens: 1000,
                    routine: None,
                };
                crate::workflow_runs::insert(tx, new)?;
                insert_run(tx, "r")?;
                ask(tx, permission("r/2/0", &asking()))?;
                ask_at_gate(tx, &asked_gate, "w", "all")
            })
            .await
            .unwrap();
        assert_eq!(asked.ask, Ask::Gate(gate));
        assert_eq!(
            (asked.run_id.as_deref(), asked.workflow_run_id.as_deref()),
            (None, Some("w"))
        );
        assert_eq!(asked.requested_by, "forge");
        let of_w = |all: Vec<Approval>| -> Vec<i64> {
            all.iter()
                .filter(|a| a.workflow_run_id.as_deref() == Some("w"))
                .map(|a| a.id)
                .collect()
        };
        let open = store
            .read(|c| with_status(c, ApprovalStatus::Pending, 10))
            .await
            .unwrap();
        assert_eq!(of_w(open), [asked.id]);

        store
            .write(6, |tx| expire_for_workflow_run(tx, "w"))
            .await
            .unwrap();
        let id = asked.id;
        let closed = store.read(move |c| get(c, id)).await.unwrap().unwrap();
        assert_eq!(closed.status, ApprovalStatus::Expired);
        let open = store
            .read(|c| with_status(c, ApprovalStatus::Pending, 10))
            .await
            .unwrap();
        assert!(of_w(open).is_empty());
        let others = store
            .read(|c| with_status(c, ApprovalStatus::Pending, 10))
            .await
            .unwrap();
        assert_eq!(others.len(), 1, "the run's permission ask stays open");
    }
}
