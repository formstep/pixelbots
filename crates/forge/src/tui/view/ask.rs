//! The cards of asks answered in place (spec §8.4, §7.3, §8.6; mockup
//! `QaChat`): a permission ask with what each answer keeps, and the
//! yes-or-no asks. Every part wraps, and a card taller than its room says
//! what it leaves out, so nothing of an ask is hidden without a word. What
//! a bot, a server or a file says is in a box of its own, so none of it can
//! pass for what Forge says; a mention's message isn't on its card at all.
//! Here a card is put together; what each kind of ask says on it is
//! `kinds`', and what gives way where it doesn't fit is `fit`'s.

mod done;
mod fit;
mod kinds;
mod mention;
mod permission;
mod plan;
mod question;

use super::Theme;
use super::rows::Row;
use super::text::{wrap_styled, wrap_whole};
use crate::tui::app::{App, Screen};
use crate::tui::asks::answers_shown;
use crate::tui::focus::KeysOn;
use crate::tui::plan::is_read_in;
use crate::tui::spots::Broken;
use crate::tui::waiting::Item;
pub(super) use done::InWaiting;
use fit::Part;
use forge::asks::{Act, Answer};
use forge::columns::{cut, wide};
use forge::text::{Stretch, clean, closed_up, exactly};
use forge_proto::{ApprovalInfo, DiffKind, DiffLine, DoneAsk};
pub use plan::Shows;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use std::ops::Range;

/// Blank columns inside the card's edge.
const PAD: u16 = 2;
/// The widest a card gets, so it reads in one sweep on a wide terminal: a
/// message's widest line and the marks' columns before it.
pub(super) const WIDEST: u16 = 102;
/// The column of an answer's key, and the gap before what it does.
pub(super) const KEY: usize = 3;
/// Before an answer's key: the mark of the one you've picked, or the room
/// for it. On the edge of text, so the card's own edge stays clear.
pub(super) const PICKED: &str = "› ";
pub(super) const UNPICKED: &str = "  ";
/// The width of a card from which the answers of an ask on the page of what
/// waits are set apart: that page's own, 80, less what's left of the card.
pub(super) const SET_APART: u16 = 74;
/// Before what an ask wants: what waits on you has this sign everywhere.
pub(super) const WAITS: &str = "◆ ";
/// The column of a name: `in` or `reason` in the box, a fact's under it.
/// What's named stands beside it, on every row it takes.
const NAME: usize = 9;
/// The least room for words beside a name's column. In a narrower card a
/// name is followed by its words, as in a sentence.
const BESIDE: usize = 24;
/// Before a row of the box that goes on from the one above: no part of a
/// bot's words, however they wrap, starts a row as a label of Forge's
/// (`rule`, `in`) does.
const GOES_ON: &str = "  ";

/// How a line that isn't Forge's is put in rows so wide, in that style: each
/// row, and how it goes on from the one above.
type Wraps = fn(&str, Style, usize) -> Vec<(Line<'static>, Option<Broken>)>;

/// How much room the card has: with blank lines around its parts, or none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Room {
    Roomy,
    Tight,
}

impl Room {
    /// The room parts of a chat screen that has `area` have: blank lines
    /// around them where the terminal is tall enough.
    pub fn of(app: &App, area: Rect) -> Self {
        if super::roomy(app, area) {
            Self::Roomy
        } else {
            Self::Tight
        }
    }
}

/// Whether the rule an answer would keep is on screen: a card too tall for
/// it leaves it out, and its answers then say what shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rule {
    InSight,
    LeftOut,
}

/// Whether the keys of an ask's answers give them now: they do nothing while
/// the keys are out of the page, nor on another ask than the lit one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Keys {
    Work,
    /// On the lit one of several asks: its keys stand out.
    Lit,
    Wait,
}

/// Where the first row of a mention's message is in the chat above its
/// card: in view, the card doesn't offer to show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Start {
    InView,
    /// Scrolled out, or not loaded.
    OutOfView,
}

/// Where an ask's card stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    /// Under a chat or what's said on a card.
    Chat(Start),
    /// On the page of what waits, under the row that says whose it is and
    /// with the message it's about.
    Waiting,
}

/// What decides which of its words a card says, besides its room.
#[derive(Debug, Clone, Copy)]
struct Says {
    rule: Rule,
    page: Page,
}

/// What the last row put on a card is: it decides whether a blank one goes
/// before the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Last {
    /// Forge's words, on the panel.
    Forges,
    /// The blank row between two parts.
    Gap,
    /// What the ask is about, in the box: the command, the file, a bot's
    /// words.
    Boxed,
    /// A row of the box with Forge's name for it.
    Named,
    /// A file's change in the box.
    Diff,
}

/// A card being put together: a panel `width` wide, its text inside `PAD`.
/// Its parts are the head, the box with words that aren't Forge's, the
/// facts and the answers. Where there's room one blank row stands between
/// two parts, inside the box at its top and bottom, and between what the
/// box holds of different kinds. A part that's missing takes its blank row
/// with it.
struct Card<'t> {
    t: &'t Theme,
    width: u16,
    room: Room,
    rows: Vec<Row>,
    last: Last,
    /// From the first row in the box to the last.
    boxed: Range<usize>,
    /// The first row of the box that goes on with nothing but blanks. A bot
    /// can set words apart with them, so that they read as a line of Forge's:
    /// a card that's cut anyway is cut here at the latest.
    padded: Option<usize>,
    /// The first row of the part that stays on screen: what an answer
    /// does, and the answers.
    stays: usize,
    /// The rows of each part that can give way on its own.
    parts: Vec<(Part, Range<usize>)>,
    /// The rows of its warnings: they stay for as long as anything else can
    /// go but the answers.
    warns: Vec<usize>,
    /// The rows of the answers themselves. When what stays can't all be
    /// shown, what goes before them is left out, not cut: no part of a rule
    /// a bot's words make stands alone above them.
    answers: Option<Range<usize>>,
    /// The first row of each answer, which has its key.
    keyed: Vec<usize>,
    /// The answers it takes, until they're on it.
    takes: Vec<Answer>,
    /// The answer you've picked, before `⏎` gives it.
    picked: Option<Act>,
    /// That answer's rows.
    lit: Range<usize>,
    rule: Rule,
    keys: Keys,
    /// Who asks, where the row over the card says it.
    whose: Option<String>,
    /// The rows its title takes.
    titled: usize,
    /// The part that's read on in, if it has one.
    long: Option<plan::Long>,
}

impl<'t> Card<'t> {
    fn new(t: &'t Theme, width: u16, room: Room) -> Self {
        Self {
            t,
            width,
            room,
            rows: Vec::new(),
            last: Last::Forges,
            boxed: 0..0,
            padded: None,
            stays: 0,
            parts: Vec::new(),
            warns: Vec::new(),
            answers: None,
            keyed: Vec::new(),
            takes: Vec::new(),
            picked: None,
            lit: 0..0,
            rule: Rule::InSight,
            keys: Keys::Work,
            whose: None,
            titled: 0,
            long: None,
        }
    }

    fn inner(&self) -> usize {
        usize::from(self.width.saturating_sub(PAD * 2)).max(10)
    }

    fn push(&mut self, row: Row) {
        self.close();
        self.rows.push(row.fill(0, self.width, self.t.panel));
        self.last = Last::Forges;
    }

    /// Whether the last row is in the box.
    fn in_box(&self) -> bool {
        matches!(self.last, Last::Boxed | Last::Named | Last::Diff)
    }

    /// Ends the box, if the last row is in it: a blank row of its own under
    /// its words, where there's room.
    fn close(&mut self) {
        if !self.in_box() {
            return;
        }
        if self.room == Room::Roomy {
            self.inset_row(Vec::new(), None);
        }
        self.last = Last::Forges;
    }

    /// Whether a name has its column: the card is wide enough for words
    /// beside it.
    fn names_beside(&self) -> bool {
        self.inner() >= NAME + BESIDE
    }

    /// Forge's facts about the ask, each a name and its words: one to a
    /// row, the words beside the names' column, where the card has the
    /// rows and the columns for that. Else they follow one another in a
    /// line if that takes fewer rows, so what the box shows keeps its own.
    fn facts(&mut self, facts: &[(&str, String)]) {
        let mut line = self.empty();
        line.facts_in_a_line(facts);
        let mut column = self.empty();
        for (name, what) in facts {
            let name = Span::styled(format!("{name:<NAME$}"), self.t.muted);
            column.wrapped(vec![name], &[(what, self.t.text)]);
        }
        let has_rows = self.room == Room::Roomy || column.rows.len() <= line.rows.len();
        let part = if has_rows && self.names_beside() {
            column
        } else {
            line
        };
        for row in part.rows {
            self.push(row);
        }
    }

    /// [`Card::facts`], one after another.
    fn facts_in_a_line(&mut self, facts: &[(&str, String)]) {
        let t = self.t;
        let mut parts = Vec::new();
        for (name, what) in facts {
            if !parts.is_empty() {
                parts.push((" · ", t.muted));
            }
            parts.extend([(*name, t.muted), (" ", t.muted), (what.as_str(), t.text)]);
        }
        if !parts.is_empty() {
            self.text(&parts);
        }
    }

    /// Ends a part: a blank row, where there's room for one, and never two.
    fn gap(&mut self) {
        if self.room == Room::Roomy && self.last != Last::Gap {
            self.push(Row::blank());
            self.last = Last::Gap;
        }
    }

    /// What Forge says, across the card, wrapped. A name in it may come
    /// from a bot: it's cleaned of terminal escapes (spec §16.8), and of
    /// blanks that would set a line of its own (see [`closed_up`]).
    fn text(&mut self, parts: &[(&str, Style)]) {
        self.wrapped(Vec::new(), parts);
    }

    /// What to know before you answer, that Forge warns of.
    fn warning(&mut self, says: &str) {
        self.warning_beside(Vec::new(), says);
    }

    fn warning_beside(&mut self, lead: Vec<Span<'static>>, says: &str) {
        let bad = self.t.bad;
        self.warned(|card| card.wrapped(lead, &[(says, bad)]));
    }

    /// Puts a warning's rows on the card, as `draws` does: what helps
    /// against it stays for as long as the warning.
    fn warned(&mut self, draws: impl FnOnce(&mut Self)) {
        self.close();
        let from = self.rows.len();
        draws(self);
        self.warns.extend(from..self.rows.len());
    }

    /// The answers it takes, each by its key. None is marked: Forge
    /// recommends no answer to an ask that isn't a permission's.
    fn answers(&mut self) {
        let t = self.t;
        self.answering(|card| {
            for a in &std::mem::take(&mut card.takes) {
                card.answer(a, t.muted, &[(&a.label, t.text)]);
            }
        });
    }

    /// Puts its answers on the card, as `draws` does.
    fn answering(&mut self, draws: impl FnOnce(&mut Self)) {
        let from = self.rows.len();
        draws(self);
        self.answers = Some(from..self.rows.len());
    }

    /// An answer: its key, then what it does, wrapped beside the key. The
    /// one you've picked is lit across the card. The key is bold and in
    /// `key_style` while it works.
    fn answer(&mut self, answer: &Answer, key_style: Style, parts: &[(&str, Style)]) {
        let from = self.rows.len();
        self.keyed.push(from);
        let key_style = match self.keys {
            Keys::Work => key_style.add_modifier(Modifier::BOLD),
            Keys::Lit => self.t.accent.add_modifier(Modifier::BOLD),
            Keys::Wait => self.t.muted,
        };
        let picked = self.picked == Some(answer.act);
        let mark = if picked { PICKED } else { self.unpicked() };
        let mark = Span::styled(mark, self.t.accent);
        let key = Span::styled(format!("{:<KEY$}", answer.key()), key_style);
        self.wrapped(vec![mark, key], parts);
        for also in &answer.also {
            self.beside(&[(also, self.t.text)]);
        }
        if picked {
            self.lit = from..self.rows.len();
            for row in &mut self.rows[from..] {
                *row = std::mem::take(row).fill(0, self.width, self.t.picked);
            }
        }
    }

    /// What's said of the answer above, under its words.
    fn beside(&mut self, parts: &[(&str, Style)]) {
        let under = " ".repeat(self.unpicked().len() + KEY);
        self.wrapped(vec![Span::raw(under)], parts);
    }

    /// The room for the mark of a picked answer. Where several asks stand
    /// under one another none is picked, and it only sets the answers apart,
    /// which a narrow page has no room for.
    fn unpicked(&self) -> &'static str {
        if self.whose.is_some() && self.width < SET_APART {
            ""
        } else {
            UNPICKED
        }
    }

    /// What an ask wants, in bold, after the sign that it waits on you.
    fn title(&mut self, title: &str) {
        let waits = Span::styled(WAITS, self.t.accent);
        // The row over it says who.
        let who = self.whose.as_deref().map(|who| format!("{who} "));
        let title = who
            .and_then(|who| title.strip_prefix(&who))
            .unwrap_or(title);
        self.wrapped(vec![waits], &[(title, self.t.strong)]);
        self.titled = self.rows.len();
    }

    /// Forge's words wrapped, beside `lead`.
    fn wrapped(&mut self, mut lead: Vec<Span<'static>>, parts: &[(&str, Style)]) {
        let indent = lead.iter().map(Span::width).sum();
        let cleaned: Vec<(String, Style)> = parts
            .iter()
            .map(|(text, style)| (closed_up(&clean(text)), *style))
            .collect();
        let parts: Vec<(&str, Style)> = cleaned.iter().map(|(s, st)| (s.as_str(), *st)).collect();
        let lines = wrap_styled(&parts, self.inner().saturating_sub(indent));
        for line in lines {
            let beside = vec![Span::raw(" ".repeat(indent))];
            let mut spans = std::mem::replace(&mut lead, beside);
            spans.extend(line.spans);
            self.push(Row::new(PAD, spans));
        }
    }

    /// Words that aren't Forge's, in a box of their own. A row they go on
    /// to is indented under the first ([`GOES_ON`]).
    fn inset(&mut self, what: &str) {
        self.apart(Last::Boxed);
        let what = self.said_as(what);
        self.flowed("", what);
        self.last = Last::Boxed;
    }

    /// The exact command, file or rule your answer covers, in the box after
    /// Forge's `mark`, which has the columns of [`GOES_ON`] or none. The
    /// mark is no place to break a row at, so the first one always has some
    /// of what it stands before.
    fn exact(&mut self, mark: &str, what: &str) {
        self.exact_with(mark, what, "");
    }

    /// The same, and after it a `note` of Forge's.
    fn exact_with(&mut self, mark: &str, what: &str, note: &str) {
        self.apart(Last::Boxed);
        let mut before = mark.to_string();
        let room = self.inner() - GOES_ON.len();
        let mut what = self.exactly_as(what);
        what.push((note.into(), self.t.text));
        for (line, broken) in wrap_whole(&borrowed(&what), room) {
            let before = std::mem::replace(&mut before, GOES_ON.into());
            let mut spans = line.spans;
            spans.insert(0, Span::styled(before, self.t.muted));
            self.inset_row(spans, broken.map(|how| (how, GOES_ON.len())));
        }
        self.last = Last::Boxed;
    }

    /// A row of the box with Forge's `name` for it: `in`, `reason`, `rule`.
    /// The name has a column, and the words stand beside it on every row
    /// they take, so no row of a bot's words starts where a name does.
    fn named(&mut self, name: &str, what: &str) {
        let what = self.said_as(what);
        self.beside_name(name, what);
    }

    /// [`Card::named`] of something your answer covers, exactly.
    fn named_exactly(&mut self, name: &str, what: &str) {
        let what = self.exactly_as(what);
        self.beside_name(name, what);
    }

    /// [`Card::named`], and after what isn't Forge's a `note` that is.
    fn named_in(&mut self, name: &str, what: &str, note: &str) {
        let mut what = self.said_as(what);
        what.push((note.into(), self.t.muted));
        self.beside_name(name, what);
    }

    /// Words that aren't Forge's as the box shows them.
    fn said_as(&self, what: &str) -> Vec<(String, Style)> {
        let what = clean(what).replace(['\n', '\t'], " ");
        vec![(what, self.t.text)]
    }

    /// What your answer covers as the box shows it: a long run of blanks is
    /// Forge's count of them, and the words after it stay in its row.
    fn exactly_as(&self, what: &str) -> Vec<(String, Style)> {
        let t = self.t;
        let mut parts = Vec::new();
        for stretch in exactly(what) {
            match stretch {
                Stretch::Theirs(words) => parts.push((words, t.text)),
                Stretch::Blanks(many) => {
                    if !parts.is_empty() {
                        parts.push((" ".into(), t.text));
                    }
                    // No row is broken at a no-break space.
                    parts.push((format!("⋯\u{a0}{many}\u{a0}blanks\u{a0}"), t.muted));
                }
            }
        }
        parts
    }

    /// `what` in rows of the box beside Forge's `name` for it.
    fn beside_name(&mut self, name: &str, what: Vec<(String, Style)>) {
        self.apart(Last::Named);
        let t = self.t;
        if self.names_beside() {
            let mut lines = wrap_whole(&borrowed(&what), self.inner() - NAME);
            if lines.is_empty() {
                lines.push((ratatui::text::Line::default(), None));
            }
            let mut before = format!("{name:<NAME$}");
            for (line, broken) in lines {
                let before = std::mem::replace(&mut before, " ".repeat(NAME));
                let mut spans = line.spans;
                spans.insert(0, Span::styled(before, t.muted));
                self.inset_row(spans, broken.map(|how| (how, NAME)));
            }
        } else {
            let lead = match name {
                "" => GOES_ON.to_string(),
                name => format!("{name} "),
            };
            self.flowed(&lead, what);
        }
        self.last = Last::Named;
    }

    /// Rows of the box: Forge's `lead`, then `what`.
    fn flowed(&mut self, lead: &str, mut what: Vec<(String, Style)>) {
        what.insert(0, (lead.into(), self.t.muted));
        let inner = self.inner().saturating_sub(GOES_ON.len());
        for (line, broken) in wrap_whole(&borrowed(&what), inner) {
            let mut spans = line.spans;
            if broken.is_some() {
                spans.insert(0, Span::raw(GOES_ON));
            }
            self.inset_row(spans, broken.map(|how| (how, GOES_ON.len())));
        }
    }

    /// A blank row in the box, where there's room, before a row of kind
    /// `next` goes in: the box's first, or one of another kind than the
    /// last (the command, a named row, a file's change).
    fn apart(&mut self, next: Last) {
        if self.last != next && self.room == Room::Roomy {
            self.inset_row(Vec::new(), None);
        }
    }

    /// A text of several lines that isn't Forge's, in the box, each line of
    /// it wrapped.
    fn quote(&mut self, text: &str) {
        for line in clean(text).trim().lines() {
            self.inset(line);
        }
    }

    /// A text of several lines that isn't Forge's, under Forge's `name` for
    /// it: every line stands beside the names' column, or set in where
    /// there's none, so none starts a row as a name of Forge's does.
    fn said(&mut self, name: &str, text: &str) {
        for (i, line) in clean(text).trim().lines().enumerate() {
            self.named(if i == 0 { name } else { "" }, line);
        }
    }

    /// One row of the box [`Card::inset`] draws: a column inside the panel
    /// on each side, its text on the card's edge of text.
    /// One that `goes_on` from the row above says how, and the columns
    /// before its words.
    fn inset_row(&mut self, mut spans: Vec<Span<'static>>, goes_on: Option<(Broken, usize)>) {
        let (t, width) = (self.t, self.width);
        if goes_on.is_some() && spans.iter().all(|span| span.content.trim().is_empty()) {
            self.padded.get_or_insert(self.rows.len());
        }
        spans.insert(0, Span::styled(t.edge, t.muted));
        let (broken, set_in) = goes_on.unzip();
        let row = Row::new(0, spans).worded(wide(t.edge) + set_in.unwrap_or(0), broken);
        let row = row.fill(0, width, t.panel);
        if self.boxed.is_empty() {
            self.boxed.start = self.rows.len();
        }
        self.rows
            .push(row.fill(1, width.saturating_sub(2), t.inset));
        self.boxed.end = self.rows.len();
    }

    /// A line of a diff, in the box: its number, `+`, `-` or a space, then
    /// the line with its spaces kept, on as many rows as `wraps` makes of it.
    fn diff_line(&mut self, line: &DiffLine, wraps: Wraps) {
        let t = self.t;
        let (sign, style) = match line.kind {
            DiffKind::Added => ('+', t.good),
            DiffKind::Removed => ('-', t.bad),
            DiffKind::Kept => (' ', t.muted),
            DiffKind::Gap => {
                let s = if line.line == 1 { "" } else { "s" };
                let gap = format!("     ⋯ {} unchanged line{s}", line.line);
                self.inset_row(vec![Span::styled(gap, t.muted)], None);
                return;
            }
        };
        let lead = format!("{:>4} {sign} ", line.line);
        let text = clean(&line.text).replace('\t', "    ");
        let room = self.inner().saturating_sub(lead.len()).max(2);
        let mut before = lead.clone();
        for (words, broken) in wraps(&text, style, room) {
            let before = std::mem::replace(&mut before, " ".repeat(lead.len()));
            let mut spans = words.spans;
            spans.insert(0, Span::styled(before, t.muted));
            self.inset_row(spans, broken.map(|how| (how, lead.len())));
        }
    }

    /// What changes in a file, in the box. A row of it is as full as it can
    /// be: it's code, where a blank says something.
    fn diff(&mut self, lines: &[DiffLine]) {
        self.diffed(lines, |text, style, room| {
            let pieces = cut(text, room).into_iter().enumerate();
            let row = |(i, piece): (usize, &str)| {
                let row = Line::styled(piece.to_string(), style);
                (row, (i > 0).then_some(Broken::Word))
            };
            pieces.map(row).collect()
        });
    }

    /// What changes in sentences, in the box: a row ends between two words.
    fn diff_of_words(&mut self, lines: &[DiffLine]) {
        self.diffed(lines, |text, style, room| {
            wrap_whole(&[(text, style)], room)
        });
    }

    fn diffed(&mut self, lines: &[DiffLine], wraps: Wraps) {
        if !lines.is_empty() {
            self.apart(Last::Diff);
            for line in lines {
                self.diff_line(line, wraps);
            }
            self.last = Last::Diff;
        }
    }

    /// Under the box, on the panel since Forge says it: how many `more`
    /// changed lines a long change has than the box shows, and `where_`
    /// they are.
    fn more(&mut self, more: u32, where_: &str) {
        if more > 0 {
            let s = if more == 1 { "" } else { "s" };
            self.text(&[(
                &format!("⋯ {more} more changed line{s}: {where_}"),
                self.t.accent,
            )]);
        }
    }

    /// An empty card like this one, to put a part together apart.
    fn empty(&self) -> Self {
        Self::new(self.t, self.width, self.room)
    }

    /// What's put on the card from here on stays on screen, though it may
    /// go on in the box.
    fn stay(&mut self) {
        self.stays = self.rows.len();
    }
}

/// `parts` as what wraps them takes them.
fn borrowed(parts: &[(String, Style)]) -> Vec<(&str, Style)> {
    let parts = parts.iter();
    parts.map(|(text, style)| (text.as_str(), *style)).collect()
}

/// The card for an ask under the chat, in a pane with room for `width`
/// columns, at most `most` rows tall. A mention's message starts at `start`.
pub(super) fn card_in_chat(
    app: &App,
    a: &ApprovalInfo,
    t: &Theme,
    width: u16,
    room: Room,
    most: usize,
    start: Start,
) -> Vec<Row> {
    fitted(app, a, t, width, room, most, Page::Chat(start)).rows
}

/// The card for an ask on `page`, cut to `most` rows.
fn fitted(
    app: &App,
    a: &ApprovalInfo,
    t: &Theme,
    width: u16,
    room: Room,
    most: usize,
    page: Page,
) -> UnderItsName {
    let says = |rule| Says { rule, page };
    let mut card = built(app, a, t, width, room, most, says(Rule::InSight));
    if card.leaves_out_its_rule(a.id, most) {
        card = built(app, a, t, width, card.room, most, says(Rule::LeftOut));
    }
    UnderItsName::of(card, a.id, most)
}

/// An ask's card under the row that says whose it is.
pub(super) struct UnderItsName {
    pub rows: Vec<Row>,
    /// How many of them say what it wants: what its bot said of it comes
    /// after those.
    pub titled: usize,
}

impl UnderItsName {
    /// The `card` of ask `id`, cut to `most` rows.
    fn of(card: Card<'_>, id: u64, most: usize) -> Self {
        let titled = card.titled;
        let rows = card.fit(id, most);
        Self {
            titled: titled.min(rows.len()),
            rows,
        }
    }
}

/// The tight card for an ask on the page of what waits, at most `most` rows
/// tall.
pub(super) fn under_its_name(
    app: &App,
    a: &ApprovalInfo,
    t: &Theme,
    width: u16,
    most: usize,
) -> UnderItsName {
    fitted(app, a, t, width, Room::Tight, most, Page::Waiting)
}

/// Ask `a` whether a card is done, `d`, on the page of what waits: see
/// [`InWaiting`].
pub(super) fn done_in_waiting(
    app: &App,
    a: &ApprovalInfo,
    d: &DoneAsk,
    t: &Theme,
    width: u16,
    most: usize,
) -> InWaiting {
    let says = Says {
        rule: Rule::InSight,
        page: Page::Waiting,
    };
    let card = built(app, a, t, width, Room::Tight, usize::MAX, says);
    InWaiting::of(card, app, (a, d), most)
}

/// How much of ask `a` shows in `most` rows, if its card is one that's read
/// on in: under the chat, or on the page of what waits, by its `room`.
pub(super) fn shows(
    app: &App,
    a: &ApprovalInfo,
    t: &Theme,
    width: u16,
    room: Room,
    most: usize,
) -> Option<Shows> {
    if !is_read_in(&a.ask) {
        return None;
    }
    // Its words are the same wherever it stands but for who asks.
    let page = if app.screen == Screen::Waiting {
        Page::Waiting
    } else {
        Page::Chat(Start::OutOfView)
    };
    let says = Says {
        rule: Rule::InSight,
        page,
    };
    let card = built(app, a, t, width, room, most, says);
    plan::shows(&card, most)
}

/// Whether the card for an ask under the chat leaves nothing out in `most`
/// rows, once its blank ones are gone.
pub(super) fn fits(
    app: &App,
    a: &ApprovalInfo,
    t: &Theme,
    width: u16,
    most: usize,
    start: Start,
) -> bool {
    let says = Says {
        rule: Rule::InSight,
        page: Page::Chat(start),
    };
    let card = built(app, a, t, width, Room::Tight, most, says);
    card.rows.len() <= most
}

/// [`under_its_name`] in one row less than `most`, which leaves that row to
/// what stands above it. `None` where the row would cost any of a
/// card that fits whole, or of one that's cut anyway more than a row of its
/// box.
pub(super) fn card_less_a_row(
    app: &App,
    a: &ApprovalInfo,
    t: &Theme,
    width: u16,
    most: usize,
) -> Option<UnderItsName> {
    let less = most.checked_sub(1)?;
    let says = Says {
        rule: Rule::InSight,
        page: Page::Waiting,
    };
    let card = built(app, a, t, width, Room::Tight, less, says);
    let spares = card.rows.len() <= less || card.spares_a_row(a.id, most);
    spares.then(|| UnderItsName::of(card, a.id, less))
}

/// The card for an ask, before it's cut to `most` rows: roomy if that
/// leaves out no words.
fn built<'t>(
    app: &App,
    a: &ApprovalInfo,
    t: &'t Theme,
    width: u16,
    room: Room,
    most: usize,
    says: Says,
) -> Card<'t> {
    let mut card = Card::new(t, width.min(WIDEST), room);
    card.rule = says.rule;
    card.picked = app.asks.picked(a.id);
    card.takes = answers_shown(&a.ask);
    let lit = || app.waiting_selected() == Some(Item::Ask(a.id));
    card.keys = match says.page {
        _ if !app.ask_has_keys() => Keys::Wait,
        Page::Waiting if lit() && app.keys_on() == KeysOn::Page => Keys::Lit,
        Page::Waiting => Keys::Wait,
        Page::Chat(_) => Keys::Work,
    };
    card.whose = (says.page == Page::Waiting).then(|| clean(&a.requested_by));
    card.gap();
    kinds::say(&mut card, app, a, says.page);
    card.gap();
    // Blank lines go before words do.
    if card.rows.len() > most && room == Room::Roomy {
        return built(app, a, t, width, Room::Tight, most, says);
    }
    card
}

#[cfg(test)]
mod tests;
