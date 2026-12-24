//! A board's columns as clients see them (spec §10.1, ADR 39): which there
//! are, the one a card is shown in, what coming into one starts, and the
//! one a request names.

use super::card_column;
use crate::daemon::Daemon;
use crate::host::{FactoryHost, Loaded};
use crate::rpc::approvals::as_shown;
use crate::rpc::{Failure, wire};
use forge_core::automation::{Action, Automation, Switch};
use forge_core::board::Column;
use forge_core::board::columns::{BoardColumn, Columns};
use forge_core::config::Factory;
use forge_core::redact::Redactor;
use forge_core::text::Lines;
use forge_proto::{ColumnCount, ColumnInfo, Starts};
use forge_store::cards::{Card, Count};
use forge_store::{Connection, StoreError, automations};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::Arc;

/// The columns of a factory's boards: the five on each of them while its
/// files can't be read, which hides no card.
#[derive(Clone)]
pub(super) struct Boards {
    loaded: Option<Arc<Loaded>>,
    /// Whether this Mac runs the factory's automations: on another they
    /// start nothing for a card of this one's.
    runs_automations: bool,
}

impl Boards {
    pub fn of(daemon: &Daemon, host: &FactoryHost) -> Self {
        let loaded = host.loaded().ok();
        let named = loaded.as_ref();
        let named = named.and_then(|l| l.factory.forge.automations.host.as_deref());
        Self {
            runs_automations: daemon.cfg.here.is(named),
            loaded,
        }
    }

    pub fn columns(&self, project: Option<&str>) -> &Columns {
        match &self.loaded {
            Some(loaded) => loaded.factory.columns(project),
            None => Columns::five(),
        }
    }

    /// The columns of `project`'s board, each with what a card that comes
    /// into it starts.
    pub fn starting(&self, conn: &Connection, project: Option<&str>) -> Result<Shown, StoreError> {
        let on = match &self.loaded {
            Some(loaded) if self.runs_automations => switched_on(conn, &loaded.factory, project)?,
            _ => Vec::new(),
        };
        let column = |column: &BoardColumn| forge_proto::BoardColumn {
            column: info(column),
            starts: starts(column, &on),
        };
        Ok(Shown(self.columns(project).iter().map(column).collect()))
    }

    /// The column `card` is shown in.
    pub fn place(
        &self,
        conn: &Connection,
        card: &Card,
    ) -> Result<forge_proto::BoardColumn, StoreError> {
        let project = card.project.as_deref();
        let column = self.columns(project).shown(&card.place());
        Ok(self.starting(conn, project)?.holding(column))
    }

    /// The column each of `cards` is shown in, card by card.
    pub fn places(
        &self,
        conn: &Connection,
        cards: &[Card],
    ) -> Result<Vec<forge_proto::BoardColumn>, StoreError> {
        let mut boards = HashMap::<Option<&str>, Shown>::new();
        let mut places = Vec::with_capacity(cards.len());
        for card in cards {
            let project = card.project.as_deref();
            let board = match boards.entry(project) {
                Entry::Occupied(known) => known.into_mut(),
                Entry::Vacant(new) => new.insert(self.starting(conn, project)?),
            };
            places.push(board.holding(self.columns(project).shown(&card.place())));
        }
        Ok(places)
    }

    /// How many of `project`'s cards each column of its board shows.
    pub fn counts(&self, project: Option<&str>, cards: &[Count]) -> Vec<ColumnCount> {
        let columns = self.columns(project);
        let held = |column: &BoardColumn| {
            let here = cards.iter().filter(|n| n.project.as_deref() == project);
            here.filter(|n| columns.shown(&n.place).id == column.id)
                .fold(0, |sum: u64, n| sum.saturating_add(wire(n.cards)))
        };
        let count = |column: &BoardColumn| ColumnCount {
            column: info(column),
            cards: held(column),
        };
        columns.iter().map(count).collect()
    }
}

/// A board's columns as clients see them.
pub(super) struct Shown(pub Vec<forge_proto::BoardColumn>);

impl Shown {
    /// `column`, which is one of them.
    fn holding(&self, column: &BoardColumn) -> forge_proto::BoardColumn {
        let same = |c: &&forge_proto::BoardColumn| c.column.id == column.id.as_str();
        self.0
            .iter()
            .find(same)
            .cloned()
            .expect("a card is shown in a column of its board")
    }
}

/// The automations of `factory` that are on and watch `project`'s board.
fn switched_on<'a>(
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

/// What a card that comes into `column` starts: the automations that wait
/// for one there, or with none, in the column that acts as Ready, its bot.
fn starts(column: &BoardColumn, on: &[&Automation]) -> Vec<Starts> {
    let mut all: Vec<Starts> = Vec::new();
    for a in on.iter().filter(|a| a.trigger.waits_at(column)) {
        let said = match &a.action {
            Action::Bot(bot) => Starts::Bot(bot.to_string()),
            Action::Workflow(workflow) => Starts::Workflow(workflow.to_string()),
        };
        if !all.contains(&said) {
            all.push(said);
        }
    }
    if all.is_empty() && column.acts_as == Column::Ready {
        all.push(Starts::ItsBot);
    }
    all
}

/// The column of `project`'s board that a request of yours names;
/// `in-progress` is `in_progress` too, unless the board has one of that id.
pub(super) fn named<'a>(
    factory: &'a Factory,
    project: Option<&str>,
    id: &str,
) -> Result<&'a BoardColumn, Failure> {
    let columns = factory.columns(project);
    let word = || (id == "in-progress").then(|| columns.get("in_progress"))?;
    columns.get(id).or_else(word).ok_or_else(|| {
        let board = crate::tools::board::board_name(project);
        Failure::invalid(format!(
            "there's no column `{id}` on {board}; its columns are {}",
            columns.ids()
        ))
    })
}

pub(super) fn info(column: &BoardColumn) -> ColumnInfo {
    ColumnInfo {
        id: column.id.to_string(),
        name: column.name.clone(),
        acts_as: card_column(column.acts_as),
    }
}

/// A column as an ask shows it: its board's name for it, without secrets.
pub(in crate::rpc) fn asked(column: &BoardColumn, secrets: &Redactor) -> ColumnInfo {
    ColumnInfo {
        name: as_shown(&column.name, Lines::One, secrets),
        ..info(column)
    }
}
