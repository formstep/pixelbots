//! One message of a chat as rows (spec §17.4): yours with a thick bar down
//! its left, a bot's under its face and its name, Forge's notices in one
//! muted line each, a reply being written and a bot at work. What a
//! message's own words look like is [`words`](super::super::words)'s to say,
//! and which stands after which [`talk`](super::talk)'s.

use super::first_row::by_first_row;
use super::flow::Stack;
use super::laid::Said;
use super::{HANG, Theme, UNDER, arrival, shell, steps};
use crate::replies::Stream;
use crate::tui::activity::ToolCall;
use crate::tui::app::App;
use crate::tui::card_page::Unread;
use crate::tui::details::Level;
use crate::tui::messages::Entry;
use crate::tui::notices::Command;
use crate::tui::view::avatar::{self, Look};
use crate::tui::view::rows::Row;
use crate::tui::view::text::{wrap, wrap_under};
use crate::tui::view::words::{Words, mine};
use forge::columns::wide;
use forge::text::{clean, one_line};
use forge::when::clock;
use forge_proto::{RunStatus, RunSummary};
use forge_text::markup::Reply;
use ratatui::style::Modifier;
use ratatui::text::Span;
use std::rc::Rc;

/// What `bot` wrote at `ts_ms`, as the chat draws a message, in rows `width`
/// wide after the columns marks hang in.
pub(in crate::tui::view) fn written(
    app: &App,
    t: &Theme,
    (bot, ts_ms): (&str, i64),
    text: &str,
    width: usize,
) -> Vec<Row> {
    let page = Page {
        app,
        t,
        width,
        level: Level::Overview,
    };
    let mut rows = vec![Row::new(0, page.head(bot, ts_ms))];
    rows.extend_from_slice(&page.said(text, Said::ByBot(Reply::Whole)));
    rows
}

/// Forge's own `text` with who says it and when.
fn says(ts_ms: i64, text: &str) -> String {
    format!("forge {} · {text}", clock(ts_ms))
}

/// `bot`'s face, looking around, and what goes on: a row in the place of a
/// message's head that doesn't name the bot.
pub(super) fn busy_with(app: &App, t: &Theme, bot: &str, what: &'static str) -> Row {
    let face = avatar::small(app, t, bot, Look::Around);
    Row::new(0, vec![face, Span::raw(" "), Span::styled(what, t.muted)])
}

/// A message's rows.
pub(super) struct Block {
    pub rows: Stack,
    /// The rows at its top that say who wrote it. They can go when an older
    /// message of the same run comes above it.
    pub head: usize,
    /// Whether you wrote it: `^p` and `^n` stop at it.
    pub yours: bool,
}

impl Block {
    /// Rows that nobody but you wrote.
    pub fn of_yours(rows: Stack) -> Self {
        Self {
            rows,
            head: 0,
            yours: true,
        }
    }

    /// Rows of another's, `head` of them saying whose.
    fn of_others(rows: Stack, head: usize) -> Self {
        Self {
            rows,
            head,
            yours: false,
        }
    }
}

impl From<Stack> for Block {
    fn from(rows: Stack) -> Self {
        Self::of_others(rows, 0)
    }
}

impl From<Vec<Row>> for Block {
    fn from(rows: Vec<Row>) -> Self {
        Stack::from(rows).into()
    }
}

/// What the messages are laid out on.
pub(super) struct Page<'a> {
    pub app: &'a App,
    pub t: &'a Theme,
    /// Columns for text, right of the marks.
    pub width: usize,
    /// How much of a run's machinery shows.
    pub level: Level,
}

impl Page<'_> {
    /// What a message says, each card it names that the board has drawn
    /// as a link (spec §6.2), and your name marked in a bot's.
    pub fn said(&self, text: &str, by: Said) -> Rc<[Row]> {
        // Cards are named by the message as written: where the wrap cuts
        // a long word or parts `run` from its number, no card appears.
        let links = self.app.links(text);
        let you = match by {
            Said::ByBot(_) => self.app.you_in(text),
            Said::ByYou | Said::OnACard => Vec::new(),
        };
        let words = Words {
            text,
            links,
            you,
            t: self.t,
            width: self.width,
        };
        self.app.laid.rows(words, by)
    }

    /// Forge's own notice: one compact muted line (mockup `Main`).
    pub fn notice(&self, index: usize, e: &Entry) -> Block {
        if let Some(at) = e.limit_resets_at_ms {
            let (state, rest) = self.app.limit_reached(at);
            return arrival::stated((state, self.t.muted), &rest, self.t, self.width).into();
        }
        let Some(shown) = self.app.notice(index) else {
            return Vec::new().into();
        };
        let line = says(e.ts_ms, &shown.text);
        let line = match shown.command {
            Command::Whole => line,
            Command::FirstRow => by_first_row(&line, self.notice_width()),
        };
        self.muted(&line).into()
    }

    /// Why what was said here didn't load, whole.
    pub fn unread(&self, e: &Entry) -> Block {
        let says = format!("what was said didn't load: {}", one_line(&e.text));
        let lines = wrap_under("× ", &says, self.width).into_iter();
        let rows = lines.map(|line| Row::text(HANG, line, self.t.bad));
        rows.collect::<Vec<_>>().into()
    }

    /// What Forge says of a card's work; nothing if `e` isn't that.
    pub fn news(&self, e: &Entry) -> Block {
        let Some(news) = &e.news else {
            return Vec::new().into();
        };
        arrival::news(news, e.ts_ms, self.t, self.width, (self.level, " · v")).into()
    }

    /// Forge's own `text`, as one of its notices.
    pub fn forge_says(&self, ts_ms: i64, text: &str) -> Vec<Row> {
        self.muted(&says(ts_ms, text))
    }

    /// The columns a notice's rows have.
    fn notice_width(&self) -> usize {
        self.width.saturating_sub(usize::from(HANG))
    }

    /// A notice's `line` in rows.
    fn muted(&self, line: &str) -> Vec<Row> {
        // The rows after its first are set in, so two notices in a row are
        // told apart.
        let lines = wrap(line, self.notice_width());
        let indents = std::iter::once(HANG).chain(std::iter::repeat(UNDER));
        let rows = indents.zip(lines);
        rows.map(|(indent, line)| Row::text(indent, line, self.t.muted))
            .collect()
    }

    /// The head over what you wrote: `you` in the accent, on the edge bots'
    /// names are on.
    pub fn your_head(&self, ts_ms: i64) -> Vec<Span<'static>> {
        let you = Span::styled("you", self.t.accent.add_modifier(Modifier::BOLD));
        std::iter::once(you).chain(self.at(ts_ms)).collect()
    }

    /// When a message was written, after the name over it: a detail.
    fn at(&self, ts_ms: i64) -> Option<Span<'static>> {
        let at = || Span::styled(format!(" {}", clock(ts_ms)), self.t.muted);
        self.details().then(at)
    }

    /// Your message, and in its head when a bot will read it, if it's
    /// `unread`: without the bot's name where that doesn't fit, as the facts
    /// over the page have it.
    pub fn yours(&self, e: &Entry, unread: Option<&Unread>) -> Block {
        let mut head = self.your_head(e.ts_ms);
        if let Some(unread) = unread {
            let used: usize = head.iter().map(Span::width).sum();
            let whole = clean(&format!(" · {} reads it {}", unread.bot, unread.when));
            let says = if used + wide(&whole) <= self.width {
                whole
            } else {
                format!(" · read {}", unread.when)
            };
            head.push(Span::styled(says, self.t.muted));
        }
        if e.hidden {
            head.push(Span::styled(
                " · hidden from bots · /share shows it",
                self.t.muted,
            ));
        }
        let mut rows = Stack::from(vec![mine(self.t, head)]);
        rows.share(self.said(&e.text, Said::ByYou));
        Block::of_yours(rows)
    }

    /// A command you ran with `!`, and what it printed.
    pub fn shell(&self, e: &Entry) -> Block {
        shell::block(e, self.t, self.width, self.level)
    }

    /// Who a bot's message is by, and with details when it wrote it.
    pub fn head(&self, bot: &str, ts_ms: i64) -> Vec<Span<'static>> {
        let mut head = Vec::from(avatar::named(self.app, self.t, bot, Look::Still));
        head.extend(self.at(ts_ms));
        head
    }

    /// The head over what `bot` wrote or did in the run numbered `run`.
    fn head_of_run(&self, bot: &str, ts_ms: i64, run: Option<u64>) -> Row {
        let mut head = self.head(bot, ts_ms);
        if let Some(n) = run.filter(|_| self.details()) {
            head.push(Span::styled(format!(" · run #{n}"), self.t.muted));
        }
        Row::new(0, head)
    }

    /// A bot's message: its face and its name, when and in which run,
    /// unless it `goes_on` from the one above, then what it wrote and the
    /// `calls` it made after that, which are the ones to show.
    pub fn reply(&self, e: &Entry, calls: &[&ToolCall], goes_on: bool) -> Block {
        let mut rows = Stack::default();
        if !goes_on {
            let run = e.run_id.as_deref();
            let run = run.and_then(|id| self.app.run_number(id));
            rows.push(self.head_of_run(&e.author, e.ts_ms, run));
        }
        let head = rows.len();
        let says = !e.text.trim().is_empty();
        if says {
            rows.share(self.said(&e.text, Said::ByBot(Reply::Whole)));
        }
        if says && !calls.is_empty() {
            rows.push(Row::blank());
        }
        rows.extend(steps::each(self.app, calls, self.t, HANG, self.width));
        Block::of_others(rows, head)
    }

    /// A run that ended without a word: whose and since when, and the
    /// `calls` to show.
    pub fn silent(&self, run: &RunSummary, calls: &[&ToolCall]) -> Block {
        let head = self.head_of_run(&run.bot, run.created_at_ms, Some(run.number));
        let mut rows = Stack::from(vec![head]);
        rows.extend(steps::each(self.app, calls, self.t, HANG, self.width));
        rows.into()
    }

    /// How `run` ended where it didn't by itself, as Forge says it under
    /// what the run wrote: that it failed and why, or that it was stopped.
    pub fn ended(&self, run: &RunSummary) -> Vec<Row> {
        let at = clock(run.updated_at_ms);
        let (how, rest) = match (run.status, &run.error) {
            (RunStatus::Failed, Some(why)) => ("× failed", format!(" {at} · {}", one_line(why))),
            (RunStatus::Failed, None) => ("× failed", format!(" {at}")),
            _ => ("■ stopped", format!(" {at}")),
        };
        arrival::stated((how, self.t.bad), &rest, self.t, self.width)
    }

    /// A reply being written: its bot's face looks around.
    pub fn stream(&self, s: &Stream, goes_on: bool) -> Block {
        let mut rows = Stack::default();
        if !goes_on {
            rows.push(self.busy(&s.bot, s.run, "writing"));
        }
        let head = rows.len();
        rows.share(self.said(s.text(), Said::ByBot(Reply::Writing)));
        Block::of_others(rows, head)
    }

    /// A run that works and writes nothing yet, so a quiet chat isn't taken
    /// for a stuck one.
    pub fn working(&self, run: &RunSummary, goes_on: bool) -> Block {
        let row = if goes_on {
            busy_with(self.app, self.t, &run.bot, "working…")
        } else {
            self.busy(&run.bot, run.number, "working")
        };
        vec![row].into()
    }

    /// The head over what a bot does now. Its face looks around, and the word
    /// says it to who sees one still frame.
    fn busy(&self, bot: &str, run: u64, doing: &str) -> Row {
        let mut head = Vec::from(avatar::named(self.app, self.t, bot, Look::Around));
        head.push(Span::styled(format!("  ● {doing}"), self.t.good));
        if self.details() {
            head.push(Span::styled(format!(" · run #{run}"), self.t.muted));
        }
        Row::new(0, head)
    }

    /// Whether the chat shows its details: each call and run numbers.
    pub fn details(&self) -> bool {
        self.level == Level::Details
    }
}
