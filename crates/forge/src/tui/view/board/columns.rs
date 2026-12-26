//! The board's columns (spec §17.2, mockup `Board`): each one's name and
//! count, then its cards, their titles on up to two rows, or on one where a
//! short terminal then shows more of them. The card the keys are on is lit
//! across its column and stays in view; its mark hangs left of the text, so
//! choosing a card moves no word.

use super::{Theme, said, state_now, state_style};
use crate::tui::app::App;
use crate::tui::keys::ask;
use crate::tui::spots::{List, Listed, Pane};
use crate::tui::view::avatar;
use crate::tui::view::rows::{Row, paint, paint_targets};
use crate::tui::view::text::{tail_cut, wrap};
use crate::tui::view::{MARGIN, PICKED};
use forge::cards::{State, column as column_name, off, starts};
use forge::columns::wide;
use forge::text::clean;
use forge_proto::{ALL, Actor, BoardColumn, BotStatus, CardColumn, CardInfo, CardRun, RunStatus};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Span;
use std::ops::Range;

/// The narrowest a column is while others show beside it.
const NARROWEST: u16 = 24;
/// How many show side by side from [`THREE_FROM`] cells of width, however
/// narrow that makes them.
const AT_LEAST: u16 = 3;
const THREE_FROM: u16 = 60;
/// The most rows of a title where there's room.
const TITLE: usize = 2;
/// The most rows of what being in a column does, where there's room, and
/// where there isn't: one for what it starts and one for what's off.
const STARTS: usize = 3;
const STARTS_SMALL: usize = 2;
/// The blank column right of a column's text: its words end a cell inside
/// its own lit card and a cell before the next column's.
const ASIDE: u16 = 1;

/// The columns side by side, the current card highlighted: all of them where
/// there's room, else the current one with its neighbors. `pad` blank rows
/// go between a column's parts. The cells an even split leaves over go to
/// the first columns, one each, so none is lost at the right edge. Says what
/// the current card's lines have whole, if there is one.
pub(super) fn columns(
    frame: &mut Frame<'_>,
    app: &App,
    t: &Theme,
    area: Rect,
    pad: u16,
) -> Option<Whole> {
    let all = app.board.columns();
    let shown = shown_columns(app.board.column, all.len(), area.width);
    let count = u16::try_from(shown.len()).ok().filter(|n| *n > 0)?;
    let (even, spare) = (area.width / count, area.width % count);
    // As many under every name, so the cards of all start on one row.
    let narrowest = text(even);
    let most = if pad > 0 { STARTS } else { STARTS_SMALL };
    let each = shown
        .clone()
        .map(|at| does(&all[at], narrowest, most).len());
    let starts = each.max().unwrap_or(1).max(1);
    let mut x = area.x;
    let mut current = None;
    for (i, at) in (0..count).zip(shown.clone()) {
        let width = even + u16::from(i < spare);
        let rect = Rect { x, width, ..area };
        x += width;
        let place = Place {
            here: at == app.board.column,
            hidden: (
                at > 0 && at == shown.start,
                at + 1 < all.len() && at + 1 == shown.end,
            ),
            width,
            height: rect.height,
            pad: usize::from(pad),
            starts,
        };
        app.spots.note(rect, Listed::Column(at));
        let (rows, whole) = column(app, t, at, &place);
        paint_targets(frame, &app.spots, rect, &rows);
        app.spots.pane(rect, Pane::Column(at));
        current = current.or(whole);
    }
    if app.board_says_ask() {
        let down = 1 + u16::try_from(starts).unwrap_or(1) + pad;
        let under = Rect {
            y: area.y.saturating_add(down),
            height: area.height.saturating_sub(down),
            ..area
        };
        paint(frame, under, &[asks(app, t)]);
    }
    current
}

/// What brings a board without a card one: a bot you ask.
fn asks(app: &App, t: &Theme) -> Row {
    let who = app.lead();
    let who = who.map_or_else(|| "a bot".into(), |lead| app.shown_as(lead));
    let asks = Span::styled(format!(" asks {who} for a card"), t.muted);
    Row::new(MARGIN, vec![Span::styled(ask().key, t.strong), asks])
}

/// Which of `all` columns show in `width` cells: as many as fit, keeping the
/// `current` one in the middle.
fn shown_columns(current: usize, all: usize, width: u16) -> Range<usize> {
    let least = if width >= THREE_FROM { AT_LEAST } else { 1 };
    let count = usize::from((width / NARROWEST).max(least)).min(all);
    let first = current.saturating_sub(count / 2).min(all - count);
    first..first + count
}

/// Where a column is drawn: whether the keys are on it, whether columns
/// are hidden left and right of it, and its size.
#[derive(Clone, Copy)]
struct Place {
    here: bool,
    hidden: (bool, bool),
    width: u16,
    height: u16,
    pad: usize,
    /// The rows that what a column does has, under its name.
    starts: usize,
}

impl Place {
    /// The columns a card's text has.
    fn text(&self) -> usize {
        text(self.width)
    }

    /// `row` lit as the chosen one, across the column.
    fn lit(&self, row: Row, t: &Theme) -> Row {
        row.fill(0, self.width, t.picked)
    }
}

/// The columns a card's text has in a column `width` wide.
fn text(width: u16) -> usize {
    usize::from(width.saturating_sub(MARGIN + ASIDE))
}

/// What a card's own lines in its column say uncut.
#[derive(Clone, Copy)]
pub(super) struct Whole {
    pub title: bool,
    /// Who it's for.
    pub who: bool,
    /// Its newest run, or why it has none.
    pub run: bool,
}

/// What coming into `col` starts, and what's off that would start more, in
/// at most `most` rows `width` wide. Where they don't fit, what's off is
/// cut last: a card that nothing starts on is the puzzle it answers.
fn does(col: &BoardColumn, width: usize, most: usize) -> Vec<String> {
    let rows = |said: Option<String>| said.map_or_else(Vec::new, |s| wrap(&s, width.max(1)));
    let (starts, off) = (rows(starts(col)), rows(off(col)));
    let least = usize::from(!starts.is_empty());
    let off = cut(off, most.saturating_sub(least), width);
    let starts = cut(starts, most.saturating_sub(off.len()), width);
    starts.into_iter().chain(off).collect()
}

/// `rows` in at most `most`, the last cut short where they don't fit.
fn cut(mut rows: Vec<String>, most: usize, width: usize) -> Vec<String> {
    if rows.len() > most {
        let rest = rows.split_off(most.saturating_sub(1)).join(" ");
        rows.push(tail_cut(&rest, width));
    }
    rows
}

/// The rows of the column that stands at `at`: its name and count, then its
/// cards from the one that keeps the current card in view, then how many
/// more there are; and what the current card's lines say whole, if it's here.
fn column(app: &App, t: &Theme, at: usize, place: &Place) -> (Vec<Row>, Option<Whole>) {
    let cards = app.board.cards_in(at);
    let list = List::Cards(at);
    let mut rows = heading(&app.board.columns()[at], cards.len(), t, place);
    if cards.is_empty() {
        // Its name says it has none, and stands in for the card the keys
        // would be on.
        if place.here {
            let name = std::mem::take(&mut rows[0]);
            rows[0] = place.lit(name.marked(PICKED, t.accent), t);
        }
        return (rows, None);
    }
    let chosen = place
        .here
        .then(|| app.board.current().map(|c| c.number))
        .flatten();
    let at = cards.iter().position(|c| Some(c.number) == chosen);
    let draw = |most: usize| -> Vec<(Vec<Row>, Whole)> {
        let drawn = |c: &&CardInfo| card_rows(app, c, t, place, chosen == Some(c.number), most);
        cards.iter().map(drawn).collect()
    };
    let heights = |drawn: &[(Vec<Row>, Whole)]| -> Vec<usize> {
        drawn.iter().map(|(c, _)| c.len() + place.pad).collect()
    };
    // No blank row is needed under the last one.
    let room = (usize::from(place.height) + place.pad).saturating_sub(rows.len());
    let mut drawn = draw(TITLE);
    if place.pad == 0 && heights(&drawn).iter().sum::<usize>() > room {
        drawn = draw(1);
    }
    let whole = at.map(|at| drawn[at].1);
    let was = app.spots.last_top(list);
    // A column the keys aren't on stays where it was.
    let shown = window(&heights(&drawn), at.unwrap_or(was), was, room);
    app.spots.scrolled(list, shown.start);
    let more = cards.len() - shown.len();
    for (i, (card, _)) in drawn
        .into_iter()
        .skip(shown.start)
        .take(shown.len())
        .enumerate()
    {
        if i > 0 {
            rows.extend(vec![Row::blank(); place.pad]);
        }
        rows.extend(card);
    }
    if more > 0 {
        rows.push(Row::text(MARGIN, format!("{more} more"), t.muted));
    }
    (rows, whole)
}

/// Which cards show in `room` rows, by their `heights`: all, or those from
/// card `was` that fit with a row for how many more there are, moved as
/// far as keeps card `at` in view. Always card `at`, however little fits.
fn window(heights: &[usize], at: usize, was: usize, room: usize) -> Range<usize> {
    if heights.iter().sum::<usize>() <= room {
        return 0..heights.len();
    }
    let room = room.saturating_sub(1);
    let fits = |shown: Range<usize>| heights[shown].iter().sum::<usize>() <= room;
    let at = at.min(heights.len() - 1);
    // The first card from which `card` is still in view.
    let showing = |card: usize| (0..=card).find(|from| fits(*from..card + 1));
    let least = showing(at).unwrap_or(at);
    let most = showing(heights.len() - 1).map_or(at, |end| end.clamp(least, at));
    let from = was.clamp(least, most);
    let to = (at + 1..=heights.len())
        .rev()
        .find(|to| fits(from..*to))
        .unwrap_or(at + 1);
    from..to
}

/// A column's name, how many cards it has, and what being in it does.
fn heading(col: &BoardColumn, cards: usize, t: &Theme, place: &Place) -> Vec<Row> {
    let (left, right) = place.hidden;
    let mut head = Vec::new();
    if left {
        head.push(Span::styled("‹ ", t.muted));
    }
    head.push(Span::styled(column_name(&col.column), t.strong));
    head.push(Span::styled(format!(" {cards}"), t.muted));
    if right {
        head.push(Span::styled(" ›", t.muted));
    }
    let mut rows = vec![Row::new(MARGIN, head)];
    let mut under = does(col, place.text(), place.starts);
    under.resize(place.starts, String::new());
    rows.extend(under.into_iter().map(|row| Row::text(MARGIN, row, t.muted)));
    rows.extend(vec![Row::blank(); place.pad]);
    rows
}

/// A card: its number and title, on up to `most` rows, then who it's for
/// and what it's doing, and among every project's cards its project; and
/// what of that is whole.
fn card_rows(
    app: &App,
    card: &CardInfo,
    t: &Theme,
    place: &Place,
    chosen: bool,
    most: usize,
) -> (Vec<Row>, Whole) {
    let text = place.text();
    let number = format!("#{} ", card.number);
    let room = text.saturating_sub(wide(&number)).max(1);
    // What's done steps back behind what isn't.
    let style = match card.column {
        CardColumn::Done => t.muted,
        _ => t.strong,
    };
    let under = " ".repeat(wide(&number));
    let mut rows = Vec::new();
    let lines = wrap(&clean(&card.title), room);
    let title = lines.len() <= most;
    for (i, line) in cut(lines, most, room).into_iter().enumerate() {
        let before = if i == 0 {
            number.clone()
        } else {
            under.clone()
        };
        let before = Span::styled(before, number_style(app, card, t));
        rows.push(Row::new(MARGIN, vec![before, Span::styled(line, style)]));
    }
    let (doing, who, run) = who_and_state(app, card, t, text);
    rows.push(Row::new(MARGIN, doing));
    let shown = app.board.info.as_ref();
    if shown.is_some_and(|board| board.project == ALL) {
        let project = tail_cut(&clean(&card.project), text.saturating_sub(avatar::WIDTH));
        let project = format!("{}{project}", " ".repeat(avatar::WIDTH));
        rows.push(Row::text(MARGIN, project, t.muted));
    }
    rows = rows
        .into_iter()
        .map(|row| row.on(Listed::Card(card.number)))
        .collect();
    if chosen {
        rows[0] = std::mem::take(&mut rows[0]).marked(PICKED, t.accent);
        rows = rows.into_iter().map(|row| place.lit(row, t)).collect();
    }
    (rows, Whole { title, who, run })
}

/// A card's number in the tone of what holds it up, when that's for you to
/// look at; muted otherwise. Its words under the title say what it is.
fn number_style(app: &App, card: &CardInfo, t: &Theme) -> Style {
    let stuck = |status| {
        matches!(
            status,
            RunStatus::Waiting | RunStatus::Completed | RunStatus::Failed | RunStatus::Interrupted
        )
    };
    match state_now(app, card) {
        Some(ref s @ (State::NoBot | State::NoBranch(_) | State::DidntComeIn)) => state_style(s, t),
        Some(ref s @ (State::Run { status, .. } | State::Workflow { status, .. }))
            if stuck(status) =>
        {
            state_style(s, t)
        }
        _ => t.muted,
    }
}

/// `·✢· developer · ● run #152`: the name goes first when there's no
/// room for both. Also whether that says whole who the card is for and what
/// its run is, as in [`Whole`].
pub(in crate::tui::view) fn who_and_state(
    app: &App,
    card: &CardInfo,
    t: &Theme,
    room: usize,
) -> (Vec<Span<'static>>, bool, bool) {
    let mut spans = Vec::new();
    let mut room = room;
    let name = match &card.assignee {
        Some(Actor::Bot(id)) => {
            spans.extend(spark(app, t, id, card));
            room = room.saturating_sub(avatar::WIDTH);
            app.shown_as(id)
        }
        Some(Actor::You) => "you".into(),
        Some(Actor::Forge) => "forge".into(),
        None => "unassigned".into(),
    };
    let state = state_now(app, card);
    // The line is about a run only where nothing else comes before it, and
    // names a bot only as the one the card is for.
    let of_its_run = card.run.as_ref().is_none_or(|run| {
        let told = matches!(state, Some(State::Run { .. })) || unsaid(app, card);
        told && card.assignee == Some(Actor::Bot(run.bot.clone()))
    });
    let Some(state) = state else {
        spans.push(Span::styled(tail_cut(&name, room), t.muted));
        return (spans, wide(&name) <= room, of_its_run);
    };
    let words = said(app, &state);
    let both = wide(&name) + 3 + wide(&words) <= room;
    if both {
        spans.push(Span::styled(format!("{name} · "), t.muted));
    }
    spans.push(Span::styled(tail_cut(&words, room), state_style(&state, t)));
    // That it needs a bot says that it has none.
    let who = both || matches!(state, State::NoBot);
    let run = wide(&words) <= room && of_its_run && !matches!(state, State::NoBranch(_));
    (spans, who, run)
}

/// Whether `card` is done and its run went well, which its column says:
/// only the board's details tell of the run then.
fn unsaid(app: &App, card: &CardInfo) -> bool {
    let well = |run: &CardRun| run.status == RunStatus::Completed;
    let details = app.details.shows(app.details_here());
    !details && card.column == CardColumn::Done && card.run.as_ref().is_some_and(well)
}

/// A bot's one-line avatar and a space. It shows what the bot is doing
/// only while the bot is on this card's run, so a done card doesn't
/// twinkle for its bot's work on another one; and it has no badge when
/// the card's own words beside it say the same with the same glyph.
fn spark(app: &App, t: &Theme, id: &str, card: &CardInfo) -> Vec<Span<'static>> {
    let bot = app.bots.iter().find(|b| b.id == id);
    let doing = bot
        .filter(|_| on_this_card(app, card, id))
        .map_or(BotStatus::Idle, |b| b.status);
    let said_beside = matches!(
        (doing, card.run.as_ref().map(|r| r.status)),
        (BotStatus::Interrupted, Some(RunStatus::Interrupted))
            | (BotStatus::Queued, Some(RunStatus::Queued))
    );
    let status = if said_beside { BotStatus::Idle } else { doing };
    let mut spans = avatar::line_as(app, t, id, status);
    spans.push(Span::raw(" "));
    spans
}

/// Is `bot` at work on `card` now: is the card's run the one it's on?
pub(in crate::tui::view) fn on_this_card(app: &App, card: &CardInfo, bot: &str) -> bool {
    let Some(run) = &card.run else {
        return false;
    };
    app.bots
        .iter()
        .any(|b| b.id == bot && b.run == Some(run.number))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chosen_card_stays_in_view_with_a_row_for_the_rest() {
        let heights = [3, 4, 3, 3, 4];
        assert_eq!(window(&heights, 4, 0, 17), 0..5, "all fit");
        assert_eq!(
            window(&heights, 0, 0, 11),
            0..3,
            "10 rows and one for the rest"
        );
        assert_eq!(window(&heights, 2, 0, 11), 0..3);
        assert_eq!(
            window(&heights, 3, 0, 11),
            1..4,
            "moved as little as needed"
        );
        assert_eq!(window(&heights, 4, 0, 11), 2..5);
        assert_eq!(window(&heights, 1, 0, 2), 1..2, "the chosen one at least");
        assert_eq!(window(&heights, 3, 2, 11), 2..5, "in view, nothing moves");
        assert_eq!(window(&heights, 2, 2, 11), 2..5);
        assert_eq!(window(&heights, 1, 2, 11), 1..4, "back up past the first");
        assert_eq!(window(&heights, 9, 9, 11), 2..5, "cards that have gone");
    }

    #[test]
    fn as_many_columns_show_as_fit_around_the_current_one() {
        for (all, width, shown) in [
            (5, 200, 5),
            (5, 120, 5),
            (5, 119, 4),
            (5, 80, 3),
            (5, 60, 3),
            (5, 59, 2),
            (5, 47, 1),
            (4, 200, 4),
            (4, 80, 3),
        ] {
            assert_eq!(shown_columns(0, all, width), 0..shown, "{all} in {width}");
            let last = shown_columns(all - 1, all, width);
            assert_eq!(last, all - shown..all, "{all} in {width}");
        }
        assert_eq!(shown_columns(2, 5, 80), 1..4, "in the middle");
    }

    #[test]
    fn a_long_title_goes_on_to_a_second_row_and_is_cut_there() {
        let long = "Export endpoint GET /orders.csv for every shop";
        assert_eq!(
            cut(wrap(long, 20), 2, 20),
            ["Export endpoint GET", "/orders.csv for eve…"]
        );
        assert_eq!(cut(wrap(long, 20), 1, 20), ["Export endpoint GET…"]);
        assert_eq!(cut(wrap("Short", 20), 2, 20), ["Short"]);
    }
}
