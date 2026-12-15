//! The form that edits a card (`e` on the board): one line per field, tab
//! between them, ⏎ sends only what you changed, from the version you
//! opened (spec §10.1).
//!
//! A description is one line here: its line breaks show as `↵`, and a `↵`
//! you type is one.

use forge::text::clean;
use forge_proto::{CardEditParams, CardInfo, CardPriority, Set};

/// The fields, in the form's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Title,
    Description,
    Priority,
    Labels,
    Due,
    BlockedBy,
}

impl Field {
    pub const ALL: [Self; 6] = [
        Self::Title,
        Self::Description,
        Self::Priority,
        Self::Labels,
        Self::Due,
        Self::BlockedBy,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Description => "description",
            Self::Priority => "priority",
            Self::Labels => "labels",
            Self::Due => "due",
            Self::BlockedBy => "blocked by",
        }
    }
}

/// A line break in a description, as the form shows it.
const BREAK: char = '↵';

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    pub number: u64,
    pub version: u64,
    /// What each field held when the form opened, and holds now.
    was: [String; 6],
    pub values: [String; 6],
    /// The field being written in.
    pub at: usize,
}

impl Form {
    /// The form for `card`, as it is now.
    pub fn of(card: &CardInfo) -> Self {
        let numbers: Vec<String> = card.blocked_by.iter().map(|n| format!("#{n}")).collect();
        let was = [
            clean(&card.title),
            clean(&card.description).replace('\n', &BREAK.to_string()),
            card.priority.as_str().to_string(),
            clean(&card.labels.join(", ")),
            card.due.as_deref().map(clean).unwrap_or_default(),
            numbers.join(", "),
        ];
        Self {
            number: card.number,
            version: card.version,
            values: was.clone(),
            was,
            at: 0,
        }
    }

    pub fn next(&mut self, by: isize) {
        let len = isize::try_from(Field::ALL.len()).unwrap_or(1);
        let at = isize::try_from(self.at).unwrap_or(0);
        self.at = usize::try_from((at + by).rem_euclid(len)).unwrap_or(0);
    }

    pub fn push(&mut self, c: char) {
        self.values[self.at].push(c);
    }

    pub fn pop(&mut self) {
        self.values[self.at].pop();
    }

    pub fn clear(&mut self) {
        self.values[self.at].clear();
    }

    /// The change the form asks for: the fields you changed, read as forged
    /// takes them. `None` if you changed nothing.
    pub fn change(&self) -> Result<Option<CardEditParams>, String> {
        let mut edit = unchanged(self.number, self.version);
        let mut any = false;
        for (i, field) in Field::ALL.iter().enumerate() {
            let value = self.values[i].trim();
            if value == self.was[i].trim() {
                continue;
            }
            any = true;
            match field {
                Field::Title => edit.title = Some(value.to_string()),
                Field::Description => {
                    edit.description = Some(value.replace(BREAK, "\n"));
                }
                Field::Priority => edit.priority = Some(priority(value)?),
                Field::Labels => edit.labels = Some(list(value)),
                Field::Due => {
                    edit.due = Some(if value.is_empty() {
                        Set::Clear
                    } else {
                        Set::To(value.to_string())
                    });
                }
                Field::BlockedBy => edit.blocked_by = Some(cards(value)?),
            }
        }
        Ok(any.then_some(edit))
    }
}

/// An edit of card `number` from `version` that changes nothing yet.
pub fn unchanged(number: u64, version: u64) -> CardEditParams {
    CardEditParams {
        factory: None,
        number,
        version,
        title: None,
        description: None,
        priority: None,
        labels: None,
        assignee: None,
        due: None,
        blocked_by: None,
    }
}

fn priority(text: &str) -> Result<CardPriority, String> {
    CardPriority::ALL
        .iter()
        .copied()
        .find(|p| p.as_str() == text.to_lowercase())
        .ok_or_else(|| "a priority is low, normal, high or urgent".into())
}

fn list(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

fn cards(text: &str) -> Result<Vec<u64>, String> {
    list(text)
        .iter()
        .map(|n| {
            n.trim_start_matches('#')
                .parse()
                .map_err(|_bad| format!("`{n}` isn't a card number; write them as #61, #62"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::board::tests::card;
    use forge_proto::CardColumn;

    #[test]
    fn the_form_sends_only_what_changed() {
        let mut c = card(61, CardColumn::Backlog, "Export endpoint");
        c.description = "CSV export\nfor orders".into();
        c.blocked_by = vec![60];
        c.version = 4;
        let mut form = Form::of(&c);
        assert_eq!(form.values[1], "CSV export↵for orders");
        assert_eq!(form.values[5], "#60");
        assert_eq!(form.change(), Ok(None), "nothing changed");

        form.at = 1;
        form.push('↵');
        form.push('!');
        form.next(1);
        assert_eq!(Field::ALL[form.at], Field::Priority);
        form.clear();
        for ch in "HIGH".chars() {
            form.push(ch);
        }
        form.next(-3);
        assert_eq!(Field::ALL[form.at], Field::BlockedBy);
        form.clear();
        let edit = form.change().unwrap().expect("a change");
        assert_eq!((edit.number, edit.version), (61, 4));
        assert_eq!(edit.title, None);
        assert_eq!(
            edit.description.as_deref(),
            Some("CSV export\nfor orders\n!")
        );
        assert_eq!(edit.priority, Some(CardPriority::High));
        assert_eq!(edit.blocked_by, Some(Vec::new()));
        assert_eq!((edit.labels, edit.due), (None, None));

        form.values[2] = "soon".into();
        assert_eq!(
            form.change(),
            Err("a priority is low, normal, high or urgent".into())
        );
        form.values[2] = "low".into();
        form.values[5] = "#61, next".into();
        assert!(
            form.change()
                .unwrap_err()
                .contains("`next` isn't a card number")
        );
        form.values[5] = "61 , #62".into();
        form.values[4] = String::new();
        form.values[3] = "a, b,".into();
        let edit = form.change().unwrap().expect("a change");
        assert_eq!(edit.blocked_by, Some(vec![61, 62]));
        assert_eq!(edit.labels, Some(vec!["a".to_string(), "b".to_string()]));
        assert_eq!(edit.due, None, "it had none and has none");
    }
}
