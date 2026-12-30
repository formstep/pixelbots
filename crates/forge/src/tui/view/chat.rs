//! The chat screen (spec §17.2, mockups `Main` and `QaChat`): the open chat,
//! or the open card: what it is, its messages with what bots did and are
//! writing, and an ask in place. With the details off (spec §17.1) a
//! message's run number and its calls fold away, and a `!` command's long
//! output folds to its end.

mod arrival;
pub(super) mod card;
mod flow;
mod laid;
mod message;
mod runs;
mod shell;
mod steps;
mod talk;

use super::ask::{self, Room, Shows, Start, card_in_chat};
use super::cursor::Cursor;
use super::field::{At, Shown};
use super::first_launch;
use super::install;
use super::links::note_links;
use super::on_rule::{AtRight, InPlace};
use super::rows::{Row, paint_targets};
use super::words::{HANG, UNDER};
use super::{MARGIN, Theme, inside};
use crate::tui::app::App;
use crate::tui::focus::KeysOn;
use crate::tui::folds::Line as Steps;
use crate::tui::mentions::Stands;
use crate::tui::messages::{Place, Spot};
use crate::tui::spots::{Pane, Target};
use crate::tui::yours::Above;
pub(super) use arrival::aside;
use flow::Flow;
pub(in crate::tui) use flow::Scrolled;
pub(in crate::tui) use laid::Laid;
pub(super) use message::written;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
pub(super) use steps::told;
use talk::message_rows;

/// The widest a line of a message gets, so it reads in one sweep on a wide
/// terminal.
pub(super) const MEASURE: u16 = 100;

/// The theme the chat is drawn in. Where a key or the wheel takes the chat
/// is read from its layout in the same one, though no color decides it:
/// the rows kept of each message for the frames serve that too, and no
/// message is laid out a second time to be counted.
fn theme(app: &App) -> Theme {
    Theme::shown(app.settings.colored())
}

/// The open chat's rows in a chat screen whose body is `area`, and how
/// many of them show.
fn flow_in(app: &App, area: Rect) -> (Flow, usize) {
    let t = theme(app);
    let parts = Parts::of(app, &t, area);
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
    place.unwrap_or_else(|| app.place_here().clone())
}

/// The row of the pane the `line` about a run's steps is on, if it's here.
pub(in crate::tui) fn row_of_steps(app: &App, area: Rect, line: &Steps) -> Option<isize> {
    let (flow, height) = flow_in(app, area);
    flow.row_of_steps(line, app.chat_place(), height)
}

/// The place with the `line` about a run's steps on `row` of the pane, or
/// the last one of its run.
pub(in crate::tui) fn place_with_steps(
    app: &App,
    area: Rect,
    line: &Steps,
    row: isize,
) -> Option<Place> {
    let (flow, height) = flow_in(app, area);
    flow.place_with_steps(line, row, height)
}

/// The place with the first row of what's loaded at the top of the chat.
pub(in crate::tui) fn first_place(app: &App, area: Rect) -> Place {
    let (flow, height) = flow_in(app, area);
    flow.first(height)
}

/// The place with what's said of older messages at the top of the chat.
pub(in crate::tui) fn place_of_older(app: &App, area: Rect) -> Place {
    let (flow, height) = flow_in(app, area);
    flow.at_older(height)
}

/// Whether the chat has more rows than it shows.
pub(in crate::tui) fn scrolls(app: &App, area: Rect) -> bool {
    let (flow, height) = flow_in(app, area);
    flow.scrolls(height)
}

/// Whether the first row of message `id` is in view in a chat screen whose
/// body is `area`.
pub(in crate::tui) fn message_starts_in_view(app: &App, area: Rect, id: &str) -> bool {
    start_of(app, &theme(app), area, id) == Start::InView
}

/// Where the first row of message `id` is in the open chat in `area`.
/// It's decided with the longer of its card's two notes. The shorter one
/// only makes the messages' pane taller, so what's in view stays in view.
fn start_of(app: &App, t: &Theme, area: Rect, id: &str) -> Start {
    let log = app.logs.get(&*app.here());
    let Some(spot) = log.and_then(|log| log.spot_of(id)) else {
        return Start::OutOfView;
    };
    let parts = Parts::with_note(app, t, area, Start::OutOfView);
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
    let parts = Parts::of(app, &theme(app), area);
    (install::count(form, parts.body.width), parts.room)
}

/// How much of the plan that asks in a chat screen whose body is `area`
/// shows; none if none does.
pub(in crate::tui) fn plan_shows(app: &App, area: Rect) -> Option<Shows> {
    let form = app.install_form().is_some() || app.launch_form().is_some();
    let asked = app.card().filter(|_| !form)?;
    let t = theme(app);
    let parts = Parts::of(app, &t, area);
    let room = Room::of(app, area);
    ask::shows(app, asked, &t, parts.card_area.width, room, parts.room)
}

/// The chat's flow and the rows it has, where `^p` and `^n` go through your
/// messages in it: some of it must show.
fn yours_in(app: &App, area: Rect) -> Option<(Flow, usize)> {
    let laid = app.goes_through_yours().then(|| flow_in(app, area));
    laid.filter(|(_, height)| *height > 0)
}

/// What there is of yours above what a chat screen whose body is `area`
/// shows; none where nothing goes through your messages.
pub(in crate::tui) fn above_of_yours(app: &App, area: Rect) -> Option<Above> {
    let (flow, height) = yours_in(app, area)?;
    Some(flow.above_of_yours(app.chat_place(), height, app.older()))
}

/// The place with your next message on top, or the newest; none where
/// nothing goes through your messages.
pub(in crate::tui) fn next_of_yours(app: &App, area: Rect) -> Option<Place> {
    let (flow, height) = yours_in(app, area)?;
    Some(flow.next_of_yours(app.chat_place(), height))
}

/// How far from the chat's right edge the way to your previous message
/// starts: left of the longest that [`newer`] says.
const PREVIOUS_FROM: u16 = 50;

/// That a message of yours is above what you read in a chat screen whose body
/// is `area`, or may be, and the key that goes there, for the rule under it.
/// At the newest message it's said only while none of yours starts on screen,
/// as after a long answer. What a card asks for has a row of its own that
/// says so.
pub(super) fn previous(app: &App, t: &Theme, area: Rect) -> Option<InPlace> {
    if app.is_selecting() {
        return None;
    }
    let (flow, height) = yours_in(app, area)?;
    let place = app.chat_place();
    let above = flow.above_of_yours(place, height, app.older());
    let said = matches!(above, Above::Message(_) | Above::Older)
        && (flow.more_below(place, height) || !flow.yours_starts_in_view(place, height));
    said.then(|| InPlace {
        words: Line::from(vec![
            Span::styled("↑ previous message ", t.accent),
            Span::styled("^p", t.muted),
        ]),
        click: Target::Previous,
        from: PREVIOUS_FROM,
    })
}

/// That there's more below what you read in a chat screen whose body is
/// `area`, and the key that goes there, for the rule under it; none at the
/// newest message.
pub(super) fn newer(app: &App, t: &Theme, area: Rect) -> Option<AtRight> {
    // Held still to select text in, the chat goes on after by itself.
    if !app.shows_a_place() || app.chat_is_held() {
        return None;
    }
    let (flow, height) = flow_in(app, area);
    let key = if app.end_is_newest() { "end" } else { "pgdn" };
    flow.more_below(app.chat_place(), height).then(|| AtRight {
        words: Line::from(vec![
            Span::styled("↓ newer messages ", t.accent),
            Span::styled(key, t.muted),
        ]),
        click: Some(Target::Newest),
        after: MARGIN,
    })
}

/// Where each part of the open chat goes, and the parts whose height
/// decides it.
struct Parts {
    /// The text's own columns of the chat.
    body: Rect,
    /// Where what the chat is stands, which doesn't scroll.
    head_area: Rect,
    /// The rows between that and the messages: those of `unopened`, then a
    /// blank one.
    under: Rect,
    messages: Rect,
    card_area: Rect,
    /// A blank row where there's room, and what stands at its top.
    head: Vec<Row>,
    /// Why the open card's details aren't here ([`card::unopened`]).
    unopened: Vec<Row>,
    asked: Vec<Row>,
    /// Where the cursor is in it, while you write there.
    cursor: Option<At>,
    /// The rows a card or a form may take.
    room: usize,
}

impl Parts {
    fn of(app: &App, t: &Theme, area: Rect) -> Self {
        let start = match app.card().and_then(|ask| app.mention_in(ask)) {
            Some((_, Stands::Message(id))) => start_of(app, t, area, id),
            _ => Start::OutOfView,
        };
        Self::with_note(app, t, area, start)
    }

    /// The parts, with a mention's card saying what fits a message that
    /// starts at `start`.
    fn with_note(app: &App, t: &Theme, area: Rect, start: Start) -> Self {
        let room = Room::of(app, area);
        let pad = u16::from(room == Room::Roomy);
        let inner = inside(area);
        let hang = HANG.min(inner.width);
        let body = Rect {
            x: inner.x + hang,
            width: (inner.width - hang).min(MEASURE),
            ..inner
        };
        let width = usize::from(inner.width);
        let measure = usize::from(body.width + HANG);
        let form = app.install_form().is_some() || app.launch_form().is_some();
        let ask = app.card().filter(|_| !form);
        // A card's page starts on the row every page does, but an ask on it
        // has that row before it's blank.
        let over = match (app.card_page(), ask) {
            (Some(_), None) => super::over_page(app, area),
            _ => pad,
        };
        let mut head = vec![Row::blank(); usize::from(over)];
        if let Some(card) = app.card_page() {
            head.extend(card::title(app, t, card, width));
            // An ask that needs their rows to be whole has them.
            let under = card::under_title(app, t, card, width);
            let left = usize::from(inner.height).saturating_sub(head.len() + under.len());
            if ask.is_none_or(|a| ask::fits(app, a, t, inner.width, left, start)) {
                head.extend(under);
            }
        }
        // Messages stand apart from what's over them, if anything is.
        let apart = u16::from(head.len() > usize::from(over));
        let fixed = u16::try_from(head.len()).unwrap_or(u16::MAX);
        // The rows a form may take leave one blank under the title. An ask's
        // words come before that: a card that needs it has all of them.
        let room_asked = usize::from(inner.height.saturating_sub(fixed));
        let most = room_asked.saturating_sub(usize::from(form));
        let Shown {
            rows: asked,
            cursor,
        } = match (app.install_form(), app.launch_form()) {
            (Some(form), _) => install::window(form, body.width, most, t).into(),
            (None, Some(form)) => {
                let picked = Cursor::of(app, KeysOn::Over);
                first_launch::window(form, body.width, most, t, picked)
            }
            (None, None) => ask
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
        let open = app.card_page();
        let unopened = open.map_or_else(Vec::new, |card| card::unopened(app, t, card, measure));
        // It stays, so it stands over no message, nor over the row that says
        // what's above them.
        let tall = u16::try_from(unopened.len()).unwrap_or(u16::MAX);
        let under = spare.min(tall.saturating_add(apart));
        let (above, below) = if card_height == 0 && open.is_none() {
            (0, u16::from(super::airy(app, area)))
        } else if card_height == 0 {
            (0, pad)
        } else {
            let above = (spare - under).min(1);
            (above, pad.min(spare - under - above))
        };
        // A form's text stands on the messages' edge; an ask's does inside
        // its panel.
        let column = if form { body } else { inner };
        let [head_area, under, messages, _, card_area, _] = Layout::vertical([
            Constraint::Length(fixed),
            Constraint::Length(under),
            Constraint::Min(0),
            Constraint::Length(above),
            Constraint::Length(card_height),
            Constraint::Length(below),
        ])
        .areas(inner);
        // With nothing said yet, a form starts where the messages would.
        let first = app.launch_form().is_some() && app.entries().is_empty();
        let top = if first { messages.y } else { card_area.y };
        Self {
            body,
            head_area,
            under,
            messages,
            card_area: Rect {
                x: column.x,
                y: top,
                width: column.width,
                ..card_area
            },
            head,
            unopened,
            asked,
            cursor,
            room: most,
        }
    }
}

/// The rows a card's page has under its facts: why the card's details aren't
/// here, or what came of a key in its place, and then that what the card
/// asks for is above. What came of a key may need more rows than the reason
/// has: it takes the next one too, and the text's first ones.
fn under_facts(app: &App, t: &Theme, flow: &Flow, parts: &Parts) -> Vec<Row> {
    if app.card_page().is_none() {
        return Vec::new();
    }
    let reason = parts.unopened.len();
    let notice = card::notice(app, t, usize::from(parts.body.width + HANG));
    if notice.len() > reason {
        return notice;
    }
    let mut said = if notice.is_empty() {
        parts.unopened.clone()
    } else {
        notice
    };
    let height = usize::from(parts.messages.height);
    if flow.starts_above(&Spot::Text, app.chat_place(), height) {
        said.resize_with(reason, Row::blank);
        said.push(card::above(app, t));
    }
    said
}

/// The place you're in: what it is, its messages, and what's asked there.
pub(super) fn chat(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let parts = Parts::of(app, t, area);
    app.spots.pane(area, Pane::Text);
    paint_targets(frame, &app.spots, parts.head_area, &parts.head);
    note_links(app, t, parts.head_area, &parts.head);
    let flow = message_rows(app, t, parts.body.width);
    let said = under_facts(app, t, &flow, &parts);
    let Parts {
        under,
        messages,
        card_area,
        asked,
        cursor,
        ..
    } = parts;
    let (mut part, mut shown) = flow.shown(app.chat_place(), messages);
    if !said.is_empty() {
        let tall = u16::try_from(said.len()).unwrap_or(u16::MAX);
        let area = Rect {
            height: tall.min(messages.bottom() - under.y),
            ..under
        };
        paint_targets(frame, &app.spots, area, &said);
        // The text gives up the rows it takes, and nothing else moves.
        let taken = area.bottom().saturating_sub(part.y).min(part.height);
        part.y += taken;
        part.height -= taken;
        shown.drain(..usize::from(taken).min(shown.len()));
    }
    paint_targets(frame, &app.spots, part, &shown);
    note_links(app, t, part, &shown);
    if app.plan_reading().is_some() {
        app.spots.pane(card_area, Pane::Plan);
    }
    paint_targets(frame, &app.spots, card_area, &asked);
    note_links(app, t, card_area, &asked);
    if let Some(at) = cursor {
        at.put(frame, card_area);
    }
}

#[cfg(test)]
mod tests {
    use crate::tui::app::App;
    use crate::tui::app::tests::{delta, message, posted};
    use crate::tui::messages::tests::opened;
    use crate::tui::project::tests::resize;
    use crate::tui::theme::Theme;
    use crate::tui::view::avatar;
    use crate::tui::view::tests::{app, beside, buffer, composer_area, first_row, in_shop, screen};
    use forge::faces::{Characters, Eyes, Shape};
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
        let mut app = in_shop();
        resize(&mut app, (120, 32));
        app.update(posted(
            1,
            &message(1, "shop", "you", "you", "fix the build\nand the docs"),
        ));
        app.update(posted(2, &message(2, "shop", "developer", "bot", "Done.")));
        app.update(posted(3, &message(3, "shop", "qa", "bot", "Checked.")));
        app.update(posted(
            4,
            &message(4, "shop", "forge", "forge", "run #1 ended"),
        ));
        let text = screen(&app, 120, 32);
        // Beside the sidebar's edge: a face of three cells and the name after
        // one, and every bar under the face's third.
        for row in [
            "│     ▌ you",
            "│     ▌ fix the build",
            "│     ▌ and the docs",
        ] {
            assert!(text.contains(row), "your bar beside {row:?}:\n{text}");
        }
        assert!(text.contains("│   ▚▄▞ developer"), "{text}");
        assert!(text.contains("│     │ Done."), "under its name: {text}");
        assert!(text.contains("│   ▞▀▚ qa"), "each bot its face: {text}");
        assert!(text.contains("│     │ Checked."), "{text}");
        assert!(
            text.contains("│       forge "),
            "no mark for a notice: {text}"
        );

        let t = Theme::color();
        let painted = buffer(&app, &t, 120, 32);
        let hue = |id: &str| avatar::hue(&app, &t, id).fg.unwrap();
        assert_ne!(hue("developer"), hue("qa"), "each bot its hue");
        // The heads in the chat: the sidebar has the bots' names too.
        let head = |of: &str, name: &str| {
            let row = text.lines().position(|row| row.contains(of)).unwrap();
            let line = text.lines().nth(row).unwrap();
            let x = line.rfind(name).map(|at| line[..at].chars().count());
            let at = (x.unwrap(), row);
            painted[(u16::try_from(at.0).unwrap(), u16::try_from(at.1).unwrap())].fg
        };
        assert_eq!(head("▌ you", "you"), t.accent.fg.unwrap());
        assert_eq!(head("│   ▚▄▞ developer", "developer"), hue("developer"));
        assert_eq!(head("│   ▚▄▞ developer", "▚"), hue("developer"));
        assert_eq!(head("│   ▞▀▚ qa", "qa"), hue("qa"));
        assert_eq!(color_of(&text, &painted, "forge 0"), t.muted.fg.unwrap());
    }

    #[test]
    fn the_face_over_a_reply_being_written_looks_around_and_stored_ones_stay_still() {
        let mut app = app();
        app.settings.characters = Characters::Sextants;
        let mut earlier = message(1, "all", "developer", "bot", "Earlier.");
        earlier.run_id = Some("run-0".into());
        app.update(posted(1, &earlier));
        app.update(delta("On it"));
        let first = screen(&app, 120, 32);
        assert!(app.animating());
        app.update(crate::tui::app::Msg::Tick);
        app.update(crate::tui::app::Msg::Tick);
        let later = screen(&app, 120, 32);
        // A message's head, the line over its text.
        let head = |text: &str, needle: &str| -> String {
            let at = text.lines().position(|l| l.contains(needle)).unwrap();
            text.lines().nth(at - 1).unwrap().to_string()
        };
        assert_eq!(head(&first, "Earlier."), head(&later, "Earlier."));
        let cat = |eyes| {
            let face = Shape::numbered(3).small(Characters::Sextants, eyes);
            format!("{face} developer")
        };
        let open = cat(Eyes::Open);
        assert!(head(&first, "Earlier.").contains(&open), "{first}");
        assert!(head(&first, "On it▍").contains(&open), "{first}");
        let left = cat(Eyes::LeftClosed);
        assert!(head(&later, "On it▍").contains(&left), "{later}");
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
        use crate::tui::board::tests::{arrives, board};
        use crate::tui::mouse::tests::{at, click};
        use ratatui::crossterm::event::{MouseButton, MouseEventKind};
        use ratatui::style::Modifier;

        let mut app = app();
        app.update(Msg::Resized {
            width: 120,
            height: 32,
        });
        let mut shop = board();
        shop.project = "shop".into();
        arrives(&mut app, shop);
        let said = "after #61 comes #777, see run #58";
        app.update(posted(1, &message(1, "all", "developer", "bot", said)));
        // A run's number that wraps away from its word, at 120 columns.
        let long = format!("{}run #61", "word ".repeat(13));
        app.update(posted(3, &message(3, "all", "developer", "bot", &long)));
        // A long word the wrap cuts right after `#61`.
        let cut = format!("{}-(#6199)", "x".repeat(68));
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
        assert_eq!((app.screen, app.card_page()), (Screen::Card, Some(61)));
    }

    /// An ask's card, however tall it is for its room, is drawn whole, and
    /// so are the parts around it.
    #[test]
    fn a_card_as_tall_as_its_room_loses_no_row() {
        use super::{Parts, Rect};
        use crate::tui::keys::asks::tests::{ask, show};
        let t = Theme::plain();
        let mut filled = 0;
        // No name stands over a chat, so an ask has that row too.
        let (place, title) = ("shop", 0);
        for height in [20, 29, 30, 46] {
            for lines in 1..60 {
                let mut app = in_shop();
                let command = "cargo-test-all ".repeat(lines * 4);
                show(&mut app, vec![ask(7, place, &command, &["cargo test"])]);
                let parts = Parts::of(&app, &t, Rect::new(0, 0, 80, height));
                let at = format!("{lines} lines in {height} rows of {place}");
                assert!(parts.asked.len() <= parts.room, "{at}");
                filled += usize::from(parts.asked.len() == parts.room);
                assert_eq!(
                    usize::from(parts.card_area.height),
                    parts.asked.len(),
                    "{at}"
                );
                let pad = u16::from(height >= super::super::ROOMY);
                assert_eq!(parts.head_area.height, title + pad, "{at}");
                // Only the blank rows around the card give way to it, the
                // one under the title last.
                let spare = u16::try_from(parts.room - parts.asked.len()).unwrap();
                let under = spare.min(title);
                assert_eq!(parts.messages.y, parts.head_area.bottom() + under, "{at}");
                let spare = spare - under;
                let above = spare.min(1);
                assert_eq!(parts.card_area.y, parts.messages.bottom() + above, "{at}");
                // The prompt stands under the chat, not in it.
                let below = height - parts.card_area.bottom();
                assert_eq!(below, pad.min(spare - above), "{at}");
            }
        }
        assert!(filled > 0, "no card was as tall as its room");
    }

    /// The step is counted in the rows the prompt leaves the chat.
    #[test]
    fn a_row_up_moves_the_chat_a_row_over_a_prompt_of_any_height() {
        for (width, height) in [(80, 24), (108, 40)] {
            for draft in ["", "one\ntwo\nthree\nfour"] {
                let mut app = opened(100, (width, height));
                app.paste(draft);
                let over = |app: &App| -> Vec<String> {
                    let end = composer_area(app, width, height).expect("a prompt").y - 1;
                    let text = screen(app, width, height);
                    let rows = text.lines().take(usize::from(end)).skip(6);
                    rows.map(|row| row.chars().skip(28).collect()).collect()
                };
                let before = over(&app);
                app.scroll_chat(-1);
                let after = over(&app);
                // The row over the rule is blank where there's room for it.
                let last = before.len() - 1;
                assert_eq!(
                    after[1..last],
                    before[..last - 1],
                    "{width}×{height}, {draft:?}"
                );
            }
        }
    }

    #[test]
    fn every_size_from_60_by_20_to_250_by_70_keeps_its_parts_inside_the_screen() {
        let mut app = in_shop();
        let long = "A sentence long enough to wrap at every width there is, twice over. ";
        app.update(posted(
            1,
            &message(1, "shop", "developer", "bot", &long.repeat(6)),
        ));
        app.update(posted(2, &message(2, "shop", "you", "you", "thanks")));
        for (width, height) in [(60, 20), (64, 20), (80, 24), (120, 40), (250, 70)] {
            let text = screen(&app, width, height);
            let rows: Vec<&str> = text.lines().collect();
            assert_eq!(rows.len(), usize::from(height));
            for said in ["board", "chat", "about"] {
                let views = rows[first_row(height)];
                assert!(views.contains(said), "{width}: {views}");
            }
            assert!(text.contains("twice over."), "{width}x{height}:\n{text}");
            assert!(text.contains("thanks"), "{width}x{height}:\n{text}");
            assert!(text.contains(" ❯ Write to shop"), "{text}");
            assert!(
                rows.last().unwrap().contains("⏎ send"),
                "{width}x{height}: {text}"
            );
            // No message line is wider than the measure, however wide.
            let widest = rows
                .iter()
                .filter(|r| r.contains("sentence long enough"))
                .map(|r| beside(r).trim_end())
                .map(|r| r.chars().count())
                .max()
                .unwrap();
            assert!(widest <= 110, "{width}: a line of {widest} columns");
        }
    }
}
