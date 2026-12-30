//! What `forge card show` prints: the card, who wrote what it asks for,
//! where its work is, what's written on it and its activity. Loading them
//! isn't done here.
//!
//! Nothing a bot wrote starts a line where Forge's do: what has to be on
//! one line is, and the rest has an edge before each of its lines.

use forge::arrivals;
use forge::cards::{
    State, activity, assignee, column, has_text, mark_is_the_titles, replaced, says_something,
    state,
};
use forge::columns::{cut, hung, wide};
use forge::text::{clean, one_line};
use forge::works;
use forge_proto::{Actor, CardDetail, CardInfo, CardWorks, MessageInfo};

/// How far in the rest of a line too long for the terminal goes on: under
/// what follows the line's name.
const SET_IN: usize = 11;

/// The lines so far, for a terminal of so many columns, if it's one.
struct Lines {
    columns: Option<usize>,
    lines: Vec<String>,
}

impl Lines {
    /// One of Forge's.
    fn say(&mut self, line: &str) {
        self.hang(line, SET_IN);
    }

    fn hang(&mut self, line: &str, indent: usize) {
        let line = match self.columns {
            Some(columns) => hung(line, columns, indent),
            None => line.into(),
        };
        self.lines.push(line);
    }

    /// Your words, `indent` columns in.
    fn yours(&mut self, text: &str, indent: usize) {
        for line in text.lines() {
            self.hang(&format!("{}{line}", " ".repeat(indent)), indent);
        }
    }

    /// Words that aren't yours and may not be Forge's, with the edge before
    /// each line the terminal shows.
    fn edged(&mut self, text: &str, indent: usize) {
        let edge = format!("{}│ ", " ".repeat(indent));
        for line in text.lines() {
            let Some(columns) = self.columns else {
                self.lines.push(format!("{edge}{line}"));
                continue;
            };
            let line = line.replace('\t', "    ");
            let room = columns.saturating_sub(wide(&edge)).max(1);
            let parts = cut(&line, room).into_iter();
            self.lines.extend(parts.map(|part| format!("{edge}{part}")));
        }
    }
}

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

/// The card's column, who it's for and all else that's short.
fn facts(c: &CardInfo) -> String {
    let mut facts = vec![
        column(&c.place().column),
        assignee(c),
        c.priority.to_string(),
    ];
    if !c.labels.is_empty() {
        facts.push(one_line(&c.labels.join(", ")));
    }
    if let Some(due) = &c.due {
        facts.push(format!("due {}", one_line(due)));
    }
    if !c.blocked_by.is_empty() {
        let numbers: Vec<String> = c.blocked_by.iter().map(|n| format!("#{n}")).collect();
        facts.push(format!("blocked by {}", numbers.join(", ")));
    }
    facts.push(format!("version {}", c.version));
    facts.join(" · ")
}

/// What a card asks for, under who wrote it if that isn't you.
fn asks_for(out: &mut Lines, d: &CardDetail) {
    if !has_text(&d.card) {
        return;
    }
    out.say("");
    let text = clean(&d.card.description);
    match &d.description_by {
        Actor::You => out.yours(&text, 2),
        Actor::Forge => {
            out.say("  written by forge");
            out.yours(&text, 2);
        }
        Actor::Bot(id) => {
            out.say(&format!("  written by {}", one_line(id)));
            out.edged(&text, 2);
        }
    }
}

/// What was said on the card. A message of several lines stands under its
/// author's name; Forge's may quote a bot or a program, so only yours has
/// no edge.
fn comments(out: &mut Lines, written: &[MessageInfo]) {
    if written.is_empty() {
        return;
    }
    out.say("");
    out.say("comments");
    for m in written {
        let (author, text) = (one_line(&m.author), clean(&m.text));
        let text = text.trim_end();
        if !text.contains('\n') {
            out.say(&format!("  {author} · {text}"));
            continue;
        }
        out.say(&format!("  {author}"));
        if m.author_kind == "you" {
            out.yours(text, 4);
        } else {
            out.edged(text, 4);
        }
    }
}

/// The card and what's `written` on it, for a terminal `columns` wide or,
/// without one, a file.
pub(super) fn detail_text(
    d: &CardDetail,
    written: &[MessageInfo],
    columns: Option<usize>,
) -> String {
    let c = &d.card;
    let mut out = Lines {
        columns,
        lines: Vec::new(),
    };
    out.say(&format!("#{} {}", c.number, one_line(&c.title)));
    out.say(&format!("  {}", facts(c)));
    if d.tainted {
        let what = if mark_is_the_titles(c, Some(&d.description_by)) {
            "wrote its title"
        } else {
            "wrote on this card"
        };
        out.say(&format!(
            "  trust:   a run that read content from outside {what}"
        ));
    }
    // Of one that comes in, the next line says more.
    let state = state(c).filter(|s| !matches!(s, State::ComesIn { .. }));
    if let Some(state) = state {
        out.say(&format!("  {}", state.words()));
    }
    if let Some(coming) = &c.coming {
        let (state, rest) = arrivals::coming(coming, clean);
        out.say(&format!("  {state}{rest}"));
        out.say(&format!("    {}", arrivals::untouched(coming)));
    }
    for line in works_lines(d) {
        out.say(&line);
    }
    asks_for(&mut out, d);
    comments(&mut out, written);
    out.say("");
    out.say("activity");
    for e in d.activity.iter().filter(|e| says_something(e)) {
        out.say(&format!("  {}", activity(e, &d.columns)));
        for (field, was) in replaced(e) {
            out.say(&format!("    its {field} was"));
            out.edged(&was, 4);
        }
    }
    out.lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests;
