//! How a reply opens: its first paragraph, a list, a table, a quote or code,
//! up to the first blank line or rule after it. A heading alone says little,
//! so what it's over comes with it.

use super::{Block, Reader, Reply, Rule, last_comment, lines};

/// The start of `reply` that has its first paragraph, as it's written.
pub fn opening(reply: &str) -> &str {
    let lines: Vec<_> = lines(reply).collect();
    let mut reader = Reader::new(reply, last_comment(reply, &(0..reply.len())));
    let mut rest = lines.as_slice();
    // Whether what it opens with is still to come.
    let mut waits = true;
    let mut end = 0;
    while !rest.is_empty() {
        let (parts, heading, taken) = if let Some((_, taken)) = reader.quoted(rest, Reply::Whole) {
            (false, false, taken)
        } else {
            let (block, taken) = reader.block(rest, Reply::Whole);
            match block {
                Block::Line(line) => {
                    let parts = line.is_blank() || line.rule == Some(Rule::Across);
                    (parts, line.heading, taken)
                }
                Block::Fence(_) | Block::Table(_) => (false, false, taken),
            }
        };
        if !parts {
            waits = heading;
            end = rest[taken - 1].end;
        } else if !waits {
            break;
        }
        rest = &rest[taken..];
    }
    &reply[..end]
}

#[cfg(test)]
mod tests {
    use super::opening;

    #[test]
    fn a_reply_opens_with_its_first_paragraph() {
        for (reply, opens) in [
            ("Done.", "Done."),
            ("Done,\nall of it.\n\nMore.", "Done,\nall of it."),
            ("Done.\n---\nMore.", "Done."),
            ("\n---\n\nDone.\n\nMore.", "\n---\n\nDone."),
            ("- one\n- two\n\nMore.", "- one\n- two"),
            ("> one\n>\n> two\n\nMore.", "> one\n>\n> two"),
            ("```\na\n\nb\n```\n\nMore.", "```\na\n\nb\n```"),
            ("| a |\n|---|\n\nMore.", "| a |\n|---|"),
            ("#61 is in.\n\nMore.", "#61 is in."),
            ("", ""),
            ("\n\n---\n", ""),
        ] {
            assert_eq!(opening(reply), opens, "{reply:?}");
        }
    }

    #[test]
    fn a_heading_brings_what_its_over() {
        for (reply, opens) in [
            ("# A\n\nDone.\n\nMore.", "# A\n\nDone."),
            ("## A\nDone.\n\nMore.", "## A\nDone."),
            ("# A\n\n## B\n\nDone.\n\nMore.", "# A\n\n## B\n\nDone."),
            ("# A\n\n", "# A"),
        ] {
            assert_eq!(opening(reply), opens, "{reply:?}");
        }
    }

    #[test]
    fn whatever_a_bot_writes_has_an_opening_it_starts_with() {
        let mut open = 0;
        for text in forge_testkit::random::card_texts() {
            let opens = opening(&text);
            assert!(text.starts_with(opens), "{text:?}");
            open += usize::from(!opens.is_empty());
        }
        assert!(open > 1_000);
    }
}
