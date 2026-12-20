//! Code blocks: the lines between two rows of backticks or tildes, kept as
//! they are.

use super::indentation;
use std::ops::Range;

/// The fewest marks that open a code block.
const FEWEST: usize = 3;

/// A code block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fence {
    /// Its opening line, without the spaces before it.
    pub opening: Range<usize>,
    /// The language it names; empty if it names none.
    pub language: Range<usize>,
    /// Each line of code, without the spaces the opening line has too.
    pub code: Vec<Range<usize>>,
    /// Its closing line; `None` if the message ends first.
    pub closing: Option<Range<usize>>,
}

/// The marks that open a code block, which as many close.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Marks {
    mark: char,
    count: usize,
}

impl Marks {
    /// The marks of the code block `words`, a line without the spaces
    /// before it, opens, if it does.
    pub(super) fn opening(words: &str) -> Option<Self> {
        let mark = words.chars().next().filter(|c| matches!(c, '`' | '~'))?;
        let count = leading(words, mark);
        (count >= FEWEST && !words[count..].contains(mark)).then_some(Self { mark, count })
    }

    /// Whether `line` closes the block these opened.
    pub(super) fn closed_by(self, line: &str) -> bool {
        let words = line.trim();
        let count = leading(words, self.mark);
        count >= self.count && count == words.len()
    }
}

/// How many of the one-byte `mark` `words` starts with.
fn leading(words: &str, mark: char) -> usize {
    words.len() - words.trim_start_matches(mark).len()
}

/// The code block the first of `lines` opens, if it does, and how many of
/// them it takes.
pub(super) fn read(text: &str, lines: &[Range<usize>]) -> Option<(Fence, usize)> {
    let (first, rest) = lines.split_first()?;
    let (blanks, _) = indentation(&text[first.clone()]);
    let opening = first.start + blanks..first.end;
    let marks = Marks::opening(&text[opening.clone()])?;
    let named = &text[opening.start + marks.count..first.end];
    let start = first.end - named.trim_start().len();
    let language = start..start + named.trim().len();
    let end = rest
        .iter()
        .position(|line| marks.closed_by(&text[line.clone()]));
    let code = rest[..end.unwrap_or(rest.len())]
        .iter()
        .map(|line| {
            let (own, _) = indentation(&text[line.clone()]);
            line.start + own.min(blanks)..line.end
        })
        .collect();
    let fence = Fence {
        opening,
        language,
        code,
        closing: end.map(|at| rest[at].clone()),
    };
    Some((fence, end.map_or(lines.len(), |at| at + 2)))
}

#[cfg(test)]
mod tests {
    use super::super::tests::looks;
    use super::super::{Block, Reply, read};
    use super::Fence;

    fn only_fence(text: &str) -> Fence {
        let fences: Vec<Fence> = read(text, Reply::Whole)
            .into_iter()
            .filter_map(|block| match block {
                Block::Fence(fence) => Some(fence),
                _ => None,
            })
            .collect();
        assert_eq!(fences.len(), 1, "{text:?}");
        fences.into_iter().next().unwrap()
    }

    fn code(text: &str) -> Vec<&str> {
        let fence = only_fence(text);
        fence.code.iter().map(|at| &text[at.clone()]).collect()
    }

    #[test]
    fn a_fence_holds_its_lines_as_they_are() {
        let text = "So:\n```rust\nfn a() {\n\n    **b**\t\n}\n```\nthen";
        assert_eq!(looks(text), ["So:", "a fence", "then"]);
        assert_eq!(code(text), ["fn a() {", "", "    **b**\t", "}"]);
        let fence = only_fence(text);
        assert_eq!(&text[fence.language], "rust");
        assert_eq!(&text[fence.opening], "```rust");
        assert!(fence.closing.is_some());
    }

    #[test]
    fn a_fence_ends_at_as_many_marks_or_with_the_message() {
        let text = "````\n```\nx\n```` \ny";
        assert_eq!(code(text), ["```", "x"], "fewer don't close it");
        let open = "```sh\nls\n**x**";
        assert_eq!(only_fence(open).closing, None);
        assert_eq!(code(open).len(), 2, "to the end of the message");
        for not in ["``\nx", "```a`b```", "x ```", "~~\nx", "~~~a~~~"] {
            let fences = read(not, Reply::Whole)
                .iter()
                .any(|block| matches!(block, Block::Fence(_)));
            assert!(!fences, "{not:?}");
        }
    }

    #[test]
    fn tildes_open_a_fence_that_only_tildes_close() {
        let text = "~~~ md\n**a** ~~b~~\n```\n~~~\nthen";
        assert_eq!(code(text), ["**a** ~~b~~", "```"]);
        assert_eq!(&text[only_fence(text).language], "md");
        assert_eq!(looks(text), ["a fence", "then"]);
    }

    #[test]
    fn a_fence_set_in_under_a_list_item_drops_only_its_own_spaces() {
        let text = "- do\n  ```\n  a\n    b\n c\n  ```";
        assert_eq!(code(text), ["a", "  b", "c"]);
    }
}
