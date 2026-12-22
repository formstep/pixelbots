//! Text in columns, counted as it's drawn.
//!
//! A character with what joins it (`⚠️` is two) is one piece, which takes
//! the columns a terminal gives it. Counted any other way, a row could be
//! wider than it says, and what's past its end isn't shown.

use ratatui::buffer::CellWidth;
use unicode_segmentation::UnicodeSegmentation;

/// The most columns of a piece: wide letters and emoji take two.
const WIDEST: usize = 2;
/// The characters before one that can change the columns it adds: more than
/// the longest sequence drawn as one has between two it joins.
const NEAR: usize = 16;

/// `text` in the pieces that are drawn, each with the columns it takes: at
/// most [`WIDEST`].
pub fn drawn(text: &str) -> impl DoubleEndedIterator<Item = (&str, usize)> {
    text.graphemes(true).flat_map(|piece| {
        let whole = width(piece);
        let (one, parts) = if whole <= WIDEST {
            (Some((piece, whole)), Vec::new())
        } else {
            (None, parted(piece))
        };
        let parts = parts.into_iter().map(|part| (part, width(part)));
        one.into_iter().chain(parts)
    })
}

/// The columns `text` takes.
pub fn wide(text: &str) -> usize {
    // Most of what's measured is plain ASCII, and all of it is measured
    // again whenever it's laid out: there every character that's drawn is
    // a piece of one column.
    if text.is_ascii() {
        return text.bytes().filter(|byte| !byte.is_ascii_control()).count();
    }
    drawn(text).map(|(_, width)| width).sum()
}

/// The columns one piece takes. A control character isn't drawn.
fn width(piece: &str) -> usize {
    if piece.contains(char::is_control) {
        0
    } else {
        usize::from(piece.cell_width())
    }
}

/// A piece too wide to be one, parted where it would grow past [`WIDEST`]:
/// any number of some marks (`ﾞ`) join the letter before them, and each
/// takes columns of its own.
///
/// What a character adds depends on those just before it (an emoji joined
/// to another adds nothing), so it's measured with [`NEAR`] of them, not
/// with all of its part: a bot can write a part of any length.
fn parted(piece: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut start, mut used) = (0, 0);
    for (at, c) in piece.char_indices() {
        let end = at + c.len_utf8();
        let before = piece[start..at].char_indices().rev().take(NEAR).last();
        let near = start + before.map_or(0, |(from, _)| from);
        let grown = (used + width(&piece[near..end])).saturating_sub(width(&piece[near..at]));
        if at > start && grown > WIDEST {
            parts.push(&piece[start..at]);
            (start, used) = (at, width(&piece[at..end]));
        } else {
            used = grown;
        }
    }
    parts.push(&piece[start..]);
    parts
}

/// `text` in exactly `columns` columns: cut with `…` where it's wider (the
/// spaces before it dropped), filled with spaces where it's narrower, so
/// what follows it lines up.
pub fn fitted(text: &str, columns: usize) -> String {
    let mut out = String::new();
    if wide(text) <= columns {
        out.push_str(text);
    } else if columns > 0 {
        let mut taken = 0;
        for (piece, width) in drawn(text) {
            if taken + width >= columns {
                break;
            }
            out.push_str(piece);
            taken += width;
        }
        out.truncate(out.trim_end().len());
        out.push('…');
    }
    let fill = columns.saturating_sub(wide(&out));
    out.push_str(&" ".repeat(fill));
    out
}

/// `text` in stretches at most `most` columns wide, spaces kept; an empty
/// text is one empty stretch.
pub fn cut(text: &str, most: usize) -> Vec<&str> {
    // Nearly every line fits.
    if wide(text) <= most {
        return vec![text];
    }
    let mut stretches = Vec::new();
    let (mut start, mut at, mut used) = (0, 0, 0);
    for (piece, width) in drawn(text) {
        if used + width > most && used > 0 {
            stretches.push(&text[start..at]);
            (start, used) = (at, 0);
        }
        at += piece.len();
        used += width;
    }
    stretches.push(&text[start..]);
    stretches
}

/// Lines for a terminal `most` columns wide, each going on `indent`
/// columns in.
///
/// A terminal would go on at its edge. Set in, what a bot wrote never
/// starts a line, so none of it passes for a line of Forge's. A tab is four
/// spaces: how far it goes depends on the terminal.
pub fn hung(lines: &str, most: usize, indent: usize) -> String {
    // A terminal too narrow for the indent gets one character a line.
    let rest = most.saturating_sub(indent).max(WIDEST);
    let mut out = String::with_capacity(lines.len());
    for (i, line) in lines.replace('\t', "    ").split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let first = cut(line, most).first().copied().unwrap_or_default();
        out.push_str(first);
        if first.len() == line.len() {
            continue;
        }
        for more in cut(&line[first.len()..], rest) {
            out.push('\n');
            out.extend(std::iter::repeat_n(' ', indent));
            out.push_str(more);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cut or filled, a text takes the columns asked for, counted as it's
    /// drawn: a wide letter that wouldn't fit isn't halved.
    #[test]
    fn a_fitted_text_takes_its_columns_exactly() {
        assert_eq!(fitted("ab", 4), "ab  ");
        assert_eq!(fitted("abcd", 4), "abcd");
        assert_eq!(fitted("abcde", 4), "abc…");
        assert_eq!(fitted("ab cd", 4), "ab… ");
        assert_eq!(fitted("日本語", 4), "日… ");
        assert_eq!(fitted("日本", 6), "日本  ");
        assert_eq!(fitted("abc", 0), "");
        // Spaces before the `…` go, however wide they are.
        assert_eq!(fitted("ab\u{a0}cdef", 4), "ab… ");
        assert_eq!(fitted("あ\u{3000}いうえお", 5), "あ…  ");
        let texts = [
            ("日本語です", 5),
            ("a⚠️b⚠️c", 4),
            ("", 3),
            ("ab\u{a0}cdef", 4),
            ("あ\u{3000}いうえお", 5),
            ("a\u{200b}\u{200b}bcdef", 3),
        ];
        for (text, columns) in texts {
            assert_eq!(wide(&fitted(text, columns)), columns, "{text}");
        }
    }

    /// Plain ASCII is counted without asking how it's drawn: what isn't
    /// drawn of it, a line's end of two characters too, takes no column
    /// either way.
    #[test]
    fn ascii_takes_the_columns_its_pieces_are_drawn_in() {
        let pieces = [
            "a", " ", "~", "\r", "\n", "\r\n", "\t", "\u{7f}", "\u{1b}", "\0",
        ];
        let mut state: u32 = 3;
        let mut next = |below: usize| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            usize::try_from(state >> 16).unwrap() % below
        };
        for _ in 0..5_000 {
            let text: String = (0..next(12)).map(|_| pieces[next(pieces.len())]).collect();
            let drawn: usize = drawn(&text).map(|(_, width)| width).sum();
            assert_eq!(wide(&text), drawn, "{text:?}");
        }
    }

    #[test]
    fn a_text_takes_the_columns_its_pieces_are_drawn_in() {
        for (text, takes) in [
            ("", 0),
            ("abc", 3),
            ("⚠️", 2),
            ("日本", 4),
            ("e\u{301}", 1),
            // Two letters, which a font may draw as one.
            ("\u{644}\u{627}", 2),
            ("a\u{1b}b\u{7}", 2),
        ] {
            assert_eq!(wide(text), takes, "{text:?}");
        }
        // However many marks join a letter, each takes the columns it's
        // drawn in, and they're told apart.
        for text in [
            format!("\"{}", "\u{FF9E}".repeat(120)),
            format!("⚠️{}", "\u{FF9F}".repeat(5)),
        ] {
            assert_eq!(wide(&text), usize::from(text.cell_width()), "{text}");
            assert!(drawn(&text).all(|(_, w)| w <= WIDEST));
            let back: String = drawn(&text).map(|(piece, _)| piece).collect();
            assert_eq!(back, text);
        }
    }

    /// Every message is measured again for each draw. These take a quarter of a
    /// second, and in time with the square of their length over two minutes, so
    /// the limit tells the two apart on a busy Mac too.
    #[test]
    fn a_letter_with_thousands_of_marks_is_measured_in_time_with_its_length() {
        let began = std::time::Instant::now();
        let sizes = |text: &str| -> Vec<(usize, usize)> {
            let size = |(part, width): (&str, usize)| (part.chars().count(), width);
            drawn(text).map(size).collect()
        };
        let own = "\u{FF9E}".repeat(3);
        let marks = format!("a{}{own}", "\u{301}".repeat(50_000));
        assert_eq!(sizes(&marks), [(50_001, 1), (1, 2), (1, 2), (1, 2)]);
        let joined = format!("👩{}{own}", "\u{200D}👩".repeat(25_000));
        assert_eq!(sizes(&joined), [(50_001, 2), (1, 2), (1, 2), (1, 2)]);
        // More columns than 16 bits count.
        let all_own = format!("a{}", "\u{FF9E}".repeat(32_768));
        assert_eq!(wide(&all_own), 65_537);
        let took = began.elapsed();
        assert!(took < std::time::Duration::from_secs(30), "{took:?}");
    }

    /// [`parted`] with each part measured from its start for each character:
    /// what it must give, in time with the square of the length.
    fn parted_from_the_start(piece: &str) -> Vec<&str> {
        let mut parts = Vec::new();
        let mut start = 0;
        for (at, c) in piece.char_indices() {
            if at > start && width(&piece[start..at + c.len_utf8()]) > WIDEST {
                parts.push(&piece[start..at]);
                start = at;
            }
        }
        parts.push(&piece[start..]);
        parts
    }

    /// Pieces of all that joins or changes what's before it, in runs
    /// shorter and longer than [`NEAR`].
    #[test]
    fn a_piece_is_parted_as_if_measured_from_its_start() {
        const JOINING: [&str; 32] = [
            "a",
            "1",
            "\u{301}",
            "\u{302}",
            "\u{3099}",
            "\u{FF9E}",
            "\u{FF9F}",
            "\u{FE0E}",
            "\u{FE0F}",
            "\u{200D}",
            "\u{200C}",
            "\u{20E3}",
            "⚠",
            "❤",
            "👩",
            "\u{200D}👩",
            "\u{200D}❤\u{FE0F}",
            "🏽",
            "🇳",
            "🇴",
            "🏴",
            "\u{E0067}",
            "\u{E007F}",
            "\u{600}",
            "\u{644}",
            "\u{627}",
            "क",
            "\u{94D}",
            "\u{94D}ष",
            "\u{1112}",
            "\u{1161}",
            "\u{E33}",
        ];
        // A fixed sequence of numbers that look random.
        let mut state: u32 = 1;
        let mut next = |below: usize| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            usize::try_from(state >> 16).unwrap() % below
        };
        let (mut wide_ones, mut long_ones) = (0, 0);
        for _ in 0..20_000 {
            let mut text = String::new();
            for _ in 0..=next(10) {
                let times = if next(4) == 0 { next(3 * NEAR) } else { 1 };
                text.push_str(&JOINING[next(JOINING.len())].repeat(times));
            }
            text.push_str(&"\u{FF9E}".repeat(next(4)));
            for piece in text.graphemes(true).filter(|piece| width(piece) > WIDEST) {
                let parts = parted(piece);
                assert_eq!(parts, parted_from_the_start(piece), "{piece:?}");
                assert!(parts.iter().all(|part| width(part) <= WIDEST), "{piece:?}");
                wide_ones += 1;
                long_ones += usize::from(parts.iter().any(|p| p.chars().count() > 2 * NEAR));
            }
        }
        assert!(
            wide_ones > 1_000 && long_ones > 100,
            "{wide_ones}, {long_ones}"
        );
    }

    #[test]
    fn a_text_is_cut_into_stretches_with_nothing_lost() {
        assert_eq!(cut("", 4), [""]);
        assert_eq!(cut("", 3), [""]);
        assert_eq!(cut("abcd", 4), ["abcd"]);
        assert_eq!(cut("abcde", 4), ["abcd", "e"]);
        assert_eq!(cut("ab  cdefg", 4), ["ab  ", "cdef", "g"]);
        assert_eq!(cut("  a  b", 3), ["  a", "  b"]);
        assert_eq!(cut("日本語", 3), ["日", "本", "語"]);
        assert_eq!(cut("日本語", 4), ["日本", "語"]);
    }

    #[test]
    fn a_long_line_goes_on_set_in_and_never_at_the_edge() {
        assert_eq!(hung("short\n\nlines", 10, 4), "short\n\nlines");
        assert_eq!(hung("ab cdefghijkl\nm", 6, 2), "ab cde\n  fghi\n  jkl\nm");
        let blanks = format!("  says:    ok{}   9  pending", " ".repeat(60));
        let shown = hung(&blanks, 40, 11);
        for line in shown.lines().skip(1) {
            assert!(line.starts_with(&" ".repeat(11)), "{line:?}");
            assert!(wide(line) <= 40, "{line:?}");
        }
        assert_eq!(hung("abcdef", 1, 11).lines().count(), 4, "still all there");
        assert_eq!(
            hung("a\t\tbc", 8, 2),
            "a       \n   bc",
            "a tab takes columns"
        );
    }
}
