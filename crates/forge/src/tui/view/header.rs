//! The header ("The header" in docs/design/sidebar-screens.md): the views of
//! the place you're in, the current one over a rule in the accent. Beside the
//! sidebar that's all, as the sidebar says which place it is and what waits.
//! Without it the place's name stands first, and at the right how many things
//! wait and the key that goes there.

use super::chrome::{hrule, part};
use super::text::tail_cut;
use super::{MARGIN, Theme};
use crate::tui::app::App;
use crate::tui::places::{Place, View};
use crate::tui::spots::Target;
use forge::columns::wide;
use forge::text::{clean, one_line};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};

/// The blank cells between two views beside the sidebar.
const APART: usize = 3;
/// The blank cells after a place's name, and between two views after it.
const AFTER_NAME: usize = 3;
const APART_NARROW: usize = 2;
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
        at += wide + AFTER_NAME;
    }
    views(frame, app, t, [line, rule], at, fitted.apart);
    if app.waiting() == 0 {
        return;
    }
    let mut right = count(app, fitted.word, t, t.text);
    if fitted.key {
        right.push(Span::styled(TO_WAITING, t.muted));
    }
    let taken: usize = right.iter().map(Span::width).sum();
    let from = width.saturating_sub(taken + usize::from(MARGIN));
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

/// The views of the place you're in from cell `at` on, `apart` cells between
/// two of them, and the rule in the accent under the current one.
fn views(
    frame: &mut Frame<'_>,
    app: &App,
    t: &Theme,
    [line, rule]: [Rect; 2],
    mut at: usize,
    apart: usize,
) {
    let both = Rect { height: 2, ..line };
    // A click counts on the cells beside a name too, half of those between.
    let around = apart / 2;
    let lit = app.view_lit();
    for view in app.views_of(&app.place_lit()) {
        let current = Some(view) == lit;
        let wide = wide(view.name());
        let style = if current { t.text } else { t.muted };
        frame.render_widget(Line::styled(view.name(), style), part(line, at, wide));
        if current {
            let under = part(rule, at, wide);
            let bar = "━".repeat(usize::from(under.width));
            frame.render_widget(Span::styled(bar, t.accent), under);
        }
        app.spots.note(
            part(both, at - around, wide + 2 * around),
            Target::View(view),
        );
        at += wide + apart;
    }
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
    /// The cells between two views.
    apart: usize,
    word: Word,
    key: bool,
}

impl Fitted {
    /// The first of the ways to say it all that fits `width` cells: the key
    /// goes first, then the word after the count, then one of the two cells
    /// between the views, and then the place's name. What went leaves room
    /// for what's less than it to come back. The number never goes.
    fn of(app: &App, width: usize) -> Self {
        let views: Vec<View> = app.views_of(&app.place_lit());
        let named = wide(&name(&app.place_lit()));
        let waits = app.waiting() > 0;
        let takes = |way: &Self| {
            let words: usize = views.iter().map(|view| wide(view.name())).sum();
            let gaps = way.apart * views.len().saturating_sub(1);
            let after = if views.is_empty() { 0 } else { AFTER_NAME };
            let name = if way.name { named + after } else { 0 };
            let count: usize = count(app, way.word, &Theme::plain(), Style::new())
                .iter()
                .map(Span::width)
                .sum();
            let key = if way.key { wide(TO_WAITING) } else { 0 };
            let right = if waits { BEFORE_COUNT + count + key } else { 0 };
            usize::from(MARGIN) * 2 + name + words + gaps + right
        };
        let rights = [
            (Word::Said, true),
            (Word::Said, false),
            (Word::Left, true),
            (Word::Left, false),
        ];
        let way = |name, apart| {
            rights.map(|(word, key)| Self {
                name,
                apart,
                word,
                key,
            })
        };
        let last = Self {
            name: views.is_empty(),
            apart: 1,
            word: Word::Left,
            key: false,
        };
        let ways = [
            way(true, APART_NARROW).to_vec(),
            // The word doesn't come back for a cell.
            vec![Self { name: true, ..last }],
            way(false, APART_NARROW).to_vec(),
        ];
        let mut ways = ways.concat().into_iter();
        ways.find(|way| (way.name || !views.is_empty()) && takes(way) <= width)
            .unwrap_or(last)
    }
}

#[cfg(test)]
mod tests;
