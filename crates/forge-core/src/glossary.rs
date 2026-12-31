//! The glossary's avoid list and the wording check (spec §9.3 step 7).
//!
//! Which words a team doesn't use for a term, and where a diff adds one
//! (ADR 18). Reading the files and git is the daemon's; this is the rule.

use std::fmt::Write as _;

pub mod entry;

/// The most places a failed check lists; the rest are counted.
pub const MOST_SHOWN: usize = 50;

/// A word or phrase the glossary says not to use, and the term it's
/// avoided for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Avoided {
    /// As the glossary writes it.
    pub word: String,
    pub term: String,
}

/// The avoid list of `glossary`, a Markdown file.
///
/// It's the `Avoid` cell of each row of a table whose header has a `Term`
/// and an `Avoid` cell; a table without one avoids nothing. A table runs
/// from its header to the first empty line, and every line in it is a row
/// of as many cells as its header (the outer `|` may be left out, as
/// Markdown allows): a line that isn't says where, as an error, since the
/// list can't be read.
pub fn avoid_list(glossary: &str) -> Result<Vec<Avoided>, String> {
    let mut list = Vec::new();
    for Table {
        header,
        columns: [term, avoid],
        rows,
    } in tables(glossary, ["term", "avoid"])
    {
        for (line, cells) in rows {
            // A row of another count has its cells under other columns:
            // an unescaped `|` in its meaning would make words avoided.
            if cells.len() != header.len() {
                return Err(format!(
                    "line {line}: its row has {} cells where its table's header has {}; a table \
                     ends at an empty line",
                    cells.len(),
                    header.len()
                ));
            }
            let term = cells[term].trim_matches('*').trim();
            for word in cells[avoid].split(',') {
                let word = word.trim().trim_matches('`').trim();
                if word.chars().any(is_word) {
                    list.push(Avoided {
                        word: word.to_string(),
                        term: term.to_string(),
                    });
                }
            }
        }
    }
    Ok(list)
}

/// A term as the glossary has it, to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Defined {
    pub term: String,
    /// What its row says, each cell with its column's name: the term's own
    /// and empty ones are left out.
    pub says: Vec<(String, String)>,
}

/// The terms `glossary` defines, in its order: the rows of each table with a
/// `Term` column. A row of another width is left out, as its cells would
/// stand under other columns.
pub fn terms(glossary: &str) -> Vec<Defined> {
    let mut found = Vec::new();
    for Table {
        header,
        columns: [at],
        rows,
    } in tables(glossary, ["term"])
    {
        let rows = rows.into_iter().map(|(_, cells)| cells);
        for cells in rows.filter(|cells| cells.len() == header.len()) {
            let term = entry::unescaped(cells[at].trim_matches('*').trim());
            let says = header.iter().zip(&cells).enumerate();
            let says = says.filter(|(n, (_, cell))| *n != at && !cell.is_empty());
            let says = says.map(|(_, (column, cell))| (column.clone(), entry::unescaped(cell)));
            found.push(Defined {
                term,
                says: says.collect(),
            });
        }
    }
    found
}

/// A table of the glossary that has the columns asked for.
struct Table<const N: usize> {
    header: Vec<String>,
    /// Where in `header` the columns asked for are, in the order asked.
    columns: [usize; N],
    /// The lines under it up to the first empty one, each with its number
    /// from 1 and its cells: none if it's no row, and maybe not as many as
    /// `header` has.
    rows: Vec<(usize, Vec<String>)>,
}

/// The tables of `glossary` whose header has all of the columns `named`, in
/// any case.
fn tables<const N: usize>(glossary: &str, named: [&str; N]) -> Vec<Table<N>> {
    let mut tables = Vec::new();
    let mut lines = (1..).zip(glossary.lines()).peekable();
    while let Some((_, line)) = lines.next() {
        let Some(header) = row(line) else { continue };
        let found = named.map(|name| header.iter().position(|c| c.eq_ignore_ascii_case(name)));
        if found.contains(&None) {
            continue;
        }
        let columns = found.map(Option::unwrap_or_default);
        // The line under a header sets its columns apart.
        if lines.next_if(|(_, l)| is_rule(l)).is_none() {
            continue;
        }
        let mut rows = Vec::new();
        while let Some((at, line)) = lines.next_if(|(_, l)| !l.trim().is_empty()) {
            // A line that's no row doesn't end the table: the rows under it
            // would go unread.
            rows.push((at, row(line).unwrap_or_default()));
        }
        tables.push(Table {
            header,
            columns,
            rows,
        });
    }
    tables
}

/// The cells of a Markdown table row, trimmed, if `line` is one: it has a
/// `|`, its outer ones may be left out, and an escaped `\|` stays in its
/// cell.
pub(crate) fn row(line: &str) -> Option<Vec<String>> {
    let line = line.trim();
    let inner = line.strip_prefix('|').unwrap_or(line);
    let (mut cells, mut cell) = (Vec::new(), String::new());
    let (mut escaped, mut closed) = (false, false);
    for c in inner.chars() {
        closed = c == '|' && !escaped;
        if closed {
            cells.push(std::mem::take(&mut cell).trim().to_string());
        } else {
            cell.push(c);
        }
        escaped = c == '\\' && !escaped;
    }
    if cells.is_empty() && !line.starts_with('|') {
        return None;
    }
    // What follows the last `|` is a cell, unless that `|` closes the row.
    if !closed {
        cells.push(cell.trim().to_string());
    }
    Some(cells)
}

/// A table's rule line: `|---|:--:|`.
pub(crate) fn is_rule(line: &str) -> bool {
    row(line).is_some_and(|cells| {
        !cells.is_empty()
            && cells
                .iter()
                .all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':' | ' ')))
    })
}

/// A character that makes a word longer: one an avoided word can't touch.
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// A line a diff adds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added<'a> {
    pub path: &'a str,
    /// Its number in the new file.
    pub line: u32,
    pub text: &'a str,
}

/// The lines `diff` adds, a `git diff` with no context lines (`-U0`), in
/// the files it keeps (not one it deletes) and named as their new path.
pub fn added(diff: &str) -> Vec<Added<'_>> {
    let (mut found, mut path, mut next, mut in_hunk) = (Vec::new(), None, 0, false);
    for line in diff.lines() {
        if line.starts_with("diff --git ") {
            (path, in_hunk) = (None, false);
        } else if let Some(hunk) = line.strip_prefix("@@ ") {
            in_hunk = true;
            next = new_start(hunk).unwrap_or(0);
        } else if in_hunk {
            if let (Some(text), Some(path)) = (line.strip_prefix('+'), path) {
                found.push(Added {
                    path,
                    line: next,
                    text,
                });
                next += 1;
            }
        } else if let Some(name) = line.strip_prefix("+++ ") {
            path = (name != "/dev/null").then(|| name.strip_prefix("b/").unwrap_or(name));
        }
    }
    found
}

/// The first line of a hunk in the new file, from what follows `@@ `:
/// `-12,3 +14,5 @@`.
fn new_start(hunk: &str) -> Option<u32> {
    let new = hunk.split(' ').nth(1)?.strip_prefix('+')?;
    new.split(',').next()?.parse().ok()
}

/// A place an added line uses an avoided word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Used<'a> {
    pub path: &'a str,
    pub line: u32,
    pub avoided: &'a Avoided,
}

/// Each place `added` uses a word of `list`, as a whole word in any case,
/// outside a file named `GLOSSARY.md`, which lists them.
pub fn uses<'a>(added: &[Added<'a>], list: &'a [Avoided]) -> Vec<Used<'a>> {
    let words: Vec<(String, &Avoided)> = list.iter().map(|a| (a.word.to_lowercase(), a)).collect();
    let mut found = Vec::new();
    for line in added {
        if line.path.rsplit('/').next() == Some("GLOSSARY.md") {
            continue;
        }
        let text = line.text.to_lowercase();
        for (word, avoided) in &words {
            if has_word(&text, word) {
                found.push(Used {
                    path: line.path,
                    line: line.line,
                    avoided,
                });
            }
        }
    }
    found
}

/// Whether `text` has `word` where no word character touches it.
fn has_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        !before.is_some_and(is_word) && !after.is_some_and(is_word)
    })
}

/// What a failed check says: each place, at most [`MOST_SHOWN`], and how
/// many more there are. Never the line, which a bot wrote.
pub fn said(used: &[Used<'_>]) -> String {
    let mut text = format!(
        "{} use{} of a word the glossary avoids:",
        used.len(),
        if used.len() == 1 { "" } else { "s" }
    );
    for u in used.iter().take(MOST_SHOWN) {
        let (word, term) = (&u.avoided.word, &u.avoided.term);
        let _ = write!(text, "\n{}:{}: `{word}`, say {term}", u.path, u.line);
    }
    if used.len() > MOST_SHOWN {
        let _ = write!(text, "\nand {} more", used.len() - MOST_SHOWN);
    }
    text
}

#[cfg(test)]
mod tests;
