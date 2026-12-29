//! Compare the code the TUI draws with the shared routing reader, on
//! messages that exercise code, mentions and card references.

use super::{Block, Piece, Reply, Voice, read};
use forge_text::code::spans;
use std::ops::Range;

fn inline(pieces: &[Piece], code: &mut Vec<Range<usize>>) {
    code.extend(pieces.iter().filter_map(|piece| {
        matches!(piece.look.voice, Voice::Code | Voice::Ticks).then_some(piece.at.clone())
    }));
}

fn drawn(text: &str) -> Vec<Range<usize>> {
    let mut code = Vec::new();
    for block in read(text, Reply::Whole) {
        match block {
            Block::Fence(fence) => {
                let until = fence
                    .quote
                    .as_ref()
                    .map_or(text.len(), |quote| quote.line.end);
                let end = fence.closing.map_or(until, |line| line.end);
                code.push(fence.opening.start..end);
            }
            Block::Table(table) => {
                for cell in table.head.iter().chain(table.rows.iter().flatten()) {
                    inline(cell, &mut code);
                }
            }
            Block::Line(line) => {
                inline(&line.pieces, &mut code);
            }
        }
    }
    code
}

#[test]
fn a_fence_before_a_pipe_separator_routes_only_the_words_after_it() {
    let text = "~~~sh | log\n---|---\n@qa #62\n~~~\n@lead #63";
    assert_eq!(
        forge_text::mention_spans(text)
            .into_iter()
            .map(|(_, name)| name)
            .collect::<Vec<_>>(),
        ["lead"]
    );
    assert_eq!(
        forge_text::card_spans(text)
            .into_iter()
            .map(|(_, card)| card)
            .collect::<Vec<_>>(),
        [63]
    );
    let blocks = read(text, Reply::Whole);
    let [Block::Fence(fence), Block::Line(_)] = blocks.as_slice() else {
        panic!("not a fence followed by words: {blocks:?}");
    };
    assert_eq!(
        fence
            .code
            .iter()
            .map(|at| &text[at.clone()])
            .collect::<Vec<_>>(),
        ["---|---", "@qa #62"]
    );
    for (at, _) in text.match_indices(['@', '#']) {
        assert_eq!(
            spans(text).iter().any(|range| range.contains(&at)),
            drawn(text).iter().any(|range| range.contains(&at))
        );
    }
}

#[test]
fn a_new_quote_ends_an_ordinary_table_before_its_literal_pipe_row() {
    let text = "| A |\n|---|\n> | `x @qa #62` | @lead #63";
    assert_eq!(
        forge_text::mention_spans(text)
            .into_iter()
            .map(|(_, name)| name)
            .collect::<Vec<_>>(),
        ["qa", "lead"]
    );
    assert_eq!(
        forge_text::card_spans(text)
            .into_iter()
            .map(|(_, card)| card)
            .collect::<Vec<_>>(),
        [62, 63]
    );
    let blocks = read(text, Reply::Whole);
    let [Block::Table(table), Block::Line(line)] = blocks.as_slice() else {
        panic!("not a table followed by a quoted line: {blocks:?}");
    };
    assert!(table.rows.is_empty());
    assert_eq!(line.quote.as_ref().unwrap().levels, 1);
    assert_eq!(
        super::tests::shown(text, &line.pieces),
        "| `x @qa #62` | @lead #63"
    );
    for (at, _) in text.match_indices(['@', '#']) {
        assert_eq!(
            spans(text).iter().any(|range| range.contains(&at)),
            drawn(text).iter().any(|range| range.contains(&at))
        );
    }
}

#[test]
fn the_routing_reader_protects_exactly_the_code_drawn() {
    let mut checked = 0;
    let boundaries = [
        "[^1]: note `@qa #62` and @after #63",
        "[^a]: note <!--\n`@qa #62`\n-->",
        "> [^a]: note <!--\n> `@qa #62`\n> -->",
        ">  [^a]: note <!--\n>  `@qa #62`\n>  -->",
        "a <!--\nA | `@qa #62`\n-->",
        "A | B\n---|---\n| x<br>`@qa #62` | @after #63",
        "> A | B\n> ---|---\n> | `@qa #62` | @after #63",
        // A blank line leaves the list open, also right after a quote.
        "1. item\n\n    > ~~~\n    > @qa #62\n    > ~~~\n@after #63",
        "1. item\n    > quote\n\n    > ~~~\n    > @qa #62\n    > ~~~\n@after #63",
        "1. item\n\n    | `@qa #62` |\n    |---|\n@after #63",
        "> - a\n>       | `@qa #62` |\n>       |---|",
        "- a\n    > | `@qa #62` |\n    > |---|",
        "> <!--\n> | `@qa #62` |\n> |---|\n> -->",
        "> ```\n> @qa #62\n  > ```\n  > @new #64\n@after #63",
        "> - a\n>     | `@qa #62` |\n>     |---|\n> #63",
        "- 1. ```\n     code\n     ```\n      | `@qa #62` |\n      |---|",
        "> - 1. ```\n>      code\n>      ```\n>       | `@qa #62` |\n>       |---|",
    ];
    for text in forge_testkit::random::card_texts().chain(boundaries.map(String::from)) {
        // Generated context belongs to your plain-text message, not to the
        // bot's markup being drawn. Compare only the words above that line.
        let body = text
            .rsplit_once("\nfrom projects · #")
            .map_or(text.as_str(), |(body, _)| body);
        let routing = spans(body);
        let drawing = drawn(body);
        for (at, _) in body.match_indices(['#', '@']) {
            assert_eq!(
                routing.iter().any(|range| range.contains(&at)),
                drawing.iter().any(|range| range.contains(&at)),
                "at {at} in {body:?}; routing {routing:?}; drawing {drawing:?}"
            );
            checked += 1;
        }
    }
    assert!(checked > 10_000, "{checked}");
}
