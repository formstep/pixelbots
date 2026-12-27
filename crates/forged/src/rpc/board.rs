//! `board.show`, `board.list` and `card.*`: the board (spec §10.1).
//!
//! Everything that comes through here is yours: the client is you, so every
//! change is made as you. Bots make cards through their own tools, as
//! themselves (`tools::board`), within the same limits ([`board::title`]
//! and the rest). The store applies the rule that only you put a card in
//! Ready; each change starts, in its own transaction, the cards it brings
//! into Ready ([`crate::board`]). What's written on a card is
//! [`super::chat`]'s.

pub(super) mod columns;
mod works;

use super::projects::missing as no_project;
use super::{Failure, admitting, arrivals, host, run_standing, run_status};
use crate::board::{self as starting, Starter};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::redaction;
use crate::rpc::{stored, wire};
use columns::Boards;
use forge_core::approval::{ApprovalKind, ApprovalStatus, Ask};
use forge_core::arrival::Missed;
use forge_core::board::columns::Spot;
use forge_core::board::{self, Column, Due, Priority, Who};
use forge_core::standing::{CardNow, Coming, Standing};
use forge_core::workflow::WorkflowStatus;
use forge_core::{Slug, config::Factory};
use forge_proto::{
    ALL, Actor, BoardColumn, BoardInfo, BoardParams, BoardSummary, CardColumn, CardCreateParams,
    CardDetail, CardEditParams, CardInfo, CardMoveParams, CardParams, CardPriority, CardRun,
    CardSearchParams, CardWorkflowRun, ComingNow, FactoryParams, Set, Starts,
};
use forge_store::card_arrivals::{self, Arrival};
use forge_store::cards::{self, By, Card, Edit, NewCard, Scope};
use forge_store::projects::Project;
use forge_store::runs::Run;
use forge_store::workflow_runs::{self, WorkflowRun};
use forge_store::{Connection, StoreError, Tx, approvals, events, runs};
use std::sync::Arc;

const MAX_BLOCKERS: usize = 50;
/// The longest search, in characters: a search reads every card on the
/// store's one thread, so it's kept to what a person types.
const MAX_SEARCH: usize = 200;
/// How much of a card's activity `card.show` returns: the newest.
const ACTIVITY: u32 = 200;
/// The most cards `card.search` returns: the newest that match.
const FOUND: usize = 50;
/// What of a card's runs its activity shows: how each ended or stopped.
const RUN_ENDINGS: [&str; 5] = [
    "run.completed",
    "run.failed",
    "run.cancelled",
    "run.rejected",
    "run.interrupted",
];

pub async fn show(daemon: &Daemon, p: BoardParams) -> Result<BoardInfo, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    if p.project.as_deref() == Some(ALL) {
        return every(daemon, &host).await;
    }
    let project = project(&host, p.project.as_deref())?;
    let (on, boards) = (project.clone(), Boards::of(daemon, &host));
    let (columns, mut cards) = host
        .store
        .read(move |c| {
            let shown = infos(c, &boards, &cards::on_board(c, &on)?)?;
            Ok((boards.starting(c, &on)?.0, shown))
        })
        .await?;
    arrivals::with_files(daemon, &mut cards).await;
    Ok(BoardInfo {
        project,
        columns,
        cards,
    })
}

/// One board with every project's cards, in the five columns.
async fn every(daemon: &Daemon, host: &FactoryHost) -> Result<BoardInfo, Failure> {
    let boards = Boards::of(daemon, host);
    let read = move |c: &Connection| {
        let mut shown = infos(c, &boards, &cards::on_every_board(c)?)?;
        for card in &mut shown {
            card.place = card.place.as_ref().map(columns::of_five);
        }
        Ok((boards.every(c)?, shown))
    };
    let (columns, mut cards) = host.store.read(read).await?;
    arrivals::with_files(daemon, &mut cards).await;
    Ok(BoardInfo {
        project: ALL.into(),
        columns,
        cards,
    })
}

/// Every project's board, the main one's first, with how many cards each
/// holds per column.
pub async fn list(daemon: &Daemon, p: FactoryParams) -> Result<Vec<BoardSummary>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let read = |c: &Connection| Ok((cards::counts(c)?, cards::numbers(c)?));
    let (counts, numbers) = host.store.read(read).await?;
    let (projects, boards) = (host.projects(), Boards::of(daemon, &host));
    let mut all: Vec<_> = projects.iter().collect();
    all.sort_by_key(|project| (!project.main, &project.name));
    let summary = |project: &Project| {
        let name = project.name.as_str();
        let here = numbers.iter().filter(|(on, _)| on == name);
        BoardSummary {
            project: name.to_string(),
            cards: boards.counts(name, &counts),
            numbers: here.map(|(_, number)| wire(*number)).collect(),
        }
    };
    Ok(all.into_iter().map(summary).collect())
}

/// The newest cards whose words contain the text, on every board or on
/// one project's.
pub async fn search(daemon: &Daemon, p: CardSearchParams) -> Result<Vec<CardInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let words = p.text.trim().to_string();
    if words.is_empty() {
        return Err(Failure::invalid("say what to search for"));
    }
    if words.chars().count() > MAX_SEARCH {
        return Err(Failure::invalid(format!(
            "the search is too long; at most {MAX_SEARCH} characters"
        )));
    }
    let named = match &p.project {
        Some(named) => Some(project(&host, Some(named))?),
        None => None,
    };
    let boards = Boards::of(daemon, &host);
    let found = host.store.read(move |c| {
        let scope = named.as_deref().map_or(Scope::Every, Scope::Project);
        infos(c, &boards, &cards::search(c, &words, scope, FOUND)?)
    });
    let mut found = found.await?;
    arrivals::with_files(daemon, &mut found).await;
    Ok(found)
}

pub async fn card(daemon: &Daemon, p: CardParams) -> Result<CardDetail, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let n = stored(p.number);
    let boards = Boards::of(daemon, &host);
    let named = boards.clone();
    let found = host
        .store
        .read(move |c| {
            let Some(card) = info(c, &named, n)? else {
                return Ok(None);
            };
            let authors = cards::authors(c, n)?;
            Ok(Some((card, authors, activity(c, n)?)))
        })
        .await?;
    let (mut card, authors, activity) = found.ok_or_else(|| missing(p.number))?;
    arrivals::with_files(daemon, std::slice::from_mut(&mut card)).await;
    let columns = boards.columns(&card.project);
    Ok(CardDetail {
        works: works::of(daemon, &host, &card).await?,
        columns: columns.iter().map(columns::info).collect(),
        card,
        description_by: actor(&authors.description),
        activity: activity
            .into_iter()
            .map(|e| crate::rpc::event_record(&host, e))
            .collect(),
    })
}

/// A card's activity, oldest first: its own events, and how each run it
/// started ended.
fn activity(c: &Connection, n: i64) -> Result<Vec<events::Event>, StoreError> {
    let mut all = events::about(c, &cards::subject(n), ACTIVITY)?;
    for run in runs::of_card(c, n)? {
        let about = events::about(c, &format!("run:{}", run.number), ACTIVITY)?;
        all.extend(
            about
                .into_iter()
                .filter(|e| RUN_ENDINGS.contains(&e.kind.as_str())),
        );
    }
    all.sort_by_key(|e| e.seq);
    let newest = all
        .len()
        .saturating_sub(usize::try_from(ACTIVITY).unwrap_or(usize::MAX));
    Ok(all.split_off(newest))
}

pub async fn create(daemon: &Arc<Daemon>, p: CardCreateParams) -> Result<CardInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let factory = crate::rpc::loaded(&host)?;
    let project = project(&host, p.project.as_deref())?;
    let title = title(&p.title)?;
    text("the description", &p.description)?;
    let labels = labels(p.labels)?;
    let assignee = p.assignee.map(|a| assignee(&factory, a)).transpose()?;
    let due = p.due.as_deref().map(due).transpose()?;
    let blocked_by = blockers(&p.blocked_by)?;
    let projects = host.projects();
    let column = match &p.column {
        Some(id) => Some(columns::named(&projects, &project, id)?),
        // Where Forge puts a card that's for later.
        None => projects.columns(&project).first(Column::Backlog),
    };
    let column = column.map_or(Column::Backlog.into(), Spot::from);
    let priority = priority(p.priority);
    let description = p.description;
    started_by(daemon, &host, move |tx| {
        let new = NewCard {
            project: &project,
            column: column.acts_as(),
            column_id: column.id(),
            title: &title,
            description: &description,
            priority,
            labels: &labels,
            assignee: assignee.as_ref(),
            due,
            blocked_by: &blocked_by,
            run: None,
        };
        Ok((None, cards::create(tx, &new, &Who::You)?))
    })
    .await
}

pub async fn edit(daemon: &Arc<Daemon>, p: CardEditParams) -> Result<CardInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let factory = crate::rpc::loaded(&host)?;
    if let Some(description) = &p.description {
        text("the description", description)?;
    }
    let change = Edit {
        title: p.title.as_deref().map(title).transpose()?,
        description: p.description,
        priority: p.priority.map(priority),
        labels: p.labels.map(labels).transpose()?,
        assignee: p
            .assignee
            .map(|set| set_to(set, |a| assignee(&factory, a)))
            .transpose()?,
        due: p.due.map(|set| set_to(set, |d| due(&d))).transpose()?,
        blocked_by: p.blocked_by.as_deref().map(blockers).transpose()?,
        workflow: p
            .workflow
            .map(|set| set_to(set, |w| for_cards(&factory.factory, &w)))
            .transpose()?,
    };
    let (n, version) = (stored(p.number), stored(p.version));
    started_by(daemon, &host, move |tx| {
        let before = cards::get(tx.conn(), n)?;
        Ok((before, cards::edit(tx, n, version, &change, By::You)?))
    })
    .await
}

pub async fn move_card(daemon: &Arc<Daemon>, p: CardMoveParams) -> Result<CardInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let (n, version) = (stored(p.number), stored(p.version));
    // A card never changes boards, so it's this one's columns it moves by.
    let card = host.store.read(move |c| cards::get(c, n)).await?;
    let project = card.ok_or_else(|| missing(p.number))?.project;
    let to = Spot::from(columns::named(&host.projects(), &project, &p.column)?);
    started_by(daemon, &host, move |tx| {
        let before = cards::get(tx.conn(), n)?;
        Ok((before, cards::move_to(tx, n, version, to, By::You)?))
    })
    .await
}

/// A card as it is now, with its newest run and what it waits for.
pub(super) async fn shown(
    daemon: &Daemon,
    host: &FactoryHost,
    n: i64,
) -> Result<CardInfo, Failure> {
    let boards = Boards::of(daemon, host);
    let found = host.store.read(move |c| info(c, &boards, n)).await?;
    let mut card = found.ok_or_else(|| missing(wire(n)))?;
    arrivals::with_files(daemon, std::slice::from_mut(&mut card)).await;
    Ok(card)
}

fn info(c: &Connection, boards: &Boards, n: i64) -> Result<Option<CardInfo>, StoreError> {
    let Some(card) = cards::get(c, n)? else {
        return Ok(None);
    };
    let newest = runs::of_card(c, n)?.pop();
    let workflow = workflow_runs::of_card(c, n)?.pop();
    let place = boards.place(c, &card)?;
    let under = Under::read(c, boards)?;
    let info = under.info(c, (&card, place), newest.as_ref(), workflow.as_ref())?;
    Ok(Some(info))
}

/// What's under way for cards beside their runs, read once for all that
/// are shown.
struct Under<'a> {
    boards: &'a Boards,
    /// Those whose work comes in, in their order.
    coming: Vec<Arrival>,
    /// Those in Ready that wait for a branch.
    held: Vec<i64>,
    /// Those you're asked about as their work didn't come in twice.
    missed: Vec<i64>,
    /// The runs that haven't ended.
    going: Vec<Run>,
}

impl<'a> Under<'a> {
    fn read(c: &Connection, boards: &'a Boards) -> Result<Self, StoreError> {
        let asked = approvals::of_kind(c, ApprovalKind::Done, ApprovalStatus::Pending)?;
        let missed = asked.into_iter().filter_map(|asked| match asked.ask {
            Ask::Done(done) => {
                let twice = done.missed.as_ref().is_some_and(Missed::is_twice);
                twice.then_some(done.card)
            }
            _ => None,
        });
        Ok(Self {
            boards,
            coming: card_arrivals::coming(c)?,
            held: cards::held(c)?,
            missed: missed.collect(),
            going: runs::unfinished(c)?,
        })
    }

    /// `card` as it's shown in `place`, with its newest run and workflow
    /// run, what it waits for, how far its work is on its way in, and how
    /// it stands for all that.
    fn info(
        &self,
        c: &Connection,
        (card, place): (&Card, BoardColumn),
        run: Option<&Run>,
        workflow_run: Option<&WorkflowRun>,
    ) -> Result<CardInfo, StoreError> {
        let mut coming = self.coming.iter();
        let coming = coming.find(|arrival| arrival.card == card.number);
        let coming = coming.map(|it| arrivals::coming_info(c, &self.coming, it));
        let coming = coming.transpose()?.flatten();
        let held = self.held.contains(&card.number);
        let on_no_branch = held.then(|| self.boards.folder(&card.project)).flatten();
        let waits_for = cards::waiting_for(c, card)?;
        let newest = run.map(|run| run.number);
        let older = self.going.iter();
        let older = older.filter(|r| r.card == Some(card.number) && Some(r.number) != newest);
        let older: Vec<_> = older.map(run_standing).collect();
        let now = CardNow {
            column: card.column,
            assignee: card.assignee.as_ref(),
            starts_only_its_bot: place.starts == [Starts::ItsBot],
            run: run.map(run_standing),
            older: &older,
            workflow_run: workflow_run.map(workflow_standing),
            coming: coming.as_ref().map(|coming| match coming.now {
                ComingNow::Once { asks: true, .. } => Coming::AsksYou,
                _ => Coming::In,
            }),
            didnt_come_in: self.missed.contains(&card.number),
            waits_for: &waits_for,
            on_no_branch: on_no_branch.is_some(),
        };
        let standing = now.standing().map(super::standing);
        Ok(CardInfo {
            standing,
            waits_for: waits_for.into_iter().map(wire).collect(),
            coming,
            on_no_branch,
            ..card_info(card, place, run, workflow_run)
        })
    }
}

/// Cards as shown, each with its newest run and what it waits for.
fn infos(c: &Connection, boards: &Boards, found: &[Card]) -> Result<Vec<CardInfo>, StoreError> {
    let newest = runs::newest_by_card(c)?;
    let workflows = workflow_runs::newest_by_card(c)?;
    let places = boards.places(c, found)?;
    let under = Under::read(c, boards)?;
    let info = |(card, place): (&Card, BoardColumn)| {
        let (run, workflow) = (newest.get(&card.number), workflows.get(&card.number));
        under.info(c, (card, place), run, workflow)
    };
    found.iter().zip(places).map(info).collect()
}

/// Make a change to a card (`change` returns it as it was, `None` if it's
/// new, and as it is) in one transaction with the cards it starts, drive
/// their runs, and return the card as it is now. Starting takes the
/// factory's config, so a factory that can't be loaded changes no card.
async fn started_by(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    change: impl FnOnce(&mut Tx<'_>) -> Result<(Option<Card>, Card), StoreError> + Send + 'static,
) -> Result<CardInfo, Failure> {
    let secrets = redaction::for_factory(daemon, host).await;
    let starter = Starter::new(daemon, host, secrets)
        .map_err(|why| Failure::conflict(format!("the factory can't be used: {why}")))?;
    let (n, queued) = host
        .write(daemon.now_ms(), move |tx| {
            let (before, after) = change(tx)?;
            Ok((after.number, starter.after(tx, before.as_ref(), &after)?))
        })
        .await?;
    starting::drive(daemon, host, queued);
    shown(daemon, host, n).await
}

/// The board a request is about: the project named, else the main one's.
fn project(host: &FactoryHost, named: Option<&str>) -> Result<String, Failure> {
    let projects = host.projects();
    let found = match named {
        Some(named) => projects.get(named).ok_or_else(|| no_project(named))?,
        None => projects.main(),
    };
    Ok(found.name.to_string())
}

pub(super) fn missing(number: u64) -> Failure {
    Failure::not_found(format!("there's no card #{number}"))
}

/// What a card would say doesn't fit: the request is refused.
fn unfit(why: board::Unfit) -> Failure {
    Failure::invalid(why.to_string())
}

fn title(title: &str) -> Result<String, Failure> {
    board::title(title).map_err(unfit)
}

fn text(what: &'static str, text: &str) -> Result<(), Failure> {
    board::check_text(what, text).map_err(unfit)
}

fn labels(labels: Vec<String>) -> Result<Vec<String>, Failure> {
    board::labels(labels).map_err(unfit)
}

/// You, or a bot of this factory; never forged.
fn assignee(factory: &crate::host::Loaded, actor: Actor) -> Result<Who, Failure> {
    match actor {
        Actor::You => Ok(Who::You),
        Actor::Bot(id) => bot(&factory.factory, &id).map(Who::Bot),
        Actor::Forge => Err(Failure::invalid("a card is yours or a bot's")),
    }
}

fn bot(factory: &Factory, id: &str) -> Result<Slug, Failure> {
    let known = factory.bots.contains_key(id);
    Slug::new(id)
        .ok()
        .filter(|_| known)
        .ok_or_else(|| Failure::not_found(format!("there's no bot `{id}`")))
}

/// The workflow `id`, if a card can start it: one whose `input` is `card`.
fn for_cards(factory: &Factory, id: &str) -> Result<String, Failure> {
    let Some(workflow) = Slug::new(id).ok().and_then(|s| factory.workflows.get(&s)) else {
        let why = format!("there's no workflow `{id}` in workflows/");
        return Err(Failure::not_found(why));
    };
    if workflow.input != forge_core::workflow::Input::Card {
        let input = workflow.input.as_str();
        return Err(Failure::invalid(format!(
            "workflow `{id}` starts from {input}, not a card: its file says `input = \"{input}\"`"
        )));
    }
    Ok(id.to_owned())
}

fn due(text: &str) -> Result<Due, Failure> {
    board::parse_due(text.trim())
        .ok_or_else(|| Failure::invalid(format!("`{text}` isn't a day; write it as YYYY-MM-DD")))
}

fn blockers(numbers: &[u64]) -> Result<Vec<i64>, Failure> {
    if numbers.len() > MAX_BLOCKERS {
        return Err(Failure::invalid(format!(
            "a card waits for at most {MAX_BLOCKERS} others"
        )));
    }
    let mut kept: Vec<i64> = Vec::with_capacity(numbers.len());
    for &n in numbers {
        let n = stored(n);
        if !kept.contains(&n) {
            kept.push(n);
        }
    }
    Ok(kept)
}

fn set_to<T, U>(
    set: Set<T>,
    f: impl FnOnce(T) -> Result<U, Failure>,
) -> Result<cards::Set<U>, Failure> {
    Ok(match set {
        Set::Clear => cards::Set::Clear,
        Set::To(value) => cards::Set::To(f(value)?),
    })
}

fn card_column(c: Column) -> CardColumn {
    match c {
        Column::Backlog => CardColumn::Backlog,
        Column::Ready => CardColumn::Ready,
        Column::InProgress => CardColumn::InProgress,
        Column::Review => CardColumn::Review,
        Column::Done => CardColumn::Done,
    }
}

fn priority(p: CardPriority) -> Priority {
    match p {
        CardPriority::Low => Priority::Low,
        CardPriority::Normal => Priority::Normal,
        CardPriority::High => Priority::High,
        CardPriority::Urgent => Priority::Urgent,
    }
}

pub(super) fn card_priority(p: Priority) -> CardPriority {
    match p {
        Priority::Low => CardPriority::Low,
        Priority::Normal => CardPriority::Normal,
        Priority::High => CardPriority::High,
        Priority::Urgent => CardPriority::Urgent,
    }
}

pub(super) fn actor(who: &Who) -> Actor {
    match who {
        Who::You => Actor::You,
        Who::Forge => Actor::Forge,
        Who::Bot(id) => Actor::Bot(id.to_string()),
    }
}

fn card_info(
    c: &Card,
    place: BoardColumn,
    run: Option<&Run>,
    workflow_run: Option<&WorkflowRun>,
) -> CardInfo {
    CardInfo {
        number: wire(c.number),
        project: c.project.clone(),
        column: card_column(c.column),
        place: Some(place),
        title: c.title.clone(),
        description: c.description.clone(),
        priority: card_priority(c.priority),
        labels: c.labels.clone(),
        assignee: c.assignee.as_ref().map(actor),
        due: c.due.map(|d| d.to_string()),
        blocked_by: c.blocked_by.iter().copied().map(wire).collect(),
        version: wire(c.version),
        created_by: actor(&c.created_by),
        created_at_ms: c.created_at,
        updated_at_ms: c.updated_at,
        run: run.map(|r| CardRun {
            number: wire(r.number),
            bot: r.bot.clone(),
            status: run_status(r.status),
            wait_reason: r.wait_reason.map(super::wait_reason),
            standing: super::standing(run_standing(r)),
        }),
        // These are [`Under::info`]'s.
        standing: None,
        waits_for: Vec::new(),
        coming: None,
        on_no_branch: None,
        workflow: c.workflow.clone(),
        workflow_run: workflow_run.map(|w| CardWorkflowRun {
            number: wire(w.number),
            workflow: w.workflow.clone(),
            status: super::workflows::status(w.status),
            you_paused: you_paused(w),
            standing: super::standing(workflow_standing(w)),
        }),
    }
}

fn you_paused(w: &WorkflowRun) -> bool {
    w.status == WorkflowStatus::Paused && w.error.as_deref() == Some(crate::workflows::YOU_PAUSED)
}

fn workflow_standing(w: &WorkflowRun) -> Standing {
    Standing::of_workflow_run(w.status, you_paused(w))
}
