//! The Board screen (spec §10.1, mockup `Board`): the board's name and the
//! last thing a change said, the columns of cards, and under them the
//! selected card in short, or the prompt you are writing. With the board's
//! details off (spec §17.1) a card's state is said in words without run
//! numbers and a comment's confirm line leaves out the models. The columns
//! are drawn by `columns`, an open card by `card`.

mod columns;

use super::chrome::{hrule, part};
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
use forge_proto::CardInfo;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};

/// The labels' column in the selected card's rows and the edit form.
const LABEL: usize = 12;
/// The height from which the selected card shows under the columns.
const STRIP: u16 = 18;

/// The blank rows around each part: one where the terminal is tall.
fn blank(app: &App, area: Rect) -> u16 {
    u16::from(super::roomy(app, area))
}

/// The board's parts from the top, blank rows between: its name, then the
/// columns or the open card, then the selected card or what you're writing.
fn parts(app: &App, area: Rect) -> [Rect; 5] {
    let (b, pad) = (&app.board, blank(app, area));
    let bottom = match &b.prompt {
        Some(prompt) => prompt_height(prompt) + pad * 2,
        None if area.height >= STRIP && b.open.is_none() => 5 + pad * 2,
        None => 0,
    };
    Layout::vertical([
        Constraint::Length(pad),
        Constraint::Length(1),
        Constraint::Length(pad),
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
    title_line(frame, app, t, inside(title));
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
        (Some(_), _) => columns::columns(frame, app, t, body, pad),
    }
    if under.height == 0 {
        return;
    }
    hrule(frame, t, under);
    let under = Rect {
        y: under.y + 1 + pad,
        height: under.height.saturating_sub(1 + pad),
        ..inside(under)
    };
    match &b.prompt {
        Some(prompt) => draw_prompt(frame, app, t, prompt, under),
        None => {
            if let Some(card) = b.current() {
                let rows = summary(app, card, t, under);
                paint_targets(frame, &app.spots, under, &rows);
                note_links(app, t, under, &rows);
            }
        }
    }
}

/// `shop · 17 cards` between the other projects' boards, or with where it
/// is among them (`2 of 5`) when what the last change came to needs the
/// room.
fn title_line(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let b = &app.board;
    let name = match (
        b.info.as_ref().and_then(|i| i.project.as_deref()),
        &app.connection,
    ) {
        (Some(project), _) => clean(project),
        (None, _) if b.picked.is_some() => clean(b.project().unwrap_or_default()),
        (None, Connection::Connected { factory, .. }) => clean(factory),
        (None, _) => "board".into(),
    };
    let mut shown = vec![Span::styled(name, t.strong)];
    if let Some(info) = &b.info {
        let count = info.cards.len();
        let cards = if count == 1 { "card" } else { "cards" };
        shown.push(Span::styled(format!(" · {count} {cards}"), t.muted));
    }
    let boards = among_others(b, t, &shown);
    let mut spans = if b.notice.is_none() {
        in_a_row(app, boards, area)
    } else {
        Vec::new()
    };
    if spans.is_empty() {
        spans = shown;
        if let Some((at, of)) = b.place().filter(|_| b.has_others()) {
            spans.push(Span::styled(format!(" · {at} of {of}"), t.muted));
        }
    }
    if let Some(notice) = &b.notice {
        let used: usize = spans.iter().map(Span::width).sum();
        let room = usize::from(area.width).saturating_sub(used + 3);
        let style = if notice.refused { t.bad } else { t.muted };
        spans.push(Span::raw("   "));
        spans.push(Span::styled(tail_cut(&notice.text, room), style));
    }
    frame.render_widget(Line::from(spans), area);
}

/// A board's name and what a click on it goes to.
type Named = (Target, Vec<Span<'static>>);

/// The boards in their order, the one that's `shown` in full and the others
/// as a name and how many cards.
fn among_others(b: &Board, t: &Theme, shown: &[Span<'static>]) -> Vec<Named> {
    let before = b.place().map_or(0, |(at, _)| at - 1);
    let mut boards: Vec<Named> = b
        .others()
        .map(|(project, cards)| {
            let name = Span::styled(format!("{} {cards}", clean(project)), t.muted);
            (Target::Board(project.into()), vec![name])
        })
        .collect();
    boards.insert(before, (Target::Screen(Screen::Board), shown.to_vec()));
    boards
}

/// `boards` side by side in `area`, noted for the mouse; none of them where
/// they don't all fit.
fn in_a_row(app: &App, boards: Vec<Named>, area: Rect) -> Vec<Span<'static>> {
    const GAP: &str = "   ";
    let width = |spans: &[Span<'_>]| spans.iter().map(Span::width).sum::<usize>();
    let all = boards.iter().map(|(_, name)| width(name) + GAP.len());
    if all.sum::<usize>() > usize::from(area.width) + GAP.len() {
        return Vec::new();
    }
    let mut spans = Vec::new();
    for (target, name) in boards {
        if !spans.is_empty() {
            spans.push(Span::raw(GAP));
        }
        app.spots
            .note(part(area, width(&spans), width(&name)), target);
        spans.extend(name);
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

/// The selected card in short, under the columns: what it's about, in the
/// rows that the rest leaves of `area`, its run, and what happens when it's
/// done.
fn summary(app: &App, card: &CardInfo, t: &Theme, area: Rect) -> Vec<Row> {
    let room = usize::from(area.width).saturating_sub(LABEL);
    let mut rows = vec![
        Row::new(
            0,
            vec![
                Span::styled(format!("#{} ", card.number), t.strong),
                Span::styled(tail_cut(&clean(&card.title), room), t.strong),
            ],
        )
        .on(Target::Link(card.number)),
    ];
    let facts = facts(app, card, t, room);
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

/// What the summary and the open card say about a card's run, which a click
/// goes to, and what comes after it.
pub(super) fn facts(app: &App, card: &CardInfo, t: &Theme, room: usize) -> Vec<Row> {
    // The state in its tone, and whose it is as plain words.
    let state_of = |state: &State, whose: &str| {
        let words = tail_cut(&said(app, state), room);
        let whose = format!(" · {}", clean(whose));
        let whose = tail_cut(&whose, room.saturating_sub(wide(&words)));
        vec![
            Span::styled(words, state_style(state, t)),
            Span::styled(whose, t.text),
        ]
    };
    let mut rows = Vec::new();
    if let Some(run) = &card.run {
        let status = State::Run {
            number: run.number,
            status: run.status,
        };
        let row = labeled("run", state_of(&status, &run.bot), t);
        rows.push(row.on(Target::Run(run.number)));
    } else if let Some(s) = state(card).filter(|s| !matches!(s, State::Workflow { .. })) {
        let words = tail_cut(&said(app, &s), room);
        let words = Span::styled(words, state_style(&s, t));
        rows.push(labeled("run", vec![words], t));
    }
    if let Some(w) = &card.workflow_run {
        let state = state_of(&workflow_state(w), &w.workflow);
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

/// What a comment's `@bot`s would start (spec §6.2): each bot, its model
/// with the board's details on (§17.1), and the card if its run would be
/// the card's; who it asks nobody for.
fn confirm_line(
    app: &App,
    t: &Theme,
    number: u64,
    confirm: &Confirm,
    width: usize,
) -> Line<'static> {
    let models = app.details.shows(Screen::Board);
    let who: Vec<String> = confirm
        .runs
        .iter()
        .map(|r| {
            let model = r
                .model
                .as_deref()
                .filter(|_| models)
                .map(|m| format!(" ({})", clean(m)));
            let card = (r.card == Some(number)).then(|| format!(" on #{number} as its run"));
            format!(
                "{}{}{}",
                clean(&r.bot),
                model.unwrap_or_default(),
                card.unwrap_or_default()
            )
        })
        .collect();
    let mut spans = Vec::new();
    if who.is_empty() {
        spans.push(Span::styled("starts nobody", t.muted));
    } else {
        spans.push(Span::styled("starts ", t.muted));
        spans.push(Span::styled(who.join(", "), t.accent));
        spans.push(Span::styled(", each in its chat", t.muted));
    }
    if !confirm.unknown.is_empty() {
        let names: Vec<String> = confirm
            .unknown
            .iter()
            .map(|m| format!("@{}", clean(m)))
            .collect();
        spans.push(Span::styled(
            format!(" · no bot {}", names.join(", ")),
            t.bad,
        ));
    }
    let said: String = spans.iter().map(|s| s.content.as_ref()).collect();
    let keys = " · ⏎ comment · esc edit";
    if wide(&said) + wide(keys) <= width {
        spans.push(Span::styled(keys, t.muted));
    }
    Line::from(spans)
}

#[cfg(test)]
pub(super) mod tests;
