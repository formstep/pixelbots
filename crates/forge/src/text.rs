//! Text from outside, made safe to print (spec §16.8).
//!
//! Model replies and tool output lose their escape sequences and control
//! characters, so they can't move the cursor, rewrite the screen, set the
//! window title or hide links.

/// A channel as you'd write it, cleaned: `#all`, or a bot's chat as
/// `@developer`.
pub fn place(channel: &str) -> String {
    if channel.starts_with('@') {
        clean(channel)
    } else {
        format!("#{}", clean(channel))
    }
}

/// Remove ANSI/OSC escape sequences and control characters, keeping
/// newlines and tabs.
pub fn clean(s: &str) -> String {
    strip(s, |c| matches!(c, '\n' | '\t'))
}

/// Text that stands on one line, such as a command, cleaned: a line break
/// in it is shown as `␊` and a tab as `␉`, since neither would be seen.
pub fn one_line(s: &str) -> String {
    clean(s).replace('\n', "␊").replace('\t', "␉")
}

/// `text` with one space for each run of blanks, for a sentence of Forge's
/// that quotes a name: no run of spaces in it can push what follows to a
/// line of its own, as if Forge said it.
pub fn closed_up(text: &str) -> String {
    // A braille pattern with no dots is as blank as a space.
    let blank = |c: char| c.is_whitespace() || c == '\u{2800}';
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if !blank(c) {
            out.push(c);
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out
}

/// Where printed text goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Out {
    Terminal,
    /// A file or a pipe.
    File,
}

impl Out {
    /// Where standard output goes.
    pub fn stdout() -> Self {
        use std::io::IsTerminal;
        if std::io::stdout().is_terminal() {
            Self::Terminal
        } else {
            Self::File
        }
    }
}

/// Text from outside as printed: cleaned for a terminal, as it is for a
/// file or a pipe (`forge approval text 7 > SKILL.md` keeps every byte).
pub fn printed(s: &str, out: Out) -> std::borrow::Cow<'_, str> {
    match out {
        Out::Terminal => clean(s).into(),
        Out::File => s.into(),
    }
}

/// Terminal tab stops are this many columns apart.
const TAB: usize = 8;

/// What a terminal showed, as plain text.
///
/// Escape sequences go, a carriage return starts its line again (progress
/// bars keep their last state), a backspace takes back the character before
/// it and tabs become spaces.
pub fn screen_text(s: &str) -> String {
    let kept = strip(s, |c| matches!(c, '\n' | '\t' | '\r' | '\u{8}'));
    let mut out = String::with_capacity(kept.len());
    for (i, line) in kept.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let start = out.len();
        for c in line.trim_end_matches('\r').chars() {
            match c {
                '\r' => out.truncate(start),
                '\u{8}' => {
                    if out.len() > start {
                        out.pop();
                    }
                }
                // To the next tab stop, as the terminal showed it.
                '\t' => {
                    let column = out[start..].chars().count();
                    out.extend(std::iter::repeat_n(' ', TAB - column % TAB));
                }
                c => out.push(c),
            }
        }
    }
    out
}

/// Remove escape sequences and the control characters `keep` doesn't name.
fn strip(s: &str, keep: impl Fn(char) -> bool) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => skip_escape(&mut chars),
            '\u{9b}' => skip_csi(&mut chars),
            c if keep(c) => out.push(c),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

fn skip_escape(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    match chars.next() {
        Some('[') => skip_csi(chars),
        // OSC, DCS, SOS, PM, APC: until BEL or ESC \.
        Some(']' | 'P' | 'X' | '^' | '_') => {
            while let Some(c) = chars.next() {
                if c == '\u{7}' || (c == '\u{1b}' && chars.next_if_eq(&'\\').is_some()) {
                    break;
                }
            }
        }
        // Two-character sequences such as ESC c (reset).
        _ => {}
    }
}

/// CSI: parameters and intermediates, then one final byte in `@`..=`~`.
fn skip_csi(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    for c in chars.by_ref() {
        if ('@'..='~').contains(&c) {
            break;
        }
    }
}

/// `word` as a shell reads it back: as it is if it's plain, else in single
/// quotes.
pub fn quoted(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-:@%+=,".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        return word.to_string();
    }
    format!("'{}'", word.replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_colors_cursor_moves_and_titles() {
        assert_eq!(clean("\u{1b}[31mred\u{1b}[0m"), "red");
        assert_eq!(clean("a\u{1b}[2J\u{1b}[Hb"), "ab");
        assert_eq!(clean("\u{1b}]0;pwned\u{7}title"), "title");
        assert_eq!(
            clean("\u{1b}]8;;https://evil\u{1b}\\link\u{1b}]8;;\u{1b}\\"),
            "link"
        );
        assert_eq!(clean("x\u{9b}1;2Hy"), "xy");
    }

    #[test]
    fn a_run_of_blanks_is_one_space() {
        assert_eq!(closed_up(" a  b\n\tc "), " a b c ");
        let blanks = "\u{a0}\u{2003}\u{2800}\u{3000}";
        assert_eq!(closed_up(&format!("a{blanks}b")), "a b");
    }

    #[test]
    fn printed_text_is_cleaned_only_for_a_terminal() {
        let bot = "Run it.\u{1b}]52;c;cHduZWQ=\u{7}\u{1b}]0;title\u{7}\n";
        assert_eq!(printed(bot, Out::Terminal), "Run it.\n");
        assert_eq!(printed(bot, Out::File), bot, "a file gets every byte");
    }

    #[test]
    fn keeps_text_newlines_and_tabs() {
        assert_eq!(
            clean("line 1\n\tline 2 · ünïcode"),
            "line 1\n\tline 2 · ünïcode"
        );
        assert_eq!(clean("bell\u{7} and \r carriage"), "bell and  carriage");
    }

    /// A reply streams in pieces and is shown cleaned as it grows: what
    /// showed must lead into what shows once more has come, wherever a
    /// piece ends, inside an escape sequence too.
    #[test]
    fn cleaning_more_text_only_adds_to_the_end() {
        for text in [
            "a\u{1b}[31mb\u{1b}[0m c",
            "\u{1b}]0;title\u{7}x\u{1b}]8;;https://e\u{1b}\\link\u{1b}]8;;\u{1b}\\",
            "x\u{9b}1;2Hy\u{1b}cz\u{1b}",
            "\u{1b}]0;ti\u{1b}[31mtle\u{7}after",
            "ünï\u{1b}[1mcödé\u{7}\n\tend",
        ] {
            let whole = clean(text);
            for (at, _) in text.char_indices() {
                let part = clean(&text[..at]);
                assert!(whole.starts_with(&part), "{text:?} cut at {at}: {part:?}");
            }
        }
    }

    #[test]
    fn a_terminal_transcript_reads_as_it_looked() {
        assert_eq!(screen_text("hi\r\nthere\r\n"), "hi\nthere\n");
        assert_eq!(screen_text("10%\r50%\r100%\ndone"), "100%\ndone");
        assert_eq!(
            screen_text("^D\u{8}\u{8}hi"),
            "hi",
            "an echoed ^D taken back"
        );
        assert_eq!(
            screen_text("\u{8}\u{8}a\nb\u{8}c"),
            "a\nc",
            "never past the line"
        );
        assert_eq!(
            screen_text("\u{1b}[32mok\u{1b}[0m \u{1b}]0;t\u{7}x"),
            "ok x"
        );
    }
}
