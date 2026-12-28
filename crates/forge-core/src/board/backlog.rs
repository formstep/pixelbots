//! Allocate eligible cards in priority order without stranding a specialist.
//! The caller supplies idle bots in order of preference and checks the board
//! again in the transaction that starts the runs.

use super::Priority;
use crate::Slug;
use std::collections::{BTreeMap, BTreeSet};

/// Most urgent first. Within a priority, keep the board's order.
pub fn order(priority: Priority) -> u8 {
    match priority {
        Priority::Urgent => 0,
        Priority::High => 1,
        Priority::Normal => 2,
        Priority::Low => 3,
    }
}

/// Project work areas are independent of skills and of explicit blockers.
pub fn areas(labels: &[String]) -> BTreeSet<String> {
    labels
        .iter()
        .filter_map(|label| label.strip_prefix("area:"))
        .map(|area| area.trim().to_lowercase())
        .filter(|area| !area.is_empty())
        .collect()
}

/// A batch holds at most one card per free bot. A new card can move a
/// provisional match to another qualified bot, never drop an earlier card.
#[derive(Debug, Default)]
pub struct Batch<'a> {
    choices: Vec<Vec<&'a Slug>>,
    taken: BTreeMap<&'a Slug, usize>,
}

impl<'a> Batch<'a> {
    /// Try to fit another card, preferring a free bot to a reassignment.
    pub fn offer(&mut self, choices: Vec<&'a Slug>) -> bool {
        let next = self.choices.len();
        self.choices.push(choices);
        if self.place(next, &mut BTreeSet::new()) {
            return true;
        }
        self.choices.pop();
        false
    }

    /// Who takes each accepted card, in the order it was offered.
    pub fn assignments(&self) -> impl Iterator<Item = (usize, &'a Slug)> {
        let mut ordered: Vec<_> = self
            .taken
            .iter()
            .map(|(&bot, &index)| (index, bot))
            .collect();
        ordered.sort_unstable_by_key(|(index, _)| *index);
        ordered.into_iter()
    }

    // Find an augmenting path. No assignment changes until a free bot is
    // found. Depth is bounded by the batch size (the factory's run slots).
    fn place(&mut self, index: usize, seen: &mut BTreeSet<&'a Slug>) -> bool {
        for &bot in &self.choices[index] {
            if !self.taken.contains_key(bot) {
                self.taken.insert(bot, index);
                return true;
            }
        }
        for i in 0..self.choices[index].len() {
            let bot = self.choices[index][i];
            if seen.insert(bot) && self.place(self.taken[bot], seen) {
                self.taken.insert(bot, index);
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_later_specialist_job_can_move_an_earlier_flexible_one() {
        let a = Slug::new("one").unwrap();
        let b = Slug::new("two").unwrap();
        let c = Slug::new("three").unwrap();
        let mut batch = Batch::default();
        assert!(batch.offer(vec![&a, &b]));
        assert!(batch.offer(vec![&b, &c]));
        assert!(batch.offer(vec![&a]));
        assert!(!batch.offer(vec![&a, &b]));
        assert_eq!(
            batch.assignments().collect::<Vec<_>>(),
            [(0, &b), (1, &c), (2, &a)]
        );
    }

    #[test]
    fn prefers_free_bots_in_the_supplied_order() {
        let a = Slug::new("one").unwrap();
        let b = Slug::new("two").unwrap();
        let mut batch = Batch::default();
        assert!(!batch.offer(vec![]));
        assert!(batch.offer(vec![&b, &a]));
        assert_eq!(batch.assignments().collect::<Vec<_>>(), [(0, &b)]);
        assert!(batch.offer(vec![&b, &a]));
        assert_eq!(batch.assignments().collect::<Vec<_>>(), [(0, &b), (1, &a)]);
    }
}
