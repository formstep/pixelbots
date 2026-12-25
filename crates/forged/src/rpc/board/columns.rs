//! A board's columns as clients see them (spec §10.1, ADR 39): which there
//! are, the one a card is shown in, what coming into one starts, and the
//! one a request names.

use super::card_column;
use crate::daemon::Daemon;
use crate::host::{FactoryHost, Loaded};
use crate::routines::watching::{self, Watching};
use crate::rpc::approvals::as_shown;
use crate::rpc::{Failure, wire};
use crate::workplaces::Workplaces;
use forge_core::board::Column;
use forge_core::board::columns::{BoardColumn, Columns};
use forge_core::redact::Redactor;
use forge_core::routine::{Action, Routine};
use forge_core::text::Lines;
use forge_proto::{ColumnCount, ColumnInfo, Starts};
use forge_store::cards::{Card, Count};
use forge_store::projects::Projects;
use forge_store::{Connection, StoreError};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::Arc;

/// The columns of a factory's boards, and what coming into one starts:
/// nothing while its files can't be read, which hides no card.
#[derive(Clone)]
pub(super) struct Boards {
    places: Workplaces,
    loaded: Option<Arc<Loaded>>,
    /// Whether this Mac runs the factory's routines: on another they
    /// start nothing for a card of this one's.
    runs_routines: bool,
}

impl Boards {
    pub fn of(daemon: &Daemon, host: &FactoryHost) -> Self {
        let loaded = host.loaded().ok();
        let runs_here = |l: &Arc<Loaded>| watching::run_here(daemon, &l.factory);
        Self {
            places: host.workplaces(),
            runs_routines: loaded.as_ref().is_some_and(runs_here),
            loaded,
        }
    }

    pub fn columns(&self, project: &str) -> &Columns {
        self.places.columns(project)
    }

    /// The folder `project`'s cards are worked on in, by its path.
    pub fn folder(&self, project: &str) -> Option<String> {
        let place = self.places.find(project).ok()?;
        Some(place.folder?.path.display().to_string())
    }

    /// The columns of `project`'s board, each with what a card that comes
    /// into it starts.
    pub fn starting(&self, conn: &Connection, project: &str) -> Result<Shown, StoreError> {
        let watching = match &self.loaded {
            Some(loaded) if self.runs_routines => {
                watching::on_board(conn, &loaded.factory, project)?
            }
            _ => Watching::default(),
        };
        let column = |column: &BoardColumn| forge_proto::BoardColumn {
            column: info(column),
            starts: starts(column, &watching.on),
            off: off(column, &watching.off),
        };
        Ok(Shown(self.columns(project).iter().map(column).collect()))
    }

    /// The five columns of the one board with every project's cards. Each
    /// starts what a card that comes into any project's column that acts as
    /// it starts; what only some projects' do is said on their own boards.
    pub fn every(&self, conn: &Connection) -> Result<Vec<forge_proto::BoardColumn>, StoreError> {
        let mut own = Vec::new();
        for project in self.places.projects().iter() {
            own.extend(self.starting(conn, project.name.as_str())?.0);
        }
        let column = |acts_as: &Column| {
            let acts_as = card_column(*acts_as);
            let mut same = own.iter().filter(|c| c.column.acts_as == acts_as);
            let mut shown = same.next().map_or_else(|| acts_as.into(), of_five);
            for other in same {
                shown.starts.retain(|starts| other.starts.contains(starts));
                shown.off.retain(|off| other.off.contains(off));
            }
            shown
        };
        Ok(Column::ALL.iter().map(column).collect())
    }

    /// The column `card` is shown in.
    pub fn place(
        &self,
        conn: &Connection,
        card: &Card,
    ) -> Result<forge_proto::BoardColumn, StoreError> {
        let column = self.columns(&card.project).shown(&card.spot());
        Ok(self.starting(conn, &card.project)?.holding(column))
    }

    /// The column each of `cards` is shown in, card by card.
    pub fn places(
        &self,
        conn: &Connection,
        cards: &[Card],
    ) -> Result<Vec<forge_proto::BoardColumn>, StoreError> {
        let mut boards = HashMap::<&str, Shown>::new();
        let mut places = Vec::with_capacity(cards.len());
        for card in cards {
            let project = card.project.as_str();
            let board = match boards.entry(project) {
                Entry::Occupied(known) => known.into_mut(),
                Entry::Vacant(new) => new.insert(self.starting(conn, project)?),
            };
            places.push(board.holding(self.columns(project).shown(&card.spot())));
        }
        Ok(places)
    }

    /// How many of `project`'s cards each column of its board shows.
    pub fn counts(&self, project: &str, cards: &[Count]) -> Vec<ColumnCount> {
        let columns = self.columns(project);
        let held = |column: &BoardColumn| {
            let here = cards.iter().filter(|n| n.project == project);
            here.filter(|n| columns.shown(&n.spot).id == column.id)
                .fold(0, |sum: u64, n| sum.saturating_add(wire(n.cards)))
        };
        let count = |column: &BoardColumn| ColumnCount {
            column: info(column),
            cards: held(column),
        };
        columns.iter().map(count).collect()
    }
}

/// `own`, a column of a project's board, as the one of the five it acts as:
/// what it starts is still its own.
pub(super) fn of_five(own: &forge_proto::BoardColumn) -> forge_proto::BoardColumn {
    forge_proto::BoardColumn {
        column: own.column.acts_as.into(),
        ..own.clone()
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

/// What a card that comes into `column` starts: the routines that wait
/// for one there and, in the column that acts as Ready, its own bot.
fn starts(column: &BoardColumn, on: &[&Routine]) -> Vec<Starts> {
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
    if column.acts_as == Column::Ready {
        all.push(Starts::ItsBot);
    }
    all
}

/// The routines, by name, that would start something for a card that comes
/// into `column` if they weren't `off`.
fn off(column: &BoardColumn, off: &[&Routine]) -> Vec<String> {
    let wait = off.iter().filter(|a| a.trigger.waits_at(column));
    wait.map(|a| a.name.to_string()).collect()
}

/// The column of `project`'s board that a request of yours names;
/// `in-progress` is `in_progress` too, unless the board has one of that id.
pub(super) fn named<'a>(
    projects: &'a Projects,
    project: &str,
    id: &str,
) -> Result<&'a BoardColumn, Failure> {
    let columns = projects.columns(project);
    let word = || (id == "in-progress").then(|| columns.get("in_progress"))?;
    columns.get(id).or_else(word).ok_or_else(|| {
        Failure::invalid(format!(
            "there's no column `{id}` on `{project}`'s board; its columns are {}",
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
