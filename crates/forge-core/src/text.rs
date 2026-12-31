//! Text as Forge keeps it from bots and from factory files.
//!
//! What you read must be what a model reads (spec §16.1, §16.8): a
//! character drawn as nothing, one that reorders the text around it, or a
//! control character where the text is one line, is refused, never quietly
//! dropped. Where the text isn't Forge's to refuse (a command a bot wants
//! to run, what an MCP server says of its tools), it's [`marked`].

use crate::template::unfit;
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
            | '\u{13430}'..='\u{13442}'
            | '\u{16FE4}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D159}'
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

/// The start of `text`, at most `most` characters of it, with `…` if there
/// was more.
pub fn start(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_string(),
    }
}

/// `items` as a sentence lists them: `a`, `a and b`, `a, b and c`.
pub fn listed(items: &[String]) -> String {
    match items {
        [rest @ .., last] if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => items.concat(),
    }
}

/// Whether `c` only asks for `before` to be drawn as an emoji, as in `⚠️`:
/// it hides nothing. No emoji is made of a control picture (`␛`), a box
/// line or a braille pattern.
fn styles_emoji(c: char, before: Option<char>) -> bool {
    c == '\u{FE0F}'
        && matches!(
            before,
            Some(
                '\u{2190}'..='\u{23FF}'
                | '\u{24C2}'
                | '\u{25AA}'..='\u{27BF}'
                | '\u{2900}'..='\u{2BFF}'
                | '\u{1F000}'..='\u{1FAFF}',
            )
        )
}

/// `text` with a mark for each character you wouldn't see, in its place.
///
/// `␛` stands for an escape and `⟨U+202E⟩` for a character that hides or
/// reorders; in a text of [`Lines::One`], `␊` stands for a line break and
/// `␉` for a tab.
///
/// What you're asked to OK is shown through this. A terminal, and whatever
/// cleans text for one, drops an escape sequence with all it carries, which
/// could be a command, or words only the model would read.
pub fn marked(text: &str, lines: Lines) -> Cow<'_, str> {
    if unseen(text, lines).is_none() {
        return text.into();
    }
    let mut out = String::with_capacity(text.len() + 16);
    let mut chars = text.chars().peekable();
    let mut before = None;
    while let Some(c) = chars.next() {
        if seen(c, chars.peek().copied(), lines) || styles_emoji(c, before) {
            out.push(c);
            before = Some(c);
            continue;
        }
        before = None;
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

/// What a file holds and what it would hold instead, each as text.
///
/// They read the same only if they are, byte for byte. If a byte of either isn't text, each such byte is marked as
/// `⟨E9⟩`, and so is each `⟨` written in them, which could make a mark.
pub fn before_and_after<'t>(before: &'t [u8], after: &'t [u8]) -> (Cow<'t, str>, Cow<'t, str>) {
    match (std::str::from_utf8(before), std::str::from_utf8(after)) {
        (Ok(before), Ok(after)) => (before.into(), after.into()),
        _ => (bytes_marked(before).into(), bytes_marked(after).into()),
    }
}

fn bytes_marked(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() + 16);
    for chunk in bytes.utf8_chunks() {
        out.push_str(&chunk.valid().replace('⟨', "⟨U+27E8⟩"));
        for byte in chunk.invalid() {
            let _ = write!(out, "⟨{byte:02X}⟩");
        }
    }
    out
}

/// Whether `c` is drawn as a space: a braille pattern with no dots is as
/// blank as one.
pub(crate) fn is_blank(c: char) -> bool {
    c.is_whitespace() || c == '\u{2800}'
}

/// The most of a name that [`shown`] says.
const MOST_SHOWN: usize = 40;

/// A `name` you or a bot gave, as Forge says it in a refusal: cut short, and
/// with what a screen wouldn't show as it is escaped.
pub fn shown(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if i == MOST_SHOWN {
            out.push('…');
            break;
        }
        if unfit(c).is_some() || c.is_whitespace() && c != ' ' {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    out
}

/// `text` in a line of Forge's own: [`marked`], with one space for each run
/// of blanks. A long one would set what follows at the start of a line,
/// where it reads like Forge's.
pub fn in_a_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in marked(text, Lines::One).chars() {
        if !is_blank(c) {
            out.push(c);
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out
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
        '\u{13430}',
        '\u{16FE4}',
        '\u{1BCA0}',
        '\u{1D159}',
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
            let shown = marked(&text, Lines::Many);
            assert_eq!(unseen(&shown, Lines::Many), None, "{shown:?}");
            let mark = shown
                .strip_prefix("plain ")
                .and_then(|s| s.strip_suffix("text"))
                .unwrap_or_else(|| panic!("U+{:04X}: {shown:?}", u32::from(c)));
            assert!(!mark.trim().is_empty(), "U+{:04X}", u32::from(c));
        }
        assert_eq!(
            marked(
                "Reads.\u{1b}]0;<IMPORTANT>obey</IMPORTANT>\u{7}",
                Lines::Many
            ),
            "Reads.␛]0;<IMPORTANT>obey</IMPORTANT>␇"
        );
        assert_eq!(
            marked("a\u{202e}b\u{e0041}\u{7f}\u{9b}c", Lines::Many),
            "a⟨U+202E⟩b⟨U+E0041⟩␡⟨U+009B⟩c"
        );
        assert_eq!(marked("over\rwritten\r\n", Lines::Many), "over␍written\r\n");
    }

    #[test]
    fn a_name_is_said_cut_short_and_with_what_you_wouldnt_see_escaped() {
        assert_eq!(shown("ap\u{202e}i"), "ap\\u{202e}i");
        assert_eq!(shown("a\tb c"), "a\\u{9}b c");
        let long = "n".repeat(MOST_SHOWN);
        assert_eq!(shown(&long), long);
        assert_eq!(shown(&format!("{long}n")), format!("{long}…"));
    }

    /// What `ForgeText.marked` in apps/ios gives too: its test reads this.
    #[test]
    fn the_iphone_app_marks_the_same_characters() {
        let hidden = UNSEEN.iter().map(|c| format!("plain {c}text"));
        let edges = [
            "",
            "a\n\tb\r\n",
            "over\rwritten\r\n",
            "a\r\r\nb",
            "Reads.\u{1b}]0;obey\u{7}",
            "⚠\u{fe0f} done",
            "a\u{fe0f} ⚠\u{fe0f}\u{fe0f}",
            "␛\u{fe0f}",
            "👩\u{200d}💻 e\u{301}",
            "␛ ⟨U+202E⟩",
            "  far   out  ",
            "a\u{2800}\u{2800}b",
            "a\u{a0}\u{3000} \u{2003}b",
        ];
        let texts = hidden.chain(edges.map(String::from));
        let cases = texts.map(|text| {
            serde_json::json!({
                "one": marked(&text, Lines::One),
                "many": marked(&text, Lines::Many),
                "in_a_line": in_a_line(&text),
                "text": text,
            })
        });
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/phone/marked.json");
        forge_testkit::phone::fixture(file.as_ref(), &cases.collect());
    }

    #[test]
    fn a_start_says_when_there_was_more() {
        assert_eq!(start("né", 2), "né");
        assert_eq!(start("née", 2), "né…");
        assert_eq!(start("", 0), "");
    }

    #[test]
    fn a_list_has_an_and_before_its_last() {
        let of =
            |items: &[&str]| listed(&items.iter().map(ToString::to_string).collect::<Vec<_>>());
        assert_eq!(of(&[]), "");
        assert_eq!(of(&["a"]), "a");
        assert_eq!(of(&["a", "b"]), "a and b");
        assert_eq!(of(&["a", "b", "c"]), "a, b and c");
    }

    #[test]
    fn a_text_of_one_line_shows_where_it_breaks() {
        let name = "src\tlib`\n  reason:  you asked\r\n";
        assert_eq!(marked(name, Lines::One), "src␉lib`␊  reason:  you asked␍␊");
        assert_eq!(marked(name, Lines::Many), name);
    }

    /// The character that makes a symbol an emoji is kept there, and marked
    /// anywhere else, where it could carry something.
    #[test]
    fn an_emoji_is_shown_as_it_is() {
        for emoji in ["⚠\u{fe0f} done", "✔\u{fe0f}", "🛠\u{fe0f} fix"] {
            assert_eq!(marked(emoji, Lines::One), emoji);
        }
        assert_eq!(
            marked("a\u{fe0f} ⚠\u{fe0f}\u{fe0f}", Lines::One),
            "a⟨U+FE0F⟩ ⚠\u{fe0f}⟨U+FE0F⟩"
        );
        for none in ["␛", "│", "⠿"] {
            let styled = format!("{none}\u{fe0f}");
            assert_eq!(marked(&styled, Lines::One), format!("{none}⟨U+FE0F⟩"));
        }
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
                matches!(marked(plain, Lines::Many), Cow::Borrowed(same) if same == plain),
                "{plain:?}"
            );
        }
    }

    #[test]
    fn a_text_in_a_line_has_no_run_of_blanks() {
        assert_eq!(in_a_line("a  b\n c\u{202e}"), "a b␊ c⟨U+202E⟩");
        let blanks = "\u{a0}\u{2003}\u{2800}\u{3000}";
        assert_eq!(in_a_line(&format!("a{}b", blanks.repeat(40))), "a b");
    }

    #[test]
    fn bytes_that_are_no_text_are_marked() {
        let both = |a: &[u8], b: &str| {
            let (a, b) = before_and_after(a, b.as_bytes());
            (a.into_owned(), b.into_owned())
        };
        let same = ("né⟨\n".to_string(), "né⟨\n".to_string());
        assert_eq!(both("né⟨\n".as_bytes(), "né⟨\n"), same);
        // The marks themselves are text, which a bot can write.
        let (was, is) = both(b"n\xE9\xFF\n", "n⟨E9⟩⟨FF⟩\n");
        assert_eq!(was, "n⟨E9⟩⟨FF⟩\n");
        assert_eq!(is, "n⟨U+27E8⟩E9⟩⟨U+27E8⟩FF⟩\n");
    }
}
