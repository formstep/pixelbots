//! A project a bot proposes, and a change to one (spec §8.4; "Plan card" in
//! DESIGN.md): what the bot wrote is in the box, whole, after Forge's own
//! words for what comes of each card. Taller than its room, its title, its
//! warning and its answers stay, the rest is read on in, and a yes is taken
//! only once its end was in view.

use super::{Card, GOES_ON, Keys, Last, NAME, PAD, borrowed};
use crate::tui::app::App;
use crate::tui::spots::Target;
use crate::tui::view::reading::Reading;
use crate::tui::view::rows::Row;
use crate::tui::view::text::wrap_whole;
use crate::tui::wheel;
use forge::asks::{
    Act, Answer, before_title, change_title, change_warning, plan_title, plan_warning, then_word,
};
use forge::columns::wide;
use forge::text::{clean, tilde_home};
use forge_proto::{ApprovalInfo, GrantScope, PlanAsk, ProjectChangeAsk};
use ratatui::text::Span;
use std::ops::Range;

/// The fewest rows to read in: one of words between the two that say how
/// much is above and below.
const FEWEST: usize = 3;
/// What a yes says until the end was in view.
const UNREAD: &str = "make it · read to its end first";
const UNREAD_CHANGE: &str = "change it · read to its end first";

/// The part of a card that's read on in, by its rows.
#[derive(Debug, Default)]
pub(super) struct Long {
    rows: Range<usize>,
    /// The parts named where they're out of view, from the first row of
    /// `rows`: what's said of the project, then each card.
    project: Range<usize>,
    cards: Vec<Range<usize>>,
    /// How far it's read on, and whether its end was in view before.
    from: usize,
    was_read: bool,
    /// The rows of the yes, and what stands in their place, as many, until
    /// the end was in view. None if there's no yes.
    unread: Option<(Range<usize>, Vec<Row>)>,
}

impl Long {
    /// What's wholly in the rows `out` of view: `the project, 4 cards`.
    fn names(&self, out: &Range<usize>) -> String {
        let is_out = |rows: &Range<usize>| {
            !rows.is_empty() && out.start <= rows.start && rows.end <= out.end
        };
        let cards = self.cards.iter().filter(|rows| is_out(rows)).count();
        let project = is_out(&self.project).then(|| "the project".to_string());
        let cards = match cards {
            0 => None,
            1 => Some("1 card".to_string()),
            n => Some(format!("{n} cards")),
        };
        let names: Vec<String> = project.into_iter().chain(cards).collect();
        names.join(", ")
    }
}

/// How much of a plan's card shows in the room it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shows {
    /// All of it.
    Whole,
    /// Some of it: it's read on in.
    Part(Reading),
    /// There's no room to read in.
    Nothing,
}

/// A project's card: what it is, then each of its cards.
pub(super) fn plan(card: &mut Card<'_>, app: &App, a: &ApprovalInfo, p: &PlanAsk) {
    head(card, &plan_title(p), plan_warning(p));
    let from = card.rows.len();
    card.named("bots", &p.bots.join(", "));
    card.said("are told", &p.instructions);
    let folder = match (&p.path, &p.folder) {
        (Some(path), _) => tilde_home(path),
        (None, Some(folder)) => folder.clone(),
        (None, None) => "no folder".into(),
    };
    card.named("in", &folder);
    let project = 0..card.rows.len() - from;
    let mut cards = Vec::new();
    for (at, one) in p.cards.iter().enumerate() {
        // Where there's room, a blank row stands under what's the project's.
        if at == 0 {
            card.last = Last::Boxed;
            card.apart(Last::Named);
        }
        let row = card.rows.len() - from;
        let words = vec![
            (before_title(at + 1, one), card.t.text),
            (clean(&one.title).replace(['\n', '\t'], " "), card.t.strong),
        ];
        card.beside_name(then_word(one.then), words);
        under(card, &one.text);
        cards.push(row..card.rows.len() - from);
    }
    let long = Long {
        project,
        cards,
        ..Long::default()
    };
    foot(card, app, a, from, long, p.stale.as_deref(), UNREAD);
}

/// A change to a project: only what it would change.
pub(super) fn change(card: &mut Card<'_>, app: &App, a: &ApprovalInfo, c: &ProjectChangeAsk) {
    head(card, &change_title(c), change_warning(c));
    let from = card.rows.len();
    if let Some(bots) = &c.bots {
        card.named("bots", &bots.now.join(", "));
        card.named("were", &bots.was.join(", "));
    }
    card.diff(c.instructions.as_deref().unwrap_or_default());
    let stale = c.stale.as_deref();
    foot(card, app, a, from, Long::default(), stale, UNREAD_CHANGE);
}

fn head(card: &mut Card<'_>, title: &str, warn: Option<String>) {
    card.title(title);
    if let Some(warn) = warn {
        card.warning(&format!("! {warn}"));
    }
    card.gap();
}

/// Ends the part that's read on in, which begins with row `from`, and puts
/// under it why it can't be done any more, if it can't, and the answers.
fn foot(
    card: &mut Card<'_>,
    app: &App,
    a: &ApprovalInfo,
    from: usize,
    long: Long,
    stale: Option<&str>,
    unread: &'static str,
) {
    card.close();
    let rows = from..card.rows.len();
    card.stay();
    card.gap();
    if let Some(why) = stale {
        card.warning(&format!("! {why}"));
    }
    card.answers();
    // The yes comes first, and there's none without a no after it.
    let yes = match card.keyed[..] {
        [yes, no, ..] => Some(yes..no),
        _ => None,
    };
    let unread = yes.map(|yes| {
        let instead = instead_of(card, yes.len(), unread);
        (yes, instead)
    });
    card.long = Some(Long {
        rows,
        from: app.asks.read_on_from(a.id),
        was_read: app.asks.was_read(a.id),
        unread,
        ..long
    });
}

/// The yes until the end was in view, in as many rows as it has after that:
/// what's read in stays as tall.
fn instead_of(card: &Card<'_>, rows: usize, says: &'static str) -> Vec<Row> {
    let mut apart = card.empty();
    apart.keys = Keys::Wait;
    apart.whose.clone_from(&card.whose);
    apart.picked = card.picked;
    let answer = Answer::new(&['y'], Act::Answer(GrantScope::Once), says);
    apart.answer(&answer, card.t.muted, &[(&answer.label, card.t.muted)]);
    while apart.rows.len() < rows {
        apart.push(Row::blank());
    }
    apart.rows
}

/// A card's text, each line of it further in than the card's own words, so
/// that none passes for a card's row.
fn under(card: &mut Card<'_>, text: &str) {
    let name = if card.names_beside() {
        NAME
    } else {
        GOES_ON.len()
    };
    let set_in = name + GOES_ON.len();
    let room = card.inner() - set_in;
    let text = clean(text);
    for line in text.trim().lines() {
        let line = card.said_as(line);
        let mut rows = wrap_whole(&borrowed(&line), room);
        if rows.is_empty() {
            rows.push((ratatui::text::Line::default(), None));
        }
        for (row, broken) in rows {
            let mut spans = row.spans;
            spans.insert(0, Span::raw(" ".repeat(set_in)));
            card.inset_row(spans, broken.map(|how| (how, set_in)));
        }
    }
}

impl Card<'_> {
    /// How much of the part that's read on in shows in `most` rows.
    fn shows(&self, long: &Long, most: usize) -> Shows {
        let all = self.rows.len();
        if all <= most {
            return Shows::Whole;
        }
        let staying = all - long.rows.len();
        match most.checked_sub(staying) {
            Some(room) if room >= FEWEST => {
                Shows::Part(Reading::of(long.rows.len(), room, long.from))
            }
            _ => Shows::Nothing,
        }
    }

    /// [`Card::fit`] of one that's read on in and too tall for `most` rows.
    /// None if there's no room to read in: then it's cut as any other is, and
    /// its yes still waits for its end.
    pub(super) fn read_in(&mut self, long: &Long, most: usize) -> Option<Vec<Row>> {
        let room = self.shows(long, most);
        let read = long.was_read || matches!(room, Shows::Part(reading) if reading.at_end());
        if let Some((yes, instead)) = long.unread.as_ref().filter(|_| !read) {
            self.rows.splice(yes.clone(), instead.iter().cloned());
        }
        let Shows::Part(reading) = room else {
            return None;
        };
        let shown = reading.shown();
        let (above, below) = (0..shown.start, shown.end..long.rows.len());
        let page = wheel::page(reading.page());
        let mut rows = self.rows[..long.rows.start].to_vec();
        if !above.is_empty() {
            let out = long.names(&above);
            rows.push(self.cut_row(above.len(), ["lines above", "above"], "pgup", &out, -page));
        }
        let first = long.rows.start;
        rows.extend_from_slice(&self.rows[first + shown.start..first + shown.end]);
        if !below.is_empty() {
            let out = long.names(&below);
            rows.push(self.cut_row(below.len(), ["more lines", "more"], "pgdn", &out, page));
        }
        rows.extend_from_slice(&self.rows[long.rows.end..]);
        Some(rows)
    }

    /// The row that says `many` rows are out of view, which `key` brings in
    /// as a click does, and what's wholly `out`. Too long, it does without
    /// the word for them, never without what's out.
    fn cut_row(&self, many: usize, words: [&str; 2], key: &str, out: &str, by: isize) -> Row {
        let out = if out.is_empty() {
            String::new()
        } else {
            format!(": {out}")
        };
        let [long, short] = words.map(|words| format!("… {many} {words} · {key}{out}"));
        let long = if many == 1 {
            long.replace("lines", "line")
        } else {
            long
        };
        let says = if wide(&long) <= self.inner() {
            long
        } else {
            short
        };
        Row::text(PAD, says, self.t.muted)
            .fill(0, self.width, self.t.panel)
            .on(Target::More(by))
    }
}

/// How much of `card` shows in `most` rows; none if it isn't one that's read
/// on in.
pub(super) fn shows(card: &Card<'_>, most: usize) -> Option<Shows> {
    let long = card.long.as_ref()?;
    Some(card.shows(long, most))
}
