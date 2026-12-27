//! What came of a message you sent: who is on it, whom it only asked, where
//! the answers come and which names are nobody's. Where the prompt's rule is
//! too narrow for all of it, whole facts go, in a fixed order, and never
//! half of one. The names that are nobody's go last: nothing else says them.

use crate::tui::app::App;
use crate::tui::composer::Posted;
use crate::tui::view::Theme;
use crate::tui::view::avatar::{self, Look};
use crate::tui::view::text::tail_cut;
use forge::text::{at_place, clean};
use ratatui::text::{Line, Span};

/// What came of the message `posted` in `channel`: the first way to say it
/// that fits `width` columns.
pub(super) fn line(
    app: &App,
    t: &Theme,
    (channel, posted): (&str, &Posted),
    width: usize,
) -> Line<'static> {
    let mut ways = ways(app, t, channel, posted);
    let at = ways.iter().position(|way| way.width() <= width);
    if let Some(at) = at {
        return ways.swap_remove(at);
    }
    let shortest = ways.last().map(ToString::to_string).unwrap_or_default();
    Line::styled(tail_cut(&shortest, width), t.muted)
}

/// Every way to say it, the whole of it first.
fn ways(app: &App, t: &Theme, channel: &str, posted: &Posted) -> Vec<Line<'static>> {
    let there = at_place(channel);
    let who = names(app, t, &posted.bots);
    // Whom it only called the roll of may have nothing to say.
    let (on_it, asked, answers) = match (posted.bots.as_slice(), posted.asked.as_slice()) {
        ([], []) => (None, None, None),
        ([], [bot]) => (
            None,
            Some(format!("asked {}", clean(bot))),
            Some(format!("any answer is {there}")),
        ),
        ([], all) => (
            None,
            Some(format!("asked all {}", all.len())),
            Some(format!("any answers are {there}")),
        ),
        ([_], []) => (
            Some(" is on it"),
            None,
            Some(format!("its answer is {there}")),
        ),
        (_, []) => (
            Some(" are on it"),
            None,
            Some(format!("their answers are {there}")),
        ),
        (bots, more) => (
            Some(if bots.len() == 1 {
                " is on it"
            } else {
                " are on it"
            }),
            Some(format!("asked {} more", more.len())),
            Some(format!("any answers are {there}")),
        ),
    };
    let nobody = posted.bots.is_empty() && posted.asked.is_empty();
    let here = nobody.then(|| format!("It's {there}, and starts no bot"));
    let none = nobody.then_some("It starts no bot");
    let unknown = (!posted.unknown.is_empty()).then(|| clean(&posted.unknown_names()));
    let (asked, unknown) = (asked.as_deref(), unknown.as_deref());

    let way = |who: &[Span<'static>], facts: &[Option<&str>]| {
        let facts: Vec<&str> = facts.iter().copied().flatten().collect();
        let mut spans = who.to_vec();
        spans.push(Span::styled(facts.join(" · "), t.muted));
        Line::from(spans)
    };
    let mut ways = vec![
        way(
            &who,
            &[on_it, here.as_deref(), asked, answers.as_deref(), unknown],
        ),
        way(&who, &[on_it, none, asked, unknown]),
    ];
    if posted.bots.len() > 1 {
        let count = format!("{} bots are on it", posted.bots.len());
        ways.push(way(&[], &[Some(&count), asked, unknown]));
    }
    if unknown.is_some() {
        ways.push(way(&[], &[unknown]));
    }
    if let [first, _, ..] = posted.unknown.as_slice() {
        let more = posted.unknown.len() - 1;
        let counted = format!("no bot called @{} and {more} more", clean(first));
        ways.push(way(&[], &[Some(&counted)]));
    }
    ways
}

/// The `bots` it started, each with its face.
fn names(app: &App, t: &Theme, bots: &[String]) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    for (i, bot) in bots.iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled(", ", t.muted));
        }
        spans.extend(avatar::named(app, t, bot, Look::Still));
    }
    spans
}

#[cfg(test)]
mod tests;
