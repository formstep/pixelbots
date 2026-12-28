//! Compare the code the TUI draws with the shared routing reader, on
//! messages that exercise code, mentions and card references.

use super::{Block, Piece, Reply, Voice, read};
use forge_text::code::{Marks, after_lists, quotes, spans};
use std::ops::Range;

fn inline(pieces: &[Piece], code: &mut Vec<Range<usize>>) {
    code.extend(pieces.iter().filter_map(|piece| {
        matches!(piece.look.voice, Voice::Code | Voice::Ticks).then_some(piece.at.clone())
    }));
}

fn drawn(text: &str) -> Vec<Range<usize>> {
    let mut code = Vec::new();
    let mut quoted: Option<(usize, Marks)> = None;
    for block in read(text, Reply::Whole) {
        match block {
            Block::Fence(fence) => {
                quoted = None;
                let end = fence.closing.map_or(text.len(), |line| line.end);
                code.push(fence.opening.start..end);
            }
            Block::Table(table) => {
                quoted = None;
                for cell in table.head.iter().chain(table.rows.iter().flatten()) {
                    inline(cell, &mut code);
                }
            }
            Block::Line(line) => {
                if let Some(quote) = line.quote {
                    quoted = quoted.filter(|(levels, _)| *levels == quote.levels);
                    let raw = &text[quote.line.clone()];
                    let (_, count) = quotes(raw).unwrap();
                    let words = &raw[count..];
                    // Quoted fences deliberately draw their syntax literally.
                    // Check that instead of pretending their voice is Code.
                    let opening = Marks::opening(after_lists(words));
                    if let Some((_, marks)) = quoted {
                        assert!(line.pieces.iter().all(|p| p.look.voice == Voice::Words));
                        code.push(quote.line.clone());
                        if marks.closed_by(words) {
                            quoted = None;
                        }
                    } else if let Some(marks) = opening {
                        assert!(line.pieces.iter().all(|p| p.look.voice == Voice::Words));
                        code.push(quote.line);
                        quoted = Some((quote.levels, marks));
                    } else {
                        inline(&line.pieces, &mut code);
                    }
                } else {
                    quoted = None;
                    inline(&line.pieces, &mut code);
                }
            }
        }
    }
    code
}

#[test]
fn the_routing_reader_protects_exactly_the_code_drawn() {
    let mut checked = 0;
    for text in forge_testkit::random::card_texts() {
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
