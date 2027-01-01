//! Text from outside, made safe to print (spec §16.8).
//!
//! Model replies and tool output lose their escape sequences and control
//! characters, so they can't move the cursor, rewrite the screen, set the
//! window title or hide links.

/// What the chat outside the projects is called, where the lead answers.
pub const LEADS_CHAT: &str = "the factory's chat";

/// Where something is written, by the one name Pixelbots has for it, cleaned.
///
/// A project's chat is `shop's chat`, a card `#61`, the factory's chat
/// [`LEADS_CHAT`], and the one a bot had before `@developer`.
pub fn place(name: &str) -> String {
    let name = clean(name);
    if name == forge_proto::LEAD_CHAT {
        LEADS_CHAT.to_string()
    } else if name.starts_with(['@', '#']) {
        name
    } else {
        format!("{name}'s chat")
    }
}

/// The same with the word a sentence has before it: `in shop's chat`, `on
/// #61`.
pub fn at_place(name: &str) -> String {
    let word = if card_of(name).is_some() { "on" } else { "in" };
    format!("{word} {}", place(name))
}

/// The card a place is, if it's one: `#61`, as forged names it.
pub fn card_of(name: &str) -> Option<u64> {
    name.strip_prefix('#')?.parse().ok()
}

/// Remove ANSI/OSC escape sequences and control characters, keeping
/// newlines and tabs.
pub fn clean(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => skip_escape(&mut chars),
            '\u{9b}' => skip_csi(&mut chars),
            '\n' | '\t' => out.push(c),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// Text that stands on one line, such as a command, cleaned: a line break
/// in it is shown as `␊` and a tab as `␉`, since neither would be seen.
pub fn one_line(s: &str) -> String {
    clean(s).replace('\n', "␊").replace('\t', "␉")
}

/// Prose on one line, cleaned: a line break in it is a space, as where a
/// paragraph wraps.
pub fn flowing(s: &str) -> String {
    let s = clean(s);
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The number of a card, a run or a snapshot as you'd write it: `7` or `#7`.
pub fn number(typed: &str) -> Option<u64> {
    typed.trim_start_matches('#').parse().ok()
}

/// A commit's or another hash's first twelve characters, which tell it
/// apart; all of one that isn't cut there between two characters.
pub fn short(hash: &str) -> &str {
    hash.get(..12).unwrap_or(hash)
}

/// `path` with your home folder as `~`.
fn tilde(path: &str, home: Option<&str>) -> String {
    let home = home.map(|h| h.trim_end_matches('/')).unwrap_or_default();
    match path.strip_prefix(home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => {
            format!("~{rest}")
        }
        _ => path.to_string(),
    }
}

/// `path` with the home folder of whoever runs `forge` as `~`.
pub fn tilde_home(path: &str) -> String {
    let home = std::env::var("HOME").ok();
    tilde(path, home.as_deref())
}

/// `words` as a sentence names them all: `a`, `a and b`, `a, b and c`.
pub fn all_of<W: AsRef<str>>(words: &[W]) -> String {
    let words: Vec<&str> = words.iter().map(AsRef::as_ref).collect();
    match words.as_slice() {
        [] => String::new(),
        [one] => (*one).to_string(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// Whether `c` is drawn as nothing but room: a braille pattern with no dots
/// is as blank as a space.
fn blank(c: char) -> bool {
    c.is_whitespace() || c == '\u{2800}'
}

/// `text` with one space for each run of blanks, for a sentence of Pixelbots’
/// that quotes a name: no run of spaces in it can push what follows to a
/// line of its own, as if Pixelbots said it.
pub fn closed_up(text: &str) -> String {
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
/// file or a pipe (`pixelbots approval text 7 > SKILL.md` keeps every byte).
pub fn printed(s: &str, out: Out) -> std::borrow::Cow<'_, str> {
    match out {
        Out::Terminal => clean(s).into(),
        Out::File => s.into(),
    }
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
    #[test]
    fn a_place_has_one_name() {
        for (name, said, card) in [
            ("all", "in the factory's chat", None),
            ("shop", "in shop's chat", None),
            ("sh\u{1b}[2Jop", "in shop's chat", None),
            ("@qa", "in @qa", None),
            ("#61", "on #61", Some(61)),
            // An old channel's name may be digits.
            ("61", "in 61's chat", None),
        ] {
            assert_eq!(super::at_place(name), said);
            assert_eq!(super::card_of(name), card, "{name}");
        }
    }

    #[test]
    fn a_number_is_read_with_its_hash_or_without() {
        assert_eq!(super::number("7"), Some(7));
        assert_eq!(super::number("#61"), Some(61));
        for not_one in ["", "#", "seven", "-7", "7a", "6 1"] {
            assert_eq!(super::number(not_one), None, "{not_one:?}");
        }
    }

    #[test]
    fn home_is_shown_as_a_tilde_only_for_paths_inside_it() {
        let kim = Some("/Users/kim");
        assert_eq!(tilde("/Users/kim/code/shop", kim), "~/code/shop");
        assert_eq!(tilde("/Users/kim", Some("/Users/kim/")), "~");
        assert_eq!(tilde("/Users/kimberly/x", kim), "/Users/kimberly/x");
        assert_eq!(tilde("/tmp/x", None), "/tmp/x");
        assert_eq!(tilde("/tmp/x", Some("")), "/tmp/x");
    }

    #[test]
    fn a_hash_is_cut_at_twelve_characters_or_not_at_all() {
        assert_eq!(super::short("0123456789abcdef"), "0123456789ab");
        assert_eq!(super::short("a1c4e02"), "a1c4e02");
        // Not a hash: its twelfth byte is inside an `é`.
        assert_eq!(super::short("aééééééé"), "aééééééé");
    }

    #[test]
    fn prose_flows_over_its_line_breaks_and_has_no_escapes() {
        let said = "\u{1b}[31mexited 1:\u{1b}[0m\n\n  no\tsuch file\n";
        assert_eq!(super::flowing(said), "exited 1: no such file");
        assert_eq!(super::flowing(" \n "), "");
    }

    #[test]
    fn all_of_reads_as_a_sentence_does() {
        assert_eq!(all_of::<&str>(&[]), "");
        assert_eq!(all_of(&["name"]), "name");
        assert_eq!(all_of(&["name", "bots"]), "name and bots");
        assert_eq!(all_of(&["#1", "#2", "#3"]), "#1, #2 and #3");
    }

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
}
