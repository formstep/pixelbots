//! Which routines wait for a card, read without starting any: what a
//! board says under its columns, and what an ask to move a card says that
//! starts.

use crate::daemon::Daemon;
use forge_core::Slug;
use forge_core::board::columns::BoardColumn;
use forge_core::board::{Column, Who};
use forge_core::config::Factory;
use forge_core::routine::{CardEvent, Event, Routine, Switch, What};
use forge_store::cards::Card;
use forge_store::{Connection, StoreError, routines};

/// Whether this Mac runs `factory`'s routines: on another they start
/// nothing for a card of this one's.
pub fn run_here(daemon: &Daemon, factory: &Factory) -> bool {
    daemon.cfg.here.is(factory.forge.routines.host.as_deref())
}

/// The routines of `factory` that watch `project`'s board: those that are
/// on, and those that are off on this Mac.
#[derive(Debug, Default)]
pub struct Watching<'a> {
    pub on: Vec<&'a Routine>,
    pub off: Vec<&'a Routine>,
}

/// Who watches `project`'s board. While all of `factory`'s routines are
/// paused none does, and none is called off either.
pub fn on_board<'a>(
    conn: &Connection,
    factory: &'a Factory,
    project: Option<&str>,
) -> Result<Watching<'a>, StoreError> {
    let mut all = Watching::default();
    if routines::paused_at(conn)?.is_some() {
        return Ok(all);
    }
    for a in factory.routines.values() {
        let watches = a
            .project
            .as_ref()
            .is_none_or(|p| Some(p.as_str()) == project);
        if !watches {
            continue;
        }
        match routines::state(conn, a.name.as_str(), a.first_switch())?.switch {
            Switch::On => all.on.push(a),
            Switch::Off | Switch::Tripped => all.off.push(a),
        }
    }
    Ok(all)
}

/// A card coming into a column, before it does.
#[derive(Debug)]
pub struct Coming<'a> {
    pub card: &'a Card,
    /// What the column it comes from acts as.
    pub from: Column,
    pub to: &'a BoardColumn,
    pub by: Who,
    /// The routine whose workflow moves it, if one's does.
    pub workflow_of: Option<Slug>,
}

/// The routines that a card `coming` into a column would set off now, by
/// the rule that sets them off once it's there. What they've used of their
/// limits isn't looked at: one that's over them starts nothing.
pub fn set_off<'a>(
    conn: &Connection,
    factory: &'a Factory,
    coming: Coming<'_>,
) -> Result<Vec<&'a Routine>, StoreError> {
    let Coming { card, to, .. } = coming;
    let project = card.project.as_deref().map(Slug::new).transpose();
    let moved = Event {
        project: project.map_err(|e| StoreError::Corrupt(format!("card #{}: {e}", card.number)))?,
        by: Some(coming.by),
        workflow_of: coming.workflow_of,
        what: What::Card {
            number: card.number,
            // It hasn't happened, and the log's events count from 1.
            change: 0,
            on: CardEvent::Moved,
            from: Some(coming.from),
            id: to.id.clone(),
            acts_as: to.acts_as,
        },
    };
    let mut all = Vec::new();
    for a in on_board(conn, factory, card.project.as_deref())?.on {
        if let Some(key) = a.key(&moved)
            && !routines::has_fired(conn, a.name.as_str(), &key)?
        {
            all.push(a);
        }
    }
    Ok(all)
}
