//! A bot's page ("A bot's work" in docs/design/sidebar-screens.md): its face
//! beside what it works on in every project. What's at work says what the bot
//! wrote last there and what it did, and what failed the same; anything else
//! is one row.

use super::chat::told;
use super::panes::Listing;
use super::project::{state_now, style_of, unread};
use super::rows::{Row, paint};
use super::text::{tail_cut, wrap};
use super::words::{EDGE, HANG};
use super::{MARGIN, Theme, airy, avatar, lit};
use crate::tui::app::App;
use crate::tui::spots::{List, Listed};
use crate::tui::work::{Item, Standing, Task, of_run};
use forge::cards::{State, column};
use forge::columns::wide;
use forge::faces::Eyes;
use forge::text::{clean, one_line};
use forge_proto::{RunStatus, RunSummary};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::Span;

/// The width of the page from which the face stands beside the list.
const WITH_FACE: u16 = 80;
/// Where the list starts beside the face. It has a margin of its own, so its
/// words stand two columns after the face.
const FACE: u16 = 8;
/// The widest a row is.
const WIDEST: u16 = 100;
/// The most rows of what the bot wrote last.
const SAID: usize = 3;
/// How much further in what a run did stands.
const SET_IN: u16 = 2;

pub(super) fn work(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let top = u16::from(airy(app, area));
    let area = Rect {
        y: area.y + top,
        height: area.height.saturating_sub(top),
        ..area
    };
    let bot = &app.work.bot;
    let eyes = if app.works(bot) || app.bot_that_loads().is_some() {
        avatar::looking(app)
    } else {
        Eyes::Open
    };
    let beside = area.width >= WITH_FACE;
    let mut listing = Listing::unpicked(Vec::new());
    let place = if beside {
        Rect {
            x: area.x + FACE,
            width: area.width - FACE,
            ..area
        }
    } else {
        let bold = avatar::hue(app, t, bot).add_modifier(Modifier::BOLD);
        let name = Span::styled(format!(" {}", clean(bot)), bold);
        let face = avatar::small(app, t, bot, eyes);
        listing.held.push(Row::new(MARGIN, vec![face, name]));
        area
    };
    fill(&mut listing, app, t, place.width);
    listing.draw(frame, app, t, List::Work, place);
    if beside {
        // Over the list, whose first column is the face's last.
        let face = avatar::big(app, t, bot, eyes);
        paint(frame, area, &face.map(|row| Row::new(MARGIN, vec![row])));
    }
}

/// Put what the bot works on in `listing`, in a pane `width` wide.
fn fill(listing: &mut Listing, app: &App, t: &Theme, width: u16) {
    let text = width.saturating_sub(MARGIN * 2).clamp(1, WIDEST);
    let places = app.work_of_bot();
    if places.is_empty() {
        listing.rows = nothing(app, t, text.into());
        return;
    }
    let drawn = Drawn {
        app,
        t,
        text: text.into(),
    };
    let at = app.work_at();
    listing.spare = 1;
    let put = |listing: &mut Listing, item: Item, times: usize, rows: Vec<Row>| {
        let from = listing.rows.len();
        let own = from..from + rows.len();
        listing.lines.extend(vec![own; times]);
        let is_lit = at.as_ref() == Some(&item);
        let rows = if is_lit {
            lit(app, t, rows, width)
        } else {
            rows
        };
        let on = |row: Row| row.on(Listed::Work(item.clone()));
        listing.rows.extend(rows.into_iter().map(on));
        if is_lit {
            listing.picked = from..listing.rows.len();
        }
    };
    for (n, place) in places.iter().enumerate() {
        listing.rows.extend((n > 0).then(Row::blank));
        let name = place.project.map_or_else(|| "factory".into(), clean);
        listing.rows.push(Row::text(MARGIN, name, t.muted));
        let mut above = None;
        for task in &place.tasks {
            let rows = drawn.task(*task);
            let this = (part(task.standing()), rows.len() > 1);
            let apart = above.is_some_and(|(part, tall)| part != this.0 || tall || this.1);
            listing.rows.extend(apart.then(Row::blank));
            above = Some(this);
            put(listing, task.item(), 1, rows);
        }
        if place.more > 0 {
            let rest = Row::text(MARGIN, format!("↓ {} more", place.more), t.muted);
            put(listing, place.of_the_rest(), place.more, vec![rest]);
        }
    }
    // Its runs are known without the cards, and aren't all it works on.
    if app.board.info.is_none() {
        listing.rows.push(Row::blank());
        listing.rows.extend(unread(app, t, text.into()));
    }
}

/// What stands for a list that's empty: why it isn't loaded, or what will be
/// there.
fn nothing(app: &App, t: &Theme, width: usize) -> Vec<Row> {
    if app.board.info.is_none() {
        return unread(app, t, width);
    }
    let says = format!("What {} works on stands here.", clean(&app.work.bot));
    let lines = wrap(&says, width).into_iter();
    lines.map(|line| Row::text(MARGIN, line, t.muted)).collect()
}

/// The parts of a project's list that a blank row stands between.
fn part(standing: Standing) -> u8 {
    match standing {
        Standing::AtWork | Standing::Stopped => 0,
        Standing::Ready | Standing::Backlog => 1,
        Standing::Done => 2,
    }
}

/// What a task is drawn with, its words `text` columns wide.
struct Drawn<'a> {
    app: &'a App,
    t: &'a Theme,
    text: usize,
}

impl Drawn<'_> {
    fn task(&self, task: Task<'_>) -> Vec<Row> {
        let mut rows = vec![self.first(task)];
        let Some(run) = self.app.run_of_task(task) else {
            return rows;
        };
        let stopped = matches!(run.status, RunStatus::Failed | RunStatus::Interrupted);
        match task.standing() {
            Standing::AtWork => {
                rows.extend(self.said(run));
                rows.extend(self.did(run));
                rows.extend(self.command(run));
            }
            Standing::Stopped if stopped => {
                rows.extend(self.said(run));
                rows.extend(self.did(run));
            }
            _ => {}
        }
        rows
    }

    /// `#83 Semicolons, not commas          ● working`: the title is cut, not
    /// the number nor how it stands.
    fn first(&self, task: Task<'_>) -> Row {
        let (app, t) = (self.app, self.t);
        let (number, title, state) = match task {
            Task::Card(card) => (
                Some(card.number),
                one_line(&card.title),
                state_now(app, card),
            ),
            Task::Answer { number, card, run } => {
                let title = card.map(|card| one_line(&card.title));
                (Some(number), title.unwrap_or_default(), Some(of_run(run)))
            }
            Task::Run(run) => {
                let name = run
                    .routine
                    .as_deref()
                    .map_or_else(|| "chat".into(), one_line);
                (None, name, Some(of_run(run)))
            }
        };
        let number = number.map(|number| format!("#{number}"));
        let number = number.unwrap_or_default();
        let done = task.standing() == Standing::Done;
        let words = if done { t.muted } else { t.text };
        let (says, style) = match (&state, task) {
            (Some(state), _) => (self.says(state), style_of(state, t)),
            (None, Task::Card(card)) => (column(&card.place().column), t.muted),
            (None, Task::Answer { .. } | Task::Run(_)) => (String::new(), t.muted),
        };
        let title = if number.is_empty() {
            title
        } else {
            format!(" {title}")
        };
        let taken = wide(&number) + wide(&says) + 2;
        let title = tail_cut(&title, self.text.saturating_sub(taken));
        let used = wide(&number) + wide(&title) + wide(&says);
        let spans = vec![
            Span::styled(number, words.add_modifier(Modifier::UNDERLINED)),
            Span::styled(title, words),
            Span::raw(" ".repeat(self.text.saturating_sub(used))),
            Span::styled(says, style),
        ];
        Row::new(MARGIN, spans)
    }

    fn says(&self, state: &State) -> String {
        if self.app.details.shown() {
            state.words()
        } else {
            state.overview()
        }
    }

    /// What the bot wrote last there, behind the edge its words have.
    fn said(&self, run: &RunSummary) -> Vec<Row> {
        let t = self.t;
        let said = run.said.as_deref().map(clean).unwrap_or_default();
        let words: Vec<&str> = said.split_whitespace().collect();
        if words.is_empty() {
            return Vec::new();
        }
        let room = self.text.saturating_sub(2).max(1);
        let mut lines = wrap(&words.join(" "), room);
        if lines.len() > SAID {
            lines.truncate(SAID);
            let last = lines.pop().unwrap_or_default();
            lines.push(tail_cut(&format!("{last} …"), room));
        }
        let edged = |line| {
            let edge = Span::styled(format!("{EDGE} "), t.muted);
            Row::new(MARGIN, vec![edge, Span::styled(line, t.text)])
        };
        lines.into_iter().map(edged).collect()
    }

    /// What the run did, by kind, and what failed.
    fn did(&self, run: &RunSummary) -> Option<Row> {
        let app = self.app;
        let calls: Vec<_> = app.activity.between(&run.id, i64::MIN, None).collect();
        let room = self.text.saturating_sub(SET_IN.into());
        let row = told(app, &calls, 0, self.t, room).filter(|_| !calls.is_empty())?;
        let more = usize::from((MARGIN + SET_IN).saturating_sub(HANG));
        Some(row.after([Span::raw(" ".repeat(more))]))
    }

    /// Its newest command, in one row.
    fn command(&self, run: &RunSummary) -> Option<Row> {
        let calls = self.app.activity.between(&run.id, i64::MIN, None);
        let last = calls.filter(|call| call.verb == "run").last()?;
        let room = self.text.saturating_sub(usize::from(SET_IN) + 2);
        let line = format!("$ {}", tail_cut(&one_line(&last.target), room));
        Some(Row::text(MARGIN + SET_IN, line, self.t.muted))
    }
}

#[cfg(test)]
mod tests;
