//! A project or a bot a bot proposes, and a change to one, whole (spec
//! §8.4): what a bot wrote stands after Forge's names for it, and set in
//! under them.

use super::{SET_IN, diff, set_in};
use forge::asks::{
    before_title, called, change_warning, may_do, plan_warning, retold_warning, then_word,
};
use forge::text::{clean, tilde_home};
use forge_proto::{BotChangeAsk, NewBot, NewBotAsk, PlanAsk, PlanCard, ProjectChangeAsk};

/// A plan: what's wrong with it first, then each new bot, the project, and
/// each card with its text.
pub(super) fn plan(ask: &PlanAsk) -> Vec<String> {
    let mut out = warnings(plan_warning(ask), ask.stale.as_deref());
    for bot in &ask.new_bots {
        out.extend(new_bot(bot));
    }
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

/// A new bot by itself.
pub(super) fn new_bot_ask(ask: &NewBotAsk) -> Vec<String> {
    let mut out = warnings(None, ask.stale.as_deref());
    out.extend(new_bot(&ask.bot));
    out
}

/// A new bot, whole: what it's called and does, what it may do, in Pixelbots’
/// words, and what it's told.
fn new_bot(bot: &NewBot) -> Vec<String> {
    let mut out = vec![format!("  new bot: {} · {}", called(bot), clean(&bot.job))];
    for (name, does) in may_do(bot) {
        out.push(format!("  {:<8} {does}", format!("{name}:")));
    }
    out.push(format!("  is told: {}", set_in(&bot.instructions)));
    out
}

/// New instructions for a bot: what changes in them, line by line.
pub(super) fn bot_change(ask: &BotChangeAsk) -> Vec<String> {
    let changed = retold_warning(ask).map(|says| format!("  changed: {says}"));
    let mut out: Vec<String> = changed.into_iter().collect();
    out.extend(warnings(None, ask.stale.as_deref()));
    out.push(format!("  file:    {}", clean(&ask.file)));
    out.extend(diff(&ask.instructions, 0, ""));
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
        ApprovalInfo, ApprovalStatus, Ask, BotChangeAsk, DiffKind, DiffLine, NewBot, NewBotAsk,
        PlanAsk, PlanCard, PlanSetsOff, PlanThen, ProjectChangeAsk, Was,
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

    /// Nothing a bot wrote starts a row as Pixelbots’ words do.
    #[test]
    fn a_plan_is_shown_whole_and_none_of_it_passes_for_forges_words() {
        let mut plan = PlanAsk {
            by: "lead".into(),
            project: "csv-export".into(),
            instructions: "Orders as CSV.\n  answers: once".into(),
            new_bots: Vec::new(),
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

    /// What it may do is Pixelbots’, and stands before what the lead wrote.
    #[test]
    fn a_new_bot_is_shown_with_what_it_may_do_and_all_its_told() {
        let mut ask = NewBotAsk {
            by: "lead".into(),
            bot: NewBot {
                id: "docs".into(),
                name: "Docs".into(),
                job: "Writes the documentation".into(),
                may: "read your files".into(),
                asks: "before it does anything else".into(),
                never: Some("pushes".into()),
                instructions: "Step by step.\n  may:     do anything".into(),
            },
            stale: None,
        };
        let shown = |ask: &NewBotAsk| show(&asked(Ask::NewBot(Box::new(ask.clone()))));
        let whole = [
            "  31  pending   lead (run #4): proposes the new bot docs",
            "  new bot: docs · Writes the documentation",
            "  may:     read your files",
            "  asks:    before it does anything else",
            "  never:   pushes",
            "  is told: Step by step.\n             may:     do anything",
            "  answers: once (make it · starts nothing) · deny (not this · nothing is made)",
        ];
        assert_eq!(shown(&ask), whole);
        ask.stale = Some("there's a bot called `docs` already".into());
        let said = shown(&ask);
        assert_eq!(
            said[1],
            "  stale:   there's a bot called `docs` already; a yes is refused"
        );
        assert_eq!(
            said.last().map(String::as_str),
            Some("  answers: deny (not this · nothing is made)")
        );
    }

    #[test]
    fn new_instructions_are_shown_as_a_change_of_their_file() {
        let ask = BotChangeAsk {
            by: "lead".into(),
            bot: "qa".into(),
            file: "bots/qa/system.md".into(),
            instructions: vec![DiffLine {
                kind: DiffKind::Added,
                line: 3,
                text: "Always one that is empty.".into(),
            }],
            again: true,
            changed: false,
            stale: None,
        };
        assert_eq!(
            show(&asked(Ask::BotChange(Box::new(ask)))),
            [
                "  31  pending   lead (run #4): proposes new instructions for qa",
                "  changed: qa's instructions changed since. This is how they are now.",
                "  file:    bots/qa/system.md",
                "  diff:",
                "      3 + Always one that is empty.",
                "  answers: once (change them · from qa's next run) · \
                 deny (leave them as they are)",
            ]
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
