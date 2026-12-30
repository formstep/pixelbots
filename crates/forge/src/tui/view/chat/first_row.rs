//! A notice that names a command by its first row: a chained command takes
//! five, and once it's answered what became of it matters more. What Forge
//! says around it stays, your words among that.

use crate::tui::view::text::{tail_cut, wrap};
use forge::columns::wide;

/// How forged writes a line break of a command in a notice's one line.
const LINE_BREAK: char = '␊';

/// The columns a command needs on the row it begins on; with fewer it has
/// the next one too.
const LEAST: usize = 12;

/// `line` with the command it names cut at the end of the row it begins on,
/// in rows `width` wide, if the line has fewer rows for it, and always at its
/// own first line break. A line that names none is as it was, and so is what
/// stands in quotes: that's somebody's words.
pub(super) fn by_first_row(line: &str, width: usize) -> String {
    let Some((before, rest)) = line.split_once('`') else {
        return line.to_string();
    };
    let Some((command, after)) = rest.split_once('`').filter(|_| !before.contains('"')) else {
        return line.to_string();
    };
    let command = command.trim_start_matches(LINE_BREAK);
    let first = match command.split_once(LINE_BREAK) {
        Some((first, _)) => format!("{first}…"),
        None => command.to_string(),
    };
    // What closes it, a comma too, stays on its row.
    let closes = after.split(' ').next().unwrap_or_default();
    let row = width.saturating_sub("``".len() + wide(closes));
    let left = row.saturating_sub(wide(before));
    let shown = tail_cut(&first, if left < LEAST { row } else { left });
    let [cut, whole] = [shown, first].map(|command| format!("{before}`{command}`{after}"));
    if wrap(&cut, width).len() < wrap(&whole, width).len() {
        cut
    } else {
        whole
    }
}

#[cfg(test)]
mod tests {
    use super::by_first_row;
    use crate::tui::view::text::wrap;

    const NO: &str = "forge 01:30 · you denied `cargo fmt --all && cargo test -p forged --lib && \
                      git push`, and developer is told why: \"say `what` you tried\"";

    #[test]
    fn a_command_is_cut_at_the_end_of_its_row_and_your_words_never_are() {
        let rows = wrap(&by_first_row(NO, 67), 67);
        assert_eq!(
            rows,
            [
                "forge 01:30 · you denied `cargo fmt --all && cargo test -p forge…`,",
                "and developer is told why: \"say `what` you tried\"",
            ]
        );
        assert_eq!(by_first_row(NO, 200), NO, "it fits its row");
        for width in 20..200 {
            let cut = by_first_row(NO, width);
            assert!(cut.starts_with("forge 01:30 · you denied `cargo fmt"));
            assert!(
                cut.ends_with("`, and developer is told why: \"say `what` you tried\""),
                "{cut}"
            );
            let rows = wrap(&cut, width);
            if cut != NO {
                assert!(rows.len() < wrap(NO, width).len(), "{width}: {cut}");
            }
            if cut != NO && width > 40 {
                assert!(rows[0].contains("`,"), "{width}: {}", rows[0]);
            }
        }
    }

    /// Four letters less would be in as many rows.
    #[test]
    fn a_command_is_whole_where_a_cut_saves_no_row() {
        let edited = "forge 01:00 · you allowed `cargo test -p export` (as you edited it) once";
        assert_eq!(by_first_row(edited, 49), edited);
        assert_eq!(
            wrap(edited, 49),
            [
                "forge 01:00 · you allowed `cargo test -p export`",
                "(as you edited it) once",
            ]
        );
        assert_eq!(by_first_row(edited, 46), edited);
        assert_eq!(
            wrap(edited, 46),
            [
                "forge 01:00 · you allowed `cargo test -p",
                "export` (as you edited it) once",
            ]
        );
        let lines = edited.replace("export`", "export␊ls`");
        let first = edited.replace("export`", "export…`");
        assert_eq!(by_first_row(&lines, 46), first, "its line break cuts it");
    }

    #[test]
    fn a_command_with_too_little_room_has_the_next_row_too() {
        let asks = "forge 01:30 · ios-developer asks to run `cargo fmt --all && cargo test -p \
                    forged --lib && git push`";
        assert_eq!(
            wrap(&by_first_row(asks, 46), 46),
            [
                "forge 01:30 · ios-developer asks to run `cargo",
                "fmt --all && cargo test -p forged --l…`",
            ]
        );
    }

    #[test]
    fn only_a_command_is_cut_and_at_its_own_line_break_too() {
        for (line, cut) in [
            (
                "you denied `cat <<E␊a␊E` once",
                "you denied `cat <<E…` once",
            ),
            ("asks to run `␊ls␊pwd`", "asks to run `ls…`"),
            (
                "you denied the card \"a `b␊c`\"",
                "you denied the card \"a `b␊c`\"",
            ),
            ("the comment on card #7", "the comment on card #7"),
            ("it ends `in the middle␊", "it ends `in the middle␊"),
        ] {
            assert_eq!(by_first_row(line, 80), cut);
        }
    }
}
