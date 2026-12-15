//! The chat screen (spec §17.2, mockups `Main` and `QaChat`): the sidebar,
//! then the open channel: what it is, its messages with what bots did and
//! are writing, an ask in place, and the composer.

use super::Theme;
use super::ask::{Room, card};
use super::chrome::{branch, hrule, vrule};
use super::rows::{Row, paint, window};
use super::sidebar::{short_avatar, sidebar};
use super::text::{clock, tail, tail_cut, wrap};
use crate::replies::Stream;
use crate::tui::app::{App, Author, ComposerMode, Entry, Focus};
use forge::text::clean;
use forge_proto::StepStatus;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

/// Blank columns left and right of the channel.
const MARGIN: u16 = 3;
/// The column bots' avatars stand in, left of the messages.
const GUTTER: u16 = 7;
/// The column of what a tool did, after the tool's verb.
const VERB: usize = 9;

/// The sidebar's width in a terminal `width` wide: none when there's
/// hardly room for the messages.
fn sidebar_width(width: u16) -> u16 {
    match width {
        0..64 => 0,
        64..100 => 26,
        _ => 30,
    }
}

pub(super) fn chat(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let side = sidebar_width(area.width);
    let [side, rule, main] = Layout::horizontal([
        Constraint::Length(side),
        Constraint::Length(u16::from(side > 0)),
        Constraint::Min(20),
    ])
    .areas(area);
    if side.width > 0 {
        sidebar(frame, app, t, side);
        vrule(frame, t, rule);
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

/// The open channel in `main`; returns the line of the rule above the
/// composer, for the caller to draw across.
fn channel(frame: &mut Frame<'_>, app: &App, t: &Theme, main: Rect) -> Rect {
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
    let gutter = if inner.width >= 56 { GUTTER } else { 0 };
    let body = Rect {
        x: inner.x + gutter,
        width: inner.width - gutter,
        ..inner
    };
    let asked = app
        .card()
        .map(|a| card(app, a, t, body.width, room))
        .unwrap_or_default();
    let confirm = u16::from(app.composer.runs().is_some());
    let fixed = 2 + pad + confirm + 1 + pad + 1 + pad;
    // The card is never cut short for messages: they give way.
    let card_height = u16::try_from(asked.len())
        .unwrap_or(u16::MAX)
        .min(inner.height.saturating_sub(fixed));
    let [
        title,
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
    let rows = message_rows(app, t, body.width, gutter);
    let shown = window(&rows, usize::from(messages.height), app.scroll);
    paint(frame, messages, shown);
    paint(frame, in_body(card_area), &asked);
    if let Some(p) = app.palette() {
        let over_chat = Rect {
            height: messages.height + card_area.height,
            ..messages
        };
        super::palette::palette(frame, &p, t, over_chat);
    }
    if let Some(line) = confirm_line(app, t) {
        frame.render_widget(line, in_body(confirm_area));
    }
    compose(frame, app, t, composer);
    over
}

/// What the open channel is: its name, and where its messages go or what
/// the bot does.
fn title_of(app: &App, t: &Theme, width: usize) -> Line<'static> {
    let (name, about) = if let Some(id) = app.current.strip_prefix('@') {
        let bot = app.bots.iter().find(|b| b.id == id);
        let about = bot.map(|b| clean(&b.description)).unwrap_or_default();
        (id.to_string(), about)
    } else {
        let route = app.routes.get(&app.current);
        let about = route.map(|bot| format!("messages without @ go to {bot}"));
        (format!("# {}", app.current), about.unwrap_or_default())
    };
    let name = tail_cut(&name, width);
    let room = width.saturating_sub(name.width() + 3);
    let about = tail_cut(&about.replace('\n', " "), room);
    Line::from(vec![
        Span::styled(name, t.strong),
        Span::raw("   "),
        Span::styled(if room >= 12 { about } else { String::new() }, t.muted),
    ])
}

/// The runs a message with @mentions would start, to confirm.
fn confirm_line(app: &App, t: &Theme) -> Option<Line<'static>> {
    let who: Vec<String> = app
        .composer
        .runs()?
        .iter()
        .map(|r| match &r.model {
            Some(model) => format!("{} ({model})", r.bot),
            None => r.bot.clone(),
        })
        .collect();
    Some(Line::from(vec![
        Span::styled("starts ", t.muted),
        Span::styled(who.join(", "), t.accent),
        Span::styled(" · ", t.muted),
        Span::styled("⏎", t.strong),
        Span::styled(" start · ", t.muted),
        Span::styled("esc", t.strong),
        Span::styled(" edit", t.muted),
    ]))
}

/// The composer: what you're writing, or what you could write.
fn compose(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let typing = app.focus == Focus::Typing;
    let room = usize::from(area.width).saturating_sub(3);
    let typed = tail(app.composer.text(), room);
    let shown = if !app.composer.is_empty() {
        Span::styled(typed.clone(), t.text)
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
    let writing = typing && (app.card().is_none() || app.composer_mode() != ComposerMode::Empty);
    if writing {
        let x = area.x + 2 + u16::try_from(typed.width()).unwrap_or(u16::MAX);
        frame.set_cursor_position((x.min(area.right().saturating_sub(1)), area.y));
    }
}

/// Every message of the open channel as rows `width` wide after the gutter.
fn message_rows(app: &App, t: &Theme, width: u16, gutter: u16) -> Vec<Row> {
    let entries = app.entries();
    if entries.is_empty() && app.streams_here().next().is_none() {
        let empty = "Nothing here yet. Write a message; @bot asks a bot.";
        return wrap(empty, usize::from(width).max(10))
            .into_iter()
            .map(|line| Row::text(gutter, line, t.muted))
            .collect();
    }
    let page = Page {
        app,
        t,
        width: usize::from(width).max(10),
        gutter,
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
    /// Columns for text, right of the gutter.
    width: usize,
    gutter: u16,
}

impl Page<'_> {
    fn body(&self, text: &str, rows: &mut Vec<Row>) {
        let lines = wrap(text, self.width);
        rows.extend(
            lines
                .into_iter()
                .map(|l| Row::text(self.gutter, l, self.t.text)),
        );
    }

    /// Forge's own notice: one compact muted line (mockup `Main`).
    fn notice(&self, index: usize, e: &Entry) -> Vec<Row> {
        let Some(text) = self.app.notice(index) else {
            return Vec::new();
        };
        let line = format!("forge {} · {text}", clock(e.ts_ms));
        wrap(&line, self.width)
            .into_iter()
            .map(|l| Row::text(self.gutter, l, self.t.muted))
            .collect()
    }

    fn yours(&self, e: &Entry) -> Vec<Row> {
        let mut head = vec![
            Span::styled("you", self.t.strong),
            Span::styled(format!(" {}", clock(e.ts_ms)), self.t.muted),
        ];
        if e.hidden {
            head.push(Span::styled(" · hidden from bots · s shares", self.t.muted));
        }
        let mut rows = vec![Row::new(self.gutter, head)];
        self.body(&e.text, &mut rows);
        rows
    }

    /// A command you ran with `!` (spec §6.5): the command and what it
    /// printed in a block, then how it ended and who can see it.
    fn shell(&self, e: &Entry) -> Vec<Row> {
        let t = self.t;
        let head = vec![
            Span::styled("you", t.strong),
            Span::styled(format!(" {} · ! shell", clock(e.ts_ms)), t.muted),
        ];
        let mut rows = vec![Row::new(self.gutter, head)];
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
            rows.push(Row::text(self.gutter + 2, line, style).fill(self.gutter, block, t.panel));
        }
        let mut foot = vec![ending.replace("exit code", "exit")];
        if e.hidden {
            foot.push("hidden from bots · s shares".into());
        }
        foot.retain(|part| !part.is_empty());
        if !foot.is_empty() {
            rows.push(Row::text(self.gutter, foot.join(" · "), t.muted));
        }
        rows
    }

    /// A bot's message: its avatar in the gutter, its name, when and in
    /// which run, what it wrote, then what it did with its tools.
    fn reply(&self, index: usize, e: &Entry) -> Vec<Row> {
        let t = self.t;
        let run = e.run_id.as_deref();
        let mut head = vec![
            Span::styled(e.author.clone(), t.strong),
            Span::styled(format!(" {}", clock(e.ts_ms)), t.muted),
        ];
        if let Some(n) = run.and_then(|id| self.app.run_number(id)) {
            head.push(Span::styled(format!(" · run #{n}"), t.muted));
        }
        let mut rows = vec![Row::new(self.gutter, head)];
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
                rows.push(Row::new(self.gutter, spans));
            }
        }
        self.with_avatar(&e.author, rows)
    }

    /// A reply being written.
    fn stream(&self, s: &Stream) -> Vec<Row> {
        let head = vec![
            Span::styled(s.bot.clone(), self.t.strong),
            Span::styled("  ● writing", self.t.good),
            Span::styled(format!(" · run #{}", s.run), self.t.muted),
        ];
        let mut rows = vec![Row::new(self.gutter, head)];
        self.body(&format!("{}▍", s.text()), &mut rows);
        self.with_avatar(&s.bot, rows)
    }

    /// `rows` with the bot's three-line avatar in the gutter beside them
    /// (spec §17.4), where there is a gutter.
    fn with_avatar(&self, bot: &str, mut rows: Vec<Row>) -> Vec<Row> {
        if self.gutter < GUTTER {
            return rows;
        }
        let face = self
            .app
            .bots
            .iter()
            .find(|b| b.id == bot)
            .map_or_else(|| "·".to_string(), |b| short_avatar(&b.avatar));
        let avatar = [
            "╭───╮".to_string(),
            format!("│{face:^3}│"),
            "╰───╯".to_string(),
        ];
        rows.resize_with(rows.len().max(avatar.len()), Row::blank);
        for (row, part) in rows.iter_mut().zip(avatar) {
            let width = part.width();
            let rest = usize::from(self.gutter).saturating_sub(width);
            let mut spans = vec![
                Span::styled(part, self.t.muted),
                Span::raw(" ".repeat(rest)),
            ];
            // The row's own indent was the gutter; the avatar takes its place.
            spans.extend(row.line.spans.drain(..).skip(1));
            row.line = Line::from(spans);
        }
        rows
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
