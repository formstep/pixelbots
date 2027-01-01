//! What a proposal would write (spec Appendix A `proposals`).
//!
//! A skill's new text, with the version of the file it was made to, so
//! it's applied only to that version. Its approval holds the ask and your
//! answer.

use crate::{Result, Tx};
use rusqlite::{Connection, OptionalExtension, Row, params};

/// A proposal as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    pub id: i64,
    pub approval_id: i64,
    /// `skill`.
    pub kind: String,
    /// The file it changes, from the factory folder.
    pub target_path: String,
    pub origin_run_id: Option<String>,
    /// The proposing run's project, recorded for new briefs only.
    pub project: Option<String>,
    pub tainted: bool,
    /// The SHA-256 of the file it was made to, in hex.
    pub base_sha256: String,
    /// The file's proposed text.
    pub content: String,
}

/// A proposal to store with its approval.
#[derive(Debug, Clone, Copy)]
pub struct NewProposal<'a> {
    pub approval_id: i64,
    pub kind: &'a str,
    pub target_path: &'a str,
    pub origin_run_id: Option<&'a str>,
    pub tainted: bool,
    pub base_sha256: &'a str,
    pub content: &'a str,
}

const COLUMNS: &str =
    "id, approval_id, kind, target_path, origin_run_id, tainted, base_sha256, content, project";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Proposal> {
    Ok(Proposal {
        id: r.get(0)?,
        approval_id: r.get(1)?,
        kind: r.get(2)?,
        target_path: r.get(3)?,
        origin_run_id: r.get(4)?,
        tainted: r.get(5)?,
        base_sha256: r.get(6)?,
        content: r.get(7)?,
        project: r.get(8)?,
    })
}

pub fn add(tx: &mut Tx<'_>, new: NewProposal<'_>) -> Result<Proposal> {
    crate::renamed_bots::file(tx.conn(), new.target_path)?;
    tx.conn().execute(
        "INSERT INTO proposals
             (approval_id, kind, target_path, origin_run_id, tainted, base_sha256, content, project)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7,
             CASE WHEN ?2 = 'brief' THEN (SELECT project FROM runs WHERE id = ?4) END)",
        params![
            new.approval_id,
            new.kind,
            new.target_path,
            new.origin_run_id,
            new.tainted,
            new.base_sha256,
            new.content
        ],
    )?;
    let id = tx.conn().last_insert_rowid();
    Ok(tx.conn().query_row(
        &format!("SELECT {COLUMNS} FROM proposals WHERE id = ?1"),
        [id],
        from_row,
    )?)
}

/// The proposal its approval asks about.
pub fn by_approval(conn: &Connection, approval_id: i64) -> Result<Option<Proposal>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM proposals WHERE approval_id = ?1"),
            [approval_id],
            from_row,
        )
        .optional()?)
}

/// Whether `run` has a proposal for `target_path` still waiting.
pub fn waiting_from(conn: &Connection, run_id: &str, target_path: &str) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM proposals p JOIN approvals a ON a.id = p.approval_id
             WHERE p.origin_run_id = ?1 AND p.target_path = ?2 AND a.status = 'pending')",
        params![run_id, target_path],
        |r| r.get(0),
    )?)
}

/// Whether a proposal for `target_path`, from any run, waits for an
/// answer.
pub fn waiting_for(conn: &Connection, target_path: &str) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM proposals p JOIN approvals a ON a.id = p.approval_id
             WHERE p.target_path = ?1 AND a.status = 'pending')",
        params![target_path],
        |r| r.get(0),
    )?)
}

/// Replace the text a proposal would write (your edit); its base stays.
/// Announced as `approval.edited`, so every client shows the new text.
pub fn set_content(tx: &mut Tx<'_>, approval_id: i64, content: &str) -> Result<()> {
    if let Some(proposal) = by_approval(tx.conn(), approval_id)? {
        crate::renamed_bots::file(tx.conn(), &proposal.target_path)?;
    }
    tx.conn().execute(
        "UPDATE proposals SET content = ?2 WHERE approval_id = ?1",
        params![approval_id, content],
    )?;
    crate::approvals::edited(tx, approval_id)
}
