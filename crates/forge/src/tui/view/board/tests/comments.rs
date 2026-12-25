//! What's written on an open card, and what's said before you write there
//! (spec §6.2, ADR 46). To print them:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge board::tests::comments -- --nocapture --test-threads 1
//! ```

use super::*;
use crate::tui::app::tests::{message, posted};
use forge_proto::ApprovalNotice;

fn print(name: &str, app: &App) {
    println!("\n== {name}, 100×30\n{}", screen(app, 100, 30));
}

/// What's posted on the open card shows as it comes. Forge's lines there
/// are listed under its name and aren't counted: a request for work says
/// what was asked, that it waits for you only while it does, and nothing
/// once your answer says it.
#[test]
fn an_open_card_lists_what_forge_says_on_it_without_counting_it() {
    let mut app = on_board();
    open_with(&mut app, " ");
    let row = |app: &App, row: &str| screen(app, 164, 40).lines().any(|l| l.trim() == row);
    let whole = "qa asks lead for work; it's in Waiting (approval 7).";
    let mut notice = message(3, "#61", "forge", "forge", whole);
    notice.approval = Some(ApprovalNotice::Asks {
        id: 7,
        what: "qa asks lead for work".into(),
    });
    app.update(posted(3, &notice));
    let why = "qa isn't started: #61 is done.";
    app.update(posted(4, &message(4, "#61", "forge", "forge", why)));
    app.update(posted(5, &message(5, "all", "qa", "bot", "elsewhere")));
    assert!(row(&app, why), "{}", screen(&app, 164, 40));
    assert!(row(&app, "comments 2"));
    assert!(!screen(&app, 164, 40).contains("elsewhere"));
    assert!(row(&app, "qa asks lead for work"), "it's over, unanswered");

    let mut ask = crate::tui::keys::asks::tests::mention_ask(7);
    ask.channel = Some("#61".into());
    app.update(Msg::Asks(vec![ask]));
    let waits = "qa asks lead for work · waits for you · /asks shows it";
    assert!(row(&app, waits), "{}", screen(&app, 164, 40));
    print("a request on the card waits for you", &app);

    let mut answer = message(6, "#61", "forge", "forge", "You started nothing.");
    answer.approval = Some(ApprovalNotice::Answers { id: 7 });
    app.update(posted(6, &answer));
    app.update(Msg::Asks(Vec::new()));
    print("you answered it", &app);
    assert!(!screen(&app, 164, 40).contains("qa asks lead"));
    assert!(row(&app, "you started nothing"));
}

/// More than a page is on it: what's missing is said, with what shows it.
#[test]
fn an_open_card_says_when_earlier_messages_arent_here() {
    let mut app = on_board();
    open_with(&mut app, " ");
    assert!(!screen(&app, 164, 40).contains("earlier ones"));
    let mut app = on_board();
    written_on(&mut app, 61, &[("qa", "bot", "again"); 201]);
    open_with(&mut app, " ");
    let shown = screen(&app, 164, 40);
    print("more than a page is on it", &app);
    let says = "⋯ earlier ones aren't here; `forge card show 61` has them";
    assert!(shown.contains(says), "{shown}");
}

/// Before a comment is sent the line says whom it starts, where they
/// answer, and who isn't asked; the keys go first where it's too wide,
/// then where they answer, never a name.
#[test]
fn a_comments_confirm_line_says_whom_it_starts_and_where_they_answer() {
    let mut app = on_board();
    app.board.prompt = Some(Prompt::on(61));
    let planned = |bot: &str, card| PlannedRun {
        card,
        ..crate::tui::keys::tests::planned(bot)
    };
    let mut line = |runs: Vec<PlannedRun>, unknown: &[&str], width| {
        let prompt = app.board.prompt.as_mut().expect("the prompt");
        prompt.confirm = Some(Confirm {
            runs,
            unknown: unknown.iter().map(ToString::to_string).collect(),
        });
        let shown = screen(&app, width, 26);
        println!("\n== before it's sent, {width}×26\n{shown}");
        let line = shown.lines().rfind(|l| l.trim().starts_with("starts "));
        line.expect("the line").trim().to_string()
    };
    let own = "starts developer on #61 as its run";
    let (qa, dev) = (|| planned("qa", None), || planned("developer", Some(61)));
    for (runs, unknown, says) in [
        (vec![qa()], vec![], "starts qa to answer on the card"),
        (
            vec![qa(), planned("lead", None)],
            vec!["ghost", "all"],
            "starts qa, lead to answer on the card · no bot @ghost · @all asks nobody on a card",
        ),
        (vec![dev()], vec![], own),
        (
            vec![qa(), dev()],
            vec![],
            "starts developer on #61 as its run, qa to answer on the card",
        ),
        (
            vec![],
            vec!["all"],
            "starts nobody · @all asks nobody on a card",
        ),
    ] {
        let whole = format!("{says} · ⏎ comment · esc edit");
        assert_eq!(line(runs, &unknown, 164), whole);
    }
    let long = || vec![planned("a-bot-with-a-long-name", None), qa(), dev()];
    let names = "starts developer on #61 as its run, a-bot-with-a-long-name, qa";
    let place = format!("{names} to answer on the card");
    assert_eq!(line(long(), &[], 100), place, "the keys go first");
    assert_eq!(line(long(), &[], 80), names, "then where they answer");
}
