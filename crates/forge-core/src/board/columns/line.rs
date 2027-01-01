//! A board's columns on one line, as `pixelbots project change --columns` takes
//! them (spec §4.4): `Found=backlog,Draft it=ready,Declined=done:closed`.
//!
//! Each is its name, what it acts as, and its id where its name gives
//! another. A `,`, `=` or `\` that is part of a name has a `\` before it.
//! What [`Columns`] is written as reads back as the same columns.

use super::{BoardColumn, ColumnId, Columns};
use crate::board::Column;
use std::fmt::{self, Write as _};
use std::str::FromStr;

impl fmt::Display for Columns {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (at, column) in self.iter().enumerate() {
            if at > 0 {
                f.write_char(',')?;
            }
            for c in column.name.chars() {
                if matches!(c, ',' | '=' | '\\') {
                    f.write_char('\\')?;
                }
                f.write_char(c)?;
            }
            write!(f, "={}", column.acts_as)?;
            if ColumnId::of_name(&column.name).as_ref() != Some(&column.id) {
                write!(f, ":{}", column.id)?;
            }
        }
        Ok(())
    }
}

impl FromStr for Columns {
    /// Everything that keeps the line from being a board's columns.
    type Err = String;

    fn from_str(line: &str) -> Result<Self, Self::Err> {
        let mut columns = Vec::new();
        let mut wrong = Vec::new();
        for part in split(line, ',') {
            match column(part) {
                Ok(column) => columns.push(column),
                Err(why) => wrong.push(why),
            }
        }
        // One that was refused would also be missed among the rest.
        if !wrong.is_empty() {
            return Err(wrong.join("; "));
        }
        Self::try_from(columns)
    }
}

/// One column: `Declined=done:closed`.
fn column(part: &str) -> Result<BoardColumn, String> {
    let part = part.trim();
    let mut halves = split(part, '=');
    let (Some(name), Some(rest), None) = (halves.next(), halves.next(), halves.next()) else {
        return Err(format!(
            "`{part}` isn't a column: write its name, `=` and what it acts as, as in `To \
             send=in_progress`, with `\\` before a `,` or `=` in the name"
        ));
    };
    let (acts_as, id) = match rest.split_once(':') {
        Some((acts_as, id)) => (acts_as.trim(), Some(id.trim())),
        None => (rest.trim(), None),
    };
    let Some(acts_as) = Column::parse(acts_as) else {
        return Err(format!(
            "`{part}`: a column acts as one of {}",
            Columns::five().ids()
        ));
    };
    let id = id.map(ColumnId::new).transpose();
    let id = id.map_err(|why| why.to_string())?;
    BoardColumn::new(&plain(name.trim_end()), id, acts_as)
}

/// The parts of `text` between each `at` that has no `\` before it.
fn split(text: &str, at: char) -> impl Iterator<Item = &str> {
    let mut escaped = false;
    text.split(move |c| {
        let splits = c == at && !escaped;
        escaped = c == '\\' && !escaped;
        splits
    })
}

/// `name` without the `\` before what it escapes.
fn plain(name: &str) -> String {
    let mut chars = name.chars();
    let mut plain = String::new();
    while let Some(c) = chars.next() {
        plain.extend(if c == '\\' { chars.next() } else { Some(c) });
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROSPECTS: &str =
        "Found=backlog,Draft it=ready,To send=in_progress,Customer=done,Declined=done:closed";

    #[test]
    fn columns_read_back_as_they_are_written() {
        let read: Columns = PROSPECTS.parse().expect("columns");
        assert_eq!(read.ids(), "found, draft-it, to-send, customer, closed");
        assert_eq!(read.to_string(), PROSPECTS);
        let five = Columns::five();
        assert_eq!(
            five.to_string(),
            "Backlog=backlog,Ready=ready,In progress=in_progress,Review=review,Done=done"
        );
        assert_eq!(five.to_string().parse().as_ref(), Ok(five));

        // Names with every character that means something in the line.
        let column = |name: &str, id: Option<&str>, acts_as| {
            let id = id.map(|id| ColumnId::new(id).expect(id));
            BoardColumn::new(name, id, acts_as).expect(name)
        };
        let odd = Columns::new(vec![
            column("a,b=c", None, Column::Backlog),
            column("c:\\d\\", Some("d"), Column::Ready),
            column("it's \"$HOME\"", None, Column::InProgress),
            column("顧客", Some("customer"), Column::Done),
        ])
        .expect("a board");
        let line = odd.to_string();
        assert_eq!(line.parse(), Ok(odd), "{line}");
    }

    #[test]
    fn space_around_a_column_and_its_parts_is_no_part_of_them() {
        let spaced = PROSPECTS.replace(',', " , ").replace(['=', ':'], " = ");
        let spaced = spaced.replace("done = closed", "done : closed");
        assert_eq!(spaced.parse(), PROSPECTS.parse::<Columns>());
    }

    #[test]
    fn a_line_that_isnt_a_boards_columns_is_refused_with_why() {
        for (line, why) in [
            ("", "`` isn't a column: write its name"),
            ("Found", "`Found` isn't a column: write its name"),
            ("a=b=done", "`a=b=done` isn't a column"),
            (
                "Found=waiting",
                "`Found=waiting`: a column acts as one of backlog, ready",
            ),
            (
                "Found=backlog:Found it",
                "`Found it` can't be a column's id",
            ),
            ("=backlog", "a column has no name"),
            ("Found=backlog", "needs a column that acts as `done`"),
            (&format!("{PROSPECTS},"), "`` isn't a column"),
            (
                &format!("{PROSPECTS},Lost=done"),
                "has 6 columns; the most is 5",
            ),
        ] {
            let refused = line.parse::<Columns>().expect_err(line);
            assert!(refused.contains(why), "{line:?}: {refused}");
        }
    }
}
