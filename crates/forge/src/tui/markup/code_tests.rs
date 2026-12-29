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
