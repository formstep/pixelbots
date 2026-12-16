//! Files (spec §10.2, Appendix A `artifacts`): what there is to read.
//!
//! The factory's knowledge files each have a row, kept in step with the folder
//! by [`sync_factory`]; what runs make and what's brought in have rows of
//! their own. A row can be pinned.

use crate::{Result, StoreError, Tx, unknown};
use forge_core::files::{ArtifactKind, Origin};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::json;
use std::collections::HashMap;

/// A file as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artifact {
    pub id: i64,
    pub kind: ArtifactKind,
    pub title: String,
    /// Where its bytes are kept, for one not in the factory.
    pub blob_ref: Option<String>,
    /// The factory file it is, relative to the factory's root.
    pub repo_path: Option<String>,
    pub origin: Origin,
    /// The run that made it, for a run's.
    pub origin_id: Option<String>,
    pub pinned: bool,
    pub created_at: i64,
}

/// A file to keep.
#[derive(Debug, Clone, Copy)]
pub struct NewArtifact<'a> {
    pub kind: ArtifactKind,
    pub title: &'a str,
    pub blob_ref: Option<&'a str>,
    pub repo_path: Option<&'a str>,
    pub origin: Origin,
    pub origin_id: Option<&'a str>,
}

/// A knowledge file found in the factory folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub path: String,
    pub kind: ArtifactKind,
    pub title: String,
}

const COLUMNS: &str =
    "id, kind, title, blob_ref, repo_path, origin_type, origin_id, pinned, created_at";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Artifact> {
    let kind: String = r.get(1)?;
    let origin: String = r.get(5)?;
    Ok(Artifact {
        id: r.get(0)?,
        kind: ArtifactKind::parse(&kind).ok_or_else(|| unknown("artifact kind", &kind))?,
        title: r.get(2)?,
        blob_ref: r.get(3)?,
        repo_path: r.get(4)?,
        origin: Origin::parse(&origin).ok_or_else(|| unknown("artifact origin", &origin))?,
        origin_id: r.get(6)?,
        pinned: r.get(7)?,
        created_at: r.get(8)?,
    })
}

pub fn insert(tx: &mut Tx<'_>, a: NewArtifact<'_>) -> Result<Artifact> {
    tx.conn().execute(
        "INSERT INTO artifacts (kind, title, blob_ref, repo_path, origin_type, origin_id, \
         created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            a.kind.as_str(),
            a.title,
            a.blob_ref,
            a.repo_path,
            a.origin.as_str(),
            a.origin_id,
            tx.now_ms()
        ],
    )?;
    let id = tx.conn().last_insert_rowid();
    must_get(tx.conn(), id)
}

pub fn get(conn: &Connection, id: i64) -> Result<Option<Artifact>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM artifacts WHERE id = ?1"),
            [id],
            from_row,
        )
        .optional()?)
}

fn must_get(conn: &Connection, id: i64) -> Result<Artifact> {
    get(conn, id)?.ok_or_else(|| StoreError::NotFound(format!("there's no file {id}")))
}

/// Every file, the pinned first, then the newest.
pub fn list(conn: &Connection) -> Result<Vec<Artifact>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM artifacts ORDER BY pinned DESC, created_at DESC, id DESC"
    ))?;
    let rows = stmt.query_map([], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Pin a file, or take its pin off; `artifact.pinned` says which, by id
/// only: the title as stored may predate a secret known now, and events
/// are served as they are.
pub fn pin(tx: &mut Tx<'_>, id: i64, pinned: bool) -> Result<Artifact> {
    tx.conn().execute(
        "UPDATE artifacts SET pinned = ?2 WHERE id = ?1",
        params![id, pinned],
    )?;
    // No row: not found, and nothing is announced.
    let a = must_get(tx.conn(), id)?;
    tx.event(
        "artifact.pinned",
        &format!("artifact:{id}"),
        json!({ "id": id, "pinned": pinned }),
    )?;
    Ok(a)
}

/// Keep the factory's knowledge rows in step with what's in its folder now.
///
/// A new file gets a row, a file still there keeps its row (and pin) with
/// its kind and title as they are now, and a file that's gone loses its
/// row, pin and all. A renamed file is a new one.
pub fn sync_factory(tx: &mut Tx<'_>, found: &[Found]) -> Result<()> {
    let known: HashMap<String, i64> = {
        let mut stmt = tx
            .conn()
            .prepare("SELECT repo_path, id FROM artifacts WHERE origin_type = 'factory'")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    for f in found {
        match known.get(&f.path) {
            Some(id) => {
                tx.conn().execute(
                    "UPDATE artifacts SET kind = ?2, title = ?3 WHERE id = ?1",
                    params![id, f.kind.as_str(), f.title],
                )?;
            }
            None => {
                insert(
                    tx,
                    NewArtifact {
                        kind: f.kind,
                        title: &f.title,
                        blob_ref: None,
                        repo_path: Some(&f.path),
                        origin: Origin::Factory,
                        origin_id: None,
                    },
                )?;
            }
        }
    }
    for (path, id) in known {
        if !found.iter().any(|f| f.path == path) {
            tx.conn()
                .execute("DELETE FROM artifacts WHERE id = ?1", [id])?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::store;

    fn found(path: &str, kind: ArtifactKind, title: &str) -> Found {
        Found {
            path: path.into(),
            kind,
            title: title.into(),
        }
    }

    #[tokio::test]
    async fn knowledge_rows_follow_the_folder_and_keep_their_pins() {
        let (_dir, store) = store().await;
        let glossary = found("knowledge/GLOSSARY.md", ArtifactKind::Glossary, "Glossary");
        let adr = found("knowledge/adr/0001-a.md", ArtifactKind::Decision, "Use A");
        let (listed, _) = store
            .write(1, {
                let (glossary, adr) = (glossary.clone(), adr.clone());
                move |tx| {
                    sync_factory(tx, &[glossary, adr])?;
                    list(tx.conn())
                }
            })
            .await
            .unwrap();
        assert_eq!(listed.len(), 2);
        let adr_id = listed
            .iter()
            .find(|a| a.kind == ArtifactKind::Decision)
            .unwrap()
            .id;
        let (pinned, events) = store
            .write(2, move |tx| pin(tx, adr_id, true))
            .await
            .unwrap();
        assert!(pinned.pinned);
        assert_eq!(events[0].kind, "artifact.pinned");
        assert_eq!(events[0].data, json!({ "id": adr_id, "pinned": true }));

        // Retitled, it keeps its row and pin; the glossary is gone.
        let retitled = found(
            "knowledge/adr/0001-a.md",
            ArtifactKind::Decision,
            "Use A, not B",
        );
        let (listed, _) = store
            .write(3, move |tx| {
                sync_factory(tx, &[retitled])?;
                list(tx.conn())
            })
            .await
            .unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(
            (listed[0].id, listed[0].title.as_str(), listed[0].pinned),
            (adr_id, "Use A, not B", true)
        );

        // Gone, its pin goes with it; back, it's a new file.
        let (listed, _) = store
            .write(4, move |tx| {
                sync_factory(tx, &[])?;
                sync_factory(tx, &[adr])?;
                list(tx.conn())
            })
            .await
            .unwrap();
        assert_eq!(listed.len(), 1);
        assert!(listed[0].id != adr_id && !listed[0].pinned);
        let missing = store.write(5, move |tx| pin(tx, adr_id, true)).await;
        assert!(matches!(missing, Err(StoreError::NotFound(_))));
    }

    #[tokio::test]
    async fn a_runs_file_is_kept_beside_the_factorys() {
        let (_dir, store) = store().await;
        let (listed, _) = store
            .write(1, |tx| {
                insert(
                    tx,
                    NewArtifact {
                        kind: ArtifactKind::Report,
                        title: "Flaky tests",
                        blob_ref: Some("blobs/1"),
                        repo_path: None,
                        origin: Origin::Run,
                        origin_id: Some("run-1"),
                    },
                )?;
                sync_factory(tx, &[])?;
                list(tx.conn())
            })
            .await
            .unwrap();
        assert_eq!(listed.len(), 1, "a sync leaves it");
        assert_eq!(listed[0].origin, Origin::Run);
    }
}
