//! Project result pages and their exact visible totals. The cursor is an
//! exclusive position, not an offset or a lookup of a possibly deleted card.

use super::{SELECT_SHOWN, Shown, row};
use crate::{Connection, Result, StoreError};
use forge_core::Slug;
use rusqlite::params;

/// Which results the caller may see. The phone's exclusions apply before
/// both counting and paging.
#[derive(Debug, Clone, Copy)]
pub enum Visibility {
    Local,
    Finished,
}

/// An exclusive place in newest-first order, including timestamp ties.
#[derive(Debug, Clone, Copy)]
pub struct Cursor {
    pub at_ms: i64,
    pub card: i64,
}

#[derive(Debug)]
pub struct Page {
    pub results: Vec<Shown>,
    pub total: i64,
    pub next: Option<Cursor>,
}

/// Read a project's page and total in the store actor's one read, without
/// intervening writes. The total is independent of the cursor and limit.
pub fn list(
    conn: &Connection,
    project: &Slug,
    before: Option<Cursor>,
    limit: u32,
    visibility: Visibility,
) -> Result<Page> {
    if crate::projects::all(conn)?.get(project.as_str()).is_none() {
        return Err(StoreError::NotFound(format!(
            "there's no project `{project}`"
        )));
    }
    let visible = match visibility {
        Visibility::Local => "1",
        Visibility::Finished => super::FINISHED,
    };
    let filter = format!("c.project = ?1 AND ({visible})");
    let total = conn.query_row(
        &format!(
            "SELECT COUNT(*) FROM results r JOIN cards c ON c.number = r.card
            JOIN runs u ON u.id = r.run_id WHERE {filter}"
        ),
        [project.as_str()],
        |r| r.get(0),
    )?;
    let mut st = conn.prepare_cached(&format!(
        "{SELECT_SHOWN} WHERE {filter}
         AND (?2 IS NULL OR (r.created_at, r.card) < (?2, ?3))
         ORDER BY r.created_at DESC, r.card DESC LIMIT ?4"
    ))?;
    let rows = st.query_map(
        params![
            project.as_str(),
            before.map(|c| c.at_ms),
            before.map(|c| c.card),
            i64::from(limit) + 1
        ],
        row,
    )?;
    let mut results = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    let has_more = results.len() > limit as usize;
    results.truncate(limit as usize);
    let next = results.last().filter(|_| has_more).map(|r| Cursor {
        at_ms: r.at_ms,
        card: r.card,
    });
    Ok(Page {
        results,
        total,
        next,
    })
}
