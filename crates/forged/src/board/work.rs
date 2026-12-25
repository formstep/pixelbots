//! A card's work starts one way (spec §10.1, §6.2), whatever starts it: the
//! card came into Ready, you asked its bot for it, or you wrote to its bot
//! while the last run went on. In one transaction the card's workflow starts
//! if it has one, else one run of its bot; or it's said why neither can.
//!
//! What starts talks on the card and has your authorization, never more: only
//! you put a card in Ready (spec §7.5), and only what you wrote asks for
//! work here. A bot's words on a card start nothing and make nothing follow.

use super::Starter;
use crate::context::{self, Place, said};
use crate::host::post_notice;
use crate::local::Project;
use crate::runs::{self, opening::Opening};
use crate::workflows::{Begin, StartError};
use forge_core::Slug;
use forge_core::authz::Authorization;
use forge_core::board::{Column, Who};
use forge_core::chat::{self, Stop, Writer, YOU, answers_on_card, asked, card_refs, stop};
use forge_core::config::Bot;
use forge_core::run::{RunMode, WorkspaceKind};
use forge_core::workflow::{Input, Workflow, Workspace};
use forge_llm::ChatMessage;
use forge_store::cards::{self, Card};
use forge_store::messages::{self, Message};
use forge_store::runs::{NewRun, Run};
use forge_store::workflow_runs::WorkflowRun;
use forge_store::{Connection, StoreError, Tx, approvals};

/// Why a card's work starts.
#[derive(Debug, Clone, Copy)]
pub enum Why<'a> {
    /// It came into Ready.
    Ready,
    /// This message of yours asks its bot.
    Asked(&'a Message),
    /// You wrote this, the newest that its bot hadn't read as the last run
    /// ended.
    Meanwhile(&'a Message),
}

impl<'a> Why<'a> {
    fn message(self) -> Option<&'a Message> {
        match self {
            Self::Ready => None,
            Self::Asked(message) | Self::Meanwhile(message) => Some(message),
        }
    }
}

/// What works on a card now.
#[derive(Debug)]
pub enum Work {
    /// To drive once the transaction is in ([`super::drive`]).
    Run(Run),
    Workflow(WorkflowRun),
}

impl Work {
    /// The run to drive, if it's one; a workflow run's are its look's to
    /// start.
    pub fn run(self) -> Option<Run> {
        match self {
            Self::Run(run) => Some(run),
            Self::Workflow(_) => None,
        }
    }
}

/// Why a message of yours to a card's own bot starts no work on the card.
#[derive(Debug, PartialEq, Eq)]
pub enum Held {
    /// Something works on it, and the message waits there until that ends.
    Going(String),
    /// It can't be worked now.
    Cannot(String),
}

/// What ended by itself on a card, with its work done.
#[derive(Debug, Clone, Copy)]
pub enum Ended<'a> {
    Run(&'a Run),
    Workflow(&'a WorkflowRun),
}

impl Starter {
    /// What a message of yours to `bot`, `card`'s own, would start now: the
    /// workflow, or a run of the bot if there's none; or why nothing.
    pub fn would(
        &self,
        conn: &Connection,
        card: &Card,
        bot: &Slug,
    ) -> Result<Result<Option<Slug>, Held>, StoreError> {
        if let Some(why) = cards::going(conn, card)? {
            return Ok(Err(Held::Going(why)));
        }
        if let Some(why) = cards::not_workable(conn, card)? {
            return Ok(Err(Held::Cannot(why)));
        }
        let (named, on) = (card.workflow.as_deref(), card.project.as_deref());
        let placed = self.place(on, bot);
        let workflow = placed.and_then(|_| self.workflow(named, on));
        Ok(workflow.map(Option::<&Slug>::cloned).map_err(Held::Cannot))
    }

    /// Start work on card `number` as your `message` to `bot` asks. `None`
    /// if it isn't that bot's card, as it is in the transaction.
    pub fn ask(
        &self,
        tx: &mut Tx<'_>,
        number: i64,
        bot: &str,
        message: &Message,
    ) -> Result<Option<Result<Work, Held>>, StoreError> {
        let card = cards::get(tx.conn(), number)?;
        let Some((card, bot)) = card.as_ref().and_then(|c| Some((c, own_bot(c, bot)?))) else {
            return Ok(None);
        };
        if let Err(held) = self.would(tx.conn(), card, bot)? {
            return Ok(Some(Err(held)));
        }
        let started = self.start(tx, card, bot, Why::Asked(message))?;
        Ok(Some(started.map_err(Held::Cannot)))
    }

    /// What `ended` on card `number` did its work: start what follows, or
    /// ask you whether the card is done if nothing does. It's in the
    /// transaction that ends it, so nothing you write falls between the two,
    /// and nothing follows or is asked twice. Returns what follows, to
    /// drive.
    pub fn after_work(
        &self,
        tx: &mut Tx<'_>,
        number: i64,
        ended: Ended<'_>,
    ) -> Result<Option<Work>, StoreError> {
        let Some(card) = cards::get(tx.conn(), number)? else {
            return Ok(None);
        };
        let follows = self.follow(tx, &card, ended)?;
        if follows.is_none() {
            self.ask_done(tx, &card, ended)?;
        }
        Ok(follows)
    }

    /// Start what follows `ended` on `card`, if you wrote its bot something
    /// that hadn't been read by then, however much.
    fn follow(
        &self,
        tx: &mut Tx<'_>,
        card: &Card,
        ended: Ended<'_>,
    ) -> Result<Option<Work>, StoreError> {
        let Some(bot) = card.assignee.as_ref().and_then(Who::bot) else {
            return Ok(None);
        };
        let Some(message) = self.unread(tx.conn(), card, bot, ended)? else {
            return Ok(None);
        };
        let started = match self.would(tx.conn(), card, bot)? {
            Ok(_) => self.start(tx, card, bot, Why::Meanwhile(&message))?,
            // What goes on began after it was written, and has read it.
            Err(Held::Going(_)) => return Ok(None),
            Err(Held::Cannot(why)) => Err(why),
        };
        if let Err(why) = &started {
            let number = card.number;
            let text = format!("what you wrote on card #{number} waits there: {why}.");
            self.tell(tx, number, &text, None)?;
        }
        Ok(started.ok())
    }

    /// The newest message of yours to `bot`, `card`'s own, that what
    /// `ended` hadn't read. A stop takes back what stands before it.
    fn unread(
        &self,
        conn: &Connection,
        card: &Card,
        bot: &Slug,
        ended: Ended<'_>,
    ) -> Result<Option<Message>, StoreError> {
        let factory = &self.loaded.factory;
        let place = place_of(card.number);
        let is_you = |name: &str| {
            name == YOU
                || self
                    .you
                    .as_ref()
                    .is_some_and(|handle| handle.as_str() == name)
        };
        let by = Writer::YouOnCard(
            answers_on_card(factory, card.column, card.assignee.as_ref()).map(Slug::as_str),
        );
        let ours = |bots: &[String]| bots.iter().any(|b| b == bot.as_str());
        let mut unread = None;
        for message in messages::yours_since(conn, card.number, &read_from(conn, bot, ended)?)? {
            let stopped = match stop(factory, &place, &message.text, is_you) {
                Some(Stop::Everyone) => true,
                Some(Stop::Bots(bots)) => ours(&bots),
                None => false,
            };
            if stopped {
                unread = None;
            } else if ours(&asked(factory, &message.text, by, is_you).bots) {
                unread = Some(message);
            }
        }
        Ok(unread)
    }

    /// Start `card`'s workflow, or one run of `bot`, and move the card to In
    /// progress; or why it can't start. Forge says so on the card.
    pub fn start(
        &self,
        tx: &mut Tx<'_>,
        card: &Card,
        bot: &Slug,
        why: Why<'_>,
    ) -> Result<Result<Work, String>, StoreError> {
        let (named, on) = (card.workflow.as_deref(), card.project.as_deref());
        let placed = self
            .place(on, bot)
            .and_then(|placed| Ok((placed, self.workflow(named, on)?)));
        let work = match placed {
            Err(why) => return Ok(Err(why)),
            Ok(((_, project), Some(workflow))) => match self.flow(tx, card, project, workflow)? {
                Ok(run) => Work::Workflow(run),
                Err(why) => return Ok(Err(why)),
            },
            Ok(((bot, project), None)) => Work::Run(self.run(tx, card, bot, project, why)?),
        };
        let number = card.number;
        let (what, who, run) = match &work {
            Work::Run(run) => (
                cards::Started::Run {
                    number: run.number,
                    bot,
                },
                format!("{bot} works on it as run #{}", run.number),
                Some(run.id.as_str()),
            ),
            Work::Workflow(run) => (
                cards::Started::Workflow {
                    number: run.number,
                    workflow: &run.workflow,
                },
                format!(
                    "workflow `{}` works on it as workflow run #{}",
                    run.workflow, run.number
                ),
                None,
            ),
        };
        if why.message().is_some() {
            approvals::not_done(tx, number)?;
        }
        cards::started(tx, card, self.columns(on), what)?;
        let because = match why {
            Why::Ready => format!("card #{number} came into {}", self.ready_name(card)),
            Why::Asked(_) => format!("you asked for card #{number}"),
            Why::Meanwhile(_) => format!("you wrote on card #{number} meanwhile"),
        };
        self.tell(tx, number, &format!("{because}: {who}."), run)?;
        tracing::info!(card = number, "a card started: {who}");
        Ok(Ok(work))
    }

    /// Say `text` on card `number`, about `run` if it's about one.
    fn tell(
        &self,
        tx: &mut Tx<'_>,
        number: i64,
        text: &str,
        run: Option<&str>,
    ) -> Result<(), StoreError> {
        let id = self.ids.new_uuid().to_string();
        post_notice(tx, &id, &place_of(number), text, run)
    }

    /// The workflow a card starts, if it starts one: the one `named` on it,
    /// else the one for cards that fits its board (`project`); or why it
    /// can't start.
    pub(super) fn workflow(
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
        let fits = |w: &&Workflow| project.is_some() || w.workspace != Workspace::Branch;
        let mut for_cards = all.values().filter(|w| w.input == Input::Card).filter(fits);
        match (for_cards.next(), for_cards.next()) {
            (None, _) => Ok(None),
            (Some(only), None) => Ok(Some(&only.id)),
            (Some(_), Some(_)) => Err(
                "the factory has more than one workflow for cards; name one with /workflow".into(),
            ),
        }
    }

    /// The bot a card starts and the linked project it works in (`None`
    /// for the factory's own board), or why it can't start here.
    pub(super) fn place(
        &self,
        project: Option<&str>,
        bot: &Slug,
    ) -> Result<(&Bot, Option<&Project>), String> {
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

    /// What `card`'s board calls the column that acts as Ready.
    fn ready_name(&self, card: &Card) -> &str {
        let ready = self.columns(card.project.as_deref()).first(Column::Ready);
        ready.map_or(Column::Ready.name(), |column| &column.name)
    }

    /// A run of `workflow` on `card`, or why it can't start.
    fn flow(
        &self,
        tx: &mut Tx<'_>,
        card: &Card,
        project: Option<&Project>,
        workflow: &Slug,
    ) -> Result<Result<WorkflowRun, String>, StoreError> {
        let begin = Begin {
            workflow: workflow.clone(),
            project: project.map(|p| p.id.clone()),
            commit: None,
            channel: place_of(card.number),
            card: Some(card.number),
            authorization: Authorization::YouConfirmed,
            // A bot's card for your request: in that run's chain.
            chain: self.by.as_ref().map(|r| (r.root_id.clone(), r.depth + 1)),
            told: None,
            pull_request: None,
        };
        match self.flows.begin(tx, &begin) {
            Ok(run) => Ok(Ok(run)),
            Err(StartError::Refused(why)) => Ok(Err(why)),
            Err(StartError::Store(e)) => Err(e),
        }
    }

    /// One run of `bot` with `card` as its task, in your checkout of the
    /// card's project.
    fn run(
        &self,
        tx: &mut Tx<'_>,
        card: &Card,
        bot: &Bot,
        project: Option<&Project>,
        why: Why<'_>,
    ) -> Result<Run, StoreError> {
        let factory = &self.loaded.factory;
        let id = bot.config.bot.id.as_str();
        let project_id = project.map(|p| p.id.as_str());
        let workspace = if project.is_some() {
            WorkspaceKind::Checkout
        } else {
            WorkspaceKind::None
        };
        let mode = RunMode::Interactive;
        let opening = self.opening(tx.conn(), card, bot, (workspace, project_id), why)?;
        let (budget, budget_tokens) = runs::budgets_for(factory, id);
        let new = NewRun {
            id: &self.ids.new_uuid().to_string(),
            bot: id,
            channel: &place_of(card.number),
            authorization: Authorization::YouConfirmed,
            mode,
            workspace,
            // A bot's card for your request: in that run's chain.
            parent: self.by.as_ref(),
            trigger_message: why.message().map(|m| m.id.as_str()),
            config_snapshot: &self.loaded.snapshot,
            budget_tokens,
            budget: budget.as_ref(),
            project: project_id,
            workspace_path: project.and_then(|p| p.path.to_str()),
            card: Some(card.number),
            routine: None,
            at_commit: None,
            workflow: None,
        };
        let run = runs::queue(tx, new, opening.messages())?;
        opening.opened(tx, &run.id, run.number)?;
        Ok(run)
    }

    /// What a card's own run starts from: the card as it is now, what was
    /// said on it, and the other cards that the message starting it names.
    fn opening(
        &self,
        conn: &Connection,
        card: &Card,
        bot: &Bot,
        (workspace, project): (WorkspaceKind, Option<&str>),
        why: Why<'_>,
    ) -> Result<Opening, StoreError> {
        let factory = &self.loaded.factory;
        let you = self.you.as_ref().map(Slug::as_str);
        let seed = context::seed(factory, bot, None, &[], Place::of(workspace, project), you);
        let asked = why.message();
        // Its memories are found for the card and what you ask of it.
        let mut request = format!("{}\n{}", card.title, card.description);
        if let Some(message) = asked {
            request.push('\n');
            request.push_str(&message.text);
        }
        let (id, mode) = (bot.config.bot.id.as_str(), RunMode::Interactive);
        let mut opening = Opening::new(conn, seed, id, &request, mode, &self.secrets)?;
        let authors = cards::authors(conn, card.number)?;
        let said = said::on_card(conn, card.number, None, asked.map(|m| m.id.as_str()))?;
        let task = context::card_task(card, &authors, &said.text);
        opening.push(ChatMessage::user(task));
        opening.read(runs::trust::of_cards([card]));
        opening.read(said.sources);
        let named = asked.map_or_else(Vec::new, |m| card_refs(&m.text));
        let others = named.into_iter().filter(|n| *n != card.number);
        let others = context::cards_about(conn, others)?;
        if let Some(text) = context::cards_given(&others, None, |p| self.columns(p)) {
            opening.push(ChatMessage::user(text));
            opening.read(runs::trust::of_cards(others.iter().map(|(card, _)| card)));
        }
        Ok(opening)
    }
}

/// `bot` as the bot of `card`, if it is.
pub fn own_bot<'c>(card: &'c Card, bot: &str) -> Option<&'c Slug> {
    let own = card.assignee.as_ref().and_then(Who::bot);
    own.filter(|own| own.as_str() == bot)
}

/// Where card `number`'s work talks: on the card.
fn place_of(number: i64) -> String {
    chat::Place::Card(number).to_string()
}

/// What `bot` had read of its card as `ended` ended: what stood there when
/// that run was made, as the event log's subject for it. Of a workflow run
/// it's the last step that `bot` did, or, if it did none, the last there is.
fn read_from(conn: &Connection, bot: &Slug, ended: Ended<'_>) -> Result<String, StoreError> {
    let workflow = match ended {
        Ended::Run(run) => return Ok(format!("run:{}", run.number)),
        Ended::Workflow(workflow) => workflow,
    };
    let mut steps = match workflow.card {
        Some(card) => forge_store::runs::of_card(conn, card)?,
        None => Vec::new(),
    };
    steps.retain(|run| run.workflow_run.as_ref() == Some(&workflow.id));
    let its_own = steps.iter().rfind(|run| run.bot == bot.as_str());
    Ok(match its_own.or(steps.last()) {
        Some(run) => format!("run:{}", run.number),
        None => format!("workflow:{}", workflow.number),
    })
}
