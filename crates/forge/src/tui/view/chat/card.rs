//! What a card's page has beside what a chat has (spec §17.2): its title
//! and one line of facts, which stay at the top with another on where its
//! work is, what the card asks for as its own text, the rule under that,
//! and with `v` who changed it. The messages themselves are
//! [`talk`](super::talk)'s. Everything a card holds is cleaned before it's
//! drawn (§16.8).

use super::flow::Stack;
use super::laid::Said;
use super::message::{Block, Page};
use super::{HANG, MEASURE, Theme, UNDER};
use crate::tui::app::App;
use crate::tui::card_page::is_as_you_made_it;
use crate::tui::spots::Target;
use crate::tui::view::avatar;
use crate::tui::view::links::linked_in;
use crate::tui::view::rows::Row;
use crate::tui::view::text::{tail_cut, wrap, wrap_styled, wrap_whole};
use crate::tui::view::words::{EDGE, RULE, bar};
use forge::arrivals::CANT_START;
use forge::cards::{self, Mark, activity, column, has_text, replaced, says_something, word};
use forge::columns::wide;
use forge::text::{clean, one_line, tilde_home};
use forge::works;
use forge_proto::{Actor, CardDetail, CardInfo, CardPriority, EventRecord, Standing};
use forge_text::markup::Reply;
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
    let labels = labels_shown(app, card, t, width);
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
    laid_out(facts.collect(), t, width)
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
    let where_and_who = [said(column(&card.place().column)), who(app, card, t)];
    let mut facts: Vec<Fact> = trust(app, card, t)
        .into_iter()
        .chain(where_and_who)
        .collect();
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

/// That a tainted run wrote on the card, or that it isn't known who wrote
/// its title, unless the line [over its text](written_by) says it.
fn trust(app: &App, card: &CardInfo, t: &Theme) -> Option<Fact> {
    let (says, style) = match mark(app, card) {
        Some(Mark::Title) => ("! tainted title", t.accent),
        Some(Mark::Card) => ("! tainted", t.accent),
        None if lacks_its_titles_author(app, card) && app.has_all_of(card.number) => {
            ("title by someone", t.muted)
        }
        Some(Mark::OverText) | None => return None,
    };
    Some(vec![Span::styled(says, style)])
}

fn numbers(cards: &[u64]) -> String {
    let numbers: Vec<String> = cards.iter().map(|n| format!("#{n}")).collect();
    numbers.join(", ")
}

/// Who the card is for: a bot with its face, in its hue.
fn who(app: &App, card: &CardInfo, t: &Theme) -> Fact {
    match &card.assignee {
        Some(Actor::Bot(id)) => vec![
            avatar::still(app, t, id),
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
    // it's at work.
    let step = card.run.as_ref().map(|step| step.standing);
    let held = |step: &Standing| matches!(step, Standing::CanGoOn | Standing::WaitsForClaude);
    let standing = match run.standing {
        Standing::Finished => return Some(format!("workflow {name}")),
        Standing::Working => step.filter(held).unwrap_or(Standing::Working),
        other => other,
    };
    Some(format!("workflow {name} {}", word(standing)))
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

/// Why it isn't known who wrote what card `number` asks for, or its title
/// if that's all it has, once its details didn't load: what stands for the
/// author can't say it.
pub(super) fn unopened(app: &App, t: &Theme, number: u64, width: usize) -> Vec<Row> {
    let (Some(card), Some(why)) = (app.board.card(number), &app.board.unopened) else {
        return Vec::new();
    };
    let what = if lacks_its_titles_author(app, card) {
        "title"
    } else if has_text(card) && describer(app, card).is_none() {
        "text"
    } else {
        return Vec::new();
    };
    let says = format!("× who wrote its {what} didn't load: {}", one_line(why));
    under_the_top(&says, t.bad, width)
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

/// Who wrote what a card asks for as it stands now, if it's known. A bot may
/// have changed what you wrote, and only the card's details say whether a
/// bot's run had read untrusted content, which its title counts for too:
/// until those with this title and text have come, it's known of a card
/// that's as you made it alone.
fn describer<'a>(app: &'a App, card: &'a CardInfo) -> Option<&'a Actor> {
    let words = |card: &'a CardInfo| (&card.title, &card.description);
    let these =
        |d: &&'a CardDetail| d.card.version >= card.version || words(&d.card) == words(card);
    let detail = detail(app, card).filter(these);
    let by = detail.map(|detail| &detail.description_by);
    by.or_else(|| is_as_you_made_it(card).then_some(&card.created_by))
}

/// Whether a run that had read untrusted content wrote the card's title or
/// its text, as far as its details say. They're never wrong that one did,
/// however old: a card stays tainted.
fn is_tainted(app: &App, card: &CardInfo) -> bool {
    detail(app, card).is_some_and(|detail| detail.tainted)
}

/// Where the card's page says that it's tainted, if it is.
fn mark(app: &App, card: &CardInfo) -> Option<Mark> {
    is_tainted(app, card).then(|| cards::mark(card, describer(app, card)))
}

/// Whether the card has only its title and nothing says yet who wrote that,
/// nor that it's tainted.
fn lacks_its_titles_author(app: &App, card: &CardInfo) -> bool {
    !has_text(card) && !is_tainted(app, card) && describer(app, card).is_none()
}

/// What the card asks for, on the edge of its title; none if it has only
/// that. Only yours and Forge's stand there bare: a bot's has a line over it
/// that says whose it is, and the edge down its side that a bot's words
/// have. Where it isn't known who wrote it a bot may have, so it's drawn as
/// a bot's.
pub(super) fn text(page: &Page<'_>, card: &CardInfo) -> Option<Block> {
    if !has_text(card) {
        return None;
    }
    let text = clean(card.description.trim_end());
    let by = describer(page.app, card);
    let mut rows = Stack::from(written_by(page, card, by));
    rows.share(match by {
        Some(Actor::You | Actor::Forge) => {
            let width = own_width(page);
            Page { width, ..*page }.said(&text, Said::OnACard)
        }
        Some(Actor::Bot(_)) | None => page.said(&text, Said::ByBot(Reply::Whole)),
    });
    Some(match by {
        Some(Actor::You) => Block::of_yours(rows),
        _ => rows.into(),
    })
}

/// The line over a text you didn't write: who did, and that it's tainted
/// unless the [facts](trust) say it, in as many rows as that takes.
fn written_by(page: &Page<'_>, card: &CardInfo, by: Option<&Actor>) -> Vec<Row> {
    let Page { app, t, .. } = *page;
    let said = |words: &'static str| Span::styled(words, t.muted);
    let who = match by {
        Some(Actor::You) => return Vec::new(),
        Some(Actor::Bot(id)) => vec![
            avatar::still(app, t, id),
            said(" written by "),
            Span::styled(clean(id), avatar::hue(app, t, id)),
        ],
        Some(Actor::Forge) => vec![said("written by forge")],
        // The dot stands in the middle of a face's three cells.
        None => vec![said(" ·  written by someone")],
    };
    let mark = match mark(app, card) {
        Some(Mark::OverText) => Some(vec![Span::styled("! tainted", t.accent)]),
        Some(Mark::Title | Mark::Card) | None => None,
    };
    laid_out(
        std::iter::once(who).chain(mark).collect(),
        t,
        own_width(page),
    )
}

/// The columns of a card's own text, which starts where the marks beside a
/// message do.
fn own_width(page: &Page<'_>) -> usize {
    (page.width + usize::from(HANG)).min(usize::from(MEASURE))
}

/// The rule between the card's text and what's said on it.
pub(super) fn rule(page: &Page<'_>) -> Row {
    Row::text(0, RULE.repeat(own_width(page)), page.t.muted)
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
    let words = activity(change, columns);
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
