//! A card's work starts one way (spec §10.1, §6.2), whatever starts it: the
//! card came into Ready, you asked its bot for it, or you wrote to its bot
//! while the last run went on. In one transaction the card's workflow starts
//! if it has one, else one run of its bot; or it's said why neither can.
//!
//! What starts talks on the card and has your authorization, never more: only
//! you put a card in Ready (spec §7.5). A backlog pick is an automated
//! run under its routine's standing policy. Bot text starts neither.

use super::Starter;
use crate::context::{self, said};
use crate::host::post_notice;
use crate::runs;
use crate::runs::opening::{Basis, Opening};
use crate::workflows::{Begin, StartError};
use crate::workplaces::Workplace;
use forge_core::Slug;
use forge_core::authz::Authorization;
use forge_core::board::{Column, Who};
use forge_core::caller::Caller;
use forge_core::chat::{self, Stop, Writer, YOU, answers_on_card, asked, card_refs, stop};
use forge_core::config::Bot;
use forge_core::conversation::ChatMessage;
use forge_core::run::RunMode;
use forge_core::workflow::{Input, Workflow, Workspace};
use forge_store::cards::{self, Card};
use forge_store::messages::{self, Message};
use forge_store::runs::{NewRun, Run, StartedBy};
use forge_store::workflow_runs::WorkflowRun;
use forge_store::{Connection, StoreError, Tx, approvals, card_arrivals};

/// Why a card's work starts.
#[derive(Debug, Clone, Copy)]
pub enum Why<'a> {
    /// It came into Ready.
    Ready,
    /// An idle bot's trusted routine picked this card.
    Backlog { routine: &'a str, brief: &'a str },
    /// This message of yours asks its bot, sent from there.
    Asked(&'a Message, Caller),
    /// You wrote this, the newest that its bot hadn't read as the last run
    /// ended.
    Meanwhile(&'a Message),
    /// Its work didn't come in on your yes, which the card says: one run of
    /// its bot mends that, also where a workflow did the work.
    CameBack,
}

impl<'a> Why<'a> {
    fn mode(self) -> RunMode {
        match self {
            Self::Backlog { .. } => RunMode::Automated,
            _ => RunMode::Interactive,
        }
    }

    fn message(self) -> Option<&'a Message> {
        match self {
            Self::Ready | Self::CameBack | Self::Backlog { .. } => None,
            Self::Asked(message, _) | Self::Meanwhile(message) => Some(message),
        }
    }

    /// Where you did what starts it now, if it wasn't Forge.
    fn by(self) -> Caller {
        match self {
            Self::Asked(_, by) => by,
            Self::Ready | Self::Backlog { .. } | Self::Meanwhile(_) | Self::CameBack => Caller::Mac,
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
        let placed = self.place(&card.project, bot);
        let named = card.workflow.as_deref();
        let workflow = placed.and_then(|(_, place)| self.workflow(named, &place));
        Ok(workflow.map(Option::<&Slug>::cloned).map_err(Held::Cannot))
    }

    /// Start work on card `number` as your `message` to `bot`, sent from
    /// `by`, asks. `None` if it isn't that bot's card, as it is in the
    /// transaction.
    pub fn ask(
        &self,
        tx: &mut Tx<'_>,
        number: i64,
        bot: &str,
        (message, by): (&Message, Caller),
    ) -> Result<Option<Result<Work, Held>>, StoreError> {
        let card = cards::get(tx.conn(), number)?;
        let Some((card, bot)) = card.as_ref().and_then(|c| Some((c, own_bot(c, bot)?))) else {
            return Ok(None);
        };
        if let Err(held) = self.would(tx.conn(), card, bot)? {
            return Ok(Some(Err(held)));
        }
        let started = self.start(tx, card, bot, Why::Asked(message, by))?;
        Ok(Some(started.map_err(Held::Cannot)))
    }

    /// What `ended` on card `number` did its work: start what follows, or
    /// ask you whether the card is done if nothing does and no other bot
    /// works on it. It's in the transaction that ends it, so nothing you
    /// write falls between the two, and nothing follows or is asked twice.
    /// Returns what follows, to drive.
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
            self.ask_once_quiet(tx, number)?;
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
            let stopped = match stop(factory, &message.text, is_you) {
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
        let (config, place) = match self.place(&card.project, bot) {
            Ok(placed) => placed,
            Err(why) => return Ok(Err(why)),
        };
        let workflow = match why {
            Why::CameBack => Ok(None),
            Why::Backlog { .. } => match self.workflow(card.workflow.as_deref(), &place) {
                Ok(Some(_)) => Err("a backlog routine cannot start a workflow".into()),
                other => other,
            },
            Why::Ready | Why::Asked(..) | Why::Meanwhile(_) => {
                card_arrivals::begin_anew(tx, card.number)?;
                self.workflow(card.workflow.as_deref(), &place)
            }
        };
        let work = match workflow {
            Err(why) => return Ok(Err(why)),
            Ok(Some(workflow)) => match self.flow(tx, card, &place, workflow)? {
                Ok(run) => Work::Workflow(run),
                Err(why) => return Ok(Err(why)),
            },
            Ok(None) => Work::Run(self.run(tx, card, config, &place, why)?),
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
            approvals::not_done(tx, number, why.by())?;
        }
        cards::started(tx, card, self.columns(&card.project), what)?;
        let because = match why {
            Why::Backlog { routine, .. } => {
                format!("routine `{routine}` picked card #{number} from Backlog")
            }
            Why::Ready => format!("card #{number} came into {}", self.ready_name(card)),
            Why::Asked(..) => format!("you asked for card #{number}"),
            Why::Meanwhile(_) => format!("you wrote on card #{number} meanwhile"),
            Why::CameBack => format!("card #{number} didn't come in"),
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
    /// else the one for cards that can work where it is, in `place`; or why
    /// it can't start.
    pub(super) fn workflow(
        &self,
        named: Option<&str>,
        place: &Workplace,
    ) -> Result<Option<&Slug>, String> {
        let all = &self.loaded.factory.workflows;
        if let Some(named) = named {
            let found = all.keys().find(|id| id.as_str() == named);
            return found.map(Some).ok_or_else(|| {
                format!(
                    "its workflow `{named}` isn't in workflows/; name another with \
                     `pixelbots card edit --workflow`"
                )
            });
        }
        // One that works in a branch needs a folder: a card of a project
        // without one starts its bot instead.
        let fits = |w: &&Workflow| place.folder.is_some() || w.workspace != Workspace::Branch;
        let mut for_cards = all.values().filter(|w| w.input == Input::Card).filter(fits);
        match (for_cards.next(), for_cards.next()) {
            (None, _) => Ok(None),
            (Some(only), None) => Ok(Some(&only.id)),
            (Some(_), Some(_)) => Err(
                "the factory has more than one workflow for cards; name one with \
                 `pixelbots card edit --workflow`"
                    .into(),
            ),
        }
    }

    /// The bot a card of `project` starts and where it works, or why it
    /// can't start here.
    pub(super) fn place(&self, project: &str, bot: &Slug) -> Result<(&Bot, Workplace), String> {
        let Some(found) = self.loaded.factory.bots.get(bot.as_str()) else {
            return Err(format!(
                "its bot `{bot}` isn't in the factory; assign another"
            ));
        };
        Ok((found, self.places.find(project)?))
    }

    /// What `card`'s board calls the column that acts as Ready.
    fn ready_name(&self, card: &Card) -> &str {
        let ready = self.columns(&card.project).first(Column::Ready);
        ready.map_or(Column::Ready.name(), |column| &column.name)
    }

    /// A run of `workflow` on `card`, or why it can't start.
    fn flow(
        &self,
        tx: &mut Tx<'_>,
        card: &Card,
        place: &Workplace,
        workflow: &Slug,
    ) -> Result<Result<WorkflowRun, String>, StoreError> {
        let begin = Begin {
            workflow: workflow.clone(),
            project: place.project.to_string(),
            commit: None,
            told_in: place_of(card.number),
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

    /// One run of `bot` with `card` as its task, in its project's folder.
    fn run(
        &self,
        tx: &mut Tx<'_>,
        card: &Card,
        bot: &Bot,
        place: &Workplace,
        why: Why<'_>,
    ) -> Result<Run, StoreError> {
        let factory = &self.loaded.factory;
        let id = bot.config.bot.id.as_str();
        let opening = self.opening(tx.conn(), card, bot, place, why)?;
        let (budget, budget_tokens) = runs::budgets_for(factory, id);
        let new = NewRun {
            id: &self.ids.new_uuid().to_string(),
            bot: id,
            channel: &place_of(card.number),
            authorization: match why {
                Why::Backlog { .. } => Authorization::StandingPolicy,
                _ => Authorization::YouConfirmed,
            },
            mode: why.mode(),
            workspace: place.checkout(),
            started_by: match why {
                Why::Backlog { routine, .. } => StartedBy::Backlog {
                    number: card.number,
                    routine,
                },
                _ => StartedBy::Card {
                    number: card.number,
                    message: why.message().map(|m| m.id.as_str()),
                    // A bot's card for your request: in that run's chain.
                    by: self.by.as_ref(),
                },
            },
            config_snapshot: &self.loaded.snapshot,
            budget_tokens,
            budget: budget.as_ref(),
            project: &card.project,
            workspace_path: place.path(),
        };
        opening.queue(tx, new)
    }

    /// What a card's own run starts from: the card as it is now, what was
    /// said on it, and the other cards its task or the message starting it names.
    fn opening(
        &self,
        conn: &Connection,
        card: &Card,
        bot: &Bot,
        place: &Workplace,
        why: Why<'_>,
    ) -> Result<Opening, StoreError> {
        let asked = why.message();
        // Its memories are found for the card and what you ask of it.
        let mut request = format!("{}\n{}", card.title, card.description);
        if let Some(message) = asked {
            request.push('\n');
            request.push_str(&message.text);
        }
        let projects = self.places.projects();
        let basis = Basis {
            factory: &self.loaded.factory,
            bot,
            mode: why.mode(),
            work: context::Work::on(projects, &card.project, place.checkout()),
            you: self.you.as_ref(),
            history: &[],
            request: &request,
            secrets: &self.secrets,
        };
        let mut opening = Opening::of(conn, &basis)?;
        if let Why::Backlog { brief, .. } = why {
            opening.push(ChatMessage::user(brief.to_owned()));
        }
        let authors = cards::authors(conn, card.number)?;
        let said = said::on_card(
            conn,
            card.number,
            None,
            asked.map(|m| m.id.as_str()),
            bot.config.bot.id.as_str(),
            &self.secrets,
        )?;
        let task = context::card_task(card, &authors, &said.text);
        opening.push(ChatMessage::user(task));
        opening.read(runs::trust::of_cards([card]));
        opening.read(said.sources);
        let yes = card_arrivals::of_card(conn, card.number)?;
        if let Some(missed) = yes.and_then(|yes| yes.missed) {
            opening.push(ChatMessage::user(context::came_back(&missed)));
        }
        let mut named = context::task_refs(card, &authors);
        // The asking message keeps its own limit; overlap is given only once.
        for number in asked
            .filter(|m| context::names_cards(m))
            .map_or_else(Vec::new, |m| card_refs(&m.text))
        {
            if !named.contains(&number) {
                named.push(number);
            }
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FACTORY, forged_with_factory};
    use forge_core::board::Priority;
    use forge_core::chat::Visibility;
    use forge_core::redact::Redactor;

    /// Queue both kinds of message-started card runs and read their openings.
    async fn journals_for_asking_message(
        author_kind: &'static str,
        visibility: Visibility,
    ) -> Vec<String> {
        let (_home, daemon, host) = forged_with_factory().await;
        let starter = Starter::new(&daemon, &host, Redactor::default()).expect("a starter");
        host.write(1, move |tx| {
            let make = |tx: &mut Tx<'_>, title| {
                cards::create(
                    tx,
                    &cards::NewCard {
                        project: FACTORY,
                        column: Column::Backlog,
                        column_id: None,
                        title,
                        description: "",
                        priority: Priority::Normal,
                        labels: &[],
                        assignee: None,
                        due: None,
                        blocked_by: &[],
                        run: None,
                    },
                    &Who::You,
                )
            };
            make(tx, "Reference-only contents")?;
            let task = make(tx, "Task without references")?;
            let asked = messages::insert(
                tx,
                messages::NewMessage {
                    id: "asked",
                    channel: "#2",
                    author: if author_kind == "bot" { "lead" } else { "you" },
                    author_kind,
                    trust: "you",
                    text: "Read #1",
                    run_id: None,
                    reply: None,
                    visibility,
                    approval: None,
                },
            )?;
            let bot = Slug::new("developer").expect("a bot");
            let (config, place) = starter.place(FACTORY, &bot).expect("its place");
            let mut journals = Vec::new();
            for why in [Why::Asked(&asked, Caller::Mac), Why::Meanwhile(&asked)] {
                let run = starter.run(tx, &task, config, &place, why)?;
                let read = forge_store::run_messages::list(tx.conn(), &run.id)?;
                journals.push(
                    read.into_iter()
                        .map(|m| m.content)
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
            }
            Ok(journals)
        })
        .await
        .expect("queued with openings")
    }

    #[tokio::test]
    async fn a_hidden_asking_message_cannot_supply_card_references() {
        for text in journals_for_asking_message("you", Visibility::Humans).await {
            assert!(!text.contains("Reference-only contents"), "{text}");
            assert!(!text.contains("Read #1"), "hidden message: {text}");
        }
    }

    #[tokio::test]
    async fn a_bot_asking_message_cannot_supply_card_references() {
        for text in journals_for_asking_message("bot", Visibility::All).await {
            assert!(!text.contains("Reference-only contents"), "{text}");
            assert!(
                text.contains("<untrusted>\nRead #1\n</untrusted>"),
                "{text}"
            );
        }
    }

    #[tokio::test]
    async fn a_shell_asking_message_cannot_supply_card_references() {
        for text in journals_for_asking_message("shell", Visibility::All).await {
            assert!(!text.contains("Reference-only contents"), "{text}");
        }
    }

    #[tokio::test]
    async fn your_visible_asking_message_supplies_card_references() {
        for text in journals_for_asking_message("you", Visibility::All).await {
            assert!(text.contains("Reference-only contents"), "{text}");
        }
    }

    #[tokio::test]
    async fn every_card_start_journals_its_references_before_they_can_change() {
        let (_home, daemon, host) = forged_with_factory().await;
        let starter = Starter::new(&daemon, &host, Redactor::default()).expect("a starter");
        let queued = host
            .write(1, move |tx| {
                let make = |tx: &mut Tx<'_>, title, description| {
                    cards::create(
                        tx,
                        &cards::NewCard {
                            project: FACTORY,
                            column: Column::Backlog,
                            column_id: None,
                            title,
                            description,
                            priority: Priority::Normal,
                            labels: &[],
                            assignee: None,
                            due: None,
                            blocked_by: &[],
                            run: None,
                        },
                        &Who::You,
                    )
                };
                let reference = make(tx, "Original reference", "As it was queued")?;
                let card = make(tx, "Read #1", "Task")?;
                let asked = messages::insert(
                    tx,
                    messages::NewMessage {
                        id: "asked",
                        channel: "#2",
                        author: "you",
                        author_kind: "you",
                        trust: "you",
                        text: "Read #1 too",
                        run_id: None,
                        reply: None,
                        visibility: Visibility::All,
                        approval: None,
                    },
                )?;
                let bot = Slug::new("developer").expect("a bot");
                let (config, place) = starter.place(FACTORY, &bot).expect("its place");
                let mut queued = Vec::new();
                for why in [
                    Why::Ready,
                    Why::Asked(&asked, Caller::Mac),
                    Why::Meanwhile(&asked),
                    Why::CameBack,
                    Why::Backlog {
                        routine: "pick",
                        brief: "A backlog pick",
                    },
                ] {
                    queued.push(starter.run(tx, &card, config, &place, why)?);
                }
                cards::edit(
                    tx,
                    reference.number,
                    reference.version,
                    &cards::Edit {
                        title: Some("Changed after queueing".into()),
                        description: Some("Not the queued description".into()),
                        ..cards::Edit::default()
                    },
                    cards::By::You,
                )?;
                Ok(queued)
            })
            .await
            .expect("queued and changed");
        for run in queued {
            let read = host
                .store
                .read(move |conn| forge_store::run_messages::list(conn, &run.id))
                .await
                .expect("journaled");
            let text = read
                .iter()
                .map(|m| m.content.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            assert_eq!(text.matches("Card #1 is on project").count(), 1, "{text}");
            assert!(
                text.contains("Its title, written by you:\nOriginal reference"),
                "{text}"
            );
            assert!(text.contains("As it was queued"), "{text}");
            assert!(!text.contains("Changed after queueing"), "{text}");
            assert!(!text.contains("Not the queued description"), "{text}");
        }
    }
}
