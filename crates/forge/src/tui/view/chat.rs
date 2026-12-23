//! The chat screen (spec §17.2, mockups `Main` and `QaChat`): the sidebar,
//! then the open channel: what it is, its messages with what bots did and
//! are writing, an ask in place, and the composer. With the chat's details
//! off (spec §17.1) a message's run number and its calls fold away, and a
//! `!` command's long output folds to its end.

mod compose;
mod confirm;
mod flow;
mod laid;
mod message;
mod shell;
mod steps;

use super::ask::{Room, Start, card_in_chat};
use super::chrome::{branch, hrule};
use super::field::{At, Shown};
use super::first_launch;
use super::install;
use super::rows::{Row, paint_targets};
use super::sidebar::sidebar;
use super::text::{tail_cut, wrap};
use super::words::{HANG, link};
use super::{MARGIN, Theme, inside};
use crate::tui::app::App;
use crate::tui::mentions::{Stands, mention};
use crate::tui::messages::{Place, Spot};
use crate::tui::panes::sidebar_width;
use crate::tui::spots::{Pane, Target};
use flow::Flow;
pub(in crate::tui) use flow::Scrolled;
use forge::columns::wide;
use forge::text::clean;
pub(in crate::tui) use laid::Laid;
use message::message_rows;
pub(super) use message::written;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};

/// The widest a line of a message gets, so it reads in one sweep on a wide
/// terminal.
pub(super) const MEASURE: u16 = 100;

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

/// The theme the chat is drawn in. Where a key or the wheel takes the chat
/// is read from its layout in the same one, though no color decides it:
/// the rows kept of each message for the frames serve that too, and no
/// message is laid out a second time to be counted.
fn theme(app: &App) -> Theme {
    Theme::shown(app.settings.colored())
}

/// The open channel's rows in a chat screen whose body is `area`, and how
/// many of them show.
fn flow_in(app: &App, area: Rect) -> (Flow, usize) {
    let t = theme(app);
    let [_, _, main] = panes(app, area);
    let parts = Parts::of(app, &t, main);
    let flow = message_rows(app, &t, parts.body.width);
    (flow, usize::from(parts.messages.height))
}

/// Where scrolling `by` rows ends up in a chat screen whose body is `area`.
pub(in crate::tui) fn scrolled(app: &App, area: Rect, by: isize) -> Scrolled {
    let (flow, height) = flow_in(app, area);
    flow.scrolled(app.chat_place(), height, by)
}

/// The chat's place now, by the message on top even at the newest, so that
/// it stays there while more comes.
pub(in crate::tui) fn held(app: &App, area: Rect) -> Place {
    let (flow, height) = flow_in(app, area);
    flow.held(app.chat_place(), height)
}

/// The place with `spot`'s message at the top of the chat, or the place now
/// if it isn't in it.
pub(in crate::tui) fn place_of(app: &App, area: Rect, spot: &Spot) -> Place {
    let (flow, height) = flow_in(app, area);
    let place = flow.place_at(spot, height);
    place.unwrap_or_else(|| app.place.clone())
}

/// The place with the first row of what's loaded at the top of the chat.
pub(in crate::tui) fn first_place(app: &App, area: Rect) -> Place {
    let (flow, height) = flow_in(app, area);
    flow.first(height)
}

/// Whether the chat has more rows than it shows.
pub(in crate::tui) fn scrolls(app: &App, area: Rect) -> bool {
    let (flow, height) = flow_in(app, area);
    flow.scrolls(height)
}

/// Whether the first row of message `id` is in view in a chat screen whose
/// body is `area`.
pub(in crate::tui) fn message_starts_in_view(app: &App, area: Rect, id: &str) -> bool {
    let [_, _, main] = panes(app, area);
    start_of(app, &theme(app), main, id) == Start::InView
}

/// Where the first row of message `id` is in the open channel in `main`.
/// It's decided with the longer of its card's two notes. The shorter one
/// only makes the messages' pane taller, so what's in view stays in view.
fn start_of(app: &App, t: &Theme, main: Rect, id: &str) -> Start {
    let log = app.logs.get(&app.current);
    let Some(spot) = log.and_then(|log| log.spot_of(id)) else {
        return Start::OutOfView;
    };
    let parts = Parts::with_note(app, t, main, Start::OutOfView);
    let flow = message_rows(app, t, parts.body.width);
    let height = usize::from(parts.messages.height);
    if flow.starts_in_view(&spot, app.chat_place(), height) {
        Start::InView
    } else {
        Start::OutOfView
    }
}

/// The chat's place without blank rows above its first one, if it has any.
pub(in crate::tui) fn without_blanks(app: &App, area: Rect) -> Option<Place> {
    let (flow, height) = flow_in(app, area);
    flow.without_blanks(app.chat_place(), height)
}

/// `/install`'s form in a chat screen whose body is `area`: all its rows,
/// and how many there's room for.
pub(in crate::tui) fn install_window(app: &App, area: Rect) -> (usize, usize) {
    let Some(form) = app.install_form() else {
        return (0, 0);
    };
    let [_, _, main] = panes(app, area);
    let parts = Parts::of(app, &theme(app), main);
    (install::count(form, parts.body.width), parts.room)
}

/// The columns your text has in the composer of a chat screen whose body
/// is `area`.
pub(in crate::tui) fn composer_width(app: &App, area: Rect) -> usize {
    let [_, _, main] = panes(app, area);
    compose::columns(inside(main).width)
}

pub(super) fn chat(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let [side, rule, main] = panes(app, area);
    if side.width > 0 {
        sidebar(frame, app, t, [side, rule]);
    }
    let Channel { over, more_below } = channel(frame, app, t, main);
    // The composer's field marks it. Without color a rule above it does,
    // from the sidebar's to the edge.
    let across = Rect {
        x: rule.x,
        width: area.right() - rule.x,
        ..over
    };
    if !compose::is_field(t) {
        if side.width > 0 {
            branch(frame, t, across);
        } else {
            hrule(frame, t, across);
        }
    }
    // Held still to select text in, the chat goes on after by itself.
    if more_below && !app.chat_is_held() {
        newer(frame, app, t, over);
    }
}

/// On the row above the composer, that there's more below what you read,
/// and the key that goes there.
fn newer(frame: &mut Frame<'_>, app: &App, t: &Theme, over: Rect) {
    let key = if app.end_is_newest() { "end" } else { "pgdn" };
    let words = Line::from(vec![
        Span::styled(" ↓ newer messages ", t.accent),
        Span::styled(format!("{key} "), t.muted),
    ]);
    let width = u16::try_from(words.width()).unwrap_or(u16::MAX);
    let at = Rect {
        x: over.right().saturating_sub(MARGIN + width).max(over.x),
        width,
        height: 1,
        ..over
    }
    .intersection(over);
    frame.render_widget(words, at);
    app.spots.note(at, Target::Newest);
}

/// Where each part of the open channel goes, and the parts whose height
/// decides it.
struct Parts {
    /// The channel between its margins; the text's own columns in it.
    inner: Rect,
    body: Rect,
    title: Rect,
    purpose_area: Rect,
    messages: Rect,
    card_area: Rect,
    confirm_area: Rect,
    /// The row above the composer: blank over its field, a rule without
    /// color.
    over: Rect,
    composer: Rect,
    purpose: Vec<Row>,
    asked: Vec<Row>,
    /// Where the cursor is in it, while you write there.
    cursor: Option<At>,
    /// Whether there's room for blank rows around the parts.
    blanks: Room,
    /// The rows a card or a form may take.
    room: usize,
}

impl Parts {
    fn of(app: &App, t: &Theme, main: Rect) -> Self {
        let start = match app.card().and_then(mention) {
            Some((_, Stands::Message(id))) => start_of(app, t, main, id),
            _ => Start::OutOfView,
        };
        Self::with_note(app, t, main, start)
    }

    /// The parts, with a mention's card saying what fits a message that
    /// starts at `start`.
    fn with_note(app: &App, t: &Theme, main: Rect, start: Start) -> Self {
        // Blank lines around the parts where the terminal is tall enough.
        let room = if main.height >= super::ROOMY {
            Room::Roomy
        } else {
            Room::Tight
        };
        let pad = u16::from(room == Room::Roomy);
        let inner = inside(main);
        let hang = HANG.min(inner.width);
        let body = Rect {
            x: inner.x + hang,
            width: (inner.width - hang).min(MEASURE),
            ..inner
        };
        let confirm = u16::from(app.composer.runs().is_some());
        let purpose = purpose_of(app, t, usize::from(inner.width));
        let purpose_height = u16::try_from(purpose.len()).unwrap_or(0);
        let writing = compose::height(app, inner.width, main.height, room);
        let fixed = 1 + pad + purpose_height + confirm + 1 + writing;
        // The rows a form may take leave one blank under the title. An ask's
        // words come before that: a card that needs it has all of them.
        let room_asked = usize::from(inner.height.saturating_sub(fixed));
        let form = app.install_form().is_some() || app.launch_form().is_some();
        let most = room_asked.saturating_sub(usize::from(form));
        let Shown {
            rows: asked,
            cursor,
        } = match (app.install_form(), app.launch_form()) {
            (Some(form), _) => install::window(form, body.width, most, t).into(),
            (None, Some(form)) => first_launch::window(form, body.width, most, t),
            (None, None) => app
                .card()
                .map(|a| card_in_chat(app, a, t, inner.width, room, most, start))
                .unwrap_or_default()
                .into(),
        };
        // The card is never cut short for messages: they give way, and so
        // do the blank rows below it, above it and under the title. Without
        // one, a blank row keeps the newest message off the row above the
        // composer.
        let card_height = u16::try_from(asked.len()).unwrap_or(u16::MAX);
        let spare = room_asked.saturating_sub(asked.len());
        let spare = u16::try_from(spare).unwrap_or(u16::MAX);
        let under = spare.min(1);
        let (above, below) = if card_height == 0 {
            (0, pad)
        } else {
            let above = (spare - under).min(1);
            (above, pad.min(spare - under - above))
        };
        // A form's text stands on the messages' edge; an ask's does inside
        // its panel.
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
            composer,
        ] = Layout::vertical([
            Constraint::Length(1 + pad),
            Constraint::Length(purpose_height),
            Constraint::Length(under),
            Constraint::Min(0),
            Constraint::Length(above),
            Constraint::Length(card_height),
            Constraint::Length(below),
            Constraint::Length(confirm),
            Constraint::Length(1),
            Constraint::Length(writing),
        ])
        .areas(inner);
        // With nothing said yet, a form starts where the messages would.
        let first = app.launch_form().is_some() && app.entries().is_empty();
        let top = if first { messages.y } else { card_area.y };
        Self {
            inner,
            body,
            title,
            purpose_area,
            messages,
            card_area: Rect {
                x: column.x,
                y: top,
                width: column.width,
                ..card_area
            },
            confirm_area,
            over,
            composer,
            purpose,
            asked,
            cursor,
            blanks: room,
            room: most,
        }
    }
}

/// The open channel as it was drawn.
struct Channel {
    /// The row above the composer, for the caller to draw a rule across
    /// where there's no color.
    over: Rect,
    /// Whether there are messages below those that show.
    more_below: bool,
}

/// The open channel in `main`.
fn channel(frame: &mut Frame<'_>, app: &App, t: &Theme, main: Rect) -> Channel {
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
        cursor,
        blanks,
        ..
    } = Parts::of(app, t, main);
    let title_line = Rect {
        y: title.bottom().saturating_sub(1),
        height: 1,
        ..title
    };
    frame.render_widget(title_of(app, t, usize::from(inner.width)), title_line);
    app.spots.pane(main, Pane::Text);
    paint_targets(frame, &app.spots, purpose_area, &purpose);
    let flow = message_rows(app, t, body.width);
    let (part, shown) = flow.shown(app.chat_place(), messages);
    paint_targets(frame, &app.spots, part, &shown);
    note_links(app, t, part, &shown);
    paint_targets(frame, &app.spots, card_area, &asked);
    note_links(app, t, card_area, &asked);
    if let Some(at) = cursor {
        at.put(frame, card_area);
    }
    if let Some(list) = app.completion() {
        // As wide as the composer it completes, on the same text edge.
        let over_chat = Rect {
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
    compose::compose(frame, app, t, composer, blanks);
    Channel {
        over,
        more_below: flow.more_below(app.chat_place(), usize::from(messages.height)),
    }
}

/// Note where the links to cards are in the rows `shown` in `area`: a click
/// on one opens its card.
pub(super) fn note_links(app: &App, t: &Theme, area: Rect, shown: &[Row]) {
    for (y, row) in (area.y..area.bottom()).zip(shown) {
        let mut x = area.x;
        for span in &row.line.spans {
            let width = u16::try_from(span.width()).unwrap_or(u16::MAX);
            let card = span.content.strip_prefix('#').map(str::parse);
            if let Some(Ok(card)) = card
                && span.style == link(t)
            {
                app.spots
                    .note(Rect::new(x, y, width, 1), Target::Link(card));
            }
            x = x.saturating_add(width);
        }
    }
}

/// What the open channel is: its name and which bots are in it, or what
/// the bot does. How to ask one is the composer's to say.
fn title_of(app: &App, t: &Theme, width: usize) -> Line<'static> {
    let (name, about) = if let Some(id) = app.current.strip_prefix('@') {
        let bot = app.bots.iter().find(|b| b.id == id);
        let about = bot.map(|b| clean(&b.description)).unwrap_or_default();
        (id.to_string(), about)
    } else {
        let about = match app.about.get(&app.current).map(|c| c.members.as_slice()) {
            Some([]) => "every bot is in it".to_string(),
            Some(bots) => format!("with {}", clean(&bots.join(", "))),
            None => String::new(),
        };
        (format!("# {}", app.current), about)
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

#[cfg(test)]
mod tests {
    use crate::tui::app::tests::{delta, message, posted};
    use crate::tui::theme::Theme;
    use crate::tui::view::avatar;
    use crate::tui::view::tests::{app, buffer, screen, sidebars_edge};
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
        for row in ["│   ▌ you ", "│   ▌ fix the build", "│   ▌ and the docs"] {
            assert!(text.contains(row), "your bar beside {row:?}:\n{text}");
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
        let mut earlier = message(1, "all", "developer", "bot", "Earlier.");
        earlier.run_id = Some("run-0".into());
        app.update(posted(1, &earlier));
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
        use crate::tui::mouse::tests::{at, click};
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
        let misses = [
            cell_of(&painted, "#777"),
            cell_of(&painted, "#58"),
            cell_of(&painted, "#4040"),
            cell_of(&painted, "-(#61"),
            wrapped,
            (x - 1, y),
        ];
        for (x, y) in misses.into_iter().chain([(x + 3, y), (x, y - 1)]) {
            assert!(click(&mut app, (x, y).into()).is_empty(), "{x},{y}");
            assert_eq!(app.screen, Screen::Chat, "{x},{y}");
        }
        let right = MouseEventKind::Down(MouseButton::Right);
        assert!(
            app.mouse(at(right, x, y)).is_empty(),
            "only the left button"
        );
        assert!(!click(&mut app, (x + 2, y).into()).is_empty());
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
                assert_eq!(parts.composer.height, 1 + 2 * pad, "{at}");
                assert_eq!(parts.composer.bottom(), height, "{at}");
                assert_eq!(parts.composer.y, parts.over.bottom(), "{at}");
                // Only the blank rows around the card give way to it, the
                // one under the title last.
                let spare = u16::try_from(parts.room - parts.asked.len()).unwrap();
                let under = spare.min(1);
                assert_eq!(parts.messages.y, parts.title.bottom() + under, "{at}");
                let spare = spare - under;
                let above = spare.min(1);
                assert_eq!(parts.card_area.y, parts.messages.bottom() + above, "{at}");
                let below = parts.over.y - parts.card_area.bottom();
                assert_eq!(below, pad.min(spare - above), "{at}");
            }
        }
        assert!(filled > 0, "no card was as tall as its room");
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
        assert_eq!(sidebars_edge(&screen(&app, 120, 32)), Some(30));
        app.mouse(at(MouseEventKind::Down(MouseButton::Left), 30, 9));
        app.mouse(at(MouseEventKind::Drag(MouseButton::Left), 41, 9));
        let text = screen(&app, 120, 32);
        assert_eq!(sidebars_edge(&text), Some(41), "{text}");
        let t = Theme::color();
        let held = buffer(&app, &t, 120, 32);
        assert_eq!(held[(41, 9)].bg, t.accent.fg.unwrap(), "lit while held");
        app.mouse(at(MouseEventKind::Up(MouseButton::Left), 41, 9));
        let let_go = buffer(&app, &t, 120, 32);
        assert_eq!(let_go[(41, 9)].bg, t.canvas.bg.unwrap());
        assert_eq!(
            sidebars_edge(&screen(&app, 80, 24)),
            Some(35),
            "less in less"
        );
        assert_eq!(
            sidebars_edge(&screen(&app, 60, 20)),
            None,
            "none when narrow"
        );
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
            assert!(text.contains("  Ask for something"), "{text}");
            assert!(
                rows.last().unwrap().contains("⏎ send"),
                "{width}x{height}: {text}"
            );
            let side = sidebars_edge(&text);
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
        assert!(bare.contains("# all   with developer, qa"), "{bare}");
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
