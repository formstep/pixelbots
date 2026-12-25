//! One message of a chat as rows (spec §17.4): yours with a thick bar down
//! its left, a bot's under its spark and its name, Forge's notices in one
//! muted line each, a reply being written and a bot at work. What a
//! message's own words look like is [`words`](super::super::words)'s to say,
//! and which stands after which [`talk`](super::talk)'s.

use super::flow::Stack;
use super::laid::Said;
use super::{HANG, Theme, arrival, shell, steps};
use crate::replies::Stream;
use crate::tui::activity::ToolCall;
use crate::tui::app::App;
use crate::tui::details::Level;
use crate::tui::markup::Reply;
use crate::tui::messages::Entry;
use crate::tui::view::avatar;
use crate::tui::view::rows::Row;
use crate::tui::view::text::{clock, wrap};
use crate::tui::view::words::{Words, mine};
use forge::text::{clean, one_line};
use forge_proto::{RunStatus, RunSummary};
use ratatui::style::{Modifier, Style};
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
    let mut rows = vec![Row::new(0, page.head(bot, ts_ms).to_vec())];
    rows.extend_from_slice(&page.said(text, Said::ByBot(Reply::Whole)));
    rows
}

/// A message's rows.
pub(super) struct Block {
    pub rows: Stack,
    /// The rows at its top that say who wrote it. They can go when an older
    /// message of the same run comes above it.
    pub head: usize,
}

impl From<Vec<Row>> for Block {
    fn from(rows: Vec<Row>) -> Self {
        let rows = rows.into();
        Self { rows, head: 0 }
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
            Said::ByYou => Vec::new(),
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
        let Some(text) = self.app.notice(index) else {
            return Vec::new().into();
        };
        self.forge_says(e.ts_ms, &text).into()
    }

    /// What Forge says came of a card's work; nothing if `e` isn't that.
    pub fn news(&self, e: &Entry) -> Block {
        let Some(news) = &e.news else {
            return Vec::new().into();
        };
        arrival::news(news, e.ts_ms, self.t, self.width, (self.level, " · v")).into()
    }

    /// Forge's own `text`, as one of its notices.
    pub fn forge_says(&self, ts_ms: i64, text: &str) -> Vec<Row> {
        let line = format!("forge {} · {text}", clock(ts_ms));
        // The rows after its first are set in, so two notices in a row are
        // told apart.
        let lines = wrap(&line, self.width.saturating_sub(usize::from(HANG)));
        let indents = std::iter::once(HANG).chain(std::iter::repeat(HANG * 2));
        let rows = indents.zip(lines);
        rows.map(|(indent, line)| Row::text(indent, line, self.t.muted))
            .collect()
    }

    /// The head over what you wrote: `you` in the accent, on the edge bots'
    /// names are on.
    pub fn your_head(&self, ts_ms: i64) -> Vec<Span<'static>> {
        vec![
            Span::styled("you", self.t.accent.add_modifier(Modifier::BOLD)),
            Span::styled(format!(" {}", clock(ts_ms)), self.t.muted),
        ]
    }

    /// Your message, and in its head when a bot will read it, if it's
    /// `waiting` for one to.
    pub fn yours(&self, e: &Entry, waiting: Option<&str>) -> Block {
        let mut head = self.your_head(e.ts_ms);
        if let Some(when) = waiting {
            head.push(Span::styled(format!(" · {}", clean(when)), self.t.muted));
        }
        if e.hidden {
            head.push(Span::styled(
                " · hidden from bots · /share shows it",
                self.t.muted,
            ));
        }
        let mut rows = Stack::from(vec![mine(self.t, head)]);
        rows.share(self.said(&e.text, Said::ByYou));
        Block { rows, head: 0 }
    }

    /// A command you ran with `!`, and what it printed.
    pub fn shell(&self, e: &Entry) -> Block {
        shell::block(e, self.t, self.width, self.level)
    }

    /// Who a bot's message is by, and when it wrote it.
    pub fn head(&self, bot: &str, ts_ms: i64) -> [Span<'static>; 4] {
        [
            avatar::mark(self.app, self.t, bot),
            Span::raw(" "),
            Span::styled(self.app.shown_as(bot), self.name(bot)),
            Span::styled(format!(" {}", clock(ts_ms)), self.t.muted),
        ]
    }

    /// The head over what `bot` wrote or did in the run numbered `run`.
    fn head_of_run(&self, bot: &str, ts_ms: i64, run: Option<u64>) -> Row {
        let mut head = self.head(bot, ts_ms).to_vec();
        if let Some(n) = run.filter(|_| self.details()) {
            head.push(Span::styled(format!(" · run #{n}"), self.t.muted));
        }
        Row::new(0, head)
    }

    /// A bot's message: its spark and its name, when and in which run,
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
        rows.extend(steps::each(calls, self.t, HANG, self.width));
        Block { rows, head }
    }

    /// A run that ended without a word: whose and since when, and the
    /// `calls` to show.
    pub fn silent(&self, run: &RunSummary, calls: &[&ToolCall]) -> Block {
        let head = self.head_of_run(&run.bot, run.created_at_ms, Some(run.number));
        let mut rows = Stack::from(vec![head]);
        rows.extend(steps::each(calls, self.t, HANG, self.width));
        Block { rows, head: 0 }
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
        // The rows after its first are set in under it.
        let width = self.width.saturating_sub(usize::from(HANG));
        let lines = wrap(&format!("{how}{rest}"), width).into_iter();
        lines
            .enumerate()
            .map(|(i, line)| match line.strip_prefix(how) {
                Some(rest) if i == 0 => {
                    let how = Span::styled(how, self.t.bad);
                    Row::new(
                        HANG,
                        vec![how, Span::styled(rest.to_string(), self.t.muted)],
                    )
                }
                _ => Row::text(HANG * 2, line, self.t.muted),
            })
            .collect()
    }

    /// A reply being written: its bot's spark spins, as in the sidebar.
    pub fn stream(&self, s: &Stream, goes_on: bool) -> Block {
        let mut rows = Stack::default();
        if !goes_on {
            rows.push(self.busy(&s.bot, s.run, Some("writing")));
        }
        let head = rows.len();
        rows.share(self.said(s.text(), Said::ByBot(Reply::Writing)));
        Block { rows, head }
    }

    /// A run that works and writes nothing yet, so a quiet chat isn't taken
    /// for a stuck one. Beside its bot's name the spinning spark says so by
    /// itself; with no name there, a word does.
    pub fn working(&self, run: &RunSummary, goes_on: bool) -> Block {
        let row = if goes_on {
            let spark = avatar::mark_writing(self.app, self.t, &run.bot);
            let says = Span::styled(" working…", self.t.muted);
            Row::new(0, vec![spark, says])
        } else {
            self.busy(&run.bot, run.number, None)
        };
        vec![row].into()
    }

    /// The head over what a bot does now, in words where the spinning spark
    /// doesn't say it all.
    fn busy(&self, bot: &str, run: u64, doing: Option<&str>) -> Row {
        let mut head = vec![
            avatar::mark_writing(self.app, self.t, bot),
            Span::raw(" "),
            Span::styled(self.app.shown_as(bot), self.name(bot)),
        ];
        if let Some(doing) = doing {
            head.push(Span::styled(format!("  ● {doing}"), self.t.good));
        }
        if self.details() {
            head.push(Span::styled(format!(" · run #{run}"), self.t.muted));
        }
        Row::new(0, head)
    }

    /// Whether the chat shows its details: each call and run numbers.
    pub fn details(&self) -> bool {
        self.level == Level::Details
    }

    /// A bot's name: bold, in the bot's hue.
    fn name(&self, bot: &str) -> Style {
        avatar::hue(self.app, self.t, bot).add_modifier(Modifier::BOLD)
    }
}
