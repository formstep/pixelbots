//! Which list items a line goes on from, which says how far in a quote or a
//! table may stand. How items are drawn isn't this module's.

use super::{Marks, SET_IN, after_lists, indentation, marker};

/// The list items a following quote can be set in under, as the drawing
/// keeps them: each item's indentation and its hanging column. Each is set
/// in further than the one before it.
#[derive(Default)]
pub(super) struct Lists(Vec<(usize, usize)>);

impl Lists {
    /// The hanging column of the innermost item set in by less than
    /// `indent`. A message can leave thousands of items open and ask this
    /// for each of its lines, so they aren't walked.
    fn parent(&self, indent: usize) -> Option<usize> {
        let within = self.0.partition_point(|(at, _)| *at < indent);
        self.0[..within].last().map(|(_, hang)| *hang)
    }

    /// Where the line stands, including the item it goes on from.
    pub(super) fn column(&self, line: &str) -> usize {
        let indent = indentation(line).1;
        let hang = self.parent(indent);
        hang.filter(|hang| indent < hang + SET_IN).unwrap_or(indent)
    }

    pub(super) fn limit(&self, line: &str) -> usize {
        let indent = indentation(line).1;
        self.parent(indent).map_or(SET_IN, |hang| hang + SET_IN)
    }

    pub(super) fn place(&mut self, indent: usize) {
        while self.0.last().is_some_and(|(at, _)| *at >= indent) {
            self.0.pop();
        }
    }

    pub(super) fn line(&mut self, line: &str) {
        let (bytes, mut indent) = indentation(line);
        let mut words = &line[bytes..];
        if words.is_empty() {
            return;
        }
        self.place(indent);
        let fenced = Marks::opening(after_lists(words)).is_some();
        while let Some(end) = marker(words) {
            let rest = &words[end..];
            if rest.trim().is_empty() {
                break;
            }
            let spaces = rest.len() - rest.trim_start_matches(' ').len();
            let task = &rest[spaces..];
            let boxed = ["[ ] ", "[x] ", "[X] "]
                .iter()
                .any(|mark| task.starts_with(mark))
                && !task[3..].trim().is_empty();
            let from = if boxed { end + spaces + 3 } else { end };
            let (blanks, columns) = if fenced {
                indentation(&words[from..])
            } else {
                let spaces = words[from..].len() - words[from..].trim_start_matches(' ').len();
                (spaces, spaces)
            };
            let hang = indent + from + columns;
            self.0.push((indent, hang));
            if !fenced {
                break;
            }
            words = &words[from + blanks..];
            indent = hang;
        }
    }
}

/// Lists within consecutive lines of the same quote, independent of its
/// outer list. Changing depth or placement ends that inner list scope.
#[derive(Default)]
pub(super) struct Quoted {
    place: Option<(usize, usize)>,
    lists: Lists,
}

impl Quoted {
    pub(super) fn at(&mut self, levels: usize, column: usize) -> Option<&mut Lists> {
        let place = (levels > 0).then_some((levels, column));
        if self.place != place {
            self.place = place;
            self.lists = Lists::default();
        }
        place.map(|_| &mut self.lists)
    }
}
