//! One thing that waits on you, on Waiting: a row that says who and on which
//! card, and at its right what it asks. The open one has under that row what
//! it wants and the keys that answer it, on a ground of its own while they
//! do.

use super::go_on;
use super::quoted::with_its_message;
use super::wants::{ANSWERING, unsaid, wants};
use super::{PAD, SET_IN};
use crate::tui::app::App;
use crate::tui::spots::Listed;
use crate::tui::view::Theme;
use crate::tui::view::ask::{KEY, PICKED, SET_APART, UNPICKED, WAITS, done_in_waiting};
use crate::tui::view::avatar::{self, Look};
use crate::tui::view::cursor::Cursor;
use crate::tui::view::rows::Row;
use crate::tui::view::text::{tail_cut, wrap, wrap_styled};
use crate::tui::waiting::Item;
use forge::columns::wide;
use forge::text::{card_of, clean, one_line};
use forge_proto::{Ask, LEAD_CHAT};
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;
use std::ops::Range;

/// Who the asks are from that no bot makes.
const FORGE: &str = "forge";
/// The blank columns before what an item asks, at least.
const APART: usize = 2;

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

/// What stands under an open item's first row.
pub(super) struct Under {
    pub rows: Vec<Row>,
    /// Those of its answers, where they can be read past.
    pub answers: Option<Range<usize>>,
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

    /// All there is of it while another one is open: who, where, and at the
    /// right what it asks.
    pub fn folded(&self) -> Row {
        self.first(wants(self.app, self.t, self.item))
    }

    /// Its first row, with what it `asks` at the right. Its title or its
    /// chat's name gives way to that first, then its bot's name. A card's
    /// number doesn't.
    fn first(&self, asks: Vec<Span<'static>>) -> Row {
        let t = self.t;
        let mark = match self.on_it {
            Some(cursor) => Span::styled(PICKED, cursor.mark(t)),
            None => Span::raw(UNPICKED),
        };
        let across = |spans: &[Span<'_>]| spans.iter().map(Span::width).sum::<usize>();
        let asks_wide = across(&asks);
        let apart = if asks_wide > 0 { APART } else { 0 };
        let all = usize::from(self.width.saturating_sub(PAD)).saturating_sub(mark.width());
        let room = all.saturating_sub(asks_wide + apart);
        let (number, words) = self.stands();
        let mut left = self.who(room.saturating_sub(across(&number)));
        left.extend(number);
        if let Some(words) = words {
            let room = room.saturating_sub(across(&left));
            let shown = tail_cut(&words.content, room);
            // Less than a letter of it says nothing.
            let shown = Some(shown).filter(|shown| wide(shown) <= room && room > 2);
            left.extend(shown.map(|shown| Span::styled(shown, words.style)));
        }
        if asks_wide > 0 {
            let blank = all.saturating_sub(across(&left) + asks_wide);
            left.push(Span::raw(" ".repeat(blank)));
            left.extend(asks);
        }
        left.insert(0, mark);
        let row = Row::new(0, left);
        self.finished(match self.on_it {
            Some(cursor) => row.fill(0, self.width, cursor.ground(t)),
            None => row,
        })
    }

    /// Whom it's from, in at most `room` columns.
    fn who(&self, room: usize) -> Vec<Span<'static>> {
        let (app, t) = (self.app, self.t);
        let who = app.who_waits(self.item).unwrap_or(FORGE);
        let [face, name] = if app.bots.iter().any(|bot| bot.id == who) {
            avatar::named(app, t, who, Look::Still)
        } else {
            let bold = t.text.add_modifier(Modifier::BOLD);
            let name = Span::styled(format!(" {}", clean(who)), bold);
            [Span::raw("   "), name]
        };
        let shown = tail_cut(&name.content, room.saturating_sub(face.width()).max(1));
        vec![face, Span::styled(shown, name.style)]
    }

    /// Where it arose, after whom it's from: a card's number, and what gives
    /// way after it, the card's title or the chat's name.
    fn stands(&self) -> (Vec<Span<'static>>, Option<Span<'static>>) {
        let t = self.t;
        let Some(place) = self.app.arose_in(self.item) else {
            return (Vec::new(), None);
        };
        let Some(card) = card_of(place) else {
            let place = if place == LEAD_CHAT {
                "factory".into()
            } else {
                clean(place)
            };
            return (
                Vec::new(),
                Some(Span::styled(format!(" · {place}"), t.muted)),
            );
        };
        let number = t.text.add_modifier(Modifier::UNDERLINED);
        let number = vec![
            Span::styled(" · ", t.muted),
            Span::styled(format!("#{card}"), number),
        ];
        let title = self.title(card);
        let title = title.map(|title| Span::styled(format!(" {title}"), t.text));
        (number, title)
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

    /// Its first row while it's open: what it asks stands under it, and only
    /// a warning that doesn't is at the right.
    pub fn head(&self) -> Row {
        let warns = unsaid(self.app, self.t, self.item);
        self.first(warns.into_iter().collect())
    }

    /// What stands under its first row, in at most `most` rows if it can
    /// give way that far: whether a card is done can't always.
    pub fn under(&self, most: usize) -> Under {
        let app = self.app;
        if let Item::Ask(id) = self.item
            && !app.asks.answering(id)
            && let Some(ask) = app.asks.get(id)
            && let Ask::Done(done) = &ask.ask
        {
            let width = self.width.saturating_sub(SET_IN);
            let asked = done_in_waiting(app, ask, done, &self.own, width, most);
            return Under {
                rows: asked.rows,
                answers: Some(asked.answers),
            };
        }
        let mut rows = self.cut_to(most);
        rows.truncate(most);
        Under {
            rows,
            answers: None,
        }
    }

    fn cut_to(&self, most: usize) -> Vec<Row> {
        let app = self.app;
        let width = self.width.saturating_sub(SET_IN);
        match self.item {
            Item::Ask(id) if app.asks.answering(id) => {
                vec![Row::text(PAD, ANSWERING, self.t.muted)]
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
    pub fn set_in(&self, row: Row) -> Row {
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
