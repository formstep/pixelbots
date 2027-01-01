//! The factory's projects (spec §4.4, ADR 46): what each is about, its bots,
//! the folder it works in and its board's columns.
//!
//! A folder is only a name here: where that is on this Mac is
//! `local.toml`'s. One project is the main one, always: [`settle`] makes it
//! in a store that has none, and nothing takes it away. Making one and
//! changing one are events, `project.made` and `project.changed`; so is
//! [`deleting`] one, which takes all that's its.
//!
//! A project is a place too: what's written in it stands under its name.
//! How it stands there and on its board is [`standings`]'. [`Scope`] says
//! whose cards and runs a query reads.

pub mod deleting;
mod standing;

pub use standing::{Standing, standings};

use crate::cards::Set;
use crate::{Result, StoreError, Tx, channels, json, json_if_any};
use forge_core::Slug;
use forge_core::board::columns::Columns;
use forge_core::chat::{Chat, Place};
use rusqlite::{Connection, Row, params};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub name: Slug,
    pub about: String,
    /// The folder its bots work in, by its name on this Mac; without one
    /// they work without files.
    pub folder: Option<Slug>,
    /// Its board's own columns, where they aren't the five.
    pub own_columns: Option<Columns>,
    pub bots: Vec<Slug>,
    pub main: bool,
    pub created_at: i64,
}

impl Project {
    pub fn columns(&self) -> &Columns {
        self.own_columns.as_ref().unwrap_or(Columns::five())
    }
}

/// Every project as it was at one moment, the oldest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Projects(Vec<Project>);

impl Projects {
    pub fn iter(&self) -> impl Iterator<Item = &Project> {
        self.0.iter()
    }

    pub fn get(&self, name: &str) -> Option<&Project> {
        self.iter().find(|p| p.name.as_str() == name)
    }

    /// These and `new`, as they'd be once it's made.
    #[must_use]
    pub fn with(&self, new: &NewProject) -> Self {
        let mut all = self.0.clone();
        all.push(new.at(i64::MAX, false));
        Self(all)
    }

    /// The one that work which names none is for.
    pub fn main(&self) -> &Project {
        self.iter()
            .find(|p| p.main)
            .expect("reading the projects checks that one is the main one")
    }

    /// The chat `place` names, with the bots a project's has. `None` for a
    /// card, for what names no place, and for a chat there isn't: one with a
    /// single bot is over (ADR 51), and a channel of before is none until a
    /// project is made under its name.
    pub fn chat<'a>(&'a self, place: &'a str) -> Option<Chat<'a>> {
        match Place::read(place)? {
            Place::Lead => Some(Chat::Lead),
            Place::Project(name) => self.get(name).map(|p| Chat::Project(&p.bots)),
            Place::Bot(_) | Place::Card(_) => None,
        }
    }

    /// The columns of `name`'s board.
    pub fn columns(&self, name: &str) -> &Columns {
        self.get(name).map_or(Columns::five(), Project::columns)
    }

    /// The projects that work in `folder`, the oldest first.
    pub fn in_folder(&self, folder: &Slug) -> impl Iterator<Item = &Project> {
        self.iter()
            .filter(move |p| p.folder.as_ref() == Some(folder))
    }
}

/// The projects whose cards, or runs, are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope<'a> {
    /// Every project's.
    Every,
    /// One project's.
    Project(&'a str),
}

impl<'a> Scope<'a> {
    /// The one project it's of, as a query takes it; `None` for all.
    pub(crate) fn project(self) -> Option<&'a str> {
        match self {
            Self::Every => None,
            Self::Project(name) => Some(name),
        }
    }

    /// Whether what's in `project` is read.
    pub fn has(self, project: &str) -> bool {
        self.project().is_none_or(|only| only == project)
    }
}

const COLUMNS: &str = "name, about, folder, columns, bots, main, created_at";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project {
        name: slug(r, 0)?,
        about: r.get(1)?,
        folder: r
            .get::<_, Option<String>>(2)?
            .map(|_| slug(r, 2))
            .transpose()?,
        own_columns: json_if_any(r, 3)?,
        bots: json(r, 4)?,
        main: r.get(5)?,
        created_at: r.get(6)?,
    })
}

fn slug(r: &Row<'_>, at: usize) -> rusqlite::Result<Slug> {
    crate::named(r, at, "name", |name| Slug::new(name).ok())
}

/// Every project.
pub fn all(conn: &Connection) -> Result<Projects> {
    let all = listed(conn)?;
    if all.iter().any(|p| p.main) {
        return Ok(Projects(all));
    }
    Err(StoreError::Corrupt("no project is the main one".into()))
}

/// Refuses what would be put in a project that's gone: it may have been
/// deleted since the caller looked.
pub(crate) fn must_exist(conn: &Connection, name: &str) -> Result<()> {
    let sql = "SELECT EXISTS (SELECT 1 FROM projects WHERE name = ?1)";
    if conn.query_row(sql, [name], |r| r.get(0))? {
        return Ok(());
    }
    Err(there_is_none(name))
}

fn must_find(conn: &Connection, name: &Slug) -> Result<Project> {
    find(conn, name)?.ok_or_else(|| there_is_none(name.as_str()))
}

fn there_is_none(name: &str) -> StoreError {
    StoreError::NotFound(format!(
        "there's no project `{name}`; `pixelbots project list` shows which there are"
    ))
}

fn listed(conn: &Connection) -> Result<Vec<Project>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM projects ORDER BY created_at, main DESC, name"
    ))?;
    let rows = st.query_map([], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// A project to make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewProject {
    pub name: Slug,
    pub about: String,
    pub folder: Option<Slug>,
    pub columns: Option<Columns>,
    pub bots: Vec<Slug>,
}

impl NewProject {
    fn at(&self, created_at: i64, main: bool) -> Project {
        Project {
            name: self.name.clone(),
            about: self.about.clone(),
            folder: self.folder.clone(),
            own_columns: own(self.columns.clone()),
            bots: self.bots.clone(),
            main,
            created_at,
        }
    }
}

/// Make a project beside those there are. A name is taken once.
pub fn make(tx: &mut Tx<'_>, new: &NewProject) -> Result<Project> {
    let now = tx.now_ms();
    insert(tx, new, false, now)
}

fn insert(tx: &mut Tx<'_>, new: &NewProject, main: bool, created_at: i64) -> Result<Project> {
    if find(tx.conn(), &new.name)?.is_some() {
        return Err(StoreError::Conflict(format!(
            "there's a project `{}` already",
            new.name
        )));
    }
    let project = new.at(created_at, main);
    tx.conn().execute(
        &format!("INSERT INTO projects ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)"),
        params![
            project.name.as_str(),
            project.about,
            project.folder.as_ref().map(Slug::as_str),
            columns_json(&project)?,
            json!(project.bots).to_string(),
            main,
            created_at,
        ],
    )?;
    channels::of_project(tx, project.name.as_str())?;
    let data = json!({ "project": project.name, "folder": project.folder, "main": main });
    tx.event("project.made", "factory", data)?;
    Ok(project)
}

/// A change to a project; `None` keeps what it has.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Change {
    pub about: Option<String>,
    pub folder: Option<Set<Slug>>,
    pub columns: Option<Columns>,
    pub bots: Option<Vec<Slug>>,
}

pub fn change(tx: &mut Tx<'_>, name: &Slug, change: &Change) -> Result<Project> {
    let was = must_find(tx.conn(), name)?;
    let now = Project {
        about: change.about.clone().unwrap_or_else(|| was.about.clone()),
        folder: Set::applied(change.folder.as_ref(), was.folder.as_ref()),
        own_columns: match &change.columns {
            Some(columns) => own(Some(columns.clone())),
            None => was.own_columns.clone(),
        },
        bots: change.bots.clone().unwrap_or_else(|| was.bots.clone()),
        ..was.clone()
    };
    if now == was {
        return Ok(now);
    }
    tx.conn().execute(
        "UPDATE projects SET about = ?2, folder = ?3, columns = ?4, bots = ?5 WHERE name = ?1",
        params![
            name.as_str(),
            now.about,
            now.folder.as_ref().map(Slug::as_str),
            columns_json(&now)?,
            json!(now.bots).to_string(),
        ],
    )?;
    let data = json!({ "project": name, "folder": now.folder });
    tx.event("project.changed", "factory", data)?;
    Ok(now)
}

fn find(conn: &Connection, name: &Slug) -> Result<Option<Project>> {
    Ok(listed(conn)?.into_iter().find(|p| p.name == *name))
}

/// The five, listed, are no columns of its own.
fn own(columns: Option<Columns>) -> Option<Columns> {
    columns.filter(|columns| columns != Columns::five())
}

fn columns_json(project: &Project) -> Result<Option<String>> {
    let columns = project.own_columns.as_ref().map(serde_json::to_string);
    columns
        .transpose()
        .map_err(|e| StoreError::Corrupt(e.to_string()))
}

/// What this Mac's `local.toml` said of projects, from before the store
/// kept them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Before {
    /// The one that got the work which named none.
    pub default: Option<Slug>,
    /// The folder each one had.
    pub folders: BTreeMap<Slug, Slug>,
}

/// Give a store without a main project its projects, and leave any other
/// as it is. Whether it had none.
///
/// The main one is the default there was, or else `name`, in `folder`. In
/// an older factory each name that a card, a run or a link has is a project
/// too, and what had none is the main one's.
pub fn settle(
    tx: &mut Tx<'_>,
    name: &Slug,
    folder: Option<&Slug>,
    before: &Before,
) -> Result<bool> {
    if listed(tx.conn())?.iter().any(|p| p.main) {
        return Ok(false);
    }
    let main = before.default.as_ref().unwrap_or(name);
    let mut names = BTreeMap::new();
    for (name, at) in named(tx.conn())? {
        names.insert(name, at);
    }
    let others: BTreeSet<Slug> = before.folders.keys().chain([main]).cloned().collect();
    for name in others {
        names.entry(name).or_insert(tx.now_ms());
    }
    for (name, made_at) in names {
        let is_main = name == *main;
        let fallback = folder.filter(|_| is_main);
        let new = NewProject {
            about: String::new(),
            folder: before.folders.get(&name).or(fallback).cloned(),
            columns: None,
            bots: Vec::new(),
            name,
        };
        insert(tx, &new, is_main, made_at)?;
    }
    for table in OF_A_PROJECT {
        let sql = format!("UPDATE {table} SET project = ?1 WHERE project IS NULL");
        tx.conn().execute(&sql, [main.as_str()])?;
    }
    for (path, of) in ASKS_THAT_NAME_ONE {
        let sql = format!(
            "UPDATE approvals SET payload = json_set(payload, '{path}', ?1)
             WHERE kind = 'permission' AND {of} AND json_extract(payload, '{path}') IS NULL"
        );
        tx.conn().execute(&sql, [main.as_str()])?;
    }
    Ok(true)
}

/// The tables whose rows are each in a project.
const OF_A_PROJECT: [&str; 5] = [
    "cards",
    "runs",
    "workflow_runs",
    "file_changes",
    "git_snapshots",
];

/// Where an ask about a card names its project, and which asks do.
const ASKS_THAT_NAME_ONE: [(&str, &str); 3] = [
    (
        "$.project",
        "json_type(payload, '$.title') IS NOT NULL
         AND json_extract(payload, '$.board') IN ('create_card', 'ready_card')",
    ),
    (
        "$.moving.card.project",
        "json_type(payload, '$.moving.card') = 'object'",
    ),
    (
        "$.editing.project",
        "json_type(payload, '$.editing') = 'object'",
    ),
];

/// Each name a card or a run has as its project's, with when the first of
/// them was made.
fn named(conn: &Connection) -> Result<Vec<(Slug, i64)>> {
    let mut st = conn.prepare(
        "SELECT project, MIN(at) FROM (
             SELECT project, created_at AS at FROM cards
             UNION ALL SELECT project, created_at FROM runs
             UNION ALL SELECT project, started_at FROM workflow_runs)
         WHERE project IS NOT NULL GROUP BY project",
    )?;
    let rows = st.query_map([], |r| Ok((slug(r, 0)?, r.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests;
