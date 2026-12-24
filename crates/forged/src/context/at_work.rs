//! What Forge knows of a bot's own work, from the store: its cards that
//! aren't done, its runs, and what of its waits for you (spec §6.2). A bot
//! that only reads can't look it up by itself.
//!
//! It's told in Forge's words, as facts about the bot and not to it, so
//! that whoever needs them can be given them. What a bot or a program wrote
//! (a card's title, why a run failed, what's asked) comes after them in one
//! fence (§16.1), each line named by what it's of.

use super::untrusted;
use crate::asks;
use crate::host::FactoryHost;
use crate::runs::{linked, trust};
use forge_core::Slug;
use forge_core::approval::Ask;
use forge_core::board::Who;
use forge_core::config::Factory;
use forge_core::redact::Redactor;
use forge_core::run::{RunStatus, WaitReason};
use forge_core::text::{in_a_line, start};
use forge_store::approvals::{self, Approval};
use forge_store::cards::{self, Authors, Card};
use forge_store::runs::{self, Run};
use forge_store::{Connection, StoreError};
use std::fmt::Write as _;

/// The most of its cards told, and of its runs and asks.
const MAX_CARDS: usize = 10;
const MAX_GOING: usize = 5;
/// How many of its runs that ended are told.
const LAST_ENDED: u32 = 3;
/// The most of a text someone wrote, such as a title.
const MAX_TEXT: usize = 160;

/// What Forge knows of a bot's work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtWork {
    pub text: String,
    /// What in it taints whoever reads it (spec §16.1).
    pub sources: Vec<String>,
}

/// What Forge knows of `bot`'s own work at `now_ms`, without `secrets`:
/// newest first, and bounded.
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
    let telling = Telling {
        factory,
        now_ms,
        secrets,
        facts: String::new(),
        written: Vec::new(),
        sources: Vec::new(),
    };
    Ok(telling.all(bot, &known))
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
        let mut asks = Vec::new();
        for ask in approvals::pending_of(conn, bot.as_str())? {
            let tainted = match ask.run_id.as_deref() {
                Some(run) => runs::tainted(conn, run)?,
                None => false,
            };
            asks.push((ask, tainted));
        }
        Ok(Self {
            cards: open,
            going: runs::going_of(conn, bot.as_str())?,
            ended: runs::last_ended_of(conn, bot.as_str(), LAST_ENDED)?,
            asks,
        })
    }
}

/// The telling of it, as it's written.
struct Telling<'a> {
    factory: &'a Factory,
    now_ms: i64,
    secrets: &'a Redactor,
    /// Forge's own words.
    facts: String,
    /// What others wrote, a line each.
    written: Vec<String>,
    sources: Vec<String>,
}

impl Telling<'_> {
    fn all(mut self, bot: &Slug, known: &Known) -> AtWork {
        let shown = &known.cards[..known.cards.len().min(MAX_CARDS)];
        let lines = shown.iter().map(|(card, by)| self.card(card, by)).collect();
        self.list("Cards that aren't done", lines, known.cards.len());
        let title_tainted = shown.iter().map(|(card, _)| card);
        self.sources.extend(trust::of_cards(title_tainted));

        // One that was cut off goes on only once you say so.
        let (cut_off, going): (Vec<&Run>, Vec<&Run>) = known
            .going
            .iter()
            .partition(|run| waits_to_be_resumed(run.status));
        let shown = going.iter().take(MAX_GOING);
        let lines = shown.map(|run| self.going(run)).collect();
        self.list("Runs going on now", lines, going.len());

        let lines = known.ended.iter().map(|run| self.ended(run)).collect();
        self.list("Last runs that ended", lines, known.ended.len());

        let shown = cut_off.iter().take(MAX_GOING);
        let mut lines: Vec<String> = shown.map(|run| self.cut_off(run)).collect();
        let room = MAX_GOING - lines.len();
        let shown = known.asks.iter().take(room);
        lines.extend(shown.map(|(ask, tainted)| self.ask(bot, ask, *tainted)));
        let all = cut_off.len() + known.asks.len();
        self.list("What waits for the person", lines, all);

        let mut text = self.facts;
        if !self.written.is_empty() {
            let _ = write!(
                text,
                "\nWhat bots and programs wrote of these. {}",
                untrusted(&self.written.join("\n"))
            );
        }
        AtWork {
            text: text.trim_end().to_string(),
            sources: self.sources,
        }
    }

    /// A list of Forge's facts: `lines`, the newest of `all`.
    fn list(&mut self, of: &str, lines: Vec<String>, all: usize) {
        if lines.is_empty() {
            let _ = writeln!(self.facts, "{of}: none.");
            return;
        }
        let _ = writeln!(self.facts, "{of}, newest first:");
        let more = all - lines.len();
        for line in lines {
            let _ = writeln!(self.facts, "- {line}");
        }
        if more > 0 {
            let _ = writeln!(self.facts, "- and {more} more");
        }
    }

    /// What someone else than Forge wrote of `what`.
    fn wrote(&mut self, what: &str, text: &str) {
        let text = self.one_line(text);
        self.written.push(format!("{what}: {text}"));
    }

    /// `text` on one line, without secrets, and no longer than it needs to
    /// be to know it by.
    fn one_line(&self, text: &str) -> String {
        start(&in_a_line(&self.secrets.redact(text)), MAX_TEXT)
    }

    fn card(&mut self, card: &Card, by: &Authors) -> String {
        let column = self.factory.columns(card.project.as_deref());
        let column = &column.shown(&card.place()).name;
        let on = match &card.project {
            Some(project) => format!("on project `{project}`"),
            None => "on the factory's own board".into(),
        };
        let number = card.number;
        let title = if let Who::Bot(_) = by.title {
            self.wrote(&format!("title of card #{number}"), &card.title);
            String::new()
        } else {
            format!(" \"{}\"", self.one_line(&card.title))
        };
        format!("card #{number}{title}, in the column {column} {on}")
    }

    fn going(&self, run: &Run) -> String {
        let how = match (run.status, run.wait_reason) {
            (RunStatus::Waiting, Some(reason)) => match reason {
                WaitReason::Permission | WaitReason::Gate | WaitReason::Budget => {
                    "waits for the person's answer"
                }
                WaitReason::Question => "waits for another bot's answer",
                WaitReason::Provider => "waits for Claude to be available",
                WaitReason::Start => "waits for Claude Code to start",
            },
            (RunStatus::Queued, _) => "waits for its turn",
            _ => "is running",
        };
        let since = self.ago(run.created_at_ms);
        format!("run #{}{} {how}; it was asked {since}", run.number, on(run))
    }

    fn ended(&mut self, run: &Run) -> String {
        let how = match run.status {
            RunStatus::Completed => "completed",
            RunStatus::Failed => "failed",
            RunStatus::Rejected => "was rejected",
            _ => "was stopped",
        };
        if let Some(why) = run.error.as_deref() {
            self.wrote(&format!("why run #{} {how}", run.number), why);
            if run.tainted {
                self.sources.push(format!(
                    "how run #{} ended, which had read untrusted content",
                    run.number
                ));
            }
        }
        let when = self.ago(run.finished_at_ms.unwrap_or(run.updated_at_ms));
        format!("run #{}{} {how} {when}", run.number, on(run))
    }

    fn cut_off(&self, run: &Run) -> String {
        let since = self.ago(run.updated_at_ms);
        format!(
            "run #{}{} was cut off {since}, and goes on once the person resumes it",
            run.number,
            on(run)
        )
    }

    fn ask(&mut self, bot: &Slug, asked: &Approval, tainted: bool) -> String {
        let id = asked.id;
        let what = what_is_asked(bot, &asked.ask, self.secrets);
        self.wrote(&format!("ask {id}"), &what);
        if tainted {
            self.sources
                .push(format!("ask {id}, written after reading untrusted content"));
        }
        format!("ask {id}, made {}", self.ago(asked.created_at_ms))
    }

    /// How long before now `then_ms` was, in the largest whole unit.
    fn ago(&self, then_ms: i64) -> String {
        const MINUTE: i64 = 60_000;
        const HOUR: i64 = 60 * MINUTE;
        const DAY: i64 = 24 * HOUR;
        let passed = self.now_ms - then_ms;
        let (n, unit) = match passed {
            ..MINUTE => return "just now".into(),
            MINUTE..HOUR => (passed / MINUTE, "minute"),
            HOUR..DAY => (passed / HOUR, "hour"),
            _ => (passed / DAY, "day"),
        };
        let s = if n == 1 { "" } else { "s" };
        format!("{n} {unit}{s} ago")
    }
}

/// Whether a run at `status` goes on only once you resume it.
fn waits_to_be_resumed(status: RunStatus) -> bool {
    matches!(status, RunStatus::Suspended | RunStatus::Interrupted)
}

/// ` on card #12`, for a card's own run.
fn on(run: &Run) -> String {
    let on = run.card.map(|card| format!(" on card #{card}"));
    on.unwrap_or_default()
}

/// What `bot` asks you with `ask`, on a line.
fn what_is_asked(bot: &Slug, ask: &Ask, secrets: &Redactor) -> String {
    match ask {
        Ask::Permission(a) => asks::asking(bot.as_str(), a, secrets),
        Ask::Budget(a) => format!("{bot} reached {} and asks for {}", a.reached, a.more),
        Ask::Mention(a) => format!("{bot} wrote to the person: {}", a.text),
        Ask::RunStart(a) => format!("{bot} asks {} for work: {}", a.bot, a.text),
        Ask::Proposal(a) => format!("{bot} proposes the rules {}", a.rules.join(", ")),
        Ask::SkillChange(a) => {
            format!(
                "{bot} proposes a change to the skill {}: {}",
                a.skill, a.reason
            )
        }
        Ask::Brief(a) => format!("{bot} proposes the brief {}: {}", a.name, a.reason),
        Ask::Term(a) => format!("{bot} proposes the term {}: {}", a.term, a.reason),
        Ask::Decision(a) => format!("{bot} proposes the decision {}: {}", a.name, a.reason),
        Ask::Trust(a) => format!("the file {} changed", a.path),
        Ask::McpTools(a) => format!("the tools of the MCP server {}", a.server),
        Ask::Gate(a) => format!("a gate of the workflow {}, run #{}", a.workflow, a.run),
    }
}
