//! One thing that waits on you, on Waiting: a row that says who, in which
//! project and on which card, and under it what it wants and the keys that
//! answer it. The lit one stands on a ground of its own.

use super::go_on;
use super::quoted::with_its_message;
use super::{PAD, SET_IN};
use crate::tui::app::App;
use crate::tui::spots::Listed;
use crate::tui::view::Theme;
use crate::tui::view::ask::{KEY, PICKED, SET_APART, UNPICKED, WAITS};
use crate::tui::view::avatar::{self, Look};
use crate::tui::view::cursor::Cursor;
use crate::tui::view::rows::Row;
use crate::tui::view::text::{tail_cut, wrap, wrap_styled};
use crate::tui::waiting::Item;
use forge::columns::wide;
use forge::text::{card_of, clean, one_line};
use forge_proto::LEAD_CHAT;
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;

/// Who the asks are from that no bot makes.
const FORGE: &str = "forge";

/// Forge's own words for what no ask's card says.
struct Said<'a> {
    /// What it is.
    title: &'a str,
    /// What its keys act on, in one row.
    about: Option<&'a str>,
    /// What's to know of it.
    explains: &'a [&'a str],
    /// What each of its keys does.
    keys: &'a [(&'a str, &'a str)],
}

/// What an item is drawn with: whether it's the one the page is on, and how
/// wide.
pub(super) struct Drawn<'a> {
    app: &'a App,
    t: &'a Theme,
    /// What's on it is on the page's ground, unless it's lit.
    own: Theme,
    item: Item,
    /// How it shows that the page is on it; none if it's another one.
    on_it: Option<Cursor>,
    width: u16,
}

impl<'a> Drawn<'a> {
    /// `item` in rows `width` wide; the page is on it if it's `picked`.
    pub fn new(app: &'a App, t: &'a Theme, item: Item, picked: bool, width: u16) -> Self {
        let on_it = picked.then(|| Cursor::on_page(app));
        let mut own = *t;
        if on_it != Some(Cursor::Lit) {
            own.panel = Style::new();
        }
        Self {
            app,
            t,
            own,
            item,
            on_it,
            width,
        }
    }

    /// Whether the keys are on it.
    fn lit(&self) -> bool {
        self.on_it == Some(Cursor::Lit)
    }

    /// Its first row alone.
    pub fn head(&self) -> Row {
        let (app, t) = (self.app, self.t);
        let who = app.who_waits(self.item).unwrap_or(FORGE);
        let mut spans = vec![match self.on_it {
            Some(cursor) => Span::styled(PICKED, cursor.mark(t)),
            None => Span::raw(UNPICKED),
        }];
        if app.bots.iter().any(|bot| bot.id == who) {
            spans.extend(avatar::named(app, t, who, Look::Still));
        } else {
            let bold = t.text.add_modifier(Modifier::BOLD);
            spans.push(Span::styled(format!("    {}", clean(who)), bold));
        }
        let used: usize = spans.iter().map(Span::width).sum();
        let room = usize::from(self.width.saturating_sub(PAD)).saturating_sub(used);
        spans.extend(self.stands(room));
        let row = Row::new(0, spans);
        self.finished(match self.on_it {
            Some(cursor) => row.fill(0, self.width, cursor.ground(t)),
            None => row,
        })
    }

    /// Where it arose, after who it's from: its card's title is cut to the
    /// `room`, the project and the number aren't.
    fn stands(&self, room: usize) -> Vec<Span<'static>> {
        let (app, t) = (self.app, self.t);
        let Some(place) = app.arose_in(self.item) else {
            return Vec::new();
        };
        let Some(card) = card_of(place) else {
            let place = if place == LEAD_CHAT {
                "factory".into()
            } else {
                clean(place)
            };
            return vec![Span::styled(
                tail_cut(&format!(" · {place}"), room),
                t.muted,
            )];
        };
        let mut spans = Vec::new();
        if let Some(project) = app.board.project_of(card) {
            spans.push(Span::styled(format!(" · {}", clean(project)), t.muted));
        }
        spans.push(Span::styled(" · ", t.muted));
        spans.push(Span::styled(
            format!("#{card}"),
            t.text.add_modifier(Modifier::UNDERLINED),
        ));
        let used: usize = spans.iter().map(Span::width).sum();
        if let Some(title) = self.title(card) {
            let title = tail_cut(&format!(" {title}"), room.saturating_sub(used));
            spans.push(Span::styled(title, t.text));
        }
        spans
    }

    /// The title of `card`, as its board or the run says it.
    fn title(&self, card: u64) -> Option<String> {
        let app = self.app;
        let on_board = app.board.card(card).map(|card| card.title.as_str());
        let of_run = || {
            let run = match self.item {
                Item::Ask(id) => app.asks.get(id)?.run?,
                Item::Run(run) | Item::Starting(run) => run,
                Item::GoOn => return None,
            };
            app.run_numbered(run)?.card_title.as_deref()
        };
        on_board.or_else(of_run).map(one_line)
    }

    /// All of it, in at most `most` rows.
    pub fn whole(&self, most: usize) -> Vec<Row> {
        let mut rows = vec![self.head()];
        let room = most.saturating_sub(1);
        let mut under = self.under(room);
        under.truncate(room);
        rows.extend(under.into_iter().map(|row| self.set_in(row)));
        rows
    }

    /// What stands under its first row.
    fn under(&self, most: usize) -> Vec<Row> {
        let app = self.app;
        let width = self.width.saturating_sub(SET_IN);
        match self.item {
            Item::Ask(id) if app.asks.answering(id) => {
                vec![Row::text(PAD, "answering…", self.t.muted)]
            }
            Item::Ask(id) => app.asks.get(id).map_or_else(Vec::new, |ask| {
                with_its_message(app, &self.own, ask, width, most)
            }),
            Item::GoOn => {
                let title = format!("Claude's limit has reset: {}", go_on::question(app));
                let which = go_on::which(app, usize::from(width.saturating_sub(PAD * 2)));
                let said = Said {
                    title: &title,
                    about: Some(&which),
                    explains: &[],
                    keys: &[("y", "go on")],
                };
                self.said(&said, most)
            }
            Item::Starting(run) => {
                let started = format!("Run #{run} has started Claude Code, which says nothing.");
                let said = Said {
                    title: "isn't started yet",
                    about: None,
                    explains: &[&started, forge::runs::DOESNT_START],
                    keys: &[("^c", "stop it")],
                };
                self.said(&said, most)
            }
            Item::Run(run) => {
                let says = format!(
                    "Run #{run} stopped when Forge did. Resuming goes on from its last finished \
                     step; a step that may have run shows as unknown on the factory's runs. \
                     Discarding ends it."
                );
                let said = Said {
                    title: "was interrupted",
                    about: None,
                    explains: &[&says],
                    keys: &[("r", "resume it"), ("d", "discard it")],
                };
                self.said(&said, most)
            }
        }
    }

    /// Forge's own words in at most `most` rows. What explains them gives way
    /// from its end where they don't all fit, and `…` says so.
    fn said(&self, said: &Said<'_>, most: usize) -> Vec<Row> {
        let t = self.t;
        let width = self.width.saturating_sub(SET_IN);
        let room = usize::from(width.saturating_sub(PAD * 2)).max(10);
        let beside = PAD + u16::try_from(wide(WAITS)).unwrap_or(0);
        let mut rows = Vec::new();
        let lines = wrap_styled(&[(said.title, t.strong)], room - wide(WAITS));
        for (at, line) in lines.into_iter().enumerate() {
            rows.push(if at == 0 {
                let waits = Span::styled(WAITS, t.accent);
                Row::new(PAD, std::iter::once(waits).chain(line.spans).collect())
            } else {
                Row::new(beside, line.spans)
            });
        }
        rows.extend(said.about.map(|about| Row::text(PAD, about, t.muted)));

        let explains = said.explains.iter();
        let mut explains: Vec<String> = explains.flat_map(|says| wrap(says, room)).collect();
        let left = most.saturating_sub(rows.len() + said.keys.len());
        if explains.len() > left {
            explains.truncate(left);
            match (explains.last_mut(), rows.last_mut()) {
                (Some(last), _) => *last = tail_cut(&format!("{last}…"), room),
                (None, Some(title)) => title.line.spans.push(Span::styled(" …", t.muted)),
                (None, None) => {}
            }
        }
        let explains = explains.into_iter();
        rows.extend(explains.map(|line| Row::text(PAD, line, t.muted)));

        let key_style = if self.lit() {
            t.accent.add_modifier(Modifier::BOLD)
        } else {
            t.muted
        };
        let apart = if width < SET_APART { "" } else { UNPICKED };
        rows.extend(said.keys.iter().map(|(key, does)| {
            let spans = vec![
                Span::raw(apart),
                Span::styled(format!("{key:<KEY$}"), key_style),
                Span::styled((*does).to_string(), t.text),
            ];
            Row::new(PAD, spans)
        }));
        rows
    }

    /// A row under the first one: further in than it, behind the edge that
    /// the lit one has where nothing is told by color.
    fn set_in(&self, row: Row) -> Row {
        let edge = if self.lit() { self.t.edge } else { "" };
        let blank = " ".repeat(usize::from(SET_IN) - wide(edge));
        self.finished(row.after([Span::styled(edge, self.t.muted), Span::raw(blank)]))
    }

    /// The row on the lit item's ground, if this is that; a click lights it.
    fn finished(&self, row: Row) -> Row {
        let row = if self.lit() {
            row.over(self.width, self.t.panel)
        } else {
            row
        };
        row.on_the_rest(Listed::Item(self.item))
    }
}
