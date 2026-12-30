//! Words someone wrote, as rows: marks drawn whoever wrote them, your
//! edge or a bot's before every row, and a file's on a
//! page of its own. What counts as marked up is [`markup`]'s to say, and
//! which cards are links the chat's; who wrote it, and what a bot did,
//! aren't drawn here.

mod fence;
mod marks;
mod table;

use super::Theme;
use super::links::link;
use crate::tui::spots::Broken;
use crate::tui::view::rows::Row;
use forge::columns::drawn;
use forge_text::markup::{self, Block, Line, Quote, Reply, Rule, Voice};
use ratatui::style::Style;
use ratatui::text::Span;
use std::ops::Range;

/// The columns left of the text: a bot's face before its name, and under it
/// the bar down the side of words. Every line of text starts on the one edge
/// after them.
pub(super) const HANG: u16 = 4;
/// Where a notice of Forge's goes on under its first line.
pub(super) const UNDER: u16 = HANG + 2;
/// The blank columns before that bar.
const BEFORE_BAR: &str = "  ";
/// How much further in each level of a quote stands.
const QUOTED: usize = 2;
/// What starts every row of a bot's words, in the marks' column, with
/// color and without: nothing of Forge's or yours has it, so a bot can't
/// write a head, a notice or an ask that passes for a real one.
pub(super) const EDGE: &str = "│";
/// What starts every row of what you wrote, in the same column: thick, so
/// it's never taken for a bot's edge, with color or without.
pub(super) const MINE: &str = "▌";
/// What follows the last word of a reply being written.
const CURSOR: &str = "▍";
/// What starts every row of a quote, once for each of its levels.
const QUOTE: &str = "▎";
/// What a list item's marker is drawn as, unless it's a number.
const BULLET: &str = "•";
/// What a rule is drawn with, a column each.
pub(super) const RULE: &str = "─";

/// Words and what they're laid out on.
pub(super) struct Words<'a> {
    pub text: &'a str,
    /// Where a card that opens is named, in order.
    pub links: Vec<Range<usize>>,
    /// Where a bot mentions you, in order.
    pub you: Vec<Range<usize>>,
    pub t: &'a Theme,
    /// Columns for text, right of the marks.
    pub width: usize,
}

/// One drawn character: where it's from, what's drawn and its columns.
#[derive(Debug, Clone, Copy)]
struct Cell<'a> {
    at: usize,
    shown: &'a str,
    width: usize,
    style: Style,
    voice: Voice,
}

/// A row of a line of words, and how it came of the row above it.
struct Laid {
    spans: Vec<Span<'static>>,
    /// The columns before its words.
    edge: usize,
    broken: Option<Broken>,
}

impl From<Laid> for Row {
    fn from(laid: Laid) -> Self {
        Self::new(0, laid.spans).worded(laid.edge, laid.broken)
    }
}

/// A pending blank row, including the quote whose spacing it belongs to.
#[derive(Clone)]
struct Gap {
    quote: Option<Quote>,
}

impl Gap {
    fn shares_place(&self, other: &Self) -> bool {
        let place = |quote: &Option<Quote>| quote.as_ref().map(|q| (q.indent, q.levels));
        place(&self.quote) == place(&other.quote)
    }
}

/// The columns `cells` take.
fn columns(cells: &[Cell<'_>]) -> usize {
    cells.iter().map(|cell| cell.width).sum()
}

impl Cell<'_> {
    /// One blank column of it: a tab isn't drawn by itself.
    fn blank(self) -> Self {
        Self {
            shown: " ",
            width: 1,
            ..self
        }
    }
}

/// A bar down the side of words, `mark` its character on each row, and the
/// blank columns before it and them.
pub(super) fn bar(mark: &'static str, style: Style) -> [Span<'static>; 3] {
    [
        Span::raw(BEFORE_BAR),
        Span::styled(mark, Theme::solid(style)),
        Span::raw(" "),
    ]
}

/// A row of what's yours: [`MINE`] at its left.
pub(super) fn mine(t: &Theme, spans: Vec<Span<'static>>) -> Row {
    Row::new(0, spans).after(bar(MINE, t.accent))
}

impl Words<'_> {
    /// Your message: the same marks, but every row starts with [`MINE`].
    pub(super) fn yours(&self) -> Vec<Row> {
        self.blocks(Reply::Whole)
            .into_iter()
            .map(|row| row.after(bar(MINE, self.t.accent)))
            .collect()
    }

    /// A bot's message: every row starts with [`EDGE`].
    pub(super) fn bots(&self, reply: Reply) -> Vec<Row> {
        let mut rows = self.blocks(reply);
        if reply == Reply::Writing {
            self.cursor(&mut rows);
        }
        let edged = |row: Row| row.after(bar(EDGE, self.t.theirs));
        rows.into_iter().map(edged).collect()
    }

    /// A text that has its place to itself, as a memory and what you ask for
    /// on a card do: nothing is before its rows, since nothing of Forge's
    /// stands among them.
    pub(super) fn page(&self) -> Vec<Row> {
        self.blocks(Reply::Whole)
    }

    /// A Markdown file alone joins soft source breaks in paragraphs and
    /// list items. The underlying text and every word's source range stay.
    pub(super) fn file(&self) -> Vec<Row> {
        self.laid(markup::joined(self.text), Reply::Whole)
    }

    fn blocks(&self, reply: Reply) -> Vec<Row> {
        self.laid(markup::read(self.text, reply), reply)
    }

    /// What it says, its marks drawn, block by block. One blank row stands
    /// wherever some were written, around code and above headings.
    fn laid(&self, blocks: Vec<Block>, reply: Reply) -> Vec<Row> {
        let mut rows = Vec::new();
        let mut apart: Option<Gap> = None;
        let mut after_code: Option<Gap> = None;
        for block in blocks {
            let quote = block.quote().cloned();
            let marks = quote.as_ref().map_or(0, Self::quote_width);
            let literal = marks > self.width / 2;
            if let Block::Line(line) = &block
                && line.is_blank()
                && !literal
            {
                apart = Some(Gap { quote });
                continue;
            }
            let code = matches!(block, Block::Fence(_)) && !literal;
            let heading = matches!(&block, Block::Line(line) if line.heading) && !literal;
            let width = self.width.saturating_sub(marks);
            let drawn = if literal {
                self.written_quote(quote.as_ref().expect("a quote beyond half width"))
            } else {
                let drawn = match block {
                    Block::Line(line) => self
                        .words(&line, width)
                        .into_iter()
                        .map(Row::from)
                        .collect(),
                    Block::Table(table) => self
                        .table(&table, width)
                        .into_iter()
                        .map(|spans| Row::new(0, spans))
                        .collect(),
                    Block::Fence(fence) => self.fence(&fence, reply, width),
                };
                drawn
                    .into_iter()
                    .map(|row| self.quoted(row, quote.as_ref()))
                    .collect()
            };
            let gap = Gap { quote };
            let before = (code || heading).then(|| gap.clone());
            let (first, second) = match (after_code.take(), before) {
                (Some(above), Some(below)) if code && !above.shares_place(&below) => {
                    (Some(above), Some(below))
                }
                (Some(above), _) => (Some(above), None),
                (None, Some(below)) => (Some(below), None),
                (None, None) => (apart.take(), None),
            };
            if !rows.is_empty() {
                for blank in first.into_iter().chain(second) {
                    rows.push(self.quoted(Row::blank(), blank.quote.as_ref()));
                }
            }
            rows.extend(drawn);
            apart = None;
            after_code = code.then_some(gap);
        }
        if let Some(blank) = apart
            && reply == Reply::Writing
        {
            let blank = after_code.unwrap_or(blank);
            rows.push(self.quoted(Row::blank(), blank.quote.as_ref()));
        }
        rows
    }

    fn quote_width(quote: &Quote) -> usize {
        quote.indent + quote.levels * QUOTED
    }

    /// Its quote's marks before a row, including a blank one.
    fn quoted(&self, row: Row, quote: Option<&Quote>) -> Row {
        let Some(quote) = quote else { return row };
        let mark = Span::styled(QUOTE, Theme::solid(self.t.theirs));
        let levels = (0..quote.levels).flat_map(|_| [mark.clone(), Span::raw(" ")]);
        let indent = Span::raw(" ".repeat(quote.indent));
        row.after([indent].into_iter().chain(levels).collect::<Vec<_>>())
    }

    /// No quote mark or block syntax disappears where there's no room to
    /// draw the quote. Every original line is kept, including fences.
    fn written_quote(&self, quote: &Quote) -> Vec<Row> {
        let mut from = quote.line.start;
        self.text[quote.line.clone()]
            .split('\n')
            .flat_map(|raw| {
                let (blanks, indent) = forge_text::code::indentation(raw);
                let indent = if from == quote.line.start {
                    quote.indent
                } else {
                    indent
                };
                let line = markup::written(from + blanks..from + raw.len(), indent);
                from += raw.len() + 1;
                self.words(&line, self.width).into_iter().map(Row::from)
            })
            .collect()
    }

    /// Puts the cursor after the last word, on a row of its own if that
    /// one is full.
    fn cursor(&self, rows: &mut Vec<Row>) {
        let cursor = Span::styled(CURSOR, self.t.text);
        match rows.last_mut() {
            Some(last) if last.line.width() < self.width => last.line.push_span(cursor),
            _ => rows.push(Row::new(0, vec![cursor])),
        }
    }

    /// A line's words in rows `width` wide, and its rule.
    fn words(&self, line: &Line, width: usize) -> Vec<Laid> {
        // However deep it's set in, half the width is for words.
        let most = width / 2;
        let (indent, hang) = (line.indent.min(most), line.hang.min(most));
        let rule = |long: usize| Laid {
            spans: after(indent, vec![self.rule(long)]),
            edge: 0,
            broken: None,
        };
        if line.rule == Some(Rule::Across) {
            return vec![rule(width - indent)];
        }
        let rows = flow(&self.cells(&line.pieces), width, indent, hang);
        let widest = rows.iter().map(|row| columns(row)).max().unwrap_or(0);
        let breaks = rows
            .windows(2)
            .map(|two| Some(self.broken(&two[0], &two[1])));
        let breaks: Vec<Option<Broken>> = std::iter::once(None).chain(breaks).collect();
        let mut rows: Vec<Laid> = rows
            .into_iter()
            .zip(breaks)
            .map(|(row, broken)| {
                // The first row's indent is the line's own, as in a list.
                let (blanks, edge) = match broken {
                    None => (indent, 0),
                    Some(_) => (hang, hang),
                };
                Laid {
                    spans: after(blanks, self.spans(row)),
                    edge,
                    broken,
                }
            })
            .collect();
        if line.rule == Some(Rule::Under) {
            rows.push(rule(widest));
        }
        rows
    }

    /// How a line was broken between a row and the one `below` it.
    fn broken(&self, row: &[Cell<'_>], below: &[Cell<'_>]) -> Broken {
        let end = row.last().map_or(0, |cell| cell.at + cell.shown.len());
        let next = below.first().map_or(end, |cell| cell.at);
        match self.text.get(end..next) {
            Some(between) if !between.contains(char::is_whitespace) => Broken::Word,
            _ => Broken::Space,
        }
    }

    fn rule(&self, long: usize) -> Span<'static> {
        Span::styled(RULE.repeat(long), self.t.muted)
    }

    /// A row's cells as spans, a card's number in it a link if all of it
    /// is in this row.
    fn spans(&self, mut row: Vec<Cell<'_>>) -> Vec<Span<'static>> {
        if let (Some(first), Some(last)) = (row.first(), row.last()) {
            let (start, end) = (first.at, last.at + last.shown.len());
            let from = self.links.partition_point(|at| at.start < start);
            let here = self.links[from..].iter().take_while(|at| at.end <= end);
            for at in here {
                let named =
                    |cell: &&mut Cell<'_>| cell.voice != Voice::Address && at.contains(&cell.at);
                for cell in row.iter_mut().filter(named) {
                    cell.style = link(self.t);
                }
            }
        }
        row.chunk_by(|a, b| a.style == b.style)
            .map(|same| {
                let shown: String = same.iter().map(|cell| cell.shown).collect();
                Span::styled(shown, same[0].style)
            })
            .collect()
    }
}

/// `spans` after `indent` blank columns.
fn after(indent: usize, mut spans: Vec<Span<'static>>) -> Vec<Span<'static>> {
    if indent > 0 {
        spans.insert(0, Span::raw(" ".repeat(indent)));
    }
    spans
}

/// `cells` in rows `width` wide, the first set in by `indent` and the rest
/// by `hang`: wrapped at their spaces, a word split only where it's longer
/// than a row.
fn flow<'a>(cells: &[Cell<'a>], width: usize, indent: usize, hang: usize) -> Vec<Vec<Cell<'a>>> {
    cells
        .split(|cell| cell.voice == Voice::Break)
        .flat_map(|line| wrap(line, width, indent, hang))
        .collect()
}

/// One cell's explicit line, wrapped at its spaces.
fn wrap<'a>(cells: &[Cell<'a>], width: usize, indent: usize, hang: usize) -> Vec<Vec<Cell<'a>>> {
    let mut rows: Vec<Vec<Cell<'a>>> = vec![Vec::new()];
    let mut used = indent;
    let mut gap: &[Cell<'a>] = &[];
    for run in cells.chunk_by(|a, b| (a.shown == " ") == (b.shown == " ")) {
        if run[0].shown == " " {
            gap = run;
            continue;
        }
        let row = rows.last_mut().expect("a row");
        if !row.is_empty() && used + columns(gap) + columns(run) > width {
            rows.push(Vec::new());
            used = hang;
        } else if !row.is_empty() {
            row.extend(gap);
            used += columns(gap);
        }
        for cell in run {
            let row = rows.last_mut().expect("a row");
            if used + cell.width > width && !row.is_empty() {
                rows.push(vec![*cell]);
                used = hang;
            } else {
                row.push(*cell);
            }
            used += cell.width;
        }
        gap = &[];
    }
    // A space a reply being written ends with stands before its cursor.
    let row = rows.last_mut().expect("a row");
    if !row.is_empty() && used + columns(gap) <= width {
        row.extend(gap);
    }
    rows
}

/// The characters of `text` at `at`, as they're drawn.
fn cells<'a>(
    text: &'a str,
    at: &Range<usize>,
    style: Style,
) -> impl Iterator<Item = Cell<'a>> + use<'a> {
    let mut from = at.start;
    drawn(&text[at.clone()]).map(move |(shown, width)| {
        let at = from;
        from += shown.len();
        Cell {
            at,
            shown,
            width,
            style,
            voice: Voice::Words,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::view::drawn::MARKED;
    use forge::columns::wide;
    use ratatui::style::Modifier;

    pub(super) fn words<'a>(text: &'a str, t: &'a Theme, width: usize) -> Words<'a> {
        let links = crate::tui::cards::named(text);
        Words {
            text,
            links: links.into_iter().map(|(at, _)| at).collect(),
            you: Vec::new(),
            t,
            width,
        }
    }

    /// A message's rows from the bar on, which stands under the middle of
    /// the face over them.
    pub(super) fn shown(rows: &[Row]) -> Vec<String> {
        let row = |row: &Row| {
            let row = row.line.to_string();
            let from_the_bar = row.strip_prefix(BEFORE_BAR).expect("set in");
            from_the_bar.trim_end().to_string()
        };
        rows.iter().map(row).collect()
    }

    /// A bot's message without color, `width` columns wide.
    pub(super) fn bots(text: &str, width: usize, reply: Reply) -> Vec<String> {
        shown(&words(text, &Theme::plain(), width).bots(reply))
    }

    #[test]
    fn a_list_hangs_and_bold_loses_its_marks() {
        let text = "**Checks:**\n- `cargo test` fails one run in five\n  - see **this** one too";
        assert_eq!(
            bots(text, 20, Reply::Whole),
            [
                "│ Checks:",
                "│ • `cargo test` fails",
                "│   one run in five",
                "│   • see this one too",
            ]
        );
        let t = Theme::color();
        let rows = words(text, &t, 40).bots(Reply::Whole);
        let style = |row: usize, said: &str| {
            let spans = &rows[row].line.spans;
            spans.iter().find(|s| s.content == said).unwrap().style
        };
        assert_eq!(style(0, "Checks:"), t.strong);
        assert_eq!(style(1, "•"), t.marks.marker);
        assert_eq!(style(1, "cargo test"), t.marks.code);
    }

    #[test]
    fn a_fence_keeps_its_spaces_and_stands_one_row_apart() {
        let text =
            "So:\n```\nfn a() {\n\tb(1,  2);\n}\n```\n\n\nThen\n\n```rs\nx\n```\n```\ny\n```";
        assert_eq!(
            bots(text, 14, Reply::Whole),
            [
                "│ So:",
                "│",
                "│ │ fn a() {",
                "│ │     b(1,",
                "│ │ 2);",
                "│ │ }",
                "│",
                "│ Then",
                "│",
                "│ │ rs",
                "│ │ x",
                "│",
                "│ │ y",
            ]
        );
        let alone = bots("```\nx\n```\n", 20, Reply::Whole);
        assert_eq!(alone, ["│ │ x"], "no blank row where a message ends");
    }

    #[test]
    fn code_on_a_bullets_line_keeps_its_marker_and_ends() {
        for (text, expected) in [
            (
                "- a\n  - b\n    - ```sh\n      cmd\n      ```\nafter",
                vec![
                    "│ • a",
                    "│   • b",
                    "│",
                    "│     • │ sh",
                    "│       │ cmd",
                    "│",
                    "│ after",
                ],
            ),
            (
                "- \t1. ```sh\n         cmd\n         ```\nafter",
                vec!["│ •     1. │ sh", "│          │ cmd", "│", "│ after"],
            ),
            (
                "- ```sh\n  cargo test\n  ```\n**after**",
                vec!["│ • │ sh", "│   │ cargo test", "│", "│ after"],
            ),
            (
                "- 1. ```\n     code\n     ```\nafter",
                vec!["│ • 1. │ code", "│", "│ after"],
            ),
            (
                "- [ ] check\n  ```sh\n  cargo test\n  ```\n- next",
                vec![
                    "│ • [ ] check",
                    "│",
                    "│       │ sh",
                    "│       │ cargo test",
                    "│",
                    "│ • next",
                ],
            ),
        ] {
            assert_eq!(bots(text, 40, Reply::Whole), expected, "{text:?}");
        }
    }

    #[test]
    fn quoted_code_keeps_its_edges_on_the_rows_around_it() {
        let text =
            "> > before\n> > ```sh\n> > echo one two three four\n> > ```\n> > after\noutside";
        assert_eq!(
            bots(text, 24, Reply::Whole),
            [
                "│ ▎ ▎ before",
                "│ ▎ ▎",
                "│ ▎ ▎ │ sh",
                "│ ▎ ▎ │ echo one two thr",
                "│ ▎ ▎ │ ee four",
                "│ ▎ ▎",
                "│ ▎ ▎ after",
                "│ outside",
            ]
        );
    }

    #[test]
    fn twice_quoted_numbered_code_keeps_wide_characters_within_ten_columns() {
        for t in [Theme::color(), Theme::plain()] {
            for code in ["日", "日日日日", "日 日\t日"] {
                let text = format!("> > 1. ~~~\n> > {code}\n> > ~~~");
                for width in 10..=20 {
                    let rows = words(&text, &t, width).page();
                    let shown: Vec<_> = rows.iter().map(|row| row.line.to_string()).collect();
                    for row in &rows {
                        assert!(row.line.width() <= width, "{width}: {shown:?}");
                    }
                    let joined = shown.join("");
                    assert_eq!(
                        joined.matches('日').count(),
                        code.matches('日').count(),
                        "{width}: {shown:?}"
                    );
                    assert_eq!(joined.matches("1.").count(), 1, "{width}: {shown:?}");
                    let mut literal = String::new();
                    for row in rows {
                        assert!(row.line.to_string().starts_with("▎ ▎ "));
                        let pad = row
                            .line
                            .spans
                            .iter()
                            .position(|span| span.content == t.edge && span.style == t.muted)
                            .unwrap();
                        assert_eq!(row.line.spans[pad].width(), 2, "code's left padding");
                        for span in &row.line.spans[pad + 1..] {
                            literal.push_str(&span.content);
                        }
                    }
                    assert_eq!(literal, code.replace('\t', "    "), "{width}");
                }
            }
        }
    }

    #[test]
    fn a_codes_surrounding_blanks_stay_in_its_quote() {
        for (text, expected) in [
            (
                "outside\n\n> ```\n> code\n> ```\n\noutside",
                vec!["│ outside", "│ ▎", "│ ▎ │ code", "│ ▎", "│ outside"],
            ),
            (
                "> ```\n> a\n> ```\n> ```\n> b\n> ```",
                vec!["│ ▎ │ a", "│ ▎", "│ ▎ │ b"],
            ),
            (
                "> ```\n> a\n> ```\n> > ```\n> > b\n> > ```",
                vec!["│ ▎ │ a", "│ ▎", "│ ▎ ▎", "│ ▎ ▎ │ b"],
            ),
            (
                "```\na\n```\n> ```\n> b\n> ```",
                vec!["│ │ a", "│", "│ ▎", "│ ▎ │ b"],
            ),
        ] {
            assert_eq!(bots(text, 40, Reply::Whole), expected, "{text:?}");
        }
    }

    #[test]
    fn a_quoted_table_keeps_its_edge_when_stacked() {
        let text = "> | Name | Result |\n> |---|---|\n> | one two three | four five six |";
        assert_eq!(
            bots(text, 18, Reply::Whole),
            [
                "│ ▎ Nam  one two",
                "│ ▎ e    three",
                "│ ▎ Res  four five",
                "│ ▎ ult  six"
            ]
        );
    }

    #[test]
    fn a_quote_too_deep_keeps_its_fences_and_tables_as_written() {
        let text = "> > > ```\n> > > code\n> > > ```\n> > > | a |\n> > > |---|";
        assert_eq!(
            bots(text, 11, Reply::Whole),
            [
                "│ > > > ```",
                "│ > > > code",
                "│ > > > ```",
                "│ > > > | a |",
                "│ > > > |---|"
            ]
        );
    }

    #[test]
    fn a_fence_that_never_closes_shows_how_it_opened() {
        let open = "```sh\nls";
        assert_eq!(bots(open, 20, Reply::Whole), ["│ │ ```sh", "│ │ ls"]);
        assert_eq!(
            bots(open, 20, Reply::Writing),
            ["│ │ sh", "│ │ ls▍"],
            "it may still close"
        );
        assert_eq!(bots("```", 20, Reply::Writing), ["│ │ ▍"]);
    }

    #[test]
    fn the_cursor_is_never_pushed_off_a_full_row() {
        assert_eq!(bots("", 10, Reply::Writing), ["│ ▍"]);
        assert_eq!(bots("123456789", 10, Reply::Writing), ["│ 123456789▍"]);
        assert_eq!(
            bots("1234567890", 10, Reply::Writing),
            ["│ 1234567890", "│ ▍"]
        );
    }

    #[test]
    fn a_line_set_in_deep_keeps_half_the_width_for_words() {
        let text = format!("{}one two three", " ".repeat(60));
        assert_eq!(
            bots(&text, 20, Reply::Whole),
            [
                format!("│ {}one two", " ".repeat(10)),
                format!("│ {}three", " ".repeat(10)),
            ]
        );
    }

    #[test]
    fn a_cards_number_is_a_link_in_bold_but_not_in_code_nor_split() {
        let t = Theme::color();
        let links = |text: &str, width: usize| -> Vec<String> {
            let rows = words(text, &t, width).bots(Reply::Whole);
            let spans = rows.iter().flat_map(|row| row.line.spans.clone());
            let linked = spans.filter(|s| s.style.add_modifier.contains(Modifier::UNDERLINED));
            linked
                .map(|s| {
                    assert_eq!(s.style, link(&t), "a link is never bold");
                    s.content.into_owned()
                })
                .collect()
        };
        assert_eq!(links("**see #61 now** and #62", 40), ["#61", "#62"]);
        assert_eq!(links("- **#61, r/x, `ask`**: *#62*", 40), ["#61", "#62"]);
        assert_eq!(links("- `see #61`\n  (#62)", 40), ["#62"]);
        assert_eq!(links("```\n\tx #61\n```\n#62", 40), ["#62"]);
        assert_eq!(links("one two three #61", 14), ["#61"], "after a wrap");
        assert_eq!(links("#612345678901", 40), ["#612345678901"]);
        assert_eq!(links("#612345678901", 10), [] as [&str; 0], "split");
    }

    /// Nothing but spaces between words is dropped, at any width, and no
    /// row is wider than it may be.
    #[test]
    fn no_word_is_lost_and_no_row_too_wide() {
        let text = "- 日本語です ⚠️⚠️ and a_word_longer_than_a_row_is\n      deep\n\
                    | a | b |\n```\n\tcode  👨‍👩‍👧 end\n```\n12) x";
        let squeezed = |s: &str| {
            let bulleted = s.replace("- 日", "• 日");
            bulleted.replace(['`', ' ', '\t', '\n', '│'], "")
        };
        for width in 10..60 {
            let rows = bots(text, width, Reply::Whole);
            assert_eq!(squeezed(&rows.concat()), squeezed(text), "{width}");
            for row in rows {
                assert!(wide(&row) <= width + 2, "{width}: {row:?}");
                assert!(row.starts_with('│'), "{width}: {row:?}");
            }
        }
    }

    #[test]
    fn your_message_reads_marks_but_has_a_bar_no_bot_has() {
        for t in [Theme::color(), Theme::plain()] {
            let text = format!("{MARKED}\n\n- [ ] check\n  ```sh\n  cargo test\n  ```\n> quoted");
            let rows = words(&text, &t, 100).yours();
            let bots = words(&text, &t, 100).bots(Reply::Whole);
            let expected: Vec<String> = shown(&bots)
                .iter()
                .map(|line| line.replacen('│', "▌", 1))
                .collect();
            assert_eq!(shown(&rows), expected);
            for (row, bot) in rows.iter().zip(&bots) {
                assert_eq!(row.line.spans[1].content, MINE);
                assert_eq!(row.line.spans[1].style, Theme::solid(t.accent));
                assert_eq!(row.line.spans[3..], bot.line.spans[3..], "same marks");
            }
            let shown = shown(&rows).join("\n");
            assert!(!shown.contains("**") && !shown.contains("```"));
            assert!(shown.contains("▌") && shown.contains("cargo test"));
        }
        // What a bot writes with your bar in it still starts with its edge.
        let faked = bots("▌ you 01:00\n▌ ship it", 40, Reply::Whole);
        assert_eq!(faked, ["│ ▌ you 01:00", "│ ▌ ship it"]);
    }

    /// What's drawn without what Forge adds: the edge, rules, a quote's
    /// marks on each row and the blanks.
    fn bare(text: &str) -> String {
        let added = |c: char| c.is_whitespace() || "│─▍▎>".contains(c);
        text.chars().filter(|c| !added(*c)).collect()
    }

    /// Each row starts with the edge and is no wider than it may be.
    pub(super) fn assert_fits(rows: &[String], width: usize) {
        for row in rows {
            assert!(wide(row) <= width + 2, "{width}: {row:?}");
            assert!(row.starts_with('│'), "{width}: {row:?}");
        }
    }

    /// Only the marks that became a style go, at any width.
    #[test]
    fn no_text_is_lost_whatever_marks_it_has() {
        let text = "# Title `a`\n## *Two* **b**\n- [x] ~~no~~ *yes*\n  1. [ ] deep\n\
                    > > quoted ***c***\n[words](https://x.y/z \"a title\") ![pic *d*](/e.png)\n\
                    [a][b] <b *f*>\n<!-- *g*\n# h --> i\n[j]: https://k.l/m\n\\*n* &amp; __o__\n\
                    [https://p/q](https://p/q)\n| r |\n---\n日本語です";
        let drawn = "Title `a`\nTwo b\n• [x] ~~no~~ yes\n1. [ ] deep\nquoted c\n\
                     words (https://x.y/z \"a title\") picture pic d (/e.png)\n\
                     [a][b] <b *f*>\n<!-- *g*\n# h --> i\n[j]: https://k.l/m\n*n* &amp; __o__\n\
                     https://p/q\n| r |\n日本語です";
        for width in 10..=100 {
            let rows = bots(text, width, Reply::Whole);
            assert_eq!(bare(&rows.concat()), bare(drawn), "{width}");
            assert_fits(&rows, width);
        }
    }

    /// How often each letter and digit is in `text`.
    fn letters(text: &str) -> std::collections::BTreeMap<char, usize> {
        let mut counts = std::collections::BTreeMap::new();
        for c in text.chars().filter(|c| c.is_alphanumeric()) {
            *counts.entry(c).or_default() += 1;
        }
        counts
    }

    /// Wrapped cells stand side by side, so letters are counted, not read in
    /// order. A stacked table says its headings more than once.
    pub(super) fn assert_says(rows: &[String], text: &str, what: &str) {
        let drawn = letters(&rows.concat());
        for (c, count) in letters(text) {
            let shown = drawn.get(&c).copied().unwrap_or(0);
            assert!(shown >= count, "{what}: {c:?} is lost\n{}", rows.join("\n"));
        }
    }

    #[test]
    fn no_cell_is_lost_at_any_width() {
        let tables = [
            "| Job | 日本語です | [a](https://x.y/a-long-address) |\n|--|:-:|--:|\n\
             | one two three four five | `x|y` ~~z~~ | ⚠️⚠️⚠️ #61 |\n| six | | 7 | extra | more |\n|",
            "  | only headings | abcdefghijklmnopqrstuvwxyz0123456789 |\n  |--|--|",
            "- in\n  - a list\n\n    | a | b |\n    |---|---|\n    | word word word | c |",
            "> > before\n> > ```sh\n> > echo one two three four\n> > ```\n> > after",
            "> | Job | Result |\n> |---|---|\n> | one two three four five | six seven eight nine |",
            "- 1. - 1. - 1. - 1. - 1. ```sh\n                       code\n                       ```",
            MARKED,
        ];
        for text in tables {
            for width in 10..=100 {
                let rows = bots(text, width, Reply::Whole);
                assert_says(&rows, text, &width.to_string());
                assert_fits(&rows, width);
            }
        }
    }

    #[test]
    fn a_message_cut_at_any_character_loses_no_word() {
        for width in [20, 45, 73] {
            for (at, c) in MARKED.char_indices() {
                let cut = &MARKED[..at + c.len_utf8()];
                for reply in [Reply::Writing, Reply::Whole] {
                    let rows = bots(cut, width, reply);
                    assert_says(&rows, cut, &format!("{width}, {at}, {reply:?}"));
                    assert_fits(&rows, width);
                }
            }
            let mut ended = bots(&format!("{MARKED}\n"), width, Reply::Writing);
            assert_eq!(ended.pop().as_deref(), Some("│ ▍"));
            assert_eq!(ended, bots(MARKED, width, Reply::Whole));
        }
    }

    #[test]
    fn a_message_being_written_moves_as_little_as_it_can() {
        let table = "| Check | Result |\n|---|---|\n";
        for (text, rows) in [
            ("The **", vec!["│ The ▍"]),
            ("The **cause is", vec!["│ The cause is▍"]),
            ("The **cause is clear**", vec!["│ The cause is clear▍"]),
            ("| Check | Result |", vec!["│ | Check | Result |▍"]),
            (
                &format!("{table}| `cargo test` | pas"),
                vec![
                    "│ Check  Result",
                    "│ ─────  ──────",
                    "│ | `cargo test` | pas▍",
                ],
            ),
            (
                &format!("{table}| `cargo test` | passes |\n"),
                vec![
                    "│ Check         Result",
                    "│ ────────────  ──────",
                    "│ `cargo test`  passes",
                    "│ ▍",
                ],
            ),
            (
                "see [the guide](https://do",
                vec!["│ see [the guide](https://do▍"],
            ),
            ("# Title", vec!["│ Title▍"]),
            ("# Title\nx", vec!["│ Title", "│ ─────", "│ x▍"]),
            ("a\n---", vec!["│ a", "│ ---▍"]),
        ] {
            assert_eq!(bots(text, 45, Reply::Writing), rows, "{text:?}");
        }
    }

    #[test]
    fn a_quote_past_half_the_width_stays_as_written() {
        let text = format!("{}*a* b", "> ".repeat(6));
        assert_eq!(
            bots(&text, 24, Reply::Whole),
            [format!("│ {}a b", "▎ ".repeat(6))]
        );
        assert_eq!(bots(&text, 23, Reply::Whole), [format!("│ {text}")]);
        assert_eq!(
            bots("- a\n  > one two three", 14, Reply::Whole),
            ["│ • a", "│   ▎ one two", "│   ▎ three"]
        );
    }

    #[test]
    fn each_look_has_its_style_and_an_address_is_never_a_link() {
        let t = Theme::color();
        let text = "# one\n### three\n*slant* ~~gone~~ [words #61](https://x/y (#62))\n---\n> q";
        let rows = words(text, &t, 60).bots(Reply::Whole);
        let spans: Vec<Span<'_>> = rows.iter().flat_map(|r| r.line.spans.clone()).collect();
        for (said, style) in [
            ("one", t.marks.heading),
            ("───", t.muted),
            ("three", t.marks.heading.add_modifier(Modifier::ITALIC)),
            ("slant", t.slanted),
            ("gone", t.struck),
            ("~~", t.muted),
            ("words ", t.marks.link),
            ("#61", link(&t)),
            (" (https://x/y (#62))", t.muted),
            ("▎", Theme::solid(t.theirs)),
            ("q", t.text),
        ] {
            let span = spans.iter().find(|s| s.content == said);
            let span = span.unwrap_or_else(|| panic!("no {said:?} in {spans:#?}"));
            assert_eq!(span.style, style, "{said:?}");
        }
    }
}
