//! Knowledge (spec §10.2, Appendix A `artifacts`): the documents all
//! projects share.
//!
//! Each has a row, kept in step with the folders they're in by [`sync`], so
//! that it can be asked for by its id and pinned.

use crate::{Result, StoreError, Tx, named};
use forge_core::files::ArtifactKind;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::json;
use std::collections::HashMap;

/// A document as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artifact {
    pub id: i64,
    pub kind: ArtifactKind,
    pub title: String,
    /// The file it is, relative to the folder its kind's
    /// [origin](ArtifactKind::origin) names.
    pub path: String,
    pub pinned: bool,
}

/// A document found in its folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// As [`Artifact::path`]. No two have the same: the factory's are all in
    /// its `knowledge/`, and the project's at the top.
    pub path: String,
    pub kind: ArtifactKind,
    pub title: String,
}

const COLUMNS: &str = "id, kind, title, repo_path, pinned";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Artifact> {
    Ok(Artifact {
        id: r.get(0)?,
        kind: named(r, 1, "artifact kind", ArtifactKind::parse)?,
        title: r.get(2)?,
        path: r.get(3)?,
        pinned: r.get(4)?,
    })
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

/// Every document, the pinned first, then the newest.
pub fn list(conn: &Connection) -> Result<Vec<Artifact>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM artifacts ORDER BY pinned DESC, created_at DESC, id DESC"
    ))?;
    let rows = stmt.query_map([], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Pin a document, or take its pin off; `artifact.pinned` says which, by id
/// only: the title as stored may predate a secret known now, and events
/// are served as they are.
pub fn pin(tx: &mut Tx<'_>, id: i64, pinned: bool) -> Result<Artifact> {
    tx.conn().execute(
        "UPDATE artifacts SET pinned = ?2 WHERE id = ?1",
        params![id, pinned],
    )?;
    // No row: not found, and nothing is announced.
    let a = get(tx.conn(), id)?
        .ok_or_else(|| StoreError::NotFound(format!("there's no document {id}")))?;
    tx.event(
        "artifact.pinned",
        &format!("artifact:{id}"),
        json!({ "id": id, "pinned": pinned }),
    )?;
    Ok(a)
}

/// Keep the rows in step with what's in the folders now.
///
/// A new document gets a row, one still there keeps its row (and pin) with
/// its kind and title as they are now, and one that's gone loses its
/// row, pin and all. A renamed file is a new document.
pub fn sync(tx: &mut Tx<'_>, found: &[Found]) -> Result<()> {
    let known: HashMap<String, i64> = {
        let mut stmt = tx.conn().prepare("SELECT repo_path, id FROM artifacts")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    for f in found {
        match known.get(&f.path) {
            Some(id) => tx.conn().execute(
                "UPDATE artifacts SET kind = ?2, title = ?3 WHERE id = ?1",
                params![id, f.kind.as_str(), f.title],
            )?,
            None => tx.conn().execute(
                "INSERT INTO artifacts (kind, title, repo_path, origin_type, created_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    f.kind.as_str(),
                    f.title,
                    f.path,
                    f.kind.origin().as_str(),
                    tx.now_ms()
                ],
            )?,
        };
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
    async fn rows_follow_the_folders_and_keep_their_pins() {
        let (_dir, store) = store().await;
        let glossary = found("knowledge/GLOSSARY.md", ArtifactKind::Glossary, "Glossary");
        let product = found("PRODUCT.md", ArtifactKind::Product, "Product");
        let adr = found("knowledge/adr/0001-a.md", ArtifactKind::Decision, "Use A");
        let (listed, _) = store
            .write(1, {
                let adr = adr.clone();
                move |tx| {
                    sync(tx, &[glossary, adr, product])?;
                    list(tx.conn())
                }
            })
            .await
            .unwrap();
        assert_eq!(listed.len(), 3);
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

        // Retitled, it keeps its row and pin; the other two are gone.
        let retitled = found(
            "knowledge/adr/0001-a.md",
            ArtifactKind::Decision,
            "Use A, not B",
        );
        let (listed, _) = store
            .write(3, move |tx| {
                sync(tx, &[retitled])?;
                list(tx.conn())
            })
            .await
            .unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(
            (listed[0].id, listed[0].title.as_str(), listed[0].pinned),
            (adr_id, "Use A, not B", true)
        );

        // Gone, its pin goes with it; back, it's a new document.
        let (listed, _) = store
            .write(4, move |tx| {
                sync(tx, &[])?;
                sync(tx, &[adr])?;
                list(tx.conn())
            })
            .await
            .unwrap();
        assert_eq!(listed.len(), 1);
        assert!(listed[0].id != adr_id && !listed[0].pinned);
        let missing = store.write(5, move |tx| pin(tx, adr_id, true)).await;
        assert!(matches!(missing, Err(StoreError::NotFound(_))));
    }
}
