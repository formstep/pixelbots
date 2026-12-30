//! The header ("The header" in docs/design/sidebar-screens.md): the views of
//! the place you're in, the current one with a `›` before it. Beside the
//! sidebar that's all, as the sidebar says which place it is and what waits.
//! Without it the place's name stands first, and at the right how many things
//! wait and the key that goes there.

use super::chrome::{hrule, part};
use super::cursor::{Cursor, MARK};
use super::text::tail_cut;
use super::{MARGIN, Theme};
use crate::tui::app::App;
use crate::tui::focus::KeysOn;
use crate::tui::places::{Place, View};
use crate::tui::spots::Target;
use forge::columns::wide;
use forge::text::{clean, one_line};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};

/// The cells between two names, blank but for the current view's mark, which
/// stands nearer to its own name than to the one before it.
const APART: usize = 4;
/// The same in a terminal too narrow for that.
const APART_NARROW: usize = 3;
/// The fewest blank cells before the count.
const BEFORE_COUNT: usize = 2;
/// The key that goes to what waits, after the count.
const TO_WAITING: &str = " ^o";

/// The views beside the sidebar, on `line` and over its `rule`.
pub(super) fn beside(frame: &mut Frame<'_>, app: &App, t: &Theme, line: Rect, rule: Rect) {
    hrule(frame, t, rule);
    views(frame, app, t, [line, rule], usize::from(MARGIN), APART);
}

/// The whole header of a terminal without the sidebar.
pub(super) fn alone(frame: &mut Frame<'_>, app: &App, t: &Theme, line: Rect, rule: Rect) {
    hrule(frame, t, rule);
    let width = usize::from(line.width);
    let place = app.place_lit();
    let mut at = usize::from(MARGIN);
    if place == Place::Waiting {
        // Its name and its count in one.
        let name = if app.waiting() == 0 {
            vec![
                Span::styled("◆", t.muted),
                Span::styled(" waiting", t.strong),
            ]
        } else {
            count(app, Word::Said, t, t.strong)
        };
        frame.render_widget(Line::from(name), part(line, at, width));
        return;
    }
    let fitted = Fitted::of(app, width);
    if fitted.name {
        let name = tail_cut(&name(&place), width.saturating_sub(2 * at));
        let wide = wide(&name);
        frame.render_widget(Line::styled(name, t.strong), part(line, at, wide));
        at += wide + fitted.apart;
    }
    let end = views(frame, app, t, [line, rule], at, fitted.apart);
    if app.waiting() == 0 {
        return;
    }
    let mut right = count(app, fitted.word, t, t.text);
    if fitted.key {
        right.push(Span::styled(TO_WAITING, t.muted));
    }
    let taken: usize = right.iter().map(Span::width).sum();
    // Where nothing more can go, it's the margin that gives way.
    let from = width.saturating_sub(taken + usize::from(MARGIN));
    let from = from.max(end + BEFORE_COUNT);
    let spot = part(line, from, taken);
    frame.render_widget(Line::from(right), spot);
    app.spots.note(spot, Target::Waiting);
}

/// The name of the place you're in, where the header of a terminal `width`
/// wide has no room for it: the page says it in its first row.
pub(super) fn left_out(app: &App, width: u16) -> Option<String> {
    let place = app.place_lit();
    let has_name = place != Place::Waiting && !app.views_of(&place).is_empty();
    let gone = has_name && !Fitted::of(app, usize::from(width)).name;
    gone.then(|| name(&place))
}

/// What a place is called.
fn name(place: &Place) -> String {
    match place {
        Place::Waiting => "waiting".into(),
        Place::Project(name) => one_line(name),
        Place::Bot(bot) => clean(bot),
        Place::Knowledge => "knowledge".into(),
        Place::Factory => "factory".into(),
        Place::Settings => "settings".into(),
    }
}

/// The views of the place you're in from cell `at` on, so many cells `apart`,
/// and the cell they end before. The current one has the mark before it, as
/// the row a list is on, and is lit where the keys are on the views alone.
/// Among the places `←` and `→` change it too, so there its mark is in the
/// accent, beside the place that's lit; not on `+ new project`, whose views
/// they aren't.
fn views(
    frame: &mut Frame<'_>,
    app: &App,
    t: &Theme,
    [line, rule]: [Rect; 2],
    mut at: usize,
    apart: usize,
) -> usize {
    let both = line.union(rule);
    let cursor = Cursor::of(app, KeysOn::Views);
    let mark = match app.keys_on() {
        KeysOn::Places if !app.on_new_project() => t.accent,
        KeysOn::Places | KeysOn::Views | KeysOn::Page | KeysOn::Over => cursor.mark(t),
    };
    let current = app.view_lit();
    let mut end = at;
    for view in app.views_of(&app.place_lit()) {
        let wide = wide(view.name());
        // From the blank cell before the mark to the one after the name.
        let (from, across) = (at - usize::from(MARGIN), usize::from(MARGIN) + wide + 1);
        let style = if Some(view) == current {
            frame.render_widget(Span::styled(MARK, mark), part(line, from, across));
            t.strong
        } else {
            t.muted
        };
        frame.render_widget(Line::styled(view.name(), style), part(line, at, wide));
        if Some(view) == current {
            let lit = part(line, from, across);
            frame.buffer_mut().set_style(lit, cursor.ground(t));
        }
        app.spots.note(part(both, from, across), Target::View(view));
        end = at + wide;
        at = end + apart;
    }
    end
}

/// Whether the count says what it counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Word {
    /// `◆ 3 waiting`
    Said,
    /// `◆ 3`
    Left,
}

fn count(app: &App, word: Word, t: &Theme, style: Style) -> Vec<Span<'static>> {
    let mut spans = vec![Span::styled(format!("◆ {}", app.waiting()), t.accent)];
    if word == Word::Said {
        spans.push(Span::styled(" waiting", style));
    }
    spans
}

/// What the header of a narrow terminal has room for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Fitted {
    name: bool,
    /// The cells between it and the views, and between two views.
    apart: usize,
    word: Word,
    key: bool,
}

impl Fitted {
    /// The first of the ways to say it all that fits `width` cells: a cell
    /// between any two names goes first, then the key, then the word after
    /// the count, and then the place's name.
    /// What went leaves room for what's less than it to come back. The number
    /// never goes.
    fn of(app: &App, width: usize) -> Self {
        let views: Vec<View> = app.views_of(&app.place_lit());
        let place = wide(&name(&app.place_lit()));
        let waits = app.waiting() > 0;
        let takes = |way: &Self| {
            let words: usize = views.iter().map(|view| wide(view.name())).sum();
            let names = views.len() + usize::from(way.name);
            let gaps = way.apart * names.saturating_sub(1);
            let name = if way.name { place } else { 0 };
            let count: usize = count(app, way.word, &Theme::plain(), Style::new())
                .iter()
                .map(Span::width)
                .sum();
            let key = if way.key { wide(TO_WAITING) } else { 0 };
            let right = if waits { BEFORE_COUNT + count + key } else { 0 };
            usize::from(MARGIN) * 2 + name + words + gaps + right
        };
        let counted = [
            (Word::Said, true),
            (Word::Said, false),
            (Word::Left, true),
            (Word::Left, false),
        ];
        let narrow = |name| {
            counted.map(|(word, key)| Self {
                name,
                apart: APART_NARROW,
                word,
                key,
            })
        };
        let [named_whole, .., named_least] = narrow(true);
        let whole = Self {
            apart: APART,
            ..named_whole
        };
        let nameless = narrow(false).into_iter().filter(|_| !views.is_empty());
        let least = nameless.clone().next_back().unwrap_or(named_least);
        let ways = [whole].into_iter().chain(narrow(true)).chain(nameless);
        let mut ways = ways.filter(|way| takes(way) <= width);
        ways.next().unwrap_or(least)
    }
}

#[cfg(test)]
mod tests;
