//! The cards of asks answered in place (spec §8.4, §7.3, §8.6; mockup
//! `QaChat`): a permission ask with what each answer keeps, and the
//! yes-or-no asks. Every part wraps, and a card taller than its room says
//! what it leaves out, so nothing of an ask is hidden without a word. What
//! a bot, a server or a file says is in a box of its own, so none of it can
//! pass for what Forge says; a mention's message isn't on its card at all.

mod mention;

use super::Theme;
use super::rows::Row;
use super::text::{tail_cut, tilde_home, wrap_styled, wrap_whole};
use crate::tui::app::{App, Screen};
use crate::tui::mentions::Stands;
use crate::tui::spots::Broken;
use forge::asks::{
    Act, Answer, Proposed, ProposedKind, given_words, trust_words, whole_text, write_words,
};
use forge::columns::{cut, wide};
use forge::text::{clean, closed_up, one_line, place};
use forge_proto::{
    ApprovalInfo, Ask, AskTarget, BudgetAsk, DiffKind, DiffLine, FileOp, GrantScope, Keep,
    PermissionAsk, ProposalAsk, TrustAsk,
};
use ratatui::style::Style;
use ratatui::text::Span;
use std::ops::Range;

/// Blank columns inside the card's edge.
const PAD: u16 = 2;
/// The widest a card gets, so it reads in one sweep on a wide terminal: a
/// message's widest line and the marks' columns before it.
const WIDEST: u16 = 102;
/// The column of an answer's key, and the gap before what it does.
const KEY: usize = 3;
/// Before an answer's key: the mark of the one you've picked, or the room
/// for it. On the edge of text, so the card's own edge stays clear.
pub(super) const PICKED: &str = "› ";
pub(super) const UNPICKED: &str = "  ";
/// Before what an ask wants: what waits on you has this sign everywhere.
const WAITS: &str = "◆ ";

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
    /// Words in the box.
    Boxed,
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
}

/// A card being put together: a panel `width` wide, its text inside `PAD`.
/// Its parts are the head, the box with words that aren't Forge's, the
/// facts and the answers, with one blank row between two where there's
/// room. A part that's missing takes its blank row with it.
struct Card<'t> {
    t: &'t Theme,
    width: u16,
    room: Room,
    rows: Vec<Row>,
    last: Last,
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
}

impl<'t> Card<'t> {
    fn new(t: &'t Theme, width: u16, room: Room) -> Self {
        Self {
            t,
            width,
            room,
            rows: Vec::new(),
            last: Last::Forges,
            stays: 0,
            extra: None,
            answers: None,
            takes: Vec::new(),
            picked: None,
            lit: 0..0,
            rule: Rule::InSight,
        }
    }

    fn inner(&self) -> usize {
        usize::from(self.width.saturating_sub(PAD * 2)).max(10)
    }

    fn push(&mut self, row: Row) {
        self.rows.push(row.fill(0, self.width, self.t.panel));
        self.last = Last::Forges;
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

    /// The answers it takes, each by its key, the first marked as the one
    /// you'd most likely give.
    fn answers(&mut self) {
        self.answers = Some(self.rows.len());
        let t = self.t;
        for (i, a) in std::mem::take(&mut self.takes).iter().enumerate() {
            let style = if i == 0 { t.accent } else { t.muted };
            self.answer(a, style, &[(&a.label, t.text)]);
        }
    }

    /// An answer: its key, then what it does, wrapped beside the key. The
    /// one you've picked is lit across the card.
    fn answer(&mut self, answer: &Answer, key_style: Style, parts: &[(&str, Style)]) {
        let from = self.rows.len();
        let picked = self.picked == Some(answer.act);
        let mark = if picked { PICKED } else { UNPICKED };
        let mark = Span::styled(mark, self.t.accent);
        let key = Span::styled(format!("{:<KEY$}", answer.key()), key_style);
        self.wrapped(vec![mark, key], parts);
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

    /// The exact command or file action, or words that aren't Forge's, in a
    /// box of their own, after Forge's `lead`. A row it goes on to is
    /// indented under the first ([`GOES_ON`]).
    fn inset(&mut self, lead: &str, what: &str) {
        let t = self.t;
        self.apart(Last::Boxed);
        let inner = self.inner().saturating_sub(GOES_ON.len());
        let what = clean(what).replace(['\n', '\t'], " ");
        let lines = wrap_whole(&[(lead, t.muted), (&what, t.text)], inner);
        for (line, broken) in lines {
            let mut spans = line.spans;
            if broken.is_some() {
                spans.insert(0, Span::raw(GOES_ON));
            }
            self.inset_row(spans, broken.map(|how| (how, GOES_ON.len())));
        }
        self.last = Last::Boxed;
    }

    /// A blank row in the box between a file's change and other words in
    /// it, where there's room, before `next` goes in.
    fn apart(&mut self, next: Last) {
        let beside = matches!(
            (self.last, next),
            (Last::Boxed, Last::Diff) | (Last::Diff, Last::Boxed)
        );
        if beside && self.room == Room::Roomy {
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

    /// One row of the box [`Card::inset`] draws: a column inside the panel
    /// on each side, its text on the card's edge of text.
    /// One that `goes_on` from the row above says how, and the columns
    /// before its words.
    fn inset_row(&mut self, mut spans: Vec<Span<'static>>, goes_on: Option<(Broken, usize)>) {
        let (t, width) = (self.t, self.width);
        spans.insert(0, Span::styled(t.edge, t.muted));
        let (broken, set_in) = goes_on.unzip();
        let row = Row::new(0, spans).worded(wide(t.edge) + set_in.unwrap_or(0), broken);
        let row = row.fill(0, width, t.panel);
        self.rows
            .push(row.fill(1, width.saturating_sub(2), t.inset));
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

    /// What changes in a file, then, on the panel since Forge says it, how
    /// many more changed lines there are, if it's long, and `where_` they
    /// are.
    fn diff(&mut self, lines: &[DiffLine], more: u32, where_: &str) {
        if !lines.is_empty() {
            self.apart(Last::Diff);
            for line in lines {
                self.diff_line(line);
            }
            self.last = Last::Diff;
        }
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

    /// What's put on the card from here on stays on screen.
    fn stay(&mut self) {
        self.stays = self.rows.len();
    }

    /// The card of ask `id` in at most `most` rows. One that's taller
    /// keeps its title and its answers: a line between them says how many
    /// rows it leaves out, and what shows them. Where not even the answers
    /// fit, the one you've picked is among those that show: `⏎` never
    /// gives one you can't see.
    fn fit(mut self, id: u64, most: usize) -> Vec<Row> {
        let Cut {
            rows, room, from, ..
        } = self.cut(id, most);
        self.rows.truncate(rows);
        let all = self.rows.len();
        if all <= most {
            return self.rows;
        }
        let end = (all - from).min(room.saturating_sub(1));
        let start = room - end;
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
    card.gap();
    match &a.ask {
        Ask::Permission(p) => permission(&mut card, app, a, p),
        Ask::Budget(b) => budget(&mut card, a, b),
        Ask::Trust(ask) => trust(&mut card, ask),
        Ask::Mention(m) => {
            // Waiting has the message itself above the card.
            let does = match (app.screen, says.start) {
                (Screen::Waiting, _) => Some("opens it"),
                (_, Start::OutOfView) => Some("shows it"),
                (_, Start::InView) => None,
            };
            mention::mention(&mut card, m, Stands::of(a, m), a.created_at_ms, does);
        }
        Ask::RunStart(r) => {
            let (bot, by) = (clean(&r.bot), clean(&r.by));
            let title = format!("{by} asks {bot} for work in {}", place(&r.channel));
            let channel = place(&r.channel);
            let folder = match r.project.as_deref() {
                Some(project) => format!("in your checkout of {}", clean(project)),
                None => "with no project folder".to_string(),
            };
            let would = match r.model.as_deref() {
                Some(model) => format!(
                    "would start {bot} on {} in {channel}, {folder}",
                    clean(model)
                ),
                None => format!("would start {bot} in {channel}, {folder}"),
            };
            let what = format!(
                "A bot can't start another bot: starting {bot} is yours to approve. It would \
                 read {by}'s message as {by}'s words, not yours."
            );
            let why = format!(
                "! {by} had read content from outside: {bot} would count as having read it too"
            );
            let why = r.tainted.then_some(why.as_str());
            about(&mut card, &title, why);
            card.quote(&r.text);
            yes_no(&mut card, &[&would, &what]);
        }
        Ask::Proposal(p) => proposal(&mut card, p),
        Ask::SkillChange(s) => proposed(&mut card, a, &s.into()),
        Ask::Brief(b) => proposed(&mut card, a, &b.into()),
        Ask::Term(t) => proposed(&mut card, a, &t.into()),
        Ask::Decision(d) => proposed(&mut card, a, &d.into()),
        Ask::McpTools(m) => mcp_tools(&mut card, a.id, m),
        Ask::Gate(_) => {
            about(&mut card, &forge::asks::what(a), None);
            let what = "Yes passes the step and the workflow run goes on. No stops it there: \
                        the run waits for you, and resuming it asks again.";
            yes_no(&mut card, &[what]);
        }
    }
    card.gap();
    // Blank lines go before words do.
    if card.rows.len() > most && room == Room::Roomy {
        return built(app, a, t, width, Room::Tight, most, says);
    }
    card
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
        card.inset("Its entry: ", &m.settings.join(" · "));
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
        yes_no(card, &[what]);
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
    decided(card, &[what]);
}

/// A factory file that changed outside Forge (spec §8.6): what changed,
/// since your OK puts it in force.
fn trust(card: &mut Card<'_>, trust: &TrustAsk) {
    let (title, _, _) = trust_words(trust);
    let unsaid = "Forge can't show what changed: read the file before you answer.";
    let unsaid = (trust.diff.is_empty() && !trust.stale).then_some(unsaid);
    about(card, &title, unsaid);
    card.diff(&trust.diff, trust.more, "read them in the file");
    card.gap();
    if trust.stale {
        let stale = "It changed again since you were asked: trusting it is refused, and Forge \
                     asks about it as it is now.";
        card.text(&[(stale, card.t.bad)]);
    }
    let why = "It decides what bots may do; the change isn't in the factory's last commit.";
    card.stay();
    decided(card, &[why]);
}

/// A text a bot proposes for a factory file, a change to one of its skills
/// (spec §5.2), a new brief (ADR 19), a glossary term or a decision record
/// (ADR 24): why, its diff, and the answers.
/// Nothing is written until you accept it.
fn proposed(card: &mut Card<'_>, a: &ApprovalInfo, p: &Proposed<'_>) {
    let (stale, what) = match p.kind {
        ProposedKind::SkillChange => (
            format!(
                "The file changed since: accepting is refused. Reject it, and {} can propose \
                 again from the file as it is.",
                p.bot
            ),
            "Skills are shared with the team: accepting writes it into the file, uncommitted; \
             commit and push it to share it. Rejecting changes nothing.",
        ),
        ProposedKind::Brief => (
            "A file has its name now: accepting is refused, and Forge won't write over it. \
             Reject it."
                .to_string(),
            "Accepting makes the file in the factory's knowledge, uncommitted; commit and push \
             it to share it. Rejecting writes nothing.",
        ),
        ProposedKind::Term => (
            "The glossary can't take its row now: accepting is refused. Reject it.".to_string(),
            "Accepting writes the row into the glossary as it is then, uncommitted, and the \
             wording check blocks the words it avoids; commit and push it to share it. \
             Rejecting writes nothing.",
        ),
        ProposedKind::Decision => (
            "A decision has its name now: accepting is refused, and Forge won't make another. \
             Reject it."
                .to_string(),
            "Accepting makes the decision in the factory's knowledge, numbered then, \
             uncommitted; commit and push it to share it. Rejecting writes nothing.",
        ),
    };
    let t = card.t;
    card.title(&p.title());
    if p.tainted {
        card.text(&[
            (p.file, t.muted),
            (" · from a run that read content from outside", t.bad),
        ]);
    } else {
        card.text(&[(p.file, t.muted)]);
    }
    card.gap();
    card.inset("why: ", p.reason);
    card.diff(p.diff, p.more, &whole_text(a.id));
    card.stay();
    card.gap();
    if p.stale {
        card.text(&[(&stale, t.bad)]);
    }
    decided(card, &[what]);
}

/// What a permission ask is about, in a line, and where it acts.
fn headline(bot: &str, target: &AskTarget) -> (String, String) {
    match target {
        AskTarget::Command { .. } => (
            format!("{bot} wants to run a command it isn't allowed yet"),
            String::new(),
        ),
        AskTarget::File { op, write, .. } => (
            format!("{bot} wants to {op} a file it isn't allowed to yet"),
            match write {
                Some(write) => format!("in the project · {}", write_words(write)),
                None => "in the project".to_string(),
            },
        ),
        AskTarget::Card { project, ready, .. } => {
            let board = match project {
                Some(project) => format!("project {project}'s board"),
                None => "the factory's board".to_string(),
            };
            match ready {
                None => (
                    format!("{bot} wants to create a card it isn't allowed to yet"),
                    format!("in Backlog of {board} · as {bot}"),
                ),
                // It starts work: say so first.
                Some(ready) => (
                    format!("{bot} wants to create a card in Ready, which starts work"),
                    format!("in Ready of {board} · for {} · as {bot}", ready.assignee),
                ),
            }
        }
        AskTarget::Comment { card, .. } => (
            format!("{bot} wants to comment on card #{card}, which it isn't allowed to yet"),
            format!("as {bot}"),
        ),
        AskTarget::Tool { server, tool, .. } => (
            format!("{bot} wants to call {tool} of the MCP server {server}"),
            format!("on {server}, as you connected it"),
        ),
    }
}

/// A permission ask (spec §8.4): what the bot wants, the exact command,
/// where and why, and the answers with what each keeps.
fn permission(card: &mut Card<'_>, app: &App, a: &ApprovalInfo, p: &PermissionAsk) {
    let t = card.t;
    let bot = a.requested_by.as_str();
    let (title, where_) = headline(bot, &p.target);
    // An interactive run's commands and files are worked as you, not in a
    // sandbox (spec §8.6); a bot writes on the board as itself.
    let run = a.run.and_then(|n| app.runs.iter().find(|r| r.number == n));
    let as_you = run.is_some_and(|r| r.mode == "interactive") && p.works_as_the_run();
    let edited = app.edit_for(a.id).is_some();
    let as_whom = match &p.target {
        AskTarget::Command { .. } => "runs as you on this Mac",
        _ => "as you",
    };
    let context = [
        (!where_.is_empty()).then_some(where_.as_str()),
        as_you.then_some(as_whom),
        edited.then_some("edited by you"),
    ];
    let context = context
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    card.title(&title);
    card.gap();
    match &p.target {
        // The folder may be one a bot named, and a secret's command is in
        // its words: they're in the box too.
        AskTarget::Command {
            line, cwd, given, ..
        } => {
            card.inset("$ ", &one_line(app.edit_for(a.id).unwrap_or(line)));
            card.inset("in ", &tilde_home(cwd));
            if !given.is_empty() {
                card.inset("given ", &given_words(line, given));
            }
        }
        AskTarget::File { op, path, write } => {
            card.inset(&format!("{op} "), path);
            match write {
                Some(write) => card.diff(&write.diff, write.more, &whole_text(a.id)),
                None if *op == FileOp::Write => {
                    let unsaid = "Forge can't show what it changes: read the file before you \
                                  answer.";
                    card.text(&[(unsaid, t.bad)]);
                }
                None => {}
            }
        }
        AskTarget::Card {
            title,
            description,
            labels,
            priority,
            ready,
            ..
        } => {
            card.inset("card ", title);
            if let Some(ready) = ready {
                card.inset("starts ", &ready.starts);
            }
            if !description.is_empty() {
                card.quote(description);
            }
            if !labels.is_empty() {
                card.inset("labels: ", &labels.join(", "));
            }
            if let Some(priority) = priority {
                card.inset("priority: ", priority.as_str());
            }
        }
        AskTarget::Comment { text, .. } => card.quote(text),
        AskTarget::Tool { arguments, .. } => card.inset("with ", arguments),
    }
    if let Some(reason) = p.reason.as_deref().filter(|r| !r.trim().is_empty()) {
        card.inset("reason: ", reason.trim());
    }
    card.stay();
    card.gap();
    if !context.is_empty() {
        card.text(&[(&context, t.muted)]);
    }
    card.gap();
    permission_answers(card, a, p);
}

/// The longest rules an answer says in its own line.
const SHORT: usize = 40;

/// Before a row of the box that goes on from the one above: no part of a
/// bot's words, however they wrap, starts a row as a label of Forge's
/// (`rule: `, `in `) does.
const GOES_ON: &str = "  ";

/// The rules an answer would keep, in quotes they can't close. `None` if
/// they're long: a rule may be a bot's whole command, and where that goes
/// on in a line of Forge's it would read as Forge's.
fn in_quotes(rules: &[String]) -> Option<String> {
    let quoted: Vec<String> = rules.iter().map(|rule| format!("`{rule}`")).collect();
    let said = quoted.join(", ");
    let closed = rules.iter().any(|rule| rule.contains('`'));
    (!closed && said.chars().count() <= SHORT).then_some(said)
}

/// The answers to a permission ask, each with what it keeps.
fn permission_answers(card: &mut Card<'_>, a: &ApprovalInfo, p: &PermissionAsk) {
    let t = card.t;
    let bot = a.requested_by.as_str();
    let keeps = match &p.keep {
        Keep::Rules(rules) => in_quotes(rules).unwrap_or_else(|| {
            for rule in rules {
                card.inset("rule: ", rule);
            }
            match card.rule {
                Rule::InSight => "the rule above".into(),
                Rule::LeftOut => format!("its rule (`forge approval show {}` shows it)", a.id),
            }
        }),
        Keep::OnlyOnce(_) => String::new(),
    };
    card.gap();
    card.answers = Some(card.rows.len());
    for answer in std::mem::take(&mut card.takes) {
        let label = answer.label.as_ref();
        match answer.act {
            Act::Answer(GrantScope::Run) => {
                card.answer(
                    &answer,
                    t.accent,
                    &[(label, t.text), (" · recommended", t.accent)],
                );
            }
            Act::Answer(GrantScope::Mac) => card.answer(
                &answer,
                t.muted,
                &[
                    ("always allow ", t.text),
                    (&keeps, t.strong),
                    (&format!(" for {bot}, on this Mac"), t.text),
                ],
            ),
            Act::Answer(GrantScope::Team) => card.answer(
                &answer,
                t.muted,
                &[
                    (label, t.text),
                    (&format!(" · proposes {bot}'s bot.toml"), t.muted),
                ],
            ),
            Act::Edit => {
                card.extra = Some(card.rows.len());
                card.answer(&answer, t.muted, &[("edit the command first", t.text)]);
            }
            Act::Answer(_) => card.answer(&answer, t.muted, &[(label, t.text)]),
        }
        if answer.act == Act::Answer(GrantScope::Once)
            && let Keep::OnlyOnce(why) = &p.keep
        {
            let why = format!("only once or deny: {why}");
            card.beside(&[(&why, t.muted)]);
        }
    }
}

/// Rules proposed for the team (spec §8.4): what would be added to the
/// bot's `bot.toml`, as a diff, and what accepting does.
fn proposal(card: &mut Card<'_>, p: &ProposalAsk) {
    let t = card.t;
    let title = format!("{} proposes a rule for the team", p.bot);
    card.title(&title);
    card.text(&[(&p.file, t.muted)]);
    card.gap();
    for rule in &p.rules {
        card.inset("+ ", &format!("{rule} = always"));
    }
    let what = "Accepting writes it into the file as yours, uncommitted: commit and push it to \
                share it. Rejecting changes nothing.";
    yes_no(card, &[what]);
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

/// The part of a yes-or-no ask that stays on screen: what a yes does, then
/// the answers.
fn yes_no(card: &mut Card<'_>, what: &[&str]) {
    card.stay();
    card.gap();
    decided(card, what);
}

/// What a yes does, going on from the facts before it, then the answers.
fn decided(card: &mut Card<'_>, what: &[&str]) {
    for part in what {
        card.text(&[(part, card.t.muted)]);
    }
    card.gap();
    card.answers();
}

#[cfg(test)]
mod tests;
