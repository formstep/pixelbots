//! What an ask says changes in a file, from one text to another.

use forge_core::text::{Lines, marked};
use forge_proto::{DiffKind, DiffLine};
use similar::{ChangeTag, TextDiff};
use std::time::Duration;

/// The most lines of a diff an ask shows; the rest are counted.
const SHOWN_LINES: usize = 300;
/// Unchanged lines shown around each change.
const AROUND: usize = 3;
/// The longest a diff looks for the shortest way from one text to another.
const DIFF_TIME: Duration = Duration::from_millis(500);

/// The lines that change from `old` to `new`, with [`AROUND`] unchanged
/// ones around each change and a `gap` for those left out; at most
/// [`SHOWN_LINES`], and the number of changed lines past them. What you
/// wouldn't see in a line is marked.
pub(super) fn diff(old: &str, new: &str) -> (Vec<DiffLine>, u32) {
    // Past it, the diff is a correct one but maybe not the shortest.
    let changes = TextDiff::configure()
        .timeout(DIFF_TIME)
        .diff_lines(old, new);
    let mut shown = Vec::new();
    let (mut more, mut next_old) = (0u32, 0usize);
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    for group in changes.grouped_ops(AROUND) {
        let Some(first) = group.first() else { continue };
        let skipped = first.old_range().start.saturating_sub(next_old);
        if skipped > 0 && shown.len() < SHOWN_LINES {
            shown.push(gap(skipped));
        }
        for op in &group {
            for change in changes.iter_changes(op) {
                let (kind, line) = match change.tag() {
                    ChangeTag::Equal => (DiffKind::Kept, change.new_index()),
                    ChangeTag::Insert => (DiffKind::Added, change.new_index()),
                    ChangeTag::Delete => (DiffKind::Removed, change.old_index()),
                };
                if shown.len() >= SHOWN_LINES {
                    more += u32::from(kind != DiffKind::Kept);
                    continue;
                }
                let text = change.value().trim_end_matches(['\n', '\r']);
                shown.push(DiffLine {
                    kind,
                    line: count(line.unwrap_or_default() + 1),
                    text: marked(text, Lines::Many).into_owned(),
                });
            }
            next_old = op.old_range().end;
        }
    }
    let left = old.lines().count().saturating_sub(next_old);
    if left > 0 && !shown.is_empty() && shown.len() < SHOWN_LINES {
        shown.push(gap(left));
    }
    (shown, more)
}

fn gap(lines: usize) -> DiffLine {
    DiffLine {
        kind: DiffKind::Gap,
        line: u32::try_from(lines).unwrap_or(u32::MAX),
        text: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(lines: &[DiffLine]) -> Vec<(DiffKind, u32, &str)> {
        lines
            .iter()
            .map(|l| (l.kind, l.line, l.text.as_str()))
            .collect()
    }

    #[test]
    fn a_diff_shows_the_changes_with_three_lines_around_and_gaps_for_the_rest() {
        use DiffKind::{Added, Gap, Kept, Removed};
        let old = (1..=20)
            .map(|n| format!("line {n}\n"))
            .collect::<Vec<_>>()
            .concat();
        let new = old.replace("line 10\n", "line ten\nline 10b\n");
        let (shown, more) = diff(&old, &new);
        assert_eq!(
            kinds(&shown),
            [
                (Gap, 6, ""),
                (Kept, 7, "line 7"),
                (Kept, 8, "line 8"),
                (Kept, 9, "line 9"),
                (Removed, 10, "line 10"),
                (Added, 10, "line ten"),
                (Added, 11, "line 10b"),
                (Kept, 12, "line 11"),
                (Kept, 13, "line 12"),
                (Kept, 14, "line 13"),
                (Gap, 7, ""),
            ]
        );
        assert_eq!(more, 0);
        let (all_new, _) = diff("", "a\nb\n");
        assert_eq!(kinds(&all_new), [(Added, 1, "a"), (Added, 2, "b")]);
        assert_eq!(diff("same\n", "same\n"), (Vec::new(), 0));
    }

    #[test]
    fn a_diff_shows_what_its_lines_hide() {
        let (shown, _) = diff("a\u{202e}b\n", "\tkept\u{1b}[8mhidden\r\n");
        assert_eq!(
            kinds(&shown),
            [
                (DiffKind::Removed, 1, "a⟨U+202E⟩b"),
                (DiffKind::Added, 1, "\tkept␛[8mhidden"),
            ]
        );
    }

    #[test]
    fn a_long_diff_is_cut_and_says_how_many_changes_it_left_out() {
        let new = (0..SHOWN_LINES + 40)
            .map(|n| format!("{n}\n"))
            .collect::<Vec<_>>()
            .concat();
        let (shown, more) = diff("", &new);
        assert_eq!(shown.len(), SHOWN_LINES);
        assert_eq!(more, 40);
    }
}
