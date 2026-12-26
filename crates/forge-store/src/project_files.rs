//! Project files (spec §10.2, ADR 55; `project_files` and
//! `project_file_versions`): texts a project's bots keep for it, each with
//! its older versions.
//!
//! A write names the version it goes on from, checked in the transaction
//! that writes it, so of two at once one is refused. In that transaction a
//! version takes its run's mark too (spec §16.1), and that of what it
//! replaces or copies. Names and texts are checked before they come here
//! (`forge_core::project_files`), and by the run's project alone is a file
//! found: a number of another project's names nothing.

use crate::{Result, StoreError, Tx, runs};
use forge_core::project_files::{
    MAX_FILES, MAX_PROJECT_BYTES, MAX_VERSIONS, REMOVED_KEPT_MS, SAFE_VERSIONS,
};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::json;

/// A project file, without its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectFile {
    pub number: i64,
    pub project: String,
    pub name: String,
    /// You sent it, so no bot changes or removes it.
    pub yours: bool,
    /// When it was removed, if it is.
    pub removed_at_ms: Option<i64>,
    pub newest: Version,
}

/// One state of a project file, without its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    /// From 1, in its file.
    pub number: i64,
    pub bytes: i64,
    /// Written after reading untrusted content, or from what was.
    pub tainted: bool,
    pub at_ms: i64,
    /// The run that wrote it, and that one's bot and card; `None` for you.
    pub run: Option<i64>,
    pub bot: Option<String>,
    pub card: Option<i64>,
}

/// How a file is named to find it in its project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Called {
    Name(String),
    Number(i64),
}

/// Which of a project's files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    /// Those that are there.
    Current,
    /// Those removed, whose versions are still kept.
    Removed,
}

/// A version to write.
#[derive(Debug, Clone, Copy)]
pub struct NewVersion<'a> {
    pub project: &'a str,
    pub file: &'a Called,
    pub text: &'a str,
    pub run_id: &'a str,
    /// The version it goes on from: the newest its run read.
    pub after: Option<i64>,
    /// The older version `text` is, if it puts one back.
    pub copies: Option<i64>,
}

/// Why a file isn't written or removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The project has no such file.
    Missing,
    Yours,
    /// The file is there, and the write named no version.
    Unread,
    /// The write named another version than the newest.
    Changed {
        newest: i64,
    },
    /// The version to put back isn't kept.
    NoVersion,
    /// The project has [`MAX_FILES`] files.
    TooMany,
    /// The project's files have [`MAX_PROJECT_BYTES`], and only versions
    /// that stay are left.
    Full,
}

const VERSION: &str =
    "v.version, v.bytes, v.tainted, v.created_at, r.number, r.bot, r.card FROM project_file_versions v
     LEFT JOIN runs r ON r.id = v.run_id";

fn version_row(r: &Row<'_>) -> rusqlite::Result<Version> {
    Ok(Version {
        number: r.get(0)?,
        bytes: r.get(1)?,
        tainted: r.get(2)?,
        at_ms: r.get(3)?,
        run: r.get(4)?,
        bot: r.get(5)?,
        card: r.get(6)?,
    })
}

fn file_row(r: &Row<'_>) -> rusqlite::Result<ProjectFile> {
    Ok(ProjectFile {
        newest: version_row(r)?,
        number: r.get(7)?,
        project: r.get(8)?,
        name: r.get(9)?,
        yours: r.get(10)?,
        removed_at_ms: r.get(11)?,
    })
}

/// The files `which` picks, with their newest version.
fn query(
    conn: &Connection,
    which: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<ProjectFile>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT v.version, v.bytes, v.tainted, v.created_at, r.number, r.bot, r.card,
                f.number, f.project, f.name, f.yours, f.removed_at
         FROM project_files f
         JOIN project_file_versions v ON v.file = f.number AND v.version =
             (SELECT MAX(version) FROM project_file_versions WHERE file = f.number)
         LEFT JOIN runs r ON r.id = v.run_id
         WHERE {which} ORDER BY v.created_at DESC, f.number DESC"
    ))?;
    let rows = st.query_map(params, file_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// A project's files, the last written first.
pub fn list(conn: &Connection, project: &str, which: Which) -> Result<Vec<ProjectFile>> {
    let there = match which {
        Which::Current => "f.project = ?1 AND f.removed_at IS NULL",
        Which::Removed => "f.project = ?1 AND f.removed_at IS NOT NULL",
    };
    query(conn, there, [project])
}

/// A project's file, removed or not.
pub fn find(conn: &Connection, project: &str, file: &Called) -> Result<Option<ProjectFile>> {
    let found = match file {
        Called::Name(name) => query(
            conn,
            "f.project = ?1 AND f.name = ?2",
            params![project, name],
        )?,
        Called::Number(number) => query(
            conn,
            "f.project = ?1 AND f.number = ?2",
            params![project, number],
        )?,
    };
    Ok(found.into_iter().next())
}

/// The versions kept of the file numbered `file`, newest first.
pub fn versions(conn: &Connection, file: i64) -> Result<Vec<Version>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {VERSION} WHERE v.file = ?1 ORDER BY v.version DESC"
    ))?;
    let rows = st.query_map([file], version_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// A version of the file numbered `file` and its text, if it's kept.
pub fn version(conn: &Connection, file: i64, version: i64) -> Result<Option<(Version, String)>> {
    let found = conn
        .query_row(
            &format!("SELECT {VERSION} WHERE v.file = ?1 AND v.version = ?2"),
            [file, version],
            version_row,
        )
        .optional()?;
    let Some(found) = found else {
        return Ok(None);
    };
    let text = conn.query_row(
        "SELECT text FROM project_file_versions WHERE file = ?1 AND version = ?2",
        [file, version],
        |r| r.get(0),
    )?;
    Ok(Some((found, text)))
}

/// Write a version of a file, making the file if its project has none of
/// that name; announced as `file.changed`. A refused write leaves nothing.
///
/// A file removed less than [`REMOVED_KEPT_MS`] ago goes on from the
/// versions it had. A run's own newest version is replaced by its next.
pub fn write(tx: &mut Tx<'_>, new: NewVersion<'_>) -> Result<Result<ProjectFile, Refusal>> {
    tx.unless_refused(|tx| write_or_refuse(tx, new))
}

fn write_or_refuse(tx: &mut Tx<'_>, new: NewVersion<'_>) -> Result<Result<ProjectFile, Refusal>> {
    purge(tx)?;
    let found = find(tx.conn(), new.project, new.file)?;
    if let Some(refused) = goes_on_from(found.as_ref(), new.after) {
        return Ok(Err(refused));
    }
    let there = found.as_ref().is_some_and(|f| f.removed_at_ms.is_none());
    if !there && list(tx.conn(), new.project, Which::Current)?.len() >= MAX_FILES {
        return Ok(Err(Refusal::TooMany));
    }
    let mut tainted = runs::tainted(tx.conn(), new.run_id)?;
    let (file, number) = match (&found, new.file) {
        (Some(file), _) => {
            tainted |= file.newest.tainted;
            (file.number, file.newest.number + 1)
        }
        (None, Called::Name(name)) => {
            tx.conn().execute(
                "INSERT INTO project_files (project, name) VALUES (?1, ?2)",
                params![new.project, name],
            )?;
            (tx.conn().last_insert_rowid(), 1)
        }
        (None, Called::Number(_)) => return Ok(Err(Refusal::Missing)),
    };
    if let Some(copied) = new.copies {
        let Some((copied, _)) = version(tx.conn(), file, copied)? else {
            return Ok(Err(Refusal::NoVersion));
        };
        tainted |= copied.tainted;
    }
    tx.conn().execute(
        "UPDATE project_files SET removed_at = NULL WHERE number = ?1",
        [file],
    )?;
    tx.conn().execute(
        "DELETE FROM project_file_versions WHERE file = ?1 AND version = ?2 AND run_id = ?3",
        params![file, number - 1, new.run_id],
    )?;
    tx.conn().execute(
        "INSERT INTO project_file_versions (file, version, run_id, tainted, bytes, created_at, text)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            file,
            number,
            new.run_id,
            tainted,
            i64::try_from(new.text.len()).unwrap_or(i64::MAX),
            tx.now_ms(),
            new.text
        ],
    )?;
    tx.conn().execute(
        "DELETE FROM project_file_versions WHERE file = ?1 AND version NOT IN
             (SELECT version FROM project_file_versions WHERE file = ?1
              ORDER BY version DESC LIMIT ?2)",
        params![file, MAX_VERSIONS],
    )?;
    if !make_room(tx.conn(), new.project)? {
        return Ok(Err(Refusal::Full));
    }
    let written = must_find(tx.conn(), new.project, file)?;
    changed(tx, &written, new.run_id)?;
    Ok(Ok(written))
}

/// Why a write that names the version `after` can't go on from `file`, if
/// it can't: [`write`] looks again as it writes.
pub fn goes_on_from(file: Option<&ProjectFile>, after: Option<i64>) -> Option<Refusal> {
    let Some(file) = file else {
        // It names a version of a file there isn't.
        return after.map(|_| Refusal::Missing);
    };
    if file.yours {
        return Some(Refusal::Yours);
    }
    match after {
        Some(after) if after == file.newest.number => None,
        Some(_) => Some(Refusal::Changed {
            newest: file.newest.number,
        }),
        // It couldn't be read, so its run can't know what there was.
        None if file.removed_at_ms.is_some() => None,
        None => Some(Refusal::Unread),
    }
}

/// Let the oldest versions of the project's files go until they fit, but
/// none of the newest [`SAFE_VERSIONS`] of each. Whether they fit.
fn make_room(conn: &Connection, project: &str) -> Result<bool> {
    let total: i64 = conn.query_row(
        "SELECT COALESCE(SUM(v.bytes), 0) FROM project_file_versions v
         JOIN project_files f ON f.number = v.file WHERE f.project = ?1",
        [project],
        |r| r.get(0),
    )?;
    let mut over = total - MAX_PROJECT_BYTES;
    if over <= 0 {
        return Ok(true);
    }
    let mut st = conn.prepare_cached(
        "SELECT file, version, bytes FROM
             (SELECT v.file, v.version, v.bytes, v.created_at,
                     ROW_NUMBER() OVER (PARTITION BY v.file ORDER BY v.version DESC) AS place
              FROM project_file_versions v JOIN project_files f ON f.number = v.file
              WHERE f.project = ?1)
         WHERE place > ?2 ORDER BY created_at, file, version",
    )?;
    let rows = st.query_map(params![project, SAFE_VERSIONS], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
    })?;
    let oldest: Vec<(i64, i64, i64)> = rows.collect::<rusqlite::Result<_>>()?;
    for (file, version, bytes) in oldest {
        conn.execute(
            "DELETE FROM project_file_versions WHERE file = ?1 AND version = ?2",
            [file, version],
        )?;
        over -= bytes;
        if over <= 0 {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Remove a project's file for the run `run_id`; announced as
/// `file.changed`. Its versions are kept for [`REMOVED_KEPT_MS`].
pub fn remove(
    tx: &mut Tx<'_>,
    project: &str,
    file: &Called,
    run_id: &str,
) -> Result<Result<ProjectFile, Refusal>> {
    let found = find(tx.conn(), project, file)?.filter(|f| f.removed_at_ms.is_none());
    let Some(found) = found else {
        return Ok(Err(Refusal::Missing));
    };
    if found.yours {
        return Ok(Err(Refusal::Yours));
    }
    tx.conn().execute(
        "UPDATE project_files SET removed_at = ?2 WHERE number = ?1",
        params![found.number, tx.now_ms()],
    )?;
    let removed = must_find(tx.conn(), project, found.number)?;
    changed(tx, &removed, run_id)?;
    Ok(Ok(removed))
}

/// Let the files go that were removed [`REMOVED_KEPT_MS`] ago or longer,
/// with their versions. How many went.
pub fn purge(tx: &mut Tx<'_>) -> Result<usize> {
    Ok(tx.conn().execute(
        "DELETE FROM project_files WHERE removed_at <= ?1",
        [tx.now_ms() - REMOVED_KEPT_MS],
    )?)
}

fn must_find(conn: &Connection, project: &str, number: i64) -> Result<ProjectFile> {
    find(conn, project, &Called::Number(number))?
        .ok_or_else(|| StoreError::NotFound(format!("there's no project file {number}")))
}

/// Announce what a run did to a file. The file is named by its number
/// alone: its name may be somebody else's words.
fn changed(tx: &mut Tx<'_>, file: &ProjectFile, run_id: &str) -> Result<()> {
    let run = runs::get(tx.conn(), run_id)?.map(|run| run.number);
    tx.event(
        "file.changed",
        &format!("file:{}", file.number),
        json!({
            "project": file.project,
            "number": file.number,
            "version": file.newest.number,
            "run": run,
        }),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests;
