//! The prompt under a page (spec §17.3, mockup `FactoryPrompt`): the
//! chat's composer over the footer's rule, and a row over it that says who
//! a message would start, what came of the last one, or what the one you're
//! writing is about. A page is as much shorter as they are tall, and what's
//! read of a page's layout is read of that shorter page.

use super::ask::Room;
use super::automations::failure;
use super::chrome::hrule;
use super::text::tail_cut;
use super::words::HANG;
use super::{Theme, avatar, compose, confirm, inside, palette};
use crate::tui::app::{App, Focus};
use crate::tui::page_prompt::{About, Said};
use forge::text::clean;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::Clear;

/// The fewest blank columns between two things said on one row.
const APART: usize = 3;

/// A page's body, from the top.
struct Parts {
    page: Rect,
    /// The row over the composer: blank, or a rule without color, and what
    /// it says on it.
    over: Rect,
    composer: Rect,
    room: Room,
}

impl Parts {
    /// The parts of `body`; none where the page has no prompt.
    fn of(app: &App, body: Rect) -> Option<Self> {
        if !app.has_page_prompt() {
            return None;
        }
        let tall = |room| compose::height(app, inside(body).width, body.height, room);
        // Blank rows in its field only where the page keeps its own.
        let room = if body.height > super::ROOMY + tall(Room::Roomy) {
            Room::Roomy
        } else {
            Room::Tight
        };
        let [page, over, composer] = Layout::vertical([
            Constraint::Min(0),
            Constraint::Length(1),
            Constraint::Length(tall(room)),
        ])
        .areas(body);
        Some(Self {
            page,
            over,
            composer: inside(composer),
            room,
        })
    }
}

/// What a page has of its `body`.
pub(super) fn page(app: &App, body: Rect) -> Rect {
    Parts::of(app, body).map_or(body, |parts| parts.page)
}

/// The columns your text has in the prompt under a page with this `body`.
pub(super) fn columns(body: Rect) -> usize {
    compose::columns(inside(body).width)
}

/// Draw a screen's `body`: with `page`, what the screen shows, and the
/// prompt under it if it has one.
pub(super) fn over(
    frame: &mut Frame<'_>,
    app: &App,
    t: &Theme,
    body: Rect,
    page: impl FnOnce(&mut Frame<'_>, Rect),
) {
    let Some(parts) = Parts::of(app, body) else {
        return page(frame, body);
    };
    // First, so a line down the page can join it.
    if !compose::is_field(t) {
        hrule(frame, t, parts.over);
    }
    page(frame, parts.page);
    if let Some(list) = app.completion() {
        let listed = palette::palette(frame, app, &list, t, inside(parts.page));
        beside(frame, parts.page, listed);
    }
    let writing = app.focus == Focus::Typing;
    let about = app.page_about().filter(|_| writing);
    let mut head = about.map(|about| Span::styled(about.to_string(), t.muted));
    let width = usize::from(columns_of(parts.over));
    let said = said(app, t, writing, width);
    // With no blank row in the field, what it's about stands over it: at
    // the right end, if there's room, of a row that says more.
    if let Some(about) = head.take_if(|_| parts.room == Room::Tight) {
        let from = match &said {
            None => Some(0),
            Some(said) => width
                .checked_sub(about.width())
                .filter(|from| *from >= said.width() + APART),
        };
        if let Some(from) = from {
            say(frame, t, parts.over, from, Line::from(about));
        }
    }
    if let Some(said) = said {
        say(frame, t, parts.over, 0, said);
    }
    compose::compose(frame, app, t, parts.composer, parts.room, head);
}

/// Blank the margins of `page` beside a list over it, where a rule's ends
/// or a picked card's mark would stand alone.
fn beside(frame: &mut Frame<'_>, page: Rect, listed: Rect) {
    let left = Rect {
        x: page.x,
        width: listed.x - page.x,
        ..listed
    };
    let right = Rect {
        x: listed.right(),
        width: page.right() - listed.right(),
        ..listed
    };
    frame.render_widget(Clear, left);
    frame.render_widget(Clear, right);
}

/// The columns the row over the composer has for words: those the
/// composer's text has.
fn columns_of(over: Rect) -> u16 {
    inside(over).width.saturating_sub(HANG)
}

/// What the row over the composer says of the message you confirm, or of
/// the last one you sent.
fn said(app: &App, t: &Theme, writing: bool, width: usize) -> Option<Line<'static>> {
    let starts = confirm::line(app, t, width).filter(|_| writing);
    starts.or_else(|| app.page_said().map(|said| came_of_it(app, t, said, width)))
}

/// `words` on the row `over` the composer, `from` columns after the edge of
/// its text; on a rule they have a blank each side.
fn say(frame: &mut Frame<'_>, t: &Theme, over: Rect, from: usize, mut words: Line<'static>) {
    let from = u16::try_from(from).unwrap_or(u16::MAX);
    let mut at = Rect {
        x: (inside(over).x + HANG).saturating_add(from),
        width: columns_of(over).saturating_sub(from),
        ..over
    };
    if !compose::is_field(t) {
        words.spans.insert(0, Span::raw(" "));
        words.spans.push(Span::raw(" "));
        at.x -= 1;
        at.width += 2;
    }
    at.width = at
        .width
        .min(u16::try_from(words.width()).unwrap_or(u16::MAX));
    frame.render_widget(words, at.intersection(over));
}

/// What came of the last message sent from here.
fn came_of_it(app: &App, t: &Theme, said: &Said, width: usize) -> Line<'static> {
    let (channel, posted) = match said {
        Said::Refused(why) => {
            let (why, style) = failure(why, t);
            return Line::styled(tail_cut(&why, width), style);
        }
        Said::Sent { channel, posted } => (channel, posted),
    };
    let place = match channel.strip_prefix('@') {
        Some(bot) => format!("{}'s chat", clean(bot)),
        None => format!("#{}", clean(channel)),
    };
    let mut spans = Vec::new();
    for (i, bot) in posted.bots.iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled(", ", t.muted));
        }
        let name = avatar::hue(app, t, bot).add_modifier(Modifier::BOLD);
        spans.push(avatar::mark(app, t, bot));
        spans.push(Span::styled(format!(" {}", clean(bot)), name));
    }
    let mut rest = match posted.bots.as_slice() {
        [] => format!("It's in {place}, and starts no bot"),
        [_] => format!(" is on it · its answer is in {place}"),
        _ => format!(" are on it · their answers are in {place}"),
    };
    if !posted.unknown.is_empty() {
        rest = format!("{rest} · {}", clean(&posted.unknown_names()));
    }
    let used: usize = spans.iter().map(Span::width).sum();
    spans.push(Span::styled(
        tail_cut(&rest, width.saturating_sub(used)),
        t.muted,
    ));
    Line::from(spans)
}

/// What you could write under a page, while nothing is.
pub(super) fn placeholder(app: &App, about: About) -> String {
    if !app.has_lead() {
        return "@ a bot to ask it".into();
    }
    let picked = about.picked().map(|picked| format!(" about {picked}"));
    format!("Ask lead{} · @ another bot", picked.unwrap_or_default())
}

#[cfg(test)]
mod tests;
