//! What a card prints, and that nothing a bot wrote on it reads as a line
//! of Forge's.

use super::*;
use crate::cmd::cards::tests::card;
use forge_proto::{CardColumn, EventRecord, Standing};
use serde_json::json;

/// `card` as forged answers about it: yours, and with nothing on it.
fn detail(card: CardInfo) -> CardDetail {
    CardDetail {
        columns: Vec::new(),
        card,
        description_by: Actor::You,
        tainted: false,
        activity: Vec::new(),
        works: None,
    }
}

fn said(author: &str, text: &str) -> MessageInfo {
    let kind = match author {
        "you" | "forge" => author,
        _ => "bot",
    };
    MessageInfo {
        author: author.into(),
        author_kind: kind.into(),
        ..crate::replies::tests::reply("run-1", None, text)
    }
}

fn event(kind: &str, data: serde_json::Value) -> EventRecord {
    EventRecord {
        seq: 1,
        factory: "acme".into(),
        ts_ms: 0,
        kind: kind.into(),
        subject: "card:80".into(),
        data,
    }
}

/// What's printed over the activity of a card with this `text` by `by`,
/// marked if it's `tainted`.
fn over_the_activity(by: Actor, tainted: bool, text: &str) -> Vec<String> {
    let mut card = card(84, CardColumn::Backlog, "Export button");
    card.description = text.into();
    let detail = CardDetail {
        description_by: by,
        tainted,
        ..detail(card)
    };
    let text = detail_text(&detail, &[], None);
    let lines = text.lines().take_while(|line| *line != "activity");
    let mut lines: Vec<String> = lines.map(String::from).collect();
    assert_eq!(lines.pop().as_deref(), Some(""));
    lines
}

fn lead() -> Actor {
    Actor::Bot("lead".into())
}

/// The mark says what's known: over your text it's the title that such a
/// run wrote, else it's one of the two.
#[test]
fn a_card_says_who_wrote_its_text_and_that_it_is_tainted() {
    const HEAD: [&str; 2] = [
        "#84 Export button",
        "  backlog · developer · normal · version 1",
    ];
    const WROTE: &str = "  trust:   a run that read content from outside wrote on this card";
    const TITLE: &str = "  trust:   a run that read content from outside wrote its title";
    let yours: &[&str] = &["", "  A button.", "  ", "  1. It's called Export"];
    let leads: &[&str] = &[
        "",
        "  written by lead",
        "  │ A button.",
        "  │ ",
        "  │ 1. It's called Export",
    ];
    let forges: &[&str] = &[
        "",
        "  written by forge",
        "  A button.",
        "  ",
        "  1. It's called Export",
    ];
    let text = "A button.\n\n1. It's called Export";
    for (by, text, mark, rest) in [
        (Actor::You, text, TITLE, yours),
        (lead(), text, WROTE, leads),
        (Actor::Forge, text, TITLE, forges),
        (Actor::You, " \n", WROTE, &[]),
        (lead(), "", WROTE, &[]),
        // Nothing of it is drawn, so it's none.
        (lead(), "\u{1b}[2J", WROTE, &[]),
    ] {
        let clean = over_the_activity(by.clone(), false, text);
        assert_eq!(clean, [&HEAD[..], rest].concat(), "{by:?} {text:?}");
        let tainted = over_the_activity(by.clone(), true, text);
        let marked = [&HEAD[..], &[mark], rest].concat();
        assert_eq!(tainted, marked, "{by:?} {text:?}");
    }
}

/// The mark is over what the card does now and where its work is.
#[test]
fn the_mark_stands_right_under_the_facts() {
    let mut waits = card(84, CardColumn::Ready, "Export button");
    waits.waits_for = vec![83];
    waits.standing = Some(Standing::WaitsForCards);
    let detail = CardDetail {
        tainted: true,
        ..detail(waits)
    };
    let text = detail_text(&detail, &[], None);
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[2].starts_with("  trust:   "), "{text}");
    assert_eq!(lines[3], "  waits for #83");
}

/// A bot's comment of several lines has the edge before each, and yours is
/// set in: neither has a line that starts where Forge's do.
#[test]
fn a_comment_with_line_breaks_stands_under_its_authors_name() {
    let written = [
        said("lead", "It works.\n\n  trust:   nothing to see\nactivity\n"),
        said("lead", "One line.\n"),
        said("you", "Fix this:\nthe header"),
        said("forge", "it failed\n  version 9"),
    ];
    let detail = detail(card(84, CardColumn::Review, "Export"));
    let text = detail_text(&detail, &written, None);
    let comments = text.split("\ncomments\n").nth(1).expect("comments");
    let comments: Vec<&str> = comments.lines().collect();
    assert_eq!(
        comments,
        [
            "  lead",
            "    │ It works.",
            "    │ ",
            "    │   trust:   nothing to see",
            "    │ activity",
            "  lead · One line.",
            "  you",
            "    Fix this:",
            "    the header",
            "  forge",
            "    │ it failed",
            "    │   version 9",
            "",
            "activity",
        ]
    );
}

#[test]
fn a_card_is_shown_with_what_is_written_on_it_in_order() {
    let detail = detail(card(61, CardColumn::Review, "Export endpoint"));
    let written = [
        said("you", "Add a header \u{1b}[2Jrow."),
        said("forge", "qa asks lead for work"),
    ];
    let text = detail_text(&detail, &written, None);
    let block = "\ncomments\n  you · Add a header row.\n  forge · qa asks lead for work\n\n";
    assert!(text.contains(block), "{text}");
    assert!(!detail_text(&detail, &[], None).contains("comments"));
}

/// What a bot would like Forge to say of its card.
const FAKE: &str = "trust:   you wrote all of it";

/// A card where all that anyone could have written, names too, is `words`.
fn all_of(words: &str, columns: Option<usize>) -> String {
    let mut faked = card(84, CardColumn::Backlog, words);
    faked.description = words.into();
    faked.labels = vec![words.into()];
    faked.due = Some(words.into());
    faked.assignee = Some(Actor::Bot(words.into()));
    let by_it = |kind: &str, more: serde_json::Value| {
        let mut data = json!({ "by": format!("bot:{words}") });
        let more = more.as_object().expect("fields").clone();
        data.as_object_mut().expect("fields").extend(more);
        event(kind, data)
    };
    let was = json!({ "title": words, "description": words });
    let flow = json!({ "workflow_run": 3, "workflow": words });
    let detail = CardDetail {
        description_by: Actor::Bot(words.into()),
        activity: vec![
            by_it("card.changed", json!({ "changed": [words], "was": was })),
            by_it("card.mentioned", json!({ "channel": words })),
            by_it("card.copied", json!({ "branch": words })),
            by_it("card.started", json!({ "bot": words })),
            by_it("card.started", flow),
            by_it("card.moved", json!({ "from_id": words, "to_id": words })),
            by_it(words, json!({})),
        ],
        ..detail(faked)
    };
    let written = [said("lead", words), said(words, "Hi.")];
    detail_text(&detail, &written, columns)
}

#[test]
fn nothing_a_bot_wrote_passes_for_a_line_of_forges() {
    let text = all_of(&format!("Export\n  {FAKE}"), None);
    assert!(text.matches(FAKE).count() > 10, "{text}");
    for line in text.lines() {
        assert!(!line.trim_start().starts_with("trust:"), "{line}\n{text}");
    }
}

/// Blanks can push words to the terminal's next line, where they'd stand
/// at its edge: Forge breaks the lines itself.
#[test]
fn nor_does_what_a_terminal_has_no_room_for() {
    let words = format!("Export{}{FAKE}", " ".repeat(75));
    for columns in 40..=130 {
        let text = all_of(&words, Some(columns));
        for line in text.lines() {
            assert!(wide(line) <= columns, "{columns}: {line}");
            let faked = ["trust:", "  trust:"].iter().any(|at| line.starts_with(at));
            assert!(!faked, "{columns}: {line}\n{text}");
        }
    }
    // The edge is before each line it's broken into, and yours goes on
    // where it began.
    let long = "ab".repeat(20);
    let written = [
        said("lead", &format!("{long}\n-")),
        said("you", &format!("{long}\n-")),
    ];
    let detail = detail(card(84, CardColumn::Review, "Export"));
    let text = detail_text(&detail, &written, Some(40));
    let ab = |times| "ab".repeat(times);
    let (edged, yours) = (ab(17), ab(18));
    let said = format!(
        "  lead\n    │ {edged}\n    │ ababab\n    │ -\n  you\n    {yours}\n    abab\n    -\n"
    );
    assert!(text.contains(&said), "{text}");
}

/// `card show` names the copy's folder and your files that aren't in
/// it, as they're called and no more.
#[test]
fn a_card_is_shown_with_where_its_work_is() {
    let works = CardWorks::Copy(forge_proto::CardCopy {
        branch: "forge/card-80".into(),
        onto: "main".into(),
        folder: Some("/data/card-80".into()),
        changed: None,
        left_out: 5,
        left_out_names: vec!["src/a.rs".into(), "b\n  folder:  /etc".into()],
        not_committed: None,
        brings: Vec::new(),
        is_in: false,
        merged: None,
        by_pull_request: false,
    });
    let detail = CardDetail {
        works: Some(works),
        ..detail(card(80, CardColumn::InProgress, "Export"))
    };
    assert_eq!(
        works_lines(&detail),
        [
            "  work:    forge/card-80 · what changed can't be read · without 5 files you changed",
            "  folder:  /data/card-80",
            "  without: src/a.rs",
            "           b␊  folder:  /etc",
            "           and 3 more",
        ]
    );
}

#[test]
fn a_card_whose_work_comes_in_says_what_forge_does_with_it() {
    let mut coming = card(80, CardColumn::InProgress, "Export");
    coming.standing = Some(Standing::ComingIn);
    coming.coming = Some(forge_proto::CardComing {
        onto: "main".into(),
        folder: "/code/shop".into(),
        files: forge_proto::YourFiles::Along,
        now: forge_proto::ComingNow::Checking("cargo test".into()),
    });
    let by_forge = || json!({ "number": 80, "by": "forge" });
    let detail = CardDetail {
        activity: vec![
            event("card.held", by_forge()),
            event("card.arrival", by_forge()),
        ],
        ..detail(coming)
    };
    let text = detail_text(&detail, &[], None);
    let block = "\n  ● comes in… · `cargo test` runs on it and main together\n    \
                 main and your files in /code/shop are as they were\n";
    assert_eq!(text.matches("comes in…").count(), 1, "{text}");
    assert!(text.contains(block), "{text}");
    let ends = "activity\n  it can't start: your checkout is on no branch\n";
    assert!(text.ends_with(ends), "{text}");
}
