//! Words for a compact description, without recognized Markdown syntax.
//! The caller owns its row limit; first-sentence summaries belong to gist.

use super::{Block, Reply, Rule, Voice, read};

/// All readable lines, in order, without tables, code blocks or addresses
/// that follow a link's label. Struck words keep their `~~`.
pub fn brief(text: &str) -> String {
    let mut words = String::new();
    for block in read(text, Reply::Whole) {
        let Block::Line(line) = block else { continue };
        if line.rule == Some(Rule::Across) {
            continue;
        }
        for piece in line.pieces {
            let source = &text[piece.at];
            match piece.look.voice {
                Voice::Words | Voice::Heading | Voice::Link | Voice::Code => words.push_str(source),
                Voice::Break => words.push(' '),
                Voice::Mark if source == "~~" => words.push_str(source),
                Voice::Ticks
                | Voice::Marker
                | Voice::Mark
                | Voice::Address
                | Voice::Blank
                | Voice::Picture => {}
            }
        }
        words.push(' ');
    }
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::brief;

    #[test]
    fn compact_words_keep_meaning_but_not_marks_or_block_contents() {
        let cases = [
            (
                "# **Why**\n- [x] _two words_ and `file.rs`\n> Next sentence.",
                "Why two words and file.rs Next sentence.",
            ),
            (
                "[the guide](https://example.com) and https://bare.example/a",
                "the guide and https://bare.example/a",
            ),
            (
                "~~do not ship~~, **ship** later",
                "~~do not ship~~, ship later",
            ),
            (
                "```sh\nignored\n```\nCountry | Separator\n---|---\nNorway | ;\n\nRead this.",
                "Read this.",
            ),
            (
                "![Export button](https://example.com/a.png)",
                "Export button",
            ),
            (
                "[unclosed **word** &amp; <tag>\n\\*literal* __init__",
                "[unclosed word &amp; <tag> *literal* __init__",
            ),
            ("\n\n---\n```\nonly code\n```", ""),
            ("first. Second.\nthird  line", "first. Second. third line"),
        ];
        let actual: Vec<_> = cases.iter().map(|(source, _)| brief(source)).collect();
        let expected: Vec<_> = cases.iter().map(|(_, expected)| *expected).collect();
        assert_eq!(actual, expected);
    }
}
