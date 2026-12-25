//! The prompt (spec §17.3, mockup `FactoryPrompt`): the composer at the
//! foot of every screen, the chat's too, between a rule of its own and the
//! footer's. Set into its rule are who a message would start or what came
//! of the last one, at the left, and at the right the card or run a message
//! from this page is about. A screen is as much shorter as the prompt is
//! tall, and what's read of its layout is read of that shorter screen.
//! Hidden (`App::prompt_shown`), the screen has all of the body.

use super::chrome::hrule;
use super::routines::failure;
use super::text::tail_cut;
use super::{Theme, avatar, chat, compose, confirm, inside, links, palette};
use crate::tui::app::{App, Focus};
use crate::tui::card_page::Stage;
use crate::tui::page_prompt::{About, Said};
use crate::tui::spots::Pane;
use crate::tui::to_card::Does;
use forge::columns::wide;
use forge::text::{at_place, clean, place as chat_name};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::Clear;

/// The fewest columns between two things said on its rule: a blank beside
/// each, and rule between those.
const APART: usize = 3;
/// The rows of the prompt with one row of text in it and a blank one over
/// it and under it: its rule, and those three.
const PADDED: u16 = 4;

/// A screen's body, from the top.
struct Parts {
    page: Rect,
    /// The prompt's rule, and what's said on it.
    rule: Rect,
    /// Its rows under that, from edge to edge.
    composer: Rect,
    /// The blank rows in it over your text, and as many under it.
    pad: u16,
}

impl Parts {
    /// The parts of `body`; none where no prompt is drawn.
    fn of(app: &App, body: Rect) -> Option<Self> {
        if !app.prompt_shown() {
            return None;
        }
        // Blank rows only where the page has its own beside them. What you
        // write doesn't decide it, so your text stays where it is as you
        // write on.
        let pad = u16::from(body.height >= super::ROOMY + PADDED);
        let tall = compose::rows(app, inside(body).width, body.height) + 2 * pad;
        let [page, rule, composer] = Layout::vertical([
            Constraint::Min(0),
            Constraint::Length(1),
            Constraint::Length(tall),
        ])
        .areas(body);
        Some(Self {
            page,
            rule,
            composer,
            pad,
        })
    }
}

/// The rows what you write takes in the prompt now, more than the one it
/// always has.
pub(super) fn grown(app: &App) -> u16 {
    if !app.prompt_shown() {
        return 0;
    }
    let body = super::body(app);
    compose::rows(app, inside(body).width, body.height) - 1
}

/// What a screen has of its `body`.
pub(super) fn page(app: &App, body: Rect) -> Rect {
    Parts::of(app, body).map_or(body, |parts| parts.page)
}

/// The columns your text has in the prompt of a screen with this `body`.
pub(super) fn columns(body: Rect) -> usize {
    compose::columns(inside(body).width)
}

/// Draw a screen's `body`: with `page`, what the screen shows, and the
/// prompt under it unless it's hidden.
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
    // First, so a line down the screen can join it.
    hrule(frame, t, parts.rule);
    app.spots.pane(parts.composer, Pane::Prompt);
    page(frame, parts.page);
    if let Some(list) = app.completion() {
        let listed = palette::palette(frame, app, &list, t, inside(parts.page));
        beside(frame, parts.page, listed);
    }
    let writing = app.focus == Focus::Typing;
    let width = usize::from(columns_of(parts.rule));
    // What stands at the right is never what gives way: you'd send a message
    // to a card you can't see named, or miss what the chat says below.
    let about = app.page_about().filter(|_| writing);
    let about = about.and_then(About::picked);
    let right = match &about {
        Some(about) => about.chars().count(),
        // Its words have a blank each side already.
        None if says_something(app) => {
            chat::newer(app, t, parts.page).map_or(0, |words| words.width().saturating_sub(1))
        }
        None => 0,
    };
    let room = match right {
        0 => width,
        right => width.saturating_sub(right + APART),
    };
    if let Some(said) = said(app, t, writing, room).map(set_in) {
        let at = place(parts.rule, 0, &said);
        links::note_links_in(app, t, at, &said);
        frame.render_widget(said, at);
    }
    if let Some(about) = about {
        let from = width.saturating_sub(about.chars().count());
        let about = set_in(Line::styled(about, t.strong));
        frame.render_widget(&about, place(parts.rule, from, &about));
    }
    compose::compose(frame, app, t, inside(parts.composer), parts.pad);
}

/// Blank the margins of `page` beside a list over it, where a rule's ends
/// or a picked card's mark would stand alone.
fn beside(frame: &mut Frame<'_>, page: Rect, listed: Rect) {
    let left = Rect {
        x: page.x,
        width: listed.x.saturating_sub(page.x),
        ..listed
    };
    let right = Rect {
        x: listed.right(),
        width: page.right().saturating_sub(listed.right()),
        ..listed
    };
    frame.render_widget(Clear, left);
    frame.render_widget(Clear, right);
}

/// The columns the prompt's rule has for words: those the composer's text
/// has.
fn columns_of(rule: Rect) -> u16 {
    inside(rule).width
}

/// What the prompt's rule says of the message you confirm, or of the last
/// one you sent.
fn said(app: &App, t: &Theme, writing: bool, width: usize) -> Option<Line<'static>> {
    let starts = confirm::line(app, t, width).filter(|_| writing);
    let came = || app.page_said().map(|said| came_of_it(app, t, said, width));
    let does = || {
        let does = app.does_on_card().filter(|_| writing)?;
        Some(Line::styled(tail_cut(&clean(&does), width), t.muted))
    };
    starts.or_else(came).or_else(does)
}

/// Whether the rule may have words at its left, beside those at its right.
fn says_something(app: &App) -> bool {
    app.composer.plan().is_some() || app.page_said().is_some() || app.card_page().is_some()
}

/// `words` with the blank each side that sets them into the rule.
fn set_in(mut words: Line<'static>) -> Line<'static> {
    words.spans.insert(0, Span::raw(" "));
    words.spans.push(Span::raw(" "));
    words
}

/// Where `words`, [`set_in`] the `rule`, stand: their text `from` columns
/// after the edge of the composer's.
fn place(rule: Rect, from: usize, words: &Line<'_>) -> Rect {
    let from = u16::try_from(from).unwrap_or(u16::MAX);
    let at = Rect {
        x: inside(rule).x.saturating_add(from).saturating_sub(1),
        width: u16::try_from(words.width()).unwrap_or(u16::MAX),
        ..rule
    };
    at.intersection(rule)
}

/// What came of the last message sent from here.
fn came_of_it(app: &App, t: &Theme, said: &Said, width: usize) -> Line<'static> {
    let (channel, posted) = match said {
        Said::Refused(why) => {
            let (why, style) = failure(why, t);
            return Line::styled(tail_cut(&why, width), style);
        }
        // The place first: a narrow window cuts the reason.
        Said::NotSent { channel, why } => {
            let at = at_place(channel, &app.leads_chat());
            let (says, style) = failure(&format!("not sent, it's {at}: {why}"), t);
            return Line::styled(tail_cut(&says, width), style);
        }
        Said::Wrong(what) => return Line::styled(tail_cut(&clean(what), width), t.bad),
        Said::OnCard { card, does } => return on_its_card(app, t, *card, does, width),
        Said::Gone { card, project } => {
            let gone = format!("#{card} is no longer in {}", clean(project));
            return Line::styled(tail_cut(&gone, width), t.muted);
        }
        Said::Sent { channel, posted } => (channel, posted),
    };
    let place = chat_name(channel, &app.leads_chat());
    let mut spans = Vec::new();
    for (i, bot) in posted.bots.iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled(", ", t.muted));
        }
        spans.extend(name(app, t, bot));
    }
    // Whom it only called the roll of may have nothing to say.
    let mut rest = match (posted.bots.as_slice(), posted.asked.as_slice()) {
        ([], []) => format!("It's in {place}, and starts no bot"),
        ([_], []) => format!(" is on it · its answer is in {place}"),
        (_, []) => format!(" are on it · their answers are in {place}"),
        ([], [bot]) => format!("asked {} · any answer is in {place}", app.shown_as(bot)),
        ([], all) => format!("asked all {} · any answers are in {place}", all.len()),
        ([_], more) => format!(
            " is on it · asked {} more · any answers are in {place}",
            more.len()
        ),
        (_, more) => format!(
            " are on it · asked {} more · any answers are in {place}",
            more.len()
        ),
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

/// A bot's spark and its name, in its hue.
fn name(app: &App, t: &Theme, bot: &str) -> [Span<'static>; 2] {
    let bold = avatar::hue(app, t, bot).add_modifier(Modifier::BOLD);
    [
        avatar::mark(app, t, bot),
        Span::styled(format!(" {}", app.shown_as(bot)), bold),
    ]
}

/// What came of a message that stands on `card`, whose number opens it: the
/// first way to say it that fits `width` columns, and at least where it is.
fn on_its_card(app: &App, t: &Theme, card: u64, does: &Does, width: usize) -> Line<'static> {
    let here = format!("It's on #{card}");
    let (bot, ways) = match does {
        Does::Starts(bot) => {
            let whole = format!(" is on it · its answer is on #{card}");
            (Some(bot), vec![whole, format!(" is on #{card}")])
        }
        Does::Workflow(note) => (
            None,
            vec![clean(note), format!("a workflow works on #{card}")],
        ),
        Does::Waits(_) => {
            let whole = format!("It waits on #{card} until its work ends");
            (None, vec![whole, format!("It waits on #{card}")])
        }
        Does::Another(note) => (None, note.iter().map(|note| clean(note)).collect()),
    };
    let line = |bot: Option<&String>, says: &str| {
        let mut spans = Vec::from_iter(bot.map(|bot| name(app, t, bot))).concat();
        spans.extend(links::linked_in(app, (says, t.muted), t, wide(says)));
        Line::from(spans)
    };
    let mut ways = ways.iter().map(|says| line(bot, says));
    let fits = ways.find(|line| line.width() <= width);
    fits.unwrap_or_else(|| line(None, &here))
}

/// What you could write under a page, while nothing is: on a board with no
/// card, what brings it one.
pub(super) fn placeholder(app: &App, about: About) -> String {
    if app.saying_whats_missing().is_some() {
        return "What's missing?".into();
    }
    if let About::Card(card) = about {
        return on_card(app, app.stage(card));
    }
    let card = if app.on_bare_board() {
        " for a card"
    } else {
        ""
    };
    let Some(lead) = app.lead().map(|lead| app.shown_as(lead)) else {
        return format!("@ a bot to ask it{card}");
    };
    if about == About::Projects {
        return for_something(app, &lead);
    }
    let picked = about.picked().map(|picked| format!(" about {picked}"));
    let of = picked.unwrap_or_else(|| card.into());
    if app.bots.len() == 1 {
        return format!("Ask {lead}{of}");
    }
    format!("Ask {lead}{of} · @ another bot")
}

/// What you could write in a project's own chat, which its lead reads: with
/// no card in it, what brings it one.
pub(super) fn in_a_project(app: &App) -> String {
    let Some(lead) = app.lead().map(|lead| app.shown_as(lead)) else {
        return "Ask for something · @ a bot · / commands".into();
    };
    let board = app.board.info.as_ref();
    if board.is_some_and(|board| board.cards.is_empty()) {
        return format!("Ask {lead} for a card{}", another_bot(app));
    }
    for_something(app, &lead)
}

fn for_something(app: &App, lead: &str) -> String {
    let another = another_bot(app);
    format!("Ask {lead} for something{another} · / commands")
}

/// That another bot can be asked, where there's one.
fn another_bot(app: &App) -> &'static str {
    if app.bots.len() == 1 {
        ""
    } else {
        " · @ another bot"
    }
}

/// What a message on a card does that's at `stage`.
fn on_card(app: &App, stage: Option<Stage>) -> String {
    let bot = |id: &str| app.shown_as(id);
    match stage {
        Some(Stage::Before(id)) => {
            let bot = id.map_or_else(|| "its bot".into(), |id| bot(&id));
            format!("Leave a note: {bot} reads it once the card starts · @ a bot to ask it")
        }
        Some(Stage::ComesIn(id)) => {
            let bot = id.map_or_else(|| "its bot".into(), |id| bot(&id));
            format!("Leave a note: {bot} reads it if it comes back · @ a bot to ask it")
        }
        Some(Stage::Done) => "Leave a note: it starts nobody · @ a bot to ask it".into(),
        Some(Stage::Begun(id)) => {
            format!("Write to {}, and it works on · @ another bot", bot(&id))
        }
        Some(Stage::AtWork(id, when)) => {
            let bot = bot(&id);
            format!("Write to {bot}: it reads it {when} · @ another bot")
        }
        Some(Stage::Answers(id, _)) => {
            format!("Write to {}, and it answers · @ another bot", bot(&id))
        }
        Some(Stage::Nobody) | None => "@ a bot to ask it".into(),
    }
}

#[cfg(test)]
mod tests;
