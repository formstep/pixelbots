//! First launch's form in the chat (spec §13.1, `docs/design/Launch.html`):
//! Forge's question, what it read, your answer, and the bots it suggests,
//! as rows of which the chat shows the window around the bot selected.
//!
//! What forged says (the folder, what it read, why it refused) is a line
//! of its own each, closed up; a row it wraps onto hangs a column in.

use super::Theme;
use super::rows::Row;
use super::text::wrap;
use crate::tui::first_launch::{LaunchForm, Pick, Step};
use forge::text::{closed_up, one_line};
use ratatui::style::Style;
use ratatui::text::Span;

/// What forged says, on one line.
fn said(text: &str) -> String {
    closed_up(&one_line(text)).trim().to_string()
}

/// The form's rows as they're laid out, `width` columns wide.
struct Rows {
    rows: Vec<Row>,
    width: usize,
}

impl Rows {
    /// A line of Forge's: a row it wraps onto hangs a column in.
    fn say(&mut self, text: &str, style: Style) {
        for (i, piece) in wrap(text, self.width.saturating_sub(1).max(1))
            .into_iter()
            .enumerate()
        {
            self.rows.push(Row::text(u16::from(i > 0), piece, style));
        }
    }
}

/// The form laid out: its rows, the row the bot selected starts at, if
/// the list is shown, and what must stay in sight under it however the
/// list scrolls (why `⏎` adds nothing, or why forged didn't add).
struct Laid {
    rows: Vec<Row>,
    selected: Option<usize>,
    pinned: Vec<Row>,
}

fn lay_out(form: &LaunchForm, width: usize, t: &Theme) -> Laid {
    let mut out = Rows {
        rows: Vec::new(),
        width,
    };
    asked(form, &mut out, t);
    if !matches!(form.step, Step::Picking | Step::Adding) {
        return Laid {
            rows: out.rows,
            selected: None,
            pinned: Vec::new(),
        };
    }
    let selected = listed(form, &mut out, t);
    let mut pinned = Rows {
        rows: Vec::new(),
        width,
    };
    for line in form.refused.iter().flat_map(|why| why.lines()) {
        pinned.say(&said(line), t.bad);
    }
    if let Some(why) = form.held().filter(|_| form.step == Step::Picking) {
        pinned.say(&format!("Nothing to add yet: {why}."), t.muted);
    }
    if form.step == Step::Adding {
        pinned.say("Adding them…", t.muted);
    }
    Laid {
        rows: out.rows,
        selected,
        pinned: pinned.rows,
    }
}

/// Forge's question, what it read, and your answer.
fn asked(form: &LaunchForm, out: &mut Rows, t: &Theme) {
    out.say(
        if form.first {
            "Welcome. This factory has no bots yet."
        } else {
            "Forge's starter bots, for this factory."
        },
        t.text,
    );
    // Asked, unless forged said at once why it wouldn't read it.
    if let Some(folder) = form
        .folder
        .as_deref()
        .filter(|_| form.step != Step::Opening && (form.read || form.unread.is_none()))
    {
        let folder = said(folder);
        out.say(
            &format!(
                "May I read the repo in {folder}? I'd look at its files' names and the few that \
                 say what it's built with (Cargo.toml, package.json, CI), and nothing leaves this \
                 Mac."
            ),
            t.text,
        );
    }
    if form.step == Step::Reading {
        out.say("Reading it…", t.muted);
    }
    if let Some(found) = &form.found {
        out.say(&format!("With your OK I read it: {}.", said(found)), t.text);
    }
    if let Some(unread) = &form.unread {
        out.say(&format!("{}.", said(unread)), t.muted);
    }
    if matches!(form.step, Step::Opening | Step::Asking | Step::Reading) {
        return;
    }
    out.say("What should bots help you with?", t.text);
    if form.step == Step::Answering {
        out.say(&format!("› {}▍", form.answer), t.accent);
    } else if !form.answer.trim().is_empty() {
        out.say(&format!("you: {}", form.answer.trim()), t.strong);
    }
    if form.step == Step::Answering {
        for line in form.refused.iter().flat_map(|why| why.lines()) {
            out.say(&said(line), t.bad);
        }
    }
    if form.step == Step::Suggesting {
        out.say("Picking bots for that…", t.muted);
    }
}

/// The bots suggested; the row the one selected starts at.
fn listed(form: &LaunchForm, out: &mut Rows, t: &Theme) -> Option<usize> {
    let n = form
        .picks
        .iter()
        .filter(|p| p.bot.ticked && !p.here)
        .count();
    let suggest = match n {
        0 => "I suggest no more bots".to_string(),
        1 => "I suggest 1 bot".to_string(),
        n => format!("I suggest {n} bots"),
    };
    out.say(
        &format!("{suggest}. p shows what one may do, to narrow it before it's added."),
        t.text,
    );
    let mut selected = None;
    for (i, pick) in form.picks.iter().enumerate() {
        if i == form.at {
            selected = Some(out.rows.len());
        }
        out.rows.extend(pick_rows(pick, i == form.at, out.width, t));
    }
    selected
}

/// A bot in the list: ticked or not, its job and what it may do, or why it
/// starts unticked; what forged said of your narrowing under it.
fn pick_rows(pick: &Pick, selected: bool, width: usize, t: &Theme) -> Vec<Row> {
    let tick = if pick.ticked { "[x]" } else { "[ ]" };
    let what = match (&pick.bot.why, pick.ticked) {
        (Some(why), false) => said(why),
        _ => format!("{} · {}", said(&pick.bot.job), said(&pick.bot.permissions)),
    };
    let narrowed = match (&pick.narrowed, pick.checking) {
        (_, true) => " · checking your change…",
        (Some(_), false) if pick.bot.refused.is_empty() => " · narrowed",
        _ => "",
    };
    let text = format!("{tick} {}  {what}{narrowed}", pick.bot.id);
    let style = if selected { t.accent } else { t.text };
    // `›` marks the bot selected; a row it wraps onto hangs under its job.
    let hang = (7 + pick.bot.id.chars().count()).min(width / 2);
    let mut pieces = wrap(&text, width.saturating_sub(2).max(1)).into_iter();
    let first = pieces.next().unwrap_or_default();
    let rest = pieces.collect::<Vec<_>>().join(" ");
    let mark = if selected { "› " } else { "  " };
    let spans = vec![Span::styled(mark, t.accent), Span::styled(first, style)];
    let mut rows = vec![Row::new(0, spans)];
    for piece in wrap(&rest, width.saturating_sub(hang).max(1)) {
        if !piece.is_empty() {
            rows.push(Row::text(u16::try_from(hang).unwrap_or(0), piece, style));
        }
    }
    if !pick.bot.refused.is_empty() {
        let head = "your change isn't taken (p to edit it again):";
        rows.push(Row::text(6, head, t.bad));
        for why in &pick.bot.refused {
            for piece in wrap(&said(why), width.saturating_sub(9).max(1)) {
                rows.push(Row::text(8, piece, t.bad));
            }
        }
    }
    rows
}

/// The rows the chat shows of the form at `width` columns, in `room` rows:
/// its end, or the window around the bot selected with a row saying how
/// many more are above and below; what's pinned is always at its foot.
pub(super) fn window(form: &LaunchForm, width: u16, room: usize, t: &Theme) -> Vec<Row> {
    let Laid {
        rows,
        selected,
        mut pinned,
    } = lay_out(form, usize::from(width), t);
    if pinned.len() >= room {
        return pinned.split_off(pinned.len() - room);
    }
    let left = room - pinned.len();
    if rows.len() <= left {
        return rows.into_iter().chain(pinned).collect();
    }
    // A row each to say what's above and below.
    let shown = left.saturating_sub(2).max(1);
    let end = match selected {
        Some(at) => (at + shown / 2 + 1).clamp(shown, rows.len()),
        None => rows.len(),
    };
    let start = end - shown;
    let more = |n: usize, way: &str| Row::text(0, format!("{way} {n} more rows"), t.muted);
    let total = rows.len();
    let mut out = Vec::with_capacity(room);
    if start > 0 {
        out.push(more(start, "↑"));
    }
    out.extend(rows.into_iter().skip(start).take(shown));
    if end < total {
        out.push(more(total - end, "↓"));
    }
    out.extend(pinned);
    out
}

/// What the composer says while the form is open, which takes the keys.
pub(super) fn placeholder(form: &LaunchForm) -> &'static str {
    match form.step {
        Step::Asking => "Answer Forge above: y or n · esc for later",
        Step::Answering => "Write your answer above · ⏎ sends it · esc for later",
        Step::Picking => "Pick the bots above · esc for later",
        Step::Opening | Step::Reading | Step::Suggesting | Step::Adding => {
            "Forge is setting up above · esc for later"
        }
    }
}
