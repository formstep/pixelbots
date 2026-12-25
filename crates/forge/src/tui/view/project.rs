//! A project's list (spec §17.2, ADR 54): its name, which never scrolls, then
//! its cards under their columns. At the right edge of a card stand its
//! bot's spark and the mark of what goes on with it, or in a wide list its
//! second row says both in words. What gives way where it doesn't fit is
//! `tui::project`'s to say; what's then still out of view is counted in the
//! last row.

use super::board::columns::{on_this_card, who_and_state};
use super::board::{state_now, state_style};
use super::chrome::{Grip, edge};
use super::rows::{Row, paint_targets};
use super::text::{left_out, tail_cut, wrap};
use super::{MARGIN, PICKED, Theme, avatar, list_room};
use crate::tui::app::{App, Connection, Focus};
use crate::tui::project::{Line, Lit, Spacing};
use crate::tui::spots::{Listed, Pane, Target};
use crate::tui::wheel;
use forge::cards::{State, column};
use forge::columns::wide;
use forge::text::{clean, one_line};
use forge_proto::{Actor, BotStatus, CardColumn, CardInfo, ColumnInfo};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;
use std::ops::Range;

/// The columns at a card's right edge that its title leaves free: a blank
/// one, the spark, a blank one, the mark and a last blank one.
const SIGNS: usize = 5;
/// The fewest rows of a list out of view that spare one to count the rest.
const COUNTED: usize = 3;

type Spans = Vec<Span<'static>>;

/// The list in `area`, beside what stands at the right; `rule` is the column
/// of its edge, which you can drag.
pub(super) fn beside(frame: &mut Frame<'_>, app: &App, t: &Theme, [area, rule]: [Rect; 2]) {
    list(frame, app, t, area);
    let grip = if app.panes.dragging {
        Grip::Held
    } else {
        Grip::Free
    };
    edge(frame, t, rule, grip);
    // The column on each side is easier to hit.
    let near = Rect {
        x: rule.x.saturating_sub(1),
        width: 3,
        ..rule
    };
    app.spots.note(near, Target::Edge);
}

/// The list in `area`, all of which it has.
pub(super) fn list(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let draws = Draws {
        app,
        t,
        width: list_room(app).0,
        across: area.width,
    };
    let listing = app.listing();
    let mut rows = vec![Row::blank(); listing.pad];
    let name = one_line(&app.current);
    let name = Row::text(MARGIN, tail_cut(&name, draws.text()), t.strong);
    rows.extend(draws.lit(vec![name], &Lit::Name));
    let room = usize::from(area.height).saturating_sub(rows.len());
    if app.board.info.is_none() {
        rows.extend(unread(app, t, draws.text()));
    } else {
        rows.extend(draws.cards(room));
    }
    app.spots.pane(area, Pane::List);
    paint_targets(frame, &app.spots, area, &rows);
}

/// What stands for the cards while there are none to show.
fn unread(app: &App, t: &Theme, width: usize) -> Vec<Row> {
    let (mark, says, style) = match (&app.connection, &app.board.failed) {
        (Connection::Lost, _) => (
            "",
            "Forge stopped, and is starting again. The cards come back with it.".into(),
            t.muted,
        ),
        (Connection::AnotherVersion, _) => (
            "",
            "Another version of Forge runs now. /quit, then open `forge` again.".into(),
            t.muted,
        ),
        (Connection::Refused(why), _) => ("", clean(why), t.muted),
        (_, Some(why)) => (
            "× ",
            format!("can't read the board: {}", one_line(why)),
            t.bad,
        ),
        (_, None) => ("", "loading…".into(), t.muted),
    };
    let under = " ".repeat(wide(mark));
    let lines = wrap(&says, width.saturating_sub(wide(mark)).max(1));
    let rows = lines.into_iter().enumerate().map(|(at, line)| {
        let before = if at == 0 { mark } else { &under };
        Row::text(MARGIN, format!("{before}{line}"), style)
    });
    rows.collect()
}

/// What every row of the list is drawn with.
struct Draws<'a> {
    app: &'a App,
    t: &'a Theme,
    /// The columns that its text and signs are laid out in.
    width: u16,
    /// The columns that a lit row fills.
    across: u16,
}

impl Draws<'_> {
    /// The columns of a row that has no signs.
    fn text(&self) -> usize {
        usize::from(self.width.saturating_sub(MARGIN * 2))
    }

    /// The rows of the columns and cards in `room` rows. Where they're more,
    /// those around the lit one and a row that counts the rest.
    fn cards(&self, room: usize) -> Vec<Row> {
        let listing = self.app.listing();
        let mut rows = Vec::new();
        // The rows each line has, its blank one before it aside.
        let mut stands: Vec<Range<usize>> = Vec::new();
        for (at, line) in listing.lines.iter().enumerate() {
            if listing.blank_before(at) {
                rows.push(Row::blank());
            }
            let from = rows.len();
            rows.extend(self.line(line, listing.spacing));
            stands.push(from..rows.len());
        }
        let len = rows.len();
        let counted = len > room && room >= COUNTED;
        let shown = len.min(room - usize::from(counted));
        let keep = self.kept_in_view(&listing.lines, &stands);
        let top = self.app.list_top(keep, len, shown);
        let mut rows: Vec<Row> = rows.into_iter().skip(top).take(shown).collect();
        if counted {
            let above = |stands: &Range<usize>| stands.start < top;
            let below = |stands: &Range<usize>| stands.start >= top + shown;
            let hidden = |out: &dyn Fn(&Range<usize>) -> bool| -> Vec<&CardInfo> {
                let lines = listing.lines.iter().zip(&stands);
                let lines = lines.filter(|(_, stands)| out(stands));
                lines.flat_map(|(line, _)| cards_of(line)).collect()
            };
            rows.push(self.rest([hidden(&above), hidden(&below)], shown));
        }
        rows
    }

    /// The rows to keep in view: the lit line's, and the heading over it if
    /// that's the line before.
    fn kept_in_view(&self, lines: &[Line<'_>], stands: &[Range<usize>]) -> Range<usize> {
        let lit = Some(self.app.lit().clone());
        let Some(at) = lines.iter().position(|line| line.lit() == lit) else {
            return 0..0;
        };
        let first = match at.checked_sub(1) {
            Some(0) => 0,
            Some(before) if matches!(lines[before], Line::Column(..)) => stands[before].start,
            _ => stands[at].start,
        };
        first..stands[at].end
    }

    /// How many cards are out of view `above` and `below`, and that one of
    /// them asks you: that says itself whatever room there is, and the counts
    /// in short where it leaves them little.
    fn rest(&self, [above, below]: [Vec<&CardInfo>; 2], shown: usize) -> Row {
        let asks = |cards: &[&CardInfo]| {
            let mut states = cards.iter().filter_map(|card| state_now(self.app, card));
            states.any(|state| state.asks_you())
        };
        let asks = asks(&above) || asks(&below);
        let long = left_out(above.len(), below.len());
        let short = long.replace(" more", "");
        // Both ways, the short one says enough.
        let long = if above.is_empty() || below.is_empty() {
            long
        } else {
            short.clone()
        };
        let ways = if asks {
            [
                (long, "   asks you"),
                (short.clone(), " asks you"),
                (short, " ◆"),
            ]
        } else {
            [(long, ""), (short.clone(), ""), (short, "")]
        };
        let fits = |(counts, says): &&(String, &str)| wide(counts) + wide(says) <= self.text();
        let (counts, says) = ways.iter().find(fits).unwrap_or(&ways[2]).clone();
        let spans = vec![
            Span::styled(counts, self.t.muted),
            Span::styled(says, self.t.accent),
        ];
        // A click goes on down, and back up from the end.
        let page = wheel::page(shown);
        let page = if below.is_empty() { -page } else { page };
        Row::new(MARGIN, spans).on(Target::More(page))
    }

    fn line(&self, line: &Line<'_>, spacing: Spacing) -> Vec<Row> {
        let rows = match line {
            Line::Column(its, cards) => return vec![self.heading(its, *cards)],
            Line::Card(card) if spacing == Spacing::TwoRows => self.in_two_rows(card),
            Line::Card(card) => vec![self.in_one_row(card)],
            Line::More(_, cards) => {
                let more = format!("{} more", cards.len());
                vec![Row::text(MARGIN, more, self.t.muted)]
            }
        };
        match line.lit() {
            Some(lit) => self.lit(rows, &lit),
            None => rows,
        }
    }

    /// `rows` as those a click lights `lit` from: filled if it's lit now, and
    /// marked while the keys are on the list.
    fn lit(&self, rows: Vec<Row>, lit: &Lit) -> Vec<Row> {
        let is_lit = self.app.lit() == lit;
        let marked = is_lit && self.app.focus == Focus::Within;
        let rows = rows.into_iter().enumerate().map(|(at, row)| {
            let row = row.on(Listed::Project(lit.clone()));
            let row = if marked && at == 0 {
                row.marked(PICKED, self.t.accent)
            } else {
                row
            };
            if is_lit {
                row.fill(0, self.across, self.t.picked)
            } else {
                row
            }
        });
        rows.collect()
    }

    fn heading(&self, its: &ColumnInfo, cards: usize) -> Row {
        let count = format!(" {cards}");
        let name = tail_cut(&column(its), self.text().saturating_sub(wide(&count)));
        let spans = vec![
            Span::styled(name, self.t.strong),
            Span::styled(count, self.t.muted),
        ];
        Row::new(MARGIN, spans)
    }

    /// `#83 Semicolons, not commas`, in `width` columns.
    fn title(&self, card: &CardInfo, width: usize) -> Spans {
        let number = format!("#{} ", card.number);
        let title = tail_cut(&one_line(&card.title), width.saturating_sub(wide(&number)));
        // What's done steps back behind what isn't.
        let style = match card.column {
            CardColumn::Done => self.t.muted,
            _ => self.t.text,
        };
        vec![
            Span::styled(number, self.t.muted),
            Span::styled(title, style),
        ]
    }

    /// A card on one row, with its bot's spark and its mark at the edge.
    fn in_one_row(&self, card: &CardInfo) -> Row {
        let (app, t) = (self.app, self.t);
        let room = usize::from(self.width.saturating_sub(MARGIN)).saturating_sub(SIGNS);
        let mut spans = self.title(card, room);
        let used: usize = spans.iter().map(Span::width).sum();
        spans.push(Span::raw(" ".repeat(room.saturating_sub(used) + 1)));
        let its_bot = match &card.assignee {
            Some(Actor::Bot(id)) => Some(id),
            _ => None,
        };
        let at_work = its_bot.filter(|id| self.is_at_work_on(id, card));
        spans.push(match (its_bot, at_work) {
            (_, Some(id)) => avatar::mark_writing(app, t, id),
            (Some(id), None) => avatar::mark(app, t, id),
            (None, None) => Span::raw(" "),
        });
        let state = state_now(app, card);
        let mark = state
            .as_ref()
            .and_then(|state| Some((state.mark()?, state)));
        spans.extend(mark.into_iter().flat_map(|(mark, state): (_, &State)| {
            [Span::raw(" "), Span::styled(mark, state_style(state, t))]
        }));
        let row = Row::new(MARGIN, spans);
        match at_work {
            Some(id) => row.saying_work_of(id),
            None => row,
        }
    }

    /// A card with who it's for and what it's doing on a second row.
    fn in_two_rows(&self, card: &CardInfo) -> Vec<Row> {
        let (who, ..) = who_and_state(self.app, card, self.t, self.text());
        let who = Row::new(MARGIN, who);
        let who = match &card.assignee {
            Some(Actor::Bot(id)) if self.is_at_work_on(id, card) => who.saying_work_of(id),
            _ => who,
        };
        vec![Row::new(MARGIN, self.title(card, self.text())), who]
    }

    fn is_at_work_on(&self, bot: &str, card: &CardInfo) -> bool {
        let mut bots = self.app.bots.iter();
        let works = bots.any(|b| b.id == bot && b.status == BotStatus::Running);
        works && on_this_card(self.app, card, bot)
    }
}

/// The cards that `line` stands for.
fn cards_of<'a>(line: &Line<'a>) -> Vec<&'a CardInfo> {
    match line {
        Line::Column(..) => Vec::new(),
        Line::Card(card) => vec![card],
        Line::More(_, cards) => cards.clone(),
    }
}

#[cfg(test)]
mod tests;
