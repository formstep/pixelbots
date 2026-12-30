//! Drawing the TUI from its state (spec §17): a header, the screen, a footer
//! with the keys valid right now. Nothing here changes state. Each screen
//! and each part every screen shares has its own module.

mod ask;
mod avatar;
mod chat;
mod chrome;
mod compose;
mod confirm;
mod cursor;
mod dialog;
#[cfg(test)]
mod drawn;
pub(super) mod factory;
mod field;
mod first_launch;
mod header;
mod install;
mod knowledge;
mod links;
mod log;
mod memory;
mod new_factory;
mod on_rule;
mod page_prompt;
mod palette;
mod panes;
mod project;
mod reading;
mod routines;
mod rows;
mod runs;
mod secrets;
mod settings;
mod sidebar;
mod text;
mod waiting;
mod words;
mod work;

pub use ask::Shows;
pub use reading::Reading;
pub use settings::Walk as SettingsWalk;

pub(in crate::tui) use self::chat::Laid;
use self::rows::Row;
use super::app::{App, Screen};
use super::folds::Line as Steps;
use super::messages::{Place, Spot};
use super::selection::Taken;
use super::settings::lines::Line;
use super::theme::Theme;
use super::yours::Above;
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::widgets::Clear;

/// The height of a terminal from which its first row is blank, over the
/// sidebar and the header alike; a shorter one gets every row for content.
const TALL: u16 = 30;

/// The blank rows on top of a terminal `height` rows tall.
fn on_top(height: u16) -> u16 {
    u16::from(height >= TALL)
}

/// The height from which a screen's parts get blank lines around them, as
/// on the design canvas; a shorter one gets every line for content.
const ROOMY: u16 = 30;

/// The rows of `area`, with the blank one over the header counted in: a part
/// of the screen is as tall for it as in a terminal without that row.
fn counted(app: &App, area: Rect) -> u16 {
    area.height + on_top(app.panes.height)
}

/// Whether the parts of a screen that has `area` get blank lines around
/// them. What you write in the prompt takes rows of the screen as it grows;
/// those count here, so that nothing on it jumps as you write on.
fn roomy(app: &App, area: Rect) -> bool {
    counted(app, area) + page_prompt::grown(app) >= ROOMY
}

/// The height from which a page has a blank row under its header's rule and
/// blank rows between its parts, and one keeps a chat's newest message off
/// the prompt's rule: a page of a terminal [`TALL`] rows tall.
const AIRY: u16 = 24;

/// Whether a page that has `area` has blank rows between its parts, with
/// what you write counted as in [`roomy`].
fn airy(app: &App, area: Rect) -> bool {
    counted(app, area) + page_prompt::grown(app) >= AIRY
}

/// The blank rows over the first of a page that has `area`: one under a
/// header's rule if it's [`airy`]. Without a header the page starts on the
/// sidebar's first row, which has its own blank one over it.
fn over_page(app: &App, area: Rect) -> u16 {
    u16::from(has_header(app) && airy(app, area))
}

/// Whether the page has a header: beside the sidebar one whose place has no
/// views has nothing to say there.
fn has_header(app: &App) -> bool {
    !app.panes.has_sidebar() || !app.views_of(&app.place_lit()).is_empty()
}

/// Blank columns left and right of a screen's text, the header's and the
/// footer's too, so every screen has one left edge. The row a list is on has
/// its mark in the second of them, and is lit from the first ([`cursor`]):
/// the mark is never against the edge of what's lit.
const MARGIN: u16 = 3;

/// `area` between its side [`MARGIN`]s: where a screen's text goes.
fn inside(area: Rect) -> Rect {
    Rect {
        x: area.x + MARGIN.min(area.width),
        width: area.width.saturating_sub(MARGIN * 2),
        ..area
    }
}

/// The width from which a screen's detail stands beside its list, not
/// under it or in its place.
const BESIDE: u16 = 110;

/// Whether a page's detail stands beside its list, as the screen is laid
/// out now.
pub fn beside(app: &App) -> bool {
    page(app).width >= BESIDE
}

/// A list `width` columns wide, the rule after it and the detail beside
/// them, in a screen's `area`. The list starts where the screen's `body`
/// does, under its name; the detail higher, under the `pad` on top.
fn list_and_detail(area: Rect, body: Rect, pad: u16, width: u16) -> [Rect; 3] {
    let [list, rule, detail] = Layout::horizontal([
        Constraint::Length(width),
        Constraint::Length(1),
        Constraint::Min(0),
    ])
    .areas(area);
    let list = Rect {
        y: body.y,
        height: body.height,
        ..list
    };
    let detail = Rect {
        y: detail.y + pad,
        height: detail.height.saturating_sub(pad),
        ..detail
    };
    [list, rule, detail]
}

/// Where scrolling the chat `by` rows ends up, as it's laid out now.
pub fn scroll_chat(app: &App, by: isize) -> chat::Scrolled {
    chat::scrolled(app, page(app), by)
}

/// The chat's place now, by the message on top even at the newest, so that
/// it stays there while more comes.
pub fn held_place(app: &App) -> Place {
    chat::held(app, page(app))
}

/// The place with `spot`'s message at the top of the chat, as it's laid out
/// now.
pub fn place_of(app: &App, spot: &Spot) -> Place {
    chat::place_of(app, page(app), spot)
}

/// The row of the chat's pane the `line` about a run's steps is on, from
/// its top; less than 0 above it. None where it isn't in the chat.
pub fn row_of_steps(app: &App, line: &Steps) -> Option<isize> {
    chat::row_of_steps(app, page(app), line)
}

/// The place with the `line` about a run's steps on `row` of the chat's
/// pane, or the last such line of its run if that one isn't there anymore.
pub fn place_with_steps(app: &App, line: &Steps, row: isize) -> Option<Place> {
    chat::place_with_steps(app, page(app), line, row)
}

/// The place with the first row of what's loaded at the top of the chat.
pub fn first_place(app: &App) -> Place {
    chat::first_place(app, page(app))
}

/// The place with what's said of older messages at the top of the chat.
pub fn place_of_older(app: &App) -> Place {
    chat::place_of_older(app, page(app))
}

/// What there is of yours above what the chat shows, as it's laid out now;
/// none where nothing goes through your messages.
pub fn above_of_yours(app: &App) -> Option<Above> {
    chat::above_of_yours(app, page(app))
}

/// The place with your next message at the top of the chat, or the newest;
/// none where nothing goes through your messages.
pub fn next_of_yours(app: &App) -> Option<Place> {
    chat::next_of_yours(app, page(app))
}

/// Whether the chat has more rows than it shows, so pgup/pgdn scroll them.
pub fn chat_scrolls(app: &App) -> bool {
    chat::scrolls(app, page(app))
}

/// Whether what's said of older messages is in view in the open chat.
pub fn older_in_view(app: &App) -> bool {
    chat::older_in_view(app, page(app))
}

/// Whether the first row of message `id` is in view in the open chat.
pub fn message_starts_in_view(app: &App, id: &str) -> bool {
    chat::message_starts_in_view(app, page(app), id)
}

/// The chat's place without blank rows above its first one, if it has any.
pub fn without_blanks(app: &App) -> Option<Place> {
    chat::without_blanks(app, page(app))
}

/// `/install`'s form as the chat shows it now: all its rows, and how many
/// the chat has room for. The keys scroll it and know its end by it, so
/// what's read is what was drawn.
pub fn install_window(app: &App) -> (usize, usize) {
    chat::install_window(app, page(app))
}

/// Which rows of what the open project is about show, as it's laid out now.
pub fn about_reading(app: &App) -> Reading {
    project::about::reading(app, page(app))
}

/// Which rows of the lit file of the open project show, as it's laid out now.
pub fn project_file_reading(app: &App) -> Reading {
    project::files::reading(app, page(app))
}

/// How much of the plan on the card shows, as it's laid out now; none where
/// no plan has the card.
pub fn plan_shows(app: &App) -> Option<Shows> {
    if app.screen == Screen::Waiting {
        waiting::plan_shows(app, page(app))
    } else {
        chat::plan_shows(app, page(app))
    }
}

/// Which rows of Waiting's open item show, as it's laid out now; none while
/// nothing waits.
pub fn waiting_reading(app: &App) -> Option<Reading> {
    waiting::reading(app, page(app))
}

/// The first row to show of Waiting's open item so that its answers are in
/// view; none while they are, as it's laid out now.
pub fn waiting_answers_from(app: &App) -> Option<usize> {
    waiting::answers_from(app, page(app))
}

/// Whether the runs' page shows the selected run's steps only in part, so
/// pgup/pgdn scroll them.
pub fn steps_scroll(app: &App) -> bool {
    runs::window(app, page(app)).is_some_and(|w| !w.fits())
}

/// Which rows of what's picked in the factory page's list show beside it or
/// in its place, as it's laid out now; none where it doesn't show.
pub fn factory_reading(app: &App) -> Option<Reading> {
    factory::reading(app, page(app))
}

/// Which rows of the selected document on the Knowledge screen show, as it's
/// laid out now.
pub fn document_reading(app: &App) -> Reading {
    knowledge::reading(app, page(app))
}

/// The columns your text has in the composer, as the screen is laid out
/// now: `↑` and `↓` move by the rows it makes there.
pub fn composer_width(app: &App) -> usize {
    page_prompt::columns(body(app))
}

/// The columns your text has in a form's field, as it's laid out now: `↑`
/// and `↓` move by the rows it makes there.
pub fn form_width(app: &App) -> usize {
    dialog::form_width(body(app))
}

/// The first of the selected run's steps shown a page on (`down`) or
/// back, as the runs' page is laid out now; `None` for the newest at the
/// bottom, which then follows new steps.
pub fn steps_paged(app: &App, down: bool) -> Option<usize> {
    runs::window(app, page(app)).and_then(|w| w.paged(down))
}

/// The first of the selected run's steps shown `by` steps on, or back when
/// it's less than 0, as the runs' page is laid out now; `None` as in
/// [`steps_paged`].
pub fn steps_moved(app: &App, by: isize) -> Option<usize> {
    runs::window(app, page(app)).and_then(|w| w.moved(by))
}

/// What `↓` (`down`) or `↑` does on the Settings screen as it's laid out
/// now: move to the next line, or read on past rows no line stands on.
pub fn settings_walk(app: &App, down: bool) -> SettingsWalk {
    settings::walk(app, page(app), down)
}

/// The Settings page's row on top once `line`, clicked on row `y`, is
/// selected, so that it stays under the pointer.
pub fn settings_top_for(app: &App, line: &Line, y: u16) -> usize {
    settings::top_for(app, page(app), line, y)
}

/// Whether the Settings screen's selected line is on screen now, so that
/// keys can act on it.
pub fn settings_picked_shown(app: &App) -> bool {
    settings::picked_shown(app, page(app))
}

/// Whether every row of the Settings screen's `line` is on screen now, why
/// something on it failed included.
pub fn settings_whole(app: &App, line: &Line) -> bool {
    settings::whole(app, page(app), line)
}

/// Keep both model draft viewports within the current Settings body.
pub fn settle_models(app: &mut App) {
    let area = page(app);
    settings::models::form::settle(app, area);
}

/// Page keys read a failed model save without changing the draft or focus.
pub fn scroll_model_error(app: &mut App, down: bool) {
    let area = page(app);
    settings::models::form::scroll_error(app, area, down);
}

/// Whether the model failure needs its page-key hint.
pub fn model_error_overflows(app: &App) -> bool {
    settings::models::form::error_overflows(app, page(app))
}

/// The screen's body in the terminal as it is now.
fn body(app: &App) -> Rect {
    let all = Rect::new(0, 0, app.panes.width, app.panes.height);
    Parts::of(app, all).body
}

/// The body without the prompt under it: what a page has of the terminal
/// as it is now.
fn page(app: &App) -> Rect {
    page_prompt::page(app, body(app))
}

/// Where the parts of the screen stand in the terminal.
struct Parts {
    /// All but the blank row on top and the footer.
    all: Rect,
    /// The sidebar and the line at its right, where there's room for it.
    sidebar: Option<[Rect; 2]>,
    /// The header and its rule, where it has something to say.
    header: Option<[Rect; 2]>,
    /// The row that names the place where the header has no room to.
    name: Rect,
    /// The screen's body, with the prompt.
    body: Rect,
    /// The footer's rule, and the footer.
    over: Rect,
    footer: Rect,
}

impl Parts {
    fn of(app: &App, area: Rect) -> Self {
        let [top, all, over, footer] = Layout::vertical([
            Constraint::Length(on_top(area.height)),
            Constraint::Min(0),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(area);
        let beside = app.panes.has_sidebar();
        let (sidebar, page) = if beside {
            let [places, line, page] = Layout::horizontal([
                Constraint::Length(sidebar::WIDTH),
                Constraint::Length(1),
                Constraint::Min(0),
            ])
            .areas(all);
            // The line between them runs from the screen's edge.
            let line = Rect {
                y: top.y,
                height: top.height + line.height,
                ..line
            };
            (Some([places, line]), page)
        } else {
            (None, all)
        };
        let has_header = has_header(app);
        let named = !beside && header::left_out(app, area.width).is_some();
        // A bot's work names it itself, beside its face.
        let named = named && app.screen != Screen::Work;
        let [line, rule, name, body] = Layout::vertical([
            Constraint::Length(u16::from(has_header)),
            Constraint::Length(u16::from(has_header)),
            Constraint::Length(u16::from(named)),
            Constraint::Min(0),
        ])
        .areas(page);
        Self {
            all,
            sidebar,
            header: has_header.then_some([line, rule]),
            name,
            body,
            over,
            footer,
        }
    }
}

pub fn draw(frame: &mut Frame<'_>, app: &App) {
    let t = Theme::shown(app.settings.colored());
    draw_in(frame, app, &t);
    solid(frame.buffer_mut());
    if let Some(selection) = app.selection.as_ref().filter(|s| !s.is_click()) {
        // What's lit is what's copied.
        for Taken { y, columns, .. } in selection.cells(frame.buffer_mut(), &app.spots) {
            let row = Rect::new(columns.start, y, columns.len().try_into().unwrap_or(0), 1);
            let row = row.intersection(frame.area());
            frame.buffer_mut().set_style(row, t.picked);
        }
    }
}

/// Leave out the characters drawn in the color they stand on, as those of
/// a [`Theme::solid`] bar are: all that could show of one is where the font
/// draws it past its cell, a notch in the bar.
fn solid(buffer: &mut Buffer) {
    for cell in &mut buffer.content {
        if cell.fg == cell.bg && cell.fg != Color::Reset {
            cell.set_symbol(" ");
        }
    }
}

/// Take what `area` shows away and leave it in `ground`. A [`Clear`] alone
/// leaves it in the terminal's own background, which may be another gray.
fn blank(frame: &mut Frame<'_>, area: Rect, ground: Style) {
    frame.render_widget(Clear, area);
    frame.buffer_mut().set_style(area, ground);
}

fn draw_in(frame: &mut Frame<'_>, app: &App, t: &Theme) {
    draw_page(frame, app, t);
    if let Some(open) = &app.dialog {
        let body = Parts::of(app, frame.area()).body;
        dialog::dialog(frame, app, open, t, body);
    }
}

fn draw_page(frame: &mut Frame<'_>, app: &App, t: &Theme) {
    app.spots.clear();
    // The TUI's own background, whatever the terminal's theme is.
    let area = frame.area();
    frame.buffer_mut().set_style(area, t.canvas);
    let parts = Parts::of(app, area);
    chrome::hrule(frame, t, parts.over);
    draw_places_and_page(frame, app, t, &parts);
    // After the page, which may say itself that a limit is reached.
    chrome::footer(frame, app, t, parts.footer);
}

/// All but the footer: the places, and the page with its header.
fn draw_places_and_page(frame: &mut Frame<'_>, app: &App, t: &Theme, parts: &Parts) {
    let area = frame.area();
    if !app.page_on_screen() {
        return sidebar::sidebar(frame, app, t, parts.all);
    }
    if let Some([line, rule]) = parts.header {
        if parts.sidebar.is_some() {
            header::beside(frame, app, t, line, rule);
        } else {
            header::alone(frame, app, t, line, rule);
        }
    }
    if let Some(name) = header::left_out(app, area.width).filter(|_| parts.name.height > 0) {
        rows::paint(frame, parts.name, &[Row::text(MARGIN, name, t.strong)]);
    }
    let foot = Rect {
        x: parts.body.x,
        width: parts.body.width,
        ..parts.over
    };
    draw_body(frame, app, t, [parts.body, foot]);
    // Last, so that its line meets the rules of the page.
    if let Some([places, line]) = parts.sidebar {
        sidebar::sidebar(frame, app, t, places);
        chrome::edge(frame, line);
    }
}

/// The screen in its `body`, over the `footer`'s rule.
fn draw_body(frame: &mut Frame<'_>, app: &App, t: &Theme, [body, footer]: [Rect; 2]) {
    if app.nothing_to_show() {
        let pad = over_page(app, body);
        let mut rows = vec![Row::blank(); usize::from(pad)];
        rows.push(Row::text(MARGIN, "No factory yet.", t.strong));
        rows.push(Row::text(
            MARGIN,
            "`new` in `factory` asks what it needs to make one.",
            t.muted,
        ));
        rows::paint(frame, body, &rows);
        return;
    }
    if let Some(form) = app.new_factory_form() {
        return new_factory::new_factory(frame, app, form, t, body);
    }
    let parts = [body, footer];
    page_prompt::over(frame, app, t, parts, |frame, page| match app.screen {
        Screen::Chat | Screen::Card => chat::chat(frame, app, t, page),
        Screen::Project => project::project(frame, app, t, page),
        Screen::ProjectFiles => project::files::files(frame, app, t, page),
        Screen::About => project::about::about(frame, app, t, page),
        Screen::Factory => factory::factory(frame, app, t, page),
        Screen::Knowledge => knowledge::knowledge(frame, app, t, page),
        Screen::Waiting => waiting::waiting(frame, app, t, page),
        Screen::Work => work::work(frame, app, t, page),
        Screen::Memory => memory::memory(frame, app, t, page),
        Screen::Settings => settings::settings(frame, app, t, page),
    });
}

#[cfg(test)]
pub(crate) mod tests;
