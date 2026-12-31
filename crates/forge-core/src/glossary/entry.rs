//! A glossary term as a bot proposes it (spec §5.4, ADR 24), and the
//! glossary with it: a row of the glossary's table, added, or put in place
//! of the term's row.
//!
//! The row is written into the file as it is when it's shown and when it's
//! accepted, so terms proposed in one interview don't stale each other.
//! What it writes is read back by [`super::avoid_list`], whose Avoid cell
//! the wording check blocks on: a row it can't read is refused here.

use super::{Avoided, avoid_list, is_rule, row};
use crate::text::{Lines, unseen};

/// The most a term, or a word it avoids, may be, in characters.
pub const MAX_TERM: usize = 80;
/// The most its meaning may be, in characters.
pub const MAX_MEANING: usize = 1_000;
/// The most words it may avoid.
pub const MAX_AVOID: usize = 20;

/// A term, what it means, and the words a team doesn't use for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub term: String,
    pub meaning: String,
    pub avoid: Vec<String>,
}

/// A new glossary's start, when there's no file or no table to add to.
const NEW_TABLE: &str = "| Term | Meaning | Avoid |\n|---|---|---|";

impl Entry {
    /// Check what a bot gave: each cell on one line, with a letter or a
    /// digit, nothing a person wouldn't see, no `\` (which would hide the
    /// `|` that ends a cell) and no more than the limits; a word it avoids
    /// holds no `,`, which parts the Avoid cell's words, nor `|`, which the
    /// wording check would read escaped. The term's `*` and the words'
    /// `` ` `` are left out, as the wording check leaves them; a `|` in the
    /// term or its meaning is written escaped. Neither the term nor a word
    /// holds a `` ` ``, which would end the quote Forge's own lines put
    /// them in.
    pub fn new(term: &str, meaning: &str, avoid: &[String]) -> Result<Self, String> {
        let term = term.trim().trim_matches('*').trim();
        let meaning = meaning.trim();
        cell("term", term, MAX_TERM)?;
        unquoted("term", term)?;
        cell("meaning", meaning, MAX_MEANING)?;
        if avoid.len() > MAX_AVOID {
            return Err(format!(
                "it avoids {} words; at most {MAX_AVOID}",
                avoid.len()
            ));
        }
        let mut words = Vec::new();
        for word in avoid {
            let word = word.trim().trim_matches('`').trim();
            cell("a word it avoids", word, MAX_TERM)?;
            unquoted("a word it avoids", word)?;
            if let Some(c) = word.chars().find(|c| matches!(c, ',' | '|')) {
                return Err(format!(
                    "the word it avoids `{word}` holds a `{c}`, which the Avoid cell can't hold"
                ));
            }
            if word.eq_ignore_ascii_case(term) {
                return Err(format!("`{word}` is the term itself"));
            }
            if !words.iter().any(|w: &String| w.eq_ignore_ascii_case(word)) {
                words.push(word.to_string());
            }
        }
        Ok(Self {
            term: term.into(),
            meaning: meaning.into(),
            avoid: words,
        })
    }

    /// `glossary` (empty for none) with this term's row: in place of the
    /// term's row in the first table with a Term column, keeping the cells
    /// this doesn't say, or after its last row. With no such table, a new
    /// one is added at the end. Refused: a table without a Meaning column,
    /// words to avoid where it has no Avoid column, two rows for the term,
    /// a glossary the avoid list can't be read from or with two such
    /// tables, a row of another width, and a row at odds with another
    /// ([`Self::clash`]).
    pub fn into_glossary(&self, glossary: &str) -> Result<String, String> {
        avoid_list(glossary).map_err(|why| format!("the glossary can't be read: {why}"))?;
        let mut lines: Vec<&str> = glossary.lines().collect();
        let written = if let Some(table) = Table::find(&lines)? {
            let line = table.row_for(self, &lines)?;
            match table.rows_of(&self.term, &lines).as_slice() {
                [] => lines.insert(table.end, &line),
                [at] => lines[*at] = &line,
                _ => return Err(format!("the glossary has two rows for `{}`", self.term)),
            }
            join(&lines, glossary)
        } else {
            let table = format!("{NEW_TABLE}\n{}", self.row(3, 0, 1, Some(2)));
            if glossary.trim().is_empty() {
                format!("# Glossary\n\n{table}\n")
            } else {
                format!("{}\n\n{table}\n", glossary.trim_end())
            }
        };
        let avoided =
            avoid_list(&written).map_err(|why| format!("its row can't be read back: {why}"))?;
        let lines: Vec<&str> = written.lines().collect();
        let table =
            Table::find(&lines).map_err(|why| format!("its row can't be read back: {why}"))?;
        let terms = table.map_or_else(Vec::new, |t| t.terms(&lines));
        match self.clash(&avoided, &terms) {
            Some(why) => Err(why),
            None => Ok(written),
        }
    }

    /// Why this row is at odds with the glossary's other rows, if it is: a
    /// word it avoids is another row's term or is avoided for another
    /// term, or its term is a word avoided for another. The wording check
    /// would block a term the glossary itself defines.
    fn clash(&self, avoided: &[Avoided], terms: &[String]) -> Option<String> {
        let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
        let others = || {
            avoided
                .iter()
                .filter(|a| !same(&unescaped(&a.term), &self.term))
        };
        if let Some(a) = others().find(|a| same(&a.word, &self.term)) {
            return Some(format!(
                "`{}` is a word the glossary avoids, for `{}`",
                self.term, a.term
            ));
        }
        for word in &self.avoid {
            if let Some(term) = terms.iter().find(|t| same(t, word)) {
                return Some(format!("`{word}` is the glossary's term `{term}`"));
            }
            if let Some(a) = others().find(|a| same(&a.word, word)) {
                return Some(format!("`{word}` is avoided already, for `{}`", a.term));
            }
        }
        None
    }

    /// Its row in a table of `width` columns, empty but for its own.
    fn row(&self, width: usize, term: usize, meaning: usize, avoid: Option<usize>) -> String {
        let mut cells = vec![String::new(); width];
        cells[term] = escaped(&self.term);
        cells[meaning] = escaped(&self.meaning);
        if let Some(avoid) = avoid {
            cells[avoid] = self
                .avoid
                .iter()
                .map(|w| escaped(w))
                .collect::<Vec<_>>()
                .join(", ");
        }
        format!("| {} |", cells.join(" | "))
    }
}

/// A table with a Term column: where its columns are, and the line after
/// its last row.
struct Table {
    header: usize,
    width: usize,
    term: usize,
    meaning: Option<usize>,
    avoid: Option<usize>,
    end: usize,
}

impl Table {
    /// The table whose header has a Term column, as the avoid list reads
    /// one: its header, the rule under it, and its rows up to the first
    /// empty line; none if no table has one. Refused: a second such table,
    /// which a term could be written to or read from, and a row whose
    /// cells aren't its header's, which would put a cell under another
    /// column.
    fn find(lines: &[&str]) -> Result<Option<Self>, String> {
        let mut found: Option<Self> = None;
        let mut at = 0;
        while at < lines.len() {
            let Some(table) = Self::at(lines, at) else {
                at += 1;
                continue;
            };
            if found.is_some() {
                return Err(format!(
                    "line {}: a second table with a Term column; Forge writes a term only into \
                     a glossary with one",
                    at + 1
                ));
            }
            for (row_at, line) in lines.iter().enumerate().take(table.end).skip(at + 2) {
                let cells = row(line).map_or(0, |cells| cells.len());
                if cells != table.width {
                    return Err(format!(
                        "line {}: its row has {cells} cells where its table's header has {}",
                        row_at + 1,
                        table.width
                    ));
                }
            }
            at = table.end;
            found = Some(table);
        }
        Ok(found)
    }

    /// The table whose header is line `at`, if it has a Term column.
    fn at(lines: &[&str], at: usize) -> Option<Self> {
        let header = row(lines[at])?;
        let column = |name: &str| header.iter().position(|c| c.eq_ignore_ascii_case(name));
        let term = column("term")?;
        if !lines.get(at + 1).is_some_and(|l| is_rule(l)) {
            return None;
        }
        let rows = lines[at + 2..].iter().take_while(|l| !l.trim().is_empty());
        Some(Self {
            header: at,
            width: header.len(),
            term,
            meaning: column("meaning"),
            avoid: column("avoid"),
            end: at + 2 + rows.count(),
        })
    }

    /// The terms of its rows, as written.
    fn terms(&self, lines: &[&str]) -> Vec<String> {
        lines[self.header + 2..self.end]
            .iter()
            .filter_map(|l| row(l)?.get(self.term).cloned())
            .map(|cell| unescaped(cell.trim_matches('*').trim()))
            .collect()
    }

    /// The lines of the rows for `term`, whatever their case.
    fn rows_of(&self, term: &str, lines: &[&str]) -> Vec<usize> {
        let first = self.header + 2;
        (first..self.end)
            .filter(|&at| {
                row(lines[at])
                    .and_then(|cells| cells.get(self.term).cloned())
                    .is_some_and(|cell| {
                        unescaped(cell.trim_matches('*').trim()).eq_ignore_ascii_case(term)
                    })
            })
            .collect()
    }

    /// The entry's row for this table: the term's own row with its cells
    /// changed, keeping the ones it doesn't say, or a new one.
    fn row_for(&self, entry: &Entry, lines: &[&str]) -> Result<String, String> {
        let Some(meaning) = self.meaning else {
            return Err("the glossary's table has no Meaning column".into());
        };
        if !entry.avoid.is_empty() && self.avoid.is_none() {
            return Err(
                "the glossary's table has no Avoid column, so no word can be avoided".into(),
            );
        }
        let new = entry.row(self.width, self.term, meaning, self.avoid);
        let Some(&at) = self.rows_of(&entry.term, lines).first() else {
            return Ok(new);
        };
        let mut cells = row(lines[at]).unwrap_or_default();
        let mine = row(&new).unwrap_or_default();
        for column in [Some(self.term), Some(meaning), self.avoid]
            .into_iter()
            .flatten()
        {
            if let (Some(cell), Some(said)) = (cells.get_mut(column), mine.get(column)) {
                cell.clone_from(said);
            }
        }
        Ok(format!("| {} |", cells.join(" | ")))
    }
}

/// One cell's text, checked.
fn cell(what: &str, text: &str, most: usize) -> Result<(), String> {
    if text.is_empty() {
        return Err(format!("the {what} is empty"));
    }
    if !text.chars().any(char::is_alphanumeric) {
        return Err(format!("the {what} has no letter or digit"));
    }
    if text.chars().count() > most {
        return Err(format!("the {what} is over {most} characters"));
    }
    if let Some(c) = unseen(text, Lines::One) {
        return Err(format!(
            "the {what} holds {c:?}, which a person wouldn't see as it is"
        ));
    }
    if text.contains('\\') {
        return Err(format!(
            "the {what} holds a `\\`, which the glossary's table can't hold"
        ));
    }
    Ok(())
}

/// Refuse a `` ` `` in what Forge quotes in its own lines.
fn unquoted(what: &str, text: &str) -> Result<(), String> {
    if text.contains('`') {
        return Err(format!(
            "the {what} holds a backtick, which would end the quote Forge shows it in"
        ));
    }
    Ok(())
}

fn escaped(text: &str) -> String {
    text.replace('|', "\\|")
}

pub(super) fn unescaped(text: &str) -> String {
    text.replace("\\|", "|")
}

/// `lines` as a file, ending as `like` did.
fn join(lines: &[&str], like: &str) -> String {
    let mut text = lines.join("\n");
    if like.ends_with('\n') {
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests;
