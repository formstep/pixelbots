//! A project a bot proposes, and a change it proposes to one, in words
//! (spec §8.4): the same in the TUI and the CLI. What a yes does is said
//! from what Forge worked out, never from what the bot wrote.

use super::{Act, Answer, mark};
use crate::text::clean;
use forge_proto::{GrantScope, PlanAsk, PlanCard, PlanThen, ProjectChangeAsk};
use std::fmt::Write as _;

/// What `ask` is, with who proposes it: `lead proposes the project
/// csv-export`.
pub fn plan_title(ask: &PlanAsk) -> String {
    format!(
        "{} proposes the project {}",
        clean(&ask.by),
        clean(&ask.project)
    )
}

/// The same of a change.
pub fn change_title(ask: &ProjectChangeAsk) -> String {
    format!(
        "{} proposes a change to the project {}",
        clean(&ask.by),
        clean(&ask.project)
    )
}

pub(super) fn plan_words(ask: &PlanAsk) -> String {
    format!("{}proposes the project {}", mark(ask.tainted), ask.project)
}

pub(super) fn change_words(ask: &ProjectChangeAsk) -> String {
    format!(
        "{}proposes a change to the project {}",
        mark(ask.tainted),
        ask.project
    )
}

/// The warning over a plan whose bot had read something from outside, if it
/// had: it stands wherever the plan is read.
pub fn plan_warning(ask: &PlanAsk) -> Option<String> {
    let says = "had read something from outside: nothing starts, and its cards go to Backlog, \
                marked.";
    ask.tainted.then(|| format!("{} {says}", clean(&ask.by)))
}

/// The same over a change to a project.
pub fn change_warning(ask: &ProjectChangeAsk) -> Option<String> {
    let says = "had read something from outside: every bot in the project is told what it wrote.";
    ask.tainted.then(|| format!("{} {says}", clean(&ask.by)))
}

/// What comes of a plan's card, in a word.
pub fn then_word(then: PlanThen) -> &'static str {
    match then {
        PlanThen::Starts => "starts",
        PlanThen::Waits => "waits",
        PlanThen::Backlog => "backlog",
    }
}

/// Forge's words before a plan's card's title: `3 developer after 1 and 2 · `.
///
/// They're its number in the plan, its bot and what it comes after. A bot's id holds no `·`, so nothing a title says passes for one of them.
pub fn before_title(number: usize, card: &PlanCard) -> String {
    let after: Vec<String> = card.after.iter().map(ToString::to_string).collect();
    let after = if after.is_empty() {
        String::new()
    } else {
        format!(" after {}", listed(&after))
    };
    format!("{number} {}{after} · ", clean(&card.bot))
}

/// What a yes to `ask` starts, every bot and card of it: `starts developer
/// on cards 1 and 2, qa on card 4`.
pub fn starts_words(ask: &PlanAsk) -> String {
    // Who works, with the numbers of its cards, in the plan's order.
    let mut each: Vec<(String, Vec<String>)> = Vec::new();
    for (at, card) in ask.cards.iter().enumerate() {
        if card.then != PlanThen::Starts {
            continue;
        }
        let bot = clean(&card.bot);
        let work = clean(&card.work);
        let who = if work == format!("a run of {bot}") {
            bot
        } else {
            work
        };
        let number = (at + 1).to_string();
        match each.iter_mut().find(|(named, _)| *named == who) {
            Some((_, numbers)) => numbers.push(number),
            None => each.push((who, vec![number])),
        }
    }
    if each.is_empty() {
        return "starts nothing".into();
    }
    let mut said = String::from("starts ");
    for (i, (who, numbers)) in each.iter().enumerate() {
        let before = if i == 0 { "" } else { ", " };
        let cards = if numbers.len() == 1 { "card" } else { "cards" };
        let _ = write!(said, "{before}{who} on {cards} {}", listed(numbers));
    }
    said
}

/// `items` as a sentence lists them: `a`, `a and b`, `a, b and c`.
fn listed(items: &[String]) -> String {
    match items {
        [rest @ .., last] if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => items.concat(),
    }
}

fn once(label: String) -> Answer {
    Answer::new(&['y', '1'], Act::Answer(GrantScope::Once), label)
}

/// The answers to a plan: none but no to one that can't be made.
pub(super) fn plan_answers(ask: &PlanAsk) -> Vec<Answer> {
    let yes = ask.stale.is_none();
    let yes = yes.then(|| once(format!("make it · {}", starts_words(ask))));
    let no = Act::Answer(GrantScope::Deny);
    let no = Answer::new(&['n'], no, "not this · nothing is made");
    yes.into_iter().chain([no]).collect()
}

/// The same to a change.
pub(super) fn change_answers(ask: &ProjectChangeAsk) -> Vec<Answer> {
    let yes = ask.stale.is_none();
    let yes = yes.then(|| once("change it · for every run from now on".into()));
    let no = Act::Answer(GrantScope::Deny);
    let no = Answer::new(&['n'], no, "leave it as it is");
    yes.into_iter().chain([no]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(bot: &str, then: PlanThen, after: &[u64], work: &str) -> PlanCard {
        PlanCard {
            title: "Work".into(),
            text: String::new(),
            bot: bot.into(),
            after: after.to_vec(),
            then,
            work: work.into(),
        }
    }

    fn plan(cards: Vec<PlanCard>) -> PlanAsk {
        PlanAsk {
            by: "lead".into(),
            project: "csv-export".into(),
            instructions: String::new(),
            bots: Vec::new(),
            folder: None,
            path: None,
            cards,
            tainted: false,
            stale: None,
        }
    }

    #[test]
    fn a_yes_names_every_bot_it_starts_and_on_which_card() {
        use PlanThen::{Backlog, Starts, Waits};
        let run = "a run of developer";
        let mut asked = plan(vec![
            card("developer", Starts, &[], run),
            card("qa", Starts, &[], "a run of qa"),
            card("developer", Waits, &[1], run),
            card("developer", Starts, &[], run),
            card("designer", Starts, &[], "workflow `draft`"),
            card("designer", Backlog, &[], ""),
        ]);
        assert_eq!(
            starts_words(&asked),
            "starts developer on cards 1 and 4, qa on card 2, workflow `draft` on card 5"
        );
        let labels = |ask: &PlanAsk| -> Vec<String> {
            let answers = plan_answers(ask).into_iter();
            answers
                .map(|a| format!("{} {}", a.key(), a.label))
                .collect()
        };
        asked.cards.truncate(1);
        let no = "n not this · nothing is made";
        assert_eq!(
            labels(&asked),
            ["y make it · starts developer on card 1", no]
        );
        asked.cards[0].then = Backlog;
        assert_eq!(labels(&asked), ["y make it · starts nothing", no]);
        asked.stale = Some("there's a project called `csv-export` already".into());
        assert_eq!(labels(&asked), [no]);
    }

    #[test]
    fn a_cards_row_says_its_number_its_bot_and_what_it_comes_after() {
        let words = |after: &[u64]| before_title(4, &card("qa", PlanThen::Waits, after, ""));
        assert_eq!(words(&[]), "4 qa · ");
        assert_eq!(words(&[3]), "4 qa after 3 · ");
        assert_eq!(words(&[1, 2, 3]), "4 qa after 1, 2 and 3 · ");
    }
}
