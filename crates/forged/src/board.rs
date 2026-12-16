//! What the board does by itself (spec §10.1, §9.3): a card that comes
//! into Ready starts its bot.
//!
//! A change to a card and what it starts are one transaction: the store
//! decides which cards start ([`cards::starting`]), and their runs are
//! queued and the cards moved to In progress before it commits. So a card
//! starts once however its moves race, and never beside a run it started
//! that is still going. The runs are driven after the commit.
//!
//! When a run ends, its card stays where it is and shows how the run
//! ended; the spec moves cards on only through workflows (M5).

use crate::context;
use crate::daemon::Daemon;
use crate::host::{FactoryHost, Loaded, post_notice};
use crate::local::Project;
use crate::runs;
use forge_core::authz::Authorization;
use forge_core::chat::bot_chat;
use forge_core::config::Bot;
use forge_core::redact::Redactor;
use forge_core::run::{RunMode, WorkspaceKind};
use forge_core::{IdGen, Slug};
use forge_llm::ChatMessage;
use forge_store::cards::{self, Card};
use forge_store::memories;
use forge_store::runs::{NewRun, Run};
use forge_store::{StoreError, Tx};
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
}

impl Starter {
    /// Ready to start cards with the factory's current config, or why the
    /// factory can't be used.
    pub fn new(daemon: &Daemon, host: &FactoryHost, secrets: Redactor) -> Result<Self, String> {
        Ok(Self {
            loaded: host.loaded()?,
            projects: host.local.projects(),
            ids: Arc::clone(&daemon.ids),
            you: daemon.me.handle(),
            secrets,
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
            match self.place(&card, &bot) {
                Ok((bot, project)) => started.push(self.work(tx, &card, bot, project)?),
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

    /// The bot a card starts and the linked project it works in (`None`
    /// for the factory's own board), or why it can't start here.
    fn place(&self, card: &Card, bot: &Slug) -> Result<(&Bot, Option<&Project>), String> {
        let Some(found) = self.loaded.factory.bots.get(bot.as_str()) else {
            return Err(format!(
                "its bot `{bot}` isn't in the factory; assign another"
            ));
        };
        let Some(id) = card.project.as_deref() else {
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

    /// What a card in Ready starts: the one place M5 changes. Spec §9.3
    /// says a card in Ready starts the workflow for its assigned bot, in a
    /// worktree; workflows arrive with M5 and go here. Until then it's one
    /// run of the assigned bot with the card as its task, in your checkout
    /// of the card's project, under your authorization: only you put a
    /// card in Ready (spec §7.5, [`forge_core::board::check_change`]).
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
        let mut seed = context::seed(factory, bot, None, &[], named, you);
        // The bot's memories found for the card (§5.2), after its
        // instructions.
        let request = format!("{}\n{}", card.title, card.description);
        let found = memories::search(tx.conn(), id, &request, None, context::MEMORY_LIMIT)?;
        let recalled = context::recalled(&found, &self.secrets);
        if let Some(r) = &recalled {
            seed.push(ChatMessage::user(r.text.clone()));
        }
        let authors = cards::authors(tx.conn(), card.number)?;
        seed.push(ChatMessage::user(context::card_task(card, &authors)));
        let (budget, budget_tokens) = runs::budgets_for(factory, id);
        let run_id = self.ids.new_uuid().to_string();
        let notice_id = self.ids.new_uuid().to_string();
        let channel = bot_chat(id);
        let new = NewRun {
            id: &run_id,
            bot: id,
            channel: &channel,
            authorization: Authorization::YouConfirmed,
            mode: RunMode::Interactive,
            workspace: if project.is_some() {
                WorkspaceKind::Checkout
            } else {
                WorkspaceKind::None
            },
            parent: None,
            trigger_message: None,
            config_snapshot: &self.loaded.snapshot,
            budget_tokens,
            budget: budget.as_ref(),
            project: project.map(|p| p.id.as_str()),
            workspace_path: project.and_then(|p| p.path.to_str()),
            card: Some(card.number),
        };
        let run = runs::queue(tx, new, &seed)?;
        if let Some(r) = &recalled {
            runs::remembered(tx, &run.id, r)?;
        }
        cards::started(tx, card, run.number, &bot.config.bot.id)?;
        let text = format!(
            "card #{} came into Ready: {id} works on it as run #{}.",
            card.number, run.number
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

/// Drive the runs a change started, now that it's stored.
pub fn drive(daemon: &Arc<Daemon>, host: &Arc<FactoryHost>, started: Vec<Run>) {
    for run in started {
        runs::spawn(Arc::clone(daemon), Arc::clone(host), run);
    }
}
