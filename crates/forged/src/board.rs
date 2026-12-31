//! What the board does by itself (spec §10.1, §9.3): a card that comes
//! into Ready starts its workflow, or its bot, as [`work`] starts any.
//!
//! A change to a card and what it starts are one transaction: the store
//! decides which cards start ([`cards::starting`]), and their runs are
//! queued and the cards moved to In progress before it commits. So a card
//! starts once however its moves race, and never beside a run it started
//! that is still going. The runs are driven after the commit.
//!
//! When a card's work ends by itself, the card stays where it is and you're
//! asked whether it's done ([`done`]). Your yes brings its work in first,
//! if it's on a branch, and [`arriving`] says what comes of that.
//!
//! Which workflow: the one you named on the card (`/workflow`), else the
//! factory's one workflow whose `input` is `card` and that can work where
//! the card is (one in a branch needs its project's folder); with none, one
//! run of its bot. The spec says only "the workflow for its assigned bot"
//! (§9.3), so this is a choice, under "Needs you" in PROGRESS.md.

mod arriving;
pub mod done;
pub mod held;
mod work;

pub use arriving::{Again, in_words};
pub use work::{Ended, Held, Why, Work, own_bot};

use crate::daemon::Daemon;
use crate::host::{FactoryHost, Loaded, post_notice};
use crate::routines;
use crate::routines::watching::{self, Coming};
use crate::runs;
use crate::workflows::Starting;
use crate::workplaces::Workplaces;
use forge_core::approval::plan::Then;
use forge_core::approval::{SetsOff, StartAsk};
use forge_core::board::columns::{BoardColumn, Columns};
use forge_core::board::{Column, Who};
use forge_core::chat::Place;
use forge_core::redact::Redactor;
use forge_core::routine::Routine;
use forge_core::{IdGen, Slug};
use forge_store::cards::{self, Card};
use forge_store::projects::NewProject;
use forge_store::runs::Run;
use forge_store::{Connection, StoreError, Tx};
use std::collections::HashSet;
use std::sync::Arc;

/// What starting a card needs from outside the store: the factory's
/// config, its projects and where each is worked on, and ids. Taken before
/// the transaction and moved into it.
#[derive(Debug)]
pub struct Starter {
    loaded: Arc<Loaded>,
    places: Workplaces,
    ids: Arc<dyn IdGen>,
    /// Your handle, for the bots' prompts.
    you: Option<Slug>,
    /// What to remove from the memories a run starts with.
    secrets: Redactor,
    /// What starts a card's workflow.
    flows: Starting,
    /// Whether this Mac runs the factory's routines.
    runs_routines: bool,
    /// The run whose bot starts the cards, for your request (ADR 15):
    /// what they start is in its chain, one deeper.
    by: Option<Run>,
    /// The folders where no card's copy can begin now.
    on_no_branch: HashSet<Slug>,
}

impl Starter {
    /// Ready to start cards with the factory's current config, or why the
    /// factory can't be used.
    pub fn new(daemon: &Daemon, host: &FactoryHost, secrets: Redactor) -> Result<Self, String> {
        Ok(Self::with(daemon, host, host.loaded()?, secrets))
    }

    /// The same, with the factory's config as `loaded` says.
    pub fn with(
        daemon: &Daemon,
        host: &FactoryHost,
        loaded: Arc<Loaded>,
        secrets: Redactor,
    ) -> Self {
        Self {
            runs_routines: watching::run_here(daemon, &loaded.factory),
            flows: Starting::with(daemon, host, Arc::clone(&loaded)),
            loaded,
            places: host.workplaces(),
            ids: Arc::clone(&daemon.ids),
            you: daemon.me.handle(),
            secrets,
            by: None,
            on_no_branch: held::on_no_branch(host),
        }
    }

    /// A look prepared against another revision of the factory cannot claim work.
    pub(crate) fn uses(&self, loaded: &Arc<Loaded>) -> bool {
        Arc::ptr_eq(&self.loaded, loaded)
    }

    /// Starting cards for the run `by`'s bot, for your request: one it
    /// makes in Ready or moves there, or ones its card's end lets start.
    /// What they start carries that run's chain (ADR 15).
    pub fn for_run(self, by: Run) -> Self {
        Self {
            by: Some(by),
            ..self
        }
    }

    /// Starting cards of a project that `new` makes, before it's there: a
    /// plan says what its cards start, and one yes makes both.
    pub fn with_project(self, new: &NewProject) -> Self {
        Self {
            places: self.places.with(new),
            flows: self.flows.with_project(new),
            ..self
        }
    }

    /// What a card in Ready on `project`'s board, assigned to `bot`, would
    /// start, in words (a workflow, or a run of the bot); or why it can't
    /// start.
    pub fn starts(&self, project: &str, bot: &Slug) -> Result<String, String> {
        self.start_said(None, project, bot)
    }

    /// What `card` would start for `bot` in Ready, in words, as
    /// [`Starter::starts`]: the workflow named on it counts.
    pub fn starts_card(&self, card: &Card, bot: &Slug) -> Result<String, String> {
        self.start_said(card.workflow.as_deref(), &card.project, bot)
    }

    /// The columns of `project`'s board.
    pub fn columns(&self, project: &str) -> &Columns {
        self.places.columns(project)
    }

    /// The routines that `by` moving `card` to `column` sets off, each
    /// once, with what it starts: by the move, and by what it `starts` now,
    /// since Forge moves a card it starts to In progress.
    pub fn sets_off(
        &self,
        conn: &Connection,
        card: &Card,
        column: &BoardColumn,
        by: Who,
        starts: &[StartAsk],
    ) -> Result<Vec<SetsOff>, StoreError> {
        if !self.runs_routines {
            return Ok(Vec::new());
        }
        let factory = &self.loaded.factory;
        let moved = Coming {
            project: &card.project,
            card: Some(card.number),
            from: Some(card.spot().acts_as()),
            to: column,
            by,
            workflow_of: routines::workflow_of(conn, self.by.as_ref())?,
        };
        let mut all = watching::set_off(conn, factory, moved)?;
        for start in starts.iter().filter(|s| s.after.is_empty()) {
            all.extend(self.set_off_at_work(conn, &card.project, Some(start.card))?);
        }
        Ok(each_once(&all))
    }

    /// The routines that a new card of `project` sets off, each once, with
    /// what it starts: made by `by`, and as Forge starts it, if it `then`
    /// starts.
    pub fn sets_off_new(
        &self,
        conn: &Connection,
        project: &str,
        by: Who,
        then: Then,
    ) -> Result<Vec<SetsOff>, StoreError> {
        if !self.runs_routines {
            return Ok(Vec::new());
        }
        let mut all = Vec::new();
        if let Some(to) = self.columns(project).first(then.column()) {
            let made = Coming {
                project,
                card: None,
                from: None,
                to,
                by,
                workflow_of: None,
            };
            all = watching::set_off(conn, &self.loaded.factory, made)?;
        }
        if then == Then::Starts {
            all.extend(self.set_off_at_work(conn, project, None)?);
        }
        Ok(each_once(&all))
    }

    /// The routines that Forge sets off as it moves a card it starts to In
    /// progress; `card` is none for one that's to be made.
    fn set_off_at_work(
        &self,
        conn: &Connection,
        project: &str,
        card: Option<i64>,
    ) -> Result<Vec<&Routine>, StoreError> {
        let Some(to) = self.columns(project).first(Column::InProgress) else {
            return Ok(Vec::new());
        };
        let moved = Coming {
            project,
            card,
            from: Some(Column::Ready),
            to,
            by: Who::Forge,
            workflow_of: None,
        };
        watching::set_off(conn, &self.loaded.factory, moved)
    }

    /// The factory's bot with this id, if there is one.
    pub fn bot(&self, id: &str) -> Option<Slug> {
        let bots = &self.loaded.factory.bots;
        bots.get_key_value(id).map(|(id, _)| id.clone())
    }

    fn start_said(&self, named: Option<&str>, project: &str, bot: &Slug) -> Result<String, String> {
        let (_, place) = self.place(project, bot)?;
        Ok(match self.workflow(named, &place)? {
            Some(workflow) => format!("workflow `{workflow}`"),
            None => format!("a run of {bot}"),
        })
    }

    /// In the transaction of a change to a card (`before` as it was, `None`
    /// for a new card): start the cards the change starts. Returns their
    /// runs, for [`drive`] once the transaction is in.
    ///
    /// A card that would start but can't (its bot left the factory, or its
    /// project's folder isn't linked here) says why: the change is refused
    /// if it's the card changed, else (released by a card it waited for)
    /// it stays in Ready and its project's chat is told. One that only waits
    /// for your checkout to be on a branch stays there and starts then
    /// ([`held`]).
    pub fn after(
        &self,
        tx: &mut Tx<'_>,
        before: Option<&Card>,
        after: &Card,
    ) -> Result<Vec<Run>, StoreError> {
        let mut started = Vec::new();
        for (card, bot) in cards::starting(tx.conn(), before, after)? {
            if let Some(at) = self.held_by(tx.conn(), &card)? {
                // What a bot starts is in its run's chain (ADR 15), which a
                // later start wouldn't be.
                if self.by.is_some() {
                    return Err(StoreError::Conflict(format!(
                        "card #{} can't start: {at} is on no branch",
                        card.number
                    )));
                }
                self.hold(tx, &card, &at)?;
                continue;
            }
            match self.start(tx, &card, &bot, Why::Ready)? {
                Ok(Work::Run(run)) => started.push(run),
                Ok(Work::Workflow(_)) => {}
                Err(why) if card.number == after.number => {
                    return Err(StoreError::Conflict(format!(
                        "card #{} can't start: {why}",
                        card.number
                    )));
                }
                Err(why) => self.cant_start(tx, &card, &why)?,
            }
        }
        Ok(started)
    }

    /// Tell the chat of `card`'s project that it stays in Ready, and `why`.
    fn cant_start(&self, tx: &mut Tx<'_>, card: &Card, why: &str) -> Result<(), StoreError> {
        let number = card.number;
        let text = format!(
            "card #{number} is ready but can't start: {why}; then move it into Ready again."
        );
        let id = self.ids.new_uuid().to_string();
        let chat = Place::Project(&card.project).to_string();
        post_notice(tx, &id, &chat, &text, None)?;
        tracing::warn!(card = number, %why, "a ready card can't start");
        Ok(())
    }
}

/// Each of `routines` once, with what it starts.
fn each_once(routines: &[&Routine]) -> Vec<SetsOff> {
    let mut said: Vec<SetsOff> = Vec::new();
    for a in routines {
        if said.iter().all(|s| s.routine != a.name) {
            said.push(SetsOff {
                routine: a.name.clone(),
                starts: a.action.words(),
            });
        }
    }
    said
}

/// Drive the runs a change started, now that it's stored, and the
/// workflow runs: a look goes on with any it started.
pub fn drive(daemon: &Arc<Daemon>, host: &Arc<FactoryHost>, started: Vec<Run>) {
    for run in started {
        runs::spawn(Arc::clone(daemon), Arc::clone(host), run);
    }
    daemon.workflows.notify_one();
}
