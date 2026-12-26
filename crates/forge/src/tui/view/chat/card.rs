//! What a card's page has beside what a chat has (spec §17.2): its title
//! and one line of facts, which stay at the top with another on where its
//! work is, what the card asks for as its first message, and with details
//! on who changed it. The messages themselves are
//! [`talk`](super::talk)'s. Everything a card holds is cleaned before it's
//! drawn (§16.8).

use super::flow::Stack;
use super::laid::Said;
use super::message::{Block, Page};
use super::{HANG, Theme, UNDER};
use crate::tui::app::App;
use crate::tui::details::Level;
use crate::tui::markup::Reply;
use crate::tui::spots::Target;
use crate::tui::view::avatar;
use crate::tui::view::links::linked_in;
use crate::tui::view::rows::Row;
use crate::tui::view::text::{tail_cut, wrap, wrap_styled, wrap_whole};
use crate::tui::view::words::{EDGE, Words, bar, mine};
use forge::arrivals::CANT_START;
use forge::cards::{
    CAN_GO_ON, State, WAITS_FOR_CLAUDE, activity, column, held_by_limit, replaced, says_something,
    workflow_state,
};
use forge::columns::wide;
use forge::text::{LEADS_CHAT, clean, one_line, tilde_home};
use forge::when::clock;
use forge::works;
use forge_proto::{
    Actor, CardDetail, CardInfo, CardPriority, EventRecord, RunStatus, WorkflowStatus,
};
use ratatui::style::Style;
use ratatui::text::Span;

/// The most rows the facts take before the labels are cut.
const FACT_ROWS: usize = 3;

/// What stands between two facts.
const DOT: &str = " · ";

/// The most rows of a text a bot wrote over that are shown; `forge card
/// show` prints it whole.
const REPLACED: usize = 8;

/// Words that stay together, each in its style.
pub(super) type Fact = Vec<Span<'static>>;

/// The title of card `number`, whole, at the top of its page, `width` wide.
pub(super) fn title(app: &App, t: &Theme, number: u64, width: usize) -> Vec<Row> {
    let width = width.max(1);
    let title = app.board.card(number).map(|card| one_line(&card.title));
    let title = format!("#{number} {}", title.unwrap_or_default());
    let title = wrap(title.trim_end(), width).into_iter();
    title.map(|line| Row::text(0, line, t.strong)).collect()
}

/// What stands under that title: the card's facts, and where its work is.
pub(super) fn under_title(app: &App, t: &Theme, number: u64, width: usize) -> Vec<Row> {
    let width = width.max(1);
    let Some(card) = app.board.card(number) else {
        return Vec::new();
    };
    let labels = match app.details {
        Level::Details => card.labels.len(),
        Level::Overview => labels_shown(app, card, t, width),
    };
    let mut rows = facts(app, card, t, width, labels);
    rows.extend(works(app, card, t, width));
    rows
}

/// Where the card's work is, in rows of its own; none until that's known.
fn works(app: &App, card: &CardInfo, t: &Theme, width: usize) -> Vec<Row> {
    if let Some(folder) = &card.on_no_branch {
        return cant_start(folder, t, width);
    }
    let Some(works) = detail(app, card).and_then(|d| d.works.as_ref()) else {
        return Vec::new();
    };
    let facts = if app.asks.whether_done(card.number).is_some() {
        works::to_try(card, works)
    } else {
        works::facts(card, works)
    };
    if facts.is_empty() {
        return Vec::new();
    }
    let facts = facts
        .into_iter()
        .map(|fact| vec![Span::styled(fact, t.muted)]);
    let mut rows = laid_out(facts.collect(), t, width);
    let folder = works::copy_folder(works).filter(|_| app.details.shown());
    let folder = folder.map_or_else(Vec::new, |folder| wrap(&folder, width));
    rows.extend(folder.into_iter().map(|line| Row::text(0, line, t.muted)));
    rows
}

/// Why a card in Ready hasn't started, where its copy would be named.
fn cant_start(folder: &str, t: &Theme, width: usize) -> Vec<Row> {
    let why = format!(": {} is on no branch", one_line(&tilde_home(folder)));
    let why = vec![Span::styled(CANT_START, t.bad), Span::styled(why, t.muted)];
    let then = vec![Span::styled("starts once it's on one", t.muted)];
    laid_out(vec![why, then], t, width)
}

/// How many of the card's labels its facts have room for.
fn labels_shown(app: &App, card: &CardInfo, t: &Theme, width: usize) -> usize {
    let fits = |labels: &usize| facts(app, card, t, width, *labels).len() <= FACT_ROWS;
    (1..=card.labels.len()).rev().find(fits).unwrap_or(0)
}

/// The line of facts, in as many rows as it takes, with the first `labels`
/// of the card's labels.
fn facts(app: &App, card: &CardInfo, t: &Theme, width: usize, labels: usize) -> Vec<Row> {
    let said = |text: String| vec![Span::styled(text, t.muted)];
    let with_links = |text: &str| linked_in(app, (text, t.muted), t, usize::MAX);
    // Its project is the lit place.
    let mut facts = vec![said(column(&card.place().column)), who(app, card, t)];
    if !card.waits_for.is_empty() {
        facts.push(with_links(&format!(
            "waits for {}",
            numbers(&card.waits_for)
        )));
    }
    let then = app.board.waiting_on(card.number);
    if !then.is_empty() {
        let verb = if then.len() == 1 { "starts" } else { "start" };
        facts.push(with_links(&format!("then {} {verb}", numbers(&then))));
    }
    facts.extend(workflow(card).map(said));
    if card.priority != CardPriority::Normal {
        facts.push(said(format!("{} priority", card.priority)));
    }
    if !card.labels.is_empty() {
        let word = if card.labels.len() == 1 {
            "label"
        } else {
            "labels"
        };
        let mut shown: Vec<String> = card.labels[..labels].iter().map(|l| one_line(l)).collect();
        if labels < card.labels.len() {
            shown.push("…".into());
        }
        facts.push(said(format!("{word} {}", shown.join(", "))));
    }
    facts.extend(
        card.due
            .as_deref()
            .map(|due| said(format!("due {}", one_line(due)))),
    );
    laid_out(facts, t, width)
}

fn numbers(cards: &[u64]) -> String {
    let numbers: Vec<String> = cards.iter().map(|n| format!("#{n}")).collect();
    numbers.join(", ")
}

/// Who the card is for: a bot with its spark, in its hue.
fn who(app: &App, card: &CardInfo, t: &Theme) -> Fact {
    match &card.assignee {
        Some(Actor::Bot(id)) => vec![
            avatar::mark(app, t, id),
            Span::styled(format!(" {}", clean(id)), avatar::hue(app, t, id)),
        ],
        Some(who) => vec![Span::styled(clean(who.name()), t.muted)],
        None => vec![Span::styled("no bot", t.muted)],
    }
}

/// The card's workflow, and how its run goes unless that's done.
fn workflow(card: &CardInfo) -> Option<String> {
    let Some(run) = &card.workflow_run else {
        let name = card.workflow.as_deref()?;
        return Some(format!("workflow {}", one_line(name)));
    };
    let name = one_line(&run.workflow);
    // A step that a limit stopped holds up the workflow run, which still says
    // it runs.
    let runs = run.status == WorkflowStatus::Running;
    match held_by_limit(card).filter(|_| runs) {
        Some(State::CanGoOn(_)) => return Some(format!("workflow {name} {CAN_GO_ON}")),
        Some(_) => return Some(format!("workflow {name} {WAITS_FOR_CLAUDE}")),
        None => {}
    }
    let State::Workflow { status, .. } = workflow_state(run) else {
        return Some(format!("workflow {name}"));
    };
    let state = match status {
        RunStatus::Completed => return Some(format!("workflow {name}")),
        RunStatus::Running => "working".to_string(),
        RunStatus::Waiting => "asks you".to_string(),
        RunStatus::Suspended => "paused".to_string(),
        other => other.to_string(),
    };
    Some(format!("workflow {name} {state}"))
}

/// `facts` one after another in rows `width` wide. A fact stands in one
/// row, unless it's longer than one.
pub(super) fn laid_out(facts: Vec<Fact>, t: &Theme, width: usize) -> Vec<Row> {
    let mut rows: Vec<Fact> = vec![Vec::new()];
    let mut used = 0;
    let last = facts.len().saturating_sub(1);
    let end = DOT.trim_end();
    for (i, fact) in facts.into_iter().enumerate() {
        let columns: usize = fact.iter().map(Span::width).sum();
        // The dot after it ends its row.
        let dot = if i < last { wide(end) } else { 0 };
        if used > 0 && used + wide(DOT) + columns + dot > width {
            push(&mut rows, [Span::styled(end, t.muted)]);
            rows.push(Vec::new());
            used = 0;
        } else if used > 0 {
            push(&mut rows, [Span::styled(DOT, t.muted)]);
            used += wide(DOT);
        }
        if used + columns + dot <= width {
            used += columns;
            push(&mut rows, fact);
            continue;
        }
        let parts: Vec<(&str, Style)> = fact.iter().map(|s| (&*s.content, s.style)).collect();
        let room = width.saturating_sub(dot).max(1);
        let mut lines = wrap_styled(&parts, room).into_iter();
        if let Some(first) = lines.next() {
            used = first.width();
            push(&mut rows, first.spans);
        }
        for line in lines {
            used = line.width();
            rows.push(line.spans);
        }
    }
    rows.into_iter().map(|spans| Row::new(0, spans)).collect()
}

/// `spans` at the end of the last of `rows`.
fn push(rows: &mut [Fact], spans: impl IntoIterator<Item = Span<'static>>) {
    if let Some(row) = rows.last_mut() {
        row.extend(spans);
    }
}

/// The row between the top and the text while what the card asks for starts
/// above the pane, which a click or `home` goes back to.
pub(super) fn above(app: &App, t: &Theme) -> Row {
    // Over a draft `home` is the start of what you wrote.
    let key = if app.home_is_the_text() {
        "home"
    } else {
        "pgup"
    };
    let says = format!("… what it asks for is above · {key}");
    Row::text(0, says, t.muted).on(Target::Text)
}

/// The rows that what's said between the top and the text takes at most.
const NOTICE_ROWS: usize = 3;

/// What came of a key you pressed on the page, or why nothing did.
pub(super) fn notice(app: &App, t: &Theme, width: usize) -> Vec<Row> {
    let Some(notice) = &app.board.notice else {
        return Vec::new();
    };
    let style = if notice.refused { t.bad } else { t.muted };
    under_the_top(&one_line(&notice.text), style, width)
}

/// Why it isn't known who wrote what card `number` asks for, once its
/// details didn't load: the text's head can't say it.
pub(super) fn unopened(app: &App, t: &Theme, number: u64, width: usize) -> Vec<Row> {
    let card = app.board.card(number);
    let unknown = card
        .is_some_and(|card| !card.description.trim().is_empty() && describer(app, card).is_none());
    let why = app.board.unopened.as_ref().filter(|_| unknown);
    let says = why.map(|why| format!("× who wrote its text didn't load: {}", one_line(why)));
    says.map_or_else(Vec::new, |says| under_the_top(&says, t.bad, width))
}

fn under_the_top(says: &str, style: Style, width: usize) -> Vec<Row> {
    let mut lines = wrap(says, width.max(1));
    if lines.len() > NOTICE_ROWS {
        let rest = lines.split_off(NOTICE_ROWS - 1).join(" ");
        lines.push(tail_cut(&rest, width));
    }
    let rows = lines.into_iter().map(|line| Row::text(0, line, style));
    rows.collect()
}

/// The card's activity as last loaded, if it's this card's.
fn detail<'a>(app: &'a App, card: &CardInfo) -> Option<&'a CardDetail> {
    let detail = app.board.detail.as_ref();
    detail.filter(|d| d.card.number == card.number)
}

/// Who wrote what a card asks for as it stands now and when, if it's known.
/// A bot may have changed what you wrote: until the card's details with
/// these words have come, that's not known of a card changed since it was
/// made.
fn describer<'a>(app: &'a App, card: &'a CardInfo) -> Option<(&'a Actor, i64)> {
    let these =
        |d: &&CardDetail| d.card.version >= card.version || d.card.description == card.description;
    let Some(detail) = detail(app, card).filter(these) else {
        return (card.version == 1).then_some((&card.created_by, card.created_at_ms));
    };
    let wrote = |e: &&EventRecord| {
        let changed = e.data["changed"].as_array();
        e.kind == "card.changed"
            && changed.is_some_and(|fields| fields.iter().any(|field| field == "description"))
    };
    let last = detail.activity.iter().rfind(wrote);
    let at = last.map_or(card.created_at_ms, |e| e.ts_ms);
    Some((&detail.description_by, at))
}

/// What the card asks for, as the message of who wrote it; none if it has
/// only its title. Where it isn't known who did, a bot may have: it's drawn
/// as a bot's, never as yours.
pub(super) fn text(page: &Page<'_>, card: &CardInfo) -> Option<Block> {
    let Page { app, t, width, .. } = *page;
    let text = clean(card.description.trim_end());
    if text.trim().is_empty() {
        return None;
    }
    let by_bot = Said::ByBot(Reply::Whole);
    let describer = describer(app, card);
    let yours = matches!(describer, Some((Actor::You, _)));
    let (head, words) = match describer {
        Some((Actor::You, at)) => (mine(t, page.your_head(at)), page.said(&text, Said::ByYou)),
        Some((Actor::Bot(id), at)) => {
            let head = Row::new(0, page.head(&clean(id), at));
            (head, page.said(&text, by_bot))
        }
        Some((Actor::Forge, at)) => {
            // Forge's own words, with no mark before them.
            let unmarked = |row: Row| row.after([Span::raw("  "), Span::raw("  ")]);
            let words = Words {
                text: &text,
                links: app.links(&text),
                you: Vec::new(),
                t,
                width,
            };
            let words = words.page().into_iter().map(unmarked).collect();
            let head = format!("forge {}", clock(at));
            (Row::text(HANG, head, t.muted), words)
        }
        None => {
            // The dot stands in the middle of a face's three cells.
            let head = vec![
                Span::styled(" · ", t.muted),
                Span::styled(" someone", t.muted),
            ];
            (Row::new(0, head), page.said(&text, by_bot))
        }
    };
    let mut rows = Stack::from(vec![head]);
    rows.share(words);
    Some(if yours {
        Block::of_yours(rows)
    } else {
        rows.into()
    })
}

/// Who made, moved and changed the card, the oldest first. What its runs
/// did, its messages say.
pub(super) fn changes<'a>(app: &'a App, card: &CardInfo) -> Vec<&'a EventRecord> {
    let all = detail(app, card).into_iter().flat_map(|d| &d.activity);
    all.filter(|e| e.kind.starts_with("card.") && says_something(e))
        .collect()
}

/// One of them as Forge's notice, and what it wrote over as it was: under
/// Forge's name for it, with the edge down its side that words not Forge's
/// have.
pub(super) fn changed(page: &Page<'_>, change: &EventRecord) -> Block {
    let Page { app, t, width, .. } = *page;
    let columns = app.board.detail.as_ref().map_or(&[][..], |d| &d.columns);
    let words = activity(change, columns, LEADS_CHAT);
    let mut rows = page.forge_says(change.ts_ms, &words);
    for (field, was) in replaced(change) {
        rows.push(Row::text(UNDER, format!("its {field} was"), t.muted));
        let room = width.saturating_sub(usize::from(HANG)).max(1);
        let text = was.replace('\t', "    ");
        let lines = text
            .lines()
            .flat_map(|line| wrap_whole(&[(line, t.muted)], room));
        let mut old: Vec<Row> = lines
            .map(|(line, broken)| {
                let row = Row::new(HANG, line.spans).broken(broken);
                row.after(bar(EDGE, t.theirs))
            })
            .collect();
        let more = old.len().saturating_sub(REPLACED);
        old.truncate(REPLACED);
        rows.extend(old);
        if more > 0 {
            let whole = "`forge card show` prints it whole";
            let more = format!("⋯ {more} more lines · {whole}");
            rows.push(Row::text(UNDER, more, t.muted));
        }
    }
    rows.into()
}

#[cfg(test)]
pub(in crate::tui::view) mod tests;
