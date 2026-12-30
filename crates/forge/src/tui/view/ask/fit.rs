//! What a card too tall for its room leaves out, and the line that says so
//! (spec §8.4). An ask to run a command gives up its parts in an order of
//! its own ([`Part`]), so that the command shows for as long as anything
//! else can go. One whose answers stand before its box, whether a card is
//! done, gives up its rows by what they weigh, and that box first. Every
//! other ask is cut from the end of its box, and its warnings stay.

use super::Card;
use crate::tui::view::rows::Row;
use forge::asks::Act;
use forge::columns::{drawn, wide};
use ratatui::text::Span;
use std::ops::Range;

/// A part of a command's ask that can give way, in the order they do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Reason,
    /// The answer that edits the command: its key works without it.
    Edit,
    /// The rows of the rules an answer keeps, which then says what shows
    /// them.
    Rule,
    Folder,
    Facts,
    /// The secrets it would be given.
    Given,
    /// Never its first row.
    Command,
}

impl Part {
    const ALL: [Self; 7] = [
        Self::Reason,
        Self::Edit,
        Self::Rule,
        Self::Folder,
        Self::Facts,
        Self::Given,
        Self::Command,
    ];

    /// Whether it's one text: it gives way a row at a time, from its end,
    /// and where that's cut `…` says so. Any other goes at once.
    fn is_one_text(self) -> bool {
        matches!(self, Self::Reason | Self::Given | Self::Command)
    }
}

/// How many rows of each part of an ask show, from its first.
struct Kept<'c, 't> {
    card: &'c Card<'t>,
    id: u64,
    most: usize,
    /// By [`Part`].
    rows: [usize; Part::ALL.len()],
}

impl<'c, 't> Kept<'c, 't> {
    /// The most of ask `id`'s `card` that fits in `most` rows.
    fn of(card: &'c Card<'t>, id: u64, most: usize) -> Self {
        let mut kept = Self {
            card,
            id,
            most,
            rows: Part::ALL.map(|part| card.part(part).len()),
        };
        if kept.fits() {
            return kept;
        }
        // Nothing is left out unsaid where the row of `e` is all that goes.
        let edit = kept.rows[Part::Edit as usize];
        kept.rows[Part::Edit as usize] = kept.fewest(Part::Edit);
        if kept.fits() {
            return kept;
        }
        kept.rows[Part::Edit as usize] = edit;
        for part in Part::ALL {
            kept.give(part);
            if kept.fits() {
                break;
            }
        }
        // A tall part that went may have left room for smaller ones.
        for part in Part::ALL.into_iter().rev() {
            kept.take_back(part);
        }
        kept
    }

    fn fewest(&self, part: Part) -> usize {
        let all = self.card.part(part).len();
        match part {
            Part::Command => all.min(1),
            Part::Edit if self.card.picked == Some(Act::Edit) => all,
            _ => 0,
        }
    }

    /// The most rows of `part` once the card is cut: see [`Card::padded`].
    fn greatest(&self, part: Part) -> usize {
        let rows = self.card.part(part);
        match (part, self.card.padded) {
            (Part::Reason, Some(row)) if rows.contains(&row) => row - rows.start,
            _ => rows.len(),
        }
    }

    fn give(&mut self, part: Part) {
        let (fewest, greatest) = (self.fewest(part), self.greatest(part));
        let at = part as usize;
        self.rows[at] = self.rows[at].min(greatest);
        if !part.is_one_text() {
            self.rows[at] = fewest;
        }
        while self.rows[at] > fewest && !self.fits() {
            self.rows[at] -= 1;
        }
    }

    fn take_back(&mut self, part: Part) {
        let (at, greatest) = (part as usize, self.greatest(part));
        while self.rows[at] < greatest {
            let had = self.rows[at];
            self.rows[at] = if part.is_one_text() {
                had + 1
            } else {
                greatest
            };
            if !self.fits() {
                self.rows[at] = had;
                break;
            }
        }
    }

    /// The rows of `part` that don't show.
    fn gone(&self, part: Part) -> Range<usize> {
        let rows = self.card.part(part);
        rows.start + self.rows[part as usize]..rows.end
    }

    /// How many rows the card says it leaves out: the hint that a command
    /// can be edited isn't one of what's asked.
    fn missing(&self) -> usize {
        let said = Part::ALL.into_iter().filter(|part| *part != Part::Edit);
        said.map(|part| self.gone(part).len()).sum()
    }

    fn fits(&self) -> bool {
        let gone: usize = Part::ALL.map(|part| self.gone(part).len()).iter().sum();
        let says = self.card.left_out(self.id, self.missing()).len();
        self.card.rows.len() - gone + says <= self.most
    }

    /// Whether row `row` of the card shows.
    fn shows(&self, row: usize) -> bool {
        !Part::ALL
            .into_iter()
            .any(|part| self.gone(part).contains(&row))
    }

    /// The last row that shows of each text whose end doesn't.
    fn cut_short(&self) -> impl Iterator<Item = usize> {
        let texts = Part::ALL.into_iter().filter(|part| part.is_one_text());
        texts.filter_map(|part| {
            let gone = self.gone(part);
            let some = self.rows[part as usize] > 0 && !gone.is_empty();
            some.then(|| gone.start - 1)
        })
    }
}

/// Where a card too tall for the screen is cut, if its parts don't give way.
struct Cut {
    /// How many rows show before the line that says what's cut.
    start: usize,
    /// The warnings among what's cut: they show after that line.
    warns: Vec<usize>,
    /// The rows that stay at its end.
    end: Range<usize>,
    /// Whether all before the answers goes, the rule an answer keeps too.
    before_answers: bool,
}

impl Card<'_> {
    /// Puts `part` on the card, as `draws` does.
    pub(super) fn giving(&mut self, part: Part, draws: impl FnOnce(&mut Self)) {
        let from = self.rows.len();
        draws(self);
        self.parts.push((part, from..self.rows.len()));
    }

    /// The rows of `part`; none if the card doesn't have it.
    fn part(&self, part: Part) -> Range<usize> {
        let of = self.parts.iter().find(|(name, _)| *name == part);
        of.map_or(0..0, |(_, rows)| rows.clone())
    }

    fn gives_way_by_parts(&self) -> bool {
        !self.part(Part::Command).is_empty()
    }

    /// Whether its answers stand before what helps to give one.
    fn answers_first(&self) -> bool {
        let answers = self.answers.as_ref();
        answers.is_some_and(|answers| answers.start < self.stays)
    }

    /// Whether the rule an answer keeps isn't on screen with the card of
    /// ask `id` in `most` rows.
    pub(super) fn leaves_out_its_rule(&self, id: u64, most: usize) -> bool {
        if self.gives_way_by_parts() {
            !Kept::of(self, id, most).gone(Part::Rule).is_empty()
        } else {
            !self.answers_first() && self.cut(id, most).before_answers
        }
    }

    /// The card of ask `id` in at most `most` rows. One that's taller
    /// keeps its title and its answers: a line between them says how many
    /// rows it leaves out, and what shows them. Where not even the answers
    /// fit, the one you've picked is among those that show: `⏎` never
    /// gives one you can't see.
    pub(super) fn fit(mut self, id: u64, most: usize) -> Vec<Row> {
        let all = self.rows.len();
        if all <= most {
            return self.rows;
        }
        if let Some(long) = self.long.take()
            && let Some(rows) = self.read_in(&long, most)
        {
            return rows;
        }
        if self.gives_way_by_parts() {
            return self.giving_way(id, most);
        }
        if self.answers_first() {
            return self.by_weight(id, most);
        }
        let cut = self.cut(id, most);
        let shown = cut.start + cut.warns.len() + cut.end.len();
        let mut last = self.left_out(id, all - shown);
        let end = cut.warns.into_iter().chain(cut.end);
        last.extend(end.map(|row| self.rows[row].clone()));
        self.rows.truncate(cut.start);
        self.rows.append(&mut last);
        self.rows.truncate(most);
        self.rows
    }

    /// [`Card::fit`] of an ask that's too tall and whose answers stand
    /// before its box: the rows that weigh most, in the order they have.
    fn by_weight(self, id: u64, most: usize) -> Vec<Row> {
        let all = self.rows.len();
        let room = most.saturating_sub(self.left_out(id, all).len());
        let padded = self.padded.unwrap_or(self.stays);
        let mut kept: Vec<usize> = (0..padded).chain(self.stays..all).collect();
        kept.sort_by_key(|row| self.weighs(*row));
        kept.truncate(room);
        kept.sort_unstable();
        let mut rows: Vec<Row> = kept.iter().map(|row| self.rows[*row].clone()).collect();
        // Where the box is cut, above what stays under it.
        let at = kept.partition_point(|row| *row < self.stays);
        rows.splice(at..at, self.left_out(id, all - kept.len()));
        rows.truncate(most);
        rows
    }

    /// How much row `row` of such an ask weighs: the least number stays
    /// longest.
    fn weighs(&self, row: usize) -> u8 {
        let answers = self.answers.clone().unwrap_or_default();
        if self.lit.contains(&row) {
            0
        } else if row < self.titled {
            1
        } else if self.keyed.contains(&row) {
            2
        } else if self.warns.contains(&row) {
            3
        } else if answers.contains(&row) {
            4
        } else if row >= self.stays {
            5
        } else {
            6
        }
    }

    /// [`Card::fit`] of an ask that's too tall and whose parts give way.
    /// Where all have and the rest still doesn't fit, the title and the
    /// command's first row stay over those of its answers that do.
    fn giving_way(mut self, id: u64, most: usize) -> Vec<Row> {
        let kept = Kept::of(&self, id, most);
        let missing = kept.missing();
        let answers = self.answers.as_ref();
        let answers = answers.map_or(self.stays, |answers| answers.start);
        // Right above the answers if they keep a rule that isn't there.
        let at = if kept.gone(Part::Rule).is_empty() {
            self.stays
        } else {
            answers
        };
        let shown = (0..self.rows.len()).filter(|row| kept.shows(*row));
        let (mut head, mut tail): (Vec<usize>, Vec<usize>) = shown.partition(|row| *row < at);
        let short: Vec<usize> = kept.cut_short().collect();
        for row in short {
            self.end_cut(row);
        }
        let mut says = self.left_out(id, missing);
        if head.len() + says.len() + tail.len() > most {
            let (before, all) = (head.len(), tail.len());
            // As tall as the line gets, with as many answers as can be gone.
            let line = self.left_out(id, missing + all).len();
            head.truncate(most.saturating_sub(line + 1));
            let missing = missing + before - head.len();
            let room = most.saturating_sub(head.len() + line).min(all);
            let lit = tail.iter().position(|row| self.lit.contains(row));
            let last = lit.map_or(all, |lit| all.min(lit + room));
            tail = tail[last - room..last].to_vec();
            says = self.left_out(id, missing + all - room);
        }
        let mut rows: Vec<Row> = head.iter().map(|row| self.rows[*row].clone()).collect();
        rows.append(&mut says);
        rows.extend(tail.iter().map(|row| self.rows[*row].clone()));
        rows.truncate(most);
        rows
    }

    /// Ends row `row` of the box in `…`, inside the card's width: what it
    /// says goes on, and that isn't shown.
    fn end_cut(&mut self, row: usize) {
        let widest = wide(self.t.edge) + self.inner();
        let spans = &mut self.rows[row].line.spans;
        while spans.iter().map(|span| wide(&span.content)).sum::<usize>() >= widest {
            let Some(last) = spans.last_mut() else {
                break;
            };
            let piece = drawn(&last.content).next_back().map_or(0, |(p, _)| p.len());
            let left = last.content.len() - piece;
            last.content.to_mut().truncate(left);
            if left == 0 {
                spans.pop();
            }
        }
        spans.push(Span::styled("…", self.t.muted));
    }

    /// Whether the card of ask `id`, too tall for `most` rows anyway, can do
    /// with one less at the cost of a row of its box or of a card that stays
    /// alone: never of its title, a warning, or what else stays.
    pub(super) fn spares_a_row(&self, id: u64, most: usize) -> bool {
        let (all, less) = (self.rows.len(), most.saturating_sub(1));
        if all <= most {
            return false;
        }
        let cut = self.cut(id, less);
        self.boxed.contains(&cut.start) && cut.end == (self.stays..all)
    }

    /// How the card of ask `id` is cut to `most` rows.
    fn cut(&self, id: u64, most: usize) -> Cut {
        let all = self.rows.len();
        let room = most.saturating_sub(self.left_out(id, all).len());
        let stays = all - self.stays;
        let before_answers = all > most && stays > room.saturating_sub(1);
        let answers = self.answers.as_ref().filter(|_| before_answers);
        let staying = answers.map_or(stays, |answers| all - answers.start);
        let staying = staying.min(room.saturating_sub(1));
        let to = if self.lit.is_empty() {
            all
        } else {
            all.min(self.lit.start + staying)
        };
        let end = to - staying..to;
        let room = room - staying;
        let warned = |start: usize| {
            let warns = self.warns.iter().copied();
            warns.filter(move |row| *row >= start && *row < to - staying)
        };
        let mut start = self.padded.map_or(room, |row| room.min(row));
        while start > 1 && start + warned(start).count() > room {
            start -= 1;
        }
        Cut {
            start,
            warns: warned(start).take(room.saturating_sub(start)).collect(),
            end,
            before_answers: answers.is_some(),
        }
    }

    /// The line that says `rows` of ask `id` are left out, and what shows
    /// them; none if none are. Too long for a row, it does without the word
    /// `lines`, and then breaks before the command, never in it.
    pub(super) fn left_out(&self, id: u64, rows: usize) -> Vec<Row> {
        if rows == 0 {
            return Vec::new();
        }
        let lines = if rows == 1 { "line" } else { "lines" };
        let shows = format!("forge approval show {id}");
        let in_a_row = [
            format!("⋯ {rows} more {lines} · {shows}"),
            format!("⋯ {rows} more · {shows}"),
        ];
        let fits = in_a_row.into_iter().find(|says| wide(says) <= self.inner());
        let says = fits.map_or_else(
            || vec![format!("⋯ {rows} more {lines} ·"), shows],
            |says| vec![says],
        );
        let mut part = self.empty();
        for line in says {
            part.text(&[(&line, self.t.accent)]);
        }
        part.rows
    }
}
