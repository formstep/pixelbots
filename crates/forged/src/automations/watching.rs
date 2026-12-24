//! Which automations wait for a card, read without starting any: what a
//! board says under its columns, and what an ask to move a card says that
//! starts.

use crate::daemon::Daemon;
use forge_core::Slug;
use forge_core::automation::{Automation, CardEvent, Event, Switch, What};
use forge_core::board::columns::BoardColumn;
use forge_core::board::{Column, Who};
use forge_core::config::Factory;
use forge_store::cards::Card;
use forge_store::{Connection, StoreError, automations};

/// Whether this Mac runs `factory`'s automations: on another they start
/// nothing for a card of this one's.
pub fn run_here(daemon: &Daemon, factory: &Factory) -> bool {
    daemon
        .cfg
        .here
        .is(factory.forge.automations.host.as_deref())
}

/// The automations of `factory` that are on and watch `project`'s board.
pub fn on_board<'a>(
    conn: &Connection,
    factory: &'a Factory,
    project: Option<&str>,
) -> Result<Vec<&'a Automation>, StoreError> {
    let mut on = Vec::new();
    if automations::paused_at(conn)?.is_some() {
        return Ok(on);
    }
    for a in factory.automations.values() {
        let watches = a
            .project
            .as_ref()
            .is_none_or(|p| Some(p.as_str()) == project);
        if watches
            && automations::state(conn, a.name.as_str(), a.first_switch())?.switch == Switch::On
        {
            on.push(a);
        }
    }
    Ok(on)
}

/// A card coming into a column, before it does.
#[derive(Debug)]
pub struct Coming<'a> {
    pub card: &'a Card,
    /// What the column it comes from acts as.
    pub from: Column,
    pub to: &'a BoardColumn,
    pub by: Who,
    /// The automation whose workflow moves it, if one's does.
    pub workflow_of: Option<Slug>,
}

/// The automations that a card `coming` into a column would set off now, by
/// the rule that sets them off once it's there. What they've used of their
/// limits isn't looked at: one that's over them starts nothing.
pub fn set_off<'a>(
    conn: &Connection,
    factory: &'a Factory,
    coming: Coming<'_>,
) -> Result<Vec<&'a Automation>, StoreError> {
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
    for a in on_board(conn, factory, card.project.as_deref())? {
        if let Some(key) = a.key(&moved)
            && !automations::has_fired(conn, a.name.as_str(), &key)?
        {
            all.push(a);
        }
    }
    Ok(all)
}
