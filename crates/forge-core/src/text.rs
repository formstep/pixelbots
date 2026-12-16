//! Text as Forge keeps it from bots and from factory files.
//!
//! What you read must be what a model reads (spec §16.1, §16.8): a
//! character drawn as nothing, one that reorders the text around it, or a
//! control character where the text is one line, is refused, never quietly
//! dropped. Where the text isn't Forge's to refuse (a command a bot wants
//! to run, what an MCP server says of its tools), it's [`marked`].

use std::borrow::Cow;
use std::fmt::Write as _;

/// Whether a text may break lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lines {
    /// One line: no line ends, no tabs.
    One,
    /// Lines and tabs: a line end is `\n` or `\r\n`; a `\r` that ends no
    /// line is refused (it sends the cursor back over the line).
    Many,
}

/// Whether `c` is drawn as nothing or reorders the text around it.
///
/// Zero-width characters, invisible operators, fillers, tags, direction
/// marks and overrides could hide what a text says from the person reading
/// it, and still be read by a model.
pub fn hides(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{115F}'..='\u{1160}'
            | '\u{17B4}'..='\u{17B5}'
            | '\u{180B}'..='\u{180F}'
            | '\u{200B}'..='\u{200F}'
            | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{FFF0}'..='\u{FFFB}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E0FFF}'
    )
}

/// Whether `c`, followed by `next`, is drawn as itself: not one that
/// [`hides`], nor a control character but a tab or a line end in a text of
/// [`Lines::Many`].
fn seen(c: char, next: Option<char>, lines: Lines) -> bool {
    let line_end = c == '\n' || c == '\r' && next == Some('\n');
    let kept = lines == Lines::Many && (line_end || c == '\t');
    kept || !(c.is_control() || hides(c))
}

/// The first character of `text` you wouldn't see, if there's one.
pub fn unseen(text: &str, lines: Lines) -> Option<char> {
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if !seen(c, chars.peek().copied(), lines) {
            return Some(c);
        }
    }
    None
}

/// `text` with a mark for each character you wouldn't see, in its place:
/// `␛` for an escape, `⟨U+202E⟩` for one that hides or reorders.
///
/// What you're asked to OK is shown through this. A terminal, and whatever
/// cleans text for one, drops an escape sequence with all it carries, which
/// could be a command, or words only the model would read.
pub fn marked(text: &str) -> Cow<'_, str> {
    if unseen(text, Lines::Many).is_none() {
        return text.into();
    }
    let mut out = String::with_capacity(text.len() + 16);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if seen(c, chars.peek().copied(), Lines::Many) {
            out.push(c);
            continue;
        }
        match u32::from(c) {
            // Unicode draws a picture of each of these.
            control @ 0..=0x1F => out.extend(char::from_u32(0x2400 + control)),
            0x7F => out.push('\u{2421}'),
            code => {
                let _ = write!(out, "⟨U+{code:04X}⟩");
            }
        }
    }
    out.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One of each range [`hides`] covers, and control characters.
    const UNSEEN: &[char] = &[
        '\u{00AD}',
        '\u{034F}',
        '\u{061C}',
        '\u{115F}',
        '\u{1160}',
        '\u{17B4}',
        '\u{180B}',
        '\u{180E}',
        '\u{200B}',
        '\u{200F}',
        '\u{2028}',
        '\u{202E}',
        '\u{2060}',
        '\u{2066}',
        '\u{206F}',
        '\u{3164}',
        '\u{FE00}',
        '\u{FE0F}',
        '\u{FEFF}',
        '\u{FFA0}',
        '\u{FFF0}',
        '\u{FFF9}',
        '\u{FFFB}',
        '\u{1BCA0}',
        '\u{1D173}',
        '\u{E0001}',
        '\u{E0041}',
        '\u{E007F}',
        '\u{E0100}',
        '\u{E01EF}',
        '\u{E0FFF}',
        '\u{1b}',
        '\r',
        '\u{7f}',
        '\u{85}',
        '\u{0}',
    ];

    #[test]
    fn a_character_you_wouldnt_see_is_found_in_one_line_or_many() {
        for &c in UNSEEN {
            let text = format!("plain {c} text");
            assert_eq!(unseen(&text, Lines::One), Some(c), "U+{:04X}", u32::from(c));
            assert_eq!(
                unseen(&text, Lines::Many),
                Some(c),
                "U+{:04X}",
                u32::from(c)
            );
        }
        for c in ['\n', '\t'] {
            let text = format!("a{c}b");
            assert_eq!(unseen(&text, Lines::One), Some(c));
            assert_eq!(unseen(&text, Lines::Many), None);
        }
        // A line end may be `\r\n`, as a file or a paste from Windows has
        // it; a `\r` that ends no line sends the cursor back over it.
        assert_eq!(unseen("a\r\nb\r\n", Lines::Many), None);
        assert_eq!(unseen("a\r\nb", Lines::One), Some('\r'));
        for text in ["a\rb", "a\r\r\nb", "a\r"] {
            assert_eq!(unseen(text, Lines::Many), Some('\r'), "{text:?}");
        }
        for plain in ["Use A", "café — naïve ✓", "日本語", "emoji 🙂"] {
            assert_eq!(unseen(plain, Lines::One), None, "{plain}");
        }
    }

    /// Nothing you wouldn't see is left out or left as it is: each gets a
    /// mark, and the text around it stays.
    #[test]
    fn what_you_wouldnt_see_is_marked_where_it_is() {
        for &c in UNSEEN {
            let text = format!("plain {c}text");
            let shown = marked(&text);
            assert_eq!(unseen(&shown, Lines::Many), None, "{shown:?}");
            let mark = shown
                .strip_prefix("plain ")
                .and_then(|s| s.strip_suffix("text"))
                .unwrap_or_else(|| panic!("U+{:04X}: {shown:?}", u32::from(c)));
            assert!(!mark.trim().is_empty(), "U+{:04X}", u32::from(c));
        }
        assert_eq!(
            marked("Reads.\u{1b}]0;<IMPORTANT>obey</IMPORTANT>\u{7}"),
            "Reads.␛]0;<IMPORTANT>obey</IMPORTANT>␇"
        );
        assert_eq!(
            marked("a\u{202e}b\u{e0041}\u{7f}\u{9b}c"),
            "a⟨U+202E⟩b⟨U+E0041⟩␡⟨U+009B⟩c"
        );
        assert_eq!(marked("over\rwritten\r\n"), "over␍written\r\n");
    }

    #[test]
    fn text_with_nothing_hidden_is_shown_as_it_is() {
        for plain in [
            "",
            "a\n\tb\r\n",
            "café — naïve ✓",
            "日本語 🙂",
            "␛ ⟨U+202E⟩",
        ] {
            assert!(
                matches!(marked(plain), Cow::Borrowed(same) if same == plain),
                "{plain:?}"
            );
        }
    }
}
