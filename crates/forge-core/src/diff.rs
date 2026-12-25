//! What changes from one text to another, as an ask shows it.

use crate::redact::{MARK, Redactor};
use crate::text::{Lines, marked};
use serde::{Deserialize, Serialize};
use similar::{ChangeTag, DiffTag, TextDiff};
use std::time::Duration;

/// The most lines of a diff an ask shows; the rest are counted.
const SHOWN_LINES: usize = 300;
/// The most it shows of them, in bytes.
const SHOWN_BYTES: usize = 64 * 1024;
/// Unchanged lines shown around each change.
const AROUND: usize = 3;
/// The longest a diff looks for the shortest way from one text to another.
const DIFF_TIME: Duration = Duration::from_millis(500);

/// Stands after a last line without an end, where the other text's has one.
const NO_LINE_END: &str = "⟨no line end⟩";

/// What changes from one text to another.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    /// How many lines are new, and how many of the old go.
    pub added: u32,
    pub removed: u32,
    /// The changed lines with [`AROUND`] unchanged ones around each, and a
    /// `gap` for those left out. Of a long change, the start.
    pub lines: Vec<DiffLine>,
}

/// One line of a diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiffLine {
    pub kind: DiffKind,
    /// Its number in the new text (`kept`, `added`) or the old (`removed`);
    /// for a `gap`, how many unchanged lines it stands for.
    pub line: u32,
    pub text: String,
}

str_enum!(
    DiffKind {
        Kept => "kept",
        Added => "added",
        Removed => "removed",
        Gap => "gap",
    }
);

impl Change {
    /// What changes from `old` to `new`, without `secrets` and with a mark
    /// for what you wouldn't see in a line. A line whose secret alone
    /// changes is still a changed line. Only `\n` ends one: to a shell and
    /// most else, what follows another `\r` goes on with the line, so a
    /// `\r` is marked.
    pub fn between(old: &str, new: &str, secrets: &Redactor) -> Self {
        // Past the time, the diff is a correct one but maybe not the
        // shortest.
        let (old_lines, new_lines) = (lines(old), lines(new));
        let changes = TextDiff::configure()
            .timeout(DIFF_TIME)
            .diff_slices(&old_lines, &new_lines);
        // Redacted whole, since a key has several lines, and no line end is
        // lost: each line has the same place in both.
        let (old_shown, new_shown) = (secrets.redact(old), secrets.redact(new));
        let shown = [lines(&old_shown), lines(&new_shown)];
        // Whether the last line ends is a change you'd not see else.
        let end_changes =
            !old.is_empty() && !new.is_empty() && old.ends_with('\n') != new.ends_with('\n');
        let mut change = Self::default();
        let (mut bytes, mut full, mut next_old) = (0, false, 0);
        for group in changes.grouped_ops(AROUND) {
            let Some(first) = group.first() else { continue };
            let skipped = first.old_range().start.saturating_sub(next_old);
            if skipped > 0 && !full {
                change.lines.push(gap(skipped));
            }
            for op in &group {
                for one in changes.iter_changes(op) {
                    let (kind, of, at) = match one.tag() {
                        ChangeTag::Equal => (DiffKind::Kept, 1, one.new_index()),
                        ChangeTag::Insert => (DiffKind::Added, 1, one.new_index()),
                        ChangeTag::Delete => (DiffKind::Removed, 0, one.old_index()),
                    };
                    let at = at.unwrap_or_default();
                    let text = shown[of].get(at).copied().unwrap_or(MARK);
                    bytes += text.len();
                    full |= change.lines.len() >= SHOWN_LINES || bytes > SHOWN_BYTES;
                    change.added += u32::from(kind == DiffKind::Added);
                    change.removed += u32::from(kind == DiffKind::Removed);
                    if !full {
                        let (text, end) = match text.strip_suffix('\n') {
                            Some(text) => (text, ""),
                            None if end_changes => (text, NO_LINE_END),
                            None => (text, ""),
                        };
                        change.lines.push(DiffLine {
                            kind,
                            line: count(at + 1),
                            text: format!("{}{end}", marked(text, Lines::Many)),
                        });
                    }
                }
                next_old = op.old_range().end;
            }
        }
        let left = shown[0].len().saturating_sub(next_old);
        if left > 0 && !change.lines.is_empty() && !full {
            change.lines.push(gap(left));
        }
        change
    }

    /// How many changed lines [`Self::lines`] leaves out.
    pub fn more(&self) -> u32 {
        let changed = |l: &&DiffLine| matches!(l.kind, DiffKind::Added | DiffKind::Removed);
        (self.added + self.removed).saturating_sub(count(self.lines.iter().filter(changed).count()))
    }
}

/// How much a branch changed since it began.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilesChanged {
    pub files: u32,
    /// Lines put in, and lines taken out.
    pub added: u64,
    pub removed: u64,
}

/// How many lines a change of a file puts in, and how many it takes out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LineCount {
    pub added: u32,
    pub removed: u32,
}

impl LineCount {
    /// What changes from `old` to `new`, as [`Change::between`] counts it;
    /// `None` if either isn't text, as a picture has no lines.
    pub fn between(old: &[u8], new: &[u8]) -> Option<Self> {
        let text = |bytes| std::str::from_utf8(bytes).ok();
        let (old, new) = (lines(text(old)?), lines(text(new)?));
        let diff = TextDiff::configure()
            .timeout(DIFF_TIME)
            .diff_slices(&old, &new);
        let changes = diff.ops().iter().filter(|op| op.tag() != DiffTag::Equal);
        Some(changes.fold(Self::default(), |all, op| {
            all.plus(Self {
                added: count(op.new_range().len()),
                removed: count(op.old_range().len()),
            })
        }))
    }

    /// This and what `more` changes after it.
    #[must_use]
    pub fn plus(self, more: Self) -> Self {
        Self {
            added: self.added.saturating_add(more.added),
            removed: self.removed.saturating_add(more.removed),
        }
    }
}

/// The lines of `text`, each with its end.
fn lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

fn gap(lines: usize) -> DiffLine {
    DiffLine {
        kind: DiffKind::Gap,
        line: count(lines),
        text: String::new(),
    }
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(old: &str, new: &str) -> Change {
        Change::between(old, new, &Redactor::default())
    }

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
        let shown = change(&old, &new);
        assert_eq!(
            kinds(&shown.lines),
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
        assert_eq!((shown.added, shown.removed, shown.more()), (2, 1, 0));
        let all_new = change("", "a\nb\n");
        assert_eq!(kinds(&all_new.lines), [(Added, 1, "a"), (Added, 2, "b")]);
        let emptied = change("a\n", "");
        assert_eq!(kinds(&emptied.lines), [(Removed, 1, "a")]);
        assert_eq!(change("same\n", "same\n"), Change::default());
    }

    #[test]
    fn the_lines_in_and_out_are_counted_as_a_diff_counts_them() {
        let all = "a\nb\nc\nd\n";
        for (old, new) in [
            (all, "a\nB\nc\nd\ne\n"),
            ("", all),
            (all, ""),
            ("a", "a\n"),
            (all, all),
        ] {
            let counted = LineCount::between(old.as_bytes(), new.as_bytes()).expect("text");
            let shown = change(old, new);
            assert_eq!(
                (counted.added, counted.removed),
                (shown.added, shown.removed),
                "{old:?} to {new:?}"
            );
        }
        assert_eq!(LineCount::between(b"", b"\x89PNG"), None);
        assert_eq!(LineCount::between(b"\x89PNG", b"a\n"), None);
    }

    #[test]
    fn a_diff_shows_what_its_lines_hide() {
        let shown = change("a\u{202e}b\n", "\tkept\u{1b}[8mhidden\r\n");
        assert_eq!(
            kinds(&shown.lines),
            [
                (DiffKind::Removed, 1, "a⟨U+202E⟩b"),
                (DiffKind::Added, 1, "\tkept␛[8mhidden␍"),
            ]
        );
    }

    /// A `\r` alone ends no line: what's after it would read as a line of
    /// its own, when a shell takes it for more of a comment.
    #[test]
    fn a_diff_shows_each_line_end_that_changes() {
        use DiffKind::{Added, Kept, Removed};
        let shown = change("a\nb\nc\n", "# a\rb\nb\r\nc\n");
        assert_eq!(
            kinds(&shown.lines),
            [
                (Removed, 1, "a"),
                (Removed, 2, "b"),
                (Added, 1, "# a␍b"),
                (Added, 2, "b␍"),
                (Kept, 3, "c"),
            ]
        );
        for (old, new, shown) in [
            ("a", "a\n", ["a⟨no line end⟩", "a"]),
            ("a\n", "a", ["a", "a⟨no line end⟩"]),
            ("a", "b", ["a", "b"]),
        ] {
            let lines = change(old, new).lines;
            let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
            assert_eq!(texts, shown, "{old:?} to {new:?}");
        }
        assert_eq!(kinds(&change("", "a").lines), [(Added, 1, "a")]);
    }

    #[test]
    fn a_long_diff_is_cut_and_says_how_many_changes_it_left_out() {
        let new = (0..SHOWN_LINES + 40)
            .map(|n| format!("{n}\n"))
            .collect::<Vec<_>>()
            .concat();
        let shown = change("", &new);
        assert_eq!(shown.lines.len(), SHOWN_LINES);
        assert_eq!((shown.added, shown.more()), (340, 40));
        // Nor is a line shown in part: one too long is counted.
        let wide = format!("a\n{}\nb\n", "x".repeat(SHOWN_BYTES));
        let shown = change("", &wide);
        assert_eq!(kinds(&shown.lines), [(DiffKind::Added, 1, "a")]);
        assert_eq!(shown.more(), 2);
    }

    /// A secret is never shown, and a line where only the secret changes is
    /// a changed line: else the ask would say less than your OK covers.
    #[test]
    fn a_changed_secret_is_a_changed_line_with_neither_value() {
        use DiffKind::{Added, Kept, Removed};
        let secrets = Redactor::new(["first-value".to_string(), "other-value".to_string()]);
        let of = |old: &str, new: &str| Change::between(old, new, &secrets).lines;
        assert_eq!(
            kinds(&of("a\nkey = first-value\n", "a\nkey = other-value\nb\n")),
            [
                (Kept, 1, "a"),
                (Removed, 2, "key = [redacted]"),
                (Added, 2, "key = [redacted]"),
                (Added, 3, "b"),
            ]
        );
        // A key's lines are known by the line it begins with.
        let key = |line: &str| {
            format!("-----BEGIN PRIVATE KEY-----\n{line}\n-----END PRIVATE KEY-----\nafter\n")
        };
        assert_eq!(
            kinds(&of(&key("MIIEow1"), &key("MIIEow2"))),
            [
                (Kept, 1, "[redacted]"),
                (Removed, 2, "[redacted]"),
                (Added, 2, "[redacted]"),
                (Kept, 3, "[redacted]"),
                (Kept, 4, "after"),
            ]
        );
    }
}
