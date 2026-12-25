//! The Board screen (spec §10.1, mockup `Board`): the boards' names where
//! there's more than one and the last thing a change said, the columns of
//! cards, and under them what the selected card's own lines don't say of it,
//! or the prompt you are writing.
//!
//! With the board's details off (spec §17.1) a card's state is said in
//! words without run numbers and a comment's confirm line leaves out the
//! models. The columns are drawn by `columns`, an open card by `card`.

mod columns;

use super::chrome::{hrule, part, place};
use super::links::{linked, note_links};
use super::rows::{Row, paint, paint_targets};
use super::text::{tail, tail_cut, wrap};
use super::{Theme, inside};
use crate::tui::app::{App, Connection, Screen};
use crate::tui::board::{Board, Confirm, Prompt};
use crate::tui::spots::Target;
use forge::cards::{State, state, workflow_state};
use forge::columns::wide;
use forge::glyphs::StatusTone;
use forge::text::clean;
use forge_proto::{Actor, CardInfo, PlannedRun};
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
/// then the columns or the open card, then the selected card or what you're
/// writing. With one board there's no name to say: its row is the blank one
/// over the columns, with what a change said in it.
fn parts(app: &App, area: Rect) -> [Rect; 5] {
    let (b, pad) = (&app.board, blank(app, area));
    let around = if b.has_others() { pad } else { 0 };
    let bottom = match &b.prompt {
        Some(prompt) => prompt_height(prompt) + pad * 2,
        None if area.height >= STRIP && b.open.is_none() => 5 + pad * 2,
        None => 0,
    };
    Layout::vertical([
        Constraint::Length(around),
        Constraint::Length(1),
        Constraint::Length(around),
        Constraint::Min(0),
        Constraint::Length(bottom),
    ])
    .areas(area)
}

/// The most rows the open card can be scrolled in a board `area` large.
pub(super) fn card_scroll_most(app: &App, area: Rect) -> usize {
    let [_, _, _, body, _] = parts(app, area);
    super::card::scroll_most(app, inside(body))
}

pub(super) fn board(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let b = &app.board;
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
        (Some(_), _) if b.open.is_some() => super::card::card(frame, app, t, inside(body)),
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
    if let Some(prompt) = &b.prompt {
        draw_prompt(frame, app, t, prompt, text);
    } else if let (Some(card), Some(whole)) = (b.current(), whole) {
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
    // The factory's own board has the factory's name.
    let name = match (b.project(), &app.connection) {
        (Some(project), _) => Some(clean(project)),
        (None, Connection::Connected { factory, .. }) => Some(clean(factory)),
        (None, _) => b.has_others().then(|| "board".into()),
    };
    let over = b.has_others() || (b.info.is_some() && place(app, title.width).is_none());
    if let Some(name) = name.filter(|_| over) {
        let name = Span::styled(name, t.strong);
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
        State::NoBot => t.accent,
    }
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

/// What the open card says about its run, under a line that names its
/// assignee, and what comes after it.
pub(super) fn facts(app: &App, card: &CardInfo, t: &Theme, room: usize) -> Vec<Row> {
    let mut rows = Vec::from_iter(run_row(app, card, t, room));
    rows.extend(comes_of_it(app, card, t, room));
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

pub(super) fn labeled(label: &str, spans: Vec<Span<'static>>, t: &Theme) -> Row {
    let mut all = vec![Span::styled(format!("{label:<LABEL$}"), t.muted)];
    all.extend(spans);
    Row::new(0, all)
}

fn prompt_height(prompt: &Prompt) -> u16 {
    if prompt.confirm.is_some() { 3 } else { 2 }
}

/// The comment you're writing, with the cursor where you type.
fn draw_prompt(frame: &mut Frame<'_>, app: &App, t: &Theme, prompt: &Prompt, area: Rect) {
    let width = usize::from(area.width);
    let label = format!("comment on #{}", prompt.number);
    let typed = tail(&prompt.text, width.saturating_sub(wide(&label) + 3));
    let x = area.x + u16::try_from(wide(&label) + 3 + wide(&typed)).unwrap_or(u16::MAX);
    let row = |by: u16| Rect {
        y: area.y + by,
        height: 1,
        ..area
    };
    if let Some(confirm) = &prompt.confirm {
        let starts = confirm_line(app, t, prompt.number, confirm, width);
        frame.render_widget(starts, row(1));
    }
    let line = vec![
        Span::styled(label, t.muted),
        Span::styled(" › ", t.accent),
        Span::styled(typed, t.text),
    ];
    frame.render_widget(Line::from(line), row(0));
    frame.set_cursor_position((x.min(area.right().saturating_sub(1)), area.y));
}

/// What a comment would start (spec §6.2): each bot, its model with the
/// board's details on (§17.1), and the card if its run would be the card's;
/// who it asks nobody for. Too wide, the keys go first, then where the
/// bots answer.
fn confirm_line(
    app: &App,
    t: &Theme,
    number: u64,
    confirm: &Confirm,
    width: usize,
) -> Line<'static> {
    let models = app.details.shows(Screen::Board);
    // The card's own run first: what's said of the rest stands after them.
    let (own, asked): (Vec<_>, Vec<_>) = confirm.runs.iter().partition(|r| r.card == Some(number));
    let who = |r: &PlannedRun| {
        let model = r.model.as_deref().filter(|_| models);
        let model = model.map(|m| format!(" ({})", clean(m)));
        format!("{}{}", clean(&r.bot), model.unwrap_or_default())
    };
    let own = own
        .into_iter()
        .map(|r| format!("{} on #{number} as its run", who(r)));
    let names: Vec<String> = own.chain(asked.iter().map(|r| who(r))).collect();
    let starts = if names.is_empty() {
        vec![Span::styled("starts nobody", t.muted)]
    } else {
        vec![
            Span::styled("starts ", t.muted),
            Span::styled(names.join(", "), t.accent),
        ]
    };
    let place = (!asked.is_empty()).then(|| Span::styled(" to answer on the card", t.muted));
    let (all, unknown): (Vec<&String>, Vec<&String>) =
        confirm.unknown.iter().partition(|m| *m == "all");
    let mut nobody = Vec::new();
    if !unknown.is_empty() {
        let names: Vec<String> = unknown.iter().map(|m| format!("@{}", clean(m))).collect();
        let none = format!(" · no bot {}", names.join(", "));
        nobody.push(Span::styled(none, t.bad));
    }
    if !all.is_empty() {
        nobody.push(Span::styled(" · @all asks nobody on a card", t.bad));
    }
    let keys = Span::styled(" · ⏎ comment · esc edit", t.muted);
    let line = |place: Option<&Span<'static>>, keys: Option<&Span<'static>>| {
        let spans = starts.iter().chain(place).chain(&nobody).chain(keys);
        Line::from(spans.cloned().collect::<Vec<_>>())
    };
    let ladder = [(place.as_ref(), Some(&keys)), (place.as_ref(), None)];
    let fits = ladder
        .into_iter()
        .map(|(place, keys)| line(place, keys))
        .find(|line| line.width() <= width);
    fits.unwrap_or_else(|| line(None, None))
}

#[cfg(test)]
pub(super) mod tests;
