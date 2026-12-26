//! The prompt (spec §17.3, mockup `FactoryPrompt`): the composer at the
//! foot of every screen, the chat's too, between a rule of its own and the
//! footer's. Set into its rule (`on_rule`) are who a message would start or
//! what came of the last one, at the left, and at the right the card or run
//! a message from this page is about, or that the chat goes on below. A
//! screen is as much shorter as the prompt is tall, and what's read of its
//! layout is read of that shorter screen. Hidden (`App::prompt_shown`), the
//! screen has all of the body.

use super::chrome::hrule;
use super::on_rule::{self, AtRight};
use super::routines::failure;
use super::text::tail_cut;
use super::{Theme, avatar, chat, compose, confirm, inside, links, palette};
use crate::tui::app::{App, Focus, Screen};
use crate::tui::card_page::Stage;
use crate::tui::page_prompt::{About, Said};
use crate::tui::spots::Pane;
use crate::tui::to_card::Does;
use forge::columns::wide;
use forge::text::{LEADS_CHAT, card_of, clean};
use forge_proto::LEAD_CHAT;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::Clear;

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

/// Draw a screen's `body`, over the `footer`'s rule: with `page`, what the
/// screen shows, and the prompt under it. Hidden, what its rule says stands
/// on the footer's.
pub(super) fn over(
    frame: &mut Frame<'_>,
    app: &App,
    t: &Theme,
    [body, footer]: [Rect; 2],
    page: impl FnOnce(&mut Frame<'_>, Rect),
) {
    let Some(parts) = Parts::of(app, body) else {
        page(frame, body);
        return rule_says(frame, app, t, footer, body);
    };
    // First, so a line down the screen can join it.
    hrule(frame, t, parts.rule);
    app.spots.pane(parts.composer, Pane::Prompt);
    page(frame, parts.page);
    if let Some(list) = app.completion() {
        let listed = palette::palette(frame, app, &list, t, inside(parts.page));
        beside(frame, parts.page, listed);
    }
    rule_says(frame, app, t, parts.rule, parts.page);
    compose::compose(frame, app, t, inside(parts.composer), parts.pad);
}

/// Say on the `rule` under `page` what a message from there is about or that
/// the chat goes on below, and at the left what it would do or did.
fn rule_says(frame: &mut Frame<'_>, app: &App, t: &Theme, rule: Rect, page: Rect) {
    let writing = app.focus() == Focus::Typing;
    let about = app.page_about().filter(|_| writing);
    let about = about.and_then(About::picked).map(|about| AtRight {
        words: Line::styled(about, t.strong),
        click: None,
        after: on_rule::TO_THE_EDGE,
    });
    let right = about.or_else(|| chat::newer(app, t, page));
    let before = chat::previous(app, t, page);
    on_rule::say(frame, app, t, rule, (before, right), |room| {
        said(app, t, writing, room)
    });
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

/// What the prompt's rule says of the message you confirm, or of the last
/// one you sent.
fn said(app: &App, t: &Theme, writing: bool, width: usize) -> Option<Line<'static>> {
    let starts = confirm::line(app, t, width).filter(|_| writing);
    let came = || app.page_said().map(|said| came_of_it(app, t, said, width));
    let does = || {
        let does = app.does_on_card().filter(|_| writing)?;
        Some(Line::styled(tail_cut(&clean(&does), width), t.muted))
    };
    starts
        .or_else(|| came_of_a_key(app, t, width))
        .or_else(came)
        .or_else(does)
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
            let (says, style) = failure(&format!("not sent, it's {}: {why}", at(channel)), t);
            return Line::styled(tail_cut(&says, width), style);
        }
        Said::Wrong(what) => return Line::styled(tail_cut(&clean(what), width), t.bad),
        Said::OnCard { card, does } => return on_its_card(app, t, *card, does, width),
        Said::Gone { card, project } => {
            let gone = format!("#{card} is no longer in {}", clean(project));
            return Line::styled(tail_cut(&gone, width), t.muted);
        }
        Said::FileRemoved => {
            let says = "that file was removed · its versions stay 30 days";
            return Line::styled(tail_cut(says, width), t.muted);
        }
        Said::PlaceGone(name) => return Line::styled(tail_cut(&gone(name), width), t.muted),
        Said::DraftKept(place) => {
            let kept = format!("your draft is in {LEADS_CHAT}");
            let whole = place
                .as_ref()
                .map(|name| format!("{} · {kept}", gone(name)));
            let says = whole.filter(|whole| wide(whole) <= width).unwrap_or(kept);
            return Line::styled(tail_cut(&says, width), t.muted);
        }
        Said::DraftMoved(place) => {
            let says = format!("your draft is {}", at(place));
            return Line::styled(tail_cut(&says, width), t.muted);
        }
        Said::Sent { channel, posted } => (channel, posted),
    };
    let there = at(channel);
    let mut spans = Vec::new();
    for (i, bot) in posted.bots.iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled(", ", t.muted));
        }
        spans.extend(name(app, t, bot));
    }
    // Whom it only called the roll of may have nothing to say.
    let mut rest = match (posted.bots.as_slice(), posted.asked.as_slice()) {
        ([], []) => format!("It's {there}, and starts no bot"),
        ([_], []) => format!(" is on it · its answer is {there}"),
        (_, []) => format!(" are on it · their answers are {there}"),
        ([], [bot]) => format!("asked {} · any answer is {there}", clean(bot)),
        ([], all) => format!("asked all {} · any answers are {there}", all.len()),
        ([_], more) => format!(
            " is on it · asked {} more · any answers are {there}",
            more.len()
        ),
        (_, more) => format!(
            " are on it · asked {} more · any answers are {there}",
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

/// That the project or the bot called `name` went.
fn gone(name: &str) -> String {
    format!("{} isn't there any more", clean(name))
}

/// A bot's spark and its name, in its hue.
fn name(app: &App, t: &Theme, bot: &str) -> [Span<'static>; 2] {
    let bold = avatar::hue(app, t, bot).add_modifier(Modifier::BOLD);
    [
        avatar::mark(app, t, bot),
        Span::styled(format!(" {}", clean(bot)), bold),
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

/// What you could write under a page, while nothing is, with `width` columns
/// to say it in.
pub(super) fn placeholder(app: &App, about: About, width: usize) -> String {
    if app.saying_whats_missing().is_some() {
        return "What's missing?".into();
    }
    let shop = || clean(&app.current);
    let to_project = |about: &str| format!("Write to {}{about}{}", shop(), a_bot(app));
    match about {
        About::Card(card) => on_card(app.stage(card)),
        About::Project(None) if app.screen == Screen::About => to_project(" to change this"),
        About::Project(None) => in_a_project(app),
        About::Project(Some(card)) => to_project(&format!(" about #{card}")),
        About::ProjectFile(_) => to_project(" about this file"),
        About::Bot => to_the_bot(app, width),
        About::Waiting(_) => to_who_waits(app, about),
        About::Runs(Some(run)) => to_the_lead(app, &format!(" about run #{run}"), ""),
        About::Knowledge | About::Factory | About::Runs(None) | About::Log | About::Settings => {
            to_the_lead(app, "", "")
        }
    }
}

/// What you could write in a project's own chat, or under its board: with no
/// card in it, what brings it one.
pub(super) fn in_a_project(app: &App) -> String {
    let project = clean(&app.current);
    let board = app.board.info.as_ref();
    if board.is_some_and(|board| board.cards.is_empty()) {
        return format!("Write to {project} for a first card");
    }
    format!("Write to {project}{} · / commands", a_bot(app))
}

/// What you could write to the factory's lead, `about` something, and what
/// else there is to say of it.
pub(super) fn to_the_lead(app: &App, about: &str, more: &str) -> String {
    match app.lead() {
        Some(lead) => format!("Write to {}{about}{}{more}", clean(lead), another_bot(app)),
        None => format!("@ a bot to ask it{more}"),
    }
}

/// What you could write to the bot whose page it is. Where that goes never
/// gives way, and when a bot at work reads it does first.
fn to_the_bot(app: &App, width: usize) -> String {
    let to = format!("Write to {} in {LEADS_CHAT}", clean(&app.work.bot));
    let another = another_bot(app);
    let works = app.works(&app.work.bot);
    let whole = format!("{to} · it reads it when its run ends{another}");
    if works && wide(&whole) <= width {
        whole
    } else {
        format!("{to}{another}")
    }
}

/// What you could write about what waits on you: to who asks, where it asks.
fn to_who_waits(app: &App, about: About) -> String {
    let Some(bot) = app.page_bot(about) else {
        return to_the_lead(app, "", "");
    };
    let (bot, place) = (clean(&bot), app.page_place(about));
    let at = match card_of(&place) {
        Some(card) => format!("about #{card}"),
        None => format!("in {}", chat_of(&place)),
    };
    format!("Write to {bot} {at}{}", another_bot(app))
}

/// Where something stands, as a sentence says it: `in shop's chat`, `on #61`.
fn at(place: &str) -> String {
    match card_of(place) {
        Some(card) => format!("on #{card}"),
        None => format!("in {}", chat_of(place)),
    }
}

/// A chat as a sentence names it: `shop's chat`.
fn chat_of(place: &str) -> String {
    if place == LEAD_CHAT {
        LEADS_CHAT.into()
    } else {
        format!("{}'s chat", clean(place))
    }
}

/// That another bot than the one it's for can be asked, where there's one.
fn another_bot(app: &App) -> &'static str {
    if app.bots.len() == 1 {
        ""
    } else {
        " · @ another bot"
    }
}

/// The same where it's for no bot by name.
fn a_bot(app: &App) -> &'static str {
    if app.bots.len() == 1 {
        ""
    } else {
        " · @ a bot"
    }
}

/// What a message on a card does that's at `stage`.
fn on_card(stage: Option<Stage>) -> String {
    let bot = clean;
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

/// What the last key on a card of the board came to, until the next one. Its
/// words are cut and never the card's number, which they start with.
fn came_of_a_key(app: &App, t: &Theme, width: usize) -> Option<Line<'static>> {
    let notice = app.board_notice()?;
    let (says, style) = if notice.refused {
        let says = &notice.text;
        let says = if says.starts_with('×') {
            says.clone()
        } else {
            format!("× {says}")
        };
        (says, t.bad)
    } else {
        (notice.text.clone(), t.muted)
    };
    Some(Line::styled(tail_cut(&says, width), style))
}

#[cfg(test)]
mod tests;
