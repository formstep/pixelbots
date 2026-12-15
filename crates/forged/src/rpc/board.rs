//! `board.show`, `board.list` and `card.*`: the board (spec §10.1).
//!
//! Everything that comes through here is yours: the client is you, so every
//! change is made as you and every comment is trusted as yours. Bots change
//! cards through their own tools, as themselves. The store applies the rule
//! that only you put a card in Ready; each change starts, in its own
//! transaction, the cards it brings into Ready ([`crate::board`]).

use super::{Failure, admitting, host, run_status};
use crate::board::{self as starting, Starter};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use forge_core::board::{self, Column, Due, Priority, Who};
use forge_core::chat::Trust;
use forge_core::{Slug, config::Factory};
use forge_proto::{
    Actor, BoardInfo, BoardParams, BoardSummary, CardColumn, CardCommentParams, CardCreateParams,
    CardDetail, CardEditParams, CardInfo, CardMoveParams, CardParams, CardPriority, CardRun,
    CardSearchParams, ColumnCounts, CommentInfo, EventRecord, FactoryParams, Set, code,
};
use forge_store::cards::{self, Card, Comment, Edit, NewCard, Scope};
use forge_store::runs::Run;
use forge_store::{Connection, StoreError, Tx, events, runs};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The longest title, in characters.
const MAX_TITLE: usize = 200;
/// The longest description or comment, in characters.
const MAX_TEXT: usize = 100_000;
const MAX_LABELS: usize = 20;
const MAX_LABEL: usize = 40;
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
    let project = project(&host, p.project.as_deref())?;
    let on = project.clone();
    let shown = host
        .store
        .read(move |c| infos(c, &cards::on_board(c, on.as_deref())?))
        .await?;
    Ok(BoardInfo {
        project,
        cards: shown,
    })
}

/// The factory's own board and every project's: each project linked on
/// this Mac, even with no cards, and each one that holds cards, linked or
/// not; with how many cards each holds per column.
pub async fn list(daemon: &Daemon, p: FactoryParams) -> Result<Vec<BoardSummary>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let counts = host.store.read(cards::counts).await?;
    let linked: Vec<String> = host
        .local
        .projects()
        .into_iter()
        .map(|p| p.id.to_string())
        .collect();
    let mut boards: BTreeMap<Option<String>, ColumnCounts> = std::iter::once(None)
        .chain(linked.iter().cloned().map(Some))
        .map(|project| (project, ColumnCounts::default()))
        .collect();
    for n in counts {
        boards
            .entry(n.project)
            .or_default()
            .add(card_column(n.column), positive(n.cards));
    }
    Ok(boards
        .into_iter()
        .map(|(project, cards)| BoardSummary {
            linked: project.as_ref().is_none_or(|id| linked.contains(id)),
            project,
            cards,
        })
        .collect())
}

/// The newest cards whose words contain the text, on every board or on
/// one project's: linked, or holding cards from when it was.
pub async fn search(daemon: &Daemon, p: CardSearchParams) -> Result<Vec<CardInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let words = p.text.trim().to_string();
    if words.is_empty() {
        return Err(invalid("say what to search for"));
    }
    if words.chars().count() > MAX_SEARCH {
        return Err(invalid(format!(
            "the search is too long; at most {MAX_SEARCH} characters"
        )));
    }
    let named = p.project.clone();
    let linked = named
        .as_deref()
        .is_none_or(|id| host.local.projects().iter().any(|l| l.id.as_str() == id));
    let found = host
        .store
        .read(move |c| {
            let scope = match named.as_deref() {
                None => Scope::Every,
                Some(id) if linked || holds_cards(c, id)? => Scope::Project(id),
                Some(_) => return Ok(None),
            };
            infos(c, &cards::search(c, &words, scope, FOUND)?).map(Some)
        })
        .await?;
    found.ok_or_else(|| no_project(p.project.as_deref().unwrap_or_default()))
}

/// Whether a project's board holds any card.
fn holds_cards(c: &Connection, project: &str) -> Result<bool, StoreError> {
    Ok(cards::counts(c)?
        .iter()
        .any(|n| n.project.as_deref() == Some(project)))
}

pub async fn card(daemon: &Daemon, p: CardParams) -> Result<CardDetail, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let n = number(p.number);
    let (card, comments, activity) = host
        .store
        .read(move |c| {
            let Some(card) = info(c, n)? else {
                return Ok((None, Vec::new(), Vec::new()));
            };
            let comments = cards::comments(c, n)?;
            Ok((Some(card), comments, activity(c, n)?))
        })
        .await?;
    let card = card.ok_or_else(|| missing(p.number))?;
    Ok(CardDetail {
        card,
        comments: comments.iter().map(comment_info).collect(),
        activity: activity
            .into_iter()
            .map(|e| EventRecord {
                seq: e.seq,
                factory: host.id.clone(),
                ts_ms: e.ts_ms,
                kind: e.kind,
                subject: e.subject,
                data: e.data,
            })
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
    let factory = factory(&host)?;
    let project = project(&host, p.project.as_deref())?;
    let title = title(&p.title)?;
    text("the description", &p.description)?;
    let labels = labels(p.labels)?;
    let assignee = p.assignee.map(|a| assignee(&factory, a)).transpose()?;
    let due = p.due.as_deref().map(due).transpose()?;
    let blocked_by = blockers(&p.blocked_by)?;
    let (column, priority) = (column(p.column), priority(p.priority));
    let description = p.description;
    started_by(daemon, &host, move |tx| {
        let new = NewCard {
            project: project.as_deref(),
            column,
            title: &title,
            description: &description,
            priority,
            labels: &labels,
            assignee: assignee.as_ref(),
            due,
            blocked_by: &blocked_by,
        };
        Ok((None, cards::create(tx, &new, &Who::You)?))
    })
    .await
}

pub async fn edit(daemon: &Arc<Daemon>, p: CardEditParams) -> Result<CardInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let factory = factory(&host)?;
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
    };
    let (n, version) = (number(p.number), number(p.version));
    started_by(daemon, &host, move |tx| {
        let before = cards::get(tx.conn(), n)?;
        Ok((before, cards::edit(tx, n, version, &change, &Who::You)?))
    })
    .await
}

pub async fn move_card(daemon: &Arc<Daemon>, p: CardMoveParams) -> Result<CardInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let (n, version, to) = (number(p.number), number(p.version), column(p.column));
    started_by(daemon, &host, move |tx| {
        let before = cards::get(tx.conn(), n)?;
        Ok((before, cards::move_to(tx, n, version, to, &Who::You)?))
    })
    .await
}

pub async fn comment(daemon: &Daemon, p: CardCommentParams) -> Result<CommentInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let body = p.text.trim().to_string();
    if body.is_empty() {
        return Err(Failure::new(code::INVALID_PARAMS, "the comment is empty"));
    }
    text("the comment", &body)?;
    let n = number(p.number);
    let comment = host
        .write(daemon.now_ms(), move |tx| {
            cards::comment(tx, n, &Who::You, &body, Trust::You)
        })
        .await?;
    Ok(comment_info(&comment))
}

/// A card as it is now, with its newest run and what it waits for.
async fn shown(host: &FactoryHost, n: i64) -> Result<CardInfo, Failure> {
    let found = host.store.read(move |c| info(c, n)).await?;
    found.ok_or_else(|| missing(positive(n)))
}

fn info(c: &Connection, n: i64) -> Result<Option<CardInfo>, StoreError> {
    let Some(card) = cards::get(c, n)? else {
        return Ok(None);
    };
    let newest = runs::of_card(c, n)?.pop();
    Ok(Some(card_info(&card, newest.as_ref(), &waits(c, &card)?)))
}

/// Cards as shown, each with its newest run and what it waits for.
fn infos(c: &Connection, found: &[Card]) -> Result<Vec<CardInfo>, StoreError> {
    let newest = runs::newest_by_card(c)?;
    found
        .iter()
        .map(|card| Ok(card_info(card, newest.get(&card.number), &waits(c, card)?)))
        .collect()
}

fn waits(c: &Connection, card: &Card) -> Result<Vec<u64>, StoreError> {
    Ok(cards::waiting_for(c, card)?
        .into_iter()
        .map(positive)
        .collect())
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
    let starter = Starter::new(daemon, host)
        .map_err(|why| Failure::new(code::CONFLICT, format!("the factory can't be used: {why}")))?;
    let (n, queued) = host
        .write(daemon.now_ms(), move |tx| {
            let (before, after) = change(tx)?;
            Ok((after.number, starter.after(tx, before.as_ref(), &after)?))
        })
        .await?;
    starting::drive(daemon, host, queued);
    shown(host, n).await
}

/// The board a request is about: the project named, else the default
/// project's, else the factory's own.
fn project(host: &FactoryHost, named: Option<&str>) -> Result<Option<String>, Failure> {
    let Some(named) = named else {
        return Ok(host.local.default_project().map(|p| p.id.to_string()));
    };
    host.local
        .projects()
        .into_iter()
        .find(|p| p.id.as_str() == named)
        .map(|p| Some(p.id.to_string()))
        .ok_or_else(|| no_project(named))
}

fn no_project(named: &str) -> Failure {
    Failure::new(
        code::NOT_FOUND,
        format!("there's no project `{named}`; link it with `forge project link`"),
    )
}

fn factory(host: &FactoryHost) -> Result<std::sync::Arc<crate::host::Loaded>, Failure> {
    host.loaded()
        .map_err(|why| Failure::new(code::CONFLICT, format!("the factory can't be used: {why}")))
}

fn invalid(why: impl Into<String>) -> Failure {
    Failure::new(code::INVALID_PARAMS, why)
}

fn missing(number: u64) -> Failure {
    Failure::new(code::NOT_FOUND, format!("there's no card #{number}"))
}

fn title(title: &str) -> Result<String, Failure> {
    let title = title.trim();
    if title.is_empty() {
        return Err(invalid("a card needs a title"));
    }
    if title.chars().count() > MAX_TITLE || title.contains('\n') {
        return Err(invalid(format!(
            "a title is one line of at most {MAX_TITLE} characters"
        )));
    }
    Ok(title.to_string())
}

fn text(what: &str, text: &str) -> Result<(), Failure> {
    if text.chars().count() > MAX_TEXT {
        return Err(invalid(format!("{what} is too long")));
    }
    Ok(())
}

fn labels(labels: Vec<String>) -> Result<Vec<String>, Failure> {
    let mut kept: Vec<String> = Vec::with_capacity(labels.len());
    for label in labels {
        let label = label.trim().to_string();
        let fits = !label.is_empty()
            && label.chars().count() <= MAX_LABEL
            && !label.chars().any(char::is_control);
        if !fits {
            return Err(invalid(format!(
                "a label is a word or two of at most {MAX_LABEL} characters"
            )));
        }
        if !kept.contains(&label) {
            kept.push(label);
        }
    }
    if kept.len() > MAX_LABELS {
        return Err(invalid(format!("a card has at most {MAX_LABELS} labels")));
    }
    Ok(kept)
}

/// You, or a bot of this factory; never forged.
fn assignee(factory: &crate::host::Loaded, actor: Actor) -> Result<Who, Failure> {
    match actor {
        Actor::You => Ok(Who::You),
        Actor::Bot(id) => bot(&factory.factory, &id).map(Who::Bot),
        Actor::Forge => Err(invalid("a card is yours or a bot's")),
    }
}

fn bot(factory: &Factory, id: &str) -> Result<Slug, Failure> {
    let known = factory.bots.contains_key(id);
    Slug::new(id)
        .ok()
        .filter(|_| known)
        .ok_or_else(|| Failure::new(code::NOT_FOUND, format!("there's no bot `{id}`")))
}

fn due(text: &str) -> Result<Due, Failure> {
    board::parse_due(text.trim())
        .ok_or_else(|| invalid(format!("`{text}` isn't a day; write it as YYYY-MM-DD")))
}

fn blockers(numbers: &[u64]) -> Result<Vec<i64>, Failure> {
    if numbers.len() > MAX_BLOCKERS {
        return Err(invalid(format!(
            "a card waits for at most {MAX_BLOCKERS} others"
        )));
    }
    let mut kept: Vec<i64> = Vec::with_capacity(numbers.len());
    for &n in numbers {
        let n = number(n);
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

fn number(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

fn positive(n: i64) -> u64 {
    u64::try_from(n).unwrap_or_default()
}

fn column(c: CardColumn) -> Column {
    match c {
        CardColumn::Backlog => Column::Backlog,
        CardColumn::Ready => Column::Ready,
        CardColumn::InProgress => Column::InProgress,
        CardColumn::Review => Column::Review,
        CardColumn::Done => Column::Done,
    }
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

fn card_priority(p: Priority) -> CardPriority {
    match p {
        Priority::Low => CardPriority::Low,
        Priority::Normal => CardPriority::Normal,
        Priority::High => CardPriority::High,
        Priority::Urgent => CardPriority::Urgent,
    }
}

fn actor(who: &Who) -> Actor {
    match who {
        Who::You => Actor::You,
        Who::Forge => Actor::Forge,
        Who::Bot(id) => Actor::Bot(id.to_string()),
    }
}

fn trust(t: Trust) -> forge_proto::Trust {
    match t {
        Trust::You => forge_proto::Trust::You,
        Trust::Factory => forge_proto::Trust::Factory,
        Trust::Bot => forge_proto::Trust::Bot,
        Trust::External => forge_proto::Trust::External,
    }
}

fn card_info(c: &Card, run: Option<&Run>, waits_for: &[u64]) -> CardInfo {
    CardInfo {
        number: positive(c.number),
        project: c.project.clone(),
        column: card_column(c.column),
        title: c.title.clone(),
        description: c.description.clone(),
        priority: card_priority(c.priority),
        labels: c.labels.clone(),
        assignee: c.assignee.as_ref().map(actor),
        due: c.due.map(|d| d.to_string()),
        blocked_by: c.blocked_by.iter().copied().map(positive).collect(),
        version: positive(c.version),
        created_by: actor(&c.created_by),
        created_at_ms: c.created_at,
        updated_at_ms: c.updated_at,
        run: run.map(|r| CardRun {
            number: positive(r.number),
            bot: r.bot.clone(),
            status: run_status(r.status),
        }),
        waits_for: waits_for.to_vec(),
    }
}

fn comment_info(c: &Comment) -> CommentInfo {
    CommentInfo {
        id: positive(c.id),
        author: actor(&c.author),
        text: c.body.clone(),
        trust: trust(c.trust),
        created_at_ms: c.created_at,
    }
}
