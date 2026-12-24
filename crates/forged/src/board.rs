//! What the board does by itself (spec §10.1, §9.3): a card that comes
//! into Ready starts its workflow, or its bot.
//!
//! A change to a card and what it starts are one transaction: the store
//! decides which cards start ([`cards::starting`]), and their runs are
//! queued and the cards moved to In progress before it commits. So a card
//! starts once however its moves race, and never beside a run it started
//! that is still going. The runs are driven after the commit.
//!
//! When a run ends, its card stays where it is and shows how the run
//! ended; only a workflow moves cards on.
//!
//! Which workflow: the one you named on the card (`/workflow`), else the
//! factory's one workflow whose `input` is `card` and that can work where
//! the card is (one in a branch needs the card's project); with none, one
//! run of its bot. The spec says only "the workflow for its assigned bot"
//! (§9.3), so this is a choice, under "Needs you" in PROGRESS.md.

use crate::automations;
use crate::automations::watching::{self, Coming};
use crate::context::{self, Place};
use crate::daemon::Daemon;
use crate::host::{FactoryHost, Loaded, post_notice};
use crate::local::Project;
use crate::runs::{self, opening::Opening};
use crate::workflows::{Begin, StartError, Starting};
use forge_core::approval::{SetsOff, StartAsk};
use forge_core::authz::Authorization;
use forge_core::board::columns::{BoardColumn, Columns};
use forge_core::board::{Column, Who};
use forge_core::chat::bot_chat;
use forge_core::config::Bot;
use forge_core::redact::Redactor;
use forge_core::run::{RunMode, WorkspaceKind};
use forge_core::workflow::Input;
use forge_core::{IdGen, Slug};
use forge_llm::ChatMessage;
use forge_store::cards::{self, Card};
use forge_store::runs::{NewRun, Run};
use forge_store::{Connection, StoreError, Tx};
use std::sync::Arc;

/// `#all`, which always exists: where a ready card that can't start says
/// why, when no change of yours to it could be refused.
const ALL: &str = "all";

/// What starting a card needs from outside the store: the factory's
/// config, the projects linked on this Mac, and ids. Taken before the
/// transaction and moved into it.
#[derive(Debug)]
pub struct Starter {
    loaded: Arc<Loaded>,
    projects: Vec<Project>,
    ids: Arc<dyn IdGen>,
    /// Your handle, for the bots' prompts.
    you: Option<Slug>,
    /// What to remove from the memories a run starts with.
    secrets: Redactor,
    /// What starts a card's workflow.
    flows: Starting,
    /// Whether this Mac runs the factory's automations.
    runs_automations: bool,
    /// The run whose bot starts the cards, for your request (ADR 15):
    /// what they start is in its chain, one deeper.
    by: Option<Run>,
}

impl Starter {
    /// Ready to start cards with the factory's current config, or why the
    /// factory can't be used.
    pub fn new(daemon: &Daemon, host: &FactoryHost, secrets: Redactor) -> Result<Self, String> {
        let loaded = host.loaded()?;
        Ok(Self {
            runs_automations: watching::run_here(daemon, &loaded.factory),
            loaded,
            projects: host.local.projects(),
            ids: Arc::clone(&daemon.ids),
            you: daemon.me.handle(),
            secrets,
            flows: Starting::of(daemon, host)?,
            by: None,
        })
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

    /// What a card in Ready on `project`'s board (the factory's own when
    /// `None`), assigned to `bot`, would start, in words (a workflow, or a
    /// run of the bot); or why it can't start.
    pub fn starts(&self, project: Option<&str>, bot: &Slug) -> Result<String, String> {
        self.start_said(None, project, bot)
    }

    /// What `card` would start for `bot` in Ready, in words, as
    /// [`Starter::starts`]: the workflow named on it counts.
    pub fn starts_card(&self, card: &Card, bot: &Slug) -> Result<String, String> {
        self.start_said(card.workflow.as_deref(), card.project.as_deref(), bot)
    }

    /// The columns of `project`'s board, or of the factory's own if none.
    pub fn columns(&self, project: Option<&str>) -> &Columns {
        self.loaded.factory.columns(project)
    }

    /// The automations that `by` moving `card` to `column` sets off, each
    /// once, with what it starts: by the move, and by what it `starts` now,
    /// since Forge moves a card it starts to In progress.
    pub fn sets_off(
        &self,
        conn: &Connection,
        card: &Card,
        column: &BoardColumn,
        by: &Slug,
        starts: &[StartAsk],
    ) -> Result<Vec<SetsOff>, StoreError> {
        if !self.runs_automations {
            return Ok(Vec::new());
        }
        let factory = &self.loaded.factory;
        let moved = Coming {
            card,
            from: card.place().acts_as(),
            to: column,
            by: Who::Bot(by.clone()),
            workflow_of: automations::workflow_of(conn, self.by.as_ref())?,
        };
        let mut all = watching::set_off(conn, factory, moved)?;
        for start in starts.iter().filter(|s| s.after.is_empty()) {
            let started = cards::get(conn, start.card)?;
            let project = card.project.as_deref();
            let working = self.columns(project).first(Column::InProgress);
            if let (Some(started), Some(working)) = (started, working) {
                let moved = Coming {
                    card: &started,
                    from: Column::Ready,
                    to: working,
                    by: Who::Forge,
                    workflow_of: None,
                };
                all.extend(watching::set_off(conn, factory, moved)?);
            }
        }
        let mut said: Vec<SetsOff> = Vec::new();
        for a in all {
            if said.iter().all(|s| s.automation != a.name) {
                said.push(SetsOff {
                    automation: a.name.clone(),
                    starts: a.action.words(),
                });
            }
        }
        Ok(said)
    }

    /// The factory's bot with this id, if there is one.
    pub fn bot(&self, id: &str) -> Option<Slug> {
        let bots = &self.loaded.factory.bots;
        bots.get_key_value(id).map(|(id, _)| id.clone())
    }

    fn start_said(
        &self,
        named: Option<&str>,
        project: Option<&str>,
        bot: &Slug,
    ) -> Result<String, String> {
        self.place(project, bot)?;
        Ok(match self.workflow(named, project)? {
            Some(workflow) => format!("workflow `{workflow}`"),
            None => format!("a run of {bot}"),
        })
    }

    /// In the transaction of a change to a card (`before` as it was, `None`
    /// for a new card): start the cards the change starts. Returns their
    /// runs, for [`drive`] once the transaction is in.
    ///
    /// A card that would start but can't (its bot left the factory, or its
    /// project isn't linked on this Mac) says why: the change is refused
    /// if it's the card changed, else (released by a card it waited for)
    /// it stays in Ready and `#all` is told.
    pub fn after(
        &self,
        tx: &mut Tx<'_>,
        before: Option<&Card>,
        after: &Card,
    ) -> Result<Vec<Run>, StoreError> {
        let mut started = Vec::new();
        for (card, bot) in cards::starting(tx.conn(), before, after)? {
            let (named, project) = (card.workflow.as_deref(), card.project.as_deref());
            let placed = self
                .place(project, &bot)
                .and_then(|p| Ok((p, self.workflow(named, project)?)));
            let worked = match placed {
                Ok(((bot, project), None)) => {
                    started.push(self.work(tx, &card, bot, project)?);
                    Ok(())
                }
                Ok(((_, project), Some(workflow))) => self.flow(tx, &card, project, workflow)?,
                Err(why) => Err(why),
            };
            match worked {
                Ok(()) => {}
                Err(why) if card.number == after.number => {
                    return Err(StoreError::Conflict(format!(
                        "card #{} can't start: {why}",
                        card.number
                    )));
                }
                Err(why) => {
                    let text = format!(
                        "card #{} is ready but can't start: {why}; then move it into Ready again.",
                        card.number
                    );
                    let id = self.ids.new_uuid().to_string();
                    post_notice(tx, &id, ALL, &text, None)?;
                    tracing::warn!(card = card.number, %why, "a ready card can't start");
                }
            }
        }
        Ok(started)
    }

    /// The workflow a card in Ready starts, if it starts one: the one
    /// `named` on it, else the one for cards that fits its board
    /// (`project`); or why it can't start.
    fn workflow(
        &self,
        named: Option<&str>,
        project: Option<&str>,
    ) -> Result<Option<&Slug>, String> {
        let all = &self.loaded.factory.workflows;
        if let Some(named) = named {
            let found = all.keys().find(|id| id.as_str() == named);
            return found.map(Some).ok_or_else(|| {
                format!("its workflow `{named}` isn't in workflows/; name another with /workflow")
            });
        }
        // One that works in a branch needs the card's project: a card on
        // the factory's own board starts its bot instead.
        let fits = |w: &&forge_core::workflow::Workflow| {
            project.is_some() || w.workspace != forge_core::workflow::Workspace::Branch
        };
        let mut for_cards = all.values().filter(|w| w.input == Input::Card).filter(fits);
        match (for_cards.next(), for_cards.next()) {
            (None, _) => Ok(None),
            (Some(only), None) => Ok(Some(&only.id)),
            (Some(_), Some(_)) => Err(
                "the factory has more than one workflow for cards; name one with /workflow".into(),
            ),
        }
    }

    /// Start `workflow` on a card in Ready, which moves to In progress; or
    /// why it can't start.
    fn flow(
        &self,
        tx: &mut Tx<'_>,
        card: &Card,
        project: Option<&Project>,
        workflow: &Slug,
    ) -> Result<Result<(), String>, StoreError> {
        let begin = Begin {
            workflow: workflow.clone(),
            project: project.map(|p| p.id.clone()),
            commit: None,
            channel: ALL.into(),
            card: Some(card.number),
            // Only you put a card in Ready (spec §7.5), or a bot for your
            // own request, in whose chain it is.
            authorization: Authorization::YouConfirmed,
            chain: self.by.as_ref().map(|r| (r.root_id.clone(), r.depth + 1)),
            told: None,
            pull_request: None,
        };
        let run = match self.flows.begin(tx, &begin) {
            Ok(run) => run,
            Err(StartError::Refused(why)) => return Ok(Err(why)),
            Err(StartError::Store(e)) => return Err(e),
        };
        let what = cards::Started::Workflow {
            number: run.number,
            workflow: workflow.as_str(),
        };
        cards::started(tx, card, self.columns(card.project.as_deref()), what)?;
        let text = format!(
            "card #{} came into {}: workflow `{workflow}` works on it as workflow run #{}.",
            card.number,
            self.ready_name(card),
            run.number
        );
        let id = self.ids.new_uuid().to_string();
        post_notice(tx, &id, ALL, &text, None)?;
        tracing::info!(card = card.number, workflow_run = run.number, %workflow, "a card started its workflow");
        Ok(Ok(()))
    }

    /// What `card`'s board calls the column that acts as Ready.
    fn ready_name(&self, card: &Card) -> &str {
        let ready = self.columns(card.project.as_deref()).first(Column::Ready);
        ready.map_or(Column::Ready.name(), |column| &column.name)
    }

    /// The bot a card starts and the linked project it works in (`None`
    /// for the factory's own board), or why it can't start here.
    fn place(&self, project: Option<&str>, bot: &Slug) -> Result<(&Bot, Option<&Project>), String> {
        let Some(found) = self.loaded.factory.bots.get(bot.as_str()) else {
            return Err(format!(
                "its bot `{bot}` isn't in the factory; assign another"
            ));
        };
        let Some(id) = project else {
            return Ok((found, None));
        };
        match self.projects.iter().find(|linked| linked.id.as_str() == id) {
            Some(project) => Ok((found, Some(project))),
            None => Err(format!(
                "it's on `{id}`, which isn't linked on this Mac; link it with `forge project \
                 link {id} <folder>`"
            )),
        }
    }

    /// Start a card in Ready that has no workflow: one run of its bot with
    /// the card as its task, in your checkout of the card's project, under
    /// your authorization: only you put a card in Ready (spec §7.5,
    /// [`forge_core::board::check_change`]).
    fn work(
        &self,
        tx: &mut Tx<'_>,
        card: &Card,
        bot: &Bot,
        project: Option<&Project>,
    ) -> Result<Run, StoreError> {
        let factory = &self.loaded.factory;
        let id = bot.config.bot.id.as_str();
        let you = self.you.as_ref().map(Slug::as_str);
        let named = project.map(|p| p.id.as_str());
        // Its memories are found for the card.
        let request = format!("{}\n{}", card.title, card.description);
        let workspace = if project.is_some() {
            WorkspaceKind::Checkout
        } else {
            WorkspaceKind::None
        };
        let place = Place::of(workspace, named);
        let seed = context::seed(factory, bot, None, &[], place, you);
        let mode = RunMode::Interactive;
        let mut opening = Opening::new(tx.conn(), seed, id, &request, mode, &self.secrets)?;
        let authors = cards::authors(tx.conn(), card.number)?;
        opening.push(ChatMessage::user(context::card_task(card, &authors)));
        opening.read(runs::trust::of_cards([card]));
        let (budget, budget_tokens) = runs::budgets_for(factory, id);
        let run_id = self.ids.new_uuid().to_string();
        let notice_id = self.ids.new_uuid().to_string();
        let channel = bot_chat(id);
        let new = NewRun {
            id: &run_id,
            bot: id,
            channel: &channel,
            authorization: Authorization::YouConfirmed,
            mode,
            workspace,
            // A bot's card for your request: in that run's chain.
            parent: self.by.as_ref(),
            trigger_message: None,
            config_snapshot: &self.loaded.snapshot,
            budget_tokens,
            budget: budget.as_ref(),
            project: project.map(|p| p.id.as_str()),
            workspace_path: project.and_then(|p| p.path.to_str()),
            card: Some(card.number),
            automation: None,
            at_commit: None,
            workflow: None,
        };
        let run = runs::queue(tx, new, opening.messages())?;
        opening.opened(tx, &run.id, run.number)?;
        let what = cards::Started::Run {
            number: run.number,
            bot: &bot.config.bot.id,
        };
        cards::started(tx, card, self.columns(card.project.as_deref()), what)?;
        let text = format!(
            "card #{} came into {}: {id} works on it as run #{}.",
            card.number,
            self.ready_name(card),
            run.number
        );
        post_notice(tx, &notice_id, &channel, &text, Some(&run.id))?;
        tracing::info!(
            card = card.number,
            run = run.number,
            bot = id,
            "a card started its bot"
        );
        Ok(run)
    }
}

/// Drive the runs a change started, now that it's stored, and the
/// workflow runs: a look goes on with any it started.
pub fn drive(daemon: &Arc<Daemon>, host: &Arc<FactoryHost>, started: Vec<Run>) {
    for run in started {
        runs::spawn(Arc::clone(daemon), Arc::clone(host), run);
    }
    daemon.workflows.notify_one();
}
