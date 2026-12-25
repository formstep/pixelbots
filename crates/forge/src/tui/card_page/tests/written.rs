//! What a message of yours on a card does, as the prompt and its rule say
//! it before and after you send it, and where it stands until it's read.

use super::*;

/// The message shows on the page, so the rule has only what's wrong with it.
#[test]
fn after_a_message_the_rule_says_only_what_is_wrong() {
    let after = |answer: Result<Posted, String>| {
        let mut app = at_work();
        press(&mut app, KeyCode::Tab);
        type_text(&mut app, "look");
        let message = app.outgoing().expect("the card's");
        press(&mut app, KeyCode::Enter);
        app.update(Msg::Posted { message, answer });
        let row = row_of(&app, SMALL, "Write to developer").or(row_of(&app, SMALL, "   look"));
        let rule = &rows(&app, SMALL)[row.expect("the prompt") - 1];
        let said = rule.trim_matches('─').trim().to_string();
        (said, app.composer.text().to_string())
    };
    let posted = |unknown: &[&str]| Posted {
        bots: vec!["developer".into()],
        unknown: unknown.iter().map(ToString::to_string).collect(),
        ..Posted::default()
    };
    assert_eq!(after(Ok(posted(&[]))), (String::new(), String::new()));
    let (said, _) = after(Ok(posted(&["ghost", "all"])));
    assert_eq!(said, "no bot called @ghost · @all asks nobody on a card");
    let (said, kept) = after(Err("can't reach forged".into()));
    assert_eq!((&*said, &*kept), ("× can't reach forged", "look"));
}

/// The prompt's words and its rule's while you write, for a card in each
/// column and with each to do it.
#[test]
fn the_prompt_says_what_a_message_does_before_and_while_you_write_it() {
    use CardColumn::{Backlog, Done, InProgress, Ready, Review};
    let begun = "Write to developer, and it works on · @ another bot";
    let waits = "Write to developer: it reads it when its run ends · @ another bot";
    let before = "Leave a note: developer reads it once the card starts · @ a bot to ask it";
    let unassigned = "Leave a note: its bot reads it once the card starts · @ a bot to ask it";
    let done = "Leave a note: it starts nobody · @ a bot to ask it";
    let lead = "Write to lead, and it works on · @ another bot";
    let note = "a note: it starts nobody";
    let when_it_ends = "developer reads it when its run ends";
    let developer = Some(Actor::Bot("developer".into()));
    let (ran, runs) = (Some(RunStatus::Completed), Some(RunStatus::Running));
    for (column, who, run, says, rule) in [
        (Backlog, &developer, None, before, note),
        (Ready, &developer, None, before, note),
        (Backlog, &None, None, unassigned, note),
        (InProgress, &developer, ran, begun, "developer works on"),
        (Review, &developer, ran, begun, "developer works on"),
        (InProgress, &developer, runs, waits, when_it_ends),
        (InProgress, &None, None, lead, "lead works on"),
        (Done, &developer, ran, done, note),
    ] {
        let mut app = in_backlog();
        app.update(Msg::Runs(Vec::new()));
        change(&mut app, |card| {
            card.column = column;
            card.assignee.clone_from(who);
            card.run = run.map(|status| forge_proto::CardRun {
                number: 9,
                bot: "developer".into(),
                status,
                wait_reason: None,
            });
        });
        assert_shows(&app, SMALL, &format!("\n   {says}\n"));
        // Where all of it doesn't fit, whom else to ask goes first.
        let (first, _) = says.split_once(" · @").expect("whom else");
        assert_shows(&app, (60, 20), &format!("\n   {first}"));
        press(&mut app, KeyCode::Tab);
        type_text(&mut app, "And?");
        assert_shows(&app, SMALL, &format!("\n── {rule} ──"));
        assert_shows(&app, (60, 20), &format!("\n── {rule} ──"));
    }
}

/// Neither a command nor what names a bot is a note, and `@all` asks nobody.
#[test]
fn the_rule_says_what_only_a_message_that_names_nobody_does() {
    let says = |text: &str| {
        let mut app = at_work();
        press(&mut app, KeyCode::Tab);
        type_text(&mut app, text);
        app.does_on_card()
    };
    let waits = "developer reads it when its run ends";
    assert_eq!(says("so?").as_deref(), Some(waits));
    assert_eq!(says("mail a@b.example").as_deref(), Some(waits));
    for text in ["", "/help", "!ls", "stop", "@qa so?"] {
        assert_eq!(says(text), None, "{text}");
    }
    let nobody = "@all asks nobody on a card";
    assert_eq!(says("@all so?").as_deref(), Some(nobody));
    let nobodys = "no bot called @ghost";
    assert_eq!(says("@ghost so?").as_deref(), Some(nobodys));
    assert_eq!(says("@gh"), Some("no bot called @gh".into()));
    assert_eq!(says("@q"), None, "it may be qa yet");
    let note = "a note: it starts nobody";
    assert_eq!(says("@you, look at it").as_deref(), Some(note));
}

/// Where your message of 14:20 stands: after which text, and its head.
fn yours(app: &App) -> (String, String) {
    let rows = rows(app, (80, 60));
    let at = rows.iter().position(|row| row.contains("▌ you 14:20"));
    let at = at.expect("yours");
    let before = rows[..at].iter().rfind(|row| row.contains("│ "));
    let trimmed = |row: &str| row.trim().trim_start_matches("│ ").to_string();
    (trimmed(before.expect("a message")), trimmed(&rows[at]))
}

/// It stands last until its bot reads it, and where that was from then on.
#[test]
fn your_message_to_a_bot_at_work_stands_last_until_its_read() {
    let mut app = at_work();
    let of_its_run = Some(("r7", 2));
    let more = says(83, 4, at(14, 25), "developer", of_its_run, "Quotes are in.");
    app.update(posted(4, &more));
    let read = "Quotes are in.".to_string();
    let head = "▌ you 14:20";
    let waits = format!("{head} · developer reads it when its run ends");
    assert_eq!(yours(&app), (read.clone(), waits));
    ends(&mut app, RunStatus::Completed);
    assert_eq!(yours(&app), (read.clone(), head.into()));

    for status in [RunStatus::Failed, RunStatus::Cancelled] {
        ends(&mut app, status);
        let waits = format!("{head} · developer reads it when it works on");
        assert_eq!(yours(&app).1, waits, "{status}");
    }
    // The next run reads it, and what that writes comes after.
    app.update(Msg::Runs(vec![
        worked(8, 83, RunStatus::Running, [at(14, 40); 2]),
        worked(7, 83, RunStatus::Failed, [at(14, 5), at(14, 30)]),
    ]));
    let of_the_next = Some(("r8", 0));
    let then = says(83, 5, at(14, 41), "developer", of_the_next, "I'll go on.");
    app.update(posted(5, &then));
    assert_eq!(yours(&app), (read, head.into()));
    assert_shows(&app, (80, 60), "I'll go on.");
}

/// Only what its own bot is to read waits: not what asks another or nobody
/// at all, nor a stop.
#[test]
fn only_what_the_cards_bot_is_to_read_waits() {
    let mut app = at_work();
    let marks = |app: &App| app.order_on(83).unread.len();
    assert_eq!(marks(&app), 1);
    for (seq, text, waiting) in [
        (4, "@qa what do you think?", 1),
        (5, "stop", 1),
        (6, "@developer please stop now", 1),
        (7, "@developer quote them", 2),
        (8, "and stop quoting numbers", 3),
        (9, "@all what do you think?", 3),
        (10, "@ghost what do you think?", 3),
        (11, "@you, look at this", 3),
        (12, "@developer, not @ghost", 4),
    ] {
        let said = says(83, seq, at(14, 21), "you", None, text);
        app.update(posted(seq, &said));
        assert_eq!(marks(&app), waiting, "{text}");
    }
}
