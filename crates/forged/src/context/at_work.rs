//! What Forge knows of a bot's own work, from the store: its cards that
//! aren't done, its runs, and what of its waits for you (spec §6.2). A bot
//! that only reads can't look it up by itself.
//!
//! It's told in Forge's words, as facts about the bot and not to it, so
//! that whoever needs them can be given them ([`Telling`]).

use super::telling::{Outside, Telling, ended, on, stands, waits_to_be_resumed};
use crate::host::FactoryHost;
use crate::runs::linked;
use forge_core::Slug;
use forge_core::config::Factory;
use forge_core::redact::Redactor;
use forge_store::approvals::{self, Approval};
use forge_store::cards::{self, Authors, Card};
use forge_store::runs::{self, Run};
use forge_store::{Connection, StoreError};

/// The most of its cards told, and of its runs and asks.
const MAX_CARDS: usize = 10;
const MAX_GOING: usize = 5;
/// How many of its runs that ended are told.
const LAST_ENDED: u32 = 3;

/// What Forge knows of a bot's work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtWork {
    pub text: String,
    /// What in it taints whoever reads it (spec §16.1).
    pub sources: Vec<String>,
}

/// What Forge knows of `bot`'s own work at `now_ms`, without `secrets`:
/// newest first, and bounded. Nothing in it taints the factory's lead, which
/// could ask no bot then: what would is left out (ADR 48).
pub async fn at_work(
    host: &FactoryHost,
    factory: &Factory,
    bot: &Slug,
    now_ms: i64,
    secrets: &Redactor,
) -> Result<AtWork, StoreError> {
    let of = bot.clone();
    let mut known = host.store.read(move |c| Known::of(c, &of)).await?;
    // The board of a project that's no longer linked isn't shown to you.
    known.cards.retain(|(card, _)| {
        let project = card.project.as_deref();
        project.is_none_or(|id| linked(host, id).is_some())
    });
    let outside = if factory.team().lead == Some(bot) {
        Outside::LeftOut
    } else {
        Outside::Taints
    };
    let telling = Telling::new(now_ms, secrets, outside);
    let (text, sources) = known.tell(telling, factory).told();
    Ok(AtWork { text, sources })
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
    fn of(conn: &Connection, bot: &Slug) -> Result<Self, StoreError> {
        let mut open = Vec::new();
        for card in cards::open_of(conn, bot)? {
            let authors = cards::authors(conn, card.number)?;
            open.push((card, authors));
        }
        Ok(Self {
            cards: open,
            going: runs::going_of(conn, bot.as_str())?,
            ended: runs::last_ended_of(conn, bot.as_str(), LAST_ENDED)?,
            asks: with_taint(conn, approvals::pending_of(conn, bot.as_str())?)?,
        })
    }

    fn tell<'a>(&self, mut telling: Telling<'a>, factory: &Factory) -> Telling<'a> {
        let t = &mut telling;
        let shown = self.cards.iter().take(MAX_CARDS);
        let lines = shown.map(|(card, by)| {
            let (name, left_out) = t.card(card, by);
            let column = factory.columns(card.project.as_deref());
            let column = &column.shown(&card.place()).name;
            let on = match &card.project {
                Some(project) => format!("on project `{project}`"),
                None => "on the factory's own board".into(),
            };
            format!("{name}, in the column {column} {on}{left_out}")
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

/// Each of `asks`, with whether what it says was written after reading
/// untrusted content.
pub(super) fn with_taint(
    conn: &Connection,
    asks: Vec<Approval>,
) -> Result<Vec<(Approval, bool)>, StoreError> {
    let mut marked = Vec::new();
    for ask in asks {
        let tainted = match ask.run_id.as_deref() {
            Some(run) => runs::tainted(conn, run)?,
            None => false,
        };
        marked.push((ask, tainted));
    }
    Ok(marked)
}
