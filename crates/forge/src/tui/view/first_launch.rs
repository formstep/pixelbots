//! First launch's form in the chat (spec §13.1, `docs/design/Launch.html`):
//! Forge's question, what it read, your answer, and the bots it suggests,
//! as rows of which the chat shows the window around the bot selected.
//!
//! What forged says (the folder, what it read, why it refused) is a line
//! of its own each, closed up; a row it wraps onto hangs a column in.

use super::Theme;
use super::ask::{PICKED, Room, UNPICKED};
use super::cursor::Cursor;
use super::field::{At, Keys, Shown, field};
use super::rows::Row;
use super::text::wrap;
use crate::tui::first_launch::{LaunchForm, Pick, Reply, Step};
use forge::text::{closed_up, one_line};
use ratatui::style::Style;
use ratatui::text::Span;

/// What forged says, on one line.
fn said(text: &str) -> String {
    closed_up(&one_line(text)).trim().to_string()
}

/// The form's rows as they're laid out, `width` columns wide.
struct Page {
    rows: Vec<Row>,
    width: usize,
    /// Whether a blank row goes between its parts.
    room: Room,
    /// How it shows the answer or the bot that's picked.
    picked: Cursor,
    /// Where the cursor is, while you write in it.
    cursor: Option<At>,
}

impl Page {
    fn new(width: usize, room: Room, picked: Cursor) -> Self {
        Self {
            rows: Vec::new(),
            width,
            room,
            picked,
            cursor: None,
        }
    }

    /// What only Forge says, with no word of forged's or a repo's in it:
    /// each row starts at the edge.
    fn tell(&mut self, text: &'static str, style: Style) {
        let lines = wrap(text, self.width);
        self.rows
            .extend(lines.into_iter().map(|l| Row::text(0, l, style)));
    }

    /// Ends a part: a blank row, where there's room for one.
    fn gap(&mut self) {
        if self.room == Room::Roomy {
            self.rows.push(Row::blank());
        }
    }

    /// An answer: its key and what it does, marked and lit if picked.
    fn reply(&mut self, key: char, what: &'static str, picked: bool, t: &Theme) {
        let mark = if picked { PICKED } else { UNPICKED };
        let spans = vec![
            Span::styled(mark, self.picked.mark(t)),
            Span::styled(key.to_string(), t.accent),
            Span::raw("  "),
            Span::styled(what, t.text),
        ];
        let row = vec![Row::new(0, spans)];
        self.rows.extend(if picked {
            lit(row, self.width, self.picked, t)
        } else {
            row
        });
    }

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
    cursor: Option<At>,
}

fn lay_out(form: &LaunchForm, width: usize, t: &Theme, room: Room, picked: Cursor) -> Laid {
    let mut out = Page::new(width, room, picked);
    asked(form, &mut out, t);
    if !matches!(form.step, Step::Picking | Step::Adding) {
        return Laid {
            rows: out.rows,
            selected: None,
            pinned: Vec::new(),
            cursor: out.cursor,
        };
    }
    out.gap();
    let selected = listed(form, &mut out, t);
    let mut pinned = Page::new(width, room, picked);
    if form.refused.is_some() || form.held().is_some() || form.step == Step::Adding {
        pinned.gap();
    }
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
        cursor: None,
    }
}

/// Forge's question, what it read, and your answer.
fn asked(form: &LaunchForm, out: &mut Page, t: &Theme) {
    if let Some(lead) = &form.alone {
        out.say("Welcome to Forge", t.strong);
        out.tell(
            "A team of AI bots that builds, tests, reviews and repairs your software.",
            t.muted,
        );
        out.say(
            &format!("{} leads it, and is here already.", said(lead)),
            t.muted,
        );
        out.tell("Answer two questions, and I suggest others.", t.muted);
    } else {
        out.say("Forge's starter bots, for this factory.", t.strong);
    }
    if form.step == Step::Opening {
        return;
    }
    // Asked, unless forged said at once why it wouldn't read it.
    let asked = form.read || form.unread.is_none();
    if let Some(folder) = form.folder.as_deref().filter(|_| asked) {
        out.gap();
        out.say(
            &format!("May I read the repo in {}?", said(folder)),
            t.strong,
        );
        out.tell(
            "I'd look at its files' names and the few that say what it's built with \
             (Cargo.toml, package.json, CI). Nothing leaves this Mac.",
            t.muted,
        );
    }
    if form.step == Step::Asking {
        out.gap();
        for reply in Reply::ALL {
            let what = match reply {
                Reply::Read => "yes, read it",
                Reply::GoOn => "no, go on without it",
            };
            out.reply(reply.key(), what, form.picked == Some(reply), t);
        }
        return;
    }
    if form.step == Step::Reading {
        out.say("Reading it…", t.muted);
        return;
    }
    if let Some(found) = &form.found {
        out.say(&format!("With your OK I read it: {}.", said(found)), t.text);
    }
    if let Some(unread) = &form.unread {
        out.say(&format!("{}.", said(unread)), t.muted);
    }
    out.gap();
    out.say("What should bots help you with?", t.strong);
    if form.step == Step::Answering {
        out.tell(
            "In your own words: new features, tests, reviews, keeping CI green…",
            t.muted,
        );
        out.gap();
        let (rows, cursor) = field(&form.answer, "", Keys::Here, out.width, t);
        out.cursor = Some(At {
            row: out.rows.len() + cursor.row,
            ..cursor
        });
        out.rows.extend(rows);
        for line in form.refused.iter().flat_map(|why| why.lines()) {
            out.say(&said(line), t.bad);
        }
    } else if !form.answer.text().trim().is_empty() {
        out.say(&format!("you: {}", form.answer.text().trim()), t.text);
    }
    if form.step == Step::Suggesting {
        out.gap();
        out.say("Picking bots for that…", t.muted);
    }
}

/// The bots suggested; the row the one selected starts at.
fn listed(form: &LaunchForm, out: &mut Page, t: &Theme) -> Option<usize> {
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
    out.say(&format!("{suggest}."), t.strong);
    out.tell(
        "space ticks one · p shows what one may do, to narrow it before it's added",
        t.muted,
    );
    out.gap();
    let mut selected = None;
    for (i, pick) in form.picks.iter().enumerate() {
        if i == form.at {
            selected = Some(out.rows.len());
        }
        let selected = (i == form.at).then_some(out.picked);
        out.rows.extend(pick_rows(pick, selected, out.width, t));
    }
    selected
}

/// A bot in the list: ticked or not, its job and what it may do, or why it
/// starts unticked; what forged said of your narrowing under it.
fn pick_rows(pick: &Pick, selected: Option<Cursor>, width: usize, t: &Theme) -> Vec<Row> {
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
    // `›` marks the bot selected; a row it wraps onto hangs under its job.
    let hang = (7 + pick.bot.id.chars().count()).min(width / 2);
    let mut pieces = wrap(&text, width.saturating_sub(2).max(1)).into_iter();
    let first = pieces.next().unwrap_or_default();
    let rest = pieces.collect::<Vec<_>>().join(" ");
    let mark = match selected {
        Some(picked) => Span::styled(PICKED, picked.mark(t)),
        None => Span::raw(UNPICKED),
    };
    let spans = vec![mark, Span::styled(first, t.text)];
    let mut rows = vec![Row::new(0, spans)];
    for piece in wrap(&rest, width.saturating_sub(hang).max(1)) {
        if !piece.is_empty() {
            rows.push(Row::text(u16::try_from(hang).unwrap_or(0), piece, t.text));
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
    match selected {
        Some(picked) => lit(rows, width, picked, t),
        None => rows,
    }
}

/// What's picked, on its ground across the form.
fn lit(rows: Vec<Row>, width: usize, picked: Cursor, t: &Theme) -> Vec<Row> {
    let across = u16::try_from(width).unwrap_or(u16::MAX);
    let rows = rows.into_iter();
    rows.map(|row| row.fill(0, across, picked.ground(t)))
        .collect()
}

/// The rows the chat shows of the form at `width` columns, in `room` rows:
/// its end, or the window around the bot selected with a row saying how
/// many more are above and below; what's pinned is always at its foot. What's
/// `picked` in it shows whether the keys are in the form.
pub(super) fn window(
    form: &LaunchForm,
    width: u16,
    room: usize,
    t: &Theme,
    picked: Cursor,
) -> Shown {
    // Blank rows go before words do.
    let roomy = lay_out(form, usize::from(width), t, Room::Roomy, picked);
    let Laid {
        rows,
        selected,
        mut pinned,
        cursor,
    } = if roomy.rows.len() + roomy.pinned.len() <= room {
        roomy
    } else {
        lay_out(form, usize::from(width), t, Room::Tight, picked)
    };
    if pinned.len() >= room {
        return Shown {
            rows: pinned.split_off(pinned.len() - room),
            cursor: None,
        };
    }
    let left = room - pinned.len();
    if rows.len() <= left {
        return Shown {
            rows: rows.into_iter().chain(pinned).collect(),
            cursor,
        };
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
    let cursor = cursor
        .filter(|at| (start..end).contains(&at.row))
        .map(|at| At {
            row: at.row - start + out.len(),
            ..at
        });
    out.extend(rows.into_iter().skip(start).take(shown));
    if end < total {
        out.push(more(total - end, "↓"));
    }
    out.extend(pinned);
    Shown { rows: out, cursor }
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
