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
        (InProgress, &None, runs, lead, "lead works on"),
        (Done, &developer, ran, done, note),
    ] {
        let mut app = in_backlog();
        app.update(Msg::Runs(Vec::new()));
        change(&mut app, |card| {
            card.column = column;
            card.assignee.clone_from(who);
            card.waits_for.clear();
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
    let rows = rows(app, (110, 60));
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

/// Beside the list of a small terminal there's no room to say who reads it:
/// the facts over the page do.
#[test]
fn a_narrow_page_says_only_when_your_message_is_read() {
    let mut app = at_work();
    assert_shows(&app, SMALL, "   ▌ you 14:20 · read when its run ends\n");
    resize(&mut app, BIG);
    let whole = "   ▌ you 14:20 · developer reads it when its run ends\n";
    assert_shows(&app, BIG, whole);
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

/// Card #80 after developer's run #2 completed, with your message on it,
/// and then changed as `how` says.
fn after(how: impl FnOnce(&mut CardInfo)) -> App {
    let mut app = ended_twice();
    change(&mut app, how);
    app
}

fn at_status(card: &mut CardInfo, status: WorkflowStatus) {
    card.workflow_run = Some(CardWorkflowRun {
        number: 3,
        workflow: "feature".into(),
        status,
        you_paused: false,
    });
}

/// The newest run of card `card`, a step or its own, is `bot`'s.
fn newest(card: &mut CardInfo, bot: &str, status: RunStatus) {
    card.run = Some(forge_proto::CardRun {
        number: 12,
        bot: bot.into(),
        status,
        wait_reason: None,
    });
}

/// What forged's preview says of a message to the card's bot, as
/// `forged::rpc::chat::to_card` and forge-store's `going` have it.
#[derive(Debug, Clone, Copy)]
enum Forged {
    /// No run, and the note `it waits on #80: its … is still going, and
    /// developer reads it when that ends`. When that is, the page says.
    Waits(&'static str),
    /// A run with the card's number, or its workflow.
    Works,
    /// A run without it, which only answers, as the card waits for #83.
    Answers,
}

/// A card's newest run and whose, its newest workflow run, the cards it
/// waits for, and what forged then does with a message.
type State = (
    &'static str,
    Option<(&'static str, RunStatus)>,
    Option<WorkflowStatus>,
    &'static [u64],
    Forged,
);

fn states() -> Vec<State> {
    use Forged::{Answers, Waits, Works};
    use RunStatus::{Completed, Interrupted, Running, Suspended, Waiting};
    use WorkflowStatus as Flow;
    let next = Waits("in its next run");
    let ends = Waits("when its run ends");
    let (qa, its) = (|at| Some(("qa", at)), |at| Some(("developer", at)));
    let goes = Some(Flow::Running);
    vec![
        ("another bot's step", qa(Running), goes, &[], next),
        ("its own step", its(Running), goes, &[], next),
        ("a check", qa(Completed), goes, &[], next),
        ("a gate", qa(Completed), Some(Flow::WaitingGate), &[], next),
        ("paused", qa(Completed), Some(Flow::Paused), &[], next),
        ("a step interrupted", qa(Interrupted), goes, &[], next),
        ("done", qa(Completed), Some(Flow::Completed), &[], Works),
        ("failed", qa(Completed), Some(Flow::Failed), &[], Works),
        ("stopped", qa(Completed), Some(Flow::Cancelled), &[], Works),
        (
            "interrupted",
            its(Interrupted),
            None,
            &[],
            Waits("when it works on"),
        ),
        ("its run goes", its(Running), None, &[], ends),
        ("its run asks you", its(Waiting), None, &[], ends),
        ("its run is suspended", its(Suspended), None, &[], ends),
        ("its run is done", its(Completed), None, &[], Works),
        ("it waits for a card", its(Completed), None, &[83], Answers),
        (
            "it goes, and waits for one",
            its(Running),
            None,
            &[83],
            ends,
        ),
    ]
}

/// Whatever goes on the card, the empty prompt and the rule over what you
/// write say what forged would do with it.
#[test]
fn what_the_page_says_a_message_does_is_what_forged_says() {
    for (name, run, flow, waits_for, forged) in states() {
        let mut app = after(|card| {
            let (bot, status) = run.expect("a run");
            newest(card, bot, status);
            if let Some(status) = flow {
                at_status(card, status);
            }
            card.waits_for = waits_for.to_vec();
        });
        let (prompt, rule) = match forged {
            Forged::Waits(when) => (format!(": it reads it {when}"), format!("reads it {when}")),
            Forged::Works => (", and it works on".into(), "works on".into()),
            Forged::Answers => (
                ", and it answers".into(),
                "answers: the card waits for #83".into(),
            ),
        };
        for size in [(60, 20), SMALL] {
            resize(&mut app, size);
            let says = format!("Write to developer{prompt}");
            assert!(row_of(&app, size, &says).is_some(), "{name}: {says}");
        }
        press(&mut app, KeyCode::Tab);
        type_text(&mut app, "And?");
        let says = format!("developer {rule}");
        assert_eq!(app.does_on_card().as_deref(), Some(&*says), "{name}");
        assert_shows(&app, (60, 20), &format!("── {says} ──"));
    }
}

#[test]
fn a_card_that_waits_for_several_names_the_first_and_counts_the_rest() {
    let mut app = after(|card| card.waits_for = vec![83, 84, 85]);
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "And?");
    let more = "── developer answers: the card waits for #83 and 2 more ──";
    assert_shows(&app, (60, 20), more);
}

/// A run that only answered you isn't the card's work, so forged starts
/// that beside it.
#[test]
fn a_run_that_only_answers_holds_nothing_back() {
    let mut app = after(|_| ());
    let mut answer = worked(9, 80, RunStatus::Running, [at(14, 0); 2]);
    answer.card = None;
    let mut runs = app.runs.clone();
    runs.insert(0, answer);
    app.update(Msg::Runs(runs));
    assert_eq!(app.stage(80), Some(Stage::Begun("developer".into())));
    let more = says(80, 20, at(14, 1), "you", None, "And the time zone?");
    app.update(posted(20, &more));
    assert_eq!(app.order_on(80).unread, []);
}

/// The event of workflow run #3 starting on #80 at `ts_ms`.
fn began(ts_ms: i64) -> forge_proto::EventRecord {
    forge_proto::EventRecord {
        seq: 50,
        factory: "acme".into(),
        ts_ms,
        kind: "card.started".into(),
        subject: "card:80".into(),
        data: serde_json::json!({ "number": 80, "workflow_run": 3, "workflow": "feature", "by": "forge" }),
    }
}

/// #80 with your message of 15:00, which came while its workflow, begun at
/// 14:00, was at a step of qa's.
fn noted_in(status: WorkflowStatus, then: &[RunSummary]) -> App {
    let mut app = after(|card| at_status(card, status));
    let card = app.board.current().expect("the card").clone();
    detailed(&mut app, &card, vec![began(at(14, 0))]);
    let mut step = worked(12, 80, RunStatus::Completed, [at(14, 30), at(15, 10)]);
    step.bot = "qa".into();
    let mut runs = then.to_vec();
    runs.push(step);
    runs.extend(app.runs.clone());
    app.update(Msg::Runs(runs));
    // The one that started it is read by it.
    let asks = says(80, 19, at(13, 50), "you", None, "Go on.");
    app.update(posted(19, &asks));
    let note = says(80, 20, at(15, 0), "you", None, "Mind the time zone.");
    app.update(posted(20, &note));
    app
}

/// #80 while its workflow goes, with your message since.
pub(crate) fn in_a_workflow() -> App {
    noted_in(WorkflowStatus::Running, &[])
}

/// #80, developer's to go on with once #83 is done.
pub(crate) fn waiting_for_a_card() -> App {
    after(|card| card.waits_for = vec![83])
}

/// What the head of that message says.
fn head_in(status: WorkflowStatus, then: &[RunSummary]) -> Option<String> {
    let mut unread = noted_in(status, then).order_on(80).unread;
    assert!(
        unread.len() <= 1,
        "only what came since it began: {unread:?}"
    );
    unread
        .pop()
        .map(|(_, it)| format!("{} reads it {}", it.bot, it.when))
}

/// What you write while the workflow is at anything stays unread until a
/// step of the card's bot begins, or what follows does.
#[test]
fn a_message_during_a_workflow_waits_for_the_next_step_of_the_cards_bot() {
    use WorkflowStatus::{Cancelled, Completed, Failed, Paused, Running, WaitingGate};
    for status in [Running, WaitingGate, Paused] {
        let next = Some("developer reads it in its next run".to_string());
        assert_eq!(head_in(status, &[]), next, "{status:?}");
        let mut anothers = worked(13, 80, RunStatus::Running, [at(15, 20); 2]);
        anothers.bot = "reviewer".into();
        assert_eq!(head_in(status, &[anothers]), next, "another's step");
        let its_step = worked(13, 80, RunStatus::Running, [at(15, 20); 2]);
        assert_eq!(head_in(status, &[its_step]), None, "{status:?}: it's read");
    }
    for status in [Failed, Cancelled] {
        let later = Some("developer reads it when it works on".to_string());
        assert_eq!(head_in(status, &[]), later, "nothing follows by itself");
        let next = worked(13, 80, RunStatus::Running, [at(15, 20); 2]);
        assert_eq!(head_in(status, &[next]), None);
    }
    assert_eq!(head_in(Completed, &[]), None, "forged starts what follows");
}

/// #83, whose run was interrupted after your message of 14:20.
pub(crate) fn interrupted() -> App {
    let mut app = at_work();
    let runs = vec![worked(
        7,
        83,
        RunStatus::Interrupted,
        [at(14, 5), at(14, 30)],
    )];
    app.update(Msg::Runs(runs));
    change(&mut app, |card| {
        card.run.as_mut().expect("its run").status = RunStatus::Interrupted;
    });
    app
}

#[test]
fn a_message_during_an_interrupted_run_waits_until_it_works_on() {
    let head = "▌ you 14:20 · developer reads it when it works on";
    assert_eq!(yours(&interrupted()).1, head);
}

/// #80 as you confirm a message there that names its bot and qa, and
/// forged's `note` on it.
pub(crate) fn confirming(note: Option<&str>) -> App {
    let mut app = after(|_| ());
    press(&mut app, KeyCode::Tab);
    type_text(&mut app, "@developer @qa go on");
    let effects = press(&mut app, KeyCode::Enter);
    let [Effect::Request(Request::Preview(message))] = &*effects else {
        panic!("forged isn't asked first: {effects:?}");
    };
    let mut own = planned("developer");
    own.card = Some(80);
    let answer = forge_proto::PostPreview {
        mentioned: true,
        channel: "#80".into(),
        runs: vec![own, planned("qa")],
        note: note.map(Into::into),
        unknown_mentions: Vec::new(),
    };
    app.update(Msg::Preview {
        message: message.clone(),
        answer: Ok(answer),
    });
    app
}

/// forged names the card's bot for its workflow, and its note says which it
/// is: you confirm the workflow, not a run of the bot.
#[test]
fn naming_its_bot_starts_the_cards_workflow_where_it_has_one() {
    let keys = " · ⏎ start · esc edit ──";
    let mut app = confirming(Some("workflow `feature` works on #80"));
    for size in [(60, 20), SMALL] {
        assert_shows(
            &app,
            size,
            &format!("── starts the card's workflow, qa{keys}"),
        );
    }
    app.switch_details();
    assert_shows(
        &app,
        SMALL,
        &format!("── starts the card's workflow, qa (sonnet){keys}"),
    );
    assert_shows(
        &confirming(None),
        SMALL,
        &format!("── starts developer, qa{keys}"),
    );
}
