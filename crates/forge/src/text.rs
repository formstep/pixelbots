//! Text from outside, made safe to print (spec §16.8).
//!
//! Model replies and tool output lose their escape sequences and control
//! characters, so they can't move the cursor, rewrite the screen, set the
//! window title or hide links.

/// The lead's chat where nothing says who leads.
pub const LEADS_CHAT: &str = "the lead's chat";

/// Where something is written as you'd write it, cleaned: a project's chat
/// as `#shop`, a bot's as `@developer`, a card as `#61`, and the lead's chat
/// as `leads`, the words for it.
pub fn place(name: &str, leads: &str) -> String {
    let name = clean(name);
    if name == forge_proto::LEAD_CHAT {
        leads.to_string()
    } else if name.starts_with(['@', '#']) {
        name
    } else {
        format!("#{name}")
    }
}

/// The same with the word a sentence has before it: `in #shop`, `on #61`.
pub fn at_place(name: &str, leads: &str) -> String {
    let word = if card_of(name).is_some() { "on" } else { "in" };
    format!("{word} {}", place(name, leads))
}

/// The card a place is, if it's one: `#61`, as forged names it.
pub fn card_of(name: &str) -> Option<u64> {
    name.strip_prefix('#')?.parse().ok()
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

/// A time of day where you are: `14:12`.
pub fn clock(ts_ms: i64) -> String {
    jiff::Timestamp::from_millisecond(ts_ms)
        .map(|t| {
            t.to_zoned(jiff::tz::TimeZone::system())
                .strftime("%H:%M")
                .to_string()
        })
        .unwrap_or_default()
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

/// The most blanks in a row that [`exactly`] leaves as they are: as deep as
/// code is usually set in.
const FEW_BLANKS: usize = 8;

/// A part of what an answer covers, as an ask shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stretch {
    Theirs(String),
    /// So many blanks, which Forge says in words: drawn, they would push
    /// what follows them out of sight, or to where Forge's words stand.
    Blanks(usize),
}

/// A command, a rule or a path on [`one_line`], its long runs of blanks
/// counted. `⋯` is Forge's sign before that count, so one in `text` is
/// shown as `⟨U+22EF⟩`: no words of a bot read as the count.
pub fn exactly(text: &str) -> Vec<Stretch> {
    let text = one_line(text).replace('⋯', "⟨U+22EF⟩");
    let chars: Vec<char> = text.chars().collect();
    let mut stretches = Vec::new();
    let mut theirs = String::new();
    for run in chars.chunk_by(|a, b| blank(*a) == blank(*b)) {
        if run.len() <= FEW_BLANKS || !blank(run[0]) {
            theirs.extend(run);
            continue;
        }
        if !theirs.is_empty() {
            stretches.push(Stretch::Theirs(std::mem::take(&mut theirs)));
        }
        stretches.push(Stretch::Blanks(run.len()));
    }
    if !theirs.is_empty() {
        stretches.push(Stretch::Theirs(theirs));
    }
    stretches
}

/// `text` with one space for each run of blanks, for a sentence of Forge's
/// that quotes a name: no run of spaces in it can push what follows to a
/// line of its own, as if Forge said it.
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
/// file or a pipe (`forge approval text 7 > SKILL.md` keeps every byte).
pub fn printed(s: &str, out: Out) -> std::borrow::Cow<'_, str> {
    match out {
        Out::Terminal => clean(s).into(),
        Out::File => s.into(),
    }
}

/// `text` with only what's drawn of it, to copy from a screen: without the
/// characters that are drawn as nothing or reorder the text around them,
/// which could carry what you never saw.
///
/// Those that make one picture of an emoji and what follows it stay.
pub fn seen(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let after = out.chars().next_back();
        let kept = match c {
            '\u{FE0F}' => after.is_some_and(pictured),
            '\u{200D}' => {
                after.is_some_and(|c| c == '\u{FE0F}' || pictured(c))
                    && chars.peek().is_some_and(|c| pictured(*c))
            }
            _ => !hides(c),
        };
        if kept {
            out.push(c);
        }
    }
    out
}

/// Whether `c` is a picture, which `U+FE0F` asks for in color and `U+200D`
/// joins with another.
fn pictured(c: char) -> bool {
    matches!(
        c,
        '\u{2190}'..='\u{23FF}'
            | '\u{24C2}'
            | '\u{25AA}'..='\u{27BF}'
            | '\u{2900}'..='\u{2BFF}'
            | '\u{1F000}'..='\u{1FAFF}'
    )
}

/// Whether `c` is drawn as nothing or reorders the text around it: the
/// characters forged refuses in what a model reads (`forge-core`'s `text`,
/// which the client has no use for otherwise).
fn hides(c: char) -> bool {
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
    #[test]
    fn a_place_is_named_as_you_write_it() {
        for (name, said, card) in [
            ("all", "in Travis's chat", None),
            ("shop", "in #shop", None),
            ("@qa", "in @qa", None),
            ("#61", "on #61", Some(61)),
            // An old channel's name may be digits.
            ("61", "in #61", None),
        ] {
            assert_eq!(super::at_place(name, "Travis's chat"), said);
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

    /// The client doesn't use forge-core, so its list is a copy.
    #[test]
    fn all_of_reads_as_a_sentence_does() {
        assert_eq!(all_of::<&str>(&[]), "");
        assert_eq!(all_of(&["name"]), "name");
        assert_eq!(all_of(&["name", "bots"]), "name and bots");
        assert_eq!(all_of(&["#1", "#2", "#3"]), "#1, #2 and #3");
    }

    #[test]
    fn what_hides_is_what_forged_says_hides() {
        let list = |source: &str| {
            let (_, from) = source.split_once("fn hides(c: char)").expect("the list");
            let (list, _) = from.split_once("\n}\n").expect("its end");
            let quoted = list.split('\'').skip(1).step_by(2).map(String::from);
            quoted.collect::<Vec<_>>()
        };
        let theirs = list(include_str!("../../forge-core/src/text.rs"));
        assert!(theirs.len() > 20, "{theirs:?}");
        assert_eq!(list(include_str!("text.rs")), theirs);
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
    fn what_is_copied_is_what_is_seen() {
        let hidden = "rm\u{200B} -r\u{202E}f \u{E0041}\u{E0042}build\u{2060}";
        assert_eq!(seen(hidden), "rm -rf build");
        assert_eq!(seen("a\u{200D}b \u{FE0F}c"), "ab c", "joining no emoji");
        let pictures = "\u{26A0}\u{FE0F} \u{1F469}\u{200D}\u{1F4BB} \u{1F1F9}\u{1F1F7} e\u{301}";
        assert_eq!(seen(pictures), pictures);
    }

    #[test]
    fn a_run_of_blanks_is_one_space() {
        assert_eq!(closed_up(" a  b\n\tc "), " a b c ");
        let blanks = "\u{a0}\u{2003}\u{2800}\u{3000}";
        assert_eq!(closed_up(&format!("a{blanks}b")), "a b");
    }

    #[test]
    fn a_long_run_of_blanks_is_counted_and_a_short_one_kept() {
        let theirs = |text: &str| Stretch::Theirs(text.into());
        let eight = format!("a{}b", " ".repeat(8));
        assert_eq!(exactly(&eight), [theirs(&eight)]);
        let mixed = "\u{a0}\u{3000}\u{2800} ".repeat(100);
        assert_eq!(
            exactly(&format!("{mixed}rm{}-rf /{mixed}", " ".repeat(9))),
            [
                Stretch::Blanks(400),
                theirs("rm"),
                Stretch::Blanks(9),
                theirs("-rf /"),
                Stretch::Blanks(400),
            ]
        );
        assert_eq!(exactly("a\n\tb"), [theirs("a␊␉b")]);
        assert_eq!(exactly(""), []);
        for own in ["⋯ 400 blanks", "⋯\u{a0}400\u{a0}blanks"] {
            let shown = own.replace('⋯', "⟨U+22EF⟩");
            assert_eq!(exactly(own), [theirs(&shown)], "never Forge's count");
        }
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
