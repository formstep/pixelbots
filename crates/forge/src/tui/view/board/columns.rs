//! The board's columns (spec §17.2, mockup `Board`): each one's name and
//! count, then its cards, their titles on up to two rows, or on one where a
//! short terminal then shows more of them. The card the keys are on is lit
//! across its column and stays in view; its mark hangs left of the text, so
//! choosing a card moves no word.

use super::{Theme, said, state_style};
use crate::tui::app::App;
use crate::tui::spots::{List, Listed, Pane};
use crate::tui::view::avatar;
use crate::tui::view::rows::{Row, paint_targets};
use crate::tui::view::text::{tail_cut, wrap};
use crate::tui::view::{MARGIN, PICKED};
use forge::cards::{State, column as column_name, off, starts, state};
use forge::columns::wide;
use forge::text::clean;
use forge_proto::{Actor, BoardColumn, BotStatus, CardColumn, CardInfo, RunStatus};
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

/// The columns side by side, the current card highlighted, `pad` blank rows
/// between a column's parts.
pub(super) fn columns(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect, pad: u16) {
    for (at, rect, place) in places(app, area, pad) {
        app.spots.note(rect, Listed::Column(at));
        paint_targets(frame, &app.spots, rect, &column(app, t, at, &place));
        app.spots.pane(rect, Pane::Column(at));
    }
}

/// Which columns show in a board `area` large, and where: all of them where
/// there's room, else the current one with its neighbors. The cells an even
/// split leaves over go to the first columns, one each, so none is lost at
/// the right edge.
fn places(app: &App, area: Rect, pad: u16) -> Vec<(usize, Rect, Place)> {
    let all = app.board.columns();
    let shown = shown_columns(app.board.column, all.len(), area.width);
    let count = u16::try_from(shown.len()).unwrap_or(u16::MAX).max(1);
    let (even, spare) = (area.width / count, area.width % count);
    // As many under every name, so the cards of all start on one row.
    let narrowest = text(even);
    let most = if pad > 0 { STARTS } else { STARTS_SMALL };
    let each = shown
        .clone()
        .map(|at| does(&all[at], narrowest, most).len());
    let starts = each.max().unwrap_or(1).max(1);
    let mut x = area.x;
    let place = |(i, at): (u16, usize)| {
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
        (at, rect, place)
    };
    (0..count).zip(shown.clone()).map(place).collect()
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

/// Whether a card's own lines in its column say its title, and its state
/// and whose it is, uncut.
pub(super) struct Whole {
    pub title: bool,
    pub state: bool,
}

/// What `card`, in the column the keys are on, says whole of itself in a
/// board `area` large, `pad` blank rows between a column's parts.
pub(super) fn whole(app: &App, card: &CardInfo, area: Rect, pad: u16) -> Whole {
    let places = places(app, area, pad);
    let Some((at, _, place)) = places.iter().find(|(_, _, place)| place.here) else {
        return Whole {
            title: false,
            state: false,
        };
    };
    let room = place.text();
    let title = wrap(&clean(&card.title), title_room(card, room));
    let state = state(card);
    let runs = matches!(state, Some(State::Workflow { .. })) && card.run.is_some();
    let words = state.map(|state| said(app, &state));
    let (name, room) = name_and_room(card, room);
    Whole {
        title: title.len() <= title_rows(&app.board.cards_in(*at), place),
        // A workflow's state stands where its run's would.
        state: !runs && words.is_none_or(|words| fits(&name, &words, room)),
    }
}

/// The most rows of a title in the column at `place`, whose cards are
/// `cards`: fewer on a short terminal where more of them then show.
fn title_rows(cards: &[&CardInfo], place: &Place) -> usize {
    let rows = |card: &&CardInfo| {
        let title = wrap(&clean(&card.title), title_room(card, place.text()));
        title.len().min(TITLE) + 1
    };
    let room = usize::from(place.height).saturating_sub(1 + place.starts);
    if place.pad == 0 && cards.iter().map(rows).sum::<usize>() > room {
        1
    } else {
        TITLE
    }
}

/// The columns a card's title has after its number, of `room`.
fn title_room(card: &CardInfo, room: usize) -> usize {
    let number = format!("#{} ", card.number);
    room.saturating_sub(wide(&number)).max(1)
}

/// Who a card is for, and the columns of `room` that a bot's spark leaves.
fn name_and_room(card: &CardInfo, room: usize) -> (String, usize) {
    match &card.assignee {
        Some(Actor::Bot(id)) => (clean(id), room.saturating_sub(avatar::WIDTH)),
        Some(Actor::You) => ("you".into(), room),
        Some(Actor::Forge) => ("forge".into(), room),
        None => ("unassigned".into(), room),
    }
}

/// Whether a card's line has room for who it's for and its state.
fn fits(name: &str, state: &str, room: usize) -> bool {
    wide(name) + 3 + wide(state) <= room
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
/// more there are.
fn column(app: &App, t: &Theme, at: usize, place: &Place) -> Vec<Row> {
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
        return rows;
    }
    let chosen = place
        .here
        .then(|| app.board.current().map(|c| c.number))
        .flatten();
    let at = cards.iter().position(|c| Some(c.number) == chosen);
    let most = title_rows(&cards, place);
    let draw = |c: &&CardInfo| card_rows(app, c, t, place, chosen == Some(c.number), most);
    let drawn: Vec<Vec<Row>> = cards.iter().map(draw).collect();
    let heights: Vec<usize> = drawn.iter().map(|c| c.len() + place.pad).collect();
    // No blank row is needed under the last one.
    let room = (usize::from(place.height) + place.pad).saturating_sub(rows.len());
    let was = app.spots.last_top(list);
    // A column the keys aren't on stays where it was.
    let shown = window(&heights, at.unwrap_or(was), was, room);
    app.spots.scrolled(list, shown.start);
    let more = cards.len() - shown.len();
    for (i, card) in drawn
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
    rows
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
/// and what it's doing.
fn card_rows(
    app: &App,
    card: &CardInfo,
    t: &Theme,
    place: &Place,
    chosen: bool,
    most: usize,
) -> Vec<Row> {
    let text = place.text();
    let number = format!("#{} ", card.number);
    let room = title_room(card, text);
    // What's done steps back behind what isn't.
    let style = match card.column {
        CardColumn::Done => t.muted,
        _ => t.strong,
    };
    let under = " ".repeat(wide(&number));
    let mut rows = Vec::new();
    for (i, line) in title(&clean(&card.title), room, most)
        .into_iter()
        .enumerate()
    {
        let before = if i == 0 {
            number.clone()
        } else {
            under.clone()
        };
        let before = Span::styled(before, number_style(card, t));
        rows.push(Row::new(MARGIN, vec![before, Span::styled(line, style)]));
    }
    rows.push(Row::new(MARGIN, who_and_state(app, card, t, text)));
    rows = rows
        .into_iter()
        .map(|row| row.on(Listed::Card(card.number)))
        .collect();
    if chosen {
        rows[0] = std::mem::take(&mut rows[0]).marked(PICKED, t.accent);
        rows = rows.into_iter().map(|row| place.lit(row, t)).collect();
    }
    rows
}

/// `title` in at most `most` rows of `room` columns, cut in the last.
fn title(title: &str, room: usize, most: usize) -> Vec<String> {
    cut(wrap(title, room), most, room)
}

/// A card's number in the tone of what holds it up, when that's for you to
/// look at; muted otherwise. Its words under the title say what it is.
fn number_style(card: &CardInfo, t: &Theme) -> Style {
    let stuck = |status| {
        matches!(
            status,
            RunStatus::Waiting | RunStatus::Failed | RunStatus::Interrupted
        )
    };
    match state(card) {
        Some(ref s @ State::NoBot) => state_style(s, t),
        Some(ref s @ (State::Run { status, .. } | State::Workflow { status, .. }))
            if stuck(status) =>
        {
            state_style(s, t)
        }
        _ => t.muted,
    }
}

/// `·✢· developer · ● run #152`: the name goes first when there's no
/// room for both.
fn who_and_state(app: &App, card: &CardInfo, t: &Theme, room: usize) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    if let Some(Actor::Bot(id)) = &card.assignee {
        spans.extend(spark(app, t, id, card));
    }
    let (name, room) = name_and_room(card, room);
    let Some(state) = state(card) else {
        spans.push(Span::styled(tail_cut(&name, room), t.muted));
        return spans;
    };
    let words = said(app, &state);
    if fits(&name, &words, room) {
        spans.push(Span::styled(format!("{name} · "), t.muted));
    }
    spans.push(Span::styled(tail_cut(&words, room), state_style(&state, t)));
    spans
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
fn on_this_card(app: &App, card: &CardInfo, bot: &str) -> bool {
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
            title(long, 20, 2),
            ["Export endpoint GET", "/orders.csv for eve…"]
        );
        assert_eq!(title(long, 20, 1), ["Export endpoint GET…"]);
        assert_eq!(title("Short", 20, 2), ["Short"]);
    }
}
