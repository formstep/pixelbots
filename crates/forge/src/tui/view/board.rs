//! The Board screen (spec §10.1, mockup `Board`): the board's name and the
//! last thing a change said, the columns of cards, and under them the
//! selected card in short, or the prompt you are writing. With the board's
//! details off (spec §17.1) a card's state is said in words without run
//! numbers and a comment's confirm line leaves out the models. The columns
//! are drawn by `columns`, an open card by `card`.

mod columns;

use super::Theme;
use super::avatar;
use super::chrome::hrule;
use super::rows::{Row, paint};
use super::text::{tail, tail_cut};
use crate::tui::app::{App, Connection, Screen};
use crate::tui::board::{Board, Choice, Confirm, Field, Prompt};
use forge::cards::{State, column as column_name, state, workflow_state};
use forge::columns::wide;
use forge::glyphs::StatusTone;
use forge::text::clean;
use forge_proto::CardInfo;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};

/// Blank columns left and right of the screen's text.
const MARGIN: u16 = 2;
/// The labels' column in the selected card's rows and the edit form.
const LABEL: usize = 12;
/// The height from which the selected card shows under the columns.
const STRIP: u16 = 18;

/// The blank rows around each part: one where the terminal is tall.
fn blank(area: Rect) -> u16 {
    u16::from(area.height >= super::ROOMY)
}

/// The board's parts from the top, blank rows between: its name, then the
/// columns or the open card, then the selected card or what you're writing.
fn parts(app: &App, area: Rect) -> [Rect; 5] {
    let (b, pad) = (&app.board, blank(area));
    let bottom = match &b.prompt {
        Some(prompt) => prompt_height(prompt) + pad,
        None if area.height >= STRIP && b.open.is_none() => 5 + pad,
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
    let pad = blank(area);
    let [_, title, _, body, under] = parts(app, area);
    title_line(frame, app, t, inside(title));
    match (&b.info, &app.connection) {
        (None, Connection::Lost) => {
            let text = "Forge's background service isn't running; `forge daemon start` starts it";
            paint(frame, inside(body), &[Row::text(0, text, t.muted)]);
        }
        (None, Connection::NoFactory) => {
            let text = "no factory yet; `forge factory init ~/factories/<name>` makes one";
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
                paint(frame, under, &summary(app, card, t, under.width));
            }
        }
    }
}

fn inside(area: Rect) -> Rect {
    Rect {
        x: area.x + MARGIN.min(area.width),
        width: area.width.saturating_sub(MARGIN * 2),
        ..area
    }
}

/// `shop · 17 cards`, and what the last change came to.
fn title_line(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let b = &app.board;
    let name = match (
        b.info.as_ref().and_then(|i| i.project.as_deref()),
        &app.connection,
    ) {
        (Some(project), _) => clean(project),
        (None, Connection::Connected { factory, .. }) => clean(factory),
        (None, _) => "board".into(),
    };
    let count = b.info.as_ref().map_or(0, |i| i.cards.len());
    let mut spans = vec![
        Span::styled(name, t.strong),
        Span::styled(
            format!(" · {count} {}", if count == 1 { "card" } else { "cards" }),
            t.muted,
        ),
    ];
    if let Some(notice) = &b.notice {
        let used: usize = spans.iter().map(Span::width).sum();
        let room = usize::from(area.width).saturating_sub(used + 3);
        let style = if notice.refused { t.bad } else { t.muted };
        spans.push(Span::raw("   "));
        spans.push(Span::styled(tail_cut(&notice.text, room), style));
    }
    frame.render_widget(Line::from(spans), area);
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

/// The selected card in short, under the columns: what it's about, its
/// run, and what happens when it's done.
fn summary(app: &App, card: &CardInfo, t: &Theme, width: u16) -> Vec<Row> {
    let room = usize::from(width).saturating_sub(LABEL);
    let mut rows = vec![Row::new(
        0,
        vec![
            Span::styled(format!("#{} ", card.number), t.strong),
            Span::styled(tail_cut(&clean(&card.title), room), t.strong),
        ],
    )];
    let about = clean(&card.description);
    let about = about
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("no description");
    rows.push(labeled(
        "about",
        vec![Span::styled(tail_cut(about, room), t.text)],
        t,
    ));
    for (label, spans) in facts(app, card, t, room) {
        rows.push(labeled(label, spans, t));
    }
    rows
}

/// What the summary and the open card say about a card's run and what
/// comes after it.
pub(super) fn facts(
    app: &App,
    card: &CardInfo,
    t: &Theme,
    room: usize,
) -> Vec<(&'static str, Vec<Span<'static>>)> {
    let mut rows = Vec::new();
    if let Some(run) = &card.run {
        let status = State::Run {
            number: run.number,
            status: run.status,
        };
        let words = format!("{} · {}", said(app, &status), clean(&run.bot));
        rows.push((
            "run",
            vec![Span::styled(
                tail_cut(&words, room),
                state_style(&status, t),
            )],
        ));
    } else if let Some(s) = state(card).filter(|s| !matches!(s, State::Workflow { .. })) {
        rows.push((
            "run",
            vec![Span::styled(
                tail_cut(&said(app, &s), room),
                state_style(&s, t),
            )],
        ));
    }
    if let Some(w) = &card.workflow_run {
        let status = workflow_state(w);
        let words = format!("{} · {}", said(app, &status), clean(&w.workflow));
        rows.push((
            "workflow",
            vec![Span::styled(
                tail_cut(&words, room),
                state_style(&status, t),
            )],
        ));
    } else if let Some(name) = &card.workflow {
        let words = format!("{}, when it comes into Ready", clean(name));
        rows.push((
            "workflow",
            vec![Span::styled(tail_cut(&words, room), t.text)],
        ));
    }
    let then = then(&app.board, card);
    if !then.is_empty() {
        rows.push(("then", vec![Span::styled(tail_cut(&then, room), t.text)]));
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
    match prompt {
        Prompt::Comment {
            confirm: Some(_), ..
        } => 3,
        Prompt::New { .. } | Prompt::Comment { .. } => 2,
        Prompt::Edit(_) => 2 + u16::try_from(Field::ALL.len()).unwrap_or(6),
        Prompt::Assign { choices, .. } => 2 + u16::try_from(choices.len()).unwrap_or(12).min(12),
    }
}

/// The prompt you're writing, with the cursor where you type.
fn draw_prompt(frame: &mut Frame<'_>, app: &App, t: &Theme, prompt: &Prompt, area: Rect) {
    let width = usize::from(area.width);
    let line = |label: String, text: &str| {
        let room = width.saturating_sub(wide(&label) + 3);
        (label, tail(text, room))
    };
    let (label, typed, y) = match prompt {
        Prompt::New { column, title } => {
            let (label, typed) = line(format!("new card in {}", column_name(*column)), title);
            (label, typed, area.y)
        }
        Prompt::Comment {
            number,
            text,
            confirm,
        } => {
            let (label, typed) = line(format!("comment on #{number}"), text);
            if let Some(confirm) = confirm {
                let row = Rect {
                    y: area.y + 1,
                    height: 1,
                    ..area
                };
                frame.render_widget(confirm_line(app, t, *number, confirm, width), row);
            }
            (label, typed, area.y)
        }
        Prompt::Edit(form) => {
            let mut rows = vec![Row::new(
                0,
                vec![
                    Span::styled(format!("edit #{}", form.number), t.strong),
                    Span::styled(" · what you change is sent; tab to the next field", t.muted),
                ],
            )];
            let room = width.saturating_sub(LABEL + 2);
            for (i, field) in Field::ALL.iter().enumerate() {
                let at = i == form.at;
                let marker = if at { "› " } else { "  " };
                let value = if at {
                    tail(&form.values[i], room)
                } else {
                    tail_cut(&form.values[i], room)
                };
                let row = Row::new(
                    0,
                    vec![
                        Span::styled(marker, t.accent),
                        Span::styled(format!("{:<LABEL$}", field.label()), t.muted),
                        Span::styled(value, t.text),
                    ],
                );
                rows.push(if at {
                    row.fill(0, area.width, t.selected)
                } else {
                    row
                });
            }
            paint(frame, area, &rows);
            let typed = tail(&form.values[form.at], room);
            let x = area.x + u16::try_from(2 + LABEL + wide(&typed)).unwrap_or(u16::MAX);
            let y = area.y + 1 + u16::try_from(form.at).unwrap_or(0);
            frame.set_cursor_position((x.min(area.right().saturating_sub(1)), y));
            return;
        }
        Prompt::Assign {
            number,
            choices,
            at,
            ..
        } => {
            paint(frame, area, &assign_rows(app, t, *number, choices, *at));
            return;
        }
    };
    frame.render_widget(
        Line::from(vec![
            Span::styled(label.clone(), t.muted),
            Span::styled(" › ", t.accent),
            Span::styled(typed.clone(), t.text),
        ]),
        Rect {
            y,
            height: 1,
            ..area
        },
    );
    let x = area.x + u16::try_from(wide(&label) + 3 + wide(&typed)).unwrap_or(u16::MAX);
    frame.set_cursor_position((x.min(area.right().saturating_sub(1)), y));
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

fn assign_rows(app: &App, t: &Theme, number: u64, choices: &[Choice], at: usize) -> Vec<Row> {
    let mut rows = vec![Row::text(0, format!("assign #{number} to"), t.strong)];
    for (i, choice) in choices.iter().enumerate() {
        let key = if i < 9 {
            format!("{} ", i + 1)
        } else {
            "  ".into()
        };
        let mut spans = vec![
            Span::styled(if i == at { "› " } else { "  " }, t.accent),
            Span::styled(key, t.strong),
        ];
        match choice {
            Choice::Bot(id) => {
                spans.extend(super::avatar::line(app, t, id));
                spans.push(Span::raw(" "));
            }
            Choice::You | Choice::Nobody => spans.push(Span::raw(" ".repeat(avatar::WIDTH))),
        }
        spans.push(Span::styled(clean(choice.name()), t.text));
        let row = Row::new(0, spans);
        rows.push(if i == at {
            row.fill(0, 40, t.selected)
        } else {
            row
        });
    }
    rows
}

#[cfg(test)]
pub(super) mod tests;
