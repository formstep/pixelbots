//! Text as Forge keeps it from bots and from factory files.
//!
//! What you read must be what a model reads (spec §16.1, §16.8): a
//! character drawn as nothing, one that reorders the text around it, or a
//! control character where the text is one line, is refused, never quietly
//! dropped.

/// Whether a text may break lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lines {
    /// One line: no line ends, no tabs.
    One,
    /// Lines and tabs (`\n`, `\t`); a line end is `\n` alone.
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
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{E0000}'..='\u{E007F}'
            | '\u{E0100}'..='\u{E01EF}'
    )
}

/// The first character of `text` you wouldn't see: one that [`hides`], or a
/// control character but a tab or a line end in a text of [`Lines::Many`].
pub fn unseen(text: &str, lines: Lines) -> Option<char> {
    let kept = |c: char| lines == Lines::Many && matches!(c, '\n' | '\t');
    text.chars()
        .find(|&c| c.is_control() && !kept(c) || hides(c))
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
        '\u{FFF9}',
        '\u{FFFB}',
        '\u{E0001}',
        '\u{E0041}',
        '\u{E007F}',
        '\u{E0100}',
        '\u{E01EF}',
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
        for plain in ["Use A", "café — naïve ✓", "日本語", "emoji 🙂"] {
            assert_eq!(unseen(plain, Lines::One), None, "{plain}");
        }
    }
}
