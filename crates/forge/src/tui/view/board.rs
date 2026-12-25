//! The Board screen (spec §10.1, mockup `Board`): the boards' names where
//! there's more than one and the last thing a change said, the columns of
//! cards, and under them what the selected card's own lines don't say of it.
//! A card that's open has all of it, as a place of the chat's.
//!
//! With the board's details off (spec §17.1) a card's state is said in
//! words without run numbers. The columns are drawn by `columns`.

mod columns;

use super::chrome::{hrule, part, place};
use super::links::{linked, note_links};
use super::rows::{Row, paint, paint_targets};
use super::text::{tail_cut, wrap};
use super::{Theme, inside};
use crate::tui::app::{App, Connection, Screen};
use crate::tui::board::Board;
use crate::tui::not_done::whether_done;
use crate::tui::spots::Target;
use forge::cards::{State, state, workflow_state};
use forge::columns::wide;
use forge::glyphs::StatusTone;
use forge::text::clean;
use forge_proto::{Actor, CardInfo};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};

/// A row's words, each in its style.
type Spans = Vec<Span<'static>>;

/// The labels' column in the selected card's rows and the edit form.
const LABEL: usize = 12;
/// The height from which the selected card shows under the columns.
const STRIP: u16 = 18;

/// The blank rows around each part: one where the terminal is tall.
fn blank(app: &App, area: Rect) -> u16 {
    u16::from(super::roomy(app, area))
}

/// The board's parts from the top, blank rows between: the boards' names,
/// then the columns, then the selected card. With one board there's no name
/// to say: its row is the blank one over the columns, with what a change
/// said in it.
fn parts(app: &App, area: Rect) -> [Rect; 5] {
    let (b, pad) = (&app.board, blank(app, area));
    let around = if b.has_others() { pad } else { 0 };
    let bottom = if area.height >= STRIP { 5 + pad * 2 } else { 0 };
    Layout::vertical([
        Constraint::Length(around),
        Constraint::Length(1),
        Constraint::Length(around),
        Constraint::Min(0),
        Constraint::Length(bottom),
    ])
    .areas(area)
}

pub(super) fn board(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let b = &app.board;
    if b.open.is_some() && b.info.is_some() {
        return super::chat::card_page(frame, app, t, area);
    }
    let pad = blank(app, area);
    let [_, title, _, body, under] = parts(app, area);
    title_line(frame, app, t, title);
    let mut whole = None;
    match (&b.info, &app.connection) {
        (None, Connection::Lost) => {
            let text = "Forge stopped, and is starting again. The board comes back with it.";
            paint(frame, inside(body), &[Row::text(0, text, t.muted)]);
        }
        (None, Connection::AnotherVersion) => {
            let text = "Another version of Forge runs now. /quit, then open `forge` again.";
            paint(frame, inside(body), &[Row::text(0, text, t.muted)]);
        }
        (None, Connection::Refused(why)) => {
            paint(frame, inside(body), &[Row::text(0, why, t.muted)]);
        }
        (None, _) => paint(
            frame,
            inside(body),
            &[Row::text(0, "loading the board…", t.muted)],
        ),
        (Some(_), _) => whole = columns::columns(frame, app, t, body, pad),
    }
    if under.height == 0 {
        return;
    }
    let text = Rect {
        y: under.y + 1 + pad,
        height: under.height.saturating_sub(1 + pad),
        ..inside(under)
    };
    hrule(frame, t, under);
    if let (Some(card), Some(whole)) = (b.current(), whole) {
        let rows = summary(app, card, whole, t, text);
        // Of a card that has no more to say they stay empty: closing them
        // would move the columns as you go from card to card.
        paint_targets(frame, &app.spots, text, &rows);
        note_links(app, t, text, &rows);
    }
}

/// The shown board's name between the other projects' boards, or with where
/// it is among them (`2 of 5`) where they don't fit, or while what the last
/// change came to needs the room. Where there's no other board, its name if
/// the header has no room for that. How many cards it has, its columns say.
fn title_line(frame: &mut Frame<'_>, app: &App, t: &Theme, title: Rect) {
    let (b, area) = (&app.board, inside(title));
    let mut spans = Vec::new();
    let over = b.has_others() || (b.info.is_some() && place(app, title.width).is_none());
    if let Some(name) = b.project().filter(|_| over) {
        let name = Span::styled(clean(name), t.strong);
        if b.notice.is_none() {
            spans = in_a_row(app, among_others(b, t, &name), area);
        }
        if spans.is_empty() {
            let place = b.place().filter(|_| b.has_others());
            let place = place.map(|(at, of)| format!(" · {at} of {of}"));
            spans.push(name);
            spans.extend(place.map(|place| Span::styled(place, t.muted)));
        }
    }
    if let Some(notice) = &b.notice {
        if !spans.is_empty() {
            spans.push(Span::raw("   "));
        }
        let used: usize = spans.iter().map(Span::width).sum();
        let room = usize::from(area.width).saturating_sub(used);
        let style = if notice.refused { t.bad } else { t.muted };
        spans.push(Span::styled(tail_cut(&notice.text, room), style));
    }
    frame.render_widget(Line::from(spans), area);
}

/// A board's name and what a click on it goes to.
type Named = (Target, Span<'static>);

/// The boards in their order, the one that's `shown` by its name and the
/// others with how many cards they have.
fn among_others(b: &Board, t: &Theme, shown: &Span<'static>) -> Vec<Named> {
    let before = b.place().map_or(0, |(at, _)| at - 1);
    let mut boards: Vec<Named> = b
        .others()
        .map(|(project, cards)| {
            let name = Span::styled(format!("{} {cards}", clean(project)), t.muted);
            (Target::Board(project.into()), name)
        })
        .collect();
    boards.insert(before, (Target::Screen(Screen::Board), shown.clone()));
    boards
}

/// `boards` side by side in `area`, noted for the mouse; none of them where
/// they don't all fit.
fn in_a_row(app: &App, boards: Vec<Named>, area: Rect) -> Vec<Span<'static>> {
    const GAP: &str = "   ";
    let all = boards.iter().map(|(_, name)| name.width() + GAP.len());
    if all.sum::<usize>() > usize::from(area.width) + GAP.len() {
        return Vec::new();
    }
    let mut spans: Vec<Span<'static>> = Vec::new();
    for (target, name) in boards {
        if !spans.is_empty() {
            spans.push(Span::raw(GAP));
        }
        let from = spans.iter().map(Span::width).sum();
        app.spots.note(part(area, from, name.width()), target);
        spans.push(name);
    }
    spans
}

/// A card's state as the board says it: in words alone with the board's
/// details off, with its run's number with them on (spec §17.1).
fn said(app: &App, state: &State) -> String {
    if app.details.shows(Screen::Board) {
        state.words()
    } else {
        state.overview()
    }
}

/// A card's state in its run's tone, except that a card whose run is done
/// is green here, where the runs list mutes it (the mockups mute both).
pub(super) fn state_style(state: &State, t: &Theme) -> Style {
    match state {
        State::Run { status, .. } | State::Workflow { status, .. } => {
            match forge::glyphs::run(*status).tone {
                StatusTone::Done => t.good,
                tone => t.tone(tone),
            }
        }
        State::WaitsFor(_) => t.muted,
        State::NoBot | State::DidntComeIn => t.accent,
        State::NoBranch(_) => t.bad,
        State::ComesIn { .. } => t.good,
    }
}

/// What shows under a card: that its work didn't come in, once that asks
/// you what to do, else its [`state`].
fn state_now(app: &App, card: &CardInfo) -> Option<State> {
    let ask = app.asks.whether_done(card.number).and_then(whether_done);
    let missed = ask.and_then(|done| done.missed.as_ref());
    if missed.is_some_and(|missed| missed.again) {
        return Some(State::DidntComeIn);
    }
    state(card)
}

/// What the selected card's own lines in its column don't say of it, under
/// the columns: its title, who it's for and its run where they're cut there,
/// what it's about, in the rows that the rest leaves of `area`, and what
/// happens when it's done.
fn summary(app: &App, card: &CardInfo, whole: columns::Whole, t: &Theme, area: Rect) -> Vec<Row> {
    let room = usize::from(area.width).saturating_sub(LABEL);
    let mut rows = Vec::new();
    if !whole.title {
        let title = [format!("#{} ", card.number), clean(&card.title)].concat();
        let title = tail_cut(&title, usize::from(area.width));
        rows.push(Row::text(0, title, t.strong).on(Target::Link(card.number)));
    }
    let mut facts = Vec::new();
    if !whole.who {
        let who = match &card.assignee {
            Some(Actor::Bot(id)) => clean(id),
            Some(Actor::You) => "you".into(),
            Some(Actor::Forge) => "forge".into(),
            None => "unassigned".into(),
        };
        let who = Span::styled(tail_cut(&who, room), t.text);
        facts.push(labeled("for", vec![who], t));
    }
    if !whole.run {
        facts.extend(run_row(app, card, t, room));
    }
    facts.extend(comes_of_it(app, card, t, room));
    let spare = usize::from(area.height).saturating_sub(rows.len() + facts.len());
    let about = clean(&card.description);
    let about = about.lines().map(str::trim).filter(|l| !l.is_empty());
    let mut about: Vec<String> = about.flat_map(|l| wrap(l, room.max(1))).collect();
    let most = spare.max(1);
    if about.len() > most {
        let rest = about.split_off(most - 1).join(" ");
        about.push(tail_cut(&rest, room));
    }
    for (i, line) in about.into_iter().enumerate() {
        let label = if i == 0 { "about" } else { "" };
        rows.push(labeled(label, vec![Span::styled(line, t.text)], t));
    }
    rows.extend(facts);
    rows
}

/// `state` in its tone, and `whose` it is as plain words.
fn state_of(app: &App, state: &State, whose: Option<&str>, t: &Theme, room: usize) -> Spans {
    let words = tail_cut(&said(app, state), room);
    let left = room.saturating_sub(wide(&words));
    let whose = whose.map(|whose| tail_cut(&format!(" · {}", clean(whose)), left));
    let mut spans = vec![Span::styled(words, state_style(state, t))];
    spans.extend(whose.map(|whose| Span::styled(whose, t.text)));
    spans
}

/// A card's run, which a click goes to, or why it has none yet, and the bot
/// it's by where that's another than the card's, which stands beside it.
fn run_row(app: &App, card: &CardInfo, t: &Theme, room: usize) -> Option<Row> {
    if let Some(why @ State::NoBranch(_)) = state(card) {
        // Its own line has room only for that it can't start.
        let why = Span::styled(tail_cut(&why.words(), room), state_style(&why, t));
        return Some(labeled("run", vec![why], t));
    }
    let Some(run) = &card.run else {
        let state = state(card).filter(|s| !matches!(s, State::Workflow { .. }))?;
        return Some(labeled("run", state_of(app, &state, None, t, room), t));
    };
    let state = State::Run {
        number: run.number,
        status: run.status,
    };
    let own = card.assignee == Some(Actor::Bot(run.bot.clone()));
    let whose = (!own).then_some(run.bot.as_str());
    let row = labeled("run", state_of(app, &state, whose, t, room), t);
    Some(row.on(Target::Run(run.number)))
}

/// A card's workflow, and which cards start when it's done.
fn comes_of_it(app: &App, card: &CardInfo, t: &Theme, room: usize) -> Vec<Row> {
    let mut rows = Vec::new();
    if let Some(w) = &card.workflow_run {
        let state = state_of(app, &workflow_state(w), Some(&w.workflow), t, room);
        rows.push(labeled("workflow", state, t));
    } else if let Some(name) = &card.workflow {
        let words = format!("{}, when it comes into {}", clean(name), app.board.ready());
        let words = Span::styled(tail_cut(&words, room), t.text);
        rows.push(labeled("workflow", vec![words], t));
    }
    let then = then(&app.board, card);
    if !then.is_empty() {
        rows.push(labeled("then", linked(app, &then, t, room), t));
    }
    rows
}

/// What a card holds up: `#63 starts when #61 is done`.
fn then(b: &Board, card: &CardInfo) -> String {
    let waiting = b.waiting_on(card.number);
    if waiting.is_empty() {
        return String::new();
    }
    let numbers: Vec<String> = waiting.iter().map(|n| format!("#{n}")).collect();
    let verb = if waiting.len() == 1 {
        "starts"
    } else {
        "start"
    };
    format!(
        "{} {verb} when #{} is done",
        numbers.join(", "),
        card.number
    )
}

fn labeled(label: &str, spans: Vec<Span<'static>>, t: &Theme) -> Row {
    let mut all = vec![Span::styled(format!("{label:<LABEL$}"), t.muted)];
    all.extend(spans);
    Row::new(0, all)
}

#[cfg(test)]
pub(super) mod tests;
