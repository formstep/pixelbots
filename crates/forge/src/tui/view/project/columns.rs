//! A project's cards in columns (spec §17.2): those that have cards, as many
//! as fit, and a row over them for the others. Under a column's name and count
//! come its cards, their titles on up to two rows, or on one where a short
//! terminal then shows more of them, and under each its bot and what goes on
//! with it. The card the keys are on is lit across its column and stays in
//! view; its mark hangs left of the text, so choosing a card moves no word.

use super::super::rows::{Row, paint_targets};
use super::super::text::{left_out, tail_cut, tail_cut_whole, wrap};
use super::super::{MARGIN, Theme, avatar, inside, lit};
use crate::tui::app::App;
use crate::tui::not_done::whether_done;
use crate::tui::spots::{List, Listed, Pane};
use forge::cards::{State, column as column_name, state};
use forge::columns::wide;
use forge::faces::Eyes;
use forge::glyphs::StatusTone;
use forge::runs::{asks_to_go_on, waits_for_you};
use forge::text::{clean, one_line};
use forge_proto::{Actor, BotStatus, CardColumn, CardInfo, RunSummary};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Span;
use std::ops::Range;

/// The narrowest a column is while others show beside it, and the widest.
const NARROWEST: u16 = 24;
const WIDEST: u16 = 40;
/// The most rows of a title where there's room.
const TITLE: usize = 2;
/// The blank column right of a column's text: its words end a cell inside
/// its own lit card and a cell before the next column's.
const ASIDE: u16 = 1;

/// The columns in `area`, those out of view named over them. `pad` blank rows
/// go between a column's parts. The cells an even split leaves over go to the
/// first columns, one each, so none is lost at the right edge.
pub(super) fn columns(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect, pad: usize) {
    let filled = app.board.filled();
    let current = filled.iter().position(|at| *at == app.board.column);
    let shown = shown_columns(current.unwrap_or(0), filled.len(), area.width);
    let hidden = [&filled[..shown.start], &filled[shown.end..]];
    let over = out_of_view(app, t, hidden, usize::from(inside(area).width));
    let apart = over.is_some().then(|| vec![Row::blank(); pad]);
    let over: Vec<_> = over
        .into_iter()
        .chain(apart.into_iter().flatten())
        .collect();
    paint_targets(frame, &app.spots, area, &over);
    let taken = u16::try_from(over.len()).unwrap_or(0).min(area.height);
    let count = u16::try_from(shown.len()).unwrap_or(1).max(1);
    let (even, spare) = (area.width / count, area.width % count);
    let mut x = area.x;
    for (i, &at) in (0..count).zip(&filled[shown]) {
        let place = Rect {
            x,
            y: area.y + taken,
            width: (even + u16::from(i < spare)).min(WIDEST),
            height: area.height - taken,
        };
        x += place.width;
        app.spots.note(place, Listed::Column(at));
        let rows = column(app, t, at, place, pad);
        paint_targets(frame, &app.spots, place, &rows);
        app.spots.pane(place, Pane::Column(at));
    }
}

/// Which of `all` columns show in `width` cells: as many as fit, keeping the
/// `current` one in the middle.
fn shown_columns(current: usize, all: usize, width: u16) -> Range<usize> {
    let count = usize::from((width / NARROWEST).max(1)).min(all);
    let before = count.saturating_sub(1) / 2;
    let first = current.saturating_sub(before).min(all - count);
    first..first + count
}

/// Words of the row over the columns, and the column a click on them goes to.
type Part = (Option<usize>, Span<'static>);

/// How that row says which columns are out of view.
#[derive(Clone, Copy)]
enum Says {
    Names,
    /// Where the names don't fit: a count is never cut.
    Counts,
}

/// The columns out of view on each side, with how many cards they have.
fn out_of_view(app: &App, t: &Theme, sides: [&[usize]; 2], room: usize) -> Option<Row> {
    if sides.concat().is_empty() {
        return None;
    }
    let both = |says| {
        let [mut left, mut right] = sides.map(|side| on_a_side(app, t, side, says));
        if !left.is_empty() {
            left.insert(0, (None, Span::styled("‹ ", t.muted)));
        }
        if !right.is_empty() {
            right.push((None, Span::styled(" ›", t.muted)));
        }
        let used: usize = left
            .iter()
            .chain(&right)
            .map(|(_, said)| said.width())
            .sum();
        let gap = " ".repeat(room.saturating_sub(used));
        left.push((None, Span::raw(gap)));
        left.extend(right);
        (left, used)
    };
    let (parts, used) = both(Says::Names);
    let parts = if used < room {
        parts
    } else {
        both(Says::Counts).0
    };
    let mut row = Row::new(MARGIN, parts.iter().map(|(_, said)| said.clone()).collect());
    let mut from = MARGIN;
    for (column, said) in parts {
        let width = u16::try_from(said.width()).unwrap_or(u16::MAX);
        if let Some(column) = column {
            row = row.on_part(from, width, Listed::Column(column));
        }
        from = from.saturating_add(width);
    }
    Some(row)
}

/// Those of one side, and that a card in one of them asks you.
fn on_a_side(app: &App, t: &Theme, columns: &[usize], says: Says) -> Vec<Part> {
    let mut parts = Vec::new();
    for &at in columns {
        let cards = app.board.cards_in(at).len();
        let words = match says {
            Says::Names => format!("{} {cards}", column_name(&app.board.columns()[at].column)),
            Says::Counts => cards.to_string(),
        };
        if !parts.is_empty() {
            parts.push((None, Span::styled(" · ", t.muted)));
        }
        parts.push((Some(at), Span::styled(words, t.muted)));
    }
    let asks = |card: &&CardInfo| state_now(app, card).is_some_and(|state| state.asks_you());
    let asking = |at: &&usize| app.board.cards_in(**at).iter().any(asks);
    if let Some(&at) = columns.iter().find(asking) {
        parts.push((None, Span::raw("   ")));
        parts.push((Some(at), Span::styled("asks you", t.accent)));
    }
    parts
}

/// The rows of the column that stands at `at`, in `place`: its name and
/// count, then its cards from the one that keeps the current card in view,
/// then how many more there are.
fn column(app: &App, t: &Theme, at: usize, place: Rect, pad: usize) -> Vec<Row> {
    let cards = app.board.cards_in(at);
    let list = List::Cards(at);
    let count = format!(" {}", cards.len());
    let name = column_name(&app.board.columns()[at].column);
    let name = tail_cut(&name, text(place.width).saturating_sub(wide(&count)));
    let name = [Span::styled(name, t.strong), Span::styled(count, t.muted)];
    let mut rows = vec![Row::new(MARGIN, name.into())];
    rows.extend(vec![Row::blank(); pad]);

    let chosen = app.card_at();
    let at = cards.iter().position(|card| Some(card.number) == chosen);
    let draw = |most: usize| -> Vec<Vec<Row>> {
        let drawn = |card: &&CardInfo| {
            let rows = card_rows(app, card, t, text(place.width), most);
            if Some(card.number) == chosen {
                lit(app, t, rows, place.width)
            } else {
                rows
            }
        };
        cards.iter().map(drawn).collect()
    };
    let heights =
        |drawn: &[Vec<Row>]| -> Vec<usize> { drawn.iter().map(|card| card.len() + pad).collect() };
    // No blank row is needed under the last one.
    let room = (usize::from(place.height) + pad).saturating_sub(rows.len());
    let mut drawn = draw(TITLE);
    if pad == 0 && heights(&drawn).iter().sum::<usize>() > room {
        drawn = draw(1);
    }
    let was = app.spots.last_top(list);
    // A column the keys aren't on stays where it was.
    let shown = window(&heights(&drawn), at.unwrap_or(was), was, (room, 1 + pad));
    app.spots.scrolled(list, shown.start);
    let left = left_out(shown.start, cards.len() - shown.end);
    for card in drawn.into_iter().skip(shown.start).take(shown.len()) {
        rows.extend(card);
        rows.extend(vec![Row::blank(); pad]);
    }
    if !left.is_empty() {
        rows.push(Row::text(MARGIN, left, t.muted));
    }
    rows
}

/// The columns a card's text has in a column `width` wide.
fn text(width: u16) -> usize {
    usize::from(width.saturating_sub(MARGIN + ASIDE))
}

/// Which cards show in `room` rows, by their `heights`: all, or those from
/// card `was` that fit with the rows that `count` how many more there are,
/// moved as far as keeps card `at` in view. Always card `at`, however little
/// fits.
fn window(heights: &[usize], at: usize, was: usize, (room, count): (usize, usize)) -> Range<usize> {
    if heights.iter().sum::<usize>() <= room {
        return 0..heights.len();
    }
    let room = room.saturating_sub(count);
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

/// A card in `width` columns: its number and title, on up to `most` rows,
/// then its bot and what goes on with it.
fn card_rows(app: &App, card: &CardInfo, t: &Theme, width: usize, most: usize) -> Vec<Row> {
    let number = format!("#{} ", card.number);
    let room = width.saturating_sub(wide(&number)).max(1);
    // What's done steps back behind what isn't.
    let style = match card.column {
        CardColumn::Done => t.muted,
        _ => t.text,
    };
    let under = " ".repeat(wide(&number));
    let lines = cut(wrap(&one_line(&card.title), room), most, room);
    let before = std::iter::once(number).chain(std::iter::repeat(under));
    let title = before.zip(lines).map(|(before, line)| {
        let before = Span::styled(before, t.muted);
        Row::new(MARGIN, vec![before, Span::styled(line, style)])
    });
    let who = Row::new(MARGIN, who_and_state(app, card, t, width));
    let rows = title.chain([who]);
    rows.map(|row| row.on(Listed::Card(card.number))).collect()
}

/// `rows` in at most `most`, the last cut short where they don't fit.
fn cut(mut rows: Vec<String>, most: usize, width: usize) -> Vec<String> {
    if rows.len() > most {
        let rest = rows.split_off(most.saturating_sub(1)).join(" ");
        rows.push(tail_cut(&rest, width));
    }
    rows
}

/// `▚▄▞ ● working`: the face of the card's bot, and what goes on with the
/// card, or where nothing does who it's for.
fn who_and_state(app: &App, card: &CardInfo, t: &Theme, width: usize) -> Vec<Span<'static>> {
    let (mut spans, name) = match &card.assignee {
        Some(Actor::Bot(id)) => {
            let eyes = if is_at_work_on(app, id, card) {
                avatar::looking(app)
            } else {
                Eyes::Open
            };
            let face = avatar::small(app, t, id, eyes);
            (vec![face, Span::raw(" ")], clean(id))
        }
        Some(who) => (Vec::new(), one_line(who.name())),
        None => (Vec::new(), "unassigned".into()),
    };
    let room = width.saturating_sub(spans.iter().map(Span::width).sum());
    let (says, style) = match state_now(app, card) {
        Some(state) if app.details.shown() => (state.words(), style_of(&state, t)),
        Some(state) => (state.overview(), style_of(&state, t)),
        None => (name, t.muted),
    };
    spans.push(Span::styled(tail_cut_whole(&says, room), style));
    spans
}

/// Whether `bot` is at work on `card` now. Its face looks around only then,
/// so on one that's done it's still while its bot works on another.
fn is_at_work_on(app: &App, bot: &str, card: &CardInfo) -> bool {
    let run = card.run.as_ref().map(|run| run.number);
    let on_it = |b: &&forge_proto::BotInfo| b.id == bot && b.status == BotStatus::Running;
    run.is_some() && app.bots.iter().filter(on_it).any(|b| b.run == run)
}

/// A card's state in its run's tone, except that one whose run is over
/// waits for you, as an ask does.
pub(in crate::tui::view) fn style_of(state: &State, t: &Theme) -> Style {
    match state {
        State::Run { status, .. } | State::Workflow { status, .. } => {
            match forge::glyphs::run(*status).tone {
                StatusTone::Done => t.accent,
                tone => t.tone(tone),
            }
        }
        State::WaitsFor(_) | State::WaitsForClaude(_) => t.muted,
        State::CanGoOn(_) | State::NoBot | State::DidntComeIn => t.accent,
        State::NoBranch(_) => t.bad,
        State::ComesIn { .. } => t.good,
    }
}

/// What shows under a card: that its work didn't come in, once that asks
/// you what to do, else its [`state`].
pub(in crate::tui::view) fn state_now(app: &App, card: &CardInfo) -> Option<State> {
    let ask = app.asks.whether_done(card.number).and_then(whether_done);
    let missed = ask.and_then(|done| done.missed.as_ref());
    if missed.is_some_and(|missed| missed.again) {
        return Some(State::DidntComeIn);
    }
    let state = state(card);
    // The card names only its newest run: an older one may ask you.
    let older = |run: &&RunSummary| {
        let asks = waits_for_you(run.status, run.wait_reason);
        run.card == Some(card.number) && asks && !asks_to_go_on(run.status, run.wait_reason)
    };
    if let Some(State::WaitsForClaude(_)) = state
        && let Some(asking) = app.runs.iter().find(older)
    {
        return Some(State::Run {
            number: asking.number,
            status: asking.status,
        });
    }
    state
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chosen_card_stays_in_view_with_a_row_for_the_rest() {
        let heights = [3, 4, 3, 3, 4];
        let window = |heights: &[usize], at, was, room| window(heights, at, was, (room, 1));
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
            (5, 60, 2),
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
