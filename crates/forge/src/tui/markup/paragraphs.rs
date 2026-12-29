//! Soft source breaks in Markdown files: join parsed lines, never reparse
//! their words or change their source ranges. Chats use the ordinary reader.

use super::{Block, Line, Look, Piece, Reader, Reply, Voice, last_comment, lines, table};
use forge_text::code::{SET_IN, indentation};
use std::ops::Range;

/// A file's paragraphs and list continuations flow as one line each.
pub fn joined(text: &str) -> Vec<Block> {
    let source: Vec<_> = lines(text).collect();
    let front = front_matter(text, &source);
    let mut rest = source.as_slice();
    let mut reader = Reader::new(text, last_comment(text, &(0..text.len())));
    let mut blocks = Vec::new();
    let (mut continues, mut end) = (false, 0);
    while !rest.is_empty() {
        if let Some((quoted, taken)) = reader.quoted(rest, Reply::Whole) {
            blocks.extend(quoted);
            continues = false;
            rest = &rest[taken..];
            continue;
        }
        let at = &rest[0];
        let (block, taken) = reader.block(rest, Reply::Whole);
        let flows = match &block {
            Block::Line(line) => at.start >= front && flows(text, line, at, &reader),
            Block::Fence(_) | Block::Table(_) => false,
        };
        match (blocks.last_mut(), block) {
            (Some(Block::Line(above)), Block::Line(line))
                if flows && continues && !item(&line) && above.hang == line.indent =>
            {
                trim_end(text, &mut above.pieces);
                above.pieces.push(Piece {
                    at: end..end + 1,
                    look: Look::of(Voice::Blank),
                });
                above.pieces.extend(line.pieces);
            }
            (_, block) => blocks.push(block),
        }
        let raw = text[at.clone()]
            .strip_suffix('\r')
            .unwrap_or(&text[at.clone()]);
        continues = flows && !raw.ends_with("  ") && !raw.trim_end().ends_with('\\');
        end = at.end;
        rest = &rest[taken..];
    }
    blocks
}

/// Leading front matter keeps the ordinary reader's layout through its
/// closing `---`, or the end of an unfinished block. No YAML is parsed.
fn front_matter(text: &str, source: &[Range<usize>]) -> usize {
    let delimiter = |at: &Range<usize>| text[at.clone()].trim_end() == "---";
    if !source.first().is_some_and(delimiter) {
        return 0;
    }
    source[1..]
        .iter()
        .find(|at| delimiter(at))
        .map_or(text.len(), |at| at.end)
}

fn item(line: &Line) -> bool {
    line.pieces.iter().any(|p| p.look.voice == Voice::Marker)
}

/// Only ordinary prose. Literal blocks, including comments and sparse
/// tables the reader left as written, keep their physical source lines.
fn flows(text: &str, line: &Line, at: &Range<usize>, reader: &Reader<'_>) -> bool {
    let raw = &text[at.clone()];
    let words = raw.trim();
    let definition = words.strip_prefix('[').and_then(|s| s.split_once(']'));
    let definition = definition.is_some_and(|(_, after)| after.starts_with(':'));
    let equals = words.len() >= 3 && words.bytes().all(|b| b == b'=');
    let literal_tag = line
        .pieces
        .iter()
        .any(|p| p.look.voice == Voice::Words && text[p.at.clone()].contains('<'));
    let indent = indentation(raw).1;
    // Each item is set in further than the last, and there may be thousands.
    let items = &reader.items.0;
    let within = items.partition_point(|item| item.indent < indent);
    let hang = items[..within].last().map_or(0, |item| item.hang);
    let extra_indent = indent >= hang + SET_IN;
    !line.is_blank()
        && !line.heading
        && line.rule.is_none()
        && !definition
        && !equals
        && !literal_tag
        && !table::is_row(raw)
        && reader.written_to <= at.start
        && (item(line) || !extra_indent)
}

/// A soft break replaces trailing whitespace and the next indent with one
/// space, without changing the ranges of any word that survives it.
fn trim_end(text: &str, pieces: &mut Vec<Piece>) {
    while let Some(last) = pieces.last_mut() {
        let source = &text[last.at.clone()];
        last.at.end -= source.len() - source.trim_end_matches([' ', '\t', '\r']).len();
        if !last.at.is_empty() {
            break;
        }
        pieces.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::markup::{read, tests::shown};

    fn lines(text: &str) -> Vec<String> {
        joined(text)
            .iter()
            .filter_map(|block| match block {
                Block::Line(line) => Some(shown(text, &line.pieces).replace('_', " ")),
                Block::Fence(_) | Block::Table(_) => None,
            })
            .collect()
    }

    #[test]
    fn file_paragraphs_and_each_list_item_flow_without_reparsing_marks() {
        assert_eq!(
            lines(
                "One line\nthen **another**.\n\n- An item\n  with more words\n- Next\n  and more"
            ),
            [
                "One line then <another>.",
                "",
                "{-} An item with more words",
                "{-} Next and more"
            ]
        );
        assert_eq!(
            lines("**bold over\ntwo lines** and `code\nover two`"),
            ["**bold over two lines** and `code over two`"]
        );
    }

    #[test]
    fn leading_front_matter_keeps_each_source_line_and_indent() {
        let front = "---\nname: Forge\ndescription: **A calm terminal**\ncolors:\n  canvas: dark\n  panel: raised\nspacing:\n  margin: 3 cells\n---";
        let source = format!("{front}\n\nBody broken\nby hand.");
        let expected = read(front, Reply::Whole);
        let blocks = joined(&source);
        assert_eq!(blocks.get(..expected.len()), Some(expected.as_slice()));
    }

    #[test]
    fn front_matter_ends_at_its_first_closing_delimiter_and_is_only_leading() {
        assert_eq!(
            lines(
                "---\nname: Forge\n---\nBody broken\nby hand.\n\n---\nAnother paragraph\nflows too.\n---"
            ),
            [
                "",
                "name: Forge",
                "",
                "Body broken by hand.",
                "",
                "",
                "Another paragraph flows too.",
                ""
            ]
        );
    }

    #[test]
    fn front_matter_with_crlf_or_no_closing_delimiter_keeps_source_layout() {
        for source in [
            "---\r\nname: Forge\r\ncolors:\r\n  canvas: dark\r\n  panel: raised\r\n---",
            "---\nname: Forge\ncolors:\n  canvas: dark\n  panel: raised",
        ] {
            assert_eq!(joined(source), read(source, Reply::Whole), "{source}");
        }
    }

    #[test]
    fn source_breaks_remain_at_structural_and_literal_boundaries() {
        for source in [
            "intro\n- item",
            "> one\nplain",
            "one  \ntwo",
            "one\\\ntwo",
            "# heading\nwords",
            "one\n---\ntwo",
            "> one\n> two",
            "one\n===\ntwo",
            "one\n[^1]: note\ntwo",
            "one\n[a]: https://example.com\ntwo",
            "<!-- one\ntwo -->",
            "<tag>\nnext",
            "| sparse |\nmore",
            "    indented\n    still indented",
        ] {
            assert_eq!(joined(source), read(source, Reply::Whole), "{source}");
        }
    }

    #[test]
    fn a_heading_of_only_inline_marks_never_joins_the_body_below() {
        for title in [
            "[Guide](guide.md)",
            "`Guide`",
            "![Guide](guide.png)",
            "**Guide**",
        ] {
            for level in 1..=6 {
                let source = format!("{} {title}\nBody\ncontinued", "#".repeat(level));
                let blocks = joined(&source);
                let [Block::Line(heading), Block::Line(body)] = blocks.as_slice() else {
                    panic!("the heading consumed the body: {source:?}: {blocks:?}");
                };
                assert!(heading.heading, "{source:?}: {heading:?}");
                assert_eq!(shown(&source, &body.pieces), "Body_continued");
            }
        }
    }

    #[test]
    fn joining_does_not_consume_tables_code_or_new_list_items() {
        let source = "- first\n  continued\n\n  ```sh\n  one\n  two\n  ```\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n- second\n  continued";
        let before = read(source, Reply::Whole);
        let after = joined(source);
        let blocks = |blocks: Vec<Block>| {
            blocks
                .into_iter()
                .filter(|b| !matches!(b, Block::Line(_)))
                .collect::<Vec<_>>()
        };
        assert_eq!(blocks(after), blocks(before));
        let lines = lines(source);
        assert!(lines.iter().any(|line| line == "{-} first continued"));
        assert!(lines.iter().any(|line| line == "{-} second continued"));
    }

    #[test]
    fn hard_breaks_in_tasks_and_nested_items_keep_their_own_hangs() {
        let source = "- [ ] task\n  one  \n  two\n  three\n  - nested\n    continued";
        let blocks = joined(source);
        let lines: Vec<_> = blocks
            .iter()
            .filter_map(|block| match block {
                Block::Line(line) => Some(line),
                _ => None,
            })
            .collect();
        assert_eq!(lines.len(), 3);
        assert_eq!((lines[0].hang, lines[1].indent, lines[2].hang), (6, 6, 4));
        assert!(shown(source, &lines[1].pieces).contains("two_three"));
        assert!(shown(source, &lines[2].pieces).contains("nested_continued"));
        assert_eq!(
            self::lines("- ```\n  code\n  ```\n  words\n  continued"),
            ["words continued"]
        );
    }

    /// Blank lines leave every item open. Walking those for each line takes
    /// over a minute.
    #[test]
    fn blank_lines_under_thousands_of_open_list_items_are_read_at_once() {
        const MANY: usize = 500_000;
        let fence = format!("{}~~~\n~~~\n", "- ".repeat(MANY));
        let blocks = joined(&(fence + &"\n".repeat(MANY)));
        assert_eq!(blocks.len(), 1 + MANY + 1);
    }

    #[test]
    fn joined_words_still_point_at_the_original_bytes() {
        let source = "See **#61**\nand `#62`, then #63.";
        let blocks = joined(source);
        assert_eq!(blocks.len(), 1);
        let Block::Line(line) = &blocks[0] else {
            panic!("a line")
        };
        let gap = line
            .pieces
            .iter()
            .find(|p| p.look.voice == Voice::Blank)
            .unwrap();
        assert_eq!(&source[gap.at.clone()], "\n");
        let cards = line
            .pieces
            .iter()
            .filter(|p| p.look.voice == Voice::Words && source[p.at.clone()].contains('#'))
            .map(|p| (&source[p.at.clone()], p.look.bold))
            .collect::<Vec<_>>();
        assert_eq!(cards, [("#61", true), (", then #63.", false)]);
    }
}
