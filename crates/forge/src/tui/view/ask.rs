//! The cards of asks answered in place (spec §8.4, §7.3, §8.6; mockup
//! `QaChat`): a permission ask with what each answer keeps, and the
//! yes-or-no asks. Every part wraps, and a card taller than its room says
//! what it leaves out, so nothing of an ask is hidden without a word.

use super::Theme;
use super::rows::Row;
use super::text::{tail_cut, tilde_home, wrap_styled};
use crate::tui::app::{App, Screen};
use forge::asks::{Act, Answer, answers, trust_words};
use forge::text::{clean, one_line, place};
use forge_proto::{
    ApprovalInfo, Ask, AskTarget, BudgetAsk, DiffKind, DiffLine, GrantScope, Keep, PermissionAsk,
    ProposalAsk, SkillChangeAsk,
};
use ratatui::style::Style;
use ratatui::text::Span;
use std::fmt::Write as _;
use unicode_width::UnicodeWidthChar;

/// Blank columns inside the card's edge.
const PAD: u16 = 2;
/// The column of an answer's key, and the gap before what it does.
const KEY: usize = 3;
/// The most lines of a skill change's diff a card shows.
const DIFF_LINES: usize = 40;
/// The most rows one line of a diff takes, wrapped; the rest is cut.
const LINE_ROWS: usize = 3;

/// How much room the card has: with blank lines around its parts, or none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Room {
    Roomy,
    Tight,
}

/// A card being put together: a panel `width` wide, its text inside `PAD`.
struct Card<'t> {
    t: &'t Theme,
    width: u16,
    room: Room,
    rows: Vec<Row>,
    /// The first row of the part that stays on screen: what an answer
    /// does, and the answers.
    stays: usize,
}

impl<'t> Card<'t> {
    fn new(t: &'t Theme, width: u16, room: Room) -> Self {
        Self {
            t,
            width,
            room,
            rows: Vec::new(),
            stays: 0,
        }
    }

    fn inner(&self) -> usize {
        usize::from(self.width.saturating_sub(PAD * 2)).max(10)
    }

    fn push(&mut self, row: Row) {
        self.rows.push(row.fill(0, self.width, self.t.panel));
    }

    /// A blank line, where there's room for one.
    fn gap(&mut self) {
        if self.room == Room::Roomy {
            self.push(Row::blank());
        }
    }

    /// Text across the card, wrapped. Everything a card says may come from
    /// a bot or its command: it's shown cleaned of terminal escapes (spec
    /// §16.8).
    fn text(&mut self, parts: &[(&str, Style)]) {
        self.keyed("", self.t.muted, parts);
    }

    /// The answers `ask` takes (see [`answers`]), each by its key, the
    /// first marked as the one you'd most likely give.
    fn answers(&mut self, ask: &Ask) {
        let t = self.t;
        for (i, a) in answers(ask).into_iter().filter(Answer::offered).enumerate() {
            let style = if i == 0 { t.accent } else { t.muted };
            self.keyed(&a.key().to_string(), style, &[(&a.label, t.text)]);
        }
    }

    /// An answer: its key, then what it does, wrapped beside the key.
    fn keyed(&mut self, key: &str, key_style: Style, parts: &[(&str, Style)]) {
        let indent = if key.is_empty() { 0 } else { KEY };
        let cleaned: Vec<(String, Style)> = parts
            .iter()
            .map(|(text, style)| (clean(text).replace(['\n', '\t'], " "), *style))
            .collect();
        let parts: Vec<(&str, Style)> = cleaned.iter().map(|(s, st)| (s.as_str(), *st)).collect();
        let lines = wrap_styled(&parts, self.inner().saturating_sub(indent));
        for (i, line) in lines.into_iter().enumerate() {
            let lead = if i == 0 && !key.is_empty() {
                Span::styled(format!("{key:<KEY$}"), key_style)
            } else {
                Span::raw(" ".repeat(indent))
            };
            let mut spans = vec![lead];
            spans.extend(line.spans);
            self.push(Row::new(PAD, spans));
        }
    }

    /// The exact command or file action, in a box of its own.
    fn inset(&mut self, lead: &str, what: &str) {
        let t = self.t;
        let inner = self.inner().saturating_sub(2);
        let what = clean(what).replace(['\n', '\t'], " ");
        let lines = wrap_styled(&[(lead, t.muted), (&what, t.text)], inner);
        for line in lines {
            self.inset_row(line.spans);
        }
    }

    /// One row of the box [`Card::inset`] draws.
    fn inset_row(&mut self, spans: Vec<Span<'static>>) {
        let (t, width) = (self.t, self.width);
        let row = Row::new(PAD + 1, spans);
        self.rows.push(row.fill(0, width, t.panel).fill(
            PAD,
            width.saturating_sub(PAD * 2),
            t.inset,
        ));
    }

    /// A line of a diff, in the box: its number, `+`, `-` or a space, then
    /// the line with its spaces kept, cut where it's wider than the card.
    fn diff_line(&mut self, line: &DiffLine) {
        let t = self.t;
        let (sign, style) = match line.kind {
            DiffKind::Added => ('+', t.good),
            DiffKind::Removed => ('-', t.bad),
            DiffKind::Kept => (' ', t.muted),
            DiffKind::Gap => {
                let s = if line.line == 1 { "" } else { "s" };
                let gap = format!("     ⋯ {} unchanged line{s}", line.line);
                self.inset_row(vec![Span::styled(gap, t.muted)]);
                return;
            }
        };
        let lead = format!("{:>4} {sign} ", line.line);
        let text = clean(&line.text).replace('\t', "    ");
        let room = self.inner().saturating_sub(2 + lead.len()).max(2);
        let mut pieces = cut(&text, room);
        if pieces.len() > LINE_ROWS {
            pieces.truncate(LINE_ROWS);
            if let Some(last) = pieces.last_mut() {
                last.pop();
                last.push('…');
            }
        }
        for (i, piece) in pieces.into_iter().enumerate() {
            let lead = if i == 0 {
                lead.clone()
            } else {
                " ".repeat(lead.len())
            };
            self.inset_row(vec![
                Span::styled(lead, t.muted),
                Span::styled(piece, style),
            ]);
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
    /// rows it leaves out, and what shows them.
    fn fit(mut self, id: u64, most: usize) -> Vec<Row> {
        let all = self.rows.len();
        if all <= most {
            return self.rows;
        }
        let left_out = |rows: usize| {
            let mut part = self.part();
            let says = format!(
                "⋯ {rows} more lines of this request: `forge approval show {id}` shows them"
            );
            part.text(&[(&says, self.t.accent)]);
            part.rows
        };
        let room = most.saturating_sub(left_out(all).len());
        let end = (all - self.stays).min(room.saturating_sub(1));
        let start = room - end;
        let says = left_out(all - start - end);
        self.rows.splice(start..all - end, says);
        self.rows.truncate(most);
        self.rows
    }
}

/// The card for an ask, `width` columns wide and at most `most` rows tall.
pub(super) fn card(
    app: &App,
    a: &ApprovalInfo,
    t: &Theme,
    width: u16,
    room: Room,
    most: usize,
) -> Vec<Row> {
    let mut card = Card::new(t, width, room);
    card.gap();
    match &a.ask {
        Ask::Permission(p) => permission(&mut card, app, a, p),
        Ask::Budget(b) => budget(&mut card, a, b),
        Ask::Trust(ask) => {
            let (title, _, _) = trust_words(ask);
            let why = "It decides what bots may do; the change isn't in the factory's last commit.";
            about(&mut card, &[&title], None);
            yes_no(&mut card, &[why], &a.ask);
        }
        Ask::Mention(m) => {
            let title = format!("{} mentioned you in {}", clean(&m.bot), place(&m.channel));
            let said = clean(&m.text);
            let why = format!("! {} had read content from outside", clean(&m.bot));
            let why = m.tainted.then_some(why.as_str());
            about(&mut card, &[&title, &said], why);
            yes_no(&mut card, &[], &a.ask);
        }
        Ask::RunStart(r) => {
            let (bot, by) = (clean(&r.bot), clean(&r.by));
            let title = format!("{by} asks {bot} for work in {}", place(&r.channel));
            let said = clean(&r.text);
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
            about(&mut card, &[&title, &said], why);
            yes_no(&mut card, &[&would, &what], &a.ask);
        }
        Ask::Proposal(p) => proposal(&mut card, &a.ask, p),
        Ask::SkillChange(s) => skill_change(&mut card, a, s, most),
        Ask::McpTools(m) => mcp_tools(&mut card, a.id, &a.ask, m),
    }
    card.gap();
    // Blank lines go before words do.
    if card.rows.len() > most && room == Room::Roomy {
        return self::card(app, a, t, width, Room::Tight, most);
    }
    card.fit(a.id, most)
}

/// The most of a tool's description an ask shows.
const MAX_DESCRIPTION: usize = 300;

/// An MCP server's tools to OK (spec §11): its entry, then each tool in
/// the server's own words. What doesn't fit (a long description, each
/// tool's input schema) is named, and `forge approval show` prints it: an
/// OK covers all the model is shown.
fn mcp_tools(card: &mut Card<'_>, id: u64, ask: &Ask, m: &forge_proto::McpToolsAsk) {
    let mut text = vec![clean(&forge::asks::mcp_tools_words(m))];
    if !m.settings.is_empty() {
        text.push(format!("Its entry: {}", clean(&m.settings.join(" · "))));
    }
    for tool in &m.tools {
        let state = if tool.changed { "changed" } else { "new" };
        let description = clean(&tool.description);
        let description = tail_cut(description.trim(), MAX_DESCRIPTION);
        text.push(format!(
            "{} ({}) · {state}: {description}",
            clean(&tool.name),
            clean(&tool.arguments.join(", "))
        ));
    }
    if !m.tools.is_empty() {
        text.push(format!(
            "Bots are also given each tool's input schema, in the server's words: \
             `forge approval show {id}` shows them, and every description whole."
        ));
    }
    if m.server_only() {
        let text: Vec<&str> = text.iter().map(String::as_str).collect();
        let warn = "! Its command line or address is the factory's; OK it only if you know it.";
        about(card, &text, Some(warn));
        let what = "It's new, or its entry in mcp/servers.toml changed. Forge starts it for bots \
                    only once you OK it, and then asks about its tools.";
        yes_no(card, &[what], ask);
        return;
    }
    let text: Vec<&str> = text.iter().map(String::as_str).collect();
    let warn = "! What each tool says it does is the server's, not yours or the factory's.";
    about(card, &text, Some(warn));
    let what = "Bots are offered only these versions; each call is still ruled by their \
                permissions.";
    yes_no(card, &[what], ask);
}

/// `text` in pieces at most `width` columns wide, spaces kept; an empty
/// text is one empty piece.
fn cut(text: &str, width: usize) -> Vec<String> {
    let mut pieces = vec![String::new()];
    let mut used = 0;
    for c in text.chars() {
        let w = c.width().unwrap_or(0);
        if used + w > width && used > 0 {
            pieces.push(String::new());
            used = 0;
        }
        if let Some(piece) = pieces.last_mut() {
            piece.push(c);
        }
        used += w;
    }
    pieces
}

/// A change a bot proposes to one of its skills (spec §5.2): why, the
/// diff from the file as it is, and the answers. Nothing changes until you
/// accept it.
fn skill_change(card: &mut Card<'_>, a: &ApprovalInfo, s: &SkillChangeAsk, most: usize) {
    let id = a.id;
    let t = card.t;
    let title = format!("{} proposes a change to the skill {}", s.bot, s.skill);
    card.text(&[(&title, t.strong)]);
    if s.tainted {
        card.text(&[
            (&s.file, t.muted),
            (" · from a run that read content from outside", t.bad),
        ]);
    } else {
        card.text(&[(&s.file, t.muted)]);
    }
    card.text(&[("why: ", t.muted), (&s.reason, t.text)]);
    card.gap();
    let mut end = card.part();
    skill_change_answers(&mut end, &a.ask, s);
    // What the diff may take: the rest, but for the card's last gap and
    // a line saying what's left out.
    let closing = usize::from(card.room == Room::Roomy);
    let fits = most.saturating_sub(card.rows.len() + end.rows.len() + closing);
    let more = |left: usize| {
        format!("{left} more lines of the diff: `forge approval show {id}` shows them")
    };
    let notice = {
        let mut most_left = card.part();
        most_left.text(&[(
            &more(s.diff.len() + usize::try_from(s.more).unwrap_or(0)),
            t.muted,
        )]);
        most_left.rows.len()
    };
    let mut diff = card.part();
    let mut shown = 0;
    for line in s.diff.iter().take(DIFF_LINES) {
        let before = diff.rows.len();
        diff.diff_line(line);
        if diff.rows.len() + notice > fits {
            diff.rows.truncate(before);
            break;
        }
        shown += 1;
    }
    let left = s.diff.len() - shown + usize::try_from(s.more).unwrap_or(usize::MAX);
    card.rows.append(&mut diff.rows);
    if left > 0 {
        card.text(&[(&more(left), t.muted)]);
    }
    card.stay();
    card.rows.append(&mut end.rows);
}

/// What accepting a skill change does, and its answers.
fn skill_change_answers(card: &mut Card<'_>, ask: &Ask, s: &SkillChangeAsk) {
    let t = card.t;
    card.gap();
    if s.stale {
        let stale = format!(
            "The file changed since: accepting is refused. Reject it, and {} can propose \
             again from the file as it is.",
            s.bot
        );
        card.text(&[(&stale, t.bad)]);
    }
    let what = "Skills are shared with the team: accepting writes it into the file, \
                uncommitted; commit and push it to share it. Rejecting changes nothing.";
    card.text(&[(what, t.muted)]);
    card.gap();
    card.answers(ask);
}

/// A permission ask (spec §8.4): what the bot wants, the exact command,
/// where and why, and the answers with what each keeps.
fn permission(card: &mut Card<'_>, app: &App, a: &ApprovalInfo, p: &PermissionAsk) {
    let t = card.t;
    let bot = a.requested_by.as_str();
    let (title, mut context) = match &p.target {
        AskTarget::Command { cwd, given, .. } => (
            format!("{bot} wants to run a command it isn't allowed yet"),
            if given.is_empty() {
                format!("in {}", tilde_home(cwd))
            } else {
                format!("in {} · given {}", tilde_home(cwd), given.join(", "))
            },
        ),
        AskTarget::File { op, .. } => (
            format!("{bot} wants to {op} a file it isn't allowed to yet"),
            "in the project".to_string(),
        ),
        AskTarget::Card { project, .. } => (
            format!("{bot} wants to create a card it isn't allowed to yet"),
            match project {
                Some(project) => format!("in Backlog of project {project}'s board · as {bot}"),
                None => format!("in Backlog of the factory's board · as {bot}"),
            },
        ),
        AskTarget::Comment { card, .. } => (
            format!("{bot} wants to comment on card #{card}, which it isn't allowed to yet"),
            format!("as {bot}"),
        ),
        AskTarget::Tool { server, tool, .. } => (
            format!("{bot} wants to call {tool} of the MCP server {server}"),
            format!("on {server}, as you connected it"),
        ),
    };
    // An interactive run's commands and files are worked as you, not in a
    // sandbox (spec §8.6); a bot writes on the board as itself.
    let run = a.run.and_then(|n| app.runs.iter().find(|r| r.number == n));
    if run.is_some_and(|r| r.mode == "interactive") && p.works_as_the_run() {
        context.push_str(" · as you");
    }
    if app.edit_for(a.id).is_some() {
        context.push_str(" · edited by you");
    }
    if let Some(reason) = p.reason.as_deref().filter(|r| !r.trim().is_empty()) {
        let _ = write!(context, " · reason: {}", reason.trim());
    }
    card.text(&[(&title, t.strong)]);
    match &p.target {
        AskTarget::Command { line, .. } => {
            card.inset("$ ", &one_line(app.edit_for(a.id).unwrap_or(line)));
        }
        AskTarget::File { op, path } => card.inset(&format!("{op} "), path),
        AskTarget::Card { title, .. } => card.inset("card ", title),
        AskTarget::Comment { text, .. } => card.inset("“", &format!("{text}”")),
        AskTarget::Tool { arguments, .. } => card.inset("with ", arguments),
    }
    card.stay();
    card.text(&[(&context, t.muted)]);
    card.gap();
    permission_answers(card, app, a, p);
}

/// The answers to a permission ask, each with what it keeps.
fn permission_answers(card: &mut Card<'_>, app: &App, a: &ApprovalInfo, p: &PermissionAsk) {
    let t = card.t;
    let bot = a.requested_by.as_str();
    let keep = match &p.keep {
        Keep::Rules(rules) => rules.join(", "),
        Keep::OnlyOnce(_) => String::new(),
    };
    for answer in answers(&a.ask).into_iter().filter(Answer::offered) {
        let key = answer.key().to_string();
        let label = answer.label.as_ref();
        match answer.act {
            Act::Answer(GrantScope::Run) => {
                card.keyed(
                    &key,
                    t.accent,
                    &[(label, t.text), (" · recommended", t.accent)],
                );
            }
            Act::Answer(GrantScope::Mac) => card.keyed(
                &key,
                t.muted,
                &[
                    ("always allow ", t.text),
                    (&keep, t.strong),
                    (&format!(" for {bot}, on this Mac"), t.text),
                ],
            ),
            Act::Answer(GrantScope::Team) => card.keyed(
                &key,
                t.muted,
                &[
                    (label, t.text),
                    (&format!(" · proposes bots/{bot}/bot.toml"), t.muted),
                ],
            ),
            // Waiting answers it as asked; its command is edited where it
            // was asked.
            Act::Edit if app.screen == Screen::Waiting => {}
            Act::Edit => {
                card.gap();
                card.text(&[
                    ("you can edit the command first · ", t.muted),
                    (&key, t.strong),
                    (" edit", t.muted),
                ]);
            }
            Act::Answer(_) => card.keyed(&key, t.muted, &[(label, t.text)]),
        }
        if answer.act == Act::Answer(GrantScope::Once)
            && let Keep::OnlyOnce(why) = &p.keep
        {
            card.text(&[(&format!("only once or deny: {why}"), t.muted)]);
        }
    }
}

/// Rules proposed for the team (spec §8.4): what would be added to the
/// bot's `bot.toml`, as a diff, and what accepting does.
fn proposal(card: &mut Card<'_>, ask: &Ask, p: &ProposalAsk) {
    let t = card.t;
    let title = format!("{} proposes a rule for the team", p.bot);
    card.text(&[(&title, t.strong)]);
    card.text(&[(&p.file, t.muted)]);
    for rule in &p.rules {
        card.inset("+ ", &format!("{rule} = always"));
    }
    let what = "Accepting writes it into the file as yours, uncommitted: commit and push it to \
                share it. Rejecting changes nothing.";
    yes_no(card, &[what], ask);
}

/// A run that reached a budget, asking whether to go on (spec §7.3).
fn budget(card: &mut Card<'_>, a: &ApprovalInfo, b: &BudgetAsk) {
    let run = a.run.map(|n| format!(" · run #{n}")).unwrap_or_default();
    let title = format!("{} reached {}{run}", a.requested_by, b.reached);
    about(card, &[&title], None);
    yes_no(card, &[], &a.ask);
}

/// What an ask answered `y` or `n` asks: its title, a warning under it if
/// there's one, then what it's about.
fn about(card: &mut Card<'_>, text: &[&str], warn: Option<&str>) {
    let t = card.t;
    for (i, part) in text.iter().enumerate() {
        card.text(&[(part, if i == 0 { t.strong } else { t.muted })]);
        if i == 0
            && let Some(warn) = warn
        {
            card.text(&[(warn, t.bad)]);
        }
    }
}

/// The part of a yes-or-no ask that stays on screen: what a yes does, then
/// the answers.
fn yes_no(card: &mut Card<'_>, what: &[&str], ask: &Ask) {
    card.stay();
    for part in what {
        card.text(&[(part, card.t.muted)]);
    }
    card.gap();
    card.answers(ask);
}

#[cfg(test)]
mod tests;
