//! A project a bot proposes, and a change to one, whole (spec §8.4): what a
//! bot wrote stands after Forge's names for it, and set in under them.

use super::{SET_IN, diff, set_in};
use forge::asks::{before_title, change_warning, plan_warning, then_word};
use forge::text::{clean, tilde_home};
use forge_proto::{PlanAsk, PlanCard, ProjectChangeAsk};

/// A plan: what's wrong with it first, then the project and each card with
/// its text.
pub(super) fn plan(ask: &PlanAsk) -> Vec<String> {
    let mut out = warnings(plan_warning(ask), ask.stale.as_deref());
    out.push(format!("  told:    {}", set_in(&ask.instructions)));
    out.push(format!("  bots:    {}", clean(&ask.bots.join(", "))));
    out.push(format!("  in:      {}", folder(ask)));
    for (at, card) in ask.cards.iter().enumerate() {
        out.push(row(at + 1, card));
        if !card.text.is_empty() {
            let under = " ".repeat(SET_IN + 2);
            let text = clean(card.text.trim_end()).replace('\n', &format!("\n{under}"));
            out.push(format!("{under}{text}"));
        }
    }
    out
}

/// Where a plan's bots would work.
fn folder(ask: &PlanAsk) -> String {
    match (&ask.folder, &ask.path) {
        (_, Some(path)) => tilde_home(&clean(path)),
        (Some(folder), None) => format!("the folder {}", clean(folder)),
        (None, None) => "no folder".into(),
    }
}

fn row(number: usize, card: &PlanCard) -> String {
    let named = format!("{}:", then_word(card.then));
    let before = before_title(number, card);
    format!("  {named:<8} {before}{}", clean(&card.title))
}

/// A change: only what it would change, as it is and as it would be.
pub(super) fn change(ask: &ProjectChangeAsk) -> Vec<String> {
    let mut out = warnings(change_warning(ask), ask.stale.as_deref());
    if let Some(bots) = &ask.bots {
        out.push(format!("  bots:    {}", clean(&bots.now.join(", "))));
        out.push(format!("    was:   {}", clean(&bots.was.join(", "))));
    }
    if let Some(told) = &ask.instructions {
        out.push("  told:".into());
        out.extend(diff(told, 0, ""));
    }
    out
}

/// What to know before you answer: that its run had read something from
/// outside, and why it can't be made, if it can't.
fn warnings(outside: Option<String>, stale: Option<&str>) -> Vec<String> {
    let outside = outside.map(|says| format!("  trust:   {says}"));
    let stale = stale.map(|why| format!("  stale:   {}; a yes is refused", clean(why)));
    outside.into_iter().chain(stale).collect()
}

#[cfg(test)]
mod tests {
    use super::super::show;
    use forge_proto::{
        ApprovalInfo, ApprovalStatus, Ask, DiffKind, DiffLine, PlanAsk, PlanCard, PlanSetsOff,
        PlanThen, ProjectChangeAsk, Was,
    };

    fn asked(ask: Ask) -> ApprovalInfo {
        ApprovalInfo {
            id: 31,
            status: ApprovalStatus::Pending,
            run: Some(4),
            requested_by: "lead".into(),
            channel: Some("all".into()),
            ask,
            answer: None,
            said: None,
            created_at_ms: 0,
        }
    }

    /// Nothing a bot wrote starts a row as Forge's words do.
    #[test]
    fn a_plan_is_shown_whole_and_none_of_it_passes_for_forges_words() {
        let mut plan = PlanAsk {
            by: "lead".into(),
            project: "csv-export".into(),
            instructions: "Orders as CSV.\n  answers: once".into(),
            bots: vec!["developer".into(), "qa".into()],
            folder: Some("shop".into()),
            path: Some("/src/shop".into()),
            cards: vec![
                PlanCard {
                    title: "Endpoint".into(),
                    text: "GET /orders.csv\n  starts:  nothing".into(),
                    bot: "developer".into(),
                    after: Vec::new(),
                    then: PlanThen::Starts,
                    work: "a run of developer".into(),
                },
                PlanCard {
                    title: "Check it".into(),
                    text: String::new(),
                    bot: "qa".into(),
                    after: vec![1],
                    then: PlanThen::Waits,
                    work: "a run of qa".into(),
                },
            ],
            sets_off: Vec::new(),
            tainted: false,
            stale: None,
        };
        let shown = |plan: &PlanAsk| show(&asked(Ask::Plan(Box::new(plan.clone()))));
        assert_eq!(
            shown(&plan),
            [
                "  31  pending   lead (run #4): proposes the project csv-export",
                "  told:    Orders as CSV.\n             answers: once",
                "  bots:    developer, qa",
                "  in:      /src/shop",
                "  starts:  1 developer · Endpoint",
                "             GET /orders.csv\n               starts:  nothing",
                "  waits:   2 qa after 1 · Check it",
                "  answers: once (make it · starts developer on card 1) · \
                 deny (not this · nothing is made)",
            ]
        );
        plan.sets_off = vec![PlanSetsOff {
            routine: "sort-new".into(),
            starts: "triage".into(),
            cards: vec![2],
        }];
        assert_eq!(
            shown(&plan).last().map(String::as_str),
            Some(
                "  answers: once (make it · starts developer on card 1, triage by the routine \
                 `sort-new` on card 2) · deny (not this · nothing is made)"
            )
        );
        plan.sets_off.clear();
        plan.tainted = true;
        plan.stale = Some("there's no bot called `qa`".into());
        let said = shown(&plan);
        assert_eq!(
            said[..3],
            [
                "  31  pending   lead (run #4): ! proposes the project csv-export",
                "  trust:   lead had read something from outside: nothing starts, and its cards \
                 go to Backlog, marked.",
                "  stale:   there's no bot called `qa`; a yes is refused",
            ]
        );
        assert_eq!(
            said.last().map(String::as_str),
            Some("  answers: deny (not this · nothing is made)")
        );
    }

    #[test]
    fn a_change_to_a_project_is_shown_before_and_after() {
        let line = |kind, line, text: &str| DiffLine {
            kind,
            line,
            text: text.into(),
        };
        let change = ProjectChangeAsk {
            by: "lead".into(),
            project: "shop".into(),
            instructions: Some(vec![
                line(DiffKind::Removed, 1, "The shop."),
                line(DiffKind::Added, 1, "The web shop."),
            ]),
            bots: Some(Was {
                was: vec!["developer".into()],
                now: vec!["developer".into(), "qa".into()],
            }),
            tainted: false,
            stale: None,
        };
        assert_eq!(
            show(&asked(Ask::ProjectChange(Box::new(change)))),
            [
                "  31  pending   lead (run #4): proposes a change to the project shop",
                "  bots:    developer, qa",
                "    was:   developer",
                "  told:",
                "  diff:",
                "      1 - The shop.",
                "      1 + The web shop.",
                "  answers: once (change it · for every run from now on) · \
                 deny (leave it as it is)",
            ]
        );
    }
}
