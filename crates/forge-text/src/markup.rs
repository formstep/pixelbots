//! Markdown in messages, card texts and files, whoever wrote them: headings,
//! quotes, lists, tables and inline marks, each with where it came from.
//!
//! Anything else, and any mark that doesn't close, stays as written. Each
//! line stays a line. Asks are never read this way. How a piece looks on
//! screen is the view's to decide, not this module's.

mod brief;
#[cfg(test)]
mod code_tests;
mod fence;
mod gist;
mod inline;
mod link;
mod opening;
mod paragraphs;
#[cfg(test)]
mod phone;
mod table;

pub use brief::brief;
pub use fence::Fence;
pub use gist::{Gist, gist};
pub use opening::opening;
pub use paragraphs::joined;
pub use table::{Cell, Table};

use crate::code::{End, Marks, SET_IN, indentation, quotes};
use inline::{Scope, Words};
use std::ops::Range;

/// The most digits of a list item's number.
const DIGITS: usize = 9;
/// The most `#`s of a heading.
const LEVELS: usize = 6;

/// Whether a bot's message is all there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    Whole,
    /// More of it may come: what's open in its last line may still close.
    Writing,
}

/// What a stretch of a line is there for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Voice {
    Words,
    /// The words of a heading.
    Heading,
    /// Words that point somewhere: their address follows them, unless they
    /// say it.
    Link,
    /// Words between backticks.
    Code,
    /// The backticks on one side of them.
    Ticks,
    /// A list item's marker.
    Marker,
    /// A task's box, or the `~~` around struck words.
    Mark,
    /// Where a link points, its parentheses too.
    Address,
    /// One blank column, whatever the message has there.
    Blank,
    /// A picture's opening marker, drawn as `picture `; nothing is loaded.
    Picture,
    /// An explicit line break inside one table cell.
    Break,
}

/// What a stretch of a line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub voice: Voice,
    pub bold: bool,
    pub italic: bool,
    pub struck: bool,
}

impl Look {
    const TEXT: Self = Self::of(Voice::Words);
    const MARK: Self = Self::of(Voice::Mark);
    const BOLD: Self = Self {
        bold: true,
        ..Self::TEXT
    };
    const HEADING: Self = Self {
        bold: true,
        ..Self::of(Voice::Heading)
    };

    const fn of(voice: Voice) -> Self {
        Self {
            voice,
            bold: false,
            italic: false,
            struck: false,
        }
    }
}

/// A stretch of a line, by its bytes in the message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub at: Range<usize>,
    pub look: Look,
}

/// A line of the message outside tables and code blocks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line {
    pub quote: Option<Quote>,
    /// The columns before its first word, in its quote.
    pub indent: usize,
    /// The columns before the words it wraps to the rows below.
    pub hang: usize,
    pub pieces: Vec<Piece>,
    /// Whether it's a heading, also when no piece of its title has that
    /// voice: one of only code or links doesn't.
    pub heading: bool,
    pub rule: Option<Rule>,
}

impl Line {
    /// Whether the bot left this line empty.
    pub fn is_blank(&self) -> bool {
        self.pieces.is_empty() && self.rule.is_none()
    }
}

/// A line that's drawn, not written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// Under a first heading, as wide as its words.
    Under,
    /// In place of the line, across the text.
    Across,
}

/// The quote a block is in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quote {
    /// The columns before its first `>`.
    pub indent: usize,
    pub levels: usize,
    /// The original lines of its block from the first `>`, for a window
    /// with no room for that many quote marks.
    pub line: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Line(Line),
    Fence(Fence),
    Table(Table),
}

impl Block {
    pub fn quote(&self) -> Option<&Quote> {
        match self {
            Self::Line(line) => line.quote.as_ref(),
            Self::Fence(fence) => fence.quote.as_ref(),
            Self::Table(table) => table.quote.as_ref(),
        }
    }
}

/// What `text` marks up, in order: a block for each line, table and code
/// block.
pub fn read(text: &str, reply: Reply) -> Vec<Block> {
    let lines: Vec<Range<usize>> = lines(text).collect();
    let mut reader = Reader::new(text, last_comment(text, &(0..text.len())));
    let mut blocks = Vec::new();
    let mut rest = lines.as_slice();
    while !rest.is_empty() {
        let taken = reader.next(rest, reply, &mut blocks);
        rest = &rest[taken..];
    }
    blocks
}

/// A line of the one stretch `at`, set in by `indent`, nothing read in it.
pub fn written(at: Range<usize>, indent: usize) -> Line {
    if at.is_empty() {
        return Line::default();
    }
    let pieces = vec![Piece {
        at,
        look: Look::TEXT,
    }];
    Line {
        indent,
        hang: indent,
        pieces,
        ..Line::default()
    }
}

/// Where each line of `text` is, without its line break.
fn lines(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut from = 0;
    text.split('\n').map(move |line| {
        let at = from..from + line.len();
        from = at.end + 1;
        at
    })
}

/// A list item later lines may go on from: the columns before its marker
/// and before its words.
#[derive(Debug)]
struct Item {
    indent: usize,
    hang: usize,
}

/// The list items a line may be in, each set in further than the last.
#[derive(Debug, Default)]
struct Items(Vec<Item>);

/// Where a line's words go.
struct Place {
    indent: usize,
    /// Whether it's set in on purpose.
    set_in: bool,
}

impl Items {
    /// Keeps the items a line set in by `indent` is in, and says where it
    /// goes.
    fn place(&mut self, indent: usize) -> Place {
        while self.0.last().is_some_and(|item| item.indent >= indent) {
            self.0.pop();
        }
        let hang = self.0.last().map(|item| item.hang);
        let set_in = indent >= hang.unwrap_or(0) + SET_IN;
        Place {
            indent: hang.filter(|_| !set_in).unwrap_or(indent),
            set_in,
        }
    }
}

/// Where the last `-->` in `at` ends; 0 if there's none.
fn last_comment(text: &str, at: &Range<usize>) -> usize {
    let found = text[at.clone()].rfind("-->");
    found.map_or(0, |end| at.start + end + "-->".len())
}

/// Lines that go on from one another: up to a blank one, or one that
/// starts a block of its own.
#[derive(Debug, Default)]
struct Paragraph {
    /// Where the line after it starts.
    end: usize,
    /// Where its last `-->` ends; 0 if it has none.
    comments: usize,
}

impl Paragraph {
    /// The one the first of `lines` starts.
    fn read(text: &str, lines: &[Range<usize>]) -> Self {
        let first = text[lines[0].clone()].trim_start();
        let alone = heading(first).is_some() || link::footnote(first).is_some();
        let more = lines[1..]
            .iter()
            .take_while(|at| !alone && !starts_block(&text[(*at).clone()]));
        let last = more.last().unwrap_or(&lines[0]);
        Self {
            end: last.end + 1,
            comments: last_comment(text, &(lines[0].start..last.end)),
        }
    }
}

/// Whether `line` can't go on from the line above it.
fn starts_block(line: &str) -> bool {
    let words = line.trim();
    words.is_empty()
        || Marks::opening(words).is_some()
        || quotes(words).is_some()
        || heading(words).is_some()
        || link::footnote(words).is_some()
        || marker(words).is_some()
        || is_rule(words)
        || table::is_row(words)
}

/// Reads a message's lines, each after the ones above it.
struct Reader<'a> {
    text: &'a str,
    /// Where the message's last `-->` ends; 0 if it has none.
    comments: usize,
    /// The one the line being read is in.
    paragraph: Paragraph,
    /// Nothing is read before this: a comment goes on to here, or a table
    /// that's kept as written.
    written_to: usize,
    items: Items,
}

impl<'a> Reader<'a> {
    fn new(text: &'a str, comments: usize) -> Self {
        Self {
            text,
            comments,
            paragraph: Paragraph::default(),
            written_to: 0,
            items: Items::default(),
        }
    }

    /// Adds what the first of `lines` starts to `blocks`, a quote's all at
    /// once, and says how many of them it is.
    fn next(&mut self, lines: &[Range<usize>], reply: Reply, blocks: &mut Vec<Block>) -> usize {
        if let Some((quoted, taken)) = self.quoted(lines, reply) {
            blocks.extend(quoted);
            return taken;
        }
        let (block, taken) = self.block(lines, reply);
        blocks.push(block);
        taken
    }

    /// Consecutive lines in one quote. Read their contents only once, with
    /// their own lists, and keep the original ranges for a narrow window.
    fn quoted(&mut self, lines: &[Range<usize>], reply: Reply) -> Option<(Vec<Block>, usize)> {
        if lines[0].start < self.written_to {
            return None;
        }
        let first = &self.text[lines[0].clone()];
        let (blanks, indent) = indentation(first);
        // Only a quote is placed here: a blank line leaves its list open.
        let (levels, _) = quotes(&first[blanks..])?;
        let place = self.items.place(indent);
        if place.set_in {
            return None;
        }
        let mut inner = Vec::new();
        for at in lines {
            let raw = &self.text[at.clone()];
            let (blanks, indent) = indentation(raw);
            let Some((depth, marks)) = quotes(&raw[blanks..]) else {
                break;
            };
            let next = self.items.place(indent);
            if next.set_in || depth != levels || next.indent != place.indent {
                break;
            }
            inner.push(at.start + blanks + marks..at.end);
        }
        let reply = if inner.len() < lines.len() {
            Reply::Whole
        } else {
            reply
        };
        let mut reader = Self::new(self.text, self.comments);
        let mut blocks = Vec::new();
        let mut from = 0;
        while from < inner.len() {
            let (mut block, taken) = reader.block(&inner[from..], reply);
            let start = lines[from].start;
            let blanks = indentation(&self.text[lines[from].clone()]).0;
            let quote = Quote {
                indent: place.indent,
                levels,
                line: start + blanks..lines[from + taken - 1].end,
            };
            match &mut block {
                Block::Line(line) => line.quote = Some(quote),
                Block::Fence(fence) => fence.quote = Some(quote),
                Block::Table(table) => table.quote = Some(quote),
            }
            blocks.push(block);
            from += taken;
        }
        self.written_to = self.written_to.max(reader.written_to);
        Some((blocks, inner.len()))
    }

    /// The block the first of `lines` starts, and how many of them it is.
    fn block(&mut self, lines: &[Range<usize>], reply: Reply) -> (Block, usize) {
        let at = lines[0].clone();
        if at.start >= self.written_to {
            if let Some((mut fence, taken)) = fence::read(self.text, lines) {
                self.place_fence(&mut fence, &at);
                return (Block::Fence(fence), taken);
            }
            if let Some((table, taken)) = self.table(lines, reply) {
                return (Block::Table(table), taken);
            }
        }
        if at.start >= self.paragraph.end {
            self.paragraph = Paragraph::read(self.text, lines);
        }
        let end = match reply {
            Reply::Writing if lines.len() == 1 => End::Open,
            _ => End::Ended,
        };
        let line = if at.start < self.written_to {
            self.written_then_read(&at, end)
        } else {
            let mut items = std::mem::take(&mut self.items);
            let line = self.words(at, &mut items, end);
            self.items = items;
            line
        };
        (Block::Line(line), 1)
    }

    /// The table the first of `lines` starts, if it does.
    fn table(&mut self, lines: &[Range<usize>], reply: Reply) -> Option<(Table, usize)> {
        let first = &self.text[lines[0].clone()];
        if !table::is_row(first) {
            return None;
        }
        let place = self.items.place(indentation(first).1);
        if place.set_in {
            return None;
        }
        // The line being written isn't a row until it ends.
        let ended = match reply {
            Reply::Whole => lines,
            Reply::Writing => &lines[..lines.len() - 1],
        };
        match table::read(self.text, ended, place.indent)? {
            (table::Rows::Table(table), taken) => Some((table, taken)),
            (table::Rows::Sparse, taken) => {
                self.written_to = lines[taken - 1].end;
                None
            }
        }
    }

    /// A line that starts where nothing is read: what's left of it after
    /// that is read for marks.
    fn written_then_read(&mut self, at: &Range<usize>, end: End) -> Line {
        let (blanks, indent) = indentation(&self.text[at.clone()]);
        let place = self.items.place(indent);
        let words = at.start + blanks..at.end;
        let from = self.written_to.clamp(words.start, words.end);
        let mut line = written(words.start..from, place.indent);
        if from < words.end {
            self.inline(from..words.end, Look::TEXT, end, &mut line.pieces);
        }
        line
    }

    /// Place code under its item's words. If its opening line also opens
    /// items, keep every marker to draw beside the first row of code.
    fn place_fence(&mut self, fence: &mut Fence, at: &Range<usize>) {
        let (blanks, indent) = indentation(&self.text[at.clone()]);
        let place = self.items.place(indent);
        let mut prefix = Line {
            indent: place.indent,
            ..Line::default()
        };
        let mut from = at.start + blanks;
        let mut column = place.indent;
        while from < fence.opening.start {
            let Some(marker) = marker(&self.text[from..at.end]) else {
                break;
            };
            let rest = &self.text[from + marker..fence.opening.start];
            let (spaces, columns) = indentation(rest);
            let end = from + marker + spaces;
            prefix.pieces.push(Piece {
                at: from..from + marker,
                look: Look::of(Voice::Marker),
            });
            prefix.pieces.push(Piece {
                at: from + marker..end,
                look: Look::TEXT,
            });
            let hang = column + marker + columns;
            self.items.0.push(Item {
                indent: column,
                hang,
            });
            column = hang;
            from = end;
        }
        fence.indent = column;
        if !prefix.pieces.is_empty() {
            prefix.hang = column;
            fence.prefix = Some(prefix);
        }
    }

    /// The line at `at`, after the open list `items`: a rule, a heading, a
    /// list item or plain words.
    fn words(&mut self, at: Range<usize>, items: &mut Items, end: End) -> Line {
        let (blanks, indent) = indentation(&self.text[at.clone()]);
        let at = at.start + blanks..at.end;
        let words = &self.text[at.clone()];
        if words.is_empty() {
            return Line::default();
        }
        let place = items.place(indent);
        let mut line = Line {
            indent: place.indent,
            hang: place.indent,
            ..Line::default()
        };
        if !place.set_in && end == End::Ended && is_rule(words) {
            line.rule = Some(Rule::Across);
            return line;
        }
        if let Some(level) = heading(words).filter(|_| !place.set_in) {
            line.heading = true;
            let title = words[level..].trim();
            let start = at.end - words[level..].trim_start().len();
            let look = Look {
                italic: level > 2,
                ..Look::HEADING
            };
            line.rule = (level == 1 && end == End::Ended).then_some(Rule::Under);
            self.inline(start..start + title.len(), look, end, &mut line.pieces);
            return line;
        }
        if let Some(marker) = marker(words) {
            let line = self.item(&at, indent, marker, end);
            let hang = line.hang;
            items.0.push(Item { indent, hang });
            return line;
        }
        // A table's columns line up only as it's written.
        if words.starts_with('|') {
            return written(at, place.indent);
        }
        self.inline(at, Look::TEXT, end, &mut line.pieces);
        line
    }

    /// The list item at `at`, set in by `indent`, whose marker is `marker`
    /// long: its words hang after that, and after its box if it's a task.
    fn item(&mut self, at: &Range<usize>, indent: usize, marker: usize, end: End) -> Line {
        let words = &self.text[at.clone()];
        let mut pieces = Vec::new();
        let mut add = |part: Range<usize>, look| {
            let at = at.start + part.start..at.start + part.end;
            pieces.push(Piece { at, look });
        };
        let mut from = marker;
        add(0..marker, Look::of(Voice::Marker));
        if let Some((before, after)) = task(&words[marker..]) {
            add(marker..marker + before, Look::TEXT);
            add(marker + before..marker + after, Look::MARK);
            from += after;
        }
        let spaces = words[from..].len() - words[from..].trim_start_matches(' ').len();
        self.inline(at.start + from..at.end, Look::TEXT, end, &mut pieces);
        Line {
            indent,
            hang: indent + from + spaces,
            pieces,
            ..Line::default()
        }
    }

    /// Adds the pieces of the words at `at`, and remembers a comment that
    /// goes on below them.
    fn inline(&mut self, at: Range<usize>, look: Look, end: End, pieces: &mut Vec<Piece>) {
        let line = self.text[..at.start].rfind('\n').map_or(0, |n| n + 1);
        // A comment that starts its line may go on over anything; another
        // ends in its paragraph, or a `<!--` would pair with any arrow.
        let first_comment = if self.text[line..at.start].trim().is_empty() {
            self.comments
        } else {
            self.paragraph.comments
        };
        let words = Words {
            text: self.text,
            at,
            look,
            end,
            scope: Scope::Line,
            comments: self.paragraph.comments,
            first_comment,
        };
        self.written_to = self.written_to.max(words.read(pieces));
    }
}

/// Whether `words` are a rule and nothing else.
fn is_rule(words: &str) -> bool {
    let words = words.trim_end();
    let dashes = words.len() >= 3 && words.bytes().all(|b| b == b'-');
    dashes || words == "***" || words == "___"
}

/// How many `#`s `words` start with, if they make a heading of the words
/// after them.
fn heading(words: &str) -> Option<usize> {
    let level = words.len() - words.trim_start_matches('#').len();
    let title = &words[level..];
    let named = title.starts_with(' ') && !title.trim().is_empty();
    ((1..=LEVELS).contains(&level) && named).then_some(level)
}

/// The length of the list marker `words` starts with, if a space and then
/// words follow it.
fn marker(words: &str) -> Option<usize> {
    let digits = words.bytes().take_while(u8::is_ascii_digit).count();
    let end = match digits {
        0 if words.starts_with(['-', '*', '+']) => 1,
        1..=DIGITS if words[digits..].starts_with(['.', ')']) => digits + 1,
        _ => return None,
    };
    let after = &words[end..];
    (after.starts_with(' ') && !after.trim().is_empty()).then_some(end)
}

/// Where in `item`, what follows a list item's marker, its task's box
/// starts and ends, if a space and then words follow one.
fn task(item: &str) -> Option<(usize, usize)> {
    let start = item.len() - item.trim_start_matches(' ').len();
    let boxes = ["[ ] ", "[x] ", "[X] "];
    let done = boxes.iter().any(|b| item[start..].starts_with(b));
    let end = start + "[x]".len();
    (done && !item[end..].trim().is_empty()).then_some((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pieces of `text`, each in what stands for its look: `<bold>`,
    /// `/italic/`, `-struck-`, `{mark}`, `_` for a blank, and the rest as it
    /// is.
    pub(super) fn shown(text: &str, pieces: &[Piece]) -> String {
        let piece = |p: &Piece| {
            let mut words = text[p.at.clone()].to_string();
            match p.look.voice {
                Voice::Mark | Voice::Marker | Voice::Ticks => return format!("{{{words}}}"),
                Voice::Blank => return "_".into(),
                Voice::Picture => return "picture ".into(),
                Voice::Break => return "\n".into(),
                Voice::Address => return words,
                Voice::Words | Voice::Heading | Voice::Link | Voice::Code => {}
            }
            if p.look.struck {
                words = format!("-{words}-");
            }
            if p.look.italic {
                words = format!("/{words}/");
            }
            if p.look.bold {
                words = format!("<{words}>");
            }
            words
        };
        pieces.iter().map(piece).collect()
    }

    fn blocks(text: &str, reply: Reply) -> Vec<String> {
        let line = |line: Line| {
            let rule = match line.rule {
                Some(Rule::Under) => "\u{332}",
                Some(Rule::Across) => "a rule",
                None => "",
            };
            let quote = line.quote.map_or(0, |q| q.levels);
            format!("{}{}{rule}", "> ".repeat(quote), shown(text, &line.pieces))
        };
        read(text, reply)
            .into_iter()
            .map(|block| {
                let quote = block.quote().map_or(0, |q| q.levels);
                match block {
                    Block::Line(it) => line(it),
                    Block::Fence(_) => format!("{}a fence", "> ".repeat(quote)),
                    Block::Table(_) => format!("{}a table", "> ".repeat(quote)),
                }
            })
            .collect()
    }

    /// The blocks of `text`, a message that's all there.
    pub(super) fn looks(text: &str) -> Vec<String> {
        blocks(text, Reply::Whole)
    }

    pub(super) fn look(text: &str) -> String {
        looks(text).join("\n")
    }

    /// The same, of a message being written.
    pub(super) fn writing(text: &str) -> String {
        blocks(text, Reply::Writing).join("\n")
    }

    /// Each line's columns before its first row and before the rest.
    fn set_in(text: &str) -> Vec<(usize, usize)> {
        read(text, Reply::Whole)
            .into_iter()
            .filter_map(|block| match block {
                Block::Line(line) => Some((line.indent, line.hang)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn each_piece_says_where_it_came_from() {
        let text = "é\n- **fix** #61";
        let Block::Line(line) = read(text, Reply::Whole).remove(1) else {
            panic!("a line");
        };
        let from: Vec<(&str, Look)> = line
            .pieces
            .iter()
            .map(|p| (&text[p.at.clone()], p.look))
            .collect();
        assert_eq!(
            from,
            [
                ("-", Look::of(Voice::Marker)),
                (" ", Look::TEXT),
                ("fix", Look::BOLD),
                (" #61", Look::TEXT)
            ]
        );
    }

    #[test]
    fn a_heading_is_bold_and_only_a_first_has_a_rule() {
        for (text, shown) in [
            ("# A", "<A>\u{332}"),
            ("## A *b*", "<A ></b/>"),
            ("### A **b** c", "</A /></b/></ c/>"),
            ("###### `a` b", "{`}a{`}</ b/>"),
            ("# A #", "<A #>\u{332}"),
            ("  #   A", "<A>\u{332}"),
            ("- a\n  # B", "{-} a\n<B>\u{332}"),
            ("    # A", "# A"),
            ("- a\n      # B", "{-} a\n# B"),
            ("A\n===", "A\n==="),
            ("A\n---", "A\na rule"),
        ] {
            assert_eq!(look(text), shown, "{text:?}");
        }
        for text in ["#61", "#all", "#", "# ", "####### A", "x # A"] {
            assert_eq!(look(text), text, "{text:?}");
        }
        assert_eq!(
            look("\\# A"),
            "# A",
            "an escaped hash never opens a heading"
        );
        assert_eq!(writing("# A"), "<A>", "its rule waits for the line's end");
        assert_eq!(writing("# A\n"), "<A>\u{332}\n");
    }

    #[test]
    fn a_rule_is_dashes_or_three_stars_or_underscores_alone() {
        for text in [
            "---",
            "-----",
            "***",
            "___",
            "  ---  ",
            "-".repeat(90).as_str(),
        ] {
            assert_eq!(look(text), "a rule", "{text:?}");
        }
        for text in ["--", "****", "____", "--- a", "---|", "a ---", "    ---"] {
            assert_eq!(look(text), text.trim_start(), "{text:?}");
        }
        assert_eq!(writing("---"), "---");
        assert_eq!(writing("---\n"), "a rule\n");
    }

    #[test]
    fn a_quotes_lines_are_read_as_any_others() {
        for (text, shown) in [
            ("> a **b**", "> a <b>"),
            (">\n> a", "> \n> a"),
            (">> a\n> > b", "> > a\n> > b"),
            ("> # A\n> ---\n> - b", "> <A>\u{332}\n> a rule\n> {-} b"),
            ("- a\n  > b", "{-} a\n> b"),
            ("> ```\n> **a**\n> ```\n> **b**", "> a fence\n> <b>"),
            ("> ```\n> *a*\n\n> *b*", "> a fence\n\n> /b/"),
            ("> | *a* |\n> |---|", "> a table"),
            (">a", ">a"),
            ("> >a", "> >a"),
            ("    > a", "> a"),
        ] {
            assert_eq!(look(text), shown, "{text:?}");
        }
        let quote = |text: &str| match read(text, Reply::Whole).pop() {
            Some(Block::Line(line)) => line.quote.map(|q| (q.indent, q.levels)),
            _ => None,
        };
        assert_eq!(quote("- a\n  > b"), Some((2, 1)));
        assert_eq!(quote("    > a"), None, "set in on purpose");
    }

    #[test]
    fn a_tasks_words_hang_after_its_box() {
        assert_eq!(look("- [x] a\n1. [ ] **b**"), "{-} {[x]} a\n{1.} {[ ]} <b>");
        assert_eq!(set_in("- [x] a\n  on"), [(0, 6), (6, 6)]);
        assert_eq!(set_in("1. a\n   - [X] b"), [(0, 3), (3, 9)]);
        for text in ["- [ ]", "- [x]", "- [y] a", "- [x]a", "- [] a"] {
            let shown = text.replacen('-', "{-}", 1);
            assert_eq!(look(text), shown, "{text:?}");
        }
        assert_eq!(look("- [x](./a)"), "{-} x_(./a)", "a link");
    }

    #[test]
    fn what_goes_on_from_a_list_item_hangs_under_its_words() {
        assert_eq!(look("- a\n* b\n+ c\n1. d\n12) e"), {
            "{-} a\n{*} b\n{+} c\n{1.} d\n{12)} e"
        });
        for text in [
            "-no space",
            "- ",
            "-",
            "1.5 is a number",
            "1234567890. too long",
        ] {
            assert_eq!(look(text), text, "{text:?}");
        }
        for (text, columns) in [
            ("- a\n  on", vec![(0, 2), (2, 2)]),
            ("- a\n on", vec![(0, 2), (2, 2)]),
            ("1. a\n    on", vec![(0, 3), (3, 3)]),
            ("12)  a", vec![(0, 5)]),
            // A nested item, then a line of each.
            (
                "- a\n  - b\n    of b\n  of a",
                vec![(0, 2), (2, 4), (4, 4), (2, 2)],
            ),
            // Over a blank line, until a line at the edge.
            (
                "- a\n\n  on\nnot\n  plain",
                vec![(0, 2), (0, 0), (2, 2), (0, 0), (2, 2)],
            ),
            // Set in on purpose, its spaces stay.
            ("- a\n      code", vec![(0, 2), (6, 6)]),
            ("    code\n\tcode", vec![(4, 4), (4, 4)]),
        ] {
            assert_eq!(set_in(text), columns, "{text:?}");
        }
    }

    /// A message is read again for each frame: marks that never close
    /// mustn't each be looked for to its end. Read in time with the square
    /// of their length, these would take minutes.
    #[test]
    fn a_long_line_of_open_marks_is_read_once() {
        for mark in [
            "**a ", "*a ", "~~a ", "[", "[a](", "[a](/b ", "![a", "[a][", "~ ", "|", "<a ",
            "<!-- ", "( ", "**~~", "*a **b ", "_a", "__a", "http://", "![a](",
        ] {
            let text = mark.repeat(100_000);
            assert!(look(&text) == text, "{mark:?}");
            assert_eq!(read(&text, Reply::Writing).len(), 1, "{mark:?}");
            let lines = format!("{mark}\n").repeat(100_000);
            assert!(read(&lines, Reply::Whole).len() <= 100_001, "{mark:?}");
        }
        for mark in [
            "~",
            "a~",
            ">",
            "[a][b]",
            "[![a](b)](",
            "]",
            ")",
            "--> <!-- ",
            "<a> ",
        ] {
            read(&mark.repeat(100_000), Reply::Whole);
        }
        for lines in ["a <!--\n", "a <!--\n\n", "<!--\n", "- a <!--\n"] {
            let text = lines.repeat(100_000);
            read(&text, Reply::Whole);
            read(&format!("{text}\n-->"), Reply::Whole);
        }
        assert_eq!(look(&"\\".repeat(100_000)), "\\".repeat(50_000));
        assert_eq!(look(&"_a_ ".repeat(100_000)), "_a_ ".repeat(100_000));
        let nested = "[a](".repeat(100_000) + &")".repeat(100_000);
        assert!(look(&nested) == nested, "nested parentheses");
        let ticks: String = (1..600).map(|n| "`".repeat(n) + " ").collect();
        assert_eq!(look(&ticks), ticks);
    }

    #[test]
    fn ten_thousand_levels_are_read_in_time_with_their_length() {
        const DEEP: usize = 10_000;
        let quote = read(&"> ".repeat(DEEP), Reply::Whole);
        let Some(Block::Line(line)) = quote.first() else {
            panic!("a line");
        };
        assert_eq!(line.quote.as_ref().map(|q| q.levels), Some(DEEP));
        let list: String = (0..DEEP).map(|n| " ".repeat(n) + "- a\n").collect();
        let columns = set_in(&list);
        assert_eq!(columns[DEEP - 1], (DEEP - 1, DEEP + 1));
    }

    #[test]
    fn literal_lines_are_read_for_no_marks() {
        let line = written(0..9, 2);
        assert_eq!(
            line.pieces,
            [Piece {
                at: 0..9,
                look: Look::TEXT
            }]
        );
        assert_eq!(line.indent, 2);
        assert_eq!(line.hang, 2);
        assert!(written(0..0, 0).is_blank());
    }
}
