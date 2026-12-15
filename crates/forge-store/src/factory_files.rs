//! Factory-file trust (spec §8.6), as stored.
//!
//! The version of each guarded factory file in force on this Mac, and the
//! change you last chose not to apply. Rows are never deleted, so a file
//! with no trusted version can still carry a refusal.

use crate::{Result, Tx, unknown};
use forge_core::trust::{DiskState, FactoryFile, TrustSource, Version};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::json;
use std::collections::BTreeMap;

const COLUMNS: &str = "path, sha256, content, source, refused_sha";

fn from_row(r: &Row<'_>) -> rusqlite::Result<FactoryFile> {
    let sha256: Option<String> = r.get(1)?;
    let content: Option<Vec<u8>> = r.get(2)?;
    let source: Option<String> = r.get(3)?;
    let refused: Option<String> = r.get(4)?;
    let corrupt = |why: String| {
        rusqlite::Error::FromSqlConversionFailure(1, rusqlite::types::Type::Text, why.into())
    };
    let trusted = match (sha256, content) {
        (Some(sha256), Some(content)) => Some(Version::stored(&sha256, content).map_err(corrupt)?),
        (None, None) => None,
        _ => {
            return Err(corrupt(
                "a trusted version with only half of it stored".into(),
            ));
        }
    };
    Ok(FactoryFile {
        path: r.get(0)?,
        trusted,
        source: source
            .map(|s| TrustSource::parse(&s).ok_or_else(|| unknown("trust source", &s)))
            .transpose()?,
        refused: refused
            .map(|s| DiskState::parse(&s).ok_or_else(|| unknown("file state", &s)))
            .transpose()?,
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
pub fn trust(tx: &mut Tx<'_>, path: &str, version: &Version, source: TrustSource) -> Result<()> {
    tx.conn().execute(
        "INSERT INTO factory_files (path, sha256, content, source, changed_at, refused_sha)
         VALUES (?1, ?2, ?3, ?4, ?5, NULL)
         ON CONFLICT(path) DO UPDATE SET sha256 = ?2, content = ?3, source = ?4,
             changed_at = ?5, refused_sha = NULL",
        params![
            path,
            version.sha256(),
            version.content(),
            source.as_str(),
            tx.now_ms()
        ],
    )?;
    tx.event(
        "factory.trusted",
        &format!("file:{path}"),
        json!({ "path": path, "sha256": version.sha256(), "source": source.as_str() }),
    )?;
    Ok(())
}

/// The file is gone and that's accepted: no version of it applies any more.
pub fn forget(tx: &mut Tx<'_>, path: &str, source: TrustSource) -> Result<()> {
    let changed = tx.conn().execute(
        "UPDATE factory_files SET sha256 = NULL, content = NULL, source = ?2,
             changed_at = ?3, refused_sha = NULL
         WHERE path = ?1 AND sha256 IS NOT NULL",
        params![path, source.as_str(), tx.now_ms()],
    )?;
    if changed > 0 {
        tx.event(
            "factory.trusted",
            &format!("file:{path}"),
            json!({ "path": path, "deleted": true, "source": source.as_str() }),
        )?;
    }
    Ok(())
}

/// You chose not to apply the change that left the file in this state.
pub fn refuse(tx: &mut Tx<'_>, path: &str, state: &DiskState) -> Result<()> {
    tx.conn().execute(
        "INSERT INTO factory_files (path, changed_at, refused_sha) VALUES (?1, ?2, ?3)
         ON CONFLICT(path) DO UPDATE SET refused_sha = ?3",
        params![path, tx.now_ms(), state.as_str()],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::store;
    use forge_core::config::Found;

    fn version(content: &[u8]) -> Version {
        Version::new(content.to_vec())
    }

    fn state(content: &[u8]) -> DiskState {
        DiskState::of(Some(&Found::Bytes(content.to_vec())))
    }

    #[tokio::test]
    async fn a_trusted_version_is_kept_until_replaced_or_forgotten() {
        let (_dir, store) = store().await;
        let path = "bots/developer/bot.toml";
        let ((), events) = store
            .write(1, move |tx| {
                trust(tx, path, &version(b"old"), TrustSource::FirstLoad)
            })
            .await
            .unwrap();
        assert_eq!(events[0].kind, "factory.trusted");
        store
            .write(2, move |tx| refuse(tx, path, &state(b"new")))
            .await
            .unwrap();
        let kept = store.read(move |c| get(c, path)).await.unwrap().unwrap();
        assert_eq!(kept.trusted, Some(version(b"old")));
        assert_eq!(kept.source, Some(TrustSource::FirstLoad));
        assert_eq!(kept.refused, Some(state(b"new")));

        store
            .write(3, move |tx| {
                trust(tx, path, &version(b"newer"), TrustSource::You)
            })
            .await
            .unwrap();
        let now = store.read(all).await.unwrap();
        assert_eq!(now[path].trusted, Some(version(b"newer")));
        assert_eq!(now[path].refused, None, "a new trust clears the refusal");

        let ((), events) = store
            .write(4, move |tx| forget(tx, path, TrustSource::Commit))
            .await
            .unwrap();
        assert_eq!(events.len(), 1);
        let gone = store.read(move |c| get(c, path)).await.unwrap().unwrap();
        assert_eq!(
            (gone.trusted, gone.source),
            (None, Some(TrustSource::Commit))
        );
        let ((), events) = store
            .write(5, move |tx| forget(tx, path, TrustSource::Commit))
            .await
            .unwrap();
        assert!(events.is_empty(), "nothing to forget");
    }

    #[tokio::test]
    async fn a_refused_new_file_is_remembered_without_a_version() {
        let (_dir, store) = store().await;
        let path = "bots/intruder/bot.toml";
        store
            .write(1, move |tx| refuse(tx, path, &DiskState::Deleted))
            .await
            .unwrap();
        let file = store.read(move |c| get(c, path)).await.unwrap().unwrap();
        assert_eq!(
            (file.trusted, file.refused),
            (None, Some(DiskState::Deleted))
        );
    }

    #[tokio::test]
    async fn a_row_that_doesnt_read_is_corrupt_not_empty() {
        let (_dir, store) = store().await;
        let hash_of_a = forge_core::digest::sha256_hex(b"a");
        for (columns, values) in [
            ("source", vec!["someone".to_string()]),
            ("refused_sha", vec!["abc".into()]),
            ("sha256", vec![hash_of_a.clone()]),
            ("sha256, content", vec![hash_of_a, "b".into()]),
        ] {
            let path = format!("policies/{}.toml", values.len());
            let marks = (0..values.len())
                .map(|i| format!("?{}", i + 2))
                .collect::<Vec<_>>()
                .join(", ");
            let sql = format!(
                "INSERT INTO factory_files (path, changed_at, {columns}) VALUES (?1, 0, {marks})"
            );
            store
                .write(1, move |tx| {
                    let mut params: Vec<&dyn rusqlite::ToSql> = vec![&path];
                    params.extend(values.iter().map(|v| v as &dyn rusqlite::ToSql));
                    tx.conn().execute(&sql, params.as_slice())?;
                    Ok(())
                })
                .await
                .unwrap();
            store
                .read(all)
                .await
                .expect_err(&format!("a row with bad {columns} is refused"));
            store
                .write(2, |tx| {
                    tx.conn().execute("DELETE FROM factory_files", [])?;
                    Ok(())
                })
                .await
                .unwrap();
        }
    }
}
