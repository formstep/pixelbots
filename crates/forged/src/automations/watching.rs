//! Which automations wait for a card, read without starting any: what a
//! board says under its columns, and what an ask to move a card says that
//! starts.

use crate::daemon::Daemon;
use forge_core::Slug;
use forge_core::automation::{Automation, CardEvent, Event, Switch, What};
use forge_core::board::Who;
use forge_core::board::columns::BoardColumn;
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

/// The automations that `by` moving `card` to `column` would set off now,
/// by the rule that sets them off once it's there. What they've used of
/// their limits isn't looked at: one that's over them starts nothing.
pub fn set_off<'a>(
    conn: &Connection,
    factory: &'a Factory,
    card: &Card,
    column: &BoardColumn,
    by: &Slug,
) -> Result<Vec<&'a Automation>, StoreError> {
    let project = card.project.as_deref().map(Slug::new).transpose();
    let moved = Event {
        project: project.map_err(|e| StoreError::Corrupt(format!("card #{}: {e}", card.number)))?,
        by: Some(Who::Bot(by.clone())),
        workflow_of: None,
        what: What::Card {
            number: card.number,
            // It hasn't happened, and the log's events count from 1.
            change: 0,
            on: CardEvent::Moved,
            from: Some(card.place().acts_as()),
            id: column.id.clone(),
            acts_as: column.acts_as,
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
