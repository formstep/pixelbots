//! A project a bot proposes, and a change it proposes to one, in words
//! (spec §8.4): the same in the TUI and the CLI. What a yes does is said
//! from what Forge worked out, never from what the bot wrote.

use super::cards::by_routine;
use super::{Act, Answer, mark};
use crate::text::{all_of, clean};
use forge_proto::{GrantScope, PlanAsk, PlanCard, PlanThen, ProjectChangeAsk};

/// What `ask` is, with who proposes it: `lead proposes the project
/// csv-export and a new bot`.
pub fn plan_title(ask: &PlanAsk) -> String {
    format!(
        "{} proposes the project {}{}",
        clean(&ask.by),
        clean(&ask.project),
        and_new_bots(ask)
    )
}

/// The bots a plan brings, as its title ends: ` and a new bot`, ` and 3 new
/// bots`; nothing for none.
fn and_new_bots(ask: &PlanAsk) -> String {
    match ask.new_bots.len() {
        0 => String::new(),
        1 => " and a new bot".into(),
        more => format!(" and {more} new bots"),
    }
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
    format!(
        "{}proposes the project {}{}",
        mark(ask.tainted),
        ask.project,
        and_new_bots(ask)
    )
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
    let says = if ask.sets_off.is_empty() {
        "had read something from outside: nothing starts, and its cards go to Backlog, marked."
    } else {
        "had read something from outside: its cards go to Backlog, marked, and what a routine \
         starts on one counts as having read it too."
    };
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
/// They're its number in the plan, its bot and what it comes after. A bot's
/// id holds no `·`, so nothing a title says passes for one of them.
pub fn before_title(number: usize, card: &PlanCard) -> String {
    let after: Vec<String> = card.after.iter().map(ToString::to_string).collect();
    let after = if after.is_empty() {
        String::new()
    } else {
        format!(" after {}", all_of(&after))
    };
    format!("{number} {}{after} · ", clean(&card.bot))
}

/// What a yes to `ask` starts, every bot and card of it, and every routine
/// it sets off: ``starts developer on cards 1 and 2, triage by the routine
/// `sort-new` on card 4``.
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
    let bots = each
        .iter()
        .map(|(who, numbers)| format!("{who} {}", on_cards(numbers)));
    let routines = ask.sets_off.iter().map(|set| {
        let numbers: Vec<String> = set.cards.iter().map(ToString::to_string).collect();
        let on = if numbers.len() > 1 && numbers.len() == ask.cards.len() {
            "on every card".to_string()
        } else {
            on_cards(&numbers)
        };
        format!("{} {on}", by_routine(&set.starts, &set.routine))
    });
    let all: Vec<String> = bots.chain(routines).collect();
    if all.is_empty() {
        return "starts nothing".into();
    }
    format!("starts {}", all.join(", "))
}

/// `on card 1`, or `on cards 1 and 4`.
fn on_cards(numbers: &[String]) -> String {
    let cards = if numbers.len() == 1 { "card" } else { "cards" };
    format!("on {cards} {}", all_of(numbers))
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
    use forge_proto::PlanSetsOff;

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
            new_bots: Vec::new(),
            bots: Vec::new(),
            folder: None,
            path: None,
            cards,
            sets_off: Vec::new(),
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

    /// A routine starts a bot too, also where none of the cards starts its
    /// own: `starts nothing` stands only where nothing does.
    #[test]
    fn a_yes_names_every_routine_it_sets_off() {
        let mut asked = plan(vec![
            card("developer", PlanThen::Starts, &[], "a run of developer"),
            card("qa", PlanThen::Backlog, &[], ""),
            card("qa", PlanThen::Backlog, &[], ""),
        ]);
        let set = |starts: &str, cards: &[u64]| PlanSetsOff {
            routine: "sort-new".into(),
            starts: starts.into(),
            cards: cards.to_vec(),
        };
        asked.sets_off = vec![set("triage", &[2, 3])];
        assert_eq!(
            starts_words(&asked),
            "starts developer on card 1, triage by the routine `sort-new` on cards 2 and 3"
        );
        asked.tainted = true;
        asked.cards[0].then = PlanThen::Backlog;
        asked.sets_off = vec![set("the workflow `sort`", &[1, 2, 3])];
        assert_eq!(
            starts_words(&asked),
            "starts the workflow `sort` by the routine `sort-new` on every card"
        );
        let warning = plan_warning(&asked).expect("it's tainted");
        assert!(!warning.contains("nothing starts"), "{warning}");
        assert!(
            warning.ends_with(
                "marked, and what a routine starts on one counts as having read it too."
            ),
            "{warning}"
        );
        asked.sets_off.clear();
        assert_eq!(starts_words(&asked), "starts nothing");
        let warning = plan_warning(&asked).expect("it's tainted");
        assert!(warning.contains("nothing starts"), "{warning}");
    }

    #[test]
    fn a_cards_row_says_its_number_its_bot_and_what_it_comes_after() {
        let words = |after: &[u64]| before_title(4, &card("qa", PlanThen::Waits, after, ""));
        assert_eq!(words(&[]), "4 qa · ");
        assert_eq!(words(&[3]), "4 qa after 3 · ");
        assert_eq!(words(&[1, 2, 3]), "4 qa after 1, 2 and 3 · ");
    }
}
