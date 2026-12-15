//! Factory-file trust (spec §8.6), as stored.
//!
//! The version of each guarded factory file in force on this Mac, and the
//! change you last chose not to apply. Rows are never deleted, so a file
//! with no trusted version can still carry a refusal.

use crate::{Result, Tx};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::json;
use std::collections::BTreeMap;

/// What Forge knows about one guarded file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactoryFile {
    pub path: String,
    /// The version in force, if any.
    pub trusted: Option<Version>,
    /// How it came to be trusted: `first_load`, `commit` or `you`.
    pub source: Option<String>,
    /// The hash of a change you chose not to apply (`deleted` for a
    /// deletion); it isn't asked about again.
    pub refused_sha: Option<String>,
}

/// A trusted version of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub sha256: String,
    pub content: Vec<u8>,
}

const COLUMNS: &str = "path, sha256, content, source, refused_sha";

fn from_row(r: &Row<'_>) -> rusqlite::Result<FactoryFile> {
    let sha256: Option<String> = r.get(1)?;
    let content: Option<Vec<u8>> = r.get(2)?;
    Ok(FactoryFile {
        path: r.get(0)?,
        trusted: sha256
            .zip(content)
            .map(|(sha256, content)| Version { sha256, content }),
        source: r.get(3)?,
        refused_sha: r.get(4)?,
    })
}

/// Every known file, by path.
pub fn all(conn: &Connection) -> Result<BTreeMap<String, FactoryFile>> {
    let mut st = conn.prepare_cached(&format!("SELECT {COLUMNS} FROM factory_files"))?;
    let rows = st.query_map([], from_row)?;
    rows.map(|r| r.map(|f| (f.path.clone(), f)).map_err(Into::into))
        .collect()
}

pub fn get(conn: &Connection, path: &str) -> Result<Option<FactoryFile>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM factory_files WHERE path = ?1"),
            [path],
            from_row,
        )
        .optional()?)
}

/// Trust this version of a file from now on; announced as
/// `factory.trusted`.
pub fn trust(tx: &mut Tx<'_>, path: &str, version: &Version, source: &str) -> Result<()> {
    tx.conn().execute(
        "INSERT INTO factory_files (path, sha256, content, source, changed_at, refused_sha)
         VALUES (?1, ?2, ?3, ?4, ?5, NULL)
         ON CONFLICT(path) DO UPDATE SET sha256 = ?2, content = ?3, source = ?4,
             changed_at = ?5, refused_sha = NULL",
        params![path, version.sha256, version.content, source, tx.now_ms()],
    )?;
    tx.event(
        "factory.trusted",
        &format!("file:{path}"),
        json!({ "path": path, "sha256": version.sha256, "source": source }),
    )?;
    Ok(())
}

/// The file is gone and that's accepted: no version of it applies any more.
pub fn forget(tx: &mut Tx<'_>, path: &str, source: &str) -> Result<()> {
    let changed = tx.conn().execute(
        "UPDATE factory_files SET sha256 = NULL, content = NULL, source = ?2,
             changed_at = ?3, refused_sha = NULL
         WHERE path = ?1 AND sha256 IS NOT NULL",
        params![path, source, tx.now_ms()],
    )?;
    if changed > 0 {
        tx.event(
            "factory.trusted",
            &format!("file:{path}"),
            json!({ "path": path, "deleted": true, "source": source }),
        )?;
    }
    Ok(())
}

/// You chose not to apply the change with this hash.
pub fn refuse(tx: &mut Tx<'_>, path: &str, sha256: &str) -> Result<()> {
    tx.conn().execute(
        "INSERT INTO factory_files (path, changed_at, refused_sha) VALUES (?1, ?2, ?3)
         ON CONFLICT(path) DO UPDATE SET refused_sha = ?3",
        params![path, tx.now_ms(), sha256],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::store;

    fn version(sha256: &str, content: &[u8]) -> Version {
        Version {
            sha256: sha256.into(),
            content: content.to_vec(),
        }
    }

    #[tokio::test]
    async fn a_trusted_version_is_kept_until_replaced_or_forgotten() {
        let (_dir, store) = store().await;
        let path = "bots/developer/bot.toml";
        let ((), events) = store
            .write(1, move |tx| {
                trust(tx, path, &version("aaa", b"old"), "first_load")
            })
            .await
            .unwrap();
        assert_eq!(events[0].kind, "factory.trusted");
        store
            .write(2, move |tx| refuse(tx, path, "bbb"))
            .await
            .unwrap();
        let kept = store.read(move |c| get(c, path)).await.unwrap().unwrap();
        assert_eq!(kept.trusted, Some(version("aaa", b"old")));
        assert_eq!(kept.refused_sha.as_deref(), Some("bbb"));

        store
            .write(3, move |tx| trust(tx, path, &version("ccc", b"new"), "you"))
            .await
            .unwrap();
        let now = store.read(all).await.unwrap();
        assert_eq!(now[path].trusted, Some(version("ccc", b"new")));
        assert_eq!(
            now[path].refused_sha, None,
            "a new trust clears the refusal"
        );

        let ((), events) = store
            .write(4, move |tx| forget(tx, path, "commit"))
            .await
            .unwrap();
        assert_eq!(events.len(), 1);
        let gone = store.read(move |c| get(c, path)).await.unwrap().unwrap();
        assert_eq!(
            (gone.trusted, gone.source.as_deref()),
            (None, Some("commit"))
        );
        let ((), events) = store
            .write(5, move |tx| forget(tx, path, "commit"))
            .await
            .unwrap();
        assert!(events.is_empty(), "nothing to forget");
    }

    #[tokio::test]
    async fn a_refused_new_file_is_remembered_without_a_version() {
        let (_dir, store) = store().await;
        let path = "bots/intruder/bot.toml";
        store
            .write(1, move |tx| refuse(tx, path, "ddd"))
            .await
            .unwrap();
        let file = store.read(move |c| get(c, path)).await.unwrap().unwrap();
        assert_eq!(
            (file.trusted, file.refused_sha.as_deref()),
            (None, Some("ddd"))
        );
    }
}
