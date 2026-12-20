//! The chat screen (spec §17.2, mockups `Main` and `QaChat`): the sidebar,
//! then the open channel: what it is, its messages with what bots did and
//! are writing, an ask in place, and the composer. With the chat's details
//! off (spec §17.1) a message's run number and its calls fold away, and a
//! `!` command's long output folds to its end.

mod confirm;
mod flow;
mod shell;
mod steps;
mod words;

use super::Theme;
use super::ask::{Room, card};
use super::avatar;
use super::chrome::{branch, hrule, vrule};
use super::first_launch;
use super::install;
use super::rows::{Row, paint};
use super::sidebar::sidebar;
use super::text::{clock, tail, tail_cut, wrap};
use crate::replies::Stream;
use crate::tui::app::{App, ComposerMode, Focus, Screen};
use crate::tui::cards;
use crate::tui::markup::Reply;
use crate::tui::messages::{Author, Entry, Older, Place, Spot};
use crate::tui::panes::sidebar_width;
use flow::Flow;
pub(in crate::tui) use flow::Scrolled;
use forge::columns::wide;
use forge::text::{clean, one_line};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use words::Words;

/// Blank columns left and right of the channel.
const MARGIN: u16 = 3;
/// The columns a mark hangs in, left of the text: a bot's spark before its
/// name, as `#` before a channel's and `›` before what you write. Every
/// line of text starts on the one edge after it.
const HANG: u16 = 2;
/// The widest a line of a message gets, so it reads in one sweep on a wide
/// terminal.
const MEASURE: u16 = 100;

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
    let flow = message_rows(app, &t, parts.body.width);
    let (part, shown) = flow.shown(&app.place, messages);
    let line = &shown.get(usize::from(row.checked_sub(part.y)?))?.line;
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

/// The open channel's rows in a chat screen whose body is `area`, and how
/// many of them show.
fn flow_in(app: &App, area: Rect) -> (Flow, usize) {
    let t = Theme::plain();
    let [_, _, main] = panes(app, area);
    let parts = Parts::of(app, &t, main);
    let flow = message_rows(app, &t, parts.body.width);
    (flow, usize::from(parts.messages.height))
}

/// Where scrolling `by` rows ends up in a chat screen whose body is `area`.
pub(in crate::tui) fn scrolled(app: &App, area: Rect, by: isize) -> Scrolled {
    let (flow, height) = flow_in(app, area);
    flow.scrolled(&app.place, height, by)
}

/// The chat's place without blank rows above its first one, if it has any.
pub(in crate::tui) fn without_blanks(app: &App, area: Rect) -> Option<Place> {
    let (flow, height) = flow_in(app, area);
    flow.without_blanks(&app.place, height)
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
                .map(|a| card(app, a, t, inner.width, room, most))
                .unwrap_or_default(),
        };
        // The card is never cut short for messages: they give way, and so
        // do the blank rows above and below it.
        let card_height = u16::try_from(asked.len()).unwrap_or(u16::MAX);
        let spare = match card_height {
            0 => 0,
            _ => u16::try_from(most - asked.len().min(most)).unwrap_or(u16::MAX),
        };
        let above = spare.min(1);
        let below = pad.min(spare - above);
        // A form's text stands on the messages' edge; an ask's does inside
        // its panel.
        let form = app.install_form().is_some() || app.launch_form().is_some();
        let column = if form { body } else { inner };
        let [
            title,
            purpose_area,
            _,
            messages,
            _,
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
            Constraint::Length(above),
            Constraint::Length(card_height),
            Constraint::Length(below),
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
            card_area: Rect {
                x: column.x,
                width: column.width,
                ..card_area
            },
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
    let title_line = Rect {
        y: title.bottom().saturating_sub(1),
        height: 1,
        ..title
    };
    frame.render_widget(title_of(app, t, usize::from(inner.width)), title_line);
    paint(frame, purpose_area, &purpose);
    let flow = message_rows(app, t, body.width);
    let (part, shown) = flow.shown(&app.place, messages);
    paint(frame, part, shown);
    paint(frame, card_area, &asked);
    if let Some(list) = app.completion() {
        // The panel reaches two columns past the text on each side, so
        // what it lists stands on the messages' own edges.
        let over_chat = Rect {
            x: messages.x.saturating_sub(2),
            width: (messages.width + 4).min(main.right() - messages.x.saturating_sub(2)),
            height: card_area.bottom() - messages.y,
            ..messages
        };
        super::palette::palette(frame, app, &list, t, over_chat);
    }
    let confirm_area = Rect {
        x: body.x,
        width: body.width,
        ..confirm_area
    };
    if let Some(line) = confirm::line(app, t, usize::from(confirm_area.width)) {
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
fn message_rows(app: &App, t: &Theme, width: u16) -> Flow {
    let entries = app.entries();
    let width = usize::from(width).max(10);
    if entries.is_empty() && app.streams_here().next().is_none() {
        let empty = "Nothing here yet. Write a message; @bot asks a bot.";
        let lines = wrap(empty, width).into_iter();
        return Flow::of(lines.map(|l| Row::text(HANG, l, t.muted)).collect());
    }
    let page = Page { app, t, width };
    let mut flow = Flow::new(app.older(), t, width);
    // Notices are one line each and stand together; messages stand apart.
    let mut after_notice = false;
    for (i, e) in entries.iter().enumerate() {
        let notice = matches!(e.kind, Author::Forge | Author::Local);
        let block = match e.kind {
            Author::Forge | Author::Local => page.notice(i, e),
            Author::You => page.yours(e),
            Author::Shell => shell::block(e, t, page.width, app.details.level(Screen::Chat)),
            Author::Bot => page.reply(i, e),
        };
        if !block.is_empty() {
            let together = notice && after_notice;
            if !flow.is_empty() && !together {
                flow.gap();
            }
            after_notice = notice;
        }
        flow.push(e.spot(), block);
    }
    for s in app.streams_here() {
        if !flow.is_empty() {
            flow.gap();
        }
        flow.push(Some(Spot::Reply(s.reply.clone())), page.stream(s));
    }
    flow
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
    fn words<'a>(&'a self, text: &'a str) -> Words<'a> {
        // Cards are named by the message as written: where the wrap cuts
        // a long word or parts `run` from its number, no card appears.
        let links = cards::named(text)
            .into_iter()
            .filter(|(_, number)| self.app.board.card(*number).is_some())
            .map(|(at, _)| at)
            .collect();
        Words {
            text,
            links,
            t: self.t,
            width: self.width,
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
        rows.extend(self.words(&e.text).yours());
        rows
    }

    /// A bot's message: its spark and its name, when and in which run,
    /// what it wrote, then, a blank row below, what it did with its tools.
    fn reply(&self, index: usize, e: &Entry) -> Vec<Row> {
        let t = self.t;
        let run = e.run_id.as_deref();
        let mut head = vec![
            avatar::mark(self.app, t, &e.author),
            Span::raw(" "),
            Span::styled(e.author.clone(), self.name(&e.author)),
            Span::styled(format!(" {}", clock(e.ts_ms)), t.muted),
        ];
        let number = run.and_then(|id| self.app.run_number(id));
        if let Some(n) = number.filter(|_| self.details()) {
            head.push(Span::styled(format!(" · run #{n}"), t.muted));
        }
        let mut rows = vec![Row::new(0, head)];
        let says = !e.text.trim().is_empty();
        if says {
            rows.extend(self.words(&e.text).bots(Reply::Whole));
        }
        if let Some(run) = run {
            let (from, until) = span_of(self.app, index, run);
            let calls: Vec<_> = self.app.activity.between(run, from, until).collect();
            if says && !calls.is_empty() {
                rows.push(Row::blank());
            }
            if self.details() {
                rows.extend(steps::each(&calls, t, self.width));
            } else {
                rows.extend(steps::folded(&calls, t));
            }
        }
        rows
    }

    /// A reply being written: its bot's spark spins, as in the sidebar.
    fn stream(&self, s: &Stream) -> Vec<Row> {
        let mut head = vec![
            avatar::mark_writing(self.app, self.t, &s.bot),
            Span::raw(" "),
            Span::styled(s.bot.clone(), self.name(&s.bot)),
            Span::styled("  ● writing", self.t.good),
        ];
        if self.details() {
            head.push(Span::styled(format!(" · run #{}", s.run), self.t.muted));
        }
        let mut rows = vec![Row::new(0, head)];
        rows.extend(self.words(s.text()).bots(Reply::Writing));
        rows
    }

    /// Whether the chat shows its details: each call and run numbers.
    fn details(&self) -> bool {
        self.app.details.shows(Screen::Chat)
    }

    /// A bot's name: bold, in the bot's hue.
    fn name(&self, bot: &str) -> Style {
        avatar::hue(self.app, self.t, bot).add_modifier(Modifier::BOLD)
    }
}

/// The time from a bot's message at `index` to its run's next message
/// here: what the run did in between belongs under this one. The run's
/// first message also takes what it did before writing anything; with older
/// messages not loaded, only its number tells that it's the first, so the
/// message keeps its rows when they come.
fn span_of(app: &App, index: usize, run: &str) -> (i64, Option<i64>) {
    let entries = app.entries();
    let same = |e: &&Entry| e.kind == Author::Bot && e.run_id.as_deref() == Some(run);
    let all_here = *app.older() == Older::None || entries[index].reply == Some(0);
    let first = all_here && !entries[..index].iter().any(|e| same(&e));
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
        assert!(text.contains("│   │ Done."), "under its name: {text}");
        assert!(text.contains("│   ❋ qa "), "each bot its spark: {text}");
        assert!(text.contains("│   │ Checked."), "{text}");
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

    /// An ask's card, however tall it is for its room, is drawn whole, and
    /// so are the parts around it.
    #[test]
    fn a_card_as_tall_as_its_room_loses_no_row() {
        use super::{Parts, Rect};
        use crate::tui::keys::asks::tests::{ask, show};
        let t = Theme::plain();
        let mut filled = 0;
        for height in [20, 29, 30, 46] {
            for lines in 1..60 {
                let mut app = app();
                let command = "cargo-test-all ".repeat(lines * 4);
                show(&mut app, vec![ask(7, "all", &command, &["cargo test"])]);
                let parts = Parts::of(&app, &t, Rect::new(0, 0, 80, height));
                let at = format!("{lines} lines in {height} rows");
                assert!(parts.asked.len() <= parts.room, "{at}");
                filled += usize::from(parts.asked.len() == parts.room);
                assert_eq!(
                    usize::from(parts.card_area.height),
                    parts.asked.len(),
                    "{at}"
                );
                let pad = u16::from(height >= 30);
                assert_eq!(parts.title.height, 1 + pad, "{at}");
                assert_eq!(parts.over.height, 1, "{at}");
                assert_eq!(parts.composer.height, 1, "{at}");
                assert_eq!(parts.composer.bottom() + pad, height, "{at}");
                assert_eq!(parts.composer.y, parts.over.bottom() + pad, "{at}");
                assert_eq!(parts.messages.y, parts.title.bottom() + 1, "{at}");
                // Only the blank rows around the card give way to it.
                let spare = u16::try_from(parts.room - parts.asked.len()).unwrap();
                let above = spare.min(1);
                assert_eq!(parts.card_area.y, parts.messages.bottom() + above, "{at}");
                let below = parts.over.y - parts.card_area.bottom();
                assert_eq!(below, pad.min(spare - above), "{at}");
            }
        }
        assert!(filled > 0, "no card was as tall as its room");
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
