//! The chat screen (spec §17.2, mockups `Main` and `QaChat`): the sidebar,
//! then the open channel: what it is, its messages with what bots did and
//! are writing, an ask in place, and the composer.

use super::Theme;
use super::ask::{Room, card};
use super::avatar;
use super::chrome::{branch, hrule, vrule};
use super::first_launch;
use super::install;
use super::rows::{Row, paint, window};
use super::sidebar::sidebar;
use super::text::{clock, tail, tail_cut, wrap};
use crate::replies::Stream;
use crate::tui::app::{App, Author, ComposerMode, Entry, Focus};
use crate::tui::cards;
use crate::tui::panes::sidebar_width;
use forge::columns::wide;
use forge::text::{clean, one_line};
use forge_proto::StepStatus;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

/// Blank columns left and right of the channel.
const MARGIN: u16 = 3;
/// The columns a mark hangs in, left of the text: a bot's spark before its
/// name, as `#` before a channel's and `›` before what you write. Every
/// line of text starts on the one edge after it.
const HANG: u16 = 2;
/// The widest a line of a message gets, so it reads in one sweep on a wide
/// terminal.
const MEASURE: u16 = 100;
/// The column of what a tool did, after the tool's verb.
const VERB: usize = 9;

/// The sidebar, the divider and the open channel, side by side in `area`.
pub(super) fn panes(app: &App, area: Rect) -> [Rect; 3] {
    let side = sidebar_width(area.width, app.panes.wanted);
    Layout::horizontal([
        Constraint::Length(side),
        Constraint::Length(u16::from(side > 0)),
        Constraint::Min(20),
    ])
    .areas(area)
}

/// The card named by the link drawn at `column`, `row` of a chat screen
/// whose body is `area`, if one is: what a click there opens.
pub(in crate::tui) fn card_at(app: &App, area: Rect, column: u16, row: u16) -> Option<u64> {
    // The list above the composer covers the messages while it shows.
    if app.completion().is_some() {
        return None;
    }
    // Where things are doesn't depend on their colours.
    let t = Theme::plain();
    let [_, _, main] = panes(app, area);
    let parts = Parts::of(app, &t, main);
    let messages = parts.messages;
    if !messages.contains(ratatui::layout::Position::new(column, row)) {
        return None;
    }
    let rows = message_rows(app, &t, parts.body.width);
    let shown = window(&rows, usize::from(messages.height), app.scroll);
    let line = &shown.get(usize::from(row - messages.y))?.line;
    let mut left = usize::from(column - messages.x);
    for span in &line.spans {
        let width = wide(&span.content);
        if left < width {
            let number = span.content.strip_prefix('#')?.parse().ok()?;
            return (span.style == link(&t)).then_some(number);
        }
        left -= width;
    }
    None
}

/// `/install`'s form in a chat screen whose body is `area`: all its rows,
/// and how many there's room for.
pub(in crate::tui) fn install_window(app: &App, area: Rect) -> (usize, usize) {
    let Some(form) = app.install_form() else {
        return (0, 0);
    };
    let t = Theme::plain();
    let [_, _, main] = panes(app, area);
    let parts = Parts::of(app, &t, main);
    (install::count(form, parts.body.width), parts.room)
}

/// How a card's number is drawn where it can be opened.
fn link(t: &Theme) -> Style {
    t.accent.add_modifier(Modifier::UNDERLINED)
}

pub(super) fn chat(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let [side, rule, main] = panes(app, area);
    if side.width > 0 {
        sidebar(frame, app, t, side);
        // The divider is lit while you hold it.
        let held = Theme {
            rule: t.accent,
            ..*t
        };
        vrule(frame, if app.panes.dragging { &held } else { t }, rule);
    }
    let over = channel(frame, app, t, main);
    // The rule above the composer runs from the sidebar's to the edge.
    let across = Rect {
        x: rule.x,
        width: area.right() - rule.x,
        ..over
    };
    if side.width > 0 {
        branch(frame, t, across);
    } else {
        hrule(frame, t, across);
    }
}

/// Where each part of the open channel goes, and the parts whose height
/// decides it. The view draws from it and a click is read against it, so
/// what you click is what is drawn there.
struct Parts {
    /// The channel between its margins; the text's own columns in it.
    inner: Rect,
    body: Rect,
    title: Rect,
    purpose_area: Rect,
    messages: Rect,
    card_area: Rect,
    confirm_area: Rect,
    /// The line of the rule above the composer.
    over: Rect,
    composer: Rect,
    purpose: Vec<Row>,
    asked: Vec<Row>,
    /// The rows a card or a form may take.
    room: usize,
}

impl Parts {
    fn of(app: &App, t: &Theme, main: Rect) -> Self {
        // Blank lines around the parts where the terminal is tall enough.
        let room = if main.height >= super::ROOMY {
            Room::Roomy
        } else {
            Room::Tight
        };
        let pad = u16::from(room == Room::Roomy);
        let inner = Rect {
            x: main.x + MARGIN.min(main.width),
            width: main.width.saturating_sub(MARGIN * 2),
            ..main
        };
        let hang = HANG.min(inner.width);
        let body = Rect {
            x: inner.x + hang,
            width: (inner.width - hang).min(MEASURE),
            ..inner
        };
        let confirm = u16::from(app.composer.runs().is_some());
        let purpose = purpose_of(app, t, usize::from(inner.width));
        let purpose_height = u16::try_from(purpose.len()).unwrap_or(0);
        let fixed = 2 + pad + purpose_height + confirm + 1 + pad + 1 + pad;
        let most = usize::from(inner.height.saturating_sub(fixed));
        let asked = match (app.install_form(), app.launch_form()) {
            (Some(form), _) => install::window(form, body.width, most, t),
            (None, Some(form)) => first_launch::window(form, body.width, most, t),
            (None, None) => app
                .card()
                .map(|a| card(app, a, t, body.width, room, most))
                .unwrap_or_default(),
        };
        // The card is never cut short for messages: they give way.
        let card_height = u16::try_from(asked.len()).unwrap_or(u16::MAX);
        let [
            title,
            purpose_area,
            _,
            messages,
            card_area,
            _,
            confirm_area,
            over,
            _,
            composer,
            _,
        ] = Layout::vertical([
            Constraint::Length(1 + pad),
            Constraint::Length(purpose_height),
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(card_height),
            Constraint::Length(u16::from(card_height > 0) * pad),
            Constraint::Length(confirm),
            Constraint::Length(1),
            Constraint::Length(pad),
            Constraint::Length(1),
            Constraint::Length(pad),
        ])
        .areas(inner);
        Self {
            inner,
            body,
            title,
            purpose_area,
            messages,
            card_area,
            confirm_area,
            over,
            composer,
            purpose,
            asked,
            room: most,
        }
    }
}

/// The open channel in `main`; returns the line of the rule above the
/// composer, for the caller to draw across.
fn channel(frame: &mut Frame<'_>, app: &App, t: &Theme, main: Rect) -> Rect {
    let Parts {
        inner,
        body,
        title,
        purpose_area,
        messages,
        card_area,
        confirm_area,
        over,
        composer,
        purpose,
        asked,
        ..
    } = Parts::of(app, t, main);
    let in_body = |area: Rect| Rect {
        x: body.x,
        width: body.width,
        ..area
    };

    let title_line = Rect {
        y: title.bottom().saturating_sub(1),
        height: 1,
        ..title
    };
    frame.render_widget(title_of(app, t, usize::from(inner.width)), title_line);
    paint(frame, purpose_area, &purpose);
    let rows = message_rows(app, t, body.width);
    let shown = window(&rows, usize::from(messages.height), app.scroll);
    paint(frame, messages, shown);
    paint(frame, in_body(card_area), &asked);
    if let Some(list) = app.completion() {
        // The panel reaches two columns past the text on each side, so
        // what it lists stands on the messages' own edges.
        let over_chat = Rect {
            x: messages.x.saturating_sub(2),
            width: (messages.width + 4).min(main.right() - messages.x.saturating_sub(2)),
            height: messages.height + card_area.height,
            ..messages
        };
        super::palette::palette(frame, app, &list, t, over_chat);
    }
    let confirm_area = in_body(confirm_area);
    if let Some(line) = confirm_line(app, t, usize::from(confirm_area.width)) {
        frame.render_widget(line, confirm_area);
    }
    compose(frame, app, t, composer);
    over
}

/// What the open channel is: its name, how to ask its bots (only the
/// ones you @mention answer, spec §6.2) and which bots are in it, or
/// what the bot does.
fn title_of(app: &App, t: &Theme, width: usize) -> Line<'static> {
    let (name, about) = if let Some(id) = app.current.strip_prefix('@') {
        let bot = app.bots.iter().find(|b| b.id == id);
        let about = bot.map(|b| clean(&b.description)).unwrap_or_default();
        (id.to_string(), about)
    } else {
        let mut about = vec!["@ a bot to ask it, @all for every bot".to_string()];
        match app.about.get(&app.current).map(|c| c.members.as_slice()) {
            Some([]) => about.push("every bot is in it".into()),
            Some(bots) => about.push(format!("with {}", clean(&bots.join(", ")))),
            None => {}
        }
        (format!("# {}", app.current), about.join(" · "))
    };
    let name = tail_cut(&name, width);
    let room = width.saturating_sub(wide(&name) + 3);
    let about = tail_cut(&about.replace('\n', " "), room);
    Line::from(vec![
        Span::styled(name, t.strong),
        Span::raw("   "),
        Span::styled(if room >= 12 { about } else { String::new() }, t.muted),
    ])
}

/// The most lines a channel's instructions take at its top.
const PURPOSE_LINES: usize = 2;

/// What the open channel is for (spec §6.1), under its name: its
/// instructions on two lines at most, cut with `…` if they're longer.
fn purpose_of(app: &App, t: &Theme, width: usize) -> Vec<Row> {
    let Some(about) = app
        .about
        .get(&app.current)
        .and_then(|c| c.instructions.as_deref())
    else {
        return Vec::new();
    };
    let mut lines = wrap(&clean(about), width.max(10));
    if lines.len() > PURPOSE_LINES {
        lines.truncate(PURPOSE_LINES);
        if let Some(last) = lines.last_mut() {
            // A character too many, so the cut shows.
            *last = tail_cut(&format!("{last}  "), wide(last));
        }
    }
    lines
        .into_iter()
        .map(|line| Row::text(0, line, t.text))
        .collect()
}

/// How much a confirm line says beyond each bot's id and its mark when
/// it isn't in the channel. What gives way as the room shrinks, in order:
/// why the mark matters, then each bot's model, then the keys.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Detail {
    Full,
    NoWhy,
    NoModels,
    IdsOnly,
}

impl Detail {
    /// From the most to the least; the first that fits is shown.
    const ORDER: [Self; 4] = [Self::Full, Self::NoWhy, Self::NoModels, Self::IdsOnly];

    /// Says why being outside the channel matters: it reads only your message.
    fn why(self) -> bool {
        self == Self::Full
    }

    fn models(self) -> bool {
        matches!(self, Self::Full | Self::NoWhy)
    }

    /// Shows the keys that act on the line.
    fn keys(self) -> bool {
        self != Self::IdsOnly
    }
}

/// The runs a message with @mentions would start, to confirm. A bot that
/// isn't in the open channel is marked: it reads only your message. The
/// line drops detail to fit `width` columns (see [`Detail::ORDER`]); only
/// when even ids and marks don't fit is it cut, ending with `…`.
fn confirm_line(app: &App, t: &Theme, width: usize) -> Option<Line<'static>> {
    let here = app.members_here();
    let outside = |bot: &str| here.as_ref().is_some_and(|m| !m.iter().any(|b| b == bot));
    let place = match app.current.strip_prefix('@') {
        Some(bot) => format!("your chat with {}", clean(bot)),
        None => format!("#{}", clean(&app.current)),
    };
    let runs = app.composer.runs()?;
    let who = |d: Detail| -> String {
        let named: Vec<String> = runs
            .iter()
            .map(|r| {
                let mut notes: Vec<String> = Vec::new();
                if d.models() {
                    notes.extend(r.model.iter().cloned());
                }
                if outside(&r.bot) {
                    notes.push(if d.why() {
                        format!("not in {place}: reads only your message")
                    } else {
                        format!("not in {place}")
                    });
                }
                match notes.as_slice() {
                    [] => r.bot.clone(),
                    _ => format!("{} ({})", r.bot, notes.join("; ")),
                }
            })
            .collect();
        named.join(", ")
    };
    let keys = [
        Span::styled(" · ", t.muted),
        Span::styled("⏎", t.strong),
        Span::styled(" start · ", t.muted),
        Span::styled("esc", t.strong),
        Span::styled(" edit", t.muted),
    ];
    let starts = Span::styled("starts ", t.muted);
    let keys_wide: usize = keys.iter().map(|s| wide(&s.content)).sum();
    let room = |d: Detail| {
        let keys = if d.keys() { keys_wide } else { 0 };
        width.saturating_sub(wide(&starts.content) + keys)
    };
    let fits = Detail::ORDER
        .into_iter()
        .map(|d| (d, who(d)))
        .find(|(d, text)| wide(text) <= room(*d));
    let (detail, text) = fits.unwrap_or_else(|| {
        let least = Detail::IdsOnly;
        (least, tail_cut(&who(least), room(least)))
    });
    let mut spans = vec![starts, Span::styled(text, t.accent)];
    if detail.keys() {
        spans.extend(keys);
    }
    Some(Line::from(spans))
}

/// The composer: what you're writing, or what you could write.
fn compose(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let typing = app.focus == Focus::Typing;
    let room = usize::from(area.width).saturating_sub(3);
    let typed = tail(&one_line(app.composer.text()), room);
    let shown = if !app.composer.is_empty() {
        Span::styled(typed.clone(), t.text)
    } else if let Some(form) = app.launch_form() {
        Span::styled(tail_cut(first_launch::placeholder(form), room), t.muted)
    } else if let Some(ask) = app.card() {
        let whose = clean(&ask.requested_by);
        let text = format!("Answer {whose}'s request above · esc to answer later");
        Span::styled(tail_cut(&text, room), t.muted)
    } else {
        let text = "Ask for something · @ a bot · / commands · ! shell";
        Span::styled(tail_cut(text, room), t.muted)
    };
    let prompt = Span::styled("› ", if typing { t.accent } else { t.muted });
    frame.render_widget(Line::from(vec![prompt, shown]), area);
    let form = app.card().is_some() || app.launch_form().is_some();
    let writing = typing && (!form || app.composer_mode() != ComposerMode::Empty);
    if writing {
        let x = area.x + 2 + u16::try_from(wide(&typed)).unwrap_or(u16::MAX);
        frame.set_cursor_position((x.min(area.right().saturating_sub(1)), area.y));
    }
}

/// Every message of the open channel as rows of text `width` wide, after
/// the columns marks hang in.
fn message_rows(app: &App, t: &Theme, width: u16) -> Vec<Row> {
    let entries = app.entries();
    if entries.is_empty() && app.streams_here().next().is_none() {
        let empty = "Nothing here yet. Write a message; @bot asks a bot.";
        return wrap(empty, usize::from(width).max(10))
            .into_iter()
            .map(|line| Row::text(HANG, line, t.muted))
            .collect();
    }
    let page = Page {
        app,
        t,
        width: usize::from(width).max(10),
    };
    let mut rows = Vec::new();
    // Notices are one line each and stand together; messages stand apart.
    let mut after_notice = false;
    for (i, e) in entries.iter().enumerate() {
        let notice = matches!(e.kind, Author::Forge | Author::Local);
        let block = match e.kind {
            Author::Forge | Author::Local => page.notice(i, e),
            Author::You => page.yours(e),
            Author::Shell => page.shell(e),
            Author::Bot => page.reply(i, e),
        };
        if block.is_empty() {
            continue;
        }
        let together = notice && after_notice;
        if !rows.is_empty() && !together {
            rows.push(Row::blank());
        }
        after_notice = notice;
        rows.extend(block);
    }
    for s in app.streams_here() {
        if !rows.is_empty() {
            rows.push(Row::blank());
        }
        rows.extend(page.stream(s));
    }
    rows
}

/// What the messages are laid out on.
struct Page<'a> {
    app: &'a App,
    t: &'a Theme,
    /// Columns for text, right of the marks.
    width: usize,
}

impl Page<'_> {
    /// What a message says, each card it names that the board has drawn
    /// as a link (spec §6.2).
    fn body(&self, text: &str, rows: &mut Vec<Row>) {
        // Cards are named by the message as written: where the wrap cuts
        // a long word or parts `run` from its number, no card appears.
        let named = cards::named(text);
        let mut at = 0;
        for line in wrap(text, self.width) {
            // A line is a stretch of the message, after the space or
            // line end the wrap dropped.
            let start = text[at..]
                .find(line.as_str())
                .map_or(at, |found| at + found);
            at = start + line.len();
            let mut spans = Vec::new();
            let mut done = 0;
            for (range, number) in &named {
                let inside = start <= range.start && range.end <= at;
                if !inside || self.app.board.card(*number).is_none() {
                    continue;
                }
                let (from, to) = (range.start - start, range.end - start);
                spans.push(Span::styled(line[done..from].to_string(), self.t.text));
                spans.push(Span::styled(line[from..to].to_string(), link(self.t)));
                done = to;
            }
            spans.push(Span::styled(line[done..].to_string(), self.t.text));
            rows.push(Row::new(HANG, spans));
        }
    }

    /// Forge's own notice: one compact muted line (mockup `Main`).
    fn notice(&self, index: usize, e: &Entry) -> Vec<Row> {
        let Some(text) = self.app.notice(index) else {
            return Vec::new();
        };
        let line = format!("forge {} · {text}", clock(e.ts_ms));
        wrap(&line, self.width)
            .into_iter()
            .map(|l| Row::text(HANG, l, self.t.muted))
            .collect()
    }

    /// Your message: `you` in the accent and nothing beside it, on the
    /// edge bots' names are on.
    fn yours(&self, e: &Entry) -> Vec<Row> {
        let mut head = vec![
            Span::styled("you", self.t.accent.add_modifier(Modifier::BOLD)),
            Span::styled(format!(" {}", clock(e.ts_ms)), self.t.muted),
        ];
        if e.hidden {
            head.push(Span::styled(
                " · hidden from bots · /share shows it",
                self.t.muted,
            ));
        }
        let mut rows = vec![Row::new(HANG, head)];
        self.body(&e.text, &mut rows);
        rows
    }

    /// A command you ran with `!` (spec §6.5): the command and what it
    /// printed in a block, then how it ended and who can see it.
    fn shell(&self, e: &Entry) -> Vec<Row> {
        let t = self.t;
        let head = vec![
            Span::styled("you", t.accent.add_modifier(Modifier::BOLD)),
            Span::styled(format!(" {} · ! shell", clock(e.ts_ms)), t.muted),
        ];
        let mut rows = vec![Row::new(HANG, head)];
        let (output, ending) = match e.text.rsplit_once('\n') {
            Some((output, last)) if last.starts_with('[') && last.ends_with(']') => {
                (output, last.trim_matches(['[', ']']))
            }
            _ => (e.text.as_str(), ""),
        };
        let block = u16::try_from(self.width).unwrap_or(u16::MAX);
        for line in wrap(output, self.width.saturating_sub(4)) {
            let style = if line.starts_with("$ ") {
                t.strong
            } else {
                t.text
            };
            rows.push(Row::text(HANG + 2, line, style).fill(HANG, block, t.panel));
        }
        let mut foot = vec![ending.replace("exit code", "exit")];
        if e.hidden {
            foot.push("hidden from bots · /share shows it".into());
        }
        foot.retain(|part| !part.is_empty());
        if !foot.is_empty() {
            rows.push(Row::text(HANG, foot.join(" · "), t.muted));
        }
        rows
    }

    /// A bot's message: its spark and its name, when and in which run,
    /// what it wrote, then what it did with its tools.
    fn reply(&self, index: usize, e: &Entry) -> Vec<Row> {
        let t = self.t;
        let run = e.run_id.as_deref();
        let mut head = vec![
            avatar::mark(self.app, t, &e.author),
            Span::raw(" "),
            Span::styled(e.author.clone(), self.name(&e.author)),
            Span::styled(format!(" {}", clock(e.ts_ms)), t.muted),
        ];
        if let Some(n) = run.and_then(|id| self.app.run_number(id)) {
            head.push(Span::styled(format!(" · run #{n}"), t.muted));
        }
        let mut rows = vec![Row::new(0, head)];
        self.body(&e.text, &mut rows);
        if let Some(run) = run {
            let (from, until) = span_of(self.app.entries(), index, run);
            for call in self.app.activity.between(run, from, until) {
                let room = self.width.saturating_sub(VERB);
                let mut spans = vec![
                    Span::styled(format!("{:<VERB$}", call.verb), t.muted),
                    Span::styled(tail_cut(&call.target, room.saturating_sub(9)), t.text),
                ];
                if call.status == StepStatus::Failed {
                    spans.push(Span::styled(" · failed", t.bad));
                }
                rows.push(Row::new(HANG, spans));
            }
        }
        rows
    }

    /// A reply being written: its bot's spark spins, as in the sidebar.
    fn stream(&self, s: &Stream) -> Vec<Row> {
        let head = vec![
            avatar::mark_writing(self.app, self.t, &s.bot),
            Span::raw(" "),
            Span::styled(s.bot.clone(), self.name(&s.bot)),
            Span::styled("  ● writing", self.t.good),
            Span::styled(format!(" · run #{}", s.run), self.t.muted),
        ];
        let mut rows = vec![Row::new(0, head)];
        self.body(&format!("{}▍", s.text()), &mut rows);
        rows
    }

    /// A bot's name: bold, in the bot's hue.
    fn name(&self, bot: &str) -> Style {
        avatar::hue(self.app, self.t, bot).add_modifier(Modifier::BOLD)
    }
}

/// The time from a bot's message at `index` to its run's next message
/// here: what the run did in between belongs under this one. The run's
/// first message also takes what it did before writing anything.
fn span_of(entries: &[Entry], index: usize, run: &str) -> (i64, Option<i64>) {
    let same = |e: &&Entry| e.kind == Author::Bot && e.run_id.as_deref() == Some(run);
    let first = !entries[..index].iter().any(|e| same(&e));
    let from = if first {
        i64::MIN
    } else {
        entries[index].ts_ms
    };
    let until = entries[index + 1..].iter().find(same).map(|e| e.ts_ms);
    (from, until)
}

#[cfg(test)]
mod tests {
    use crate::tui::app::tests::{delta, message, posted};
    use crate::tui::theme::Theme;
    use crate::tui::view::avatar;
    use crate::tui::view::tests::{app, buffer, screen};
    use ratatui::buffer::Buffer;
    use ratatui::style::Color;

    /// The foreground of the first cell of `needle` on screen.
    fn color_of(text: &str, painted: &Buffer, needle: &str) -> Color {
        let (y, row) = text
            .lines()
            .enumerate()
            .find(|(_, row)| row.contains(needle))
            .unwrap_or_else(|| panic!("no {needle:?} in:\n{text}"));
        let x = row[..row.find(needle).unwrap()].chars().count();
        painted[(u16::try_from(x).unwrap(), u16::try_from(y).unwrap())].fg
    }

    #[test]
    fn yours_the_bots_and_forges_are_told_apart_at_a_glance() {
        let mut app = app();
        app.update(posted(
            1,
            &message(1, "all", "you", "you", "fix the build\nand the docs"),
        ));
        app.update(posted(2, &message(2, "all", "developer", "bot", "Done.")));
        app.update(posted(3, &message(3, "all", "qa", "bot", "Checked.")));
        app.update(posted(
            4,
            &message(4, "all", "forge", "forge", "run #1 ended"),
        ));
        let text = screen(&app, 120, 32);
        for row in ["│     you ", "│     fix the build", "│     and the docs"] {
            assert!(text.contains(row), "nothing beside {row:?}:\n{text}");
        }
        assert!(text.contains("│   ✢ developer "), "{text}");
        assert!(text.contains("│     Done."), "under its name: {text}");
        assert!(text.contains("│   ❋ qa "), "each bot its spark: {text}");
        assert!(text.contains("│     Checked."), "{text}");
        assert!(
            text.contains("│     forge "),
            "no mark for a notice: {text}"
        );

        let t = Theme::color();
        let painted = buffer(&app, &t, 120, 32);
        let hue = |id: &str| avatar::hue(&app, &t, id).fg.unwrap();
        assert_ne!(hue("developer"), hue("qa"), "each bot its hue");
        assert_eq!(color_of(&text, &painted, "you 0"), t.accent.fg.unwrap());
        assert_eq!(color_of(&text, &painted, "developer 0"), hue("developer"));
        assert_eq!(color_of(&text, &painted, "✢ developer"), hue("developer"));
        assert_eq!(color_of(&text, &painted, "qa 0"), hue("qa"));
        assert_eq!(color_of(&text, &painted, "forge 0"), t.muted.fg.unwrap());
    }

    #[test]
    fn the_reply_being_written_twinkles_and_stored_ones_stay_still() {
        let mut app = app();
        app.update(posted(
            1,
            &message(1, "all", "developer", "bot", "Earlier."),
        ));
        app.update(delta("On it"));
        assert!(app.animating());
        let first = screen(&app, 120, 32);
        app.update(crate::tui::app::Msg::Tick);
        app.update(crate::tui::app::Msg::Tick);
        let later = screen(&app, 120, 32);
        // A message's head, the line over its text.
        let head = |text: &str, needle: &str| -> String {
            let at = text.lines().position(|l| l.contains(needle)).unwrap();
            text.lines().nth(at - 1).unwrap().to_string()
        };
        assert_eq!(head(&first, "Earlier."), head(&later, "Earlier."));
        assert!(head(&first, "Earlier.").contains("✢ developer"), "{first}");
        assert_ne!(head(&first, "On it▍"), head(&later, "On it▍"));
        assert!(head(&later, "On it▍").contains("✻ developer"), "{later}");
    }

    /// Where `needle` is drawn: its first cell's column and row.
    fn cell_of(painted: &Buffer, needle: &str) -> (u16, u16) {
        let area = painted.area;
        for y in area.y..area.bottom() {
            let row: Vec<&str> = (area.x..area.right())
                .map(|x| painted[(x, y)].symbol())
                .collect();
            let cells: Vec<&str> = needle.split_inclusive(|_| true).collect();
            if let Some(x) = row.windows(cells.len()).position(|w| w == cells) {
                return (u16::try_from(x).unwrap(), y);
            }
        }
        panic!("{needle:?} isn't drawn");
    }

    #[test]
    fn a_card_named_in_a_message_is_a_link_that_a_click_opens() {
        use crate::tui::app::{Msg, Screen};
        use crate::tui::board::BoardMsg;
        use crate::tui::board::tests::board;
        use crate::tui::mouse::tests::at;
        use ratatui::crossterm::event::{MouseButton, MouseEventKind};
        use ratatui::style::Modifier;

        let mut app = app();
        app.update(Msg::Resized {
            width: 120,
            height: 32,
        });
        app.update(Msg::Board(BoardMsg::Loaded(board())));
        let said = "after #61 comes #777, see run #58";
        app.update(posted(1, &message(1, "all", "developer", "bot", said)));
        // A run's number that wraps away from its word, at 120 columns.
        let long = format!("{}run #61", "word ".repeat(15));
        app.update(posted(3, &message(3, "all", "developer", "bot", &long)));
        // A long word the wrap cuts right after `#61`.
        let cut = format!("{}-(#6199)", "x".repeat(76));
        app.update(posted(4, &message(4, "all", "developer", "bot", &cut)));
        // A number the board doesn't have, alone on its line.
        app.update(posted(2, &message(2, "all", "developer", "bot", "#4040")));
        let t = Theme::color();
        let painted = buffer(&app, &t, 120, 32);
        let (x, y) = cell_of(&painted, "#61 comes");
        for x in x..x + 3 {
            let cell = &painted[(x, y)];
            assert_eq!(cell.fg, t.accent.fg.unwrap());
            assert!(cell.modifier.contains(Modifier::UNDERLINED));
        }
        for plain in ["after", "#777", "#58"] {
            let (x, y) = cell_of(&painted, plain);
            assert_eq!(painted[(x, y)].fg, t.text.fg.unwrap(), "{plain}");
            assert!(!painted[(x, y)].modifier.contains(Modifier::UNDERLINED));
        }

        let wrapped = cell_of(&painted, "#61  ");
        assert_eq!(
            painted[(wrapped.0 - 1, wrapped.1)].symbol(),
            " ",
            "it starts a line"
        );
        assert!(!painted[wrapped].modifier.contains(Modifier::UNDERLINED));
        let down = MouseEventKind::Down(MouseButton::Left);
        let misses = [
            cell_of(&painted, "#777"),
            cell_of(&painted, "#58"),
            cell_of(&painted, "#4040"),
            cell_of(&painted, "-(#61"),
            wrapped,
            (x - 1, y),
        ];
        for (x, y) in misses.into_iter().chain([(x + 3, y), (x, y - 1)]) {
            assert!(app.mouse(at(down, x, y)).is_empty(), "{x},{y}");
            assert_eq!(app.screen, Screen::Chat, "{x},{y}");
        }
        let right = MouseEventKind::Down(MouseButton::Right);
        assert!(
            app.mouse(at(right, x, y)).is_empty(),
            "only the left button"
        );
        assert!(!app.mouse(at(down, x + 2, y)).is_empty());
        assert_eq!((app.screen, app.board.open), (Screen::Board, Some(61)));
    }

    /// The column the divider between the sidebar and the chat is drawn in.
    fn divider(text: &str) -> Option<usize> {
        text.lines().nth(1)?.chars().position(|c| c == '┬')
    }

    #[test]
    fn the_divider_is_drawn_where_you_dragged_it_and_lit_while_held() {
        use crate::tui::mouse::tests::at;
        use ratatui::crossterm::event::{MouseButton, MouseEventKind};
        let mut app = app();
        app.update(crate::tui::app::Msg::Resized {
            width: 120,
            height: 32,
        });
        assert_eq!(divider(&screen(&app, 120, 32)), Some(30));
        app.mouse(at(MouseEventKind::Down(MouseButton::Left), 30, 9));
        app.mouse(at(MouseEventKind::Drag(MouseButton::Left), 41, 9));
        let text = screen(&app, 120, 32);
        assert_eq!(divider(&text), Some(41), "{text}");
        let t = Theme::color();
        let held = buffer(&app, &t, 120, 32);
        assert_eq!(held[(41, 9)].fg, t.accent.fg.unwrap(), "lit while held");
        app.mouse(at(MouseEventKind::Up(MouseButton::Left), 41, 9));
        let let_go = buffer(&app, &t, 120, 32);
        assert_eq!(let_go[(41, 9)].fg, t.rule.fg.unwrap());
        assert_eq!(divider(&screen(&app, 80, 24)), Some(35), "less in less");
        assert_eq!(divider(&screen(&app, 60, 20)), None, "none when narrow");
    }

    #[test]
    fn every_size_from_60_by_20_to_250_by_70_keeps_its_parts_inside_the_screen() {
        let mut app = app();
        let long = "A sentence long enough to wrap at every width there is, twice over. ";
        app.update(posted(
            1,
            &message(1, "all", "developer", "bot", &long.repeat(6)),
        ));
        app.update(posted(2, &message(2, "all", "you", "you", "thanks")));
        for (width, height) in [(60, 20), (64, 20), (80, 24), (120, 40), (250, 70)] {
            let text = screen(&app, width, height);
            let rows: Vec<&str> = text.lines().collect();
            assert_eq!(rows.len(), usize::from(height));
            assert!(rows[0].contains("forge") && rows[0].contains("waiting"));
            assert!(text.contains("# all"), "{width}x{height}:\n{text}");
            assert!(text.contains("twice over."), "{width}x{height}:\n{text}");
            assert!(text.contains("thanks"), "{width}x{height}:\n{text}");
            assert!(text.contains("› Ask for something"), "{text}");
            assert!(
                rows.last().unwrap().contains("⏎ send"),
                "{width}x{height}: {text}"
            );
            let side = divider(&text);
            assert_eq!(side.is_some(), width >= 64, "{width}: {text}");
            // No message line is wider than the measure, however wide.
            let widest = rows
                .iter()
                .filter(|r| r.contains("sentence long enough"))
                .map(|r| r.chars().skip(side.unwrap_or(0)).count())
                .max()
                .unwrap();
            assert!(widest <= 110, "{width}: a line of {widest} columns");
        }
    }

    #[test]
    fn the_confirm_line_marks_a_bot_that_isnt_in_the_channel() {
        use crate::tui::app::Msg;
        use crate::tui::keys::tests::planned;
        use forge_proto::ChannelInfo;
        let mut app = app();
        let channel = |name: &str, members: &[&str]| ChannelInfo {
            name: name.into(),
            members: members.iter().map(ToString::to_string).collect(),
            default_bot: None,
            instructions: None,
        };
        app.update(Msg::Channels(vec![
            channel("all", &[]),
            channel("reviews", &["qa"]),
        ]));
        app.open("reviews");
        app.composer = "@developer look".into();
        app.composer.confirm(vec![planned("developer")]);
        let text = screen(&app, 140, 24);
        assert!(
            text.contains(
                "starts developer (sonnet; not in #reviews: reads only your message) \
                 · ⏎ start · esc edit"
            ),
            "{text}"
        );

        app.composer = "@developer @qa look".into();
        app.composer
            .confirm(vec![planned("developer"), planned("qa")]);
        let text = screen(&app, 140, 24);
        assert!(
            text.contains(
                "starts developer (sonnet; not in #reviews), qa (sonnet) · ⏎ start · esc edit"
            ),
            "the why gives way first: {text}"
        );

        app.open("all");
        app.composer = "@developer look".into();
        app.composer.confirm(vec![planned("developer")]);
        let text = screen(&app, 140, 24);
        assert!(
            text.contains("starts developer (sonnet) · ⏎ start"),
            "{text}"
        );
        assert!(!text.contains("not in"), "every bot is in #all: {text}");
    }

    #[test]
    fn at_80_by_24_the_confirm_line_names_every_bot_and_marks_the_outsider() {
        use crate::tui::app::Msg;
        use crate::tui::keys::tests::planned;
        use forge_proto::ChannelInfo;
        let mut app = app();
        app.update(Msg::Channels(vec![ChannelInfo {
            name: "reviews".into(),
            members: vec!["qa".into()],
            default_bot: None,
            instructions: None,
        }]));
        app.open("reviews");
        app.composer = "@developer @qa look".into();
        app.composer
            .confirm(vec![planned("developer"), planned("qa")]);
        let text = screen(&app, 80, 24);
        let line = text
            .lines()
            .find(|l| l.contains("starts developer"))
            .unwrap_or_else(|| panic!("no confirm line in\n{text}"));
        assert!(
            line.contains("starts developer (not in #reviews), qa"),
            "both ids and developer's mark show: {line}"
        );
        assert!(
            !line.contains("sonnet"),
            "the models give way before the ids: {line}"
        );
        assert!(!line.contains('…'), "nothing is cut: {line}");
    }

    #[test]
    fn a_channel_says_at_its_top_what_it_is_for_and_which_bots_are_in_it() {
        use crate::tui::app::Msg;
        use forge_proto::ChannelInfo;
        let mut app = app();
        let long = "Once a week every bot reports what it finished. ".repeat(8);
        let channel = |name: &str, about: Option<&str>| ChannelInfo {
            name: name.into(),
            members: vec!["developer".into(), "qa".into()],
            default_bot: Some("developer".into()),
            instructions: about.map(String::from),
        };
        app.update(Msg::Channels(vec![
            channel("all", None),
            channel("wins", Some("Three lines, no plans.\u{1b}[2J")),
            channel("long", Some(long.trim())),
        ]));
        let bare = screen(&app, 120, 24);
        assert!(
            bare.contains("# all   @ a bot to ask it, @all for every bot · with developer, qa"),
            "{bare}"
        );
        app.open("wins");
        let text = screen(&app, 120, 24);
        let rows: Vec<&str> = text.lines().collect();
        let title = rows.iter().position(|r| r.contains("# wins")).unwrap();
        assert!(
            rows[title + 1].contains("Three lines, no plans."),
            "under its name: {text}"
        );
        assert!(!text.contains('\u{1b}'), "cleaned: {text:?}");
        app.open("long");
        let text = screen(&app, 120, 24);
        let shown = text.lines().filter(|r| r.contains("it finished.")).count();
        assert_eq!(shown, 2, "two lines: {text}");
        assert!(
            text.lines()
                .any(|r| r.contains("Once a week") && r.trim_end().ends_with('…')),
            "and cut: {text}"
        );
    }
}
