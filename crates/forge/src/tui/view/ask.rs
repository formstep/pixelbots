//! The cards of asks answered in place (spec §8.4, §7.3, §8.6; mockup
//! `QaChat`): a permission ask with what each answer keeps, and the
//! yes-or-no asks. Every part wraps, and a card taller than its room says
//! what it leaves out, so nothing of an ask is hidden without a word. What
//! a bot, a server or a file says is in a box of its own, so none of it can
//! pass for what Forge says; a mention's message isn't on its card at all.

mod done;
mod mention;
mod permission;

use super::Theme;
use super::chat::shows_whole;
use super::rows::Row;
use super::text::{tail_cut, wrap_styled, wrap_whole};
use crate::tui::app::{App, Screen};
use crate::tui::spots::Broken;
use forge::asks::{
    Act, Answer, Proposed, ProposedKind, start_warning, trust_words, whole_text, works_in,
};
use forge::columns::{cut, wide};
use forge::text::{at_place, clean, closed_up, place};
use forge_proto::{
    ApprovalInfo, Ask, BudgetAsk, DiffKind, DiffLine, ProposalAsk, RunStartAsk, TrustAsk,
};
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;
use std::ops::Range;

/// Blank columns inside the card's edge.
const PAD: u16 = 2;
/// The widest a card gets, so it reads in one sweep on a wide terminal: a
/// message's widest line and the marks' columns before it.
pub(super) const WIDEST: u16 = 102;
/// The column of an answer's key, and the gap before what it does.
const KEY: usize = 3;
/// Before an answer's key: the mark of the one you've picked, or the room
/// for it. On the edge of text, so the card's own edge stays clear.
pub(super) const PICKED: &str = "› ";
pub(super) const UNPICKED: &str = "  ";
/// Before what an ask wants: what waits on you has this sign everywhere.
const WAITS: &str = "◆ ";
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

/// How much room the card has: with blank lines around its parts, or none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Room {
    Roomy,
    Tight,
}

/// Whether the rule an answer would keep is on screen: a card too tall for
/// it leaves it out, and its answers then say what shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rule {
    InSight,
    LeftOut,
}

/// Whether the keys of an ask's answers give them now: beside a project's
/// list they do nothing until you've gone into the ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Keys {
    Work,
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

/// What decides which of its words a card says, besides its room.
#[derive(Debug, Clone, Copy)]
struct Says {
    rule: Rule,
    start: Start,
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

/// Where a card too tall for the screen is cut.
struct Cut {
    /// The rows kept before it's cut: those after the extra part go.
    rows: usize,
    /// The rows left for the card besides the line that says what's cut.
    room: usize,
    /// The first row of what stays on screen at its end.
    from: usize,
    /// Whether all before the answers goes, the rule an answer keeps too.
    before_answers: bool,
    /// See [`Card::padded`].
    padded: Option<usize>,
}

impl Cut {
    /// How many rows show before the line that says what's cut, and how
    /// many after it.
    fn shown(&self) -> (usize, usize) {
        let end = (self.rows - self.from).min(self.room.saturating_sub(1));
        let start = self.room - end;
        (self.padded.map_or(start, |row| start.min(row)), end)
    }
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
    /// The first row of what goes before any of that does, at its end.
    extra: Option<usize>,
    /// The first row of the answers themselves. When what stays can't all
    /// be shown, what goes before them is left out, not cut: no part of a
    /// rule a bot's words make stands alone above them.
    answers: Option<usize>,
    /// The answers it takes, until they're on it.
    takes: Vec<Answer>,
    /// The answer you've picked, before `⏎` gives it.
    picked: Option<Act>,
    /// That answer's rows.
    lit: Range<usize>,
    rule: Rule,
    keys: Keys,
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
            extra: None,
            answers: None,
            takes: Vec::new(),
            picked: None,
            lit: 0..0,
            rule: Rule::InSight,
            keys: Keys::Work,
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
        let mut line = self.part();
        line.facts_in_a_line(facts);
        let mut column = self.part();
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

    /// The answers it takes, each by its key. None is marked: Forge
    /// recommends no answer to an ask that isn't a permission's.
    fn answers(&mut self) {
        self.answers = Some(self.rows.len());
        let t = self.t;
        for a in &std::mem::take(&mut self.takes) {
            self.answer(a, t.muted, &[(&a.label, t.text)]);
        }
    }

    /// An answer: its key, then what it does, wrapped beside the key. The
    /// one you've picked is lit across the card. The key is bold and in
    /// `key_style` while it works.
    fn answer(&mut self, answer: &Answer, key_style: Style, parts: &[(&str, Style)]) {
        let from = self.rows.len();
        let key_style = match self.keys {
            Keys::Work => key_style.add_modifier(Modifier::BOLD),
            Keys::Wait => self.t.muted,
        };
        let picked = self.picked == Some(answer.act);
        let mark = if picked { PICKED } else { UNPICKED };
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
        let under = " ".repeat(UNPICKED.len() + KEY);
        self.wrapped(vec![Span::raw(under)], parts);
    }

    /// What an ask wants, in bold, after the sign that it waits on you.
    fn title(&mut self, title: &str) {
        let waits = Span::styled(WAITS, self.t.accent);
        self.wrapped(vec![waits], &[(title, self.t.strong)]);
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

    /// The exact command or file, or words that aren't Forge's, in a box
    /// of their own, after Forge's `lead`. A row it goes on to is indented
    /// under the first ([`GOES_ON`]).
    fn inset(&mut self, lead: &str, what: &str) {
        self.apart(Last::Boxed);
        self.flowed(lead, what, "");
        self.last = Last::Boxed;
    }

    /// A row of the box with Forge's `name` for it: `in`, `reason`, `rule`.
    /// The name has a column, and the words stand beside it on every row
    /// they take, so no row of a bot's words starts where a name does.
    fn named(&mut self, name: &str, what: &str) {
        self.named_in(name, what, "");
    }

    /// The same, and after what isn't Forge's a `note` that is.
    fn named_in(&mut self, name: &str, what: &str, note: &str) {
        self.apart(Last::Named);
        let t = self.t;
        let what = clean(what).replace(['\n', '\t'], " ");
        if self.names_beside() {
            let parts = [(what.as_str(), t.text), (note, t.muted)];
            let mut lines = wrap_whole(&parts, self.inner() - NAME);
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
            self.flowed(&lead, &what, note);
        }
        self.last = Last::Named;
    }

    /// Rows of the box: Forge's `lead`, then `what`, which isn't Forge's,
    /// and Forge's `note` on it.
    fn flowed(&mut self, lead: &str, what: &str, note: &str) {
        let t = self.t;
        let inner = self.inner().saturating_sub(GOES_ON.len());
        let what = clean(what).replace(['\n', '\t'], " ");
        let lines = wrap_whole(&[(lead, t.muted), (&what, t.text), (note, t.muted)], inner);
        for (line, broken) in lines {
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
            self.inset("", line);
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
    /// the line with its spaces kept, on as many rows as it takes.
    fn diff_line(&mut self, line: &DiffLine) {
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
        for (i, piece) in cut(&text, room).into_iter().enumerate() {
            let (lead, goes_on) = match i {
                0 => (lead.clone(), None),
                _ => (" ".repeat(lead.len()), Some((Broken::Word, lead.len()))),
            };
            let words = Span::styled(piece.to_string(), style);
            self.inset_row(vec![Span::styled(lead, t.muted), words], goes_on);
        }
    }

    /// What changes in a file, in the box.
    fn diff(&mut self, lines: &[DiffLine]) {
        if !lines.is_empty() {
            self.apart(Last::Diff);
            for line in lines {
                self.diff_line(line);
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
    fn part(&self) -> Self {
        Self::new(self.t, self.width, self.room)
    }

    /// What's put on the card from here on stays on screen, though it may
    /// go on in the box.
    fn stay(&mut self) {
        self.stays = self.rows.len();
    }

    /// The card of ask `id` in at most `most` rows. One that's taller
    /// keeps its title and its answers: a line between them says how many
    /// rows it leaves out, and what shows them. Where not even the answers
    /// fit, the one you've picked is among those that show: `⏎` never
    /// gives one you can't see.
    fn fit(mut self, id: u64, most: usize) -> Vec<Row> {
        let cut = self.cut(id, most);
        self.rows.truncate(cut.rows);
        let all = self.rows.len();
        if all <= most {
            return self.rows;
        }
        let (start, end) = cut.shown();
        let says = self.left_out(id, all - start - end);
        let last = if self.lit.is_empty() {
            all
        } else {
            all.min(self.lit.start + end)
        };
        self.rows.truncate(last);
        self.rows.splice(start..last - end, says);
        self.rows.truncate(most);
        self.rows
    }

    /// Whether the card of ask `id`, too tall for `most` rows anyway, can do
    /// with one less at the cost of a row of its box alone: never of its
    /// title, a warning, or what stays.
    fn spares_a_row(&self, id: u64, most: usize) -> bool {
        let less = self.cut(id, most.saturating_sub(1));
        let (start, end) = less.shown();
        self.rows.len() > most && self.boxed.contains(&start) && end == less.rows - self.stays
    }

    /// How the card of ask `id` is cut to `most` rows.
    fn cut(&self, id: u64, most: usize) -> Cut {
        let all = self.rows.len();
        let room = most.saturating_sub(self.left_out(id, all).len());
        let staying = room.saturating_sub(1);
        let rows = if all > most && all - self.stays > staying {
            let extra = self.extra.filter(|_| self.picked != Some(Act::Edit));
            extra.unwrap_or(all)
        } else {
            all
        };
        let before_answers = rows > most && rows - self.stays > staying;
        let from = match self.answers {
            Some(answers) if before_answers => answers,
            _ => self.stays,
        };
        Cut {
            rows,
            room,
            from,
            before_answers: before_answers && self.answers.is_some(),
            padded: self.padded,
        }
    }

    /// The line that says `rows` of ask `id` are left out, and what shows
    /// them.
    fn left_out(&self, id: u64, rows: usize) -> Vec<Row> {
        let mut part = self.part();
        let says =
            format!("⋯ {rows} more lines of this request: `forge approval show {id}` shows them");
        part.text(&[(&says, self.t.accent)]);
        part.rows
    }
}

/// The card for an ask in a pane with room for `width` columns, at most
/// `most` rows tall.
pub(super) fn card(
    app: &App,
    a: &ApprovalInfo,
    t: &Theme,
    width: u16,
    room: Room,
    most: usize,
) -> Vec<Row> {
    card_in_chat(app, a, t, width, room, most, Start::OutOfView)
}

/// [`card`] under the chat, where a mention's message starts at `start`.
pub(super) fn card_in_chat(
    app: &App,
    a: &ApprovalInfo,
    t: &Theme,
    width: u16,
    room: Room,
    most: usize,
    start: Start,
) -> Vec<Row> {
    let width = width.min(WIDEST);
    let says = |rule| Says { rule, start };
    let card = built(app, a, t, width, room, most, says(Rule::InSight));
    if card.cut(a.id, most).before_answers {
        let card = built(app, a, t, width, card.room, most, says(Rule::LeftOut));
        return card.fit(a.id, most);
    }
    card.fit(a.id, most)
}

/// The tight card for an ask in one row less than `most`, which leaves that
/// row to what stands above it. `None` where the row would cost any of a
/// card that fits whole, or of one that's cut anyway more than a row of its
/// box.
pub(super) fn card_less_a_row(
    app: &App,
    a: &ApprovalInfo,
    t: &Theme,
    width: u16,
    most: usize,
) -> Option<Vec<Row>> {
    let less = most.checked_sub(1)?;
    let says = Says {
        rule: Rule::InSight,
        start: Start::OutOfView,
    };
    let card = built(app, a, t, width.min(WIDEST), Room::Tight, less, says);
    let spares = card.rows.len() <= less || card.spares_a_row(a.id, most);
    spares.then(|| card.fit(a.id, less))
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
    let mut card = Card::new(t, width, room);
    card.rule = says.rule;
    card.picked = app.asks.picked(a.id);
    card.takes = app.answers_shown(&a.ask);
    if !app.ask_has_keys() {
        card.keys = Keys::Wait;
    }
    card.gap();
    let leads = app.leads_chat();
    match &a.ask {
        Ask::Permission(p) => permission::permission(&mut card, app, a, p),
        Ask::Budget(b) => budget(&mut card, a, b),
        Ask::Trust(ask) => trust(&mut card, ask),
        Ask::Mention(m) => {
            // Waiting has the message itself above the card.
            let does = match (app.screen, says.start) {
                (Screen::Waiting, _) => Some("opens it"),
                (_, Start::OutOfView) => Some("shows it"),
                (_, Start::InView) => None,
            };
            let place = place(&m.channel, &leads);
            let stands = app.where_stands(m);
            mention::mention(&mut card, m, (stands, &place), a.created_at_ms, does);
        }
        Ask::RunStart(r) => run_start(&mut card, r, &leads),
        Ask::Proposal(p) => proposal(&mut card, p),
        Ask::SkillChange(s) => proposed(&mut card, a, &s.into()),
        Ask::Brief(b) => proposed(&mut card, a, &b.into()),
        Ask::Term(t) => proposed(&mut card, a, &t.into()),
        Ask::Decision(d) => proposed(&mut card, a, &d.into()),
        Ask::McpTools(m) => mcp_tools(&mut card, a.id, m),
        Ask::Done(d) => {
            let (level, rest) = shows_whole(app, d.card);
            done::done(&mut card, a, d, (level, &rest));
        }
        Ask::Gate(_) => {
            about(&mut card, &forge::asks::what(a, &leads), None);
            card.stay();
            let stopped = "Stopped there, it waits for you, and resuming it asks again.";
            decided(&mut card, stopped);
        }
    }
    card.gap();
    // Blank lines go before words do.
    if card.rows.len() > most && room == Room::Roomy {
        return built(app, a, t, width, Room::Tight, most, says);
    }
    card
}

/// A bot's request for work: its message, what makes a yes fail, then what
/// would start, for which project and where, `leads` being the words for the
/// lead's chat.
fn run_start(card: &mut Card<'_>, r: &RunStartAsk, leads: &str) {
    let (bot, by) = (clean(&r.bot), clean(&r.by));
    let place = at_place(&r.channel, leads);
    let title = format!("{by} asks {bot} for work {place}");
    let why =
        format!("! {by} had read content from outside: {bot} would count as having read it too");
    about(card, &title, r.tainted.then_some(why.as_str()));
    card.quote(&r.text);
    card.stay();
    card.gap();
    let bad = card.t.bad;
    let mut sign = "! ";
    for line in start_warning(r) {
        card.wrapped(vec![Span::styled(sign, bad)], &[(&line, bad)]);
        sign = "  ";
    }
    let on = r.model.as_deref().map(|m| format!(" on {}", clean(m)));
    let on = on.unwrap_or_default();
    let project = r.project.as_deref().map(|p| format!(", for {}", clean(p)));
    let project = project.unwrap_or_default();
    let mut facts = vec![("starts", format!("{bot}{on} {place}{project}"))];
    facts.extend(works_in(r).map(|folder| ("in", folder)));
    facts.push(("reads it", format!("as {by}'s words, not yours")));
    card.facts(&facts);
    card.gap();
    card.answers();
}

/// The most of a tool's description an ask shows.
const MAX_DESCRIPTION: usize = 300;

/// An MCP server's tools to OK (spec §11): its entry, then each tool in
/// the server's own words. What doesn't fit (a long description, each
/// tool's input schema) is named, and `forge approval show` prints it: an
/// OK covers all the model is shown.
fn mcp_tools(card: &mut Card<'_>, id: u64, m: &forge_proto::McpToolsAsk) {
    let warn = if m.server_only() {
        "! Its command line or address is the factory's; OK it only if you know it."
    } else {
        "! What each tool says it does is the server's, not yours or the factory's."
    };
    about(card, &forge::asks::mcp_tools_words(m), Some(warn));
    if !m.settings.is_empty() {
        card.named("entry", &m.settings.join(" · "));
    }
    for tool in &m.tools {
        let state = if tool.changed { "changed" } else { "new" };
        let description = clean(&tool.description);
        let description = tail_cut(description.trim(), MAX_DESCRIPTION);
        let arguments = tool.arguments.join(", ");
        card.inset(
            "",
            &format!("{} ({arguments}) · {state}: {description}", tool.name),
        );
    }
    if m.server_only() {
        let what = "It's new, or its entry in mcp/servers.toml changed. Forge starts it for bots \
                    only once you OK it, and then asks about its tools.";
        card.stay();
        card.gap();
        decided(card, what);
        return;
    }
    let schemas = format!(
        "Bots are also given each tool's input schema, in the server's words: \
         `forge approval show {id}` shows them, and every description whole."
    );
    card.gap();
    card.text(&[(&schemas, card.t.muted)]);
    let what = "Bots are offered only these versions; each call is still ruled by their \
                permissions.";
    card.stay();
    decided(card, what);
}

/// A factory file that changed outside Forge (spec §8.6): what changed,
/// since your OK puts it in force.
fn trust(card: &mut Card<'_>, trust: &TrustAsk) {
    let (title, _, _) = trust_words(trust);
    let unsaid = "! Forge can't show what changed: read the file before you answer.";
    let unsaid = (trust.diff.is_empty() && !trust.stale).then_some(unsaid);
    about(card, &title, unsaid);
    card.diff(&trust.diff);
    card.more(trust.more, "read them in the file");
    card.gap();
    if trust.stale {
        let stale = "! It changed again since you were asked: trusting it is refused, and Forge \
                     asks about it as it is now.";
        card.text(&[(stale, card.t.bad)]);
    }
    let why = "It decides what bots may do; the change isn't in the factory's last commit.";
    card.stay();
    decided(card, why);
}

/// A text a bot proposes for a factory file, a change to one of its skills
/// (spec §5.2), a new brief (ADR 19), a glossary term or a decision record
/// (ADR 24): why, its diff, and the answers.
/// Nothing is written until you accept it.
fn proposed(card: &mut Card<'_>, a: &ApprovalInfo, p: &Proposed<'_>) {
    let (stale, what) = match p.kind {
        ProposedKind::SkillChange => (
            format!(
                "! The file changed since: accepting is refused. Reject it, and {} can propose \
                 again from the file as it is.",
                p.bot
            ),
            UNCOMMITTED,
        ),
        ProposedKind::Brief => (
            "! A file has its name now: accepting is refused, and Forge won't write over it. \
             Reject it."
                .to_string(),
            UNCOMMITTED,
        ),
        ProposedKind::Term => (
            "! The glossary can't take its row now: accepting is refused. Reject it.".to_string(),
            "writes its row there, uncommitted, and the wording check blocks the words it \
             avoids",
        ),
        ProposedKind::Decision => (
            "! A decision has its name now: accepting is refused, and Forge won't make another. \
             Reject it."
                .to_string(),
            "writes it there, numbered then, uncommitted: commit and push it to share it",
        ),
    };
    let t = card.t;
    let from = "! from a run that read content from outside";
    about(card, &p.title(), p.tainted.then_some(from));
    card.named("reason", p.reason);
    card.diff(p.diff);
    card.more(p.more, &whole_text(a.id));
    card.stay();
    card.gap();
    if p.stale {
        card.text(&[(&stale, t.bad)]);
        card.gap();
    }
    accepting(card, p.file, what);
}

/// What accepting most proposals does.
const UNCOMMITTED: &str = "writes it there, uncommitted: commit and push it to share it";

/// A proposal's facts, the file it's for and what `accept` does there, then
/// its answers.
fn accepting(card: &mut Card<'_>, file: &str, accept: &str) {
    card.facts(&[("file", file.into()), ("accept", accept.into())]);
    card.gap();
    card.answers();
}

/// Rules proposed for the team (spec §8.4): what would be added to the
/// bot's `bot.toml`, as a diff, and what accepting does.
fn proposal(card: &mut Card<'_>, p: &ProposalAsk) {
    let title = format!("{} proposes a rule for the team", p.bot);
    about(card, &title, None);
    for rule in &p.rules {
        card.inset("+ ", &format!("{rule} = always"));
    }
    card.stay();
    card.gap();
    let accept = "writes it there as yours, uncommitted: commit and push it to share it";
    accepting(card, &p.file, accept);
}

/// A run that reached a budget, asking whether to go on (spec §7.3).
fn budget(card: &mut Card<'_>, a: &ApprovalInfo, b: &BudgetAsk) {
    let run = a.run.map(|n| format!(" · run #{n}")).unwrap_or_default();
    let title = format!("{} reached {}{run}", a.requested_by, b.reached);
    about(card, &title, None);
    yes_no(card, &[]);
}

/// The head of an ask answered `y` or `n`: its title, and a warning under
/// it if there's one.
fn about(card: &mut Card<'_>, title: &str, warn: Option<&str>) {
    card.title(title);
    if let Some(warn) = warn {
        card.text(&[(warn, card.t.bad)]);
    }
    card.gap();
}

/// The part of a yes-or-no ask that stays on screen: its `facts`, then the
/// answers.
fn yes_no(card: &mut Card<'_>, facts: &[(&str, String)]) {
    card.stay();
    card.gap();
    card.facts(facts);
    card.gap();
    card.answers();
}

/// What a yes does, in a sentence, then the answers.
fn decided(card: &mut Card<'_>, what: &str) {
    card.text(&[(what, card.t.muted)]);
    card.gap();
    card.answers();
}

#[cfg(test)]
mod tests;
