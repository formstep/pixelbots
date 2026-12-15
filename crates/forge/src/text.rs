//! Text from outside, made safe to print (spec §16.8).
//!
//! Model replies and tool output lose their escape sequences and control
//! characters, so they can't move the cursor, rewrite the screen, set the
//! window title or hide links.

/// Remove ANSI/OSC escape sequences and control characters, keeping
/// newlines and tabs.
pub fn clean(s: &str) -> String {
    strip(s, |c| matches!(c, '\n' | '\t'))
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

/// A trust ask in words (spec §8.6): what happened to the file, then what
/// answering `once` and `deny` does.
pub fn trust_words(ask: &forge_proto::TrustAsk) -> (String, &'static str, &'static str) {
    let path = clean(&ask.path);
    match ask.change.as_str() {
        "new" => (
            format!("{path} appeared outside Forge"),
            "trust it",
            "leave it out",
        ),
        "deleted" => (
            format!("{path} was deleted outside Forge"),
            "accept the deletion",
            "keep it",
        ),
        _ => (
            format!("{path} changed outside Forge"),
            "trust the change",
            "keep the old version",
        ),
    }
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
    fn keeps_text_newlines_and_tabs() {
        assert_eq!(
            clean("line 1\n\tline 2 · ünïcode"),
            "line 1\n\tline 2 · ünïcode"
        );
        assert_eq!(clean("bell\u{7} and \r carriage"), "bell and  carriage");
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
