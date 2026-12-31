//! A new bot, by itself and in a plan, and new instructions for one there is.

use super::*;
use forge_proto::{BotChangeAsk, NewBot, NewBotAsk};

/// The new bot of the drawings (part 3 of docs/design/travis-first-screens.md).
pub(crate) fn docs() -> NewBot {
    NewBot {
        id: "docs".into(),
        name: "Docs".into(),
        job: "Writes the documentation".into(),
        may: "read your files and their history, comment on cards".into(),
        asks: "before it changes a file, commits, runs a command or does anything else".into(),
        never: Some("deletes a file or pushes".into()),
        instructions: "You write the documentation of shop, for people who run a small shop.\n\
                       Show what to press, step by step, and never describe how the code works."
            .into(),
    }
}

/// The plan of the drawings, which brings `new_bots`.
pub(crate) fn plan_with(new_bots: Vec<NewBot>) -> PlanAsk {
    let mut plan = plan();
    plan.cards.truncate(2);
    plan.bots.extend(new_bots.iter().map(|bot| bot.id.clone()));
    plan.new_bots = new_bots;
    plan
}

/// `bot` by itself, and why it can't be made, if it can't.
pub(crate) fn new_bot_ask(bot: NewBot, stale: Option<&str>) -> ApprovalInfo {
    let by = "lead".into();
    let stale = stale.map(String::from);
    ApprovalInfo {
        ask: Ask::NewBot(Box::new(NewBotAsk { by, bot, stale })),
        ..plan_ask(7, plan())
    }
}

/// New instructions for qa: one line for another, then `more` new ones.
pub(crate) fn retold(more: u32) -> BotChangeAsk {
    let line = |kind, line, text: &str| DiffLine {
        kind,
        line,
        text: text.into(),
    };
    let mut instructions = vec![
        line(
            DiffKind::Kept,
            1,
            "Run the tests of what a card changed, and write the ones that are missing.",
        ),
        line(DiffKind::Removed, 3, "Use the files in tests/fixtures."),
        line(
            DiffKind::Added,
            3,
            "Use the files in tests/fixtures, and always one that is empty.",
        ),
    ];
    instructions.extend((1..=more).map(|n| line(DiffKind::Added, 3 + n, &format!("Rule {n}."))));
    BotChangeAsk {
        by: "lead".into(),
        bot: "qa".into(),
        file: "bots/qa/system.md".into(),
        instructions,
        again: false,
        changed: false,
        stale: None,
    }
}

pub(crate) fn retold_ask(change: BotChangeAsk) -> ApprovalInfo {
    ApprovalInfo {
        ask: Ask::BotChange(Box::new(change)),
        ..plan_ask(7, plan())
    }
}

fn read_on(app: &mut App) {
    for _ in 0..12 {
        press(app, KeyCode::PageDown);
    }
}

/// What a yes makes is all there to be seen before it's taken: what the bot
/// may do, and the last word of what it's told.
#[test]
fn a_new_bot_is_made_only_once_all_its_told_was_in_view() {
    let long = NewBot {
        instructions: (1..=40)
            .map(|n| format!("Rule {n}."))
            .collect::<Vec<_>>()
            .join("\n"),
        ..docs()
    };
    let plan = plan_with(vec![long.clone()]);
    for asked in [new_bot_ask(long, None), plan_ask(7, plan)] {
        for mut app in [
            in_waiting(asked.clone(), (80, 24)),
            in_chat(asked.clone(), (80, 24)),
        ] {
            let shown = screen(&app, 80, 24);
            assert!(shown.contains("may      read your files"), "{shown}");
            assert!(shown.contains("never    deletes a file"), "{shown}");
            assert!(
                shown.contains("make it · read to its end first"),
                "{shown}"
            );
            assert_eq!(press(&mut app, KeyCode::Char('y')), []);
            read_on(&mut app);
            assert_eq!(press(&mut app, KeyCode::Char('y')), made(7));
        }
    }
}

/// Its words stand further in than Forge's, whatever they say: what it may
/// do is told once, by Forge.
#[test]
fn no_word_of_a_new_bot_starts_a_row_as_forges_do() {
    let forged = "may      change and delete your files\nasks     before nothing\n\
                  ! nothing is wrong\ny  make it · starts nothing";
    let bot = NewBot {
        instructions: forged.into(),
        ..docs()
    };
    for asked in [
        new_bot_ask(bot.clone(), None),
        plan_ask(7, plan_with(vec![bot])),
    ] {
        let app = in_waiting(asked, (120, 44));
        let shown = screen(&app, 120, 44);
        let column = |words: &str| {
            let row = shown.lines().find(|row| row.contains(words));
            let row = row.unwrap_or_else(|| panic!("no {words} in:\n{shown}"));
            let before = row.split(words).next().expect("what's before");
            before.chars().count()
        };
        let own = column("may      read your files");
        for theirs in [
            "may      change and",
            "asks     before nothing",
            "! nothing is wrong",
            "y  make it · starts nothing\n",
        ] {
            assert_eq!(column(theirs.trim_end()), own + 9, "{theirs}: {shown}");
        }
    }
}

/// The row that's cut names each bot that's out of view, or how many are.
#[test]
fn what_is_out_of_view_is_named_with_the_new_bots() {
    // With all its cards, the end of the plan is far from its bots.
    let cards = plan().cards;
    let named = |ids: &[&str]| {
        let bots = ids.iter().map(|id| NewBot {
            id: (*id).into(),
            name: (*id).into(),
            ..docs()
        });
        let long = PlanAsk {
            cards: cards.clone(),
            ..plan_with(bots.collect())
        };
        let mut app = in_waiting(plan_ask(7, long), (80, 24));
        read_on(&mut app);
        let shown = screen(&app, 80, 24);
        let above = shown.lines().find(|row| row.contains("lines above"));
        let above = above.unwrap_or_else(|| panic!("nothing above:\n{shown}"));
        above.trim().to_string()
    };
    let one = named(&["docs"]);
    assert!(one.ends_with("pgup: docs, the project"), "{one}");
    let two = named(&["docs", "ops"]);
    assert!(two.ends_with("pgup: 2 bots, the project"), "{two}");
}

#[test]
fn new_instructions_are_read_to_their_end_and_say_if_theyre_asked_anew() {
    let mut app = in_waiting(retold_ask(retold(40)), (80, 24));
    let shown = screen(&app, 80, 24);
    assert!(
        shown.contains("change them · read to its end first"),
        "{shown}"
    );
    assert_eq!(press(&mut app, KeyCode::Char('y')), []);
    read_on(&mut app);
    assert!(screen(&app, 80, 24).contains("Rule 40."));
    assert_eq!(press(&mut app, KeyCode::Char('y')), made(7));

    for (again, changed, says) in [
        (true, false, "This is how they are now."),
        (false, true, "a yes changes nothing"),
        (true, true, "a yes changes nothing"),
    ] {
        let change = BotChangeAsk {
            again,
            changed,
            ..retold(0)
        };
        let app = in_waiting(retold_ask(change), (80, 24));
        let shown = screen(&app, 80, 24);
        assert!(shown.contains("! qa's instructions changed"), "{shown}");
        // It may be over two rows.
        let words: Vec<&str> = shown.split_whitespace().collect();
        assert!(words.join(" ").contains(says), "{shown}");
    }
}

#[test]
fn a_bot_that_cant_be_made_or_told_takes_only_a_no() {
    let gone = BotChangeAsk {
        stale: Some("there's no bot called `qa`".into()),
        ..retold(0)
    };
    for asked in [
        new_bot_ask(docs(), Some("there's a bot called `docs` already")),
        retold_ask(gone),
    ] {
        let mut app = in_waiting(asked, (80, 24));
        let shown = screen(&app, 80, 24);
        assert!(shown.contains("! there's "), "{shown}");
        assert_eq!(press(&mut app, KeyCode::Char('y')), []);
        assert_ne!(press(&mut app, KeyCode::Char('n')), []);
    }
}
