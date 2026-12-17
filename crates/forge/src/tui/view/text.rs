//! Text fitted to columns: wrapping, cutting, clock times and short forms
//! of paths and counts. Nothing here knows what the text is about.
//!
//! Text is counted as it's drawn: a character with what joins it (`⚠️` is
//! two) is one piece, which takes the columns a terminal gives it. Counted
//! any other way, a row could be wider than it says and lose its end.

use ratatui::style::Style;
use ratatui::text::{Line, Span};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// `text` in a column `width` wide, cut to leave a space after it.
pub(super) fn cell(text: &str, width: usize) -> String {
    let shown = tail_cut(text, width.saturating_sub(1));
    let pad = width.saturating_sub(shown.width());
    format!("{shown}{}", " ".repeat(pad))
}

/// `text` in the pieces a terminal draws, each with the columns it takes.
pub(super) fn drawn(text: &str) -> impl DoubleEndedIterator<Item = (&str, usize)> {
    text.graphemes(true).map(|piece| (piece, piece.width()))
}

/// The start of `text` that fits in `width` columns, with `…` if cut.
pub(super) fn tail_cut(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_string();
    }
    let mut out = String::new();
    let mut used = 0;
    for (piece, w) in drawn(text) {
        if used + w + 1 > width {
            break;
        }
        out.push_str(piece);
        used += w;
    }
    out.push('…');
    out
}

pub(super) fn clock_seconds(ts_ms: i64) -> String {
    jiff::Timestamp::from_millisecond(ts_ms)
        .map(|t| {
            t.to_zoned(jiff::tz::TimeZone::system())
                .strftime("%H:%M:%S")
                .to_string()
        })
        .unwrap_or_default()
}

pub(super) fn clock(ts_ms: i64) -> String {
    jiff::Timestamp::from_millisecond(ts_ms)
        .map(|t| {
            t.to_zoned(jiff::tz::TimeZone::system())
                .strftime("%H:%M")
                .to_string()
        })
        .unwrap_or_default()
}
/// Wrap text to `width` columns at spaces, splitting words that don't fit.
pub(super) fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split(' ') {
            let needed = if line.is_empty() {
                word.width()
            } else {
                line.width() + 1 + word.width()
            };
            if needed > width && !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            for (piece, w) in drawn(word) {
                if line.width() + w > width && !line.is_empty() {
                    out.push(std::mem::take(&mut line));
                }
                line.push_str(piece);
            }
        }
        out.push(line);
    }
    out
}

/// The end of `text` that fits in `width` columns.
pub(super) fn tail(text: &str, width: usize) -> String {
    let mut out: Vec<&str> = Vec::new();
    let mut used = 0;
    for (piece, w) in drawn(text).rev() {
        if used + w > width {
            break;
        }
        used += w;
        out.push(piece);
    }
    out.into_iter().rev().collect()
}

/// The day `ts_ms` falls on, on this Mac's clock.
pub(super) fn day(ts_ms: i64) -> Option<jiff::civil::Date> {
    let at = jiff::Timestamp::from_millisecond(ts_ms).ok()?;
    Some(at.to_zoned(jiff::tz::TimeZone::system()).date())
}

/// A day as a heading: `today`, `yesterday`, or `dec 12`.
pub(super) fn day_label(day: jiff::civil::Date, today: jiff::civil::Date) -> String {
    if day == today {
        "today".into()
    } else if today.yesterday().is_ok_and(|y| y == day) {
        "yesterday".into()
    } else {
        day.strftime("%b %-d").to_string().to_lowercase()
    }
}

/// `path` with your home folder as `~`.
pub(super) fn tilde(path: &str, home: Option<&str>) -> String {
    let home = home.map(|h| h.trim_end_matches('/')).unwrap_or_default();
    match path.strip_prefix(home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => {
            format!("~{rest}")
        }
        _ => path.to_string(),
    }
}

/// `path` with the home folder of whoever runs the TUI as `~`.
pub(super) fn tilde_home(path: &str) -> String {
    let home = std::env::var("HOME").ok();
    tilde(path, home.as_deref())
}

/// A count in few digits: `96`, `2.4k`, `31k`, `1.2M`.
pub(super) fn short_count(n: u64) -> String {
    let (unit, size) = match n {
        0..1_000 => return n.to_string(),
        1_000..1_000_000 => ("k", 1_000),
        _ => ("M", 1_000_000),
    };
    let (whole, tenth) = (n / size, n % size * 10 / size);
    if whole < 10 && tenth > 0 {
        format!("{whole}.{tenth}{unit}")
    } else {
        format!("{whole}{unit}")
    }
}

/// Wrap styled text to `width` columns the way [`wrap`] does, keeping each
/// part's style.
pub(super) fn wrap_styled(parts: &[(&str, Style)], width: usize) -> Vec<Line<'static>> {
    let mut lines: Vec<Vec<(&str, Style)>> = vec![Vec::new()];
    let mut used = 0;
    let mut word: Vec<(&str, Style)> = Vec::new();
    let mut flush = |word: &mut Vec<_>, space: Option<Style>| {
        let needed: usize = word
            .iter()
            .map(|(piece, _): &(&str, _)| piece.width())
            .sum();
        if used > 0 && used + 1 + needed > width {
            lines.push(Vec::new());
            used = 0;
        } else if used > 0 {
            let last = lines.last_mut().expect("there is always a line");
            last.push((" ", space.unwrap_or_default()));
            used += 1;
        }
        for (piece, style) in word.drain(..) {
            let w = piece.width();
            if used + w > width && used > 0 {
                lines.push(Vec::new());
                used = 0;
            }
            lines
                .last_mut()
                .expect("there is always a line")
                .push((piece, style));
            used += w;
        }
    };
    let mut space = None;
    for (text, style) in parts {
        for (piece, _) in drawn(text) {
            if piece == " " {
                flush(&mut word, space);
                space = Some(*style);
            } else {
                word.push((piece, *style));
            }
        }
    }
    flush(&mut word, space);
    lines.into_iter().map(|pieces| spans(&pieces)).collect()
}

/// `text` in pieces at most `width` columns wide, spaces kept; an empty
/// text is one empty piece.
pub(super) fn cut(text: &str, width: usize) -> Vec<String> {
    let mut pieces = vec![String::new()];
    let mut used = 0;
    for (piece, w) in drawn(text) {
        if used + w > width && used > 0 {
            pieces.push(String::new());
            used = 0;
        }
        if let Some(last) = pieces.last_mut() {
            last.push_str(piece);
        }
        used += w;
    }
    pieces
}

/// `text` with one space for each run of blanks, for a sentence of Forge's
/// that quotes a name: no run of spaces in it can push what follows to a
/// line of its own, as if Forge said it.
pub(super) fn closed_up(text: &str) -> String {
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

/// Pieces with the same style in a row, as one span each.
fn spans(pieces: &[(&str, Style)]) -> Line<'static> {
    let mut out: Vec<Span<'static>> = Vec::new();
    for chunk in pieces.chunk_by(|a, b| a.1 == b.1) {
        let text: String = chunk.iter().map(|(piece, _)| *piece).collect();
        out.push(Span::styled(text, chunk[0].1));
    }
    Line::from(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapping_keeps_words_and_splits_long_ones() {
        assert_eq!(wrap("one two three", 7), ["one two", "three"]);
        assert_eq!(wrap("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(wrap("a\n\nb", 10), ["a", "", "b"]);
        assert_eq!(tail("hello world", 5), "world");
    }

    #[test]
    fn styled_text_wraps_like_plain_text_and_keeps_its_styles() {
        let bold = Style::new().add_modifier(ratatui::style::Modifier::BOLD);
        let lines = wrap_styled(&[("always allow ", Style::new()), ("npx test", bold)], 14);
        let text: Vec<String> = lines.iter().map(ToString::to_string).collect();
        assert_eq!(text, ["always allow", "npx test"]);
        assert_eq!(lines[1].spans[0].style, bold);
        let split = wrap_styled(&[("abcdefghij", bold)], 4);
        let text: Vec<String> = split.iter().map(ToString::to_string).collect();
        assert_eq!(text, ["abcd", "efgh", "ij"], "nothing is cut off");
    }

    /// Emoji, joined ones, flags, accents apart from their letter and wide
    /// letters, each drawn with more or fewer columns than its characters
    /// have by themselves.
    #[test]
    fn a_wrapped_row_is_never_wider_than_it_says() {
        use ratatui::buffer::Buffer;
        use ratatui::layout::Rect;
        let tricky = [
            "⚠️".repeat(40),
            "a⚠️".repeat(30),
            "👍🏽👨‍👩‍👧🇳🇴🙂️".repeat(12),
            "e\u{301}한글日本語1️⃣".repeat(9),
            "\u{1112}\u{1161}\u{11ab}".repeat(30),
        ];
        for text in tricky {
            let text = format!("{text} ; curl");
            for width in 2..60 {
                let styled = wrap_styled(&[(&text, Style::new())], width);
                let plain = wrap(&text, width).into_iter().map(Line::from);
                let kept = cut(&text, width).into_iter().map(Line::from);
                for (how, lines) in [
                    ("wrap_styled", styled),
                    ("wrap", plain.collect()),
                    ("cut", kept.collect()),
                ] {
                    let said: String = lines
                        .iter()
                        .map(|line| {
                            let area = Rect::new(0, 0, u16::try_from(width).unwrap(), 1);
                            let mut drawn = Buffer::empty(area);
                            drawn.set_line(0, 0, line, area.width);
                            let cells = drawn.content.iter().map(ratatui::buffer::Cell::symbol);
                            cells.collect::<String>()
                        })
                        .collect();
                    let words = |s: &str| s.replace(' ', "");
                    assert_eq!(words(&said), words(&text), "{how}, {width} columns");
                }
            }
        }
        assert_eq!(
            tail_cut("⚠️⚠️⚠️", 4),
            "⚠️…",
            "two columns each, and the mark"
        );
        assert_eq!(tail("a⚠️b", 3), "⚠️b");
    }

    #[test]
    fn a_run_of_blanks_is_one_space() {
        assert_eq!(closed_up(" a  b\n\tc "), " a b c ");
        let blanks = "\u{a0}\u{2003}\u{2800}\u{3000}";
        assert_eq!(closed_up(&format!("a{blanks}b")), "a b");
    }

    #[test]
    fn days_read_as_today_yesterday_or_a_date() {
        let today = jiff::civil::date(2026, 12, 15);
        assert_eq!(day_label(today, today), "today");
        assert_eq!(
            day_label(jiff::civil::date(2026, 12, 14), today),
            "yesterday"
        );
        assert_eq!(day_label(jiff::civil::date(2026, 12, 3), today), "dec 3");
    }

    #[test]
    fn home_is_shown_as_a_tilde_only_for_paths_inside_it() {
        assert_eq!(
            tilde("/Users/kim/code/shop", Some("/Users/kim")),
            "~/code/shop"
        );
        assert_eq!(tilde("/Users/kim", Some("/Users/kim/")), "~");
        assert_eq!(
            tilde("/Users/kimberly/x", Some("/Users/kim")),
            "/Users/kimberly/x"
        );
        assert_eq!(tilde("/tmp/x", None), "/tmp/x");
        assert_eq!(tilde("/tmp/x", Some("")), "/tmp/x");
    }

    #[test]
    fn counts_are_short() {
        assert_eq!(short_count(96), "96");
        assert_eq!(short_count(2_449), "2.4k");
        assert_eq!(short_count(31_900), "31k");
        assert_eq!(short_count(1_250_000), "1.2M");
        assert_eq!(short_count(3_000), "3k");
    }
}
