//! What `forge card show` prints: the card, where its work is, what's
//! written on it and its activity. Loading them isn't done here.

use forge::arrivals;
use forge::cards::{State, activity, assignee, column, replaced, says_something, state};
use forge::text::{clean, one_line};
use forge::works;
use forge_proto::{CardDetail, CardWorks, MessageInfo};

/// Where the card's work is, its copy's folder and your files that aren't
/// in it.
fn works_lines(d: &CardDetail) -> Vec<String> {
    let Some(works) = &d.works else {
        return Vec::new();
    };
    let facts = works::facts(&d.card, works);
    if facts.is_empty() {
        return Vec::new();
    }
    let mut lines = vec![format!("  work:    {}", facts.join(" · "))];
    if let CardWorks::Copy(copy) = works
        && let Some(folder) = &copy.folder
    {
        lines.push(format!("  folder:  {}", one_line(folder)));
        let mut names: Vec<String> = copy.left_out_names.iter().map(|n| one_line(n)).collect();
        let more = usize::try_from(copy.left_out).unwrap_or(usize::MAX);
        let more = more.saturating_sub(names.len());
        if more > 0 {
            names.push(format!("and {more} more"));
        }
        let mut label = "without:";
        for name in names {
            lines.push(format!("  {label:<8} {name}"));
            label = "";
        }
    }
    lines
}

pub(super) fn detail_text(d: &CardDetail, written: &[MessageInfo]) -> String {
    let c = &d.card;
    let mut facts = vec![
        column(&c.place().column),
        assignee(c),
        c.priority.to_string(),
    ];
    if !c.labels.is_empty() {
        facts.push(clean(&c.labels.join(", ")));
    }
    if let Some(due) = &c.due {
        facts.push(format!("due {}", clean(due)));
    }
    if !c.blocked_by.is_empty() {
        let numbers: Vec<String> = c.blocked_by.iter().map(|n| format!("#{n}")).collect();
        facts.push(format!("blocked by {}", numbers.join(", ")));
    }
    facts.push(format!("version {}", c.version));
    let mut lines = vec![
        format!("#{} {}", c.number, clean(&c.title)),
        format!("  {}", facts.join(" · ")),
    ];
    // Of one that comes in, the next line says more.
    let state = state(c).filter(|s| !matches!(s, State::ComesIn { .. }));
    lines.extend(state.map(|s| format!("  {}", s.words())));
    if let Some(coming) = &c.coming {
        let (state, rest) = arrivals::coming(coming, clean);
        lines.push(format!("  {state}{rest}"));
        lines.push(format!("    {}", arrivals::untouched(coming)));
    }
    lines.extend(works_lines(d));
    if !c.description.trim().is_empty() {
        lines.push(String::new());
        lines.extend(clean(&c.description).lines().map(|l| format!("  {l}")));
    }
    if !written.is_empty() {
        lines.push(String::new());
        lines.push("comments".into());
        for m in written {
            lines.push(format!("  {} · {}", clean(&m.author), clean(&m.text)));
        }
    }
    lines.push(String::new());
    lines.push("activity".into());
    for e in d.activity.iter().filter(|e| says_something(e)) {
        lines.push(format!("  {}", activity(e, &d.columns)));
        for (field, was) in replaced(e) {
            // The edge keeps it from passing for a line of Forge's.
            lines.push(format!("    its {field} was"));
            lines.extend(was.lines().map(|l| format!("    │ {l}")));
        }
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests;
