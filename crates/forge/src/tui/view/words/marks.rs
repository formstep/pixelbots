//! A piece's characters and styles, including the literal word `picture`.
//! Block placement and wrapping belong to the surrounding words module.

use super::{BULLET, Cell, Theme, Words, cells};
use forge_text::markup::{Look, Piece, Voice};
use ratatui::style::{Modifier, Style};

/// Your name where a bot mentions you, as in your own head.
fn your_name(t: &Theme) -> Style {
    t.accent.add_modifier(Modifier::BOLD)
}

impl Words<'_> {
    /// The characters of `pieces`, as they're drawn in a line.
    pub(super) fn cells(&self, pieces: &[Piece]) -> Vec<Cell<'_>> {
        let cells = pieces.iter().flat_map(|Piece { at, look }| {
            let said = matches!(look.voice, Voice::Words | Voice::Heading | Voice::Link);
            let (text, source) = match look.voice {
                Voice::Picture => ("picture ", 0.."picture ".len()),
                Voice::Break => ("\n", 0..1),
                _ => (self.text, at.clone()),
            };
            cells(text, &source, self.style(*look)).map(move |cell| Cell {
                at: if matches!(look.voice, Voice::Picture | Voice::Break) {
                    at.start
                } else {
                    cell.at
                },
                voice: look.voice,
                style: if said && self.names_you(cell.at) {
                    your_name(self.t)
                } else {
                    cell.style
                },
                ..match (look.voice, cell.shown) {
                    (_, "\t") | (Voice::Blank, _) => cell.blank(),
                    (Voice::Marker, "-" | "*" | "+") => Cell {
                        shown: BULLET,
                        ..cell
                    },
                    _ => cell,
                }
            })
        });
        cells.collect()
    }

    /// Whether the character at `byte` is of your name, where a bot
    /// mentions you.
    fn names_you(&self, byte: usize) -> bool {
        let next = self.you.partition_point(|at| at.end <= byte);
        self.you.get(next).is_some_and(|at| at.contains(&byte))
    }

    fn style(&self, look: Look) -> Style {
        let (t, marks) = (self.t, &self.t.marks);
        let mut style = match (look.voice, look) {
            (
                Voice::Mark
                | Voice::Address
                | Voice::Blank
                | Voice::Ticks
                | Voice::Picture
                | Voice::Break,
                _,
            ) => return t.muted,
            (Voice::Marker, _) => return marks.marker,
            (_, Look { struck: true, .. }) => t.struck,
            (Voice::Code, _) => return marks.code,
            (Voice::Link, _) => marks.link,
            (Voice::Heading, _) => marks.heading,
            (Voice::Words, Look { bold: true, .. }) => t.strong,
            (Voice::Words, Look { italic: true, .. }) => t.slanted,
            (Voice::Words, _) => t.text,
        };
        if look.bold {
            style = style.add_modifier(Modifier::BOLD);
        }
        if look.italic {
            style = style.add_modifier(Modifier::ITALIC);
        }
        style
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{shown, words};
    use super::*;
    use forge_text::markup::Reply;

    #[test]
    fn new_marks_keep_their_styles_and_punctuation_is_not_a_link() {
        let t = Theme::color();
        let text = "**✓ Done** __two words__ _two words_\n![Export](https://x/a.png)\n[^1]: a **note**\nhttps://x/csv.";
        let rows = words(text, &t, 80).bots(Reply::Whole);
        assert_eq!(
            shown(&rows),
            [
                "│ ✓ Done two words two words",
                "│ picture Export (https://x/a.png)",
                "│ [^1]: a note",
                "│ https://x/csv.",
            ]
        );
        let spans: Vec<_> = rows.iter().flat_map(|row| &row.line.spans).collect();
        for (said, style) in [
            ("✓ Done", t.strong),
            ("two words", t.strong),
            ("picture ", t.muted),
            ("Export", t.text),
            (" (https://x/a.png)", t.muted),
            ("[^1]", t.muted),
            ("note", t.strong),
            ("https://x/csv", t.marks.link),
            (".", t.text),
        ] {
            assert!(
                spans
                    .iter()
                    .any(|span| span.content == said && span.style == style),
                "{said:?}: {spans:?}"
            );
        }
        assert!(
            spans
                .iter()
                .any(|span| span.content == "two words" && span.style == t.slanted)
        );
        assert_eq!(
            shown(&rows),
            shown(&words(text, &Theme::plain(), 80).bots(Reply::Whole))
        );
    }

    #[test]
    fn new_marks_cut_at_any_character_keep_every_word() {
        let text = "**✓ Done** _two words_ __two words__ https://x/a_(b).\n![Export *button*](https://x/a.png)\n[^1]: a **note**\nA | B\n---|---\none<br>two | three";
        for width in 10..=80 {
            for (at, c) in text.char_indices() {
                let cut = &text[..at + c.len_utf8()];
                for reply in [Reply::Whole, Reply::Writing] {
                    let rows = super::super::tests::bots(cut, width, reply);
                    super::super::tests::assert_says(
                        &rows,
                        &cut.replace("<br>", ""),
                        &format!("{width}, {at}, {reply:?}"),
                    );
                    super::super::tests::assert_fits(&rows, width);
                }
            }
        }
    }
}
