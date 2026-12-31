//! A project a bot proposes, with its first cards, and a change it proposes
//! to one (spec §8.4, ADR 50).

use super::{DiffLine, NewBot, Was};
use serde::{Deserialize, Serialize};

/// A project a bot proposes: `once` makes all of it, `deny` nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanAsk {
    /// The bot that proposes it.
    pub by: String,
    /// What it would be called.
    pub project: String,
    /// What every bot in it is told.
    pub instructions: String,
    /// The bots `once` makes with it, which are among `bots`. Always there,
    /// so a plan that makes some doesn't pass for one that makes none.
    pub new_bots: Vec<NewBot>,
    pub bots: Vec<String>,
    /// The folder it works in, by name; `None` works without files.
    #[serde(default)]
    pub folder: Option<String>,
    /// Where that is on this Mac: `once` is refused if it's elsewhere since.
    #[serde(default)]
    pub path: Option<String>,
    /// Card 1 is the first.
    pub cards: Vec<PlanCard>,
    /// The routines that `once` sets off. Always there, so a plan that sets
    /// some off doesn't pass for one that sets off none.
    pub sets_off: Vec<PlanSetsOff>,
    /// Whether the run that proposed it had read content from outside: none
    /// of its cards starts then, and they're marked.
    pub tainted: bool,
    /// Why it can't be made as it's shown, if it can't: `once` is refused
    /// then.
    #[serde(default)]
    pub stale: Option<String>,
}

/// A card of a plan. All of its fields are always there, so none that
/// starts work passes for one that starts none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanCard {
    pub title: String,
    pub text: String,
    /// The bot it's for.
    pub bot: String,
    /// The plan's cards that have to be done first, by their numbers in it.
    pub after: Vec<u64>,
    /// What `once` does with it.
    pub then: PlanThen,
    /// What works on it, in words: `a run of developer`; empty for one in
    /// Backlog.
    pub work: String,
}

/// A routine that a yes to a plan sets off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanSetsOff {
    pub routine: String,
    /// What it starts, in words: `triage`, or ``the workflow `heal` ``.
    pub starts: String,
    /// The plan's cards it starts that on, by their numbers in it.
    pub cards: Vec<u64>,
}

/// What a yes to a plan does with one of its cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanThen {
    /// It starts at once.
    Starts,
    /// It starts by itself once the cards before it are done.
    Waits,
    /// It goes to Backlog, and its bot doesn't start.
    Backlog,
}

/// A change a bot proposes to a project: `once` makes it, `deny` leaves the
/// project as it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectChangeAsk {
    /// The bot that proposes it.
    pub by: String,
    pub project: String,
    /// What changes in what its bots are told, line by line and whole;
    /// `None`, and that stays.
    #[serde(default)]
    pub instructions: Option<Vec<DiffLine>>,
    /// Its bots as they are and would be; `None`, and they stay.
    #[serde(default)]
    pub bots: Option<Was<Vec<String>>>,
    /// Whether the run that proposed it had read content from outside.
    pub tainted: bool,
    /// Like [`PlanAsk::stale`].
    #[serde(default)]
    pub stale: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_wire, refused};
    use crate::{Ask, DiffKind};
    use serde_json::json;

    #[test]
    fn a_plan_says_each_card_and_what_comes_of_it() {
        let plan = Ask::Plan(Box::new(PlanAsk {
            by: "lead".into(),
            project: "csv-export".into(),
            instructions: "Orders as CSV.".into(),
            new_bots: Vec::new(),
            bots: vec!["developer".into()],
            folder: Some("shop".into()),
            path: Some("/src/shop".into()),
            cards: vec![PlanCard {
                title: "Endpoint".into(),
                text: "GET /orders.csv".into(),
                bot: "developer".into(),
                after: vec![2],
                then: PlanThen::Waits,
                work: "a run of developer".into(),
            }],
            sets_off: vec![PlanSetsOff {
                routine: "sort-new".into(),
                starts: "triage".into(),
                cards: vec![1],
            }],
            tainted: false,
            stale: None,
        }));
        let wire = json!({ "kind": "plan", "by": "lead", "project": "csv-export",
            "instructions": "Orders as CSV.", "new_bots": [], "bots": ["developer"],
            "folder": "shop",
            "path": "/src/shop",
            "cards": [{ "title": "Endpoint", "text": "GET /orders.csv", "bot": "developer",
                "after": [2], "then": "waits", "work": "a run of developer" }],
            "sets_off": [{ "routine": "sort-new", "starts": "triage", "cards": [1] }],
            "tainted": false, "stale": null });
        on_the_wire(&plan, &wire);
        for field in ["sets_off", "new_bots"] {
            let mut unsaid = wire.clone();
            let plan = unsaid.as_object_mut().expect("a plan");
            plan.remove(field).expect(field);
            refused::<Ask>(unsaid);
        }
        // What a client can't show, it doesn't pass over.
        let mut more = wire.clone();
        more["cards"][0]["merges"] = true.into();
        refused::<Ask>(more);
        for field in ["then", "after", "work", "text"] {
            let mut unsaid = wire.clone();
            let card = unsaid["cards"][0].as_object_mut().expect("a card");
            card.remove(field).expect(field);
            refused::<Ask>(unsaid);
        }
    }

    #[test]
    fn a_change_to_a_project_says_only_what_changes() {
        let change = Ask::ProjectChange(Box::new(ProjectChangeAsk {
            by: "lead".into(),
            project: "shop".into(),
            instructions: Some(vec![DiffLine {
                kind: DiffKind::Added,
                line: 1,
                text: "Prices are in kroner.".into(),
            }]),
            bots: None,
            tainted: true,
            stale: Some("it changed".into()),
        }));
        let wire = json!({ "kind": "project_change", "by": "lead", "project": "shop",
            "instructions": [{ "kind": "added", "line": 1, "text": "Prices are in kroner." }],
            "bots": null, "tainted": true, "stale": "it changed" });
        on_the_wire(&change, &wire);
        let mut more = wire;
        more["folder"] = "elsewhere".into();
        refused::<Ask>(more);
    }
}
