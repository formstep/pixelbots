//! How the whole factory is doing, for the bot that leads it (ADR 48): what
//! needs a look, what goes on, what waits for the person, each board, what
//! got done, what's next and what's switched off. It's made from the store
//! and the config each time it's asked for, by no model, and none of it is
//! kept.
//!
//! Reading it taints nobody (spec §16.1): what was written after reading
//! untrusted content is left out, and its number and state stand there
//! alone.

mod known;

use super::telling::{Outside, Telling, ended, lasted, on, stands};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::mcp;
use crate::routines::Here;
use crate::runs::trust;
use forge_core::Slug;
use forge_core::board::{Column, Who};
use forge_core::config::Factory;
use forge_core::conversation::ChatMessage;
use forge_core::redact::Redactor;
use forge_core::routine::{Action, Routine, Switch};
use forge_core::run::RunMode;
use forge_store::StoreError;
use forge_store::approvals::Approval;
use forge_store::cards::{Authors, Card, Moved};
use forge_store::messages::Message;
use forge_store::projects::Projects;
use forge_store::runs::Run;
use forge_text::markup::gist;
use known::{Ended, Few, Going, Known, Since, Waits, Wanted};
use serde::Deserialize;

/// How the lead's runs open, before the overview itself.
const OPENING: &str = "forge: How the factory is now, for you, who leads it. Forge worked it out as \
    this run started; `factory_overview` gives you the whole of it, as it is when you call it.";

/// One part of the overview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    /// Each board's open cards.
    Board,
    /// What needs a look, what goes on now and what got done.
    Runs,
    /// What waits for the person.
    Waiting,
    /// What's due, and what's paused or switched off.
    Next,
}

impl Part {
    pub const ALL: [Self; 4] = [Self::Board, Self::Runs, Self::Waiting, Self::Next];

    pub fn name(self) -> &'static str {
        match self {
            Self::Board => "board",
            Self::Runs => "runs",
            Self::Waiting => "waiting",
            Self::Next => "next",
        }
    }
}

/// How much of the overview is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shown {
    /// What a run opens with: what changed since the lead's last run, then
    /// the newest of each part, with a board's cards only counted.
    Short,
    Whole,
    Only(Part),
}

impl Shown {
    fn has(self, part: Part) -> bool {
        match self {
            Self::Short | Self::Whole => true,
            Self::Only(only) => only == part,
        }
    }

    fn most(self) -> Most {
        match self {
            Self::Short => SHORT,
            Self::Whole | Self::Only(_) => WHOLE,
        }
    }
}

/// The most lines told of each.
#[derive(Debug, Clone, Copy)]
struct Most {
    /// Of each kind of change since the lead's last run.
    changed: usize,
    failed: usize,
    /// Of routines that switched themselves off, of servers that don't work,
    /// and of routines you switched off.
    off: usize,
    going: usize,
    waits: usize,
    boards: usize,
    /// In one column of a board.
    cards: usize,
    done: usize,
    due: usize,
}

const SHORT: Most = Most {
    changed: 4,
    failed: 4,
    off: 3,
    going: 6,
    waits: 5,
    boards: 6,
    cards: 0,
    done: 4,
    due: 2,
};

const WHOLE: Most = Most {
    changed: 0,
    failed: 8,
    off: 8,
    going: 12,
    waits: 12,
    boards: 12,
    cards: 8,
    done: 12,
    due: 5,
};

/// Whether `run` is one of the factory's lead.
pub fn leads(factory: &Factory, run: &Run) -> bool {
    factory.team().lead.as_str() == run.bot
}

/// What `run` opens with, if it's one of the lead's that does: any but its
/// answer to another bot, one that passes findings on, which is about those
/// alone, and one of a setup, from when bots had them.
pub async fn opening(
    daemon: &Daemon,
    host: &FactoryHost,
    factory: &Factory,
    run: &Run,
    secrets: &Redactor,
) -> Result<Option<ChatMessage>, StoreError> {
    let opens = match run.mode {
        RunMode::Interactive | RunMode::Automated | RunMode::WorkflowStep | RunMode::RollCall => {
            true
        }
        RunMode::Question | RunMode::Setup | RunMode::Onboarding => false,
    };
    if !opens || run.passes_findings_on() || !leads(factory, run) {
        return Ok(None);
    }
    let now = tell(daemon, host, factory, run, Shown::Short, secrets).await?;
    Ok(Some(ChatMessage::user(format!("{OPENING}\n{now}"))))
}

/// Whether `message` is what [`opening`] gave a run.
pub fn is_opening(message: &ChatMessage) -> bool {
    message.content.starts_with(OPENING)
}

/// The overview as `factory_overview` gives it to `run`: whole, or one part,
/// with `secrets` out of all of it but Forge's label and fence.
pub async fn overview(
    daemon: &Daemon,
    host: &FactoryHost,
    factory: &Factory,
    run: &Run,
    part: Option<Part>,
    secrets: &Redactor,
) -> Result<String, StoreError> {
    let shown = part.map_or(Shown::Whole, Shown::Only);
    tell(daemon, host, factory, run, shown, secrets).await
}

async fn tell(
    daemon: &Daemon,
    host: &FactoryHost,
    factory: &Factory,
    run: &Run,
    shown: Shown,
    secrets: &Redactor,
) -> Result<String, StoreError> {
    let (here, now_ms) = (&daemon.cfg.here, daemon.now_ms());
    let lead = Slug::new(run.bot.as_str())
        .map_err(|e| StoreError::Corrupt(format!("bot `{}`: {e}", run.bot)))?;
    let routines = factory.routines.values();
    let wanted = Wanted {
        most: shown.most(),
        now_ms,
        today_ms: here.day_began(now_ms),
        reader: run.id.clone(),
        lead,
        routines: routines
            .map(|r| (r.name.clone(), r.first_switch()))
            .collect(),
    };
    let known = host.store.read(move |c| Known::read(c, &wanted)).await?;
    let telling = Telling::new(now_ms, secrets, Outside::LeftOut);
    let mut servers = Vec::new();
    for server in factory.mcp.values() {
        if !mcp::connected(daemon, host, server) {
            servers.push(format!(
                "the MCP server `{}` isn't connected on this Mac",
                telling.name(server.id.as_str())
            ));
        } else if mcp::status(daemon, host, server).await.last_error.is_some() {
            servers.push(format!(
                "the MCP server `{}` failed when it was last used",
                telling.name(server.id.as_str())
            ));
        }
    }
    let projects = host.projects();
    let overview = Overview {
        factory,
        projects: &projects,
        here,
        shown,
        most: shown.most(),
        telling,
    };
    Ok(overview.told(&known, servers))
}

/// The overview as it's told.
struct Overview<'a> {
    factory: &'a Factory,
    projects: &'a Projects,
    here: &'a Here,
    shown: Shown,
    most: Most,
    telling: Telling<'a>,
}

impl Overview<'_> {
    fn told(mut self, known: &Known, servers: Vec<String>) -> String {
        let now = self.at(self.telling.now_ms);
        self.telling.line(&format!("It's {now} here."));
        if let Some(since) = &known.since {
            self.changed(since);
        }
        if self.shown.has(Part::Runs) {
            self.troubles(known, servers);
            self.going(&known.going);
        }
        if self.shown.has(Part::Waiting) {
            let lines = known.waits.shown.iter().map(|w| self.waits(w)).collect();
            let all = known.waits.all;
            self.telling.newest("What waits for the person", lines, all);
        }
        if self.shown.has(Part::Board) {
            self.boards(&known.open);
        }
        if self.shown.has(Part::Runs) {
            let lines = known.done.shown.iter().map(|run| self.ended(run)).collect();
            let all = known.done.all;
            self.telling
                .newest("Ended in the last 24 hours", lines, all);
        }
        if self.shown.has(Part::Next) {
            self.due(known);
            self.switched_off(known);
        }
        self.telling.told().0
    }

    /// A moment as a clock here shows it.
    fn at(&self, ms: i64) -> String {
        let at = jiff::Timestamp::from_millisecond(ms).unwrap_or_default();
        let at = at.to_zoned(self.here.zone.clone());
        at.strftime("%Y-%m-%d %H:%M").to_string()
    }

    /// `run #12 of qa on card #3`.
    fn named(&self, run: &Run) -> String {
        let bot = self.telling.name(&run.bot);
        format!("run #{} of {bot}{}", run.number, on(run.card))
    }

    fn is_spent(&self, known: &Known) -> bool {
        known.used_today >= self.factory.forge.budgets.daily_tokens
    }

    fn changed(&mut self, since: &Since) {
        let moved = since.moved.shown.iter().map(|moved| self.moved(moved));
        let mut lines: Vec<String> = moved.collect();
        lines.extend(since.runs.shown.iter().map(|run| self.ended(run)));
        let asks = since.asks.shown.iter();
        lines.extend(asks.map(|(ask, tainted)| self.ask(ask, *tainted)));
        let all = since.moved.all + since.runs.all + since.asks.all;
        let when = self.telling.ago(since.ended_ms);
        let what = format!("Changed since your last run ended, {when}");
        self.telling.list(&what, "", lines, all);
    }

    fn moved(&mut self, (moved, by): &(Moved, Authors)) -> String {
        let (name, left_out) = self.telling.card(&moved.card, by);
        let columns = self.projects.columns(&moved.card.project);
        let to = self.telling.name(&columns.shown(&moved.card.spot()).name);
        let from = moved.from.as_ref().map(|from| &columns.shown(from).name);
        let from = from.map(|from| self.telling.name(from));
        let from = from.map_or_else(String::new, |from| format!(" from {from}"));
        let when = self.telling.ago(moved.at_ms);
        format!("{name} moved{from} to {to} {when}{left_out}")
    }

    /// What went wrong and isn't put right: ADR 41's rule for a run, a
    /// routine that switched itself off, a server that doesn't work, and the
    /// day's budget.
    fn troubles(&mut self, known: &Known, servers: Vec<String>) {
        let mut lines = Vec::new();
        if self.is_spent(known) {
            let most = self.factory.forge.budgets.daily_tokens;
            lines.push(format!(
                "the factory's runs used {} tokens today, of {most} a day, so routines start \
                 nothing more until tomorrow",
                known.used_today
            ));
        }
        let mut all = lines.len() + known.failed.all;
        for run in &known.failed.shown {
            let left_out = self.telling.why(run, ended(run));
            let when = self.telling.ago(run.updated_at_ms);
            lines.push(format!("{} failed {when}{left_out}", self.named(run)));
        }
        let tripped = named_with(known, Switch::Tripped);
        let tripped = tripped.map(|name| {
            let name = self.telling.name(name.as_str());
            format!("the routine `{name}` switched itself off, as its runs failed in a row")
        });
        for others in [tripped.collect(), servers] {
            all += others.len();
            lines.extend(others.into_iter().take(self.most.off));
        }
        self.telling.list("Needs a look", "", lines, all);
    }

    fn going(&mut self, going: &Few<Going>) {
        let lines = going.shown.iter().map(|going| match going {
            Going::Run(run, message) => {
                let asked = message.as_ref().map(|m| self.asked(run, m));
                let since = self.telling.ago(run.created_at_ms);
                let (name, how) = (self.named(run), stands(run));
                format!(
                    "{name} {how}; it was asked {since}{}",
                    asked.unwrap_or_default()
                )
            }
            Going::Workflow(run) => format!(
                "workflow run #{} of `{}`{} is running; it started {}",
                run.number,
                self.telling.name(&run.workflow),
                on(run.card),
                self.telling.ago(run.started_at_ms)
            ),
        });
        let lines = lines.collect();
        self.telling.newest("Going on now", lines, going.all);
    }

    /// What `message` asked of `run`.
    fn asked(&mut self, run: &Run, message: &Message) -> String {
        let tainted = trust::of_messages([message]).pop();
        if message.author_kind == "you" && tainted.is_none() {
            return format!(": \"{}\"", self.telling.one_line(&message.text));
        }
        let what = format!("what run #{} was asked", run.number);
        self.telling.wrote(&what, &message.text, tainted).into()
    }

    fn waits(&mut self, waits: &Waits) -> String {
        match waits {
            Waits::Ask(ask, tainted) => self.ask(ask, *tainted),
            Waits::CutOff(run) => {
                let of = format!(" of {}", self.telling.name(&run.bot));
                self.telling.cut_off(run, &of)
            }
            Waits::Paused(run) => format!(
                "workflow run #{} of `{}`{} was paused {}, and goes on once the person resumes it",
                run.number,
                self.telling.name(&run.workflow),
                on(run.card),
                self.telling.ago(run.updated_at_ms)
            ),
        }
    }

    fn ask(&mut self, asked: &Approval, tainted: bool) -> String {
        let (id, by) = (asked.id, &asked.requested_by);
        let left_out = self.telling.ask(id, by, &asked.ask, tainted);
        let when = self.telling.ago(asked.created_at_ms);
        let by = self.telling.name(by);
        format!("ask {id} of {by} ({}), made {when}{left_out}", asked.kind())
    }

    /// A run that ended, with why, or else the first sentence of what its
    /// bot wrote last.
    fn ended(&mut self, (run, said): &Ended) -> String {
        let how = ended(run);
        let left_out = match said {
            Some(said) if run.error.is_none() => {
                let tainted = trust::of_run(run);
                // Cleared while it's as it was written: a mark taken off, or
                // a cut, could leave a secret nobody knows again.
                let secrets = self.telling.secrets;
                match gist(&secrets.redact(said)) {
                    Some(gist) => {
                        let what = format!("what run #{} said", run.number);
                        let sentence = secrets.told(&gist.words, said);
                        self.telling.wrote(&what, &sentence, tainted)
                    }
                    None => "",
                }
            }
            _ => self.telling.why(run, how),
        };
        let when = run.finished_at_ms.unwrap_or(run.updated_at_ms);
        let when = self.telling.ago(when);
        format!("{} {how} {when}{left_out}", self.named(run))
    }

    /// Each board that has open cards: the main project's, then the others'
    /// by name.
    fn boards(&mut self, open: &[(Card, Authors)]) {
        let main = self.projects.main().name.as_str();
        let mut boards: Vec<&str> = open.iter().map(|(c, _)| c.project.as_str()).collect();
        boards.sort_unstable_by_key(|board| (*board != main, *board));
        boards.dedup();
        let shown = boards.iter().take(self.most.boards);
        if self.shown == Shown::Short || boards.is_empty() {
            let lines = shown.map(|board| self.counted(board, open)).collect();
            self.telling.list("Open cards", "", lines, boards.len());
            return;
        }
        for &board in shown {
            self.board(board, open);
        }
        if boards.len() > self.most.boards {
            let more = boards.len() - self.most.boards;
            self.telling
                .line(&format!("And {more} more boards with open cards."));
        }
    }

    /// The open cards of `board` in each of its columns that has any.
    fn columns<'c>(
        &self,
        board: &str,
        open: &'c [(Card, Authors)],
    ) -> Vec<(String, Vec<&'c (Card, Authors)>)> {
        let columns = self.projects.columns(board);
        let in_column = |id: &str| {
            let here = |(card, _): &&(Card, Authors)| {
                card.project == board && columns.shown(&card.spot()).id.as_str() == id
            };
            open.iter().filter(here).collect::<Vec<_>>()
        };
        let held = columns
            .iter()
            .filter(|column| column.acts_as != Column::Done);
        held.map(|column| (column.name.clone(), in_column(column.id.as_str())))
            .filter(|(_, cards)| !cards.is_empty())
            .collect()
    }

    fn counted(&self, board: &str, open: &[(Card, Authors)]) -> String {
        let columns = self.columns(board, open).into_iter();
        let counts =
            columns.map(|(name, cards)| format!("{} in {}", cards.len(), self.telling.name(&name)));
        let counts: Vec<_> = counts.collect();
        let board = self.telling.name(board);
        format!("project `{board}`'s board: {}", counts.join(", "))
    }

    fn board(&mut self, board: &str, open: &[(Card, Authors)]) {
        for (name, cards) in self.columns(board, open) {
            let shown = cards.iter().take(self.most.cards);
            let lines = shown.map(|(card, by)| {
                let (name, left_out) = self.telling.card(card, by);
                let whose = match &card.assignee {
                    Some(Who::Bot(bot)) => {
                        format!("its bot is {}", self.telling.name(bot.as_str()))
                    }
                    Some(Who::You) => "it's the person's".into(),
                    Some(Who::Forge) | None => "nobody is assigned".into(),
                };
                format!("{name}; {whose}{left_out}")
            });
            let lines = lines.collect();
            let (name, board) = (self.telling.name(&name), self.telling.name(board));
            let of = format!("In {name} on project `{board}`'s board");
            self.telling.newest(&of, lines, cards.len());
        }
    }

    /// The routines a schedule starts next, by ADR 41's rule: none that's
    /// off, while all are paused, on a Mac that doesn't run them, or today
    /// once the budget is used.
    fn due(&mut self, known: &Known) {
        let host = self.factory.forge.routines.host.as_deref();
        let start = self.here.is(host) && known.paused_ms.is_none();
        let now_ms = self.telling.now_ms;
        let today = self.here.day_began(now_ms);
        let spent = self.is_spent(known);
        let next = |name: &Slug| {
            let routine = self.factory.routines.get(name)?;
            let at = self.here.next(routine, now_ms)?;
            let not_today = spent && self.here.day_began(at) == today;
            (start && !not_today).then_some((at, routine))
        };
        let mut due: Vec<(i64, &Routine)> =
            named_with(known, Switch::On).filter_map(next).collect();
        due.sort_by_key(|(at, routine)| (*at, routine.name.clone()));
        let shown = due.iter().take(self.most.due).map(|(at, routine)| {
            let wait = lasted(at - now_ms).unwrap_or_else(|| "less than a minute".into());
            let name = self.telling.name(routine.name.as_str());
            let starts = match &routine.action {
                Action::Bot(bot) => self.telling.name(bot.as_str()),
                Action::Workflow(workflow) => {
                    format!("the workflow `{}`", self.telling.name(workflow.as_str()))
                }
            };
            format!(
                "the routine `{name}` starts {starts} at {}, in {wait}",
                self.at(*at)
            )
        });
        let lines = shown.collect();
        self.telling
            .list("Due next", ", the first one first", lines, due.len());
    }

    fn switched_off(&mut self, known: &Known) {
        let mut lines = Vec::new();
        if let Some(paused_ms) = known.paused_ms {
            let when = self.telling.ago(paused_ms);
            lines.push(format!("every routine was paused {when}"));
        }
        let host = self.factory.forge.routines.host.as_deref();
        if !known.switches.is_empty() && !self.here.is(host) {
            lines.push(match host {
                Some(host) => format!(
                    "the factory's routines run on {}, not on this Mac",
                    self.telling.one_line(host)
                ),
                None => "no Mac runs the factory's routines: forge.toml names none".into(),
            });
        }
        let off = named_with(known, Switch::Off);
        let off: Vec<String> = off
            .map(|name| self.telling.name(name.as_str()))
            .map(|name| format!("the routine `{name}` is switched off"))
            .collect();
        let all = lines.len() + off.len();
        lines.extend(off.into_iter().take(self.most.off));
        self.telling.list("Paused or switched off", "", lines, all);
    }
}

/// The routines that are switched `to`, by name.
fn named_with(known: &Known, to: Switch) -> impl Iterator<Item = &Slug> {
    let switched = known.switches.iter().filter(move |(_, now)| *now == to);
    switched.map(|(name, _)| name)
}

#[cfg(test)]
mod tests;
