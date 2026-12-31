//! What Forge knows of a bot's own work, from the store: its cards that
//! aren't done, its runs, and what of its waits for you (spec §6.2). A bot
//! that only reads can't look it up by itself.
//!
//! In a project's chat it's of that project alone: chats and cards stay in
//! theirs (ADR 52). In the factory's chat it's of all of them.
//!
//! It's told in Forge's words, as facts about the bot and not to it, so
//! that whoever needs them can be given them ([`Telling`]).

use super::telling::{Outside, Telling, ended, on, stands, waits_to_be_resumed};
use crate::host::FactoryHost;
use forge_core::Slug;
use forge_core::approval::{Ask, MentionAsk, RunStartAsk};
use forge_core::chat::Place;
use forge_core::config::Factory;
use forge_core::redact::Redactor;
use forge_store::approvals::{self, Approval};
use forge_store::cards::{self, Authors, Card};
use forge_store::projects::{Projects, Scope};
use forge_store::runs::{self, Run};
use forge_store::{Connection, StoreError};

/// The most of its cards told, and of its runs and asks.
const MAX_CARDS: usize = 10;
const MAX_GOING: usize = 5;
/// How many of its runs that ended are told.
const LAST_ENDED: u32 = 3;

/// What's told of a bot with nothing in the project it's asked in. It may
/// have work elsewhere: that this isn't told is said above it, as above any
/// project's list ([`super::roll_call`]).
const NOTHING_HERE: &str = "Nothing in this project: no card that isn't done, no run, and nothing \
    that waits for the person.";

/// What Forge knows of a bot's work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtWork {
    pub text: String,
    /// What in it taints whoever reads it (spec §16.1).
    pub sources: Vec<String>,
}

/// What Forge knows of `bot`'s own work at `now_ms`, as far as it's told in
/// the chat `place` and without `secrets`: newest first, and bounded.
/// Nothing in it taints the factory's lead, which could ask no bot then:
/// what would is left out (ADR 48).
pub async fn at_work(
    host: &FactoryHost,
    factory: &Factory,
    bot: &Slug,
    place: &str,
    now_ms: i64,
    secrets: &Redactor,
) -> Result<AtWork, StoreError> {
    let (of, asked_in) = (bot.clone(), place.to_string());
    let known = host
        .store
        .read(move |c| Known::of(c, &of, told_in(&asked_in)));
    let known = known.await?;
    if known.is_empty() && told_in(place) != Scope::Every {
        return Ok(AtWork {
            text: NOTHING_HERE.into(),
            sources: Vec::new(),
        });
    }
    let outside = if factory.team().lead == bot {
        Outside::LeftOut
    } else {
        Outside::Taints
    };
    let telling = Telling::new(now_ms, secrets, outside);
    let (text, sources) = known.tell(telling, &host.projects()).told();
    Ok(AtWork { text, sources })
}

/// The projects a bot's work is told of in the chat `place`: every one in the
/// factory's, and else the chat's own.
fn told_in(place: &str) -> Scope<'_> {
    match Place::read(place) {
        Some(Place::Lead) => Scope::Every,
        Some(Place::Project(name)) => Scope::Project(name),
        // No roll call is held there, and no project has such a name: it
        // would be told of nothing.
        Some(Place::Card(_) | Place::Bot(_)) | None => Scope::Project(place),
    }
}

/// What the store has of a bot's work.
struct Known {
    cards: Vec<(Card, Authors)>,
    /// Its runs that haven't ended.
    going: Vec<Run>,
    ended: Vec<Run>,
    /// Its asks you haven't answered, and whether what each says was
    /// written after reading untrusted content.
    asks: Vec<(Approval, bool)>,
}

impl Known {
    /// That of `bot` in `scope`.
    fn of(conn: &Connection, bot: &Slug, scope: Scope<'_>) -> Result<Self, StoreError> {
        let mut open = Vec::new();
        for card in cards::open_of(conn, bot, scope)? {
            let authors = cards::authors(conn, card.number)?;
            open.push((card, authors));
        }
        let mut asks = Vec::new();
        for ask in approvals::pending_of(conn, bot.as_str())? {
            if scope == Scope::Every || asker(conn, &ask)?.is_some_and(|r| scope.has(&r.project)) {
                asks.push(ask);
            }
        }
        Ok(Self {
            cards: open,
            going: runs::going_of(conn, bot.as_str(), scope)?,
            ended: runs::last_ended_of(conn, bot.as_str(), scope, LAST_ENDED)?,
            asks: with_taint(conn, asks)?,
        })
    }

    fn is_empty(&self) -> bool {
        self.cards.is_empty()
            && self.going.is_empty()
            && self.ended.is_empty()
            && self.asks.is_empty()
    }

    fn tell<'a>(&self, mut telling: Telling<'a>, projects: &Projects) -> Telling<'a> {
        let t = &mut telling;
        let shown = self.cards.iter().take(MAX_CARDS);
        let lines = shown.map(|(card, by)| {
            let (name, left_out) = t.card(card, by);
            let project = &card.project;
            let column = &projects.columns(project).shown(&card.spot()).name;
            format!("{name}, in the column {column} on project `{project}`{left_out}")
        });
        let lines = lines.collect();
        t.newest("Cards that aren't done", lines, self.cards.len());

        // One that was cut off goes on only once you say so.
        let (cut_off, going): (Vec<&Run>, Vec<&Run>) = self
            .going
            .iter()
            .partition(|run| waits_to_be_resumed(run.status));
        let lines = going.iter().take(MAX_GOING).map(|run| {
            let since = t.ago(run.created_at_ms);
            let (number, on, how) = (run.number, on(run.card), stands(run));
            format!("run #{number}{on} {how}; it was asked {since}")
        });
        t.newest("Runs going on now", lines.collect(), going.len());

        let lines = self.ended.iter().map(|run| {
            let how = ended(run);
            let left_out = t.why(run, how);
            let when = t.ago(run.finished_at_ms.unwrap_or(run.updated_at_ms));
            format!("run #{}{} {how} {when}{left_out}", run.number, on(run.card))
        });
        let lines = lines.collect();
        t.newest("Last runs that ended", lines, self.ended.len());

        let shown = cut_off.iter().take(MAX_GOING);
        let mut lines: Vec<String> = shown.map(|run| t.cut_off(run, "")).collect();
        let shown = self.asks.iter().take(MAX_GOING - lines.len());
        lines.extend(shown.map(|(asked, tainted)| {
            let left_out = t.ask(asked.id, &asked.requested_by, &asked.ask, *tainted);
            format!(
                "ask {}, made {}{left_out}",
                asked.id,
                t.ago(asked.created_at_ms)
            )
        }));
        let all = cut_off.len() + self.asks.len();
        t.newest("What waits for the person", lines, all);
        telling
    }
}

/// The run that made `ask`. What a bot wrote to you or to another bot isn't
/// about its run, which goes on without an answer, so it only names it.
fn asker(conn: &Connection, ask: &Approval) -> Result<Option<Run>, StoreError> {
    match (&ask.run_id, &ask.ask) {
        (Some(id), _) => runs::get(conn, id),
        (None, Ask::Mention(MentionAsk { run, .. }) | Ask::RunStart(RunStartAsk { run, .. })) => {
            runs::by_number(conn, *run)
        }
        (None, _) => Ok(None),
    }
}

/// Each of `asks`, with whether what it says was written after reading
/// untrusted content: as its run is marked, or, for a bot's words to you or
/// to another bot, which belong to no run, as they were marked themselves.
pub(super) fn with_taint(
    conn: &Connection,
    asks: Vec<Approval>,
) -> Result<Vec<(Approval, bool)>, StoreError> {
    let mut marked = Vec::new();
    for ask in asks {
        let tainted = match (&ask.run_id, &ask.ask) {
            (Some(run), _) => runs::tainted(conn, run)?,
            (
                None,
                Ask::Mention(MentionAsk { tainted, .. })
                | Ask::RunStart(RunStartAsk { tainted, .. }),
            ) => *tainted,
            // Forge asks these itself. A bot's words that one holds don't
            // count here: `Telling::ask` tells none of them, nor the name of
            // a factory file that's new.
            (None, Ask::Gate(_) | Ask::McpTools(_) | Ask::Trust(_) | Ask::Done(_)) => false,
            // No other ask is without a run. One that is says not where its
            // words are from.
            (None, _) => true,
        };
        marked.push((ask, tainted));
    }
    Ok(marked)
}

#[cfg(test)]
mod tests;
